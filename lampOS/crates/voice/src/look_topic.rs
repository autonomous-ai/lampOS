//! Take a look's picture from `camera/image` (#10152, the product owner's
//! rule: one program, the eyes, owns the camera and says each frame on
//! `camera/image`, and every other program takes its pictures from that
//! topic and no other way). Always so since #10242: there is no switch, and
//! the voice never asks the eyes for a still (`{"look_full":ID}`) and reads
//! neither their sight file nor their full look's file for a look.
//!
//! As the lamp says it will look, [`TopicLook::ask`] starts the wait for
//! the head ([`lamp_msgs::head_settle`], the eyes' own rule, read from
//! `body/joint_states` with every frame that comes, 25 a second at the
//! camera's one rate, and every 50 ms without one), and the first
//! `camera/image` frame captured after the head settled is the look's
//! picture: the camera's own frame (1280 by 960 MJPEG on the product), as
//! it is when it fits a full look's bytes, and shrunk to fit when it does
//! not ([`fit`]), marked with the ask's id as the eyes marked a still
//! ([`tagged`]) and kept in the voice's own file ([`STILL_FILE`]), which the
//! provider worker reads. Every rule after that is the look's as before:
//! the coordinator waits for the still with its own id at most
//! `sight::STILL_WAIT`, a look without it says the eye was shut, and the
//! worker takes the still only within `sight::FULL_FRESH` of its capture
//! (the file's time is set to it) and of a full look's size.
//!
//! The voice subscribes to `camera/image` (as
//! [`ImageRef::LOOK_SUBSCRIBER`]) only while a look waits for its frame:
//! the eyes then keep their camera as it is, as they did while their own
//! still was asked for (`lamp_eyes::full_look::look_listens`). The first
//! frame comes within about 200 ms of the ask (the eyes find a new
//! subscriber at their next rescan, and the subscription reads the topic's
//! kept frame meanwhile), well within the "Let me look." said meanwhile.
//!
//! A frame is taken only if its message is the eyes' (source `eyes`, the
//! file [`EYES_IMAGE`]) and not expired; captured after the ask, after the
//! head settled, and after the camera was last permitted; no older than
//! [`FRESH`] when it is handled (a stale frame is refused); and if the file
//! it names is a regular file, not a link, a whole JPEG (a start and an end
//! of image) whose header says the width and height its message says, and
//! still the frame its message named (written no later than the message
//! was said; [`WRITTEN_BY_US`]). Its capture time is the message's own, on this boot's
//! `CLOCK_MONOTONIC` ([`Said::captured_us`]), as the ask's, the head's
//! settling and the permission's are, so a time server stepping the wall
//! clock moves none of these. How old a reading of the head is, is judged
//! as the bus judges a stamp ([`reading_age_ms`]): by the monotonic clock
//! when its header says it is this boot's, else by the wall clock, which is
//! all the body's `body/joint_states` carry today: a step of the wall clock
//! then makes a reading look older (the head is waited for, at most
//! [`head_settle::SETTLE_AT_MOST_US`]) or newer for as long as the step. A
//! frame that fails any of these is passed over and the
//! next one tried, until [`head_settle::GIVE_UP_US`] after the ask: then
//! there is no still, and the look says the eye was shut, never "Let me
//! look." and then silence. That time is looked at before a frame is taken
//! and again under the keeper's lock just before the still is written
//! ([`Keeper::take`], [`Keeper::keep`]), not only at the thread's turn: a
//! frame handled after it, or one taken before it and shrunk past it,
//! writes nothing, so no still comes for a look given up while the
//! coordinator still waits. A frame is never refused for its size alone.
//!
//! The camera's permission is the eyes' (`EyesLink::permit`): the moment the
//! voice tells the eyes no (a mute, a privacy close, a ridden gap), any
//! look waiting for a frame is dropped and the still is removed, as the
//! eyes removed theirs when the camera closed. The still is removed
//! [`KEPT`] after it was kept, at the keeper's start and end (and the
//! voice's unit removes it after any stop, a kill included).
//!
//! What it costs in privacy: to read [`EYES_IMAGE`] the product's
//! `lamp-voice.service` does not hide the eyes' image folder, as every
//! other part's unit but the eyes' and lamp-seen's does
//! (`InaccessiblePaths=-/run/lampos-eyes-image`, #10303). The voice runs as
//! root, so its whole unit, its workers included, can read every frame the
//! eyes write while the camera is open; only this thread reads one, and it
//! subscribes only while a look waits.
use lamp_bus::{Bus, Header, Now, StampClock, Subscriber};
use lamp_msgs::{
    ImageRef, JointState,
    head_settle::{self, Head, Wanted},
};
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime},
};
use zune_jpeg::{
    JpegDecoder,
    zune_core::{colorspace::ColorSpace, options::DecoderOptions},
};

