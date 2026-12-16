//! Who the eyes know at the lamp, heard from them on the bus's private
//! `eyes/who` (`pai_msgs::known::WHO_SERVICE`, `pai_ipc::eyes_who`; #10152:
//! every private socket between programs moves onto the bus), never read
//! from a file: the PM's ruling on the topic rule, "`known` does not become a
//! topic. A name does not go in front of every reader. It becomes an ask on
//! the who service". The eyes take each ask from `pai-skills.service` as
//! `lampos` alone, by the unit and uid the kernel names for the call.
//!
//! What this program asks them, each a call on the bus at this program's bus
//! root:
//! - `{"known_wait":REV}` ([`pai_msgs::known::KNOWN_WAIT`], [`Eyes`]): kept
//!   on one thread for the program's life, each answered as soon as who is
//!   known changes or is renewed, at the latest a heartbeat on, and asked
//!   again with the count it was given: the name of the one known at the
//!   lamp, their memory id and how long ago the eyes wrote or renewed it, and
//!   nothing else for this program ([`Heard`]). Only someone who asked the
//!   lamp to remember their face is ever named. The program's loop (a watch,
//!   a hello, a tool's call) reads the last answer, aged from when it came,
//!   and never waits on the eyes.
//! - `{"known":true}` ([`pai_msgs::known::KNOWN_ASK`], [`heard_now`]): the
//!   same answer once, for a service's read on a thread of its own.
//! - `{"tellable_check":[ids]}` ([`tellable_now`], for pai-cloud): a yes or
//!   a no, whether each id is that of someone who said yes to being named;
//!   never a name.
//!
//! Each ask is bounded by [`ANSWER_WITHIN`], a wait by
//! [`pai_msgs::known::WAIT_WITHIN`]: the eyes answer between their camera
//! looks, which can be 250 to 500 ms apart. No eyes serving the bus, a
//! refusal (`not allowed`, `{"error":…}`, or eyes too old to know the ask),
//! a wait unanswered within its bound or anything but an answer is nobody
//! known and nothing tellable, at once, and the wait is taken again, waiting
//! longer each time up to [`RESUBSCRIBE_MOST`]. The journal says each change
//! of how the eyes answer, never a name.
use pai_msgs::known::KnownAnswer;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// Where units still give the eyes' who socket (the voice and pai-cloud
/// read it too): no longer read here, the eyes being asked on the bus.
pub const SOCKET_ENVIRONMENT: &str = "PAI_EYES_WHO_SOCKET";
/// This program's name as it asks on the bus.
pub const SOURCE: &str = "skills";
/// The eyes' renewal period, used when checking for the owner.
pub const MARK_FRESH: Duration = Duration::from_secs(2);
/// The longest one ask waits for the eyes, connecting, writing and reading.
pub const ANSWER_WITHIN: Duration = Duration::from_millis(1_500);
/// The first wait before subscribing again, doubled each time it fails, up
/// to [`RESUBSCRIBE_MOST`]; an answer sets it back.
pub const RESUBSCRIBE_FIRST: Duration = Duration::from_millis(100);
/// The longest wait before subscribing again.
pub const RESUBSCRIBE_MOST: Duration = Duration::from_secs(2);
/// The longest name the eyes keep (`who::MOST_NAME_CHARS`), in bytes with
/// room for any letters.
const MOST_NAME_BYTES: usize = 160;

/// One answer of the eyes to `{"known":true}`, timed on this process's
/// clock: the one known at the lamp, if anyone. Its `Debug` never says the
/// name.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Heard {
    named: Option<Named>,
}

#[derive(Clone, PartialEq, Eq)]
struct Named {
    name: String,
    /// Their memory id, when the eyes give one (`PAI_MEMORY_STABLE_ID=on`
    /// in the eyes, #2176).
    id: Option<String>,
    /// When the eyes wrote or renewed it: the answer's arrival less the age
    /// they gave.
    written: Instant,
}

impl std::fmt::Debug for Heard {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Heard")
            .field("named", &self.named.is_some())
            .field(
                "age",
                &self.named.as_ref().map(|named| named.written.elapsed()),
            )
            .finish()
    }
}

