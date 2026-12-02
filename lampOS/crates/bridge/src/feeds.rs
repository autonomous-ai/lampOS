//! What feeds the subscriptions: one bus subscriber for each subscribed
//! topic, shared by every client that subscribes to it, and one reader of
//! the eyes' newest frame. Each runs on a thread of its own while any
//! client holds it, and ends within its next wait once the last lets go.
//! And the channels the bridge's own code publishes on ([`Made`]), which
//! need no thread.
use crate::channels;
use base64::Engine as _;
use lamp_bus::{Bus, Message, Subscriber};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs, io,
    path::PathBuf,
    sync::{
        Arc, LazyLock, Mutex, PoisonError, Weak,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::broadcast;

/// The bridge's name as a bus subscriber, and as a publisher.
pub const NAME: &str = "bridge";
/// How long a feed's thread waits for a message before it looks whether it
/// is still wanted: the longest a let-go topic keeps its socket.
const WAIT: Duration = Duration::from_millis(200);
/// Messages held for a client that reads slowly: one that falls further
/// behind loses the oldest.
const QUEUED: usize = 256;
/// The most feeds at once, each a thread and a socket.
const MOST_FEEDS: usize = 64;
/// The largest frame read, as lamp-control's (`camera::FRAME_MAX`).
const MOST_FRAME_BYTES: u64 = 256 * 1024;

/// One message for every client of a feed, already in its JSON.
#[derive(Debug)]
pub struct Frame {
    /// When it was sent, in nanoseconds since 1970: Message Data's time.
    pub at_ns: u64,
    pub payload: Vec<u8>,
    /// Its publisher, instance and count: the same message read twice (the
    /// kept value, and then the datagram) is sent once.
    pub key: Option<(String, String, u64)>,
}

impl Frame {
    pub fn of(message: &Message) -> Self {
        Self {
            at_ns: ns_of_ms(message.header.at_unix_ms),
            payload: channels::payload(&message.header, &message.payload),
            key: Some((
                message.header.source.clone(),
                message.header.boot.clone(),
                message.header.seq,
            )),
        }
    }
}

/// A channel the bridge's own code publishes on, as it publishes: one
/// sender for the whole process, so a module reaches it with no handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Made {
    /// `think/slow/events` (`crate::slow`).
    ThinkSlowEvents,
}

static THINK_SLOW_EVENTS: LazyLock<broadcast::Sender<Arc<Frame>>> =
    LazyLock::new(|| broadcast::channel(QUEUED).0);

impl Made {
    pub fn sender(self) -> &'static broadcast::Sender<Arc<Frame>> {
        match self {
            Self::ThinkSlowEvents => &THINK_SLOW_EVENTS,
        }
    }
}

/// Send `event` to every client subscribed to `made` now; with none,
/// nothing is kept.
pub fn publish_made(made: Made, event: &Value) {
    let _ = made.sender().send(Arc::new(Frame {
        at_ns: now_ns(),
        payload: event.to_string().into_bytes(),
        key: None,
    }));
}

/// A feed while anyone holds it: dropping the last holder stops its thread.
pub struct Feed {
    pub sender: broadcast::Sender<Arc<Frame>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// When a feed's thread ends: its own feed is let go, or the bridge stops.
struct Stop {
    own: Arc<AtomicBool>,
    all: Arc<AtomicBool>,
}

impl Stop {
    fn now(&self) -> bool {
        self.own.load(Ordering::Acquire) || self.all.load(Ordering::Acquire)
    }
}

/// Counts a feed's thread while it runs, however it ends.
struct Running(Arc<AtomicUsize>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Topic(String),
    Camera,
}

type Work = Box<dyn FnOnce(broadcast::Sender<Arc<Frame>>, Stop) + Send>;

#[derive(Default)]
pub struct Feeds {
    held: Mutex<HashMap<Key, Weak<Feed>>>,
    running: Arc<AtomicUsize>,
    stopping: Arc<AtomicBool>,
}

impl Feeds {
    /// The feed of a bus topic, bound now if nobody holds one, so that what
    /// is published from here on reaches it.
    pub fn topic(&self, bus: &Bus, topic: &str) -> io::Result<Arc<Feed>> {
        self.hold(Key::Topic(topic.to_owned()), || {
            let subscriber = bus.subscribe(topic, NAME)?;
            Ok(Box::new(move |sender, stop| {
                follow(subscriber, &sender, &stop)
            }))
        })
    }

