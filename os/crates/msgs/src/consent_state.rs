//! The lamp's yeses on the bus (`consent/state`, the owner's topic rule):
//! each consent kept in the consent folder ([`crate::consent`]), as
//! [`consent::allowed`] reads it, said by the one always-running process
//! that writes them, `pai-voice` run as root, at each change and every
//! second, each message good for three ([`ConsentState`]). A change made by
//! root's one-shot helper (`pai-setup change`, the app's `consent.set`) is
//! seen by the voice's watch on the folder and said the same way.
//!
//! The readers (the eyes' seems read and activity read, pai-ears' room
//! sounds, pai-seen's opt-in and pai-skills' faces) take it from that
//! writer alone ([`ConsentState::WRITERS`], as the kernel names each
//! datagram's sender) and never read the folder: it is the voice's and the
//! helper's own store. Each holds the newest message on a thread of its own
//! ([`ConsentFollow`]), so no look or audio loop ever waits on the bus, and
//! fails closed: no message, one that has run out or one that can't be read
//! is no to every consent.
use crate::Invalid;
use crate::consent::{self, Kept};
use pai_bus::caller::Caller;
use pai_bus::{Declaration, Kind, Message, Now, StampClock, Subscriber, Writer};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// One consent as [`consent::allowed`] reads its file, and what a reader
/// needs beside it: who kept it, when, and whether there is a file at all.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Consent {
    /// Allowed now: a kept `"yes"`; a missing file with
    /// `PAI_NOTICING_BY_DEFAULT` on once the old nos are kept (#7767). A
    /// kept `"no"` and a file that can't be read are not.
    pub allowed: bool,
    /// A person's kept no (`KEY` exactly `"no"`), as against no file or one
    /// that can't be read. Left out when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no: bool,
    /// Who kept the yes or the no (`app`, `voice`), or `default` for a
    /// missing file read as on; at most [`Consent::MOST_BY_BYTES`]. Left out
    /// when the file names nobody or holds neither.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// When it was kept, in Unix seconds, if its file says. Left out
    /// otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_unix_s: Option<u64>,
    /// No file at all, as against a file that holds no yes. Left out when
    /// false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
}

impl Consent {
    /// The longest `by` said, in bytes: a longer one, or an empty one, is
    /// left out.
    pub const MOST_BY_BYTES: usize = 32;

    /// `kept`, as read from its file, with whether the file is there at all.
    /// A file that holds an answer is never gone, whatever was seen of it
    /// first.
    pub fn of(kept: &Kept, gone: bool) -> Self {
        let answered = (kept.yes && !kept.by_default) || kept.no;
        Self {
            allowed: kept.yes,
            no: kept.no,
            by: kept
                .by
                .clone()
                .filter(|by| !by.is_empty() && by.len() <= Self::MOST_BY_BYTES),
            at_unix_s: kept.at_unix_s,
            gone: gone && !answered,
        }
    }

    /// As the readers read a kept file ([`consent::read_or`]): the default's
    /// yes ([`Kept::by_default`]) only for no file read as on, never from a
    /// file's text. No revision: the app's compare-and-set is not a
    /// reader's.
    pub fn kept(&self) -> Kept {
        Kept {
            yes: self.allowed,
            by: self.by.clone(),
            at_unix_s: self.at_unix_s,
            no: self.no,
            by_default: self.allowed && self.gone,
            rev: None,
        }
    }

    /// Never both a yes and a kept no, nor a kept no with no file.
    pub fn check(&self) -> Result<(), Invalid> {
        if self.allowed && self.no {
            return Err(Invalid(
                "a consent is not both allowed and a kept no".into(),
            ));
        }
        if self.gone && self.no {
            return Err(Invalid("a kept no has a file".into()));
        }
        if self
            .by
            .as_ref()
            .is_some_and(|by| by.is_empty() || by.len() > Self::MOST_BY_BYTES)
        {
            return Err(Invalid(format!("by is 1 to {} bytes", Self::MOST_BY_BYTES)));
        }
        Ok(())
    }
}

/// Every consent the lamp keeps, as its one writer reads the consent folder
/// now (`consent/state`). Said by `pai-voice` at each change and every
/// [`Self::EVERY`], each good for [`Self::LASTS`]; taken only from
/// [`Self::WRITERS`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentState {
    /// The face expressions yes ([`consent::FACE_EXPRESSIONS`]): the eyes'
    /// seems read, and where a face looks for pai-skills.
    pub face_expressions: Consent,
    /// The room sounds yes ([`consent::ROOM_SOUNDS`]): pai-ears' sound
    /// classes on a lamp with no slide.
    pub room_sounds: Consent,
    /// The owner's yes to seen activity ([`consent::SEEN_ACTIVITY`]):
    /// pai-seen and the eyes' activity read.
    pub seen_activity: Consent,
}

impl ConsentState {
    pub const TYPE: &str = "pai_msgs/ConsentState";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "consent/state";
    /// Said again this often while nothing changes, and at once on a change.
    pub const EVERY: Duration = Duration::from_secs(1);
    /// A message is good for this long from when it was said: past it, a
    /// reader takes every consent for no.
    pub const LASTS: Duration = Duration::from_secs(3);
    /// The one unit a reader takes it from: the voice's service run as root
    /// (`deploy/product/pai-voice.service`), the consent folder's one
    /// always-running writer. Root in another unit, a part run as `pai`
    /// and a login shell are refused.
    pub const WRITERS: &'static [Writer] = &[Writer::new("pai-voice.service", "root")];

    /// Kept, said every second while it holds and at once on a change, and
    /// good for three.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Self::EVERY)
            .lasting(Self::LASTS)
    }

    /// Each consent checked ([`Consent::check`]).
    pub fn check(&self) -> Result<(), Invalid> {
        self.face_expressions.check()?;
        self.room_sounds.check()?;
        self.seen_activity.check()
    }

    /// The consent folder as its writer reads it now: each key's file by
    /// [`consent::read_or`] with `by_default` (the writer's own
    /// [`consent::noticing_by_default`]), and whether it is there at all.
    /// Only the voice reads the folder for this; a reader takes the topic.
    pub fn read(folder: &Path, by_default: bool) -> Self {
        let gone = |path: &Path| {
            matches!(
                std::fs::symlink_metadata(path),
                Err(error) if error.kind() == io::ErrorKind::NotFound
            )
        };
        // Whether the file is there, seen the same before and after it is
        // read, so a writer's change between the two (a yes removed just
        // then) is read again, never said half: at most three times, and
        // the voice's watch reads it again anyway.
        let one = |key: &str| {
            let Some(path) = consent::file_in(folder, key) else {
                return Consent::default();
            };
            let read = || {
                let before = gone(&path);
                let kept = consent::read_or(&path, key, by_default);
                (before == gone(&path), Consent::of(&kept, before))
            };
            let mut consent = read();
            for _ in 0..2 {
                if consent.0 {
                    break;
                }
                consent = read();
            }
            consent.1
        };
        Self {
            face_expressions: one(consent::FACE_EXPRESSIONS),
            room_sounds: one(consent::ROOM_SOUNDS),
            seen_activity: one(consent::SEEN_ACTIVITY),
        }
    }

    /// `key`'s consent, by its name in the file and on the wire
    /// ([`consent::FILES`]); none for any other.
    pub fn get(&self, key: &str) -> Option<&Consent> {
        match key {
            consent::FACE_EXPRESSIONS => Some(&self.face_expressions),
            consent::ROOM_SOUNDS => Some(&self.room_sounds),
            consent::SEEN_ACTIVITY => Some(&self.seen_activity),
            _ => None,
        }
    }

    /// Whether `key` is allowed: no for any key it doesn't carry.
    pub fn allowed(&self, key: &str) -> bool {
        self.get(key).is_some_and(|consent| consent.allowed)
    }

    /// The allowed keys as [`ConsentFollow`]'s gate holds them, one bit a key.
    fn bits(&self) -> u64 {
        consent::FILES
            .iter()
            .filter(|(key, _)| self.allowed(key))
            .fold(0, |bits, (key, _)| bits | bit(key))
    }
}

