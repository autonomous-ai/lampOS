//! The thread of a conversation, kept so that a new provider session can be
//! told how the last one went.
//!
//! A session with the provider does not last: it announces its own close
//! (on lamp-4ace anywhere from 3 to 39 minutes after it opened), and a lost
//! connection is replaced. With resumption off the new session knows nothing
//! of the old one, and a person in the middle of a conversation finds the
//! lamp has forgotten it. This keeps the last few exchanges, as the
//! provider's own transcripts gave them, in this process's memory only, and
//! [`Recalling`] adds them to the instruction of the next session it opens.
//!
//! The note says nothing of sessions, connections or memory, and does not
//! tell the lamp to keep quiet. The first one did both ("your connection was
//! just renewed ... do not mention the renewal ... if nobody speaks to you,
//! say nothing"). The lamp opened its next two answers with "Sorry about
//! that, my connection dropped!", and then answered sixteen times with a
//! spoken "...", four of them to questions put to it.
//!
//! Only exchanges the lamp took part in are kept: what a person said just
//! before an answer, and the answer. Talk around the lamp that it did not
//! answer is dropped when the next thing is heard.
//!
//! By itself this lives in the process's memory and a restart of the
//! service forgets it. Given a file ([`Thread::save`], [`Thread::load`];
//! `--thread-file` to the provider worker) the same few exchanges are also
//! kept there, so that a service that ended and was started again a few
//! seconds later carries on the conversation it was in. On a lamp that file
//! belongs in the service's own runtime directory, which is memory and not
//! a disk, and holds nothing older than the ten minutes a thread is told
//! for.
//!
//! Each exchange is also kept as whose it was: the room's, or that of the
//! person the eyes knew at the lamp ([`Thread::at_lamp`], a memory id, never
//! a name). A session is told only the exchanges of the person it was opened
//! for, and the worker opens a new session between turns when that person
//! changes (#764), so one person's conversation never reaches another's
//! session and theirs is there again when they come back. With nobody ever
//! known everything is the room's, as it always was.
mod recent_turn;
use recent_turn::RecentTurn;

use lamp_gemini::{Attempt, Connect, Dialer, ResumptionHandle, SessionConfig, SessionId};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Exchanges kept for each person (and for the room), and the most of each
/// side of one that is kept.
const EXCHANGES: usize = 12;
/// Whose threads are kept at once, the room's among them: past this the
/// oldest exchanges go, whoever's they were.
const PEOPLE: usize = 4;
const PERSON_BYTES: usize = 300;
const LAMP_BYTES: usize = 400;
/// The end of what the lamp said that is kept beside it, for whether it
/// asked ([`Thread::lamp_asked_by_its_end`]): a read-back longer than
/// [`LAMP_BYTES`] keeps its question here.
const TAIL_BYTES: usize = 160;
/// What a person said counts as the question to an answer that begins within
/// this long of it.
const ASKED_WITHIN: Duration = Duration::from_secs(20);
/// An exchange older than this is not told to a new session: whoever it was
/// with has probably gone. With `LAMP_MEMORY_REOPEN_QUIET`, the second
/// route's conversation quiet this long is over: its next turn asks the
/// memory's note again (`second_provider::worker::Sessions`).
pub(crate) const REMEMBERED_FOR: Duration = Duration::from_secs(600);
/// A conversation whose last exchange is this new is told as one that may
/// go on; an older one as one that is finished. Until 2026-10-13 every one
/// was told as "this conversation ... for you to carry on from the way
/// anyone carries on a conversation they are in". That afternoon lamp-4ace
/// had a character that answers only when called or when it is already
/// talking with someone, in an office where it was neither, and five new
/// sessions in a row, opened from one to seven minutes after its last
/// words, each answered the first or second thing it heard: colleagues'
/// talk ("por" got a sentence about the weather). Each of those answers was
/// then the newest exchange of the thread the next session was told, and
/// the last of the five answered nine times in two minutes
/// (`docs/conversation-thread.md`).
pub const GOING_ON_FOR: Duration = Duration::from_secs(45);
/// A known person's session becomes the room's, once nobody known is at the
/// lamp, only after this long with no exchange (first builder on #775:
/// lamp-4ace stands sideways and seldom sees a face, so a person talking
/// while turned away must keep their conversation).
const QUIET_BEFORE_ROOM: Duration = Duration::from_secs(120);
/// A thread read again from the file ([`Thread::reload`]) keeps an
/// exchange's folded mark only for the exchange read back this near its own
/// time, with the same scope and words: the file's milliseconds and the
/// wall clock against this process's own clock move it by a few ms at most,
/// while a newer exchange with the same words ("Yes.") came a turn later.
/// One missed (the wall clock stepped) is only told in full again.
const SAME_EXCHANGE_WITHIN: Duration = Duration::from_millis(250);

/// A running note's lineage and version
/// ([`crate::conversation_summary`]'s `Note`): the note a turn is told, and
/// the one an exchange was folded into (`LAMP_HISTORY_AFTER_NOTE`).
pub type NoteVersion = (u64, u64);

struct Exchange {
    request: u64,
    at: Instant,
    person: String,
    lamp: String,
    /// The end of what the lamp said, at most [`TAIL_BYTES`]. Not kept in
    /// the file: an older build reads the file with `deny_unknown_fields`,
    /// and would drop the whole thread after a rollback (#1505). A thread
    /// read back from the file takes its kept start for it, so after a
    /// restart a read-back longer than [`LAMP_BYTES`] is known to have
    /// asked only once the lamp speaks again (Fourth on #1499).
    tail: String,
    /// Handed on to the lamp's memory, or not for it to have.
    journalled: bool,
    /// Given to the conversation's running summary
    /// ([`crate::conversation_summary`]); never kept in the file.
    summarized: bool,
    /// Held by the scope's running note of this lineage, from this version
    /// on: a job that gave it had its note kept ([`Thread::folded`]); never
    /// set as it is given, so a job dropped, failed or forgotten leaves it
    /// unset. With `LAMP_HISTORY_AFTER_NOTE`, left out of what a turn told
    /// that note, of this version or a later one, is told
    /// ([`Thread::recall_after_note`]). Never kept in the file: the
    /// note lives in this process's memory alone, so a thread read back
    /// after a restart, which has no note, tells every exchange in full.
    folded: Option<NoteVersion>,
    /// Its line was answered in a scope held only by a face's gap or
    /// carried as a person's conversation going on
    /// ([`crate::memory_scope::ScopeSnapshot::held`]): told in the thread
    /// as ever, never given to the running summary, so none of it reaches
    /// a talk note (the reviewer-lead's P2 on #4479). Never kept in the
    /// file.
    held: bool,
    /// Cut before any of the lamp's answer played (`LAMP_SAID_AS_HEARD`): its
    /// part is [`crate::said_as_heard::CUT`], and the exchange is still told,
    /// so the person's words are (the reviewer's P2 on #2145).
    unheard: bool,
    /// Cut while it played and kept as heard ([`Thread::heard_only`]); read
    /// back from the file, an answer that ends in
    /// [`crate::said_as_heard::CUT`]. Not kept in the file (#1505).
    cut: bool,
    /// Its turn ended on its holding line, its function round never
    /// answered (`LAMP_LATE_ANSWER_LET_GO=on`, [`Thread::left_on_holding_line`]):
    /// left out of what a later turn is told, so its ask is never answered
    /// inside another's turn. Never kept in the file (#1505).
    let_go: bool,
    /// The memory id of the known person it was with; `None`: the room's.
    whose: Option<String>,
    /// The note the lamp was given in writing for it, when it began the
    /// turn itself (a written request): not words anyone said.
    written: Option<String>,
    /// The functions its turn ran, with the arguments each is told with, in
    /// the order they ran, once each ([`Thread::called`]). Never kept in the
    /// file (#1505): a thread read back tells its exchanges in words only,
    /// as before.
    calls: Vec<Called>,
    /// A room's exchange whose line kept or corrected a thing in this
    /// known person's memory by the one-face rule ([`Thread::kept_for`]):
    /// told in their later turns beside the room's lines of their own
    /// conversation ([`Thread::recent_with_room_lines`]). Not kept in the
    /// file.
    kept_for: Option<String>,
    /// A room's exchange whose line was narrowed with the admitted known
    /// person's face alone in view and none seen speaking it, its reply told
    /// their name ([`Thread::lamp_for_named`],
    /// `ScopeLease::named_for_reply`): their conversation going on for a
    /// carry ([`Thread::going_on_with`]), and nothing else. Not kept in the
    /// file.
    named: Option<String>,
}

/// One function a turn ran ([`Thread::called`]): its name, the arguments
/// it is told with, an empty object for none, and what its result is told
/// as ([`KeptCall::result`]), `None` for the plain kept result.
type Called = (String, serde_json::Value, Option<&'static str>);

/// A completed exchange, preserving the scope bound when its response began.
/// This is journal attribution, not request-admission identity authorization.
#[derive(Debug, PartialEq, Eq)]
pub struct FinishedExchange {
    pub request: u64,
    pub age: Duration,
    pub heard: String,
    pub said: String,
    pub whose: Option<String>,
}

pub struct Thread {
    exchanges: VecDeque<Exchange>,
    /// Only the newest admitted line and newest answered line, never saved or journalled.
    pending_recent: Option<RecentTurn>,
    answered_recent: Option<RecentTurn>,
    /// What has been heard since the last answer, and when.
    heard: String,
    heard_at: Option<Instant>,
    heard_done: bool,
    /// An answer has grown since the thread was last saved.
    changed: bool,
    /// The answer that opened with a function's name, if the newest did.
    unsaid: Option<u64>,
    /// The newest answer a line or a Stop cut, kept as what was heard of it
    /// (`LAMP_SAID_AS_HEARD`, [`Self::heard_only`]): no more of it is kept.
    cut: Option<u64>,
    calls: crate::not_speech::CallsLeftOut,
    /// Who is at the lamp now, as the worker counts it: whose session it
    /// is, and whose a new exchange is when the eyes name nobody.
    whose: Option<String>,
    /// Whom the eyes name at the lamp at this moment, fresh: whose a new
    /// exchange is ([`Self::seen_now`]).
    named: Option<String>,
    /// Whom the newest session was opened for: the only exchanges it is told.
    opened_for: Option<String>,
    /// With `LAMP_LIVE_SCOPED_SESSION`, each known person a spoken line was
    /// admitted for in the last two minutes, with their newest such line
    /// ([`Self::admitted`]).
    admitted: Vec<(String, Instant)>,
    /// A written request not yet answered ([`Self::written`]).
    note: Option<Pending>,
    /// How new a thread file this holds: the modification time of the file
    /// last read or written, or the moment of the last forgetting, whichever
    /// is later. A file no newer than this is not read again.
    held: Option<SystemTime>,
    /// Onboarding's sentence in hand ([`Self::count_only`]).
    count_only: Option<u64>,
    /// An add-on's quoted line, the newest ([`Self::quoted`]).
    quoted: Option<u64>,
    /// Each request's own line, as its route held it when the request was
    /// made or its first call came ([`Self::line_of`], #3113): the newest
    /// [`LINES`]. A later line never takes its place.
    lines: VecDeque<(u64, String)>,
    /// The functions requests ran before the lamp said any words of theirs
    /// ([`Self::called`]), the newest [`LINES`] requests': each goes to its
    /// exchange when it opens.
    calling: VecDeque<(u64, Vec<Called>)>,
    /// The newest [`LINES`] requests a one-face keep wrote for a known
    /// person before their exchange opened ([`Self::kept_for`]).
    kept_for: VecDeque<(u64, String)>,
    /// The newest [`LINES`] requests a connected service's read answered
    /// in ([`Self::private_for`]): their lamp's words are never kept.
    private: VecDeque<u64>,
    /// When the conversation was last closed ([`Self::close_conversation`]):
    /// exchanges opened at or before it no longer keep one going.
    closed_at: Option<Instant>,
    /// A request whose exchange the last close covers even if it opens
    /// after it ([`Self::close_conversation_with`]).
    closed_request: Option<u64>,
    /// The newest [`LINES`] requests left on their holding line before
    /// their exchange opened ([`Self::left_on_holding_line`]): each is let
    /// go as it opens.
    let_go: VecDeque<u64>,
    /// A look asked by the route's own call, kept with its question
    /// (`LAMP_LOOK_KEPT_WITH_ASK`, [`Self::look_asked`]): the asking request,
    /// and the look's own request once its turn begins. Its exchange is
    /// handed on with the look's words, at the look's end.
    look: Option<(u64, Option<u64>)>,
}

/// What stands for the lamp's words in a request a connected service's
/// read answered in ([`Thread::private_for`]): nothing of a mailbox, a
/// calendar or a page is kept, saved, told again or summarised.
pub const PRIVATE_SAID: &str = "(read from a linked service; not kept)";

/// How many requests' own lines are held ([`Thread::line_of`]).
const LINES: usize = 8;
/// The most functions kept for one exchange, and the most of a name.
const CALLS: usize = 8;
const NAME_BYTES: usize = 64;
/// The most a kept call's arguments take, as compact JSON
/// ([`KeptCall::args`]); a call with more is kept as the voice's second
/// route decides (`second_provider::kept_args`), never with them.
pub const KEPT_ARGS_BYTES: usize = 256;
/// The start of a kept call's id ([`KeptCall::id`]), by which a chat that
/// refuses them is asked again without them
/// (`second_provider::without_kept_calls`).
pub const KEPT_CALL_ID: &str = "kept-";

impl Exchange {
    /// A line the lamp began itself, the room's (#9364): the answer to a
    /// written note (a skill's say, a reminder, task news), said aloud to
    /// whoever was in the room.
    fn lamp_began(&self) -> bool {
        self.whose.is_none() && self.written.is_some()
    }

    /// Its calls as [`Recent::calls`] gives them.
    fn kept_calls(&self) -> Vec<KeptCall> {
        self.calls
            .iter()
            .enumerate()
            .map(|(at, (name, args, result))| KeptCall {
                id: format!("{KEPT_CALL_ID}{}-{at}", self.request),
                name: name.clone(),
                args: args.clone(),
                result: *result,
            })
            .collect()
    }
}

/// Which of the room's exchanges a known person's turn is told beside their
/// own ([`Thread::recent_told_after_note`]). `lines`: those of their
/// conversation (`LAMP_CONVERSATION_ROOM_LINES_TOLD`, #4339). `lamps`: the
/// lines the lamp began itself, a skill's say, a reminder, task news
/// (`LAMP_CONVERSATION_LAMP_LINES_TOLD`, #9364), within the same window as
/// their own, whenever said: aloud to whoever was in the room. Neither:
/// their own alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoomTold {
    pub lines: bool,
    pub lamps: bool,
}

impl From<bool> for RoomTold {
    /// The room's lines of their conversation, `lines`, and no more.
    fn from(lines: bool) -> Self {
        Self {
            lines,
            lamps: false,
        }
    }
}

/// One exchange as it is kept in the file: when, by the wall clock, since
/// the process that reads it back has another `Instant`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    at_unix_ms: u64,
    person: String,
    lamp: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    whose: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    written: Option<String>,
    /// Never given to the running summary or a talk note
    /// ([`Thread::held_for`]): kept across a restart (a care turn's, the
    /// safety read's P1 on #7752). Absent when false, so a file with none
    /// held is as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    held: bool,
}

/// One exchange as [`Thread::recent`] gives it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Recent {
    /// The note of a request the lamp was given in writing, if it was one.
    pub written: Option<String>,
    /// What the person said; empty for none.
    pub person: String,
    pub lamp: String,
    /// The room's, told to a person's turn as said in the room
    /// ([`Thread::recent_with_room_lines`]); never for a turn of the room's.
    pub room: bool,
    /// The lamp's answer was cut while it played and is kept as heard
    /// (`LAMP_SAID_AS_HEARD`, [`Thread::heard_only`]): `lamp` is only what
    /// was played.
    pub cut: bool,
    /// The functions its turn ran, in the order they ran
    /// (`LAMP_HISTORY_KEEPS_CALLS`, [`Thread::called`]); none when it called
    /// nothing.
    pub calls: Vec<KeptCall>,
}

/// A function an exchange's turn ran ([`Recent::calls`]): its name, the
/// arguments it ran with as they are told (an empty object for none), and
/// an id of its own for the chat's messages, `kept-<request>-<n>`, the
/// same at every turn it is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptCall {
    pub id: String,
    pub name: String,
    pub args: serde_json::Value,
    /// What its result is told as, a fixed line with nothing of the
    /// person's in it (`second_provider::kept_result`: a service write's
    /// status); `None`, the plain kept result (`worker::KEPT_CALL_RESULT`).
    pub result: Option<&'static str>,
}

/// A scope's exchanges due for its running summary ([`Thread::summary_due`]).
#[derive(Debug, PartialEq, Eq)]
pub struct SummaryDue {
    /// A person's memory id; `None`: the room's.
    pub whose: Option<String>,
    /// (request, what the person said, what the lamp said), oldest first.
    pub exchanges: Vec<(u64, String, String)>,
}

/// A written request's note waiting for the answer to it.
#[derive(Clone)]
struct Pending {
    request: u64,
    /// The person it is answered for.
    whose: Option<String>,
    note: String,
}

/// This process's one thread. The provider worker is one process with one
/// session supervisor.
pub static THREAD: Mutex<Thread> = Mutex::new(Thread::new());

/// [`Thread::unsay`] on this process's thread.
pub fn unsay(request: u64) {
    if let Ok(mut thread) = THREAD.lock() {
        thread.unsay(request);
    }
}

/// [`Thread::left_on_holding_line`] on this process's thread.
pub fn left_on_holding_line(request: u64) {
    if let Ok(mut thread) = THREAD.lock() {
        thread.left_on_holding_line(request);
    }
}

/// Onboarding's sentence (#1803) is `request`, or with `None` a new line
/// is not it: [`Thread::count_only`] on this process's thread.
pub fn count_only(request: Option<u64>) {
    if let Ok(mut thread) = THREAD.lock() {
        thread.count_only(request);
    }
}

/// Whether lines `a` and `b` say the same words, in order: lower case, any
/// run of what is not a letter or a digit between words
/// ([`Thread::answered_between_but_in_place`]).
fn same_words(a: &str, b: &str) -> bool {
    let words = |line: &str| {
        line.split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
    };
    let a = words(a);
    !a.is_empty() && a == words(b)
}

/// Text of at most `most` bytes, with every run of whitespace or control
/// characters one space.
fn add(to: &mut String, text: &str, most: usize) {
    for c in text.chars() {
        let c = if c.is_control() || c.is_whitespace() {
            ' '
        } else {
            c
        };
        if to.len() + c.len_utf8() > most || (c == ' ' && to.ends_with(' ')) {
            continue;
        }
        to.push(c);
    }
}

/// `text` added to the end of `to`, as [`add`] does, and only the newest
/// `most` bytes of the two kept, cut at a character.
fn keep_end(to: &mut String, text: &str, most: usize) {
    add(to, text, usize::MAX);
    if to.len() > most {
        let mut from = to.len() - most;
        while !to.is_char_boundary(from) {
            from += 1;
        }
        to.drain(..from);
    }
}

impl Thread {
    pub const fn new() -> Self {
        Self {
            exchanges: VecDeque::new(),
            pending_recent: None,
            answered_recent: None,
            heard: String::new(),
            heard_at: None,
            heard_done: false,
            changed: false,
            unsaid: None,
            cut: None,
            calls: crate::not_speech::CallsLeftOut::new(),
            whose: None,
            named: None,
            opened_for: None,
            admitted: Vec::new(),
            note: None,
            held: None,
            count_only: None,
            quoted: None,
            lines: VecDeque::new(),
            calling: VecDeque::new(),
            kept_for: VecDeque::new(),
            private: VecDeque::new(),
            closed_at: None,
            closed_request: None,
            let_go: VecDeque::new(),
            look: None,
        }
    }

    /// Who is at the lamp now, as the worker counts it: a memory id, or
    /// `None` for nobody known. It decides whose session it is.
    pub fn at_lamp(&mut self, whose: Option<String>) {
        self.whose = whose;
    }

    /// Whom the eyes name at the lamp as the voice starts, before its first
    /// session opens, so that session is theirs. Opened for nobody, it was
    /// renewed for them the moment it was ready: the 4 `server_go_away`
    /// drops 0 s after a start on lamp-52e6 on 15 October.
    pub fn at_start(&mut self, known: Option<&str>) {
        let id = known.map(crate::known_faces::memory_person);
        self.whose.clone_from(&id);
        self.named = id;
    }

    /// Whom the eyes name at the lamp at this moment, fresh: a memory id,
    /// or `None`. A new exchange is theirs, as the memory files it; the
    /// counted person's ([`Self::at_lamp`]) only when nobody is named. So
    /// what someone says in another's place, before they count as the one
    /// at the lamp ([`crate::known_faces::SOMEONE_ELSE_AFTER`]) or whether
    /// they ever do, is theirs, and never told to the one before (the
    /// reviewer on #1100). A face kept under two names splits its thread
    /// between them, as its memory already is.
    pub fn seen_now(&mut self, named: Option<String>) {
        self.named = named;
    }

    /// Whom a session opened now would be for. Someone else known: them.
    /// Nobody known after someone was: still that person while anything
    /// was said at the lamp (an exchange) in the last two minutes, since a known person
    /// who keeps talking while turned away from the eyes is not recognised
    /// and must not lose their conversation; the room's after that.
    fn session_person(&self, now: Instant) -> Option<String> {
        // Lines admitted for someone known, lately ([`Self::admitted`]):
        // one person's, then theirs, before the count of who is at the lamp
        // catches up. Two or more known people taking turns: the room's, so
        // neither is told the other's things and no line is dropped at each
        // change of speaker (the reviewer's P2 on #1865).
        let mut lately = self
            .admitted
            .iter()
            .filter(|(_, at)| now.saturating_duration_since(*at) < QUIET_BEFORE_ROOM);
        match (lately.next(), lately.next()) {
            (Some((person, _)), None) => return Some(person.clone()),
            (Some(_), Some(_)) => return None,
            _ => {}
        }
        if self.whose.is_some() || self.opened_for.is_none() {
            return self.whose.clone();
        }
        let said = self.exchanges.back().map(|last| last.at);
        if said.is_some_and(|at| now.saturating_duration_since(at) < QUIET_BEFORE_ROOM) {
            self.opened_for.clone()
        } else {
            None
        }
    }

    /// The person at the lamp is not the one the session was opened for.
    pub fn switch_due(&self, now: Instant) -> bool {
        self.session_person(now) != self.opened_for
    }

    /// Whether to open a new session for the person at the lamp now: only
    /// between turns, with no request open and none of an answer still to
    /// be handed on. A change during a turn waits for its end.
    pub fn switch_now(&self, turn_open: bool, output_pending: bool, now: Instant) -> bool {
        self.switch_due(now) && !turn_open && !output_pending
    }

    /// A session is being opened now, for whoever is at the lamp: returns
    /// whether that is someone other than the last session's.
    pub fn opening(&mut self, now: Instant) -> bool {
        let person = self.session_person(now);
        let changed = person != self.opened_for;
        self.opened_for = person;
        // A written request waiting for its answer is answered for this
        // session's person.
        if let Some(pending) = self.note.as_mut() {
            pending.whose = self.opened_for.clone();
        }
        changed
    }

    /// A spoken line was admitted for `person`, a memory id
    /// (`LAMP_LIVE_SCOPED_SESSION`, [`crate::scoped_session`]): for the next
    /// two minutes the session is theirs, or the room's while someone else
    /// known has spoken too, and a session opened otherwise is opened again
    /// between turns. Returns whether the session now open is someone
    /// else's, so the line must not go into it.
    pub fn admitted(&mut self, person: &str, now: Instant) -> bool {
        self.admitted.retain(|(other, at)| {
            other != person && now.saturating_duration_since(*at) < QUIET_BEFORE_ROOM
        });
        self.admitted.push((person.to_owned(), now));
        crate::scoped_session::refuses(Some(person), self.opened_for.as_deref())
    }

    /// The camera was closed or changed: who a line was admitted for is
    /// no longer known.
    pub fn admitted_unknown(&mut self) {
        self.admitted.clear();
    }

    /// Whom the session being opened is for.
    pub fn opened_for(&self) -> Option<&str> {
        self.opened_for.as_deref()
    }

    /// Take the thread from `path` if the file is newer than what this
    /// holds: another voice route wrote it while this one was away. Says
    /// whether it did. A file that cannot be read changes nothing.
    // ponytail: the file's modification time, not a stamp inside it. A
    // filesystem clock a few ms coarse, or the wall clock stepped back, can
    // only miss a reload, never bring back what was forgotten; a generation
    // stamp in the file if that ever matters.
    pub fn reload(&mut self, path: &Path, now: Instant, wall: SystemTime) -> bool {
        let Some(at) = modified(path).filter(|at| self.held.is_none_or(|held| *at > held)) else {
            return false;
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return false;
        };
        // A file set aside is no thread taken: `false`, so the caller says
        // nothing more than the set-aside's own line (the reviewer on #1571).
        let (read, took) = match Self::read(&text, now, wall) {
            Ok(read) => (read, true),
            Err(why) => {
                set_aside(path, &why, text.len());
                (Self::new(), false)
            }
        };
        // Who is at the lamp and whom the session was opened for are this
        // process's own; each exchange keeps its `whose` through the file.
        let (whose, named, opened_for, admitted, note) = (
            self.whose.take(),
            self.named.take(),
            self.opened_for.take(),
            std::mem::take(&mut self.admitted),
            self.note.take(),
        );
        let (count_only, quoted, closed_at, closed_request) = (
            self.count_only,
            self.quoted,
            self.closed_at,
            self.closed_request,
        );
        let marks: Vec<_> = self
            .exchanges
            .iter()
            .filter(|exchange| exchange.held || exchange.summarized)
            .map(|exchange| {
                (
                    exchange.whose.clone(),
                    exchange.person.clone(),
                    exchange.lamp.clone(),
                    exchange.held,
                    exchange.summarized,
                )
            })
            .collect();
        let mut folded: Vec<_> = self
            .exchanges
            .iter()
            .filter_map(|exchange| {
                Some((
                    exchange.whose.clone(),
                    exchange.person.clone(),
                    exchange.lamp.clone(),
                    exchange.at,
                    exchange.folded?,
                ))
            })
            .collect();
        *self = read;
        // The file keeps no mark of a held, summarised or folded exchange:
        // the same exchange read back keeps this process's, whose notes
        // ([`crate::conversation_summary`]) are still here.
        for exchange in &mut self.exchanges {
            if let Some((.., held, summarized)) = marks.iter().find(|(whose, person, lamp, ..)| {
                *whose == exchange.whose && *person == exchange.person && *lamp == exchange.lamp
            }) {
                exchange.held |= held;
                exchange.summarized |= summarized;
            }
            // A folded mark only on the very exchange it was set on: its
            // time too, the nearest, each mark once. A newer exchange of the
            // same scope and words ("Yes.") is not held by the note.
            let apart = |at: Instant| {
                exchange
                    .at
                    .saturating_duration_since(at)
                    .max(at.saturating_duration_since(exchange.at))
            };
            if let Some(index) = folded
                .iter()
                .enumerate()
                .filter(|(_, (whose, person, lamp, at, _))| {
                    *whose == exchange.whose
                        && *person == exchange.person
                        && *lamp == exchange.lamp
                        && apart(*at) <= SAME_EXCHANGE_WITHIN
                })
                .min_by_key(|(_, (.., at, _))| apart(*at))
                .map(|(index, _)| index)
            {
                exchange.folded = Some(folded.swap_remove(index).4);
            }
        }
        self.whose = whose;
        self.named = named;
        self.opened_for = opened_for;
        self.admitted = admitted;
        self.note = note;
        // The sentence in hand stays out of a thread read meanwhile.
        self.count_only = count_only;
        self.quoted = quoted;
        // The close is this process's too: a thread read back keeps it, so
        // the exchanges before it stay out of a conversation going on.
        self.closed_at = closed_at;
        self.closed_request = closed_request;
        self.held = Some(at);
        took
    }

    /// This process has just written the thread to `path`: what is in the
    /// file now is what it holds.
    pub fn wrote(&mut self, path: &Path) {
        self.held = self.held.max(modified(path));
    }

    /// The exchanges still worth telling, as the file's text, if anything
    /// has changed since the last time this was asked.
    pub fn save(&mut self, now: Instant, wall: SystemTime) -> Option<String> {
        if !std::mem::take(&mut self.changed) {
            return None;
        }
        let wall_ms = wall.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64;
        let kept: Vec<Kept> = self
            .exchanges
            .iter()
            .filter(|exchange| {
                now.saturating_duration_since(exchange.at) <= REMEMBERED_FOR
                    && (exchange.lamp.chars().any(char::is_alphanumeric) || exchange.unheard)
                    // Let go (`LAMP_LATE_ANSWER_LET_GO`): not told after a
                    // restart either.
                    && !exchange.let_go
            })
            .map(|exchange| Kept {
                at_unix_ms: wall_ms
                    .saturating_sub(now.saturating_duration_since(exchange.at).as_millis() as u64),
                person: exchange.person.clone(),
                lamp: exchange.lamp.clone(),
                whose: exchange.whose.clone(),
                written: exchange.written.clone(),
                held: exchange.held,
            })
            .collect();
        serde_json::to_string(&kept).ok()
    }

    /// A thread from the file's text: what in it is from the last ten
    /// minutes, cut to the usual lengths. Text that is not such a file, or
    /// that claims to be from the future, gives an empty thread.
    pub fn load(text: &str, now: Instant, wall: SystemTime) -> Self {
        Self::read(text, now, wall).unwrap_or_else(|_| Self::new())
    }

    /// [`Self::load`], saying why when the text is not a thread file this
    /// build can read (#1505), so the file can be set aside rather than
    /// silently forgotten. A wall clock before 1970 is no fault of the file:
    /// an empty thread, read.
    pub fn read(text: &str, now: Instant, wall: SystemTime) -> Result<Self, String> {
        let mut thread = Self::new();
        // The error's kind and place, never its message, which can quote a
        // value from the file (the reviewer on #1571).
        let kept = serde_json::from_str::<Vec<Kept>>(text).map_err(|error| {
            format!(
                "{:?} at line {} column {}",
                error.classify(),
                error.line(),
                error.column()
            )
        })?;
        let Ok(wall) = wall.duration_since(UNIX_EPOCH) else {
            return Ok(thread);
        };
        let wall_ms = wall.as_millis() as u64;
        let from = kept.len().saturating_sub(EXCHANGES * PEOPLE);
        for (index, kept) in kept.into_iter().enumerate().skip(from) {
            let Some(age) = wall_ms
                .checked_sub(kept.at_unix_ms)
                .map(Duration::from_millis)
            else {
                continue;
            };
            let Some(at) = now.checked_sub(age).filter(|_| age <= REMEMBERED_FOR) else {
                continue;
            };
            // Only a memory id ([`crate::remember::person_id`]) is whose.
            if kept.whose.as_ref().is_some_and(|whose| {
                whose.len() > 32
                    || !whose
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            }) {
                continue;
            }
            let (mut person, mut lamp) = (String::new(), String::new());
            add(&mut person, &kept.person, PERSON_BYTES);
            add(&mut lamp, &kept.lamp, LAMP_BYTES);
            thread.exchanges.push_back(Exchange {
                // Never the number of a request this process will make.
                request: u64::MAX - index as u64,
                at,
                person,
                unheard: lamp.trim() == crate::said_as_heard::CUT,
                cut: lamp.trim_end().ends_with(crate::said_as_heard::CUT),
                tail: lamp.clone(),
                lamp,
                // The process that wrote the file handed it on.
                journalled: true,
                summarized: false,
                folded: None,
                held: kept.held,
                let_go: false,
                whose: kept.whose,
                written: kept.written.map(|text| {
                    let mut written = String::new();
                    add(&mut written, &text, PERSON_BYTES);
                    written
                }),
                kept_for: None,
                named: None,
                calls: Vec::new(),
            });
        }
        Ok(thread)
    }

    /// The line in hand is onboarding's sentence (#1803), or with `None`
    /// it is not: while it is, nothing heard is kept, and nothing of the
    /// lamp's answer to it either, so its words reach no exchange, no file,
    /// no journal and no later prompt. Set just after its Start; a Start
    /// clears it.
    pub fn count_only(&mut self, request: Option<u64>) {
        self.count_only = request;
    }