    /// The feed of the camera's newest frame.
    pub fn camera(&self, camera: Camera) -> io::Result<Arc<Feed>> {
        self.hold(Key::Camera, || {
            Ok(Box::new(move |sender, stop| watch(&camera, &sender, &stop)))
        })
    }

    fn hold(&self, key: Key, start: impl FnOnce() -> io::Result<Work>) -> io::Result<Arc<Feed>> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(feed) = held.get(&key).and_then(Weak::upgrade) {
            return Ok(feed);
        }
        held.retain(|_, feed| feed.strong_count() > 0);
        if held.len() >= MOST_FEEDS {
            return Err(io::Error::other(format!(
                "{MOST_FEEDS} topics are subscribed already, the most at once"
            )));
        }
        let work = start()?;
        let (sender, _) = broadcast::channel(QUEUED);
        let own = Arc::new(AtomicBool::new(false));
        let stop = Stop {
            own: own.clone(),
            all: self.stopping.clone(),
        };
        self.running.fetch_add(1, Ordering::AcqRel);
        let running = Running(self.running.clone());
        let thread_sender = sender.clone();
        thread::Builder::new()
            .name("lamp-bridge-feed".into())
            .spawn(move || {
                let _running = running;
                work(thread_sender, stop);
            })?;
        let feed = Arc::new(Feed { sender, stop: own });
        held.insert(key, Arc::downgrade(&feed));
        Ok(feed)
    }

    /// Stop every feed, and wait at most `within` for their threads to let
    /// their sockets go.
    pub async fn stop_all(&self, within: Duration) {
        self.stopping.store(true, Ordering::Release);
        let until = tokio::time::Instant::now() + within;
        while self.running.load(Ordering::Acquire) > 0 && tokio::time::Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

/// A bus topic's messages, to every client of its feed.
fn follow(mut subscriber: Subscriber, sender: &broadcast::Sender<Arc<Frame>>, stop: &Stop) {
    // The kept value goes to each client as it subscribes (`Bus::latest`):
    // taken here, so `recv` does not hand it over a second time.
    let _ = subscriber.latest();
    let mut failing = false;
    while !stop.now() {
        match subscriber.recv(WAIT) {
            Ok(Some(message)) => {
                failing = false;
                // Nobody listening between two subscriptions is not a fault.
                let _ = sender.send(Arc::new(Frame::of(&message)));
            }
            Ok(None) => {}
            Err(error) => {
                if !failing {
                    eprintln!(
                        "lamp-bridge: reading {} failed, trying again: {error}",
                        subscriber.topic()
                    );
                }
                failing = true;
                thread::sleep(WAIT);
            }
        }
    }
}

/// Where the camera's frames are read.
#[derive(Clone, Debug)]
pub struct Camera {
    pub bus: Bus,
    /// The eyes' sight file (`lamp-eyes --sight-file`), read while the eyes
    /// publish no `camera/image`.
    pub sight: PathBuf,
    /// How often the frame is looked at: 200 ms, about 5 frames a second.
    pub every: Duration,
    /// A frame older than this is the camera closed or stalled (2 s, as
    /// lamp-control's `camera::FRESH`).
    pub fresh: Duration,
}

/// The newest frame, each new one once.
fn watch(camera: &Camera, sender: &broadcast::Sender<Arc<Frame>>, stop: &Stop) {
    let mut last = None;
    while !stop.now() {
        if let Some(frame) = newest(camera, &mut last) {
            let _ = sender.send(Arc::new(frame));
        }
        thread::sleep(camera.every);
    }
}

/// The file that holds the newest frame, and when the frame was taken if
/// the eyes said: the file `camera/image` names, while its kept value is a
/// JPEG and current, else the sight file.
fn frame_file(camera: &Camera) -> (PathBuf, Option<SystemTime>) {
    let named = camera
        .bus
        .latest(lamp_msgs::ImageRef::TOPIC)
        .ok()
        .flatten()
        .filter(|kept| !kept.expired)
        .and_then(|kept| kept.parse::<lamp_msgs::ImageRef>().ok())
        .filter(|image| image.check().is_ok() && image.encoding == "jpeg");
    match named {
        Some(image) => {
            let taken = (image.stamp.is_finite() && image.stamp > 0.0)
                .then(|| UNIX_EPOCH + Duration::from_secs_f64(image.stamp));
            (PathBuf::from(image.path), taken)
        }
        None => (camera.sight.clone(), None),
    }
}

/// The newest frame as a `foxglove.CompressedImage`, if it is whole, fresh
/// and not the one sent last. A frame caught mid-write is tried again at
/// the next look.
fn newest(camera: &Camera, last: &mut Option<(PathBuf, SystemTime, u64)>) -> Option<Frame> {
    let (path, taken) = frame_file(camera);
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MOST_FRAME_BYTES {
        return None;
    }
    let modified = meta.modified().ok()?;
    let seen = (path.clone(), modified, meta.len());
    if last.as_ref() == Some(&seen) {
        return None;
    }
    if SystemTime::now()
        .duration_since(modified)
        .is_ok_and(|age| age > camera.fresh)
    {
        return None;
    }
    let jpeg = fs::read(&path).ok()?;
    if !is_whole_jpeg(&jpeg) {
        return None;
    }
    *last = Some(seen);
    let at = taken.unwrap_or(modified);
    Some(compressed_image(at, &jpeg))
}

/// As lamp-control checks the eyes' frame: a JPEG's start and end markers.
fn is_whole_jpeg(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xff, 0xd8]) && bytes.ends_with(&[0xff, 0xd9])
}