/// The consent topic, separate from the original seventeen.
pub fn consent_topics() -> Vec<(&'static str, Declaration)> {
    vec![(ConsentState::TOPIC, ConsentState::declaration())]
}

/// `key`'s bit in [`ConsentFollow`]'s gate; none for a key the lamp does not
/// keep.
fn bit(key: &str) -> u64 {
    consent::FILES
        .iter()
        .position(|(known, _)| *known == key)
        .map_or(0, |at| 1 << at)
}

/// The newest good `consent/state`, followed on a thread of its own for a
/// reader whose loop must never wait on the bus. A message counts from when
/// the voice said it, by its stamp on this boot's monotonic clock (one that
/// waited in a queue has aged all that while), for its lifespan, never past
/// [`ConsentState::LASTS`]; a message said before the newest heard, taken
/// or not, never replaces it. No message yet, the newest run out, or one
/// that can't be read as a [`ConsentState`] that passes its check: every
/// consent is no.
///
/// [`Self::allowed`] reads one atomic word and never locks;
/// [`Self::state`] takes a lock the thread holds only to copy a message in.
/// The thread ends when the last clone is dropped. If the topic can't be
/// read, every consent is no at once and stays no until the topic is
/// subscribed to again ([`Self::start`]'s), or for good ([`Self::hear`]'s).
#[derive(Clone, Debug)]
pub struct ConsentFollow {
    held: Arc<Held>,
}

#[derive(Debug)]
struct Held {
    /// What [`Held::gate`]'s times count from.
    epoch: Instant,
    /// The allowed keys' bits in the low 8, and above them when the newest
    /// runs out, in ms since `epoch`. 0: nothing good.
    gate: AtomicU64,
    newest: Mutex<Newest>,
    /// Messages refused for their sender, as the subscriber counted them.
    refused: AtomicU64,
}

#[derive(Debug, Default)]
struct Newest {
    /// The newest good message's consents, and when they run out; none
    /// before the first and once every consent is closed.
    held: Option<(ConsentState, Instant)>,
    /// When the newest message heard was said, good or not, kept across a
    /// close: one said before it changes nothing.
    said: Option<Said>,
}

/// When a message was said: its stamp on its own clock, and the instant
/// that is here.
#[derive(Clone, Copy, Debug)]
struct Said {
    /// This boot's monotonic µs, or wall ms for a header that names no
    /// such clock.
    monotonic: bool,
    stamp: u64,
    at: Instant,
}

impl Said {
    /// Whether this was said before `other`: by their stamps when both are
    /// on one clock; for a pair on two clocks, by when each was said here,
    /// which a stepped wall clock can shift (the voice stamps every message
    /// on this boot's monotonic clock, so only a sender that does not could
    /// mix them).
    fn before(&self, other: &Said) -> bool {
        if self.monotonic == other.monotonic {
            self.stamp < other.stamp
        } else {
            self.at < other.at
        }
    }
}

impl Default for ConsentFollow {
    /// One that hears nothing: every consent is no.
    fn default() -> Self {
        Self {
            held: Arc::new(Held {
                epoch: Instant::now(),
                gate: AtomicU64::new(0),
                newest: Mutex::new(Newest::default()),
                refused: AtomicU64::new(0),
            }),
        }
    }
}

impl ConsentFollow {
    /// How long the follower's thread waits on the topic at a time: how
    /// often it notices that every reader has gone, and how late its line
    /// for a run out may be.
    pub const WAIT: Duration = Duration::from_millis(250);

    /// The first pause before the topic is subscribed to again. Each try
    /// doubles the next, until a message is taken.
    pub const AGAIN_FIRST: Duration = Duration::from_secs(1);

    /// The longest pause between tries to subscribe again.
    pub const AGAIN_MOST: Duration = Duration::from_secs(30);

    /// Nothing heard on a subscription for this long means it is lost: the
    /// voice says the topic once a second ([`ConsentState::EVERY`]), so this
    /// is three sayings missed. It is then made again; while the topic stays
    /// silent each next silence is twice as long, at most
    /// [`Self::SILENT_MOST`], so a stopped voice costs a subscription every
    /// half minute, never a spin. A message heard starts it again at this.
    pub const SILENT_FIRST: Duration = Duration::from_secs(3);

    /// The longest silence before a subscription is made again.
    pub const SILENT_MOST: Duration = Duration::from_secs(30);

