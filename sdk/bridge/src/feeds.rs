//! What feeds the subscriptions: one bus subscriber for each subscribed
//! topic, shared by every client that subscribes to it, and one reader of
//! the eyes' newest frame (`camera/image`'s, [`camera_topic`]). Each runs on a thread of its own while any
//! client holds it, and ends within its next wait once the last lets go.
//! And the channels the bridge's own code publishes on ([`Made`]), which
//! need no thread.
//!
//! The camera's reader looks only while the kit is on ([`KitGate`]) and the
//! lamp is not private ([`private`]), and sends a frame only while the ring
//! says it shows the camera's mark ([`Mark`]): the PM's conditions for
//! letting the bridge's unit see `camera/image`'s folder (c7719145864 on the
//! PR, ruling 2), as pai-control's camera stream holds to them.
//!
//! A feed keeps the newest kept (`latest`) value it has had, and a client
//! joins under the lock the feed tells under ([`Feed::join`]): the client
//! is given that value, then everything the feed has after it, so no value
//! falls between the two and none comes twice or out of order.
use crate::{camera_topic, channels};
use base64::Engine as _;
use pai_bus::{Bus, Header, Kind, Message, Now, Publisher, Subscriber};
use pai_msgs::{Claim, MarkKind, MicrophonePrivacy, Priority, RingMark, RingMarkDrawn};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fmt, fs, io,
    path::PathBuf,
    sync::{
        Arc, LazyLock, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering},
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

    /// The feed of the camera's newest frame, with the ring's mark asked on
    /// the bus while it runs ([`Mark`]): none if the mark can't be asked or
    /// the ring's word on it can't be read, so no frame is ever sent without.
    pub fn camera(&self, camera: Camera) -> io::Result<Arc<Feed>> {
        self.hold(Held::Camera, |_| {
            let mut mark = Mark::on(&camera.bus, camera.clock_id.clone())?;
            Ok(Box::new(move |told, stop| {
                watch(&camera, &mut mark, told, stop);
            }))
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
                        "pai-bridge: reading {} failed, trying again: {error}",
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
    /// The eyes' folder for `camera/image`'s file (`RUN/pai-eyes-image`,
    /// [`camera_topic::FOLDER`]): a message's frame is read only from its
    /// `camera.jpg`.
    pub folder: PathBuf,
    /// How often the frame is looked at: 200 ms, at most 5 frames a second.
    pub every: Duration,
    /// A frame captured longer ago than this when it is looked at is stale
    /// (1 s, [`camera_topic::FRESH`]).
    pub fresh: Duration,
    /// A file written at each look while a client is subscribed, so a
    /// virtual lamp opens its simulated camera for it ([`WANTED`]). None on a
    /// lamp: nothing is written.
    pub wanted: Option<PathBuf>,
    /// Whether the kit is on, asked first at each look: off, nothing is read,
    /// sent or asked of the ring.
    pub kit: KitGate,
    /// The boot's monotonic clock the ring's mark is asked on, and the ring's
    /// word that it drew it is heard on (`/proc/sys/kernel/random/boot_id`).
    pub clock_id: String,
    /// The frames' files opened so far by this camera's looks, as
    /// pai-control counts its own (`camera_topic::Topic::reads`).
    pub reads: Arc<AtomicU64>,
}

impl Camera {
    /// How many times a look opened a frame's file.
    #[cfg(test)]
    fn reads(&self) -> u64 {
        self.reads.load(Ordering::Relaxed)
    }
}

/// Whether the developer kit is on now: the app's Connect SDK switch, which
/// the organiser CLI writes too, validated as pai-control and pai-setup
/// validate it (`pai_msgs::kit`). Read at every look of the camera, so a
/// switch turned off stops `camera/jpeg` within a look, whatever the unit
/// does.
#[derive(Clone)]
pub struct KitGate(Arc<dyn Fn() -> bool + Send + Sync>);

impl KitGate {
    /// A gate that is `on` when it says so: for tests.
    pub fn new(on: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        Self(Arc::new(on))
    }

    /// The lamp's own switch, root's
    /// `/etc/systemd/system/pai-control.service.d/developer.conf`
    /// (`pai_msgs::kit::on`): what the product's unit reads.
    pub fn lamp() -> Self {
        Self::new(pai_msgs::kit::on)
    }

    /// The switch in the file `flag` (`--kit-flag`), validated as the lamp's
    /// is but owned by this process's user, as pai-control reads a
    /// simulator's (`pai_msgs::kit::read`).
    pub fn flag(flag: PathBuf) -> Self {
        Self::new(move || {
            pai_msgs::kit::read(&flag, rustix::process::geteuid().as_raw()).unwrap_or(false)
        })
    }

    /// Whether the kit is on now. On by default. Unreadable or untrusted settings close the gate.
    pub fn on(&self) -> bool {
        (self.0)()
    }
}

impl fmt::Debug for KitGate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("KitGate")
    }
}

