use super::*;
use std::{os::unix::fs::PermissionsExt, path::PathBuf};

/// A folder of the test's own, its prefix this file's alone (lamp-update's
/// `scratch_paths`): short, since a subscriber's socket path
/// holds 103 bytes at most.
fn folder(name: &str) -> PathBuf {
    let root = PathBuf::from(format!("/tmp/ltp-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

/// A JPEG as a camera gives it, by its headers alone: its frame header
/// says `width` by `height`, then the scan; `extra` bytes of scan to make
/// it as large as wanted.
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

/// A real JPEG of `width` by `height` that decodes, full of detail, at
/// `quality`: a dense scene, a page or a bookshelf, as large as such a frame.
fn dense(width: u16, height: u16, quality: u8) -> Vec<u8> {
    let mut seed = 0x2545_f491_u32;
    let rgb: Vec<u8> = (0..usize::from(width) * usize::from(height) * 3)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed >> 24) as u8
        })
        .collect();
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, quality)
        .encode(&rgb, width, height, jpeg_encoder::ColorType::Rgb)
        .unwrap();
    out
}

const SECOND: u64 = 1_000_000;
const MS: u64 = 1_000;
/// The wall clock and the monotonic one at the test's start.
const UNIX: u64 = 1_765_000_000 * SECOND;
const MONO: u64 = 50 * SECOND;

/// The wall time of monotonic `mono` on the tests' clocks.
fn wall(mono: u64) -> u64 {
    UNIX + mono - MONO
}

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

    /// The eyes' frame in place, written just before it is said at `said`
    /// (monotonic), and its message: captured at `captured`.
    fn frame(&self, bytes: &[u8], captured: u64, said: u64) -> (ImageRef, u64) {
        self.write(bytes, said);
        let image = ImageRef {
            path: self.image.to_string_lossy().into_owned(),
            width: 1280,
            height: 960,
            encoding: "jpeg".into(),
            stamp: wall(captured) as f64 / 1e6,
        };
        (image, said)
    }

    /// The file written at `at` (monotonic), as the eyes write it.
    fn write(&self, bytes: &[u8], at: u64) {
        let _ = fs::remove_file(&self.image);
        fs::write(&self.image, bytes).unwrap();
        fs::set_permissions(&self.image, fs::Permissions::from_mode(0o640)).unwrap();
        fs::File::options()
            .write(true)
            .open(&self.image)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_micros(wall(at) - MS / 2))
            .unwrap();
    }

    fn still_id(&self) -> Option<u64> {
        fs::read(&self.still)
            .ok()
            .and_then(|jpeg| crate::sight::still_id(&jpeg))
    }
}

/// The message as the eyes say it at `said` (monotonic), by `source`.
fn said<'a>(image: &'a ImageRef, said: u64, source: &'a str) -> Said<'a> {
    Said {
        image,
        source,
        at_us: said,
        at_unix_ms: wall(said) / 1_000,
    }
}

/// `keeper` handed the eyes' message for `frame` at `now` (monotonic), on
/// the tests' wall clock.
fn offer(keeper: &mut Keeper, frame: &(ImageRef, u64), now: u64) -> Offered {
    keeper.frame(&said(&frame.0, frame.1, EYES_SOURCE), now, wall(now))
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
    assert!(whole_jpeg(&still));
    assert_eq!(&still[still.len() - frame.len() + 2..], &frame[2..]);
    assert_eq!(jpeg_size(b"not a jpeg"), None);
    assert_eq!(jpeg_size(&jpeg(0, 960, 0)), None);
    assert!(!whole_jpeg(&frame[..frame.len() - 2]));
}

/// The capture time is the message's own: when the eyes said it less how
/// long before that they captured it, by their own wall clock.
#[test]
fn a_frames_capture_is_on_the_monotonic_clock_from_its_message() {
    let image = ImageRef {
        path: EYES_IMAGE.into(),
        width: 1280,
        height: 960,
        encoding: "jpeg".into(),
        stamp: wall(MONO + 70 * MS) as f64 / 1e6,
    };
    assert_eq!(
        said(&image, MONO + 100 * MS, EYES_SOURCE).captured_us(),
        MONO + 70 * MS
    );
    // Said by eyes whose wall clock is an hour behind: the same capture.
    let behind = ImageRef {
        stamp: (wall(MONO + 70 * MS) - 3_600 * SECOND) as f64 / 1e6,
        ..image.clone()
    };
    let said_behind = Said {
        image: &behind,
        source: EYES_SOURCE,
        at_us: MONO + 100 * MS,
        at_unix_ms: (wall(MONO + 100 * MS) - 3_600 * SECOND) / 1_000,
    };
    assert_eq!(said_behind.captured_us(), MONO + 70 * MS);
}

