//! Who the eyes know at the lamp now, as the eyes push it to this
//! process on their who socket (`{"known_subscribe":true}`,
//! [`pai_msgs::known::KNOWN_SUBSCRIBE`]): one thread of this process keeps
//! the subscription and every reader reads what it last heard (#10152: the
//! PM's ruling, "`known` does not become a topic. A name does not go in
//! front of every reader. It becomes an ask on the who service"). It
//! replaces the eyes' `known` file and its siblings in `/run/pai-eyes`,
//! which every reader opened as it went: no reader asks, waits or opens
//! anything, and the eyes send each change at the turn of their loop that
//! made it, as the file was written then, so the voice hears it as soon as
//! the file showed it.
//!
//! What a reader is given keeps each part's age as the files kept their
//! modified times: the eyes send each part's age, and it is timed here from
//! when the answer came, so every reader keeps its own bounds as before
//! ([`pai_msgs::known::FRESH`] for the name, the 8 s of
//! `known_faces::known_lately`). The eyes send the answer again at least
//! every [`pai_msgs::known::SUBSCRIBE_HEARTBEAT`]; nothing for
//! [`pai_msgs::known::SUBSCRIBE_SILENT`], the connection closed, eyes that
//! can't be reached (stopped, crashed, restarting), a refusal, or eyes too
//! old to know the subscription are nobody known at once, never the last
//! name heard, and the thread subscribes again, waiting longer each time up
//! to [`RESUBSCRIBE_MOST`]. The journal says each change of that, and once
//! a minute how late the changes were heard, numbers only.
//!
//! The subscription is keyed by the eyes' socket
//! ([`crate::known_faces::known_of`] starts this process's one thread for
//! it). Tests put what the eyes would say under their own key ([`put`]) and
//! start no thread.
use pai_msgs::known::{FRESH, KnownAnswer, SUBSCRIBE_SILENT};
use std::{
    io::{BufRead, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};

/// The first wait before subscribing again, doubled each time it fails, up
/// to [`RESUBSCRIBE_MOST`]; an answer sets it back.
pub const RESUBSCRIBE_FIRST: Duration = Duration::from_millis(100);
/// The longest wait before subscribing again.
pub const RESUBSCRIBE_MOST: Duration = Duration::from_secs(2);

/// The most sockets one process keeps a subscription for: the lamp has
/// one; a test process, none.
const MOST_SOCKETS: usize = 4;

/// How long the first [`watch`] of a socket waits for the eyes' first
/// answer, once for the process, as it starts: a reader at the start (the
/// first route's thread, the one at the lamp as it starts) finds who is
/// there, as it found the file. Eyes not there answer at once (nobody);
/// eyes past it leave nobody known until they answer.
pub const FIRST_WITHIN: Duration = Duration::from_millis(300);

/// The longest line read from the eyes: an answer is well under it.
const MOST_ANSWER_BYTES: u64 = 16 * 1024;

/// One person the eyes named, timed on this process's clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub name: String,
    /// Their memory id (`PAI_MEMORY_STABLE_ID=on` in the eyes).
    pub id: Option<String>,
    /// Their face's passing id (`f3`) while speaking is judged.
    pub face: Option<String>,
    /// When the eyes last wrote or renewed it: the answer's arrival less
    /// the age they gave.
    pub written: Instant,
    /// The same on the wall clock, taken as the answer came, for a reader
    /// that compares it with one (the boot a face was named under).
    pub written_wall: SystemTime,
}

impl Named {
    /// How long ago the eyes wrote or renewed it, at `now`.
    pub fn age(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.written)
    }

    /// Written within [`FRESH`] of `now`.
    pub fn fresh(&self, now: Instant) -> bool {
        self.age(now) < FRESH
    }

    fn of(
        name: String,
        id: Option<String>,
        face: Option<String>,
        age_ms: u64,
        (at, wall): (Instant, SystemTime),
    ) -> Option<Self> {
        let age = Duration::from_millis(age_ms);
        Some(Self {
            name,
            id,
            face,
            written: at.checked_sub(age)?,
            written_wall: wall.checked_sub(age)?,
        })
    }

    /// For tests: `name` written now.
    #[cfg(test)]
    pub(crate) fn now(name: &str, id: Option<&str>, face: Option<&str>) -> Self {
        Self {
            name: name.to_owned(),
            id: id.map(str::to_owned),
            face: face.map(str::to_owned),
            written: Instant::now(),
            written_wall: SystemTime::now(),
        }
    }
}

