//! Light-ASD, an audio-visual speaker read, while a line is heard (#9157;
//! the contract is lamp-vision-evals `data/attention-climb-20261208/
//! ASD-CONTRACT.md` §3, the design and its measures ASD-NPU.md beside it).
//!
//! With [`ENVIRONMENT`] on, and `LAMP_EYES_SPEAKING_HEARD`, `LAMP_EYES_NPU`'s
//! `,asd` and the voice's MFCC socket (`LAMP_VOICE_MFCC_FOR_EYES`): while the
//! voice hears a line, every camera frame (25 a second; libjpeg-turbo decodes
//! only the faces' region, [`decode_for_faces`]) gives each near face (one or
//! two, [`crate::who::NEAR_ENOUGH`] tall) a 112 x 112 grey crop, cut as
//! Light-ASD's own `Columbia_test.py` cuts it ([`crop`]), [`LOOKAHEAD_FRAMES`]
//! after the frame came, its box the median of the frames on both sides and
//! moved between looks ([`between`]); the last 2 s of crops stay in memory
//! only ([`Ring`]), never written anywhere. A lone face is read every
//! [`HOP_US`], two every second: a face's last 25 crops go to lamp-npu's
//! `asd_visual`, the same second's 100 MFCC frames from the voice to
//! `asd_audio` ([`crate::npu::asd`]), and the two embeddings to the [`Head`]
//! here on the CPU: Light-ASD's two GRUs and its classifier. A frame read twice
//! scores the mean of both ([`merged`]); a frame scored over [`ASD_BAR`] reads
//! speaking; a face whose read has at least half its frames over it is read
//! `yes`, else `no` ([`Verdicts`]). The speaking read
//! takes that verdict for [`FRESH_US`] (`speaking::Mouths::set_asd`); with
//! none, outside lines, or when any part fails, #9796's reading
//! (`LAMP_EYES_SPEAKING_HEARD`) decides, said once and counted every minute.
//!
//! Nothing of a face or a sound leaves the process but the asks to lamp-npu,
//! and nothing is written: the crops and the MFCCs are dropped once read, or
//! [`RING_US`] after they came.

use crate::npu::{self, Breaker, Failure};
use std::{
    collections::{HashMap, VecDeque},
    io::Read,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

/// `on` exactly: the speaking read uses Light-ASD while a line is heard.
pub const ENVIRONMENT: &str = "LAMP_EYES_SPEAKING_ASD";
/// The head's weights (`asd_head_f32.bin`, from the Store's `asd/` folder
/// as lamp-npu keeps it); for development, another path.
pub const HEAD_ENVIRONMENT: &str = "LAMP_EYES_ASD_HEAD";
pub const HEAD_FILE: &str = "/var/lib/lampos-npu/models/asd/asd_head_f32.bin";
/// The voice's MFCCs of heard lines, for the eyes only (the contract §2): a
/// stream, each record self-delimiting, in a folder lamp-eyes may enter.
pub const MFCC_SOCKET: &str = "/run/lampos-voice-eyes/mfcc.sock";
/// A frame scored over this reads speaking: lossAV's logit for "speaking",
/// as Columbia_test reads it. 0 is the bar ASD.md chose on AMI's training
/// meetings (90.6% caught, 1.0% false on the held-out one).
pub const ASD_BAR: f32 = 0.0;
/// Light-ASD's crop scale (`cropScale`).
pub const CROP_SCALE: f64 = 0.40;
/// Boxes a face's crop centre and size are the median of.
pub const SMOOTHING: usize = 13;
/// Frames the read waits before it crops one (0.2 s at 25 a second): the
/// crop's box is then the median over frames on both sides of it, and a
/// box held between two looks is moved toward the next look, as
/// Columbia_test smooths over the whole track. A verdict comes 0.2 s later.
pub const LOOKAHEAD_FRAMES: usize = 5;
/// A lone near face is read every half second, its frames' scores the mean
/// of the two seconds that cover them (AMI's held-out meeting: 0.9% false
/// against 2.0% at the same bar, #9827).
pub const HOP_US: u64 = 500_000;
/// How long crops and MFCCs are kept: the last 2 s, in memory.
pub const RING_US: u64 = 2_000_000;
/// One read's span: a second.
pub const WINDOW_US: u64 = 1_000_000;
/// A video frame's span at 25 a second.
pub const FRAME_US: u64 = 40_000;
/// A sound frame's span.
pub const MFCC_FRAME_US: u64 = 10_000;
/// Frames of a second's 25 that may be missing (filled from the nearest).
pub const MOST_MISSING_FRAMES: usize = 5;
/// Sound frames of a second's 100 that may be missing.
pub const MOST_MISSING_MFCC: usize = 10;
/// How long a face's verdict stands: its second and half another.
pub const FRESH_US: u64 = 1_500_000;
/// A face not offered for this long is forgotten, its crops with it.
pub const FORGET_US: u64 = RING_US;
/// Jobs that may wait for the worker: a few frames; a frame past that is
/// dropped and counted, never waited for.
pub const QUEUE: usize = 4;

use crate::npu::asd::{EMBEDDING, FRAMES, MFCC, MFCC_FRAMES, SIDE};

/// Whether [`ENVIRONMENT`] is `on`.
pub fn on() -> bool {
    std::env::var(ENVIRONMENT).ok().as_deref() == Some("on")
}

/// The head's path: [`HEAD_ENVIRONMENT`] if set, else [`HEAD_FILE`].
pub fn head_path() -> PathBuf {
    std::env::var_os(HEAD_ENVIRONMENT)
        .filter(|path| !path.is_empty())
        .map_or_else(|| PathBuf::from(HEAD_FILE), PathBuf::from)
}

// ---------------------------------------------------------------------------
// The head: two GRUs and the classifier, on the CPU.

/// One GRU layer as PyTorch's `nn.GRU` (one layer, batch first, bias),
/// gates in its order: reset, update, new.
#[derive(Clone, Debug)]
struct Gru {
    hidden: usize,
    w_ih: Vec<f32>,
    w_hh: Vec<f32>,
    b_ih: Vec<f32>,
    b_hh: Vec<f32>,
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// erf, to 1.2e-7 (Numerical Recipes' erfc).
fn erf(x: f64) -> f64 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.5 * z);
    let tail = t
        * (-z * z - 1.265_512_23
            + t * (1.000_023_68
                + t * (0.374_091_96
                    + t * (0.096_784_18
                        + t * (-0.186_288_06
                            + t * (0.278_868_07
                                + t * (-1.135_203_98
                                    + t * (1.488_515_87
                                        + t * (-0.822_152_23 + t * 0.170_872_77)))))))))
            .exp();
    if x >= 0.0 { 1.0 - tail } else { tail - 1.0 }
}

