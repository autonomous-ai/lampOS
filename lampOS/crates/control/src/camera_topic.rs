//! The camera's fast stream from `camera/image` (#10152, the product owner's
//! rule: one program, the eyes, owns the camera and says each frame on
//! `camera/image`, and every other program takes its pictures from that
//! topic and no other way). It replaced the eyes' private frames socket,
//! which reopened the camera at the size a stream asked for.
//!
//! A stream subscribes (as [`SUBSCRIBER`]) only while it runs, and its
//! subscription goes with it. A message's frame is taken only if the
//! message is the eyes' (source [`EYES_SOURCE`], the file [`FILE`] in the
//! eyes' folder, `jpeg`) and not expired; captured no longer than [`FRESH`]
//! before it is handled; and if the file it names is a regular file, not a
//! link, at most [`crate::camera::CAMERA_FRAME_MAX`] bytes, a whole JPEG (a
//! start and an end of image) whose header says the width and height its
//! message says, and still the frame its message named (written no later
//! than the message was said, [`WRITTEN_BY_US`]). These are the voice's
//! checks for a look's picture (`lamp_voice::look_topic`, #10242).
//!
//! The camera runs at one size whoever reads it (1280 by 960 on the
//! product, `lamp-eyes --full-look`). A stream that asks for `640x480`
//! gets each frame it sends halved by libjpeg-turbo ([`half`]): decoded at
//! half its size in the DCT itself (no full decode and no resampling),
//! and encoded again with the camera's own quantisation tables and
//! sampling, so the picture is the camera's quality at the size asked.
//! Only a frame that goes is halved: one the stream's `fps` passes over is
//! never read. A frame no larger than the size asked goes as it is.
use std::io::{self, Read as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use lamp_bus::{Bus, Subscriber};
use lamp_msgs::ImageRef;

/// The eyes' folder for `camera/image`'s file on the product
/// (`lamp_eyes::camera_image::PATH`'s), made by the product's tmpfiles
/// (`lampos.conf`), `lampos`'s, 0700, and hidden from every unit that does
/// not read the camera.
pub const FOLDER: &str = "/run/lampos-eyes-image";
/// The one file in it a `camera/image` message may name for a stream.
pub const FILE: &str = "camera.jpg";
/// The eyes' name on the bus (`lamp_eyes::bus_out::SOURCE`).
pub const EYES_SOURCE: &str = "eyes";
/// lamp-control's name as a subscriber of `camera/image`, while a stream
/// runs.
pub const SUBSCRIBER: &str = "control";
/// A frame captured longer ago than this when it is handled is stale.
pub const FRESH: Duration = Duration::from_secs(1);
/// How much later than its message's wall time (`at_unix_ms`, whole
/// milliseconds) a frame's file may have been written: that millisecond's
/// rest. The eyes write the file, rename it into place and only then say
/// it; a file written later is the next frame, taken with its own message.
pub const WRITTEN_BY_US: u64 = 1_000;

/// `camera/image` on the lamp's bus, its frames read only from [`FILE`] in
/// the eyes' folder.
#[derive(Clone)]
pub struct Topic {
    bus: Bus,
    file: PathBuf,
    /// The frames' files opened through this topic so far, by every stream:
    /// none while no stream runs (the PM's condition on c7688637392).
    reads: Arc<AtomicU64>,
}

impl Topic {
    /// The stream's source on `bus`, reading `folder`'s [`FILE`]: none
    /// when `folder` is not a folder this process can see, as on a lamp
    /// whose unit hides it (`InaccessiblePaths=`) or a computer with no
    /// eyes (lamp-sim's desk lamp): a stream then takes the eyes' sight
    /// file, as it did without their frames socket.
    pub fn at(bus: Bus, folder: &Path) -> Option<Self> {
        let folder = folder.to_str().filter(|_| folder.is_absolute())?;
        std::fs::read_dir(folder).ok()?;
        Some(Self {
            bus,
            file: Path::new(folder).join(FILE),
            reads: Arc::default(),
        })
    }

    /// How many times a frame's file was opened through this topic, by
    /// every stream since it was made.
    pub fn reads(&self) -> u64 {
        self.reads.load(Ordering::Relaxed)
    }

    /// The file a message must name.
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// Subscribed for one stream, until the [`Reading`] is dropped.
    pub fn subscribe(&self) -> io::Result<Reading> {
        Ok(Reading {
            subscriber: self
                .bus
                .subscribe_typed(ImageRef::TOPIC, SUBSCRIBER, ImageRef::TYPE)?,
            file: self.file.clone(),
            reads: self.reads.clone(),
        })
    }
}

/// A `camera/image` message as it came: its frame, who said it and when.
#[derive(Clone, Debug)]
pub struct Said {
    pub image: ImageRef,
    /// The publisher's name.
    pub source: String,
    /// When it was said, by the publisher's `CLOCK_MONOTONIC`, in
    /// microseconds.
    pub at_us: u64,
    /// The same moment by its wall clock, in milliseconds since 1970.
    pub at_unix_ms: u64,
}

impl Said {
    /// The frame's capture on this boot's `CLOCK_MONOTONIC`: when it was
    /// said less how long before that it was captured by the eyes' own wall
    /// clock (both read in the same moment, so a step of the wall clock
    /// moves nothing), as the voice reads it (`look_topic::Said`).
    pub fn captured_us(&self) -> u64 {
        let stamp_us = if self.image.stamp.is_finite() && self.image.stamp > 0.0 {
            (self.image.stamp * 1e6) as u64
        } else {
            0
        };
        let said_unix_us = self.at_unix_ms.saturating_mul(1_000);
        self.at_us
            .saturating_sub(said_unix_us.saturating_sub(stamp_us))
    }

    /// The capture's wall time, one value a frame: how a frame seen by two
    /// streams is counted once toward the camera's rate.
    pub fn stamp(&self) -> SystemTime {
        Duration::try_from_secs_f64(self.image.stamp)
            .ok()
            .and_then(|since| SystemTime::UNIX_EPOCH.checked_add(since))
            .unwrap_or(SystemTime::UNIX_EPOCH)
    }
}

/// One stream's subscription.
pub struct Reading {
    subscriber: Subscriber,
    file: PathBuf,
    reads: Arc<AtomicU64>,
}

impl Reading {
    /// The newest message, waiting up to `wait` for one: every message
    /// already waiting is taken, each told to `each` (one camera frame
    /// each, for the camera's rate), and only the newest is kept. Expired
    /// ones are passed over by the bus. None when none came.
    pub fn newest(
        &mut self,
        wait: Duration,
        each: &mut dyn FnMut(&Said),
    ) -> io::Result<Option<Said>> {
        let mut newest = None;
        let mut timeout = wait;
        while let Some(message) = self.subscriber.recv(timeout)? {
            timeout = Duration::ZERO;
            if message.expired {
                continue;
            }
            let Ok(image) = message.parse::<ImageRef>() else {
                continue;
            };
            let said = Said {
                image,
                source: message.header.source.clone(),
                at_us: message.header.at_us,
                at_unix_ms: message.header.at_unix_ms,
            };
            each(&said);
            newest = Some(said);
        }
        Ok(newest)
    }

    /// The frame `said` names, handled at `now_us` (monotonic), if its
    /// message and its file are what a stream takes; else why not.
    pub fn read(&self, said: &Said, now_us: u64) -> Result<Vec<u8>, &'static str> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        read(&self.file, said, now_us)
    }
}