/// The look's picture is the first frame captured after the head settled:
/// not one captured while it turned, not one from before the ask.
#[test]
fn the_still_is_the_first_frame_captured_after_the_head_settled() {
    let at = Place::new("lt-settle");
    let mut keeper = at.keeper();
    let frame = jpeg(1280, 960, 1_000);
    keeper.permit(true, MONO - 10 * SECOND);
    keeper.ask(7, MONO);
    // A frame from before the ask: never.
    let before = at.frame(&frame, MONO - 30 * MS, MONO - 20 * MS);
    assert_eq!(offer(&mut keeper, &before, MONO), Offered::Early);
    // The head turns: a frame captured meanwhile is not the look's.
    keeper.body(Head::Moving, MONO + 50 * MS);
    let turning = at.frame(&frame, MONO + 60 * MS, MONO + 65 * MS);
    assert_eq!(offer(&mut keeper, &turning, MONO + 70 * MS), Offered::Early);
    // It has moved, so a stopped reading must hold still 300 ms.
    keeper.body(Head::Stopped([0.0; 3]), MONO + 100 * MS);
    keeper.body(Head::Stopped([0.0; 3]), MONO + 400 * MS);
    // Captured before that settle (at 400 ms): passed over.
    let early = at.frame(&frame, MONO + 380 * MS, MONO + 390 * MS);
    assert_eq!(offer(&mut keeper, &early, MONO + 410 * MS), Offered::Early);
    assert!(!at.still.exists());
    // The first one after: the still, with the ask's id and its capture's
    // time on the file.
    let settled = at.frame(&frame, MONO + 450 * MS, MONO + 460 * MS);
    assert_eq!(offer(&mut keeper, &settled, MONO + 470 * MS), Offered::Kept);
    assert_eq!(at.still_id(), Some(7));
    assert!(!keeper.waiting());
    let modified = fs::metadata(&at.still).unwrap().modified().unwrap();
    assert_eq!(
        modified,
        SystemTime::UNIX_EPOCH + Duration::from_micros(wall(MONO + 450 * MS))
    );
    assert_eq!(
        fs::metadata(&at.still).unwrap().permissions().mode() & 0o777,
        0o600
    );
    // Taken once: the next frame is no look's.
    let next = at.frame(&frame, MONO + 550 * MS, MONO + 555 * MS);
    assert_eq!(
        offer(&mut keeper, &next, MONO + 560 * MS),
        Offered::NotWanted
    );
    assert_eq!(at.still_id(), Some(7));
}

/// At the camera's one rate (#10314: every frame said, 40 ms apart), the
/// head is read with each frame before that frame is judged: the frame that
/// comes with the reading that finds the head settled was captured before
/// it and is passed over, and the next one, at most 40 ms after it, is the
/// still. Every frame before it was early, none refused.
#[test]
fn at_25_a_second_the_still_is_the_first_frame_after_the_head_is_seen_settled() {
    let at = Place::new("lt-25");
    let mut keeper = at.keeper();
    keeper.permit(true, MONO - SECOND);
    keeper.ask(23, MONO);
    let frame = jpeg(1280, 960, 10);
    // Captured every 40 ms from the ask, each said 5 ms after its capture
    // and handled a millisecond later. The head turns until 200 ms and is
    // still from then; having turned, it must stay so for 300 ms.
    let mut seen_settled = None;
    let mut kept = None;
    for k in 1..=25u64 {
        let captured = MONO + k * 40 * MS;
        let handled = captured + 6 * MS;
        let head = if captured < MONO + 200 * MS {
            Head::Moving
        } else {
            Head::Stopped([0.0; 3])
        };
        keeper.body(head, handled);
        if seen_settled.is_none()
            && keeper
                .asked
                .as_ref()
                .is_some_and(|asked| asked.wanted.waited_us().is_some())
        {
            seen_settled = Some(handled);
        }
        let offered = offer(
            &mut keeper,
            &at.frame(&frame, captured, captured + 5 * MS),
            handled,
        );
        if offered == Offered::Kept {
            kept = Some(captured);
            break;
        }
        assert_eq!(offered, Offered::Early, "frame {k}");
    }
    // First still at 206 ms; seen settled at the first reading 300 ms on.
    let seen = seen_settled.expect("seen settled");
    assert_eq!(seen, MONO + 526 * MS);
    let kept = kept.expect("a still");
    assert_eq!(kept, MONO + 560 * MS);
    assert!(kept - seen <= 40 * MS);
    assert_eq!(at.still_id(), Some(23));
}

/// Two frames the eyes read in one turn are written and said a moment
/// apart (#10314 says both). Handled once the second is renamed over the
/// first within the first message's millisecond, the first's message takes
/// the second's file: a frame captured later than it says, never an
/// earlier one, so still one captured after the head settled.
#[test]
fn a_frame_said_a_moment_after_the_one_before_is_taken_never_an_earlier_one() {
    let at = Place::new("lt-pair");
    let mut keeper = at.keeper();
    keeper.permit(true, MONO - SECOND);
    keeper.ask(24, MONO);
    keeper.body(Head::Absent, MONO);
    let (first, second) = (jpeg(1280, 960, 10), jpeg(1280, 960, 20));
    // The first, captured at 40 ms, said at 80.2 ms; the second, captured
    // at 80 ms, renamed over it 400 us later.
    let one = at.frame(&first, MONO + 40 * MS, MONO + 80 * MS + 200);
    at.write(&second, MONO + 80 * MS + 600);
    assert_eq!(offer(&mut keeper, &one, MONO + 81 * MS), Offered::Kept);
    assert_eq!(fs::read(&at.still).unwrap(), tagged(&second, 24));
}

/// With no body on the bus the head is not waited for: the first frame
/// captured after the ask is the still, as the eyes take it.
#[test]
fn with_no_body_the_first_frame_after_the_ask_is_taken() {
    let at = Place::new("lt-nobody");
    let mut keeper = at.keeper();
    keeper.permit(true, MONO - SECOND);
    keeper.ask(8, MONO);
    keeper.body(Head::Absent, MONO + 20 * MS);
    let frame = at.frame(&jpeg(1280, 960, 10), MONO + 30 * MS, MONO + 35 * MS);
    assert_eq!(offer(&mut keeper, &frame, MONO + 40 * MS), Offered::Kept);
    assert_eq!(at.still_id(), Some(8));
}