/// `foxglove.CompressedImage` in JSON: the JPEG in base64, which a browser
/// shows as `data:image/jpeg;base64,…`.
fn compressed_image(at: SystemTime, jpeg: &[u8]) -> Frame {
    let since = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    let payload = json!({
        "timestamp": {"sec": since.as_secs(), "nsec": since.subsec_nanos()},
        "frame_id": "camera",
        "data": base64::engine::general_purpose::STANDARD.encode(jpeg),
        "format": "jpeg",
    });
    Frame {
        at_ns: u64::try_from(since.as_nanos()).unwrap_or(u64::MAX),
        payload: payload.to_string().into_bytes(),
        key: None,
    }
}

/// Milliseconds since 1970 as nanoseconds, or now for a stamp of 0.
pub fn ns_of_ms(ms: u64) -> u64 {
    if ms == 0 {
        return now_ns();
    }
    ms.saturating_mul(1_000_000)
}

pub fn now_ns() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_nanos()).unwrap_or(u64::MAX)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_sent_once_whole_and_fresh() {
        let root = PathBuf::from(format!("/tmp/lbr-src-{}-camera", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bus")).unwrap();
        let camera = Camera {
            bus: Bus::new(root.join("bus")).unwrap(),
            sight: root.join("sight.jpg"),
            every: Duration::from_millis(10),
            fresh: Duration::from_secs(2),
        };
        let mut last = None;
        assert!(
            newest(&camera, &mut last).is_none(),
            "no file: the camera is closed"
        );
        fs::write(&camera.sight, [0xff, 0xd8, 1, 2]).unwrap();
        assert!(newest(&camera, &mut last).is_none(), "caught mid-write");
        fs::write(&camera.sight, [0xff, 0xd8, 1, 2, 0xff, 0xd9]).unwrap();
        let frame = newest(&camera, &mut last).expect("a whole frame");
        let sent: serde_json::Value = serde_json::from_slice(&frame.payload).unwrap();
        assert_eq!(sent["format"], "jpeg");
        assert_eq!(sent["frame_id"], "camera");
        assert_eq!(sent["data"], "/9gBAv/Z");
        assert!(sent["timestamp"]["sec"].as_u64().unwrap() > 0);
        assert!(newest(&camera, &mut last).is_none(), "the same frame once");
        fs::remove_dir_all(&root).unwrap();
    }
}
