//! What the look's whole-frame decode costs, and what libjpeg-turbo or
//! zune-jpeg's own options would cost in its place, on the camera's own
//! frames; numbers only, nothing written. Not part of the product.
//!
//! With the gaze on, each look decodes the whole 1280 by 960 frame with
//! zune-jpeg (`Picture::from_jpeg_full`), for the detector's picture and the
//! gaze's crop at the frame's size. Here the same frames are decoded:
//!
//! - `today`: `Picture::from_jpeg_full`, as the look does;
//! - `zune-rgb-into`: zune-jpeg's RGB into one buffer kept between frames;
//! - `zune-ycbcr`: zune-jpeg with no colour conversion;
//! - `zune-grey`: zune-jpeg's grey (no chroma IDCT, upsampling or colour);
//! - `turbo-today`: `look_decode::whole`, the look's decode with the gaze
//!   on since 18 Dec: libjpeg-turbo's RGB (`mozjpeg-sys`, NEON on aarch64;
//!   its defaults: the accurate integer IDCT, fancy upsampling), then the
//!   picture, as `today` gives both;
//! - `turbo-rgb`: libjpeg-turbo's RGB alone;
//! - `turbo-merged`: no fancy upsampling (upsampling merged with the
//!   colour conversion);
//! - `turbo-fast`: the fast integer IDCT and no fancy upsampling;
//! - `turbo-half`: RGB at DCT scale 1/2 (640 by 480);
//! - `turbo-grey` and `turbo-grey-half`: grey, at full and half scale;
//! - `look-half`: `look_decode::picture`, the look's picture as it is made
//!   with the gaze off (1/2, every other pixel);
//! - `look-half+face`: that and a 640 by 640 region at the frame's size
//!   round its centre (`look_decode::region`, the rows above cut at the
//!   restart markers), what a gaze's crop of one face could take instead of
//!   the whole frame.
//!
//! First, once, how far each decode's bytes are from today's: equal bytes,
//! the largest and mean difference, and where they differ (grey, then
//! YCbCr after upsampling, then RGB, so each step's share shows). Then
//! each way in turn over all the frames, back to back, the order reversed
//! every other round, for SECONDS: the ms of the thread's CPU and of the
//! wall clock per frame, p50 and p95.
//!
//! The frames: `camera FILE COUNT SECONDS` reads FILE (the eyes'
//! `camera/image` file) until it has COUNT different frames, in memory only,
//! never written, and zeroed at the end; `made COUNT SECONDS` makes COUNT
//! frames in memory like the camera's (1280 by 960, 4:2:2, a restart each
//! MCU row) from a made-up pattern, for a run off the lamp; `files DIR
//! COUNT SECONDS` reads COUNT of a recording's frames (`DIR/*.jpg`, evenly
//! spread), in memory only.
use pai_eyes::{look_decode, picture::Picture};
use std::{
    hint::black_box,
    time::{Duration, Instant},
};
use zune_jpeg::{
    JpegDecoder,
    zune_core::{colorspace::ColorSpace, options::DecoderOptions},
};

#[allow(unsafe_code)]
fn cpu_s() -> f64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: a valid pointer to a timespec on this stack.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    ts.tv_sec as f64 + ts.tv_nsec as f64 * 1e-9
}

/// libjpeg-turbo's decompressor through mozjpeg-sys, as `look_decode`
/// calls it, with the colour space, scale, IDCT and upsampling chosen.
#[allow(unsafe_code)]
mod turbo {
    use mozjpeg_sys::*;
    #[cfg(target_arch = "aarch64")]
    use std::os::raw::c_int;

    unsafe extern "C-unwind" fn error_exit(cinfo: &mut jpeg_common_struct) {
        let code = unsafe { (*cinfo.err).msg_code };
        std::panic::resume_unwind(Box::new(format!("libjpeg error {code}")));
    }

    unsafe extern "C-unwind" fn output_message(_cinfo: &mut jpeg_common_struct) {}