/// Each frame that is not the eyes' camera's, or is stale, cut short,
/// replaced since its message or not the size its message says, is passed
/// over, and the next good one taken.
#[test]
fn a_frame_that_fails_a_check_is_passed_over_for_the_next() {
    let at = Place::new("lt-checks");
    let mut keeper = at.keeper();
    keeper.permit(true, MONO - SECOND);
    keeper.ask(9, MONO);
    keeper.body(Head::Stopped([0.0; 3]), MONO);
    let good = jpeg(1280, 960, 10);
    let now = MONO + 2 * SECOND;
    let (captured, told) = (MONO + 1_500 * MS, MONO + 1_510 * MS);
    let handed = |keeper: &mut Keeper, said: &Said| keeper.frame(said, now, wall(now));
    // Not the eyes'.
    let (image, _) = at.frame(&good, captured, told);
    assert_eq!(
        handed(&mut keeper, &said(&image, told, "bridge")),
        Offered::Refused("not the eyes' frame")
    );
    let mut elsewhere = image.clone();
    elsewhere.path = "/etc/passwd".into();
    assert_eq!(
        handed(&mut keeper, &said(&elsewhere, told, EYES_SOURCE)),
        Offered::Refused("not the eyes' file")
    );
    let mut raw = image.clone();
    raw.encoding = "rgb8".into();
    assert_eq!(
        handed(&mut keeper, &said(&raw, told, EYES_SOURCE)),
        Offered::Refused("not the eyes' frame")
    );
    // Stale: captured more than a second before it is handled.
    let (stale, _) = at.frame(&good, MONO + 900 * MS, MONO + 910 * MS);
    assert_eq!(
        handed(&mut keeper, &said(&stale, MONO + 910 * MS, EYES_SOURCE)),
        Offered::Refused("stale")
    );
    // Not the size its message says.
    let (small, _) = at.frame(&jpeg(640, 480, 10), captured, told);
    assert_eq!(
        handed(&mut keeper, &said(&small, told, EYES_SOURCE)),
        Offered::Refused("not the size its message says")
    );
    // Cut short: no end of image.
    let (cut, _) = at.frame(&good[..good.len() - 2], captured, told);
    assert_eq!(
        handed(&mut keeper, &said(&cut, told, EYES_SOURCE)),
        Offered::Refused("not whole")
    );
    // The camera's next frame, 40 ms later at its one rate (#10314),
    // renamed over it after its message was said.
    let (image, _) = at.frame(&good, captured, told);
    at.write(&good, told + 40 * MS);
    assert_eq!(
        handed(&mut keeper, &said(&image, told, EYES_SOURCE)),
        Offered::Refused("replaced")
    );
    // A link in the frame's place is never followed.
    let target = at.root.join("elsewhere.jpg");
    fs::write(&target, &good).unwrap();
    fs::remove_file(&at.image).unwrap();
    std::os::unix::fs::symlink(&target, &at.image).unwrap();
    assert_eq!(
        handed(&mut keeper, &said(&image, told, EYES_SOURCE)),
        Offered::Refused("no file")
    );
    fs::remove_file(&at.image).unwrap();
    // Nothing kept so far; the next good frame is the still.
    assert!(!at.still.exists());
    let (image, _) = at.frame(&good, captured, told);
    assert_eq!(
        handed(&mut keeper, &said(&image, told, EYES_SOURCE)),
        Offered::Kept
    );
    assert_eq!(at.still_id(), Some(9));
}

/// A frame over a full look's bytes (a dense scene: a page, a bookshelf)
/// is never refused for its size alone: it is shrunk to fit and kept.
#[test]
fn a_frame_too_large_is_shrunk_to_fit_and_kept() {
    let at = Place::new("lt-large");
    let mut keeper = at.keeper();
    keeper.permit(true, MONO - SECOND);
    keeper.ask(10, MONO);
    keeper.body(Head::Absent, MONO);
    let big = dense(480, 360, 100);
    assert!(big.len() > MOST_BYTES, "{} bytes", big.len());
    let (mut image, told) = at.frame(&big, MONO + 30 * MS, MONO + 35 * MS);
    (image.width, image.height) = (480, 360);
    assert_eq!(
        keeper.frame(&said(&image, told, EYES_SOURCE), told, wall(told)),
        Offered::Kept
    );
    let still = fs::read(&at.still).unwrap();
    assert!(still.len() <= MOST_BYTES, "{} bytes", still.len());
    assert_eq!(crate::sight::still_id(&still), Some(10));
    let (width, height) = jpeg_size(&still).unwrap();
    assert!(width <= 480 && height <= 360 && width * 3 == height * 4);
    // A frame that fits goes as it is; one too large that does not decode
    // can't be made to fit.
    let small = jpeg(1280, 960, 10);
    assert_eq!(
        fit(&small, MOST_BYTES).unwrap(),
        (small.clone(), (1280, 960))
    );
    assert!(fit(&jpeg(1280, 960, MOST_BYTES), MOST_BYTES).is_err());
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
    keeper.ask(11, MONO);
    keeper.body(Head::Absent, MONO);
    let early = at.frame(&frame, MONO + 50 * MS, MONO + 55 * MS);
    assert_eq!(
        offer(&mut keeper, &early, MONO + 60 * MS),
        Offered::NotWanted
    );
    // Permitted from 100 ms: a frame captured before that is not taken.
    keeper.permit(true, MONO + 100 * MS);
    assert_eq!(offer(&mut keeper, &early, MONO + 110 * MS), Offered::Early);
    let later = at.frame(&frame, MONO + 150 * MS, MONO + 155 * MS);
    assert_eq!(offer(&mut keeper, &later, MONO + 160 * MS), Offered::Kept);
    assert_eq!(at.still_id(), Some(11));
    // A no: the still goes at once.
    keeper.permit(false, MONO + 200 * MS);
    assert!(!at.still.exists());
    // A look asked, then a no before its frame: dropped.
    keeper.permit(true, MONO + 300 * MS);
    keeper.ask(12, MONO + 300 * MS);
    keeper.permit(false, MONO + 310 * MS);
    assert!(!keeper.waiting());
    keeper.permit(true, MONO + 320 * MS);
    let after = at.frame(&frame, MONO + 350 * MS, MONO + 355 * MS);
    assert_eq!(
        offer(&mut keeper, &after, MONO + 360 * MS),
        Offered::NotWanted
    );
    assert!(!at.still.exists());
}

