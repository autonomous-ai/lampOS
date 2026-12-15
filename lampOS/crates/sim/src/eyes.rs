//! The eyes' stand-in for the virtual lamp, for its whole run: the camera's frames on `camera/image` as lamp-eyes says
//! them, by the eyes' own code (`lamp_eyes::camera_image`), the only way any part of the lamp gets a picture (#10152):
//! lamp-control's snapshot and stream (`--camera-image-folder`, [`image_folder`]), the real voice's look and the developer
//! kit's `camera/jpeg` read these frames, and nothing reads the lamp's own picture file but these eyes. While a
//! permission to see is in force ([`open`]: the real voice's grant on `voice/camera_permit`
//! (`LAMP_EYES_PERMIT_SOCKET`, `lamp_msgs::CameraPermit`, renewed every 0.5 s while the microphone is permitted,
//! no writer list in the single-user simulator, crates/voice/src/body_link.rs); a client's mark or the always switch, as the ring tells it with
//! [`note_host`]; or the developer kit asking, [`note_kit`]), each new picture the lamp's camera makes (`DIR/sight.jpg`,
//! the simulator's own picture file: the MuJoCo head camera, the host's or the page's) is written to the eyes' file
//! under the lamp's own `/run` ([`image_file`]: `DIR/run/lampos-eyes-image/camera.jpg`, written beside it and renamed
//! over it) and said on `camera/image` by `eyes`: that file, its width and height from its own header, `jpeg`, and when
//! the picture was made (its file's time). A picture is said once, only if it is whole, at most a second old and made
//! since the permission began. With the kit's test card ([`Frames::with_card`], `lamp-sim run --kit` with no camera
//! asked for), the card is said in the same way in place of the lamp's picture while the kit asks and no page holds a
//! camera, so it is then the simulated lamp's camera picture for every reader. The real voice, built with `sim-paths`
//! and told the lamp's `/run` (`LAMP_SIM_RUN_DIR`, [`voice_environment`]), takes a look's picture from these frames
//! (crates/voice/src/look_topic.rs) and keeps its still in `DIR/run/lampos-voice`, as a lamp's voice takes it from the
//! real eyes' frames. Nothing is written or said without the permission: the file goes the moment it ends, and at the
//! end of the lamp (drop of [`Eyes`]), as the real eyes remove theirs when the camera closes; the voice's still goes
//! then too, as its unit's stop removes it.

use lamp_bus::Bus;
use lamp_eyes::camera_image::{self, CameraImage};
use lamp_msgs::CameraPermit;
use std::io::{self, Read as _};
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The stand-in's subscriber's name on `voice/camera_permit`.
pub const SUBSCRIBER: &str = "sim_eyes";
/// The lamp's own `/run`, in its folder: what the product's parts keep under `/run` for a look (the eyes' image
/// folder, the voice's runtime folder), for a voice built with `sim-paths`.
pub const RUN: &str = "run";
/// What the voice is told of the lamp's `/run`: `look_topic::SIM_RUN_ENVIRONMENT`, read by a `sim-paths` build only.
pub const RUN_ENVIRONMENT: &str = "LAMP_SIM_RUN_DIR";
/// Where the voice keeps a look's still, within `/run` (`look_topic::STILL_FILE` on a lamp, in its `RuntimeDirectory=`).
pub const VOICE_STILL: &str = "lampos-voice/look.jpg";
/// A picture older than this is not what the camera sees now: the voice's own bound for a frame (`look_topic::FRESH`).
const FRESH: Duration = Duration::from_secs(1);
/// How often a new picture is looked for: the real eyes say every frame at the camera's one rate, 25 a second.
const EVERY: Duration = Duration::from_millis(40);
/// How often the kit's test card is said again while the kit asks: well within a frame's [`FRESH`], as often as the
/// kit's own copy of it was written before.
const CARD_EVERY: Duration = Duration::from_millis(500);

/// A path under `/run` (`lampos-voice/look.jpg`, or a product path that begins with `/run/`) under the lamp's own `/run`
/// ([`RUN`]) in its place.
fn under_run(dir: &Path, path: &str) -> PathBuf {
    dir.join(RUN)
        .join(path.strip_prefix("/run/").unwrap_or(path))
}

/// `camera/image`'s file on this lamp: the real eyes' (`lamp_eyes::camera_image::PATH`) under its own `/run`.
pub fn image_file(dir: &Path) -> PathBuf {
    under_run(dir, camera_image::PATH)
}

/// The eyes' folder for that file on this lamp (`DIR/run/lampos-eyes-image`, made by [`run_folder`]): lamp-control's
/// `--camera-image-folder`, which takes a frame only when its message names this folder's `camera.jpg`, and where the
/// developer kit's `RUN/lampos-eyes-image` leads.
pub fn image_folder(dir: &Path) -> PathBuf {
    let file = image_file(dir);
    file.parent()
        .map_or_else(|| dir.join(RUN), Path::to_path_buf)
}

/// The voice's still on this lamp, where a `sim-paths` voice keeps it: [`VOICE_STILL`] under its own `/run`.
pub fn voice_still(dir: &Path) -> PathBuf {
    under_run(dir, VOICE_STILL)
}

