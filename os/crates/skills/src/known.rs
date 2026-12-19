//! Who the eyes know at the lamp, heard from them on their who socket
//! (`pai-eyes --who-socket`, `/run/pai-eyes/who.sock`, given as
//! [`SOCKET_ENVIRONMENT`]), never read from a file: the PM's ruling on the
//! topic rule (#10152), "`known` does not become a topic. A name does not go
//! in front of every reader. It becomes an ask on the who service". The
//! eyes' old `known` and `tellable` files are gone.
//!
//! What this program says to them, one JSON line each:
//! - `{"known_subscribe":true}` ([`pai_msgs::known::KNOWN_SUBSCRIBE`],
//!   [`Eyes`]): kept open on one thread for the program's life; the eyes
//!   send the name of the one known at the lamp, their memory id and how
//!   long ago the eyes wrote or renewed it, and nothing else for this
//!   program ([`Heard`]), at once, again on each change and at least every
//!   second. Only someone who asked the lamp to remember their face is ever
//!   named. The program's loop (a watch, a hello, a tool's call) reads the
//!   last answer, aged from when it came, and never waits on the eyes.
//! - `{"known":true}` ([`pai_msgs::known::KNOWN_ASK`], [`heard_now`]): the
//!   same answer once, for a service's read on a thread of its own.
//! - `{"tellable_check":[ids]}` ([`tellable_now`], for pai-cloud): a yes or
//!   a no, whether each id is that of someone who said yes to being named;
//!   never a name.
//!
//! Each ask is bounded by [`ANSWER_WITHIN`], connecting, writing and reading
//! together (`pai_schedule::client::exchange`): the eyes answer between
//! their camera looks, which can be 250 to 500 ms apart. No socket, eyes
//! that can't be reached, a refusal (`{"error":…}`, or eyes too old to know
//! the ask), silence past [`pai_msgs::known::SUBSCRIBE_SILENT`] or anything
//! but an answer is nobody known and nothing tellable, at once, and the
//! subscription is taken again, waiting longer each time up to
//! [`RESUBSCRIBE_MOST`]. The journal says each change of how the eyes
//! answer, never a name.
use pai_msgs::known::KnownAnswer;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// Where the eyes' who socket is given, the name the voice and pai-cloud
/// read too. An absolute path only; none, nobody is known.
pub const SOCKET_ENVIRONMENT: &str = "PAI_EYES_WHO_SOCKET";
/// The eyes' renewal period, used when checking for the owner.
pub const MARK_FRESH: Duration = Duration::from_secs(2);
/// The longest one ask waits for the eyes, connecting, writing and reading.
pub const ANSWER_WITHIN: Duration = Duration::from_millis(1_500);
/// The first wait before subscribing again, doubled each time it fails, up
/// to [`RESUBSCRIBE_MOST`]; an answer sets it back.
pub const RESUBSCRIBE_FIRST: Duration = Duration::from_millis(100);
/// The longest wait before subscribing again.
pub const RESUBSCRIBE_MOST: Duration = Duration::from_secs(2);
/// The longest line taken from the eyes: an answer is well under it.
const MOST_ANSWER_BYTES: u64 = 16 * 1024;
/// The longest name the eyes keep (`who::MOST_NAME_CHARS`), in bytes with
/// room for any letters.
const MOST_NAME_BYTES: usize = 160;

/// The eyes' who socket as the environment gives it: an absolute path
/// only ([`socket_of`]).
pub fn socket_from_environment() -> Option<PathBuf> {
    let value = pai_env::var_os(SOCKET_ENVIRONMENT);
    socket_of(value)
}

/// `value` as the eyes' who socket: an absolute path only, else none.
pub fn socket_of(value: Option<std::ffi::OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|path| path.is_absolute())
}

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
    /// Nothing listens at the socket: the eyes are stopped, crashed or
    /// restarting, or the path is no socket.
    Unreached,
    /// No whole answer within [`ANSWER_WITHIN`]; on the subscription,
    /// nothing for [`pai_msgs::known::SUBSCRIBE_SILENT`] or the eyes closed
    /// it (stopped, restarted, or this reader dropped as slow).
    Late,
    /// An error line (a refusal, or eyes too old to know the ask), the
    /// connection closed with no answer, or anything that is no answer.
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