/// [`Reading::read`] for the file `expected`.
pub fn read(expected: &Path, said: &Said, now_us: u64) -> Result<Vec<u8>, &'static str> {
    let image = &said.image;
    if said.source != EYES_SOURCE || image.check().is_err() || image.encoding != "jpeg" {
        return Err("not the eyes' frame");
    }
    if Path::new(&image.path) != expected {
        return Err("not the eyes' file");
    }
    if now_us.saturating_sub(said.captured_us()) > FRESH.as_micros() as u64 {
        return Err("stale");
    }
    let most = crate::camera::CAMERA_FRAME_MAX;
    // Never through a link, never waiting on a file that is not one.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(expected)
        .map_err(|_| "no file")?;
    let about = file.metadata().map_err(|_| "no file")?;
    if !about.is_file() {
        return Err("not a file");
    }
    if about.len() > most as u64 {
        return Err("too large");
    }
    // Still the frame its message named: one renamed over it since is the
    // next frame, taken with its own message.
    let written_us = about
        .modified()
        .ok()
        .and_then(|at| at.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_micros() as u64);
    if written_us
        > said
            .at_unix_ms
            .saturating_mul(1_000)
            .saturating_add(WRITTEN_BY_US)
    {
        return Err("replaced");
    }
    let mut frame = Vec::with_capacity(about.len() as usize);
    file.take(most as u64 + 1)
        .read_to_end(&mut frame)
        .map_err(|_| "no file")?;
    if frame.len() > most {
        return Err("too large");
    }
    if !whole_jpeg(&frame) {
        return Err("not whole");
    }
    if jpeg_size(&frame) != Some((image.width, image.height)) {
        return Err("not the size its message says");
    }
    if image.width > turbo::MOST_SIDE || image.height > turbo::MOST_SIDE || !sequential(&frame) {
        return Err("not a camera frame");
    }
    Ok(frame)
}

