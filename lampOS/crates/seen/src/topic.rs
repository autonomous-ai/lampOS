//! The frames from `camera/image` (#10152): with `LAMP_SEEN_FROM_TOPIC=on`,
//! `lamp-seen` takes every frame it sends from the eyes' camera topic, as the
//! product owner's rule has every program on the lamp read the camera
//! (`lamp-eyes` owns it and publishes `camera/image`; every other program
//! subscribes), and never connects to the frame link or reads its file. Off,
//! nothing here runs and the frame link is used as before.
//!
//! [`FromTopic`] is a [`Source`] for the same [`crate::frames::Taker`], so
//! every rule the frame link's frames are under holds unchanged: one request
//! at a time and only while the gate is open in that step, the frame copied
//! into the taker's one buffer and wiped once handed, the ring's mark before
//! each request and the frame captured inside its blink, activity's bursts
//! and posture's pace, and the 320x240 scale. What differs is where a frame
//! comes from:
//!
//! - **Subscribed only while the gate is open.** The taker connects on the
//!   first open step: that subscribes to `camera/image` (as
//!   [`crate::BUS_NAME`]) and keeps the moment as when the gate opened. Any
//!   close (the gate, a loss, a stop) disconnects: the subscription goes
//!   with whatever waits in it, and the request with it. Nothing is read
//!   while the gate is closed, and nothing of a frame is held here.
//! - **A request takes the newest frame said since it was made.** Each step
//!   drains what came (at most [`DRAIN`] messages, never waiting); with no
//!   request out they are passed over unread. With one out, each message is
//!   judged ([`judge`]) and the newest that passes is the frame: it must
//!   have been captured at or after the gate opened, be at most
//!   [`MAX_AGE_US`] old at the read (from the message's capture `stamp`, on
//!   the wall clock), and have been captured no earlier than the request
//!   less its `max_age_us` (the frame link's rule, by which the ring's mark
//!   keeps out a frame from before the dot lit); one newer is waited for
//!   otherwise. Its file is then read at once, so it holds that frame (the
//!   eyes rename each frame into place before they say it).
//! - **The file's checks.** Opened with `O_NOFOLLOW | O_NONBLOCK` at
//!   exactly [`PATH`], a regular file of at most [`MOST_BYTES`], and its
//!   JPEG frame header's width and height those the message said.
//! - **Refused, never fatal.** A message or file that fails a check is
//!   counted by its reason ([`Refused`]) and passed over; the journal says
//!   each reason once until a frame is taken.
//! - **The privacy close.** The frame link closed at the camera's privacy
//!   close and a frame carried its `CameraGrant`. Here: the gate's own
//!   privacy rule (`voice/privacy`) closes the subscription; a change of the
//!   lease's lineage while the gate stays open (a close and reopen between
//!   two steps) closes it too ([`Lineage`]), so nothing from before it is
//!   taken; and the file gone (the eyes remove it the moment the camera
//!   closes or its permission ends or changes) is the link lost: an error,
//!   so the taker drops everything and the sink stops.
//!
//! Each frame is handed on as a [`FrameMeta`] the sinks already read: its
//! width and height, `MJPG` (the eyes say the camera's own MJPEG, never
//! decoded or encoded), no derived copy, and its capture time on this
//! boot's `CLOCK_MONOTONIC` (`dequeue_completed_at_us`, the ring's mark's
//! clock): the read time less the frame's age by the wall clock. Its grant
//! is one this process makes once for the topic: the lineage is checked by
//! [`Lineage`] instead.
use crate::frames::{MAX_AGE_US, Source};
use crate::gate::Closed;
use lamp_bus::{Bus, Message, Subscriber};
use lamp_camera::frames::FrameMeta;
use lamp_msgs::ImageRef;
use lamp_turn_owner::{BootId, CameraGrant, Controller, MonoTime, Permission};
use std::fs::OpenOptions;
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use zeroize::Zeroize;

/// The switch: `on` exactly takes every frame from `camera/image`; anything
/// else, the frame link as before.
pub const ENVIRONMENT: &str = "LAMP_SEEN_FROM_TOPIC";

/// The only file a `camera/image` message may name: the eyes'
/// (`lamp_eyes::camera_image::PATH`).
pub const PATH: &str = "/run/lampos-eyes/camera.jpg";

/// The only publisher taken: the eyes' bus name (`lamp_eyes::bus_out::SOURCE`).
pub const SOURCE: &str = "eyes";