    struct Guard(jpeg_decompress_struct);

    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe { jpeg_destroy_decompress(&mut self.0) };
        }
    }

    #[derive(Clone, Copy)]
    pub enum Out {
        Rgb,
        YCbCr,
        Grey,
    }

    #[derive(Clone, Copy)]
    pub struct Way {
        pub out: Out,
        pub denominator: u32,
        pub fast_idct: bool,
        pub fancy: bool,
    }

    /// The decode's bytes, its width and height, and the warnings libjpeg
    /// gave.
    pub fn decode(jpeg: &[u8], way: Way) -> Result<(Vec<u8>, usize, usize), String> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut err: Box<jpeg_error_mgr> = Box::new(unsafe { std::mem::zeroed() });
            unsafe { jpeg_std_error(&mut err) };
            err.error_exit = Some(error_exit);
            err.output_message = Some(output_message);
            let mut guard = Guard(unsafe { std::mem::zeroed() });
            let cinfo = &mut guard.0;
            cinfo.common.err = &mut *err;
            unsafe {
                jpeg_create_decompress(cinfo);
                jpeg_mem_src(cinfo, jpeg.as_ptr(), jpeg.len() as _);
                jpeg_read_header(cinfo, 1);
            }
            cinfo.out_color_space = match way.out {
                Out::Rgb => J_COLOR_SPACE::JCS_RGB,
                Out::YCbCr => J_COLOR_SPACE::JCS_YCbCr,
                Out::Grey => J_COLOR_SPACE::JCS_GRAYSCALE,
            };
            cinfo.scale_num = 1;
            cinfo.scale_denom = way.denominator;
            if way.fast_idct {
                cinfo.dct_method = J_DCT_METHOD::JDCT_IFAST;
            }
            cinfo.do_fancy_upsampling = i32::from(way.fancy) as _;
            unsafe { jpeg_start_decompress(cinfo) };
            let (width, height) = (cinfo.output_width as usize, cinfo.output_height as usize);
            let stride = width * cinfo.output_components as usize;
            let mut out = vec![0u8; stride * height];
            while (cinfo.output_scanline as usize) < height {
                let mut row = out[cinfo.output_scanline as usize * stride..].as_mut_ptr();
                if unsafe { jpeg_read_scanlines(cinfo, &mut row, 1) } == 0 {
                    break;
                }
            }
            if unsafe { (*cinfo.common.err).num_warnings } > 0 {
                std::panic::resume_unwind(Box::new("libjpeg warned".to_owned()));
            }
            unsafe { jpeg_finish_decompress(cinfo) };
            (out, width, height)
        }))
        .map_err(|panic| {
            panic
                .downcast_ref::<String>()
                .cloned()
                .unwrap_or_else(|| "libjpeg failed".to_owned())
        })
    }

    // libjpeg-turbo's own answers on whether its SIMD (NEON on aarch64)
    // takes each step.
    #[cfg(target_arch = "aarch64")]
    unsafe extern "C" {
        fn jsimd_can_idct_islow() -> c_int;
        fn jsimd_can_idct_ifast() -> c_int;
        fn jsimd_can_ycc_rgb() -> c_int;
        fn jsimd_can_h2v1_fancy_upsample() -> c_int;
        fn jsimd_can_h2v1_merged_upsample() -> c_int;
    }

    /// Whether libjpeg-turbo says its SIMD takes each step a decode here
    /// takes.
    #[cfg(target_arch = "aarch64")]
    pub fn simd() -> String {
        let said = |yes: c_int| if yes != 0 { "yes" } else { "no" };
        unsafe {
            format!(
                "accurate IDCT {}, fast IDCT {}, YCbCr to RGB {}, 2x1 fancy upsampling {}, 2x1 merged {}",
                said(jsimd_can_idct_islow()),
                said(jsimd_can_idct_ifast()),
                said(jsimd_can_ycc_rgb()),
                said(jsimd_can_h2v1_fancy_upsample()),
                said(jsimd_can_h2v1_merged_upsample()),
            )
        }
    }

    #[cfg(not(target_arch = "aarch64"))]
    pub fn simd() -> String {
        "not asked (not aarch64)".to_owned()
    }
}

fn zune(jpeg: &[u8], colour: ColorSpace) -> Result<(Vec<u8>, usize, usize), String> {
    let options = DecoderOptions::default()
        .set_max_width(4_096)
        .set_max_height(4_096)
        .jpeg_set_out_colorspace(colour);
    let mut decoder = JpegDecoder::new_with_options(jpeg, options);
    let bytes = decoder.decode().map_err(|error| format!("{error:?}"))?;
    let (width, height) = decoder.dimensions().ok_or("no size")?;
    Ok((bytes, width, height))
}