/// What the eyes last said of who is known at the lamp, as this process
/// heard it. The default is nobody known and no answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// The one known (the old `known` file), `None` for nobody.
    pub named: Option<Named>,
    /// Their name is kept by a hold, not matched (`PAI_FACE_STICKY`; the
    /// old `known-held` mark), as of the answer.
    pub held: bool,
    /// The one known held unsure (#5738; the old `known-unsure`): the name
    /// is moved here and [`Self::named`] is `None`.
    pub unsure: Option<Named>,
    /// The required-face v2 record and when the eyes wrote it.
    pub v2: Option<(pai_msgs::required_face::KnownObservation, Instant)>,
    /// The eyes' count of changes of who said yes to being named; `None`
    /// with no answer.
    pub names_rev: Option<u64>,
    /// When who is known last changed, on the host's monotonic clock, as
    /// the eyes said (for how late a change was heard).
    pub changed_us: Option<u64>,
    /// When the answer came; `None`, none has.
    pub heard: Option<Instant>,
}

impl Known {
    /// The eyes' answer, heard at `at`. A part whose age would put it
    /// before this process's clock began is left out.
    pub fn from_answer(answer: KnownAnswer, at: Instant) -> Self {
        let clocks = (at, SystemTime::now());
        let named = match (answer.name, answer.age_ms) {
            (Some(name), Some(age_ms)) => Named::of(name, answer.id, answer.face, age_ms, clocks),
            _ => None,
        };
        Self {
            named,
            held: answer.held,
            unsure: answer.unsure.and_then(|unsure| {
                Named::of(unsure.name, unsure.id, unsure.face, unsure.age_ms, clocks)
            }),
            v2: answer.v2.and_then(|v2| {
                Some((
                    v2.observation,
                    at.checked_sub(Duration::from_millis(v2.age_ms))?,
                ))
            }),
            names_rev: Some(answer.names_rev),
            changed_us: answer.changed_us,
            heard: Some(at),
        }
    }

    /// Whether the eyes' held mark is fresh: answered held, within
    /// [`FRESH`] of `now`.
    pub fn held_fresh(&self, now: Instant) -> bool {
        self.held
            && self
                .heard
                .is_some_and(|heard| now.saturating_duration_since(heard) < FRESH)
    }

    /// The one held unsure, while fresh at `now` (the old `known-unsure`
    /// mark's bound).
    pub fn unsure_fresh(&self, now: Instant) -> Option<&Named> {
        self.unsure.as_ref().filter(|unsure| unsure.fresh(now))
    }
}

/// One socket's last answer, whether its first answer (or its want) has
/// come, and whether this process's thread subscribes for it (a test's
/// [`put`] fills one with none).
#[derive(Debug, Default)]
struct Asks {
    known: Mutex<Known>,
    asked: std::sync::atomic::AtomicBool,
    watched: bool,
}

type Slot = Arc<Asks>;

/// Each socket's last answer, by its key ([`crate::known_faces::known_of`]).
static SLOTS: Mutex<Vec<(PathBuf, Slot)>> = Mutex::new(Vec::new());

/// What the eyes last said under `key`: nobody known, with no answer, when
/// nothing has been heard (no ask for it in this process, or none
/// answered yet).
pub fn now(key: &Path) -> Known {
    SLOTS
        .lock()
        .ok()
        .and_then(|slots| {
            slots
                .iter()
                .find(|(at, _)| at == key)
                .map(|(_, slot)| Arc::clone(slot))
        })
        .and_then(|slot| slot.known.lock().ok().map(|known| known.clone()))
        .unwrap_or_default()
}