/// PyTorch's exact GELU.
fn gelu(x: f32) -> f32 {
    let x = f64::from(x);
    (0.5 * x * (1.0 + erf(x / std::f64::consts::SQRT_2))) as f32
}

impl Gru {
    fn step(&self, x: &[f32], h: &[f32]) -> Vec<f32> {
        let n = self.hidden;
        let mut gi = self.b_ih.clone();
        let mut gh = self.b_hh.clone();
        for row in 0..3 * n {
            gi[row] += dot(&self.w_ih[row * n..(row + 1) * n], x);
            gh[row] += dot(&self.w_hh[row * n..(row + 1) * n], h);
        }
        (0..n)
            .map(|j| {
                let reset = sigmoid(gi[j] + gh[j]);
                let update = sigmoid(gi[n + j] + gh[n + j]);
                let new = (gi[2 * n + j] + reset * gh[2 * n + j]).tanh();
                (1.0 - update) * new + update * h[j]
            })
            .collect()
    }

    fn run(&self, xs: &[Vec<f32>]) -> Vec<Vec<f32>> {
        let mut h = vec![0.0; self.hidden];
        xs.iter()
            .map(|x| {
                h = self.step(x, &h);
                h.clone()
            })
            .collect()
    }
}

/// Light-ASD's back end and classifier: the two embeddings added, a GRU,
/// GELU, the same backwards in time, GELU, then lossAV's 128 -> 2, of which
/// the "speaking" logit is the frame's score.
#[derive(Clone, Debug)]
pub struct Head {
    hidden: usize,
    forward: Gru,
    backward: Gru,
    fc_w: Vec<f32>,
    fc_b: [f32; 2],
}

/// The head file's first bytes.
pub const HEAD_MAGIC: &[u8; 8] = b"LASDHEAD";

impl Head {
    /// From its numbers in the file's order (`asd_head_export.py`): each
    /// GRU's weight_ih, weight_hh, bias_ih, bias_hh, forward then backward,
    /// then the classifier's weight and bias.
    pub fn from_numbers(hidden: usize, numbers: &[f32]) -> Result<Self, String> {
        let gate = 3 * hidden * hidden;
        let want = 2 * (2 * gate + 2 * 3 * hidden) + 2 * hidden + 2;
        if hidden == 0 || numbers.len() != want {
            return Err(format!(
                "{} numbers for a head of {hidden}, not {want}",
                numbers.len()
            ));
        }
        if numbers.iter().any(|number| !number.is_finite()) {
            return Err("a head number not a number".to_owned());
        }
        let mut at = 0;
        let mut take = |count: usize| {
            let part = numbers[at..at + count].to_vec();
            at += count;
            part
        };
        let mut gru = || Gru {
            hidden,
            w_ih: take(gate),
            w_hh: take(gate),
            b_ih: take(3 * hidden),
            b_hh: take(3 * hidden),
        };
        let forward = gru();
        let backward = gru();
        let fc_w = take(2 * hidden);
        let bias = take(2);
        Ok(Self {
            hidden,
            forward,
            backward,
            fc_w,
            fc_b: [bias[0], bias[1]],
        })
    }

    /// From the file's bytes: [`HEAD_MAGIC`], version 1 and the hidden size
    /// (u32 each), then the numbers, little-endian f32.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 16 || &bytes[..8] != HEAD_MAGIC {
            return Err("not a Light-ASD head file".to_owned());
        }
        let word = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        if word(8) != 1 {
            return Err(format!("a head file of version {}, not 1", word(8)));
        }
        let hidden = word(12) as usize;
        if hidden != EMBEDDING {
            return Err(format!("a head of {hidden}, not {EMBEDDING}"));
        }
        if !(bytes.len() - 16).is_multiple_of(4) {
            return Err("a head file cut short".to_owned());
        }
        let numbers: Vec<f32> = bytes[16..]
            .chunks_exact(4)
            .map(|four| f32::from_le_bytes([four[0], four[1], four[2], four[3]]))
            .collect();
        Self::from_numbers(hidden, &numbers)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        Self::from_bytes(&bytes)
    }

    /// Each frame's score from its two embeddings, `audio` and `visual`,
    /// frame-major, `hidden` numbers a frame.
    pub fn scores(&self, audio: &[f32], visual: &[f32]) -> Result<Vec<f32>, String> {
        let n = self.hidden;
        if audio.len() != visual.len() || !audio.len().is_multiple_of(n) || audio.is_empty() {
            return Err(format!(
                "embeddings of {} and {} numbers",
                audio.len(),
                visual.len()
            ));
        }
        let xs: Vec<Vec<f32>> = audio
            .chunks_exact(n)
            .zip(visual.chunks_exact(n))
            .map(|(a, v)| a.iter().zip(v).map(|(a, v)| a + v).collect())
            .collect();
        let mut ys: Vec<Vec<f32>> = self
            .forward
            .run(&xs)
            .into_iter()
            .map(|y| y.into_iter().map(gelu).collect())
            .collect();
        ys.reverse();
        let mut zs = self.backward.run(&ys);
        zs.reverse();
        Ok(zs
            .iter()
            .map(|z| {
                let z: Vec<f32> = z.iter().copied().map(gelu).collect();
                dot(&self.fc_w[n..2 * n], &z) + self.fc_b[1]
            })
            .collect())
    }
}

// ---------------------------------------------------------------------------
// The crop: Light-ASD's own.

/// A face's box in the frame's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceBox {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

/// A crop's centre and half size, the median of a face's last
/// [`SMOOTHING`] boxes (Columbia_test median-filters them over the whole
/// track; the lamp has only the past).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Centre {
    pub s: f64,
    pub y: f64,
    pub x: f64,
}

/// A face's last boxes, for its [`Centre`].
#[derive(Clone, Debug, Default)]
pub struct Smoother {
    boxes: VecDeque<(f64, f64, f64)>,
}

fn median(values: impl Iterator<Item = f64>) -> f64 {
    let mut all: Vec<f64> = values.collect();
    all.sort_by(f64::total_cmp);
    all[all.len() / 2]
}

impl Smoother {
    pub fn push(&mut self, face: FaceBox) -> Centre {
        let s = f64::from((face.y2 - face.y1).max(face.x2 - face.x1)) / 2.0;
        let y = f64::from(face.y1 + face.y2) / 2.0;
        let x = f64::from(face.x1 + face.x2) / 2.0;
        self.boxes.push_back((s, y, x));
        while self.boxes.len() > SMOOTHING {
            self.boxes.pop_front();
        }
        Centre {
            s: median(self.boxes.iter().map(|b| b.0)),
            y: median(self.boxes.iter().map(|b| b.1)),
            x: median(self.boxes.iter().map(|b| b.2)),
        }
    }
}