/// `DIR/run` ready, with the eyes' image folder and the voice's runtime folder in it, each 0700 (this user runs the
/// whole lamp), as the product's tmpfiles and the voice's unit make them ([`private_folder`]). What an earlier run left of
/// the eyes' frame and the voice's still, each with its file beside it, is removed by name; nothing else in these folders
/// is touched, so a `DIR/run` that holds anything of the developer's keeps it.
pub fn run_folder(dir: &Path) -> io::Result<PathBuf> {
    let run = dir.join(RUN);
    private_folder(&run)?;
    for file in [image_file(dir), voice_still(dir)] {
        private_folder(file.parent().unwrap_or(&run))?;
        for left in [beside(&file), file] {
            match std::fs::remove_file(&left) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
    }
    Ok(run)
}

/// `folder` made, 0700; or, when it is there, taken only if it is a folder (not a link) of this user's own, and made 0700
/// again. Anything else in its place is refused, and nothing is made or removed through it.
fn private_folder(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
    match std::fs::DirBuilder::new().mode(0o700).create(folder) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let about = std::fs::symlink_metadata(folder)?;
            if !about.file_type().is_dir() || about.uid() != rustix::process::geteuid().as_raw() {
                return Err(io::Error::other(format!(
                    "{} is not a folder of this user's own: lamp-sim keeps the lamp's /run there, and will not use it",
                    folder.display()
                )));
            }
        }
        Err(error) => return Err(error),
    }
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))
}

/// The file `file` is written to before it is renamed into place: `.new` after its name, as the eyes and the voice write
/// theirs.
fn beside(file: &Path) -> PathBuf {
    let mut beside = file.to_path_buf().into_os_string();
    beside.push(".new");
    PathBuf::from(beside)
}

/// What the real voice is told of its eyes: where their grant goes, `voice/camera_permit`, as the product's unit names
/// it (a voice given eyes takes a look, `sight::looks`), and the lamp's own `/run`, where a `sim-paths` voice finds the
/// eyes' frame and keeps its still.
pub fn voice_environment(dir: &Path) -> Vec<(String, String)> {
    vec![
        (
            "LAMP_EYES_PERMIT_SOCKET".to_owned(),
            CameraPermit::TOPIC.to_owned(),
        ),
        (
            RUN_ENVIRONMENT.to_owned(),
            dir.join(RUN).display().to_string(),
        ),
    ]
}

/// Which cameras are open: `(the simulated head, the host's webcam)`. The always switch or a client's mark opens both; the voice's permit (`voice/camera_permit`) opens
/// only the simulated head, and only when `--camera` is on: the host's own webcam is never opened for the voice's listening. So does a developer kit's
/// subscription to `camera/jpeg` (`kit`, [`kit_wants`]).
pub fn camera_open(
    always: bool,
    on_mark: bool,
    marked: bool,
    permitted: bool,
    kit: bool,
) -> (bool, bool) {
    let host = always || (on_mark && marked);
    (host || (on_mark && (permitted || kit)), host)
}

/// The container names the file the developer kit's bridge writes while a client is subscribed to `camera/jpeg` (`LAMP_BRIDGE_CAMERA_WANTED`).
pub const KIT_WANTED_ENVIRONMENT: &str = "LAMP_SIM_CAMERA_WANTED";
/// A write older than this is a subscription that ended (the bridge writes every 200 ms).
const KIT_WANTED_FOR: Duration = Duration::from_millis(1_500);

/// Whether the kit's file was written a moment ago.
pub fn kit_wants(file: Option<&Path>, now: SystemTime) -> bool {
    file.and_then(|file| {
        std::fs::metadata(file)
            .and_then(|meta| meta.modified())
            .ok()
    })
    .is_some_and(|at| now.duration_since(at).unwrap_or_default() < KIT_WANTED_FOR)
}

/// When the voice last said the camera may be open (a yes on `voice/camera_permit`, repeated every 0.5 s while the microphone is
/// permitted), in unix milliseconds; 0 after a no. One lamp to a process.
static PERMITTED_AT_MS: AtomicU64 = AtomicU64::new(0);
/// The real eyes close when the permission has not come for a second and a half.
const PERMIT_FOR_MS: u64 = 1_500;
/// When the ring last saw the host camera wanted (a client's mark with `--camera`, or `--camera=always`), in unix milliseconds; 0 when not.
static HOST_AT_MS: AtomicU64 = AtomicU64::new(0);
/// When the ring last saw the developer kit want the camera ([`kit_wants`]), in unix milliseconds; 0 when not.
static KIT_AT_MS: AtomicU64 = AtomicU64::new(0);

/// `at` set to now while `wanted`, else to 0.
fn note(at: &AtomicU64, wanted: bool) {
    at.store(
        if wanted {
            unix_ms(SystemTime::now()).max(1)
        } else {
            0
        },
        Ordering::Relaxed,
    );
}

/// Whether `at` was set within the last [`PERMIT_FOR_MS`] of `now`.
fn recent(at: &AtomicU64, now: SystemTime) -> bool {
    let at = at.load(Ordering::Relaxed);
    at != 0 && unix_ms(now).saturating_sub(at) < PERMIT_FOR_MS
}

/// The ring says, every tick, whether the host camera is wanted (the second of [`camera_open`]'s answers): a mark or the always switch keep the eyes
/// open as the voice's permit does.
pub fn note_host(wanted: bool) {
    note(&HOST_AT_MS, wanted);
}

/// The ring says, every tick, whether the developer kit wants the camera ([`kit_wants`]): a kit program reading `camera/jpeg` keeps the eyes open
/// as the voice's permit does, so the bridge, which reads only `camera/image`, gets the frames of the camera that opened for it (the simulated
/// head, the page's) or the kit's test card ([`Frames::with_card`]).
pub fn note_kit(wanted: bool) {
    note(&KIT_AT_MS, wanted);
}

/// Whether the developer kit wants the camera at `now`, as the ring last said ([`note_kit`]).
pub fn kit_looking(now: SystemTime) -> bool {
    recent(&KIT_AT_MS, now)
}

/// Whether any permission to see is in force at `now`: the voice's permit, the host camera's mark/always or the kit asking. A frame is written and
/// said only then.
pub fn open(now: SystemTime) -> bool {
    permitted(now) || recent(&HOST_AT_MS, now) || kit_looking(now)
}