    /// The journal's line for what a follower holds: `view` the allowed
    /// keys' bits while a good message lasts. The same words in every part,
    /// so a lamp's run can time each reader by its own journal.
    pub fn said(view: Option<u64>) -> String {
        match view {
            Some(bits) => format!(
                "{} followed: {}",
                ConsentState::TOPIC,
                consent::FILES
                    .iter()
                    .map(|(key, _)| format!(
                        "{key}={}",
                        if bits & bit(key) != 0 { "yes" } else { "no" }
                    ))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            None => format!(
                "{} followed: none good (none heard, run out or unreadable), every yes is no",
                ConsentState::TOPIC
            ),
        }
    }

    /// A reader's subscription, from the voice's service alone
    /// ([`ConsentState::WRITERS`]), made as the reader starts so that the
    /// voice's next message (within [`ConsentState::EVERY`]) finds it. The
    /// topic's kept file, which any group member could write, is never read.
    pub fn subscribe(bus: &pai_bus::Bus, name: &str) -> io::Result<Subscriber> {
        bus.subscribe_from(
            ConsentState::TOPIC,
            name,
            ConsentState::TYPE,
            ConsentState::WRITERS,
        )
    }

    /// The product's follower: [`Self::subscribe`]'s, heard on a thread of
    /// its own, and subscribed again if the topic can't be read any more. If
    /// it can't be subscribed to as the part starts, the thread starts with
    /// every yes no and tries again ([`Self::AGAIN_FIRST`]); an error only if
    /// the thread can't be started.
    ///
    /// In the virtual lamp's container (`LAMPOS_CONTAINER=1`, which no
    /// product unit sets) there is no systemd to name the voice's service,
    /// so a message is taken there from a sender run as this process's own
    /// user instead ([`Self::container_uid`]), said once at start, as
    /// pai-tasks takes pai-skills' hand-overs there.
    pub fn start(bus: &pai_bus::Bus, name: &str) -> io::Result<Self> {
        let (bus, name) = (bus.clone(), name.to_owned());
        let same_user = Self::container_uid();
        if let Some(uid) = same_user {
            eprintln!(
                "pai-bus: {} taken from senders run as uid {uid}: this is a container (LAMPOS_CONTAINER=1), never a lamp",
                ConsentState::TOPIC
            );
        }
        let subscribe = move || match same_user {
            Some(_) => bus.subscribe_passing_callers(ConsentState::TOPIC, &name),
            None => Self::subscribe(&bus, &name),
        };
        let first = subscribe()
            .map_err(|error| {
                eprintln!(
                    "pai-bus: {} can't be subscribed to ({error}): every yes is no until it is subscribed to again",
                    ConsentState::TOPIC
                );
            })
            .ok();
        Self::follow(
            first,
            same_user,
            Some(Box::new(subscribe)),
            Self::AGAIN_FIRST,
        )
    }

    /// In the virtual lamp's container (`LAMPOS_CONTAINER=1` exactly), this
    /// process's user, whose senders [`Self::start`] takes there; none
    /// anywhere else, and none where `/proc` can't say.
    pub fn container_uid() -> Option<u32> {
        use std::os::unix::fs::MetadataExt;
        if std::env::var("LAMPOS_CONTAINER").as_deref() != Ok("1") {
            return None;
        }
        std::fs::metadata("/proc/self").ok().map(|own| own.uid())
    }

    /// The topic on `subscriber`, heard from now on by a thread of its own:
    /// a test's own subscriber. Each change of what it holds is said once on
    /// standard error (the part's journal), as [`Self::said`] words it: the
    /// yeses, or that none is good; a run out is said within [`Self::WAIT`]
    /// of it. If the topic can't be read any more, every yes is no from then
    /// on.
    pub fn hear(subscriber: Subscriber) -> io::Result<Self> {
        Self::follow(Some(subscriber), None, None, Self::AGAIN_FIRST)
    }

    /// [`Self::hear`], from `subscriber` when there is one, taking a
    /// message only from a sender run as `same_user` when given (a
    /// subscriber that names its callers), and subscribing by `again` while
    /// there is none: every yes is no meanwhile, tried after `first`, then
    /// each time twice as long, at most [`Self::AGAIN_MOST`], until a
    /// message is taken. A subscription that breaks at once is tried no more
    /// often than one that can't be made. With `again`, a subscription that
    /// hears nothing for [`Self::SILENT_FIRST`] is made again by it too (a
    /// socket gone from under it never says so), as each silence after that
    /// doubles, at most [`Self::SILENT_MOST`]; the sender check is `again`'s
    /// own, as the first subscription's.
    fn follow<S: Hears>(
        subscriber: Option<S>,
        same_user: Option<u32>,
        mut again: Option<Box<dyn FnMut() -> io::Result<S> + Send>>,
        first: Duration,
    ) -> io::Result<Self> {
        let follow = Self::default();
        let weak = Arc::downgrade(&follow.held);
        std::thread::Builder::new()
            .name("consent".into())
            .spawn(move || {
                let mut subscriber = subscriber;
                let mut told = None;
                let mut tell = |follow: &Self| {
                    let view = follow.view();
                    if view != told {
                        eprintln!("{}", Self::said(view));
                        told = view;
                    }
                };
                let mut others = 0u64;
                let mut pause = first;
                // When this subscription last heard a message, and how long a
                // silence makes it again.
                let mut heard_at = Instant::now();
                let mut silent = Self::SILENT_FIRST;
                loop {
                    let Some(source) = subscriber.as_mut() else {
                        let Some(again) = again.as_mut() else {
                            break;
                        };
                        let until = Instant::now() + pause;
                        while let Some(left) = until.checked_duration_since(Instant::now()) {
                            std::thread::sleep(left.min(Self::WAIT));
                            if weak.strong_count() == 0 {
                                return; // Every reader has gone.
                            }
                        }
                        pause = (pause * 2).min(Self::AGAIN_MOST);
                        if let Ok(fresh) = again() {
                            subscriber = Some(fresh);
                            heard_at = Instant::now();
                            eprintln!("pai-bus: {} subscribed to again", ConsentState::TOPIC);
                        }
                        continue;
                    };
                    let message = source.next(Self::WAIT).map(|message| {
                        message.and_then(|(message, caller)| match same_user {
                            Some(uid) if caller.is_none_or(|caller| caller.uid != uid) => {
                                others += 1;
                                None
                            }
                            _ => Some(message),
                        })
                    });
                    let Some(held) = Weak::upgrade(&weak) else {
                        break;
                    };
                    let follow = Self { held };
                    tell(&follow);
                    match message {
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                        Err(error) => {
                            follow.close();
                            tell(&follow);
                            subscriber = None;
                            if again.is_none() {
                                eprintln!(
                                    "pai-bus: {} can't be read any more ({error}): every yes is no from now on",
                                    ConsentState::TOPIC
                                );
                                break;
                            }
                            eprintln!(
                                "pai-bus: {} can't be read ({error}): every yes is no until it is subscribed to again",
                                ConsentState::TOPIC
                            );
                        }
                        Ok(message) => {
                            follow
                                .held
                                .refused
                                .store(source.refused() + others, Ordering::Relaxed);
                            if let Some(message) = message {
                                follow.heard(&message, &source.now(), Instant::now());
                                pause = first;
                                heard_at = Instant::now();
                                silent = Self::SILENT_FIRST;
                                tell(&follow);
                            }
                        }
                    }
                    // A subscription that has heard nothing for `silent` is
                    // lost (the voice says the topic once a second): made
                    // again, the next silence twice as long.
                    if let Some(again) = again.as_mut()
                        && subscriber.is_some()
                        && heard_at.elapsed() >= silent
                    {
                        let quiet = silent;
                        silent = (silent * 2).min(Self::SILENT_MOST);
                        heard_at = Instant::now();
                        match again() {
                            Ok(fresh) => {
                                subscriber = Some(fresh);
                                eprintln!(
                                    "pai-bus: {} heard nothing for {} s: subscribed to again",
                                    ConsentState::TOPIC,
                                    quiet.as_secs()
                                );
                            }
                            Err(error) => {
                                subscriber = None;
                                eprintln!(
                                    "pai-bus: {} heard nothing for {} s and can't be subscribed to ({error}): every yes is no until it is subscribed to again",
                                    ConsentState::TOPIC,
                                    quiet.as_secs()
                                );
                            }
                        }
                    }
                }
            })?;
        Ok(follow)
    }

    /// The allowed keys' bits while the newest good message lasts; none
    /// while there is none.
    fn view(&self) -> Option<u64> {
        let gate = self.held.gate.load(Ordering::Acquire);
        let now_ms = self.held.epoch.elapsed().as_millis() as u64;
        (now_ms < gate >> 8).then_some(gate & 0xff)
    }

    /// One message, read at `arrived` (`now` the bus's clocks then): taken
    /// if it is good and said no earlier than the newest heard, its consents
    /// good until it runs out. One that can't be read as a checked
    /// [`ConsentState`] closes every consent at once, and one said before it
    /// does not open them again.
    pub fn heard(&self, message: &Message, now: &Now<'_>, arrived: Instant) {
        let header = &message.header;
        let said = match header.stamp_clock(now) {
            StampClock::Monotonic => arrived
                .checked_sub(Duration::from_micros(
                    now.monotonic_us.saturating_sub(header.at_us),
                ))
                .map(|at| Said {
                    monotonic: true,
                    stamp: header.at_us,
                    at,
                }),
            StampClock::Wall => arrived
                .checked_sub(Duration::from_millis(
                    now.unix_ms.saturating_sub(header.at_unix_ms),
                ))
                .map(|at| Said {
                    monotonic: false,
                    stamp: header.at_unix_ms,
                    at,
                }),
            StampClock::OtherBoot => None,
        };
        let state = message
            .parse::<ConsentState>()
            .ok()
            .filter(|state| state.check().is_ok());
        let mut newest = self
            .held
            .newest
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(state) = state else {
            self.shut(&mut newest);
            if let Some(said) = said
                && !newest.said.is_some_and(|last| said.before(&last))
            {
                newest.said = Some(said);
            }
            return;
        };
        let Some(said) = said else {
            return;
        };
        let lasts = header.expires_ms.map_or(ConsentState::LASTS, |ms| {
            Duration::from_millis(ms).min(ConsentState::LASTS)
        });
        let until = said.at + lasts;
        if until <= arrived || newest.said.is_some_and(|last| said.before(&last)) {
            return;
        }
        let until_ms = until.saturating_duration_since(self.held.epoch).as_millis() as u64;
        self.held
            .gate
            .store((until_ms.max(1) << 8) | state.bits(), Ordering::Release);
        newest.held = Some((state, until));
        newest.said = Some(said);
    }

    /// Every consent no, at once, until a good message comes that was said
    /// after the newest heard.
    pub fn close(&self) {
        let mut newest = self
            .held
            .newest
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.shut(&mut newest);
    }

    /// [`Self::close`] with the newest message's lock held.
    fn shut(&self, newest: &mut Newest) {
        self.held.gate.store(0, Ordering::Release);
        newest.held = None;
    }

    /// Whether `key` is allowed now: the newest good message says so and has
    /// not run out. One atomic read; never waits.
    pub fn allowed(&self, key: &str) -> bool {
        let gate = self.held.gate.load(Ordering::Acquire);
        let now_ms = self.held.epoch.elapsed().as_millis() as u64;
        now_ms < gate >> 8 && gate & bit(key) != 0
    }

    /// The newest good message, while it has not run out.
    pub fn state(&self) -> Option<ConsentState> {
        let newest = self
            .held
            .newest
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        newest
            .held
            .as_ref()
            .filter(|(_, until)| *until > Instant::now())
            .map(|(state, _)| state.clone())
    }

    /// Messages refused for their sender so far.
    pub fn refused(&self) -> u64 {
        self.held.refused.load(Ordering::Relaxed)
    }
}

/// What a follower's thread hears the topic through: a bus subscriber, or
/// a test's stand-in for one.
trait Hears: Send + 'static {
    /// The next message within `wait`, with who sent it as the kernel
    /// named the sender, if it did.
    fn next(&mut self, wait: Duration) -> io::Result<Option<(Message, Option<Caller>)>>;
    /// Messages refused for their sender so far.
    fn refused(&self) -> u64;
    /// The bus's clocks now.
    fn now(&self) -> Now<'_>;
}