/// A grey picture: `width` x `height` bytes, row by row.
#[derive(Clone, Copy, Debug)]
pub struct Grey<'a> {
    pub width: usize,
    pub height: usize,
    pub bytes: &'a [u8],
}

/// Python's `int()` of a float: toward zero.
fn int(value: f64) -> i64 {
    value.trunc() as i64
}

/// The padded image's rows and columns the crop reads (Columbia_test pads
/// the frame by `bsi` on every side with 110, then slices), in the padded
/// image's coordinates, clamped to it as numpy clamps a slice, and `bsi`.
fn slice(width: usize, height: usize, c: Centre) -> Option<(i64, i64, i64, i64, i64)> {
    let bs = c.s;
    let bsi = int(bs * (1.0 + 2.0 * CROP_SCALE));
    let (my, mx) = (c.y + bsi as f64, c.x + bsi as f64);
    let (ph, pw) = (height as i64 + 2 * bsi, width as i64 + 2 * bsi);
    let r0 = int(my - bs).clamp(0, ph);
    let r1 = int(my + bs * (1.0 + 2.0 * CROP_SCALE)).clamp(0, ph);
    let c0 = int(mx - bs * (1.0 + CROP_SCALE)).clamp(0, pw);
    let c1 = int(mx + bs * (1.0 + CROP_SCALE)).clamp(0, pw);
    (r1 > r0 && c1 > c0 && bs > 0.0).then_some((r0, r1, c0, c1, bsi))
}

/// The frame's rows and columns a crop at `c` reads, `(x0, y0, x1, y1)`
/// with the ends past the last, clamped to the frame: all a partial decode
/// needs.
pub fn region(width: usize, height: usize, c: Centre) -> Option<(usize, usize, usize, usize)> {
    let (r0, r1, c0, c1, bsi) = slice(width, height, c)?;
    let clamp = |v: i64, most: usize| (v - bsi).clamp(0, most as i64) as usize;
    let region = (
        clamp(c0, width),
        clamp(r0, height),
        clamp(c1, width),
        clamp(r1, height),
    );
    (region.2 > region.0 && region.3 > region.1).then_some(region)
}

/// The resize's taps for one side, as OpenCV's `INTER_LINEAR` makes them
/// for 8-bit pictures: each destination index's source index and its two
/// weights, of 2048.
fn taps(source: usize, destination: usize) -> Vec<(usize, i32, i32)> {
    let scale = source as f64 / destination as f64;
    (0..destination)
        .map(|d| {
            let f = (d as f64 + 0.5) * scale - 0.5;
            let mut s = f.floor() as i64;
            let mut fraction = f - s as f64;
            if s < 0 {
                s = 0;
                fraction = 0.0;
            }
            if s >= source as i64 - 1 {
                s = source as i64 - 1;
                fraction = 0.0;
            }
            let w0 = ((1.0 - fraction) * 2048.0).round() as i32;
            let w1 = (fraction * 2048.0).round() as i32;
            (s as usize, w0, w1)
        })
        .collect()
}

/// A face's 112 x 112 grey crop at `c`, cut as Light-ASD's Columbia_test
/// cuts it: the frame padded with 110, a square of 2.8 half sizes from
/// `s` above the centre, resized to 224 (OpenCV's bilinear) and its middle
/// 112 kept. `grey` may be a region of the frame starting at `origin`
/// (x, y), as a partial decode gives it; outside it reads as the padding.
pub fn crop(
    grey: &Grey,
    origin: (usize, usize),
    frame: (usize, usize),
    c: Centre,
) -> Option<Vec<u8>> {
    let (r0, r1, c0, c1, bsi) = slice(frame.0, frame.1, c)?;
    let (rh, rw) = ((r1 - r0) as usize, (c1 - c0) as usize);
    let pixel = |row: usize, column: usize| -> i32 {
        let y = r0 + row as i64 - bsi - origin.1 as i64;
        let x = c0 + column as i64 - bsi - origin.0 as i64;
        if y < 0 || x < 0 || y >= grey.height as i64 || x >= grey.width as i64 {
            110
        } else {
            i32::from(grey.bytes[y as usize * grey.width + x as usize])
        }
    };
    let across = taps(rw, 224);
    let down = taps(rh, 224);
    let horizontal = |row: usize, column: usize| -> i32 {
        let (s, w0, w1) = across[column];
        let next = (s + 1).min(rw - 1);
        pixel(row, s) * w0 + pixel(row, next) * w1
    };
    let mut out = Vec::with_capacity(SIDE * SIDE);
    for &(s, b0, b1) in &down[56..168] {
        let next = (s + 1).min(rh - 1);
        for dx in 56..168 {
            let value = i64::from(horizontal(s, dx)) * i64::from(b0)
                + i64::from(horizontal(next, dx)) * i64::from(b1);
            out.push(((value + (1 << 21)) >> 22).clamp(0, 255) as u8);
        }
    }
    Some(out)
}

/// Crops as Light-ASD's visual front end takes them: `(x / 255 - 0.4161) /
/// 0.1688`.
pub fn normalise(crops: &[u8]) -> Vec<f32> {
    crops
        .iter()
        .map(|&value| (f32::from(value) / 255.0 - 0.4161) / 0.1688)
        .collect()
}

/// A camera frame's grey (luma), decoded whole: the fallback when no
/// partial decode is had.
/// A frame's grey decoded by libjpeg-turbo, maybe only a region of it.
#[derive(Debug)]
pub struct Decoded {
    /// The region's top left in the frame's pixels.
    pub origin: (usize, usize),
    /// The whole frame's size.
    pub frame: (usize, usize),
    pub width: usize,
    pub height: usize,
    pub bytes: Vec<u8>,
}

/// How far a face's crop region is widened on each side, as a share of its
/// size, so the box the lookahead settles on stays inside what was decoded.
pub const REGION_MARGIN: f64 = 0.25;

/// The part of a `width` x `height` frame the faces' crops need: each
/// face's crop region ([`region`]) widened by [`REGION_MARGIN`], their
/// union, as a half-open box `(x0, y0, x1, y1)`; `None` with no face.
pub fn faces_region(
    width: usize,
    height: usize,
    faces: &[(u32, FaceBox)],
) -> Option<(usize, usize, usize, usize)> {
    let mut union: Option<(usize, usize, usize, usize)> = None;
    for (_, face) in faces {
        let (s, y, x) = raw(face);
        let Some((x0, y0, x1, y1)) = region(width, height, Centre { s, y, x }) else {
            continue;
        };
        let (mx, my) = (
            ((x1 - x0) as f64 * REGION_MARGIN) as usize,
            ((y1 - y0) as f64 * REGION_MARGIN) as usize,
        );
        let wide = (
            x0.saturating_sub(mx),
            y0.saturating_sub(my),
            (x1 + mx).min(width),
            (y1 + my).min(height),
        );
        union = Some(match union {
            None => wide,
            Some(u) => (
                u.0.min(wide.0),
                u.1.min(wide.1),
                u.2.max(wide.2),
                u.3.max(wide.3),
            ),
        });
    }
    union
}

