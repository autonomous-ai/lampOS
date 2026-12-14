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
//! product, `lamp-eyes --full-look`), and a stream sends each frame as the
//! camera made it, whatever `size` it asked for: nothing here decodes or
//! encodes a picture. Halving each frame to 640x480 in lamp-control was
//! tried and cost 41.5% of a core on lamp-6baf at 24 frames a second,
//! against 7.0% passed through (#10547's lamp check, 15 Dec); a smaller
//! picture is for the camera's own mode to make (lamp-vision-evals
//! `data/next-npu-topic-20261212/design-640x480.md`).
//!
//! A snapshot, and a stream with no binary frames (a server that never gave
//! the stream its sink), take the same frame, with the same checks, as the
//! camera made it too: since the eyes' sight file went (#10152) a snapshot
//! is the camera's own frame, 1280 by 960 on the product, where it was 320
//! across. A snapshot reads the topic's kept frame ([`Topic::latest`]),
//! with no subscription.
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
/// The largest side of a frame read: none of the camera's is near it.
pub const MOST_SIDE: u32 = 4_096;

/// `camera/image` on the lamp's bus, its frames read only from [`FILE`] in
/// the eyes' folder.
#[derive(Clone)]
pub struct Topic {
    bus: Bus,
    file: PathBuf,
    /// The frames' files opened through this topic so far, by every
    /// snapshot and stream: one for a snapshot whose blink the ring drew,
    /// none while no stream runs (the PM's condition on c7688637392).
    reads: Arc<AtomicU64>,
}

impl Topic {
    /// The stream's source on `bus`, reading `folder`'s [`FILE`]: none
    /// when `folder` is not a folder this process can see, as on a lamp
    /// whose unit hides it (`InaccessiblePaths=`) or a computer with no
    /// eyes: lamp-control then has no camera (#10152; it took the eyes'
    /// sight file before that file went).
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
    /// every snapshot and stream since it was made.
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

    /// The newest frame said, as the bus keeps it, for a snapshot: no
    /// subscription. None when none was said, or it has expired (the eyes'
    /// 2 s), as when the camera is closed.
    pub fn latest(&self) -> io::Result<Option<Said>> {
        let Some(message) = self.bus.latest(ImageRef::TOPIC)? else {
            return Ok(None);
        };
        if message.expired {
            return Ok(None);
        }
        Ok(message.parse::<ImageRef>().ok().map(|image| Said {
            image,
            source: message.header.source.clone(),
            at_us: message.header.at_us,
            at_unix_ms: message.header.at_unix_ms,
        }))
    }

    /// The frame `said` names, handled at `now_us` (monotonic), if its
    /// message and its file are what a stream takes ([`read`]); counted in
    /// [`Topic::reads`].
    pub fn read(&self, said: &Said, now_us: u64) -> Result<Vec<u8>, &'static str> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        read(&self.file, said, now_us)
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
    if image.width > MOST_SIDE || image.height > MOST_SIDE || !sequential(&frame) {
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

/// A JPEG `width` by `height` of a smooth pattern, baseline: for tests.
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
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, 77)
        .encode(
            &pixels,
            width as u16,
            height as u16,
            jpeg_encoder::ColorType::Rgb,
        )
        .unwrap();
    out
}

#[cfg(test)]
mod tests;