/// Each way, run on one frame: something to keep from the optimiser.
const WAYS: [&str; 13] = [
    "today",
    "zune-rgb-into",
    "zune-ycbcr",
    "zune-grey",
    "turbo-today",
    "turbo-rgb",
    "turbo-merged",
    "turbo-fast",
    "turbo-half",
    "turbo-grey",
    "turbo-grey-half",
    "look-half",
    "look-half+face",
];

fn way_turbo(name: &str) -> Option<turbo::Way> {
    use turbo::{Out, Way};
    let way = |out, denominator, fast_idct, fancy| Way {
        out,
        denominator,
        fast_idct,
        fancy,
    };
    Some(match name {
        "turbo-rgb" => way(Out::Rgb, 1, false, true),
        "turbo-merged" => way(Out::Rgb, 1, false, false),
        "turbo-fast" => way(Out::Rgb, 1, true, false),
        "turbo-half" => way(Out::Rgb, 2, false, true),
        "turbo-grey" => way(Out::Grey, 1, false, true),
        "turbo-grey-half" => way(Out::Grey, 2, false, true),
        _ => return None,
    })
}

struct Runner {
    into: Vec<u8>,
    cut: Vec<u8>,
}

impl Runner {
    fn run(&mut self, name: &str, jpeg: &[u8]) -> usize {
        match name {
            "today" => {
                let (picture, frame) = Picture::from_jpeg_full(jpeg).expect("today");
                black_box(&picture);
                frame.rgb.len()
            }
            "zune-rgb-into" => {
                let options = DecoderOptions::default()
                    .set_max_width(4_096)
                    .set_max_height(4_096)
                    .jpeg_set_out_colorspace(ColorSpace::RGB);
                let mut decoder = JpegDecoder::new_with_options(jpeg, options);
                decoder.decode_headers().expect("zune headers");
                let size = decoder.output_buffer_size().expect("zune size");
                self.into.resize(size, 0);
                decoder.decode_into(&mut self.into).expect("zune into");
                black_box(&self.into);
                size
            }
            "zune-ycbcr" => zune(jpeg, ColorSpace::YCbCr).expect("zune ycbcr").0.len(),
            "zune-grey" => zune(jpeg, ColorSpace::Luma).expect("zune grey").0.len(),
            "turbo-today" => {
                let (picture, frame, turbo) = look_decode::whole(jpeg).expect("whole");
                assert!(turbo, "the look's whole frame fell back to zune");
                black_box(&picture);
                frame.rgb.len()
            }
            "look-half" => {
                let (picture, scaled) = look_decode::picture(jpeg).expect("look half");
                assert!(scaled, "the look's picture fell back to zune");
                black_box(&picture);
                picture.planes.len()
            }
            "look-half+face" => {
                let (picture, scaled) = look_decode::picture(jpeg).expect("look half");
                assert!(scaled, "the look's picture fell back to zune");
                black_box(&picture);
                let region =
                    look_decode::region(jpeg, face_rect(jpeg), &mut self.cut).expect("look region");
                black_box(&region.rgb);
                region.rgb.len()
            }
            _ => {
                let (bytes, _, _) =
                    turbo::decode(jpeg, way_turbo(name).expect("a way")).expect("turbo");
                black_box(&bytes);
                bytes.len()
            }
        }
    }
}

/// A 640 by 640 square round the frame's centre, clamped to it.
fn face_rect(jpeg: &[u8]) -> (usize, usize, usize, usize) {
    let (width, height) = size(jpeg).unwrap_or((1_280, 960));
    let (cx, cy) = (width / 2, height / 2);
    let x0 = cx.saturating_sub(320);
    let y0 = cy.saturating_sub(320);
    (x0, y0, (x0 + 640).min(width), (y0 + 640).min(height))
}

/// The frame's width and height, its components' sampling factors and its
/// restart interval, from its own header.
fn size(jpeg: &[u8]) -> Option<(usize, usize)> {
    header(jpeg).map(|h| (h.width, h.height))
}

struct Header {
    width: usize,
    height: usize,
    sampling: Vec<(u8, u8)>,
    interval: usize,
}