/// A privacy lease said this long ago or more leaves the lamp private:
/// pai-control's `watch::PRIVACY_LAPSE_US`, a voice that stalls stops
/// renewing it.
pub const PRIVACY_LAPSE_US: u64 = 1_000_000;

/// Whether the lamp is private now, as pai-control's watch judges it
/// (`watch.rs`, `kept_of` and `lapse`), from `voice/privacy`'s kept lease:
/// private when it says capture is not permitted or the switch is closed,
/// or when it was said [`PRIVACY_LAPSE_US`] ago or more by its header's
/// time (this boot's monotonic clock). A lamp whose voice never said one,
/// with no privacy worker, is not private; a lease that can't be read is.
pub fn private(bus: &Bus) -> bool {
    let kept = match bus.latest(MicrophonePrivacy::TOPIC) {
        Ok(Some(kept)) => kept,
        Ok(None) => return false,
        Err(_) => return true,
    };
    if bus.now().monotonic_us.saturating_sub(kept.header.at_us) >= PRIVACY_LAPSE_US {
        return true;
    }
    kept.json().map_or(true, |payload| {
        payload["permitted"] == false || payload["physical_muted"] == true
    })
}

/// The camera's mark's asker, as its claim names it and the ring says it
/// drew it: `camera/jpeg`, the bridge's.
pub const MARK_SOURCE: &str = "bridge:camera";
/// The mark is asked again this often while the feed runs...
pub const MARK_EVERY: Duration = Duration::from_secs(1);
/// ...to hold this far ahead, so one lost renewal leaves no gap; and so the
/// mark lapses this long at most after the last client lets go
/// (pai-control's `camera::MARK_EVERY` and `MARK_HOLDS`).
pub const MARK_HOLDS: Duration = Duration::from_secs(2);
/// A frame goes only while the ring said it drew the mark this recently
/// (pai-control's `camera::MARK_SHOWN_WITHIN`).
pub const MARK_SHOWN_WITHIN: Duration = Duration::from_secs(1);
/// Words read from `light/mark_drawn` in one look at most.
const MOST_WORDS: usize = 64;

/// The ring's mark while `camera/jpeg` runs, on the bus, as pai-control asks
/// it for a computer's camera stream: `light/mark` (`pai_msgs::RingMark`,
/// kind camera, [`MARK_SOURCE`], priority skill) every [`MARK_EVERY`],
/// [`MARK_HOLDS`] ahead; and `light/mark_drawn`, the ring's word that it
/// drew it. It fails closed, as pai-control's does: no word from the ring
/// since the first ask and within [`MARK_SHOWN_WITHIN`], no frame, so the
/// first second is held back while the ring starts drawing, and a ring that
/// never draws it leaves the camera unread while the mark is still asked.
pub struct Mark {
    asks: Publisher,
    said: Subscriber,
    clock_id: String,
    /// The first ask, on this boot's monotonic clock: a word from before it
    /// is not this feed's.
    first_us: Option<u64>,
    asked_us: Option<u64>,
    /// The ring's newest word for this mark since the first ask.
    drawn_us: Option<u64>,
    failing: bool,
}

impl Mark {
    /// The mark on `bus`, on the boot's clock `clock_id`: its publisher
    /// declared as pai-control declares its own, and the ring's word heard.
    pub fn on(bus: &Bus, clock_id: String) -> io::Result<Self> {
        Ok(Self {
            asks: bus.publisher_declared(RingMark::TOPIC, &RingMark::declaration(), NAME)?,
            said: bus.subscribe_typed(RingMarkDrawn::TOPIC, NAME, RingMarkDrawn::TYPE)?,
            clock_id,
            first_us: None,
            asked_us: None,
            drawn_us: None,
            failing: false,
        })
    }