fn unix_ms(now: SystemTime) -> u64 {
    now.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

fn unix_us(now: SystemTime) -> u64 {
    now.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_micros() as u64)
}

/// A grant on `voice/camera_permit` (`lamp_msgs::CameraPermit`): what the voice says to the eyes, yes or no. Anything
/// else is not one.
pub fn permit(message: &lamp_bus::Message) -> Option<bool> {
    message
        .parse::<CameraPermit>()
        .ok()
        .map(|grant| grant.allowed)
}

/// Whether the voice lets the camera be open now, as the real eyes take it: a yes within the last 1.5 s.
pub fn permitted(now: SystemTime) -> bool {
    let at = PERMITTED_AT_MS.load(Ordering::Relaxed);
    at != 0 && unix_ms(now).saturating_sub(at) < PERMIT_FOR_MS
}

/// Whether `jpeg` begins with a start of image and ends with an end of image, as every frame the eyes keep does
/// (`lamp_eyes::kept::whole_jpeg`).
fn whole_jpeg(jpeg: &[u8]) -> bool {
    jpeg.len() >= 4 && jpeg.starts_with(&[0xff, 0xd8]) && jpeg.ends_with(&[0xff, 0xd9])
}

/// The camera's pictures as `camera/image` frames: the lamp's picture file, the eyes' file and topic
/// ([`CameraImage`]), the permission each frame goes under, and the kit's test card, if this lamp has one.
pub struct Frames {
    image: CameraImage,
    /// The simulator's own picture file (`DIR/sight.jpg`): only these eyes read it.
    sight: PathBuf,
    /// The picture file's time when it was last said: each picture is said once.
    said: Option<SystemTime>,
    /// Since when a permission has been in force; none while none is.
    since: Option<SystemTime>,
    /// One more at each permission's beginning: a frame goes only under the one it was read under.
    hold: u64,
    /// The kit's test card ([`Self::with_card`]); none on a lamp with a camera asked for.
    card: Option<Vec<u8>>,
    /// When the card was last said, while the eyes' file holds it; none while it does not.
    card_said: Option<std::time::Instant>,
}

impl Frames {
    /// The lamp's picture (`DIR/sight.jpg`) said on `bus` with the eyes' file under the lamp's `/run` ([`image_file`],
    /// in [`run_folder`]'s folder).
    pub fn new(bus: &Bus, dir: &Path) -> io::Result<Frames> {
        Ok(Frames {
            image: CameraImage::new(bus, &image_file(dir))?,
            sight: dir.join("sight.jpg"),
            said: None,
            since: None,
            hold: 0,
            card: None,
            card_said: None,
        })
    }

    /// With the developer kit's test card (`lamp-sim run --kit` with no camera asked for, kit_stand_ins.rs
    /// `test_card`): on a turn told the card is the picture ([`Self::step`]'s `card`: the kit asks and no page holds
    /// a camera), the card is said in place of the lamp's picture, by these eyes and no other writer of their file:
    /// written beside the eyes' file and renamed over it, said by `eyes` with that file, its size and the write's
    /// time, again every [`CARD_EVERY`], under the permission in force as any frame. So while the kit watches, the card
    /// is the simulated lamp's camera picture for every reader of `camera/image` (lamp-control's snapshot and stream,
    /// the voice's look, the kit's `camera/jpeg`); on the first turn it is not, it goes at once.
    pub fn with_card(mut self, card: Option<Vec<u8>>) -> Frames {
        self.card = card;
        self
    }

    /// One turn of the eyes, a permission in force while `open()` says so (asked again before the frame is written,
    /// before it is renamed into place and before it is said, as the real eyes ask their hold). With one: the picture
    /// made since the last one said, whole, at most [`FRESH`] old and made since the permission began, written and said,
    /// its capture the picture file's time; or, while `card` says the kit's test card is the picture and this lamp has
    /// one ([`Self::with_card`]), the card. Without one: the eyes' file and anything beside it are gone, and nothing is
    /// said. Whether a frame was said.
    pub fn step(&mut self, open: &dyn Fn() -> bool, card: bool) -> bool {
        if !open() {
            if self.since.take().is_some() {
                self.image.closed();
            }
            self.card_said = None;
            self.image.alive(None);
            return false;
        }
        if self.since.is_none() {
            self.since = Some(SystemTime::now());
            self.hold += 1;
        }
        let hold = self.hold;
        let held = || open().then_some(hold);
        let card = self.card.as_deref().filter(|_| card);
        // The card is no longer the picture: it goes at once, whatever else keeps the eyes open.
        if card.is_none() && self.card_said.take().is_some() {
            self.image.closed();
        }
        self.image.alive(held());
        if let Some(card) = card {
            if self.card_said.is_some_and(|at| at.elapsed() < CARD_EVERY) {
                return false;
            }
            self.card_said = Some(std::time::Instant::now());
            let now = SystemTime::now();
            let now_us = lamp_ipc::monotonic_us();
            return self
                .image
                .frame_at(card, now_us, hold, &held, now_us, unix_us(now));
        }
        let Some((jpeg, made)) = self.newest() else {
            return false;
        };
        self.said = Some(made);
        let now = SystemTime::now();
        let now_us = lamp_ipc::monotonic_us();
        let age_us = now.duration_since(made).unwrap_or_default().as_micros() as u64;
        let captured_us = now_us.saturating_sub(age_us).max(1);
        self.image
            .frame_at(&jpeg, captured_us, hold, &held, now_us, unix_us(now))
    }

