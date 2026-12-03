//! What feeds the ROS-style door's subscriptions (adapted from the kit's
//! `bridge/src/feeds.rs`, the bus topics' half): one bus subscriber for each
//! subscribed topic, shared by every client that subscribes to it, on a
//! thread of its own while any client holds it, ending within its next wait
//! once the last lets go.
//!
//! Frame-free: a feed hands out [`Update`]s (the bus message, shared), and
//! the channel code turns one into the topic's JSON and its frame.
//!
//! What the kit's feeds do not have, from the allow-list ([`TopicRule`]):
//!
//! * **`max_hz`**: a topic's updates go out at most that often. A `latest`
//!   topic's newest value waits for its turn and goes, never lost; an
//!   `event` past the rate is dropped and counted ([`Feed::dropped`]).
//! * **`repeat_s`**: a kept state the kit's programs poll for is repeated
//!   every that many seconds while no new value comes (the lamp's sensors
//!   speak by edge; the layer makes the kit's topic from them).
//! * **The sensor cut-off**: a topic with `sensor = true` is unlisted, not
//!   subscribable, and silent (nothing delivered, its kept value forgotten)
//!   while the lamp is private ([`Private`]).
//! * **Caps**: [`MOST_PER_TOPIC`] clients of one topic (the bus holds 64
//!   subscribers a topic) and [`MOST_PER_PAIRING`] subscriptions of one
//!   pairing.
//!
//! A feed keeps the newest kept (`latest`) value it has had, and a client
//! joins under the lock the feed tells under: the client is given that value
//! first, then everything the feed has after it, so no value falls between
//! the two and none comes twice or out of order.
use lamp_bus::{Bus, Header, Kind, Message, Now, Subscriber};
use std::{
    collections::HashMap,
    fmt, io,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::broadcast;

/// The ROS layer's name as a bus subscriber.
pub const NAME: &str = "ros";
/// How long a feed's thread waits for a message before it looks whether it
/// is still wanted: the longest a let-go topic keeps its socket.
const WAIT: Duration = Duration::from_millis(200);
/// Updates held for a client that reads slowly: one that falls further
/// behind loses the oldest.
const QUEUED: usize = 256;
/// The most feeds at once, each a thread and a socket.
pub const MOST_FEEDS: usize = 256;
/// Clients of one topic at once: the bus holds 64 subscribers a topic, and
/// the clients of a feed share its one, so this is the door's own bound.
pub const MOST_PER_TOPIC: usize = 64;
/// Subscriptions one pairing may hold at once (docs/ros-door.md, Limits).
pub const MOST_PER_PAIRING: usize = 64;
/// A feed's thread's stack: it reads into the heap.
const FEED_STACK: usize = 256 * 1024;

/// Whether the lamp is private now (the door's watch: `Watch::private`,
/// as `speaker::gates` reads it). Taken as private when it cannot be told.
pub type Private = Arc<dyn Fn() -> bool + Send + Sync>;

/// A message's publisher, its instance and its count.
pub type Key = (String, String, u64);

/// What a topic's `kind` says in the allow-list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKind {
    /// A value that replaces the one before: kept, given first to a client
    /// that joins.
    Latest,
    /// Something that happened: nothing is kept.
    Event,
}

/// One topic of the allow-list, as the loader reads it from
/// `ros-allow.toml` (h3's `allow.rs`).
#[derive(Clone, Debug, PartialEq)]
pub struct TopicRule {
    pub name: String,
    /// The bus's type name (`lamp_msgs/RoomPresence`).
    pub type_: String,
    pub kind: RuleKind,
    /// The door grant the topic needs besides `bus`; empty is free.
    pub grant: String,
    /// At most this many updates a second to a client; 0 or less is no cap.
    pub max_hz: f64,
    /// A sensor: unlisted and silent while the lamp is private.
    pub sensor: bool,
    /// Repeat the kept value this many seconds apart while none new comes.
    pub repeat_s: Option<u32>,
}

/// The allow-list as the feeds need it. The loader implements it.
pub trait Rules: Send + Sync {
    /// The rule of `name`, if it is on the list.
    fn topic(&self, name: &str) -> Option<TopicRule>;
    /// The topics a pairing with `grants` may use (the free ones, and those
    /// whose grant it holds).
    fn listed(&self, grants: &[String]) -> Vec<TopicRule>;
}