impl Heard {
    /// The eyes' answer, heard at `at`: the name, its id and its age alone
    /// ([`KnownAnswer::for_skills`]). A name with no age, one older than this
    /// process's clock, or one not a plain line of at most 160 bytes, is
    /// nobody.
    pub fn from_answer(answer: KnownAnswer, at: Instant) -> Self {
        let answer = answer.for_skills();
        let named = answer.name.zip(answer.age_ms).and_then(|(name, age_ms)| {
            let name = name.trim();
            let plain = !name.is_empty()
                && name.len() <= MOST_NAME_BYTES
                && !name.chars().any(char::is_control);
            Some(Named {
                name: plain.then(|| name.to_owned())?,
                id: answer.id,
                written: at.checked_sub(Duration::from_millis(age_ms))?,
            })
        });
        Self { named }
    }

    fn fresh(&self, fresh: Duration, now: Instant) -> Option<&Named> {
        self.named
            .as_ref()
            .filter(|named| now.saturating_duration_since(named.written) <= fresh)
    }

    /// The name of the one known, if the eyes wrote or renewed it no longer
    /// than `fresh` before `now`. Kept in the program only: never in a text,
    /// an event or the journal.
    pub fn name(&self, fresh: Duration, now: Instant) -> Option<&str> {
        self.fresh(fresh, now).map(|named| named.name.as_str())
    }

    /// The memory's id of the one known, as [`Self::name`] is fresh: the
    /// eyes' id when it is one a skill's ask may carry (`p-` and 16 hex
    /// digits), else [`pai_msgs::known::person_id`] of the name, as memory
    /// keys them. Never the name: the Policy is told whom a hello is for,
    /// not who they are.
    pub fn person(&self, fresh: Duration, now: Instant) -> Option<String> {
        self.fresh(fresh, now)
            .map(|named| match named.id.as_deref() {
                Some(id) if askable(id) => id.to_owned(),
                _ => pai_msgs::known::person_id(&named.name),
            })
    }
}

/// Whether `id` is one a skill's ask may carry, as `pai_msgs::SkillAsk`'s
/// check wants it: `p-` and 16 lowercase hex digits, without the eyes' `-N`
/// for a shared one. Any other shape would be dropped by the Policy, and
/// with it the hello.
fn askable(id: &str) -> bool {
    id.len() == 18
        && id.starts_with("p-")
        && id[2..]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// How one ask of the eyes went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Their answer to `{"known":true}`.
    Answer(Heard),
    /// No eyes serve the bus's `eyes/who`: stopped, crashed or restarting.
    Unreached,
    /// No answer within [`ANSWER_WITHIN`]; a wait unanswered within its
    /// bound (eyes stuck, or gone since it was asked).
    Late,
    /// A refusal (the bus's `not allowed`, an error answer), eyes too old to
    /// know the ask, or anything that is no answer.
    Refused,
}

impl Asked {
    /// A word for the journal, never a name.
    pub fn said(&self) -> &'static str {
        match self {
            Self::Answer(_) => "answering",
            Self::Unreached => "not reached",
            Self::Late => "late",
            Self::Refused => "refusing the ask or too old to know it",
        }
    }
}

/// One `ask` of the eyes on the bus at `root` and their answer, within
/// `within` in all, or how it went without one.
fn exchange(root: &Path, ask: &Value, within: Duration) -> Result<Value, Asked> {
    asked(pai_ipc::eyes_who::ask(root, SOURCE, ask, within))
}

/// One wait for who is known after `rev` on the eyes' `eyes/known`, within
/// `within`, or how it went without an answer.
fn waited(root: &Path, rev: Option<u64>, within: Duration) -> Result<Value, Asked> {
    asked(pai_ipc::eyes_who::wait(root, SOURCE, rev, within))
}

fn asked(answer: std::io::Result<Value>) -> Result<Value, Asked> {
    use std::io::ErrorKind;
    answer.map_err(|error| match error.kind() {
        ErrorKind::TimedOut => Asked::Late,
        ErrorKind::NotConnected | ErrorKind::NotFound | ErrorKind::ConnectionRefused => {
            Asked::Unreached
        }
        _ => Asked::Refused,
    })
}

/// The journal's last word on the ask, so each change is said once.
static KNOWN_TOLD: Mutex<Option<&'static str>> = Mutex::new(None);

/// Says `line` in the journal when `said` is not what `last` said.
fn told(last: &Mutex<Option<&'static str>>, said: &'static str, line: impl FnOnce() -> String) {
    let mut last = last
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if *last != Some(said) {
        *last = Some(said);
        eprintln!("pai-skills: {}", line());
    }
}