fn header(jpeg: &[u8]) -> Option<Header> {
    if jpeg.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut at = 2;
    let mut found: Option<Header> = None;
    let mut interval = 0;
    loop {
        while jpeg.get(at)? == &0xFF && jpeg.get(at + 1)? == &0xFF {
            at += 1;
        }
        if *jpeg.get(at)? != 0xFF {
            return None;
        }
        let marker = *jpeg.get(at + 1)?;
        let length = usize::from(*jpeg.get(at + 2)?) << 8 | usize::from(*jpeg.get(at + 3)?);
        let segment = jpeg.get(at + 4..at + 2 + length)?;
        match marker {
            0xC0..=0xC3 => {
                let count = usize::from(*segment.get(5)?);
                let mut sampling = Vec::new();
                for k in 0..count {
                    let f = *segment.get(7 + 3 * k)?;
                    sampling.push((f >> 4, f & 15));
                }
                found = Some(Header {
                    height: usize::from(segment[1]) << 8 | usize::from(segment[2]),
                    width: usize::from(segment[3]) << 8 | usize::from(segment[4]),
                    sampling,
                    interval: 0,
                });
            }
            0xDD => interval = usize::from(*segment.first()?) << 8 | usize::from(*segment.get(1)?),
            0xDA => {
                let mut header = found?;
                header.interval = interval;
                return Some(header);
            }
            _ => {}
        }
        at += 2 + length;
    }
}

/// How two decodes' bytes differ: how many bytes, how far at most and on
/// average, how many by 1, 2, 3 and more.
#[derive(Default)]
struct Diff {
    bytes: u64,
    differ: u64,
    most: u8,
    sum: u64,
    by: [u64; 4],
    /// Differing bytes of each of three channels.
    channel: [u64; 3],
    /// Differing bytes at a block's edge (its first or last row or column),
    /// where block sizes are given.
    edge: Option<u64>,
}

impl Diff {
    /// `a` and `b`, `channels` bytes a pixel of `width`; `block` the width
    /// in pixels of a block of each channel (8 for luma, 16 for 4:2:2's
    /// chroma after upsampling across), 8 down, or none to leave out where.
    fn add(&mut self, a: &[u8], b: &[u8], width: usize, channels: usize, block: &[usize]) {
        assert_eq!(a.len(), b.len(), "the two decodes differ in size");
        for (at, (x, y)) in a.iter().zip(b).enumerate() {
            self.bytes += 1;
            let d = x.abs_diff(*y);
            if d == 0 {
                continue;
            }
            self.differ += 1;
            self.most = self.most.max(d);
            self.sum += u64::from(d);
            self.by[usize::from(d.min(4)) - 1] += 1;
            let pixel = at / channels;
            let channel = at % channels;
            if channels == 3 {
                self.channel[channel] += 1;
            }
            if let Some(&across) = block.get(channel.min(block.len().saturating_sub(1))) {
                let (px, py) = (pixel % width, pixel / width);
                let (bx, by) = (px % across, py % 8);
                let edge = bx == 0 || bx == across - 1 || by == 0 || by == 7;
                *self.edge.get_or_insert(0) += u64::from(edge);
            }
        }
    }

    fn line(&self) -> String {
        if self.bytes == 0 {
            return "no bytes compared".to_owned();
        }
        if self.differ == 0 {
            return format!("identical: all {} bytes equal", self.bytes);
        }
        let share = |n: u64| 100.0 * n as f64 / self.bytes as f64;
        let mut line = format!(
            "{:.2}% of {} bytes differ (by 1: {:.2}%, 2: {:.3}%, 3: {:.4}%, 4 or more: {:.4}%), at most {}, mean {:.4} over all bytes",
            share(self.differ),
            self.bytes,
            share(self.by[0]),
            share(self.by[1]),
            share(self.by[2]),
            share(self.by[3]),
            self.most,
            self.sum as f64 / self.bytes as f64,
        );
        if self.channel.iter().sum::<u64>() > 0 {
            let of = |n: u64| 100.0 * n as f64 / self.differ as f64;
            line += &format!(
                "; of the differing bytes {:.0}% in the first channel, {:.0}% the second, {:.0}% the third",
                of(self.channel[0]),
                of(self.channel[1]),
                of(self.channel[2]),
            );
        }
        if let Some(edge) = self.edge {
            line += &format!(
                "; {:.0}% on a block's first or last row or column (44% of an 8 by 8 block's pixels, 34% of 16 by 8)",
                100.0 * edge as f64 / self.differ as f64
            );
        }
        line
    }
}