/// Why a subscription was refused.
#[derive(Debug)]
pub enum Refused {
    /// Not on the allow-list (or unlisted for now: a sensor while private).
    Unlisted,
    /// On the list, behind a grant the pairing does not hold.
    NoGrant(String),
    /// This pairing holds [`MOST_PER_PAIRING`] subscriptions already.
    PairingFull,
    /// [`MOST_PER_TOPIC`] clients hold this topic already.
    TopicFull,
    /// [`MOST_FEEDS`] topics are subscribed already.
    Busy,
    /// The bus would not take the subscriber.
    Bus(io::Error),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unlisted => write!(f, "no such topic"),
            Self::NoGrant(grant) => write!(f, "this pairing lacks the `{grant}` grant"),
            Self::PairingFull => write!(f, "{MOST_PER_PAIRING} subscriptions at once, the most"),
            Self::TopicFull => write!(
                f,
                "{MOST_PER_TOPIC} clients of this topic at once, the most"
            ),
            Self::Busy => write!(
                f,
                "{MOST_FEEDS} topics are subscribed already, the most at once"
            ),
            Self::Bus(error) => write!(f, "the bus: {error}"),
        }
    }
}

/// One update for every client of a feed: the bus message, not yet in any
/// frame.
#[derive(Debug)]
pub struct Update {
    /// When it was sent, in nanoseconds since 1970: the frame's time.
    pub at_ns: u64,
    pub message: Arc<Message>,
    /// Its publisher, instance and count; none for a repeat of a kept value.
    pub key: Option<Key>,
    /// The kept value said again ([`TopicRule::repeat_s`]).
    pub repeat: bool,
}

impl Update {
    fn of(message: Arc<Message>) -> Self {
        Self {
            at_ns: ns_of_ms(message.header.at_unix_ms),
            key: Some(key_of(&message.header)),
            message,
            repeat: false,
        }
    }

    fn repeated(message: Arc<Message>) -> Self {
        Self {
            at_ns: now_ns(),
            key: None,
            message,
            repeat: true,
        }
    }

    /// Whether this update comes after `kept` a client was given: anything
    /// of the same publisher instance at or below its count is that value, or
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

fn key_of(header: &Header) -> Key {
    (header.source.clone(), header.boot.clone(), header.seq)
}

/// The newest kept value a feed has had, with its header, to judge whether
/// it has expired when a client joins or it is repeated.
struct Kept {
    update: Arc<Update>,
    header: Header,
}

/// What a feed's thread and its holders share.
struct Told {
    sender: broadcast::Sender<Arc<Update>>,
    /// Changed, and joined, under this lock alone.
    kept: Mutex<Option<Kept>>,
    /// Updates dropped for a client past the topic's rate.
    dropped: AtomicU64,
    /// Clients of the topic now.
    clients: AtomicUsize,
}

impl Told {
    fn kept(&self) -> MutexGuard<'_, Option<Kept>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A bus message to every client, and, of kind `latest`, the value a
    /// client that joins later is given first.
    fn tell(&self, message: &Arc<Message>) {
        let update = Arc::new(Update::of(message.clone()));
        let mut kept = self.kept();
        if message.header.kind == Kind::Latest {
            *kept = Some(Kept {
                update: update.clone(),
                header: message.header.clone(),
            });
        }
        // Nobody listening between two subscriptions is not a fault.
        let _ = self.sender.send(update);
    }

    /// A `latest` value kept for whoever joins, its telling waiting for the
    /// topic's rate.
    fn keep(&self, message: &Arc<Message>) {
        if message.header.kind == Kind::Latest {
            *self.kept() = Some(Kept {
                update: Arc::new(Update::of(message.clone())),
                header: message.header.clone(),
            });
        }
    }

    /// The kept value again to every client, kept as it is.
    fn repeat(&self, now: &Now<'_>) {
        let kept = self.kept();
        if let Some(kept) = kept.as_ref()
            && !kept.header.expired_by(now)
        {
            let _ = self
                .sender
                .send(Arc::new(Update::repeated(kept.update.message.clone())));
        }
    }

