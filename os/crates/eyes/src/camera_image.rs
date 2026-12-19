//! The camera stream for any program on the lamp, published on one topic
//! (`camera/image`, #9416): always, whenever the eyes' bus is on
//! (`PAI_BUS=on`, as every product lamp has it). It had a switch of its own,
//! `PAI_EYES_CAMERA_IMAGE`, off by default; the owner had it taken out
//! (11 Dec: "It should always be on"), so every camera picture is a topic.
//!
//! The eyes own the camera, and a frame is too large for a bus message
//! (docs/bus.md, "A camera frame stays off the bus"), so the topic names a
//! file the eyes keep. While the camera is open, its newest frame, as the
//! camera made it (MJPEG: never decoded or encoded for this, so it costs the
//! eyes one file write), replaces [`PATH`] with every frame the camera makes,
//! at its one rate ([`crate::CAMERA_FPS`], 25 a second): written
//! beside it and renamed over it ([`Kept`]), so a reader gets one whole frame
//! or the one before, mode 0640, so the `lampos` group may read it. Each new
//! frame is then said on `camera/image` as [`ImageRef`], declared as
//! lamp-msgs declares it: the file's absolute path, the frame's width and
//! height from its own header, `jpeg`, and when the camera captured it. The
//! file always holds the newest frame, so a reader takes it when the message
//! comes. A message is good for [`LASTS`]. The file is removed the moment
//! the camera closes, for whatever reason, and when the eyes end: nothing is
//! written or kept while the camera is shut.
//!
//! A frame goes only under the permission it was read under (#9426): the
//! caller gives each frame a check that its hold, the same on both sides of
//! its dequeue, still stands. It is asked before the write, before the
//! rename and before the message; a frame whose hold has ended or changed
//! is never put in place or said, and nothing kept under the hold that
//! ended stays. A frame written in part, or not put in place, is removed
//! from beside the file at once, and at a close; a removal that fails is
//! tried again at every turn of the eyes until it works.
use crate::kept::Kept;
use pai_bus::{Bus, Publisher};
use pai_msgs::ImageRef;
use sha2::{Digest, Sha256};

/// A reader can detect replacement between the atomic rename and publication.
/// Existing ImageRef readers ignore the extra field.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct PublishedFrame {
    #[serde(flatten)]
    pub image: ImageRef,
    pub sha256: String,
}
use std::{
    io,
    path::Path,
    time::{Duration, SystemTime},
};

/// The file `camera/image` names: in a folder of its own on tmpfs (memory),
/// made by the product's tmpfiles (`pai.conf`), 0700 `lampos`, and seen
/// only by the units that read the camera; every other unit has it
/// inaccessible. The eyes remove the file when the camera closes and when
/// they end, and their unit removes it after any stop, a crash or a kill
/// included (`ExecStopPost=`), and again before a start.
pub const PATH: &str = "/run/pai-eyes-image/camera.jpg";
/// How long a message means the camera's picture now, as the faces' do
/// (`bus_out::LASTS`): with the camera shut nothing is said, and the last
/// one runs out.
pub const LASTS: Duration = Duration::from_secs(2);
/// The largest frame kept: any the camera can give
/// (`pai_camera::MAX_FRAME_BYTES`). A 1280 by 960 frame is far smaller.
pub const MOST_BYTES: usize = pai_camera::MAX_FRAME_BYTES;

/// The newest frame's file and its topic.
pub struct CameraImage {
    kept: Kept,
    /// The file's absolute path, as every message says it.
    path: String,
    out: Publisher,
    /// When the last frame said was captured, by the monotonic clock (when
    /// it was said, for a frame the driver gave no time); none since the
    /// camera opened. A frame captured no later than it is refused; every
    /// later one is said, so two frames read together are both said
    /// (Reviewer 3's P1 on #10226). There is no gap to wait out: the camera's
    /// one rate is the topic's (#10152, c7630024261 point 2).
    said_at_us: Option<u64>,
    /// A frame that could not be said has been told to the journal since
    /// the last one that was: once, not four times a second.
    told: bool,
    /// Closed since the last frame was put in place: whatever a failed
    /// removal left is removed again at each turn ([`Self::alive`]).
    shut: bool,
    /// The permission's hold whatever is on the disk was written under, in
    /// place or beside it, said or not, from the first write under it: once
    /// the permission's hold is another, or none, all of it goes, and a
    /// removal that fails is tried again at every turn after.
    hold: Option<u64>,
}

impl CameraImage {
    /// The stream, whenever the eyes' bus is on ([`Self::when`]).
    pub fn from_environment() -> Option<Self> {
        Self::when(
            pai_env::var(crate::bus_out::ENVIRONMENT).ok().as_deref(),
            Bus::from_environment,
            Path::new(PATH),
        )
    }