/// The largest file read: any frame the camera can give, as the frame link's
/// client is bounded (`lamp_camera::MAX_FRAME_BYTES`).
pub const MOST_BYTES: usize = lamp_camera::MAX_FRAME_BYTES;

/// Messages drained in one step at most.
pub const DRAIN: usize = 64;

/// The frames' camera worker, as [`FrameMeta`] names one: this process's
/// own, never compared with the eyes'.
const WORKER: [u8; 16] = *b"lamp-seen/camera";

/// Why a message or its file was passed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Said by another publisher than the eyes.
    NotEyes,
    /// The message had outlived its 2 s.
    Expired,
    /// Not an `ImageRef` that checks, or with no capture time.
    Invalid,
    /// Not `jpeg`.
    NotJpeg,
    /// Another file than [`PATH`].
    WrongPath,
    /// Captured before the gate last opened.
    BeforeOpen,
    /// Older than [`MAX_AGE_US`] when read.
    Stale,
    /// The path is a symbolic link.
    Symlink,
    /// Not a regular file.
    NotRegular,
    /// Larger than [`MOST_BYTES`].
    TooLarge,
    /// Could not be opened or read (the product unit's sandbox hides the
    /// eyes' folder: every frame is this until it is opened to it).
    Unreadable,
    /// Its JPEG header has no size, or not the message's.
    WrongSize,
}

impl Refused {
    pub const ALL: [Refused; 12] = [
        Refused::NotEyes,
        Refused::Expired,
        Refused::Invalid,
        Refused::NotJpeg,
        Refused::WrongPath,
        Refused::BeforeOpen,
        Refused::Stale,
        Refused::Symlink,
        Refused::NotRegular,
        Refused::TooLarge,
        Refused::Unreadable,
        Refused::WrongSize,
    ];

    /// A short word for the journal and `diagnostics`.
    pub fn as_str(self) -> &'static str {
        match self {
            Refused::NotEyes => "not_eyes",
            Refused::Expired => "expired",
            Refused::Invalid => "invalid",
            Refused::NotJpeg => "not_jpeg",
            Refused::WrongPath => "wrong_path",
            Refused::BeforeOpen => "before_open",
            Refused::Stale => "stale",
            Refused::Symlink => "symlink",
            Refused::NotRegular => "not_regular",
            Refused::TooLarge => "too_large",
            Refused::Unreadable => "unreadable",
            Refused::WrongSize => "wrong_size",
        }
    }

    fn index(self) -> usize {
        Refused::ALL
            .iter()
            .position(|reason| *reason == self)
            .unwrap_or(0)
    }
}

/// Saturating counts, for `diagnostics`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Frames taken and handed to the taker.
    pub taken: u64,
    /// Files found gone when a message named them: the camera closed.
    pub gone: u64,
    /// Passed over, by [`Refused::ALL`]'s order.
    pub refused: [u64; 12],
    /// The last frame taken's age when it was read.
    pub last_age_us: Option<u64>,
}

impl Counts {
    pub fn refused(&self, why: Refused) -> u64 {
        self.refused[why.index()]
    }

    pub fn refused_total(&self) -> u64 {
        self.refused
            .iter()
            .fold(0u64, |sum, count| sum.saturating_add(*count))
    }

    /// Each reason counted, `stale 2, wrong_size 1`; `none` with none.
    pub fn refused_line(&self) -> String {
        let said: Vec<String> = Refused::ALL
            .iter()
            .filter(|why| self.refused(**why) > 0)
            .map(|why| format!("{} {}", why.as_str(), self.refused(*why)))
            .collect();
        if said.is_empty() {
            "none".into()
        } else {
            said.join(", ")
        }
    }
}

/// What the journal is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    /// A reason not told since the last frame was taken.
    Refused(Refused),
    /// The first frame taken since the gate opened.
    First {
        width: u32,
        height: u32,
        bytes: usize,
        age_us: u64,
    },
    /// The file a message named was gone: the camera closed.
    Gone,
}

impl Note {
    pub fn line(&self) -> String {
        match self {
            Note::Refused(why) => format!(
                "{}: a frame passed over: {} (counted on diagnostics; said once until a frame is taken)",
                ImageRef::TOPIC,
                why.as_str()
            ),
            Note::First {
                width,
                height,
                bytes,
                age_us,
            } => format!(
                "{}: the first frame since the gate opened, {width} by {height}, {} KB, {} ms old",
                ImageRef::TOPIC,
                bytes / 1024,
                age_us / 1000
            ),
            Note::Gone => format!(
                "{}: the file is gone: the camera closed; everything dropped",
                ImageRef::TOPIC
            ),
        }
    }
}