impl Hears for Subscriber {
    fn next(&mut self, wait: Duration) -> io::Result<Option<(Message, Option<Caller>)>> {
        self.recv_from(wait)
    }

    fn refused(&self) -> u64 {
        Subscriber::refused(self)
    }

    fn now(&self) -> Now<'_> {
        Subscriber::now(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_bus::Header;

    fn yes(by: &str, at: u64) -> Consent {
        Consent {
            allowed: true,
            by: Some(by.into()),
            at_unix_s: Some(at),
            ..Consent::default()
        }
    }

    fn message(state: &ConsentState, at_us: u64, expires_ms: Option<u64>) -> Message {
        Message {
            header: Header {
                topic: ConsentState::TOPIC.into(),
                kind: Kind::Latest,
                enc: pai_bus::JSON.into(),
                type_name: Some(ConsentState::TYPE.into()),
                source: "voice".into(),
                boot: "0123456789abcdef".into(),
                seq: 1,
                at_us,
                at_unix_ms: 0,
                expires_ms,
                clock: Some("boot".into()),
            },
            payload: serde_json::to_vec(state).unwrap(),
            gap: 0,
            publisher_restarted: false,
            expired: false,
        }
    }

    fn now(monotonic_us: u64) -> Now<'static> {
        Now {
            unix_ms: 0,
            monotonic_us,
            boot_id: Some("boot"),
        }
    }

    #[test]
    fn written_as_intended_and_read_back() {
        let state = ConsentState {
            face_expressions: yes("app", 7),
            room_sounds: Consent {
                no: true,
                by: Some("voice".into()),
                at_unix_s: Some(9),
                ..Consent::default()
            },
            seen_activity: Consent {
                allowed: true,
                by: Some(consent::BY_DEFAULT.into()),
                gone: true,
                ..Consent::default()
            },
        };
        let text = serde_json::to_string(&state).unwrap();
        assert_eq!(
            text,
            r#"{"face_expressions":{"allowed":true,"by":"app","at_unix_s":7},"room_sounds":{"allowed":false,"no":true,"by":"voice","at_unix_s":9},"seen_activity":{"allowed":true,"by":"default","gone":true}}"#
        );
        assert_eq!(serde_json::from_str::<ConsentState>(&text).unwrap(), state);
        state.check().unwrap();
        // An unknown field is ignored; a missing one refused.
        let more = r#"{"face_expressions":{"allowed":true,"new":1},"room_sounds":{"allowed":false},"seen_activity":{"allowed":false},"later":2}"#;
        assert!(
            serde_json::from_str::<ConsentState>(more)
                .unwrap()
                .allowed(consent::FACE_EXPRESSIONS)
        );
        for missing in [
            r#"{"face_expressions":{"allowed":true},"room_sounds":{"allowed":false}}"#,
            r#"{"face_expressions":{},"room_sounds":{"allowed":false},"seen_activity":{"allowed":false}}"#,
        ] {
            assert!(
                serde_json::from_str::<ConsentState>(missing).is_err(),
                "{missing}"
            );
        }
        assert_eq!(ConsentState::TOPIC, "consent/state");
        assert_eq!(
            crate::declaration_of(ConsentState::TOPIC),
            Some(ConsentState::declaration())
        );
        let declared = ConsentState::declaration();
        assert_eq!(declared.period_ms, Some(1_000));
        assert_eq!(declared.lifespan_ms, Some(3_000));
    }

    #[test]
    fn a_consent_is_never_both_a_yes_and_a_no_nor_a_no_with_no_file() {
        for bad in [
            Consent {
                allowed: true,
                no: true,
                ..Consent::default()
            },
            Consent {
                no: true,
                gone: true,
                ..Consent::default()
            },
            Consent {
                by: Some(String::new()),
                ..Consent::default()
            },
            Consent {
                by: Some("x".repeat(Consent::MOST_BY_BYTES + 1)),
                ..Consent::default()
            },
        ] {
            assert!(bad.check().is_err(), "{bad:?}");
        }
    }