/// Whether `jpeg` begins with a start of image and ends with an end of
/// image, as every frame the eyes keep does.
pub fn whole_jpeg(jpeg: &[u8]) -> bool {
    jpeg.len() >= 4 && jpeg.starts_with(&[0xff, 0xd8]) && jpeg.ends_with(&[0xff, 0xd9])
}

/// A JPEG's width and height from its frame header (a SOF segment), looked
/// for up to the start of its scan; none without one or with no pixels.
pub fn jpeg_size(jpeg: &[u8]) -> Option<(u32, u32)> {
    frame_header(jpeg).map(|(_, size)| size)
}

/// Whether `jpeg`'s frame header is a baseline or extended sequential
/// Huffman one (SOF0, SOF1), as every camera frame's is: a progressive or
/// lossless file, whose decode can cost far more, is never read for a
/// stream.
pub fn sequential(jpeg: &[u8]) -> bool {
    frame_header(jpeg).is_some_and(|(marker, _)| matches!(marker, 0xc0 | 0xc1))
}

/// The frame header's marker and the width and height it says.
fn frame_header(jpeg: &[u8]) -> Option<(u8, (u32, u32))> {
    if !jpeg.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let mut at = 2usize;
    while let Some(&[0xff, marker, high, low]) = jpeg.get(at..at + 4) {
        // SOF0 to SOF15, but for DHT, JPG and DAC: precision, height, width.
        if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            let &[height_high, height_low, width_high, width_low] = jpeg.get(at + 5..at + 9)?
            else {
                return None;
            };
            let height = u32::from(u16::from_be_bytes([height_high, height_low]));
            let width = u32::from(u16::from_be_bytes([width_high, width_low]));
            return (width > 0 && height > 0).then_some((marker, (width, height)));
        }
        if marker == 0xda {
            return None;
        }
        at += 2 + usize::from(u16::from_be_bytes([high, low]));
    }
    None
}

/// The frame as a stream that asked for `asked` gets it: [`half`] once when
/// half of it is still at least the size asked (1280 by 960 for
/// `640x480`), else as it is. Its width and height with it.
pub fn for_size(
    jpeg: Vec<u8>,
    size: (u32, u32),
    asked: (u32, u32),
) -> Result<(Vec<u8>, (u32, u32)), String> {
    if size.0 / 2 >= asked.0 && size.1 / 2 >= asked.1 {
        half(&jpeg)
    } else {
        Ok((jpeg, size))
    }
}

/// `jpeg` at half its width and height: decoded at half size in the DCT
/// itself (libjpeg-turbo's scaled decode, colours left as YCbCr, no
/// fancy upsampling), and encoded again with libjpeg-turbo's baseline
/// encoder (mozjpeg's fastest profile: no trellis, no progressive, no
/// optimised Huffman tables), the camera's own quantisation tables and
/// sampling. Its width and height with it, or why it could not be.
pub fn half(jpeg: &[u8]) -> Result<(Vec<u8>, (u32, u32)), String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| turbo::half(jpeg))).map_err(|panic| {
        panic
            .downcast_ref::<String>()
            .cloned()
            .unwrap_or_else(|| "libjpeg failed".to_owned())
    })
}

// The workspace denies unsafe code; this module is the one place
// lamp-control calls C: libjpeg-turbo through mozjpeg-sys, as lamp-eyes does
// for Light-ASD's read (`lamp_eyes::asd`). Each call is libjpeg's documented
// order (create, source or destination, header or defaults, start, read or
// write scanlines, finish, destroy in the guards' drops), on buffers the
// call owns, and its errors unwind as panics that `half` catches.
#[allow(unsafe_code)]
mod turbo {
    //! libjpeg-turbo's halving, its errors as Rust panics caught at the
    //! edge, never its `exit`.
    use mozjpeg_sys::*;
    use std::os::raw::{c_int, c_uint, c_ulong};

    /// libjpeg's error exit: a panic, caught by [`super::half`].
    unsafe extern "C-unwind" fn error_exit(cinfo: &mut jpeg_common_struct) {
        let code = unsafe { (*cinfo.err).msg_code };
        std::panic::resume_unwind(Box::new(format!("libjpeg error {code}")));
    }