/// The two clocks a frame is judged by: this boot's `CLOCK_MONOTONIC` and
/// the wall clock, both in microseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    pub mono_us: u64,
    pub unix_us: u64,
}

/// The clocks now.
pub fn now() -> Now {
    let mono = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    let seconds = u64::try_from(mono.tv_sec).unwrap_or(0);
    let nanos = u64::try_from(mono.tv_nsec).unwrap_or(0);
    Now {
        mono_us: seconds
            .saturating_mul(1_000_000)
            .saturating_add(nanos / 1_000),
        unix_us: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_micros() as u64),
    }
}

/// The request out: its id, when it was made (monotonic) and the oldest a
/// frame may be at it.
#[derive(Clone, Copy, Debug)]
struct Asked {
    id: u64,
    at_us: u64,
    max_age_us: u32,
}

/// The counts and what the journal is yet to be told.
#[derive(Default)]
struct Tally {
    counts: Counts,
    told: [bool; 12],
    first: bool,
    notes: Vec<Note>,
}

impl Tally {
    fn refuse(&mut self, why: Refused) {
        let at = why.index();
        self.counts.refused[at] = self.counts.refused[at].saturating_add(1);
        if !std::mem::replace(&mut self.told[at], true) {
            self.notes.push(Note::Refused(why));
        }
    }
}

/// `camera/image` as a [`Source`] of frames.
pub struct FromTopic {
    bus: Bus,
    path: String,
    most_bytes: usize,
    clock: Box<dyn FnMut() -> Now>,
    subscriber: Option<Subscriber>,
    /// When the gate last opened (the last connect), monotonic.
    opened_us: u64,
    asked: Option<Asked>,
    next_id: u64,
    /// Connects so far: the frames' capture epoch.
    epoch: u64,
    worker: BootId,
    grant: CameraGrant,
    tally: Tally,
}

impl FromTopic {
    /// The product's: [`PATH`] on `bus`, by the clocks [`now`].
    pub fn new(bus: Bus) -> io::Result<Self> {
        Self::with(bus, PATH, Box::new(now))
    }

    /// The topic on `bus`, taking only messages naming `path` exactly (tests
    /// give their own), by `clock`. Nothing is subscribed until the taker
    /// connects.
    pub fn with(bus: Bus, path: &str, clock: Box<dyn FnMut() -> Now>) -> io::Result<Self> {
        let worker = BootId::new(WORKER).map_err(|error| io::Error::other(error.to_string()))?;
        Ok(Self {
            bus,
            path: path.to_owned(),
            most_bytes: MOST_BYTES,
            clock,
            subscriber: None,
            opened_us: 0,
            asked: None,
            next_id: 0,
            epoch: 0,
            worker,
            grant: own_grant(worker)?,
            tally: Tally::default(),
        })
    }

    /// A smaller bound than [`MOST_BYTES`], for tests.
    #[cfg(test)]
    pub(crate) fn set_most_bytes(&mut self, most: usize) {
        self.most_bytes = most;
    }

    pub fn counts(&self) -> Counts {
        self.tally.counts
    }

    /// What the journal is yet to be told, oldest first.
    pub fn notes(&mut self) -> Vec<Note> {
        std::mem::take(&mut self.tally.notes)
    }

    /// The newest message drained that passes [`judge`], with its sequence;
    /// none judged while no request is out.
    fn drain(&mut self) -> io::Result<Option<(ImageRef, u64)>> {
        let Some(subscriber) = self.subscriber.as_mut() else {
            return Ok(None);
        };
        let mut newest = None;
        for _ in 0..DRAIN {
            let Some(message) = subscriber.recv(Duration::ZERO)? else {
                break;
            };
            if self.asked.is_none() {
                continue;
            }
            match judge(&message, &self.path) {
                Ok(image) => newest = Some((image, message.header.seq)),
                Err(why) => self.tally.refuse(why),
            }
        }
        let _ = subscriber.notices();
        Ok(newest)
    }
}

