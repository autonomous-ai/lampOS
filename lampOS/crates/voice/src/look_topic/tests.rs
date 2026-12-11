use super::*;
use std::{os::unix::fs::PermissionsExt, path::PathBuf};

/// A folder of the test's own: short, since a subscriber's socket path
/// holds 103 bytes at most.
fn folder(name: &str) -> PathBuf {
    let root = PathBuf::from(format!("/tmp/{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

/// The start of a JPEG as a camera gives it: its frame header says
/// `width` by `height`, then the scan; `extra` bytes of scan to make it
/// as large as wanted.
fn jpeg(width: u16, height: u16, extra: usize) -> Vec<u8> {
    let mut out = vec![0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0];
    out.extend_from_slice(&[0xff, 0xc0, 0, 11, 8]);
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&[1, 1, 0x11, 0]);
    out.extend_from_slice(&[0xff, 0xda, 0, 2]);
    out.extend(std::iter::repeat_n(0x55, extra));
    out.extend_from_slice(&[0xff, 0xd9]);
    out
}

const SECOND: u64 = 1_000_000;
const MS: u64 = 1_000;
/// The wall clock and the monotonic one at the test's start.
const UNIX: u64 = 1_765_000_000 * SECOND;
const MONO: u64 = 50 * SECOND;

struct Place {
    root: PathBuf,
    still: PathBuf,
    image: PathBuf,
}

impl Place {
    fn new(name: &str) -> Self {
        let root = folder(name);
        let (still, image) = (root.join("look.jpg"), root.join("camera.jpg"));
        Self { root, still, image }
    }

    fn keeper(&self) -> Keeper {
        Keeper::new(self.still.clone(), self.image.clone())
    }

    /// The eyes' frame in place, and its message, captured at `at`.
    fn frame(&self, bytes: &[u8], at: u64) -> ImageRef {
        fs::write(&self.image, bytes).unwrap();
        fs::set_permissions(&self.image, fs::Permissions::from_mode(0o640)).unwrap();
        ImageRef {
            path: self.image.to_string_lossy().into_owned(),
            width: 1280,
            height: 960,
            encoding: "jpeg".into(),
            stamp: at as f64 / 1e6,
        }
    }

    fn still_id(&self) -> Option<u64> {
        fs::read(&self.still)
            .ok()
            .and_then(|jpeg| crate::sight::still_id(&jpeg))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_frame_marked_with_its_ask_is_read_back_as_that_asks_still() {
    let frame = jpeg(1280, 960, 100);
    let still = tagged(&frame, 1_765_000_000_042);
    assert_eq!(crate::sight::still_id(&still), Some(1_765_000_000_042));
    // The frame's own header is still where a reader finds it.
    assert_eq!(jpeg_size(&still), Some((1280, 960)));
    assert_eq!(&still[still.len() - frame.len() + 2..], &frame[2..]);
    assert_eq!(jpeg_size(b"not a jpeg"), None);
    assert_eq!(jpeg_size(&jpeg(0, 960, 0)), None);
}

/// The look's picture is the first frame captured after the head settled:
/// not one captured while it turned, not one from before the ask.
#[test]
fn the_still_is_the_first_frame_captured_after_the_head_settled() {
    let at = Place::new("lt-settle");
    let mut keeper = at.keeper();
    let frame = jpeg(1280, 960, 1_000);
    keeper.permit(true, UNIX - 10 * SECOND);
    keeper.ask(7, MONO, UNIX);
    // A frame from before the ask: never.
    let before = at.frame(&frame, UNIX - 30 * MS);
    assert_eq!(keeper.frame(&before, EYES_SOURCE, UNIX), Offered::Early);
    // The head turns: a frame captured meanwhile is not the look's.
    keeper.body(Head::Moving, MONO + 50 * MS);
    let turning = at.frame(&frame, UNIX + 60 * MS);
    assert_eq!(
        keeper.frame(&turning, EYES_SOURCE, UNIX + 70 * MS),
        Offered::Early
    );
    // It has moved, so a stopped reading must hold still 300 ms.
    keeper.body(Head::Stopped([0.0; 3]), MONO + 100 * MS);
    keeper.body(Head::Stopped([0.0; 3]), MONO + 400 * MS);
    // Captured before that settle (at 400 ms): passed over.
    let early = at.frame(&frame, UNIX + 380 * MS);
    assert_eq!(
        keeper.frame(&early, EYES_SOURCE, UNIX + 410 * MS),
        Offered::Early
    );
    assert!(!at.still.exists());
    // The first one after: the still, with the ask's id and its capture's
    // time on the file.
    let settled = at.frame(&frame, UNIX + 450 * MS);
    assert_eq!(
        keeper.frame(&settled, EYES_SOURCE, UNIX + 470 * MS),
        Offered::Kept
    );
    assert_eq!(at.still_id(), Some(7));
    assert!(!keeper.waiting());
    let modified = fs::metadata(&at.still).unwrap().modified().unwrap();
    assert_eq!(
        modified,
        SystemTime::UNIX_EPOCH + Duration::from_micros(UNIX + 450 * MS)
    );
    assert_eq!(
        fs::metadata(&at.still).unwrap().permissions().mode() & 0o777,
        0o600
    );
    // Taken once: the next frame is no look's.
    let next = at.frame(&frame, UNIX + 550 * MS);
    assert_eq!(
        keeper.frame(&next, EYES_SOURCE, UNIX + 560 * MS),
        Offered::NotWanted
    );
    assert_eq!(at.still_id(), Some(7));
}

/// With no body on the bus the head is not waited for: the first frame
/// captured after the ask is the still, as the eyes take it.
#[test]
fn with_no_body_the_first_frame_after_the_ask_is_taken() {
    let at = Place::new("lt-nobody");
    let mut keeper = at.keeper();
    keeper.permit(true, UNIX - SECOND);
    keeper.ask(8, MONO, UNIX);
    keeper.body(Head::Absent, MONO + 20 * MS);
    let image = at.frame(&jpeg(1280, 960, 10), UNIX + 30 * MS);
    assert_eq!(
        keeper.frame(&image, EYES_SOURCE, UNIX + 40 * MS),
        Offered::Kept
    );
    assert_eq!(at.still_id(), Some(8));
}

/// Each frame that is not the eyes' camera's, or is stale, too large or not
/// the size its message says, is passed over, and the next good one taken.
#[test]
fn a_frame_that_fails_a_check_is_passed_over_for_the_next() {
    let at = Place::new("lt-checks");
    let mut keeper = at.keeper();
    keeper.permit(true, UNIX - SECOND);
    keeper.ask(9, MONO, UNIX);
    keeper.body(Head::Stopped([0.0; 3]), MONO);
    let good = jpeg(1280, 960, 10);
    let now = UNIX + 2 * SECOND;
    let fresh = UNIX + 1_500 * MS;
    // Not the eyes'.
    let image = at.frame(&good, fresh);
    assert_eq!(
        keeper.frame(&image, "bridge", now),
        Offered::Refused("not the eyes' frame")
    );
    let mut elsewhere = image.clone();
    elsewhere.path = "/etc/passwd".into();
    assert_eq!(
        keeper.frame(&elsewhere, EYES_SOURCE, now),
        Offered::Refused("not the eyes' file")
    );
    let mut raw = image.clone();
    raw.encoding = "rgb8".into();
    assert_eq!(
        keeper.frame(&raw, EYES_SOURCE, now),
        Offered::Refused("not the eyes' frame")
    );
    // Stale: captured more than a second before it is handled.
    let stale = at.frame(&good, UNIX + 900 * MS);
    assert_eq!(
        keeper.frame(&stale, EYES_SOURCE, now),
        Offered::Refused("stale")
    );
    // Too large for a full look's still with its id.
    let large = at.frame(&jpeg(1280, 960, MOST_BYTES), fresh);
    assert_eq!(
        keeper.frame(&large, EYES_SOURCE, now),
        Offered::Refused("too large")
    );
    // Not the size its message says.
    let small = at.frame(&jpeg(640, 480, 10), fresh);
    assert_eq!(
        keeper.frame(&small, EYES_SOURCE, now),
        Offered::Refused("not the size its message says")
    );
    // A link in the frame's place is never followed.
    let target = at.root.join("elsewhere.jpg");
    fs::write(&target, &good).unwrap();
    fs::remove_file(&at.image).unwrap();
    std::os::unix::fs::symlink(&target, &at.image).unwrap();
    assert_eq!(
        keeper.frame(&image, EYES_SOURCE, now),
        Offered::Refused("no file")
    );
    fs::remove_file(&at.image).unwrap();
    // Nothing kept so far; the next good frame is the still.
    assert!(!at.still.exists());
    let image = at.frame(&good, fresh);
    assert_eq!(keeper.frame(&image, EYES_SOURCE, now), Offered::Kept);
    assert_eq!(at.still_id(), Some(9));
}

/// The camera's permission ending drops the look waiting and removes the
/// still at once; a frame captured before the permission last began is
/// never taken, and none is taken while it is not permitted.
#[test]
fn a_closed_camera_drops_the_look_and_its_still() {
    let at = Place::new("lt-closed");
    let mut keeper = at.keeper();
    let frame = jpeg(1280, 960, 10);
    // Not permitted: nothing is taken, and the look keeps waiting.
    keeper.ask(10, MONO, UNIX);
    keeper.body(Head::Absent, MONO);
    let image = at.frame(&frame, UNIX + 50 * MS);
    assert_eq!(
        keeper.frame(&image, EYES_SOURCE, UNIX + 60 * MS),
        Offered::NotWanted
    );
    // Permitted from 100 ms: a frame captured before that is not taken.
    keeper.permit(true, UNIX + 100 * MS);
    assert_eq!(
        keeper.frame(&image, EYES_SOURCE, UNIX + 110 * MS),
        Offered::Early
    );
    let image = at.frame(&frame, UNIX + 150 * MS);
    assert_eq!(
        keeper.frame(&image, EYES_SOURCE, UNIX + 160 * MS),
        Offered::Kept
    );
    assert_eq!(at.still_id(), Some(10));
    // A no: the still goes at once.
    keeper.permit(false, UNIX + 200 * MS);
    assert!(!at.still.exists());
    // A look asked, then a no before its frame: dropped.
    keeper.permit(true, UNIX + 300 * MS);
    keeper.ask(11, MONO + 300 * MS, UNIX + 300 * MS);
    keeper.permit(false, UNIX + 310 * MS);
    assert!(!keeper.waiting());
    keeper.permit(true, UNIX + 320 * MS);
    let image = at.frame(&frame, UNIX + 350 * MS);
    assert_eq!(
        keeper.frame(&image, EYES_SOURCE, UNIX + 360 * MS),
        Offered::NotWanted
    );
    assert!(!at.still.exists());
}

/// No frame in time: the look is given up 2.5 s after its ask, as the eyes
/// give it up, and the coordinator's wait then says the eye was shut. A
/// still kept is removed after as long as the worker takes it for.
#[test]
fn a_look_with_no_frame_is_given_up_and_a_still_is_removed_after_its_time() {
    let at = Place::new("lt-time");
    let mut keeper = at.keeper();
    keeper.permit(true, UNIX - SECOND);
    keeper.ask(12, MONO, UNIX);
    keeper.body(Head::Moving, MONO + 100 * MS);
    keeper.tick(MONO + head_settle::GIVE_UP_US - 1);
    assert!(keeper.waiting());
    keeper.tick(MONO + head_settle::GIVE_UP_US);
    assert!(!keeper.waiting());
    // A still kept, and its time up.
    keeper.ask(13, MONO + 3 * SECOND, UNIX + 3 * SECOND);
    keeper.body(Head::Absent, MONO + 3 * SECOND);
    let image = at.frame(&jpeg(1280, 960, 10), UNIX + 3_050 * MS);
    assert_eq!(
        keeper.frame(&image, EYES_SOURCE, UNIX + 3_060 * MS),
        Offered::Kept
    );
    keeper.tick(MONO + 4 * SECOND);
    assert_eq!(at.still_id(), Some(13));
    keeper.kept_at = Instant::now().checked_sub(KEPT);
    keeper.tick(MONO + 4 * SECOND);
    assert!(!at.still.exists());
}

/// A still left by a voice before this one is removed as it starts, and
/// this one's goes with it at the end.
#[test]
fn a_still_left_from_before_is_removed_and_none_outlives_the_keeper() {
    let at = Place::new("lt-left");
    fs::write(&at.still, tagged(&jpeg(1280, 960, 10), 1)).unwrap();
    let mut keeper = at.keeper();
    assert!(!at.still.exists());
    keeper.permit(true, UNIX - SECOND);
    keeper.ask(14, MONO, UNIX);
    keeper.body(Head::Absent, MONO);
    let image = at.frame(&jpeg(1280, 960, 10), UNIX + 10 * MS);
    assert_eq!(
        keeper.frame(&image, EYES_SOURCE, UNIX + 20 * MS),
        Offered::Kept
    );
    drop(keeper);
    assert!(!at.still.exists());
}

/// Through the bus: subscribed to `camera/image` from the start, the
/// thread takes the first frame the eyes say after the ask.
#[test]
fn the_thread_keeps_the_first_frame_said_on_the_bus_after_the_ask() {
    let at = Place::new("lt-bus");
    let bus = Bus::new(at.root.join("bus")).unwrap();
    let look = TopicLook::start(bus, at.still.clone(), at.image.clone()).unwrap();
    let eyes = Bus::new(at.root.join("bus")).unwrap();
    let mut out = eyes
        .publisher_declared(ImageRef::TOPIC, &ImageRef::declaration(), EYES_SOURCE)
        .unwrap();
    look.permit(true);
    // Said before the ask: not the look's.
    let frame = jpeg(1280, 960, 10);
    let image = at.frame(&frame, unix_us());
    out.publish_json(lamp_ipc::monotonic_us(), &image).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    assert!(!at.still.exists());
    look.ask(15);
    let deadline = Instant::now() + Duration::from_secs(2);
    while at.still_id() != Some(15) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        let image = at.frame(&frame, unix_us());
        out.publish_json(lamp_ipc::monotonic_us(), &image).unwrap();
    }
    assert_eq!(at.still_id(), Some(15));
    // The camera's no takes it away at once.
    look.permit(false);
    assert!(!at.still.exists());
    drop(look);
}

/// A still that can't be written is passed over as a frame that fails a
/// check: the look keeps waiting, and the next frame is tried.
#[test]
fn a_still_that_cannot_be_written_leaves_the_look_waiting() {
    let at = Place::new("lt-unwritable");
    let still = at.root.join("missing").join("look.jpg");
    let mut keeper = Keeper::new(still.clone(), at.image.clone());
    keeper.permit(true, UNIX - SECOND);
    keeper.ask(16, MONO, UNIX);
    keeper.body(Head::Absent, MONO);
    let image = at.frame(&jpeg(1280, 960, 10), UNIX + 10 * MS);
    assert_eq!(
        keeper.frame(&image, EYES_SOURCE, UNIX + 20 * MS),
        Offered::Refused("the still could not be kept")
    );
    assert!(keeper.waiting());
    fs::create_dir(at.root.join("missing")).unwrap();
    let image = at.frame(&jpeg(1280, 960, 10), UNIX + 110 * MS);
    assert_eq!(
        keeper.frame(&image, EYES_SOURCE, UNIX + 120 * MS),
        Offered::Kept
    );
    assert!(still.exists());
}