/// The voice's own still: in its runtime folder (`RuntimeDirectory=
/// lampos-voice`, 0700, memory), where the provider worker reads a full
/// look's still (`--eyes-look PATH --eyes-look-full`).
pub const STILL_FILE: &str = "/run/lampos-voice/look.jpg";
/// The one file a `camera/image` message may name for the voice to read:
/// the eyes' (`lamp_eyes::camera_image::PATH`, which a test holds this
/// to), in a folder of its own since #10303. Every product unit that runs
/// as a part hides that folder (`InaccessiblePaths=`, as `lampos` or
/// `lampos-memory`) but the three that read the camera: the eyes', which
/// write it, lamp-seen's and the voice's, which read it (lamp-update's
/// install test holds them, and a test here holds the voice's unit to not
/// hiding it: under the hide the file is never there, and every look would
/// go without its picture).
pub const EYES_IMAGE: &str = "/run/lampos-eyes-image/camera.jpg";

/// The folder that stands for `/run` on a simulated lamp, read in a
/// `sim-paths` build only (lamp-sim names it, `lamp_sim::eyes::RUN`): a
/// laptop has no `/run`, and the virtual lamp's container runs the voice as
/// a user who can't make `/run/lampos-voice`. [`STILL_FILE`] and
/// [`EYES_IMAGE`] are then that folder's `lampos-voice/look.jpg` and
/// `lampos-eyes-image/camera.jpg`, where lamp-sim's stand-in eyes write
/// the `camera/image` frame. A product build never takes it (as lamp-tasks'
/// `sim-paths` and `LAMP_SIM_OPENCLAW_TOKEN`): set there, the journal says
/// once at start that it is ignored, as a `sim-paths` build says a folder
/// it refuses ([`say_sim_run`]).
pub const SIM_RUN_ENVIRONMENT: &str = "LAMP_SIM_RUN_DIR";

/// Where this voice keeps its still: [`STILL_FILE`], or in a `sim-paths`
/// build under the simulated lamp's `/run` ([`SIM_RUN_ENVIRONMENT`]).
pub fn still_file() -> PathBuf {
    resolved(STILL_FILE)
}

/// The one file a `camera/image` message may name for this voice:
/// [`EYES_IMAGE`], or in a `sim-paths` build under the simulated lamp's
/// `/run` ([`SIM_RUN_ENVIRONMENT`]).
pub fn eyes_image() -> PathBuf {
    resolved(EYES_IMAGE)
}

/// A product path as it is: the lamp's own `/run`.
#[cfg(not(feature = "sim-paths"))]
fn resolved(path: &str) -> PathBuf {
    PathBuf::from(path)
}

/// A product path under the folder [`SIM_RUN_ENVIRONMENT`] names
/// ([`sim_resolved`]).
#[cfg(feature = "sim-paths")]
fn resolved(path: &str) -> PathBuf {
    sim_resolved(std::env::var_os(SIM_RUN_ENVIRONMENT).as_deref(), path)
}

/// `path`, a product path under `/run`, with `root` in place of `/run`,
/// when `root` is an absolute path and the path there is one the worker
/// takes (`sight::usable`); otherwise as it is.
#[cfg(any(test, feature = "sim-paths"))]
fn sim_resolved(root: Option<&std::ffi::OsStr>, path: &str) -> PathBuf {
    root.and_then(|root| sim_taken(root, path))
        .unwrap_or_else(|| PathBuf::from(path))
}

/// `path` under `root` in place of `/run`, if `root` is taken for it.
#[cfg(any(test, feature = "sim-paths"))]
fn sim_taken(root: &std::ffi::OsStr, path: &str) -> Option<PathBuf> {
    Some(Path::new(root))
        .filter(|root| root.is_absolute())
        .map(|root| root.join(path.strip_prefix("/run/").unwrap_or(path)))
        .filter(|at| crate::sight::usable(at))
}

/// The journal's line at the keeper's start in a `sim-paths` build when
/// [`SIM_RUN_ENVIRONMENT`] names a folder refused for the still or the
/// image (relative, with `..`, or making a path longer than the worker
/// takes): the folder, quoted, and the paths then used. None when both are
/// under it.
#[cfg(any(test, feature = "sim-paths"))]
fn sim_refused_line(root: &std::ffi::OsStr) -> Option<String> {
    let (still, image) = (sim_taken(root, STILL_FILE), sim_taken(root, EYES_IMAGE));
    if still.is_some() && image.is_some() {
        return None;
    }
    Some(format!(
        "lamp-voice: {SIM_RUN_ENVIRONMENT} {:?} refused (an absolute folder, no .., \
         its paths at most 200 bytes): the still is {}, the image {}",
        Path::new(root),
        still.unwrap_or_else(|| PathBuf::from(STILL_FILE)).display(),
        image.unwrap_or_else(|| PathBuf::from(EYES_IMAGE)).display()
    ))
}

/// The journal's line at the keeper's start in a build without `sim-paths`
/// (every product build) when [`SIM_RUN_ENVIRONMENT`] is set: it is
/// ignored, and the product's paths are used. Only such a build holds it,
/// as only a `sim-paths` build holds [`sim_refused_line`]'s (what tells
/// the two apart in a binary: the product's names the variable too).
#[cfg(any(test, not(feature = "sim-paths")))]
fn sim_ignored_line() -> String {
    format!(
        "lamp-voice: {SIM_RUN_ENVIRONMENT} is ignored: this build has no sim paths, \
         the still is {STILL_FILE}, the image {EYES_IMAGE}"
    )
}