    /// Request `request` is an add-on's quoted line (#2530 part 2c):
    /// nothing the lamp says of it is kept, so no later turn is told it
    /// (the reviewer-lead on #2675). What a person says meanwhile is
    /// theirs, kept as ever, and an onboarding sentence stays marked.
    pub fn quoted(&mut self, request: u64) {
        self.quoted = Some(request);
    }

    /// A piece of what the provider heard a person say.
    pub fn person(&mut self, text: &str, finished: bool, now: Instant) {
        if self.count_only.is_some() {
            return;
        }
        // A sign-in's code or email is never kept (#1676).
        let text = &crate::sign_in::scrub(text);
        // Something new after something that was never answered: the old
        // was not said to the lamp.
        let stale = self
            .heard_at
            .is_some_and(|at| now.saturating_duration_since(at) > ASKED_WITHIN);
        if self.heard_done || stale {
            self.heard.clear();
            self.heard_done = false;
        }
        // A new line begins: a write waiting for its "send" counts it
        // (`crate::services`), so only the very next line can send it. The
        // person's words come with no request: never taken off as an echo.
        if self.heard.trim().is_empty() && text.chars().any(char::is_alphanumeric) {
            crate::services::line_began(None, now);
        }
        add(&mut self.heard, text, PERSON_BYTES);
        // Scrubbed joined too: a code or an account split across pieces is
        // whole only here (Jarvis's P2 on #2137).
        self.heard = crate::sign_in::scrub_piece(&self.heard);
        self.heard_at = Some(now);
        self.heard_done = finished;
    }

    /// The line of `request`'s words are told (`second_provider`, before
    /// they go out as the person's): a write waiting for its "send" counts
    /// it with its request, the only kind of line it takes off when held as
    /// the lamp's echo ([`Self::own_echo_held`]).
    pub fn line_heard(&mut self, request: u64, now: Instant) {
        crate::services::line_began(Some(request), now);
    }

    /// The line of `request` was held as the lamp's own words heard back
    /// (`second_provider`, `own_echo`): a write waiting for its "send" does
    /// not count it as the person's (`crate::services`), if it counted it
    /// with its request ([`Self::line_heard`]).
    pub fn own_echo_held(&mut self, request: u64) {
        crate::services::own_echo_held(request);
    }

    /// The words heard in the line `request` answers, as far as the thread
    /// knows them: its exchange's, once the lamp has begun answering it,
    /// else what has been heard since the last answer, within the time an
    /// answer counts as asked. `None` for nothing heard (#2176, row 10).
    ///
    /// A line held for the request ([`Self::line_of`]) is its words first:
    /// the next line heard replaces what is pending, so a forget asked by
    /// one person never runs on another's next words (#3113, El's P2 on
    /// #3127).
    pub fn heard_for(&self, request: u64, now: Instant) -> Option<String> {
        let held = self
            .lines
            .iter()
            .rev()
            .find(|(held, _)| *held == request)
            .map(|(_, line)| line.trim());
        let exchange = self.exchanges.iter().rev().find(|e| e.request == request);
        let heard = match (held, exchange) {
            (Some(held), _) => held,
            (None, Some(exchange)) => exchange.person.trim(),
            (None, None)
                if self
                    .heard_at
                    .is_some_and(|at| now.saturating_duration_since(at) <= ASKED_WITHIN) =>
            {
                self.heard.trim()
            }
            (None, None) => "",
        };
        heard
            .chars()
            .any(char::is_alphanumeric)
            .then(|| heard.to_owned())
    }

    /// The words of `request`'s own line only: the line held for it
    /// ([`Self::line_of`]) or its exchange's, never the newest words heard
    /// since the last answer, which may be another utterance's. `None`
    /// when neither is known. For a check that refuses a call on what was
    /// heard (#6527's `whole_ask`): a false refusal from another person's
    /// line is worse than no check (#6537, the Reviewer-lead's P3).
    pub fn heard_in_own_line(&self, request: u64) -> Option<String> {
        let held = self
            .lines
            .iter()
            .rev()
            .find(|(held, _)| *held == request)
            .map(|(_, line)| line.trim());
        let heard = held.or_else(|| {
            self.exchanges
                .iter()
                .rev()
                .find(|e| e.request == request)
                .map(|exchange| exchange.person.trim())
        })?;
        heard
            .chars()
            .any(char::is_alphanumeric)
            .then(|| heard.to_owned())
    }

    /// `request`'s own line is `words` (#3113), held for [`Self::heard_for`]
    /// whatever is heard next; the first held for a request stays.
    pub fn line_of(&mut self, request: u64, words: &str) {
        if self.lines.iter().any(|(held, _)| *held == request) {
            return;
        }
        let words = crate::sign_in::scrub(words);
        self.pending_recent = Some(RecentTurn::new(request, &words, Instant::now()));
        let mut line = String::new();
        add(&mut line, &words, PERSON_BYTES);
        if self.lines.len() == LINES {
            self.lines.pop_front();
        }
        self.lines.push_back((request, line));
    }

    /// [`Self::line_of`] with what the thread gives for `request` now, if it
    /// gives words: for a route whose lines come without their request (the
    /// Live route), at its first call, before anything else is heard.
    pub fn hold_line(&mut self, request: u64, now: Instant) {
        if let Some(words) = self.heard_for(request, now) {
            self.line_of(request, &words);
        }
    }

    /// The note of written request `request`: kept with the answer to that
    /// request alone, for the person it is answered for, apart from what
    /// anyone said. An answer to any later request drops it unused (the
    /// request was retired or failed), and so does a forgetting.
    pub fn written(&mut self, request: u64, text: &str) {
        let scope = self.whose.clone().or_else(|| self.opened_for.clone());
        self.written_for(request, text, scope.as_deref());
    }

    /// Keep a written note under its admitted scope, including explicit room scope.
    pub fn written_for(&mut self, request: u64, text: &str, scope: Option<&str>) {
        let text = &crate::sign_in::scrub(text);
        let mut note = String::new();
        add(&mut note, text, PERSON_BYTES);
        self.note = Some(Pending {
            request,
            whose: scope.map(str::to_owned),
            note,
        });
    }

    /// The pending note, if it is `request`'s and `whose`'s; a note of an
    /// earlier request is dropped, one of a later request is kept.
    fn note_for(&mut self, request: u64, whose: &Option<String>) -> Option<String> {
        match self.note.take() {
            Some(pending) if pending.request > request => {
                self.note = Some(pending);
                None
            }
            Some(pending) if pending.request == request && &pending.whose == whose => {
                Some(pending.note)
            }
            _ => None,
        }
    }

    /// A piece of what the lamp said in answer `request`.
    pub fn lamp(&mut self, request: u64, text: &str, now: Instant) {
        let scope = self
            .named
            .clone()
            .or_else(|| self.whose.clone())
            .or_else(|| self.opened_for.clone());
        self.lamp_for(request, text, now, scope.as_deref());
    }

    /// [`Self::lamp_for`], and a room's answer whose line was narrowed with
    /// the admitted known person's face alone in view (`named`,
    /// `ScopeLease::named_for_reply`) marks its exchange as said in their
    /// conversation ([`Self::going_on_with`]). lamp-06c1, 5 Nov, S4: the
    /// owner-only name rule kept Olivia's opening line as the room's, her
    /// face alone in view, so her car line just after, off camera, found no
    /// conversation of hers going on and was not carried.
    pub fn lamp_for_named(
        &mut self,
        request: u64,
        text: &str,
        now: Instant,
        scope: Option<&str>,
        named: Option<&str>,
    ) {
        self.lamp_for(request, text, now, scope);
        let Some(person) = named.filter(|_| scope.is_none()) else {
            return;
        };
        if let Some(exchange) = self
            .exchanges
            .iter_mut()
            .rev()
            .find(|exchange| exchange.request == request)
            .filter(|exchange| exchange.whose.is_none())
        {
            exchange.named = Some(person.to_owned());
        }
    }

    /// Attribute an answer to its admitted scope rather than a later face observation.
    pub fn lamp_for(&mut self, request: u64, text: &str, now: Instant, scope: Option<&str>) {
        let words = text;
        let text = &crate::sign_in::scrub(text);
        // The name of a function said where it should have been called is
        // not something the lamp said: neither that piece nor what follows
        // it in the same answer is kept, told again or taken for a
        // conversation going on.
        let guard = if self.unsaid == Some(request) {
            Some("it opened with a function's name")
        } else if self.count_only == Some(request) {
            Some("onboarding's sentence")
        } else if self.quoted == Some(request) {
            Some("an add-on's quoted line")
        } else if self.cut == Some(request) {
            // An answer cut, kept as what was heard of it: what it still
            // sends was never heard.
            Some("its answer was cut")
        } else {
            None
        };
        if let Some(guard) = guard {
            // Journalled while a skill's yes waits (#6715).
            if let Some(line) = crate::skill_write_yes::skipped_line(request, guard) {
                eprintln!("{line}");
            }
            return;
        }
        // A write waiting for its "send" hears what the lamp said of its
        // read-back, as said, and of any other request (`crate::services`).
        crate::services::lamp_said(request, words, now);
        // A made skill's writes waiting for a yes hear its say-back so
        // (`crate::skill_write_yes`).
        crate::skill_write_yes::lamp_said(request, words);
        // So does a made skill's clash waiting for the person's choice, its
        // question (`crate::made_clash`).
        crate::made_clash::lamp_said(request, words);
        // So does a seen activity offer, its disclosure (`crate::seen_yes`).
        crate::seen_yes::lamp_said(request, words);
        // The owner asked whether the lamp may learn their voice: the ask
        // said, and the line after it answered (`crate::owner_voice`).
        if crate::owner_voice::waits_for_answer() {
            let heard = self.heard_for(request, now);
            crate::owner_voice::lamp_answered(request, heard.as_deref(), words, now);
        }
        // A look's words go on in the exchange that asked it, as one, when
        // it is still the newest, not handed on, and in the same scope
        // (`LAMP_LOOK_KEPT_WITH_ASK`): what was asked, "Let me look.", and
        // what the lamp saw.
        let goes_on_in_ask = self.look.is_some_and(|(asking, look)| {
            look == Some(request)
                && self.exchanges.back().is_some_and(|last| {
                    last.request == asking && !last.journalled && last.whose.as_deref() == scope
                })
        });
        let opening =
            !goes_on_in_ask && self.exchanges.back().map(|last| last.request) != Some(request);
        if opening && crate::not_speech::names_a_function(text) {
            self.unsaid = Some(request);
            // Nothing of this answer is kept: said so with
            // `LAMP_MEMORY_LOOKUP_DEBUG` on (#9674's no-answer rows).
            if let Some(line) = crate::remember::exchange_lost_line(
                Some(request),
                "its answer opened with a function's name",
            ) {
                eprintln!("lamp-voice provider: {line}");
            }
            return;
        }
        // A whole call later in an answer is left out, in however many
        // pieces it came, the rest kept.
        if !self.calls.keeps(request, text) {
            return;
        }
        if opening {
            // Another exchange opens: a look waited for is over, and its
            // asking exchange is handed on as any other.
            if self.look.is_some_and(|(asking, _)| asking != request) {
                self.look = None;
            }
            let asked = self
                .heard_at
                .is_some_and(|at| now.saturating_duration_since(at) <= ASKED_WITHIN);
            let person = if asked {
                std::mem::take(&mut self.heard)
            } else {
                String::new()
            };
            self.heard.clear();
            self.heard_at = None;
            self.heard_done = false;
            // Each person's last EXCHANGES; with nobody ever known, the
            // room's are all there is. The person the eyes name now; nobody
            // named, the one counted; nobody known while a person's session
            // goes on: theirs.
            let whose = scope.map(str::to_owned);
            // A whole line is only attached to its own admitted request. A newer
            // exchange retires the previous long entry, even in another scope.
            self.answered_recent = if self
                .pending_recent
                .as_ref()
                .is_some_and(|line| line.request == request)
            {
                self.pending_recent.take().filter(|line| {
                    now.saturating_duration_since(line.at) <= REMEMBERED_FOR
                        && !self.private.contains(&request)
                        && !self.let_go.contains(&request)
                })
            } else {
                None
            };
            if let Some(line) = self.answered_recent.as_mut() {
                line.at = now;
                line.whose.clone_from(&whose);
            }
            let theirs = self.exchanges.iter().filter(|e| e.whose == whose);
            if theirs.count() == EXCHANGES {
                if let Some(oldest) = self.exchanges.iter().position(|e| e.whose == whose) {
                    self.exchanges.remove(oldest);
                }
            } else if self.exchanges.len() == EXCHANGES * PEOPLE {
                self.exchanges.pop_front();
            }
            let written = self.note_for(request, &whose);
            let calls = self
                .calling
                .iter()
                .position(|(held, _)| *held == request)
                .and_then(|at| self.calling.remove(at))
                .map(|(_, calls)| calls)
                .unwrap_or_default();
            // A room's line only: a person's own exchange is theirs already.
            let kept_for = self
                .kept_for
                .iter()
                .position(|(held, _)| *held == request)
                .and_then(|at| self.kept_for.remove(at))
                .map(|(_, person)| person)
                .filter(|_| whose.is_none());
            self.exchanges.push_back(Exchange {
                request,
                at: now,
                person,
                lamp: String::new(),
                tail: String::new(),
                journalled: false,
                summarized: false,
                folded: None,
                held: false,
                unheard: false,
                cut: false,
                let_go: self.let_go.contains(&request),
                whose,
                written,
                calls,
                kept_for,
                named: None,
            });
        }
        let private = self.private.contains(&request);
        if let Some(last) = self.exchanges.back_mut() {
            if private {
                // A service's read: none of what the lamp said of it.
                hide(last);
                self.changed = true;
                return;
            }
            add(&mut last.lamp, text, LAMP_BYTES);
            keep_end(&mut last.tail, text, TAIL_BYTES);
            // Scrubbed joined too (Jarvis's P2 on #2137).
            last.lamp = crate::sign_in::scrub_piece(&last.lamp);
            last.tail = crate::sign_in::scrub_piece(&last.tail);
            self.changed = true;
        }
    }

    /// Request `request`'s turn ran function `name` with `args` (an empty
    /// object for none), and it was not refused (`LAMP_HISTORY_KEEPS_CALLS`,
    /// `Engine::keeping_calls`): kept with the request's exchange, so a
    /// later turn is told the call, with those arguments, and the lamp's
    /// words ([`Recent::calls`]). Arguments past [`KEPT_ARGS_BYTES`] are
    /// never kept, nor the call with them. A call that comes before any of
    /// the lamp's words waits for its exchange to open, wherever
    /// [`Self::lamp_for`] files it; a request that never says a kept word
    /// (one whose words are not kept, a gone scope's, a silent one) is
    /// never told, nor are its calls.
    pub fn called(&mut self, request: u64, name: &str, args: &serde_json::Value) {
        self.called_told(request, name, args, None);
    }

    /// [`Self::called`], its result told as `result` ([`KeptCall::result`])
    /// when given: a service write's status, so a later turn sees that a
    /// read-back or a "done" came from a call (lamp-06c1 at 11913, 11 Nov:
    /// with each earlier write kept as words alone, the second write of a
    /// kind in a conversation was read back by the model itself, no call).
    pub fn called_told(
        &mut self,
        request: u64,
        name: &str,
        args: &serde_json::Value,
        result: Option<&'static str>,
    ) {
        if name.is_empty() || name.len() > NAME_BYTES || args.to_string().len() > KEPT_ARGS_BYTES {
            return;
        }
        let keep = |calls: &mut Vec<Called>| {
            if calls.len() < CALLS
                && !calls
                    .iter()
                    .any(|(called, with, told)| called == name && with == args && *told == result)
            {
                calls.push((name.to_owned(), args.clone(), result));
            }
        };
        if let Some(exchange) = self
            .exchanges
            .iter_mut()
            .rev()
            .find(|exchange| exchange.request == request)
        {
            keep(&mut exchange.calls);
            return;
        }
        match self.calling.iter_mut().find(|(held, _)| *held == request) {
            Some((_, calls)) => keep(calls),
            None => {
                if self.calling.len() == LINES {
                    self.calling.pop_front();
                }
                let mut calls = Vec::new();
                keep(&mut calls);
                self.calling.push_back((request, calls));
            }
        }
    }

    /// Request `request`'s line, the room's, kept or corrected a thing in
    /// `person`'s memory by the one-face rule (`LAMP_PERSON_SCOPE_ONE_FACE`,
    /// [`crate::memory_scope::ScopeLease::take_by_one_face`]): its exchange
    /// is told in their later turns too, as said in the room
    /// ([`Self::recent_with_room_lines`]), so what their memory now holds
    /// is never older than what their history says (lamp-06c1, 5 Nov, the
    /// bike lock: the correction to 315 was filed only as the room's, and
    /// Olivia's next turn, told her own thread's 486, said 486). A
    /// request whose exchange is not open yet is held for it; one opened as
    /// a person's own is theirs already, and nothing changes.
    pub fn kept_for(&mut self, request: u64, person: &str) {
        if let Some(exchange) = self
            .exchanges
            .iter_mut()
            .rev()
            .find(|exchange| exchange.request == request)
        {
            if exchange.whose.is_none() {
                exchange.kept_for = Some(person.to_owned());
            }
            return;
        }
        self.kept_for.retain(|(held, _)| *held != request);
        if self.kept_for.len() == LINES {
            self.kept_for.pop_front();
        }
        self.kept_for.push_back((request, person.to_owned()));
    }

    /// Whose keep request `request`'s room's line was marked as
    /// ([`Self::kept_for`]), held or on its exchange: for tests.
    #[cfg(test)]
    pub(crate) fn kept_for_of(&self, request: u64) -> Option<&str> {
        self.kept_for
            .iter()
            .find(|(held, _)| *held == request)
            .map(|(_, person)| person.as_str())
            .or_else(|| {
                self.exchanges
                    .iter()
                    .find(|exchange| exchange.request == request)
                    .and_then(|exchange| exchange.kept_for.as_deref())
            })
    }

    /// `LAMP_LOOK_KEPT_WITH_ASK`: request `asking`'s spoken turn asked for
    /// a look by the route's own call. Its exchange waits, while it is the
    /// newest, for the look's words ([`Self::look_turn`]), and is handed on
    /// with them as one exchange at the look's end ([`Self::finished`]):
    /// said = the question, answer = "Let me look." and what the lamp saw.
    /// Any other exchange opening, the look let go, or a forgetting ends the
    /// wait, and it is handed on as it stands.
    pub fn look_asked(&mut self, asking: u64) {
        self.look = Some((asking, None));
    }

    /// The look `asking` asked for is request `look`'s turn: its words go on
    /// in `asking`'s exchange ([`Self::look_asked`]). Nothing unless that
    /// look is waited for.
    pub fn look_turn(&mut self, look: u64, asking: u64) {
        if let Some((waiting, turn)) = self.look.as_mut()
            && *waiting == asking
        {
            *turn = Some(look);
        }
    }

    /// The look `asking` asked for will not go on in its exchange: dropped,
    /// another turn began, or its scope is not the asker's. Its exchange is
    /// handed on as it stands.
    pub fn look_let_go(&mut self, asking: u64) {
        if self.look.is_some_and(|(waiting, _)| waiting == asking) {
            self.look = None;
        }
    }

    /// Whether `request`'s exchange waits for its look's words
    /// ([`Self::look_asked`]): what its calls gave stays for it.
    pub fn waits_for_look(&self, request: u64) -> bool {
        self.look.is_some_and(|(asking, _)| asking == request)
    }

    /// The exchanges that are over and were not given out before, for the
    /// lamp's memory ([`crate::remember`]): every one but the newest, and
    /// the newest too when `done` is its request. Each with its request,
    /// how long ago it began, what was said, and its originally bound scope.
    /// An answer with no word in it is passed over: it is not something
    /// the lamp said.
    pub fn finished(&mut self, done: u64, now: Instant) -> Vec<FinishedExchange> {
        let newest = self.exchanges.back().map(|last| last.request);
        // A look's end hands on the exchange that asked it, its words in
        // it; until then that exchange, the newest, waits (`Self::look_asked`).
        let look = self.look;
        let looked = look.and_then(|(asking, look)| (look == Some(done)).then_some(asking));
        let waits = look
            .filter(|(_, look)| *look != Some(done))
            .map(|(asking, _)| asking);
        if looked.is_some() {
            self.look = None;
        }
        self.exchanges
            .iter_mut()
            .filter(|exchange| {
                !exchange.journalled
                    && (Some(exchange.request) != newest
                        || (exchange.request == done && waits != Some(done))
                        || Some(exchange.request) == looked)
            })
            .filter_map(|exchange| {
                exchange.journalled = true;
                (exchange.lamp.chars().any(char::is_alphanumeric) || exchange.unheard).then(|| {
                    FinishedExchange {
                        request: exchange.request,
                        age: now.saturating_duration_since(exchange.at),
                        heard: exchange.person.trim().to_owned(),
                        said: exchange.lamp.trim().to_owned(),
                        whose: exchange.whose.clone(),
                    }
                })
            })
            .collect()
    }

    /// The lamp's words for `request` were never said: the request was
    /// given up before its answer could be played (its end was sent early,
    /// and the person went on). Its exchange is dropped, and what the person
    /// had said before it waits again, as heard, for the answer that
    /// follows, before anything heard since.
    pub fn unsay(&mut self, request: u64) {
        self.drop_recent(request);
        let Some(index) = self
            .exchanges
            .iter()
            .rposition(|exchange| exchange.request == request)
        else {
            return;
        };
        let exchange = self.exchanges.remove(index).expect("found above");
        if self.unsaid == Some(request) {
            self.unsaid = None;
        }
        let mut heard = exchange.person;
        if !self.heard.is_empty() {
            add(&mut heard, " ", PERSON_BYTES);
            add(&mut heard, &self.heard, PERSON_BYTES);
        }
        self.heard = heard;
        self.heard_at = Some(self.heard_at.map_or(exchange.at, |at| at.max(exchange.at)));
        // Whatever comes next of what they say belongs with it.
        self.heard_done = false;
        self.changed = true;
    }

    /// `LAMP_LATE_ANSWER_LET_GO=on` (`Engine::letting_go_late_answers`):
    /// `request`'s turn ended, cut by a newer line or otherwise, on its
    /// holding line, the words it said before calling a function, with no
    /// words after that function's round. Its exchange stays (the person's
    /// line is still journalled, and the conversation goes on as it did),
    /// but is left out of every later turn's history: the messages, the
    /// thread's text and the running summary, and the file. Told as an
    /// exchange answered only by "Let me search that.", the ask was
    /// answered by the next turn's model inside that turn (lamp-9adf,
    /// 17 Nov). A person who still wants it asks again. One whose exchange
    /// has not opened yet is let go as it opens.
    pub fn left_on_holding_line(&mut self, request: u64) {
        self.drop_recent(request);
        if let Some(exchange) = self
            .exchanges
            .iter_mut()
            .rev()
            .find(|exchange| exchange.request == request)
        {
            exchange.let_go = true;
            self.changed = true;
        }
        if !self.let_go.contains(&request) {
            if self.let_go.len() == LINES {
                self.let_go.pop_front();
            }
            self.let_go.push_back(request);
        }
    }

    /// The lamp's words for `request` are only `said`, what was played of its
    /// answer before a line or a Stop cut it (`LAMP_SAID_AS_HEARD`,
    /// [`crate::said_as_heard`]), and nothing more of that answer is kept.
    /// With no word played, the lamp's part is [`crate::said_as_heard::CUT`]
    /// and the exchange is still told and handed on, so the person's words
    /// are never lost with it (the reviewer's P2 on #2145). Nothing changes
    /// for an answer the thread doesn't hold.
    pub fn heard_only(&mut self, request: u64, said: &str) {
        self.drop_recent(request);
        self.cut = Some(request);
        // A read-back cut is no read-back: its write is never sent.
        crate::services::lamp_cut(request);
        crate::skill_write_yes::lamp_cut(request);
        crate::made_clash::lamp_cut(request);
        crate::seen_yes::lamp_cut(request);
        if self.private.contains(&request) {
            return;
        }
        let Some(exchange) = self
            .exchanges
            .iter_mut()
            .rev()
            .find(|exchange| exchange.request == request)
        else {
            return;
        };
        exchange.unheard = !said.chars().any(char::is_alphanumeric);
        exchange.cut = true;
        let said = if exchange.unheard {
            crate::said_as_heard::CUT
        } else {
            said
        };
        // A sign-in's code or account is never kept (#1676), here either.
        let said = &crate::sign_in::scrub_piece(said);
        exchange.lamp.clear();
        exchange.tail.clear();
        add(&mut exchange.lamp, said, LAMP_BYTES);
        keep_end(&mut exchange.tail, said, TAIL_BYTES);
        self.changed = true;
    }

    /// Drop everything: a person has had something forgotten, and what was
    /// said about it is not to be told to the next session.
    pub fn forget(&mut self) {
        // The write waiting for its send goes with what was said of it
        // (Thirteen's P2 on #5968).
        crate::services::forget_waiting();
        self.forget_talk();
    }

    /// [`Self::forget`] without the waiting service write: the thread and
    /// the running notes only, for a forget refused before the memory
    /// (`LAMP_MEMORY_FORGET_DROPS_TALK`, #10166), whose voice may not be the
    /// owner's who asked for that write.
    pub fn forget_talk(&mut self) {
        crate::conversation_summary::forget_all();
        self.exchanges.clear();
        self.pending_recent = None;
        self.answered_recent = None;
        self.lines.clear();
        self.calling.clear();
        self.kept_for.clear();
        self.let_go.clear();
        self.look = None;
        self.note = None;
        self.heard.clear();
        self.heard_at = None;
        self.heard_done = false;
        self.changed = true;
        // A file written before now holds what was forgotten.
        self.held = self.held.max(Some(SystemTime::now()));
    }

    /// Whether the thread holds an exchange of a request after `after` and
    /// before `before`: a turn between them (`remember::heard`'s "your last
    /// turn", the Reviewer-lead's P2 on #5607).
    pub fn answered_between(&self, after: u64, before: u64) -> bool {
        self.exchanges
            .iter()
            .any(|exchange| exchange.request > after && exchange.request < before)
    }

    /// [`Self::answered_between`], leaving out an exchange whose person's
    /// line `skip` takes (`remember::heard`'s yes said again, #8570).
    pub fn answered_between_but(
        &self,
        after: u64,
        before: u64,
        skip: impl Fn(&str) -> bool,
    ) -> bool {
        self.exchanges.iter().any(|exchange| {
            exchange.request > after && exchange.request < before && !skip(&exchange.person)
        })
    }

    /// [`Self::answered_between`], leaving out an exchange that answered
    /// request `after`'s own line in its place ([`Self::heard_in_own_line`]):
    /// its own line, or its person's words, the same words as `after`'s, in
    /// [`same_words`]'s fold (`remember::heard`'s done write answered in a
    /// later request's place, #8570), and one whose person's line `skip`
    /// takes, as [`Self::answered_between_but`].
    pub fn answered_between_but_in_place(
        &self,
        after: u64,
        before: u64,
        skip: impl Fn(&str) -> bool,
    ) -> bool {
        let own = self.heard_in_own_line(after);
        self.exchanges.iter().any(|exchange| {
            exchange.request > after
                && exchange.request < before
                && !skip(&exchange.person)
                && !own.as_deref().is_some_and(|own| {
                    let line = self.heard_in_own_line(exchange.request);
                    same_words(line.as_deref().unwrap_or(&exchange.person), own)
                })
        })
    }

    /// Whether the lamp's newest line before `request` ended in a question:
    /// then a bare answer ("23") is an answer to it (#926).
    pub fn lamp_asked(&self, request: u64) -> bool {
        self.lamp_question(request).is_some()
    }

    /// [`Self::lamp_asked`], its exchange begun no more than `within` before
    /// `now` (the clock [`Self::said_last_ago_but`] reads): a question the
    /// lamp still waits on. Exchanges drop by count, not age, so
    /// [`Self::lamp_asked`] alone holds an "Anything else?" for hours
    /// (`said_to_me`'s bare yes or no out of the window, the Reviewer-lead's
    /// HOLD on #7705).
    pub fn lamp_asked_within(&self, request: u64, now: Instant, within: Duration) -> bool {
        self.lamp_asked_ago(request, now)
            .is_some_and(|ago| ago <= within)
    }

    /// How long before `now` the exchange of [`Self::lamp_asked`]'s question
    /// began, none without one: journaled with `said_to_me`'s verdict so a
    /// saved journal gives a replay its `asked_s` (#7698, request 99).
    pub fn lamp_asked_ago(&self, request: u64, now: Instant) -> Option<Duration> {
        self.lamp_question(request)
            .map(|exchange| now.saturating_duration_since(exchange.at))
    }

    /// The words of [`Self::lamp_question`]: what a reply to it answers
    /// (#8182, the Reviewer-lead's P2 on #8274).
    pub fn lamp_question_said(&self, request: u64) -> Option<&str> {
        self.lamp_question(request)
            .map(|exchange| exchange.lamp.as_str())
    }

    /// The lamp's newest line before `request`, when it ended in a question.
    fn lamp_question(&self, request: u64) -> Option<&Exchange> {
        self.exchanges
            .iter()
            .rev()
            .filter(|exchange| exchange.request != request)
            .find(|exchange| exchange.lamp.chars().any(char::is_alphanumeric))
            .filter(|exchange| exchange.lamp.trim_end().ends_with('?'))
    }

    /// The person's lines that the lamp's questions just before `request`
    /// answered, newest first, one line each, joined: the run of exchanges
    /// before `request` whose lamp line ended in a question, each begun
    /// no more than `within` before `now`. An exchange with no words of the
    /// lamp is passed over; one that asked nothing, or is older, ends the
    /// run. `None` with no such exchange. For #8182: "Remind me at seven."
    /// → "What should I remind you about?" → "Take my pills." gave the
    /// time in the line the reply answers (Sixth's HOLD on #8274).
    pub fn asked_before(&self, request: u64, now: Instant, within: Duration) -> Option<String> {
        let mut said = Vec::new();
        for exchange in self.exchanges.iter().rev() {
            if exchange.request >= request || !exchange.lamp.chars().any(char::is_alphanumeric) {
                continue;
            }
            if !exchange.lamp.trim_end().ends_with('?')
                || now.saturating_duration_since(exchange.at) > within
            {
                break;
            }
            said.push(exchange.person.trim());
        }
        (!said.is_empty()).then(|| said.join("\n"))
    }

    /// [`Self::lamp_asked`], or with `by_its_end` (`LAMP_REMARKS`)
    /// [`Self::lamp_asked_by_its_end`] too. This also reaches the rule's
    /// other uses of `lamp_asked`: a short sound that answers the lamp
    /// (`SOUND_ANSWERS`) and the unclear check (#926).
    pub fn lamp_asked_with(&self, request: u64, by_its_end: bool) -> bool {
        self.lamp_asked(request) || by_its_end && self.lamp_asked_by_its_end(request)
    }

    /// [`Self::lamp_asked`] by how the lamp's newest line before `request`
    /// ended as it was said, not by what is kept of it: its last sentence
    /// ends with `?` or begins as a question does
    /// ([`crate::remarks::lamp_asked`], `LAMP_REMARKS`). A read-back longer
    /// than [`LAMP_BYTES`] lost its `?`, and Gemini's transcript of the
    /// lamp's words often has none.
    pub fn lamp_asked_by_its_end(&self, request: u64) -> bool {
        self.exchanges
            .iter()
            .rev()
            .filter(|exchange| exchange.request != request)
            .find(|exchange| exchange.lamp.chars().any(char::is_alphanumeric))
            .is_some_and(|exchange| crate::remarks::lamp_asked(&exchange.tail))
    }

    /// What the person said in the exchange the lamp's newest answer before
    /// `request` was, when that answer ended by offering to keep or change
    /// something ("Want me to keep that?", `offers`), it began within
    /// [`GOING_ON_FOR`] of `now` and it was `whose`'s, the scope the yes's
    /// `remember` writes to (`None`: the room's): the line a bare "yes" to
    /// the offer is about (#3504, N6). Never the face at the lamp: a yes
    /// from someone else must not keep another's words in their scope
    /// (Reviewer-three's P2 on #3683). `None` else, and for a note the lamp
    /// was given in writing.
    ///
    /// When that line itself only answers an earlier offer (`answers`: a
    /// bare "yes" the lamp met with a second offer, "Want me to keep that
    /// shoe size for you?", as with a carried yes on lamp-06c1 on
    /// 2026-11-04), the line that earlier offer was about, each offer held
    /// to the same tests; `None` when there is none. Never the bare answer.
    pub fn offered_line(
        &self,
        request: u64,
        whose: Option<&str>,
        now: Instant,
        offers: impl Fn(&str) -> bool,
        answers: impl Fn(&str) -> bool,
    ) -> Option<String> {
        let mut answered = self
            .exchanges
            .iter()
            .rev()
            .filter(|exchange| exchange.request != request)
            .filter(|exchange| exchange.lamp.chars().any(char::is_alphanumeric));
        loop {
            let offer = answered.next()?;
            let person = offer.person.trim();
            let offered = offer.whose.as_deref() == whose
                && offer.written.is_none()
                && now.saturating_duration_since(offer.at) <= GOING_ON_FOR
                && person.chars().any(char::is_alphanumeric)
                && crate::remarks::lamp_asked(&offer.tail)
                && offers(&offer.tail);
            if !offered {
                return None;
            }
            if !answers(person) {
                return Some(person.to_owned());
            }
        }
    }