    /// The picture made since the last one said and since the permission began, at most [`FRESH`] old, whole and of
    /// no more bytes than any frame the eyes keep (`camera_image::MOST_BYTES`): its bytes and when it was made.
    fn newest(&self) -> Option<(Vec<u8>, SystemTime)> {
        let file = std::fs::File::open(&self.sight).ok()?;
        let made = file.metadata().ok()?.modified().ok()?;
        if self.said.is_some_and(|said| made <= said)
            || self.since.is_some_and(|since| made < since)
        {
            return None;
        }
        if SystemTime::now().duration_since(made).unwrap_or_default() > FRESH {
            return None;
        }
        let mut jpeg = Vec::new();
        file.take(camera_image::MOST_BYTES as u64 + 1)
            .read_to_end(&mut jpeg)
            .ok()?;
        (jpeg.len() <= camera_image::MOST_BYTES && whole_jpeg(&jpeg)).then_some((jpeg, made))
    }

    /// The end of the eyes: the file and anything beside it go.
    pub fn close(&mut self) {
        self.since = None;
        self.card_said = None;
        self.image.closed();
    }
}

/// The eyes' thread and subscription: while it lives the voice's permits are heard and the camera's frames said; dropping it (the lamp's end)
/// stops the thread, removes the eyes' file and the voice's still (as the voice's unit removes it after any stop).
pub struct Eyes {
    dir: PathBuf,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Eyes {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let still = voice_still(&self.dir);
        let _ = std::fs::remove_file(&still);
        let _ = std::fs::remove_file(beside(&still));
    }
}