/// Said once, at the keeper's start: a [`SIM_RUN_ENVIRONMENT`] this voice
/// does not take ([`sim_refused_line`]).
#[cfg(feature = "sim-paths")]
fn say_sim_run() {
    if let Some(line) = std::env::var_os(SIM_RUN_ENVIRONMENT)
        .as_deref()
        .and_then(sim_refused_line)
    {
        eprintln!("{line}");
    }
}

/// Said once, at the keeper's start: [`SIM_RUN_ENVIRONMENT`] set for a
/// build that never reads it ([`sim_ignored_line`]).
#[cfg(not(feature = "sim-paths"))]
fn say_sim_run() {
    if std::env::var_os(SIM_RUN_ENVIRONMENT).is_some() {
        eprintln!("{}", sim_ignored_line());
    }
}

/// The eyes' name on the bus (`lamp_eyes::bus_out::SOURCE`).
pub const EYES_SOURCE: &str = "eyes";
/// A frame captured longer ago than this when it is handled is stale.
pub const FRESH: Duration = Duration::from_secs(1);
/// The still is removed this long after it was kept: as long as the worker
/// takes it for (`sight::FULL_FRESH`), as the eyes keep theirs.
pub const KEPT: Duration = crate::sight::FULL_FRESH;
/// The most bytes of the still with its id: what a full look's still may be
/// (`lamp_gemini::MAX_LOOK_IMAGE_BYTES`, 184 KiB).
pub const MOST_BYTES: usize = lamp_gemini::MAX_LOOK_IMAGE_BYTES;
/// What the id adds to a frame, at most.
pub const TAG_BYTES: usize = 64;
/// The most bytes of a frame read, before it is shrunk to fit: any the
/// camera can give (`lamp_camera::MAX_FRAME_BYTES`).
pub const MOST_READ: usize = lamp_camera::MAX_FRAME_BYTES;
/// How much later than its message's wall time (`at_unix_ms`, whole
/// milliseconds) a frame's file may have been written: that millisecond's
/// rest. The eyes write the file, rename it into place and only then say
/// it, every frame the camera makes at its one rate (25 a second since
/// #10314), so their next frame is usually 40 ms later. Two frames the
/// eyes read in one turn are written and said a moment apart (#10314 says
/// both): the file may then hold the second within the first's
/// millisecond, and it is taken under the first's message. That is a frame
/// captured later than the message says, never an earlier one, so it is
/// still captured after the head settled.
pub const WRITTEN_BY_US: u64 = 1_000;
/// The longest the thread waits for a frame before it looks at the rest.
/// What the body says of the head is read at every pass while a look waits:
/// with each frame as it comes (40 ms apart at the camera's one rate,
/// #10314) and every `WAIT` without one. A gate of 50 ms since the last
/// read, as the eyes keep, would read every other frame, 80 ms apart, and
/// see the head settle up to a frame later.
const WAIT: Duration = Duration::from_millis(50);
/// The longest the thread sleeps with no look waiting: a kept still's
/// time is looked at this often.
const IDLE: Duration = Duration::from_millis(250);
/// The qualities a frame too large is encoded at, best first, as the eyes
/// make a still (`lamp_eyes::full_look`).
const QUALITIES: [u8; 4] = [85, 75, 65, 50];
/// The largest side a frame is decoded at.
const MOST_SIDE: usize = 4_096;

/// The frame with the id of the ask it was taken for, as a JPEG comment
/// right after the start of the image: `lamp-look ID`, as the eyes mark a
/// still (`lamp_eyes::full_look::tagged`), so `sight::still_id` reads it.
pub fn tagged(jpeg: &[u8], id: u64) -> Vec<u8> {
    let text = format!("lamp-look {id}");
    let length = (text.len() + 2) as u16;
    let mut out = Vec::with_capacity(jpeg.len() + text.len() + 4);
    out.extend_from_slice(&jpeg[..2.min(jpeg.len())]);
    out.extend_from_slice(&[0xff, 0xfe]);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(text.as_bytes());
    out.extend_from_slice(jpeg.get(2..).unwrap_or_default());
    out
}

/// A JPEG's width and height from its frame header (a SOF segment), looked
/// for up to the start of its scan; none without one or with no pixels.
pub fn jpeg_size(jpeg: &[u8]) -> Option<(u32, u32)> {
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
            return (width > 0 && height > 0).then_some((width, height));
        }
        if marker == 0xda {
            return None;
        }
        at += 2 + usize::from(u16::from_be_bytes([high, low]));
    }
    None
}

/// Whether `jpeg` begins with a start of image and ends with an end of
/// image, as every frame the eyes keep does (`lamp_eyes::kept::whole_jpeg`).
pub fn whole_jpeg(jpeg: &[u8]) -> bool {
    jpeg.len() >= 4 && jpeg.starts_with(&[0xff, 0xd8]) && jpeg.ends_with(&[0xff, 0xd9])
}