/// Subscribes to the eyes at `socket`, from now on, on this process's one
/// thread for it: once for the process, whatever calls it, the first call
/// waiting up to [`FIRST_WITHIN`] for the first answer. A relative path, or
/// past [`MOST_SOCKETS`], subscribes to nothing. In this crate's own tests
/// nothing is subscribed unless [`watch_for_test`] says so: they put what
/// the eyes would say ([`put`]).
pub fn watch(socket: &Path) {
    #[cfg(test)]
    if !WATCH_IN_TESTS.with(std::cell::Cell::get) {
        return;
    }
    if !socket.is_absolute() {
        return;
    }
    let Ok(mut slots) = SLOTS.lock() else {
        return;
    };
    let watched = slots.iter().filter(|(_, slot)| slot.watched).count();
    if slots.iter().any(|(at, _)| at == socket) || watched >= MOST_SOCKETS {
        return;
    }
    let slot: Slot = Arc::new(Asks {
        watched: true,
        ..Asks::default()
    });
    slots.push((socket.to_owned(), Arc::clone(&slot)));
    drop(slots);
    let subscribing = socket.to_owned();
    let first = Arc::clone(&slot);
    let started = std::thread::Builder::new()
        .name("pai-voice eyes known".to_owned())
        .spawn(move || subscribe(&subscribing, &first, SUBSCRIBE_SILENT));
    if let Err(error) = started {
        eprintln!(
            "pai-voice: the eyes' known person can't be subscribed to: {error}: nobody is known"
        );
        return;
    }
    let until = Instant::now() + FIRST_WITHIN;
    while !slot.asked.load(std::sync::atomic::Ordering::Acquire) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// How a subscription went: an answer, or why none.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    Answer(Box<KnownAnswer>),
    /// The socket is not there or nobody listens: the eyes are stopped,
    /// crashed or restarting.
    Unreached,
    /// Subscribed, then nothing for [`SUBSCRIBE_SILENT`], or the eyes
    /// closed the connection (they stopped, or dropped this reader).
    Silent,
    /// An error line (a refusal, busy, or eyes too old to know the
    /// subscription) or anything that is no answer.
    Refused,
}

impl Asked {
    /// A word for the journal, never a name.
    fn said(&self) -> &'static str {
        match self {
            Self::Answer(_) => "answering",
            Self::Unreached => "not reached",
            Self::Silent => "silent or closed",
            Self::Refused => "refusing the subscription or too old to know it",
        }
    }
}

/// What one answer, or its want, leaves under the slot: an answer replaces
/// what was there; anything else is nobody known.
fn heard(slot: &Slot, asked: &Asked, at: Instant) {
    if let Ok(mut known) = slot.known.lock() {
        match asked {
            Asked::Answer(answer) => *known = Known::from_answer(answer.as_ref().clone(), at),
            Asked::Unreached | Asked::Silent | Asked::Refused => *known = Known::default(),
        }
    }
    slot.asked.store(true, std::sync::atomic::Ordering::Release);
}

/// How late this process heard the eyes' changes of who is known, for the
/// journal once a minute: numbers only.
#[derive(Debug, Default)]
struct Lags {
    us: Vec<u64>,
    since: Option<Instant>,
}

impl Lags {
    /// A change heard `lag_us` after the eyes made it.
    fn heard(&mut self, lag_us: u64) {
        if self.us.len() < 1_000 {
            self.us.push(lag_us);
        }
    }

    /// The minute's line, once a minute while any change was heard.
    fn minute(&mut self, now: Instant) -> Option<String> {
        let since = *self.since.get_or_insert(now);
        if now.saturating_duration_since(since) < Duration::from_secs(60) {
            return None;
        }
        self.since = Some(now);
        if self.us.is_empty() {
            return None;
        }
        let mut us = std::mem::take(&mut self.us);
        us.sort_unstable();
        Some(format!(
            "pai-voice: the eyes' changes of who is known heard in the last minute: {}, after p50 {} ms, most {} ms",
            us.len(),
            us[us.len() / 2] / 1_000,
            us[us.len() - 1] / 1_000
        ))
    }
}