/// The mean of each two by two of `rgb` (`width` by `height`), rounded.
fn halve(rgb: &[u8], width: usize, height: usize) -> Vec<u8> {
    let (w, h) = (width / 2, height / 2);
    let mut out = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                let at = |dx: usize, dy: usize| {
                    u32::from(rgb[((2 * y + dy) * width + 2 * x + dx) * 3 + c])
                };
                out[(y * w + x) * 3 + c] =
                    ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8;
            }
        }
    }
    out
}

fn as_bytes(planes: &[f32]) -> Vec<u8> {
    planes.iter().map(|v| *v as u8).collect()
}

fn same_answers(frames: &[Vec<u8>]) {
    use turbo::{Out, Way};
    let way = |out, denominator, fast_idct, fancy| Way {
        out,
        denominator,
        fast_idct,
        fancy,
    };
    let mut grey = Diff::default();
    let mut ycbcr = Diff::default();
    let mut rgb = Diff::default();
    let mut merged = Diff::default();
    let mut fast = Diff::default();
    let mut half = Diff::default();
    let mut grey_half = Diff::default();
    let mut picture_turbo = Diff::default();
    let mut picture_half = Diff::default();
    let mut region = Diff::default();
    let mut warned = 0;
    let mut cut = Vec::new();
    for jpeg in frames {
        let (z_grey, w, _) = zune(jpeg, ColorSpace::Luma).expect("zune grey");
        let (z_ycc, ..) = zune(jpeg, ColorSpace::YCbCr).expect("zune ycbcr");
        let (today, frame) = Picture::from_jpeg_full(jpeg).expect("today");
        let decode = |w: Way| turbo::decode(jpeg, w);
        let Ok((t_grey, ..)) = decode(way(Out::Grey, 1, false, true)) else {
            warned += 1;
            continue;
        };
        let (t_ycc, ..) = decode(way(Out::YCbCr, 1, false, true)).expect("turbo ycbcr");
        let (t_rgb, tw, th) = decode(way(Out::Rgb, 1, false, true)).expect("turbo rgb");
        let (t_merged, ..) = decode(way(Out::Rgb, 1, false, false)).expect("turbo merged");
        let (t_fast, ..) = decode(way(Out::Rgb, 1, true, false)).expect("turbo fast");
        let (t_half, hw, _) = decode(way(Out::Rgb, 2, false, true)).expect("turbo half");
        let (t_grey_half, gw, gh) = decode(way(Out::Grey, 2, false, true)).expect("grey half");
        grey.add(&z_grey, &t_grey, w, 1, &[8]);
        ycbcr.add(&z_ycc, &t_ycc, w, 3, &[8, 16, 16]);
        rgb.add(&frame.rgb, &t_rgb, w, 3, &[]);
        merged.add(&frame.rgb, &t_merged, w, 3, &[]);
        fast.add(&frame.rgb, &t_fast, w, 3, &[]);
        // Half scale against the mean of today's two by two.
        half.add(
            &halve(&frame.rgb, frame.width, frame.height),
            &t_half,
            hw,
            3,
            &[],
        );
        let mut z_grey_half = vec![0u8; gw * gh];
        for y in 0..gh {
            for x in 0..gw {
                let at = |dx: usize, dy: usize| u32::from(z_grey[(2 * y + dy) * w + 2 * x + dx]);
                z_grey_half[y * gw + x] =
                    ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8;
            }
        }
        grey_half.add(&z_grey_half, &t_grey_half, gw, 1, &[]);
        let turbo_picture = Picture::from_rgb(&t_rgb, tw, th).expect("picture");
        picture_turbo.add(
            &as_bytes(&today.planes),
            &as_bytes(&turbo_picture.planes),
            pai_eyes::picture::WIDTH,
            1,
            &[],
        );
        let (look, scaled) = look_decode::picture(jpeg).expect("look half");
        assert!(scaled);
        picture_half.add(
            &as_bytes(&today.planes),
            &as_bytes(&look.planes),
            pai_eyes::picture::WIDTH,
            1,
            &[],
        );
        // As `LookPixels` asks: 24 pixels more each way than it reads.
        let rect = face_rect(jpeg);
        let asked = (
            rect.0.saturating_sub(24),
            rect.1.saturating_sub(24),
            (rect.2 + 24).min(tw),
            (rect.3 + 24).min(th),
        );
        let got = look_decode::region(jpeg, asked, &mut cut).expect("region");
        let mut want = Vec::with_capacity(got.rgb.len());
        let mut have = Vec::with_capacity(got.rgb.len());
        for y in rect.1..rect.3 {
            for x in rect.0..rect.2 {
                for c in 0..3 {
                    want.push(t_rgb[(y * tw + x) * 3 + c]);
                    have.push(got.at(c, x, y) as u8);
                }
            }
        }
        region.add(&want, &have, rect.2 - rect.0, 3, &[]);
    }
    let n = frames.len() - warned;
    println!(
        "same answers, over {n} frames ({warned} that libjpeg-turbo warned on or refused left out):"
    );
    println!(
        "  grey, libjpeg-turbo against zune (the IDCT alone): {}",
        grey.line()
    );
    println!(
        "  YCbCr after upsampling, libjpeg-turbo against zune (IDCT and upsampling): {}",
        ycbcr.line()
    );
    println!(
        "  RGB, libjpeg-turbo against zune, today's frame (IDCT, upsampling and colour): {}",
        rgb.line()
    );
    println!(
        "  RGB, libjpeg-turbo merged upsampling against today's frame: {}",
        merged.line()
    );
    println!(
        "  RGB, libjpeg-turbo fast IDCT and merged against today's frame: {}",
        fast.line()
    );
    println!(
        "  RGB at 1/2, libjpeg-turbo against the mean of today's two by two: {}",
        half.line()
    );
    println!(
        "  grey at 1/2, libjpeg-turbo against the mean of zune's two by two: {}",
        grey_half.line()
    );
    println!(
        "  the detector's picture, libjpeg-turbo's full frame against today's: {}",
        picture_turbo.line()
    );
    println!(
        "  the detector's picture, the look's 1/2 against today's: {}",
        picture_half.line()
    );
    println!(
        "  the 640 by 640 region against libjpeg-turbo's whole frame there: {}",
        region.line()
    );
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let at = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[at]
}