/// The frame as it is when it fits in `most` bytes; otherwise decoded,
/// encoded again at the best of [`QUALITIES`] that fits, and shrunk by a
/// quarter at a time until one does, as the eyes make a still fit
/// (`lamp_eyes::full_look::encode_within`). Its width and height with it.
pub fn fit(frame: &[u8], most: usize) -> Result<(Vec<u8>, (u32, u32)), String> {
    let size = jpeg_size(frame).ok_or("a frame with no size")?;
    if frame.len() <= most {
        return Ok((frame.to_vec(), size));
    }
    let options = DecoderOptions::default()
        .set_max_width(MOST_SIDE)
        .set_max_height(MOST_SIDE)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(frame, options);
    let rgb = decoder
        .decode()
        .map_err(|error| format!("it does not decode: {error:?}"))?;
    let (width, height) = decoder.dimensions().ok_or("a frame with no size")?;
    if rgb.len() != width * height * 3 {
        return Err("it does not decode to its size".into());
    }
    let (mut rgb, mut size) = (rgb, (width, height));
    let lowest = QUALITIES[QUALITIES.len() - 1];
    loop {
        // The lowest quality first: a size it does not fit at is shrunk at
        // once, not encoded four times.
        let least = encode(&rgb, size, lowest)?;
        if least.len() <= most {
            for quality in &QUALITIES[..QUALITIES.len() - 1] {
                let out = encode(&rgb, size, *quality)?;
                if out.len() <= most {
                    return Ok((out, (size.0 as u32, size.1 as u32)));
                }
            }
            return Ok((least, (size.0 as u32, size.1 as u32)));
        }
        if size.0.max(size.1) <= 160 {
            return Err("no size fits".into());
        }
        (rgb, size) = shrink(&rgb, size, size.0.max(size.1) * 3 / 4);
    }
}

/// Red, green and blue bytes as a JPEG at `quality`.
fn encode(rgb: &[u8], (across, down): (usize, usize), quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, quality)
        .encode(
            rgb,
            across as u16,
            down as u16,
            jpeg_encoder::ColorType::Rgb,
        )
        .map(|()| out)
        .map_err(|error| format!("encoding: {error}"))
}

/// Red, green and blue bytes shrunk so that the longer side is at most
/// `longest`, each pixel the average of those it covers, as the eyes shrink
/// a still (`lamp_eyes::full_look::shrink`). Never enlarged.
fn shrink(
    rgb: &[u8],
    (width, height): (usize, usize),
    longest: usize,
) -> (Vec<u8>, (usize, usize)) {
    let scale = (width.max(height) as f64 / longest.max(1) as f64).max(1.0);
    let to = (
        ((width as f64 / scale).round() as usize).clamp(1, width),
        ((height as f64 / scale).round() as usize).clamp(1, height),
    );
    let span = |at: usize, of: usize, into: usize| {
        let first = at * of / into;
        (first, ((at + 1) * of / into).max(first + 1).min(of))
    };
    let mut out = Vec::with_capacity(to.0 * to.1 * 3);
    for y in 0..to.1 {
        let (top, bottom) = span(y, height, to.1);
        for x in 0..to.0 {
            let (left, right) = span(x, width, to.0);
            let mut sum = [0u32; 3];
            for row in top..bottom {
                for pixel in
                    rgb[(row * width + left) * 3..(row * width + right) * 3].chunks_exact(3)
                {
                    for channel in 0..3 {
                        sum[channel] += u32::from(pixel[channel]);
                    }
                }
            }
            let count = ((bottom - top) * (right - left)) as u32;
            out.extend(sum.map(|total| ((total + count / 2) / count) as u8));
        }
    }
    (out, to)
}

/// The wall clock in microseconds since 1970.
fn unix_us() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_micros() as u64)
}

/// A `camera/image` message as it came: its frame, who said it and when.
#[derive(Clone, Copy, Debug)]
pub struct Said<'a> {
    pub image: &'a ImageRef,
    /// The publisher's name.
    pub source: &'a str,
    /// When the eyes said it, by their `CLOCK_MONOTONIC`, in microseconds.
    pub at_us: u64,
    /// The same moment by their wall clock, in milliseconds since 1970.
    pub at_unix_ms: u64,
}

impl Said<'_> {
    /// The frame's capture on this boot's `CLOCK_MONOTONIC`: when the eyes
    /// said it (`at_us`) less how long before that it was captured by their
    /// own wall clock (`at_unix_ms` less `stamp`, read within the same
    /// moment, so a step of the wall clock between two frames moves
    /// nothing), within the millisecond `at_unix_ms` is cut to. The bus root
    /// is memory, emptied at boot, so `at_us` is this boot's clock (a header
    /// of another boot has expired, and is passed over before this).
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
}

/// One look waiting for its frame.
#[derive(Debug)]
struct Asked {
    id: u64,
    /// When it was asked, monotonic.
    asked_us: u64,
    wanted: Wanted,
    /// Frames passed over since the head settled, and why the last was.
    passed: u32,
    why: &'static str,
}