// The workspace denies unsafe code; this module is the one place lamp-eyes
// calls C: libjpeg-turbo's decompressor through mozjpeg-sys. Each call is
// libjpeg's documented order (create, source, header, start, crop/skip, read
// scanlines, destroy in the guard's drop), on a buffer the call owns, and its
// errors unwind as panics that `decode_region` catches.
#[allow(unsafe_code)]
mod turbo {
    //! libjpeg-turbo's grey decode, its errors as Rust panics caught at the
    //! edge, never its `exit`.
    use mozjpeg_sys::*;

    /// libjpeg's error exit: a panic, caught by [`super::decode_region`].
    unsafe extern "C-unwind" fn error_exit(cinfo: &mut jpeg_common_struct) {
        let code = unsafe { (*cinfo.err).msg_code };
        std::panic::resume_unwind(Box::new(format!("libjpeg error {code}")));
    }

    /// Warnings (a corrupt frame's) are counted by libjpeg, never printed.
    unsafe extern "C-unwind" fn output_message(_cinfo: &mut jpeg_common_struct) {}

    struct Guard(jpeg_decompress_struct);

    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe { jpeg_destroy_decompress(&mut self.0) };
        }
    }

    /// The grey of `jpeg`, only `want(width, height)`'s region of it, or all.
    pub fn decode(
        jpeg: &[u8],
        want: impl FnOnce(usize, usize) -> Option<(usize, usize, usize, usize)>,
    ) -> super::Decoded {
        // The error manager outlives the decompressor, which points at it.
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
        cinfo.out_color_space = J_COLOR_SPACE::JCS_GRAYSCALE;
        unsafe { jpeg_start_decompress(cinfo) };
        let frame = (cinfo.output_width as usize, cinfo.output_height as usize);
        let (x0, y0, x1, y1) = want(frame.0, frame.1).unwrap_or((0, 0, frame.0, frame.1));
        let (mut xoff, mut width) = (x0 as JDIMENSION, (x1 - x0) as JDIMENSION);
        if x0 > 0 || x1 < frame.0 {
            // Moves the left edge back to the iMCU boundary and widens.
            unsafe { jpeg_crop_scanline(cinfo, &mut xoff, &mut width) };
        }
        if y0 > 0 {
            unsafe { jpeg_skip_scanlines(cinfo, y0 as JDIMENSION) };
        }
        let stride = cinfo.output_width as usize;
        let rows = y1 - y0;
        let mut bytes = vec![0u8; stride * rows];
        let mut read = 0;
        while read < rows && (cinfo.output_scanline as usize) < frame.1 {
            let mut row = bytes[read * stride..].as_mut_ptr();
            let got = unsafe { jpeg_read_scanlines(cinfo, &mut row, 1) } as usize;
            if got == 0 {
                break;
            }
            read += got;
        }
        bytes.truncate(read * stride);
        super::Decoded {
            origin: (xoff as usize, y0),
            frame,
            width: stride,
            height: read,
            bytes,
        }
    }
}

/// [`turbo::decode`] with its panics caught: the faces' region of a frame,
/// grey, or the reason it couldn't be decoded.
pub fn decode_region(
    jpeg: &[u8],
    want: impl FnOnce(usize, usize) -> Option<(usize, usize, usize, usize)>,
) -> Result<Decoded, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| turbo::decode(jpeg, want))).map_err(
        |panic| {
            panic
                .downcast_ref::<String>()
                .cloned()
                .unwrap_or_else(|| "libjpeg failed".to_owned())
        },
    )
}

/// A frame for the read: libjpeg-turbo's grey of the faces' region
/// ([`faces_region`]), or zune-jpeg's whole grey if libjpeg fails; `None`
/// when neither decodes it.
pub fn decode_for_faces(jpeg: &[u8], faces: &[(u32, FaceBox)]) -> Option<Decoded> {
    decode_region(jpeg, |width, height| faces_region(width, height, faces))
        .ok()
        .filter(|decoded| decoded.height > 0)
        .or_else(|| {
            let (width, height, bytes) = decode_grey(jpeg).ok()?;
            Some(Decoded {
                origin: (0, 0),
                frame: (width, height),
                width,
                height,
                bytes,
            })
        })
}

pub fn decode_grey(jpeg: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    use zune_jpeg::{
        JpegDecoder,
        zune_core::{colorspace::ColorSpace, options::DecoderOptions},
    };
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::Luma);
    let mut decoder = JpegDecoder::new_with_options(jpeg, options);
    let bytes = decoder.decode().map_err(|error| format!("{error:?}"))?;
    let (width, height) = decoder.dimensions().ok_or_else(|| "no size".to_owned())?;
    if bytes.len() != width * height {
        return Err(format!("{} bytes for {width} x {height}", bytes.len()));
    }
    Ok((width, height, bytes))
}

// ---------------------------------------------------------------------------
// The crops and the sound, the last 2 s, in memory only.

/// One face's crops, by capture time, the last [`RING_US`].
#[derive(Debug, Default)]
pub struct Ring {
    crops: VecDeque<(u64, Vec<u8>)>,
}

impl Ring {
    pub fn push(&mut self, at_us: u64, crop: Vec<u8>) {
        self.crops.push_back((at_us, crop));
        while self
            .crops
            .front()
            .is_some_and(|(at, _)| at_us.saturating_sub(*at) > RING_US)
        {
            self.crops.pop_front();
        }
    }

    pub fn len(&self) -> usize {
        self.crops.len()
    }

    pub fn is_empty(&self) -> bool {
        self.crops.is_empty()
    }

    pub fn clear(&mut self) {
        self.crops.clear();
    }

    /// The second ending at `end_us` as 25 crops, one per 40 ms slot: the
    /// newest crop inside each slot, the slots ending at `end_us`; a slot
    /// with none takes the crop nearest its end. `None` with more than
    /// [`MOST_MISSING_FRAMES`] empty slots.
    pub fn second(&self, end_us: u64) -> Option<Vec<u8>> {
        self.second_missing(end_us, MOST_MISSING_FRAMES)
    }