    /// The writer's reading is `consent::read_or`'s, key by key, with
    /// whether each file is there; a reader's `Kept` is the one the file
    /// gave, the default's yes only for no file.
    #[test]
    fn the_folder_is_read_as_every_reader_read_it() {
        let folder =
            std::env::temp_dir().join(format!("consent-state-read-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = |key| consent::file_in(&folder, key).unwrap();
        // Nothing kept: no, every file gone; with the default on, still no
        // until the old nos are kept.
        for by_default in [false, true] {
            let state = ConsentState::read(&folder, by_default);
            for (key, _) in consent::FILES {
                let one = state.get(key).unwrap();
                assert!(!one.allowed && one.gone && !one.no, "{key} {by_default}");
            }
        }
        std::fs::write(folder.join(consent::OLD_NOS_DONE), b"").unwrap();
        let state = ConsentState::read(&folder, true);
        assert!(state.allowed(consent::ROOM_SOUNDS));
        let kept = state.room_sounds.kept();
        assert!(kept.yes && kept.by_default);
        assert_eq!(kept.by.as_deref(), Some(consent::BY_DEFAULT));
        assert!(!ConsentState::read(&folder, false).allowed(consent::ROOM_SOUNDS));
        // A kept yes, a kept no and a file that can't be read.
        std::fs::write(
            file(consent::FACE_EXPRESSIONS),
            consent::bytes(consent::FACE_EXPRESSIONS, 7, consent::BY_APP),
        )
        .unwrap();
        std::fs::write(
            file(consent::ROOM_SOUNDS),
            consent::no_bytes(consent::ROOM_SOUNDS, 8, consent::BY_VOICE),
        )
        .unwrap();
        std::fs::write(
            file(consent::SEEN_ACTIVITY),
            br#"{"seen_activity":"by":"default"}"#,
        )
        .unwrap();
        let state = ConsentState::read(&folder, true);
        assert_eq!(state.face_expressions, yes(consent::BY_APP, 7));
        assert_eq!(
            state.room_sounds,
            Consent {
                no: true,
                by: Some(consent::BY_VOICE.into()),
                at_unix_s: Some(8),
                ..Consent::default()
            }
        );
        assert_eq!(
            state.seen_activity,
            Consent::default(),
            "unreadable: no, not gone"
        );
        state.check().unwrap();
        for (key, _) in consent::FILES {
            assert_eq!(
                state.get(key).unwrap().kept(),
                Kept {
                    rev: None,
                    ..consent::read_or(&file(key), key, true)
                },
                "{key}"
            );
        }
        // A file holding "by":"default" is no default's yes.
        std::fs::write(
            file(consent::SEEN_ACTIVITY),
            consent::bytes(consent::SEEN_ACTIVITY, 9, consent::BY_DEFAULT),
        )
        .unwrap();
        let kept = ConsentState::read(&folder, true).seen_activity.kept();
        assert!(kept.yes && !kept.by_default);
        let _ = std::fs::remove_dir_all(folder);
    }

    /// A reader with no message, a message that has run out, one that
    /// can't be read, a no and a yes.
    #[test]
    fn a_follower_is_no_unless_a_good_message_says_yes() {
        let follow = ConsentFollow::default();
        for (key, _) in consent::FILES {
            assert!(!follow.allowed(key), "no message: {key}");
        }
        assert_eq!(follow.state(), None);
        let mut state = ConsentState {
            face_expressions: yes("app", 1),
            ..ConsentState::default()
        };
        let arrived = Instant::now();
        // Said 10 s ago: run out on arrival.
        follow.heard(
            &message(&state, 1_000_000, Some(3_000)),
            &now(11_000_000),
            arrived,
        );
        assert!(!follow.allowed(consent::FACE_EXPRESSIONS), "run out");
        // Said now: a yes for the face, no for the rest.
        follow.heard(
            &message(&state, 20_000_000, Some(3_000)),
            &now(20_000_000),
            arrived,
        );
        assert!(follow.allowed(consent::FACE_EXPRESSIONS));
        assert!(!follow.allowed(consent::ROOM_SOUNDS));
        assert!(!follow.allowed(consent::SEEN_ACTIVITY));
        assert!(!follow.allowed("anything_else"));
        assert_eq!(follow.state(), Some(state.clone()));
        // An older one, queued behind it, changes nothing.
        let older = ConsentState::default();
        follow.heard(
            &message(&older, 19_500_000, Some(3_000)),
            &now(20_000_000),
            arrived,
        );
        assert!(follow.allowed(consent::FACE_EXPRESSIONS));
        // A newer no takes it back.
        state.face_expressions = Consent::default();
        follow.heard(
            &message(&state, 20_100_000, Some(3_000)),
            &now(20_100_000),
            arrived,
        );
        assert!(!follow.allowed(consent::FACE_EXPRESSIONS));
        // A yes again, then a message that can't be read: no at once.
        state.face_expressions = yes("voice", 2);
        follow.heard(
            &message(&state, 20_200_000, Some(3_000)),
            &now(20_200_000),
            arrived,
        );
        assert!(follow.allowed(consent::FACE_EXPRESSIONS));
        let mut bad = message(&state, 20_300_000, Some(3_000));
        bad.payload = br#"{"face_expressions":{"allowed":true,"no":true},"room_sounds":{"allowed":false},"seen_activity":{"allowed":false}}"#.to_vec();
        follow.heard(&bad, &now(20_300_000), arrived);
        assert!(!follow.allowed(consent::FACE_EXPRESSIONS), "unreadable");
        assert_eq!(follow.state(), None);
        // A message of another boot's clock never counts.
        let mut foreign = message(&state, 20_400_000, Some(3_000));
        foreign.header.clock = Some("another".into());
        follow.heard(&foreign, &now(20_400_000), arrived);
        assert!(!follow.allowed(consent::FACE_EXPRESSIONS));
    }

    #[test]
    fn the_journal_line_names_each_yes_or_none() {
        let state = ConsentState {
            room_sounds: yes("voice", 1),
            ..ConsentState::default()
        };
        assert_eq!(
            ConsentFollow::said(Some(state.bits())),
            "consent/state followed: face_expressions=no room_sounds=yes seen_activity=no"
        );
        assert_eq!(
            ConsentFollow::said(None),
            "consent/state followed: none good (none heard, run out or unreadable), every yes is no"
        );
    }

    /// A yes lasts its lifespan from when it was said, never past
    /// `LASTS`, and then reads no with nothing more heard.
    /// A message that can't be read closes every consent, and one said
    /// before it, queued behind it and still good, does not open them again:
    /// only one said after it does.
    #[test]
    fn a_message_said_before_one_that_cant_be_read_opens_nothing() {
        let follow = ConsentFollow::default();
        let state = ConsentState {
            face_expressions: yes("app", 1),
            ..ConsentState::default()
        };
        let arrived = Instant::now();
        follow.heard(
            &message(&state, 20_000_000, Some(3_000)),
            &now(20_000_000),
            arrived,
        );
        assert!(follow.allowed(consent::FACE_EXPRESSIONS));
        let mut bad = message(&state, 20_300_000, Some(3_000));
        bad.payload = b"not json".to_vec();
        follow.heard(&bad, &now(20_300_000), arrived);
        assert!(!follow.allowed(consent::FACE_EXPRESSIONS), "unreadable");
        follow.heard(
            &message(&state, 20_200_000, Some(3_000)),
            &now(20_300_000),
            arrived,
        );
        assert!(
            !follow.allowed(consent::FACE_EXPRESSIONS),
            "a yes said before the unreadable one opened the gate"
        );
        assert_eq!(follow.state(), None);
        follow.heard(
            &message(&state, 20_400_000, Some(3_000)),
            &now(20_400_000),
            arrived,
        );
        assert!(follow.allowed(consent::FACE_EXPRESSIONS));
        // A receive error's close keeps the order too.
        follow.close();
        follow.heard(
            &message(&state, 20_350_000, Some(3_000)),
            &now(20_400_000),
            arrived,
        );
        assert!(
            !follow.allowed(consent::FACE_EXPRESSIONS),
            "older than the newest"
        );
    }

    /// Two messages on two clocks, this boot's monotonic and the wall's, are
    /// ordered by when each was said here: an older one on the other clock
    /// changes nothing, a newer one is taken.
    #[test]
    fn messages_on_two_clocks_are_ordered_by_when_each_was_said() {
        let follow = ConsentFollow::default();
        let yes_state = ConsentState {
            face_expressions: yes("app", 1),
            ..ConsentState::default()
        };
        let clocks = Now {
            unix_ms: 1_000_000,
            monotonic_us: 20_000_000,
            boot_id: Some("boot"),
        };
        let arrived = Instant::now();
        follow.heard(
            &message(&yes_state, 20_000_000, Some(3_000)),
            &clocks,
            arrived,
        );
        assert!(follow.allowed(consent::FACE_EXPRESSIONS));
        let on_the_wall = |at_unix_ms: u64| {
            let mut wall = message(&ConsentState::default(), 0, Some(3_000));
            wall.header.clock = None;
            wall.header.at_unix_ms = at_unix_ms;
            wall
        };
        // A no said on the wall 1 s before the yes: older, so it changes nothing.
        follow.heard(&on_the_wall(999_000), &clocks, arrived);
        assert!(
            follow.allowed(consent::FACE_EXPRESSIONS),
            "an older no taken"
        );
        // A no said on the wall as the yes arrived, or after: taken.
        follow.heard(
            &on_the_wall(1_000_100),
            &Now {
                unix_ms: 1_000_100,
                ..clocks
            },
            arrived + Duration::from_millis(100),
        );
        assert!(
            !follow.allowed(consent::FACE_EXPRESSIONS),
            "a newer no not taken"
        );
    }

    #[test]
    fn a_yes_runs_out_with_its_lifespan() {
        let follow = ConsentFollow::default();
        let state = ConsentState {
            room_sounds: yes("voice", 1),
            ..ConsentState::default()
        };
        follow.heard(
            &message(&state, 5_000_000, Some(60)),
            &now(5_000_000),
            Instant::now(),
        );
        assert!(follow.allowed(consent::ROOM_SOUNDS));
        std::thread::sleep(Duration::from_millis(120));
        assert!(!follow.allowed(consent::ROOM_SOUNDS), "60 ms lifespan");
        assert_eq!(follow.state(), None);
        // A longer lifespan than LASTS is held to LASTS: said 2.9 s ago with
        // 60 s to live, it has 0.1 s left.
        follow.heard(
            &message(&state, 6_000_000, Some(60_000)),
            &now(8_900_000),
            Instant::now(),
        );
        assert!(follow.allowed(consent::ROOM_SOUNDS));
        std::thread::sleep(Duration::from_millis(200));
        assert!(!follow.allowed(consent::ROOM_SOUNDS), "held to LASTS");
    }

    /// This process named as `unit` run as `uid`, as the kernel names a
    /// part's process on a lamp: on Linux only a sender the kernel named as
    /// this very process; off Linux, where the kernel names nobody, the test
    /// stands in for it.
    fn named_as(unit: &'static str, uid: u32) -> pai_bus::Namer {
        Box::new(move |kernel: Option<&pai_bus::caller::Caller>| {
            let this = if cfg!(target_os = "linux") {
                kernel.is_some_and(|kernel| kernel.pid == std::process::id())
            } else {
                kernel.is_none()
            };
            this.then(|| pai_bus::caller::Caller {
                pid: std::process::id(),
                uid,
                unit: Some(unit.to_owned()),
            })
        })
    }

    /// A yes said for 1 s by this test on a bus of its own, heard by the
    /// follower `follow` makes there: whether it took the yes, and how many
    /// messages it refused.
    fn yes_heard(name: &str, follow: impl FnOnce(&pai_bus::Bus) -> ConsentFollow) -> (bool, u64) {
        let root = std::env::temp_dir().join(format!("cw-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bus = pai_bus::Bus::new(&root).unwrap();
        let follow = follow(&bus);
        let mut out = bus
            .publisher_declared(ConsentState::TOPIC, &ConsentState::declaration(), "voice")
            .unwrap();
        out.stamp_monotonic_clock();
        let state = ConsentState {
            face_expressions: yes("app", 1),
            ..ConsentState::default()
        };
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(1) && !follow.allowed(consent::FACE_EXPRESSIONS)
        {
            out.publish_json(pai_bus::monotonic_us(), &state).unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        // The follower brings its count up to date as it waits.
        std::thread::sleep(ConsentFollow::WAIT + Duration::from_millis(50));
        let heard = (follow.allowed(consent::FACE_EXPRESSIONS), follow.refused());
        drop(follow);
        let _ = std::fs::remove_dir_all(root);
        heard
    }

    /// The writer check (`ConsentState::WRITERS`): a yes is taken from
    /// `pai-voice.service` run as root alone. `pai-skills.service` as `pai`
    /// (any part a group member runs), root in another unit, and the voice's
    /// unit as another user are refused and counted, and no yes is heard.
    #[test]
    fn a_yes_is_taken_from_the_voices_service_as_root_alone() {
        for (unit, uid, taken) in [
            ("pai-voice.service", 0, true),
            ("pai-skills.service", 999, false),
            ("pai-seen.service", 0, false),
            ("pai-voice.service", 999, false),
        ] {
            let (heard, refused) = yes_heard(&format!("{}{uid}", &unit[4..8]), |bus| {
                ConsentFollow::hear(
                    bus.subscribe_from_naming(
                        ConsentState::TOPIC,
                        "test",
                        ConsentState::TYPE,
                        ConsentState::WRITERS,
                        named_as(unit, uid),
                    )
                    .unwrap(),
                )
                .unwrap()
            });
            assert_eq!(heard, taken, "{unit} as uid {uid}");
            if !taken {
                assert!(refused > 0, "{unit} as uid {uid}: none refused");
            }
        }
    }

    /// The product's follower, as `ConsentFollow::start` makes it outside
    /// the virtual lamp's container and as `subscribe`'s is heard, takes no
    /// yes from this test's process, which is no `pai-voice.service`: on
    /// Linux the kernel names it and it is refused; off Linux nobody is
    /// named and nothing is taken.
    #[test]
    fn the_products_follower_takes_no_yes_from_anyone_else() {
        assert_eq!(
            ConsentFollow::container_uid(),
            None,
            "run without LAMPOS_CONTAINER=1"
        );
        for (name, start) in [("prod", false), ("start", true)] {
            let (heard, refused) = yes_heard(name, |bus| {
                if start {
                    ConsentFollow::start(bus, "test").unwrap()
                } else {
                    ConsentFollow::hear(ConsentFollow::subscribe(bus, "test").unwrap()).unwrap()
                }
            });
            assert!(!heard, "{name}: a yes taken from this test");
            if cfg!(target_os = "linux") {
                assert!(refused > 0, "{name}: none refused");
            }
        }
    }

    /// In the virtual lamp's container a follower takes the topic from a
    /// sender run as its own user, and from no other.
    #[test]
    fn a_container_follower_takes_its_own_users_senders_alone() {
        use std::os::unix::fs::MetadataExt;
        let Ok(own) = std::fs::metadata("/proc/self").map(|own| own.uid()) else {
            return; // No /proc (off Linux): the kernel names no sender here.
        };
        for (uid, taken) in [(own, true), (own.wrapping_add(1), false)] {
            let root = std::env::temp_dir().join(format!("cu-{uid}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let bus = pai_bus::Bus::new(&root).unwrap();
            let follow = ConsentFollow::follow(
                Some(
                    bus.subscribe_passing_callers(ConsentState::TOPIC, "test")
                        .unwrap(),
                ),
                Some(uid),
                None,
                ConsentFollow::AGAIN_FIRST,
            )
            .unwrap();
            let mut out = bus
                .publisher_declared(ConsentState::TOPIC, &ConsentState::declaration(), "voice")
                .unwrap();
            let state = ConsentState {
                room_sounds: yes("voice", 1),
                ..ConsentState::default()
            };
            let began = Instant::now();
            while began.elapsed() < Duration::from_secs(1) && !follow.allowed(consent::ROOM_SOUNDS)
            {
                out.publish_json(pai_bus::monotonic_us(), &state).unwrap();
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(follow.allowed(consent::ROOM_SOUNDS), taken, "uid {uid}");
            drop(follow);
            let _ = std::fs::remove_dir_all(root);
        }
    }

    /// Heard on the bus: a thread follows the topic from the subscriber it
    /// is given, and ends once every clone is dropped.
    #[test]
    fn a_follower_hears_the_topic_on_its_own_thread() {
        let root = std::env::temp_dir().join(format!("consent-follow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bus = pai_bus::Bus::new(&root)
            .unwrap()
            .boot_id(Some("consent-test"));
        let follow = ConsentFollow::hear(
            bus.subscribe_typed(ConsentState::TOPIC, "test", ConsentState::TYPE)
                .unwrap(),
        )
        .unwrap();
        let mut out = bus
            .publisher_declared(ConsentState::TOPIC, &ConsentState::declaration(), "voice")
            .unwrap();
        out.stamp_monotonic_clock();
        let state = ConsentState {
            seen_activity: yes("app", 3),
            ..ConsentState::default()
        };
        let began = Instant::now();
        while !follow.allowed(consent::SEEN_ACTIVITY) {
            out.publish_json(pai_bus::monotonic_us(), &state).unwrap();
            assert!(began.elapsed() < Duration::from_secs(5), "never heard");
            std::thread::sleep(Duration::from_millis(10));
        }
        out.publish_json(pai_bus::monotonic_us(), &ConsentState::default())
            .unwrap();
        let began = Instant::now();
        while follow.allowed(consent::SEEN_ACTIVITY) {
            assert!(began.elapsed() < Duration::from_secs(1), "a no not heard");
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(follow);
        let _ = std::fs::remove_dir_all(root);
    }

    /// A stand-in for a subscriber: the bus's own while `broken` is unset,
    /// then a receive error at each call.
    struct Breaks {
        inner: Option<Subscriber>,
        broken: Arc<std::sync::atomic::AtomicBool>,
    }

    impl Breaks {
        fn broken() -> Self {
            Self {
                inner: None,
                broken: Arc::new(true.into()),
            }
        }
    }

    impl Hears for Breaks {
        fn next(&mut self, wait: Duration) -> io::Result<Option<(Message, Option<Caller>)>> {
            match &mut self.inner {
                Some(inner) if !self.broken.load(Ordering::Relaxed) => inner.recv_from(wait),
                _ => Err(io::Error::other("broken")),
            }
        }

        fn refused(&self) -> u64 {
            self.inner.as_ref().map_or(0, Subscriber::refused)
        }

        fn now(&self) -> Now<'_> {
            self.inner.as_ref().map_or(
                Now {
                    unix_ms: 0,
                    monotonic_us: 0,
                    boot_id: None,
                },
                Subscriber::now,
            )
        }
    }

    /// A topic that can't be read any more: the yes, good for 3 s more, is
    /// no at once, and the topic is subscribed to again and followed.
    #[test]
    fn a_follower_that_cant_read_the_topic_says_no_at_once_and_subscribes_again() {
        let root = std::env::temp_dir().join(format!("consent-break-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bus = pai_bus::Bus::new(&root)
            .unwrap()
            .boot_id(Some("consent-test"));
        let subscribe = |bus: &pai_bus::Bus, name: &str| {
            bus.subscribe_typed(ConsentState::TOPIC, name, ConsentState::TYPE)
        };
        let broken = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let tries = Arc::new(AtomicU64::new(0));
        let again = {
            let (bus, tries) = (bus.clone(), Arc::clone(&tries));
            move || -> io::Result<Breaks> {
                let n = tries.fetch_add(1, Ordering::Relaxed) + 1;
                Ok(Breaks {
                    inner: Some(subscribe(&bus, &format!("again{n}"))?),
                    broken: Arc::new(false.into()),
                })
            }
        };
        let follow = ConsentFollow::follow(
            Some(Breaks {
                inner: Some(subscribe(&bus, "test").unwrap()),
                broken: Arc::clone(&broken),
            }),
            None,
            Some(Box::new(again)),
            Duration::from_millis(300),
        )
        .unwrap();
        let mut out = bus
            .publisher_declared(ConsentState::TOPIC, &ConsentState::declaration(), "voice")
            .unwrap();
        out.stamp_monotonic_clock();
        let state = ConsentState {
            face_expressions: yes("app", 1),
            ..ConsentState::default()
        };
        let began = Instant::now();
        while !follow.allowed(consent::FACE_EXPRESSIONS) {
            out.publish_json(pai_bus::monotonic_us(), &state).unwrap();
            assert!(began.elapsed() < Duration::from_secs(5), "never heard");
            std::thread::sleep(Duration::from_millis(10));
        }
        broken.store(true, Ordering::Relaxed);
        let began = Instant::now();
        while follow.allowed(consent::FACE_EXPRESSIONS) {
            assert!(
                began.elapsed() < Duration::from_secs(1),
                "a yes kept after the topic can't be read"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let began = Instant::now();
        while !follow.allowed(consent::FACE_EXPRESSIONS) {
            out.publish_json(pai_bus::monotonic_us(), &state).unwrap();
            assert!(
                began.elapsed() < Duration::from_secs(5),
                "not subscribed to again"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(tries.load(Ordering::Relaxed), 1);
        drop(follow);
        let _ = std::fs::remove_dir_all(root);
    }

    /// A subscription that breaks at once, each time it is made, is tried
    /// after 50 ms, then 100, 200, 400: four times in the first second, not
    /// every 50 ms.
    #[test]
    fn a_subscription_that_breaks_at_once_is_tried_ever_more_slowly() {
        let tries = Arc::new(AtomicU64::new(0));
        let again = {
            let tries = Arc::clone(&tries);
            move || -> io::Result<Breaks> {
                tries.fetch_add(1, Ordering::Relaxed);
                Ok(Breaks::broken())
            }
        };
        let follow = ConsentFollow::follow(
            Some(Breaks::broken()),
            None,
            Some(Box::new(again)),
            Duration::from_millis(50),
        )
        .unwrap();
        std::thread::sleep(Duration::from_secs(1));
        let tried = tries.load(Ordering::Relaxed);
        assert!(!follow.allowed(consent::FACE_EXPRESSIONS));
        drop(follow);
        assert!((2..=5).contains(&tried), "{tried} tries in 1 s");
    }

    /// A topic that can't be subscribed to as the part starts: the follower
    /// starts all the same, every yes no, and subscribes once it can.
    #[test]
    fn a_follower_that_cant_subscribe_at_start_says_no_and_tries_again() {
        let root = std::env::temp_dir().join(format!("consent-late-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&root);
        // A file where the bus's folder would be: nothing can be subscribed to.
        std::fs::write(&root, b"").unwrap();
        let bus = pai_bus::Bus::new(&root).unwrap();
        let follow = ConsentFollow::start(&bus, "test").expect("started, every yes no");
        assert!(!follow.allowed(consent::FACE_EXPRESSIONS));
        std::fs::remove_file(&root).unwrap();
        fn subscribed(folder: &Path) -> bool {
            std::fs::read_dir(folder).is_ok_and(|entries| {
                entries.flatten().any(|entry| {
                    entry.file_name().to_string_lossy().starts_with("test.")
                        || subscribed(&entry.path())
                })
            })
        }
        let began = Instant::now();
        while !subscribed(&root) {
            assert!(
                began.elapsed() < Duration::from_secs(5),
                "not subscribed to again"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(began.elapsed() >= ConsentFollow::AGAIN_FIRST / 2);
        drop(follow);
        let _ = std::fs::remove_dir_all(root);
    }

    /// The product's follower as `ConsentFollow::start` makes it, the
    /// kernel's naming of this test's own sender as `pai-voice.service` run
    /// as root in its place (`named_as`): subscribed now, and again by the
    /// same rule if that fails or breaks.
    fn products_follower(bus: &pai_bus::Bus) -> ConsentFollow {
        let make = {
            let bus = bus.clone();
            move || {
                bus.subscribe_from_naming(
                    ConsentState::TOPIC,
                    "seen_consent",
                    ConsentState::TYPE,
                    ConsentState::WRITERS,
                    named_as("pai-voice.service", 0),
                )
            }
        };
        let first = make.clone()().ok();
        ConsentFollow::follow(
            first,
            None,
            Some(Box::new(make)),
            ConsentFollow::AGAIN_FIRST,
        )
        .unwrap()
    }

    /// The voice's writer as `consent_out.rs`'s `Out` makes it: declared,
    /// stamped on this boot's monotonic clock.
    fn voices_writer(bus: &pai_bus::Bus) -> pai_bus::Publisher {
        let mut out = bus
            .publisher_declared(ConsentState::TOPIC, &ConsentState::declaration(), "voice")
            .unwrap();
        out.stamp_monotonic_clock();
        out
    }

    /// `state` said as the voice says a change (`consent_out.rs`'s `run`:
    /// three times 10 ms apart, then once a second) until `follow` holds
    /// `want` for seen activity, at most `most`: how long it took, or none.
    fn said_until(
        out: &mut pai_bus::Publisher,
        state: &ConsentState,
        follow: &ConsentFollow,
        want: bool,
        most: Duration,
    ) -> Option<Duration> {
        let began = Instant::now();
        let mut said = 0u32;
        let mut due = began;
        while began.elapsed() < most {
            if Instant::now() >= due {
                out.publish_json(pai_bus::monotonic_us(), state).unwrap();
                said += 1;
                due = Instant::now()
                    + if said < 3 {
                        Duration::from_millis(10)
                    } else {
                        ConsentState::EVERY
                    };
            }
            if follow.allowed(consent::SEEN_ACTIVITY) == want {
                return Some(began.elapsed());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    const RUNS: usize = 20;
    const WITHIN: Duration = Duration::from_secs(2);

    fn seen(on: bool) -> ConsentState {
        ConsentState {
            seen_activity: if on {
                yes("voice", 7)
            } else {
                Consent::default()
            },
            ..ConsentState::default()
        }
    }

    fn fresh_bus(case: &str, run: usize) -> (std::path::PathBuf, pai_bus::Bus) {
        let root = std::env::temp_dir().join(format!("cr-{case}{run}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bus = pai_bus::Bus::new(&root).unwrap();
        (root, bus)
    }

    /// Races hide: each order RUNS times (50 each when written, on Linux and the Mac: all taken), on a bus of its own each time with
    /// no `consent/state` declared yet (as the kit's switch leaves it, and as
    /// a lamp's boot does). The follower starts first, then the voice's
    /// writer declares the topic and says a yes: taken within 2 s every time.
    #[test]
    fn a_follower_that_starts_before_the_voice_declares_takes_its_yes() {
        let mut missed = Vec::new();
        for run in 0..RUNS {
            let (root, bus) = fresh_bus("f", run);
            let follow = products_follower(&bus);
            std::thread::sleep(Duration::from_millis(run as u64 % 7 * 5));
            let mut out = voices_writer(&bus);
            if said_until(&mut out, &seen(true), &follow, true, WITHIN).is_none() {
                missed.push(run);
            }
            drop(follow);
            let _ = std::fs::remove_dir_all(root);
        }
        assert!(
            missed.is_empty(),
            "missed in {} of {RUNS}: {missed:?}",
            missed.len()
        );
    }

    /// The other order: the voice declares and says its yes, then the
    /// follower starts, as the voice keeps saying it once a second.
    #[test]
    fn a_follower_that_starts_after_the_voice_takes_its_yes() {
        let mut missed = Vec::new();
        for run in 0..RUNS {
            let (root, bus) = fresh_bus("w", run);
            let mut out = voices_writer(&bus);
            for _ in 0..3 {
                out.publish_json(pai_bus::monotonic_us(), &seen(true))
                    .unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
            std::thread::sleep(Duration::from_millis(run as u64 % 7 * 5));
            let follow = products_follower(&bus);
            if said_until(&mut out, &seen(true), &follow, true, WITHIN).is_none() {
                missed.push(run);
            }
            drop(follow);
            let _ = std::fs::remove_dir_all(root);
        }
        assert!(
            missed.is_empty(),
            "missed in {} of {RUNS}: {missed:?}",
            missed.len()
        );
    }

    /// The voice restarting: its writer gone and a new one (a new boot
    /// token, the same source) saying a no, then a yes: each taken within
    /// 2 s, by a follower that heard the first writer's yes.
    #[test]
    fn a_follower_takes_a_restarted_voices_no_and_yes() {
        let mut missed = Vec::new();
        for run in 0..RUNS {
            let (root, bus) = fresh_bus("r", run);
            let follow = products_follower(&bus);
            let mut first = voices_writer(&bus);
            let heard = said_until(&mut first, &seen(true), &follow, true, WITHIN).is_some();
            drop(first);
            let mut second = voices_writer(&bus);
            let no = said_until(&mut second, &seen(false), &follow, false, WITHIN).is_some();
            let yes = said_until(&mut second, &seen(true), &follow, true, WITHIN).is_some();
            if !(heard && no && yes) {
                missed.push((run, heard, no, yes));
            }
            drop(follow);
            let _ = std::fs::remove_dir_all(root);
        }
        assert!(
            missed.is_empty(),
            "missed in {} of {RUNS}: {missed:?}",
            missed.len()
        );
    }

    /// The product's follower ([`products_follower`]'s), its subscriptions
    /// counted.
    fn counted_follower(
        bus: &pai_bus::Bus,
        made: Arc<std::sync::atomic::AtomicUsize>,
    ) -> ConsentFollow {
        let make = {
            let bus = bus.clone();
            move || {
                made.fetch_add(1, Ordering::Relaxed);
                bus.subscribe_from_naming(
                    ConsentState::TOPIC,
                    "seen_consent",
                    ConsentState::TYPE,
                    ConsentState::WRITERS,
                    named_as("pai-voice.service", 0),
                )
            }
        };
        let first = make.clone()().ok();
        ConsentFollow::follow(
            first,
            None,
            Some(Box::new(make)),
            ConsentFollow::AGAIN_FIRST,
        )
        .unwrap()
    }

    /// A subscriber that hears nothing once `deaf` is set, as one whose
    /// socket is gone from where the voice sends (19 Dec, lamp-9e5f: a
    /// reader that took no message for a whole block, with nothing said).
    struct Deafens {
        inner: Subscriber,
        deaf: Arc<std::sync::atomic::AtomicBool>,
    }

    impl Hears for Deafens {
        fn next(&mut self, wait: Duration) -> io::Result<Option<(Message, Option<Caller>)>> {
            if self.deaf.load(Ordering::Relaxed) {
                std::thread::sleep(wait);
                return Ok(None);
            }
            self.inner.recv_from(wait)
        }

        fn refused(&self) -> u64 {
            self.inner.refused()
        }

        fn now(&self) -> Now<'_> {
            self.inner.now()
        }
    }

    /// A subscription lost under a follower says nothing. The follower
    /// hears nothing for `SILENT_FIRST`, subscribes again by the product's
    /// rule (the voice's writer alone), and takes the voice's next message:
    /// within 5 s of the loss, subscribing once more and no more.
    #[test]
    fn a_follower_whose_subscription_goes_deaf_subscribes_again_within_5_s() {
        let (root, bus) = fresh_bus("deaf", 0);
        let made = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let deaf = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let make = {
            let (bus, made, deaf) = (bus.clone(), made.clone(), deaf.clone());
            move || {
                // Only the first subscription goes deaf; the ones made again hear.
                let first = made.fetch_add(1, Ordering::Relaxed) == 0;
                bus.subscribe_from_naming(
                    ConsentState::TOPIC,
                    "seen_consent",
                    ConsentState::TYPE,
                    ConsentState::WRITERS,
                    named_as("pai-voice.service", 0),
                )
                .map(|inner| Deafens {
                    inner,
                    deaf: if first {
                        deaf.clone()
                    } else {
                        Arc::new(false.into())
                    },
                })
            }
        };
        let first = make.clone()().ok();
        let follow = ConsentFollow::follow(
            first,
            None,
            Some(Box::new(make)),
            ConsentFollow::AGAIN_FIRST,
        )
        .unwrap();
        let mut out = voices_writer(&bus);
        assert!(
            said_until(&mut out, &seen(true), &follow, true, WITHIN).is_some(),
            "the first yes not taken"
        );
        deaf.store(true, Ordering::Relaxed);
        // A receive under way when it went deaf ends first (it could still
        // take a message): only then is the change said.
        std::thread::sleep(ConsentFollow::WAIT + Duration::from_millis(100));
        // A change it can only take on a new subscription: face expressions too.
        let both = ConsentState {
            face_expressions: yes("voice", 8),
            ..seen(true)
        };
        let began = Instant::now();
        let mut said = 0u32;
        let mut due = began;
        while !follow.allowed(consent::FACE_EXPRESSIONS) && began.elapsed() < Duration::from_secs(5)
        {
            if Instant::now() >= due {
                out.publish_json(pai_bus::monotonic_us(), &both).unwrap();
                said += 1;
                due = Instant::now()
                    + if said < 3 {
                        Duration::from_millis(10)
                    } else {
                        ConsentState::EVERY
                    };
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            follow.allowed(consent::FACE_EXPRESSIONS),
            "not heard again within 5 s of the subscription going deaf"
        );
        assert_eq!(
            made.load(Ordering::Relaxed),
            2,
            "subscribed once more, no more"
        );
        drop(follow);
        let _ = std::fs::remove_dir_all(root);
    }

    /// A voice gone quiet is no spin: over 10 s of silence the follower
    /// subscribes again at 3 s and then 6 s later (each silence twice the
    /// one before), every yes no throughout once the last message ran out.
    #[test]
    fn a_follower_whose_voice_is_quiet_for_10_s_does_not_spin() {
        let (root, bus) = fresh_bus("quiet", 0);
        let made = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let follow = counted_follower(&bus, made.clone());
        let mut out = voices_writer(&bus);
        assert!(
            said_until(&mut out, &seen(true), &follow, true, WITHIN).is_some(),
            "the first yes not taken"
        );
        drop(out);
        let began = Instant::now();
        let mut no_by = None;
        while began.elapsed() < Duration::from_secs(10) {
            if no_by.is_none() && !follow.allowed(consent::SEEN_ACTIVITY) {
                no_by = Some(began.elapsed());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let again = made.load(Ordering::Relaxed) - 1;
        assert!(
            (1..=3).contains(&again),
            "{again} subscriptions made again over 10 s of silence (3 s, then 6 s later)"
        );
        assert!(
            no_by.is_some_and(|by| by <= ConsentState::LASTS + Duration::from_millis(500)),
            "the yes outlived its last message: {no_by:?}"
        );
        drop(follow);
        let _ = std::fs::remove_dir_all(root);
    }
}
