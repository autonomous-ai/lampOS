//! Who the eyes know at the lamp now, asked of them on their who socket
//! (`{"known":true}`, [`pai_msgs::known::KNOWN_ASK`]) by one thread of
//! this process every [`ASK_EVERY`], and read by every reader from what it
//! last heard (#10152: the PM's ruling, "`known` does not become a topic. A
//! name does not go in front of every reader. It becomes an ask on the who
//! service"). It replaces the eyes' `known` file and its siblings in
//! `/run/pai-eyes`, which every reader opened as it went: now no reader
//! asks, waits or opens anything, so none of the voice's hot paths waits on
//! the eyes' loop, which answers between its looks (an ask can wait 250 to
//! 500 ms there).
//!
//! What a reader is given keeps each part's age as the files kept their
//! modified times: the eyes answer each part's age, and it is timed here
//! from when the answer came, so every reader keeps its own bounds as
//! before ([`pai_msgs::known::FRESH`] for the name, the 8 s of
//! `known_faces::known_lately`). An answer late past [`ANSWER_WITHIN`]
//! leaves the last as it was, aging by its own age, as a known file the
//! eyes did not renew did. Eyes that can't be reached (stopped, crashed,
//! restarting), a refusal, or eyes too old to know the ask are nobody known
//! at once, never the last name heard; the journal says each change of
//! that, with no name.
//!
//! The asks are keyed by the eyes' socket ([`crate::known_faces::known_of`]
//! starts this process's one thread for it). Tests put what the eyes would
//! say under their own key ([`put`]) and start no thread.
use pai_msgs::known::{FRESH, KnownAnswer};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};

/// How often this process asks the eyes who is known.
pub const ASK_EVERY: Duration = Duration::from_millis(250);

/// How long one ask waits for the eyes' answer: they answer between their
/// looks, up to about half a second apart while one runs, slower on a busy
/// lamp.
pub const ANSWER_WITHIN: Duration = Duration::from_millis(1500);

/// The most sockets one process keeps asks for: the lamp has one; a test
/// process, none.
const MOST_SOCKETS: usize = 4;

/// How long the first [`watch`] of a socket waits for the eyes' first
/// answer, once for the process, as it starts: a reader at the start (the
/// first route's thread, the one at the lamp as it starts) finds who is
/// there, as it found the file. Eyes not there answer at once (nobody);
/// eyes past it leave nobody known until they answer.
pub const FIRST_WITHIN: Duration = Duration::from_millis(300);

/// How long after the eyes change who is known this process hears it, at
/// most, on an ordinary pass of theirs: one ask's period and the eyes'
/// half second between looks. A reader waiting for the eyes to decide
/// adds it to its wait (`speaking_faces::FOLLOW_DECIDED_WITHIN`).
pub const HEARD_WITHIN: Duration = ASK_EVERY.saturating_add(Duration::from_millis(500));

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

/// One socket's last answer, and whether its first ask has ended.
#[derive(Debug, Default)]
struct Asks {
    known: Mutex<Known>,
    asked: std::sync::atomic::AtomicBool,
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

/// Asks of the eyes at `socket`, from now on, on this process's one thread
/// for it, every [`ASK_EVERY`]: once for the process, whatever calls it,
/// the first call waiting up to [`FIRST_WITHIN`] for the first answer. A
/// relative path, or past [`MOST_SOCKETS`], asks nothing. In this crate's
/// own tests nothing is asked unless [`watch_for_test`] says so: they put
/// what the eyes would say ([`put`]).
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
    if slots.iter().any(|(at, _)| at == socket) || slots.len() >= MOST_SOCKETS {
        return;
    }
    let slot: Slot = Arc::default();
    slots.push((socket.to_owned(), Arc::clone(&slot)));
    drop(slots);
    let asking = socket.to_owned();
    let first = Arc::clone(&slot);
    let started = std::thread::Builder::new()
        .name("pai-voice eyes known".to_owned())
        .spawn(move || ask_every(&asking, &first, ASK_EVERY));
    if let Err(error) = started {
        eprintln!("pai-voice: the eyes' known person can't be asked: {error}: nobody is known");
        return;
    }
    let until = Instant::now() + FIRST_WITHIN;
    while !slot.asked.load(std::sync::atomic::Ordering::Acquire) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// How one ask went: the answer, or why none.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    Answer(Box<KnownAnswer>),
    /// The socket is not there or nobody listens: the eyes are stopped,
    /// crashed or restarting.
    Unreached,
    /// Connected, no answer within [`ANSWER_WITHIN`].
    Late,
    /// An error line (a refusal, or eyes too old to know the ask) or
    /// anything that is no answer.
    Refused,
}

impl Asked {
    /// A word for the journal, never a name.
    fn said(&self) -> &'static str {
        match self {
            Self::Answer(_) => "answering",
            Self::Unreached => "not reached",
            Self::Late => "late",
            Self::Refused => "refusing the ask or too old to know it",
        }
    }
}