    /// Ask the ring for the mark at `now_us`, if [`MARK_EVERY`] has passed
    /// since the last ask.
    fn ask(&mut self, now_us: u64) {
        let every = MARK_EVERY.as_micros() as u64;
        if self
            .asked_us
            .is_some_and(|asked| now_us.saturating_sub(asked) < every)
        {
            return;
        }
        let mark = RingMark {
            claim: Claim {
                source: MARK_SOURCE.to_owned(),
                priority: Priority::Skill,
                clock_id: self.clock_id.clone(),
                until_us: now_us.saturating_add(MARK_HOLDS.as_micros() as u64),
            },
            kind: MarkKind::Camera,
            blink: false,
        };
        match self.asks.publish_json(now_us, &mark) {
            Ok(_) => {
                self.failing = false;
                self.first_us.get_or_insert(now_us);
                self.asked_us = Some(now_us);
            }
            Err(error) => {
                if !self.failing {
                    eprintln!("pai-bridge: the ring's camera mark was not asked: {error}");
                }
                self.failing = true;
            }
        }
    }

    /// Whether the ring said, at or after the first ask and within
    /// [`MARK_SHOWN_WITHIN`] of `now_us`, that it drew this mark: its own
    /// word only (`RingMarkDrawn::SOURCE`, as pai-control hears it), for
    /// [`MARK_SOURCE`], on this boot's clock.
    fn shown(&mut self, now_us: u64) -> bool {
        for _ in 0..MOST_WORDS {
            let Ok(Some(message)) = self.said.recv(Duration::ZERO) else {
                break;
            };
            if message.header.source == RingMarkDrawn::SOURCE
                && let Ok(drawn) = message.parse::<RingMarkDrawn>()
                && drawn.source == MARK_SOURCE
                && drawn.clock_id == self.clock_id
                && self.first_us.is_some_and(|first| drawn.at_us >= first)
            {
                self.drawn_us = Some(self.drawn_us.map_or(drawn.at_us, |at| at.max(drawn.at_us)));
            }
        }
        let _ = self.said.notices();
        let within = MARK_SHOWN_WITHIN.as_micros() as u64;
        self.drawn_us
            .is_some_and(|drawn| now_us.saturating_sub(drawn) <= within)
    }
}

/// The virtual lamp's container alone sets this (its entrypoint), to a file
/// in its own run folder.
pub const WANTED: &str = "PAI_BRIDGE_CAMERA_WANTED";