/// A frame taken, then a no or a newer ask while it was shrunk: it is never
/// kept for a permission or a look that is no longer the one it was taken
/// under.
#[test]
fn a_frame_taken_under_another_permission_or_look_is_never_kept() {
    let at = Place::new("lt-generation");
    let frame = jpeg(1280, 960, 10);
    for change in [0, 1] {
        let mut keeper = at.keeper();
        keeper.permit(true, MONO);
        keeper.ask(13, MONO);
        keeper.body(Head::Absent, MONO);
        let (image, told) = at.frame(&frame, MONO + 30 * MS, MONO + 35 * MS);
        let taken = keeper.take(&said(&image, told, EYES_SOURCE), told).unwrap();
        if change == 0 {
            keeper.permit(false, MONO + 40 * MS);
            keeper.permit(true, MONO + 45 * MS);
        } else {
            keeper.ask(14, MONO + 40 * MS);
        }
        assert_eq!(
            keeper.keep(taken, MONO + 50 * MS, wall(MONO + 50 * MS)),
            Offered::NotWanted
        );
        assert!(!at.still.exists());
    }
}

/// The wall clock stepped back an hour (a time server) moves no check: the
/// ask, the head, the permission and the capture are all monotonic.
#[test]
fn a_step_of_the_wall_clock_moves_no_frames_checks() {
    let at = Place::new("lt-step");
    let mut keeper = at.keeper();
    keeper.permit(true, MONO);
    keeper.ask(15, MONO + 10 * MS);
    keeper.body(Head::Absent, MONO + 10 * MS);
    let (image, told) = at.frame(&jpeg(1280, 960, 10), MONO + 30 * MS, MONO + 35 * MS);
    let now = MONO + 40 * MS;
    assert_eq!(
        keeper.frame(
            &said(&image, told, EYES_SOURCE),
            now,
            wall(now) - 3_600 * SECOND
        ),
        Offered::Kept
    );
    assert_eq!(at.still_id(), Some(15));
}

/// No frame in time: the look is given up 2.5 s after its ask, as the eyes
/// give it up, and the coordinator's wait (2.6 s) then says the eye was
/// shut. A still kept is removed after as long as the worker takes it for.
/// The time is looked at before a frame is taken and again just before the
/// still is written, not only at a tick: a frame handled just past it, with
/// the last tick just before it, and a frame taken in time but shrunk past
/// it each write nothing.
#[test]
fn a_look_with_no_frame_is_given_up_and_a_still_is_removed_after_its_time() {
    let at = Place::new("lt-time");
    let mut keeper = at.keeper();
    keeper.permit(true, MONO - SECOND);
    keeper.ask(16, MONO);
    keeper.body(Head::Moving, MONO + 100 * MS);
    keeper.tick(MONO + head_settle::GIVE_UP_US - 1);
    assert!(keeper.waiting());
    keeper.tick(MONO + head_settle::GIVE_UP_US);
    assert!(!keeper.waiting());
    // A still kept, and its time up.
    keeper.ask(17, MONO + 3 * SECOND);
    keeper.body(Head::Absent, MONO + 3 * SECOND);
    let frame = at.frame(&jpeg(1280, 960, 10), MONO + 3_050 * MS, MONO + 3_055 * MS);
    assert_eq!(offer(&mut keeper, &frame, MONO + 3_060 * MS), Offered::Kept);
    keeper.tick(MONO + 4 * SECOND);
    assert_eq!(at.still_id(), Some(17));
    keeper.kept_at = Instant::now().checked_sub(KEPT);
    keeper.tick(MONO + 4 * SECOND);
    assert!(!at.still.exists());
    // A settled head and a tick 10 ms before the give-up; then a fresh
    // frame, captured after it settled and handled 10 ms after the give-up,
    // before the next tick: not taken, and the look is given up.
    let asked = MONO + 10 * SECOND;
    keeper.ask(25, asked);
    keeper.body(Head::Absent, asked);
    keeper.tick(asked + head_settle::GIVE_UP_US - 10 * MS);
    assert!(keeper.waiting());
    let late = at.frame(
        &jpeg(1280, 960, 10),
        asked + head_settle::GIVE_UP_US + 2 * MS,
        asked + head_settle::GIVE_UP_US + 7 * MS,
    );
    assert_eq!(
        offer(
            &mut keeper,
            &late,
            asked + head_settle::GIVE_UP_US + 10 * MS
        ),
        Offered::NotWanted
    );
    assert!(!keeper.waiting());
    assert!(!at.still.exists());
    // A frame taken 100 ms before the give-up, whose fitting returns at the
    // give-up or after: not kept, and the look is given up. Returned a
    // microsecond before it, the same frame is kept.
    for (id, fitted_after, offered) in [
        (26, head_settle::GIVE_UP_US, Offered::NotWanted),
        (27, head_settle::GIVE_UP_US + 300 * MS, Offered::NotWanted),
        (28, head_settle::GIVE_UP_US - 1, Offered::Kept),
    ] {
        let asked = MONO + id * SECOND;
        keeper.ask(id, asked);
        keeper.body(Head::Absent, asked);
        let (image, told) = at.frame(&jpeg(1280, 960, 10), asked + 2_390 * MS, asked + 2_395 * MS);
        let taken = keeper
            .take(&said(&image, told, EYES_SOURCE), asked + 2_400 * MS)
            .unwrap()
            .fitted()
            .unwrap();
        let fitted = asked + fitted_after;
        assert_eq!(keeper.keep(taken, fitted, wall(fitted)), offered, "{id}");
        assert!(!keeper.waiting(), "{id}");
        assert_eq!(
            at.still_id(),
            (offered == Offered::Kept).then_some(id),
            "{id}"
        );
    }
}