fn collect(file: &str, count: usize) -> Vec<Vec<u8>> {
    let mut frames: Vec<Vec<u8>> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let begun = Instant::now();
    let (mut reads, mut missing) = (0u64, 0u64);
    while frames.len() < count && begun.elapsed() < Duration::from_secs(60) {
        reads += 1;
        match std::fs::read(file) {
            Ok(bytes) if bytes.starts_with(&[0xFF, 0xD8]) && bytes.ends_with(&[0xFF, 0xD9]) => {
                use sha2::{Digest, Sha256};
                if seen.insert(Sha256::digest(&bytes).to_vec()) {
                    frames.push(bytes);
                }
            }
            Ok(_) => {}
            Err(_) => missing += 1,
        }
        std::thread::sleep(Duration::from_millis(45));
    }
    println!(
        "frames: {} different of {reads} reads in {:.1} s ({missing} with no file: the camera closed)",
        frames.len(),
        begun.elapsed().as_secs_f64()
    );
    frames
}

fn files(dir: &str, count: usize) -> Vec<Vec<u8>> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .expect("the frames' folder")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "jpg"))
        .collect();
    names.sort();
    let step = (names.len() / count.max(1)).max(1);
    names
        .iter()
        .step_by(step)
        .take(count)
        .filter_map(|path| std::fs::read(path).ok())
        .collect()
}