/// [`Camera::wanted`] from the environment: an absolute path, or none.
pub fn wanted_file(environment: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    environment(WANTED)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// The newest frame, each new one once, while the kit is on, the lamp is not
/// private and the ring shows the camera's mark ([`look`]). Once the last
/// client lets go the mark is asked no more, and lapses within
/// [`MARK_HOLDS`].
fn watch(camera: &Camera, mark: &mut Mark, told: &Told, stop: &Stop) {
    let mut last = None;
    while !stop.now() {
        if let Some(frame) = look(camera, mark, &mut last) {
            let _ = told.sender.send(Arc::new(frame));
        }
        thread::sleep(camera.every);
    }
}

/// One look: the kit first, off and nothing is read, sent or asked of the
/// ring; then privacy, private and nothing is read or sent and the mark is
/// not renewed; then the mark asked, and the frame read and sent only
/// within [`MARK_SHOWN_WITHIN`] of the ring's word that it drew it. The kit
/// and privacy are asked again once the frame is read, as pai-control asks
/// before a frame leaves.
fn look(camera: &Camera, mark: &mut Mark, last: &mut Option<u64>) -> Option<Frame> {
    if !camera.kit.on() || private(&camera.bus) {
        return None;
    }
    if let Some(wanted) = &camera.wanted {
        let _ = fs::write(wanted, b"");
    }
    let now_us = pai_bus::monotonic_us();
    mark.ask(now_us);
    if !mark.shown(now_us) {
        return None;
    }
    let frame = newest(camera, last).ok()?;
    (camera.kit.on() && !private(&camera.bus)).then_some(frame)
}

/// The frame `camera/image`'s kept message names, as a
/// `foxglove.CompressedImage` of the file's own bytes, as the camera made it
/// (nothing decoded or encoded again: [`camera_topic`] says why), if the
/// message and its file pass every check ([`camera_topic::read`]) and its
/// capture stamp is not the one sent last (`last`); else why not. A frame
/// refused is tried again at the next look: one caught replaced comes with
/// its own message.
fn newest(camera: &Camera, last: &mut Option<u64>) -> Result<Frame, String> {
    let kept = camera
        .bus
        .latest(pai_msgs::ImageRef::TOPIC)
        .map_err(|error| error.to_string())?
        .ok_or("no message")?;
    if kept.expired {
        return Err("expired".into());
    }
    let said = camera_topic::Said::of(&kept).ok_or("not an ImageRef")?;
    let stamp = said.image.stamp.to_bits();
    if *last == Some(stamp) {
        return Err("sent already".into());
    }
    let now_us = camera.bus.now().monotonic_us;
    camera.reads.fetch_add(1, Ordering::Relaxed);
    let jpeg = camera_topic::read(&camera.folder, &said, now_us, camera.fresh)?;
    *last = Some(stamp);
    Ok(compressed_image(said.captured_unix_us(), &jpeg))
}

/// `foxglove.CompressedImage` in JSON, taken `at_unix_us` (microseconds
/// since 1970): the JPEG in base64, which a browser shows as
/// `data:image/jpeg;base64,…`.
fn compressed_image(at_unix_us: u64, jpeg: &[u8]) -> Frame {
    let since = Duration::from_micros(at_unix_us);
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
    use pai_bus::Declaration;
    use std::{path::Path, time::Instant};

    /// The boot's clock id the tests' marks and the ring's words are on.
    const CLOCK: &str = "lbr-test-boot";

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

    /// The eyes' folder for `camera/image`'s file under `root`, made, and a
    /// camera that reads it on `bus`.
    fn camera_of(root: &Root, bus: &Bus) -> Camera {
        let folder = root.0.join(camera_topic::FOLDER);
        fs::create_dir_all(&folder).unwrap();
        Camera {
            bus: bus.clone(),
            folder,
            every: Duration::from_millis(10),
            fresh: camera_topic::FRESH,
            wanted: None,
            kit: KitGate::new(|| true),
            clock_id: CLOCK.to_owned(),
            reads: Arc::default(),
        }
    }

    fn eyes(bus: &Bus, source: &str) -> pai_bus::Publisher {
        bus.publisher_declared(
            pai_msgs::ImageRef::TOPIC,
            &pai_msgs::ImageRef::declaration(),
            source,
        )
        .unwrap()
    }

    /// `camera/image` said now for `path`, captured 5 ms before: its stamp.
    fn say(publisher: &mut pai_bus::Publisher, path: &Path, size: (u32, u32)) -> f64 {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs_f64()
            - 0.005;
        publisher
            .publish_json(
                pai_bus::monotonic_us(),
                &pai_msgs::ImageRef {
                    path: path.display().to_string(),
                    width: size.0,
                    height: size.1,
                    encoding: "jpeg".into(),
                    stamp,
                },
            )
            .unwrap();
        stamp
    }

    fn sent_jpeg(frame: &Frame) -> Vec<u8> {
        base64::engine::general_purpose::STANDARD
            .decode(json_of(frame)["data"].as_str().unwrap())
            .unwrap()
    }

    #[test]
    fn a_camera_frame_is_sent_once_as_the_camera_made_it_with_its_capture_time() {
        let root = Root::new("camera");
        let bus = root.bus();
        let camera = camera_of(&root, &bus);
        let file = camera.folder.join(camera_topic::FILE);
        let mut last = None;
        assert_eq!(
            newest(&camera, &mut last).err().as_deref(),
            Some("no message"),
            "no frame without a message"
        );
        let full = camera_topic::test_frame(1_280, 960);
        fs::write(&file, &full).unwrap();
        let mut publisher = eyes(&bus, camera_topic::EYES_SOURCE);
        let stamp = say(&mut publisher, &file, (1_280, 960));
        let frame = newest(&camera, &mut last).expect("the eyes' frame");
        let sent = json_of(&frame);
        assert_eq!(sent["format"], "jpeg");
        assert_eq!(sent["frame_id"], "camera");
        // The camera's own bytes, at its own 1280 by 960.
        let jpeg = sent_jpeg(&frame);
        assert_eq!(jpeg, full);
        assert_eq!(camera_topic::jpeg_size(&jpeg), Some((1_280, 960)));
        // The capture's time, to the microsecond.
        let at = sent["timestamp"]["sec"].as_f64().unwrap()
            + sent["timestamp"]["nsec"].as_f64().unwrap() / 1e9;
        assert!((at - stamp).abs() < 2e-6, "{at} {stamp}");
        // The bus's JSON reads a float to within a unit of its last place.
        let at_us = frame.at_ns / 1_000;
        assert!(at_us.abs_diff((stamp * 1e6) as u64) <= 1, "{at_us} {stamp}");
        assert_eq!(
            newest(&camera, &mut last).err().as_deref(),
            Some("sent already"),
            "the same frame once"
        );
        // The next frame, at another size the camera runs at: as it is too.
        let small = camera_topic::test_frame(320, 240);
        fs::write(&file, &small).unwrap();
        say(&mut publisher, &file, (320, 240));
        assert_eq!(sent_jpeg(&newest(&camera, &mut last).unwrap()), small);
    }

    #[test]
    fn a_frame_of_another_publisher_or_named_elsewhere_is_never_sent() {
        let root = Root::new("others");
        let bus = root.bus();
        let camera = camera_of(&root, &bus);
        let file = camera.folder.join(camera_topic::FILE);
        let frame = camera_topic::test_frame(640, 480);
        fs::write(&file, &frame).unwrap();
        let mut last = None;
        // Not the eyes': refused, though its file is the eyes' own.
        let mut fixture = eyes(&bus, "fixture");
        say(&mut fixture, &file, (640, 480));
        assert_eq!(
            newest(&camera, &mut last).err().as_deref(),
            Some("not the eyes' frame")
        );
        // The eyes', naming a file outside their folder.
        let outside = root.0.join(camera_topic::FILE);
        fs::write(&outside, &frame).unwrap();
        let mut publisher = eyes(&bus, camera_topic::EYES_SOURCE);
        say(&mut publisher, &outside, (640, 480));
        assert_eq!(
            newest(&camera, &mut last).err().as_deref(),
            Some("not the eyes' file")
        );
        // The eyes' folder hidden (`InaccessiblePaths=`): nothing.
        say(&mut publisher, &file, (640, 480));
        let hidden = Camera {
            folder: root.0.join("hidden"),
            ..camera.clone()
        };
        assert_eq!(
            newest(&hidden, &mut last).err().as_deref(),
            Some("no folder")
        );
        assert!(newest(&camera, &mut last).is_ok());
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
            folder: root.0.join(camera_topic::FOLDER),
            every: Duration::from_millis(10),
            fresh: camera_topic::FRESH,
            wanted,
            kit: KitGate::new(|| true),
            clock_id: CLOCK.to_owned(),
            reads: Arc::default(),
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

    /// The ring's stand-in: hears `light/mark` and, while it draws
    /// (`draws`), says on `light/mark_drawn` every 100 ms, as the ring's own
    /// source, that it drew each mark still held, as the voice's ring worker
    /// says it every 250 ms at most. Every mark it hears is kept, with when.
    struct Ring {
        draws: Arc<AtomicBool>,
        marks: Arc<Mutex<Vec<(Instant, Header, RingMark)>>>,
        /// When it first said it drew a mark.
        first_said: Arc<Mutex<Option<Instant>>>,
        stop: Arc<AtomicBool>,
        thread: Option<thread::JoinHandle<()>>,
    }

    impl Ring {
        fn start(bus: &Bus, draws: bool) -> Self {
            let mut asked = bus
                .subscribe_typed(RingMark::TOPIC, "ring", RingMark::TYPE)
                .unwrap();
            let mut said = bus
                .publisher_declared(
                    RingMarkDrawn::TOPIC,
                    &RingMarkDrawn::declaration(),
                    RingMarkDrawn::SOURCE,
                )
                .unwrap();
            let draws = Arc::new(AtomicBool::new(draws));
            let marks: Arc<Mutex<Vec<(Instant, Header, RingMark)>>> = Arc::default();
            let first_said: Arc<Mutex<Option<Instant>>> = Arc::default();
            let stop = Arc::new(AtomicBool::new(false));
            let thread = thread::spawn({
                let (draws, marks, first_said, stop) = (
                    draws.clone(),
                    marks.clone(),
                    first_said.clone(),
                    stop.clone(),
                );
                move || {
                    let mut held: HashMap<String, u64> = HashMap::new();
                    let mut said_us = 0u64;
                    while !stop.load(Ordering::Acquire) {
                        while let Ok(Some(message)) = asked.recv(Duration::from_millis(10)) {
                            if let Ok(mark) = message.parse::<RingMark>() {
                                held.insert(mark.claim.source.clone(), mark.claim.until_us);
                                marks.lock().unwrap().push((
                                    Instant::now(),
                                    message.header.clone(),
                                    mark,
                                ));
                            }
                        }
                        let now_us = pai_bus::monotonic_us();
                        held.retain(|_, until| *until > now_us);
                        if draws.load(Ordering::Acquire) && now_us - said_us >= 100_000 {
                            said_us = now_us;
                            for source in held.keys() {
                                let word = RingMarkDrawn {
                                    source: source.clone(),
                                    clock_id: CLOCK.to_owned(),
                                    at_us: now_us,
                                };
                                said.publish_json(now_us, &word).unwrap();
                                first_said.lock().unwrap().get_or_insert_with(Instant::now);
                            }
                        }
                    }
                }
            });
            Self {
                draws,
                marks,
                first_said,
                stop,
                thread: Some(thread),
            }
        }

        fn marks(&self) -> Vec<(Instant, Header, RingMark)> {
            self.marks.lock().unwrap().clone()
        }

        fn first_said(&self) -> Option<Instant> {
            *self.first_said.lock().unwrap()
        }
    }

    impl Drop for Ring {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    /// A thread of its own saying a `camera/image` frame every 40 ms, its
    /// file written in `folder` first, as the eyes do, until it is dropped.
    struct Eyes {
        stop: Arc<AtomicBool>,
        thread: Option<thread::JoinHandle<()>>,
    }

    impl Eyes {
        fn start(bus: &Bus, folder: &Path) -> Self {
            let mut publisher = eyes(bus, camera_topic::EYES_SOURCE);
            let file = folder.join(camera_topic::FILE);
            let frame = camera_topic::test_frame(64, 48);
            let stop = Arc::new(AtomicBool::new(false));
            let thread = thread::spawn({
                let stop = stop.clone();
                move || {
                    while !stop.load(Ordering::Acquire) {
                        let new = file.with_extension("jpg.new");
                        fs::write(&new, &frame).unwrap();
                        fs::rename(&new, &file).unwrap();
                        say(&mut publisher, &file, (64, 48));
                        thread::sleep(Duration::from_millis(40));
                    }
                }
            });
            Self {
                stop,
                thread: Some(thread),
            }
        }
    }

    impl Drop for Eyes {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    /// The voice's privacy lease, said every 10 ms as `permitted` (and the
    /// switch open, or closed when not), until it is dropped.
    struct Lease {
        stop: Arc<AtomicBool>,
        thread: Option<thread::JoinHandle<()>>,
    }

    impl Lease {
        fn start(bus: &Bus, permitted: bool) -> Self {
            let mut publisher = lease_publisher(bus);
            let stop = Arc::new(AtomicBool::new(false));
            let thread = thread::spawn({
                let stop = stop.clone();
                move || {
                    while !stop.load(Ordering::Acquire) {
                        say_lease(&mut publisher, pai_bus::monotonic_us(), permitted);
                        thread::sleep(Duration::from_millis(10));
                    }
                }
            });
            Self {
                stop,
                thread: Some(thread),
            }
        }
    }

    impl Drop for Lease {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    fn lease_publisher(bus: &Bus) -> pai_bus::Publisher {
        bus.publisher_declared(
            MicrophonePrivacy::TOPIC,
            &MicrophonePrivacy::declaration(),
            "voice",
        )
        .unwrap()
    }

    /// One lease said at `at_us`, shaped as `MicrophonePrivacy` is where the
    /// gate reads it.
    fn say_lease(publisher: &mut pai_bus::Publisher, at_us: u64, permitted: bool) {
        publisher
            .publish_json(
                at_us,
                &json!({"permitted": permitted, "physical_muted": !permitted, "no_slide": false}),
            )
            .unwrap();
    }

    /// The first frame given within `within`, if any.
    fn frame_within(
        receiver: &mut broadcast::Receiver<Arc<Frame>>,
        within: Duration,
    ) -> Option<Arc<Frame>> {
        let deadline = Instant::now() + within;
        while Instant::now() < deadline {
            match receiver.try_recv() {
                Ok(frame) => return Some(frame),
                Err(broadcast::error::TryRecvError::Lagged(_)) => {}
                Err(_) => thread::sleep(Duration::from_millis(5)),
            }
        }
        None
    }

    /// A camera feed on `camera` held, and a client of it.
    fn subscribed(feeds: &Feeds, camera: &Camera) -> (Arc<Feed>, broadcast::Receiver<Arc<Frame>>) {
        let feed = feeds.camera(camera.clone()).unwrap();
        let (receiver, _) = feed.join(&camera.bus.now());
        (feed, receiver)
    }

    /// Condition (a) of the PM's ruling (c7719145864, ruling 2): with the kit
    /// off and the eyes saying frames, no frame's file is opened, no frame
    /// goes and no mark is asked; turned on, frames flow.
    #[test]
    fn with_the_kit_off_no_frame_is_opened_or_sent_and_no_mark_asked_until_it_is_on() {
        let root = Root::new("kit");
        let bus = root.bus();
        let on = Arc::new(AtomicBool::new(false));
        let camera = Camera {
            kit: KitGate::new({
                let on = on.clone();
                move || on.load(Ordering::Acquire)
            }),
            ..camera_of(&root, &bus)
        };
        let ring = Ring::start(&bus, true);
        let _eyes = Eyes::start(&bus, &camera.folder);
        let feeds = Feeds::default();
        let (_feed, mut frames) = subscribed(&feeds, &camera);
        assert!(frame_within(&mut frames, Duration::from_millis(600)).is_none());
        assert_eq!(camera.reads(), 0, "a frame's file was opened");
        assert!(ring.marks().is_empty(), "the mark was asked");
        on.store(true, Ordering::Release);
        assert!(frame_within(&mut frames, Duration::from_secs(5)).is_some());
        assert!(camera.reads() > 0);
        assert!(!ring.marks().is_empty());
        // Off again: nothing more is opened.
        on.store(false, Ordering::Release);
        thread::sleep(Duration::from_millis(50));
        let reads = camera.reads();
        while frames.try_recv().is_ok() {}
        assert!(frame_within(&mut frames, Duration::from_millis(300)).is_none());
        assert_eq!(camera.reads(), reads);
    }

    /// A kit flag as the app writes it, owned by this user and in folders
    /// as the lamp's are, reads on; anything else off.
    #[test]
    fn kit_defaults_on_and_rechecks_off_and_invalid_settings() {
        use std::os::unix::fs::PermissionsExt as _;
        let root = Root::new("flag");
        let parent = root.0.join("kit-switch");
        let folder = parent.join("on");
        fs::create_dir_all(&folder).unwrap();
        for path in [&parent, &folder] {
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let flag = folder.join("developer.conf");
        let gate = KitGate::flag(flag.clone());
        assert!(gate.on(), "default after setup");
        fs::write(&flag, pai_msgs::kit::ON).unwrap();
        fs::set_permissions(&flag, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(gate.on());
        fs::write(&flag, "[Service]\nEnvironment=PAI_CONTROL=off\n").unwrap();
        assert!(!gate.on(), "explicit off");
        fs::write(&flag, "invalid").unwrap();
        assert!(!gate.on(), "unknown content");
    }

    /// Condition (b): the not-private check, as pai-control's watch makes
    /// it. A lease that says private, or one said more than a second ago,
    /// opens nothing and sends nothing; no lease ever (no privacy worker)
    /// is not private.
    #[test]
    fn a_private_or_stale_lease_opens_and_sends_nothing_and_no_lease_is_not_private() {
        // No lease ever: frames flow.
        let root = Root::new("never");
        let bus = root.bus();
        let camera = camera_of(&root, &bus);
        let _ring = Ring::start(&bus, true);
        let _eyes = Eyes::start(&bus, &camera.folder);
        assert!(!private(&bus));
        let feeds = Feeds::default();
        let (_feed, mut frames) = subscribed(&feeds, &camera);
        assert!(frame_within(&mut frames, Duration::from_secs(5)).is_some());

        let root = Root::new("private");
        let bus = root.bus();
        let camera = camera_of(&root, &bus);
        let ring = Ring::start(&bus, true);
        let _eyes = Eyes::start(&bus, &camera.folder);
        // Private, the lease renewed.
        let lease = Lease::start(&bus, false);
        thread::sleep(Duration::from_millis(50));
        assert!(private(&bus));
        let feeds = Feeds::default();
        let (_feed, mut frames) = subscribed(&feeds, &camera);
        assert!(frame_within(&mut frames, Duration::from_millis(500)).is_none());
        assert_eq!(camera.reads(), 0, "opened while private");
        assert!(ring.marks().is_empty(), "the mark asked while private");
        // A lease that says not private, but was said 2 s ago: the voice
        // stalled.
        drop(lease);
        say_lease(
            &mut lease_publisher(&bus),
            pai_bus::monotonic_us() - 2_000_000,
            true,
        );
        assert!(private(&bus));
        assert!(frame_within(&mut frames, Duration::from_millis(500)).is_none());
        assert_eq!(camera.reads(), 0, "opened under a stale lease");
        // Renewed and not private: frames flow.
        let _lease = Lease::start(&bus, true);
        assert!(frame_within(&mut frames, Duration::from_secs(5)).is_some());
        assert!(camera.reads() > 0);
    }

    /// Condition (c): the ring shows the camera's mark while a client reads.
    /// The mark is asked each second while the feed is held, as pai-control
    /// asks it, and no more once the last client lets go.
    #[test]
    fn the_camera_mark_is_asked_each_second_while_subscribed_and_stops_after() {
        let root = Root::new("mark");
        let bus = root.bus();
        let camera = camera_of(&root, &bus);
        let ring = Ring::start(&bus, true);
        let _eyes = Eyes::start(&bus, &camera.folder);
        let feeds = Feeds::default();
        let (feed, mut frames) = subscribed(&feeds, &camera);
        assert!(frame_within(&mut frames, Duration::from_secs(5)).is_some());
        thread::sleep(Duration::from_millis(2_300));
        let marks = ring.marks();
        assert!(marks.len() >= 3, "{} marks", marks.len());
        for (_, header, mark) in &marks {
            assert_eq!(header.source, NAME);
            assert_eq!(header.type_name.as_deref(), Some(RingMark::TYPE));
            assert_eq!(mark.kind, MarkKind::Camera);
            assert!(!mark.blink);
            assert_eq!(mark.claim.source, MARK_SOURCE);
            assert_eq!(mark.claim.priority, Priority::Skill);
            assert_eq!(mark.claim.clock_id, CLOCK);
            assert_eq!(
                mark.claim.until_us - header.at_us,
                MARK_HOLDS.as_micros() as u64
            );
        }
        // About a second apart.
        for pair in marks.windows(2) {
            let gap = pair[1].0 - pair[0].0;
            assert!(gap >= Duration::from_millis(900), "{gap:?}");
        }
        // Declared as pai-control declares it.
        assert_eq!(
            bus.declaration(RingMark::TOPIC).unwrap(),
            Some(RingMark::declaration())
        );
        drop(feed);
        let deadline = Instant::now() + Duration::from_secs(2);
        while feeds.running() > 0 {
            assert!(Instant::now() < deadline, "the feed never ended");
            thread::sleep(Duration::from_millis(5));
        }
        let asked = ring.marks().len();
        thread::sleep(Duration::from_millis(1_500));
        assert_eq!(ring.marks().len(), asked, "asked after the last let go");
    }

    /// Condition (c), failing closed: a ring that never says it drew the
    /// mark leaves the camera unopened and nothing sent while the mark is
    /// still asked; once it says so, frames flow, none before its word.
    #[test]
    fn without_the_ring_s_word_nothing_is_opened_or_sent_and_with_it_frames_flow() {
        let root = Root::new("drawn");
        let bus = root.bus();
        let camera = camera_of(&root, &bus);
        let ring = Ring::start(&bus, false);
        let _eyes = Eyes::start(&bus, &camera.folder);
        let feeds = Feeds::default();
        let (_feed, mut frames) = subscribed(&feeds, &camera);
        assert!(frame_within(&mut frames, Duration::from_millis(1_600)).is_none());
        assert_eq!(camera.reads(), 0, "opened with no word from the ring");
        assert!(ring.marks().len() >= 2, "it stopped asking");
        ring.draws.store(true, Ordering::Release);
        assert!(frame_within(&mut frames, Duration::from_secs(5)).is_some());
        let received = Instant::now();
        assert!(ring.first_said().is_some_and(|said| said <= received));
        assert!(camera.reads() > 0);
    }

    /// Only the ring's own word counts: one said by another publisher, for
    /// another asker or on another boot's clock is none.
    #[test]
    fn a_word_not_the_ring_s_or_not_this_mark_s_is_no_word() {
        let root = Root::new("words");
        let bus = root.bus();
        let mut mark = Mark::on(&bus, CLOCK.to_owned()).unwrap();
        let now_us = pai_bus::monotonic_us();
        mark.ask(now_us);
        let word = |source: &str, clock_id: &str| RingMarkDrawn {
            source: source.to_owned(),
            clock_id: clock_id.to_owned(),
            at_us: now_us,
        };
        let mut stray = bus
            .publisher_declared(RingMarkDrawn::TOPIC, &RingMarkDrawn::declaration(), "stray")
            .unwrap();
        let mut ring = bus
            .publisher_declared(
                RingMarkDrawn::TOPIC,
                &RingMarkDrawn::declaration(),
                RingMarkDrawn::SOURCE,
            )
            .unwrap();
        stray
            .publish_json(now_us, &word(MARK_SOURCE, CLOCK))
            .unwrap();
        ring.publish_json(now_us, &word("control:c_1", CLOCK))
            .unwrap();
        ring.publish_json(now_us, &word(MARK_SOURCE, "another-boot"))
            .unwrap();
        thread::sleep(Duration::from_millis(50));
        assert!(!mark.shown(now_us));
        ring.publish_json(now_us, &word(MARK_SOURCE, CLOCK))
            .unwrap();
        thread::sleep(Duration::from_millis(50));
        assert!(mark.shown(now_us));
        // Said over a second ago: the ring is not drawing it now.
        assert!(!mark.shown(now_us + MARK_SHOWN_WITHIN.as_micros() as u64 + 1));
    }
}