/// The one thread: subscribes, reads each answer as it comes into the
/// slot, and on any want of one reads nobody and subscribes again.
fn subscribe(socket: &Path, slot: &Slot, silent: Duration) {
    let mut last: Option<&'static str> = None;
    let mut subscriptions: u64 = 0;
    let mut wait = RESUBSCRIBE_FIRST;
    let mut lags = Lags::default();
    loop {
        subscriptions += 1;
        let mut answered = false;
        let ended = read_subscription(socket, silent, |asked| {
            let at = Instant::now();
            if let Asked::Answer(answer) = &asked {
                // A change after the first answer: how late it came.
                let before = slot.known.lock().ok().and_then(|known| known.changed_us);
                if answered
                    && let (Some(changed), Some(before)) = (answer.changed_us, before)
                    && changed != before
                {
                    lags.heard(pai_ipc::monotonic_us().saturating_sub(changed));
                }
                answered = true;
            }
            heard(slot, &asked, at);
            say_change(&mut last, &asked, subscriptions);
            if let Some(line) = lags.minute(at) {
                eprintln!("{line}");
            }
        });
        heard(slot, &ended, Instant::now());
        say_change(&mut last, &ended, subscriptions);
        if answered {
            wait = RESUBSCRIBE_FIRST;
        }
        std::thread::sleep(wait);
        wait = wait.saturating_mul(2).min(RESUBSCRIBE_MOST);
    }
}

/// Each change of how the eyes answer, said once: no name, ever.
fn say_change(last: &mut Option<&'static str>, asked: &Asked, subscriptions: u64) {
    let said = asked.said();
    if *last != Some(said) {
        eprintln!(
            "pai-voice: the eyes' who socket is {said} for who is known (subscription {subscriptions}){}",
            match asked {
                Asked::Answer(_) => "",
                _ => ": nobody is known",
            }
        );
        *last = Some(said);
    }
}