/// One grant of this process's own for every frame of the topic: the
/// taker's grant check then never fires here, and the lineage is
/// [`Lineage`]'s.
fn own_grant(worker: BootId) -> io::Result<CameraGrant> {
    let mut controller = Controller::new(worker, MonoTime::from_micros(0));
    let at = MonoTime::from_micros(1);
    controller
        .set_camera_permission(at, Permission::Allowed)
        .and_then(|()| controller.camera_grant(at))
        .map_err(|error| io::Error::other(error.to_string()))
}

/// A message's own checks, before its file is looked at: said by the eyes,
/// not expired, an `ImageRef` that checks with a capture time, `jpeg`, and
/// naming `path` exactly.
pub fn judge(message: &Message, path: &str) -> Result<ImageRef, Refused> {
    if message.header.source != SOURCE {
        return Err(Refused::NotEyes);
    }
    if message.expired {
        return Err(Refused::Expired);
    }
    let image: ImageRef = message.parse().map_err(|_| Refused::Invalid)?;
    if image.check().is_err() || !image.stamp.is_finite() || image.stamp <= 0.0 {
        return Err(Refused::Invalid);
    }
    if image.encoding != "jpeg" {
        return Err(Refused::NotJpeg);
    }
    if image.path != path {
        return Err(Refused::WrongPath);
    }
    Ok(image)
}

/// A capture `stamp`, seconds since 1970, in microseconds.
fn stamp_us(stamp: f64) -> u64 {
    (stamp * 1_000_000.0).round() as u64
}

/// Why a file was not read.
#[derive(Debug, PartialEq, Eq)]
enum Unread {
    /// Not there: the camera closed.
    Gone,
    Refused(Refused),
}

/// The file at `path` read whole into `jpeg`: opened without following a
/// link and without waiting, a regular file of at most `most` bytes.
fn read(path: &Path, jpeg: &mut Vec<u8>, most: usize) -> Result<(), Unread> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                Unread::Gone
            } else if rustix::io::Errno::from_io_error(&error) == Some(rustix::io::Errno::LOOP) {
                Unread::Refused(Refused::Symlink)
            } else {
                Unread::Refused(Refused::Unreadable)
            }
        })?;
    let metadata = file
        .metadata()
        .map_err(|_| Unread::Refused(Refused::Unreadable))?;
    if !metadata.file_type().is_file() {
        return Err(Unread::Refused(Refused::NotRegular));
    }
    if metadata.len() > most as u64 {
        return Err(Unread::Refused(Refused::TooLarge));
    }
    jpeg.clear();
    // Room for the whole file first, so no copy is left behind by a growing
    // buffer.
    jpeg.reserve(metadata.len() as usize);
    match file.take(most as u64 + 1).read_to_end(jpeg) {
        Err(_) => Err(Unread::Refused(Refused::Unreadable)),
        Ok(_) if jpeg.len() > most => Err(Unread::Refused(Refused::TooLarge)),
        Ok(_) => Ok(()),
    }
}