/// What became of a frame offered to [`Keeper::frame`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offered {
    /// No look is waiting (none asked, its still kept, or given up at
    /// [`head_settle::GIVE_UP_US`]), or the camera is not permitted.
    NotWanted,
    /// Captured before the head settled, the ask, or the permission.
    Early,
    /// Passed over, the next one tried: why.
    Refused(&'static str),
    /// Kept as the look's still.
    Kept,
}

/// A frame taken for a look, not yet kept: read under the keeper's lock,
/// shrunk to fit outside it ([`fit`]), and kept under it again only if the
/// same look still waits under the same permission.
#[derive(Debug)]
pub struct Taken {
    id: u64,
    generation: u64,
    frame: Vec<u8>,
    size: (u32, u32),
    captured_us: u64,
    waited_us: u64,
    asked_us: u64,
    passed: u32,
    /// The frame was shrunk to fit, from its bytes, in so many ms.
    shrunk: Option<(usize, u64)>,
}

impl Taken {
    /// [`fit`] for the still with its id: as it is when it fits, else
    /// shrunk. A frame that can't be made to fit is refused, why with it.
    pub fn fitted(mut self) -> Result<Self, &'static str> {
        let most = MOST_BYTES - TAG_BYTES;
        if self.frame.len() <= most {
            return Ok(self);
        }
        let started = Instant::now();
        let (frame, size) = fit(&self.frame, most).map_err(|_| "too large, and not shrunk")?;
        self.shrunk = Some((self.frame.len(), started.elapsed().as_millis() as u64));
        (self.frame, self.size) = (frame, size);
        Ok(self)
    }
}

/// The look's side: the ask, the head, the frame, the still.
#[derive(Debug)]
pub struct Keeper {
    still: PathBuf,
    image: PathBuf,
    asked: Option<Asked>,
    /// Since when the camera has been permitted, monotonic; none while it
    /// is not.
    allowed_since_us: Option<u64>,
    /// One more at each ask and each no: a frame taken under another is
    /// never kept.
    generation: u64,
    /// When the still was kept, to remove it [`KEPT`] after.
    kept_at: Option<Instant>,
}

impl Keeper {
    /// The still kept at `still`, read from frames that name `image`. Any
    /// still left there by a voice before this one is removed.
    pub fn new(still: PathBuf, image: PathBuf) -> Self {
        let keeper = Self {
            still,
            image,
            asked: None,
            allowed_since_us: None,
            generation: 0,
            kept_at: None,
        };
        keeper.remove();
        keeper
    }

    /// Whether a look waits for its frame.
    pub fn waiting(&self) -> bool {
        self.asked.is_some()
    }

    /// The lamp said it will look, at `now_us` (monotonic): the look's
    /// still is the first frame after the head settles, marked `id`. A look
    /// still waiting is replaced, as the eyes replace one.
    pub fn ask(&mut self, id: u64, now_us: u64) {
        self.generation += 1;
        self.asked = Some(Asked {
            id,
            asked_us: now_us,
            wanted: Wanted::new(now_us),
            passed: 0,
            why: "",
        });
    }

    /// The camera's permission, as the eyes are told it, at `now_us`
    /// (monotonic). A no drops the look waiting and removes the still at
    /// once.
    pub fn permit(&mut self, allowed: bool, now_us: u64) {
        if allowed {
            self.allowed_since_us.get_or_insert(now_us);
        } else {
            self.allowed_since_us = None;
            self.generation += 1;
            if let Some(asked) = self.asked.take() {
                eprintln!(
                    "lamp-voice: the look asked as {} is dropped: the camera is not permitted",
                    asked.id
                );
            }
            self.remove();
        }
    }

    /// What the body says of the head now.
    pub fn body(&mut self, head: Head, now_us: u64) {
        if let Some(asked) = self.asked.as_mut() {
            asked.wanted.body(head, now_us, 0);
        }
    }

    /// A `camera/image` message, not expired, handled at `now_us`
    /// (monotonic): taken, shrunk if it must be, and kept, or why not. All
    /// three under one hold of the keeper; the thread takes and keeps under
    /// its lock and shrinks outside it.
    pub fn frame(&mut self, said: &Said, now_us: u64, now_unix_us: u64) -> Offered {
        match self.take(said, now_us) {
            Err(offered) => offered,
            Ok(taken) => match taken.fitted() {
                Ok(taken) => self.keep(taken, now_us, now_unix_us),
                Err(why) => self.refuse(why),
            },
        }
    }