    /// Warnings (a corrupt frame's) are counted by libjpeg, never printed.
    unsafe extern "C-unwind" fn output_message(_cinfo: &mut jpeg_common_struct) {}

    struct Decompress(jpeg_decompress_struct);

    impl Drop for Decompress {
        fn drop(&mut self) {
            unsafe { jpeg_destroy_decompress(&mut self.0) };
        }
    }

    struct Compress(jpeg_compress_struct);

    impl Drop for Compress {
        fn drop(&mut self) {
            unsafe { jpeg_destroy_compress(&mut self.0) };
        }
    }

    /// The encoder's output: a buffer of ours ([`OUT_FIRST`] bytes, from
    /// `malloc`), which libjpeg writes into and never frees. When a frame
    /// outgrows it, libjpeg moves to a larger buffer of its own and frees
    /// only its own on each further growth; `bytes` is set to the final one
    /// by `jpeg_finish_compress` alone. So ours is freed here whatever
    /// happened, and libjpeg's only after a finish (an error after a growth,
    /// which only a failed `malloc` can make, leaks it rather than free
    /// something twice).
    struct Out {
        ours: *mut u8,
        bytes: *mut u8,
        size: c_ulong,
    }

    impl Drop for Out {
        fn drop(&mut self) {
            if !self.ours.is_null() {
                unsafe { libc::free(self.ours.cast()) };
            }
        }
    }

    /// The output buffer's first size: a halved camera frame (about 30 to
    /// 75 kB) fits it, so libjpeg needs no buffer of its own.
    const OUT_FIRST: usize = 256 * 1024;
    /// The largest side `half` decodes: none of the camera's is near it.
    pub const MOST_SIDE: u32 = 4_096;

    /// A frame's sampling and quantisation, as the encoder is to keep them.
    pub struct Keep {
        /// Each component's horizontal and vertical sampling and its table.
        pub sampling: Vec<(c_int, c_int, c_int)>,
        /// The tables by slot, in natural order.
        pub tables: Vec<(c_int, [c_uint; 64])>,
    }

    pub fn half(jpeg: &[u8]) -> (Vec<u8>, (u32, u32)) {
        // The error manager outlives the decoder, which points at it.
        let mut err = errors();
        let mut decoder = Decompress(unsafe { std::mem::zeroed() });
        let d = &mut decoder.0;
        d.common.err = &mut *err;
        unsafe {
            jpeg_create_decompress(d);
            jpeg_mem_src(d, jpeg.as_ptr(), jpeg.len() as c_ulong);
            jpeg_read_header(d, 1);
        }
        if d.image_width > MOST_SIDE || d.image_height > MOST_SIDE {
            std::panic::resume_unwind(Box::new("larger than any camera frame".to_owned()));
        }
        let colours = match d.jpeg_color_space {
            J_COLOR_SPACE::JCS_YCbCr => J_COLOR_SPACE::JCS_YCbCr,
            J_COLOR_SPACE::JCS_GRAYSCALE => J_COLOR_SPACE::JCS_GRAYSCALE,
            _ => std::panic::resume_unwind(Box::new("colours not YCbCr or grey".to_owned())),
        };
        d.out_color_space = colours;
        d.scale_num = 1;
        d.scale_denom = 2;
        d.do_fancy_upsampling = 0;
        unsafe { jpeg_start_decompress(d) };
        let (width, height) = (d.output_width, d.output_height);
        let components = d.output_components as usize;
        let stride = width as usize * components;
        let mut pixels = vec![0u8; stride * height as usize];
        while d.output_scanline < height {
            let at = d.output_scanline as usize;
            let mut rows: Vec<*mut u8> = pixels[at * stride..]
                .chunks_exact_mut(stride)
                .take(16)
                .map(<[u8]>::as_mut_ptr)
                .collect();
            let got =
                unsafe { jpeg_read_scanlines(d, rows.as_mut_ptr(), rows.len() as JDIMENSION) };
            if got == 0 {
                std::panic::resume_unwind(Box::new("the frame ended early".to_owned()));
            }
        }
        let keep = Keep {
            sampling: (0..d.num_components as usize)
                .map(|index| {
                    let from = unsafe { &*d.comp_info.add(index) };
                    (from.h_samp_factor, from.v_samp_factor, from.quant_tbl_no)
                })
                .collect(),
            tables: d
                .quant_tbl_ptrs
                .iter()
                .enumerate()
                .filter(|(_, table)| !table.is_null())
                .map(|(which, table)| {
                    (
                        which as c_int,
                        unsafe { (**table).quantval }.map(c_uint::from),
                    )
                })
                .collect(),
        };
        drop(decoder);
        let bytes = encode(&pixels, (width, height), colours, &keep);
        (bytes, (width, height))
    }