/// A still left by a voice before this one (killed) is removed as the
/// keeper starts, with anything half written beside it, and this one's goes
/// with it at the end. (As the voice starts, with or without a bus: the
/// test after this.)
#[test]
fn a_still_left_from_before_is_removed_and_none_outlives_the_keeper() {
    let at = Place::new("lt-left");
    fs::write(&at.still, tagged(&jpeg(1280, 960, 10), 1)).unwrap();
    fs::write(at.root.join("look.jpg.new"), b"half").unwrap();
    let mut keeper = at.keeper();
    assert!(!at.still.exists());
    assert!(!at.root.join("look.jpg.new").exists());
    keeper.permit(true, MONO - SECOND);
    keeper.ask(18, MONO);
    keeper.body(Head::Absent, MONO);
    let frame = at.frame(&jpeg(1280, 960, 10), MONO + 10 * MS, MONO + 15 * MS);
    assert_eq!(offer(&mut keeper, &frame, MONO + 20 * MS), Offered::Kept);
    drop(keeper);
    assert!(!at.still.exists());
}

/// As the voice starts (`TopicLook::from_environment`, which is
/// `TopicLook::started` on the lamp's bus and paths), a still left from
/// before and anything beside it are removed before the bus is opened: so
/// also when it can't be, and the voice then has no keeper, no look's
/// picture and nothing of the last one. With a bus, the keeper starts.
#[test]
fn a_still_left_from_before_is_removed_as_the_voice_starts_with_or_without_a_bus() {
    let at = Place::new("lt-start");
    let half = beside(&at.still);
    for bus_opens in [false, true] {
        fs::write(&at.still, tagged(&jpeg(1280, 960, 10), 1)).unwrap();
        fs::write(&half, b"half").unwrap();
        let look = TopicLook::started(
            || {
                assert!(!at.still.exists(), "removed before the bus is opened");
                assert!(!half.exists(), "and what was beside it");
                if bus_opens {
                    Bus::new(at.root.join("bus"))
                } else {
                    Err(io::Error::other("no bus here"))
                }
            },
            at.still.clone(),
            at.image.clone(),
        );
        assert_eq!(look.is_some(), bus_opens);
        assert!(!at.still.exists() && !half.exists(), "{bus_opens}");
        drop(look);
    }
}

/// A still that can't be written is passed over as a frame that fails a
/// check: the look keeps waiting, and the next frame is tried.
#[test]
fn a_still_that_cannot_be_written_leaves_the_look_waiting() {
    let at = Place::new("lt-unwritable");
    let still = at.root.join("missing").join("look.jpg");
    let mut keeper = Keeper::new(still.clone(), at.image.clone());
    keeper.permit(true, MONO - SECOND);
    keeper.ask(19, MONO);
    keeper.body(Head::Absent, MONO);
    let first = at.frame(&jpeg(1280, 960, 10), MONO + 10 * MS, MONO + 15 * MS);
    assert_eq!(
        offer(&mut keeper, &first, MONO + 20 * MS),
        Offered::Refused("the still could not be kept")
    );
    assert!(keeper.waiting());
    fs::create_dir(at.root.join("missing")).unwrap();
    let next = at.frame(&jpeg(1280, 960, 10), MONO + 110 * MS, MONO + 115 * MS);
    assert_eq!(offer(&mut keeper, &next, MONO + 120 * MS), Offered::Kept);
    assert!(still.exists());
}

/// Whether the voice listens on `camera/image` now, as the eyes read it.
fn listening(bus: &Bus) -> bool {
    bus.subscribers(ImageRef::TOPIC)
        .unwrap_or_default()
        .iter()
        .any(|listener| {
            listener.listening
                && listener.socket.split('.').next() == Some(ImageRef::LOOK_SUBSCRIBER)
        })
}

/// Through the bus: the thread listens on `camera/image` only while a look
/// waits (so the eyes keep their camera as it is), takes the first frame
/// the eyes say after the ask, and listens no more.
#[test]
fn the_thread_listens_only_while_a_look_waits_and_keeps_its_frame() {
    let at = Place::new("lt-bus");
    let bus = Bus::new(at.root.join("bus")).unwrap();
    let look = TopicLook::start(bus, at.still.clone(), at.image.clone()).unwrap();
    let eyes = Bus::new(at.root.join("bus")).unwrap();
    let mut out = eyes
        .publisher_declared(ImageRef::TOPIC, &ImageRef::declaration(), EYES_SOURCE)
        .unwrap();
    look.permit(true);
    let frame = jpeg(1280, 960, 10);
    let say = |out: &mut lamp_bus::Publisher| {
        let _ = fs::remove_file(&at.image);
        fs::write(&at.image, &frame).unwrap();
        let image = ImageRef {
            path: at.image.to_string_lossy().into_owned(),
            width: 1280,
            height: 960,
            encoding: "jpeg".into(),
            stamp: unix_us() as f64 / 1e6,
        };
        out.publish_json(lamp_ipc::monotonic_us(), &image).unwrap();
    };
    // No look: not listening, and a frame said is nobody's.
    say(&mut out);
    std::thread::sleep(Duration::from_millis(150));
    assert!(!listening(&eyes));
    assert!(!at.still.exists());
    look.ask(20);
    // Listening while the look waits, before any frame of its comes.
    let deadline = Instant::now() + Duration::from_secs(1);
    while !listening(&eyes) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(listening(&eyes), "listening while the look waits");
    let deadline = Instant::now() + Duration::from_secs(2);
    while at.still_id() != Some(20) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        say(&mut out);
    }
    assert_eq!(at.still_id(), Some(20));
    // Kept: it listens no more.
    let deadline = Instant::now() + Duration::from_secs(1);
    while listening(&eyes) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!listening(&eyes));
    // The camera's no takes it away at once.
    look.permit(false);
    assert!(!at.still.exists());
    drop(look);
}

