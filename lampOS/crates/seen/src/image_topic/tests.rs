use super::*;
use crate::frames::{Sink, Step, Taker};
use crate::gate::Closed;
use lamp_bus::Publisher;
use std::fs;

/// A short bus root (a socket's path must be short) and the eyes' folder.
struct Place {
    base: PathBuf,
    bus: Bus,
    folder: PathBuf,
}

impl Place {
    fn new(name: &str) -> Self {
        let base = PathBuf::from(format!("/tmp/sit-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let folder = base.join("image");
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(base.join("bus")).unwrap();
        let bus = Bus::new(base.join("bus")).unwrap();
        Self { base, bus, folder }
    }

    fn eyes(&self) -> Publisher {
        let mut out = self
            .bus
            .publisher_declared(ImageRef::TOPIC, &ImageRef::declaration(), "eyes")
            .unwrap();
        out.expires_after(Some(Duration::from_secs(2)));
        out
    }

    /// The eyes' frame written and said, captured `ago_ms` ago.
    fn say(&self, out: &mut Publisher, ago_ms: u64) {
        // As the eyes write it: beside, then renamed over it (a new file).
        fs::write(self.folder.join("camera.jpg.new"), b"\xff\xd8frame\xff\xd9").unwrap();
        fs::rename(
            self.folder.join("camera.jpg.new"),
            self.folder.join("camera.jpg"),
        )
        .unwrap();
        let image = ImageRef {
            path: self.folder.join("camera.jpg").display().to_string(),
            width: 640,
            height: 480,
            encoding: "jpeg".into(),
            stamp: (unix_ms() - ago_ms) as f64 / 1_000.0,
        };
        out.publish_json(1, &image).unwrap();
    }

    fn source(&self) -> TopicImage {
        let mut source = TopicImage::new(&self.bus, &self.folder);
        assert!(source.connect().unwrap());
        source
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn asked(source: &mut TopicImage) -> Option<Frame> {
    source.request(crate::frames::MAX_AGE_US).unwrap();
    let mut jpeg = Vec::new();
    source.poll(&mut jpeg).unwrap()
}

#[test]
fn a_frame_said_by_a_good_message_is_handed_under_the_topics_lineage() {
    let place = Place::new("good");
    let mut source = place.source();
    let mut out = place.eyes();
    place.say(&mut out, 10);
    source.request(crate::frames::MAX_AGE_US).unwrap();
    let mut jpeg = Vec::new();
    let frame = source.poll(&mut jpeg).unwrap().expect("a frame");
    assert_eq!(jpeg, b"\xff\xd8frame\xff\xd9");
    assert_eq!(
        (frame.width, frame.height, frame.format),
        (640, 480, *b"MJPG")
    );
    assert!(matches!(frame.lineage, Lineage::Topic { .. }));
    assert_eq!(source.outstanding(), None);
}

#[test]
fn a_frame_older_than_the_request_allows_is_not_handed() {
    let place = Place::new("old");
    let mut source = place.source();
    let mut out = place.eyes();
    place.say(&mut out, 900);
    assert!(asked(&mut source).is_none());
    // The request stays out for a newer frame.
    assert!(source.outstanding().is_some());
}

#[test]
fn a_file_replaced_while_it_was_read_is_dropped() {
    let place = Place::new("swap");
    let mut source = place.source();
    let mut out = place.eyes();
    place.say(&mut out, 10);
    let file = place.folder.join("camera.jpg");
    source.after_read = Some(Box::new(move || {
        // A new file under the name: another inode.
        let _ = fs::remove_file(&file);
        fs::write(&file, b"another").unwrap();
    }));
    let mut jpeg = Vec::new();
    source.request(crate::frames::MAX_AGE_US).unwrap();
    assert!(source.poll(&mut jpeg).unwrap().is_none());
    assert!(jpeg.iter().all(|&byte| byte == 0), "the copy is wiped");
    assert_eq!(source.counts().dropped, 1);
}

#[test]
fn a_file_removed_when_the_camera_closed_is_not_read() {
    let place = Place::new("gone");
    let mut source = place.source();
    let mut out = place.eyes();
    place.say(&mut out, 10);
    fs::remove_file(place.folder.join("camera.jpg")).unwrap();
    assert!(asked(&mut source).is_none());
    assert_eq!(source.counts().gone, 1);
}

#[test]
fn a_link_at_the_files_name_is_refused() {
    let place = Place::new("link");
    let mut source = place.source();
    let mut out = place.eyes();
    place.say(&mut out, 10);
    let elsewhere = place.base.join("elsewhere.jpg");
    fs::write(&elsewhere, b"not the camera's").unwrap();
    fs::remove_file(place.folder.join("camera.jpg")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, place.folder.join("camera.jpg")).unwrap();
    source.request(crate::frames::MAX_AGE_US).unwrap();
    let mut jpeg = Vec::new();
    assert!(source.poll(&mut jpeg).is_err());
    assert!(jpeg.is_empty());
}

#[test]
fn a_file_outside_the_folder_is_refused() {
    let place = Place::new("out");
    let mut source = place.source();
    let mut out = place.eyes();
    let image = ImageRef {
        path: place.base.join("camera.jpg").display().to_string(),
        width: 640,
        height: 480,
        encoding: "jpeg".into(),
        stamp: unix_ms() as f64 / 1_000.0,
    };
    out.publish_json(1, &image).unwrap();
    source.request(crate::frames::MAX_AGE_US).unwrap();
    assert!(source.poll(&mut Vec::new()).is_err());
}

/// A sink that keeps the lineage of each frame it was lent, and how often
/// sending stopped.
#[derive(Default)]
struct Count {
    lineages: Vec<Lineage>,
    stopped: usize,
}

impl Sink for Count {
    fn frame(&mut self, _: u64, frame: &Frame, _: &[u8]) {
        self.lineages.push(frame.lineage.clone());
    }
    fn stopped(&mut self) {
        self.stopped += 1;
    }
}

const OPEN: Result<(), Closed> = Ok(());

/// A taker on the place's camera/image with one frame handed at step 2.
fn handed(place: &Place, out: &mut Publisher) -> (Taker<TopicImage>, Count) {
    let mut taker = Taker::with_every(place.source(), 0);
    let mut sink = Count::default();
    place.say(out, 10);
    assert_eq!(taker.step(OPEN, 1, &mut sink), Step::Requested);
    assert_eq!(taker.step(OPEN, 2, &mut sink), Step::Handed);
    (taker, sink)
}

/// The camera closed (the eyes removed the file, no new message): the next
/// step, with no request out, drops everything at once, as a link's close.
/// A frame after it is under another lineage.
#[test]
fn a_close_after_a_frame_drops_everything_at_once() {
    let place = Place::new("close");
    let mut out = place.eyes();
    let (mut taker, mut sink) = handed(&place, &mut out);
    fs::remove_file(place.folder.join("camera.jpg")).unwrap();
    assert_eq!(taker.step(OPEN, 3, &mut sink), Step::Lost);
    assert_eq!(sink.stopped, 1);
    assert!(!taker.holds_anything());
    // Opened again: the next frame is handed under a new lineage.
    place.say(&mut out, 10);
    let mut step = 4;
    while sink.lineages.len() < 2 && step < 10 {
        taker.step(OPEN, step, &mut sink);
        step += 1;
    }
    assert_eq!(sink.lineages.len(), 2, "handed again");
    assert_ne!(sink.lineages[0], sink.lineages[1]);
}

/// The messages stopping (the last one expired) is a close too.
#[test]
fn the_messages_stopping_is_a_close() {
    let place = Place::new("stop");
    let mut out = place.eyes();
    out.expires_after(Some(Duration::from_millis(100)));
    let (mut taker, mut sink) = handed(&place, &mut out);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(taker.step(OPEN, 3, &mut sink), Step::Lost);
    assert_eq!(sink.stopped, 1);
}

/// The eyes starting again (a new publisher, a new topic boot) is a close.
#[test]
fn the_eyes_beginning_again_drop_everything() {
    let place = Place::new("boot");
    let mut out = place.eyes();
    let (mut taker, mut sink) = handed(&place, &mut out);
    drop(out);
    let mut again = place.eyes();
    place.say(&mut again, 10);
    assert_eq!(taker.step(OPEN, 3, &mut sink), Step::Lost);
    assert_eq!(sink.stopped, 1);
    assert_eq!(taker.counts().lost, 1);
}

/// A newer frame renamed over the file with its own message is the camera
/// going on, not a close: handed under the same lineage.
#[test]
fn a_newer_frame_is_not_a_close() {
    let place = Place::new("next");
    let mut out = place.eyes();
    let (mut taker, mut sink) = handed(&place, &mut out);
    place.say(&mut out, 10);
    assert_eq!(taker.step(OPEN, 3, &mut sink), Step::Requested);
    assert_eq!(taker.step(OPEN, 4, &mut sink), Step::Handed);
    assert_eq!(sink.stopped, 0);
    assert_eq!(sink.lineages[0], sink.lineages[1]);
}