    /// libjpeg's errors as panics.
    fn errors() -> Box<jpeg_error_mgr> {
        let mut err: Box<jpeg_error_mgr> = Box::new(unsafe { std::mem::zeroed() });
        unsafe { jpeg_std_error(&mut err) };
        err.error_exit = Some(error_exit);
        err.output_message = Some(output_message);
        err
    }

    /// `pixels`, rows of `size.0` pixels of `colours` (YCbCr or grey), as a
    /// baseline JPEG with `keep`'s sampling and tables.
    pub fn encode(
        pixels: &[u8],
        (width, height): (u32, u32),
        colours: J_COLOR_SPACE,
        keep: &Keep,
    ) -> Vec<u8> {
        // The error manager and the output outlive the encoder, which points
        // at both.
        let mut err = errors();
        let ours: *mut u8 = unsafe { libc::malloc(OUT_FIRST) }.cast();
        if ours.is_null() {
            std::panic::resume_unwind(Box::new("no memory for the output".to_owned()));
        }
        let mut out = Box::new(Out {
            ours,
            bytes: ours,
            size: OUT_FIRST as c_ulong,
        });
        let components = if colours == J_COLOR_SPACE::JCS_GRAYSCALE {
            1
        } else {
            3
        };
        let stride = width as usize * components;
        if pixels.len() != stride * height as usize {
            std::panic::resume_unwind(Box::new("pixels not of the size given".to_owned()));
        }
        let mut encoder = Compress(unsafe { std::mem::zeroed() });
        let c = &mut encoder.0;
        c.common.err = &mut *err;
        unsafe {
            jpeg_create_compress(c);
            jpeg_mem_dest(c, &mut out.bytes, &mut out.size);
        }
        c.image_width = width;
        c.image_height = height;
        c.input_components = components as c_int;
        c.in_color_space = colours;
        unsafe {
            // libjpeg-turbo's own defaults: baseline, Huffman tables as
            // given, no trellis. mozjpeg's default is its slowest.
            jpeg_c_set_int_param(
                c,
                J_INT_PARAM::JINT_COMPRESS_PROFILE,
                JINT_COMPRESS_PROFILE_VALUE::JCP_FASTEST as c_int,
            );
            jpeg_set_defaults(c);
        }
        for (which, values) in &keep.tables {
            unsafe { jpeg_add_quant_table(c, *which, values.as_ptr(), 100, 1) };
        }
        for (index, (across, down, table)) in keep
            .sampling
            .iter()
            .enumerate()
            .take(c.num_components as usize)
        {
            let to = unsafe { &mut *c.comp_info.add(index) };
            to.h_samp_factor = *across;
            to.v_samp_factor = *down;
            to.quant_tbl_no = *table;
        }
        unsafe { jpeg_start_compress(c, 1) };
        let rows: Vec<*const u8> = pixels.chunks_exact(stride).map(<[u8]>::as_ptr).collect();
        while c.next_scanline < height {
            let at = c.next_scanline as usize;
            let wrote = unsafe {
                jpeg_write_scanlines(c, rows[at..].as_ptr(), (rows.len() - at) as JDIMENSION)
            };
            if wrote == 0 {
                std::panic::resume_unwind(Box::new("the encoder took no rows".to_owned()));
            }
        }
        unsafe { jpeg_finish_compress(c) };
        drop(encoder);
        let bytes = unsafe { std::slice::from_raw_parts(out.bytes, out.size as usize) }.to_vec();
        if out.bytes != out.ours {
            // libjpeg's own, after a growth: ours is freed by `Out`.
            unsafe { libc::free(out.bytes.cast()) };
        }
        bytes
    }
}

/// A YCbCr frame `width` by `height` of a smooth pattern, Y sampled 2 by 1
/// as the camera's, at libjpeg's default tables: for tests.
#[cfg(test)]
pub(crate) fn synthetic(width: u32, height: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.extend([
                ((x + y) % 256) as u8,
                64 + (x % 128) as u8,
                64 + (y % 128) as u8,
            ]);
        }
    }
    turbo::encode(
        &pixels,
        (width, height),
        mozjpeg_sys::J_COLOR_SPACE::JCS_YCbCr,
        &turbo::Keep {
            sampling: vec![(2, 1, 0), (1, 1, 1), (1, 1, 1)],
            tables: Vec::new(),
        },
    )
}

#[cfg(test)]
mod tests;