/// Asks the eyes on the bus at `root` who is known, within `within`.
fn ask_within(root: &Path, within: Duration) -> Asked {
    let asked = match exchange(root, &serde_json::json!({"known": true}), within) {
        Ok(value) => pai_msgs::known::known_answer(&value.to_string())
            .map_or(Asked::Refused, |answer| {
                Asked::Answer(Heard::from_answer(answer, Instant::now()))
            }),
        Err(asked) => asked,
    };
    let said = asked.said();
    told(&KNOWN_TOLD, said, || {
        format!(
            "the eyes' who service is {said} for who is known{}",
            match asked {
                Asked::Answer(_) => "",
                _ => ": nobody is known",
            }
        )
    });
    asked
}

/// What the eyes on the bus at `root` say now of who is known, asked now
/// within [`ANSWER_WITHIN`]: nobody for an ask that is not answered.
pub fn heard_now(root: &Path) -> Heard {
    heard(ask_within(root, ANSWER_WITHIN))
}

fn heard(asked: Asked) -> Heard {
    match asked {
        Asked::Answer(heard) => heard,
        Asked::Unreached | Asked::Late | Asked::Refused => Heard::default(),
    }
}

/// The eyes as this program hears who is known from them: the bus root
/// they are asked on, if given, and the one thread keeping a wait on it,
/// from [`Eyes::at`] until this is dropped.
#[derive(Debug)]
pub struct Eyes {
    bus: Option<PathBuf>,
    subscribed: Option<Arc<Subscribed>>,
}

/// What the subscription last heard: none before its first answer.
#[derive(Debug, Default)]
struct Subscribed {
    last: Mutex<Option<Heard>>,
}

impl Subscribed {
    fn keep(&self, heard: Heard) {
        *self
            .last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(heard);
    }
}

impl Eyes {
    /// The eyes on the bus at `bus` (this program's bus root), waited on on
    /// a thread of this program's from now on; none, nobody is ever known.
    pub fn at(bus: Option<PathBuf>) -> Self {
        Self::timed(bus, pai_msgs::known::WAIT_WITHIN)
    }

    fn timed(bus: Option<PathBuf>, silent: Duration) -> Self {
        let subscribed = bus.as_ref().and_then(|bus| {
            let subscribed = Arc::new(Subscribed::default());
            let (bus, weak) = (bus.clone(), Arc::downgrade(&subscribed));
            let started = std::thread::Builder::new()
                .name("pai-skills eyes known".to_owned())
                .spawn(move || keep_subscribed(&bus, &weak, silent));
            match started {
                Ok(_) => Some(subscribed),
                Err(error) => {
                    eprintln!(
                        "pai-skills: the eyes can't be subscribed to for who is known: {error}: nobody is known"
                    );
                    None
                }
            }
        });
        Self { bus, subscribed }
    }

    /// The bus root they are asked on, if given.
    pub fn bus(&self) -> Option<&Path> {
        self.bus.as_deref()
    }

    /// What the eyes last said, as the waits heard it, aged from when it
    /// came: nobody before the first answer, with no bus given, or when a
    /// wait is not answered. A read never waits on the eyes.
    pub fn now(&self) -> Heard {
        self.subscribed
            .as_ref()
            .and_then(|subscribed| {
                subscribed
                    .last
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone()
            })
            .unwrap_or_default()
    }
}

/// The thread: waits, keeps each answer as it comes, and on any want of one
/// is nobody at once and waits again; it ends once the [`Eyes`] it serves is
/// dropped.
fn keep_subscribed(bus: &Path, subscribed: &Weak<Subscribed>, silent: Duration) {
    let mut wait = RESUBSCRIBE_FIRST;
    loop {
        let mut answered = false;
        let ended = read_subscription(bus, silent, |heard| {
            let Some(subscribed) = subscribed.upgrade() else {
                return false;
            };
            subscribed.keep(heard);
            if !answered {
                answered = true;
                told(&KNOWN_TOLD, "answering", || {
                    "the eyes' who service is answering for who is known".to_owned()
                });
            }
            true
        });
        let Some(kept) = subscribed.upgrade() else {
            return;
        };
        kept.keep(Heard::default());
        drop(kept);
        // A subscription that ends late was silent past its bound or closed.
        let said = match ended {
            Asked::Late => "silent or closed",
            _ => ended.said(),
        };
        told(&KNOWN_TOLD, said, || {
            format!("the eyes' who service is {said} for who is known: nobody is known")
        });
        if answered {
            wait = RESUBSCRIBE_FIRST;
        }
        std::thread::sleep(wait);
        wait = wait.saturating_mul(2).min(RESUBSCRIBE_MOST);
        // Dropped while it waited to wait again: nothing more is asked.
        if subscribed.strong_count() == 0 {
            return;
        }
    }
}

