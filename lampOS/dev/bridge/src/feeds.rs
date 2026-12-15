//! What feeds the subscriptions: one bus subscriber for each subscribed
//! topic, shared by every client that subscribes to it, and one reader of
//! the eyes' newest frame. Each runs on a thread of its own while any
//! client holds it, and ends within its next wait once the last lets go.
//! And the channels the bridge's own code publishes on ([`Made`]), which
//! need no thread.
//!
//! A feed keeps the newest kept (`latest`) value it has had, and a client
//! joins under the lock the feed tells under ([`Feed::join`]): the client
//! is given that value, then everything the feed has after it, so no value
//! falls between the two and none comes twice or out of order.
use crate::channels;
use base64::Engine as _;
use lamp_bus::{Bus, Header, Kind, Message, Now, Subscriber};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read as _},
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering},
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
/// The most feeds at once, each a thread and a socket: every topic a lamp
/// has and room to spare (Mirror subscribes to all, 118 on a lamp on 2 Dec;
/// the bus could name about 141 then).
pub const MOST_FEEDS: usize = 256;
/// A feed's thread's stack: it reads into the heap, and parses no more than
/// a sound block's header or a frame's `camera/image`.
const FEED_STACK: usize = 256 * 1024;
/// The largest frame read, as lamp-control's (`camera::FRAME_MAX`).
const MOST_FRAME_BYTES: u64 = 256 * 1024;

/// A message's publisher, its instance and its count.
pub type Key = (String, String, u64);

/// One message for every client of a feed, already in its JSON.
#[derive(Debug)]
pub struct Frame {
    /// When it was sent, in nanoseconds since 1970: Message Data's time.
    pub at_ns: u64,
    pub payload: Vec<u8>,
    /// Its publisher, instance and count, for a bus message.
    pub key: Option<Key>,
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