    /// The frame `said` names, read, if it is the one the look waiting
    /// takes; or what became of it. A look past its time is given up first
    /// ([`Self::given_up`]): no frame is taken for it.
    pub fn take(&mut self, said: &Said, now_us: u64) -> Result<Taken, Offered> {
        if self.given_up(now_us) {
            return Err(Offered::NotWanted);
        }
        let Some(allowed_since) = self.allowed_since_us else {
            return Err(Offered::NotWanted);
        };
        let Some(asked) = self.asked.as_ref() else {
            return Err(Offered::NotWanted);
        };
        let Some(waited_us) = asked.wanted.waited_us() else {
            return Err(Offered::Early);
        };
        let settled_us = asked.asked_us.saturating_add(waited_us);
        let captured_us = said.captured_us();
        if captured_us < settled_us.max(allowed_since) {
            return Err(Offered::Early);
        }
        let (id, asked_us, passed) = (asked.id, asked.asked_us, asked.passed);
        match self.read(said, captured_us, now_us) {
            Err(why) => Err(self.refuse(why)),
            Ok(frame) => Ok(Taken {
                id,
                generation: self.generation,
                frame,
                size: (said.image.width, said.image.height),
                captured_us,
                waited_us,
                asked_us,
                passed,
                shrunk: None,
            }),
        }
    }

    /// Passed over: counted with its why, and the next frame tried.
    fn refuse(&mut self, why: &'static str) -> Offered {
        if let Some(asked) = self.asked.as_mut() {
            asked.passed += 1;
            asked.why = why;
        }
        Offered::Refused(why)
    }

    /// The taken frame kept as the look's still, if the same look still
    /// waits under the same permission and within its time: `now_us` is
    /// read under the keeper's lock, so a frame shrunk past
    /// [`head_settle::GIVE_UP_US`] gives the look up and writes nothing.
    pub fn keep(&mut self, taken: Taken, now_us: u64, now_unix_us: u64) -> Offered {
        if self.given_up(now_us)
            || self.generation != taken.generation
            || self.allowed_since_us.is_none()
            || self.asked.as_ref().is_none_or(|asked| asked.id != taken.id)
        {
            return Offered::NotWanted;
        }
        let still = tagged(&taken.frame, taken.id);
        // Its time the capture's, on the wall clock now.
        let age_us = now_us.saturating_sub(taken.captured_us);
        match self.write(&still, now_unix_us.saturating_sub(age_us)) {
            Ok(()) => {
                self.asked = None;
                self.kept_at = Some(Instant::now());
                eprintln!(
                    "lamp-voice: a look's picture from {}: {} by {}, {} bytes{}, the head waited for {} ms, captured {} ms after the ask and {} ms old when kept{}",
                    ImageRef::TOPIC,
                    taken.size.0,
                    taken.size.1,
                    still.len(),
                    match taken.shrunk {
                        Some((from, ms)) => format!(", shrunk from {from} bytes in {ms} ms"),
                        None => String::new(),
                    },
                    taken.waited_us / 1_000,
                    taken.captured_us.saturating_sub(taken.asked_us) / 1_000,
                    age_us / 1_000,
                    match taken.passed {
                        0 => String::new(),
                        passed => format!(", {passed} passed over first"),
                    },
                );
                Offered::Kept
            }
            Err(error) => {
                eprintln!(
                    "lamp-voice: a look's picture from {} is not kept: {error}",
                    ImageRef::TOPIC
                );
                self.remove();
                self.refuse("the still could not be kept")
            }
        }
    }

    /// The frame's bytes, if its message and file are what a look takes.
    fn read(&self, said: &Said, captured_us: u64, now_us: u64) -> Result<Vec<u8>, &'static str> {
        let image = said.image;
        if said.source != EYES_SOURCE || image.check().is_err() || image.encoding != "jpeg" {
            return Err("not the eyes' frame");
        }
        if Path::new(&image.path) != self.image {
            return Err("not the eyes' file");
        }
        if now_us.saturating_sub(captured_us) > FRESH.as_micros() as u64 {
            return Err("stale");
        }
        // Never through a link, never waiting on a file that is not one.
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(
                (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
            )
            .open(&self.image)
            .map_err(|_| "no file")?;
        let about = file.metadata().map_err(|_| "no file")?;
        if !about.is_file() {
            return Err("not a file");
        }
        if about.len() > MOST_READ as u64 {
            return Err("larger than any frame");
        }
        // Still the frame its message named: one renamed over it since is
        // the next frame, taken with its own message.
        let written_us = about
            .modified()
            .ok()
            .and_then(|at| at.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map_or(0, |since| since.as_micros() as u64);
        if written_us > said.at_unix_ms.saturating_mul(1_000) + WRITTEN_BY_US {
            return Err("replaced");
        }
        let mut frame = Vec::with_capacity(about.len() as usize);
        file.take(MOST_READ as u64 + 1)
            .read_to_end(&mut frame)
            .map_err(|_| "no file")?;
        if frame.len() > MOST_READ {
            return Err("larger than any frame");
        }
        if !whole_jpeg(&frame) {
            return Err("not whole");
        }
        if jpeg_size(&frame) != Some((image.width, image.height)) {
            return Err("not the size its message says");
        }
        Ok(frame)
    }

    /// The still in place: written beside the file, 0600, its time
    /// `captured_unix_us`, and renamed over it.
    fn write(&self, still: &[u8], captured_unix_us: u64) -> io::Result<()> {
        let beside = self.beside();
        let written = (|| {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
                .open(&beside)?;
            file.write_all(still)?;
            file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_micros(captured_unix_us))?;
            drop(file);
            fs::rename(&beside, &self.still)
        })();
        if written.is_err() {
            let _ = fs::remove_file(&beside);
        }
        written
    }

