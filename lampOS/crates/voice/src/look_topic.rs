//! A look's picture from `camera/image` (`LAMP_LOOK_FROM_TOPIC=on`, off
//! unless set; #10152, the product owner's rule: one program, the eyes,
//! owns the camera and says each frame on `camera/image`, and every other
//! program takes its pictures from that topic and no other way).
//!
//! Without it, a full look (#836) asks the eyes for a still
//! (`{"look_full":ID}` on their permit socket): they wait for the head to
//! settle, shrink the next frame to 1024 across and 64 KiB, mark it with the
//! ask's id and keep it in their own look file, which the voice reads. With
//! it, the voice never asks the eyes and reads neither their sight file nor
//! their look file. As the lamp says it will look, [`TopicLook::ask`] starts
//! the same wait for the head ([`lamp_msgs::head_settle`], the eyes' own
//! rule, read from `body/joint_states` twenty times a second as they read
//! it), and the first `camera/image` frame captured after the head settled
//! is the look's picture: the camera's own frame (1280 by 960 MJPEG on the
//! product), never decoded or encoded here, marked with the ask's id as the
//! eyes mark a still ([`tagged`]) and kept in the voice's own file
//! ([`STILL_FILE`]), which the provider worker reads as it read the eyes'.
//! Every rule after that is the look's as before: the coordinator waits for
//! the still with its own id at most `sight::STILL_WAIT`, a look without it
//! says the eye was shut, and the worker takes the still only within
//! `sight::FULL_FRESH` of its capture (the file's time is set to it) and of
//! a full look's size.
//!
//! A frame is taken only if its message is the eyes' (source `eyes`, the
//! file [`EYES_IMAGE`]) and not expired; captured after the ask, after the
//! head settled, and after the camera was last permitted; no older than
//! [`FRESH`] when it is handled (a stale frame is refused); and if the file
//! it names is a regular file, not a link, of at most the bytes a full look
//! may be, whose JPEG header says the width and height its message says. A
//! frame that fails any of these is passed over and the next one tried,
//! until [`head_settle::GIVE_UP_US`] after the ask: then there is no still,
//! and the look says the eye was shut, never "Let me look." and then
//! silence.
//!
//! The camera's permission is the eyes' (`EyesLink::permit`): the moment the
//! voice tells the eyes no (a mute, a privacy close, a ridden gap), any
//! look waiting for a frame is dropped and the still is removed, as the
//! eyes remove theirs when the camera closes. The still is removed
//! [`KEPT`] after it was kept, and at start and at the end.
use lamp_bus::{Bus, Subscriber};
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
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime},
};

/// `on` exactly: a look's picture from `camera/image`. Anything else, or
/// unset: off, and the eyes are asked for a still as before.
pub const ENVIRONMENT: &str = "LAMP_LOOK_FROM_TOPIC";

/// Whether [`ENVIRONMENT`] is on in this process.
pub fn on() -> bool {
    std::env::var(ENVIRONMENT).is_ok_and(|value| value == "on")
}

/// The voice's own still: in its runtime folder (`RuntimeDirectory=
/// lampos-voice`, 0700, memory), where the provider worker reads a full
/// look's still (`--eyes-look PATH --eyes-look-full`).
pub const STILL_FILE: &str = "/run/lampos-voice/look.jpg";
/// The one file a `camera/image` message may name for the voice to read:
/// the eyes' (`lamp_eyes::camera_image::PATH`).
pub const EYES_IMAGE: &str = "/run/lampos-eyes/camera.jpg";
/// The eyes' name on the bus (`lamp_eyes::bus_out::SOURCE`).
pub const EYES_SOURCE: &str = "eyes";
/// A frame captured longer ago than this when it is handled is stale.
pub const FRESH: Duration = Duration::from_secs(1);
/// The still is removed this long after it was kept: as long as the worker
/// takes it for (`sight::FULL_FRESH`), as the eyes keep theirs.
pub const KEPT: Duration = crate::sight::FULL_FRESH;
/// The most bytes of the still with its id: what a full look's still may be
/// (`lamp_gemini::MAX_LOOK_IMAGE_BYTES`, 184 KiB). The camera's 1280 by 960
/// frames are about 129 KB on the product (#10152).
pub const MOST_BYTES: usize = lamp_gemini::MAX_LOOK_IMAGE_BYTES;
/// What the id adds to a frame, at most.
pub const TAG_BYTES: usize = 64;
/// What the body says of the head is read this often while a look waits,
/// as the eyes read it.
const JOINTS_EVERY: Duration = Duration::from_millis(50);
/// The longest the thread waits for a frame before it looks at the rest.
const WAIT: Duration = Duration::from_millis(50);
/// The voice's name as a subscriber of `camera/image`.
const SUBSCRIBER: &str = "voice_look";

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