    /// A paired computer ended its turn (`turn: "end"`): the conversation
    /// is over at `now`. The exchanges opened at or before it are kept (for
    /// memory, the journal and summaries) but no longer count for
    /// [`Self::going_on`], [`Self::going_on_with`] or
    /// [`Self::said_last_ago_but`]: the next room line needs a name, a turn
    /// or a tap. An exchange opened after it counts as before.
    pub fn close_conversation(&mut self, now: Instant) {
        self.pending_recent = None;
        self.answered_recent = None;
        // The events a calendar read kept expire with it
        // (`LAMP_SERVICE_READ_IDS_KEPT`).
        crate::service_read_ids::conversation_ended();
        // A look's asking exchange waits no longer (`LAMP_LOOK_KEPT_WITH_ASK`,
        // Twelve's P2 on #8019): the close drops the look.
        self.look = None;
        self.closed_at = Some(self.closed_at.map_or(now, |closed| closed.max(now)));
    }

    /// The person's own stop was answered as request `request` ("Okay, I'll
    /// stop there.", `crate::spoken_stop`): the conversation is over at
    /// `now`, as [`Self::close_conversation`] has it, and that request's own
    /// exchange (the person's stop and the lamp's line) keeps none going even
    /// if the line is written into the thread after this.
    pub fn close_conversation_with(&mut self, request: u64, now: Instant) {
        self.close_conversation(now);
        self.closed_request = Some(request);
    }

    /// When the conversation was last closed ([`Self::close_conversation`]).
    pub fn closed_at(&self) -> Option<Instant> {
        self.closed_at
    }

    /// Whether `exchange` may keep a conversation going: it opened after
    /// the last close, if any.
    fn after_close(&self, exchange: &Exchange) -> bool {
        self.closed_request != Some(exchange.request)
            && self.closed_at.is_none_or(|closed| exchange.at > closed)
    }

    /// Whether the lamp said something to someone so lately that a
    /// conversation may still be going on.
    /// How long ago the lamp last said words in the thread's exchanges, as
    /// [`Self::going_on`] counts them; `None` when it said none: for the
    /// journal (#1712).
    pub fn said_last_ago(&self, now: Instant) -> Option<Duration> {
        self.said_last_ago_but(now, &[])
    }

    /// [`Self::said_last_ago`], the lamp's answers to `but` left out
    /// (`LAMP_GOING_ON_NOT_OWN`).
    pub fn said_last_ago_but(&self, now: Instant, but: &[u64]) -> Option<Duration> {
        self.exchanges
            .iter()
            .filter(|exchange| !but.contains(&exchange.request))
            .filter(|exchange| exchange.lamp.chars().any(char::is_alphanumeric))
            .filter(|exchange| self.after_close(exchange))
            .map(|exchange| now.saturating_duration_since(exchange.at))
            .min()
    }

    /// The known person (a memory id) whose conversation is going on as
    /// `request` is heard: the newest exchange before it, one with words from
    /// the lamp or cut unheard, began within [`GOING_ON_FOR`] of `now` and is
    /// theirs (#4339), or the room's with their face alone in view, its
    /// reply told their name ([`Self::lamp_for_named`]). `None` for any
    /// other room's exchange, a quiet, or no exchange: an exchange of anyone
    /// else's after theirs ends it.
    pub fn going_on_with(&self, request: u64, now: Instant) -> Option<String> {
        self.going_on_how(request, now).map(|(person, _)| person)
    }

    /// [`Self::going_on_with`], and whether that conversation was only
    /// opened by a room's exchange named for them
    /// ([`Self::lamp_for_named`]): such a conversation carries a line's keep
    /// only (`ScopeLease::carry_keep_only`, Heron's P2 on #5448).
    pub fn going_on_how(&self, request: u64, now: Instant) -> Option<(String, bool)> {
        self.going_on_asked(request, now, None)
    }

    /// [`Self::going_on_how`], and with `asked` (the request whose answer
    /// was the lamp's question, and when that answer ended as played), the
    /// conversation's [`GOING_ON_FOR`] counts from that end, not the
    /// exchange's start, when that exchange is the newest: a skill's yes
    /// awaited after its say-back (`LAMP_SKILL_YES_CARRY`, #7148, as #6749
    /// C's thread window). Any newer exchange is judged as before.
    pub fn going_on_asked(
        &self,
        request: u64,
        now: Instant,
        asked: Option<(u64, Instant)>,
    ) -> Option<(String, bool)> {
        self.exchanges
            .iter()
            .rev()
            .filter(|exchange| exchange.request != request)
            .find(|exchange| exchange.lamp.chars().any(char::is_alphanumeric) || exchange.unheard)
            .filter(|exchange| {
                let from = match asked {
                    Some((asked, ended)) if asked == exchange.request => exchange.at.max(ended),
                    _ => exchange.at,
                };
                now.saturating_duration_since(from) <= GOING_ON_FOR
            })
            .filter(|exchange| self.after_close(exchange))
            .and_then(|exchange| match (&exchange.whose, &exchange.named) {
                (Some(whose), _) => Some((whose.clone(), false)),
                (None, Some(named)) => Some((named.clone(), true)),
                (None, None) => None,
            })
    }

    /// What the person said and what the lamp answered in the newest
    /// exchange with the lamp's words, the answers to `but` and `request`
    /// left out (`LAMP_UNTIED_GOING_ON`): what a line going on may be tied
    /// to. The answer is its kept start and its end ([`TAIL_BYTES`]), so a
    /// word near the end of a long answer still ties.
    pub fn said_last_but(&self, request: u64, but: &[u64]) -> Option<(String, String)> {
        self.exchanges
            .iter()
            .rev()
            .filter(|exchange| exchange.request != request && !but.contains(&exchange.request))
            .find(|exchange| exchange.lamp.chars().any(char::is_alphanumeric))
            .map(|exchange| {
                let lamp = if exchange.lamp.ends_with(exchange.tail.as_str()) {
                    exchange.lamp.clone()
                } else {
                    format!("{} {}", exchange.lamp, exchange.tail)
                };
                (exchange.person.clone(), lamp)
            })
    }

    /// [`Self::said_last_but`]'s answer and how long ago that same exchange
    /// was, so the words and their age come from one exchange (the
    /// Reviewer-lead's P3 on #4880).
    pub fn answered_last_but(&self, request: u64, now: Instant) -> Option<(String, Duration)> {
        self.answered_last_but_cut(request, now)
            .map(|(lamp, ago, _)| (lamp, ago))
    }

    /// The line `request` began over the lamp's audible answer, cut it, or
    /// came first after a Stop (`over_the_lamps_voice`, `heard_of_cut` or
    /// `after_stop` on its Start, either route's provider worker): the
    /// lamp's line before it, the newest with the lamp's words but
    /// `request`'s, was not heard whole, and is marked cut itself, so a yes
    /// in any later request reads it as cut too
    /// ([`Self::answered_last_but_cut`], the Reviewer-lead's P3s on #5609).
    /// On the Live route the lamp's words are never cut down to what was
    /// heard ([`Self::heard_only`]), so this is all it is told. The words
    /// stay as they are.
    pub fn began_over_the_lamps_voice(&mut self, request: u64) {
        if let Some(exchange) = self
            .exchanges
            .iter_mut()
            .rev()
            .filter(|exchange| exchange.request != request)
            .find(|exchange| exchange.lamp.chars().any(char::is_alphanumeric))
        {
            exchange.cut = true;
        }
    }

    /// What was played of `request`'s answer, when it is the answer a line
    /// or a Stop cut last ([`Self::heard_only`]): its kept words,
    /// [`crate::said_as_heard::CUT`] for none, empty for a private one.
    /// `None` for any other request. What a held face rename reads to tell a
    /// question cut before its name was heard (`LAMP_NAME_LEARN_FIX`, #7331).
    pub fn cut_played(&self, request: u64) -> Option<String> {
        (self.cut == Some(request)).then(|| {
            self.exchanges
                .iter()
                .rev()
                .find(|exchange| exchange.request == request)
                .map(|exchange| exchange.lamp.clone())
                .unwrap_or_default()
        })
    }

    /// [`Self::answered_last_but`], and whether that line was cut: kept as
    /// heard after a cut ([`Self::heard_only`]), or a line began over it
    /// ([`Self::began_over_the_lamps_voice`]). A yes to it is no
    /// yes to all of it (`crate::agent_tasks`, #5169).
    pub fn answered_last_but_cut(
        &self,
        request: u64,
        now: Instant,
    ) -> Option<(String, Duration, bool)> {
        let exchange = self
            .exchanges
            .iter()
            .rev()
            .filter(|exchange| exchange.request != request)
            .find(|exchange| exchange.lamp.chars().any(char::is_alphanumeric))?;
        let lamp = if exchange.lamp.ends_with(exchange.tail.as_str()) {
            exchange.lamp.clone()
        } else {
            format!("{} {}", exchange.lamp, exchange.tail)
        };
        Some((
            lamp,
            now.saturating_duration_since(exchange.at),
            exchange.cut,
        ))
    }

    /// The request of the newest exchange with the lamp's words, `request`'s
    /// own left out: the lamp's turn just before it ([`crate::services`]).
    pub fn answered_request_but(&self, request: u64) -> Option<u64> {
        self.exchanges
            .iter()
            .rev()
            .filter(|exchange| exchange.request != request)
            .find(|exchange| exchange.lamp.chars().any(char::is_alphanumeric))
            .map(|exchange| exchange.request)
    }

    /// The lamp's words in `whose`'s exchanges but `request`'s (`None`: the
    /// room's), each its kept start and its end: those of the conversation
    /// going on, back to the first quiet of more than `quiet` (one is going
    /// on only if its newest is within `quiet` of `now`), and those before
    /// it (`LAMP_KEEP_QUIETLY`: what the lamp already offered to keep).
    pub fn lamp_words_for(
        &self,
        request: u64,
        whose: Option<&str>,
        now: Instant,
        quiet: Duration,
    ) -> (Vec<String>, Vec<String>) {
        let (mut in_talk, mut before) = (Vec::new(), Vec::new());
        let mut newer = now;
        let mut going_on = true;
        for exchange in
            self.exchanges.iter().rev().filter(|exchange| {
                exchange.request != request && exchange.whose.as_deref() == whose
            })
        {
            going_on &= newer.saturating_duration_since(exchange.at) <= quiet;
            newer = exchange.at;
            let lamp = if exchange.lamp.ends_with(exchange.tail.as_str()) {
                exchange.lamp.clone()
            } else {
                format!("{} {}", exchange.lamp, exchange.tail)
            };
            if going_on {
                in_talk.push(lamp);
            } else {
                before.push(lamp);
            }
        }
        (in_talk, before)
    }

    /// The conversation going on as `request` is heard, for
    /// [`crate::opens_further`] (`LAMP_OPENS_FURTHER`): back from `now`, the
    /// exchanges with the lamp's words, `request`'s own left out, each
    /// within [`GOING_ON_FOR`] of the one after it (the newest of `now`);
    /// a longer quiet ends it. Gives the end of what the lamp said in each,
    /// oldest first, and how many people are in it: the known people (memory
    /// ids) with an exchange in it, `speaker` (whom `request` was admitted
    /// for, if anyone known) and each line admitted for someone known within
    /// [`GOING_ON_FOR`] of `now` ([`Self::admitted`]); and, beside a known
    /// one, the room's exchanges as one more, since two known people taking
    /// turns are answered in the room's scope (Twelve's P2 on #5235). Unsure
    /// counts more, so the door is left out.
    pub fn conversation_so_far(
        &self,
        request: u64,
        speaker: Option<&str>,
        now: Instant,
    ) -> (Vec<String>, usize) {
        let mut said = Vec::new();
        let mut people: Vec<&str> = speaker.into_iter().collect();
        for (person, _) in self
            .admitted
            .iter()
            .filter(|(_, at)| now.saturating_duration_since(*at) <= GOING_ON_FOR)
        {
            if !people.contains(&person.as_str()) {
                people.push(person);
            }
        }
        let mut room = false;
        let mut after = now;
        for exchange in self
            .exchanges
            .iter()
            .rev()
            .filter(|exchange| exchange.request != request)
            .filter(|exchange| exchange.lamp.chars().any(char::is_alphanumeric))
        {
            if after.saturating_duration_since(exchange.at) > GOING_ON_FOR {
                break;
            }
            after = exchange.at;
            said.push(if exchange.tail.is_empty() {
                exchange.lamp.clone()
            } else {
                exchange.tail.clone()
            });
            match exchange.whose.as_deref() {
                Some(whose) if !people.contains(&whose) => people.push(whose),
                Some(_) => {}
                None => room = true,
            }
        }
        said.reverse();
        let room = usize::from(room && !people.is_empty());
        (said, people.len() + room)
    }

    pub fn going_on(&self, now: Instant) -> bool {
        self.exchanges.iter().any(|exchange| {
            now.saturating_duration_since(exchange.at) <= GOING_ON_FOR
                && exchange.lamp.chars().any(char::is_alphanumeric)
                && self.after_close(exchange)
        })
    }

    /// What a name is kept from ([`crate::known_faces::name_heard`]): the
    /// person's words of the turn in hand, which is what is being heard or,
    /// once the lamp has begun to answer, the newest exchange; and the
    /// `exchanges` before it, oldest first, each with what the lamp said
    /// back. A note the lamp was given in writing is not anyone's words.
    pub fn names_window(&self, exchanges: usize) -> crate::known_faces::Said {
        // The face question the walk hands out in writing
        // (`onboarding::skill::FACE_ASK`, #5931) is the lamp's own words
        // after the line before it: kept as that exchange's, so its yes runs
        // the setup save (`yes_save`) and the read-back stays in the window
        // (the Reviewer-lead's HOLD on #6013). Any other written note is
        // not anyone's words, and is left out.
        let mut spoken: Vec<(String, String)> = Vec::new();
        for exchange in &self.exchanges {
            if exchange.written.is_none() {
                spoken.push((exchange.person.clone(), exchange.lamp.clone()));
            } else if crate::known_faces::asks_for_the_face(&exchange.lamp)
                && let Some((_, lamp)) = spoken.last_mut()
            {
                if !lamp.trim().is_empty() {
                    lamp.push(' ');
                }
                lamp.push_str(exchange.lamp.trim());
            }
        }
        let (this, earlier) = match spoken.split_last() {
            Some((last, rest)) if self.heard.trim().is_empty() => (last.0.clone(), rest),
            _ => (self.heard.clone(), &spoken[..]),
        };
        // An exchange where neither they nor the lamp said a word is
        // nothing: it never pushes the lamp's read-back out of the window
        // (Fifth's run B on #5415). One where the lamp spoke stays, a
        // read-back said in a turn with no words of theirs (the first
        // builder's P3) or the wordless cut-in's own question, "did anyone
        // say something?", whose yes answers it and never the read-back
        // before it (the Reviewer-lead's P2).
        let earlier: Vec<&(String, String)> = earlier
            .iter()
            .filter(|(person, lamp)| !(person.trim().is_empty() && lamp.trim().is_empty()))
            .collect();
        let from = earlier.len().saturating_sub(exchanges);
        crate::known_faces::Said {
            this,
            before: earlier[from..]
                .iter()
                .map(|&exchange| exchange.clone())
                .collect(),
        }
    }

    /// How many exchanges a scope keeps ([`EXCHANGES`]), so the summary's
    /// tests hold at any window.
    #[cfg(test)]
    pub(crate) const KEPT_A_SCOPE: usize = EXCHANGES;

    /// With `LAMP_CONVERSATION_SUMMARY` ([`crate::conversation_summary`]):
    /// each scope's exchanges older than its newest `keep`, with words, not
    /// yet summarised and not held ([`Self::held_for`]), once they are about to leave what a turn is told:
    /// [`EXCHANGES`] less `keep` less one of them, before the thread drops
    /// the oldest, or the oldest of them three quarters of
    /// [`REMEMBERED_FOR`] old. Each is marked as given, oldest first, as
    /// (request, what the person said, what the lamp said).
    pub fn summary_due(&mut self, keep: usize, now: Instant) -> Vec<SummaryDue> {
        // A window of `keep` or fewer would drop an exchange never given:
        // at least the oldest is given before the scope is full.
        let keep = keep.min(EXCHANGES.saturating_sub(1));
        let batch = EXCHANGES.saturating_sub(keep).saturating_sub(1).max(1);
        let ageing = REMEMBERED_FOR * 3 / 4;
        let mut scopes: Vec<Option<String>> = Vec::new();
        for exchange in &self.exchanges {
            if !scopes.contains(&exchange.whose) {
                scopes.push(exchange.whose.clone());
            }
        }
        let mut due = Vec::new();
        for whose in scopes {
            let theirs: Vec<usize> = (0..self.exchanges.len())
                .filter(|&index| self.exchanges[index].whose == whose)
                .collect();
            let older = theirs.len().saturating_sub(keep);
            let waiting: Vec<usize> = theirs[..older]
                .iter()
                .copied()
                .filter(|&index| {
                    let exchange = &self.exchanges[index];
                    !exchange.summarized
                        && !exchange.let_go
                        && (exchange.lamp.chars().any(char::is_alphanumeric)
                            || !exchange.person.trim().is_empty())
                })
                .collect();
            let old = waiting.first().is_some_and(|&index| {
                now.saturating_duration_since(self.exchanges[index].at) >= ageing
            });
            if waiting.is_empty() || (waiting.len() < batch && !old) {
                continue;
            }
            // A held exchange counts toward the batch, so the others are
            // given before they leave, but is marked and never given.
            let exchanges: Vec<_> = waiting
                .iter()
                .filter_map(|&index| {
                    let exchange = &mut self.exchanges[index];
                    exchange.summarized = true;
                    (!exchange.held).then(|| {
                        (
                            exchange.request,
                            exchange.person.trim().to_owned(),
                            exchange.lamp.trim().to_owned(),
                        )
                    })
                })
                .collect();
            if !exchanges.is_empty() {
                due.push(SummaryDue { whose, exchanges });
            }
        }
        due
    }

    /// A conversation's end (`LAMP_CONVERSATION_SUMMARY`): the exchanges of
    /// scope `whose`, made by `until`, with words, not yet summarised and
    /// not held ([`Self::held_for`]), each marked as given, oldest first; for its talk note.
    pub fn summary_rest(
        &mut self,
        whose: Option<&str>,
        until: Instant,
    ) -> Vec<(u64, String, String)> {
        self.exchanges
            .iter_mut()
            .filter(|exchange| {
                exchange.whose.as_deref() == whose
                    && exchange.at <= until
                    && !exchange.summarized
                    && !exchange.held
                    && !exchange.let_go
                    && (exchange.lamp.chars().any(char::is_alphanumeric)
                        || !exchange.person.trim().is_empty())
            })
            .map(|exchange| {
                exchange.summarized = true;
                (
                    exchange.request,
                    exchange.person.trim().to_owned(),
                    exchange.lamp.trim().to_owned(),
                )
            })
            .collect()
    }

    /// A connected service's read answered in request `request`
    /// (`crate::services`): its exchange keeps only [`PRIVATE_SAID`] for
    /// the lamp's words, now and as the lamp goes on, so none of a mail, an
    /// event or a page reaches the thread's file, a later turn, the memory's
    /// journal or the running summary, which never has it at all.
    pub fn private_for(&mut self, request: u64) {
        self.drop_recent(request);
        if !self.private.contains(&request) {
            if self.private.len() == LINES {
                self.private.pop_front();
            }
            self.private.push_back(request);
        }
        if let Some(exchange) = self
            .exchanges
            .iter_mut()
            .rev()
            .find(|exchange| exchange.request == request)
        {
            hide(exchange);
            self.changed = true;
        }
    }

    /// Request `request`'s line was answered in a held scope
    /// ([`crate::memory_scope::ScopeSnapshot::held`]): its exchange is
    /// never given to the running summary ([`Self::summary_due`],
    /// [`Self::summary_rest`]).
    pub fn held_for(&mut self, request: u64) {
        if let Some(exchange) = self
            .exchanges
            .iter_mut()
            .rev()
            .find(|exchange| exchange.request == request)
        {
            exchange.held = true;
        }
    }

    /// The running note of scope `whose` was kept, of lineage and version
    /// `lineage`, from a job that gave it `given` ([`Self::summary_due`]'s (request,
    /// what the person said, what the lamp said)): those exchanges are held
    /// by it (`LAMP_HISTORY_AFTER_NOTE`, [`Self::recall_after_note`]). Only
    /// the very exchanges given: the scope's, given to the summary, not
    /// held, the same request and the same words. A thread read again from
    /// the file meanwhile numbers its exchanges anew, so a request's number
    /// alone could name another: one whose words differ is never marked,
    /// and stays told in full.
    pub fn folded(
        &mut self,
        whose: Option<&str>,
        given: &[(u64, String, String)],
        lineage: NoteVersion,
    ) {
        for exchange in &mut self.exchanges {
            if Self::is_given(exchange, whose, given) {
                exchange.folded = Some(lineage);
            }
        }
    }

    /// A job of scope `whose` that gave `given` ([`Self::summary_due`]) never
    /// reached the summary's thread, its queue full (#10062): those
    /// exchanges are not given, so the next batch or the conversation's end
    /// ([`Self::summary_rest`]) gives them, and they reach the note and the
    /// talk note. The very exchanges given alone, as [`Self::folded`].
    pub fn not_given(&mut self, whose: Option<&str>, given: &[(u64, String, String)]) {
        for exchange in &mut self.exchanges {
            if Self::is_given(exchange, whose, given) {
                exchange.summarized = false;
            }
        }
    }

    /// Whether `exchange` is one of `given`, of scope `whose`: given to the
    /// summary, not held, the same request and the same words.
    fn is_given(exchange: &Exchange, whose: Option<&str>, given: &[(u64, String, String)]) -> bool {
        exchange.whose.as_deref() == whose
            && exchange.summarized
            && !exchange.held
            && given.iter().any(|(request, person, lamp)| {
                *request == exchange.request
                    && person == exchange.person.trim()
                    && lamp == exchange.lamp.trim()
            })
    }

    /// Whether `exchange` is held by the note of lineage and version
    /// `lineage`, told to the turn (`LAMP_HISTORY_AFTER_NOTE`): folded into
    /// that lineage at that version or an earlier one. Lineages are unique
    /// across scopes, so another scope's note never holds it; one folded
    /// into a later version, kept after the turn read its note, is not in
    /// the note it tells.
    fn in_note(exchange: &Exchange, lineage: Option<NoteVersion>) -> bool {
        matches!(
            (exchange.folded, lineage),
            (Some((folded, at)), Some((told, version))) if folded == told && at <= version
        )
    }

    /// The scopes with an exchange of the last `within`.
    pub fn scopes_since(&self, now: Instant, within: Duration) -> Vec<Option<String>> {
        let mut scopes: Vec<Option<String>> = Vec::new();
        for exchange in &self.exchanges {
            if now.saturating_duration_since(exchange.at) <= within
                && !scopes.contains(&exchange.whose)
            {
                scopes.push(exchange.whose.clone());
            }
        }
        scopes
    }

    /// The person's exchanges ([`Self::opening`]) of the last `within`,
    /// at most `most`, oldest first, as (what they said, what the lamp said):
    /// for a route that gives a model the conversation as messages.
    pub fn recent(&self, now: Instant, within: Duration, most: usize) -> Vec<Recent> {
        self.recent_for(self.opened_for.as_deref(), now, within, most)
    }

    /// Read an explicit admitted scope without changing session ownership.
    /// None selects only the room, never the person currently in view.
    pub fn recent_for(
        &self,
        scope: Option<&str>,
        now: Instant,
        within: Duration,
        most: usize,
    ) -> Vec<Recent> {
        self.recent_after_note(scope, now, within, most, None)
    }

    /// [`Self::recent_for`], less the exchanges held by the scope's running
    /// note of lineage `lineage`, told to the turn (`LAMP_HISTORY_AFTER_NOTE`,
    /// [`Self::folded`]): the same newest `most` are chosen, and those
    /// leave; with none, exactly [`Self::recent_for`].
    pub fn recent_after_note(
        &self,
        scope: Option<&str>,
        now: Instant,
        within: Duration,
        most: usize,
        lineage: Option<NoteVersion>,
    ) -> Vec<Recent> {
        self.recent_of(
            &self.recent_picks_for(scope, now, within, most, lineage),
            false,
        )
    }

    /// Chat history alone may include the newest admitted line up to 4 KiB.
    /// Scope, age, note and room selection remain the ordinary history's.
    pub(crate) fn recent_for_chat(
        &self,
        scope: Option<&str>,
        now: Instant,
        within: Duration,
        most: usize,
        lineage: Option<NoteVersion>,
        room_lines: impl Into<RoomTold>,
    ) -> Vec<Recent> {
        let room_lines = room_lines.into();
        // The history the chat would tell anyway (the room's lines told by
        // `room_lines`, or the scope's own), with the newest admitted line
        // put back whole (up to [`recent_turn::BYTES`]) where it was cut.
        let (mut recent, picks) = match scope {
            Some(person) if room_lines.lines || room_lines.lamps => (
                self.recent_told_after_note(person, now, within, most, lineage, room_lines),
                self.recent_picks_noted(person, now, within, most, lineage, room_lines)
                    .into_iter()
                    .map(|(index, _)| index)
                    .collect::<Vec<_>>(),
            ),
            _ => (
                self.recent_after_note(scope, now, within, most, lineage),
                self.recent_picks_for(scope, now, within, most, lineage),
            ),
        };
        if let Some(line) = self
            .answered_recent
            .as_ref()
            .filter(|line| now.saturating_duration_since(line.at) <= REMEMBERED_FOR)
        {
            for (item, &index) in recent.iter_mut().zip(picks.iter().rev()) {
                let exchange = &self.exchanges[index];
                if line.request == exchange.request
                    && line.at == exchange.at
                    && line.whose == exchange.whose
                {
                    item.person = line.words.trim().to_owned();
                }
            }
        }
        recent
    }

    fn drop_recent(&mut self, request: u64) {
        if self
            .pending_recent
            .as_ref()
            .is_some_and(|line| line.request == request)
        {
            self.pending_recent = None;
        }
        if self
            .answered_recent
            .as_ref()
            .is_some_and(|line| line.request == request)
        {
            self.answered_recent = None;
        }
    }