/// One run of waits (`{"known_wait":REV}`, each asked again with the count
/// the last answer gave): each answer to `each` as it comes, until `each`
/// says stop, or a wait is not answered within `silent`, or what comes is no
/// answer (a refusal, `busy`, eyes too old to know the wait); how it ended
/// (an answer, when `each` stopped it).
fn read_subscription(bus: &Path, silent: Duration, mut each: impl FnMut(Heard) -> bool) -> Asked {
    let mut rev = None;
    loop {
        let value = match waited(bus, rev, silent) {
            Ok(value) => value,
            Err(asked) => return asked,
        };
        let Some(answer) = pai_msgs::known::known_answer(&value.to_string()) else {
            return Asked::Refused;
        };
        // A count is what the next wait waits on: an answer without one is
        // eyes that answer the ask but not the wait.
        let Some(given) = answer.rev else {
            return Asked::Refused;
        };
        rev = Some(given);
        if !each(Heard::from_answer(answer, Instant::now())) {
            return Asked::Answer(Heard::default());
        }
    }
}

/// One ask of the eyes on the bus at `root` whether each of `named`, person ids
/// ([`pai_msgs::known::person_id`]), said yes to being named
/// (`{"tellable_check":[ids]}`), within `within` in all: their yes or no,
/// or how it went with no answer (an error line, or anything but a yes or
/// a no, is [`Asked::Refused`]). None, more than the eyes keep, or one that
/// is not an id: no, unasked. pai-cloud asks so too, as a named text goes
/// to the broker.
pub fn tellable_now(root: &Path, named: &[String], within: Duration) -> Result<bool, Asked> {
    use pai_msgs::known::{MOST_TELLABLE, is_person_id, tellable_answer, tellable_ask};
    if named.is_empty() || named.len() > MOST_TELLABLE || !named.iter().all(|id| is_person_id(id)) {
        return Ok(false);
    }
    let ask = serde_json::from_str::<Value>(&tellable_ask(named)).map_err(|_| Asked::Refused)?;
    let answer = exchange(root, &ask, within)?;
    if answer.get("tellable").is_none() {
        return Err(Asked::Refused);
    }
    Ok(tellable_answer(&answer.to_string()))
}

/// A stand-in for the eyes on the bus's `eyes/who` and `eyes/known`, for
/// this crate's tests: it answers `{"known":true}` with whom it is told is
/// known, holds a `{"known_wait":REV}` on `eyes/known` until that changes or
/// a heartbeat passes (at once
/// for a count not its own), and answers `{"tellable_check":[ids]}` by the
/// names it is told said yes, as the eyes check them; or refuses every ask,
/// as eyes too old to know it, or answers nothing.
#[cfg(test)]
pub(crate) mod fake {
    use pai_bus::service::{Caller, Request, Server, Writer};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// The stand-in's two services: `eyes/who` and `eyes/known`.
    const WHO: usize = 0;
    const KNOWN: usize = 1;