/// The product's voice unit also removes the still after any stop, a kill
/// included, at the path the keeper writes it: the runtime folder is kept
/// across stops (`RuntimeDirectoryPreserve=yes`) and a kill skips the
/// keeper's removal at its end, so until the next start only this line
/// would. The still's bound does not rest on it: the code's three removals
/// are tested above (the PM's ruling, c7672489157).
#[test]
fn the_voices_unit_removes_the_still_after_any_stop() {
    let unit = include_str!("../../../../deploy/product/lamp-voice.service");
    assert!(unit.contains("\nRuntimeDirectoryPreserve=yes\n"));
    let line = format!("\nExecStopPost=-/usr/bin/rm -f {STILL_FILE} {STILL_FILE}.new\n");
    assert!(unit.contains(&line), "{line}");
}

/// The one file the voice takes a frame from is the one the eyes write, and
/// the one publisher it takes is the eyes (lamp-eyes is a dev-dependency):
/// moved to a folder of its own by #10303, a path or a source that differs
/// would pass over every frame.
#[test]
fn the_eyes_image_is_the_file_the_eyes_write() {
    assert_eq!(EYES_IMAGE, lamp_eyes::camera_image::PATH);
    assert_eq!(EYES_SOURCE, lamp_eyes::bus_out::SOURCE);
}

/// A build without `sim-paths` (every product build) keeps the still and
/// reads the eyes' frame at the product's paths, whatever
/// `LAMP_SIM_RUN_DIR` says; a `sim-paths` build reads them under it, as
/// lamp-sim places them (`lamp_sim::eyes::RUN`: its `lampos-voice` and
/// `lampos-eyes-image`), and only an absolute folder whose paths the worker
/// takes.
#[test]
fn the_paths_move_under_the_simulated_run_only_in_a_sim_paths_build() {
    assert_eq!(SIM_RUN_ENVIRONMENT, "LAMP_SIM_RUN_DIR");
    if cfg!(not(feature = "sim-paths")) {
        assert_eq!(still_file(), PathBuf::from(STILL_FILE));
        assert_eq!(eyes_image(), PathBuf::from(EYES_IMAGE));
    }
    let root = std::ffi::OsStr::new("/home/dev/.lampsim/b/run");
    assert_eq!(
        sim_resolved(Some(root), STILL_FILE),
        PathBuf::from("/home/dev/.lampsim/b/run/lampos-voice/look.jpg")
    );
    assert_eq!(
        sim_resolved(Some(root), EYES_IMAGE),
        PathBuf::from("/home/dev/.lampsim/b/run/lampos-eyes-image/camera.jpg")
    );
    for refused in ["", "run", "../run"] {
        let refused = std::ffi::OsStr::new(refused);
        assert_eq!(
            sim_resolved(Some(refused), STILL_FILE),
            PathBuf::from(STILL_FILE)
        );
    }
    let long = format!("/{}", "a".repeat(200));
    assert_eq!(
        sim_resolved(Some(std::ffi::OsStr::new(&long)), STILL_FILE),
        PathBuf::from(STILL_FILE),
        "a path the worker would refuse"
    );
    assert_eq!(
        sim_resolved(Some(std::ffi::OsStr::new("/x/../y")), STILL_FILE),
        PathBuf::from(STILL_FILE)
    );
    assert_eq!(sim_resolved(None, EYES_IMAGE), PathBuf::from(EYES_IMAGE));
}

/// A `LAMP_SIM_RUN_DIR` the voice does not take is said at start, never
/// silently: in a `sim-paths` build a refused folder with the paths then
/// used (also when it is taken for the still but not for the longer image
/// path), in any other the variable as ignored.
#[test]
fn a_simulated_run_not_taken_is_said() {
    let root = std::ffi::OsStr::new;
    assert_eq!(sim_refused_line(root("/home/dev/.lampsim/b/run")), None);
    let long = format!("/{}", "a".repeat(200));
    for refused in ["", "run", "/x/../y", long.as_str()] {
        let line = sim_refused_line(root(refused)).expect(refused);
        assert!(
            line.starts_with("lamp-voice: LAMP_SIM_RUN_DIR \""),
            "{line}"
        );
        assert!(
            line.ends_with(&format!(
                "refused (an absolute folder, no .., its paths at most 200 bytes): \
                 the still is {STILL_FILE}, the image {EYES_IMAGE}"
            )),
            "{line}"
        );
    }
    // Long enough for the image's path only to pass 200 bytes.
    let split = format!("/{}", "a".repeat(200 - "/lampos-voice/look.jpg".len() - 1));
    let line = sim_refused_line(root(&split)).unwrap();
    assert!(
        line.ends_with(&format!(
            "the still is {split}/lampos-voice/look.jpg, the image {EYES_IMAGE}"
        )),
        "{line}"
    );
    assert_eq!(
        sim_ignored_line(),
        "lamp-voice: LAMP_SIM_RUN_DIR is ignored: this build has no sim paths, \
         the still is /run/lampos-voice/look.jpg, the image /run/lampos-eyes-image/camera.jpg"
    );
}