    /// The stream when the bus switch is `on` exactly, with its file at
    /// `path` and its topic on `bus`; with the bus off, none, and nothing is
    /// declared, written or said. A bus that can't be used is said once, and
    /// the eyes go on without the stream.
    pub fn when(
        bus_switch: Option<&str>,
        bus: impl FnOnce() -> io::Result<Bus>,
        path: &Path,
    ) -> Option<Self> {
        if bus_switch != Some("on") {
            return None;
        }
        match bus().and_then(|bus| Self::new(&bus, path)) {
            Ok(image) => {
                eprintln!(
                    "pai-eyes: {} said on the bus: every frame the camera makes, in {} (0640), while the camera is open; this CPU has SHA-256 instructions: {}",
                    ImageRef::TOPIC,
                    path.display(),
                    if sha256_instructions() { "yes" } else { "no" },
                );
                Some(image)
            }
            Err(error) => {
                eprintln!("pai-eyes: {} is not said: {error}", ImageRef::TOPIC);
                None
            }
        }
    }

    /// The file at `path`, an absolute UTF-8 path, and the topic declared on
    /// `bus`.
    pub fn new(bus: &Bus, path: &Path) -> io::Result<Self> {
        let text = path
            .to_str()
            .filter(|_| path.is_absolute())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "the camera image's file is not an absolute UTF-8 path",
                )
            })?
            .to_owned();
        let mut out = bus.publisher_declared(
            ImageRef::TOPIC,
            &ImageRef::declaration(),
            crate::bus_out::SOURCE,
        )?;
        out.expires_after(Some(LASTS));
        Ok(Self {
            kept: Kept::up_to(path.to_path_buf(), MOST_BYTES).shared(),
            path: text,
            out,
            said_at_us: None,
            told: false,
            shut: false,
            hold: None,
        })
    }

    /// The camera's newest frame, captured at `captured_us` by
    /// CLOCK_MONOTONIC (0 when the driver gave no time) and read under the
    /// permission's `hold` (the same on both sides of its dequeue): kept
    /// and said if it was captured after the last one said (by when each was
    /// said, where the driver gave no time), and only while
    /// `held()`, the permission's hold now, is still that one. Whether it
    /// was.
    pub fn frame(
        &mut self,
        jpeg: &[u8],
        captured_us: u64,
        hold: u64,
        held: &dyn Fn() -> Option<u64>,
    ) -> bool {
        let now_unix_us = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |since| since.as_micros() as u64);
        self.frame_at(
            jpeg,
            captured_us,
            hold,
            held,
            pai_ipc::monotonic_us(),
            now_unix_us,
        )
    }

    /// [`Self::frame`] at `now_us` by the monotonic clock and `now_unix_us`
    /// by the wall clock. `held()` is asked before the frame is written,
    /// before it is put in place and before it is said; once its hold is no
    /// longer the frame's, the frame and everything kept before it are
    /// removed, as at a close, and nothing is said.
    pub fn frame_at(
        &mut self,
        jpeg: &[u8],
        captured_us: u64,
        hold: u64,
        held: &dyn Fn() -> Option<u64>,
        now_us: u64,
        now_unix_us: u64,
    ) -> bool {
        // What is in place was kept under another hold: it goes first.
        if self.hold.is_some_and(|kept| kept != hold) {
            self.closed();
        }
        // Ordered by capture time, not by when a frame is offered: a turn
        // that drains two frames offers them a moment apart, and both go. A
        // frame captured no later than the last one said (out of order, or
        // the same) is refused; there is no interval to wait out, so a
        // capture stamp's jitter can never cost a frame.
        let paced_us = if captured_us > 0 { captured_us } else { now_us };
        if self.said_at_us.is_some_and(|at| paced_us <= at) {
            return false;
        }
        let Some((width, height)) = jpeg_size(jpeg) else {
            self.tell(&io::Error::new(
                io::ErrorKind::InvalidData,
                "a frame with no size",
            ));
            return false;
        };
        let sha256 = format!("{:x}", Sha256::digest(jpeg));
        let still = || held() == Some(hold);
        // From the write on, whatever it leaves on the disk is this hold's,
        // put in place or not: a failed write that could not remove its
        // frame leaves a debt the next turn under another hold, or none,
        // takes away (the Reviewer's case at 9c28367f6 on #9426).
        self.hold = Some(hold);
        // The file first, so the message never names a frame not yet in
        // place; asked before the write and again before the rename.
        match self.kept.keep_while(jpeg, &still) {
            Ok(true) => {}
            Ok(false) => {
                self.closed();
                return false;
            }
            Err(error) => {
                self.tell(&error);
                return false;
            }
        }
        // And once it is in place: a permission that ended or changed
        // meanwhile takes it away again, unsaid.
        if !still() {
            self.closed();
            return false;
        }
        // In place under its hold: kept until the hold ends or changes, or
        // the camera closes, said or not.
        self.shut = false;
        let image = ImageRef {
            path: self.path.clone(),
            width,
            height,
            encoding: "jpeg".into(),
            stamp: stamp(captured_us, now_us, now_unix_us),
        };
        let published = PublishedFrame {
            image: image.clone(),
            sha256,
        };
        if let Err(error) = self.out.publish_json(now_us, &published) {
            self.tell(&error);
            return false;
        }
        if self.said_at_us.is_none() {
            eprintln!(
                "pai-eyes: {}: the first frame since the camera opened, {} by {}, {} KB",
                ImageRef::TOPIC,
                image.width,
                image.height,
                jpeg.len() / 1024
            );
        }
        (self.said_at_us, self.told) = (Some(paced_us), false);
        true
    }

    /// Why a frame was not said, in the journal: once until one is.
    fn tell(&mut self, error: &io::Error) {
        if !std::mem::replace(&mut self.told, true) {
            eprintln!("pai-eyes: {}: a frame not said: {error}", ImageRef::TOPIC);
        }
    }

    /// The camera closed, or the permission a frame was read under ended,
    /// for whatever reason: its file and anything beside it go at once (a
    /// removal that fails is tried again at each [`Self::alive`]), and the
    /// next frame is said as soon as one comes.
    pub fn closed(&mut self) {
        self.kept.forget();
        (self.said_at_us, self.shut, self.hold) = (None, true, None);
    }

    /// At every turn of the eyes, with `held`, the permission's hold now:
    /// whatever was written under a hold that has ended or changed goes, in
    /// place or beside, said or not, as at a close; once closed, a removal
    /// that failed is tried again; under the same hold, a frame a failed
    /// write left beside the file is tried again, the frame in place left;
    /// and the topic shows the eyes are there while nothing is said (the
    /// camera shut), so a subscriber sees it late, not its source gone,
    /// which costs nothing when shown a moment ago.
    pub fn alive(&mut self, held: Option<u64>) {
        if self.hold.is_some() && self.hold != held {
            self.closed();
        } else if self.shut {
            // Costs nothing with nothing left to remove.
            self.kept.forget();
        } else {
            self.kept.unstage();
        }
        let _ = self.out.alive();
    }

    /// Whether a frame may still be in the file or beside it.
    pub fn pending(&self) -> bool {
        self.kept.pending()
    }
}