/// The wall clock in microseconds since 1970.
fn unix_us() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_micros() as u64)
}

/// A `camera/image` frame's capture time in microseconds since 1970.
fn stamp_us(image: &ImageRef) -> u64 {
    if image.stamp.is_finite() && image.stamp > 0.0 {
        (image.stamp * 1e6) as u64
    } else {
        0
    }
}

/// One look waiting for its frame.
#[derive(Debug)]
struct Asked {
    id: u64,
    /// When it was asked by the wall clock (the monotonic time is the
    /// wait's own).
    asked_unix_us: u64,
    wanted: Wanted,
    /// Frames passed over since the head settled, and why the last was.
    passed: u32,
    why: &'static str,
}

/// What became of a frame offered to [`Keeper::frame`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offered {
    /// No look is waiting, or the camera is not permitted.
    NotWanted,
    /// Captured before the head settled, the ask, or the permission.
    Early,
    /// Passed over, the next one tried: why.
    Refused(&'static str),
    /// Kept as the look's still.
    Kept,
}

/// The look's side: the ask, the head, the frame, the still. Its file work
/// is done under the caller's lock, so a permission that ends never meets a
/// still half kept.
#[derive(Debug)]
pub struct Keeper {
    still: PathBuf,
    image: PathBuf,
    asked: Option<Asked>,
    /// Since when the camera has been permitted, by the wall clock; none
    /// while it is not.
    allowed_since_us: Option<u64>,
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
            kept_at: None,
        };
        keeper.remove();
        keeper
    }

    /// Whether a look waits for its frame.
    pub fn waiting(&self) -> bool {
        self.asked.is_some()
    }

    /// The lamp said it will look: the look's still is the first frame
    /// after the head settles, marked `id`. A look still waiting is
    /// replaced, as the eyes replace one.
    pub fn ask(&mut self, id: u64, now_us: u64, now_unix_us: u64) {
        self.asked = Some(Asked {
            id,
            asked_unix_us: now_unix_us,
            wanted: Wanted::new(now_us),
            passed: 0,
            why: "",
        });
    }

    /// The camera's permission, as the eyes are told it. A no drops the
    /// look waiting and removes the still at once.
    pub fn permit(&mut self, allowed: bool, now_unix_us: u64) {
        if allowed {
            self.allowed_since_us.get_or_insert(now_unix_us);
        } else {
            self.allowed_since_us = None;
            if let Some(asked) = self.asked.take() {
                eprintln!(
                    "lamp-voice: the look asked as {} is dropped: the camera is not permitted ({ENVIRONMENT})",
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

    /// A `camera/image` frame, its message from `source` and not expired,
    /// handled at `now_unix_us` by the wall clock.
    pub fn frame(&mut self, image: &ImageRef, source: &str, now_unix_us: u64) -> Offered {
        let Some(allowed_since) = self.allowed_since_us else {
            return Offered::NotWanted;
        };
        let Some(asked) = self.asked.as_ref() else {
            return Offered::NotWanted;
        };
        let Some(waited_us) = asked.wanted.waited_us() else {
            return Offered::Early;
        };
        let settled_unix_us = asked.asked_unix_us.saturating_add(waited_us);
        let captured_us = stamp_us(image);
        if captured_us < settled_unix_us.max(allowed_since) {
            return Offered::Early;
        }
        let outcome = self.read(image, source, captured_us, now_unix_us);
        let Some(asked) = self.asked.as_mut() else {
            return Offered::NotWanted;
        };
        match outcome {
            Err(why) => {
                asked.passed += 1;
                asked.why = why;
                Offered::Refused(why)
            }
            Ok(frame) => {
                let still = tagged(&frame, asked.id);
                match self.keep(&still, captured_us) {
                    Ok(()) => {
                        let asked = self.asked.take().expect("a look waits");
                        self.kept_at = Some(Instant::now());
                        eprintln!(
                            "lamp-voice: a look's picture from {}: {} by {}, {} bytes, the head waited for {} ms, captured {} ms after the ask and {} ms old when kept{} ({ENVIRONMENT})",
                            ImageRef::TOPIC,
                            image.width,
                            image.height,
                            still.len(),
                            waited_us / 1_000,
                            captured_us.saturating_sub(asked.asked_unix_us) / 1_000,
                            now_unix_us.saturating_sub(captured_us) / 1_000,
                            match asked.passed {
                                0 => String::new(),
                                passed => format!(", {passed} passed over first"),
                            },
                        );
                        Offered::Kept
                    }
                    // Passed over as any frame that fails a check: the
                    // next one is tried until the look is given up.
                    Err(error) => {
                        eprintln!(
                            "lamp-voice: a look's picture from {} is not kept: {error} ({ENVIRONMENT})",
                            ImageRef::TOPIC
                        );
                        self.remove();
                        let why = "the still could not be kept";
                        if let Some(asked) = self.asked.as_mut() {
                            asked.passed += 1;
                            asked.why = why;
                        }
                        Offered::Refused(why)
                    }
                }
            }
        }
    }

    /// The frame's bytes, if its message and file are what a look takes.
    fn read(
        &self,
        image: &ImageRef,
        source: &str,
        captured_us: u64,
        now_unix_us: u64,
    ) -> Result<Vec<u8>, &'static str> {
        if source != EYES_SOURCE || image.check().is_err() || image.encoding != "jpeg" {
            return Err("not the eyes' frame");
        }
        if Path::new(&image.path) != self.image {
            return Err("not the eyes' file");
        }
        if now_unix_us.saturating_sub(captured_us) > FRESH.as_micros() as u64 {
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
        let most = (MOST_BYTES - TAG_BYTES) as u64;
        if !about.is_file() {
            return Err("not a file");
        }
        if about.len() > most {
            return Err("too large");
        }
        let mut frame = Vec::with_capacity(about.len() as usize);
        file.take(most + 1)
            .read_to_end(&mut frame)
            .map_err(|_| "no file")?;
        if frame.len() as u64 > most {
            return Err("too large");
        }
        if jpeg_size(&frame) != Some((image.width, image.height)) {
            return Err("not the size its message says");
        }
        Ok(frame)
    }

    /// The still in place: written beside the file, 0600, its time the
    /// frame's capture, and renamed over it.
    fn keep(&self, still: &[u8], captured_us: u64) -> io::Result<()> {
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
            file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_micros(captured_us))?;
            drop(file);
            fs::rename(&beside, &self.still)
        })();
        if written.is_err() {
            let _ = fs::remove_file(&beside);
        }
        written
    }

    fn beside(&self) -> PathBuf {
        let mut beside = self.still.clone().into_os_string();
        beside.push(".new");
        PathBuf::from(beside)
    }

    /// The still and anything beside it, gone.
    fn remove(&self) {
        let _ = fs::remove_file(&self.still);
        let _ = fs::remove_file(self.beside());
    }

    /// At every turn: a look whose frame has not come in time is given up,
    /// and a still kept [`KEPT`] ago is removed.
    pub fn tick(&mut self, now_us: u64) {
        if let Some(asked) = self.asked.as_ref()
            && asked.wanted.given_up(now_us)
        {
            eprintln!(
                "lamp-voice: no look's picture from {} for the ask {}: no frame in time ({}; {} passed over{}) ({ENVIRONMENT})",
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
        }
        if self.kept_at.is_some_and(|at| at.elapsed() >= KEPT) {
            self.kept_at = None;
            self.remove();
        }
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.remove();
    }
}

/// The keeper on a thread of its own, subscribed to `camera/image` for as
/// long as the voice runs: told the asks and the camera's permission by the
/// coordinator (`EyesLink`), it reads the head and the frames itself.
pub struct TopicLook {
    keeper: Arc<Mutex<Keeper>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl TopicLook {
    /// On the lamp's bus (`LAMP_BUS_ROOT`), keeping the still in
    /// [`STILL_FILE`] from the eyes' [`EYES_IMAGE`]. None, said once, when
    /// the bus can't be used: a look then has no still and says the eye was
    /// shut, and the eyes are still never asked.
    pub fn from_environment() -> Option<Self> {
        let started = Bus::from_environment()
            .and_then(|bus| Self::start(bus, STILL_FILE.into(), EYES_IMAGE.into()));
        match started {
            Ok(look) => {
                eprintln!(
                    "lamp-voice: a look's picture is the first {} frame after the head settles, kept in {STILL_FILE}; the eyes are never asked for one ({ENVIRONMENT})",
                    ImageRef::TOPIC
                );
                Some(look)
            }
            Err(error) => {
                eprintln!(
                    "lamp-voice: {ENVIRONMENT} is on, but {} can't be read ({error}): a look has no picture",
                    ImageRef::TOPIC
                );
                None
            }
        }
    }

    /// The keeper's thread on `bus`, subscribed now.
    pub fn start(bus: Bus, still: PathBuf, image: PathBuf) -> io::Result<Self> {
        let images = bus.subscribe_typed(ImageRef::TOPIC, SUBSCRIBER, ImageRef::TYPE)?;
        let keeper = Arc::new(Mutex::new(Keeper::new(still, image)));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::Builder::new()
            .name("look-topic".into())
            .spawn({
                let (keeper, stop) = (keeper.clone(), stop.clone());
                move || run(&bus, images, &keeper, &stop)
            })?;
        Ok(Self {
            keeper,
            stop,
            thread: Some(thread),
        })
    }

    /// The lamp said it will look: [`Keeper::ask`].
    pub fn ask(&self, id: u64) {
        if let Ok(mut keeper) = self.keeper.lock() {
            keeper.ask(id, lamp_ipc::monotonic_us(), unix_us());
        }
    }

    /// The camera's permission as the eyes are told it: [`Keeper::permit`].
    pub fn permit(&self, allowed: bool) {
        if let Ok(mut keeper) = self.keeper.lock() {
            keeper.permit(allowed, unix_us());
        }
    }
}

impl Drop for TopicLook {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The thread: each frame as it comes, or every [`WAIT`] with none; the
/// head read every [`JOINTS_EVERY`] while a look waits.
fn run(bus: &Bus, mut images: Subscriber, keeper: &Mutex<Keeper>, stop: &AtomicBool) {
    let mut joints_read: Option<Instant> = None;
    let mut told = false;
    while !stop.load(Ordering::Relaxed) {
        let message = match images.recv(WAIT) {
            Ok(message) => message,
            Err(error) => {
                if !std::mem::replace(&mut told, true) {
                    eprintln!(
                        "lamp-voice: {} could not be read: {error} ({ENVIRONMENT})",
                        ImageRef::TOPIC
                    );
                }
                std::thread::sleep(WAIT);
                None
            }
        };
        let Ok(mut keeper) = keeper.lock() else {
            return;
        };
        let now_us = lamp_ipc::monotonic_us();
        if keeper.waiting() && joints_read.is_none_or(|at| at.elapsed() >= JOINTS_EVERY) {
            joints_read = Some(Instant::now());
            keeper.body(head_now(bus), now_us);
        }
        if let Some(message) = message.filter(|message| !message.expired)
            && let Ok(image) = message.parse::<ImageRef>()
        {
            keeper.frame(&image, &message.header.source, unix_us());
        }
        keeper.tick(now_us);
    }
}

/// What the body says of the head now, as the eyes read it for a still:
/// absent with no reading, or an expired one.
fn head_now(bus: &Bus) -> Head {
    bus.latest(JointState::TOPIC)
        .ok()
        .flatten()
        .filter(|message| !message.expired)
        .and_then(|message| {
            let joints = message.parse::<JointState>().ok()?;
            Some(head_settle::head_of(
                &joints,
                message.header.at_unix_ms,
                head_settle::unix_ms(),
                false,
            ))
        })
        .unwrap_or(Head::Absent)
}

#[cfg(test)]
mod tests;