    /// How the stand-in answers.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(crate) enum How {
        #[default]
        Answers,
        /// `{"error":"authority"}`, as to a caller not let ask.
        Refuses,
        /// `{"error":"not_understood"}`, as eyes from before the ask.
        Old,
        /// Takes the ask and says nothing, ever.
        Silent,
    }

    /// What the stand-in says.
    #[derive(Clone, Debug, Default)]
    pub(crate) struct Says {
        /// The one known: name, memory id, and the age the eyes give, ms.
        pub known: Option<(String, Option<String>, u64)>,
        /// The names of those who said yes to being named.
        pub yes: Vec<String>,
        pub how: How,
        /// The count of changes the waits wait on.
        rev: u64,
    }

    impl Says {
        fn known(&self, rev: Option<u64>) -> serde_json::Value {
            let (name, id, age_ms) = self
                .known
                .clone()
                .map_or((None, None, None), |(name, id, age)| {
                    (Some(name), id, Some(age))
                });
            serde_json::to_value(pai_msgs::known::KnownAnswer {
                name,
                id,
                age_ms,
                names_rev: 1,
                rev,
                ..pai_msgs::known::KnownAnswer::default()
            })
            .unwrap()
        }
    }

    /// The waits held, and whether they are answered at all.
    #[derive(Default)]
    struct Held {
        waits: Vec<(Request, Instant)>,
        /// Stuck eyes: no wait is answered, not even at the heartbeat.
        stalled: bool,
        /// Calls taken and never answered ([`How::Silent`]).
        silent: Vec<Request>,
    }

    pub(crate) struct FakeEyes {
        /// The bus root the eyes are asked on.
        pub bus: PathBuf,
        pub says: Arc<Mutex<Says>>,
        /// The asks taken, each counted as it comes; a run of waits counts
        /// once, at its first.
        pub asks: Arc<AtomicU32>,
        /// Each ask's body, in order.
        pub lines: Arc<Mutex<Vec<String>>>,
        held: Arc<Mutex<Held>>,
        stop: Arc<AtomicBool>,
        _dir: tempfile::TempDir,
    }

    impl Drop for FakeEyes {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
        }
    }

    impl FakeEyes {
        pub(crate) fn start() -> Self {
            // Short: a socket's whole path has to fit in 103 bytes.
            let dir = tempfile::Builder::new()
                .prefix("ey")
                .tempdir_in("/tmp")
                .unwrap();
            let bus = dir.path().to_path_buf();
            let bind = |service, type_name| {
                Server::bind_private_for_test(
                    &pai_bus::Bus::new(&bus).unwrap(),
                    service,
                    type_name,
                    "eyes",
                    &[Writer::new("pai-skills.service", "root")],
                    Caller {
                        pid: 1,
                        uid: 0,
                        unit: Some("pai-skills.service".to_owned()),
                    },
                )
                .unwrap()
            };
            // The asks on eyes/who, the waits on eyes/known, as the eyes.
            let mut servers = [
                bind(pai_msgs::known::WHO_SERVICE, pai_msgs::known::WHO_TYPE),
                bind(pai_msgs::known::KNOWN_SERVICE, pai_msgs::known::KNOWN_TYPE),
            ];
            let says: Arc<Mutex<Says>> = Arc::default();
            let asks: Arc<AtomicU32> = Arc::default();
            let lines: Arc<Mutex<Vec<String>>> = Arc::default();
            let held: Arc<Mutex<Held>> = Arc::default();
            let stop: Arc<AtomicBool> = Arc::default();
            let (told, counted, heard, kept, stopping) = (
                Arc::clone(&says),
                Arc::clone(&asks),
                Arc::clone(&lines),
                Arc::clone(&held),
                Arc::clone(&stop),
            );
            std::thread::spawn(move || {
                while !stopping.load(Ordering::SeqCst) {
                    for at in [WHO, KNOWN] {
                        let Ok(Some(call)) = servers[at].recv(Duration::from_millis(3)) else {
                            continue;
                        };
                        heard.lock().unwrap().push(call.body.to_string());
                        let says = told.lock().unwrap().clone();
                        let wait = call
                            .body
                            .get(pai_msgs::known::KNOWN_WAIT)
                            .map(|after| after.as_u64());
                        if !matches!(wait, Some(Some(_))) {
                            counted.fetch_add(1, Ordering::SeqCst);
                        }
                        let answer = match says.how {
                            How::Silent => {
                                kept.lock().unwrap().silent.push(call);
                                continue;
                            }
                            How::Refuses => serde_json::json!({"error":"authority"}),
                            How::Old => serde_json::json!({"error":"not_understood"}),
                            // A wait on eyes/known alone; any other ask on
                            // eyes/who alone.
                            How::Answers if wait.is_some() != (at == KNOWN) => {
                                serde_json::json!({"error":"not_understood"})
                            }
                            How::Answers => match wait {
                                Some(after) if after == Some(says.rev) => {
                                    kept.lock().unwrap().waits.push((call, Instant::now()));
                                    continue;
                                }
                                Some(_) => says.known(Some(says.rev)),
                                None if call.body["known"] == true => says.known(None),
                                None => match call.body["tellable_check"].as_array() {
                                    Some(ids) => {
                                        let ids: Vec<String> = ids
                                            .iter()
                                            .filter_map(|id| id.as_str().map(str::to_owned))
                                            .collect();
                                        serde_json::json!({
                                            "tellable": pai_msgs::known::tellable_among(&says.yes, &ids)
                                        })
                                    }
                                    None => serde_json::json!({"error":"not_understood"}),
                                },
                            },
                        };
                        let _ = servers[at].reply(call, Ok(answer));
                        servers[at].forget_kept();
                    }
                    // The waits: answered at a change, or at the heartbeat.
                    let says = told.lock().unwrap().clone();
                    let mut held = kept.lock().unwrap();
                    if held.stalled {
                        continue;
                    }
                    let mut waiting = Vec::new();
                    for (call, since) in std::mem::take(&mut held.waits) {
                        let after = call.body[pai_msgs::known::KNOWN_WAIT].as_u64();
                        if after != Some(says.rev)
                            || since.elapsed() >= pai_msgs::known::SUBSCRIBE_HEARTBEAT
                        {
                            let _ = servers[KNOWN].reply(call, Ok(says.known(Some(says.rev))));
                        } else {
                            waiting.push((call, since));
                        }
                    }
                    held.waits = waiting;
                }
            });
            Self {
                bus,
                says,
                asks,
                lines,
                held,
                stop,
                _dir: dir,
            }
        }

        /// From now on, `known` (a name and its id) is the one known,
        /// renewed `age_ms` before each answer; `None`, nobody. Every wait
        /// is answered with it at once.
        pub(crate) fn know(&self, known: Option<(&str, Option<&str>)>, age_ms: u64) {
            let mut says = self.says.lock().unwrap();
            says.known = known.map(|(name, id)| (name.to_owned(), id.map(str::to_owned), age_ms));
            says.rev += 1;
        }

        /// From now on, these said yes to being named.
        pub(crate) fn yes(&self, names: &[&str]) {
            self.says.lock().unwrap().yes = names.iter().map(|name| (*name).to_owned()).collect();
        }

        /// From now on, it answers so.
        pub(crate) fn how(&self, how: How) {
            self.says.lock().unwrap().how = how;
        }

        /// Every wait held and never answered, as eyes stuck in their loop.
        pub(crate) fn stall(&self) {
            self.held.lock().unwrap().stalled = true;
        }

        /// Every wait held let go unanswered, as eyes restarting lose them;
        /// later waits are answered again.
        pub(crate) fn close(&self) {
            let mut held = self.held.lock().unwrap();
            held.waits.clear();
            held.stalled = false;
        }

        /// The waits held now.
        pub(crate) fn subscribed(&self) -> usize {
            self.held.lock().unwrap().waits.len()
        }

        /// The asks taken so far.
        pub(crate) fn asks(&self) -> u32 {
            self.asks.load(Ordering::SeqCst)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{FakeEyes, How};
    use super::*;

    const FRESH: Duration = Duration::from_secs(5);

    fn answer(name: Option<&str>, id: Option<&str>, age_ms: u64) -> KnownAnswer {
        KnownAnswer {
            name: name.map(str::to_owned),
            id: id.map(str::to_owned),
            age_ms: name.map(|_| age_ms),
            names_rev: 2,
            ..KnownAnswer::default()
        }
    }

    /// The name is read while fresh by its age, timed from the answer's
    /// arrival; nobody, an empty name, one of two lines, a name with no age
    /// or one older than this process's clock is nobody; the eyes' id after
    /// the name is passed over.
    #[test]
    fn an_answer_gives_the_name_only_while_fresh_and_plain() {
        let at = Instant::now();
        let heard = Heard::from_answer(answer(Some("Alpha"), None, 0), at);
        assert_eq!(heard.name(FRESH, at), Some("Alpha"));
        let heard = Heard::from_answer(answer(Some("Alpha"), Some("p-be9688998f085098"), 0), at);
        assert_eq!(heard.name(FRESH, at), Some("Alpha"), "the id passed over");
        for nobody in [
            answer(None, None, 0),
            answer(Some(""), None, 0),
            answer(Some("Alpha\nBeta"), None, 0),
            answer(Some(&"x".repeat(MOST_NAME_BYTES + 1)), None, 0),
            KnownAnswer {
                age_ms: None,
                ..answer(Some("Alpha"), None, 0)
            },
            answer(Some("Alpha"), None, u64::MAX),
        ] {
            assert_eq!(Heard::from_answer(nobody, at).name(FRESH, at), None);
        }
        // 3 s old as the eyes answered: past the owner's 2 s, within 5 s;
        // 2.5 s more since it came, past 5 s too.
        let heard = Heard::from_answer(answer(Some("Alpha"), None, 3_000), at);
        assert_eq!(heard.name(MARK_FRESH, at), None, "past the 2 s bound");
        assert_eq!(heard.name(FRESH, at), Some("Alpha"), "within 5 s");
        assert_eq!(heard.name(FRESH, at + Duration::from_millis(2_500)), None);
        // What a test or a panic prints of it never names anyone.
        assert!(!format!("{heard:?}").contains("Alpha"));
    }

    /// The first builder, 30 Oct: a hello is asked for whom it is, by the
    /// memory's id, never the name: the eyes' id when there is one an ask
    /// may carry, else the id of the name; nothing for nobody known.
    #[test]
    fn the_person_a_hello_is_for_is_the_memorys_id_never_the_name() {
        let at = Instant::now();
        let person = |id: Option<&str>, age_ms| {
            Heard::from_answer(answer(Some("Alpha"), id, age_ms), at).person(FRESH, at)
        };
        assert_eq!(person(None, 0), Some(pai_msgs::known::person_id("Alpha")));
        assert_eq!(
            person(Some("p-be9688998f085098"), 0).as_deref(),
            Some("p-be9688998f085098")
        );
        // A shared id's `-2` is not an ask's shape: the name's id instead.
        assert_eq!(
            person(Some("p-be9688998f085098-2"), 0),
            Some(pai_msgs::known::person_id("Alpha"))
        );
        // Nor is any other 18 bytes the ask's check would drop (the
        // Reviewer-lead on #4625): the name's id instead, never no hello.
        for odd in [
            "p-BE9688998F085098",
            "q-be9688998f085098",
            "p-be9688998f08509z",
        ] {
            let person = person(Some(odd), 0);
            assert_ne!(person.as_deref(), Some(odd));
            assert!(person.is_some_and(|id| askable(&id)), "{odd}");
        }
        assert_eq!(person(None, 10_000), None, "stale: nobody known");
        assert_eq!(Heard::default().person(FRESH, at), None, "nobody");
    }

    /// Asked now: the eyes' answer, fresh or stale by its age; nobody known;
    /// no eyes on the bus, a refusal, eyes too old to know the ask, or no
    /// answer within the bound, is nobody. The ask is the one call
    /// `{"known":true}`.
    #[test]
    fn asked_now_the_eyes_answer_and_anything_else_is_nobody() {
        let eyes = FakeEyes::start();
        eyes.know(Some(("Alpha", None)), 100);
        assert_eq!(
            heard_now(&eyes.bus).name(FRESH, Instant::now()),
            Some("Alpha")
        );
        assert_eq!(eyes.lines.lock().unwrap()[0], pai_msgs::known::KNOWN_ASK);
        // On the bus, as the eyes' who service (#10152).
        eyes.know(None, 0);
        assert_eq!(heard_now(&eyes.bus), Heard::default());
        // Renewed 6 s before the answer: stale for every reader.
        eyes.know(Some(("Alpha", None)), 6_000);
        assert_eq!(heard_now(&eyes.bus).name(FRESH, Instant::now()), None);
        eyes.know(Some(("Alpha", None)), 0);
        for how in [How::Refuses, How::Old] {
            eyes.how(how);
            assert_eq!(
                ask_within(&eyes.bus, ANSWER_WITHIN),
                Asked::Refused,
                "{how:?}"
            );
        }
        eyes.how(How::Silent);
        let began = Instant::now();
        let within = Duration::from_millis(300);
        assert_eq!(ask_within(&eyes.bus, within), Asked::Late);
        assert!(
            began.elapsed() < within + Duration::from_millis(500),
            "bounded"
        );
        // A bus with no eyes serving it: not reached, at once.
        let gone = eyes.bus.join("gone");
        let began = Instant::now();
        assert_eq!(ask_within(&gone, ANSWER_WITHIN), Asked::Unreached);
        assert!(began.elapsed() < Duration::from_millis(500), "at once");
        assert_eq!(heard_now(&gone), Heard::default());
        // No bus given: nobody, and nothing asked.
        let asks = eyes.asks();
        assert_eq!(Eyes::at(None).now(), Heard::default());
        assert_eq!(eyes.asks(), asks);
    }

    /// Whether `done` came true within `within`, checked every few ms.
    fn until(done: impl Fn() -> bool, within: Duration) -> bool {
        let end = Instant::now() + within;
        while !done() {
            if Instant::now() >= end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        true
    }

    /// A pass of the eyes' loop, at most, for a pushed change to be read.
    const ONE_PASS: Duration = Duration::from_millis(250);

    /// The review's P2 on #10686: one subscription, kept for the program's
    /// life, and every read is its last answer, never an ask of its own, so
    /// a watch's tool call never waits on the eyes; a change the eyes push
    /// is read within one pass of their loop; the eyes closing it are
    /// nobody at once, and it subscribes again; refused or too old, nobody;
    /// silent past the bound, nobody; dropped, it ends.
    #[test]
    fn one_subscription_is_read_at_once_and_any_want_of_an_answer_is_nobody() {
        // A wait's bound here; the product's is `WAIT_WITHIN`.
        const BOUND: Duration = Duration::from_millis(1_500);
        let fake = FakeEyes::start();
        fake.know(Some(("Alpha", Some("p-be9688998f085098"))), 0);
        let eyes = Eyes::timed(Some(fake.bus.clone()), BOUND);
        assert!(until(
            || eyes.now().name(FRESH, Instant::now()).is_some(),
            Duration::from_secs(5)
        ));
        assert_eq!(
            fake.lines.lock().unwrap()[0],
            pai_msgs::known::known_wait(None).to_string()
        );
        let asks = fake.asks();
        let read = Instant::now();
        for _ in 0..100 {
            assert_eq!(
                eyes.now().person(FRESH, Instant::now()).as_deref(),
                Some("p-be9688998f085098")
            );
        }
        assert!(read.elapsed() < Duration::from_millis(50), "never waits");
        // Changes: read within one pass, each by the wait it answers, with
        // no new ask.
        fake.know(None, 0);
        assert!(until(|| eyes.now() == Heard::default(), ONE_PASS));
        fake.know(Some(("Alpha", None)), 0);
        assert!(until(
            || eyes.now().name(FRESH, Instant::now()) == Some("Alpha"),
            ONE_PASS
        ));
        assert_eq!(fake.asks(), asks, "one run of waits, no asks");
        // The eyes lose the wait (a restart): nobody once its bound passes,
        // then waited on again from the start. The wait after the change is
        // held first, or the close could come before it and leave it held.
        assert!(until(|| fake.subscribed() == 1, ONE_PASS));
        fake.close();
        assert!(until(
            || eyes.now() == Heard::default(),
            BOUND + Duration::from_secs(1)
        ));
        assert!(until(
            || eyes.now().name(FRESH, Instant::now()).is_some(),
            Duration::from_secs(3)
        ));
        assert_eq!(fake.asks(), asks + 1);
        // Too old to know it, then refused: nobody.
        for how in [How::Old, How::Refuses] {
            fake.how(how);
            fake.close();
            assert!(
                until(
                    || eyes.now() == Heard::default(),
                    BOUND + Duration::from_secs(1)
                ),
                "{how:?}"
            );
            std::thread::sleep(Duration::from_millis(300));
            assert_eq!(eyes.now(), Heard::default(), "{how:?}");
        }
        // Stuck eyes, the wait held and no heartbeat: nobody once the wait's
        // bound passes, well before the name would be stale.
        fake.how(How::Answers);
        assert!(until(
            || eyes.now().name(FRESH, Instant::now()).is_some(),
            Duration::from_secs(5)
        ));
        assert!(until(|| fake.subscribed() == 1, Duration::from_secs(5)));
        fake.stall();
        let began = Instant::now();
        assert!(until(
            || eyes.now() == Heard::default(),
            Duration::from_secs(4)
        ));
        let after = began.elapsed();
        assert!(after >= Duration::from_millis(400), "{after:?}");
        // Dropped: the thread asks nothing more once its wait ends.
        drop(eyes);
        fake.close();
        let asks = fake.asks();
        std::thread::sleep(BOUND + Duration::from_secs(1));
        assert_eq!(fake.subscribed(), 0);
        assert_eq!(fake.asks(), asks);
        // No bus: nobody, and no thread.
        assert_eq!(Eyes::at(None).now(), Heard::default());
    }

    /// pai-cloud's one ask for all a named text names (#2562): the eyes'
    /// yes or no, or how it went with none; nothing that is an id to ask,
    /// no, unasked.
    #[test]
    fn a_named_text_is_checked_by_its_ids_alone() {
        let fake = FakeEyes::start();
        fake.yes(&["Minh", "Lan"]);
        let names = ["Minh".to_owned(), "Lan".to_owned()];
        let asks = fake.asks();
        assert_eq!(tellable_now(&fake.bus, &[], ANSWER_WITHIN), Ok(false));
        assert_eq!(
            tellable_now(&fake.bus, &["Minh".to_owned()], ANSWER_WITHIN),
            Ok(false)
        );
        assert_eq!(fake.asks(), asks, "nothing asked");
        fake.how(How::Answers);
        let ids: Vec<String> = names
            .iter()
            .map(|name| pai_msgs::known::person_id(name))
            .collect();
        assert_eq!(tellable_now(&fake.bus, &ids, ANSWER_WITHIN), Ok(true));
        fake.yes(&["Minh"]);
        assert_eq!(tellable_now(&fake.bus, &ids, ANSWER_WITHIN), Ok(false));
        fake.how(How::Refuses);
        assert_eq!(
            tellable_now(&fake.bus, &ids, ANSWER_WITHIN),
            Err(Asked::Refused)
        );
        assert_eq!(
            tellable_now(&fake.bus.join("gone"), &ids, ANSWER_WITHIN),
            Err(Asked::Unreached)
        );
    }
}