    fn beside(&self) -> PathBuf {
        beside(&self.still)
    }

    /// The still and anything beside it, gone.
    fn remove(&self) {
        remove(&self.still);
    }

    /// At every turn: a look whose frame has not come in time is given up
    /// ([`Self::given_up`]), and a still kept [`KEPT`] ago is removed.
    pub fn tick(&mut self, now_us: u64) {
        self.given_up(now_us);
        if self.kept_at.is_some_and(|at| at.elapsed() >= KEPT) {
            self.kept_at = None;
            self.remove();
        }
    }

    /// The look waiting given up, said once, when its frame has not been
    /// kept within [`head_settle::GIVE_UP_US`] of its ask at `now_us`
    /// (monotonic): looked at at every turn, before a frame is taken and
    /// just before the still is written. Whether it was.
    fn given_up(&mut self, now_us: u64) -> bool {
        if let Some(asked) = self.asked.as_ref()
            && asked.wanted.given_up(now_us)
        {
            eprintln!(
                "lamp-voice: no look's picture from {} for the ask {}: no frame in time ({}; {} passed over{})",
                ImageRef::TOPIC,
                asked.id,
                match asked.wanted.waited_us() {
                    Some(waited) => format!("the head settled after {} ms", waited / 1_000),
                    None => "the head never settled".to_owned(),
                },
                asked.passed,
                if asked.why.is_empty() {
                    String::new()
                } else {
                    format!(", the last {}", asked.why)
                },
            );
            self.asked = None;
            return true;
        }
        false
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.remove();
    }
}

/// The file the still is written to before it is renamed into place.
fn beside(still: &Path) -> PathBuf {
    let mut beside = still.to_path_buf().into_os_string();
    beside.push(".new");
    PathBuf::from(beside)
}

/// `still` and anything beside it, gone: a still a voice before this one
/// left (a kill leaves it; the unit's stop removes it too).
pub fn remove(still: &Path) {
    let _ = fs::remove_file(still);
    let _ = fs::remove_file(beside(still));
}

/// The keeper and the thread's wake-up: an ask, or the end.
type Shared = (Mutex<Keeper>, Condvar);