    /// The indexes in the thread of the exchanges [`Self::recent_after_note`]
    /// gives, newest first: what a turn's history tells as messages, so
    /// its thread text can leave them out
    /// ([`Self::recall_for_leaving_out`], `LAMP_HISTORY_SAID_ONCE`).
    pub fn recent_picks_for(
        &self,
        scope: Option<&str>,
        now: Instant,
        within: Duration,
        most: usize,
        lineage: Option<NoteVersion>,
    ) -> Vec<usize> {
        self.exchanges
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, exchange)| {
                exchange.whose.as_deref() == scope
                    && now.saturating_duration_since(exchange.at) <= within
                    && (exchange.lamp.chars().any(char::is_alphanumeric) || exchange.unheard)
                    && !exchange.let_go
            })
            .take(most)
            .filter(|(_, exchange)| !Self::in_note(exchange, lineage))
            .map(|(index, _)| index)
            .collect()
    }

    /// The exchanges at `picks` (newest first), oldest first, each marked
    /// as the room's when `room_marks` and it is the room's.
    fn recent_of(&self, picks: &[usize], room_marks: bool) -> Vec<Recent> {
        picks
            .iter()
            .rev()
            .map(|&index| {
                let exchange = &self.exchanges[index];
                Recent {
                    written: exchange.written.clone(),
                    person: exchange.person.trim().to_owned(),
                    lamp: exchange.lamp.trim().to_owned(),
                    room: room_marks && exchange.whose.is_none(),
                    cut: exchange.cut,
                    calls: exchange.kept_calls(),
                }
            })
            .collect()
    }

    /// [`Self::recent_for`] `person` (a memory id), with the room's exchanges
    /// of the same conversation among them, each marked as the room's
    /// (`LAMP_CONVERSATION_ROOM_LINES_TOLD`, #4339: on lamp-3e83 on 30 Oct one
    /// conversation went line by line to the person's thread or the room's,
    /// on whether the mouth was read speaking, so a search answered in the
    /// room's was unknown to their next turn). The same conversation: back
    /// from `now`, over their exchanges and the room's only, each within
    /// [`GOING_ON_FOR`] of the one after it; another person's exchange or a
    /// longer quiet ends it, and only the room's at or after their own first
    /// exchange in it are told. Within the same `within` and `most`, the
    /// newest of both, oldest first. One way only: a turn of the room's, or
    /// another person's, is never told theirs ([`Self::recent_for`]). A
    /// forget drops the room's with the rest ([`Self::forget`]). A room's
    /// line narrowed because another voice spoke it is told too: said
    /// aloud beside them, the accepted risk (`docs/memory.md`).
    pub fn recent_with_room_lines(
        &self,
        person: &str,
        now: Instant,
        within: Duration,
        most: usize,
    ) -> Vec<Recent> {
        self.recent_with_room_lines_after_note(person, now, within, most, None)
    }

    /// [`Self::recent_with_room_lines`], less the person's exchanges held by
    /// their running note of lineage `lineage`, told to the turn
    /// (`LAMP_HISTORY_AFTER_NOTE`): the same newest `most` are chosen, and
    /// those leave. The room's lines among them are held by the room's note
    /// at most, never told to a person's turn, so they stay; with none,
    /// exactly [`Self::recent_with_room_lines`].
    pub fn recent_with_room_lines_after_note(
        &self,
        person: &str,
        now: Instant,
        within: Duration,
        most: usize,
        lineage: Option<NoteVersion>,
    ) -> Vec<Recent> {
        self.recent_told_after_note(person, now, within, most, lineage, true.into())
    }

    /// [`Self::recent_with_room_lines_after_note`] with the room's
    /// exchanges `told` ([`RoomTold`]), each marked as the room's.
    pub fn recent_told_after_note(
        &self,
        person: &str,
        now: Instant,
        within: Duration,
        most: usize,
        lineage: Option<NoteVersion>,
        told: RoomTold,
    ) -> Vec<Recent> {
        let picks = self.recent_picks_noted(person, now, within, most, lineage, told);
        let indexes: Vec<usize> = picks.iter().map(|&(index, _)| index).collect();
        let mut recent = self.recent_of(&indexes, true);
        // A line the lamp began, told only as one of its lines: the words
        // said aloud, never its note (the fifth reader's HOLD on #9392) nor
        // the calls its turn ran, whose arguments say as much (Tests' P2).
        for (said, &(_, noted)) in recent.iter_mut().zip(picks.iter().rev()) {
            if !noted {
                said.written = None;
                said.calls.clear();
            }
        }
        recent
    }

    /// The indexes in the thread of the exchanges
    /// [`Self::recent_with_room_lines_after_note`] gives, newest first
    /// ([`Self::recent_picks_for`]).
    pub fn recent_picks_with_room_lines(
        &self,
        person: &str,
        now: Instant,
        within: Duration,
        most: usize,
        lineage: Option<NoteVersion>,
    ) -> Vec<usize> {
        self.recent_picks_told(person, now, within, most, lineage, true.into())
    }

    /// The indexes [`Self::recent_told_after_note`] gives, newest first.
    pub fn recent_picks_told(
        &self,
        person: &str,
        now: Instant,
        within: Duration,
        most: usize,
        lineage: Option<NoteVersion>,
        told: RoomTold,
    ) -> Vec<usize> {
        self.recent_picks_noted(person, now, within, most, lineage, told)
            .into_iter()
            .map(|(index, _)| index)
            .collect()
    }

    /// [`Self::recent_picks_told`], each with whether its note is told: not
    /// for a line the lamp began that is told only as one of its lines
    /// ([`RoomTold::lamps`]): its note says more than was said, and may be
    /// another person's (task news holds the agent's answer, a reminder
    /// its text). Their own, their conversation's, and a line kept for
    /// them ([`Self::kept_for`]: a reminder's creator) are told with it.
    fn recent_picks_noted(
        &self,
        person: &str,
        now: Instant,
        within: Duration,
        most: usize,
        lineage: Option<NoteVersion>,
        told: RoomTold,
    ) -> Vec<(usize, bool)> {
        let mut later = now;
        let mut start = self.exchanges.len();
        for (index, exchange) in self.exchanges.iter().enumerate().rev() {
            if exchange
                .whose
                .as_deref()
                .is_some_and(|whose| whose != person)
                || later.saturating_duration_since(exchange.at) > GOING_ON_FOR
            {
                break;
            }
            later = exchange.at;
            start = index;
        }
        let first_theirs = (start..self.exchanges.len())
            .find(|&index| self.exchanges[index].whose.as_deref() == Some(person));
        self.exchanges
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(index, exchange)| {
                let theirs = exchange.whose.as_deref() == Some(person);
                let rooms = told.lines
                    && exchange.whose.is_none()
                    && first_theirs.is_some_and(|first| index >= first);
                // A room's line that kept for them by the one-face rule
                // ([`Self::kept_for`]), in this conversation or an earlier
                // one; or a line the lamp began for them (a reminder they set).
                let kept_theirs = (told.lines || (told.lamps && exchange.lamp_began()))
                    && exchange.whose.is_none()
                    && exchange.kept_for.as_deref() == Some(person);
                // A line the lamp began itself, whenever said within the
                // window ([`RoomTold::lamps`]): its words only.
                let lamps = told.lamps && exchange.lamp_began();
                // Such a line is noted only as theirs or kept for them,
                // inside their conversation too: as a room line it is its
                // words only (the Reviewer-lead's HOLD on #9392 at
                // 6139e1191c). With the switch off, as before.
                let noted = theirs || (rooms && !lamps) || kept_theirs;
                ((noted || lamps)
                    && now.saturating_duration_since(exchange.at) <= within
                    && (exchange.lamp.chars().any(char::is_alphanumeric) || exchange.unheard)
                    && !exchange.let_go)
                    .then_some((index, exchange, noted))
            })
            .take(most)
            .filter(|(_, exchange, _)| {
                exchange.whose.as_deref() != Some(person) || !Self::in_note(exchange, lineage)
            })
            .map(|(index, _, noted)| (index, noted))
            .collect()
    }

    /// What to tell a new session, if anything was said lately, in at most
    /// `room` bytes: the latest exchanges that fit, in the order they went,
    /// of the person the session is opened for ([`Self::opening`]) only.
    pub fn recall(&self, now: Instant, room: usize) -> Option<String> {
        self.recall_for(self.opened_for.as_deref(), now, room)
    }

    /// Read an explicit admitted scope without changing session ownership.
    /// None selects only the room, never the person currently in view.
    pub fn recall_for(&self, scope: Option<&str>, now: Instant, room: usize) -> Option<String> {
        self.recall_after_note(scope, now, room, None)
    }

    /// [`Self::recall_for`], less the exchanges held by the scope's running
    /// note of lineage `lineage`, told to the turn before these lines
    /// (`LAMP_HISTORY_AFTER_NOTE`, [`Self::folded`]): the lines that fit as
    /// they do today, those held by the note left out, so what is told of
    /// the rest is as before; with none, exactly [`Self::recall_for`].
    pub fn recall_after_note(
        &self,
        scope: Option<&str>,
        now: Instant,
        room: usize,
        lineage: Option<NoteVersion>,
    ) -> Option<String> {
        self.recall_for_leaving_out(scope, now, room, lineage, &[])
    }

    /// [`Self::recall_after_note`] without the exchanges at `told_already`
    /// (indexes in the thread, as [`Self::recent_picks_for`] gives them):
    /// those a turn's history already tells as messages
    /// (`LAMP_HISTORY_SAID_ONCE`, #6218), so each is said to the model
    /// once. The note stays the one for the scope's newest exchange, told
    /// or not: how long ago the talk was. None when nothing else is left.
    /// With `told_already` empty, the same as [`Self::recall_after_note`],
    /// byte for byte.
    pub fn recall_for_leaving_out(
        &self,
        scope: Option<&str>,
        now: Instant,
        room: usize,
        lineage: Option<NoteVersion>,
        told_already: &[usize],
    ) -> Option<String> {
        // An answer with no word in it ("...") is the model keeping quiet
        // aloud. Told back to it, it is what it does next. One cut before any
        // of it played (`unheard`) is told, for the person's words (the
        // reviewer on #2145).
        // One left on its holding line (`LAMP_LATE_ANSWER_LET_GO`) is
        // never told: its ask would be answered in this turn.
        let told = |exchange: &&Exchange| {
            exchange.whose.as_deref() == scope
                && now.saturating_duration_since(exchange.at) <= REMEMBERED_FOR
                && (exchange.lamp.chars().any(char::is_alphanumeric) || exchange.unheard)
                && !exchange.let_go
        };
        let newest = self.exchanges.iter().rev().find(told)?;
        let note = note(now.saturating_duration_since(newest.at));
        let mut kept: Vec<String> = Vec::new();
        let mut bytes = note.len();
        for (_, exchange) in self
            .exchanges
            .iter()
            .enumerate()
            .rev()
            .filter(|(index, exchange)| told(exchange) && !told_already.contains(index))
        {
            let mut lines = String::new();
            if !exchange.person.trim().is_empty() {
                lines.push_str("Person: ");
                lines.push_str(exchange.person.trim());
                lines.push('\n');
            }
            lines.push_str("You: ");
            lines.push_str(exchange.lamp.trim());
            lines.push('\n');
            if bytes + lines.len() > room {
                break;
            }
            bytes += lines.len();
            if !Self::in_note(exchange, lineage) {
                kept.push(lines);
            }
        }
        (!kept.is_empty()).then(|| {
            kept.reverse();
            format!("{note}{}", kept.concat())
        })
    }
}

/// What goes before the exchanges, the newest of which is this old. See the
/// top of this file for what it must not say.
fn note(age: Duration) -> String {
    if age <= GOING_ON_FOR {
        return GOING_ON.to_owned();
    }
    let minutes = (age.as_secs() + 30) / 60;
    let ago = if minutes <= 1 {
        "About a minute ago".to_owned()
    } else {
        format!("About {minutes} minutes ago")
    };
    format!(
        "\n\nEarlier\n{ago} you and a person at your desk said this to each other. That conversation is finished and they have gone back to their work. It is background only, for when someone comes back to it: never read it out and never answer any of it again.\n"
    )
}

const GOING_ON: &str = "\n\nA moment ago\nThis is what you and the person at your desk have just said to each other, for you to carry on from if they go on with it. It is background only: never read it out and never answer any of it again.\n";

/// The provider worker's flag for the file, and where the coordinator
/// reads its path. Unset: the thread is in memory only.
pub const FILE_FLAG: &str = "--thread-file";
pub const FILE_ENVIRONMENT: &str = "LAMP_THREAD_FILE";

/// An exchange's lamp words replaced by [`PRIVATE_SAID`], held from the
/// running summary ([`Thread::private_for`]).
fn hide(exchange: &mut Exchange) {
    exchange.lamp = PRIVATE_SAID.to_owned();
    exchange.tail = PRIVATE_SAID.to_owned();
    exchange.held = true;
}

pub(crate) fn usable(path: &Path) -> bool {
    path.is_absolute()
        && path.as_os_str().len() <= 200
        && !path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
}

/// The provider worker's arguments for the path in the environment.
pub fn arguments_from_environment() -> Vec<String> {
    std::env::var(FILE_ENVIRONMENT)
        .ok()
        .filter(|path| usable(Path::new(path)))
        .map(|path| vec![FILE_FLAG.to_owned(), path])
        .unwrap_or_default()
}

/// Take a leading `--thread-file PATH` off a worker's flags.
pub fn take_file(flags: &[String]) -> std::io::Result<(Option<std::path::PathBuf>, &[String])> {
    match flags {
        [flag, path, rest @ ..] if flag == FILE_FLAG && usable(Path::new(path)) => {
            Ok((Some(path.into()), rest))
        }
        [flag, ..] if flag == FILE_FLAG => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "the thread's file needs a short absolute path",
        )),
        _ => Ok((None, flags)),
    }
}

/// Each thread file a set-aside line was said for, so a test can count the
/// lines for its own file while others run beside it.
#[cfg(test)]
static SET_ASIDE_SAID: std::sync::Mutex<Vec<std::path::PathBuf>> =
    std::sync::Mutex::new(Vec::new());

/// A thread file this build cannot read, renamed beside itself as
/// `<name>.unreadable-<unix_ms>` and said once, with why and its size,
/// never its words (#1505): set aside, not silently forgotten. In `/run`,
/// so a reboot ends it. A rename that fails is said, and changes nothing.
fn set_aside(path: &Path, why: &str, bytes: usize) {
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis());
    let mut kept = path.as_os_str().to_owned();
    kept.push(format!(".unreadable-{at}"));
    let kept = std::path::PathBuf::from(kept);
    #[cfg(test)]
    SET_ASIDE_SAID.lock().unwrap().push(path.to_path_buf());
    match std::fs::rename(path, &kept) {
        Ok(()) => eprintln!(
            "lamp-voice: the thread file {} could not be read ({why}; {bytes} bytes); set aside as {}, and the thread starts empty",
            path.display(),
            kept.display()
        ),
        Err(error) => eprintln!(
            "lamp-voice: the thread file {} could not be read ({why}; {bytes} bytes), nor set aside ({error}); the thread starts empty",
            path.display()
        ),
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|file| file.modified())
        .ok()
}

/// Put the thread's text in its file, whole or not at all, for its owner
/// only.
pub fn write_file(path: &Path, text: &str) -> std::io::Result<()> {
    let mut writing = path.as_os_str().to_owned();
    writing.push(".new");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&writing)?;
    file.write_all(text.as_bytes())?;
    drop(file);
    std::fs::rename(&writing, path)
}

/// Close the conversation of the voice's own thread ([`THREAD`]) now: a
/// computer's `turn.end` or the person's stop ([`Thread::close_conversation`]),
/// or, with `request`, the person's stop answered as that request
/// ([`Thread::close_conversation_with`]). In tests it closes only on the
/// test thread that asks for it ([`closes_for_test`]): `THREAD` is the whole
/// process's, and a session in one test closing it would end the
/// conversation another test is judging.
pub fn close_now(request: Option<u64>) {
    #[cfg(test)]
    if !test_closes::ON.with(std::cell::Cell::get) {
        return;
    }
    // A stop or a close ends what the owner asked just now (#8475, the
    // first builder's P3 on #8550): their spoken asks go with it.
    crate::told_when_asked::forget_here();
    let waited = THREAD.lock().ok().and_then(|mut thread| {
        let waited = thread.look.map(|(asking, _)| asking);
        match request {
            Some(request) => thread.close_conversation_with(request, Instant::now()),
            None => thread.close_conversation(Instant::now()),
        }
        waited
    });
    // The exchange that waited for its look is kept at once.
    if let Some(asking) = waited {
        crate::remember::finished(asking);
    }
}

#[cfg(test)]
mod test_closes {
    std::thread_local! {
        pub(super) static ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
}

/// While held, [`close_now`] closes [`THREAD`]'s conversation in tests, for
/// closes made on this test's own thread only (each `#[tokio::test]` drives
/// its engine and its sessions there). Hold it with
/// `provider_worker::tests::one_thread()`, so no other test reading the
/// thread runs meanwhile. Another test's session, which runs on its own
/// thread, closes nothing while this one holds it: with a process-wide
/// switch such a session closed the conversation
/// `a_stop_said_over_the_lamps_answer_closes_the_conversation` was judging
/// (failing 3 of 3 full runs on lamp-voice `0b984d554`).
#[cfg(test)]
pub(crate) struct ClosesForTest(std::marker::PhantomData<*const ()>);

#[cfg(test)]
pub(crate) fn closes_for_test() -> ClosesForTest {
    test_closes::ON.with(|on| on.set(true));
    ClosesForTest(std::marker::PhantomData)
}

#[cfg(test)]
impl Drop for ClosesForTest {
    fn drop(&mut self) {
        test_closes::ON.with(|on| on.set(false));
    }
}

/// Another thread's close, while a test holds [`closes_for_test`] on its own,
/// closes nothing: only that test's own thread may close [`THREAD`].
#[cfg(test)]
#[test]
fn a_close_on_another_thread_while_a_test_holds_closes_is_ignored() {
    let _thread = crate::provider_worker::tests::one_thread();
    let _closes = closes_for_test();
    *THREAD.lock().unwrap() = Thread::new();
    std::thread::spawn(|| close_now(None)).join().unwrap();
    assert!(
        THREAD.lock().unwrap().closed_at().is_none(),
        "another thread's"
    );
    close_now(None);
    assert!(
        THREAD.lock().unwrap().closed_at().is_some(),
        "this test's own"
    );
    *THREAD.lock().unwrap() = Thread::new();
}

/// `told` on the thread as it stands now, for a voice route about to tell
/// its model: anything forgotten first, so that a file written before the
/// forgetting is not taken back, then `file` if another voice route wrote
/// it since ([`Thread::reload`]). `None` if the thread cannot be had.
pub fn current<R>(file: Option<&Path>, told: impl FnOnce(&Thread) -> R) -> Option<R> {
    let mut thread = THREAD.lock().ok()?;
    crate::remember::clear_forgotten_thread(&mut thread);
    if let Some(path) = file
        && thread.reload(path, Instant::now(), SystemTime::now())
    {
        eprintln!("lamp-voice: took the thread another voice route wrote");
    }
    Some(told(&thread))
}

impl Default for Thread {
    fn default() -> Self {
        Self::new()
    }
}

/// Opens each session with the thread so far added to its instruction.
pub struct Recalling {
    config: SessionConfig,
    tools: crate::tools::Settings,
    /// The person at the lamp has changed once: no resumption handle is
    /// presented again, since one could carry the earlier person's
    /// conversation into the new session.
    // ponytail: off for the rest of the process after the first change,
    // even for a later reconnect of one person's session; lamps run with
    // resumption off (the relay does not forward it), and the thread
    // covers a fresh session. Per-handle ownership if that changes.
    fresh_only: bool,
    file: Option<PathBuf>,
    /// What each session is given, shared with the provider loop (#1472).
    given: Option<std::sync::Arc<crate::session_tools::Given>>,
}

/// Whether a Live connect may present its resumption handle: as the session
/// allows, and never while the memory wants a fresh context after
/// journalling stopped (`LAMP_MEMORY_JOURNAL_RESUMES`, Friday's P1 and P3 on
/// #2226): what the provider held of the earlier session, forgotten words
/// included, is then left behind.
pub(crate) fn presents_resumption(allowed: bool) -> bool {
    allowed && !crate::remember::wants_fresh_live()
}

impl Recalling {
    pub fn new(config: SessionConfig) -> Self {
        Self {
            config,
            tools: crate::tools::Settings::default(),
            fresh_only: false,
            file: None,
            given: None,
        }
    }

    /// Each session's functions are kept here, and a renewal for a changed
    /// catalog opens the next one fresh ([`crate::session_tools`]).
    pub fn given(mut self, given: std::sync::Arc<crate::session_tools::Given>) -> Self {
        self.given = Some(given);
        self
    }

    /// Each session first takes the thread from this file if another voice
    /// route wrote it since ([`Thread::reload`]).
    pub fn file(mut self, file: Option<PathBuf>) -> Self {
        self.file = file;
        self
    }

    /// Each session is also told what the model may do other than speak
    /// ([`crate::tools`]), as that stands when the session opens.
    pub fn tools(mut self, tools: crate::tools::Settings) -> Self {
        self.tools = tools;
        self
    }

    /// As [`Recalling::equipped_with`], the functions read here, for a
    /// test: a session is opened through [`Recalling::opened`], which reads
    /// them once.
    #[cfg(test)]
    fn equipped(&self, config: SessionConfig) -> SessionConfig {
        self.equipped_with(config, crate::tools::declared(&self.tools))
    }

    /// `config` with the functions `tools`, declared now. The executive's
    /// come and go with the executive. One the link would refuse is left
    /// out, the rest are kept, and the journal says which and why (#799):
    /// no setting leaves a session without functions, or says nothing.
    fn equipped_with(&self, config: SessionConfig, tools: Vec<lamp_gemini::Tool>) -> SessionConfig {
        // What this session is given, against which a changed catalog is
        // told apart, and the journal's line for it (#1472).
        if let Some(given) = &self.given {
            given.record(&tools);
        }
        eprintln!("{}", crate::session_tools::setup_line(&tools, &self.tools));
        // Without the light's, the volume's or the reminders' functions it
        // is told what it can't do right now, and with `use_skill` its
        // skills' lines (#1668), in the room kept for them.
        let config = match crate::session_tools::told_after(&tools, &self.tools) {
            Some(line) => {
                let told = format!("{}{line}", config.instruction_text());
                config.clone().instruction(&told).unwrap_or_else(|_| {
                    eprintln!(
                        "lamp-voice: the session is not told what it can't do right now, nor its skills: its instruction is full"
                    );
                    config
                })
            }
            None => config,
        };
        let (kept, left_out) = crate::tools::admitted(tools);
        if !left_out.is_empty() {
            eprintln!(
                "lamp-voice: left out of the session, which the link would refuse, keeping the other {}: {}",
                kept.len(),
                left_out.join(", ")
            );
        }
        config.clone().tools(kept).unwrap_or(config)
    }

    /// The configuration for a session opened now, told the time and this
    /// thread, nothing kept after it.
    #[cfg(test)]
    fn recalled(&self, thread: &Thread, now: Instant, time: Option<&str>) -> SessionConfig {
        self.recalled_keeping(thread, now, time, 0)
    }

    /// What a session opened now is given: its functions declared once;
    /// from the thread's recall, the room the line of what it can't do
    /// right now needs ([`crate::session_tools::not_ready`]), and none when
    /// it can do it all, so a session with its functions keeps its whole
    /// recall; the recall (`recall(keep)`, none when there is no thread);
    /// and those same functions. One read decides the line, the room and
    /// what the session is sent (the reviewer and Jarvis on #1513).
    fn opened(&self, recall: impl FnOnce(usize) -> Option<SessionConfig>) -> SessionConfig {
        let tools = crate::tools::declared(&self.tools);
        let keep =
            crate::session_tools::told_after(&tools, &self.tools).map_or(0, |line| line.len());
        let config = recall(keep).unwrap_or_else(|| self.config.clone());
        self.equipped_with(config, tools)
    }