    /// What a private lamp forgets: nothing kept of a sensor.
    fn forget(&self) {
        *self.kept() = None;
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
    fn join(&self, now: &Now<'_>) -> (broadcast::Receiver<Arc<Update>>, Option<Arc<Update>>) {
        let kept = self.told.kept();
        let receiver = self.told.sender.subscribe();
        let value = kept
            .as_ref()
            .filter(|kept| !kept.header.expired_by(now))
            .map(|kept| kept.update.clone());
        (receiver, value)
    }

    /// Updates dropped so far for a client past the topic's rate.
    pub fn dropped(&self) -> u64 {
        self.told.dropped.load(Ordering::Relaxed)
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
/// the layer stops. The end is decided here alone, by one exchange, so a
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

/// A feed as the layer keeps it: its holders' handle, and what lets it be
/// taken back while its thread still runs.
struct Entry {
    feed: Weak<Feed>,
    told: Arc<Told>,
    life: Arc<AtomicU8>,
}

/// One pairing's subscriptions now, a place let go when dropped.
struct Seat {
    pairings: Arc<Mutex<HashMap<String, usize>>>,
    pairing: String,
}

impl Drop for Seat {
    fn drop(&mut self) {
        let mut held = self.pairings.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = held.get_mut(&self.pairing) {
            *count -= 1;
            if *count == 0 {
                held.remove(&self.pairing);
            }
        }
    }
}

/// One client's place on a topic, let go when dropped.
struct Place(Arc<Told>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.clients.fetch_sub(1, Ordering::AcqRel);
    }
}

/// One client's subscription to a topic: the kept value first, then every
/// update after it.
pub struct Subscription {
    rule: TopicRule,
    receiver: broadcast::Receiver<Arc<Update>>,
    kept: Option<Arc<Update>>,
    kept_key: Option<Key>,
    // Dropped in this order: the feed last, so its thread can end.
    _place: Place,
    _seat: Seat,
    _feed: Arc<Feed>,
}

impl Subscription {
    pub fn rule(&self) -> &TopicRule {
        &self.rule
    }

    /// The kept value, once, before anything else: none for an `event`
    /// topic, an expired value, or a sensor while the lamp is private.
    pub fn first(&mut self) -> Option<Arc<Update>> {
        self.kept.take()
    }

    /// The next update, if one is waiting: none the client was given as the
    /// kept value or before it.
    pub fn try_next(&mut self) -> Option<Arc<Update>> {
        loop {
            match self.receiver.try_recv() {
                Ok(update) if update.is_after(self.kept_key.as_ref()) => return Some(update),
                Ok(_) | Err(broadcast::error::TryRecvError::Lagged(_)) => {}
                Err(_) => return None,
            }
        }
    }

    /// The next update, waited for; none once the feed has ended.
    pub async fn next(&mut self) -> Option<Arc<Update>> {
        loop {
            match self.receiver.recv().await {
                Ok(update) if update.is_after(self.kept_key.as_ref()) => return Some(update),
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }
}

pub struct Feeds {
    rules: Arc<dyn Rules>,
    private: Private,
    held: Mutex<HashMap<String, Entry>>,
    pairings: Arc<Mutex<HashMap<String, usize>>>,
    /// Feed threads alive, let go or not: never more than `most`.
    running: Arc<AtomicUsize>,
    most: usize,
    stopping: Arc<AtomicBool>,
}

impl Feeds {
    pub fn new(rules: Arc<dyn Rules>, private: Private) -> Self {
        Self::with_most(rules, private, MOST_FEEDS)
    }

    /// Feeds of at most `most` threads at once.
    pub fn with_most(rules: Arc<dyn Rules>, private: Private, most: usize) -> Self {
        Self {
            rules,
            private,
            held: Mutex::new(HashMap::new()),
            pairings: Arc::new(Mutex::new(HashMap::new())),
            running: Arc::new(AtomicUsize::new(0)),
            most,
            stopping: Arc::new(AtomicBool::new(false)),
        }
    }

    /// The topics a pairing with `grants` is told of: the allow-list's, less
    /// the sensors while the lamp is private.
    pub fn visible(&self, grants: &[String]) -> Vec<TopicRule> {
        let private = (self.private)();
        let mut listed = self.rules.listed(grants);
        listed.retain(|rule| !(rule.sensor && private));
        listed
    }

    /// `pairing`'s subscription to `topic`, bound now if nobody holds the
    /// topic's feed, so that what is published from here on reaches it. The
    /// topic's kept value is taken here, before the feed's thread starts, as
    /// the feed's own: one published meanwhile comes to the thread as a
    /// datagram, or from the topic's file, and is never counted had unseen.
    pub fn subscribe(
        &self,
        bus: &Bus,
        pairing: &str,
        grants: &[String],
        topic: &str,
    ) -> Result<Subscription, Refused> {
        let rule = self.rules.topic(topic).ok_or(Refused::Unlisted)?;
        self.subscribe_by(bus, pairing, grants, rule)
    }

    /// As [`Feeds::subscribe`], for a topic by its own `rule`: one of a
    /// client namespace (`shared.rs`), which the allow-list does not have.
    /// Whether `pairing` may read it is the caller's to have decided.
    pub fn subscribe_by(
        &self,
        bus: &Bus,
        pairing: &str,
        grants: &[String],
        rule: TopicRule,
    ) -> Result<Subscription, Refused> {
        if rule.sensor && (self.private)() {
            return Err(Refused::Unlisted);
        }
        if !rule.grant.is_empty() && !grants.contains(&rule.grant) {
            return Err(Refused::NoGrant(rule.grant));
        }
        let seat = self.seat(pairing)?;
        let feed = self.hold(bus, &rule)?;
        let place = Self::place(&feed.told)?;
        let (receiver, kept) = feed.join(&bus.now());
        let kept = kept.filter(|_| !(rule.sensor && (self.private)()));
        Ok(Subscription {
            rule,
            kept_key: kept.as_ref().and_then(|update| update.key.clone()),
            receiver,
            kept,
            _place: place,
            _seat: seat,
            _feed: feed,
        })
    }

    fn seat(&self, pairing: &str) -> Result<Seat, Refused> {
        let mut held = self.pairings.lock().unwrap_or_else(PoisonError::into_inner);
        let count = held.entry(pairing.to_string()).or_insert(0);
        if *count >= MOST_PER_PAIRING {
            return Err(Refused::PairingFull);
        }
        *count += 1;
        Ok(Seat {
            pairings: self.pairings.clone(),
            pairing: pairing.to_string(),
        })
    }

    fn place(told: &Arc<Told>) -> Result<Place, Refused> {
        let before = told.clients.fetch_add(1, Ordering::AcqRel);
        if before >= MOST_PER_TOPIC {
            told.clients.fetch_sub(1, Ordering::AcqRel);
            return Err(Refused::TopicFull);
        }
        Ok(Place(told.clone()))
    }

    /// Feed threads alive now.
    #[cfg(test)]
    fn running(&self) -> usize {
        self.running.load(Ordering::Acquire)
    }

    fn hold(&self, bus: &Bus, rule: &TopicRule) -> Result<Arc<Feed>, Refused> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.retain(|_, entry| entry.life.load(Ordering::Acquire) != ENDED);
        if let Some(entry) = held.get_mut(&rule.name) {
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
            held.remove(&rule.name);
        }
        // Every thread counts until it has ended, a let-go one too: the most
        // holds exactly.
        if self.running.load(Ordering::Acquire) >= self.most {
            return Err(Refused::Busy);
        }
        let told = Arc::new(Told {
            sender: broadcast::channel(QUEUED).0,
            kept: Mutex::new(None),
            dropped: AtomicU64::new(0),
            clients: AtomicUsize::new(0),
        });
        let mut subscriber = bus.subscribe(&rule.name, NAME).map_err(Refused::Bus)?;
        if let Ok(Some(message)) = subscriber.latest()
            && !message.expired
            && !(rule.sensor && (self.private)())
        {
            told.tell(&Arc::new(message));
        }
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
        let thread_rule = rule.clone();
        let thread_private = self.private.clone();
        let thread_bus = bus.clone();
        thread::Builder::new()
            .name("lamp-ros-feed".into())
            .stack_size(FEED_STACK)
            .spawn(move || {
                let _running = running;
                follow(
                    subscriber,
                    &thread_bus,
                    &thread_told,
                    &stop,
                    &thread_rule,
                    &thread_private,
                );
            })
            .map_err(Refused::Bus)?;
        let feed = Arc::new(Feed {
            told: told.clone(),
            life: life.clone(),
        });
        held.insert(
            rule.name.clone(),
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

/// How long to wait from `since` for `gap` to have passed (zero if it has).
fn until(since: Instant, gap: Duration) -> Duration {
    gap.saturating_sub(since.elapsed())
}

/// A bus topic's messages, to every client of its feed, at the topic's rate,
/// its kept state repeated, and nothing of a sensor while the lamp is
/// private.
fn follow(
    mut subscriber: Subscriber,
    bus: &Bus,
    told: &Told,
    stop: &Stop,
    rule: &TopicRule,
    private: &Private,
) {
    let gap = (rule.max_hz > 0.0).then(|| Duration::from_secs_f64(1.0 / rule.max_hz));
    let repeat = rule
        .repeat_s
        .map(|seconds| Duration::from_secs(u64::from(seconds)));
    let silent = || rule.sensor && private();
    // When something was last told to the clients, and the newest `latest`
    // value that waits for its turn.
    let mut told_at: Option<Instant> = None;
    let mut waiting: Option<Arc<Message>> = None;
    let mut failing = false;
    while !stop.now() {
        let mut timeout = WAIT;
        if let (Some(gap), Some(at), Some(_)) = (gap, told_at, waiting.as_ref()) {
            timeout = timeout.min(until(at, gap).max(Duration::from_millis(1)));
        }
        if let (Some(every), Some(at)) = (repeat, told_at) {
            timeout = timeout.min(until(at, every).max(Duration::from_millis(1)));
        }
        match subscriber.recv(timeout) {
            Ok(Some(message)) => {
                failing = false;
                if silent() {
                    told.forget();
                    waiting = None;
                    continue;
                }
                let message = Arc::new(message);
                let due = match (gap, told_at) {
                    (Some(gap), Some(at)) => until(at, gap).is_zero(),
                    _ => true,
                };
                if due {
                    told.tell(&message);
                    told_at = Some(Instant::now());
                    waiting = None;
                } else if message.header.kind == Kind::Latest {
                    // Kept now for whoever joins, told at its turn.
                    told.keep(&message);
                    waiting = Some(message);
                } else {
                    told.dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
            Ok(None) => {}
            Err(error) => {
                if !failing {
                    eprintln!(
                        "lamp-control: reading {} failed, trying again: {error}",
                        subscriber.topic()
                    );
                }
                failing = true;
                thread::sleep(WAIT);
            }
        }
        if silent() {
            told.forget();
            waiting = None;
            continue;
        }
        if let Some(message) = waiting.as_ref()
            && let (Some(gap), Some(at)) = (gap, told_at)
            && until(at, gap).is_zero()
        {
            told.tell(message);
            told_at = Some(Instant::now());
            waiting = None;
        } else if let (Some(every), Some(at)) = (repeat, told_at)
            && waiting.is_none()
            && until(at, every).is_zero()
        {
            told.repeat(&bus.now());
            told_at = Some(Instant::now());
        }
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
    use serde_json::{Value, json};
    use std::{fs, path::PathBuf};

    /// A scratch bus root of a test's own.
    struct Root(PathBuf);

    impl Root {
        fn new(name: &str) -> Self {
            let root = PathBuf::from(format!("/tmp/lbr-ros-{}-{name}", std::process::id()));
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

    /// The allow-list of a test: every rule it was given.
    struct Table(Vec<TopicRule>);

    impl Rules for Table {
        fn topic(&self, name: &str) -> Option<TopicRule> {
            self.0.iter().find(|rule| rule.name == name).cloned()
        }

        fn listed(&self, grants: &[String]) -> Vec<TopicRule> {
            self.0
                .iter()
                .filter(|rule| rule.grant.is_empty() || grants.contains(&rule.grant))
                .cloned()
                .collect()
        }
    }

    fn rule(name: &str, kind: RuleKind) -> TopicRule {
        TopicRule {
            name: name.into(),
            type_: "test_msgs/State".into(),
            kind,
            grant: String::new(),
            max_hz: 0.0,
            sensor: false,
            repeat_s: None,
        }
    }

    fn feeds(rules: Vec<TopicRule>) -> (Feeds, Arc<AtomicBool>) {
        feeds_most(rules, MOST_FEEDS)
    }

    fn feeds_most(rules: Vec<TopicRule>, most: usize) -> (Feeds, Arc<AtomicBool>) {
        let private = Arc::new(AtomicBool::new(false));
        let flag = private.clone();
        let gate: Private = Arc::new(move || flag.load(Ordering::Acquire));
        (
            Feeds::with_most(Arc::new(Table(rules)), gate, most),
            private,
        )
    }

    fn value(update: &Update) -> Value {
        update.message.json().unwrap()
    }

    fn declared(bus: &Bus, topic: &str, kind: Kind) -> lamp_bus::Publisher {
        let declaration = Declaration::new("test_msgs/State", 1, kind);
        bus.publisher_declared(topic, &declaration, "fixture")
            .unwrap()
    }

    /// What a client is given: the kept value, then each later update after
    /// it, until `until` is seen or two seconds pass.
    fn given(subscription: &mut Subscription, until: &Value) -> Vec<Value> {
        let mut seen: Vec<Value> = subscription.first().iter().map(|u| value(u)).collect();
        let deadline = Instant::now() + Duration::from_secs(2);
        while !seen.contains(until) && Instant::now() < deadline {
            match subscription.try_next() {
                Some(update) => seen.push(value(&update)),
                None => thread::sleep(Duration::from_millis(5)),
            }
        }
        seen
    }

    fn subscribe(feeds: &Feeds, bus: &Bus, topic: &str) -> Result<Subscription, Refused> {
        feeds.subscribe(bus, "pairing", &[], topic)
    }

    #[test]
    fn a_value_published_as_a_feed_starts_is_given_once_after_the_kept_one() {
        let root = Root::new("start");
        let bus = root.bus();
        let mut state = declared(&bus, "test/state", Kind::Latest);
        state.publish_json(1, &json!("A")).unwrap();
        for _ in 0..20 {
            let (feeds, _) = feeds(vec![rule("test/state", RuleKind::Latest)]);
            let mut subscription = subscribe(&feeds, &bus, "test/state").unwrap();
            // Published as the feed starts, before any client joins: it is the
            // kept value given, or a live one after it, never taken unseen.
            state.publish_json(2, &json!("B")).unwrap();
            let seen = given(&mut subscription, &json!("B"));
            assert_eq!(seen.last(), Some(&json!("B")), "{seen:?}");
            assert_eq!(seen.iter().filter(|v| **v == json!("B")).count(), 1);
            state.publish_json(3, &json!("A")).unwrap();
        }
    }

    #[test]
    fn the_kept_value_comes_first_for_a_latest_topic_and_none_for_an_event() {
        let root = Root::new("first");
        let bus = root.bus();
        let mut state = declared(&bus, "test/state", Kind::Latest);
        state.publish_json(1, &json!("kept")).unwrap();
        let (feeds, _) = feeds(vec![
            rule("test/state", RuleKind::Latest),
            rule("test/fast_event", RuleKind::Event),
        ]);
        let mut late = subscribe(&feeds, &bus, "test/state").unwrap();
        assert_eq!(value(&late.first().expect("the kept value")), json!("kept"));
        assert!(late.first().is_none(), "given once");
        let mut event = declared(&bus, "test/fast_event", Kind::Event);
        event.publish_json(1, &json!("past")).unwrap();
        let mut joined = subscribe(&feeds, &bus, "test/fast_event").unwrap();
        assert!(joined.first().is_none(), "an event is kept for nobody");
    }

    #[test]
    fn an_expired_kept_value_is_not_given() {
        let root = Root::new("expired");
        let bus = root.bus();
        let declaration =
            Declaration::new("test_msgs/Brief", 1, Kind::Latest).lasting(Duration::from_millis(1));
        let mut brief = bus
            .publisher_declared("test/brief", &declaration, "fixture")
            .unwrap();
        brief.publish_json(1, &json!("old")).unwrap();
        // Past its 1 ms and the bus's 50 ms grace.
        thread::sleep(Duration::from_millis(120));
        let (feeds, _) = feeds(vec![rule("test/brief", RuleKind::Latest)]);
        let mut subscription = subscribe(&feeds, &bus, "test/brief").unwrap();
        assert!(
            subscription.first().is_none(),
            "an expired value is not given"
        );
    }

    #[test]
    fn nothing_at_or_below_the_kept_count_of_its_publisher_follows_it() {
        let update = |source: &str, boot: &str, seq: u64| Update {
            at_ns: 1,
            message: Arc::new(Message {
                header: Header {
                    topic: "t".into(),
                    kind: Kind::Latest,
                    enc: "json".into(),
                    type_name: None,
                    source: source.into(),
                    boot: boot.into(),
                    seq,
                    at_us: 0,
                    at_unix_ms: 0,
                    expires_ms: None,
                    clock: None,
                },
                payload: Vec::new(),
                gap: 0,
                publisher_restarted: false,
                expired: false,
            }),
            key: Some((source.into(), boot.into(), seq)),
            repeat: false,
        };
        let kept: Key = ("body".into(), "b1".into(), 5);
        assert!(!update("body", "b1", 4).is_after(Some(&kept)), "older");
        assert!(!update("body", "b1", 5).is_after(Some(&kept)), "the same");
        assert!(update("body", "b1", 6).is_after(Some(&kept)));
        assert!(
            update("body", "b2", 1).is_after(Some(&kept)),
            "a new instance"
        );
        assert!(
            update("voice", "b1", 1).is_after(Some(&kept)),
            "another publisher"
        );
        assert!(update("body", "b1", 1).is_after(None));
    }

    #[test]
    fn the_most_feeds_holds_exactly_while_let_go_threads_end() {
        let root = Root::new("most");
        let bus = root.bus();
        let names: Vec<String> = (0..4)
            .map(|n| format!("old/t{n}"))
            .chain((0..5).map(|n| format!("new/t{n}")))
            .collect();
        let rules = names.iter().map(|n| rule(n, RuleKind::Latest)).collect();
        let (feeds, _) = feeds_most(rules, 4);
        let first: Vec<Subscription> = (0..4)
            .map(|n| subscribe(&feeds, &bus, &format!("old/t{n}")).unwrap())
            .collect();
        assert!(
            matches!(subscribe(&feeds, &bus, "new/t4"), Err(Refused::Busy)),
            "a fifth is refused"
        );
        drop(first);
        // Let go, their threads still in their wait: other topics wait for
        // the places, and never more than four threads run.
        let mut new = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(3);
        while new.len() < 4 {
            assert!(feeds.running() <= 4, "{} threads", feeds.running());
            match subscribe(&feeds, &bus, &format!("new/t{}", new.len())) {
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
        let (feeds, _) = feeds_most(vec![rule("back/state", RuleKind::Latest)], 1);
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
            let subscription = match subscribe(&feeds, &bus, "back/state") {
                Ok(subscription) => subscription,
                Err(_) => {
                    free(&feeds);
                    subscribe(&feeds, &bus, "back/state").unwrap()
                }
            };
            let was = Arc::as_ptr(&subscription._feed.told);
            drop(subscription);
            match subscribe(&feeds, &bus, "back/state") {
                Ok(again) => taken_back += usize::from(Arc::as_ptr(&again._feed.told) == was),
                Err(_) => free(&feeds),
            }
            assert!(feeds.running() <= 1, "{} threads", feeds.running());
        }
        assert!(taken_back > 0, "never taken back");
    }

    #[test]
    fn a_sensor_is_unlisted_silent_and_forgotten_while_the_lamp_is_private() {
        let root = Root::new("private");
        let bus = root.bus();
        let mut sensor_rule = rule("test/sensor", RuleKind::Latest);
        sensor_rule.sensor = true;
        let (feeds, private) = feeds(vec![sensor_rule, rule("test/plain", RuleKind::Latest)]);
        let mut sensor = declared(&bus, "test/sensor", Kind::Latest);
        let mut plain = declared(&bus, "test/plain", Kind::Latest);
        let names = |feeds: &Feeds| -> Vec<String> {
            feeds.visible(&[]).into_iter().map(|r| r.name).collect()
        };
        assert_eq!(names(&feeds), ["test/sensor", "test/plain"]);
        sensor.publish_json(1, &json!("seen")).unwrap();
        let mut watching = subscribe(&feeds, &bus, "test/sensor").unwrap();
        assert_eq!(given(&mut watching, &json!("seen")), [json!("seen")]);
        // Private: unlisted, not subscribable, silent for the one watching.
        private.store(true, Ordering::Release);
        assert_eq!(names(&feeds), ["test/plain"], "a sensor is unlisted");
        assert!(matches!(
            subscribe(&feeds, &bus, "test/sensor"),
            Err(Refused::Unlisted)
        ));
        sensor.publish_json(2, &json!("secret")).unwrap();
        thread::sleep(Duration::from_millis(400));
        assert!(
            watching.try_next().is_none(),
            "nothing delivered while private"
        );
        // Another topic is not a sensor: it goes on.
        let mut other = subscribe(&feeds, &bus, "test/plain").unwrap();
        plain.publish_json(1, &json!("fine")).unwrap();
        assert_eq!(given(&mut other, &json!("fine")), [json!("fine")]);
        // Not private again: new values come, the one told while private
        // never does (its kept value was forgotten).
        private.store(false, Ordering::Release);
        assert_eq!(names(&feeds), ["test/sensor", "test/plain"]);
        let mut later = subscribe(&feeds, &bus, "test/sensor").unwrap();
        assert!(
            later.first().is_none(),
            "what was told while private is gone"
        );
        sensor.publish_json(3, &json!("again")).unwrap();
        assert_eq!(given(&mut later, &json!("again")), [json!("again")]);
    }

    #[test]
    fn a_topic_goes_out_at_its_rate_and_a_latest_one_ends_on_its_newest() {
        let root = Root::new("rate");
        let bus = root.bus();
        // 10 a second: one every 100 ms.
        let mut latest = rule("test/fast_state", RuleKind::Latest);
        latest.max_hz = 10.0;
        let mut event = rule("test/fast_event", RuleKind::Event);
        event.max_hz = 10.0;
        let (feeds, _) = feeds(vec![latest, event]);
        let mut state = declared(&bus, "test/fast_state", Kind::Latest);
        let mut past = declared(&bus, "test/fast_event", Kind::Event);
        let mut seeing = subscribe(&feeds, &bus, "test/fast_state").unwrap();
        let mut hearing = subscribe(&feeds, &bus, "test/fast_event").unwrap();
        thread::sleep(Duration::from_millis(50));
        let begun = Instant::now();
        for n in 1..=30 {
            state.publish_json(n, &json!(n)).unwrap();
            past.publish_json(n, &json!(n)).unwrap();
            thread::sleep(Duration::from_millis(5));
        }
        let took = begun.elapsed();
        let seen = given(&mut seeing, &json!(30));
        // About 10 a second over the time it took, and the newest at the end.
        let most = (took.as_secs_f64() * 10.0).ceil() as usize + 2;
        assert!(
            seen.len() <= most,
            "{} updates in {took:?}: {seen:?}",
            seen.len()
        );
        assert_eq!(
            seen.last(),
            Some(&json!(30)),
            "ends on the newest: {seen:?}"
        );
        // The event kept to its rate too, the rest dropped and counted.
        thread::sleep(Duration::from_millis(300));
        let mut heard = 0;
        while hearing.try_next().is_some() {
            heard += 1;
        }
        assert!(heard <= most, "{heard} events");
        assert!(
            hearing._feed.dropped() > 0,
            "events past the rate are counted"
        );
    }

    #[test]
    fn a_kept_state_is_repeated_every_repeat_s_while_no_new_one_comes() {
        let root = Root::new("repeat");
        let bus = root.bus();
        let mut presence = rule("test/presence", RuleKind::Latest);
        presence.repeat_s = Some(1);
        let (feeds, _) = feeds(vec![presence]);
        let mut state = declared(&bus, "test/presence", Kind::Latest);
        let mut watching = subscribe(&feeds, &bus, "test/presence").unwrap();
        state.publish_json(1, &json!("here")).unwrap();
        let begun = Instant::now();
        let mut seen = Vec::new();
        while seen.len() < 3 && begun.elapsed() < Duration::from_secs(4) {
            match watching.try_next() {
                Some(update) => seen.push((begun.elapsed(), value(&update), update.repeat)),
                None => thread::sleep(Duration::from_millis(10)),
            }
        }
        assert_eq!(seen.len(), 3, "{seen:?}");
        assert!(!seen[0].2, "the value itself first");
        assert!(seen[1].2 && seen[2].2, "then it is said again: {seen:?}");
        assert!(seen.iter().all(|(_, v, _)| *v == json!("here")));
        let apart = seen[2].0 - seen[1].0;
        assert!(
            apart >= Duration::from_millis(800) && apart <= Duration::from_millis(1500),
            "about a second apart: {apart:?}"
        );
    }

    #[test]
    fn the_65th_client_of_a_topic_and_the_65th_subscription_of_a_pairing_are_refused() {
        let root = Root::new("caps");
        let bus = root.bus();
        let names: Vec<String> = (0..=MOST_PER_PAIRING)
            .map(|n| format!("cap/t{n}"))
            .collect();
        let (feeds, _) = feeds(names.iter().map(|n| rule(n, RuleKind::Latest)).collect());
        // One topic, 64 pairings: the 65th client is refused, and a place
        // freed is free again.
        let mut clients = Vec::new();
        for n in 0..MOST_PER_TOPIC {
            let pairing = format!("p{n}");
            clients.push(feeds.subscribe(&bus, &pairing, &[], "cap/t0").unwrap());
        }
        assert!(matches!(
            feeds.subscribe(&bus, "p-extra", &[], "cap/t0"),
            Err(Refused::TopicFull)
        ));
        clients.pop();
        assert!(feeds.subscribe(&bus, "p-extra", &[], "cap/t0").is_ok());
        drop(clients);
        // One pairing, 64 topics: the 65th is refused.
        let mut held = Vec::new();
        for name in &names[..MOST_PER_PAIRING] {
            held.push(feeds.subscribe(&bus, "one", &[], name).unwrap());
        }
        assert!(matches!(
            feeds.subscribe(&bus, "one", &[], &names[MOST_PER_PAIRING]),
            Err(Refused::PairingFull)
        ));
        // Another pairing is not held back by it.
        assert!(
            feeds
                .subscribe(&bus, "two", &[], &names[MOST_PER_PAIRING])
                .is_ok()
        );
        held.pop();
        assert!(
            feeds
                .subscribe(&bus, "one", &[], &names[MOST_PER_PAIRING])
                .is_ok()
        );
    }

    #[test]
    fn a_topic_off_the_list_or_behind_a_grant_the_pairing_lacks_is_refused() {
        let root = Root::new("grants");
        let bus = root.bus();
        let mut looking = rule("test/looking", RuleKind::Latest);
        looking.grant = "look".into();
        let (feeds, _) = feeds(vec![looking]);
        assert!(matches!(
            feeds.subscribe(&bus, "p", &[], "voice/heard"),
            Err(Refused::Unlisted)
        ));
        assert!(matches!(
            feeds.subscribe(&bus, "p", &["hear".into()], "test/looking"),
            Err(Refused::NoGrant(_))
        ));
        assert!(feeds.visible(&[]).is_empty());
        assert_eq!(feeds.visible(&["look".into()]).len(), 1);
        assert!(
            feeds
                .subscribe(&bus, "p", &["look".into()], "test/looking")
                .is_ok()
        );
    }
}