fn ask(socket: &Path) -> Asked {
    let line = serde_json::json!({"known": true});
    match crate::tools::reached(socket, &line, ANSWER_WITHIN) {
        None => Asked::Unreached,
        Some(None) => Asked::Late,
        Some(Some(value)) => pai_msgs::known::known_answer(&value.to_string())
            .map_or(Asked::Refused, |answer| Asked::Answer(Box::new(answer))),
    }
}

/// What one ask leaves under the slot: an answer replaces what was there;
/// a late one leaves it, aging; no eyes or a refusal is nobody known.
fn heard(slot: &Slot, asked: &Asked, at: Instant) {
    if let Ok(mut known) = slot.known.lock() {
        match asked {
            Asked::Answer(answer) => *known = Known::from_answer(answer.as_ref().clone(), at),
            Asked::Late => {}
            Asked::Unreached | Asked::Refused => *known = Known::default(),
        }
    }
    slot.asked.store(true, std::sync::atomic::Ordering::Release);
}

fn ask_every(socket: &Path, slot: &Slot, every: Duration) {
    let mut last: Option<&'static str> = None;
    let mut asks: u64 = 0;
    loop {
        let began = Instant::now();
        let asked = ask(socket);
        heard(slot, &asked, Instant::now());
        asks += 1;
        // Each change of how the eyes answer, said once: no name, ever.
        let said = asked.said();
        if last != Some(said) {
            eprintln!(
                "pai-voice: the eyes' who socket is {said} for who is known (ask {asks}){}",
                match asked {
                    Asked::Answer(_) => "",
                    Asked::Late => ": the last answer stands until it is stale",
                    Asked::Unreached | Asked::Refused => ": nobody is known",
                }
            );
            last = Some(said);
        }
        std::thread::sleep(every.saturating_sub(began.elapsed()));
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
    use std::io::{BufRead, Write};
    use std::os::unix::net::UnixListener;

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

    /// An answer replaces the last; a late one leaves it to age; eyes gone
    /// or refusing are nobody at once, never the last name.
    #[test]
    fn no_eyes_or_a_refusal_is_nobody_and_a_late_answer_leaves_the_last_to_age() {
        let slot: Slot = Arc::default();
        let at = Instant::now();
        let named = Asked::Answer(Box::new(answer(Some("Generated Person"), 0)));
        heard(&slot, &named, at);
        assert!(slot.known.lock().unwrap().named.is_some());
        heard(&slot, &Asked::Late, at + Duration::from_secs(1));
        let kept = slot.known.lock().unwrap().clone();
        assert_eq!(
            kept.named.as_ref().unwrap().written,
            at,
            "aging, not renewed"
        );
        for gone in [Asked::Unreached, Asked::Refused] {
            heard(&slot, &named, at);
            heard(&slot, &gone, at);
            assert_eq!(*slot.known.lock().unwrap(), Known::default(), "{gone:?}");
        }
    }

    /// The one thread asks the eyes' socket and fills what every reader
    /// reads; a socket gone is nobody; eyes too old to know the ask are
    /// nobody; nothing is read before an answer.
    #[test]
    fn one_thread_asks_the_eyes_and_every_read_is_its_last_answer() {
        let dir = std::env::temp_dir().join(format!("eyes-known-asks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("who.sock");
        assert_eq!(now(&socket), Known::default(), "nothing asked yet");
        let listener = UnixListener::bind(&socket).unwrap();
        let answers = std::sync::Arc::new(Mutex::new(vec![
            serde_json::to_string(&answer(Some("Generated Person"), 10)).unwrap(),
        ]));
        let served = Arc::clone(&answers);
        let asks = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let counted = Arc::clone(&asks);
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
                assert_eq!(line.trim(), pai_msgs::known::KNOWN_ASK);
                counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let reply = served.lock().unwrap().first().cloned().unwrap_or_default();
                let _ = writeln!(stream, "{reply}");
            }
        });
        let began = Instant::now();
        watch_for_test(&socket);
        assert!(began.elapsed() < FIRST_WITHIN + Duration::from_millis(200));
        watch_for_test(&socket);
        let until = Instant::now() + Duration::from_secs(5);
        while now(&socket).named.is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        let known = now(&socket);
        assert_eq!(known.named.unwrap().name, "Generated Person");
        assert_eq!(known.names_rev, Some(3));
        // Old eyes: the ask is not understood, so nobody.
        *answers.lock().unwrap() = vec![r#"{"error":"not_understood"}"#.to_owned()];
        let until = Instant::now() + Duration::from_secs(5);
        while now(&socket).heard.is_some() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(now(&socket), Known::default());
        // One thread for the socket, about four asks a second.
        let before = asks.load(std::sync::atomic::Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(1_100));
        let more = asks.load(std::sync::atomic::Ordering::Relaxed) - before;
        assert!((3..=6).contains(&more), "{more} asks in 1.1 s");
        // The socket gone (the eyes stopped): nobody at once.
        *answers.lock().unwrap() =
            vec![serde_json::to_string(&answer(Some("Generated Person"), 10)).unwrap()];
        let until = Instant::now() + Duration::from_secs(5);
        while now(&socket).named.is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(now(&socket).named.is_some());
        std::fs::remove_dir_all(&dir).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while now(&socket).heard.is_some() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(now(&socket), Known::default(), "no eyes: nobody");
    }
}
