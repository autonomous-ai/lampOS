//! `camera/jpeg`'s frame from `camera/image` (#10152, the product owner's
//! rule: one program, the eyes, owns the camera and says each frame on
//! `camera/image`, and every other program takes its pictures from that
//! topic and no other way). It replaced the eyes' private still, which the
//! bridge read before.
//!
//! At each look ([`crate::feeds`], every 200 ms while a client holds the
//! feed) the topic's kept message is read (`Bus::latest`). Its frame is taken
//! only if the message is the eyes' (source [`EYES_SOURCE`], `jpeg`) and not
//! expired; names [`FILE`] in the eyes' folder for it ([`FOLDER`] under the
//! bridge's `--run`), the two folders compared with every link in them
//! followed, so a folder reached through a link (a virtual lamp's `kit-run`,
//! macOS's `/tmp`) still matches; was captured no longer than [`FRESH`]
//! before it is handled; and if the file is a regular file, opened never
//! through a link, at most [`MOST_FRAME_BYTES`], a whole sequential JPEG
//! whose header says the width and height its message says, and still the
//! frame its message named (written no later than [`WRITTEN_BY_US`] after
//! the message was said). These are lamp-control's checks for its fast stream
//! (`lamp_control::camera_topic`) and the voice's for a look's picture.
//!
//! The camera runs at one size whoever reads it (1280 by 960 on the
//! product), and `camera/jpeg` sends each frame as the camera made it, the
//! file's own bytes: nothing here decodes or encodes a picture. A look reads
//! at most one file, the newest message's, and none for a frame sent
//! already. Scaling each frame to 320 across (libjpeg-turbo's 1/4 decode in
//! the DCT and an encode again, p50 2.2 to 2.5 ms a frame on the builders'
//! M1 Max, `docs/verification/eyes-sight-gone-20261215/`) was the first
//! design and is not done: halving each frame in lamp-control cost 41.5% of
//! a lamp core against 7.0% passed through (#10547's lamp check), about
//! 15 ms a frame, some 5 times the Mac's time. By that ratio the bridge's
//! scaling would have cost about 5 to 6 points of a lamp core at its 5
//! frames a second, an estimate, not measured on a lamp. The bridge is for
//! developers alone, so its readers take the camera's frame as it is:
//! Mirror's pane, `lamp.thumbnail` and an agent's `"picture": true` get the
//! full frame (about 104 to 136 kB on the product, where 320 across was 11
//! to 17.5 kB).
use lamp_bus::Message;
use lamp_msgs::ImageRef;
use std::{
    ffi::OsStr,
    io::Read as _,
    os::unix::fs::OpenOptionsExt as _,
    path::Path,
    time::{Duration, SystemTime},
};

/// The eyes' folder for `camera/image`'s file, under the lamp's `/run`
/// (`lamp_eyes::camera_image::PATH`'s): made by the product's tmpfiles
/// (`lampos.conf`), `lampos`'s, 0700.
pub const FOLDER: &str = "lampos-eyes-image";
/// The one file in it a `camera/image` message may name.
pub const FILE: &str = "camera.jpg";
/// The eyes' name on the bus (`lamp_eyes::bus_out::SOURCE`).
pub const EYES_SOURCE: &str = "eyes";
/// A frame captured longer ago than this when it is handled is stale, as
/// lamp-control's fast stream and the voice's look judge it.
pub const FRESH: Duration = Duration::from_secs(1);
/// How much later than its message's wall time (`at_unix_ms`, whole
/// milliseconds) a frame's file may have been written: that millisecond's
/// rest, in microseconds. The eyes write the file, rename it into place and
/// only then say it; a file written later is the next frame, taken with its
/// own message.
pub const WRITTEN_BY_US: u64 = 1_000;
/// The largest frame read: lamp-control's (`camera::CAMERA_FRAME_MAX`).
pub const MOST_FRAME_BYTES: usize = 512 * 1024;
/// The largest side of a frame read (lamp-control's
/// `camera_topic::MOST_SIDE`): none of the camera's is near it.
pub const MOST_SIDE: u32 = 4_096;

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
    /// A bus message read as `camera/image`'s; none if it is not one.
    pub fn of(message: &Message) -> Option<Self> {
        Some(Self {
            image: message.parse::<ImageRef>().ok()?,
            source: message.header.source.clone(),
            at_us: message.header.at_us,
            at_unix_ms: message.header.at_unix_ms,
        })
    }

    /// The capture's stamp in microseconds since 1970; 0 for one that is no
    /// time.
    fn stamp_us(&self) -> u64 {
        if self.image.stamp.is_finite() && self.image.stamp > 0.0 {
            (self.image.stamp * 1e6) as u64
        } else {
            0
        }
    }

    /// The frame's capture on this boot's `CLOCK_MONOTONIC`: when it was
    /// said less how long before that it was captured by the eyes' own wall
    /// clock (both read in the same moment, so a step of the wall clock
    /// moves nothing), as lamp-control and the voice read it.
    pub fn captured_us(&self) -> u64 {
        let said_unix_us = self.at_unix_ms.saturating_mul(1_000);
        self.at_us
            .saturating_sub(said_unix_us.saturating_sub(self.stamp_us()))
    }

    /// The capture's wall time in microseconds since 1970, the frame's
    /// timestamp: its stamp, never later than the message was said.
    pub fn captured_unix_us(&self) -> u64 {
        self.stamp_us().min(self.at_unix_ms.saturating_mul(1_000))
    }
}

/// The frame `said` names, handled at `now_us` (this boot's monotonic
/// clock), if its message and its file are what `camera/jpeg` takes from
/// `folder` (`RUN/lampos-eyes-image`) and it was captured within `fresh`;
/// else why not.
pub fn read(
    folder: &Path,
    said: &Said,
    now_us: u64,
    fresh: Duration,
) -> Result<Vec<u8>, &'static str> {
    let image = &said.image;
    if said.source != EYES_SOURCE || image.check().is_err() || image.encoding != "jpeg" {
        return Err("not the eyes' frame");
    }
    if now_us.saturating_sub(said.captured_us()) > fresh.as_micros() as u64 {
        return Err("stale");
    }
    // The folder as it is, every link in it followed: hidden from this
    // process (`InaccessiblePaths=`) or not there, no frame.
    let folder = folder.canonicalize().map_err(|_| "no folder")?;
    let named = Path::new(&image.path);
    let named_folder = named.parent().and_then(|parent| parent.canonicalize().ok());
    if named.file_name() != Some(OsStr::new(FILE)) || named_folder.as_ref() != Some(&folder) {
        return Err("not the eyes' file");
    }
    // Never through a link, never waiting on a file that is not one.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(folder.join(FILE))
        .map_err(|_| "no file")?;
    let about = file.metadata().map_err(|_| "no file")?;
    if !about.is_file() {
        return Err("not a file");
    }
    if about.len() > MOST_FRAME_BYTES as u64 {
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
    file.take(MOST_FRAME_BYTES as u64 + 1)
        .read_to_end(&mut frame)
        .map_err(|_| "no file")?;
    if frame.len() > MOST_FRAME_BYTES {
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
/// lossless file, whose decode can cost far more, is never read.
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

/// A JPEG `width` by `height` of a smooth pattern, baseline, as
/// lamp-control's tests make one (`camera_topic::synthetic`): for this
/// crate's tests, which have no camera.
#[cfg(test)]
pub(crate) fn test_frame(width: u32, height: u32) -> Vec<u8> {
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