/// A JPEG's width and height from its frame header (a SOF segment), looked
/// for up to the start of its scan; none without one or with no pixels. As
/// the eyes read it (`lamp_eyes::camera_image::jpeg_size`).
pub fn jpeg_size(jpeg: &[u8]) -> Option<(u32, u32)> {
    if !jpeg.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let mut at = 2usize;
    // Segments: marker, length, contents.
    while let Some(&[0xff, marker, high, low]) = jpeg.get(at..at + 4) {
        // A frame header is SOF0 to SOF15, but for DHT, JPG and DAC: its
        // precision, then its height and width.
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

impl Source for FromTopic {
    fn connected(&self) -> bool {
        self.subscriber.is_some()
    }

    /// Subscribes, once: the gate has just opened.
    fn connect(&mut self) -> io::Result<bool> {
        if self.subscriber.is_none() {
            let opened_us = (self.clock)().mono_us;
            self.subscriber = Some(self.bus.subscribe_typed(
                ImageRef::TOPIC,
                crate::BUS_NAME,
                ImageRef::TYPE,
            )?);
            self.opened_us = opened_us;
            self.epoch = self.epoch.saturating_add(1);
            self.tally.first = false;
        }
        Ok(true)
    }

    fn outstanding(&self) -> Option<u64> {
        self.asked.map(|asked| asked.id)
    }

    fn request(&mut self, max_age_us: u32) -> io::Result<u64> {
        if self.subscriber.is_none() {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "camera/image is not subscribed",
            ));
        }
        if self.asked.is_some() {
            return Err(io::Error::other("one request at a time"));
        }
        self.next_id = self.next_id.saturating_add(1);
        self.asked = Some(Asked {
            id: self.next_id,
            at_us: (self.clock)().mono_us,
            max_age_us: max_age_us.clamp(1, MAX_AGE_US),
        });
        Ok(self.next_id)
    }

    fn poll(&mut self, jpeg: &mut Vec<u8>) -> io::Result<Option<FrameMeta>> {
        let newest = self.drain()?;
        let (Some(asked), Some((image, sequence))) = (self.asked, newest) else {
            return Ok(None);
        };
        let now = (self.clock)();
        let age_us = now.unix_us.saturating_sub(stamp_us(image.stamp));
        let captured_us = now.mono_us.saturating_sub(age_us);
        if captured_us < self.opened_us {
            self.tally.refuse(Refused::BeforeOpen);
            return Ok(None);
        }
        if age_us > u64::from(MAX_AGE_US) {
            self.tally.refuse(Refused::Stale);
            return Ok(None);
        }
        // From before the request's window (before the ring's dot lit): a
        // newer one is waited for.
        if captured_us < asked.at_us.saturating_sub(u64::from(asked.max_age_us)) {
            return Ok(None);
        }
        match read(Path::new(&self.path), jpeg, self.most_bytes) {
            Ok(()) => {}
            Err(Unread::Gone) => {
                jpeg.zeroize();
                self.tally.counts.gone = self.tally.counts.gone.saturating_add(1);
                self.tally.notes.push(Note::Gone);
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "camera/image's file is gone: the camera closed",
                ));
            }
            Err(Unread::Refused(why)) => {
                jpeg.zeroize();
                self.tally.refuse(why);
                return Ok(None);
            }
        }
        if jpeg_size(jpeg) != Some((image.width, image.height)) {
            jpeg.zeroize();
            self.tally.refuse(Refused::WrongSize);
            return Ok(None);
        }
        self.asked = None;
        let counts = &mut self.tally.counts;
        counts.taken = counts.taken.saturating_add(1);
        counts.last_age_us = Some(age_us);
        self.tally.told = [false; 12];
        if !std::mem::replace(&mut self.tally.first, true) {
            self.tally.notes.push(Note::First {
                width: image.width,
                height: image.height,
                bytes: jpeg.len(),
                age_us,
            });
        }
        Ok(Some(FrameMeta {
            request: asked.id,
            camera_worker: self.worker,
            capture_epoch: self.epoch,
            frame_sequence: sequence,
            grant: self.grant,
            source: ImageRef::TOPIC.to_owned(),
            format: *b"MJPG",
            width: image.width,
            height: image.height,
            driver_sequence: 0,
            driver_timestamp: None,
            dequeue_started_at_us: captured_us,
            dequeue_completed_at_us: captured_us,
            copied_at_us: now.mono_us,
            derived: None,
        }))
    }

    /// The subscription goes with whatever waits in it, and the request.
    fn disconnect(&mut self) {
        self.subscriber = None;
        self.asked = None;
    }
}

/// The privacy lineage frames are taken under: `voice/privacy`'s
/// controller boot and microphone generation, which changes on every
/// privacy close and reopen, a coalesced one too. A change while the gate
/// stays open (a close and reopen between two steps, which the frame link
/// saw as a new `CameraGrant`) closes the frames' gate for that step, so the
/// taker drops everything and the next open takes nothing captured before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lineage {
    kept: Option<(String, u64)>,
    changes: u64,
}

impl Lineage {
    /// The frames' gate for this step: `gate` as it is, unless it is open
    /// and the lineage `now` (the fresh lease's) is not the one kept since
    /// it opened. Open with no lineage known is closed.
    pub fn gate(
        &mut self,
        gate: Result<(), Closed>,
        now: Option<(&str, u64)>,
    ) -> Result<(), Closed> {
        if gate.is_err() {
            self.kept = None;
            return gate;
        }
        let Some((boot, generation)) = now else {
            self.kept = None;
            return Err(Closed::PrivacyUnknown);
        };
        let changed = self
            .kept
            .as_ref()
            .is_some_and(|(kept, kept_generation)| kept != boot || *kept_generation != generation);
        self.kept = Some((boot.to_owned(), generation));
        if changed {
            self.changes = self.changes.saturating_add(1);
            return Err(Closed::PrivacyClosed);
        }
        Ok(())
    }

    /// Changes seen while the gate was open.
    pub fn changes(&self) -> u64 {
        self.changes
    }
}

#[cfg(test)]
mod tests;