/// One subscription: each answer to `each` as it comes, until the eyes
/// close it, stay silent past `silent`, or send no answer; how it ended.
fn read_subscription(socket: &Path, silent: Duration, mut each: impl FnMut(Asked)) -> Asked {
    let Ok(mut stream) = std::os::unix::net::UnixStream::connect(socket) else {
        return Asked::Unreached;
    };
    if stream.set_write_timeout(Some(silent)).is_err()
        || stream.set_read_timeout(Some(silent)).is_err()
        || stream
            .write_all(format!("{}\n", pai_msgs::known::KNOWN_SUBSCRIBE).as_bytes())
            .is_err()
    {
        return Asked::Unreached;
    }
    let mut reader = std::io::BufReader::new(stream);
    loop {
        let mut line = Vec::new();
        match std::io::Read::take(&mut reader, MOST_ANSWER_BYTES).read_until(b'\n', &mut line) {
            Ok(0) => return Asked::Silent,
            Ok(_) if line.last() == Some(&b'\n') => {
                let answer = std::str::from_utf8(&line)
                    .ok()
                    .and_then(pai_msgs::known::known_answer);
                match answer {
                    Some(answer) => each(Asked::Answer(Box::new(answer))),
                    None => return Asked::Refused,
                }
            }
            Ok(_) => return Asked::Refused,
            Err(_) => return Asked::Silent,
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Whether this thread's test asks real eyes ([`watch_for_test`]).
    static WATCH_IN_TESTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// For a test of the asks themselves: [`watch`] asks the eyes at `socket`
/// from this thread.
#[cfg(test)]
pub(crate) fn watch_for_test(socket: &Path) {
    WATCH_IN_TESTS.with(|on| on.set(true));
    watch(socket);
    WATCH_IN_TESTS.with(|on| on.set(false));
}

/// For tests: what the eyes would say under `key`, as if just heard.
#[cfg(test)]
pub(crate) fn put(key: &Path, known: Known) {
    let mut slots = SLOTS.lock().unwrap();
    match slots.iter().find(|(at, _)| at == key) {
        Some((_, slot)) => *slot.known.lock().unwrap() = known,
        None => slots.push((
            key.to_owned(),
            Arc::new(Asks {
                known: Mutex::new(known),
                asked: std::sync::atomic::AtomicBool::new(true),
                watched: false,
            }),
        )),
    }
}

/// For tests: `change` made to what the eyes would say under `key`.
#[cfg(test)]
pub(crate) fn change(key: &Path, change: impl FnOnce(&mut Known)) {
    let mut known = now(key);
    if known.heard.is_none() {
        known.heard = Some(Instant::now());
        known.names_rev = Some(0);
    }
    change(&mut known);
    put(key, known);
}

/// For tests, as the eyes' files were written: the one known named
/// `name` (and `id`), written now, the face and hold as they were; and no
/// one held unsure.
#[cfg(test)]
pub(crate) fn name(key: &Path, name: &str, id: Option<&str>) {
    change(key, |known| {
        let face = known.named.take().and_then(|named| named.face);
        known.named = Some(Named::now(name, id, face.as_deref()));
        known.unsure = None;
    });
}

/// For tests: the one known as the old known file's `text` named them (a
/// name, and an id on the line after it), written now; text that named
/// nobody, nobody.
#[cfg(test)]
pub(crate) fn text(key: &Path, text: &str) {
    match pai_msgs::known::read_known(text) {
        Some((named, id)) => name(key, named, id),
        None => nobody(key),
    }
}

/// For tests: the one known's face (`f3`), or none, written now with the
/// name. With nobody named, nothing.
#[cfg(test)]
pub(crate) fn face(key: &Path, face: Option<&str>) {
    change(key, |known| {
        if let Some(named) = known.named.as_mut() {
            named.face = face.map(str::to_owned);
            named.written = Instant::now();
            named.written_wall = SystemTime::now();
        }
    });
}

/// For tests: nobody known (the known file removed), the hold and an unsure
/// one as they were.
#[cfg(test)]
pub(crate) fn nobody(key: &Path) {
    change(key, |known| known.named = None);
}

/// For tests: the one known (or held unsure) last written `ago`.
#[cfg(test)]
pub(crate) fn age(key: &Path, ago: Duration) {
    change(key, |known| {
        for named in [known.named.as_mut(), known.unsure.as_mut()]
            .into_iter()
            .flatten()
        {
            named.written = Instant::now().checked_sub(ago).unwrap();
            named.written_wall = SystemTime::now().checked_sub(ago).unwrap();
        }
    });
}

/// For tests: the one known last written at `wall` on the wall clock, as
/// a file's modified time was set.
#[cfg(test)]
pub(crate) fn written_at(key: &Path, wall: SystemTime) {
    change(key, |known| {
        if let Some(named) = known.named.as_mut() {
            let ago = SystemTime::now().duration_since(wall).unwrap_or_default();
            named.written = Instant::now().checked_sub(ago).unwrap();
            named.written_wall = wall;
        }
    });
}

/// For tests: the eyes' held mark, fresh or not.
#[cfg(test)]
pub(crate) fn held(key: &Path, held: bool) {
    change(key, |known| {
        known.held = held;
        known.heard = Some(Instant::now());
    });
}

/// For tests: the one known moved aside, held unsure, written now (the
/// old `known-unsure`); `None`, the hold decided.
#[cfg(test)]
pub(crate) fn unsure(key: &Path, unsure: Option<(&str, Option<&str>)>) {
    change(key, |known| {
        known.unsure = unsure.map(|(name, face)| Named::now(name, None, face));
        if known.unsure.is_some() {
            known.named = None;
        }
    });
}

/// For tests: one more change of who said yes to being named.
#[cfg(test)]
pub(crate) fn names_changed(key: &Path) {
    change(key, |known| {
        known.names_rev = Some(known.names_rev.unwrap_or(0) + 1)
    });
}

/// For tests: the eyes' v2 record, written now; `None`, gone.
#[cfg(test)]
pub(crate) fn v2(key: &Path, observation: Option<pai_msgs::required_face::KnownObservation>) {
    change(key, |known| {
        known.v2 = observation.map(|observation| (observation, Instant::now()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(name: Option<&str>, age_ms: u64) -> KnownAnswer {
        KnownAnswer {
            name: name.map(str::to_owned),
            age_ms: name.map(|_| age_ms),
            names_rev: 3,
            ..KnownAnswer::default()
        }
    }

    /// An answer's ages are timed from its arrival, so each reader keeps its
    /// own bounds: a name 3.9 s old is fresh for 0.1 s more, never renewed
    /// by being heard again.
    #[test]
    fn an_answers_ages_are_timed_from_its_arrival() {
        let at = Instant::now();
        let known = Known::from_answer(answer(Some("Generated Person"), 3_900), at);
        let named = known.named.as_ref().unwrap();
        assert_eq!(named.age(at), Duration::from_millis(3_900));
        assert!(named.fresh(at));
        assert!(!named.fresh(at + Duration::from_millis(100)));
        assert_eq!(known.names_rev, Some(3));
        assert!(!known.held_fresh(at));
        let mut held = answer(Some("Generated Person"), 0);
        held.held = true;
        let known = Known::from_answer(held, at);
        assert!(known.held_fresh(at));
        assert!(!known.held_fresh(at + FRESH), "an old answer's hold");
        // A name with no age: none.
        let mut no_age = answer(Some("Generated Person"), 0);
        no_age.age_ms = None;
        assert_eq!(Known::from_answer(no_age, at).named, None);
    }

    /// An answer replaces the last; eyes gone, silent or refusing are
    /// nobody at once, never the last name.
    #[test]
    fn no_eyes_silence_or_a_refusal_is_nobody_at_once() {
        let slot: Slot = Arc::default();
        let at = Instant::now();
        let named = Asked::Answer(Box::new(answer(Some("Generated Person"), 0)));
        heard(&slot, &named, at);
        assert!(slot.known.lock().unwrap().named.is_some());
        for gone in [Asked::Unreached, Asked::Silent, Asked::Refused] {
            heard(&slot, &named, at);
            heard(&slot, &gone, at);
            assert_eq!(*slot.known.lock().unwrap(), Known::default(), "{gone:?}");
        }
    }

    /// The minute's lag line is numbers only, said once a minute while a
    /// change was heard.
    #[test]
    fn the_lag_is_said_once_a_minute_in_numbers() {
        let mut lags = Lags::default();
        let at = Instant::now();
        assert_eq!(lags.minute(at), None);
        for us in [4_000, 9_000, 120_000] {
            lags.heard(us);
        }
        assert_eq!(lags.minute(at + Duration::from_secs(30)), None);
        let line = lags.minute(at + Duration::from_secs(60)).unwrap();
        assert!(line.ends_with(": 3, after p50 9 ms, most 120 ms"), "{line}");
        assert_eq!(
            lags.minute(at + Duration::from_secs(121)),
            None,
            "none heard"
        );
    }

    /// The one thread subscribes once and every read is the last answer the
    /// eyes pushed: a change reaches every reader at once, far within one
    /// pass of the eyes' loop; nothing is read before an answer; the eyes
    /// closing it (a restart, or this reader dropped as slow) are nobody at
    /// once, and it subscribes again; eyes too old to know the subscription
    /// are nobody.
    #[test]
    fn one_subscription_hears_each_push_at_once_and_a_close_is_nobody() {
        let eyes = PushEyes::at("subscribes");
        let socket = eyes.socket.clone();
        assert_eq!(now(&socket), Known::default(), "nothing heard yet");
        eyes.push(&answer(Some("Generated Person"), 10));
        let began = Instant::now();
        watch_for_test(&socket);
        assert!(began.elapsed() < FIRST_WITHIN + Duration::from_millis(200));
        watch_for_test(&socket);
        assert!(until(
            || now(&socket).named.is_some(),
            Duration::from_secs(5)
        ));
        let known = now(&socket);
        assert_eq!(known.named.unwrap().name, "Generated Person");
        assert_eq!(known.names_rev, Some(3));
        assert_eq!(eyes.subscriptions(), 1, "one thread, one subscription");
        // A pushed change: heard within one pass of the eyes' loop.
        let mut unsure = answer(None, 0);
        unsure.unsure = Some(pai_msgs::known::KnownUnsure {
            name: "Generated Person".to_owned(),
            id: None,
            face: Some("f3".to_owned()),
            age_ms: 0,
        });
        let pushed = Instant::now();
        eyes.push(&unsure);
        assert!(until(
            || now(&socket).unsure_fresh(Instant::now()).is_some(),
            ONE_PASS
        ));
        assert!(pushed.elapsed() < ONE_PASS, "{:?}", pushed.elapsed());
        assert!(now(&socket).named.is_none());
        // The eyes close it: nobody at once, then subscribed again.
        eyes.push(&answer(Some("Generated Person"), 0));
        assert!(until(|| now(&socket).named.is_some(), ONE_PASS));
        eyes.close();
        assert!(until(|| now(&socket).heard.is_none(), ONE_PASS));
        assert!(until(|| eyes.subscriptions() == 2, Duration::from_secs(3)));
        assert!(until(
            || now(&socket).named.is_some(),
            Duration::from_secs(3)
        ));
        // Old eyes: the subscription is not understood, so nobody.
        eyes.refuse(r#"{"error":"not_understood"}"#);
        eyes.close();
        assert!(until(|| eyes.subscriptions() == 3, Duration::from_secs(3)));
        assert_eq!(now(&socket), Known::default());
    }

    /// Eyes that stay connected but send nothing (stopped in their loop,
    /// no heartbeat) are nobody once the silence passes its bound, not the
    /// last name for as long as it would stay fresh.
    #[test]
    fn silent_eyes_are_nobody_after_the_bound() {
        let eyes = PushEyes::at("silent");
        eyes.push(&answer(Some("Generated Person"), 0));
        let slot: Slot = Arc::default();
        let kept = Arc::clone(&slot);
        let socket = eyes.socket.clone();
        let silent = Duration::from_millis(300);
        std::thread::spawn(move || subscribe(&socket, &kept, silent));
        let named = || slot.known.lock().unwrap().named.is_some();
        assert!(until(named, Duration::from_secs(3)));
        let began = Instant::now();
        assert!(until(|| !named(), Duration::from_secs(3)));
        let after = began.elapsed();
        assert!(
            after >= silent.saturating_sub(Duration::from_millis(50)) && after < FRESH,
            "{after:?}"
        );
    }
}

/// One pass of the eyes' loop, at most, for a pushed change to reach every
/// reader in this process's tests: the eyes look every 33 to 500 ms.
#[cfg(test)]
pub(crate) const ONE_PASS: Duration = Duration::from_millis(250);

/// Whether `done` came true within `within`, checked every few ms.
#[cfg(test)]
pub(crate) fn until(done: impl Fn() -> bool, within: Duration) -> bool {
    let end = Instant::now() + within;
    while !done() {
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    true
}

/// A stand-in for the eyes' who socket as it takes subscriptions: each is
/// sent the current answer at once and each [`Self::push`] after; it can
/// close them all (a restart, a slow reader dropped) or refuse new ones.
#[cfg(test)]
pub(crate) struct PushEyes {
    pub(crate) socket: PathBuf,
    dir: PathBuf,
    state: Arc<Mutex<PushState>>,
}

#[cfg(test)]
#[derive(Default)]
struct PushState {
    line: String,
    refusal: Option<String>,
    subscribed: Vec<std::os::unix::net::UnixStream>,
    subscriptions: u32,
}

#[cfg(test)]
impl PushEyes {
    /// Listening at a socket of its own; nobody known until a push.
    pub(crate) fn at(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "eyes-known-push-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("who.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let state = Arc::new(Mutex::new(PushState {
            line: serde_json::to_string(&KnownAnswer::default()).unwrap(),
            ..PushState::default()
        }));
        let serving = Arc::clone(&state);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut line = String::new();
                if std::io::BufReader::new(&stream)
                    .read_line(&mut line)
                    .is_err()
                {
                    continue;
                }
                assert_eq!(line.trim(), pai_msgs::known::KNOWN_SUBSCRIBE);
                let mut state = serving.lock().unwrap();
                state.subscriptions += 1;
                if let Some(refusal) = state.refusal.clone() {
                    let _ = writeln!(stream, "{refusal}");
                    continue;
                }
                if writeln!(stream, "{}", state.line).is_ok() {
                    state.subscribed.push(stream);
                }
            }
        });
        Self { socket, dir, state }
    }

    /// From now on, `answer` is what the eyes say: sent to every subscriber
    /// at once.
    pub(crate) fn push(&self, answer: &KnownAnswer) {
        let mut state = self.state.lock().unwrap();
        state.line = serde_json::to_string(answer).unwrap();
        let line = state.line.clone();
        state
            .subscribed
            .retain_mut(|stream| writeln!(stream, "{line}").is_ok());
    }

    /// Every subscription closed by the eyes.
    pub(crate) fn close(&self) {
        self.state.lock().unwrap().subscribed.clear();
    }

    /// New subscriptions refused with `line`.
    pub(crate) fn refuse(&self, line: &str) {
        self.state.lock().unwrap().refusal = Some(line.to_owned());
    }

    /// Subscriptions taken so far.
    pub(crate) fn subscriptions(&self) -> u32 {
        self.state.lock().unwrap().subscriptions
    }
}

#[cfg(test)]
impl Drop for PushEyes {
    fn drop(&mut self) {
        if let Ok(mut state) = self.state.lock() {
            state.subscribed.clear();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