/// One line `ask` to the eyes at `socket` and their answer, within `within`
/// in all, or how it went without one.
fn exchange(socket: &Path, ask: &Value, within: Duration) -> Result<Value, Asked> {
    use pai_schedule::client::ErrorKind;
    pai_schedule::client::exchange(socket, ask, Instant::now() + within).map_err(
        |error| match error.kind {
            ErrorKind::Timeout => Asked::Late,
            ErrorKind::InvalidSocket | ErrorKind::Unavailable if !error.may_have_sent => {
                Asked::Unreached
            }
            _ => Asked::Refused,
        },
    )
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

/// Asks the eyes at `socket` who is known, within `within`.
fn ask_within(socket: &Path, within: Duration) -> Asked {
    let asked = match exchange(socket, &serde_json::json!({"known": true}), within) {
        Ok(value) => pai_msgs::known::known_answer(&value.to_string())
            .map_or(Asked::Refused, |answer| {
                Asked::Answer(Heard::from_answer(answer, Instant::now()))
            }),
        Err(asked) => asked,
    };
    let said = asked.said();
    told(&KNOWN_TOLD, said, || {
        format!(
            "the eyes' who socket is {said} for who is known{}",
            match asked {
                Asked::Answer(_) => "",
                _ => ": nobody is known",
            }
        )
    });
    asked
}

/// What the eyes at `socket` say now of who is known, asked now within
/// [`ANSWER_WITHIN`]: nobody for an ask that is not answered.
pub fn heard_now(socket: &Path) -> Heard {
    heard(ask_within(socket, ANSWER_WITHIN))
}

fn heard(asked: Asked) -> Heard {
    match asked {
        Asked::Answer(heard) => heard,
        Asked::Unreached | Asked::Late | Asked::Refused => Heard::default(),
    }
}

/// The eyes as this program hears who is known from them: their socket, if
/// given, and the one thread keeping the subscription to it, from
/// [`Eyes::at`] until this is dropped.
#[derive(Debug)]
pub struct Eyes {
    socket: Option<PathBuf>,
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
    /// The eyes at `socket`, subscribed to on a thread of this program's
    /// from now on; none, nobody is ever known.
    pub fn at(socket: Option<PathBuf>) -> Self {
        Self::timed(socket, pai_msgs::known::SUBSCRIBE_SILENT)
    }

    fn timed(socket: Option<PathBuf>, silent: Duration) -> Self {
        let subscribed = socket.as_ref().and_then(|socket| {
            let subscribed = Arc::new(Subscribed::default());
            let (socket, weak) = (socket.clone(), Arc::downgrade(&subscribed));
            let started = std::thread::Builder::new()
                .name("pai-skills eyes known".to_owned())
                .spawn(move || keep_subscribed(&socket, &weak, silent));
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
        Self { socket, subscribed }
    }

    /// Their who socket, if given.
    pub fn socket(&self) -> Option<&Path> {
        self.socket.as_deref()
    }

    /// What the eyes last said, as the subscription heard it, aged from
    /// when it came: nobody before its first answer, with no socket, or
    /// when it is not answered. A read never waits on the eyes.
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

/// The thread: subscribes, keeps each answer as it comes, and on any want
/// of one is nobody at once and subscribes again; it ends once the
/// [`Eyes`] it serves is dropped.
fn keep_subscribed(socket: &Path, subscribed: &Weak<Subscribed>, silent: Duration) {
    let mut wait = RESUBSCRIBE_FIRST;
    loop {
        let mut answered = false;
        let ended = read_subscription(socket, silent, |heard| {
            let Some(subscribed) = subscribed.upgrade() else {
                return false;
            };
            subscribed.keep(heard);
            if !answered {
                answered = true;
                told(&KNOWN_TOLD, "answering", || {
                    "the eyes' who socket is answering for who is known".to_owned()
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
            format!("the eyes' who socket is {said} for who is known: nobody is known")
        });
        if answered {
            wait = RESUBSCRIBE_FIRST;
        }
        std::thread::sleep(wait);
        wait = wait.saturating_mul(2).min(RESUBSCRIBE_MOST);
    }
}

/// One subscription: each answer to `each` as it comes, until `each` says
/// stop, or the eyes close it, stay silent past `silent`, or send what is
/// no answer; how it ended (an answer, when `each` stopped it).
fn read_subscription(
    socket: &Path,
    silent: Duration,
    mut each: impl FnMut(Heard) -> bool,
) -> Asked {
    use std::io::{BufRead, Write};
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
            Ok(0) | Err(_) => return Asked::Late,
            Ok(_) if line.last() == Some(&b'\n') => {
                let answer = std::str::from_utf8(&line)
                    .ok()
                    .and_then(pai_msgs::known::known_answer);
                let Some(answer) = answer else {
                    return Asked::Refused;
                };
                if !each(Heard::from_answer(answer, Instant::now())) {
                    return Asked::Answer(Heard::default());
                }
            }
            Ok(_) => return Asked::Refused,
        }
    }
}

/// One ask of the eyes at `socket` whether each of `named`, person ids
/// ([`pai_msgs::known::person_id`]), said yes to being named
/// (`{"tellable_check":[ids]}`), within `within` in all: their yes or no,
/// or how it went with no answer (an error line, or anything but a yes or
/// a no, is [`Asked::Refused`]). None, more than the eyes keep, or one that
/// is not an id: no, unasked. pai-cloud asks so too, as a named text goes
/// to the broker.
pub fn tellable_now(socket: &Path, named: &[String], within: Duration) -> Result<bool, Asked> {
    use pai_msgs::known::{MOST_TELLABLE, is_person_id, tellable_answer, tellable_ask};
    if named.is_empty() || named.len() > MOST_TELLABLE || !named.iter().all(|id| is_person_id(id)) {
        return Ok(false);
    }
    let ask = serde_json::from_str::<Value>(&tellable_ask(named)).map_err(|_| Asked::Refused)?;
    let answer = exchange(socket, &ask, within)?;
    if answer.get("tellable").is_none() {
        return Err(Asked::Refused);
    }
    Ok(tellable_answer(&answer.to_string()))
}

/// A stand-in for the eyes' who socket, for this crate's tests: it answers
/// `{"known":true}` with whom it is told is known, keeps a
/// `{"known_subscribe":true}` and sends it that at once, on each change and
/// every heartbeat, and answers `{"tellable_check":[ids]}` by the names it
/// is told said yes, as the eyes check them; or refuses every ask, as eyes
/// too old to know it, or answers nothing.
#[cfg(test)]
pub(crate) mod fake {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};

    /// How the stand-in answers.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(crate) enum How {
        #[default]
        Answers,
        /// `{"error":"authority"}`, as to a caller not let ask.
        Refuses,
        /// `{"error":"not_understood"}`, as eyes from before the ask.
        Old,
        /// Reads the ask and says nothing, ever.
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
    }

    impl Says {
        fn known_line(&self) -> String {
            let (name, id, age_ms) = self
                .known
                .clone()
                .map_or((None, None, None), |(name, id, age)| {
                    (Some(name), id, Some(age))
                });
            serde_json::to_string(&pai_msgs::known::KnownAnswer {
                name,
                id,
                age_ms,
                names_rev: 1,
                ..pai_msgs::known::KnownAnswer::default()
            })
            .unwrap()
        }
    }

    pub(crate) struct FakeEyes {
        pub socket: PathBuf,
        pub says: Arc<Mutex<Says>>,
        /// The asks taken, each counted before it is answered; a
        /// subscription counts once.
        pub asks: Arc<AtomicU32>,
        /// Each ask's line, in order.
        pub lines: Arc<Mutex<Vec<String>>>,
        /// The subscriptions kept, sent each change.
        subscribed: Arc<Mutex<Vec<UnixStream>>>,
        /// Those kept open with nothing sent ([`Self::stall`]).
        stalled: Mutex<Vec<UnixStream>>,
        _dir: tempfile::TempDir,
    }

    impl FakeEyes {
        pub(crate) fn start() -> Self {
            // Short: a socket's whole path has to fit in 103 bytes.
            let dir = tempfile::Builder::new()
                .prefix("ey")
                .tempdir_in("/tmp")
                .unwrap();
            let socket = dir.path().join("who.sock");
            let listener = UnixListener::bind(&socket).unwrap();
            let says: Arc<Mutex<Says>> = Arc::default();
            let asks: Arc<AtomicU32> = Arc::default();
            let lines: Arc<Mutex<Vec<String>>> = Arc::default();
            let subscribed: Arc<Mutex<Vec<UnixStream>>> = Arc::default();
            let (told, counted, heard) = (Arc::clone(&says), Arc::clone(&asks), Arc::clone(&lines));
            let kept = Arc::clone(&subscribed);
            std::thread::spawn(move || {
                let mut held = Vec::new();
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { break };
                    let mut line = String::new();
                    if BufReader::new(&stream).read_line(&mut line).is_err() {
                        continue;
                    }
                    let line = line.trim().to_owned();
                    heard.lock().unwrap().push(line.clone());
                    let says = told.lock().unwrap().clone();
                    let ask: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
                    let reply = match says.how {
                        How::Silent => {
                            held.push(stream);
                            counted.fetch_add(1, Ordering::SeqCst);
                            continue;
                        }
                        How::Refuses => r#"{"error":"authority"}"#.to_owned(),
                        How::Old => r#"{"error":"not_understood"}"#.to_owned(),
                        How::Answers if ask["known_subscribe"] == true => {
                            counted.fetch_add(1, Ordering::SeqCst);
                            let mut kept = kept.lock().unwrap();
                            if writeln!(stream, "{}", says.known_line()).is_ok() {
                                kept.push(stream);
                            }
                            continue;
                        }
                        How::Answers if ask["known"] == true => says.known_line(),
                        How::Answers => match ask["tellable_check"].as_array() {
                            Some(ids) => {
                                let ids: Vec<String> = ids
                                    .iter()
                                    .filter_map(|id| id.as_str().map(str::to_owned))
                                    .collect();
                                serde_json::json!({
                                    "tellable": pai_msgs::known::tellable_among(&says.yes, &ids)
                                })
                                .to_string()
                            }
                            None => r#"{"error":"not_understood"}"#.to_owned(),
                        },
                    };
                    counted.fetch_add(1, Ordering::SeqCst);
                    let _ = writeln!(stream, "{reply}");
                }
            });
            // The heartbeat, as the eyes send it, while the stand-in lives.
            let (beating, telling) = (Arc::downgrade(&subscribed), Arc::downgrade(&says));
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(pai_msgs::known::SUBSCRIBE_HEARTBEAT);
                    let (Some(subscribed), Some(says)) = (beating.upgrade(), telling.upgrade())
                    else {
                        return;
                    };
                    let line = says.lock().unwrap().known_line();
                    subscribed
                        .lock()
                        .unwrap()
                        .retain_mut(|stream| writeln!(stream, "{line}").is_ok());
                }
            });
            Self {
                socket,
                says,
                asks,
                lines,
                subscribed,
                stalled: Mutex::default(),
                _dir: dir,
            }
        }

        /// From now on, `known` (a name and its id) is the one known,
        /// renewed `age_ms` before each answer; `None`, nobody. Sent to
        /// every subscription at once.
        pub(crate) fn know(&self, known: Option<(&str, Option<&str>)>, age_ms: u64) {
            let line = {
                let mut says = self.says.lock().unwrap();
                says.known =
                    known.map(|(name, id)| (name.to_owned(), id.map(str::to_owned), age_ms));
                says.known_line()
            };
            self.subscribed
                .lock()
                .unwrap()
                .retain_mut(|stream| writeln!(stream, "{line}").is_ok());
        }

        /// From now on, these said yes to being named.
        pub(crate) fn yes(&self, names: &[&str]) {
            self.says.lock().unwrap().yes = names.iter().map(|name| (*name).to_owned()).collect();
        }

        /// From now on, it answers so.
        pub(crate) fn how(&self, how: How) {
            self.says.lock().unwrap().how = how;
        }

        /// Every subscription kept open and sent nothing more, as eyes
        /// stuck in their loop.
        pub(crate) fn stall(&self) {
            let stalled = std::mem::take(&mut *self.subscribed.lock().unwrap());
            self.stalled.lock().unwrap().extend(stalled);
        }

        /// Every subscription closed, as the eyes restarting close them.
        pub(crate) fn close(&self) {
            self.subscribed.lock().unwrap().clear();
        }

        /// The subscriptions kept now.
        pub(crate) fn subscribed(&self) -> usize {
            self.subscribed.lock().unwrap().len()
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
    /// no socket there, a refusal, eyes too old to know the ask, or no
    /// answer within the bound, is nobody. The ask is the one line
    /// `{"known":true}`.
    #[test]
    fn asked_now_the_eyes_answer_and_anything_else_is_nobody() {
        let eyes = FakeEyes::start();
        eyes.know(Some(("Alpha", None)), 100);
        assert_eq!(
            heard_now(&eyes.socket).name(FRESH, Instant::now()),
            Some("Alpha")
        );
        assert_eq!(eyes.lines.lock().unwrap()[0], pai_msgs::known::KNOWN_ASK);
        eyes.know(None, 0);
        assert_eq!(heard_now(&eyes.socket), Heard::default());
        // Renewed 6 s before the answer: stale for every reader.
        eyes.know(Some(("Alpha", None)), 6_000);
        assert_eq!(heard_now(&eyes.socket).name(FRESH, Instant::now()), None);
        eyes.know(Some(("Alpha", None)), 0);
        for how in [How::Refuses, How::Old] {
            eyes.how(how);
            assert_eq!(
                ask_within(&eyes.socket, ANSWER_WITHIN),
                Asked::Refused,
                "{how:?}"
            );
        }
        eyes.how(How::Silent);
        let began = Instant::now();
        let within = Duration::from_millis(300);
        assert_eq!(ask_within(&eyes.socket, within), Asked::Late);
        assert!(
            began.elapsed() < within + Duration::from_millis(500),
            "bounded"
        );
        let gone = eyes.socket.with_file_name("gone.sock");
        assert_eq!(ask_within(&gone, ANSWER_WITHIN), Asked::Unreached);
        assert_eq!(heard_now(&gone), Heard::default());
        // No socket given: nobody, and nothing asked.
        let asks = eyes.asks();
        assert_eq!(Eyes::at(None).now(), Heard::default());
        assert_eq!(eyes.asks(), asks);
        assert_eq!(socket_of(Some("who.sock".into())), None, "absolute only");
        assert_eq!(
            socket_of(Some("/run/pai-eyes/who.sock".into())),
            Some(PathBuf::from("/run/pai-eyes/who.sock"))
        );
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
        let fake = FakeEyes::start();
        fake.know(Some(("Alpha", Some("p-be9688998f085098"))), 0);
        let eyes = Eyes::timed(Some(fake.socket.clone()), Duration::from_millis(1_500));
        assert!(until(
            || eyes.now().name(FRESH, Instant::now()).is_some(),
            Duration::from_secs(5)
        ));
        assert_eq!(
            fake.lines.lock().unwrap()[0],
            pai_msgs::known::KNOWN_SUBSCRIBE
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
        // Pushed changes: read within one pass, with no new ask.
        fake.know(None, 0);
        assert!(until(|| eyes.now() == Heard::default(), ONE_PASS));
        fake.know(Some(("Alpha", None)), 0);
        assert!(until(
            || eyes.now().name(FRESH, Instant::now()) == Some("Alpha"),
            ONE_PASS
        ));
        assert_eq!(fake.asks(), asks, "one subscription, no asks");
        // The eyes close it: nobody at once, then subscribed again.
        fake.close();
        assert!(until(|| eyes.now() == Heard::default(), ONE_PASS));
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
                until(|| eyes.now() == Heard::default(), ONE_PASS),
                "{how:?}"
            );
            std::thread::sleep(Duration::from_millis(300));
            assert_eq!(eyes.now(), Heard::default(), "{how:?}");
        }
        // Stuck eyes, the connection open and no heartbeat: nobody once the
        // silence passes its bound, well before the name would be stale.
        fake.how(How::Answers);
        assert!(until(
            || eyes.now().name(FRESH, Instant::now()).is_some(),
            Duration::from_secs(5)
        ));
        fake.stall();
        let began = Instant::now();
        assert!(until(
            || eyes.now() == Heard::default(),
            Duration::from_secs(4)
        ));
        let after = began.elapsed();
        assert!(after >= Duration::from_millis(1_400), "{after:?}");
        // Dropped: the thread lets its subscription go.
        assert!(until(|| fake.subscribed() == 1, Duration::from_secs(5)));
        drop(eyes);
        assert!(until(|| fake.subscribed() == 0, Duration::from_secs(5)));
        // No socket: nobody, and no thread.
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
        assert_eq!(tellable_now(&fake.socket, &[], ANSWER_WITHIN), Ok(false));
        assert_eq!(
            tellable_now(&fake.socket, &["Minh".to_owned()], ANSWER_WITHIN),
            Ok(false)
        );
        assert_eq!(fake.asks(), asks, "nothing asked");
        fake.how(How::Answers);
        let ids: Vec<String> = names
            .iter()
            .map(|name| pai_msgs::known::person_id(name))
            .collect();
        assert_eq!(tellable_now(&fake.socket, &ids, ANSWER_WITHIN), Ok(true));
        fake.yes(&["Minh"]);
        assert_eq!(tellable_now(&fake.socket, &ids, ANSWER_WITHIN), Ok(false));
        fake.how(How::Refuses);
        assert_eq!(
            tellable_now(&fake.socket, &ids, ANSWER_WITHIN),
            Err(Asked::Refused)
        );
        assert_eq!(
            tellable_now(
                &fake.socket.with_file_name("gone.sock"),
                &ids,
                ANSWER_WITHIN
            ),
            Err(Asked::Unreached)
        );
    }
}