/// The lamp's `/run` made ready ([`run_folder`]), `voice/camera_permit` subscribed to and `camera/image` declared on the bus at `bus_root`: the permits are
/// heard and the frames said on a thread for as long as the returned [`Eyes`] lives, with the kit's test card `card`, if given, said while the kit
/// asks ([`note_kit`]) and no page holds a camera ([`Frames::with_card`]). Started before lamp-control, whose camera is these frames, for the lamp's
/// whole run.
pub fn start(dir: &Path, bus_root: &Path, card: Option<Vec<u8>>) -> io::Result<Eyes> {
    run_folder(dir)?;
    let bus = Bus::new(bus_root)?;
    let mut frames = Frames::new(&bus, dir)?.with_card(card);
    let mut grants = bus.subscribe_typed(CameraPermit::TOPIC, SUBSCRIBER, CameraPermit::TYPE)?;
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop);
    let thread = std::thread::Builder::new()
        .name("eyes".to_owned())
        .spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                match grants.recv(EVERY) {
                    Ok(Some(message)) => {
                        // An expired grant is never handed over; a kept one is, as datagrams are.
                        if let Some(yes) = permit(&message) {
                            PERMITTED_AT_MS.store(
                                if yes { unix_ms(SystemTime::now()) } else { 0 },
                                Ordering::Relaxed,
                            );
                        }
                    }
                    Ok(None) => {}
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
                // The card is the picture while the kit asks and no page holds a camera (a page that does gives its own).
                let card = kit_looking(SystemTime::now()) && !crate::page::connected();
                frames.step(&|| open(SystemTime::now()), card);
            }
            frames.close();
        })?;
    Ok(Eyes {
        dir: dir.to_owned(),
        stop,
        thread: Some(thread),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_msgs::ImageRef;
    use std::cell::Cell;
    use std::os::unix::fs::PermissionsExt as _;

    /// `PERMITTED_AT_MS`, `HOST_AT_MS` and `KIT_AT_MS` are the process's own: the tests that set them, or start the eyes' thread, take turns.
    static PERMIT: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// A lamp's folder and a bus of the test's own, short for the bus's sockets.
    fn scratch(name: &str) -> (PathBuf, PathBuf) {
        let root = crate::test_root().join(format!("lsm-eyes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("lamp");
        std::fs::create_dir_all(&dir).unwrap();
        (root, dir)
    }

    /// A real JPEG of `width` by `height`, as the MuJoCo head camera writes one.
    fn jpeg(width: u16, height: u16) -> Vec<u8> {
        let rgb = vec![128u8; usize::from(width) * usize::from(height) * 3];
        let mut out = Vec::new();
        jpeg_encoder::Encoder::new(&mut out, 80)
            .encode(&rgb, width, height, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        out
    }

    /// The camera's picture, written as the world writes it (beside, then renamed), its time `made`.
    fn picture(dir: &Path, bytes: &[u8], made: SystemTime) {
        let part = dir.join("sight.tmp.jpg");
        std::fs::write(&part, bytes).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&part)
            .unwrap()
            .set_modified(made)
            .unwrap();
        std::fs::rename(&part, dir.join("sight.jpg")).unwrap();
    }

    /// A moment from now, for a picture made after everything before it (a file's time may be a few ms coarse).
    fn later() -> SystemTime {
        std::thread::sleep(Duration::from_millis(15));
        SystemTime::now()
    }

    /// The last `camera/image` message on the bus, and its frame.
    fn said(bus: &Bus) -> Option<(lamp_bus::Message, ImageRef)> {
        let message = bus.latest(ImageRef::TOPIC).unwrap()?;
        let image = message.parse::<ImageRef>().unwrap();
        Some((message, image))
    }

    #[test]
    fn the_camera_is_open_for_a_second_and_a_half_after_a_yes_and_shut_by_a_no() {
        let _turn = PERMIT.lock().unwrap_or_else(|e| e.into_inner());
        let message = |payload: &[u8]| lamp_bus::Message {
            header: lamp_bus::Header {
                topic: CameraPermit::TOPIC.into(),
                kind: lamp_bus::Kind::Latest,
                enc: lamp_bus::JSON.into(),
                type_name: Some(CameraPermit::TYPE.into()),
                source: "voice".into(),
                boot: "0123456789abcdef".into(),
                seq: 1,
                at_us: 1,
                at_unix_ms: 1,
                expires_ms: None,
                clock: None,
            },
            payload: payload.to_vec(),
            gap: 0,
            publisher_restarted: false,
            expired: false,
        };
        assert_eq!(permit(&message(br#"{"allowed":true}"#)), Some(true));
        assert_eq!(
            permit(&message(br#"{"allowed":false,"close_receipt":4}"#)),
            Some(false)
        );
        assert_eq!(
            permit(&message(br#"{"look_full":3}"#)),
            None,
            "no still is asked of these eyes"
        );
        PERMITTED_AT_MS.store(unix_ms(SystemTime::now()), Ordering::Relaxed);
        assert!(permitted(SystemTime::now()));
        assert!(
            !permitted(SystemTime::now() + Duration::from_secs(2)),
            "no yes for 1.5 s: the eyes close"
        );
        PERMITTED_AT_MS.store(0, Ordering::Relaxed);
        assert!(!permitted(SystemTime::now()), "a no shuts it at once");
    }

    /// The lamp's `/run` is the product's under the lamp's folder: the eyes' file is lamp-eyes' own path there, the
    /// voice's still its own, and the voice is told the folder by the name a `sim-paths` voice reads.
    #[test]
    fn the_lamps_run_holds_the_products_paths_and_the_voice_is_told_it() {
        assert_eq!(
            format!("/run/{VOICE_STILL}"),
            lamp_voice::look_topic::STILL_FILE
        );
        assert_eq!(camera_image::PATH, lamp_voice::look_topic::EYES_IMAGE);
        assert_eq!(RUN_ENVIRONMENT, lamp_voice::look_topic::SIM_RUN_ENVIRONMENT);
        assert_eq!(
            lamp_eyes::bus_out::SOURCE,
            lamp_voice::look_topic::EYES_SOURCE
        );
        let (root, dir) = scratch("run");
        assert_eq!(
            image_file(&dir),
            dir.join("run/lampos-eyes-image/camera.jpg")
        );
        assert_eq!(voice_still(&dir), dir.join("run/lampos-voice/look.jpg"));
        std::fs::create_dir_all(dir.join("run/lampos-voice")).unwrap();
        std::fs::write(dir.join("run/lampos-voice/look.jpg"), b"old").unwrap();
        let run = run_folder(&dir).unwrap();
        assert_eq!(run, dir.join(RUN));
        assert!(
            !voice_still(&dir).exists(),
            "an earlier run's still is gone"
        );
        for folder in ["run", "run/lampos-voice", "run/lampos-eyes-image"] {
            let mode = std::fs::metadata(dir.join(folder))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o700, "{folder}");
        }
        let given = voice_environment(&dir);
        let value = |name: &str| {
            given
                .iter()
                .find(|(named, _)| named == name)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            value(lamp_voice::body_link::EYES_ENVIRONMENT).as_deref(),
            Some(CameraPermit::TOPIC)
        );
        assert_eq!(
            value(RUN_ENVIRONMENT),
            Some(dir.join(RUN).display().to_string())
        );
        assert!(
            given.iter().all(|(name, _)| !name.contains("LOOK_FILE")),
            "the voice reads no file of the eyes' for a look: {given:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The eyes' start removes only what an earlier run left of their frame and the voice's still, each with its file
    /// beside it, by name: anything else in `DIR/run` (a file of the developer's beside a stale still, in the folders or
    /// deeper) stays, and the folders are made 0700 again. A link or a file where one of its folders goes is refused, and
    /// nothing is removed through it.
    #[test]
    fn the_lamps_run_loses_only_the_eyes_frame_and_the_voices_still() {
        let (root, dir) = scratch("sentinel");
        run_folder(&dir).unwrap();
        let (frame, still) = (image_file(&dir), voice_still(&dir));
        let left = [frame.clone(), beside(&frame), still.clone(), beside(&still)];
        for file in &left {
            std::fs::write(file, b"stale").unwrap();
        }
        let sentinels = [
            dir.join("run/sentinel"),
            dir.join("run/lampos-voice/sentinel.jpg"),
            dir.join("run/lampos-eyes-image/sentinel.jpg"),
            dir.join("run/other/sentinel"),
        ];
        for sentinel in &sentinels {
            std::fs::create_dir_all(sentinel.parent().unwrap()).unwrap();
            std::fs::write(sentinel, b"the developer's").unwrap();
        }
        std::fs::set_permissions(dir.join(RUN), std::fs::Permissions::from_mode(0o755)).unwrap();
        run_folder(&dir).unwrap();
        for file in &left {
            assert!(!file.exists(), "{} is gone", file.display());
        }
        for sentinel in &sentinels {
            assert_eq!(
                std::fs::read(sentinel).unwrap(),
                b"the developer's",
                "{} stays",
                sentinel.display()
            );
        }
        for folder in ["run", "run/lampos-voice", "run/lampos-eyes-image"] {
            let mode = std::fs::metadata(dir.join(folder))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o700, "{folder}");
        }
        // A link in the voice's folder's place: refused, and the still where it leads stays.
        let elsewhere = root.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("look.jpg"), b"not the lamp's").unwrap();
        std::fs::remove_dir_all(dir.join("run/lampos-voice")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, dir.join("run/lampos-voice")).unwrap();
        assert!(run_folder(&dir).is_err(), "a link is refused");
        assert!(elsewhere.join("look.jpg").exists());
        // A file in the lamp's `/run`'s place: refused, and left as it is.
        std::fs::remove_dir_all(dir.join(RUN)).unwrap();
        std::fs::write(dir.join(RUN), b"a file").unwrap();
        assert!(run_folder(&dir).is_err(), "a file is refused");
        assert_eq!(std::fs::read(dir.join(RUN)).unwrap(), b"a file");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// While permitted, each new picture is written to the eyes' file (whole, 0640, as lamp-eyes keeps it) and said on
    /// `camera/image` by `eyes`, naming that file with its size and the picture's time; the same picture is said once, a
    /// stale, broken or earlier one never.
    #[test]
    fn a_new_picture_is_written_to_the_eyes_file_and_said_on_camera_image_once() {
        let (root, dir) = scratch("frames");
        run_folder(&dir).unwrap();
        let bus = Bus::new(root.join("bus")).unwrap();
        let mut frames = Frames::new(&bus, &dir).unwrap();
        let yes = || true;
        assert!(!frames.step(&yes, false), "no picture yet");
        assert!(said(&bus).is_none());
        let first = jpeg(64, 48);
        let made = SystemTime::now();
        picture(&dir, &first, made);
        assert!(frames.step(&yes, false));
        let (message, image) = said(&bus).unwrap();
        assert_eq!(message.header.source, "eyes");
        assert_eq!(image.path, image_file(&dir).display().to_string());
        assert_eq!((image.width, image.height), (64, 48));
        assert_eq!(image.encoding, "jpeg");
        assert!(image.check().is_ok());
        let made_s = made.duration_since(UNIX_EPOCH).unwrap().as_secs_f64();
        assert!(
            (image.stamp - made_s).abs() < 0.005,
            "{} {made_s}",
            image.stamp
        );
        // When it was captured, as the voice reads it from the header (`look_topic::Said::captured_us`): the picture's time.
        let said_unix_us = message.header.at_unix_ms * 1_000;
        let captured_us = message
            .header
            .at_us
            .saturating_sub(said_unix_us.saturating_sub((image.stamp * 1e6) as u64));
        let age_us = lamp_ipc::monotonic_us().saturating_sub(captured_us);
        assert!(age_us < 1_000_000, "{age_us}");
        let file = image_file(&dir);
        assert_eq!(std::fs::read(&file).unwrap(), first);
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
        // Written no later than it was said (the voice passes over a frame renamed over since its message).
        let written_us = unix_us(std::fs::metadata(&file).unwrap().modified().unwrap());
        assert!(written_us <= said_unix_us + 1_000);
        let seq = message.header.seq;
        assert!(!frames.step(&yes, false), "the same picture is said once");
        assert_eq!(said(&bus).unwrap().0.header.seq, seq);
        // A later picture is said with its own size.
        let second = jpeg(32, 24);
        picture(&dir, &second, later());
        assert!(frames.step(&yes, false));
        let (message, image) = said(&bus).unwrap();
        assert!(message.header.seq > seq);
        assert_eq!((image.width, image.height), (32, 24));
        assert_eq!(std::fs::read(&file).unwrap(), second);
        // A picture made 2 s ago is not what the camera sees now, and a broken one is not a frame.
        picture(
            &dir,
            &jpeg(16, 16),
            SystemTime::now() - Duration::from_secs(2),
        );
        assert!(!frames.step(&yes, false), "stale");
        picture(&dir, &first[..first.len() - 2], later());
        assert!(!frames.step(&yes, false), "not whole");
        assert_eq!(std::fs::read(&file).unwrap(), second);
        drop(frames);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Without a permission nothing is written or said; the file goes the moment the permission goes, a picture made
    /// while there was none is never said, and the next permission says the next picture.
    #[test]
    fn without_a_permission_the_file_goes_and_nothing_is_said() {
        let (root, dir) = scratch("revoked");
        run_folder(&dir).unwrap();
        let bus = Bus::new(root.join("bus")).unwrap();
        let mut frames = Frames::new(&bus, &dir).unwrap();
        let file = image_file(&dir);
        picture(&dir, &jpeg(64, 48), SystemTime::now());
        assert!(
            !frames.step(&|| false, false),
            "no permission: nothing said"
        );
        assert!(said(&bus).is_none());
        assert!(!file.exists(), "nor written");
        // The picture was made before the permission: not said under it.
        std::thread::sleep(Duration::from_millis(15));
        assert!(!frames.step(&|| true, false));
        assert!(said(&bus).is_none());
        picture(&dir, &jpeg(64, 48), later());
        assert!(frames.step(&|| true, false));
        assert!(file.exists());
        let seq = said(&bus).unwrap().0.header.seq;
        // The permission goes: the file at once, and nothing more is said.
        assert!(!frames.step(&|| false, false));
        assert!(!file.exists(), "the permission went: the file with it");
        picture(&dir, &jpeg(64, 48), later());
        assert!(!frames.step(&|| false, false));
        assert!(!file.exists());
        assert_eq!(said(&bus).unwrap().0.header.seq, seq);
        // The next permission: what was made while there was none is still not said.
        std::thread::sleep(Duration::from_millis(15));
        assert!(!frames.step(&|| true, false), "made before this permission");
        assert_eq!(said(&bus).unwrap().0.header.seq, seq);
        // A permission that ends while a frame is put in place (it holds for the turn's first three asks, and is gone
        // by the rename): the frame is not said, and nothing of it stays.
        let asked = Cell::new(0);
        let ending = || {
            asked.set(asked.get() + 1);
            asked.get() <= 3
        };
        picture(&dir, &jpeg(64, 48), later());
        assert!(!frames.step(&ending, false));
        assert!(asked.get() > 3);
        assert_eq!(said(&bus).unwrap().0.header.seq, seq);
        assert!(!file.exists());
        let mut beside = file.clone().into_os_string();
        beside.push(".new");
        assert!(!Path::new(&beside).exists());
        drop(frames);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The real voice's keeper (`lamp_voice::look_topic::Keeper`, at the paths a `sim-paths` voice is told) takes a frame
    /// these eyes said as a look's still, by every check it holds a lamp's eyes to (source, path, age, capture after the
    /// ask and the permission, a whole JPEG of the size said, written no later than said), and keeps it with the ask's id.
    #[test]
    fn the_voices_keeper_takes_a_frame_these_eyes_said_as_a_looks_still() {
        use lamp_voice::look_topic::{Keeper, Offered, Said};
        let (root, dir) = scratch("keeper");
        run_folder(&dir).unwrap();
        let bus = Bus::new(root.join("bus")).unwrap();
        let mut frames = Frames::new(&bus, &dir).unwrap();
        let mut keeper = Keeper::new(voice_still(&dir), image_file(&dir));
        // Asked and permitted half a second ago: the voice reads a frame's capture from its header's clock, said after
        // the frame's file was written, so a loaded machine's write must not make it look captured before the ask.
        let asked_us = lamp_ipc::monotonic_us().saturating_sub(500_000);
        keeper.permit(true, asked_us);
        keeper.ask(42, asked_us);
        // No body on this bus: nothing to wait for (`head_settle::Head::Absent`).
        keeper.body(lamp_msgs::head_settle::Head::Absent, asked_us);
        assert!(!frames.step(&|| true, false));
        picture(&dir, &jpeg(64, 48), later());
        assert!(frames.step(&|| true, false));
        let (message, image) = said(&bus).unwrap();
        let said = Said {
            image: &image,
            source: &message.header.source,
            at_us: message.header.at_us,
            at_unix_ms: message.header.at_unix_ms,
        };
        assert_eq!(
            keeper.frame(&said, lamp_ipc::monotonic_us(), unix_us(SystemTime::now())),
            Offered::Kept
        );
        let still = std::fs::read(voice_still(&dir)).unwrap();
        assert_eq!(lamp_voice::sight::still_id(&still), Some(42));
        drop(keeper);
        drop(frames);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The thread as a lamp runs it: the voice's yes on `voice/camera_permit` opens the eyes and the picture is said; its
    /// no removes the file at once; the lamp's end removes the file and the voice's still.
    #[test]
    fn the_voices_yes_says_the_frames_and_its_no_and_the_end_remove_them() {
        let _turn = PERMIT.lock().unwrap_or_else(|e| e.into_inner());
        note_host(false);
        note_kit(false);
        PERMITTED_AT_MS.store(0, Ordering::Relaxed);
        let (root, dir) = scratch("socket");
        let bus = Bus::new(root.join("bus")).unwrap();
        let eyes = start(&dir, &root.join("bus"), None).unwrap();
        let mut client = bus
            .publisher_declared(CameraPermit::TOPIC, &CameraPermit::declaration(), "voice")
            .unwrap();
        let mut say = |allowed| {
            client
                .publish_json(
                    lamp_bus::monotonic_us(),
                    &CameraPermit {
                        allowed,
                        close_receipt: None,
                    },
                )
                .unwrap();
        };
        say(true);
        std::thread::sleep(Duration::from_millis(100));
        picture(&dir, &jpeg(64, 48), SystemTime::now());
        let file = image_file(&dir);
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while said(&bus).is_none() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        let (message, image) = said(&bus).expect("a frame said under the voice's yes");
        assert_eq!(message.header.source, "eyes");
        assert_eq!(image.path, file.display().to_string());
        assert!(file.exists());
        say(false);
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while file.exists() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!file.exists(), "a no: the file is gone");
        say(true);
        std::fs::write(voice_still(&dir), b"the voice's still").unwrap();
        drop(eyes);
        assert!(!file.exists(), "the end: the eyes' file is gone");
        assert!(!voice_still(&dir).exists(), "and the voice's still");
        PERMITTED_AT_MS.store(0, Ordering::Relaxed);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_voice_s_permit_opens_the_simulated_head_and_never_the_host_webcam() {
        // (always, on_mark, marked, permitted) -> (head, host)
        assert_eq!(
            camera_open(false, true, false, true, false),
            (true, false),
            "a permit: the head only"
        );
        assert_eq!(
            camera_open(false, true, true, false, false),
            (true, true),
            "a client's mark: both"
        );
        assert_eq!(
            camera_open(true, false, false, false, false),
            (true, true),
            "always: both"
        );
        assert_eq!(
            camera_open(false, false, false, true, false),
            (false, false),
            "no --camera: a permit opens nothing"
        );
        assert_eq!(
            camera_open(false, true, false, false, false),
            (false, false),
            "nobody asks: shut"
        );
    }

    #[test]
    fn a_clients_mark_or_the_always_switch_keeps_the_eyes_open_without_the_voice() {
        let _turn = PERMIT.lock().unwrap_or_else(|e| e.into_inner());
        PERMITTED_AT_MS.store(0, Ordering::Relaxed);
        note_kit(false);
        note_host(true);
        assert!(open(SystemTime::now()), "a host camera wanted: open");
        note_host(false);
        assert!(!open(SystemTime::now()), "no mark any more: shut");
    }

    /// The developer kit asking (the ring's [`note_kit`]) opens the eyes with no voice and no mark, as their thread
    /// runs on a lamp: the lamp's picture is said on `camera/image`, where the kit's bridge reads it, for as long as the
    /// kit asks; when it stops, the file goes at once. It opens no camera of its own (that is [`camera_open`]'s).
    #[test]
    fn the_stand_in_eyes_say_frames_while_only_the_kit_wants_them() {
        let _turn = PERMIT.lock().unwrap_or_else(|e| e.into_inner());
        PERMITTED_AT_MS.store(0, Ordering::Relaxed);
        note_host(false);
        note_kit(false);
        assert!(!open(SystemTime::now()) && !kit_looking(SystemTime::now()));
        note_kit(true);
        assert!(open(SystemTime::now()) && kit_looking(SystemTime::now()));
        assert!(
            !kit_looking(SystemTime::now() + Duration::from_secs(2)),
            "a kit that stopped asking 1.5 s ago is not looking"
        );
        let (root, dir) = scratch("kit");
        let bus = Bus::new(root.join("bus")).unwrap();
        let eyes = start(&dir, &root.join("bus"), None).unwrap();
        let file = image_file(&dir);
        // The eyes open on their first turn; a picture made after it.
        std::thread::sleep(Duration::from_millis(100));
        note_kit(true);
        picture(&dir, &jpeg(64, 48), SystemTime::now());
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while said(&bus).is_none() && std::time::Instant::now() < until {
            note_kit(true);
            std::thread::sleep(Duration::from_millis(20));
        }
        let (message, image) = said(&bus).expect("a frame said while only the kit asks");
        assert_eq!(message.header.source, "eyes");
        assert_eq!(image.path, file.display().to_string());
        assert_eq!((image.width, image.height), (64, 48));
        assert_eq!(
            Path::new(&image.path).parent(),
            Some(image_folder(&dir).as_path()),
            "in the folder lamp-control is given"
        );
        note_kit(false);
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while file.exists() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!file.exists(), "the kit stopped asking: the file is gone");
        drop(eyes);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The kit's test card (`lamp-sim run --kit` with no camera asked for) is said by these eyes as their frame while
    /// the kit asks: written to the eyes' file (whole, 0640) and said on `camera/image` by `eyes` with that file, the
    /// card's size and the write's time, again every [`CARD_EVERY`]; the moment the kit stops asking it goes, even with
    /// another permission in force, and the lamp's own pictures are said again. A lamp with no card says only those.
    #[test]
    fn the_kits_test_card_is_said_on_camera_image_while_the_kit_wants_it_and_gone_after() {
        let (root, dir) = scratch("card");
        run_folder(&dir).unwrap();
        let bus = Bus::new(root.join("bus")).unwrap();
        let card = crate::kit_stand_ins::test_card().unwrap();
        let mut frames = Frames::new(&bus, &dir)
            .unwrap()
            .with_card(Some(card.clone()));
        let file = image_file(&dir);
        let yes = || true;
        assert!(!frames.step(&yes, false), "the kit does not ask: no card");
        assert!(said(&bus).is_none() && !file.exists());
        let before = SystemTime::now();
        assert!(frames.step(&yes, true));
        let after = SystemTime::now();
        let stepped = std::time::Instant::now();
        let (message, image) = said(&bus).unwrap();
        assert_eq!(message.header.source, "eyes");
        assert_eq!(image.path, file.display().to_string());
        assert_eq!((image.width, image.height), (320, 240));
        assert_eq!(image.encoding, "jpeg");
        assert!(image.check().is_ok());
        let seconds = |at: SystemTime| at.duration_since(UNIX_EPOCH).unwrap().as_secs_f64();
        assert!(
            image.stamp >= seconds(before) - 0.005 && image.stamp <= seconds(after) + 0.005,
            "its time is the write's: {} in {}..{}",
            image.stamp,
            seconds(before),
            seconds(after)
        );
        assert_eq!(std::fs::read(&file).unwrap(), card);
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
        let seq = message.header.seq;
        // Not again before CARD_EVERY: judged only while it has not passed,
        // since a loaded test machine can take that long over the checks above.
        let again_now = frames.step(&yes, true);
        if stepped.elapsed() < CARD_EVERY {
            assert!(!again_now, "not again before CARD_EVERY");
        }
        std::thread::sleep(CARD_EVERY + Duration::from_millis(20));
        assert!(frames.step(&yes, true), "again after it");
        let (message, again) = said(&bus).unwrap();
        assert!(message.header.seq > seq && again.stamp > image.stamp);
        let seq = message.header.seq;
        // The kit stops asking while another permission keeps the eyes open: the card goes at once, unsaid again.
        assert!(!frames.step(&yes, false));
        assert!(!file.exists(), "the card is gone");
        let mut beside = file.clone().into_os_string();
        beside.push(".new");
        assert!(!Path::new(&beside).exists());
        assert_eq!(said(&bus).unwrap().0.header.seq, seq);
        // The lamp's own picture is said again.
        picture(&dir, &jpeg(64, 48), later());
        assert!(frames.step(&yes, false));
        assert_eq!(said(&bus).unwrap().1.width, 64);
        // The kit asks again, then every permission ends: the card is said, then gone.
        assert!(frames.step(&yes, true));
        assert_eq!(std::fs::read(&file).unwrap(), card);
        assert!(!frames.step(&|| false, true));
        assert!(!file.exists());
        drop(frames);
        // A lamp with no card (a camera asked for): the kit's asking says only the lamp's pictures, and there is none new.
        let mut plain = Frames::new(&bus, &dir).unwrap();
        assert!(!plain.step(&yes, true));
        assert!(!file.exists());
        drop(plain);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_kit_subscription_opens_only_the_simulated_head_and_only_while_it_writes() {
        assert_eq!(
            camera_open(false, true, false, false, true),
            (true, false),
            "never the host's webcam"
        );
        assert_eq!(
            camera_open(false, false, false, false, true),
            (false, false),
            "no --camera, no camera"
        );
        let dir = std::env::temp_dir().join(format!("lamp-kit-wants-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("camera-wanted");
        let _ = std::fs::remove_file(&file);
        assert!(!kit_wants(None, SystemTime::now()));
        assert!(!kit_wants(Some(&file), SystemTime::now()), "never written");
        std::fs::write(&file, b"").unwrap();
        assert!(kit_wants(Some(&file), SystemTime::now()));
        assert!(
            !kit_wants(Some(&file), SystemTime::now() + Duration::from_secs(3)),
            "the writes stopped"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