    /// [`Ring::second`], with `most_missing` empty slots allowed (a read of
    /// one frame in `every` leaves the others' slots empty by design).
    pub fn second_missing(&self, end_us: u64, most_missing: usize) -> Option<Vec<u8>> {
        let start = end_us.checked_sub(WINDOW_US)?;
        let inside: Vec<&(u64, Vec<u8>)> = self
            .crops
            .iter()
            .filter(|(at, _)| *at > start && *at <= end_us)
            .collect();
        if inside.is_empty() {
            return None;
        }
        let mut missing = 0;
        let mut out = Vec::with_capacity(FRAMES * SIDE * SIDE);
        for slot in 0..FRAMES as u64 {
            let (low, high) = (start + slot * FRAME_US, start + (slot + 1) * FRAME_US);
            let chosen = match inside.iter().rev().find(|(at, _)| *at > low && *at <= high) {
                Some(crop) => crop,
                None => {
                    missing += 1;
                    inside
                        .iter()
                        .min_by_key(|(at, _)| at.abs_diff(high))
                        .expect("not empty")
                }
            };
            out.extend_from_slice(&chosen.1);
        }
        (missing <= most_missing).then_some(out)
    }
}

/// One record from the voice's MFCC socket (the contract §2): when its
/// first window began (CLOCK_MONOTONIC µs), the line's request id, and its
/// frames, 13 MFCCs each, 10 ms apart.
#[derive(Clone, Debug, PartialEq)]
pub struct MfccRecord {
    pub at_us: u64,
    pub line: u32,
    pub frames: Vec<[f32; MFCC]>,
}

/// Most frames a record may carry: the contract sends 10 at a time.
pub const MOST_RECORD_FRAMES: usize = 100;

/// The whole records at the front of `buffer`, taken out of it; a part
/// record stays for the next read. A record that can't be one (too many
/// frames) is an error: the stream is out of step.
pub fn take_records(buffer: &mut Vec<u8>) -> Result<Vec<MfccRecord>, String> {
    let mut records = Vec::new();
    let mut at = 0;
    loop {
        let head = 8 + 4 + 2;
        if buffer.len() < at + head {
            break;
        }
        let b = &buffer[at..];
        let at_us = u64::from_le_bytes(b[..8].try_into().expect("8"));
        let line = u32::from_le_bytes(b[8..12].try_into().expect("4"));
        let n = u16::from_le_bytes(b[12..14].try_into().expect("2")) as usize;
        if n == 0 || n > MOST_RECORD_FRAMES {
            return Err(format!("a record of {n} frames"));
        }
        let size = head + n * MFCC * 4;
        if b.len() < size {
            break;
        }
        let frames = b[head..size]
            .chunks_exact(MFCC * 4)
            .map(|frame| {
                let mut values = [0.0f32; MFCC];
                for (value, four) in values.iter_mut().zip(frame.chunks_exact(4)) {
                    *value = f32::from_le_bytes([four[0], four[1], four[2], four[3]]);
                }
                values
            })
            .collect();
        records.push(MfccRecord {
            at_us,
            line,
            frames,
        });
        at += size;
    }
    buffer.drain(..at);
    Ok(records)
}

/// The voice's MFCC frames by time, the last [`RING_US`], in memory only.
#[derive(Debug, Default)]
pub struct Sound {
    frames: VecDeque<(u64, [f32; MFCC])>,
}