    /// Whether this frame comes after `kept` a client was given: anything of
    /// the same publisher instance at or below its count is that value, or
    /// older, and is not sent after it.
    pub fn is_after(&self, kept: Option<&Key>) -> bool {
        match (kept, &self.key) {
            (Some((source, boot, seq)), Some((of, instance, count)))
                if source == of && boot == instance =>
            {
                count > seq
            }
            _ => true,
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

/// The newest kept value a feed has had, with its header, to judge whether
/// it has expired when a client joins.
struct Kept {
    frame: Arc<Frame>,
    header: Header,
}

/// What a feed's thread and its holders share.
struct Told {
    sender: broadcast::Sender<Arc<Frame>>,
    /// Changed, and joined, under this lock alone.
    kept: Mutex<Option<Kept>>,
}

impl Told {
    fn kept(&self) -> MutexGuard<'_, Option<Kept>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A bus message to every client, and, of kind `latest`, the value a
    /// client that joins later is given first.
    fn tell(&self, message: &Message) {
        let frame = Arc::new(Frame::of(message));
        let mut kept = self.kept();
        if message.header.kind == Kind::Latest {
            *kept = Some(Kept {
                frame: frame.clone(),
                header: message.header.clone(),
            });
        }
        // Nobody listening between two subscriptions is not a fault.
        let _ = self.sender.send(frame);
    }
}

/// A feed's thread runs: someone holds the feed.
const RUNNING: u8 = 0;
/// Its last holder let go: the thread ends at its next look, unless a new
/// holder takes the feed back first.
const LET_GO: u8 = 1;
/// The thread has ended, or is ending: the feed is never taken back.
const ENDED: u8 = 2;

/// A feed while anyone holds it: dropping the last holder lets its thread
/// end, unless the feed is taken back before it looks.
pub struct Feed {
    told: Arc<Told>,
    life: Arc<AtomicU8>,
}

impl Feed {
    /// Listen from now on, and the newest kept value the feed has had unless
    /// it has expired by `now`: both under the lock the feed tells under.
    pub fn join(&self, now: &Now<'_>) -> (broadcast::Receiver<Arc<Frame>>, Option<Arc<Frame>>) {
        let kept = self.told.kept();
        let receiver = self.told.sender.subscribe();
        let value = kept
            .as_ref()
            .filter(|kept| !kept.header.expired_by(now))
            .map(|kept| kept.frame.clone());
        (receiver, value)
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        let _ = self
            .life
            .compare_exchange(RUNNING, LET_GO, Ordering::AcqRel, Ordering::Acquire);
    }
}

/// When a feed's thread ends: its feed was let go and not taken back, or
/// the bridge stops. The end is decided here alone, by one exchange, so a
/// holder taking the feed back finds it running or ended, never between.
struct Stop {
    life: Arc<AtomicU8>,
    all: Arc<AtomicBool>,
}

impl Stop {
    fn now(&self) -> bool {
        if self.all.load(Ordering::Acquire) {
            self.life.store(ENDED, Ordering::Release);
            return true;
        }
        self.life
            .compare_exchange(LET_GO, ENDED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }
}

/// A feed's thread while it runs, however it ends (a panic too): counted
/// until it has ended, and its feed never taken back after.
struct Running {
    count: Arc<AtomicUsize>,
    life: Arc<AtomicU8>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.life.store(ENDED, Ordering::Release);
        self.count.fetch_sub(1, Ordering::AcqRel);
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Held {
    Topic(String),
    Camera,
}

/// A feed as the bridge keeps it: its holders' handle, and what lets it be
/// taken back while its thread still runs.
struct Entry {
    feed: Weak<Feed>,
    told: Arc<Told>,
    life: Arc<AtomicU8>,
}

type Work = Box<dyn FnOnce(&Told, &Stop) + Send>;

pub struct Feeds {
    held: Mutex<HashMap<Held, Entry>>,
    /// Feed threads alive, let go or not: never more than `most`.
    running: Arc<AtomicUsize>,
    most: usize,
    stopping: Arc<AtomicBool>,
}

impl Default for Feeds {
    fn default() -> Self {
        Self::with_most(MOST_FEEDS)
    }
}

impl Feeds {
    /// Feeds of at most `most` threads at once.
    pub fn with_most(most: usize) -> Self {
        Self {
            held: Mutex::new(HashMap::new()),
            running: Arc::new(AtomicUsize::new(0)),
            most,
            stopping: Arc::new(AtomicBool::new(false)),
        }
    }

    /// The feed of a bus topic, bound now if nobody holds one, so that what
    /// is published from here on reaches it. The topic's kept value is taken
    /// here, before the feed's thread starts, as the feed's own: one
    /// published meanwhile comes to the thread as a datagram, or from the
    /// topic's file, and is never counted had unseen.
    pub fn topic(&self, bus: &Bus, topic: &str) -> io::Result<Arc<Feed>> {
        self.hold(Held::Topic(topic.to_owned()), |told| {
            let mut subscriber = bus.subscribe(topic, NAME)?;
            if let Ok(Some(message)) = subscriber.latest()
                && !message.expired
            {
                told.tell(&message);
            }
            Ok(Box::new(move |told, stop| follow(subscriber, told, stop)))
        })
    }

    /// The feed of the camera's newest frame.
    pub fn camera(&self, camera: Camera) -> io::Result<Arc<Feed>> {
        self.hold(Held::Camera, |_| {
            Ok(Box::new(move |told, stop| watch(&camera, told, stop)))
        })
    }

    /// Feed threads alive now.
    #[cfg(test)]
    fn running(&self) -> usize {
        self.running.load(Ordering::Acquire)
    }

    fn hold(
        &self,
        key: Held,
        start: impl FnOnce(&Told) -> io::Result<Work>,
    ) -> io::Result<Arc<Feed>> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.retain(|_, entry| entry.life.load(Ordering::Acquire) != ENDED);
        if let Some(entry) = held.get_mut(&key) {
            if let Some(feed) = entry.feed.upgrade() {
                return Ok(feed);
            }
            // Let go a moment ago and still running: taken back, its socket
            // and kept value as they were (a page loaded again subscribes to
            // the same topics at once).
            if entry
                .life
                .compare_exchange(LET_GO, RUNNING, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                let feed = Arc::new(Feed {
                    told: entry.told.clone(),
                    life: entry.life.clone(),
                });
                entry.feed = Arc::downgrade(&feed);
                return Ok(feed);
            }
            held.remove(&key);
        }
        // Every thread counts until it has ended, a let-go one too: the most
        // holds exactly.
        if self.running.load(Ordering::Acquire) >= self.most {
            return Err(io::Error::other(format!(
                "{} topics are subscribed already, the most at once",
                self.most
            )));
        }
        let told = Arc::new(Told {
            sender: broadcast::channel(QUEUED).0,
            kept: Mutex::new(None),
        });
        let work = start(&told)?;
        let life = Arc::new(AtomicU8::new(RUNNING));
        let stop = Stop {
            life: life.clone(),
            all: self.stopping.clone(),
        };
        self.running.fetch_add(1, Ordering::AcqRel);
        let running = Running {
            count: self.running.clone(),
            life: life.clone(),
        };
        let thread_told = told.clone();
        thread::Builder::new()
            .name("lamp-bridge-feed".into())
            .stack_size(FEED_STACK)
            .spawn(move || {
                let _running = running;
                work(&thread_told, &stop);
            })?;
        let feed = Arc::new(Feed {
            told: told.clone(),
            life: life.clone(),
        });
        held.insert(
            key,
            Entry {
                feed: Arc::downgrade(&feed),
                told,
                life,
            },
        );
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
fn follow(mut subscriber: Subscriber, told: &Told, stop: &Stop) {
    let mut failing = false;
    while !stop.now() {
        match subscriber.recv(WAIT) {
            Ok(Some(message)) => {
                failing = false;
                told.tell(&message);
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
    /// A file written at each look while a client is subscribed, so a
    /// virtual lamp opens its simulated camera for it ([`WANTED`]). None on a
    /// lamp: nothing is written.
    pub wanted: Option<PathBuf>,
}

/// The virtual lamp's container alone sets this (its entrypoint), to a file
/// in its own run folder.
pub const WANTED: &str = "LAMP_BRIDGE_CAMERA_WANTED";

/// [`Camera::wanted`] from the environment: an absolute path, or none.
pub fn wanted_file(environment: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    environment(WANTED)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// The newest frame, each new one once.
fn watch(camera: &Camera, told: &Told, stop: &Stop) {
    let mut last = None;
    while !stop.now() {
        if let Some(wanted) = &camera.wanted {
            let _ = fs::write(wanted, b"");
        }
        if let Some(frame) = newest(camera, &mut last) {
            let _ = told.sender.send(Arc::new(frame));
        }
        thread::sleep(camera.every);
    }
}

/// The file that holds the newest frame, and when the frame was taken if
/// the eyes said: the file `camera/image` names, while its kept value is a
/// JPEG and current, else the sight file. A stamp that is no time this
/// clock can hold is not taken: the file's own time stands for it.
fn frame_file(camera: &Camera) -> (PathBuf, Option<SystemTime>) {
    let named = camera
        .bus
        .latest(lamp_msgs::ImageRef::TOPIC)
        .ok()
        .flatten()
        .filter(|kept| !kept.expired)
        .and_then(|kept| kept.parse::<lamp_msgs::ImageRef>().ok())
        .filter(|image| image.check().is_ok() && image.encoding == "jpeg")
        .and_then(|image| Some((in_eyes_folder(&camera.sight, &image.path)?, image.stamp)));
    match named {
        Some((path, stamp)) => {
            let taken = (stamp.is_finite() && stamp > 0.0)
                .then(|| Duration::try_from_secs_f64(stamp).ok())
                .flatten()
                .and_then(|since| UNIX_EPOCH.checked_add(since));
            (path, taken)
        }
        None => (camera.sight.clone(), None),
    }
}

/// `path` as a file in the eyes' own runtime folder (the sight file's,
/// `/run/lampos-eyes`), every link in it followed: none outside it, or one
/// that is not there, is taken.
fn in_eyes_folder(sight: &Path, path: &str) -> Option<PathBuf> {
    let folder = sight.parent()?.canonicalize().ok()?;
    let real = Path::new(path).canonicalize().ok()?;
    (real.starts_with(&folder) && real != folder).then_some(real)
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
    // Read through the opened file, at most one byte past the most: a file
    // that grew after its size was looked at is not taken whole.
    let file = fs::File::open(&path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut jpeg = Vec::new();
    file.take(MOST_FRAME_BYTES + 1)
        .read_to_end(&mut jpeg)
        .ok()?;
    if jpeg.len() as u64 > MOST_FRAME_BYTES || !is_whole_jpeg(&jpeg) {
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
    use lamp_bus::Declaration;
    use std::time::Instant;

    /// A scratch bus root of a test's own.
    struct Root(PathBuf);

    impl Root {
        fn new(name: &str) -> Self {
            let root = PathBuf::from(format!("/tmp/lbr-src-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("bus")).unwrap();
            Self(root)
        }

        fn bus(&self) -> Bus {
            Bus::new(self.0.join("bus"))
                .unwrap()
                .rescan_every(Duration::from_millis(10))
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn json_of(frame: &Frame) -> Value {
        serde_json::from_slice(&frame.payload).unwrap()
    }

    /// What a client is given: the kept value, then each later frame after
    /// it, until `until` is seen or two seconds pass.
    fn given(feed: &Feed, bus: &Bus, until: &Value) -> Vec<Value> {
        let (mut receiver, kept) = feed.join(&bus.now());
        let kept_key = kept.as_ref().and_then(|frame| frame.key.clone());
        let mut seen: Vec<Value> = kept.iter().map(|frame| json_of(frame)).collect();
        let deadline = Instant::now() + Duration::from_secs(2);
        while !seen.contains(until) && Instant::now() < deadline {
            match receiver.try_recv() {
                Ok(frame) if frame.is_after(kept_key.as_ref()) => seen.push(json_of(&frame)),
                Ok(_) | Err(broadcast::error::TryRecvError::Lagged(_)) => {}
                Err(_) => thread::sleep(Duration::from_millis(5)),
            }
        }
        seen
    }

    #[test]
    fn a_value_published_as_a_feed_starts_is_given_once_after_the_kept_one() {
        let root = Root::new("start");
        let bus = root.bus();
        let declared = Declaration::new("test_msgs/State", 1, Kind::Latest);
        let mut state = bus
            .publisher_declared("test/state", &declared, "fixture")
            .unwrap();
        state.publish_json(1, &json!("A")).unwrap();
        for _ in 0..20 {
            let feeds = Feeds::default();
            let feed = feeds.topic(&bus, "test/state").unwrap();
            // Published as the feed starts, before any client joins: it is the
            // kept value given, or a live one after it, never taken unseen.
            state.publish_json(2, &json!("B")).unwrap();
            let seen = given(&feed, &bus, &json!("B"));
            assert_eq!(seen.last(), Some(&json!("B")), "{seen:?}");
            assert_eq!(seen.iter().filter(|value| **value == json!("B")).count(), 1);
            state.publish_json(3, &json!("A")).unwrap();
        }
    }

    #[test]
    fn an_expired_kept_value_is_not_given() {
        let root = Root::new("expired");
        let bus = root.bus();
        let declared =
            Declaration::new("test_msgs/Brief", 1, Kind::Latest).lasting(Duration::from_millis(1));
        let mut brief = bus
            .publisher_declared("test/brief", &declared, "fixture")
            .unwrap();
        brief.publish_json(1, &json!("old")).unwrap();
        // Past its 1 ms and the bus's 50 ms grace.
        thread::sleep(Duration::from_millis(120));
        let feeds = Feeds::default();
        let feed = feeds.topic(&bus, "test/brief").unwrap();
        let (_receiver, kept) = feed.join(&bus.now());
        assert!(kept.is_none(), "an expired value is not given");
    }

    #[test]
    fn nothing_at_or_below_the_kept_count_of_its_publisher_follows_it() {
        let frame = |source: &str, boot: &str, seq: u64| Frame {
            at_ns: 1,
            payload: Vec::new(),
            key: Some((source.into(), boot.into(), seq)),
        };
        let kept: Key = ("body".into(), "b1".into(), 5);
        assert!(!frame("body", "b1", 4).is_after(Some(&kept)), "older");
        assert!(!frame("body", "b1", 5).is_after(Some(&kept)), "the same");
        assert!(frame("body", "b1", 6).is_after(Some(&kept)));
        assert!(
            frame("body", "b2", 1).is_after(Some(&kept)),
            "a new instance"
        );
        assert!(
            frame("voice", "b1", 1).is_after(Some(&kept)),
            "another publisher"
        );
        assert!(frame("body", "b1", 1).is_after(None));
    }

    #[test]
    fn the_most_feeds_holds_exactly_while_let_go_threads_end() {
        let root = Root::new("most");
        let bus = root.bus();
        let feeds = Feeds::with_most(4);
        let first: Vec<Arc<Feed>> = (0..4)
            .map(|n| feeds.topic(&bus, &format!("old/t{n}")).unwrap())
            .collect();
        assert!(feeds.topic(&bus, "old/t4").is_err(), "a fifth is refused");
        drop(first);
        // Let go, their threads still in their wait: other topics wait for
        // the places, and never more than four threads run.
        let mut new = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(3);
        while new.len() < 4 {
            assert!(feeds.running() <= 4, "{} threads", feeds.running());
            match feeds.topic(&bus, &format!("new/t{}", new.len())) {
                Ok(feed) => new.push(feed),
                Err(_) => {
                    assert!(Instant::now() < deadline, "no place came free");
                    thread::sleep(Duration::from_millis(5));
                }
            }
        }
        assert!(feeds.running() <= 4, "{} threads", feeds.running());
    }

    #[test]
    fn a_feed_let_go_is_taken_back_while_its_thread_runs() {
        let root = Root::new("back");
        let bus = root.bus();
        let feeds = Feeds::with_most(1);
        // A thread that looked in the very moment its feed was let go ends,
        // and its place comes free once it has: never two at once.
        let free = |feeds: &Feeds| {
            let deadline = Instant::now() + Duration::from_secs(1);
            while feeds.running() > 0 {
                assert!(Instant::now() < deadline, "the place never came free");
                thread::sleep(Duration::from_millis(5));
            }
        };
        let mut taken_back = 0;
        for _ in 0..10 {
            let feed = match feeds.topic(&bus, "back/state") {
                Ok(feed) => feed,
                Err(_) => {
                    free(&feeds);
                    feeds.topic(&bus, "back/state").unwrap()
                }
            };
            let was = Arc::as_ptr(&feed.told);
            drop(feed);
            match feeds.topic(&bus, "back/state") {
                Ok(again) => taken_back += usize::from(Arc::as_ptr(&again.told) == was),
                Err(_) => free(&feeds),
            }
            assert!(feeds.running() <= 1, "{} threads", feeds.running());
        }
        assert!(taken_back > 0, "never taken back");
    }

    #[test]
    fn a_frame_is_sent_once_whole_and_fresh() {
        let root = Root::new("camera");
        let camera = Camera {
            bus: root.bus(),
            sight: root.0.join("sight.jpg"),
            every: Duration::from_millis(10),
            fresh: Duration::from_secs(2),
            wanted: None,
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
        let sent = json_of(&frame);
        assert_eq!(sent["format"], "jpeg");
        assert_eq!(sent["frame_id"], "camera");
        assert_eq!(sent["data"], "/9gBAv/Z");
        assert!(sent["timestamp"]["sec"].as_u64().unwrap() > 0);
        assert!(newest(&camera, &mut last).is_none(), "the same frame once");
    }

    #[test]
    fn a_capture_stamp_no_clock_can_hold_falls_back_to_the_files_time() {
        let root = Root::new("stamp");
        let bus = root.bus();
        let frame = root.0.join("frame.jpg");
        fs::write(&frame, [0xff, 0xd8, 7, 0xff, 0xd9]).unwrap();
        let mut eyes = bus
            .publisher_declared(
                lamp_msgs::ImageRef::TOPIC,
                &lamp_msgs::ImageRef::declaration(),
                "eyes",
            )
            .unwrap();
        let camera = Camera {
            bus: bus.clone(),
            sight: root.0.join("sight.jpg"),
            every: Duration::from_millis(10),
            fresh: Duration::from_secs(2),
            wanted: None,
        };
        for (n, stamp) in [1e30, f64::MAX, 1e300].into_iter().enumerate() {
            eyes.publish_json(
                n as u64 + 1,
                &lamp_msgs::ImageRef {
                    path: frame.display().to_string(),
                    width: 1,
                    height: 1,
                    encoding: "jpeg".into(),
                    stamp,
                },
            )
            .unwrap();
            let mut last = None;
            let sent =
                json_of(&newest(&camera, &mut last).expect("the frame, with its file's time"));
            let sec = sent["timestamp"]["sec"].as_u64().unwrap();
            assert!(sec > 1_700_000_000 && sec < 4_000_000_000, "{stamp}: {sec}");
        }
    }

    #[test]
    fn the_wanted_file_is_written_only_when_named_and_only_while_subscribed() {
        assert_eq!(wanted_file(|_| None), None, "a lamp sets nothing");
        assert_eq!(wanted_file(|_| Some("relative".into())), None);
        let root = Root::new("wanted");
        let file = root.0.join("camera-wanted");
        assert_eq!(
            wanted_file(|name| (name == WANTED).then(|| file.clone().into_os_string())),
            Some(file.clone())
        );
        let camera = |wanted: Option<PathBuf>| Camera {
            bus: root.bus(),
            sight: root.0.join("sight.jpg"),
            every: Duration::from_millis(10),
            fresh: Duration::from_secs(2),
            wanted,
        };
        let names = || {
            let mut names: Vec<_> = fs::read_dir(&root.0)
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect();
            names.sort();
            names
        };
        let wait = |done: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !done() {
                assert!(Instant::now() < deadline, "it never happened");
                thread::sleep(Duration::from_millis(5));
            }
        };

        // A lamp's bridge (no file named): subscribed, and nothing is made.
        let feeds = Feeds::default();
        let before = {
            let _ = root.bus();
            names()
        };
        let feed = feeds.camera(camera(None)).unwrap();
        thread::sleep(Duration::from_millis(100));
        assert_eq!(names(), before);
        drop(feed);
        wait(&|| feeds.running() == 0);

        // Named: written while subscribed, and left alone afterwards.
        let feeds = Feeds::default();
        let feed = feeds.camera(camera(Some(file.clone()))).unwrap();
        wait(&|| file.exists());
        fs::remove_file(&file).unwrap();
        wait(&|| file.exists());
        drop(feed);
        wait(&|| feeds.running() == 0);
        fs::remove_file(&file).unwrap();
        thread::sleep(Duration::from_millis(100));
        assert!(!file.exists());
    }
}