/// Every path a unit's `InaccessiblePaths=` lines name, as systemd takes
/// them ([`as_systemd_takes`]), an empty assignment clearing those before
/// it.
fn inaccessible_paths(unit: &str) -> Vec<String> {
    let mut paths = Vec::new();
    for line in unit.lines() {
        let Some(named) = line.trim().strip_prefix("InaccessiblePaths=") else {
            continue;
        };
        if named.trim().is_empty() {
            paths.clear();
        }
        paths.extend(named.split_whitespace().map(as_systemd_takes));
    }
    paths
}

/// A word of a unit's line without one pair of quotes around it, as systemd
/// unquotes it (`"/run"` and `'/run'` are `/run`).
fn unquoted(word: &str) -> &str {
    for quote in ['"', '\''] {
        if let Some(inner) = word
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner;
        }
    }
    word
}

/// One path of an `InaccessiblePaths=` line as systemd takes it for a
/// system unit: unquoted ([`unquoted`], the quotes around the `-` or `+`
/// before it or after it); without that `-` or `+`; its specifiers expanded
/// (`%t`, the runtime folder, is `/run`; `%S` `/var/lib`, `%C`
/// `/var/cache`, `%L` `/var/log`, `%E` `/etc`, `%T` `/tmp`, `%V`
/// `/var/tmp`, `%%` a `%`), any other taken as `/`, which hides everything,
/// so a spelling this can't resolve fails a test rather than passing it;
/// `/var/run` read as the `/run` it links to on the lamp's Debian (systemd
/// follows the link, so a hide of `/var/run` hides `/run`); and without any
/// `/` after it (`/` itself stays `/`).
fn as_systemd_takes(path: &str) -> String {
    let mut expanded = String::new();
    let mut chars = unquoted(unquoted(path).trim_start_matches(['-', '+'])).chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            expanded.push(c);
            continue;
        }
        expanded.push_str(match chars.next() {
            Some('%') => "%",
            Some('t') => "/run",
            Some('S') => "/var/lib",
            Some('C') => "/var/cache",
            Some('L') => "/var/log",
            Some('E') => "/etc",
            Some('T') => "/tmp",
            Some('V') => "/var/tmp",
            _ => return "/".to_owned(),
        });
    }
    let path = match Path::new(&expanded).strip_prefix("/var/run") {
        Ok(rest) => Path::new("/run").join(rest).display().to_string(),
        Err(_) => expanded,
    };
    match path.trim_end_matches('/') {
        "" if path.starts_with('/') => "/".to_owned(),
        trimmed => trimmed.to_owned(),
    }
}

/// Whether one of `hidden` hides `folder`: the folder itself or any folder
/// above it (`/run`, `/`), whole names only (`/run/lampos-eyes` is not
/// above `/run/lampos-eyes-image`).
fn hides(hidden: &[String], folder: &str) -> bool {
    hidden
        .iter()
        .any(|path| Path::new(folder).starts_with(Path::new(path)))
}

/// The value a unit's `Environment=` lines last give `name`, quoted or not.
fn environment_value(unit: &str, name: &str) -> Option<String> {
    let mut value = None;
    for line in unit.lines() {
        let Some(assignments) = line.trim().strip_prefix("Environment=") else {
            continue;
        };
        for assignment in assignments.split_whitespace() {
            let assignment = assignment.trim_matches('"');
            if let Some(found) = assignment.strip_prefix(&format!("{name}=")) {
                value = Some(found.trim_matches('"').to_owned());
            }
        }
    }
    value
}

#[test]
fn a_units_hides_and_settings_are_read_however_they_are_written() {
    const EYES: &str = crate::body_link::EYES_ENVIRONMENT;
    let unit = "[Service]\nInaccessiblePaths=-/dev/ttyACM0 /run/lampos-eyes-image/\n\
                # InaccessiblePaths=/run/b\n\
                Environment=\"LAMP_EYES_PERMIT_SOCKET=/run/x.sock\" OTHER=1\n";
    assert_eq!(
        inaccessible_paths(unit),
        ["/dev/ttyACM0", "/run/lampos-eyes-image"]
    );
    assert_eq!(
        environment_value(unit, EYES).as_deref(),
        Some("/run/x.sock")
    );
    let unit = "InaccessiblePaths=+/run/a\nInaccessiblePaths=\nInaccessiblePaths=-/run/c\n\
                Environment=LAMP_EYES_PERMIT_SOCKET=/run/x.sock\n\
                Environment=LAMP_EYES_PERMIT_SOCKET=\n";
    assert_eq!(inaccessible_paths(unit), ["/run/c"]);
    assert_eq!(environment_value(unit, EYES).as_deref(), Some(""));
    assert_eq!(environment_value("", EYES), None);
    // Specifiers and `/var/run` as systemd resolves them for a system unit.
    assert_eq!(
        inaccessible_paths(
            "InaccessiblePaths=-%t/lampos-eyes-image/ /var/run -%S/x /var/run/x %%t\n"
        ),
        [
            "/run/lampos-eyes-image",
            "/run",
            "/var/lib/x",
            "/run/x",
            "%t"
        ]
    );
    // A quoted path as systemd unquotes it, the `-` or `+` inside the
    // quotes or before them.
    assert_eq!(
        inaccessible_paths("InaccessiblePaths=\"/run\" '-/dev/ttyACM0' -\"%t/x/\" \"+/var/run\"\n"),
        ["/run", "/dev/ttyACM0", "/run/x", "/run"]
    );
    // A hide of a folder above it hides the eyes' image folder too.
    let folder = "/run/lampos-eyes-image";
    for unit in [
        "InaccessiblePaths=/run/lampos-eyes-image\n",
        "InaccessiblePaths=-/run/lampos-eyes-image/\n",
        "InaccessiblePaths=/run\n",
        "InaccessiblePaths=-/run/\n",
        "InaccessiblePaths=/dev/ttyACM0 +/\n",
        // `/var/run` links to `/run`, and systemd follows the link.
        "InaccessiblePaths=/var/run\n",
        "InaccessiblePaths=-/var/run/lampos-eyes-image/\n",
        // `%t` is the runtime folder, `/run` for a system unit.
        "InaccessiblePaths=%t/lampos-eyes-image\n",
        "InaccessiblePaths=-%t\n",
        // A specifier not resolved here is taken as hiding everything.
        "InaccessiblePaths=%d/x\n",
        // Quoted, as systemd unquotes it.
        "InaccessiblePaths=\"/run\"\n",
        "InaccessiblePaths=\"-/run/lampos-eyes-image/\"\n",
        "InaccessiblePaths=-\"%t\"\n",
        "InaccessiblePaths=/dev/ttyACM0 '/var/run'\n",
    ] {
        assert!(hides(&inaccessible_paths(unit), folder), "{unit}");
    }
    for unit in [
        "InaccessiblePaths=/run/lampos-eyes\n",
        "InaccessiblePaths=/run/lampos-eyes-imagex\n",
        "InaccessiblePaths=/run/lampos-eyes-image/camera.jpg\n",
        "InaccessiblePaths=/var/runx\n",
        "InaccessiblePaths=%S/lampos-eyes\n",
        "InaccessiblePaths=-%t/lampos-eyes\n",
        "InaccessiblePaths=\"/run/lampos-eyes\"\n",
        "InaccessiblePaths=\"/run/lampos-eyes-imagex\"\n",
        "InaccessiblePaths=/run\nInaccessiblePaths=\n",
        "",
    ] {
        assert!(!hides(&inaccessible_paths(unit), folder), "{unit}");
    }
}