impl Sound {
    pub fn push(&mut self, record: &MfccRecord) {
        for (index, frame) in record.frames.iter().enumerate() {
            let at = record.at_us + index as u64 * MFCC_FRAME_US;
            if self.frames.back().is_none_or(|(last, _)| at > *last) {
                self.frames.push_back((at, *frame));
            }
        }
        let newest = self.frames.back().map_or(0, |(at, _)| *at);
        while self
            .frames
            .front()
            .is_some_and(|(at, _)| newest.saturating_sub(*at) > RING_US)
        {
            self.frames.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.frames.clear();
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// The 100 frames of the second starting at `start_us`, cepstrum-major
    /// (13 x 100), each slot the frame starting nearest it within half a
    /// frame; a slot with none takes the nearest. `None` with more than
    /// [`MOST_MISSING_MFCC`] empty slots.
    pub fn second(&self, start_us: u64) -> Option<Vec<f32>> {
        let end = start_us + WINDOW_US;
        let inside: Vec<&(u64, [f32; MFCC])> = self
            .frames
            .iter()
            .filter(|(at, _)| *at + MFCC_FRAME_US > start_us && *at < end)
            .collect();
        if inside.is_empty() {
            return None;
        }
        let mut missing = 0;
        let mut out = vec![0.0f32; MFCC * MFCC_FRAMES];
        for slot in 0..MFCC_FRAMES {
            let at = start_us + slot as u64 * MFCC_FRAME_US;
            let nearest = inside
                .iter()
                .min_by_key(|(frame_at, _)| frame_at.abs_diff(at))
                .expect("not empty");
            if nearest.0.abs_diff(at) > MFCC_FRAME_US / 2 {
                missing += 1;
            }
            for (cep, value) in nearest.1.iter().enumerate() {
                out[cep * MFCC_FRAMES + slot] = *value;
            }
        }
        (missing <= MOST_MISSING_MFCC).then_some(out)
    }
}

/// Connects to the voice's MFCC socket (a stream: each record carries its
/// own length).
pub fn connect_mfcc(socket: &Path) -> std::io::Result<UnixStream> {
    UnixStream::connect(socket)
}

/// Reads the voice's MFCCs into `sound` for as long as the eyes run: one
/// connection at a time, again a second after it ends or fails, said in the
/// journal the first time each way only.
pub fn spawn_sound_reader(socket: PathBuf, sound: Arc<Mutex<Sound>>, counts: Arc<Mutex<Counts>>) {
    let _ = std::thread::Builder::new()
        .name("asd-sound".to_owned())
        .spawn(move || {
            let mut said_missing = false;
            loop {
                match connect_mfcc(&socket) {
                    Ok(mut stream) => {
                        said_missing = false;
                        eprintln!("lamp-eyes: {ENVIRONMENT}: the voice's MFCCs connected at {}", socket.display());
                        let mut buffer = Vec::new();
                        let mut chunk = vec![0u8; 16 * 1024];
                        loop {
                            match stream.read(&mut chunk) {
                                Ok(0) | Err(_) => break,
                                Ok(read) => {
                                    buffer.extend_from_slice(&chunk[..read]);
                                    match take_records(&mut buffer) {
                                        Ok(records) => {
                                            let mut sound = sound.lock().expect("sound");
                                            for record in &records {
                                                sound.push(record);
                                            }
                                            counts.lock().expect("counts").mfcc_records += records.len() as u64;
                                        }
                                        Err(why) => {
                                            eprintln!("lamp-eyes: {ENVIRONMENT}: the voice's MFCCs out of step ({why}); reconnecting");
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                        // The line's sound is not kept past its connection.
                        sound.lock().expect("sound").clear();
                    }
                    Err(error) => {
                        if !said_missing {
                            eprintln!(
                                "lamp-eyes: {ENVIRONMENT}: no MFCCs from the voice at {} ({error}): LAMP_EYES_SPEAKING_HEARD's reading until they come",
                                socket.display()
                            );
                            said_missing = true;
                        }
                    }
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        });
}

// ---------------------------------------------------------------------------
// The worker: crops each frame, reads each face's second.

/// One camera frame while a line is heard, with the last look's near faces.
#[derive(Clone, Debug)]
pub struct Job {
    /// The frame's capture time, CLOCK_MONOTONIC µs.
    pub at_us: u64,
    /// As the camera made it (MJPEG).
    pub jpeg: Vec<u8>,
    /// Each near face's passing id and box, in the frame's pixels.
    pub faces: Vec<(u32, FaceBox)>,
    /// Whether these boxes are a look's made since the last frame offered
    /// (otherwise the last look's, held).
    pub look: bool,
}

/// One face's last read second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    pub yes: bool,
    /// The second's frames over [`ASD_BAR`], as a share.
    pub share: f32,
    /// When the second ended.
    pub at_us: u64,
}

/// Each face's last [`Verdict`], shared with the speaking read.
#[derive(Debug, Default)]
pub struct Verdicts {
    by_face: Mutex<HashMap<u32, Verdict>>,
}

impl Verdicts {
    pub fn set(&self, id: u32, verdict: Verdict) {
        let mut by_face = self.by_face.lock().expect("verdicts");
        by_face.retain(|_, v| verdict.at_us.saturating_sub(v.at_us) <= FORGET_US);
        by_face.insert(id, verdict);
    }

    /// Face `id`'s verdict, if it is fresh at `now_us` ([`FRESH_US`]).
    pub fn of(&self, id: u32, now_us: u64) -> Option<Verdict> {
        self.by_face
            .lock()
            .expect("verdicts")
            .get(&id)
            .copied()
            .filter(|v| now_us.saturating_sub(v.at_us) <= FRESH_US && v.at_us <= now_us + FRESH_US)
    }
}

/// What the read did, for the journal's line a minute.
#[derive(Clone, Debug, Default)]
pub struct Counts {
    pub frames: u64,
    pub dropped: u64,
    pub crops: u64,
    pub seconds: u64,
    pub yes: u64,
    pub no_sound: u64,
    pub few_frames: u64,
    pub npu_failed: u64,
    pub undecoded: u64,
    pub mfcc_records: u64,
    pub decode_us: u64,
    pub ask_us: u64,
}

impl Counts {
    /// The minute's line, numbers only.
    pub fn line(&self) -> String {
        format!(
            "{ENVIRONMENT}, last minute: {} frames cropped ({} dropped, {} undecoded, {:.1} ms a decode and crop), {} seconds read ({} yes), fell back for no sound {}, too few frames {}, the NPU {}; {} MFCC records",
            self.frames,
            self.dropped,
            self.undecoded,
            if self.frames > 0 {
                self.decode_us as f64 / self.frames as f64 / 1000.0
            } else {
                0.0
            },
            self.seconds,
            self.yes,
            self.no_sound,
            self.few_frames,
            self.npu_failed,
            self.mfcc_records,
        )
    }
}

/// One face's state in the worker.
#[derive(Debug, Default)]
struct Face {
    ring: Ring,
    /// When its next second is due to be read.
    due_us: Option<u64>,
    last_us: u64,
    /// The raw centres of its last cropped frames, newest last: the past
    /// half of its median.
    past: VecDeque<(f64, f64, f64)>,
    /// Its box at the last look already cropped, and when.
    last_look: Option<(u64, (f64, f64, f64))>,
    /// Its last read second's frame scores, by that second's end.
    last_read: Option<(u64, Vec<f32>)>,
}

/// A read second's frame scores, each the mean with the previous read's
/// score of the same frame where the two seconds overlap (a half-second
/// hop reads most frames twice).
pub fn merged(previous: Option<&(u64, Vec<f32>)>, end_us: u64, scores: &[f32]) -> Vec<f32> {
    let Some((previous_end, previous_scores)) = previous else {
        return scores.to_vec();
    };
    let n = scores.len() as u64;
    scores
        .iter()
        .enumerate()
        .map(|(k, score)| {
            let at = end_us.saturating_sub((n - 1 - k as u64) * FRAME_US);
            if at > *previous_end || previous_end - at >= n * FRAME_US {
                return *score;
            }
            let back = ((previous_end - at + FRAME_US / 2) / FRAME_US) as usize;
            match previous_scores.len().checked_sub(1 + back) {
                Some(j) => (score + previous_scores[j]) / 2.0,
                None => *score,
            }
        })
        .collect()
}

/// How the read smooths a face's box and how often it reads a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Smoothing {
    /// Frames waited before a frame is cropped ([`LOOKAHEAD_FRAMES`]); 0
    /// reads the past only, over [`SMOOTHING`] boxes.
    pub lookahead: usize,
    /// Between two looks, the box moves in a straight line from the one to
    /// the other instead of holding the first (needs `lookahead`).
    pub interpolate: bool,
    /// A face's next second is read this long after its last while it is
    /// the only near face; with two, a second ([`WINDOW_US`]), so the NPU's
    /// visual asks (about 0.28 s each) stay under its time.
    pub hop_us: u64,
    /// One frame in this many is decoded and cropped (1: all 25 a second;
    /// 2: 12.5, each crop standing for two of the second's 25 slots).
    pub every: usize,
}

impl Default for Smoothing {
    fn default() -> Self {
        Self {
            lookahead: LOOKAHEAD_FRAMES,
            interpolate: true,
            hop_us: HOP_US,
            every: 1,
        }
    }
}

/// A frame waiting for the frames after it.
struct Pending {
    at_us: u64,
    width: usize,
    height: usize,
    grey: Vec<u8>,
    origin: (usize, usize),
    frame: (usize, usize),
    faces: Vec<(u32, FaceBox)>,
    look: bool,
}

/// A box as its crop's half size and centre.
fn raw(face: &FaceBox) -> (f64, f64, f64) {
    (
        f64::from((face.y2 - face.y1).max(face.x2 - face.x1)) / 2.0,
        f64::from(face.y1 + face.y2) / 2.0,
        f64::from(face.x1 + face.x2) / 2.0,
    )
}

/// A box at `at_us` on the straight line from one look's box to the next
/// one's; `None` outside the span between them.
pub fn between(
    from: (u64, (f64, f64, f64)),
    to: (u64, (f64, f64, f64)),
    at_us: u64,
) -> Option<(f64, f64, f64)> {
    let ((from_us, a), (to_us, b)) = (from, to);
    if to_us <= from_us || at_us <= from_us || at_us >= to_us {
        return None;
    }
    let t = (at_us - from_us) as f64 / (to_us - from_us) as f64;
    Some((
        a.0 + (b.0 - a.0) * t,
        a.1 + (b.1 - a.1) * t,
        a.2 + (b.2 - a.2) * t,
    ))
}

fn centre_of(boxes: &[(f64, f64, f64)]) -> Centre {
    Centre {
        s: median(boxes.iter().map(|b| b.0)),
        y: median(boxes.iter().map(|b| b.1)),
        x: median(boxes.iter().map(|b| b.2)),
    }
}

/// The encoders' two asks: lamp-npu's, or in a replay, the Mac's.
pub trait Encoders: Send {
    fn visual(&mut self, crops: &[f32]) -> Result<Vec<f32>, Failure>;
    fn audio(&mut self, mfcc: &[f32]) -> Result<Vec<f32>, Failure>;
}

/// lamp-npu's faces socket, each op through its own breaker.
pub struct Npu {
    pub socket: PathBuf,
    pub visual_breaker: Breaker,
    pub audio_breaker: Breaker,
}

impl Npu {
    pub fn new(socket: PathBuf) -> Self {
        Self {
            socket,
            visual_breaker: Breaker::new("asd_visual"),
            audio_breaker: Breaker::new("asd_audio"),
        }
    }
}

fn through<T>(
    breaker: &mut Breaker,
    ask: impl FnOnce() -> Result<T, Failure>,
) -> Result<T, Failure> {
    if !breaker.allows(Instant::now()) {
        return Err(Failure::Open);
    }
    let answer = ask();
    if let Some(said) = breaker.answered(answer.as_ref().err(), Instant::now()) {
        eprintln!("lamp-eyes: {said}");
    }
    answer
}

impl Encoders for Npu {
    fn visual(&mut self, crops: &[f32]) -> Result<Vec<f32>, Failure> {
        let socket = self.socket.clone();
        through(&mut self.visual_breaker, || {
            npu::asd::ask_visual(&socket, crops, npu::asd::WAIT).map(|e| e.numbers)
        })
    }

    fn audio(&mut self, mfcc: &[f32]) -> Result<Vec<f32>, Failure> {
        let socket = self.socket.clone();
        through(&mut self.audio_breaker, || {
            npu::asd::ask_audio(&socket, mfcc, npu::asd::WAIT).map(|e| e.numbers)
        })
    }
}

/// A second's frame scores as its verdict: `yes` when at least half are
/// over [`ASD_BAR`].
pub fn verdict(scores: &[f32], at_us: u64) -> Verdict {
    let over = scores.iter().filter(|score| **score > ASD_BAR).count();
    let share = over as f32 / scores.len().max(1) as f32;
    Verdict {
        yes: 2 * over >= scores.len() && !scores.is_empty(),
        share,
        at_us,
    }
}

/// The read's state, apart from the threads: what a job does, so a replay
/// can run the same code.
pub struct Reader<E: Encoders> {
    pub head: Head,
    pub encoders: E,
    faces: HashMap<u32, Face>,
    pub verdicts: Arc<Verdicts>,
    pub counts: Arc<Mutex<Counts>>,
    /// The audio embeddings of the last second asked, by its start: one ask
    /// serves every face read over the same second.
    audio_cache: Option<(u64, Vec<f32>)>,
    smoothing: Smoothing,
    /// Frames waiting for the [`Smoothing::lookahead`] frames after them.
    pending: VecDeque<Pending>,
    /// Frames offered, for [`Smoothing::every`].
    offered: u64,
}

impl<E: Encoders> Reader<E> {
    pub fn new(
        head: Head,
        encoders: E,
        verdicts: Arc<Verdicts>,
        counts: Arc<Mutex<Counts>>,
    ) -> Self {
        Self {
            head,
            encoders,
            faces: HashMap::new(),
            verdicts,
            counts,
            audio_cache: None,
            smoothing: Smoothing::default(),
            pending: VecDeque::new(),
            offered: 0,
        }
    }

    /// The same read with another [`Smoothing`] (a replay's experiments).
    pub fn with_smoothing(mut self, smoothing: Smoothing) -> Self {
        self.smoothing = smoothing;
        self
    }

    /// One frame's grey (or a region of it at `origin`) with its faces and
    /// whether they are a fresh look's. It waits for the
    /// [`Smoothing::lookahead`] frames after it; each frame that has them is
    /// cropped, and each face whose second is due is read with `sound`.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        at_us: u64,
        grey: &Grey,
        origin: (usize, usize),
        frame: (usize, usize),
        faces: &[(u32, FaceBox)],
        look: bool,
        sound: &Sound,
    ) -> Vec<(u32, Verdict, Vec<f32>)> {
        self.offered += 1;
        if self.smoothing.every > 1
            && !(self.offered - 1).is_multiple_of(self.smoothing.every as u64)
        {
            return Vec::new();
        }
        self.pending.push_back(Pending {
            at_us,
            width: grey.width,
            height: grey.height,
            grey: grey.bytes.to_vec(),
            origin,
            frame,
            faces: faces.to_vec(),
            look,
        });
        let mut read = Vec::new();
        while self.pending.len() > self.smoothing.lookahead {
            let next = self.pending.pop_front().expect("not empty");
            read.extend(self.crop_and_read(next, sound));
        }
        read
    }

    /// A face's raw box at `at_us` between its last look and the next one
    /// among the waiting frames, on the straight line between them.
    fn moved(&self, id: u32, at_us: u64, held: (f64, f64, f64)) -> (f64, f64, f64) {
        let Some((from_us, from)) = self.faces.get(&id).and_then(|face| face.last_look) else {
            return held;
        };
        let next = self.pending.iter().find_map(|later| {
            later
                .look
                .then(|| later.faces.iter().find(|(other, _)| *other == id))
                .flatten()
                .map(|(_, face_box)| (later.at_us, raw(face_box)))
        });
        let Some(to) = next else {
            return held;
        };
        between((from_us, from), to, at_us).unwrap_or(held)
    }

    fn crop_and_read(&mut self, this: Pending, sound: &Sound) -> Vec<(u32, Verdict, Vec<f32>)> {
        let at_us = this.at_us;
        self.faces
            .retain(|_, face| at_us.saturating_sub(face.last_us) <= FORGET_US);
        let grey = Grey {
            width: this.width,
            height: this.height,
            bytes: &this.grey,
        };
        let mut read = Vec::new();
        for (id, face_box) in &this.faces {
            let mut now = raw(face_box);
            if this.look {
                // A fresh look is its own box.
            } else if self.smoothing.interpolate {
                now = self.moved(*id, at_us, now);
            }
            // The median's window: the past's, this one and the waiting
            // frames' held boxes (as many after as before when it can).
            let lookahead = self.smoothing.lookahead;
            let after: Vec<(f64, f64, f64)> = self
                .pending
                .iter()
                .take(lookahead)
                .filter_map(|later| {
                    later
                        .faces
                        .iter()
                        .find(|(other, _)| other == id)
                        .map(|(_, b)| raw(b))
                })
                .collect();
            let face = self.faces.entry(*id).or_default();
            face.last_us = at_us;
            let before_keep = if lookahead == 0 {
                SMOOTHING - 1
            } else {
                lookahead
            };
            let mut window: Vec<(f64, f64, f64)> = face.past.iter().copied().collect();
            window.push(now);
            window.extend(after);
            let centre = centre_of(&window);
            face.past.push_back(now);
            while face.past.len() > before_keep {
                face.past.pop_front();
            }
            if this.look {
                face.last_look = Some((at_us, raw(face_box)));
            }
            if let Some(crop) = crop(&grey, this.origin, this.frame, centre) {
                face.ring.push(at_us, crop);
                self.counts.lock().expect("counts").crops += 1;
            }
            let hop = if this.faces.len() > 1 {
                WINDOW_US
            } else {
                self.smoothing.hop_us
            };
            let due = *face.due_us.get_or_insert(at_us + WINDOW_US);
            if at_us < due {
                continue;
            }
            face.due_us = Some(at_us + hop);
            let every = self.smoothing.every.max(1);
            let most_missing = MOST_MISSING_FRAMES + FRAMES - FRAMES.div_ceil(every);
            let Some(crops) = face.ring.second_missing(at_us, most_missing) else {
                self.counts.lock().expect("counts").few_frames += 1;
                continue;
            };
            let start = at_us - WINDOW_US;
            let Some(mfcc) = sound.second(start) else {
                self.counts.lock().expect("counts").no_sound += 1;
                continue;
            };
            let began = Instant::now();
            let audio = match &self.audio_cache {
                Some((cached, embeddings)) if *cached == start => Ok(embeddings.clone()),
                _ => self.encoders.audio(&mfcc),
            };
            let visual = audio
                .as_ref()
                .ok()
                .map(|_| self.encoders.visual(&normalise(&crops)));
            let took = began.elapsed().as_micros() as u64;
            let (Ok(audio), Some(Ok(visual))) = (audio, visual) else {
                self.counts.lock().expect("counts").npu_failed += 1;
                continue;
            };
            self.audio_cache = Some((start, audio.clone()));
            let Ok(scores) = self.head.scores(&audio, &visual) else {
                self.counts.lock().expect("counts").npu_failed += 1;
                continue;
            };
            let v = verdict(&merged(face.last_read.as_ref(), at_us, &scores), at_us);
            face.last_read = Some((at_us, scores.clone()));
            {
                let mut counts = self.counts.lock().expect("counts");
                counts.seconds += 1;
                counts.ask_us += took;
                if v.yes {
                    counts.yes += 1;
                }
            }
            self.verdicts.set(*id, v);
            read.push((*id, v, scores));
        }
        read
    }

    /// Faces' crops are dropped, and frames still waiting: the line ended.
    pub fn line_over(&mut self) {
        self.faces.clear();
        self.pending.clear();
        self.audio_cache = None;
    }
}

/// The read's handle in the eyes' look loop: frames offered while a line is
/// heard go to its worker thread; the verdicts come back through
/// [`Asd::verdicts`].
pub struct Asd {
    sender: mpsc::SyncSender<Job>,
    pub verdicts: Arc<Verdicts>,
    pub counts: Arc<Mutex<Counts>>,
    reported_at: Instant,
}

impl Asd {
    /// Starts the worker and the MFCC reader: lamp-npu's faces socket at
    /// `faces_socket`, the voice's MFCCs at `mfcc_socket`.
    pub fn start(head: Head, faces_socket: PathBuf, mfcc_socket: PathBuf) -> std::io::Result<Self> {
        let verdicts = Arc::new(Verdicts::default());
        let counts = Arc::new(Mutex::new(Counts::default()));
        let sound = Arc::new(Mutex::new(Sound::default()));
        spawn_sound_reader(mfcc_socket, sound.clone(), counts.clone());
        let (sender, jobs) = mpsc::sync_channel::<Job>(QUEUE);
        let mut reader = Reader::new(
            head,
            Npu::new(faces_socket),
            verdicts.clone(),
            counts.clone(),
        );
        let worker_counts = counts.clone();
        std::thread::Builder::new()
            .name("asd".to_owned())
            .spawn(move || {
                let mut last_at = 0u64;
                loop {
                    let job = match jobs.recv_timeout(Duration::from_micros(RING_US)) {
                        Ok(job) => job,
                        // No frame for the ring's span (the line over, the
                        // camera closed): every crop and sound frame goes.
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            reader.line_over();
                            sound.lock().expect("sound").clear();
                            continue;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    };
                    // A gap longer than the ring: the line ended between.
                    if job.at_us.saturating_sub(last_at) > RING_US {
                        reader.line_over();
                    }
                    last_at = job.at_us;
                    let began = Instant::now();
                    let Some(decoded) = decode_for_faces(&job.jpeg, &job.faces) else {
                        worker_counts.lock().expect("counts").undecoded += 1;
                        continue;
                    };
                    let picture = Grey {
                        width: decoded.width,
                        height: decoded.height,
                        bytes: &decoded.bytes,
                    };
                    {
                        let mut counts = worker_counts.lock().expect("counts");
                        counts.frames += 1;
                        counts.decode_us += began.elapsed().as_micros() as u64;
                    }
                    let heard = sound.lock().expect("sound");
                    reader.frame(
                        job.at_us,
                        &picture,
                        decoded.origin,
                        decoded.frame,
                        &job.faces,
                        job.look,
                        &heard,
                    );
                }
            })?;
        Ok(Self {
            sender,
            verdicts,
            counts,
            reported_at: Instant::now(),
        })
    }

    /// Offers one frame; never waits: a frame the worker has no room for is
    /// dropped and counted.
    pub fn offer(&self, job: Job) {
        if self.sender.try_send(job).is_err() {
            self.counts.lock().expect("counts").dropped += 1;
        }
    }

    /// The minute's line, once a minute, numbers only; the counts start
    /// again.
    pub fn report(&mut self, now: Instant) -> Option<String> {
        if now.duration_since(self.reported_at) < Duration::from_secs(60) {
            return None;
        }
        self.reported_at = now;
        let mut counts = self.counts.lock().expect("counts");
        let line = counts.line();
        *counts = Counts::default();
        Some(line)
    }
}

pub mod replay;

#[cfg(test)]
mod tests;