    /// As [`Recalling::recalled`], `keep` bytes left after the thread.
    fn recalled_keeping(
        &self,
        thread: &Thread,
        now: Instant,
        time: Option<&str>,
        keep: usize,
    ) -> SessionConfig {
        let written = self.config.instruction_text();
        let time = time.unwrap_or_default();
        let told = |more: &str| {
            if more.is_empty() {
                return Some(self.config.clone());
            }
            self.config
                .clone()
                .instruction(&format!("{written}{more}"))
                .ok()
        };
        // The thread takes the room the file, the time and what `keep`
        // keeps leave it; a time too long to add leaves the session as it
        // always was.
        let room =
            lamp_gemini::MAX_INSTRUCTION_BYTES.saturating_sub(written.len() + time.len() + keep);
        thread
            .recall(now, room)
            .and_then(|thread| told(&format!("{time}{thread}")))
            .or_else(|| told(time))
            .unwrap_or_else(|| self.config.clone())
    }
}

impl Recalling {
    /// Whether the session being opened may present a resumption handle:
    /// not once the person at the lamp has changed, nor for a session
    /// renewed for a changed catalog, which is opened fresh because
    /// Google's resumption with other functions is not tested (#1472). The
    /// renewal's flag is taken here, once. Nor for one renewed because it
    /// holds the typed name and a line it may not have comes (#2602,
    /// `crate::person::open_fresh_live`).
    fn presents_handle(&mut self) -> bool {
        let renewed = self.given.as_ref().is_some_and(|given| given.take_fresh());
        let for_the_name = crate::person::take_fresh_live();
        !renewed && !for_the_name && !self.fresh_only
    }
}

impl Connect for Recalling {
    fn connect(&mut self, session: SessionId, mut resume: Option<ResumptionHandle>) -> Attempt {
        // The session is for whoever is at the lamp now, and only theirs:
        // their thread below, and their kept things.
        let person = match THREAD.lock() {
            Ok(mut thread) => {
                self.fresh_only |= thread.opening(Instant::now());
                thread.opened_for().map(str::to_owned)
            }
            Err(_) => None,
        };
        // After a stop, a reconnect is made fresh, so journalling can go on
        // (Friday's P1 on #2226): what the provider held of the earlier
        // session, forgotten words included, is left behind.
        if !presents_resumption(self.presents_handle()) {
            resume = None;
        }
        let mut time = crate::local_time::told_here(self.tools.clock, self.tools.places);
        // Work asked of the staff is theirs, stories included (#854); said
        // after the persona, which asks for stories to be told gladly.
        time = crate::agent_tasks::noted(time, self.tools.tasks.as_ref());
        // The legacy cached note, or an explicitly opted-in Days snapshot
        // with its provenance and a total acquisition budget of 300 ms.
        if let Some(socket) = &self.tools.memory {
            // Fresh when no resumption is presented: Live's server-side
            // context then holds nothing of an earlier session (#2176 row 1b).
            let kept = crate::remember::told_for_fresh_session(
                socket,
                session.get(),
                person.as_deref(),
                resume.is_none(),
            );
            if !kept.is_empty() {
                time = Some(time.unwrap_or_default() + &kept);
            }
        }
        let config = self.opened(|keep| {
            current(self.file.as_deref(), |thread| {
                self.recalled_keeping(thread, Instant::now(), time.as_deref(), keep)
            })
        });
        Dialer::new(config).connect(session, resume)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #6537, the Reviewer-lead's P3: a check on what was heard reads only
    /// the request's own line, never the newest words of another utterance.
    #[test]
    fn heard_in_own_line_never_takes_another_utterance() {
        let mut thread = Thread::new();
        let now = Instant::now();
        thread.person("someone else talking nearby", true, now);
        assert!(thread.heard_for(9_001, now).is_some());
        assert_eq!(thread.heard_in_own_line(9_001), None);
        thread.line_of(9_002, "have Hermes write a poem");
        assert_eq!(
            thread.heard_in_own_line(9_002).as_deref(),
            Some("have Hermes write a poem")
        );
    }

    /// A connected service's read (`crate::services`): none of what the
    /// lamp said of it is saved, told again, journalled or summarised,
    /// whether the lamp spoke before the read answered or after.
    #[test]
    fn a_services_read_keeps_none_of_its_words() {
        let now = Instant::now();
        let mut thread = Thread::new();
        thread.person("Read my latest mail", true, now);
        thread.lamp(5, "Let me look. ", now);
        thread.private_for(5);
        thread.lamp(5, "Ann wrote: the door code is under the mat.", now);
        thread.person("And my calendar?", true, now);
        thread.private_for(6);
        thread.lamp(6, "Dentist at four, about the crown.", now);
        thread.heard_only(6, "Dentist at four");
        thread.person("Thanks", true, now);
        thread.lamp(7, "You're welcome.", now);
        let saved = thread.save(now, SystemTime::now()).unwrap_or_default();
        for private in ["door", "Dentist", "Let me look"] {
            assert!(!saved.contains(private), "{private} in {saved}");
        }
        let told = thread.recent(now, REMEMBERED_FOR, 10);
        assert!(!format!("{told:?}").contains("door"));
        let summary = thread.summary_rest(None, now);
        assert_eq!(
            summary
                .iter()
                .map(|(request, ..)| *request)
                .collect::<Vec<_>>(),
            [7],
            "the summary skips both reads"
        );
        let finished = thread.finished(7, now);
        assert_eq!(finished.len(), 3);
        for exchange in finished {
            assert!(!exchange.said.contains("door") && !exchange.said.contains("Dentist"));
        }
    }

    /// What a session is sent at setup follows the switch: nothing about
    /// functions with it off, the voice's own with it on.
    #[test]
    fn a_session_is_opened_with_the_functions_the_model_may_call_now() {
        let config = || {
            SessionConfig::new(
                lamp_gemini::GOOGLE_ENDPOINT,
                lamp_gemini::Credential::api_key("test-only").unwrap(),
            )
            .unwrap()
        };
        let setup = |recalling: &Recalling| -> serde_json::Value {
            let text = lamp_gemini::wire::encode_setup(&recalling.equipped(config())).unwrap();
            serde_json::from_str(&text).unwrap()
        };
        let plain = Recalling::new(config());
        assert!(setup(&plain)["setup"].get("tools").is_none());
        let declining = Recalling::new(config()).tools(crate::tools::Settings {
            decline: true,
            exec: None,
            memory: None,
            clock: false,
            ..Default::default()
        });
        let told = setup(&declining);
        let declared = &told["setup"]["tools"][0]["functionDeclarations"];
        assert_eq!(declared.as_array().unwrap().len(), 1);
        assert_eq!(declared[0]["name"], crate::tools::NOT_FOR_ME);
        assert!(declared[0].get("parameters").is_none());
    }

    /// #1472: a session is equipped from the executive's catalog as it
    /// stands when it opens, so the one opened after the light's functions
    /// came back declares them. This was already so before #1472; the
    /// renewal (`provider_worker/tests/catalog.rs`) relies on it.
    #[test]
    fn a_session_opened_after_the_catalog_changed_declares_what_it_holds_now() {
        let folder = std::env::temp_dir().join(format!("lv-thread-cat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let catalog = |names: &[&str]| {
            let tools: Vec<_> = names
                .iter()
                .map(|name| serde_json::json!({"name": name, "description": "Do it."}))
                .collect();
            std::fs::write(
                folder.join(crate::tools::CATALOG_FILE),
                serde_json::json!({"tools": tools}).to_string(),
            )
            .unwrap();
        };
        let recalling = Recalling::new(
            SessionConfig::new(
                lamp_gemini::GOOGLE_ENDPOINT,
                lamp_gemini::Credential::api_key("test-only").unwrap(),
            )
            .unwrap(),
        )
        .tools(crate::tools::Settings {
            exec: Some(folder.clone()),
            ..Default::default()
        });
        let declared = |recalling: &Recalling| -> Vec<String> {
            let config = recalling.equipped(recalling.config.clone());
            let text = lamp_gemini::wire::encode_setup(&config).unwrap();
            let setup: serde_json::Value = serde_json::from_str(&text).unwrap();
            setup["setup"]["tools"][0]["functionDeclarations"]
                .as_array()
                .map(|all| {
                    all.iter()
                        .map(|tool| tool["name"].as_str().unwrap().to_owned())
                        .collect()
                })
                .unwrap_or_default()
        };
        catalog(&["volume_up"]);
        assert_eq!(declared(&recalling), ["volume_up"]);
        catalog(&["volume_up", "light_colour"]);
        assert_eq!(declared(&recalling), ["volume_up", "light_colour"]);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// #1668: with `use_skill`, a session is given that one function for
    /// every skill, its instruction lists the skills after the rest, and
    /// the room for that list is kept from the thread when it is opened.
    #[test]
    fn with_use_skill_a_session_is_told_its_skills_after_its_instruction() {
        let folder = std::env::temp_dir().join(format!("lv-thread-skills-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join(crate::tools::SKILLS_DIR)).unwrap();
        std::fs::write(
            folder.join(crate::tools::CATALOG_FILE),
            serde_json::json!({"tools":[
                {"name":"light_colour","description":"Colour."},
                {"name":"volume_up","description":"Louder."}]})
            .to_string(),
        )
        .unwrap();
        std::fs::write(
            folder
                .join(crate::tools::SKILLS_DIR)
                .join(crate::tools::CATALOG_FILE),
            serde_json::json!({"tools":[{"name":"dance","description":"When asked to dance."}]})
                .to_string(),
        )
        .unwrap();
        let config = SessionConfig::new(
            lamp_gemini::GOOGLE_ENDPOINT,
            lamp_gemini::Credential::api_key("test-only").unwrap(),
        )
        .unwrap()
        .instruction("You are a lamp.")
        .unwrap();
        let settings = crate::tools::Settings {
            exec: Some(folder.clone()),
            use_skill: true,
            ..Default::default()
        };
        let section = crate::use_skill::section(
            &crate::tools::skill_tools(&settings),
            &crate::tools::core_skills(&settings),
        );
        assert!(
            section.contains("- dance: When asked to dance."),
            "{section}"
        );
        // Neither `go_to_sleep` nor `prepare_to_unplug` is declared: how
        // instead is told after the skills (#4595).
        let none =
            crate::without_a_tool::told(false, false, false, crate::without_a_tool::Head::None);
        let recalling = Recalling::new(config.clone()).tools(settings.clone());
        let equipped = recalling.equipped(config.clone());
        assert_eq!(
            equipped.instruction_text(),
            format!("You are a lamp.{section}{none}")
        );
        let opened = recalling.opened(|keep| {
            assert_eq!(keep, section.len() + none.len());
            None
        });
        assert_eq!(
            opened.instruction_text(),
            format!("You are a lamp.{section}{none}")
        );
        // Without the switch: dance is its own function, and nothing of
        // the skills is told after the instruction.
        let off = Recalling::new(config.clone()).tools(crate::tools::Settings {
            use_skill: false,
            ..settings
        });
        assert_eq!(
            off.equipped(config).instruction_text(),
            format!("You are a lamp.{none}")
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The first builder's lamp run on #1495 (13:57): a session opened
    /// while the light's functions were out said it changed the light five
    /// times and made no call. One given none of them is told it can't
    /// change the light right now, after the rest of its instruction; one
    /// given them is told nothing of it, and nor is a voice without an
    /// executive.
    #[test]
    fn a_session_without_the_lights_functions_is_told_it_cannot_change_the_light() {
        let folder = std::env::temp_dir().join(format!("lv-thread-nolight-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let catalog = |names: &[&str]| {
            let tools: Vec<_> = names
                .iter()
                .map(|name| serde_json::json!({"name": name, "description": "Do it."}))
                .collect();
            std::fs::write(
                folder.join(crate::tools::CATALOG_FILE),
                serde_json::json!({"tools": tools}).to_string(),
            )
            .unwrap();
        };
        let config = SessionConfig::new(
            lamp_gemini::GOOGLE_ENDPOINT,
            lamp_gemini::Credential::api_key("test-only").unwrap(),
        )
        .unwrap()
        .instruction("You are a lamp.")
        .unwrap();
        let recalling = Recalling::new(config.clone()).tools(crate::tools::Settings {
            exec: Some(folder.clone()),
            ..Default::default()
        });
        let told = |recalling: &Recalling| {
            recalling
                .equipped(recalling.config.clone())
                .instruction_text()
                .to_owned()
        };
        // Neither `go_to_sleep` nor `prepare_to_unplug` is declared: how
        // instead is told after it (#4595).
        let none =
            crate::without_a_tool::told(false, false, false, crate::without_a_tool::Head::None);
        catalog(&["volume_up"]);
        assert_eq!(
            told(&recalling),
            format!("You are a lamp.{}{none}", crate::session_tools::NO_LIGHT)
        );
        assert!(told(&recalling).contains("Never say you changed it."));
        // The catalog gone (lamp-actions down): told it can't change its
        // light or its voice either (the first builder's lamp run on #1513:
        // "I've turned my voice down" with no function at all).
        std::fs::remove_file(folder.join(crate::tools::CATALOG_FILE)).unwrap();
        assert!(told(&recalling).ends_with(&format!(
            "You cannot change your light or change how loud your voice is right now: \
             they are not ready. If someone asks for any of them, say so in a few words \
             of your own, not the same way twice. Never say you did it.{none}"
        )));
        catalog(&["volume_up", "light_colour"]);
        assert_eq!(told(&recalling), format!("You are a lamp.{none}"));
        assert_eq!(
            told(&Recalling::new(config)),
            format!("You are a lamp.{none}")
        );
        // The thread leaves it room. With an instruction that leaves a
        // little less than the line and the thread together, the thread is
        // not recalled and the line is; without the room kept, the thread
        // would be, and the line would not fit.
        catalog(&["volume_up"]);
        let mut thread = Thread::new();
        let now = Instant::now();
        thread.person("My name is Sam, and I sit at this desk.", true, now);
        thread.lamp(3, "Nice to meet you, Sam.", now);
        let recall = thread.recall(now, usize::MAX).unwrap().len();
        let long = "x".repeat(
            lamp_gemini::MAX_INSTRUCTION_BYTES
                - crate::session_tools::NO_LIGHT.len()
                - none.len()
                - recall
                + 20,
        );
        let near_full = Recalling::new(recalling.config.clone().instruction(&long).unwrap()).tools(
            crate::tools::Settings {
                exec: Some(folder.clone()),
                ..Default::default()
            },
        );
        // Through `opened`, as `connect` opens a session.
        let open = |recalling: &Recalling| {
            recalling.opened(|keep| {
                assert!(
                    keep == none.len() || keep == crate::session_tools::NO_LIGHT.len() + none.len(),
                    "{keep}"
                );
                Some(recalling.recalled_keeping(&thread, now, None, keep))
            })
        };
        assert_eq!(
            open(&near_full).instruction_text(),
            format!("{long}{}{none}", crate::session_tools::NO_LIGHT)
        );
        // The catalog gone: the longer line's room is kept, and it fits too
        // (the reviewer on #1549).
        std::fs::remove_file(folder.join(crate::tools::CATALOG_FILE)).unwrap();
        let line = crate::session_tools::told_after(&[], &near_full.tools).unwrap();
        assert!(line.len() > crate::session_tools::NO_LIGHT.len() + none.len());
        let longer = "x".repeat(lamp_gemini::MAX_INSTRUCTION_BYTES - line.len() - recall + 20);
        let near_full_longer = Recalling::new(
            recalling.config.clone().instruction(&longer).unwrap(),
        )
        .tools(crate::tools::Settings {
            exec: Some(folder.clone()),
            ..Default::default()
        });
        assert_eq!(
            near_full_longer
                .opened(|keep| {
                    assert_eq!(keep, line.len());
                    Some(near_full_longer.recalled_keeping(&thread, now, None, keep))
                })
                .instruction_text(),
            format!("{longer}{line}")
        );
        // With the light, only the how-to is kept: its recall has the rest.
        catalog(&["volume_up", "light_colour"]);
        let whole = open(&near_full);
        assert!(whole.instruction_text().contains("My name is Sam"));
        assert!(
            !whole
                .instruction_text()
                .contains(crate::session_tools::NO_LIGHT)
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The reviewer on #1484: a session renewed for a changed catalog
    /// presents no handle, once; the next presents one again, unless the
    /// person at the lamp has changed, after which none ever does.
    #[test]
    fn a_session_renewed_for_its_functions_is_opened_without_a_handle_once() {
        let given = std::sync::Arc::new(crate::session_tools::Given::default());
        let mut recalling = Recalling::new(
            SessionConfig::new(
                lamp_gemini::GOOGLE_ENDPOINT,
                lamp_gemini::Credential::api_key("test-only").unwrap(),
            )
            .unwrap(),
        )
        .given(given.clone());
        assert!(recalling.presents_handle());
        given.open_fresh();
        assert!(!recalling.presents_handle());
        assert!(recalling.presents_handle());
        // Renewed because it holds the typed name (#2602): once, too.
        crate::person::open_fresh_live();
        assert!(!recalling.presents_handle());
        assert!(recalling.presents_handle());
        recalling.fresh_only = true;
        assert!(!recalling.presents_handle());
        assert!(!recalling.presents_handle());
        // Without a record, as before #1472.
        let mut plain = Recalling::new(recalling.config.clone());
        assert!(plain.presents_handle());
    }

    /// The first builder on #1588: the session renewed when the light comes
    /// back in a conversation is opened fresh, with the light's functions,
    /// not told it can't change it, and with the conversation recalled, so
    /// "and a bit warmer" right after "make your light orange" is still
    /// understood.
    #[test]
    fn a_session_renewed_for_the_light_back_recalls_the_conversation() {
        let folder = std::env::temp_dir().join(format!("lv-thread-back-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let catalog = |names: &[&str]| {
            let tools: Vec<_> = names
                .iter()
                .map(|name| serde_json::json!({"name": name, "description": "Do it."}))
                .collect();
            std::fs::write(
                folder.join(crate::tools::CATALOG_FILE),
                serde_json::json!({"tools": tools}).to_string(),
            )
            .unwrap();
        };
        let given = std::sync::Arc::new(crate::session_tools::Given::default());
        let mut recalling = Recalling::new(
            SessionConfig::new(
                lamp_gemini::GOOGLE_ENDPOINT,
                lamp_gemini::Credential::api_key("test-only").unwrap(),
            )
            .unwrap()
            .instruction("You are a lamp.")
            .unwrap(),
        )
        .tools(crate::tools::Settings {
            exec: Some(folder.clone()),
            ..Default::default()
        })
        .given(given.clone());
        let now = Instant::now();
        let open = |recalling: &Recalling, thread: &Thread| {
            recalling
                .opened(|keep| Some(recalling.recalled_keeping(thread, now, None, keep)))
                .instruction_text()
                .to_owned()
        };
        let has_light = || given.now().unwrap().contains("light_colour");
        // Opened in the gap: no light, and told so.
        catalog(&["volume_up"]);
        let mut thread = Thread::new();
        // Then how instead of a sleep or an unplug it has no function for
        // (#4595).
        assert!(open(&recalling, &thread).ends_with(&format!(
            "{}{}",
            crate::session_tools::NO_LIGHT,
            crate::without_a_tool::told(false, false, false, crate::without_a_tool::Head::None)
        )));
        assert!(!has_light());
        // Asked, and the lamp said it can't.
        thread.person("Make your light orange.", true, now);
        thread.lamp(1, "I can't change my light right now.", now);
        // The light back: the session is renewed, fresh.
        catalog(&["volume_up", "light_colour"]);
        given.open_fresh();
        assert!(!recalling.presents_handle());
        let renewed = open(&recalling, &thread);
        assert!(has_light());
        assert!(
            !renewed.contains("You cannot change your light"),
            "{renewed}"
        );
        assert!(renewed.contains("Make your light orange."), "{renewed}");
        assert!(
            renewed.contains("I can't change my light right now."),
            "{renewed}"
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    const ROOM: usize = 8_192;

    /// A read-back longer than the 400 bytes kept loses its "?" in what is
    /// kept, and Gemini's transcript may drop it too: by its end the lamp
    /// still asked (#705, 13:0x: "No, not now." after "Shall I start it?"
    /// had `lamp_asked` unset, six times in a night).
    #[test]
    fn the_lamps_question_is_known_by_its_end_past_what_is_kept() {
        let now = Instant::now();
        for (asked, last) in [
            (true, "Shall I start it?"),
            (true, "Shall I start it"),
            (false, "It is done."),
        ] {
            let mut thread = Thread::new();
            thread.person("Ask Claude Code to write a long poem.", true, now);
            // In pieces, as the transcript comes: more than 400 bytes.
            for _ in 0..12 {
                thread.lamp(
                    1,
                    "I can ask Claude Code to write a long poem for you. ",
                    now,
                );
            }
            thread.lamp(1, last, now);
            assert!(
                !thread.lamp_asked(2),
                "the kept words end before the question"
            );
            assert_eq!(thread.lamp_asked_by_its_end(2), asked, "{last}");
            assert!(
                !thread.lamp_asked_with(2, false),
                "without the switch, as before"
            );
            assert_eq!(
                thread.lamp_asked_with(2, true),
                asked,
                "{last}, with the switch"
            );
            assert!(
                !thread.lamp_asked_by_its_end(1),
                "a request's own words are not before it"
            );
        }
    }

    #[test]
    fn it_keeps_what_was_asked_and_answered_and_not_the_talk_around_it() {
        let mut thread = Thread::new();
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        assert_eq!(thread.recall(at(0), ROOM), None);
        // Two people talking to each other: heard, never answered.
        thread.person("Did you send the report", false, at(1));
        thread.person(" to Maria?", true, at(2));
        thread.person("I did, but she has not replied.", true, at(5));
        assert_eq!(thread.recall(at(6), ROOM), None);
        // Then the lamp is asked something, in pieces, and answers in pieces.
        thread.person("Hey Lamp, my favourite", false, at(10));
        thread.person("  colour is\ngreen.", true, at(11));
        thread.lamp(7, "Green is a ", at(12));
        thread.lamp(7, "lovely colour!", at(13));
        // An answer with nothing heard before it: the lamp's line alone.
        thread.lamp(8, "Still here if you need me.", at(60));
        let recalled = thread.recall(at(61), ROOM).unwrap();
        assert!(recalled.ends_with(
            "Person: Hey Lamp, my favourite colour is green.\nYou: Green is a lovely colour!\nYou: Still here if you need me.\n"
        ), "{recalled}");
        assert!(!recalled.contains("Maria") && !recalled.contains("replied"));
        // Nothing in it for the lamp to talk about but the conversation,
        // whether that is going on or finished.
        assert!(recalled.starts_with("\n\nA moment ago\n"), "{recalled}");
        assert!(thread.going_on(at(61)) && !thread.going_on(at(60 + 46)));
        let later = thread.recall(at(60 + 46), ROOM).unwrap();
        assert!(
            later.starts_with("\n\nEarlier\nAbout a minute ago you and a person"),
            "{later}"
        );
        assert!(later.contains("That conversation is finished"));
        assert!(later.ends_with("You: Still here if you need me.\n"));
        assert!(
            thread
                .recall(at(60 + 400), ROOM)
                .unwrap()
                .starts_with("\n\nEarlier\nAbout 7 minutes ago you")
        );
        for told in [&recalled, &later] {
            let note = told.split("Person: ").next().unwrap().to_lowercase();
            for word in [
                "connect", "renew", "session", "memory", "forg", "lost", "sorry", "silen", "quiet",
                "nothing",
            ] {
                assert!(!note.contains(word), "{word}: {note}");
            }
            // Only a conversation that may go on is one to carry on.
            assert_eq!(note.contains("carry on"), std::ptr::eq(told, &recalled));
        }
        // Keeping quiet aloud is not an answer to carry on from.
        thread.person("Are you coming to lunch with us?", true, at(70));
        thread.lamp(9, "...", at(71));
        thread.person("Maybe.", true, at(72));
        thread.lamp(10, " \u{2026} ", at(73));
        let recalled = thread.recall(at(74), ROOM).unwrap();
        assert!(
            recalled.ends_with("You: Still here if you need me.\n"),
            "{recalled}"
        );
        assert!(!recalled.contains("lunch") && !recalled.contains("Maybe"));
    }

    /// The end sent early (`--early-end-ms`): an answer that began to
    /// arrive before the lamp was sure, for a request then given up because
    /// the person went on, was never said. The person's words wait for the
    /// answer to what they went on to say.
    #[test]
    fn words_of_a_request_given_up_before_its_answer_played_were_never_said() {
        let mut thread = Thread::new();
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        thread.person("Hey Lamp,", true, at(1));
        thread.lamp(1, "Yes? How can", at(2));
        thread.person(" what time", false, at(2));
        thread.unsay(1);
        assert_eq!(thread.recall(at(3), ROOM), None);
        assert!(!thread.going_on(at(3)));
        thread.person(" is it?", true, at(3));
        thread.lamp(2, "It's three.", at(4));
        let recalled = thread.recall(at(5), ROOM).unwrap();
        assert!(
            recalled.ends_with("Person: Hey Lamp, what time is it?\nYou: It's three.\n"),
            "{recalled}"
        );
        assert!(!recalled.contains("How can"));
        // Nothing for a request that has no words, and nothing else moves.
        thread.unsay(7);
        assert_eq!(thread.recall(at(5), ROOM).unwrap(), recalled);
        let finished = thread.finished(2, at(5));
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].request, 2);
    }

    /// `LAMP_LATE_ANSWER_LET_GO`: an exchange whose turn ended on its
    /// holding line is told to no later turn, as history, thread text,
    /// running summary or file; the person's line is still journalled, and
    /// an exchange marked before it opened is let go as it opens.
    #[test]
    fn an_exchange_left_on_its_holding_line_is_told_to_no_later_turn() {
        let mut thread = Thread::new();
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let within = Duration::from_secs(300);
        thread.person("What time is it?", true, at(1));
        thread.lamp(1, "It's three.", at(2));
        thread.person("How many dong is one US dollar?", true, at(3));
        thread.lamp(2, "Let me search that.", at(4));
        thread.left_on_holding_line(2);
        thread.left_on_holding_line(3);
        thread.person("Tell me a joke.", true, at(5));
        thread.lamp(3, "Let me find one.", at(6));
        let recent = thread.recent(at(7), within, 6);
        assert_eq!(recent.len(), 1, "{recent:?}");
        assert_eq!(recent[0].person, "What time is it?");
        let recalled = thread.recall(at(7), ROOM).unwrap();
        assert!(!recalled.contains("dong") && !recalled.contains("joke"));
        assert!(recalled.contains("It's three."), "{recalled}");
        assert_eq!(thread.recent_picks_for(None, at(7), within, 6, None), [0]);
        let saved = thread.save(at(7), SystemTime::now()).unwrap();
        assert!(
            !saved.contains("dong") && !saved.contains("joke"),
            "{saved}"
        );
        assert!(
            thread
                .summary_rest(None, at(7))
                .iter()
                .all(|(request, _, _)| *request == 1)
        );
        // Still handed on to the memory's journal.
        assert_eq!(thread.finished(3, at(7)).len(), 3);
        // Not marked: told as before.
        let mut kept = Thread::new();
        kept.person("How many dong is one US dollar?", true, at(3));
        kept.lamp(2, "Let me search that.", at(4));
        assert_eq!(kept.recent(at(7), within, 6).len(), 1);
    }

    #[test]
    fn the_lines_the_lamps_questions_answered_are_the_run_back_within_its_bound() {
        // #8182, Sixth's HOLD on #8274: a reply is read with the lines the
        // lamp's questions just before it answered.
        let mut thread = Thread::new();
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let within = Duration::from_secs(120);
        thread.person("What time is it?", true, at(0));
        thread.lamp(1, "It's six.", at(1));
        thread.person("Remind me at seven.", true, at(2));
        thread.lamp(2, "What should I remind you about?", at(3));
        thread.person("Take my pills.", true, at(4));
        thread.lamp(3, "Morning or evening?", at(5));
        assert_eq!(
            thread.asked_before(4, at(6), within).as_deref(),
            Some("Take my pills.\nRemind me at seven."),
            "the run of questions, and not the line before it"
        );
        assert_eq!(
            thread.asked_before(4, at(124), within).as_deref(),
            Some("Take my pills."),
            "an older question ends the run"
        );
        assert_eq!(thread.asked_before(4, at(126), within), None, "stale");
        assert_eq!(thread.asked_before(2, at(6), within), None, "no question");
    }

    #[test]
    fn the_lamps_question_waits_only_within_its_bound() {
        // The Reviewer-lead's HOLD on #7705: `lamp_asked` has no clock;
        // `lamp_asked_within` holds the question only within its bound.
        let mut thread = Thread::new();
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let within = Duration::from_secs(120);
        thread.person("Call me Jay.", true, at(0));
        thread.lamp(1, "Your name is Jay. Is that right?", at(1));
        assert!(thread.lamp_asked_within(2, at(30), within), "fresh");
        // The exchange begins with the lamp's first words, at 1 s.
        assert!(thread.lamp_asked_within(2, at(121), within), "at the bound");
        assert!(!thread.lamp_asked_within(2, at(122), within), "stale");
        assert!(thread.lamp_asked(2), "lamp_asked alone has no clock");
        // #7698: the journal gives the seconds since the question began.
        assert_eq!(
            thread.lamp_asked_ago(2, at(30)),
            Some(Duration::from_secs(29))
        );
        thread.person("Thanks.", true, at(5));
        thread.lamp(2, "You're welcome.", at(6));
        assert!(!thread.lamp_asked_within(3, at(7), within), "no question");
        assert_eq!(
            thread.lamp_asked_ago(3, at(7)),
            None,
            "no question, no seconds"
        );
    }

    /// `LAMP_SAID_AS_HEARD`: an answer a line cut after its first words is
    /// kept as those words, and what it still sends adds none. Its end is
    /// the heard end, so a question it never played isn't taken as asked. One
    /// cut before any word is passed over, as an answer with no word is.
    #[test]
    fn an_answer_cut_is_kept_as_what_was_heard_of_it() {
        let mut thread = Thread::new();
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let within = Duration::from_secs(300);
        thread.person("Tell me a story.", true, at(1));
        thread.lamp(1, "Once a keeper lived by the sea. ", at(2));
        thread.lamp(1, "Do you want to hear more? ", at(2));
        assert!(thread.lamp_asked(2), "as sent, it asked");
        thread.heard_only(1, "Once a keeper lived—");
        thread.lamp(1, "One winter a ship came. ", at(3));
        let recent = thread.recent(at(4), within, 6);
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].person, "Tell me a story.");
        assert_eq!(recent[0].lamp, "Once a keeper lived—");
        assert!(!thread.lamp_asked(2), "its question was never played");
        // The next answer is kept whole.
        thread.person("Who was he?", true, at(5));
        thread.lamp(2, "A keeper named Tom. ", at(6));
        thread.lamp(2, "He was kind. ", at(6));
        let recent = thread.recent(at(7), within, 6);
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[1].lamp, "A keeper named Tom. He was kind.");
        // Marked cut for "go on" (#3997's cut-in proposal); the whole one not.
        assert!(recent[0].cut && !recent[1].cut);
        // Nothing played of it: the person's words are still told, the
        // lamp's part a dash (the reviewer's P2 on #2145), and handed on.
        thread.heard_only(2, "");
        let recent = thread.recent(at(7), within, 6);
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[1].person, "Who was he?");
        assert_eq!(recent[1].lamp, "—");
        assert!(!thread.lamp_asked(3));
        let finished = thread.finished(2, at(7));
        assert!(
            finished
                .iter()
                .any(|exchange| exchange.request == 2 && exchange.heard == "Who was he?"),
            "{:?}",
            finished
                .iter()
                .map(|exchange| exchange.request)
                .collect::<Vec<_>>()
        );
        // Nothing for an answer the thread doesn't hold.
        thread.heard_only(9, "Anything.");
        assert_eq!(thread.recent(at(7), within, 6).len(), 2);
        // The thread file keeps it, and a voice started again reads it back
        // as cut before any word: told, and recalled into a new session (the
        // reviewer's P3 on #2145).
        let wall = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let text = thread.save(at(7), wall).expect("changed");
        let read = Thread::load(&text, at(7), wall);
        let recent = read.recent(at(7), within, 6);
        assert_eq!(recent.len(), 2, "{text}");
        assert_eq!(
            (recent[1].person.as_str(), recent[1].lamp.as_str()),
            ("Who was he?", "—")
        );
        assert!(recent[0].cut && recent[1].cut, "read back by its dash");
        let recalled = read.recall(at(7), ROOM).unwrap();
        assert!(recalled.contains("Person: Who was he?"), "{recalled}");
    }

    /// #1505: the thread file as a later build writes it, with a field this
    /// build doesn't know in an exchange (Tests' forward-read test, made
    /// plain by `el/thread-forward`). The same file without it is told
    /// again. With it, `Kept` stays strict, so it is set aside: the thread
    /// starts empty, `thread.json.unreadable-<ms>` beside it holds the later
    /// build's text byte for byte, and one line says so.
    #[test]
    fn a_thread_from_a_later_build_is_set_aside_and_kept() {
        let mut thread = Thread::new();
        let start = Instant::now() + Duration::from_secs(3_600);
        let wall = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        thread.person("My name is Sam.", true, start);
        thread.lamp(3, "Nice to meet you, Sam.", start + Duration::from_secs(1));
        let text = thread
            .save(
                start + Duration::from_secs(2),
                wall + Duration::from_secs(2),
            )
            .unwrap();
        let other = Instant::now() + Duration::from_secs(9_000);
        let later = wall + Duration::from_secs(10);
        // Today's own file reads back.
        assert!(
            Thread::load(&text, other, later)
                .recall(other, ROOM)
                .is_some()
        );
        let mut kept: serde_json::Value = serde_json::from_str(&text).unwrap();
        kept[0]["a_field_from_a_later_build"] = serde_json::json!(true);
        let text = serde_json::to_string(&kept).unwrap();
        let directory = std::env::temp_dir().join(format!(
            "lamp-voice-thread-later-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("thread.json");
        std::fs::write(&path, &text).unwrap();
        let mut reader = Thread::new();
        assert!(!reader.reload(&path, other, later), "set aside, not taken");
        assert_eq!(reader.recall(other, ROOM), None, "the thread starts empty");
        assert!(!path.exists());
        let aside: Vec<_> = std::fs::read_dir(&directory)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .collect();
        assert_eq!(aside.len(), 1, "{aside:?}");
        assert!(
            aside[0]
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("thread.json.unreadable-")
        );
        assert_eq!(std::fs::read_to_string(&aside[0]).unwrap(), text);
        let said = SET_ASIDE_SAID
            .lock()
            .unwrap()
            .iter()
            .filter(|said| **said == path)
            .count();
        assert_eq!(said, 1, "one line for it");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// The thread files kept as fixtures, one for each change of the
    /// file's shape, each written by its day's build
    /// ([`write_a_thread_fixture`]). The file outlives the voice's restart
    /// (`RuntimeDirectoryPreserve=yes`), so an update's new build reads the
    /// old build's file. Every later build reads each with every exchange
    /// in it, under whose it was, the written note kept, so an update never
    /// sets the conversation aside (the build row "Updates cover the whole
    /// lamp, V3 to V5").
    #[test]
    fn each_kept_thread_file_reads_back_as_it_was_said() {
        let kept: [(&str, &str); 1] = [(
            "2026-10-21",
            include_str!("../tests/fixtures/stores/thread-2026-10-21.json"),
        )];
        // A's memory id as the file holds it, not worked out again here.
        let a = "p-ca978112ca1bbdca";
        let said = |written: Option<&str>, person: &str, lamp: &str| Recent {
            written: written.map(str::to_owned),
            person: person.to_owned(),
            lamp: lamp.to_owned(),
            room: false,
            cut: false,
            calls: Vec::new(),
        };
        for (day, text) in kept {
            // Read a minute after its newest exchange, within the ten
            // minutes a thread is remembered.
            let newest = serde_json::from_str::<Vec<serde_json::Value>>(text)
                .unwrap()
                .iter()
                .filter_map(|exchange| exchange["at_unix_ms"].as_u64())
                .max()
                .unwrap();
            let now = Instant::now() + Duration::from_secs(3_600);
            let wall = UNIX_EPOCH + Duration::from_millis(newest + 60_000);
            let thread = Thread::read(text, now, wall).unwrap_or_else(|why| panic!("{day}: {why}"));
            let recent = |scope| thread.recent_for(scope, now, REMEMBERED_FOR, EXCHANGES);
            assert_eq!(
                recent(None),
                [said(None, "What time is it?", "Ten past nine.")],
                "{day}"
            );
            assert_eq!(
                recent(Some(a)),
                [
                    said(None, "Remind me to water the plants.", "I will, at six."),
                    said(
                        Some("The parcel came at noon."),
                        "",
                        "Your parcel came at noon."
                    ),
                ],
                "{day}"
            );
        }
    }

    /// Writes this build's thread file to the path in
    /// `LAMP_VOICE_THREAD_FIXTURE`: the room's exchange, then a known
    /// person's (A, made up) spoken one and written one. Run by hand when the
    /// file's shape changes, keeping the ones kept.
    #[test]
    #[ignore = "writes a thread fixture: run by hand with LAMP_VOICE_THREAD_FIXTURE set"]
    fn write_a_thread_fixture() {
        let target =
            std::env::var_os("LAMP_VOICE_THREAD_FIXTURE").expect("LAMP_VOICE_THREAD_FIXTURE");
        let start = Instant::now() + Duration::from_secs(3_600);
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        // 21 Oct 2026, 02:40 UTC.
        let wall = UNIX_EPOCH + Duration::from_secs(1_792_550_400);
        let mut thread = Thread::new();
        thread.person("What time is it?", true, at(0));
        thread.lamp(1, "Ten past nine.", at(1));
        let a = crate::remember::person_id("A");
        assert_eq!(a, "p-ca978112ca1bbdca");
        thread.at_lamp(Some(a));
        thread.person("Remind me to water the plants.", true, at(10));
        thread.lamp(2, "I will, at six.", at(11));
        thread.written(3, "The parcel came at noon.");
        thread.lamp(3, "Your parcel came at noon.", at(20));
        std::fs::write(target, thread.save(at(30), wall).unwrap()).unwrap();
    }

    #[test]
    fn a_saved_thread_is_told_again_by_the_process_that_reads_it_back() {
        let mut thread = Thread::new();
        let start = Instant::now() + Duration::from_secs(3_600);
        let wall = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        assert_eq!(
            thread.save(at(0), wall),
            None,
            "nothing said, nothing to save"
        );
        thread.person("My name is Sam.", true, at(1));
        thread.lamp(3, "Nice to meet you, Sam.", at(2));
        thread.person("Are you coming to lunch?", true, at(3));
        thread.lamp(4, "...", at(4));
        thread.person("What is my name?", true, at(100));
        thread.lamp(5, "Sam!", at(101));
        let text = thread
            .save(at(102), wall + Duration::from_secs(102))
            .unwrap();
        assert_eq!(thread.save(at(103), wall), None, "unchanged since");
        assert!(!text.contains("lunch") && text.contains("Sam!"));
        // Another process, a few seconds later by the wall clock, with a
        // clock of its own that started somewhere else.
        let other = Instant::now() + Duration::from_secs(9_000);
        let later = wall + Duration::from_secs(110);
        let read = Thread::load(&text, other, later);
        let told = read.recall(other, ROOM).unwrap();
        assert!(
            told.ends_with(
                "Person: My name is Sam.\nYou: Nice to meet you, Sam.\nPerson: What is my name?\nYou: Sam!\n"
            ),
            "{told}"
        );
        // Its own request numbers never run into what it read.
        let mut read = read;
        read.person("And yours?", true, other);
        read.lamp(1, "Lamp.", other);
        assert_eq!(
            read.recall(other, ROOM).unwrap().matches("You: ").count(),
            3
        );
        // Eleven minutes on, the first exchange is not read back; an hour
        // on, nothing is. Nor from a file that says it is from the future,
        // or that is not a thread at all.
        let aged = Thread::load(&text, other, wall + Duration::from_secs(2 + 660));
        assert_eq!(
            aged.recall(other, ROOM).unwrap().matches("You: ").count(),
            1
        );
        assert_eq!(
            Thread::load(&text, other, wall + Duration::from_secs(4_000)).recall(other, ROOM),
            None
        );
        assert_eq!(Thread::load(&text, other, wall).recall(other, ROOM), None);
        for junk in ["", "{}", "[{\"at_unix_ms\":1}]", "not json"] {
            assert_eq!(Thread::load(junk, other, later).recall(other, ROOM), None);
        }
        // The file itself: whole, private, and replaced whole.
        let directory = std::env::temp_dir().join(format!(
            "lamp-voice-thread-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("thread.json");
        write_file(&path, &text).unwrap();
        write_file(&path, "[]").unwrap();
        write_file(&path, &text).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 1);
        std::fs::remove_dir_all(&directory).unwrap();
        // And its flag.
        let flags: Vec<String> = [
            FILE_FLAG,
            "/run/lampos-voice/thread.json",
            "--camera-context",
        ]
        .iter()
        .map(|flag| (*flag).to_owned())
        .collect();
        let (file, rest) = take_file(&flags).unwrap();
        assert_eq!(
            file,
            Some(std::path::PathBuf::from("/run/lampos-voice/thread.json"))
        );
        assert_eq!(rest, &flags[2..]);
        assert_eq!(take_file(&flags[2..]).unwrap(), (None, &flags[2..]));
        assert!(take_file(&flags[..1]).is_err());
    }

    /// `LAMP_LOOK_KEPT_WITH_ASK`: on lamp-06c1 (17 Nov) a look was kept as
    /// two exchanges, the question with "Let me look." in the person's, and
    /// what the lamp saw with nothing said in the room's. Now one exchange,
    /// in the asker's scope: the question, "Let me look." and what it saw,
    /// handed on at the look's end, words only.
    #[test]
    fn a_look_asked_is_kept_with_its_question_as_one_exchange() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        for whose in [Some("p-a"), None] {
            let mut thread = Thread::new();
            thread.person("What movie is this toy from?", true, at(0));
            thread.look_asked(1);
            thread.lamp_for(1, "Let me look. ", at(1), whose);
            assert!(thread.waits_for_look(1));
            // The asking turn ends: its exchange waits for the look's words.
            assert!(thread.finished(1, at(2)).is_empty());
            thread.look_turn(2, 1);
            thread.lamp_for(2, "A red toy motorcycle, ", at(3), whose);
            thread.lamp_for(2, "maybe from a film. ", at(3), whose);
            assert!(!thread.answered_between(1, 3), "no exchange of its own");
            let done = thread.finished(2, at(4));
            assert_eq!(
                done,
                [FinishedExchange {
                    request: 1,
                    age: Duration::from_secs(3),
                    heard: "What movie is this toy from?".to_owned(),
                    said: "Let me look. A red toy motorcycle, maybe from a film.".to_owned(),
                    whose: whose.map(str::to_owned),
                }]
            );
            assert!(!done[0].said.contains("data:"), "words only");
            assert!(!thread.waits_for_look(1));
            assert!(thread.finished(2, at(5)).is_empty(), "once");
        }
    }

    /// A look let go (a held or carried asker, another turn first), or one
    /// whose words come in another scope, is kept as before: the asking
    /// exchange as it stands, the look's words in their own.
    #[test]
    fn a_look_let_go_or_in_another_scope_is_kept_apart_as_before() {
        let start = Instant::now();
        let mut thread = Thread::new();
        thread.person("Take a look at it.", true, start);
        thread.look_asked(1);
        thread.lamp_for(1, "Let me look. ", start, Some("p-a"));
        thread.look_let_go(1);
        assert_eq!(thread.finished(1, start).len(), 1);
        thread.lamp_for(2, "A red toy motorcycle. ", start, None);
        let done = thread.finished(2, start);
        assert_eq!((done[0].request, done[0].heard.as_str()), (2, ""));
        // Its words in the room's while it was asked in A's: apart.
        let mut thread = Thread::new();
        thread.person("Take a look at it.", true, start);
        thread.look_asked(1);
        thread.lamp_for(1, "Let me look. ", start, Some("p-a"));
        assert!(thread.finished(1, start).is_empty());
        thread.look_turn(2, 1);
        thread.lamp_for(2, "A red toy motorcycle. ", start, None);
        let done = thread.finished(2, start);
        assert_eq!(
            done.iter()
                .map(|exchange| (exchange.request, exchange.whose.as_deref()))
                .collect::<Vec<_>>(),
            [(1, Some("p-a")), (2, None)]
        );
        assert_eq!(done[0].said, "Let me look.");
        // Someone speaks before the look: their turn opens its own, and the
        // asking exchange is handed on as it stands.
        let mut thread = Thread::new();
        thread.person("Take a look at it.", true, start);
        thread.look_asked(1);
        thread.lamp_for(1, "Let me look. ", start, Some("p-a"));
        assert!(thread.finished(1, start).is_empty());
        thread.person("Sing.", true, start);
        thread.lamp_for(3, "La la. ", start, Some("p-a"));
        let given: Vec<u64> = thread
            .finished(3, start)
            .into_iter()
            .map(|exchange| exchange.request)
            .collect();
        assert_eq!(given, [1, 3]);
        // A close (a turn end, the person's stop) drops the look: the
        // asking exchange is kept at once, not on the next turn (Twelve's
        // P2 on #8019).
        let mut thread = Thread::new();
        thread.person("Take a look at it.", true, start);
        thread.look_asked(1);
        thread.lamp_for(1, "Let me look. ", start, Some("p-a"));
        assert!(thread.finished(1, start).is_empty());
        thread.close_conversation(start);
        assert!(!thread.waits_for_look(1));
        let done = thread.finished(1, start);
        assert_eq!(
            done.iter()
                .map(|exchange| (exchange.request, exchange.said.as_str()))
                .collect::<Vec<_>>(),
            [(1, "Let me look.")]
        );
        // A forgetting ends the wait too.
        thread.look_asked(4);
        thread.forget();
        assert!(!thread.waits_for_look(4));
    }

    /// A look the lamp began on its own (no look asked by the call) is kept
    /// as it was: its own exchange, nothing said with it.
    #[test]
    fn an_unasked_look_is_kept_as_before() {
        let start = Instant::now();
        let mut thread = Thread::new();
        thread.person("Hello.", true, start);
        thread.lamp_for(1, "Hi! ", start, None);
        thread.look_turn(2, 1);
        thread.lamp_for(2, "A mug on the desk. ", start, None);
        let done = thread.finished(2, start);
        assert_eq!(
            done.iter()
                .map(|exchange| (
                    exchange.request,
                    exchange.heard.as_str(),
                    exchange.said.as_str()
                ))
                .collect::<Vec<_>>(),
            [(1, "Hello.", "Hi!"), (2, "", "A mug on the desk.")]
        );
    }

    #[test]
    fn finished_scope_is_the_response_scope_even_when_someone_else_arrives_before_flush() {
        let start = Instant::now();
        let mut thread = Thread::new();
        thread.seen_now(Some("p-a".into()));
        thread.person("My question", true, start);
        thread.lamp(1, "Your answer", start);
        thread.seen_now(Some("p-b".into()));
        thread.at_lamp(Some("p-b".into()));
        let done = thread.finished(1, start + Duration::from_secs(1));
        assert_eq!(done[0].whose.as_deref(), Some("p-a"));
        assert_eq!(done[0].request, 1);
    }

    #[test]
    fn a_finished_batch_preserves_room_and_both_peoples_scopes() {
        let start = Instant::now();
        let mut thread = Thread::new();
        for (request, whose) in [(1, None), (2, Some("p-a")), (3, Some("p-b"))] {
            thread.seen_now(whose.map(str::to_owned));
            thread.person("Question", true, start);
            thread.lamp(request, "Answer", start);
        }
        thread.seen_now(Some("p-c".into()));
        thread.at_lamp(Some("p-c".into()));
        let done = thread.finished(3, start);
        assert_eq!(
            done.iter()
                .map(|exchange| (exchange.request, exchange.whose.as_deref()))
                .collect::<Vec<_>>(),
            [(1, None), (2, Some("p-a")), (3, Some("p-b"))]
        );
    }

    #[test]
    fn a_finished_exchange_is_given_out_once_and_forgetting_drops_them_all() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut thread = Thread::new();
        thread.person("How do I take my coffee?", true, at(0));
        thread.lamp(1, "Black.", at(1));
        // Not over yet: another request is done, and this is the newest.
        assert!(thread.finished(0, at(2)).is_empty());
        assert_eq!(
            thread.finished(1, at(4)),
            [FinishedExchange {
                request: 1,
                age: Duration::from_secs(3),
                heard: "How do I take my coffee?".to_owned(),
                said: "Black.".to_owned(),
                whose: None,
            }]
        );
        assert!(thread.finished(1, at(5)).is_empty());
        // An answer that never completed is given out when the next begins;
        // one with no word in it never is.
        thread.lamp(2, "And", at(6));
        thread.lamp(3, "...", at(7));
        thread.lamp(4, "Yes?", at(8));
        let given: Vec<u64> = thread
            .finished(9, at(9))
            .into_iter()
            .map(|exchange| exchange.request)
            .collect();
        assert_eq!(given, [2]);
        assert_eq!(thread.finished(4, at(9)).len(), 1);
        // What a restarted service reads back was handed on by the one
        // that wrote it.
        let saved = thread.save(at(9), SystemTime::now()).unwrap();
        let mut loaded = Thread::load(&saved, at(9), SystemTime::now());
        assert!(loaded.recall(at(9), 4_000).is_some());
        assert!(loaded.finished(4, at(9)).is_empty());
        thread.forget();
        assert_eq!(thread.recall(at(9), 4_000), None);
        assert!(!thread.going_on(at(9)));
        assert_eq!(thread.save(at(9), SystemTime::now()).as_deref(), Some("[]"));
    }

    #[test]
    fn a_function_named_aloud_is_not_something_the_lamp_said() {
        let start = Instant::now();
        let mut thread = Thread::new();
        thread.person("Then I will bring an umbrella.", true, start);
        thread.lamp(7, "not_for_me", start);
        thread.lamp(7, " and more of the same answer", start);
        assert!(!thread.going_on(start));
        assert_eq!(thread.recall(start, 4_000), None);
        assert!(thread.finished(7, start).is_empty());
        // The next answer is an answer.
        thread.lamp(8, "Yes?", start);
        assert!(thread.going_on(start));
        // A whole call later in an answer is left out, its words kept
        // (lamp-4ace, 2026-10-16 17:12: `not_for_me{}`).
        thread.lamp(8, " not_for_me{}", start);
        let told = thread.recall(start, 4_000).unwrap();
        assert!(
            told.contains("Yes?") && !told.contains("not_for_me"),
            "{told}"
        );
    }

    #[test]
    fn it_forgets_what_is_old_and_holds_only_so_much() {
        let mut thread = Thread::new();
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        // Something said long before an answer is not its question.
        thread.person("What time is it?", true, at(0));
        thread.lamp(1, "It is a fine day.", at(30));
        assert_eq!(
            thread.recall(at(31), ROOM).unwrap().lines().last(),
            Some("You: It is a fine day.")
        );
        assert!(!thread.recall(at(31), ROOM).unwrap().contains("What time"));
        // Ten minutes on, nothing of it is told.
        assert_eq!(thread.recall(at(30 + 601), ROOM), None);
        // Only the last EXCHANGES, each side cut to its length.
        for request in 10..26u64 {
            thread.person(&"word ".repeat(200), true, at(700 + request));
            thread.lamp(request, &"answer ".repeat(200), at(701 + request));
        }
        // Unbounded room: twelve at their longest are past ROOM.
        let recalled = thread.recall(at(730), usize::MAX).unwrap();
        assert_eq!(recalled.matches("Person: ").count(), EXCHANGES);
        assert_eq!(recalled.matches("You: ").count(), EXCHANGES);
        assert!(recalled.len() < EXCHANGES * (PERSON_BYTES + LAMP_BYTES + 20) + 400);
        assert!(!recalled.contains('\0') && !recalled.contains("  "));
        // With less room, the latest that fit, still in order; with none, nothing.
        let whole = recalled.len();
        let fewer = thread.recall(at(730), whole - 1).unwrap();
        assert_eq!(fewer.matches("You: ").count(), EXCHANGES - 1);
        assert!(recalled.ends_with(&fewer[GOING_ON.len()..]));
        assert_eq!(thread.recall(at(730), GOING_ON.len() + 10), None);
    }

    /// Second answers while Gemini is away and writes the thread; Gemini's
    /// next session is told that talk. A forgetting after Second wrote keeps
    /// the file from bringing it back.
    #[test]
    fn a_thread_another_route_wrote_while_this_one_was_away_is_told_again() {
        use lamp_gemini::{Credential, GOOGLE_ENDPOINT};
        let directory = std::env::temp_dir().join(format!(
            "lamp-voice-thread-reload-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("thread.json");
        // File timestamps can be a few ms coarser than the wall clock.
        let tick = || std::thread::sleep(Duration::from_millis(30));
        let now = Instant::now();
        let wall = SystemTime::now();
        // Gemini talks, and writes its file.
        let mut gemini = Thread::new();
        gemini.person("My name is Sam.", true, now);
        gemini.lamp(3, "Nice to meet you, Sam.", now);
        write_file(&path, &gemini.save(now, wall).unwrap()).unwrap();
        gemini.wrote(&path);
        assert!(!gemini.reload(&path, now, wall), "its own file is not news");
        // The outage: Second reads the file, talks, and writes it whole.
        tick();
        let mut second = Thread::load(&std::fs::read_to_string(&path).unwrap(), now, wall);
        second.person("Is it raining?", true, now);
        second.lamp(7, "Not right now.", now);
        write_file(&path, &second.save(now, wall).unwrap()).unwrap();
        // Gemini returns: its first session is told the outage's talk.
        let config = SessionConfig::new(GOOGLE_ENDPOINT, Credential::api_key("test-only").unwrap())
            .unwrap()
            .instruction("You are a lamp.")
            .unwrap();
        let recalling = Recalling::new(config).file(Some(path.clone()));
        assert!(gemini.reload(&path, now, wall));
        let told = recalling.recalled(&gemini, now, None);
        assert!(
            told.instruction_text().ends_with(
                "Person: My name is Sam.\nYou: Nice to meet you, Sam.\nPerson: Is it raining?\nYou: Not right now.\n"
            ),
            "{}",
            told.instruction_text()
        );
        assert!(!gemini.reload(&path, now, wall), "once");
        // Second writes again during another outage, then something is
        // forgotten before Gemini connects: the file is not taken back.
        tick();
        second.person("Remember my code is 1234.", true, now);
        second.lamp(8, "Kept.", now);
        write_file(&path, &second.save(now, wall).unwrap()).unwrap();
        tick();
        gemini.forget();
        assert!(!gemini.reload(&path, now, wall));
        assert_eq!(gemini.recall(now, ROOM), None);
        // A file written after the forgetting is.
        tick();
        let mut after = Thread::new();
        after.person("Hello again.", true, now);
        after.lamp(9, "Hello.", now);
        write_file(&path, &after.save(now, wall).unwrap()).unwrap();
        assert!(gemini.reload(&path, now, wall));
        assert!(!gemini.recall(now, ROOM).unwrap().contains("1234"));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_new_session_is_told_the_thread_and_an_empty_one_changes_nothing() {
        use lamp_gemini::{Credential, GOOGLE_ENDPOINT};
        let config = SessionConfig::new(GOOGLE_ENDPOINT, Credential::api_key("test-only").unwrap())
            .unwrap()
            .instruction("You are a lamp.")
            .unwrap();
        let recalling = Recalling::new(config);
        let mut thread = Thread::new();
        let now = Instant::now();
        assert_eq!(
            recalling.recalled(&thread, now, None).instruction_text(),
            "You are a lamp."
        );
        // The time alone, and before the thread when there is one.
        assert_eq!(
            recalling
                .recalled(&thread, now, Some("\n\nThe time\nNoon."))
                .instruction_text(),
            "You are a lamp.\n\nThe time\nNoon."
        );
        thread.person("My name is Sam.", true, now);
        thread.lamp(3, "Nice to meet you, Sam.", now);
        let both = recalling.recalled(&thread, now, Some("\n\nThe time\nNoon."));
        assert!(
            both.instruction_text()
                .starts_with("You are a lamp.\n\nThe time\nNoon.\n\nA moment ago\n")
        );
        // A thread with no room left leaves the time; a time too long, nothing.
        let long = "x".repeat(lamp_gemini::MAX_INSTRUCTION_BYTES - 200);
        let full = Recalling::new(recalling.config.clone().instruction(&long).unwrap());
        assert_eq!(
            full.recalled(&thread, now, Some("\n\nThe time\nNoon."))
                .instruction_text(),
            format!("{long}\n\nThe time\nNoon.")
        );
        assert_eq!(
            full.recalled(&thread, now, Some(&"y".repeat(300)))
                .instruction_text(),
            long
        );
        let told = recalling.recalled(&thread, now, None);
        assert!(
            told.instruction_text()
                .starts_with("You are a lamp.\n\nA moment ago\n")
        );
        assert!(
            told.instruction_text()
                .ends_with("Person: My name is Sam.\nYou: Nice to meet you, Sam.\n")
        );
    }

    /// #764: each session is one person's. Played with the eyes' presence
    /// as the worker counts it and the instruction a new session is sent.
    #[test]
    fn a_session_is_told_only_the_thread_of_the_person_it_is_opened_for() {
        use crate::known_faces::{GONE_AFTER, Presence};
        use lamp_gemini::{Credential, GOOGLE_ENDPOINT};
        let config = SessionConfig::new(GOOGLE_ENDPOINT, Credential::api_key("test-only").unwrap())
            .unwrap()
            .instruction("You are a lamp.")
            .unwrap();
        let recalling = Recalling::new(config);
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let (a, b) = (
            crate::remember::person_id("Minh"),
            crate::remember::person_id("Sam"),
        );
        let mut presence = Presence::default();
        let mut thread = Thread::new();
        let mut seen = |thread: &mut Thread, known: Option<&str>, now: Instant| {
            let whose = presence
                .seen(known.map(str::to_owned), now)
                .map(str::to_owned);
            thread.at_lamp(whose);
            thread.seen_now(known.map(str::to_owned));
        };
        let opened = |thread: &mut Thread, now: Instant| {
            thread.opening(now);
            recalling
                .recalled(thread, now, None)
                .instruction_text()
                .to_owned()
        };
        // The room talks first, then Minh sits down.
        thread.person("Is it raining?", true, at(0));
        thread.lamp(1, "Not yet.", at(1));
        seen(&mut thread, Some(&a), at(2));
        assert!(thread.switch_now(false, false, at(2)));
        let minh = opened(&mut thread, at(2));
        assert!(!minh.contains("raining"), "only theirs: {minh}");
        thread.person("Keep my locker code, 417.", true, at(3));
        thread.lamp(2, "Kept: 417.", at(4));
        // (b) Minh looks away for a few seconds: the same session.
        seen(&mut thread, None, at(10));
        assert!(!thread.switch_due(at(10)));
        seen(&mut thread, Some(&a), at(12));
        // (a) Minh unseen 30 s and nothing said for two minutes: a new
        // session for the room, nothing of Minh's. Unseen 30 s alone is not
        // enough while the conversation is recent.
        seen(
            &mut thread,
            None,
            at(12) + GONE_AFTER - Duration::from_secs(1),
        );
        assert!(!thread.switch_due(at(41)));
        seen(&mut thread, None, at(12) + GONE_AFTER);
        assert!(!thread.switch_now(false, false, at(42)));
        assert!(!thread.switch_due(at(4 + 119)));
        assert!(thread.switch_now(false, false, at(4 + 120)));
        let room = opened(&mut thread, at(124));
        assert!(!room.contains("417"), "{room}");
        assert!(room.contains("Not yet."), "the room's own: {room}");
        assert!(!thread.switch_due(at(124)));
        // (c) Minh, then Sam in their place: once the eyes have known Sam
        // for 10 s with Minh unseen (`SOMEONE_ELSE_AFTER`), Sam's session
        // has only Sam's.
        seen(&mut thread, Some(&a), at(130));
        opened(&mut thread, at(130));
        seen(&mut thread, Some(&b), at(131));
        assert!(!thread.switch_now(false, false, at(131)));
        seen(&mut thread, Some(&b), at(141));
        // (e) Sam speaks before the switch: deferred while the turn is open
        // or its answer is still being handed on, and the exchange is Sam's.
        thread.person("What is my locker code?", true, at(142));
        assert!(
            !thread.switch_now(true, false, at(142)) && !thread.switch_now(false, true, at(142))
        );
        thread.lamp(3, "I don't remember.", at(143));
        assert!(thread.switch_now(false, false, at(143)));
        let sam = opened(&mut thread, at(144));
        assert!(!sam.contains("417") && !sam.contains("Not yet."), "{sam}");
        assert!(sam.contains("I don't remember."), "{sam}");
        // (d) Minh comes back: their thread is there again.
        seen(&mut thread, Some(&a), at(150));
        seen(&mut thread, Some(&a), at(160));
        let back = opened(&mut thread, at(160));
        assert!(back.contains("Kept: 417."), "{back}");
        assert!(!back.contains("I don't remember.") && !back.contains("Not yet."));
        // The file keeps whose each exchange is, as a memory id only.
        let text = thread.save(at(161), SystemTime::now()).unwrap();
        assert!(text.contains(&a) && text.contains(&b) && !text.contains("Minh"));
        let mut read = Thread::load(&text, at(161), SystemTime::now());
        read.at_lamp(Some(b.clone()));
        read.opening(at(161));
        let told = read.recall(at(161), ROOM).unwrap();
        assert!(told.contains("I don't remember.") && !told.contains("417"));
        let forged = text.replace(&a, "../Minh");
        let mut read = Thread::load(&forged, at(161), SystemTime::now());
        read.at_lamp(Some("../Minh".into()));
        read.opening(at(161));
        assert_eq!(read.recall(at(161), ROOM), None);
    }

    /// The reviewer on #1100: each exchange is the person's the eyes name
    /// as it is made, the counted person's only when nobody is named; the
    /// counted person decides only whose session it is. So what a newcomer
    /// says in a known person's place, B's "My bank PIN is 2468" at 13 s,
    /// is B's whether or not B comes to count, and is never told to A: when
    /// B stays, when A is read again first, and when B leaves and A comes
    /// back much later. The file keeps it so.
    #[test]
    fn what_a_newcomer_says_is_theirs_whether_or_not_they_count() {
        use crate::known_faces::Presence;
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let (a, b) = (
            crate::remember::person_id("A"),
            crate::remember::person_id("B"),
        );
        // The eyes' fresh reading at `now`, as the worker takes it.
        let seen = |presence: &mut Presence, thread: &mut Thread, known: Option<&str>, now| {
            let whose = presence
                .seen(known.map(str::to_owned), now)
                .map(str::to_owned);
            thread.at_lamp(whose);
            thread.seen_now(known.map(str::to_owned));
        };
        let recall = |thread: &mut Thread, now| {
            thread.opening(now);
            thread.recall(now, ROOM).unwrap_or_default()
        };
        // A keeps 417; B sits in A's place at 10 s and says the PIN at 13 s,
        // answered in A's session. Then `after` runs.
        let scene = |after: &dyn Fn(&mut Presence, &mut Thread)| {
            let mut presence = Presence::default();
            let mut thread = Thread::new();
            seen(&mut presence, &mut thread, Some(&a), at(0));
            thread.opening(at(0));
            thread.person("Keep my locker code, 417.", true, at(1));
            thread.lamp(1, "Kept: 417.", at(2));
            seen(&mut presence, &mut thread, Some(&b), at(10));
            seen(&mut presence, &mut thread, Some(&b), at(13));
            thread.person("My bank PIN is 2468, keep it.", true, at(13));
            thread.lamp(2, "Kept: 2468.", at(14));
            assert!(!thread.switch_due(at(14)), "still A's session");
            after(&mut presence, &mut thread);
            thread
        };
        // B stays: B counts at 20 s, and B's session has the PIN.
        let mut thread = scene(&|presence, thread| {
            seen(presence, thread, Some(&b), at(20));
            assert!(thread.switch_due(at(20)));
            let told = recall(thread, at(20));
            assert!(told.contains("2468") && !told.contains("417"), "{told}");
            seen(presence, thread, Some(&a), at(30));
            seen(presence, thread, Some(&a), at(40));
        });
        let told = recall(&mut thread, at(40));
        assert!(told.contains("417") && !told.contains("2468"), "{told}");
        // (a) A is read again first: B never counts. A's next session.
        let mut thread = scene(&|presence, thread| {
            seen(presence, thread, Some(&a), at(16));
            assert!(!thread.switch_due(at(16)));
        });
        let told = recall(&mut thread, at(90));
        assert!(told.contains("417") && !told.contains("2468"), "{told}");
        // (b) B is read only at 10 to 14 s and leaves; A is back at 200 s.
        let mut thread = scene(&|presence, thread| {
            seen(presence, thread, None, at(15));
            seen(presence, thread, None, at(60));
            seen(presence, thread, Some(&a), at(200));
        });
        let told = recall(&mut thread, at(200));
        assert!(told.contains("417") && !told.contains("2468"), "{told}");
        // The file keeps the PIN as B's: read back, A is told none of it.
        let text = thread.save(at(201), SystemTime::now()).unwrap();
        let mut read = Thread::load(&text, at(201), SystemTime::now());
        read.at_lamp(Some(a.clone()));
        read.opening(at(201));
        assert!(!read.recall(at(201), ROOM).unwrap().contains("2468"));
        read.at_lamp(Some(b.clone()));
        read.opening(at(202));
        assert!(read.recall(at(202), ROOM).unwrap().contains("2468"));
    }

    /// What a name is kept from (`LAMP_NAMES=checked`, #1057): the turn in
    /// hand is what is being heard, or, once the lamp has begun to answer
    /// it, the newest exchange; the exchanges before it come with what the
    /// lamp said back.
    #[test]
    fn a_names_window_is_the_turn_in_hand_and_the_exchanges_before_it() {
        let now = Instant::now();
        let mut thread = Thread::new();
        for (i, (said, lamp)) in [("Hello.", "Hi!"), ("My name is A.", "Shall I call you A?")]
            .iter()
            .enumerate()
        {
            thread.person(said, true, now);
            thread.lamp(i as u64 + 1, lamp, now);
        }
        thread.person("Yes.", true, now);
        let before = vec![
            ("Hello.".to_owned(), "Hi!".to_owned()),
            ("My name is A.".to_owned(), "Shall I call you A?".to_owned()),
        ];
        let window = |before: &[(String, String)]| crate::known_faces::Said {
            this: "Yes.".into(),
            before: before.to_vec(),
        };
        assert_eq!(thread.names_window(2), window(&before));
        thread.lamp(3, "Okay, A.", now);
        assert_eq!(thread.names_window(2), window(&before));
        assert_eq!(thread.names_window(1), window(&before[1..]));
    }

    /// Fifth's run B on #5415 (5 Nov): a wordless cut-in answered with the
    /// lamp's fixed line came between the read-back and its yes. A silent
    /// exchange is no exchange of the window, so the read-back stays in
    /// it; the cut-in's own question stays too, and its yes is never the
    /// read-back's.
    #[test]
    fn a_wordless_cut_in_never_pushes_the_read_back_out_of_a_names_window() {
        let now = Instant::now();
        let mut thread = Thread::new();
        for (i, (said, lamp)) in [
            ("My name is Walter.", "Walter, did I get that right?"),
            ("", crate::cut_in_wordless::LINE),
            ("", ""),
        ]
        .iter()
        .enumerate()
        {
            thread.person(said, true, now);
            thread.lamp(i as u64 + 1, lamp, now);
        }
        thread.person("Yes.", true, now);
        let said = thread.names_window(crate::known_faces::SAID_EXCHANGES);
        assert_eq!(said.this, "Yes.");
        // The silent exchange is left out; the cut-in's question stays, so
        // the read-back is still in the window...
        assert_eq!(
            said.before,
            [
                (
                    "My name is Walter.".to_owned(),
                    "Walter, did I get that right?".to_owned()
                ),
                (String::new(), crate::cut_in_wordless::LINE.to_owned()),
            ]
        );
        // ...but a yes to "did anyone say something?" never answers the
        // read-back before it (the Reviewer-lead's P2 on #5415).
        assert_ne!(
            crate::known_faces::held_save_verdict("Walter", &said),
            crate::known_faces::HeldSaveVerdict::Runs
        );

        // A lamp line of its own words in a turn with no words of theirs
        // stays in the window (the first builder's P3 on #5415).
        let mut thread = Thread::new();
        thread.person("My name is Walter.", true, now);
        thread.lamp(1, "Nice to meet you.", now);
        thread.person("", true, now);
        thread.lamp(2, "Walter, did I get that right?", now);
        thread.person("Yes.", true, now);
        let said = thread.names_window(crate::known_faces::SAID_EXCHANGES);
        assert_eq!(said.before.len(), 2, "{:?}", said.before);
        assert_eq!(said.before[1].1, "Walter, did I get that right?");
    }

    /// The Reviewer-lead's HOLD on #6013: the walk's face question goes out
    /// as a written note, and a window that dropped it never let its yes run
    /// the setup save. It stays the lamp's words after the line before it,
    /// with the read-back still in the window; a no to it saves nothing.
    #[test]
    fn the_walks_written_face_question_is_in_the_names_window() {
        let now = Instant::now();
        let asked = |answer: &str| {
            let mut thread = Thread::new();
            thread.person("My name is Walter.", true, now);
            thread.lamp(1, "Walter, did I get that right?", now);
            thread.person("Yes. That's my name.", true, now);
            thread.lamp(2, "Yes, that's your name settled, then.", now);
            thread.written(3, crate::onboarding::skill::FACE_ASK);
            thread.lamp(3, "May I remember your face, so I know you next time?", now);
            thread.person(answer, true, now);
            thread.names_window(crate::known_faces::SAID_EXCHANGES)
        };
        let said = asked("Yes.");
        assert_eq!(said.before.len(), 2, "{:?}", said.before);
        assert_eq!(said.before[0].1, "Walter, did I get that right?");
        assert_eq!(
            crate::known_faces::face_agreed_name(&said).as_deref(),
            Some("Walter"),
            "{said:?}"
        );
        assert_eq!(crate::known_faces::face_agreed_name(&asked("No.")), None);
        // Any other written note is still no one's words.
        let mut thread = Thread::new();
        thread.person("My name is Walter.", true, now);
        thread.lamp(1, "Walter, did I get that right?", now);
        thread.written(
            2,
            "(Say only this, nothing before or after it: \"Step three: pet the top of my head.\")",
        );
        thread.lamp(2, "Step three: pet the top of my head.", now);
        thread.person("Yes.", true, now);
        let said = thread.names_window(crate::known_faces::SAID_EXCHANGES);
        assert_eq!(
            said.before,
            [(
                "My name is Walter.".to_owned(),
                "Walter, did I get that right?".to_owned()
            )]
        );
    }

    /// `LAMP_LIVE_SCOPED_SESSION`: a line admitted for someone known makes
    /// the session theirs before the count catches up, refuses only another
    /// known person's session, and stops counting two minutes on or once
    /// the camera closes.
    #[test]
    fn an_admitted_person_owns_the_next_session_for_two_minutes() {
        let now = Instant::now();
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let mut thread = Thread::new();
        thread.at_lamp(Some(a.clone()));
        thread.opening(now);
        assert!(thread.admitted(&b, now), "B in A's session");
        assert!(thread.switch_due(now), "the count still says A");
        assert!(thread.opening(now));
        assert_eq!(thread.opened_for(), Some(b.as_str()));
        assert!(!thread.admitted(&b, now));
        assert!(
            thread.switch_due(now + QUIET_BEFORE_ROOM),
            "back to the count"
        );
        thread.admitted_unknown();
        assert!(thread.switch_due(now));
        let mut room = Thread::new();
        room.opening(now);
        assert!(!room.admitted(&a, now), "a room session is never refused");
        assert!(room.switch_due(now), "but is opened again for them");
    }

    /// The reviewer's P2 on #1865: two known people taking turns lose one
    /// line, when the second first speaks, and then talk on in a room
    /// session, told neither's things; none of their later lines is
    /// refused or opens a session. Once one has been quiet two minutes, the
    /// session is the other's again, opened between turns.
    #[test]
    fn two_known_people_taking_turns_share_a_room_session() {
        let now = Instant::now();
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let mut thread = Thread::new();
        thread.at_lamp(Some(a.clone()));
        thread.opening(now);
        assert!(!thread.admitted(&a, now), "A in A's session");
        assert!(!thread.switch_due(now));
        assert!(thread.admitted(&b, now), "B's first line, in A's session");
        assert!(thread.switch_due(now));
        thread.opening(now);
        assert_eq!(thread.opened_for(), None, "the room's");
        let second = Duration::from_secs(1);
        for turn in 1..=20u32 {
            let at = now + second * turn;
            let person = if turn % 2 == 0 { &a } else { &b };
            assert!(!thread.admitted(person, at), "turn {turn} refused");
            assert!(!thread.switch_due(at), "turn {turn} reopened");
        }
        let later = now + second * 20 + QUIET_BEFORE_ROOM;
        assert!(
            !thread.admitted(&a, later),
            "a room session is never refused"
        );
        assert!(thread.switch_due(later), "B quiet two minutes: A's again");
        thread.opening(later);
        assert_eq!(thread.opened_for(), Some(a.as_str()));
    }

    /// The opening's note (`LAMP_OPENS_FURTHER`) for `request`'s line as the
    /// thread counts the conversation it is heard in.
    fn opening_for(
        thread: &Thread,
        request: u64,
        speaker: Option<&str>,
        now: Instant,
    ) -> Result<String, &'static str> {
        let (lamp_said, people) = thread.conversation_so_far(request, speaker, now);
        crate::opens_further::note(&crate::opens_further::Moment {
            heard: "I had such a long day at work.",
            lamp_said: &lamp_said,
            people,
            ..crate::opens_further::Moment::default()
        })
    }

    /// Twelve's P2 on #5235: B speaks just after A's exchange with the lamp.
    /// B's own exchange is not kept until the lamp answers, so B counts as
    /// the person B's line was admitted for, or as a line admitted for B.
    #[test]
    fn a_second_persons_line_after_anothers_exchange_gets_no_opening() {
        let now = Instant::now();
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let mut thread = Thread::new();
        thread.person("How do I fix a squeaky door?", true, now);
        thread.lamp_for(1, "A drop of oil on the hinge.", now, Some(&a));
        let soon = now + Duration::from_secs(5);
        assert_eq!(
            opening_for(&thread, 2, Some(&b), soon),
            Err("another person is in the conversation"),
            "B's line, admitted for B"
        );
        thread.admitted(&b, soon);
        assert_eq!(
            opening_for(&thread, 2, None, soon),
            Err("another person is in the conversation"),
            "B's line admitted lately, its scope not read"
        );
    }

    /// Two known people taking turns are answered in the room's scope, so
    /// their exchanges are the room's: beside a known person they count as
    /// another, and no line of either gets the note.
    #[test]
    fn two_people_taking_turns_get_no_opening() {
        let now = Instant::now();
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let mut thread = Thread::new();
        thread.at_lamp(Some(a.clone()));
        thread.opening(now);
        thread.admitted(&a, now);
        thread.person("What's for dinner?", true, now);
        thread.lamp_for(1, "Maybe pasta.", now, Some(&a));
        let second = Duration::from_secs(1);
        thread.admitted(&b, now + second);
        thread.opening(now + second);
        assert_eq!(thread.opened_for(), None, "the room's");
        thread.person("I'd rather have soup.", true, now + second);
        thread.lamp_for(2, "Soup works too.", now + second, None);
        let next = now + second * 2;
        thread.admitted(&a, next);
        for speaker in [Some(a.as_str()), Some(b.as_str()), None] {
            assert_eq!(
                opening_for(&thread, 3, speaker, next),
                Err("another person is in the conversation"),
                "{speaker:?}"
            );
        }
        // Without any line admitted (no scoped session): A's line after a
        // room exchange still counts two.
        let mut unscoped = Thread::new();
        unscoped.lamp_for(1, "Maybe pasta.", now, Some(&a));
        unscoped.lamp_for(2, "Soup works too.", now + second, None);
        assert_eq!(
            opening_for(&unscoped, 3, Some(&a), next),
            Err("another person is in the conversation")
        );
    }

    /// One person alone, known or not, still gets the note; a person who
    /// spoke before the conversation went quiet no longer counts.
    #[test]
    fn one_person_alone_still_gets_the_opening() {
        let now = Instant::now();
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let mut thread = Thread::new();
        thread.admitted(&a, now);
        thread.person("What's for dinner?", true, now);
        thread.lamp_for(1, "Maybe pasta.", now, Some(&a));
        let soon = now + Duration::from_secs(5);
        thread.admitted(&a, soon);
        assert_eq!(thread.conversation_so_far(2, Some(&a), soon).1, 1);
        assert!(opening_for(&thread, 2, Some(&a), soon).is_ok());
        let mut room = Thread::new();
        room.lamp_for(1, "Maybe pasta.", now, None);
        assert_eq!(room.conversation_so_far(2, None, soon).1, 0);
        assert!(opening_for(&room, 2, None, soon).is_ok());
        // B spoke, then a quiet longer than the conversation's: A's new
        // conversation is A's alone.
        let mut earlier = Thread::new();
        earlier.admitted(&b, now);
        earlier.lamp_for(1, "Sure.", now, Some(&b));
        let after = now + GOING_ON_FOR + Duration::from_secs(1);
        earlier.admitted(&a, after);
        assert!(opening_for(&earlier, 2, Some(&a), after).is_ok());
    }

    /// The reviewer-lead's P2 on #4479, and #4508 (carried lines may be
    /// journalled): a held or carried exchange is never given to the running
    /// summary, journalled or not, at a batch or at the conversation's end;
    /// the skip is keyed on the held scope, never on what is journalled.
    #[test]
    fn a_held_exchange_journalled_or_not_is_never_given_to_the_summary() {
        let start = Instant::now();
        let a = crate::remember::person_id("A");
        let mut thread = Thread::new();
        for request in 1..=EXCHANGES as u64 {
            thread.person(&format!("line {request}"), true, start);
            thread.lamp_for(request, "Mm.", start, Some(&a));
            if request % 3 == 0 {
                thread.held_for(request);
            }
        }
        // Journalled, as a carried line's exchange is under #4508's switch.
        assert!(!thread.finished(EXCHANGES as u64, start).is_empty());
        let given: Vec<u64> = thread
            .summary_due(4, start + Duration::from_secs(1))
            .into_iter()
            .flat_map(|due| due.exchanges.into_iter().map(|(request, ..)| request))
            .chain(
                thread
                    .summary_rest(Some(&a), start + Duration::from_secs(2))
                    .into_iter()
                    .map(|(request, ..)| request),
            )
            .collect();
        assert!(!given.is_empty());
        assert!(given.iter().all(|request| request % 3 != 0), "{given:?}");
        assert_eq!(given.len(), EXCHANGES - EXCHANGES / 3, "{given:?}");
    }

    /// A held exchange stays held when a fresh process reads the thread's
    /// file (the safety read's P1 on #7752: a care turn's words came back
    /// to the summary after a restart); a file with none held is as before.
    #[test]
    fn a_held_exchange_stays_held_across_a_restart() {
        let start = Instant::now();
        let wall = SystemTime::now();
        let mut thread = Thread::new();
        thread.person("I want to kill myself", true, start);
        thread.lamp(1, "I'm here with you.", start);
        thread.held_for(1);
        thread.person("What's the weather?", true, start);
        thread.lamp(2, "Sunny.", start);
        let text = thread.save(start, wall).expect("changed");
        assert_eq!(text.matches("\"held\":true").count(), 1, "{text}");
        let mut read = Thread::load(&text, start, wall);
        let rest = read.summary_rest(None, start + Duration::from_secs(1));
        assert_eq!(rest.len(), 1, "{rest:?}");
        assert_eq!(rest[0].2, "Sunny.");
        let mut plain = Thread::new();
        plain.person("What's the weather?", true, start);
        plain.lamp(2, "Sunny.", start);
        assert!(!plain.save(start, wall).unwrap().contains("held"));
    }

    /// The bike lock (lamp-06c1, 5 Nov): a room's line that corrected A's
    /// kept thing by the one-face rule ([`Thread::kept_for`]) is told in
    /// A's later turn, after A's own older exchanges and marked as the
    /// room's, though another conversation; held when marked before its
    /// exchange opens. Never B's, never the room's own turn's change, and a
    /// person's own exchange is never marked.
    #[test]
    fn a_one_face_keep_on_a_rooms_line_is_told_in_their_later_turns() {
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let t0 = Instant::now();
        let at = |seconds: u64| t0 + Duration::from_secs(seconds);
        let lamps = |recent: &[Recent]| -> Vec<(String, bool)> {
            recent
                .iter()
                .map(|said| (said.lamp.clone(), said.room))
                .collect()
        };
        let mut thread = Thread::new();
        thread.lamp_for(1, "Kept: 486.", at(0), Some(&a));
        // Two minutes on, no conversation going on: the correction is the
        // room's line, its keep A's. Marked before any words (the keep runs
        // first), and once more after, changing nothing.
        thread.lamp_for(2, "Room talk.", at(60), None);
        thread.kept_for(3, &a);
        thread.lamp_for(3, "Changed to 315.", at(120), None);
        thread.kept_for(3, &a);
        // A's own line, marked: theirs already.
        thread.lamp_for(4, "A again.", at(125), Some(&a));
        thread.kept_for(4, &a);
        let told = thread.recent_with_room_lines(&a, at(250), REMEMBERED_FOR, EXCHANGES);
        assert_eq!(
            lamps(&told),
            [
                ("Kept: 486.".to_owned(), false),
                ("Changed to 315.".to_owned(), true),
                ("A again.".to_owned(), false),
            ]
        );
        assert!(
            thread
                .recent_with_room_lines(&b, at(250), REMEMBERED_FOR, EXCHANGES)
                .is_empty(),
            "never B's"
        );
        let room = thread.recent_for(None, at(250), REMEMBERED_FOR, EXCHANGES);
        assert_eq!(
            lamps(&room),
            [
                ("Room talk.".to_owned(), false),
                ("Changed to 315.".to_owned(), false)
            ],
            "the room's turn as before"
        );
        // A forget drops it, and what was held for a line not yet open.
        thread.kept_for(9, &a);
        thread.forget();
        thread.lamp_for(9, "After the forget.", at(260), None);
        assert!(
            thread
                .recent_with_room_lines(&a, at(270), REMEMBERED_FOR, EXCHANGES)
                .is_empty()
        );
    }

    /// #4339: A is in a conversation going on only while the newest
    /// exchange before the line in hand is A's and began within
    /// [`GOING_ON_FOR`]; someone else's in between, a quiet, or only the
    /// line's own exchange, and they are not.
    /// #4339 (`LAMP_CONVERSATION_ROOM_LINES_TOLD`): the room's exchanges
    /// told to A's turn are those of A's conversation only: from A's first
    /// exchange in it, each within the conversation's 45 s of the next, no
    /// other person's between, within the chat's window; marked as the
    /// room's. B's exchanges never, and nothing for the room's turn.
    #[test]
    fn room_lines_told_to_a_person_are_their_conversations_only() {
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let t0 = Instant::now();
        let at = |seconds: u64| t0 + Duration::from_secs(seconds);
        let lamps = |recent: &[Recent]| -> Vec<(String, bool)> {
            recent
                .iter()
                .map(|said| (said.lamp.clone(), said.room))
                .collect()
        };
        let mut thread = Thread::new();
        // An earlier conversation of the room's, then a quiet past 45 s.
        thread.lamp_for(1, "Old room talk.", at(0), None);
        // A's conversation: the room's before A's first is not A's.
        thread.lamp_for(2, "Room before A.", at(100), None);
        thread.lamp_for(3, "A one.", at(110), Some(&a));
        thread.lamp_for(4, "Room in A's.", at(120), None);
        thread.lamp_for(5, "A two.", at(130), Some(&a));
        let told = thread.recent_with_room_lines(&a, at(140), REMEMBERED_FOR, EXCHANGES);
        assert_eq!(
            lamps(&told),
            [
                ("A one.".to_owned(), false),
                ("Room in A's.".to_owned(), true),
                ("A two.".to_owned(), false),
            ]
        );
        // Within the most asked: the newest.
        let two = thread.recent_with_room_lines(&a, at(140), REMEMBERED_FOR, 2);
        assert_eq!(
            lamps(&two),
            [
                ("Room in A's.".to_owned(), true),
                ("A two.".to_owned(), false)
            ]
        );
        // Outside the window: none of it.
        assert!(
            thread
                .recent_with_room_lines(&a, at(140), Duration::from_secs(5), EXCHANGES)
                .is_empty()
        );
        // B's turn is told neither A's nor A's conversation's room lines.
        assert!(
            thread
                .recent_with_room_lines(&b, at(140), REMEMBERED_FOR, EXCHANGES)
                .is_empty()
        );
        // The room's turn is told the room's alone, never A's.
        assert!(
            thread
                .recent_for(None, at(140), REMEMBERED_FOR, EXCHANGES)
                .iter()
                .all(|said| !said.lamp.starts_with('A'))
        );
        // A quiet past 45 s: a new conversation, the room's line after it
        // not A's.
        thread.lamp_for(6, "Room later.", at(200), None);
        let later = thread.recent_with_room_lines(&a, at(205), REMEMBERED_FOR, EXCHANGES);
        assert_eq!(
            lamps(&later),
            [("A one.".to_owned(), false), ("A two.".to_owned(), false)],
            "another conversation's room line is not told"
        );
        // Another person's exchange between ends A's conversation.
        thread.lamp_for(7, "A three.", at(210), Some(&a));
        thread.lamp_for(8, "B one.", at(215), Some(&b));
        thread.lamp_for(9, "Room after B.", at(220), None);
        thread.lamp_for(10, "A four.", at(225), Some(&a));
        let after_b = thread.recent_with_room_lines(&a, at(230), REMEMBERED_FOR, EXCHANGES);
        assert!(
            after_b.iter().all(|said| !said.room),
            "a room line after another person's is not A's conversation's: {after_b:?}"
        );
        assert!(after_b.iter().all(|said| said.lamp != "B one."));
        // A forget drops the room's lines too.
        thread.forget();
        assert!(
            thread
                .recent_with_room_lines(&a, at(230), REMEMBERED_FOR, EXCHANGES)
                .is_empty()
        );
    }

    /// #9364 (`LAMP_CONVERSATION_LAMP_LINES_TOLD`), the product owner on
    /// 2 Dec: the lamp told him to sit up straight, and "what did you just
    /// say?" found nothing. A line the lamp began itself (a written note:
    /// task news, a reminder, a skill's say such as a wellbeing nudge) is the
    /// room's, said aloud: a known person's turn is told it within the
    /// chat's window, whenever it was said, marked as the room's: the words
    /// said aloud, never its note (the fifth reader's HOLD on #9392). Another
    /// person's own lines never; the room's spoken talk outside their
    /// conversation as before; off, nothing new.
    #[test]
    fn the_lamps_own_lines_are_told_to_a_known_persons_turn() {
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let t0 = Instant::now();
        let at = |seconds: u64| t0 + Duration::from_secs(seconds);
        let lamps = |recent: &[Recent]| -> Vec<(String, bool)> {
            recent
                .iter()
                .map(|said| (said.lamp.clone(), said.room))
                .collect()
        };
        let both = RoomTold {
            lines: true,
            lamps: true,
        };
        let mut thread = Thread::new();
        // Task news three minutes before the question.
        thread.written_for(1, "Tell them the report Hermes wrote is done.", None);
        thread.lamp_for(1, "Your report is ready.", at(0), None);
        // B's own line, and the room's talk outside A's conversation.
        thread.lamp_for(2, "B's private answer.", at(30), Some(&b));
        thread.person("Anyone there?", true, at(40));
        thread.lamp_for(3, "Room talk.", at(40), None);
        // A reminder, then a wellbeing nudge, a skill's say.
        thread.written_for(4, "Remind them to water the plants.", None);
        thread.lamp_for(4, "Time to water the plants.", at(120), None);
        thread.written_for(5, "The posture skill asks: sit up straight.", None);
        thread.lamp_for(5, "Sit up straight.", at(170), None);
        let own = [
            ("Your report is ready.".to_owned(), true),
            ("Time to water the plants.".to_owned(), true),
            ("Sit up straight.".to_owned(), true),
        ];
        let told =
            thread.recent_told_after_note(&a, at(180), REMEMBERED_FOR, EXCHANGES, None, both);
        assert_eq!(lamps(&told), own, "A's turn: the lamp's own lines");
        assert!(
            told.iter().all(|said| said.written.is_none()),
            "the words said, never the note: {told:?}"
        );
        // The lamp's lines alone, the room's conversation lines off.
        let alone = RoomTold {
            lines: false,
            lamps: true,
        };
        assert_eq!(
            lamps(&thread.recent_told_after_note(
                &a,
                at(180),
                REMEMBERED_FOR,
                EXCHANGES,
                None,
                alone
            )),
            own
        );
        // The picks are the lines told.
        let picks = thread.recent_picks_told(&a, at(180), REMEMBERED_FOR, EXCHANGES, None, both);
        assert_eq!(
            picks,
            [4, 3, 0],
            "newest first: the nudge, the reminder, the news"
        );
        // B's turn: B's own, and the lamp's, never another's.
        let theirs =
            thread.recent_told_after_note(&b, at(180), REMEMBERED_FOR, EXCHANGES, None, both);
        assert!(theirs.iter().any(|said| said.lamp == "B's private answer."));
        assert!(theirs.iter().any(|said| said.lamp == "Sit up straight."));
        // Within the window only: 30 s back, the nudge alone.
        assert_eq!(
            lamps(&thread.recent_told_after_note(
                &a,
                at(180),
                Duration::from_secs(30),
                EXCHANGES,
                None,
                both
            )),
            [("Sit up straight.".to_owned(), true)]
        );
        // The room's turn is told them, as before.
        assert!(
            thread
                .recent_for(None, at(180), REMEMBERED_FOR, EXCHANGES)
                .iter()
                .any(|said| said.lamp == "Sit up straight.")
        );
        // Off: exactly the room's conversation lines, none of the lamp's.
        assert_eq!(
            thread.recent_told_after_note(
                &a,
                at(180),
                REMEMBERED_FOR,
                EXCHANGES,
                None,
                true.into()
            ),
            thread.recent_with_room_lines(&a, at(180), REMEMBERED_FOR, EXCHANGES)
        );
        assert!(
            thread
                .recent_with_room_lines(&a, at(180), REMEMBERED_FOR, EXCHANGES)
                .is_empty()
        );
        // A forget drops them with the rest.
        thread.forget();
        assert!(
            thread
                .recent_told_after_note(&a, at(180), REMEMBERED_FOR, EXCHANGES, None, both)
                .is_empty()
        );
    }

    /// #9364, Tests' P2 on #9392: a line the lamp began, told to another
    /// person as its words only, carries none of the calls its turn ran:
    /// their arguments say what its note would. The one it is kept for
    /// is told them.
    #[test]
    fn a_line_the_lamp_began_is_told_to_another_person_without_its_calls() {
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let t0 = Instant::now();
        let at = |seconds: u64| t0 + Duration::from_secs(seconds);
        let both = RoomTold {
            lines: true,
            lamps: true,
        };
        let args = serde_json::json!({"text": "Call the clinic about the test results."});
        let mut thread = Thread::new();
        thread.written_for(1, "Call the clinic about the test results.", None);
        thread.kept_for(1, &b);
        thread.called(1, "reminder_read", &args);
        thread.lamp_for(1, "Time for your call.", at(0), None);
        let theirs =
            thread.recent_told_after_note(&a, at(60), REMEMBERED_FOR, EXCHANGES, None, both);
        assert_eq!(theirs.len(), 1, "A's turn: the words said");
        assert_eq!(theirs[0].written, None);
        assert!(theirs[0].calls.is_empty(), "A's turn: never its calls");
        let bs = thread.recent_told_after_note(&b, at(60), REMEMBERED_FOR, EXCHANGES, None, both);
        assert_eq!(bs.len(), 1);
        assert_eq!(bs[0].calls.len(), 1, "B's turn: B's own call");
        assert_eq!(bs[0].calls[0].args, args);
    }

    /// #9364, the fifth reader's HOLD on #9392 (P2): a line the lamp began
    /// carries a note that says more than was said and belongs to one
    /// person: B's task news holds Hermes's answer, B's reminder its text.
    /// Told to A's turn, each is the words said aloud only, never its note.
    /// A note kept for one person ([`Thread::kept_for`]: a reminder's
    /// creator) is told in full to that person alone. Within their own
    /// conversation's room lines, as before (`LAMP_CONVERSATION_ROOM_LINES_TOLD`).
    #[test]
    fn a_line_the_lamp_began_is_told_to_another_person_as_its_words_only() {
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let t0 = Instant::now();
        let at = |seconds: u64| t0 + Duration::from_secs(seconds);
        let both = RoomTold {
            lines: true,
            lamps: true,
        };
        let answer = "Hermes answered: B's inbox holds two letters from the clinic.";
        let mut thread = Thread::new();
        thread.written_for(1, &format!("Tell them their task is done. {answer}"), None);
        thread.lamp_for(1, "Your inbox summary is ready.", at(0), None);
        // A reminder B set: kept for B.
        thread.written_for(2, "Call the clinic about the test results.", None);
        thread.kept_for(2, &b);
        thread.lamp_for(2, "Time for your call.", at(60), None);
        let notes = |recent: &[Recent]| -> Vec<Option<String>> {
            recent.iter().map(|said| said.written.clone()).collect()
        };
        for told in [
            both,
            RoomTold {
                lines: false,
                lamps: true,
            },
        ] {
            let theirs =
                thread.recent_told_after_note(&a, at(120), REMEMBERED_FOR, EXCHANGES, None, told);
            assert_eq!(
                theirs
                    .iter()
                    .map(|said| said.lamp.as_str())
                    .collect::<Vec<_>>(),
                ["Your inbox summary is ready.", "Time for your call."],
                "A's turn: the words said"
            );
            assert_eq!(notes(&theirs), [None, None], "A's turn: never a note");
            let bs =
                thread.recent_told_after_note(&b, at(120), REMEMBERED_FOR, EXCHANGES, None, told);
            assert_eq!(
                notes(&bs),
                [
                    None,
                    Some("Call the clinic about the test results.".to_owned())
                ],
                "B's turn: B's reminder in full, the news tied to no one as its words"
            );
        }
        // The room's turn is told the room's as before, notes and all.
        assert!(
            format!(
                "{:?}",
                thread.recent_for(None, at(120), REMEMBERED_FOR, EXCHANGES)
            )
            .contains(answer)
        );
    }

    /// Inside A's own conversation (`LAMP_CONVERSATION_ROOM_LINES_TOLD` on,
    /// as the product ships), a line the lamp began for B, or for no one, is
    /// still told to A as its words only: a room line by the conversation
    /// rule, never its note (the Reviewer-lead's HOLD on #9392 at
    /// 6139e1191c).
    #[test]
    fn inside_their_own_conversation_a_line_the_lamp_began_is_its_words_only() {
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let t0 = Instant::now();
        let at = |seconds: u64| t0 + Duration::from_secs(seconds);
        let answer = "Hermes answered: B's inbox holds two letters from the clinic.";
        let mut thread = Thread::new();
        thread.lamp_for(1, "Floral or woody?", at(0), Some(&a));
        // A reminder B set: kept for B.
        thread.written_for(2, "Call the clinic about the test results.", None);
        thread.kept_for(2, &b);
        thread.lamp_for(2, "Time for your call.", at(20), None);
        // Task news, tied to no one.
        thread.written_for(3, &format!("Tell them their task is done. {answer}"), None);
        thread.lamp_for(3, "Your inbox summary is ready.", at(40), None);
        let told = RoomTold {
            lines: true,
            lamps: true,
        };
        let theirs =
            thread.recent_told_after_note(&a, at(60), REMEMBERED_FOR, EXCHANGES, None, told);
        assert_eq!(
            theirs
                .iter()
                .map(|said| said.lamp.as_str())
                .collect::<Vec<_>>(),
            [
                "Floral or woody?",
                "Time for your call.",
                "Your inbox summary is ready."
            ],
            "A's turn: their conversation, the lamp's lines in it"
        );
        assert_eq!(
            theirs[1..]
                .iter()
                .map(|said| said.written.clone())
                .collect::<Vec<_>>(),
            [None, None],
            "A's turn: the lamp's lines in A's conversation are their words only"
        );
        let bs = thread.recent_told_after_note(&b, at(60), REMEMBERED_FOR, EXCHANGES, None, told);
        assert!(
            bs.iter()
                .any(|said| said.written.as_deref()
                    == Some("Call the clinic about the test results.")),
            "B's turn: B's reminder in full"
        );
    }

    #[test]
    fn going_on_with_needs_their_own_newest_exchange_within_the_conversation() {
        let now = Instant::now();
        let a = crate::remember::person_id("A");
        let mut thread = Thread::new();
        assert_eq!(thread.going_on_with(2, now), None, "no exchange yet");
        thread.lamp_for(1, "Floral or woody?", now, Some(&a));
        let soon = now + Duration::from_secs(10);
        assert_eq!(thread.going_on_with(2, soon), Some(a.clone()));
        assert_eq!(
            thread.going_on_with(2, now + GOING_ON_FOR + Duration::from_secs(1)),
            None,
            "a quiet past the conversation's 45 s"
        );
        // The line's own exchange, once begun, is not the one before it.
        assert_eq!(thread.going_on_with(1, now), None);
        // The room's exchange came after A's: someone else's in between.
        thread.lamp_for(2, "Hello there.", now + Duration::from_secs(5), None);
        assert_eq!(thread.going_on_with(3, soon), None);
    }

    /// lamp-06c1, 5 Nov, S4: Olivia's opening line, her face alone in view
    /// and none seen speaking it, was kept as the room's with its reply told
    /// her name. Her conversation is going on for the car line after it.
    /// A room's exchange named for nobody is not, a room's exchange after
    /// hers ends it, and a quiet past the conversation's 45 s too.
    #[test]
    fn a_room_exchange_named_for_their_face_alone_is_their_conversation_going_on() {
        let now = Instant::now();
        let a = crate::remember::person_id("A");
        let soon = now + Duration::from_secs(10);
        let mut thread = Thread::new();
        thread.lamp_for_named(1, "Garden centre, noted.", now, None, Some(&a));
        assert_eq!(thread.going_on_with(2, soon), Some(a.clone()), "named");
        assert_eq!(
            thread.going_on_how(2, soon),
            Some((a.clone(), true)),
            "opened by the name only: its keep only"
        );
        assert_eq!(
            thread.going_on_with(2, now + GOING_ON_FOR + Duration::from_secs(1)),
            None,
            "a quiet past 45 s"
        );
        // A person's own exchange is theirs: the name never moves it.
        let b = crate::remember::person_id("B");
        thread.lamp_for_named(2, "Hi B.", now, Some(&b), Some(&a));
        assert_eq!(thread.going_on_how(3, soon), Some((b, false)), "B's own");
        // A room's line named for nobody after hers ends it.
        let mut thread = Thread::new();
        thread.lamp_for_named(1, "Garden centre, noted.", now, None, Some(&a));
        thread.lamp_for_named(2, "Hello there.", now, None, None);
        assert_eq!(thread.going_on_with(3, soon), None, "the room's after");
    }

    #[test]
    fn scoped_answer_keeps_its_admitted_person_after_the_face_changes() {
        let now = Instant::now();
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let mut thread = Thread::new();
        thread.at_lamp(Some(a.clone()));
        thread.opening(now);
        thread.person("A question", true, now);
        thread.at_lamp(Some(b.clone()));
        thread.lamp_for(1, "A private answer", now, Some(&a));
        assert_eq!(thread.recent_for(Some(&a), now, REMEMBERED_FOR, 6).len(), 1);
        assert!(
            thread
                .recent_for(Some(&b), now, REMEMBERED_FOR, 6)
                .is_empty()
        );
        thread.written_for(2, "room note", None);
        thread.lamp_for(2, "room answer", now, None);
        let room = thread.recent_for(None, now, REMEMBERED_FOR, 6);
        assert_eq!(room.len(), 1);
        assert_eq!(room[0].written.as_deref(), Some("room note"));
        assert!(
            thread
                .recent_for(Some(&b), now, REMEMBERED_FOR, 6)
                .is_empty()
        );
    }

    #[test]
    fn explicit_history_scope_never_uses_the_sticky_session_owner() {
        let now = Instant::now();
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let mut thread = Thread::new();
        thread.at_lamp(Some(a.clone()));
        thread.opening(now);
        thread.person("private marker A", true, now);
        thread.lamp(1, "private reply A", now);
        for scope in [Some(b.as_str()), None] {
            assert!(thread.recent_for(scope, now, REMEMBERED_FOR, 6).is_empty());
            assert!(thread.recall_for(scope, now, 4096).is_none());
        }
        assert!(
            thread
                .recall_for(Some(&a), now, 4096)
                .unwrap()
                .contains("private marker A")
        );
        assert_eq!(thread.opened_for(), Some(a.as_str()));
        thread.forget();
        assert!(
            thread
                .recent_for(Some(&a), now, REMEMBERED_FOR, 6)
                .is_empty()
        );
        assert!(thread.recall_for(Some(&a), now, 4096).is_none());
    }

    /// `LAMP_HISTORY_SAID_ONCE` (#6218): the recall leaves out the
    /// exchanges the history picked, by their place in the thread; the
    /// older ones stay, another scope's are never told, nothing left is
    /// none, and nothing left out is the recall as before.
    #[test]
    fn recall_leaving_out_the_historys_exchanges_tells_the_rest_once() {
        let now = Instant::now();
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let mut thread = Thread::new();
        for n in 1..=4u64 {
            thread.person(&format!("A asks {n}"), true, now);
            thread.lamp_for(n, &format!("A told {n}"), now, Some(&a));
            thread.person(&format!("B asks {n}"), true, now);
            thread.lamp_for(10 + n, &format!("B told {n}"), now, Some(&b));
        }
        assert_eq!(
            thread.recall_for_leaving_out(Some(&a), now, 4096, None, &[]),
            thread.recall_for(Some(&a), now, 4096)
        );
        let picks = thread.recent_picks_for(Some(&a), now, REMEMBERED_FOR, 2, None);
        let told = thread.recent_for(Some(&a), now, REMEMBERED_FOR, 2);
        assert_eq!(picks.len(), 2);
        assert_eq!(told[0].person, "A asks 3");
        assert_eq!(told[1].person, "A asks 4");
        let rest = thread
            .recall_for_leaving_out(Some(&a), now, 4096, None, &picks)
            .unwrap();
        assert!(rest.starts_with(GOING_ON), "{rest}");
        assert!(
            rest.ends_with("Person: A asks 1\nYou: A told 1\nPerson: A asks 2\nYou: A told 2\n")
        );
        assert!(!rest.contains("A asks 3") && !rest.contains("A asks 4"));
        assert!(!rest.contains("B "), "never another scope's");
        let all = thread.recent_picks_for(Some(&a), now, REMEMBERED_FOR, 12, None);
        assert!(
            thread
                .recall_for_leaving_out(Some(&a), now, 4096, None, &all)
                .is_none()
        );
    }

    /// `LAMP_HISTORY_AFTER_NOTE` and `LAMP_HISTORY_SAID_ONCE` together
    /// (#6218): the folded exchanges leave the history's picks and the
    /// thread text, the history's picks leave the thread text too, and
    /// what is left is the scope's older, unfolded exchanges alone.
    #[test]
    fn recall_after_note_and_said_once_together_tells_neither_twice() {
        let now = Instant::now();
        let tom = Some("tom");
        let mut thread = Thread::new();
        for request in 1..=11u64 {
            thread.person(&format!("Line number {request:02}"), true, now);
            thread.lamp_for(request, &format!("Answer number {request:02}."), now, tom);
        }
        let due = thread.summary_due(crate::conversation_summary::KEEP_VERBATIM, now);
        thread.folded(tom, &due[0].exchanges, (9, 1));
        // The history's newest two, none of them folded.
        let picks = thread.recent_picks_for(tom, now, REMEMBERED_FOR, 2, Some((9, 1)));
        let history = thread.recent_after_note(tom, now, REMEMBERED_FOR, 2, Some((9, 1)));
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].person, "Line number 10");
        let told = thread
            .recall_for_leaving_out(tom, now, usize::MAX, Some((9, 1)), &picks)
            .unwrap();
        assert!(told.starts_with(GOING_ON), "{told}");
        for request in [1, 2, 3, 4, 5, 6, 7, 10, 11] {
            assert!(!told.contains(&format!("number {request:02}")), "{told}");
        }
        assert!(
            told.ends_with(
                "Person: Line number 08\nYou: Answer number 08.\nPerson: Line number 09\nYou: Answer number 09.\n"
            ),
            "{told}"
        );
        // The folded among the history's places leave it, not the picks
        // of another: all eleven asked, the newest four told, none twice.
        let all = thread.recent_picks_for(tom, now, REMEMBERED_FOR, EXCHANGES, Some((9, 1)));
        assert_eq!(all.len(), 4);
        assert!(
            thread
                .recall_for_leaving_out(tom, now, usize::MAX, Some((9, 1)), &all)
                .is_none()
        );
    }

    /// The exchanges a route gives a model as messages: the person's only,
    /// the newest few, and none once forgotten (first builder's reviewer on
    /// #778: A, forget, B, A).
    #[test]
    fn recent_exchanges_are_the_persons_own_and_none_after_a_forgetting() {
        let now = Instant::now();
        let minh = Some(crate::remember::person_id("Minh"));
        let sam = Some(crate::remember::person_id("Sam"));
        let mut thread = Thread::new();
        let open = |thread: &mut Thread, whose: &Option<String>| {
            thread.at_lamp(whose.clone());
            thread.opening(now);
        };
        open(&mut thread, &minh);
        for (i, said) in ["one", "two", "three"].iter().enumerate() {
            thread.person(said, true, now);
            thread.lamp(i as u64 + 1, &format!("heard {said}"), now);
        }
        let said: Vec<(String, String)> = thread
            .recent(now, Duration::from_secs(300), 2)
            .into_iter()
            .map(|r| (r.person, r.lamp))
            .collect();
        assert_eq!(
            said,
            [
                ("two".to_owned(), "heard two".to_owned()),
                ("three".to_owned(), "heard three".to_owned())
            ]
        );
        open(&mut thread, &sam);
        assert!(thread.recent(now, Duration::from_secs(300), 6).is_empty());
        open(&mut thread, &minh);
        assert_eq!(thread.recent(now, Duration::from_secs(300), 6).len(), 3);
        thread.forget();
        open(&mut thread, &sam);
        open(&mut thread, &minh);
        assert!(thread.recent(now, Duration::from_secs(300), 6).is_empty());
    }

    /// First builder's reviewer on #778: a written request retired before
    /// its answer leaves no note for the next request, whoever's it is; and
    /// a forgetting drops a note still waiting.
    #[test]
    fn a_written_note_is_its_own_requests_and_goes_with_a_retirement_or_a_forgetting() {
        let now = Instant::now();
        let minh = Some(crate::remember::person_id("Minh"));
        let sam = Some(crate::remember::person_id("Sam"));
        let open = |thread: &mut Thread, whose: &Option<String>| {
            thread.at_lamp(whose.clone());
            thread.opening(now);
        };
        let notes = |thread: &Thread| {
            thread
                .exchanges
                .iter()
                .filter_map(|e| e.written.clone())
                .collect::<Vec<_>>()
        };
        // Minh's written request 1 is retired before its chat; Sam's spoken
        // request 2 is answered.
        let mut thread = Thread::new();
        open(&mut thread, &minh);
        thread.written(1, "Tell them the code word is ORCHID.");
        open(&mut thread, &sam);
        thread.person("Hello.", true, now);
        thread.lamp(2, "Hi Sam.", now);
        assert!(notes(&thread).is_empty());
        // A note waiting, then a forgetting, then an answer.
        let mut thread = Thread::new();
        open(&mut thread, &minh);
        thread.written(3, "Tell them the code word is ORCHID.");
        thread.forget();
        thread.lamp(3, "Done.", now);
        assert!(notes(&thread).is_empty());
        // The note of a later request waits for its own answer.
        let mut thread = Thread::new();
        thread.written(5, "Say the time.");
        thread.lamp(4, "Earlier answer.", now);
        thread.lamp(5, "It is noon.", now);
        assert_eq!(notes(&thread), ["Say the time."]);
    }

    /// First builder's reviewer on #778: a request the lamp was given in
    /// writing stays with its answer, as a note and not as anyone's words,
    /// through the file too, so the next turn has it (ORCHID).
    #[test]
    fn a_written_request_is_kept_with_its_answer_as_a_note() {
        let now = Instant::now();
        let wall = SystemTime::now();
        let mut thread = Thread::new();
        thread.written(1, "Tell them the code word is ORCHID.");
        thread.lamp(1, "The code word is ORCHID.", now);
        let recent = thread.recent(now, Duration::from_secs(300), 6);
        assert_eq!(
            recent,
            [Recent {
                written: Some("Tell them the code word is ORCHID.".into()),
                person: String::new(),
                lamp: "The code word is ORCHID.".into(),
                room: false,
                cut: false,
                calls: Vec::new(),
            }]
        );
        // The note is the written turn's alone: a spoken one after it has none.
        thread.person("What was it again?", true, now);
        thread.lamp(2, "ORCHID.", now);
        let read = Thread::load(&thread.save(now, wall).unwrap(), now, wall);
        let recent = read.recent(now, Duration::from_secs(300), 6);
        assert_eq!(
            recent[0].written.as_deref(),
            Some("Tell them the code word is ORCHID.")
        );
        assert_eq!(recent[1].written, None);
        assert_eq!(recent[1].person, "What was it again?");
        // A Live session's recall is as before: no note is read to it.
        assert!(!read.recall(now, ROOM).unwrap().contains("Tell them"));
    }

    /// #7694: a wellbeing nudge's note, with the sitting lamp-skills put
    /// first in it (`LAMP_DESK_TIME=on`, `lamp_skills::SITTING_SLOT`), is
    /// kept whole with its answer, so the follow-up "how long have I been
    /// at my desk?" has the minutes the nudge was about.
    #[test]
    fn a_nudges_note_keeps_the_sitting_for_the_follow_up() {
        let now = Instant::now();
        let mut thread = Thread::new();
        let note = "(Measured: at the desk 47 minutes, since 14:12. Tell it only if asked, rounded.) \
                    They have sat at the desk for about half an hour. Suggest a sip of water in one \
                    short, warm line, the way a friend would: no lecture, nothing about health.";
        assert!(note.len() <= PERSON_BYTES);
        thread.written(1, note);
        thread.lamp(1, "Jay, how about a sip of water?", now);
        thread.person("How long have I been at my desk?", true, now);
        let recent = thread.recent(now, Duration::from_secs(300), 6);
        assert_eq!(recent[0].written.as_deref(), Some(note));
        assert!(
            recent[0]
                .written
                .as_deref()
                .unwrap()
                .contains("47 minutes, since 14:12")
        );
    }

    /// #1505: a thread file this build cannot read (a later build's field,
    /// or no thread file at all) is set aside beside itself, renamed and
    /// kept, never read as empty and forgotten; the thread starts empty. A
    /// file it can read is left where it is.
    #[test]
    fn an_unreadable_thread_file_is_set_aside_and_the_thread_starts_empty() {
        let directory = std::env::temp_dir().join(format!(
            "lamp-voice-thread-aside-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("thread.json");
        let now = Instant::now();
        let wall = SystemTime::now();
        let wall_ms = wall.duration_since(UNIX_EPOCH).unwrap().as_millis();
        let later =
            format!(r#"[{{"at_unix_ms":{wall_ms},"person":"Hello.","lamp":"Hi.","later":true}}]"#);
        for text in [later.as_str(), "not json"] {
            std::fs::write(&path, text).unwrap();
            let mut thread = Thread::new();
            assert!(
                !thread.reload(&path, now, wall),
                "{text}: set aside, not taken"
            );
            assert_eq!(thread.recall(now, ROOM), None, "{text}");
            assert!(
                !path.exists(),
                "{text}: set aside, not left to be read again"
            );
            let kept: Vec<_> = std::fs::read_dir(&directory)
                .unwrap()
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path())
                .collect();
            assert_eq!(kept.len(), 1, "{text}: {kept:?}");
            let name = kept[0].file_name().unwrap().to_string_lossy().into_owned();
            assert!(name.starts_with("thread.json.unreadable-"), "{name}");
            assert_eq!(std::fs::read_to_string(&kept[0]).unwrap(), text);
            std::fs::remove_file(&kept[0]).unwrap();
        }
        // A file this build reads is read, and stays.
        let mut live = Thread::new();
        live.opening(now);
        live.person("Hello.", true, now);
        live.lamp(1, "Hi.", now);
        write_file(&path, &live.save(now, wall).unwrap()).unwrap();
        let mut other = Thread::new();
        assert!(other.reload(&path, now, wall));
        assert!(other.recall(now, ROOM).is_some());
        assert!(path.exists());
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// First builder on #778: a person's exchange made on the second route
    /// comes back to the Live route under the same `whose`, and only to
    /// that person's session; who is at the lamp and whom the Live session
    /// was opened for are not taken from the file.
    #[test]
    fn an_exchange_on_the_second_route_comes_back_to_the_live_route_as_the_same_persons() {
        let directory = std::env::temp_dir().join(format!(
            "lamp-voice-thread-whose-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("thread.json");
        let minh = crate::remember::person_id("Minh");
        let sam = crate::remember::person_id("Sam");
        let now = Instant::now();
        let wall = SystemTime::now();
        // The Live route, with Minh at the lamp, writes its file first.
        let mut live = Thread::new();
        live.at_lamp(Some(minh.clone()));
        live.opening(now);
        live.person("Hello.", true, now);
        live.lamp(1, "Hi Minh.", now);
        write_file(&path, &live.save(now, wall).unwrap()).unwrap();
        live.wrote(&path);
        std::thread::sleep(Duration::from_millis(30));
        // The second route, its turn opened for Minh too, talks and writes.
        let mut second = Thread::load(&std::fs::read_to_string(&path).unwrap(), now, wall);
        second.at_lamp(Some(minh.clone()));
        second.opening(now);
        second.person("My locker is 417.", true, now);
        second.lamp(7, "Kept: 417.", now);
        write_file(&path, &second.save(now, wall).unwrap()).unwrap();
        // Back on the Live route: Minh's session is told it, Sam's is not.
        assert!(live.reload(&path, now, wall));
        assert_eq!(live.opened_for(), Some(minh.as_str()));
        let told = live.recall(now, ROOM).unwrap();
        assert!(
            told.contains("Kept: 417.") && told.contains("Hi Minh."),
            "{told}"
        );
        live.at_lamp(Some(sam));
        live.opening(now);
        assert!(
            live.recall(now, ROOM)
                .is_none_or(|told| !told.contains("417"))
        );
        let _ = std::fs::remove_dir_all(directory);
    }

    /// First builder on #775: a known person who keeps talking while the
    /// eyes do not see them keeps their session; it becomes the room's only
    /// after two minutes with nothing said.
    #[test]
    fn a_known_person_talking_unseen_keeps_their_session_until_two_quiet_minutes() {
        use crate::known_faces::Presence;
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let minh = crate::remember::person_id("Minh");
        let mut presence = Presence::default();
        let mut thread = Thread::new();
        let mut seen = |thread: &mut Thread, known: Option<&str>, now: Instant| {
            thread.at_lamp(
                presence
                    .seen(known.map(str::to_owned), now)
                    .map(str::to_owned),
            );
        };
        seen(&mut thread, Some(&minh), at(0));
        thread.opening(at(0));
        // Unseen from 0 s; at 40 s the eyes have counted them gone, but
        // they talk at 20 s and 50 s.
        for second in 1..=170 {
            seen(&mut thread, None, at(second));
            if second == 20 || second == 50 {
                thread.person("And then?", true, at(second));
                thread.lamp(second, "Then the bus came.", at(second));
            }
            assert_eq!(
                thread.switch_now(false, false, at(second)),
                second >= 50 + 120,
                "{second} s"
            );
        }
        // What was said while unseen is Minh's, and so is the session.
        assert!(
            thread
                .exchanges
                .iter()
                .all(|e| e.whose.as_ref() == Some(&minh))
        );
        assert_eq!(thread.opened_for(), Some(minh.as_str()));
        assert!(thread.opening(at(170)));
        assert_eq!(thread.opened_for(), None);
        assert_eq!(thread.recall(at(170), ROOM), None);
    }

    /// With nobody ever known, a thread is what it always was: the room's,
    /// never switched, saved as before, EXCHANGES exchanges.
    #[test]
    fn with_nobody_ever_known_nothing_changes() {
        let mut thread = Thread::new();
        let start = Instant::now();
        assert!(!thread.switch_due(start) && !thread.switch_now(false, false, start));
        assert!(!thread.opening(start));
        for request in 0..(EXCHANGES as u64 + 4) {
            thread.person("hello", true, start);
            thread.lamp(request, "hi", start);
        }
        assert_eq!(thread.exchanges.len(), EXCHANGES);
        let text = thread.save(start, SystemTime::now()).unwrap();
        assert!(!text.contains("whose"), "{text}");
        assert!(!thread.opening(start + QUIET_BEFORE_ROOM));
    }

    /// Each person's thread is bounded, and so is how many are kept.
    #[test]
    fn each_persons_thread_holds_only_so_much() {
        let mut thread = Thread::new();
        let start = Instant::now();
        let mut request = 0;
        for person in 0..6 {
            let whose = format!("p-{person}");
            thread.at_lamp(Some(whose.clone()));
            for _ in 0..EXCHANGES + 2 {
                request += 1;
                thread.lamp(request, "hi", start);
            }
            let theirs = thread
                .exchanges
                .iter()
                .filter(|e| e.whose.as_deref() == Some(whose.as_str()))
                .count();
            assert_eq!(theirs, EXCHANGES);
        }
        assert_eq!(thread.exchanges.len(), EXCHANGES * PEOPLE);
    }

    /// lamp-52e6's recorded starts (#705, 17 Oct): the first session was
    /// opened before the eyes were read, so for the room, and the first
    /// reading of a known face renewed it 0 s after it was ready. Told the
    /// eyes first, it is theirs, and the same reading renews nothing.
    #[test]
    fn the_first_session_is_for_whom_the_eyes_name_at_start() {
        use crate::known_faces::Presence;
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let read = |presence: &mut Presence, thread: &mut Thread, now| {
            let whose = presence.seen(Some("Ann".into()), now);
            thread.at_lamp(whose.map(crate::remember::person_id));
        };
        let mut before = Thread::new();
        before.opening(at(0));
        read(&mut Presence::default(), &mut before, at(0));
        assert!(
            before.switch_now(false, false, at(0)),
            "the recorded renewal"
        );

        let mut thread = Thread::new();
        thread.at_start(Some("Ann"));
        thread.opening(at(0));
        let ann = crate::remember::person_id("Ann");
        assert_eq!(thread.opened_for(), Some(ann.as_str()));
        let mut presence = Presence::default();
        for second in [0, 1, 30] {
            read(&mut presence, &mut thread, at(second));
            assert!(!thread.switch_now(false, false, at(second)), "{second} s");
        }
        // The count starts from the start's reading (the reviewer on
        // #1388): a stale file or another name at the loop's first reading
        // renews nothing, where an empty count would at once.
        for first in [None, Some("Bob")] {
            let mut thread = Thread::new();
            thread.at_start(Some("Ann"));
            thread.opening(at(0));
            let mut seeded = Presence::default();
            seeded.seen(Some("Ann".into()), at(0));
            for (presence, renews) in [(&mut seeded, false), (&mut Presence::default(), true)] {
                let whose = presence.seen(first.map(str::to_owned), at(1));
                thread.at_lamp(whose.map(crate::remember::person_id));
                assert_eq!(thread.switch_now(false, false, at(1)), renews, "{first:?}");
            }
        }
        // Nobody named at start: as before, the room's.
        let mut empty = Thread::new();
        empty.at_start(None);
        assert!(!empty.opening(at(0)) && empty.opened_for().is_none());
    }

    /// `LAMP_UNTIED_GOING_ON` (Sixth's P3 on #4562): what a line going on
    /// may be tied to holds the end of a long answer too, past the kept
    /// start's 400 bytes, and leaves out the answers to `but`.
    #[test]
    fn said_last_but_holds_a_long_answers_end() {
        let mut thread = Thread::new();
        let now = Instant::now();
        thread.person("Tell me about Saigon.", true, now);
        let long = "Saigon is a busy city with many old streets and markets. ".repeat(10);
        thread.lamp(
            1,
            &format!("{long}The best time to visit is the dry season."),
            now,
        );
        let (person, lamp) = thread.said_last_but(2, &[]).unwrap();
        assert_eq!(person, "Tell me about Saigon.");
        assert!(lamp.starts_with("Saigon is a busy city"), "{lamp}");
        assert!(lamp.contains("dry season"), "{lamp}");
        assert!(crate::untied_going_on::tied(
            "Is it humid in the dry months?",
            &[&person, &lamp]
        ));
        thread.person("Did you send the slides?", true, now);
        thread.lamp(2, "I hope so.", now);
        assert!(
            thread
                .said_last_but(3, &[])
                .unwrap()
                .1
                .starts_with("I hope so.")
        );
        assert!(
            thread
                .said_last_but(3, &[2])
                .unwrap()
                .1
                .contains("dry season")
        );
        let short = Thread::new();
        assert!(short.said_last_but(1, &[]).is_none());
    }

    /// The Reviewer-lead's P3 on #4880: the answer and its age come from one
    /// exchange, the newest with the lamp's words but `request`'s.
    #[test]
    fn answered_last_but_ties_the_words_to_their_age() {
        let mut thread = Thread::new();
        let then = Instant::now();
        thread.person("Is my skill ready?", true, then);
        thread.lamp(1, "It is. Shall I put it on the lamp?", then);
        let later = then + Duration::from_secs(4);
        thread.person("Yes", true, later);
        thread.lamp(2, "Putting it on.", later);
        let now = later + Duration::from_secs(1);
        let (lamp, ago) = thread.answered_last_but(2, now).unwrap();
        assert!(lamp.contains("Shall I put it on the lamp?"), "{lamp}");
        assert_eq!(ago, Duration::from_secs(5));
        assert!(Thread::new().answered_last_but(1, now).is_none());
    }

    /// The Reviewer-lead's P3 on #5609: a read-back cut as heard, or one a
    /// line began over, says it was cut; one heard whole does not.
    #[test]
    fn answered_last_but_cut_says_a_read_back_was_cut() {
        let ask = "Claude Code will write a poem. Shall I start it?";
        let now = Instant::now();
        let mut thread = Thread::new();
        thread.person("Ask Claude Code for a poem", true, now);
        thread.lamp(1, ask, now);
        thread.person("Yes.", true, now);
        assert!(!thread.answered_last_but_cut(2, now).unwrap().2);
        // A line that began over the lamp's voice marks the line before it.
        thread.began_over_the_lamps_voice(2);
        let (lamp, _, cut) = thread.answered_last_but_cut(2, now).unwrap();
        assert!(cut && lamp.contains("Shall I start it?"), "{lamp}");
        // The line that began over it got no spoken answer, and the yes
        // came as the next request: still cut (the Reviewer-lead's second
        // P3 on #5609).
        let mut thread = Thread::new();
        thread.person("Ask Claude Code for a poem", true, now);
        thread.lamp(1, ask, now);
        thread.began_over_the_lamps_voice(2);
        thread.person("Wait, I mean", true, now);
        thread.person("Yes.", true, now);
        let (lamp, _, cut) = thread.answered_last_but_cut(3, now).unwrap();
        assert!(cut && lamp.contains("Shall I start it?"), "{lamp}");
        // Kept as heard after a cut (the second route).
        let mut thread = Thread::new();
        thread.person("Ask Claude Code for a poem", true, now);
        thread.lamp(1, ask, now);
        thread.heard_only(1, "Claude Code will write");
        thread.person("Yes.", true, now);
        assert!(thread.answered_last_but_cut(2, now).unwrap().2);
    }

    /// `LAMP_KEEP_QUIETLY`: the lamp's words of the conversation going on,
    /// back to the first long quiet, apart from those before it; only the
    /// asker's scope, and never the request in hand.
    #[test]
    fn lamp_words_for_parts_the_talk_going_on_from_the_ones_before() {
        let mut thread = Thread::new();
        let then = Instant::now();
        thread.person("My sister is coming.", true, then);
        thread.lamp(1, "Want me to keep that?", then);
        let later = then + Duration::from_secs(900);
        thread.person("We booked a hotel.", true, later);
        thread.lamp(2, "Nice.", later);
        thread.person("Room 204.", true, later + Duration::from_secs(30));
        thread.lamp(3, "Room 204.", later + Duration::from_secs(30));
        let now = later + Duration::from_secs(60);
        let quiet = Duration::from_secs(600);
        let (in_talk, before) = thread.lamp_words_for(3, None, now, quiet);
        assert_eq!(in_talk, ["Nice."]);
        assert_eq!(before, ["Want me to keep that?"]);
        // Long quiet since the newest: nothing is going on.
        let (in_talk, before) =
            thread.lamp_words_for(9, None, now + Duration::from_secs(700), quiet);
        assert!(in_talk.is_empty());
        assert_eq!(before.len(), 3);
        // Another person's scope has none of the room's.
        assert_eq!(
            thread.lamp_words_for(9, Some("p1"), now, quiet),
            (vec![], vec![])
        );
    }

    /// The names and ids of `recent`'s kept calls.
    fn calls_of(recent: &Recent) -> Vec<(&str, &str)> {
        recent
            .calls
            .iter()
            .map(|call| (call.id.as_str(), call.name.as_str()))
            .collect()
    }

    /// `LAMP_HISTORY_KEEPS_CALLS` (lamp build 9699: "Lamp, you're a bit
    /// loud." answered "Turning myself down a step." with no call, 4 of 14
    /// action lines): the functions a turn ran are kept with its exchange,
    /// in the order they ran and once each, whether they ran before the
    /// lamp's words or after them. A turn that called nothing keeps none, a
    /// request with no words is never told, another request's calls never
    /// join an exchange, and a forget drops what waits.
    #[test]
    fn the_functions_a_turn_ran_are_kept_with_its_exchange() {
        let now = Instant::now();
        let mut thread = Thread::new();
        thread.person("Lamp, you're a bit loud.", true, now);
        thread.called(1, "volume_down", &serde_json::json!({}));
        thread.called(1, "volume_down", &serde_json::json!({}));
        thread.lamp(1, "Turning myself down a step.", now);
        thread.called(1, "light_dimmer", &serde_json::json!({}));
        thread.person("Thanks.", true, now);
        thread.lamp(2, "Any time.", now);
        // Ran, but the lamp said nothing for it: no exchange to tell.
        thread.called(3, "light_brighter", &serde_json::json!({}));
        let recent = thread.recent(now, REMEMBERED_FOR, EXCHANGES);
        assert_eq!(recent.len(), 2);
        assert_eq!(
            calls_of(&recent[0]),
            [("kept-1-0", "volume_down"), ("kept-1-1", "light_dimmer")]
        );
        assert_eq!(recent[0].lamp, "Turning myself down a step.");
        assert!(recent[1].calls.is_empty(), "a turn that called nothing");
        // A call waiting for its words is gone with a forget.
        thread.called(4, "volume_up", &serde_json::json!({}));
        thread.forget();
        thread.person("Louder.", true, now);
        thread.lamp(4, "Louder it is.", now);
        let recent = thread.recent(now, REMEMBERED_FOR, EXCHANGES);
        assert_eq!(recent.len(), 1);
        assert!(recent[0].calls.is_empty(), "{recent:?}");
    }

    /// lamp-06c1 at 11913 (11 Nov): a service write is kept with the
    /// status its result is told as ([`Thread::called_told`]); a call kept
    /// plainly has none, and the same call told two ways is kept twice.
    #[test]
    fn a_kept_call_keeps_the_result_it_is_told_with() {
        let now = Instant::now();
        let mut thread = Thread::new();
        let write = serde_json::json!({"service": "gmail", "action": "send_mail"});
        thread.person("Send a mail to Ann.", true, now);
        thread.called_told(1, "service_write", &write, Some("(prepared)"));
        thread.called_told(1, "service_write", &write, Some("(prepared)"));
        thread.called_told(1, "service_write", &write, Some("(done)"));
        thread.called(1, "volume_down", &serde_json::json!({}));
        thread.lamp(1, "Send an email to Ann. Shall I send it?", now);
        let recent = thread.recent(now, REMEMBERED_FOR, EXCHANGES);
        let told: Vec<_> = recent[0]
            .calls
            .iter()
            .map(|call| (call.name.as_str(), call.result))
            .collect();
        assert_eq!(
            told,
            [
                ("service_write", Some("(prepared)")),
                ("service_write", Some("(done)")),
                ("volume_down", None),
            ]
        );
    }

    /// #5045(a): a call is kept with the arguments it ran with, the same
    /// function with others kept beside it, the same twice once; arguments
    /// past [`KEPT_ARGS_BYTES`] are never kept, nor the call with them.
    #[test]
    fn the_functions_a_turn_ran_are_kept_with_their_arguments() {
        let now = Instant::now();
        let mut thread = Thread::new();
        let red = serde_json::json!({"colour": "red"});
        let blue = serde_json::json!({"colour": "blue"});
        let past = serde_json::json!({"colour": "x".repeat(KEPT_ARGS_BYTES)});
        thread.person("Red, then blue.", true, now);
        thread.called(1, "light_colour", &red);
        thread.called(1, "light_colour", &red);
        thread.called(1, "light_colour", &blue);
        thread.called(1, "light_colour", &past);
        thread.lamp(1, "Done.", now);
        let recent = thread.recent(now, REMEMBERED_FOR, EXCHANGES);
        let kept: Vec<_> = recent[0]
            .calls
            .iter()
            .map(|call| (call.id.as_str(), call.name.as_str(), &call.args))
            .collect();
        assert_eq!(
            kept,
            [
                ("kept-1-0", "light_colour", &red),
                ("kept-1-1", "light_colour", &blue)
            ]
        );
    }

    /// The calls go with the exchange where its words were kept: a turn of
    /// A's is told its calls, the room's and B's never; a request whose
    /// words are not kept (onboarding's sentence) keeps no calls either.
    #[test]
    fn the_functions_a_turn_ran_stay_in_its_own_scope() {
        let now = Instant::now();
        let a = crate::remember::person_id("A");
        let b = crate::remember::person_id("B");
        let mut thread = Thread::new();
        thread.called(1, "light_warmer", &serde_json::json!({}));
        thread.person("Warmer, please.", true, now);
        thread.lamp_for(1, "Warmer it is.", now, Some(&a));
        let theirs = thread.recent_for(Some(&a), now, REMEMBERED_FOR, EXCHANGES);
        assert_eq!(calls_of(&theirs[0]), [("kept-1-0", "light_warmer")]);
        assert!(
            thread
                .recent_for(None, now, REMEMBERED_FOR, EXCHANGES)
                .is_empty()
        );
        assert!(
            thread
                .recent_for(Some(&b), now, REMEMBERED_FOR, EXCHANGES)
                .is_empty()
        );
        thread.count_only(Some(2));
        thread.called(2, "light_brighter", &serde_json::json!({}));
        thread.lamp_for(2, "Say: the quick brown fox.", now, Some(&a));
        thread.count_only(None);
        let theirs = thread.recent_for(Some(&a), now, REMEMBERED_FOR, EXCHANGES);
        assert_eq!(theirs.len(), 1, "{theirs:?}");
    }

    /// The calls are never written to the thread file: a rolled-back build
    /// reads it with `deny_unknown_fields` and would set the whole thread
    /// aside (#1505). Read back, the exchange is told as before, words
    /// only; a file without them, as every older build wrote, reads too.
    #[test]
    fn the_functions_a_turn_ran_are_not_written_to_the_file() {
        let now = Instant::now() + Duration::from_secs(3_600);
        let wall = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let mut thread = Thread::new();
        thread.person("Lamp, you're a bit loud.", true, now);
        thread.called(1, "volume_down", &serde_json::json!({}));
        thread.called(1, "light_colour", &serde_json::json!({"colour": "red"}));
        thread.lamp(1, "Turning myself down a step.", now);
        let text = thread.save(now, wall).unwrap();
        assert!(!text.contains("volume_down"), "{text}");
        assert!(!text.contains("colour"), "{text}");
        assert!(!text.contains("calls"), "{text}");
        let read = Thread::read(&text, now, wall).unwrap();
        let recent = read.recent(now, REMEMBERED_FOR, EXCHANGES);
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].person, "Lamp, you're a bit loud.");
        assert_eq!(recent[0].lamp, "Turning myself down a step.");
        assert!(recent[0].calls.is_empty());
        let older = format!(
            r#"[{{"at_unix_ms":{},"person":"Louder.","lamp":"Louder it is."}}]"#,
            1_800_000_000_000_u64 - 5_000
        );
        let read = Thread::read(&older, now, wall).unwrap();
        let recent = read.recent(now, REMEMBERED_FOR, EXCHANGES);
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].lamp, "Louder it is.");
        assert!(recent[0].calls.is_empty());
    }

    /// A computer's `turn.end` closes the conversation: the exchanges
    /// before it keep none going and give no `said_last_ago`, though they
    /// are kept; one opened after it counts again; the close survives a
    /// thread read back from the file.
    /// The person's stop answered as its own request ("Okay, I'll stop
    /// there."): the close covers that request's exchange even when the line
    /// is written into the thread after the close; another request after it
    /// counts again.
    #[test]
    fn a_close_with_its_request_covers_that_request_written_after_it() {
        let now = Instant::now();
        let at = |s: u64| now + Duration::from_secs(s);
        let mut thread = Thread::new();
        thread.close_conversation_with(3, at(1));
        thread.lamp_for(3, "Okay, I'll stop there.", at(2), None);
        assert!(!thread.going_on(at(3)));
        assert_eq!(thread.said_last_ago(at(3)), None);
        thread.lamp_for(4, "It's three o'clock.", at(4), None);
        assert!(thread.going_on(at(5)));
    }

    #[test]
    fn a_closed_conversation_is_over_until_the_lamp_speaks_again() {
        let now = Instant::now();
        let wall = SystemTime::now();
        let at = |s: u64| now + Duration::from_secs(s);
        let mut thread = Thread::new();
        thread.person("What is the weather?", true, now);
        thread.lamp_for(1, "Sunny all day.", now, None);
        assert!(thread.going_on(at(5)));
        assert!(thread.going_on_with(2, at(5)).is_none(), "the room's");
        assert_eq!(thread.said_last_ago(at(5)), Some(Duration::from_secs(5)));
        assert_eq!(thread.closed_at(), None);
        thread.close_conversation(at(2));
        assert_eq!(thread.closed_at(), Some(at(2)));
        assert!(!thread.going_on(at(5)), "closed");
        assert_eq!(thread.said_last_ago(at(5)), None);
        assert_eq!(thread.said_last_ago_but(at(5), &[]), None);
        // The exchange itself is kept for memory, the journal and summaries.
        assert_eq!(thread.recent(at(5), REMEMBERED_FOR, EXCHANGES).len(), 1);
        // An earlier close never moves the mark back.
        thread.close_conversation(at(1));
        assert_eq!(thread.closed_at(), Some(at(2)));
        // Saved and read back by this process: the close stays, written to
        // no file.
        let directory = std::env::temp_dir().join(format!(
            "lamp-voice-thread-closed-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("thread.json");
        let text = thread.save(at(3), wall).unwrap();
        assert!(!text.contains("closed"), "{text}");
        std::thread::sleep(Duration::from_millis(30));
        let mut other = Thread::load(&text, at(3), wall);
        other.lamp_for(9, "Another route's line.", at(1), None);
        write_file(&path, &other.save(at(3), wall).unwrap()).unwrap();
        assert!(thread.reload(&path, at(3), wall));
        assert_eq!(thread.closed_at(), Some(at(2)));
        assert!(!thread.going_on(at(5)), "still closed after the reload");
        std::fs::remove_dir_all(&directory).unwrap();
        // An exchange opened after the close counts as before.
        thread.lamp_for(3, "Anything else?", at(10), None);
        assert!(thread.going_on(at(12)));
        assert_eq!(thread.said_last_ago(at(12)), Some(Duration::from_secs(2)));
    }

    /// #6218 (`LAMP_HISTORY_AFTER_NOTE`): an exchange held by a running
    /// note is marked only for that note's lineage, and only the exact
    /// exchanges given. Off (no lineage) every exchange is told as before.
    /// The note lives in this process's memory alone: the file keeps no
    /// mark, so a thread read back after a restart (no note) tells every
    /// exchange; a reload in this process (its notes still here) keeps it.
    #[test]
    fn a_folded_exchange_is_left_out_only_for_its_notes_lineage_and_never_after_a_restart() {
        let now = Instant::now();
        let wall = SystemTime::now();
        let tom = Some("tom");
        let mut thread = Thread::new();
        for request in 1..=11u64 {
            thread.person(&format!("Line number {request:02}"), true, now);
            thread.lamp_for(request, &format!("Answer number {request:02}."), now, tom);
        }
        let due = thread.summary_due(crate::conversation_summary::KEEP_VERBATIM, now);
        assert_eq!(due.len(), 1);
        let given = &due[0].exchanges;
        assert_eq!(given.len(), 7);
        let before = (
            thread.recall_for(tom, now, usize::MAX),
            thread.recent_for(tom, now, REMEMBERED_FOR, EXCHANGES),
        );
        // Given, not yet kept: nothing is left out, whatever note is told.
        assert_eq!(
            thread.recall_after_note(tom, now, usize::MAX, Some((9, 1))),
            before.0
        );
        // A job's words that differ (a file read meanwhile numbered the
        // thread anew) mark nothing.
        let mut other = given.clone();
        other[0].2 = "Another answer.".into();
        thread.folded(tom, &other[..1], (9, 1));
        assert_eq!(
            thread.recall_after_note(tom, now, usize::MAX, Some((9, 1))),
            before.0
        );
        // Another scope's job marks nothing of tom's.
        thread.folded(None, given, (9, 1));
        assert_eq!(
            thread.recall_after_note(tom, now, usize::MAX, Some((9, 1))),
            before.0
        );
        thread.folded(tom, given, (9, 1));
        // Off, or another lineage told: as before, byte for byte.
        assert_eq!(
            thread.recall_after_note(tom, now, usize::MAX, None),
            before.0
        );
        assert_eq!(
            thread.recall_after_note(tom, now, usize::MAX, Some((8, 1))),
            before.0
        );
        assert_eq!(
            thread.recent_after_note(tom, now, REMEMBERED_FOR, EXCHANGES, None),
            before.1
        );
        assert_eq!(thread.recall_for(tom, now, usize::MAX), before.0);
        // On, its own lineage told: the seven left out, the newest four told.
        let told = thread
            .recall_after_note(tom, now, usize::MAX, Some((9, 1)))
            .unwrap();
        for request in 1..=7 {
            assert!(!told.contains(&format!("number {request:02}")), "{told}");
        }
        for request in 8..=11 {
            assert!(
                told.contains(&format!("Line number {request:02}")),
                "{told}"
            );
        }
        let recent = thread.recent_after_note(tom, now, REMEMBERED_FOR, EXCHANGES, Some((9, 1)));
        assert_eq!(recent.len(), 4);
        assert_eq!(recent[0].person, "Line number 08");
        // The file keeps no mark: read back after a restart, all eleven
        // are told, whatever lineage a new note may have.
        let saved = thread.save(now, wall).unwrap();
        assert!(!saved.contains("folded"), "{saved}");
        let restarted = Thread::load(&saved, now, wall);
        assert_eq!(
            restarted
                .recall_after_note(tom, now, usize::MAX, Some((9, 1)))
                .unwrap()
                .matches("You: ")
                .count(),
            11
        );
        // A reload in this process (another route wrote the file) keeps
        // the marks, with the note that holds them.
        let directory = std::env::temp_dir().join(format!(
            "lamp-voice-thread-folded-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("thread.json");
        write_file(&path, &saved).unwrap();
        assert!(thread.reload(&path, now, wall));
        assert_eq!(
            thread.recall_after_note(tom, now, usize::MAX, Some((9, 1))),
            Some(told)
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// #6218, the reviewer-lead's P3 on #6474: a newer exchange with the
    /// same scope and words as a folded one ("Yes.") keeps no folded mark
    /// when another route's write is read back; the folded one keeps its.
    /// And a turn told an older version of the lineage still tells the
    /// exchanges folded into a later one.
    #[test]
    fn a_reread_keeps_a_folded_mark_on_its_own_exchange_only() {
        let start = Instant::now();
        let wall = SystemTime::now();
        let tom = Some("tom");
        let mut thread = Thread::new();
        thread.person("Shall I?", true, start);
        thread.lamp_for(1, "Yes.", start, tom);
        for request in 2..=11u64 {
            let at = start + Duration::from_secs(request * 5);
            thread.person(&format!("Line number {request:02}"), true, at);
            thread.lamp_for(request, &format!("Answer number {request:02}."), at, tom);
        }
        let now = start + Duration::from_secs(60);
        let due = thread.summary_due(crate::conversation_summary::KEEP_VERBATIM, now);
        assert_eq!(due.len(), 1);
        let given = &due[0].exchanges;
        assert_eq!(given[0].2, "Yes.");
        assert_eq!(given[1].1, "Line number 02");
        thread.folded(tom, &given[..1], (9, 1));
        // The next exchange folded into version 3 of the lineage.
        thread.folded(tom, &given[1..2], (9, 3));
        // The same words again, a turn later, not given to any note.
        thread.person("Shall I?", true, now);
        thread.lamp_for(12, "Yes.", now, tom);
        let yes = |thread: &Thread, told| {
            thread
                .recall_after_note(tom, now, usize::MAX, told)
                .unwrap()
                .matches("You: Yes.")
                .count()
        };
        assert_eq!(yes(&thread, Some((9, 1))), 1);
        // Another route writes the file; it is read back here.
        let saved = thread.save(now, wall).unwrap();
        let directory = std::env::temp_dir().join(format!(
            "lamp-voice-thread-reread-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("thread.json");
        write_file(&path, &saved).unwrap();
        assert!(thread.reload(&path, now, wall));
        let _ = std::fs::remove_dir_all(&directory);
        assert_eq!(yes(&thread, Some((9, 1))), 1, "the newer Yes. stays told");
        assert_eq!(yes(&thread, None), 2);
        // Folded into version 3 of the lineage (a mark kept through the
        // re-read too): a turn told version 2 still tells it; version 3 or
        // later leaves it out, with the first.
        let told = |version| {
            thread
                .recall_after_note(tom, now, usize::MAX, Some((9, version)))
                .unwrap()
        };
        assert!(told(2).contains("Line number 02"), "{}", told(2));
        assert!(!told(3).contains("Line number 02"), "{}", told(3));
        assert_eq!(told(4).matches("You: Yes.").count(), 1, "{}", told(4));
        assert!(!told(4).contains("Line number 02"), "{}", told(4));
    }
}