/// The keeper on a thread of its own: told the asks and the camera's
/// permission by the coordinator (`EyesLink`), it reads the head and, while
/// a look waits, the frames itself.
pub struct TopicLook {
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl TopicLook {
    /// On the lamp's bus (`LAMP_BUS_ROOT`), keeping the still in
    /// [`STILL_FILE`] from the eyes' [`EYES_IMAGE`] ([`still_file`] and
    /// [`eyes_image`]). None, said once, when the bus can't be used: a look
    /// then has no still and says the eye was shut. A still left by a voice
    /// before is removed either way ([`Self::started`]). A
    /// [`SIM_RUN_ENVIRONMENT`] not taken is said once first ([`say_sim_run`]).
    pub fn from_environment() -> Option<Self> {
        say_sim_run();
        Self::started(Bus::from_environment, still_file(), eyes_image())
    }

    /// [`Self::from_environment`]'s start: any still left at `still` removed
    /// before the bus is opened (`bus`), so whether or not it can be; then
    /// the keeper's thread on it, keeping the still at `still` from frames
    /// that name `image`, or none, said once, when the bus can't be used.
    fn started(
        bus: impl FnOnce() -> io::Result<Bus>,
        still: PathBuf,
        image: PathBuf,
    ) -> Option<Self> {
        remove(&still);
        match bus().and_then(|bus| Self::start(bus, still.clone(), image)) {
            Ok(look) => {
                eprintln!(
                    "lamp-voice: a look's picture is the first {} frame after the head settles, kept in {}",
                    ImageRef::TOPIC,
                    still.display()
                );
                Some(look)
            }
            Err(error) => {
                eprintln!(
                    "lamp-voice: {} can't be read ({error}): a look has no picture",
                    ImageRef::TOPIC
                );
                None
            }
        }
    }

    /// The keeper's thread on `bus`.
    pub fn start(bus: Bus, still: PathBuf, image: PathBuf) -> io::Result<Self> {
        let shared = Arc::new((Mutex::new(Keeper::new(still, image)), Condvar::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::Builder::new()
            .name("look-topic".into())
            .spawn({
                let (shared, stop) = (shared.clone(), stop.clone());
                move || run(&bus, &shared, &stop)
            })?;
        Ok(Self {
            shared,
            stop,
            thread: Some(thread),
        })
    }

    /// The lamp said it will look: [`Keeper::ask`], and the thread woken.
    pub fn ask(&self, id: u64) {
        if let Ok(mut keeper) = self.shared.0.lock() {
            keeper.ask(id, lamp_ipc::monotonic_us());
        }
        self.shared.1.notify_one();
    }

    /// The camera's permission as the eyes are told it: [`Keeper::permit`].
    pub fn permit(&self, allowed: bool) {
        if let Ok(mut keeper) = self.shared.0.lock() {
            keeper.permit(allowed, lamp_ipc::monotonic_us());
        }
    }
}

impl Drop for TopicLook {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.shared.1.notify_one();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The thread. With no look waiting it is not subscribed and sleeps until
/// an ask, looking at a kept still's time every [`IDLE`]. While one waits
/// it is subscribed (as [`ImageRef::LOOK_SUBSCRIBER`]) and takes each frame
/// as it comes, or looks at the rest every [`WAIT`] with none; the head is
/// read at each of these passes, before the frame is judged, and outside
/// the keeper's lock. A frame too large is shrunk outside the lock too, so
/// the coordinator never waits on either.
fn run(bus: &Bus, shared: &Shared, stop: &AtomicBool) {
    let (keeper, woken) = shared;
    let mut images: Option<Subscriber> = None;
    let mut told = false;
    while !stop.load(Ordering::Relaxed) {
        let Ok(mut held) = keeper.lock() else {
            return;
        };
        if !held.waiting() {
            // The subscription goes with the look: the eyes may reopen
            // their camera again.
            images = None;
            held.tick(lamp_ipc::monotonic_us());
            let Ok((mut held, _)) = woken.wait_timeout(held, IDLE) else {
                return;
            };
            held.tick(lamp_ipc::monotonic_us());
            continue;
        }
        drop(held);
        if images.is_none() {
            match bus.subscribe_typed(ImageRef::TOPIC, ImageRef::LOOK_SUBSCRIBER, ImageRef::TYPE) {
                Ok(subscriber) => images = Some(subscriber),
                Err(error) => {
                    if !std::mem::replace(&mut told, true) {
                        eprintln!(
                            "lamp-voice: {} could not be subscribed to: {error}",
                            ImageRef::TOPIC
                        );
                    }
                }
            }
        }
        let message = match images.as_mut().map(|images| images.recv(WAIT)) {
            Some(Ok(message)) => message,
            Some(Err(error)) => {
                if !std::mem::replace(&mut told, true) {
                    eprintln!("lamp-voice: {} could not be read: {error}", ImageRef::TOPIC);
                }
                std::thread::sleep(WAIT);
                None
            }
            None => {
                std::thread::sleep(WAIT);
                None
            }
        };
        let image = message
            .as_ref()
            .filter(|message| !message.expired)
            .and_then(|message| Some((message, message.parse::<ImageRef>().ok()?)));
        // The head now, read before this frame is judged: a frame captured
        // before the reading that finds the head settled is never the
        // look's, so the still is the next one, at most a frame later.
        let head = head_now(bus);
        let Ok(mut held) = keeper.lock() else {
            return;
        };
        let now_us = lamp_ipc::monotonic_us();
        held.body(head, now_us);
        let taken = image.as_ref().map(|(message, image)| {
            let said = Said {
                image,
                source: &message.header.source,
                at_us: message.header.at_us,
                at_unix_ms: message.header.at_unix_ms,
            };
            held.take(&said, now_us)
        });
        if let Some(Ok(taken)) = taken {
            drop(held);
            let fitted = taken.fitted();
            let Ok(mut held) = keeper.lock() else {
                return;
            };
            match fitted {
                Ok(taken) => {
                    held.keep(taken, lamp_ipc::monotonic_us(), unix_us());
                }
                Err(why) => {
                    held.refuse(why);
                }
            }
            held.tick(lamp_ipc::monotonic_us());
            continue;
        }
        held.tick(now_us);
    }
}

/// What the body says of the head now, as the eyes read it for a still:
/// absent with no reading, an expired one or one of another boot; moving
/// when the reading is older than [`head_settle::FRESH_MS`]
/// ([`reading_age_ms`]).
fn head_now(bus: &Bus) -> Head {
    let now = Now {
        unix_ms: head_settle::unix_ms(),
        monotonic_us: lamp_ipc::monotonic_us(),
        boot_id: lamp_bus::kernel_boot_id(),
    };
    bus.latest(JointState::TOPIC)
        .ok()
        .flatten()
        .filter(|message| !message.expired)
        .and_then(|message| {
            let age_ms = reading_age_ms(&message.header, &now)?;
            let joints = message.parse::<JointState>().ok()?;
            Some(head_settle::head_of(&joints, 0, age_ms, false))
        })
        .unwrap_or(Head::Absent)
}

/// How old the message under `header` is at `now`, in milliseconds, judged
/// as the bus judges a stamp ([`Header::stamp_clock`]): by its `at_us` when
/// its `clock` says that is this boot's CLOCK_MONOTONIC, which no time
/// server moves; else by its wall clock (`at_unix_ms`), the one clock the
/// parts share when the publisher's `at_us` is its own (the body's is its
/// time since it started). None for another boot's stamp.
pub fn reading_age_ms(header: &Header, now: &Now<'_>) -> Option<u64> {
    match header.stamp_clock(now) {
        StampClock::Monotonic => Some(now.monotonic_us.saturating_sub(header.at_us) / 1_000),
        StampClock::OtherBoot => None,
        StampClock::Wall => Some(now.unix_ms.saturating_sub(header.at_unix_ms)),
    }
}

#[cfg(test)]
mod tests;