pub use pai_camera::jpeg_size;

/// Whether this CPU has SHA-256 instructions: the CPU's ability, not the
/// build's. The workspace's `sha2` (with its `asm` feature on aarch64) finds
/// them at run time and hashes each frame with them (ARMv8's SHA2 on the
/// lamp's A55 and A76), else with its portable code, about five times
/// slower there. The digest is the same either way.
pub fn sha256_instructions() -> bool {
    #[cfg(target_arch = "aarch64")]
    {
        std::arch::is_aarch64_feature_detected!("sha2")
    }
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("sha")
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        false
    }
}

/// When a frame captured at `captured_us` by the monotonic clock was, in
/// seconds since 1970: the wall clock now less the frame's
/// age. A frame with no capture time (0), or one ahead of now, is now.
pub fn stamp(captured_us: u64, now_us: u64, now_unix_us: u64) -> f64 {
    let age_us = if captured_us == 0 {
        0
    } else {
        now_us.saturating_sub(captured_us)
    };
    now_unix_us.saturating_sub(age_us) as f64 / 1e6
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

    /// A short bus root: a subscriber's socket path holds 103 bytes at most.
    fn root(name: &str) -> PathBuf {
        let root = PathBuf::from(format!("/tmp/{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    /// A JPEG of `width` by `height` as an encoder makes it, with its own
    /// tables, as the lamp's camera gives (eyes.md, "What the model sees").
    fn jpeg(width: u16, height: u16) -> Vec<u8> {
        let rgb: Vec<u8> = (0..usize::from(width) * usize::from(height))
            .flat_map(|at| [(at % 251) as u8, 128, (at % 13) as u8])
            .collect();
        let mut out = Vec::new();
        jpeg_encoder::Encoder::new(&mut out, 80)
            .encode(&rgb, width, height, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        out
    }

    /// The permission's hold the tests' frames are read under.
    const HOLD: u64 = 7;

    /// A bus of its own with a subscriber to `camera/image`, and the file's
    /// folder, the file and its half-written place beside it.
    struct Place {
        root: PathBuf,
        bus: Bus,
        follow: pai_bus::Subscriber,
        folder: PathBuf,
        path: PathBuf,
        beside: PathBuf,
    }

    fn place(name: &str) -> Place {
        let root = root(name);
        let bus = Bus::new(&root).unwrap();
        let follow = bus
            .subscribe_typed(ImageRef::TOPIC, "follow", ImageRef::TYPE)
            .unwrap();
        let folder = root.join("eyes");
        fs::create_dir(&folder).unwrap();
        let (path, beside) = (folder.join("camera.jpg"), folder.join("camera.jpg.new"));
        Place {
            root,
            bus,
            follow,
            folder,
            path,
            beside,
        }
    }

    /// The Reviewer's case on #9426, with no frame ever said before: a rename
    /// that fails (a folder in the file's place) leaves nothing of the frame
    /// beside the file, at once and after the camera closes, and says
    /// nothing.
    #[test]
    fn closed_removes_a_frame_left_after_failed_rename() {
        let mut at = place("lci-rename");
        fs::create_dir(&at.path).unwrap(); // Force the atomic replacement to fail.
        let mut image = CameraImage::new(&at.bus, &at.path).unwrap();
        let frame = jpeg(16, 16);
        let held = || Some(HOLD);
        assert!(!image.frame_at(
            &frame,
            1_000_000,
            HOLD,
            &held,
            1_000_000,
            1_700_000_000_000_000
        ));
        assert!(
            !at.beside.exists(),
            "the failed write's JPEG stayed at camera.jpg.new"
        );
        image.closed();
        assert!(
            !at.beside.exists(),
            "camera close left the failed write's JPEG at camera.jpg.new"
        );
        assert!(!image.pending());
        assert_eq!(fs::read_dir(&at.path).unwrap().count(), 0);
        assert!(
            at.follow
                .recv(Duration::from_millis(100))
                .unwrap()
                .is_none()
        );
        drop(image);
        fs::remove_dir_all(&at.root).unwrap();
    }

    /// A removal that fails at a close is tried again at each turn until it
    /// works (#9426): here the folder can't be written to for a while.
    #[test]
    fn a_removal_that_fails_at_the_close_is_tried_again_each_turn() {
        let at = place("lci-retry");
        let mut image = CameraImage::new(&at.bus, &at.path).unwrap();
        let held = || Some(HOLD);
        assert!(image.frame_at(
            &jpeg(16, 16),
            1_000_000,
            HOLD,
            &held,
            1_000_000,
            1_700_000_000_000_000
        ));
        let folder = |mode| fs::set_permissions(&at.folder, fs::Permissions::from_mode(mode));
        folder(0o500).unwrap();
        image.closed();
        // Root removes it at once; anyone else can't until the folder opens.
        if !rustix::process::geteuid().is_root() {
            assert!(at.path.exists() && image.pending());
            image.alive(None);
            assert!(at.path.exists() && image.pending());
        }
        folder(0o700).unwrap();
        image.alive(None);
        assert!(!at.path.exists() && !at.beside.exists());
        assert!(!image.pending());
        drop(image);
        fs::remove_dir_all(&at.root).unwrap();
    }

    /// #9426's grant race: a frame goes only while the hold it was read under
    /// stands, asked before its write, before its rename and before its
    /// message. The hold found ended, or another, at any of the three leaves
    /// nothing of that frame or the one before it, beside the file or in
    /// place, and says nothing; the hold unchanged throughout says it.
    #[test]
    fn a_frame_goes_only_while_the_hold_it_was_read_under_stands() {
        let mut at = place("lci-hold");
        let mut image = CameraImage::new(&at.bus, &at.path).unwrap();
        let (frame, always) = (jpeg(16, 16), || Some(HOLD));
        let mut now = 1_000_000u64;
        // The hold the frame's own for the first `stands` asks, then `after`:
        // ended, or given again as another.
        for (stands, after) in [
            (0, None),
            (1, None),
            (2, None),
            (0, Some(HOLD + 1)),
            (1, Some(HOLD + 1)),
            (2, Some(HOLD + 1)),
        ] {
            // A frame said under the hold first, so there is one to take away.
            now += 1_000_000;
            assert!(image.frame_at(&frame, now, HOLD, &always, now, now));
            assert!(at.follow.recv(Duration::from_secs(2)).unwrap().is_some());
            assert!(at.path.exists());
            let asked = std::cell::Cell::new(0);
            let held = || {
                asked.set(asked.get() + 1);
                if asked.get() <= stands {
                    Some(HOLD)
                } else {
                    after
                }
            };
            now += 1_000_000;
            let case = format!("the hold stands for {stands} asks, then {after:?}");
            assert!(
                !image.frame_at(&frame, now, HOLD, &held, now, now),
                "{case}"
            );
            assert_eq!(asked.get(), stands + 1, "{case}: asked until it said no");
            assert!(!at.path.exists() && !at.beside.exists(), "{case}");
            assert!(!image.pending(), "{case}");
            assert!(
                at.follow.recv(Duration::from_millis(50)).unwrap().is_none(),
                "{case}"
            );
        }
        drop(image);
        fs::remove_dir_all(&at.root).unwrap();
    }

    /// A turn of the eyes takes away at once a frame kept under a hold that
    /// has since ended or been given again as another (#9426), and a frame
    /// read under a later hold goes at once after it.
    #[test]
    fn a_turn_takes_away_a_frame_kept_under_a_hold_that_ended() {
        let at = place("lci-turn");
        let mut image = CameraImage::new(&at.bus, &at.path).unwrap();
        let frame = jpeg(16, 16);
        assert!(image.frame_at(&frame, 1, HOLD, &|| Some(HOLD), 1_000_000, 1));
        image.alive(Some(HOLD));
        assert!(at.path.exists());
        image.alive(None);
        assert!(!at.path.exists() && !image.pending());
        let next = HOLD + 1;
        assert!(image.frame_at(&frame, 2, next, &|| Some(next), 1_100_000, 2));
        assert!(at.path.exists());
        image.alive(Some(next + 1));
        assert!(!at.path.exists() && !image.pending());
        // A frame of a later hold than the one in place: the old one goes
        // first, and the new one is put in place.
        assert!(image.frame_at(&frame, 3, next, &|| Some(next), 1_200_000, 3));
        let later = next + 1;
        assert!(image.frame_at(&frame, 4, later, &|| Some(later), 1_300_000, 4));
        assert!(at.path.exists());
        image.alive(Some(later));
        assert!(at.path.exists());
        drop(image);
        fs::remove_dir_all(&at.root).unwrap();
    }

    /// The Reviewer's case on #9426 at 9c28367f6, with a real permission: the
    /// stream's first frame is written, then its folder can't be written to
    /// (shut as the hold is asked before the rename), so the rename and the
    /// removal after it both fail and the whole frame stays beside the file,
    /// unsaid. The permission is taken back and given again as another hold
    /// between two turns, and the folder opens again: the next turn removes
    /// it. Then, under one hold, a leftover beside a frame in place goes at
    /// the next turn and the frame in place stays. Root can't be kept out of
    /// a folder, so the failure can't be made as root, and this is skipped.
    #[test]
    fn a_failed_first_writes_frame_goes_at_the_next_turn_once_the_hold_changes() {
        if rustix::process::geteuid().is_root() {
            return;
        }
        let mut at = place("lci-debt");
        // The voice's grant on the test's bus, every message taken.
        use pai_msgs::CameraPermit;
        let permits = at
            .bus
            .subscribe_typed(CameraPermit::TOPIC, "eyes_permit", CameraPermit::TYPE)
            .unwrap();
        let permit = crate::permit::Permit::hear(permits).unwrap();
        let mut voice = at
            .bus
            .publisher_declared(CameraPermit::TOPIC, &CameraPermit::declaration(), "voice")
            .unwrap();
        let mut say = |allowed| {
            voice
                .publish_json(
                    pai_bus::monotonic_us(),
                    &CameraPermit {
                        allowed,
                        close_receipt: None,
                    },
                )
                .unwrap();
        };
        let until = |wanted: &dyn Fn(Option<u64>) -> bool| {
            let waited = std::time::Instant::now();
            loop {
                let held = permit.held();
                if wanted(held) {
                    return held;
                }
                assert!(waited.elapsed() < Duration::from_secs(2), "{held:?}");
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        say(true);
        let first = until(&|held| held.is_some()).unwrap();
        let mut image = CameraImage::new(&at.bus, &at.path).unwrap();
        let frame = jpeg(16, 16);
        let folder = |mode| fs::set_permissions(&at.folder, fs::Permissions::from_mode(mode));
        // Asked before the write, then before the rename: there the folder
        // shuts.
        let asked = std::cell::Cell::new(0);
        let shutting = || {
            asked.set(asked.get() + 1);
            if asked.get() == 2 {
                folder(0o500).unwrap();
            }
            permit.held()
        };
        assert!(!image.frame_at(&frame, 1_000_000, first, &shutting, 1_000_000, 1));
        assert_eq!(fs::read(&at.beside).unwrap(), frame);
        assert!(image.pending() && !at.path.exists());
        // Taken back and given again between two turns, as another hold.
        say(false);
        say(true);
        let second = until(&|held| held.is_some_and(|hold| hold != first)).unwrap();
        folder(0o700).unwrap();
        image.alive(permit.held());
        assert!(
            !at.beside.exists(),
            "the failed first write's frame stayed beside the file"
        );
        assert!(!at.path.exists() && !image.pending());
        assert!(
            at.follow
                .recv(Duration::from_millis(100))
                .unwrap()
                .is_none()
        );
        // Under one hold: a frame in place, then the next one's write fails
        // the same way, leaving it beside the file. The next turn under the
        // same hold removes the leftover and keeps the frame in place.
        let held = || permit.held();
        assert!(image.frame_at(&frame, 2_000_000, second, &held, 2_000_000, 2));
        assert!(at.follow.recv(Duration::from_secs(2)).unwrap().is_some());
        asked.set(0);
        let next = jpeg(24, 16);
        assert!(!image.frame_at(&next, 3_000_000, second, &shutting, 3_000_000, 3));
        assert_eq!(fs::read(&at.beside).unwrap(), next);
        folder(0o700).unwrap();
        image.alive(permit.held());
        assert!(!at.beside.exists(), "the leftover stayed beside the file");
        assert_eq!(
            fs::read(&at.path).unwrap(),
            frame,
            "the frame in place stays"
        );
        // Taken back: everything goes at the next turn.
        say(false);
        until(&|held| held.is_none());
        image.alive(permit.held());
        assert!(!at.path.exists() && !at.beside.exists() && !image.pending());
        drop(image);
        fs::remove_dir_all(&at.root).unwrap();
    }

    #[test]
    fn with_the_bus_on_a_frame_is_put_in_place_readable_and_said_on_camera_image() {
        let root = root("lci-on");
        let bus = Bus::new(&root).unwrap();
        let mut follow = bus
            .subscribe_typed(ImageRef::TOPIC, "follow", ImageRef::TYPE)
            .unwrap();
        let folder = root.join("eyes");
        fs::create_dir(&folder).unwrap();
        let path = folder.join("camera.jpg");
        // A half-written file an earlier run left, its owner's only: written
        // over, and the frame still readable by the group.
        let mut beside = path.clone().into_os_string();
        beside.push(".new");
        fs::write(&beside, b"half").unwrap();
        fs::set_permissions(&beside, fs::Permissions::from_mode(0o600)).unwrap();
        let mut image =
            CameraImage::when(Some("on"), || Ok(bus.clone()), &path).expect("on with the bus");
        // Declared as lamp-msgs declares it, before anything is said.
        assert_eq!(
            bus.declaration(ImageRef::TOPIC).unwrap(),
            Some(ImageRef::declaration())
        );
        // Captured 30 ms before it is said, by the camera's monotonic clock,
        // under a permission that holds throughout.
        let (now_us, now_unix_us) = (5_000_000, 1_791_878_400_125_000);
        let frame = jpeg(64, 48);
        let held = || Some(HOLD);
        assert!(image.frame_at(&frame, now_us - 30_000, HOLD, &held, now_us, now_unix_us));
        let message = follow
            .recv(Duration::from_secs(2))
            .unwrap()
            .expect("a message on camera/image");
        let said: ImageRef = message.parse().unwrap();
        assert_eq!(
            said,
            ImageRef {
                path: path.to_str().unwrap().into(),
                width: 64,
                height: 48,
                encoding: "jpeg".into(),
                stamp: 1_791_878_400.095,
            }
        );
        assert_eq!(said.check(), Ok(()));
        assert_eq!(message.header.type_name.as_deref(), Some(ImageRef::TYPE));
        assert_eq!(message.header.source, crate::bus_out::SOURCE);
        assert_eq!(message.header.expires_ms, Some(2_000));
        // The file it names holds that frame whole, renamed into place with
        // nothing left beside it, readable by the group and nobody else.
        assert_eq!(fs::read(&path).unwrap(), frame);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        let mut decoder = zune_jpeg::JpegDecoder::new(fs::read(&path).unwrap());
        decoder.decode().expect("a decodable JPEG");
        assert_eq!(decoder.dimensions(), Some((64, 48)));
        // A reader that comes later finds it kept.
        let kept = bus.latest(ImageRef::TOPIC).unwrap().expect("kept");
        assert_eq!(kept.parse::<ImageRef>().unwrap(), said);
        // One captured no later than it waits for nothing and is refused;
        // the file stays.
        let second = jpeg(32, 24);
        assert!(!image.frame_at(
            &second,
            now_us - 30_000,
            HOLD,
            &held,
            now_us + 1,
            now_unix_us + 1
        ));
        assert!(follow.recv(Duration::from_millis(100)).unwrap().is_none());
        assert_eq!(fs::read(&path).unwrap(), frame);
        // The camera's next frame, 40 ms after the first, replaces the file
        // and is said.
        let later = now_us + 10_000;
        assert!(image.frame_at(&second, later, HOLD, &held, later, now_unix_us + 10_000));
        let next: ImageRef = follow
            .recv(Duration::from_secs(2))
            .unwrap()
            .expect("the next frame")
            .parse()
            .unwrap();
        assert_eq!((next.width, next.height), (32, 24));
        assert_eq!(fs::read(&path).unwrap(), second);
        // A frame that isn't a whole JPEG is neither kept nor said: the last
        // good one stays.
        let cut = &second[..second.len() - 2];
        let after = later + 300_000;
        assert!(!image.frame_at(cut, after, HOLD, &held, after, now_unix_us + 560_000));
        assert!(follow.recv(Duration::from_millis(100)).unwrap().is_none());
        assert_eq!(fs::read(&path).unwrap(), second);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        // A turn with the permission unchanged leaves it.
        image.alive(Some(HOLD));
        assert_eq!(fs::read(&path).unwrap(), second);
        // The camera closed: the file goes at once, and nothing is said.
        image.closed();
        assert!(!path.exists());
        assert!(!image.pending());
        assert!(follow.recv(Duration::from_millis(100)).unwrap().is_none());
        // Opened again, its first frame goes at once.
        let again = after + 10_000;
        assert!(image.frame_at(&frame, again, HOLD, &held, again, now_unix_us + 570_000));
        assert!(follow.recv(Duration::from_secs(2)).unwrap().is_some());
        assert!(path.exists());
        // The eyes end: nothing is left.
        drop(image);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        fs::remove_dir_all(&root).unwrap();
    }

    /// Reviewer 3's P1 on #10226: a turn drains two frames and offers them
    /// a moment apart; both go, and only a frame captured no later than the
    /// last one said is refused.
    #[test]
    fn frames_are_paced_by_capture_not_by_when_they_are_offered() {
        let mut at = place("lci-pace");
        let mut image = CameraImage::new(&at.bus, &at.path).unwrap();
        let held = || Some(HOLD);
        let frame = jpeg(16, 16);
        // Captured at 100 and 200 ms, both read and offered at about 210 ms.
        assert!(image.frame_at(&frame, 100_000, HOLD, &held, 210_000, 1));
        assert!(image.frame_at(&frame, 200_000, HOLD, &held, 211_000, 2));
        // One captured 40 ms after the last said (the camera's next): said,
        // however late it is offered.
        assert!(image.frame_at(&frame, 240_000, HOLD, &held, 400_000, 3));
        // A frame captured no later than the last one said: refused.
        assert!(!image.frame_at(&frame, 150_000, HOLD, &held, 401_000, 4));
        assert!(!image.frame_at(&frame, 240_000, HOLD, &held, 402_000, 5));
        // With no capture time from the driver, ordered by when it is
        // offered: a later offer goes, the same moment does not.
        assert!(image.frame_at(&frame, 0, HOLD, &held, 500_000, 6));
        assert!(!image.frame_at(&frame, 0, HOLD, &held, 500_000, 7));
        assert!(image.frame_at(&frame, 0, HOLD, &held, 520_000, 8));
        let mut said = 0;
        while at
            .follow
            .recv(Duration::from_millis(200))
            .unwrap()
            .is_some()
        {
            said += 1;
        }
        assert_eq!(said, 5);
        drop(image);
        fs::remove_dir_all(&at.root).unwrap();
    }

    /// The PM's study on #10152 (c7630024261, point 2): with a 66 ms gate, a
    /// 15 fps camera's frames, 66.7 ms apart, lost one in six to 1 ms of
    /// stamp jitter. Now every frame of a 25 fps camera whose stamps jitter
    /// by up to 1 ms either way is said, offered as a turn drains them.
    #[test]
    fn every_frame_at_25_a_second_is_said_whatever_the_stamps_jitter() {
        let at = place("lci-jitter");
        let mut image = CameraImage::new(&at.bus, &at.path).unwrap();
        let held = || Some(HOLD);
        let frame = jpeg(16, 16);
        // A fixed pseudo-random jitter in -1000..=1000 us, the same each run.
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let frames = 250u64;
        let mut said_now = 0;
        for k in 0..frames {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let jitter = (seed % 2_001) as i64 - 1_000;
            let captured = (1_000_000 + k as i64 * 40_000 + jitter) as u64;
            // Offered in pairs, as a turn that drains two frames does.
            let offered = 1_000_000 + (k / 2 + 1) * 80_000;
            if image.frame_at(&frame, captured, HOLD, &held, offered, k + 1) {
                said_now += 1;
            }
        }
        assert_eq!(said_now, frames);
        // The topic keeps the last of them.
        let kept = at.bus.latest(ImageRef::TOPIC).unwrap().expect("kept");
        assert!(kept.parse::<ImageRef>().is_ok());
        drop(image);
        fs::remove_dir_all(&at.root).unwrap();
    }

    #[test]
    fn with_the_bus_off_nothing_is_declared_written_or_said() {
        let root = root("lci-off");
        let bus = Bus::new(&root).unwrap();
        let mut follow = bus
            .subscribe_typed(ImageRef::TOPIC, "follow", ImageRef::TYPE)
            .unwrap();
        let folder = root.join("eyes");
        fs::create_dir(&folder).unwrap();
        let path = folder.join("camera.jpg");
        // The bus `on` exactly; anything else is off, and so is the stream.
        for bus_switch in [
            None,
            Some(""),
            Some("off"),
            Some("ON"),
            Some("1"),
            Some("true"),
            Some(" on"),
        ] {
            assert!(
                CameraImage::when(bus_switch, || Ok(bus.clone()), &path).is_none(),
                "the bus {bus_switch:?}"
            );
        }
        assert_eq!(bus.declaration(ImageRef::TOPIC).unwrap(), None);
        assert!(bus.latest(ImageRef::TOPIC).unwrap().is_none());
        assert!(bus.publishers(ImageRef::TOPIC).unwrap().is_empty());
        assert!(follow.recv(Duration::from_millis(200)).unwrap().is_none());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        // On, with a bus that can't be used: none, and the eyes go on.
        assert!(CameraImage::when(Some("on"), || Err(io::Error::other("no bus")), &path).is_none());
        // A relative file is refused before anything is declared.
        assert!(CameraImage::new(&bus, Path::new("camera.jpg")).is_err());
        assert_eq!(bus.declaration(ImageRef::TOPIC).unwrap(), None);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_frames_size_is_read_from_its_header_up_to_the_scan() {
        assert_eq!(jpeg_size(&jpeg(64, 48)), Some((64, 48)));
        assert_eq!(jpeg_size(&jpeg(1280, 960)), Some((1280, 960)));
        // Not a JPEG, cut before its frame header, or none before the scan.
        let whole = jpeg(64, 48);
        assert_eq!(jpeg_size(b""), None);
        assert_eq!(jpeg_size(&whole[1..]), None);
        assert_eq!(jpeg_size(&whole[..20]), None);
        let mut no_header = vec![0xff, 0xd8];
        no_header.extend([0xff, 0xdb, 0x00, 0x04, 0x00, 0x00]);
        no_header.extend([0xff, 0xda, 0x00, 0x08, 0, 0, 0, 0, 0, 0, 0xff, 0xd9]);
        assert_eq!(jpeg_size(&no_header), None);
        // A header with no rows is no size.
        let mut empty = vec![0xff, 0xd8, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0, 0, 0, 64];
        empty.extend([1, 1, 0x11, 0]);
        assert_eq!(jpeg_size(&empty), None);
    }

    #[test]
    fn a_frames_stamp_is_its_capture_on_the_wall_clock() {
        // 40 ms old by the monotonic clock: 40 ms before the wall clock now.
        assert_eq!(
            stamp(960_000, 1_000_000, 1_791_878_400_000_000),
            1_791_878_399.96
        );
        // No capture time, or one ahead of now: now.
        assert_eq!(stamp(0, 1_000_000, 1_791_878_400_000_000), 1_791_878_400.0);
        assert_eq!(
            stamp(2_000_000, 1_000_000, 1_791_878_400_000_000),
            1_791_878_400.0
        );
    }

    /// SHA-256 as FIPS 180-4 writes it out, one block at a time, plain and
    /// slow: what the digest of every frame must equal whichever code the
    /// `sha2` crate runs (the CPU's own SHA-256 instructions with its `asm`
    /// feature, found at run time, or its portable code).
    fn written_out(bytes: &[u8]) -> String {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut h: [u32; 8] = [
            0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
            0x5be0cd19,
        ];
        let mut message = bytes.to_vec();
        message.push(0x80);
        while message.len() % 64 != 56 {
            message.push(0);
        }
        message.extend((bytes.len() as u64 * 8).to_be_bytes());
        for block in message.chunks(64) {
            let mut w = [0u32; 64];
            for (t, word) in block.chunks(4).enumerate() {
                w[t] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
            }
            for t in 16..64 {
                let s0 = w[t - 15].rotate_right(7) ^ w[t - 15].rotate_right(18) ^ (w[t - 15] >> 3);
                let s1 = w[t - 2].rotate_right(17) ^ w[t - 2].rotate_right(19) ^ (w[t - 2] >> 10);
                w[t] = w[t - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[t - 7])
                    .wrapping_add(s1);
            }
            let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
            for t in 0..64 {
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let choose = (e & f) ^ (!e & g);
                let t1 = hh
                    .wrapping_add(s1)
                    .wrapping_add(choose)
                    .wrapping_add(K[t])
                    .wrapping_add(w[t]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let majority = (a & b) ^ (a & c) ^ (b & c);
                let t2 = s0.wrapping_add(majority);
                (hh, g, f, e, d, c, b, a) =
                    (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
            }
            for (word, add) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
                *word = word.wrapping_add(add);
            }
        }
        h.iter().map(|word| format!("{word:08x}")).collect()
    }

    /// The digest said with each frame is SHA-256 to the bit, whichever code
    /// computes it: FIPS 180-2's examples, and frames of every length about a
    /// block's edge and of the lamp's size (about 104 KB at 1280 by 960)
    /// against SHA-256 written out.
    #[test]
    fn a_frames_digest_is_sha256_to_the_bit() {
        let digest = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes));
        for (said, bytes) in [
            (
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
                &b""[..],
            ),
            (
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
                b"abc",
            ),
            (
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
            ),
        ] {
            assert_eq!(digest(bytes), said);
            assert_eq!(written_out(bytes), said);
        }
        let million = vec![b'a'; 1_000_000];
        assert_eq!(
            digest(&million),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let frame: Vec<u8> = (0..106_496 + 63)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state as u8
            })
            .collect();
        for length in (0..=130).chain([4_095, 4_096, 4_097, 106_495, 106_496, frame.len()]) {
            assert_eq!(
                digest(&frame[..length]),
                written_out(&frame[..length]),
                "{length} bytes"
            );
        }
        // A real frame, as the camera makes it.
        let frame = jpeg(1280, 960);
        assert_eq!(digest(&frame), written_out(&frame));
    }
}