/// The product's voice takes a look's picture from `camera/image` (#10152,
/// shipped on by #10242): it is given the eyes, and its unit does not hide
/// the eyes' image folder, which every other part's unit but the eyes' and
/// lamp-seen's does (#10303; lamp-update's
/// `only_the_eyes_see_camera_images_folder` names the voice beside
/// lamp-seen). Under that hide the file is never there, and every look would
/// go without its picture. The hide is read however it is written (with or
/// without `-`, quoted or not, beside other paths, after an empty reset, of a
/// folder above it such as `/run`, through `/var/run`, or with a specifier
/// such as `%t`), so a spelling can't slip past. Only the
/// shipped unit is read: a drop-in on a lamp that hides the folder again
/// passes every test, and its looks then go with `no file` in the journal.
#[test]
fn the_voices_unit_sees_the_eyes_image_and_is_given_the_eyes() {
    let unit = include_str!("../../../../deploy/product/lamp-voice.service");
    let folder = Path::new(EYES_IMAGE)
        .parent()
        .unwrap()
        .display()
        .to_string();
    assert_eq!(folder, "/run/lampos-eyes-image");
    let hidden = inaccessible_paths(unit);
    assert!(!hides(&hidden, &folder), "{hidden:?}");
    // Its other hide stays: only the body opens the servo port.
    assert!(
        hidden.iter().any(|path| path == "/dev/ttyACM0"),
        "{hidden:?}"
    );
    let eyes = environment_value(unit, crate::body_link::EYES_ENVIRONMENT);
    assert!(eyes.is_some_and(|path| !path.is_empty()));
}

/// A reading of the head is judged by the monotonic clock when its header
/// says it is this boot's, so a step of the wall clock moves nothing; one
/// with no clock (the body's today) by the wall clock, the one the parts
/// share; one of another boot not at all.
#[test]
fn a_head_readings_age_is_judged_by_the_clock_its_stamp_names() {
    let header = |clock: Option<&str>| lamp_bus::Header {
        topic: JointState::TOPIC.into(),
        kind: lamp_bus::Kind::Latest,
        enc: lamp_bus::JSON.into(),
        type_name: None,
        source: "body".into(),
        boot: "0123456789abcdef".into(),
        seq: 1,
        at_us: MONO,
        at_unix_ms: UNIX / 1_000,
        expires_ms: None,
        clock: clock.map(str::to_owned),
    };
    // 100 ms later by the monotonic clock, with the wall clock stepped back
    // an hour.
    let now = Now {
        unix_ms: UNIX / 1_000 + 100 - 3_600_000,
        monotonic_us: MONO + 100 * MS,
        boot_id: Some("boot-a"),
    };
    assert_eq!(reading_age_ms(&header(Some("boot-a")), &now), Some(100));
    assert_eq!(reading_age_ms(&header(Some("boot-b")), &now), None);
    // With no clock named, the wall clock: a step back reads as no age.
    assert_eq!(reading_age_ms(&header(None), &now), Some(0));
    let ahead = Now {
        unix_ms: UNIX / 1_000 + 200,
        ..now
    };
    assert_eq!(reading_age_ms(&header(None), &ahead), Some(200));
    // Older than FRESH_MS by either clock: the head is taken as moving.
    let joints = JointState {
        name: vec![],
        position: vec![],
        velocity: vec![],
        effort: vec![],
        commanded: vec![],
    };
    let stale = reading_age_ms(
        &header(Some("boot-a")),
        &Now {
            monotonic_us: MONO + (head_settle::FRESH_MS + 1) * MS,
            ..now
        },
    )
    .unwrap();
    assert_eq!(head_settle::head_of(&joints, 0, stale, false), Head::Moving);
}
