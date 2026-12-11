use super::*;
use crate::frames::{Sink, Step, Taker};
use lamp_bus::Publisher;
use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

/// The tests' clocks: the monotonic clock at [`MONO`] is the wall clock at
/// [`UNIX`] (a small wall time, so a stamp's microseconds are exact in an
/// `f64`).
const MONO: u64 = 50_000_000;
const UNIX: u64 = 1_000_000_000_000;

fn at(mono_us: u64) -> Now {
    Now {
        mono_us,
        unix_us: UNIX + mono_us - MONO,
    }
}

/// The stamp of a frame captured at `mono_us`.
fn stamp(mono_us: u64) -> f64 {
    (UNIX + mono_us - MONO) as f64 / 1e6
}

/// A JPEG of `width` by `height`, as an encoder makes it.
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

/// A bus of its own in a short root (a subscriber's socket path holds 103
/// bytes at most), the eyes' publisher and another's, the frame's file, and
/// the topic's source on the tests' clock.
struct Place {
    root: PathBuf,
    eyes: Publisher,
    other: Publisher,
    path: PathBuf,
    clock: Rc<Cell<Now>>,
    topic: FromTopic,
}

fn place(name: &str) -> Place {
    let root = PathBuf::from(format!("/tmp/{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("eyes")).unwrap();
    // Publishers look for a new subscriber at each message.
    let bus = Bus::new(root.join("bus"))
        .unwrap()
        .rescan_every(Duration::ZERO);
    let publisher = |source| {
        let mut out = bus
            .publisher_declared(ImageRef::TOPIC, &ImageRef::declaration(), source)
            .unwrap();
        out.expires_after(Some(Duration::from_secs(2)));
        out
    };
    let (eyes, other) = (publisher(SOURCE), publisher("mirror"));
    let path = root.join("eyes").join("camera.jpg");
    let clock = Rc::new(Cell::new(at(MONO)));
    let theirs = Rc::clone(&clock);
    let topic =
        FromTopic::with(bus, path.to_str().unwrap(), Box::new(move || theirs.get())).unwrap();
    Place {
        root,
        eyes,
        other,
        path,
        clock,
        topic,
    }
}

impl Place {
    /// Another source of the same topic and file on the same clock, for a
    /// taker to own.
    fn another(&self) -> FromTopic {
        let bus = Bus::new(self.root.join("bus"))
            .unwrap()
            .rescan_every(Duration::ZERO);
        let clock = Rc::clone(&self.clock);
        FromTopic::with(
            bus,
            self.path.to_str().unwrap(),
            Box::new(move || clock.get()),
        )
        .unwrap()
    }

    fn now(&mut self, mono_us: u64) {
        self.clock.set(at(mono_us));
    }

    /// The message for a frame of `size` captured at `captured_us` in the
    /// file.
    fn image(&self, size: (u32, u32), captured_us: u64) -> ImageRef {
        ImageRef {
            path: self.path.to_str().unwrap().into(),
            width: size.0,
            height: size.1,
            encoding: "jpeg".into(),
            stamp: stamp(captured_us),
        }
    }

    fn say(&mut self, image: &ImageRef) {
        self.eyes.publish_json(1, image).unwrap();
    }

    /// The frame written, as the eyes do, then said.
    fn frame(&mut self, bytes: &[u8], size: (u32, u32), captured_us: u64) {
        fs::write(&self.path, bytes).unwrap();
        let image = self.image(size, captured_us);
        self.say(&image);
    }

    /// Subscribed at `opened_us` (the gate opening), anything kept passed
    /// over, and a frame asked for at `asked_us`, as old as `max_age_us`.
    fn asked(&mut self, opened_us: u64, asked_us: u64, max_age_us: u32) {
        self.now(opened_us);
        assert!(self.topic.connect().unwrap());
        let mut none = Vec::new();
        assert!(self.topic.poll(&mut none).unwrap().is_none());
        self.now(asked_us);
        self.topic.request(max_age_us).unwrap();
    }

    fn poll(&mut self) -> io::Result<Option<(FrameMeta, Vec<u8>)>> {
        let mut jpeg = Vec::new();
        Ok(self.topic.poll(&mut jpeg)?.map(|meta| (meta, jpeg)))
    }

    fn done(self) {
        drop(self.topic);
        fs::remove_dir_all(&self.root).unwrap();
    }
}

#[test]
fn a_good_frame_is_taken_when_its_message_comes() {
    let mut at = place("lst-good");
    let frame = jpeg(64, 48);
    at.asked(MONO, MONO + 100_000, MAX_AGE_US);
    at.now(MONO + 200_000);
    at.frame(&frame, (64, 48), MONO + 170_000);
    let (meta, read) = at.poll().unwrap().expect("the frame");
    assert_eq!(read, frame, "the file, whole");
    assert_eq!((meta.width, meta.height), (64, 48));
    assert_eq!(meta.format, *b"MJPG");
    assert!(meta.derived.is_none());
    assert_eq!(meta.request, 1);
    // Captured 30 ms before the read, on the monotonic clock the ring's
    // mark compares.
    assert_eq!(meta.dequeue_completed_at_us, MONO + 170_000);
    assert_eq!(meta.copied_at_us, MONO + 200_000);
    assert!(crate::activity::sendable(&meta) || meta.width < 320);
    assert_eq!(at.topic.outstanding(), None, "the request answered");
    let counts = at.topic.counts();
    assert_eq!((counts.taken, counts.refused_total()), (1, 0));
    assert_eq!(counts.last_age_us, Some(30_000));
    assert_eq!(
        at.topic.notes(),
        vec![Note::First {
            width: 64,
            height: 48,
            bytes: frame.len(),
            age_us: 30_000
        }]
    );
    // No request out: what comes is passed over, unread and uncounted.
    at.frame(&frame, (64, 48), MONO + 180_000);
    assert!(at.poll().unwrap().is_none());
    assert_eq!(at.topic.counts().taken, 1);
    at.done();
}

#[test]
fn a_message_not_the_eyes_or_not_naming_the_file_is_passed_over() {
    let mut at = place("lst-msg");
    let frame = jpeg(64, 48);
    fs::write(&at.path, &frame).unwrap();
    at.asked(MONO, MONO + 100_000, MAX_AGE_US);
    at.now(MONO + 200_000);
    let good = at.image((64, 48), MONO + 150_000);
    // Another publisher on the topic.
    at.other.publish_json(1, &good).unwrap();
    assert!(at.poll().unwrap().is_none());
    // Another file, an encoding that isn't jpeg, and ones that don't check.
    let mut cases = Vec::new();
    let mut wrong = good.clone();
    wrong.path = at
        .root
        .join("eyes")
        .join("sight.jpg")
        .to_str()
        .unwrap()
        .into();
    cases.push((wrong, Refused::WrongPath));
    let mut other = good.clone();
    other.path = format!("{}/", at.path.display());
    cases.push((other, Refused::WrongPath));
    let mut rgb = good.clone();
    rgb.encoding = "rgb8".into();
    cases.push((rgb, Refused::NotJpeg));
    let mut relative = good.clone();
    relative.path = "camera.jpg".into();
    cases.push((relative, Refused::Invalid));
    let mut empty = good.clone();
    empty.width = 0;
    cases.push((empty, Refused::Invalid));
    let mut timeless = good.clone();
    timeless.stamp = 0.0;
    cases.push((timeless, Refused::Invalid));
    for (image, why) in &cases {
        at.say(image);
        assert!(at.poll().unwrap().is_none(), "{why:?}");
        assert_eq!(at.topic.outstanding(), Some(1), "still asked: {why:?}");
    }
    let counts = at.topic.counts();
    assert_eq!(counts.refused(Refused::NotEyes), 1);
    assert_eq!(counts.refused(Refused::WrongPath), 2);
    assert_eq!(counts.refused(Refused::NotJpeg), 1);
    assert_eq!(counts.refused(Refused::Invalid), 3);
    assert_eq!(counts.taken, 0);
    // Each reason told once.
    assert_eq!(
        at.topic.notes(),
        [
            Refused::NotEyes,
            Refused::WrongPath,
            Refused::NotJpeg,
            Refused::Invalid
        ]
        .map(Note::Refused)
    );
    assert_eq!(
        counts.refused_line(),
        "not_eyes 1, invalid 3, not_jpeg 1, wrong_path 2"
    );
    // The eyes' own message is taken, though another's came after it.
    at.say(&good);
    at.other.publish_json(1, &good).unwrap();
    assert!(at.poll().unwrap().is_some());
    at.done();
}

#[test]
fn a_symlink_a_folder_or_a_file_too_large_is_never_read() {
    let mut at = place("lst-file");
    let frame = jpeg(64, 48);
    let real = at.root.join("eyes").join("real.jpg");
    fs::write(&real, &frame).unwrap();
    std::os::unix::fs::symlink(&real, &at.path).unwrap();
    at.asked(MONO, MONO + 100_000, MAX_AGE_US);
    at.now(MONO + 200_000);
    let image = at.image((64, 48), MONO + 150_000);
    at.say(&image);
    assert!(at.poll().unwrap().is_none());
    assert_eq!(at.topic.counts().refused(Refused::Symlink), 1);
    // A folder in its place.
    fs::remove_file(&at.path).unwrap();
    fs::create_dir(&at.path).unwrap();
    at.say(&image);
    assert!(at.poll().unwrap().is_none());
    assert_eq!(at.topic.counts().refused(Refused::NotRegular), 1);
    fs::remove_dir(&at.path).unwrap();
    // Larger than the bound.
    at.topic.set_most_bytes(frame.len() - 1);
    at.say(&image);
    fs::write(&at.path, &frame).unwrap();
    assert!(at.poll().unwrap().is_none());
    assert_eq!(at.topic.counts().refused(Refused::TooLarge), 1);
    assert_eq!(at.topic.counts().taken, 0);
    assert_eq!(at.topic.outstanding(), Some(1));
    // At the bound it is read.
    at.topic.set_most_bytes(frame.len());
    at.say(&image);
    assert!(at.poll().unwrap().is_some());
    at.done();
}

#[test]
fn a_frame_whose_header_is_not_the_messages_size_is_refused_and_wiped() {
    let mut at = place("lst-size");
    at.asked(MONO, MONO + 100_000, MAX_AGE_US);
    at.now(MONO + 200_000);
    // Said 1280 by 960, the file 64 by 48.
    at.frame(&jpeg(64, 48), (1280, 960), MONO + 150_000);
    let mut out = Vec::new();
    assert!(at.topic.poll(&mut out).unwrap().is_none());
    assert!(out.is_empty(), "the copy wiped");
    // Not a JPEG at all.
    at.frame(b"not a picture", (64, 48), MONO + 160_000);
    assert!(at.topic.poll(&mut out).unwrap().is_none());
    assert!(out.is_empty());
    assert_eq!(at.topic.counts().refused(Refused::WrongSize), 2);
    at.frame(&jpeg(64, 48), (64, 48), MONO + 170_000);
    assert!(at.poll().unwrap().is_some());
    at.done();
}

/// The frame link's 500 ms (`frames::MAX_AGE_US`), from the message's
/// capture stamp to the read.
#[test]
fn a_frame_older_than_500_ms_when_read_is_stale() {
    let mut at = place("lst-age");
    let frame = jpeg(64, 48);
    let read = MONO + 1_000_000;
    at.asked(MONO, read, MAX_AGE_US);
    at.frame(&frame, (64, 48), read - 500_001);
    assert!(at.poll().unwrap().is_none());
    assert_eq!(at.topic.counts().refused(Refused::Stale), 1);
    at.frame(&frame, (64, 48), read - 500_000);
    let (meta, _) = at.poll().unwrap().expect("500 ms old is taken");
    assert_eq!(meta.dequeue_completed_at_us, read - 500_000);
    assert_eq!(at.topic.counts().last_age_us, Some(500_000));
    at.done();
}

/// Nothing captured before the gate last opened: the subscription made at
/// the open, and made again at each.
#[test]
fn a_frame_captured_before_the_gate_opened_is_refused() {
    let mut at = place("lst-open");
    let frame = jpeg(64, 48);
    let opened = MONO + 1_000_000;
    at.asked(opened, opened, MAX_AGE_US);
    at.now(opened + 50_000);
    at.frame(&frame, (64, 48), opened - 1);
    assert!(at.poll().unwrap().is_none());
    assert_eq!(at.topic.counts().refused(Refused::BeforeOpen), 1);
    at.frame(&frame, (64, 48), opened);
    assert!(at.poll().unwrap().is_some());
    // Closed and opened again: a fresh frame from before the new open is
    // refused too.
    at.topic.disconnect();
    assert!(!at.topic.connected() && at.topic.outstanding().is_none());
    let again = opened + 200_000;
    at.asked(again, again, MAX_AGE_US);
    at.now(again + 10_000);
    at.frame(&frame, (64, 48), again - 20_000);
    assert!(at.poll().unwrap().is_none());
    assert_eq!(at.topic.counts().refused(Refused::BeforeOpen), 2);
    at.done();
}

/// The frame link's rule the ring's mark relies on: no frame captured
/// before the request less its `max_age_us`. One is waited past, uncounted.
#[test]
fn a_frame_from_before_the_requests_window_is_waited_past() {
    let mut at = place("lst-window");
    let frame = jpeg(64, 48);
    let asked = MONO + 1_000_000;
    at.asked(MONO, asked, 40_000);
    at.now(asked + 100_000);
    at.frame(&frame, (64, 48), asked - 40_001);
    assert!(at.poll().unwrap().is_none());
    assert_eq!(at.topic.counts().refused_total(), 0);
    assert_eq!(at.topic.outstanding(), Some(1));
    at.frame(&frame, (64, 48), asked - 40_000);
    assert!(at.poll().unwrap().is_some());
    at.done();
}

/// The eyes remove the file the moment the camera closes, or its
/// permission ends or changes: the frame link's privacy close, so the taker
/// is told the link is lost.
#[test]
fn the_file_gone_is_the_camera_closed() {
    let mut at = place("lst-gone");
    at.asked(MONO, MONO + 100_000, MAX_AGE_US);
    at.now(MONO + 200_000);
    let image = at.image((64, 48), MONO + 150_000);
    at.say(&image);
    let error = at.poll().unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert_eq!(at.topic.counts().gone, 1);
    assert_eq!(at.topic.notes(), vec![Note::Gone]);
    at.done();
}

/// Where the taker hands a frame: what it was told.
#[derive(Default)]
struct Kept {
    frames: Vec<(u32, u32, usize, u64)>,
    stopped: u64,
}

impl Sink for Kept {
    fn frame(&mut self, _: u64, meta: &FrameMeta, jpeg: &[u8]) {
        self.frames.push((
            meta.width,
            meta.height,
            jpeg.len(),
            meta.dequeue_completed_at_us,
        ));
    }
    fn stopped(&mut self) {
        self.stopped += 1;
    }
}

/// Through a real bus, as `serve` runs it: the taker subscribes once the
/// gate opens, asks, takes the frame the eyes say and hands it on; the gate
/// closing drops the subscription and the request, and nothing is read
/// while it is closed.
#[test]
fn through_a_real_bus_the_taker_takes_a_frame_from_camera_image() {
    let mut at = place("lst-bus");
    let frame = jpeg(320, 240);
    let mut taker = Taker::with_every(at.another(), 1_200_000);
    let mut sink = Kept::default();
    // Closed: nothing subscribed, so nothing said reaches it.
    at.now(MONO);
    assert_eq!(taker.step(Err(Closed::Nobody), MONO, &mut sink), Step::Idle);
    assert!(!taker.source().connected());
    at.frame(&frame, (320, 240), MONO);
    // Open: subscribed and asked in the same step.
    let open = MONO + 100_000;
    at.now(open);
    assert_eq!(taker.step(Ok(()), open, &mut sink), Step::Requested);
    assert!(taker.source().connected());
    // The eyes' next frame, said 30 ms after its capture.
    at.frame(&frame, (320, 240), open + 70_000);
    at.now(open + 100_000);
    assert_eq!(taker.step(Ok(()), open + 100_000, &mut sink), Step::Handed);
    assert_eq!(sink.frames, vec![(320, 240, frame.len(), open + 70_000)]);
    assert_eq!(taker.counts().handed, 1);
    assert_eq!(taker.source().counts().taken, 1);
    // The next request at its time; the gate closes with it out.
    let next = open + 100_000 + 1_200_000;
    at.now(next);
    assert_eq!(taker.step(Ok(()), next, &mut sink), Step::Requested);
    at.frame(&frame, (320, 240), next + 10_000);
    at.now(next + 50_000);
    assert_eq!(
        taker.step(Err(Closed::PrivacyClosed), next + 50_000, &mut sink),
        Step::Dropped(Closed::PrivacyClosed)
    );
    assert!(!taker.holds_anything());
    assert!(!taker.source().connected() && taker.source().outstanding().is_none());
    assert_eq!(sink.frames.len(), 1, "nothing read while closed");
    assert!(sink.stopped >= 1);
    // Open again, subscribed and asked again; the file gone while the
    // request is out: the link lost.
    let back = next + 500_000;
    at.now(back);
    assert_eq!(taker.step(Ok(()), back, &mut sink), Step::Requested);
    let image = at.image((320, 240), back + 10_000);
    fs::remove_file(&at.path).unwrap();
    at.say(&image);
    at.now(back + 50_000);
    assert_eq!(taker.step(Ok(()), back + 50_000, &mut sink), Step::Lost);
    assert!(!taker.source().connected());
    assert_eq!(taker.counts().lost, 1);
    drop(taker);
    at.done();
}

/// `voice/privacy`'s lineage, the topic's stand-in for the frame link's
/// grant: a change while the gate stays open closes the frames' gate for
/// that step; a closed gate forgets it; open with none known is closed.
#[test]
fn the_privacy_lineage_changing_while_open_closes_the_frames_gate() {
    let mut lineage = Lineage::default();
    let boot = "0123456789abcdef0123456789abcdef";
    assert_eq!(lineage.gate(Ok(()), Some((boot, 1))), Ok(()));
    assert_eq!(lineage.gate(Ok(()), Some((boot, 1))), Ok(()));
    // Closed and opened again between two steps: another generation.
    assert_eq!(
        lineage.gate(Ok(()), Some((boot, 3))),
        Err(Closed::PrivacyClosed)
    );
    assert_eq!(lineage.changes(), 1);
    assert_eq!(lineage.gate(Ok(()), Some((boot, 3))), Ok(()));
    // Another controller.
    let other = "fedcba9876543210fedcba9876543210";
    assert_eq!(
        lineage.gate(Ok(()), Some((other, 3))),
        Err(Closed::PrivacyClosed)
    );
    // A closed gate is as it is, and forgets the lineage.
    assert_eq!(
        lineage.gate(Err(Closed::Nobody), Some((other, 3))),
        Err(Closed::Nobody)
    );
    assert_eq!(lineage.gate(Ok(()), Some((boot, 9))), Ok(()));
    assert_eq!(lineage.gate(Ok(()), None), Err(Closed::PrivacyUnknown));
    assert_eq!(lineage.changes(), 2);
}

#[test]
fn a_frames_size_is_read_from_its_header_up_to_the_scan() {
    assert_eq!(jpeg_size(&jpeg(64, 48)), Some((64, 48)));
    assert_eq!(jpeg_size(&jpeg(1280, 960)), Some((1280, 960)));
    let whole = jpeg(64, 48);
    assert_eq!(jpeg_size(b""), None);
    assert_eq!(jpeg_size(&whole[1..]), None);
    assert_eq!(jpeg_size(&whole[..20]), None);
    let mut no_header = vec![0xff, 0xd8];
    no_header.extend([0xff, 0xdb, 0x00, 0x04, 0x00, 0x00]);
    no_header.extend([0xff, 0xda, 0x00, 0x08, 0, 0, 0, 0, 0, 0, 0xff, 0xd9]);
    assert_eq!(jpeg_size(&no_header), None);
}

#[test]
fn the_switch_and_the_file_are_named_exactly() {
    assert_eq!(ENVIRONMENT, "LAMP_SEEN_FROM_TOPIC");
    assert_eq!(PATH, "/run/lampos-eyes/camera.jpg");
    assert_eq!(MOST_BYTES, lamp_camera::MAX_FRAME_BYTES);
    for why in Refused::ALL {
        assert_eq!(Refused::ALL[why.index()], why);
    }
}