fn made(count: usize) -> Vec<Vec<u8>> {
    let (width, height) = (1_280u16, 960u16);
    (0..count)
        .map(|k| {
            let mut rgb = Vec::with_capacity(usize::from(width) * usize::from(height) * 3);
            let mut noise = 0x9E37_79B9_7F4A_7C15u64 ^ k as u64;
            for y in 0..usize::from(height) {
                for x in 0..usize::from(width) {
                    noise ^= noise << 13;
                    noise ^= noise >> 7;
                    noise ^= noise << 17;
                    let grain = (noise >> 59) as usize;
                    let r = ((x * 255 / 1_280 + k * 7 + grain) % 256) as u8;
                    let g = ((y * 255 / 960 + (x / 40) * 13 + grain) % 256) as u8;
                    let b = (((x ^ y) / 8 + grain) % 256) as u8;
                    rgb.extend([r, g, b]);
                }
            }
            let mut out = Vec::new();
            let mut encoder = jpeg_encoder::Encoder::new(&mut out, 80);
            encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::R_4_2_2);
            encoder.set_restart_interval(80);
            encoder
                .encode(&rgb, width, height, jpeg_encoder::ColorType::Rgb)
                .expect("made frame");
            out
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage =
        "decode_bench camera FILE COUNT SECONDS | made COUNT SECONDS | files DIR COUNT SECONDS";
    let (mut frames, seconds) = match args.first().map(String::as_str) {
        Some("camera") if args.len() == 4 => (
            collect(&args[1], args[2].parse().expect(usage)),
            args[3].parse::<f64>().expect(usage),
        ),
        Some("files") if args.len() == 4 => (
            files(&args[1], args[2].parse().expect(usage)),
            args[3].parse::<f64>().expect(usage),
        ),
        Some("made") if args.len() == 3 => (
            made(args[1].parse().expect(usage)),
            args[2].parse::<f64>().expect(usage),
        ),
        _ => {
            eprintln!("usage: {usage}");
            std::process::exit(2);
        }
    };
    if frames.len() < 5 {
        println!(
            "FAIL fewer than 5 frames ({}): is the camera open?",
            frames.len()
        );
        std::process::exit(3);
    }
    let mut kinds = std::collections::BTreeMap::new();
    for jpeg in &frames {
        let key = match header(jpeg) {
            Some(h) => format!(
                "{} by {}, sampling {:?}, restart every {} MCUs",
                h.width, h.height, h.sampling, h.interval
            ),
            None => "no frame header".to_owned(),
        };
        *kinds.entry(key).or_insert(0usize) += 1;
    }
    for (kind, n) in &kinds {
        println!("frames: {n} of {kind}");
    }
    let mut sizes: Vec<f64> = frames.iter().map(|f| f.len() as f64 / 1_000.0).collect();
    sizes.sort_by(f64::total_cmp);
    println!(
        "frames: KB a frame p50 {:.1}, smallest {:.1}, largest {:.1}",
        percentile(&sizes, 0.5),
        sizes[0],
        sizes[sizes.len() - 1]
    );
    println!("libjpeg-turbo's SIMD: {}", turbo::simd());
    same_answers(&frames);

    let mut runner = Runner {
        into: Vec::new(),
        cut: Vec::new(),
    };
    // One frame each way first, so nothing below is a first use.
    for name in WAYS {
        runner.run(name, &frames[0]);
    }
    let mut cpu_ms: Vec<Vec<f64>> = vec![Vec::new(); WAYS.len()];
    let mut wall_ms: Vec<Vec<f64>> = vec![Vec::new(); WAYS.len()];
    let begun = Instant::now();
    let mut rounds = 0;
    while begun.elapsed().as_secs_f64() < seconds || rounds < 2 {
        let order: Vec<usize> = if rounds % 2 == 0 {
            (0..WAYS.len()).collect()
        } else {
            (0..WAYS.len()).rev().collect()
        };
        for way in order {
            for jpeg in &frames {
                let (c0, w0) = (cpu_s(), Instant::now());
                black_box(runner.run(WAYS[way], jpeg));
                let (c1, w1) = (cpu_s(), w0.elapsed());
                cpu_ms[way].push((c1 - c0) * 1e3);
                wall_ms[way].push(w1.as_secs_f64() * 1e3);
            }
        }
        rounds += 1;
    }
    let today = {
        let mut c = cpu_ms[0].clone();
        c.sort_by(f64::total_cmp);
        percentile(&c, 0.5)
    };
    println!(
        "{rounds} rounds of {} frames each way, {:.0} s:",
        frames.len(),
        begun.elapsed().as_secs_f64()
    );
    for (way, name) in WAYS.iter().enumerate() {
        let (mut c, mut w) = (cpu_ms[way].clone(), wall_ms[way].clone());
        c.sort_by(f64::total_cmp);
        w.sort_by(f64::total_cmp);
        let p50 = percentile(&c, 0.5);
        println!(
            "{name}: {} frames; CPU ms a frame p50 {:.2} p95 {:.2} ({:+.0}% against today); wall ms p50 {:.2} p95 {:.2}",
            c.len(),
            p50,
            percentile(&c, 0.95),
            100.0 * (p50 / today - 1.0),
            percentile(&w, 0.5),
            percentile(&w, 0.95),
        );
    }
    // The camera's frames are gone with the run: zeroed, never written.
    for frame in &mut frames {
        frame.iter_mut().for_each(|byte| *byte = 0);
    }
    runner.into.iter_mut().for_each(|byte| *byte = 0);
    runner.cut.iter_mut().for_each(|byte| *byte = 0);
}
