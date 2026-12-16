//! Durable task policy. A launch intent is committed before it can leave this
//! module. Transcript observations and qualified speech receipts are separate.
use crate::{
    harness::{
        Closed, EngineKind, JoinedOn, JoinedSession, Launch, LaunchOutcome, Observation, Target,
        prompt_fits,
    },
    protocol::{Guard, MAX_PAGE_SIZE, MAX_REPLY_BYTES, Request},
    store::{MAX_STATE_BYTES, Store},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fmt, io};

pub const MAX_TASKS: usize = 16;
pub const MAX_OBSERVATIONS: usize = 4;
/// A task's text, at most: room for a made skill's brief, the person's
/// request and the lamp's check of a first try (#2813, the first builder on
/// #3126, 23 Oct 13:07: 2,000). #7245, 18 Nov: 3,000, the user's call, room
/// for the make's reading list. A spoken or typed ask never nears it.
pub const MAX_PROMPT_BYTES: usize = 3000;
pub const MAX_ANSWER_BYTES: usize = 16_384;
pub const MAX_ASK_BYTES: usize = 4096;
pub const MAX_SPEECH_BYTES: usize = 1000;
/// A prepared task's life: its spoken yes must come within this of its
/// prepare, or it ends `expired` (`expires_monotonic_ms`).
pub const CONFIRM_MS: u64 = 120_000;
/// A queued task's life, from its prepare (#8105's hold on lamp-e38c, 16031):
/// a yes is a task the person still wants, so it waits out the runtime's
/// queue holds, which end it with a spoken reason of their own. The longest
/// is the lamp's place unknown (`one_session::QUEUE_WAIT`, 15 min) and then
/// OpenClaw's Gateway cold (`gateway::COLD_WITHIN`, 480 s), after a yes
/// within [`CONFIRM_MS`]: 25 min. Its 5 min over that is only a backstop.
/// Until 16031 a queued task had [`CONFIRM_MS`] too, so a cold start of
/// about 220 s ended it `expired`, unheard.
pub const QUEUED_MS: u64 = 30 * 60_000;
/// The app's default naming an engine with no name: empty or blank (#6492).
/// Any other name is Harness's to know. A `prepare` is never refused for
/// the engine it names: the lamp's work runs on the lamp's default.
pub const ENGINE_UNKNOWN: &str = "engine_unknown";
/// Formerly a `prepare` for the lamp naming an engine not among its engines
/// (#6492). No longer returned: one agent per lamp, so a `prepare` for the
/// lamp runs on the lamp's default whatever engine is named. Kept so a
/// caller still matching it (the voice, an older build) compiles and reads.
pub const ENGINE_NOT_HERE: &str = "engine_not_here";
/// A new start whose `harness new` timed out (#8170, [`crate::start_check`]):
/// its dispatch stays `uncertain` with this code while the lamp looks for
/// it on the computer, never sent again. A hand-over to the same target is
/// held meanwhile ([`Request::Prepare`] refused with this code), and the
/// person is told it is being checked.
pub const START_CHECKING: &str = "start_checking";
/// ...not listed by the lamp's own name in all of [`START_WINDOW_MS`]:
/// `not_sent` with this code, said plainly as not started.
pub const NOT_STARTED: &str = "not_started";
/// ...two of its name, or at the window's end a harness that could be it
/// titled, or no end dated (another boot): `uncertain` with this code for
/// good, none taken, told as not sure it started.
pub const START_UNSURE: &str = "start_unsure";
/// How long a start that timed out stays `start_checking`, looked for by
/// its own name, from the end of its `new` (the first builder's 04:16
/// ruling on #8240, 22 Nov): Harness landed two such starts 6 and 9
/// minutes after a 60 s timeout on lamp-06c1, so a shorter bound says
/// "not started" of work that then runs.
pub const START_WINDOW_MS: u64 = 900_000;
/// How often it is looked for meanwhile (the same ruling).
pub const START_LOOK_EVERY_MS: u64 = 30_000;
pub const SPEECH_AGE_MS: u64 = 600_000;
/// A close that failed is tried again this long after, at most
/// [`CLOSE_TRIES`] times in all, each time after reading the agent again.
pub const CLOSE_RETRY_MS: u64 = 60_000;
pub const CLOSE_TRIES: u8 = 3;
/// How long the lamp's own agent is left open with its answer kept but not
/// yet told ([`closes_untold`], #6530): room for a follow-up, then closed.
pub const UNTOLD_CLOSE_MS: u64 = 60_000;
/// How long a task handed to the lamp's own OpenClaw may read idle with
/// nothing asked, no answer and no tool used before it is taken as never
/// begun (#6577, [`never_began`]): its `--message` never reached the TUI,
/// as when the Gateway answered the look before `new` and then did not
/// serve it. The slowest real first prompt seen, times two: on lamp-fc4b
/// (12 Nov, Harness 0.6.16, signed out) three `new`s answered in 1.8 to
/// 2.3 s had their first `ask` 65.1 s (the first after pai-tasks
/// started), 24.5 s and 18.5 s later. Harness 0.6.41's own reading on a
/// lamp is still to come (#6577).
pub const OPENCLAW_BEGIN_WITHIN_MS: u64 = 130_000;
/// How often a task handed over is looked at on its own (unless `serve --no-watch`):
/// every half minute for its first ten minutes, then every two, until the
/// agent has finished or asks something, and for at most a day. After that
/// it is followed a while longer ([`WATCH_FOLLOW_MS`], [`WATCH_QUESTION_MS`]).
pub const WATCH_EARLY_MS: u64 = 30_000;
pub const WATCH_EARLY_FOR_MS: u64 = 600_000;
pub const WATCH_LATER_MS: u64 = 120_000;
pub const WATCH_AT_MOST_MS: u64 = 86_400_000;
/// How soon the watch looks again after it first finds an agent idle with
/// an answer, to see whether that turn holds ([`Task::watch_idle`]).
pub const WATCH_CONFIRM_MS: u64 = 10_000;
/// How long the watch goes on looking, every [`WATCH_LATER_MS`], after it
/// kept an idle answer: an agent that waits on its own background work for
/// longer than [`WATCH_CONFIRM_MS`] reads idle twice and then goes on, and
/// neither `show` nor Harness's own `wait` can tell (#1145 review). A
/// different answer it ends with later is kept as a new observation.
pub const WATCH_FOLLOW_MS: u64 = 600_000;
/// How long an agent idle with its answer while background commands it
/// started still run (#5689) is held as at work, from the first such read
/// in this boot (`Task::background_since`). Past it the answer is kept
/// and told as any idle one: a dev server, a `tail -f` or a `nohup` job
/// left running must not hide it (Heron's P2 on #6997). The close still
/// waits for them ([`CLOSE_RETRY_MS`]).
pub const BACKGROUND_HOLD_MS: u64 = 600_000;
/// How long the watch goes on, every [`WATCH_LATER_MS`], after it kept a
/// question for the person (`needs-input`): they answer it at their
/// computer, maybe much later, and what the agent then ends with is told
/// too. On lamp-75c9 on 21 Oct Claude Code first asked to trust its new
/// folder; the person trusted it at the computer, the agent finished, and
/// the lamp never said so.
pub const WATCH_QUESTION_MS: u64 = 3_600_000;

/// The newest store kept aside, or none; a folder that can't be read says
/// nothing rather than stopping the part.
fn valid_targets(targets: &BTreeMap<String, Target>) -> bool {
    targets.len() <= 32
        && targets
            .iter()
            .all(|(alias, target)| token(alias, 64) && target.validate().is_ok())
}

fn persistence_kept<P: Persistence>(persistence: &P) -> Option<String> {
    persistence.kept_aside().unwrap_or_else(|error| {
        eprintln!("tasks: the stores kept aside could not be listed: {error}");
        None
    })
}

/// The state's `schema` this build reads and writes. A newer build bumps it
/// for a change this one could not read safely: a new value in a stored
/// enum; a new required field; a new field on a task's target, its launch
/// or an observation's data (strict, and under digests); a larger
/// `MAX_STATE_BYTES` (an older build refuses a state over its own, before it
/// reads `schema`); or an optional field whose absence would let an older
/// build launch, close or speak more than the newer one would. Any other new
/// optional field needs no bump: this build reads past it (#1505, Jarvis on
/// #1512).
///
/// 2: a target's engine may be `devin` (#1854). Only a state that holds a
/// Devin task is written as 2 ([`State::schema_needed`]): one with only
/// other engines' work stays 1, so a build before Devin still reads it after
/// a rollback, and the person's hand-overs stay (the first builder on #1872).
///
/// 3: a target's engine may be `devin-cloud`, whose agents have Harness's
/// `cloud_…` ids (#1854, openharness#1444). Only a state holding a Devin
/// Cloud task is written as 3, by the same rule.
///
/// 4: a target's engine may be `hermes` (#3504, 27 Oct). Only a state
/// holding a Hermes task is written as 4, by the same rule.
///
/// 5: a task's launch may name the session the person asked for (#5535,
/// `serve --reply-named`). Only a state holding such a task is written as
/// 5, by the same rule.
///
/// 6: a task's dispatch may name another machine than its launch's, the
/// one its named session was found on (`joined_on`, #5978): a build before
/// would follow it on the wrong machine. Only a state holding such a task
/// is written as 6, by the same rule.
///
/// 7: a target's engine may be `openclaw` (#6226). Only a state holding an
/// OpenClaw task is written as 7, by the same rule.
///
/// 8: a task's close may be `handed_on`, its session given on to a later
/// task while its answer was untold (#7600): a build before would refuse
/// two tasks on one agent. Only a state holding such a task is written as
/// 8, by the same rule.
///
/// 9: a task's launch may be attempted past its `expires_monotonic_ms`,
/// within [`QUEUED_MS`] (#8105's hold): a build before refuses the store.
/// Only a state holding such a task is written as 9, by the same rule.
const SCHEMA: u32 = 9;
/// The oldest `schema` this build reads and writes: a state with no Devin
/// task.
const OLDEST_SCHEMA: u32 = 1;

pub trait Persistence {
    fn load(&self) -> io::Result<Option<Vec<u8>>>;
    fn commit(&mut self, bytes: &[u8]) -> io::Result<()>;
    /// Keep what is stored under another name, `label`, as it is, and start
    /// empty: the name it is kept under.
    fn set_aside(&mut self, label: &str) -> io::Result<String>;
    /// The newest store kept aside that is still there, by its name: until
    /// someone looks, a lamp that forgot its tasks says so (#1505).
    fn kept_aside(&self) -> io::Result<Option<String>>;
}
impl Persistence for Store {
    fn load(&self) -> io::Result<Option<Vec<u8>>> {
        self.load()
    }
    fn commit(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.commit(bytes)
    }
    fn set_aside(&mut self, label: &str) -> io::Result<String> {
        self.set_aside(label)
    }
    fn kept_aside(&self) -> io::Result<Option<String>> {
        self.kept_aside()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub code: &'static str,
    pub message: &'static str,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for Error {}
fn err(code: &'static str, message: &'static str) -> Error {
    Error { code, message }
}
fn storage() -> Error {
    err(
        "storage",
        "Tasks storage is unavailable; restart and inspect before retrying.",
    )
}
fn exhausted() -> Error {
    err("full", "Tasks capacity or identifiers are exhausted.")
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Clock {
    pub boot_id: String,
    pub monotonic_ms: u64,
}
impl Clock {
    pub fn check(&self) -> Result<(), Error> {
        if !token(&self.boot_id, 128) {
            return Err(err("clock", "A valid boot identity is required."));
        }
        Ok(())
    }
}

// The stored state's types read past fields they do not know, so this build
// starts on the state of the release after it (#1505: on lamp-4ace on 18
// October every older build refused #1425's `told`). What they write is
// only what they know, so a field this build does not know is dropped if it
// saves the state. `Clock`, the requests, a task's target and launch and an
// observation's data stay strict (see [`SCHEMA`]).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Audit {
    boot_id: String,
    session_id: String,
    monotonic_ms: u64,
    revision: u64,
}
impl Audit {
    fn follows(&self, before: &Self) -> bool {
        self.revision >= before.revision
            && (self.boot_id != before.boot_id || self.monotonic_ms >= before.monotonic_ms)
    }
    fn in_session(&self, session: &str, now: &Clock) -> bool {
        self.session_id == session
            && self.boot_id == now.boot_id
            && self.monotonic_ms <= now.monotonic_ms
    }
    fn check(&self, state: &State) -> bool {
        token(&self.boot_id, 128)
            && hex(&self.session_id, 32)
            && self.revision <= state.revision
            && (self.boot_id != state.saved_at.boot_id
                || self.monotonic_ms <= state.saved_at.monotonic_ms)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum DispatchState {
    Prepared,
    Queued,
    Attempting,
    Accepted,
    Pending,
    NotSent,
    Uncertain,
    Cancelled,
    Invalidated,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Dispatch {
    state: DispatchState,
    confirmed: Option<Audit>,
    attempted: Option<Audit>,
    finished: Option<Audit>,
    agent_id: Option<String>,
    creation_id: Option<String>,
    code: Option<String>,
    /// The person's own session a named hand-over joined, as they would
    /// know it ([`JoinedSession`]): listed with the task, so the voice says
    /// which one took the work (the Reviewer-lead's P2 on #5784 at
    /// 71bf964baa). Absent otherwise; a store without it reads as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    joined: Option<JoinedSession>,
    /// The machine that session was found on, when not the launch's own
    /// (#5978, [`JoinedOn`]): the task is followed and told there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    joined_on: Option<JoinedOn>,
}
impl Dispatch {
    fn prepared() -> Self {
        Self {
            state: DispatchState::Prepared,
            confirmed: None,
            attempted: None,
            finished: None,
            agent_id: None,
            creation_id: None,
            code: None,
            joined: None,
            joined_on: None,
        }
    }
}

/// The machine a task is followed on: the one its named session was found
/// on (#5978), else its launch's.
fn machine_of(task: &Task) -> &str {
    task.dispatch
        .joined_on
        .as_ref()
        .map_or(&task.launch.target.machine_id, |on| &on.machine_id)
}

/// A dispatch state as `brain/events` names it.
fn hand_over_of(state: DispatchState) -> pai_msgs::HandOver {
    use pai_msgs::HandOver;
    match state {
        DispatchState::Prepared => HandOver::Prepared,
        DispatchState::Queued => HandOver::Queued,
        DispatchState::Attempting => HandOver::Attempting,
        DispatchState::Accepted => HandOver::Accepted,
        DispatchState::Pending => HandOver::Pending,
        DispatchState::NotSent => HandOver::NotSent,
        DispatchState::Uncertain => HandOver::Uncertain,
        DispatchState::Cancelled => HandOver::Cancelled,
        DispatchState::Invalidated => HandOver::Invalidated,
    }
}

/// The engine a task is told as: its joined machine's target's (#5978),
/// else its launch's.
fn engine_of(task: &Task) -> EngineKind {
    task.dispatch
        .joined_on
        .as_ref()
        .map_or(task.launch.target.engine, |on| on.engine)
}

/// The alias a task is told by: its joined machine's target's (#5978),
/// else the one it was prepared for.
fn alias_of(task: &Task) -> &str {
    task.dispatch
        .joined_on
        .as_ref()
        .map_or(&task.target_alias, |on| &on.alias)
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ReadState {
    Requested,
    Attempting,
    Finished,
    Failed,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Read {
    request_id: u64,
    state: ReadState,
    requested: Audit,
    started: Option<Audit>,
    finished: Option<Audit>,
    observation_id: Option<u64>,
    code: Option<String>,
    /// Asked for by the watch, not by anyone: an agent still at work is
    /// not kept as an observation, and the read ends `working`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    watch: bool,
    /// Asked for because Harness's own `wait` said the agent ended
    /// ([`Engine::push`], `serve --push-wait`): its two looks at one turn
    /// stand for the watch's second look, so an idle answer is kept at once.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    confirmed: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum SpeechState {
    Claimed,
    Spoken,
    Uncertain,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Speech {
    claim_id: u64,
    text: String,
    text_digest: String,
    state: SpeechState,
    claimed: Audit,
    finished: Option<Audit>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Observed {
    id: u64,
    digest: String,
    data: Observation,
    observed: Audit,
    last_seen: Audit,
    seen_count: u64,
    speech: Option<Speech>,
    /// When the voice told this news in its own words ([`Request::Told`],
    /// #1390): its model says the news, so there is no exact text to claim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    told: Option<Audit>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum CloseState {
    Attempting,
    /// Closed, or found already stopped or gone.
    Closed,
    /// Harness refused it: never asked again.
    Refused,
    /// The person went on with it at the computer: theirs, never closed.
    Left,
    /// Failed this time; tried again after [`CLOSE_RETRY_MS`], up to
    /// [`CLOSE_TRIES`].
    Failed,
    /// Its session went on to a later task the router typed into it, while
    /// its own answer was still untold (#7600, [`untold_on_join`]): kept
    /// only for the voice to tell, never closed, read or followed here.
    /// A store holding one is written as schema 8 ([`SCHEMA`]).
    HandedOn,
}
/// The lamp closing the harness it started, once its result was told
/// (#1390).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Close {
    state: CloseState,
    tries: u8,
    attempted: Audit,
    finished: Option<Audit>,
    code: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Task {
    id: u64,
    target_alias: String,
    /// Immutable presentation choice from prepare; absent in legacy stores.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    no_news: bool,
    launch: Launch,
    prepared_digest: String,
    prepare_request_id: String,
    created: Audit,
    updated: Audit,
    expires_monotonic_ms: u64,
    dispatch: Dispatch,
    read: Option<Read>,
    observations: Vec<Observed>,
    /// The watch's last look found the agent idle with this answer (the
    /// observation's digest), seen once. An agent can end a turn while it
    /// waits on its own background work and then go on (lamp-75c9,
    /// 2026-10-16, idle → working → idle on one line), so the watch keeps
    /// an idle answer only when the next look finds the same one, as
    /// Harness's own `wait` takes two looks at one turn for done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    watch_idle: Option<String>,
    /// The first read in a row that found the agent idle while background
    /// commands it started still run (#5689): held as at work until
    /// [`BACKGROUND_HOLD_MS`] past it. Any other read clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    background_since: Option<Clock>,
    /// Closing its harness once its result was told (#1390).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    close: Option<Close>,
    /// Made by a version that closes its harness once told. A task from an
    /// older store is never closed: its harness may be one the person has
    /// gone on with since, and the issue leaves those to the person.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    closable: bool,
    /// Reads in a row that found its agent's run gone ([`RUN_GONE`]), and
    /// when the first did (#8601's family, lamp-ee17 task 85): kept in the
    /// store, so a restart goes on counting. Any other read ends the row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gone: Option<Gone>,
}

/// A row of reads that found a task's agent run gone ([`Task::gone`]).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Gone {
    reads: u32,
    since: Audit,
}

/// A read's code when Harness has no such agent (`UNKNOWN_HARNESS` or
/// `GONE`, `crate::harness::Cli::observe`): its run is gone.
pub const HARNESS_GONE: &str = "observe_gone";
/// A read's code when a `show` failed any other way (a computer
/// `DISCONNECTED`, asleep or off its network, is waited out and never
/// counted as gone, Twelve's P2 on #8666), or, on the lamp's direct path
/// only, when its run is gone (pruned, or from before a restart;
/// `crate::direct::lamp_observe`).
pub const RUN_GONE: &str = "observe_failed";
/// A task whose agent's run is gone this many reads in a row...
pub const GONE_READS: u32 = 3;
/// ...and at least this long since the first of them (or since an earlier
/// boot) is ended as failed and told once (#8601's family): on lamp-ee17
/// task 85 read `working` for 3.75 h, its run gone, a read failing every
/// 120 s across restarts, and held every later hand-over behind it.
pub const GONE_AFTER_MS: u64 = 5 * 60_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Receipt {
    request: Request,
    response: Value,
    at: Audit,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct State {
    schema: u32,
    store_id: String,
    session_id: String,
    revision: u64,
    next_task_id: u64,
    next_read_id: u64,
    next_observation_id: u64,
    next_claim_id: u64,
    saved_at: Audit,
    /// The tasks this build reads. One it can't (a newer build's value or
    /// field, written without a `schema` bump) is in [`State::unread`].
    #[serde(deserialize_with = "readable_tasks")]
    tasks: Vec<Task>,
    /// Tasks in the store this build can't read, as their own JSON text and
    /// id: never run, watched, told or closed here, and written back as they
    /// are, so the build that wrote them still finds them (#1680).
    #[serde(skip)]
    unread: Vec<Unread>,
    /// Read on its own ([`receipt_or_none`]): one this build cannot read is
    /// dropped, never refused.
    #[serde(default, deserialize_with = "receipt_or_none")]
    last_receipt: Option<Receipt>,
}

/// A stored task this build can't read: its JSON text as stored, and its
/// `id` when that alone reads, to keep the tasks in order.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Unread {
    id: Option<u64>,
    json: String,
}

/// The stored tasks this build reads; the others are found again by
/// [`read_state`], as [`State::unread`].
fn readable_tasks<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Task>, D::Error> {
    let raw = Vec::<Box<serde_json::value::RawValue>>::deserialize(deserializer)?;
    Ok(raw
        .iter()
        .filter_map(|task| serde_json::from_str::<Task>(task.get()).ok())
        .collect())
}

/// The state as stored: its tasks, read or not, in `id` order, each unread
/// one as its own text, byte for byte.
fn encode(state: &State) -> Result<Vec<u8>, Error> {
    if state.unread.is_empty() {
        return serde_json::to_vec(state).map_err(|_| storage());
    }
    #[derive(Serialize)]
    #[serde(untagged)]
    enum Slot<'a> {
        Read(&'a Task),
        Unread(Box<serde_json::value::RawValue>),
    }
    #[derive(Serialize)]
    struct Out<'a> {
        #[serde(flatten)]
        rest: serde_json::Map<String, Value>,
        tasks: Vec<Slot<'a>>,
    }
    let Value::Object(mut rest) = serde_json::to_value(state).map_err(|_| storage())? else {
        return Err(storage());
    };
    rest.remove("tasks");
    let mut slots: Vec<(u64, Slot)> = state
        .tasks
        .iter()
        .map(|task| (task.id, Slot::Read(task)))
        .collect();
    for unread in &state.unread {
        let raw =
            serde_json::value::RawValue::from_string(unread.json.clone()).map_err(|_| storage())?;
        slots.push((unread.id.unwrap_or(u64::MAX), Slot::Unread(raw)));
    }
    slots.sort_by_key(|(id, _)| *id);
    let tasks = slots.into_iter().map(|(_, slot)| slot).collect();
    serde_json::to_vec(&Out { rest, tasks }).map_err(|_| storage())
}

/// What a stored state is to this build.
enum Stored {
    State(Box<State>),
    /// Written by a newer build, with this `schema`.
    Newer(u64),
}

/// A receipt's request name for the journal, only if it is a plain one (up
/// to 32 lower-case letters and `_`): nothing of the request's words can
/// reach the journal.
fn receipt_op(receipt: &Value) -> &str {
    receipt["request"]["op"]
        .as_str()
        .filter(|op| {
            !op.is_empty()
                && op.len() <= 32
                && op.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        })
        .unwrap_or("unknown")
}

/// A stored state, read one release forward: a `schema` newer than
/// [`SCHEMA`] is [`Stored::Newer`]; fields this build does not know are
/// passed over; and the last receipt, which keeps the last request itself,
/// is dropped when it is one this build cannot read (a `told` before
/// #1425), since it only answers a retry of that very request.
fn read_state(bytes: &[u8]) -> Result<Stored, Error> {
    // Only `schema`, read strictly from the bytes: a duplicate `schema` is
    // refused, every other field passed over here.
    #[derive(Deserialize)]
    struct Schema {
        #[serde(default)]
        schema: Option<u64>,
    }
    let Schema { schema } = serde_json::from_slice(bytes).map_err(|_| storage())?;
    if let Some(schema) = schema.filter(|schema| *schema > u64::from(SCHEMA)) {
        return Ok(Stored::Newer(schema));
    }
    // The state from the bytes themselves, never through a `Value`, which
    // would keep the last of two duplicate keys where the bytes are refused
    // (my #1512; Second's #1562 reads its store this way).
    let mut state: State = serde_json::from_slice(bytes).map_err(|_| storage())?;
    // A task this build can't read (a newer build's value or field with no
    // `schema` bump) never stops the part: it is passed over with a line and
    // kept in the store as it is (#1680). Only its `id` reaches the journal.
    #[derive(Deserialize)]
    struct Rows<'a> {
        #[serde(borrow)]
        tasks: Vec<&'a serde_json::value::RawValue>,
    }
    let Rows { tasks } = serde_json::from_slice(bytes).map_err(|_| storage())?;
    for task in tasks {
        if serde_json::from_str::<Task>(task.get()).is_ok() {
            continue;
        }
        let id = serde_json::from_str::<Value>(task.get())
            .ok()
            .and_then(|task| task["id"].as_u64());
        eprintln!(
            "tasks: stored task {} is not one this build reads; it is kept in the store as it is, for the build that wrote it, and this build leaves it alone",
            id.map_or("without an id".to_owned(), |id| id.to_string())
        );
        state.unread.push(Unread {
            id,
            json: task.get().to_owned(),
        });
    }
    Ok(Stored::State(Box::new(state)))
}

/// The last receipt as stored, or none when this build cannot read it: taken
/// as its own JSON text, then read strictly as a [`Receipt`] (a field written
/// twice in it is not read, as in the state), and dropped with one line
/// naming its `op` only ([`receipt_op`]).
fn receipt_or_none<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Receipt>, D::Error> {
    let Some(raw) = Option::<Box<serde_json::value::RawValue>>::deserialize(deserializer)? else {
        return Ok(None);
    };
    Ok(match serde_json::from_str::<Receipt>(raw.get()) {
        Ok(read) => Some(read),
        Err(_) => {
            // The name only, read leniently: it is never acted on.
            let receipt: Value = serde_json::from_str(raw.get()).unwrap_or(Value::Null);
            eprintln!(
                "tasks: the last receipt is not one this build reads (op {}); dropped",
                receipt_op(&receipt)
            );
            None
        }
    })
}

fn token(value: &str, max: usize) -> bool {
    !value.is_empty()
        && value.len() <= max
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}
fn hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn request_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.:".contains(&b))
}
fn code(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}
fn agent_id(value: &str) -> bool {
    crate::harness::agent_id(value)
}
fn creation_id(value: &str) -> bool {
    (16..=96).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
fn speech_text(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= MAX_SPEECH_BYTES
        && !value
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
}
fn valid_observation(value: &Observation) -> bool {
    agent_id(&value.agent_id)
        && matches!(
            value.state.as_str(),
            "working"
                | "idle"
                | "needs-input"
                | "stopped"
                | "offline"
                | "unknown"
                | "installing"
                | "starting"
                | "failed"
        )
        && value.answer.len() <= MAX_ANSWER_BYTES
        && value.ask.as_ref().is_none_or(|v| v.len() <= MAX_ASK_BYTES)
}
/// Whether an agent has finished with what it was given, or stopped to
/// ask: what the person would want to hear about. An idle agent with no
/// answer has not begun.
fn settled(value: &Observation) -> bool {
    match value.state.as_str() {
        "idle" => !value.answer.trim().is_empty(),
        "needs-input" | "stopped" | "failed" => true,
        _ => false,
    }
}
/// What `show` reads of an agent that has not begun: idle, nothing asked,
/// no answer and no tool used.
fn unbegun(value: &Observation) -> bool {
    value.state == "idle"
        && value.ask.is_none()
        && value.answer.trim().is_empty()
        && value.tools == 0
}

/// `observation` of `task` read at `now`, as a failure when its agent has
/// never begun it (#6577, #560 for every engine): handed over and accepted
/// [`begin_within`] ago or more in this boot, and every read since, this
/// one too, [`unbegun`]. It is then settled, told plainly that it stopped
/// without finishing, never tried again or moved to another engine (the
/// lead's rule), and on the lamp its empty harness closed ([`close_due`]).
/// Anything asked, answered or used, an earlier boot, or the person's own
/// session (joined) leaves it as it was read.
/// An agent idle with its answer while background commands it started
/// still run (#5689, [`crate::harness::BACKGROUND_STATE`]) is read as
/// `working` for [`BACKGROUND_HOLD_MS`] from the first such read in a row
/// in this boot, then as `idle`, so its answer is kept and told as any.
/// With when that first read was ([`Task::background_since`]), none for
/// any other read.
fn background_held(
    task: &Task,
    mut observation: Observation,
    now: &Clock,
) -> (Observation, Option<Clock>) {
    if observation.state != crate::harness::BACKGROUND_STATE {
        return (observation, None);
    }
    let since = task
        .background_since
        .clone()
        .filter(|since| since.boot_id == now.boot_id)
        .unwrap_or_else(|| now.clone());
    let held = now.monotonic_ms.saturating_sub(since.monotonic_ms) <= BACKGROUND_HOLD_MS;
    observation.state = if held { "working" } else { "idle" }.into();
    (observation, Some(since))
}

fn never_began(task: &Task, observation: Observation, now: &Clock) -> Observation {
    let bound = begin_within(task);
    let waited = task.dispatch.finished.as_ref().is_some_and(|accepted| {
        accepted.boot_id == now.boot_id
            && now.monotonic_ms.saturating_sub(accepted.monotonic_ms) >= bound
    });
    if task.dispatch.state != DispatchState::Accepted
        || task.dispatch.joined.is_some()
        || task.dispatch.joined_on.is_some()
        || !waited
        || !unbegun(&observation)
        || !task.observations.iter().all(|kept| unbegun(&kept.data))
    {
        return observation;
    }
    eprintln!(
        "tasks: task {}: its agent ({}) still idle with nothing asked {} s after it was handed over: never begun, told as stopped",
        task.id,
        task.launch.target.engine.argument(),
        bound / 1000
    );
    Observation {
        state: "failed".into(),
        ..observation
    }
}

/// How long `task`'s agent may stay [`unbegun`] after it was accepted
/// ([`never_began`]): the lamp's own OpenClaw [`OPENCLAW_BEGIN_WITHIN_MS`];
/// any other agent (Hermes, and a computer's Claude Code, Codex, OpenCode,
/// Devin, ...) [`START_WINDOW_MS`], reused as a generous bound: no first
/// prompt after acceptance was measured for them, and 15 minutes is how
/// long a timed-out start is looked for (`new` landed 6 and 9 minutes late
/// on lamp-06c1, #8240).
fn begin_within(task: &Task) -> u64 {
    if task.target_alias == crate::runtime::PAI_TARGET
        && task.launch.target.engine == EngineKind::Openclaw
    {
        OPENCLAW_BEGIN_WITHIN_MS
    } else {
        START_WINDOW_MS
    }
}

/// A never-begun task's kept reading ([`never_began`]): failed, with nothing
/// asked, answered or used.
fn never_began_kept(value: &Observation) -> bool {
    value.state == "failed"
        && value.ask.is_none()
        && value.answer.trim().is_empty()
        && value.tools == 0
}

/// Whether this lamp should close the harness it started for `task` now
/// (#1390): a task this version made, whose newest answer was kept from an
/// agent `idle` with an answer, and told: its claimed telling played, or
/// is not known to have, or the voice told it in its own words
/// ([`Request::Told`]). On the lamp's own agent, told or not
/// ([`closes_untold`], #6530). Harness's `ask` is what the agent was last asked,
/// the lamp's own task text, so it says nothing here. One that waits for
/// the person (`needs-input`) is left to them: Harness would refuse it
/// anyway. The close itself first reads the agent again, and closes only if
/// it is still idle on that turn. A close that failed is tried again after
/// [`CLOSE_RETRY_MS`], [`CLOSE_TRIES`] times in all; a refused, left or done
/// one never.
fn close_due(task: &Task, now: &Clock) -> bool {
    if !task.closable
        || task.dispatch.state != DispatchState::Accepted
        || task.dispatch.agent_id.is_none()
    {
        return false;
    }
    match &task.close {
        None => {}
        Some(close) if close.state == CloseState::Failed && close.tries < CLOSE_TRIES => {
            let last = close.finished.as_ref().unwrap_or(&close.attempted);
            if last.boot_id == now.boot_id
                && now.monotonic_ms.saturating_sub(last.monotonic_ms) < CLOSE_RETRY_MS
            {
                return false;
            }
        }
        Some(_) => return false,
    }
    let (Some(first), Some(newest)) = (task.observations.first(), task.observations.last()) else {
        return false;
    };
    // The told turn must still be the lamp's own task: the same asked text
    // as its first kept answer. A newer one asked by the person at the
    // computer ("Now make it longer.") is theirs, kept and told or not.
    newest.data.ask == first.data.ask
        && ((newest.data.state == "idle" && settled(&newest.data))
            || (task.target_alias == crate::runtime::PAI_TARGET && never_began_kept(&newest.data)))
        && (closes_untold(task, now)
            || match &newest.speech {
                // A playout under way is not told yet.
                Some(speech) => speech.state != SpeechState::Claimed,
                None => newest.told.is_some(),
            })
}

/// A close that failed only because the agent still runs background
/// commands (#5689): `observe_background_commands` from the read before
/// it, or `close_background_commands` from Harness's refusal.
pub(crate) fn background_code(code: &str) -> bool {
    code.strip_prefix("observe_") == Some(crate::harness::BACKGROUND_COMMANDS)
        || code == crate::harness::CLOSE_BACKGROUND_COMMANDS
}

/// Whether a close's result is a try not counted against [`CLOSE_TRIES`]
/// (#5689): background commands still running, while the newest kept
/// observation is in this boot and at most [`WATCH_AT_MOST_MS`] old.
fn close_uncounted(task: &Task, result: &Result<Closed, String>, now: &Clock) -> bool {
    matches!(result, Err(code) if background_code(code))
        && task.observations.last().is_some_and(|newest| {
            newest.observed.boot_id == now.boot_id
                && now
                    .monotonic_ms
                    .saturating_sub(newest.observed.monotonic_ms)
                    <= WATCH_AT_MOST_MS
        })
}

/// Whether `task`'s harness is closed though its answer is not told yet
/// (#6530): one on the lamp's own agent ([`crate::runtime::PAI_TARGET`],
/// not joined on a computer) whose newest answer was kept at least
/// [`UNTOLD_CLOSE_MS`] ago (or in an earlier boot). Told sooner, it is
/// closed then, as any other. On 52e6 a Hermes chat stayed seven minutes
/// after a ten-second turn whose news was cut short, so never told. The
/// wait keeps the person's follow-up ("now add apples to that") joining
/// the same session meanwhile (Twelve's read on #6536). The news is the
/// kept answer's, told by the voice from the store, so the close cannot
/// cut it. A computer's harness still waits for its telling: the person
/// may be at that screen. A kit program's task (`no_news`, #9461's HOLD)
/// is never told by the voice, so it is closed as soon as it is done.
fn closes_untold(task: &Task, now: &Clock) -> bool {
    task.dispatch.joined_on.is_none()
        && task.target_alias == crate::runtime::PAI_TARGET
        && task.observations.last().is_some_and(|newest| {
            task.no_news
                || newest.observed.boot_id != now.boot_id
                || now
                    .monotonic_ms
                    .saturating_sub(newest.observed.monotonic_ms)
                    >= UNTOLD_CLOSE_MS
        })
}

/// Whether a task is over, so that it may give way to a new one when the
/// store is full: it was never sent (it expired, was cancelled or was not
/// sent), or its agent has finished, stopped or failed. A question waiting
/// for the person, and a hand-over whose outcome is not known, are not over.
/// On lamp-4ace on 2026-10-15 the sixteenth task filled the store, and with
/// nothing ever giving way the lamp could hand nothing over again.
fn spent(task: &Task) -> bool {
    match task.dispatch.state {
        DispatchState::Invalidated | DispatchState::Cancelled | DispatchState::NotSent => true,
        DispatchState::Accepted => task
            .observations
            .last()
            .is_some_and(|seen| settled(&seen.data) && seen.data.state != "needs-input"),
        _ => false,
    }
}
/// Whether an earlier task may give its session to a follow-up the router
/// typed into it ([`LaunchOutcome::Joined`]): spent, and no close of it under
/// way, which could end the session the follow-up is in.
fn handed_on(task: &Task) -> bool {
    spent(task)
        && !task
            .close
            .as_ref()
            .is_some_and(|close| close.state == CloseState::Attempting)
}
/// Whether `task` gave its session on to a later one while its answer was
/// untold ([`CloseState::HandedOn`], #7600).
/// The end of a queued task's life ([`QUEUED_MS`] from its prepare); a
/// prepared one's is its `expires_monotonic_ms` ([`CONFIRM_MS`]).
fn queued_until(task: &Task) -> u64 {
    task.created.monotonic_ms.saturating_add(QUEUED_MS)
}
/// Whether `task`, prepared or queued, is past its life at `now`.
fn expired(task: &Task, now: &Clock) -> bool {
    match task.dispatch.state {
        DispatchState::Prepared => now.monotonic_ms >= task.expires_monotonic_ms,
        DispatchState::Queued => now.monotonic_ms >= queued_until(task),
        _ => false,
    }
}
/// Whether a read of `job` that failed with `failure` found its run gone:
/// Harness has no such agent ([`HARNESS_GONE`]), or, on the lamp's direct
/// path, its run is not there ([`RUN_GONE`]). A computer's agent read
/// `observe_failed` (offline, a timeout) is not gone (#8666's P2).
fn run_gone(job: &ObservationJob, failure: &str) -> bool {
    failure == HARNESS_GONE
        || failure == RUN_GONE
            && crate::direct::lamp_path(job.engine.argument(), &job.machine_id, &job.agent_id)
}
/// Whether one more read finding `task`'s run gone ends it
/// ([`GONE_READS`] in a row, the first [`GONE_AFTER_MS`] ago or in an
/// earlier boot). Never a task already settled (an answer, a question, a
/// stop or a failure kept, told or not): its run gone after it finished is
/// no news, and ending it would tell it again (lamp-ee17 task 91, read
/// again by the follow after a restart, its "Vienna." told twice).
fn gone_past_bound(task: &Task, now: &Clock) -> bool {
    !task.observations.iter().any(|o| settled(&o.data))
        && task.gone.as_ref().is_some_and(|gone| {
            gone.reads.saturating_add(1) >= GONE_READS
                && (gone.since.boot_id != now.boot_id
                    || now.monotonic_ms.saturating_sub(gone.since.monotonic_ms) >= GONE_AFTER_MS)
        })
}
fn given_on(task: &Task) -> bool {
    task.close
        .as_ref()
        .is_some_and(|close| close.state == CloseState::HandedOn)
}
/// Whether an earlier task giving its session to a joining one is kept for
/// the voice (#7600 with the one session only): its newest kept answer
/// is an idle one with words, kept in this boot at most
/// [`WATCH_AT_MOST_MS`] ago, and untold, as [`Engine::launch_told`] reads
/// told: no telling claimed or the claimed one still playing, and not told
/// in the voice's own words. The voice lists only an answer kept in this
/// boot (pai-voice `newest_settled`), so one from an earlier boot goes.
fn untold_on_join(task: &Task, now: &Clock) -> bool {
    task.observations.last().is_some_and(|newest| {
        newest.data.state == "idle"
            && settled(&newest.data)
            && newest.told.is_none()
            && newest
                .speech
                .as_ref()
                .is_none_or(|speech| speech.state == SpeechState::Claimed)
            && newest.observed.boot_id == now.boot_id
            && now
                .monotonic_ms
                .saturating_sub(newest.observed.monotonic_ms)
                <= WATCH_AT_MOST_MS
    })
}
fn digest(value: &impl Serialize) -> String {
    let bytes = serde_json::to_vec(value).expect("owned serializable data");
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub fn text_digest(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn task_label(store_id: &str, id: u64) -> String {
    format!("lamp-{}", &digest(&(store_id, id))[..32])
}

impl State {
    /// The `schema` this state is written with: the lowest that reads every
    /// task in it: 8 with a task given on untold (#7600), 7 with an OpenClaw task, 6 with a task joined on another
    /// machine, 5 with a task whose launch names a session, 4 with a
    /// Hermes task, 3 with a Devin Cloud one, 2 with a Devin one, else
    /// [`OLDEST_SCHEMA`].
    fn schema_needed(&self) -> u32 {
        self.tasks
            .iter()
            .map(|task| {
                if task
                    .dispatch
                    .attempted
                    .as_ref()
                    .is_some_and(|a| a.monotonic_ms >= task.expires_monotonic_ms)
                {
                    return 9;
                }
                if given_on(task) {
                    return 8;
                }
                if task.launch.target.engine == EngineKind::Openclaw {
                    return 7;
                }
                if task.dispatch.joined_on.is_some() {
                    return 6;
                }
                if task.launch.session.is_some() {
                    return 5;
                }
                match task.launch.target.engine {
                    EngineKind::Hermes => 4,
                    EngineKind::DevinCloud => 3,
                    EngineKind::Devin => 2,
                    _ => OLDEST_SCHEMA,
                }
            })
            .max()
            .unwrap_or(OLDEST_SCHEMA)
    }
    /// A state read may carry a `schema` above the one it needs (its Devin
    /// tasks since dropped), never one below: a schema-1 state naming Devin
    /// is refused.
    fn check(&self) -> Result<(), Error> {
        let fail = storage;
        if !(self.schema_needed()..=SCHEMA).contains(&self.schema)
            || !hex(&self.store_id, 32)
            || !hex(&self.session_id, 32)
            || self.tasks.len() + self.unread.len() > MAX_TASKS
            || self.next_task_id == 0
            || self.next_read_id == 0
            || self.next_observation_id == 0
            || self.next_claim_id == 0
            || !self.saved_at.check(self)
            || self.saved_at.session_id != self.session_id
            || self.saved_at.revision != self.revision
        {
            return Err(fail());
        }
        let mut prior_task = 0;
        let mut observations = std::collections::BTreeSet::new();
        let mut claims = std::collections::BTreeSet::new();
        let mut reads = std::collections::BTreeSet::new();
        let mut prepare_ids = std::collections::BTreeSet::new();
        let mut agent_ids = std::collections::BTreeSet::new();
        let mut creation_ids = std::collections::BTreeSet::new();
        let mut active = 0;
        for task in &self.tasks {
            if task.id <= prior_task
                || task.id >= self.next_task_id
                || !token(&task.target_alias, 64)
                || task.launch.validate().is_err()
                || task.launch.prompt.len() > MAX_PROMPT_BYTES
                || task.launch.name != task_label(&self.store_id, task.id)
                || task.prepared_digest
                    != digest(&(&self.store_id, task.id, &task.target_alias, &task.launch))
                || !request_id(&task.prepare_request_id)
                || !prepare_ids.insert(&task.prepare_request_id)
                || !task.created.check(self)
                || !task.updated.check(self)
                || !task.updated.follows(&task.created)
                || task.created.monotonic_ms.checked_add(CONFIRM_MS)
                    != Some(task.expires_monotonic_ms)
                || task.observations.len() > MAX_OBSERVATIONS
                || task
                    .gone
                    .as_ref()
                    .is_some_and(|gone| gone.reads == 0 || !gone.since.check(self))
            {
                return Err(fail());
            }
            prior_task = task.id;
            let d = &task.dispatch;
            // One task an agent, besides those that gave it on untold
            // (#7600): kept only for the voice.
            if d.agent_id
                .as_ref()
                .is_some_and(|id| !given_on(task) && !agent_ids.insert(id))
                || d.creation_id
                    .as_ref()
                    .is_some_and(|id| !creation_ids.insert(id))
            {
                return Err(fail());
            }
            let confirmed = d.confirmed.as_ref().is_some_and(|a| {
                a.check(self)
                    && a.follows(&task.created)
                    && a.session_id == task.created.session_id
                    && a.boot_id == task.created.boot_id
                    && a.monotonic_ms < task.expires_monotonic_ms
                    && task.updated.follows(a)
            });
            let attempted = d.attempted.as_ref().is_some_and(|a| {
                a.check(self)
                    && d.confirmed.as_ref().is_some_and(|b| {
                        a.follows(b) && a.session_id == b.session_id && a.boot_id == b.boot_id
                    })
                    && a.monotonic_ms < queued_until(task)
                    && task.updated.follows(a)
            });
            let finished = d.finished.as_ref().is_some_and(|a| {
                a.check(self)
                    && a.follows(
                        d.attempted
                            .as_ref()
                            .or(d.confirmed.as_ref())
                            .unwrap_or(&task.created),
                    )
                    && task.updated.follows(a)
            });
            let base = d.agent_id.is_none() && d.creation_id.is_none() && d.code.is_none();
            let valid = match d.state {
                DispatchState::Prepared => {
                    d.confirmed.is_none()
                        && d.attempted.is_none()
                        && d.finished.is_none()
                        && base
                        && task.created.session_id == self.session_id
                }
                DispatchState::Queued => {
                    confirmed
                        && d.attempted.is_none()
                        && d.finished.is_none()
                        && base
                        && task.created.session_id == self.session_id
                }
                DispatchState::Attempting => {
                    active += 1;
                    confirmed
                        && attempted
                        && d.finished.is_none()
                        && base
                        && task.created.session_id == self.session_id
                }
                DispatchState::Accepted => {
                    confirmed
                        && attempted
                        && finished
                        && d.agent_id.as_deref().is_some_and(agent_id)
                        && d.creation_id.is_none()
                        && d.code.is_none()
                }
                DispatchState::Pending => {
                    confirmed
                        && attempted
                        && finished
                        && d.creation_id.as_deref().is_some_and(creation_id)
                        && d.agent_id.is_none()
                        && d.code.is_none()
                }
                DispatchState::NotSent | DispatchState::Uncertain => {
                    confirmed
                        && attempted
                        && finished
                        && d.agent_id.is_none()
                        && d.creation_id.is_none()
                        && d.code.as_deref().is_some_and(code)
                }
                DispatchState::Cancelled => {
                    (d.confirmed.is_none() || confirmed)
                        && d.attempted.is_none()
                        && finished
                        && base
                }
                DispatchState::Invalidated => {
                    (d.confirmed.is_none() || confirmed)
                        && d.attempted.is_none()
                        && finished
                        && d.agent_id.is_none()
                        && d.creation_id.is_none()
                        && matches!(d.code.as_deref(), Some("restart" | "expired"))
                }
            };
            if !valid {
                return Err(fail());
            }
            let mut prior_observation = 0;
            for observed in &task.observations {
                if d.state != DispatchState::Accepted
                    || d.agent_id.as_ref() != Some(&observed.data.agent_id)
                    || !valid_observation(&observed.data)
                    || observed.digest != digest(&observed.data)
                    || observed.id <= prior_observation
                    || observed.id >= self.next_observation_id
                    || !observations.insert(observed.id)
                    || !observed.observed.check(self)
                    || !observed.last_seen.check(self)
                    || !observed
                        .observed
                        .follows(d.finished.as_ref().ok_or_else(fail)?)
                    || !observed.last_seen.follows(&observed.observed)
                    || !task.updated.follows(&observed.last_seen)
                    || observed.seen_count == 0
                {
                    return Err(fail());
                }
                prior_observation = observed.id;
                if task
                    .observations
                    .iter()
                    .filter(|o| o.digest == observed.digest)
                    .count()
                    != 1
                {
                    return Err(fail());
                }
                if let Some(speech) = &observed.speech {
                    if speech.claim_id == 0
                        || speech.claim_id >= self.next_claim_id
                        || !claims.insert(speech.claim_id)
                        || !speech_text(&speech.text)
                        || speech.text_digest != text_digest(&speech.text)
                        || !speech.claimed.check(self)
                        || !speech.claimed.follows(&observed.observed)
                        || speech.claimed.boot_id != observed.observed.boot_id
                        || speech.claimed.session_id != observed.observed.session_id
                        || speech.claimed.monotonic_ms - observed.observed.monotonic_ms
                            >= SPEECH_AGE_MS
                        || !task.updated.follows(&speech.claimed)
                    {
                        return Err(fail());
                    }
                    match speech.state {
                        SpeechState::Claimed
                            if speech.finished.is_none()
                                && speech.claimed.session_id == self.session_id => {}
                        SpeechState::Spoken | SpeechState::Uncertain
                            if speech.finished.as_ref().is_some_and(|a| {
                                a.check(self)
                                    && a.follows(&speech.claimed)
                                    && task.updated.follows(a)
                                    && (speech.state != SpeechState::Spoken
                                        || a.session_id == speech.claimed.session_id
                                            && a.boot_id == speech.claimed.boot_id)
                            }) => {}
                        _ => return Err(fail()),
                    }
                }
                if observed.told.as_ref().is_some_and(|told| {
                    !told.check(self)
                        || !told.follows(&observed.observed)
                        || !task.updated.follows(told)
                }) {
                    return Err(fail());
                }
            }
            if let Some(read) = &task.read {
                if d.state != DispatchState::Accepted
                    || read.request_id == 0
                    || read.request_id >= self.next_read_id
                    || !reads.insert(read.request_id)
                    || !read.requested.check(self)
                    || !read
                        .requested
                        .follows(d.finished.as_ref().ok_or_else(fail)?)
                    || !task.updated.follows(&read.requested)
                {
                    return Err(fail());
                }
                let started = read.started.as_ref().is_some_and(|a| {
                    a.check(self)
                        && a.follows(&read.requested)
                        && a.session_id == read.requested.session_id
                        && a.boot_id == read.requested.boot_id
                        && task.updated.follows(a)
                });
                let finished = read.finished.as_ref().is_some_and(|a| {
                    a.check(self)
                        && a.follows(read.started.as_ref().unwrap_or(&read.requested))
                        && task.updated.follows(a)
                });
                let valid = match read.state {
                    ReadState::Requested => {
                        read.started.is_none()
                            && read.finished.is_none()
                            && read.observation_id.is_none()
                            && read.code.is_none()
                            && read.requested.session_id == self.session_id
                    }
                    ReadState::Attempting => {
                        active += 1;
                        started
                            && read.finished.is_none()
                            && read.observation_id.is_none()
                            && read.code.is_none()
                            && read.requested.session_id == self.session_id
                    }
                    ReadState::Finished => {
                        started
                            && finished
                            && read.code.is_none()
                            && task
                                .observations
                                .iter()
                                .any(|o| Some(o.id) == read.observation_id)
                    }
                    ReadState::Failed => {
                        (read.started.is_none() || started)
                            && finished
                            && read.observation_id.is_none()
                            && read.code.as_deref().is_some_and(code)
                    }
                };
                if !valid {
                    return Err(fail());
                }
            }
        }
        if active > 1 {
            return Err(fail());
        }
        if let Some(receipt) = &self.last_receipt {
            let guard = receipt.request.guard().ok_or_else(fail)?;
            if guard.store_id != self.store_id
                || !request_id(&guard.request_id)
                || guard.revision.checked_add(1) != Some(receipt.at.revision)
                || !receipt.at.check(self)
                || receipt.response
                    != identity(
                        receipt_body(self, &receipt.request)?,
                        &self.store_id,
                        receipt.at.revision,
                    )
                || receipt
                    .request
                    .session_id()
                    .is_some_and(|s| s != receipt.at.session_id)
                || receipt_effect(self, &receipt.request)? != &receipt.at
            {
                return Err(fail());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchJob {
    pub task_id: u64,
    pub launch: Launch,
}
/// A start being checked (#8170, [`Engine::check_due`]): its launch, and
/// how long ago in this boot it ended, none in another.
/// `known`: every harness the store's other tasks have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckJob {
    pub task_id: u64,
    pub launch: Launch,
    pub ended_ago_ms: Option<u64>,
    pub known: Vec<String>,
}
/// How a start being checked settled ([`Engine::settle_start`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartSettled {
    /// Found by the lamp's own name for it: followed from now on, and
    /// closed once told, as any task the lamp started.
    Started { agent_id: String },
    /// Not listed by the bound.
    NotStarted,
    /// Not sure: neither taken.
    Unsure,
}
/// Whether a launch that timed out may be looked for (#8170): a new start
/// with its words given to `new` itself (`--task`), never a named session,
/// a cloud agent, Devin (its words typed after) or OpenClaw (its first
/// prompt proved apart), whose timed-out launches stay as they were.
fn checkable(launch: &Launch) -> bool {
    launch.session.is_none()
        && !launch.target.engine.cloud()
        && !launch.target.engine.typed_after()
        && launch.target.engine != EngineKind::Openclaw
}
/// Whether `task`'s start is being checked ([`START_CHECKING`]).
fn checking(task: &Task) -> bool {
    task.dispatch.state == DispatchState::Uncertain
        && task.dispatch.code.as_deref() == Some(START_CHECKING)
}
/// A task the watch looks at, as progress reads it (`serve --progress`):
/// accepted, nothing settled kept yet, and handed over less than a day ago
/// in this boot or in an earlier one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Watched {
    pub task_id: u64,
    pub machine_id: String,
    pub agent_id: String,
    /// Who has it, as the task's target names it (`claude`, `codex`).
    pub engine: String,
    /// How long ago it was handed over, if that was in this boot.
    pub accepted_ago_ms: Option<u64>,
    /// Its store's id (empty where no store names it): a store made again
    /// counts its tasks from 1 again (the Reviewer's P2 on #9130).
    pub store_id: String,
}

/// A task whose agent settled ([`Engine::settled_within`]), as the watch's
/// own read found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settled {
    pub task_id: u64,
    /// Who had it, as the task's target names it (`claude`, `codex`).
    pub engine: String,
    /// As Harness wrote it: `idle`, `needs-input`, `stopped` or `failed`.
    pub state: String,
    /// How long ago that read found it settled, by this boot's clock.
    pub ago_ms: u64,
}

/// A task for "tasks now" ([`Engine::recent`], [`crate::now`]): watched, or
/// its agent settled in this boot. Typed state only; no word of the task's
/// or the agent's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    pub task_id: u64,
    /// Who has it, as the task's target names it (`claude`, `codex`).
    pub engine: String,
    /// The target's alias the task was handed to.
    pub target: String,
    /// Whether the watch looks at it now ([`Engine::watched`]).
    pub watched: bool,
    /// As Harness wrote it, when its newest answer is settled: `idle`,
    /// `needs-input`, `stopped` or `failed`.
    pub settled: Option<String>,
    /// How long ago that settled answer was first kept, by this boot's
    /// clock.
    pub settled_ago_ms: Option<u64>,
    /// Whether that answer was told: its telling played (or not known not
    /// to), or the voice told it in its own words.
    pub told: bool,
    /// How long ago it was told, when that was in this boot; else how long
    /// ago it settled, the earliest the telling can have been.
    pub told_ago_ms: Option<u64>,
    /// Why its settled answer ended it, when the lamp knows: the person
    /// stopped it ([`crate::direct::STOPPED_BY_PERSON`]).
    pub reason: Option<String>,
    /// Confirmed and waiting in the store's dispatch queue (a cold
    /// gateway's wait): not handed over yet, so no agent and no reading.
    /// "Tasks now" gives it as `"state":"queued"`, so the person's stop can
    /// find it (the Reviewer's P2 5 on #8996).
    pub queued: bool,
}

/// One harness to close ([`Engine::begin_close`]): closed only if a read just
/// before finds it idle on the very turn the lamp told, this answer to this
/// asked text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloseJob {
    pub task_id: u64,
    pub machine_id: String,
    pub agent_id: String,
    /// The task's engine ([`engine_of`]): a direct OpenClaw task is never
    /// read or closed through Harness (`crate::direct::lamp_path`).
    pub engine: EngineKind,
    pub answer: String,
    pub asked: Option<String>,
    /// Which try this is, from 1 to [`CLOSE_TRIES`], for the journal.
    pub tries: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObservationJob {
    pub task_id: u64,
    pub request_id: u64,
    /// The machine the agent was started on: Harness reads another
    /// machine's agent only when told which (`--machine`, since 0.4.2).
    pub machine_id: String,
    pub agent_id: String,
    /// The task's engine ([`engine_of`]): a direct OpenClaw task is read
    /// from its gateway run, never by Harness's `show`
    /// (`crate::direct::lamp_observe`).
    pub engine: EngineKind,
}

pub struct Engine<P: Persistence> {
    persistence: P,
    /// The name a newer build's store was set aside under as this opened.
    set_aside: Option<String>,
    /// The newest store kept aside that is still in the folder
    /// ([`Persistence::kept_aside`]), as last looked at.
    kept_aside: Option<String>,
    /// The task targets were written for a newer build, with this
    /// `version`: hand-overs are refused until they match this build
    /// (#1505).
    targets_newer: Option<u32>,
    /// No Harness program to hand over with (`serve --set-up-later`):
    /// every hand-over is refused, with why.
    no_harness: bool,
    targets: BTreeMap<String, Target>,
    /// The computers' own names, by alias (`targets.names.json`, #1676):
    /// a label told with the targets, never part of a task.
    names: BTreeMap<String, String>,
    /// What is known of each target's computer, by alias
    /// (`targets.engines.json`, `serve --engines-from-machines`, #5199):
    /// a `prepare` it refuses is refused at once. Empty without the
    /// switch, and then nothing is refused from it.
    readiness: BTreeMap<String, crate::readiness::Computer>,
    state: State,
    last_clock: Clock,
    failed: bool,
    /// Whether the newest hand-over in this run reached Harness: true when
    /// it was created or pending there, false when it was not sent or its
    /// fate is uncertain. None before the first (#830: with no internet
    /// every hand-over fails while the store itself is well).
    last_handover: Option<bool>,
    /// `serve --close-told` (#1390): only a task made while it is on is
    /// marked `closable`, so turning it on later closes no older task.
    close_told: bool,
    /// #7600: a task giving its session to a
    /// joining one is kept while its answer is untold ([`untold_on_join`]).
    keep_untold: bool,
    /// With the lamp looked at (#5978): while the
    /// lamp has no Hermes target yet (Hermes still installing), the
    /// targets answer says `"lamp":"installing"`.
    hermes_on_lamp: bool,
    /// Just after a start or a sign-in, before the first look at the
    /// targets has settled (`serve --set-up-later`: the targets file not
    /// read yet, or the machines not read yet): the targets answer says
    /// `"lamp":"starting"`, so a hand-over refused as no target is told the
    /// lamp is still getting ready, not that nothing is set up.
    starting: bool,
    /// The lamp's own engines, the default first, then the others in
    /// Harness's order (#6492, [`crate::runtime::lamp_order`]): a `prepare`
    /// naming an engine for the lamp runs on it only while it is here, and
    /// the targets answer lists them. Empty without the lamp.
    lamp_order: Vec<EngineKind>,
    /// The lamp's default engine (#6492, [`crate::runtime::lamp_default`]),
    /// while it is in [`Self::lamp_order`]: work for the lamp naming no
    /// engine runs on it, and the targets answer says it. None: the
    /// targets file's engine, only while the lamp has no engine of its own
    /// (#7019: [`crate::runtime::lamp_default`] is the build's order's
    /// first before a look, never the file's), or while the app's choice is
    /// an engine outside the switched-on order, which can't be checked
    /// before a look, except a direct engine
    /// ([`crate::runtime::LampSide::direct`]) whose wrapper is here, which
    /// is checked without a look.
    lamp_default: Option<EngineKind>,
    /// The person's default agent on a paired computer (#8697,
    /// [`crate::runtime::REMOTE_DEFAULT_FILE`]): kept apart from the lamp's
    /// own default engine, which it never changes. The targets answer says
    /// it, and the voice hands a plain ask there through Harness.
    remote_default: Option<RemoteDefault>,
}

/// An agent on a computer paired through Harness that the person made the
/// lamp's default for work (#8697): the computer's alias among the targets
/// and the engine there. The lamp's own default engine is untouched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteDefault {
    pub computer: String,
    pub agent: EngineKind,
}

/// A remote default refused (#8697): the computer is the lamp itself or
/// not among the targets.
pub const COMPUTER_UNKNOWN: &str = "computer_unknown";
/// A remote default refused (#8697): the agent named is not one that
/// computer is known to have now (its own engine or its engines look's).
pub const AGENT_NOT_THERE: &str = "agent_not_there";

impl<P: Persistence> Engine<P> {
    /// The person's default agent on a computer (#8697), as kept: set at
    /// start from its file and after each change by voice.
    pub fn set_remote_default(&mut self, remote: Option<RemoteDefault>) {
        self.remote_default = remote;
    }

    /// The person's default agent on a computer now (#8697).
    pub fn remote_default(&self) -> Option<&RemoteDefault> {
        self.remote_default.as_ref()
    }

    /// `agent` (any name Harness gives an engine) on `computer` as a remote
    /// default (#8697), when that computer is one of the targets other than
    /// the lamp's own and is known to have it now: its own engine, or one
    /// of its agents ([`Self::computer_agents`]; offline still counts, so a
    /// computer asleep can be chosen). Else refused, with why.
    pub fn remote_default_for(&self, computer: &str, agent: &str) -> Result<RemoteDefault, Error> {
        let computer = computer.trim();
        let target = self
            .targets
            .get(computer)
            .filter(|_| computer != crate::runtime::PAI_TARGET)
            .ok_or_else(|| {
                err(
                    COMPUTER_UNKNOWN,
                    "That computer is not one paired with the lamp through Harness.",
                )
            })?;
        let agent = crate::runtime::engine_named(&agent.trim().to_ascii_lowercase())
            .filter(|engine| {
                *engine == target.engine || self.computer_agents(computer).contains(engine)
            })
            .ok_or_else(|| {
                err(
                    AGENT_NOT_THERE,
                    "That agent is not known on that computer now.",
                )
            })?;
        Ok(RemoteDefault {
            computer: computer.to_owned(),
            agent,
        })
    }

    /// The lamp's own engines now and its default (#6492), set by the part
    /// before each request: the default is kept only while it is in the
    /// order.
    pub fn set_lamp_engines(&mut self, order: Vec<EngineKind>, default: Option<EngineKind>) {
        self.lamp_default = default.filter(|engine| order.contains(engine));
        self.lamp_order = order;
    }

    /// The engine the lamp's own target runs all its work on, named engine
    /// or none (#6492; one agent per lamp): the lamp's default, unless its machine is known not to have it,
    /// else the targets file's.
    fn lamp_engine(&self, alias: &str, target: &Target) -> EngineKind {
        if alias != crate::runtime::PAI_TARGET {
            return target.engine;
        }
        self.lamp_default
            .filter(|engine| {
                !self
                    .readiness
                    .get(alias)
                    .is_some_and(|known| known.missing(*engine))
            })
            .unwrap_or(target.engine)
    }

    /// The agents `alias`'s computer is known to have now, in Harness's
    /// order (`serve --engines-from-machines`, #5199): installed there and
    /// not known signed out, Hermes and OpenClaw among them as any other
    /// (offline is said apart, as the computer's `status`, and refused at
    /// the prepare as before). None for the lamp's own target or a
    /// computer nothing is known of. Only a `prepare` naming one of them
    /// runs it there; the target's own engine is unchanged.
    fn computer_agents(&self, alias: &str) -> Vec<EngineKind> {
        if alias == crate::runtime::PAI_TARGET {
            return Vec::new();
        }
        self.readiness
            .get(alias)
            .map(|known| {
                known
                    .installed_in_order()
                    .iter()
                    .filter_map(|name| crate::runtime::engine_named(name))
                    .filter(|engine| {
                        !engine.cloud()
                            && known
                                .refusal(*engine)
                                .is_none_or(|(code, _)| code == crate::readiness::COMPUTER_OFFLINE)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Whether the lamp's own Hermes may become a target (#5978).
    pub fn hermes_on_lamp(&mut self, on: bool) {
        self.hermes_on_lamp = on;
    }

    /// Whether the first look at the targets is still to settle
    /// ([`Self::starting`]): set at a start with `serve --set-up-later`,
    /// cleared once that look has settled.
    pub fn starting(&mut self, starting: bool) {
        self.starting = starting;
    }

    /// Whether tasks made from now on are closed once told
    /// (`serve --close-told`).
    pub fn close_told(&mut self, on: bool) {
        self.close_told = on;
    }

    /// Whether a task giving its session to a joining one is kept while its
    /// answer is untold (#7600).
    pub fn keep_untold(&mut self, on: bool) {
        self.keep_untold = on;
    }

    /// The targets hand-overs use now (#5978: the machines a named
    /// session is looked for on, [`crate::harness::SessionMachines`]).
    pub fn targets(&self) -> &BTreeMap<String, Target> {
        &self.targets
    }

    pub fn open(
        mut persistence: P,
        targets: BTreeMap<String, Target>,
        new_store_id: &str,
        session_id: &str,
        now: &Clock,
    ) -> Result<Self, Error> {
        now.check()?;
        if !hex(session_id, 32) || !valid_targets(&targets) {
            return Err(err(
                "configuration",
                "Task targets or service identity are invalid.",
            ));
        }
        let bytes = persistence.load().map_err(|_| storage())?;
        let mut set_aside = None;
        let stored = match bytes {
            Some(bytes) if bytes.is_empty() || bytes.len() > MAX_STATE_BYTES => {
                return Err(storage());
            }
            Some(bytes) => match read_state(&bytes)? {
                Stored::State(state) => Some(*state),
                // A newer build's store is kept as it is, never destroyed,
                // and this build starts with an empty one (#1505).
                Stored::Newer(schema) => {
                    let since = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |since| since.as_secs());
                    let kept = persistence
                        .set_aside(&format!("newer-{schema}-{since}"))
                        .map_err(|_| storage())?;
                    eprintln!(
                        "tasks: storage was written by a newer build (schema {schema}, this build reads {SCHEMA}); it is set aside as {kept}, and this build starts with an empty store"
                    );
                    set_aside = Some(kept);
                    None
                }
            },
            None => None,
        };
        let existing = stored.is_some();
        let mut state = if let Some(state) = stored {
            state
        } else {
            if !hex(new_store_id, 32) {
                return Err(err(
                    "configuration",
                    "A fresh random store identity is required.",
                ));
            }
            State {
                schema: OLDEST_SCHEMA,
                store_id: new_store_id.into(),
                session_id: session_id.into(),
                revision: 0,
                next_task_id: 1,
                next_read_id: 1,
                next_observation_id: 1,
                next_claim_id: 1,
                saved_at: Audit {
                    boot_id: now.boot_id.clone(),
                    session_id: session_id.into(),
                    monotonic_ms: now.monotonic_ms,
                    revision: 0,
                },
                tasks: Vec::new(),
                unread: Vec::new(),
                last_receipt: None,
            }
        };
        // A receipt this build reads but whose reply it would write
        // otherwise (a field a later release added to a reply) does not
        // hold; it only answers an exact retry, which a restart refuses
        // anyway, so it is dropped, never the store (the reviewer on #1512).
        if existing && state.check().is_err() && state.last_receipt.is_some() {
            let receipt = state.last_receipt.take();
            state.check()?;
            eprintln!(
                "tasks: the last receipt is not one this build reads (op {}); dropped",
                receipt
                    .as_ref()
                    .and_then(|receipt| serde_json::to_value(receipt).ok())
                    .as_ref()
                    .map_or("unknown", receipt_op)
            );
        }
        state.check()?;
        if existing {
            if state.session_id == session_id
                || state.saved_at.boot_id == now.boot_id
                    && state.saved_at.monotonic_ms > now.monotonic_ms
            {
                return Err(err(
                    "clock",
                    "Use a new service session and a nondecreasing boot clock.",
                ));
            }
            state.session_id = session_id.into();
            let at = next_audit(&mut state, now)?;
            for task in &mut state.tasks {
                let mut changed = false;
                match task.dispatch.state {
                    DispatchState::Prepared | DispatchState::Queued => {
                        task.dispatch.state = DispatchState::Invalidated;
                        task.dispatch.finished = Some(at.clone());
                        task.dispatch.code = Some("restart".into());
                        changed = true;
                    }
                    DispatchState::Attempting => {
                        task.dispatch.state = DispatchState::Uncertain;
                        task.dispatch.finished = Some(at.clone());
                        task.dispatch.code = Some("restart".into());
                        changed = true;
                    }
                    _ => {}
                }
                if let Some(read) = &mut task.read
                    && matches!(read.state, ReadState::Requested | ReadState::Attempting)
                {
                    read.state = ReadState::Failed;
                    read.finished = Some(at.clone());
                    read.code = Some("restart".into());
                    changed = true;
                }
                if let Some(close) = &mut task.close
                    && close.state == CloseState::Attempting
                {
                    // Not known whether it closed: tried again, as closing
                    // twice is harmless.
                    close.state = CloseState::Failed;
                    close.finished = Some(at.clone());
                    close.code = Some("restart".into());
                    changed = true;
                }
                for observed in &mut task.observations {
                    if let Some(speech) = &mut observed.speech
                        && speech.state == SpeechState::Claimed
                    {
                        speech.state = SpeechState::Uncertain;
                        speech.finished = Some(at.clone());
                        changed = true;
                    }
                }
                if changed {
                    task.updated = at.clone();
                }
            }
        }
        state.schema = state.schema_needed();
        state.check()?;
        let bytes = encode(&state)?;
        if bytes.len() > MAX_STATE_BYTES {
            return Err(storage());
        }
        persistence.commit(&bytes).map_err(|_| storage())?;
        let kept_aside = persistence_kept(&persistence);
        Ok(Self {
            persistence,
            targets,
            state,
            last_clock: now.clone(),
            failed: false,
            last_handover: None,
            close_told: false,
            keep_untold: false,
            hermes_on_lamp: false,
            starting: false,
            lamp_order: Vec::new(),
            lamp_default: None,
            remote_default: None,
            kept_aside,
            set_aside,
            targets_newer: None,
            no_harness: false,
            names: BTreeMap::new(),
            readiness: BTreeMap::new(),
        })
    }

    /// Look again for a store kept aside ([`Persistence::kept_aside`]): the
    /// runtime does it once a minute, so a file someone has dealt with stops
    /// being said within a minute.
    pub fn look_aside(&mut self) {
        self.kept_aside = persistence_kept(&self.persistence);
    }

    /// The task targets were written for a newer build (their `version`):
    /// every hand-over is refused, with why, until they match (#1505).
    pub fn targets_newer(&mut self, version: u32) {
        self.targets_newer = Some(version);
        self.targets.clear();
    }

    /// Targets read again (`serve --set-up-later`): hand-overs from now on
    /// use them, and a task already handed over keeps its own target. Empty
    /// when the file is gone. Refused, and the ones before kept, when they
    /// are not valid.
    pub fn set_targets(&mut self, targets: BTreeMap<String, Target>) -> Result<(), Error> {
        if !valid_targets(&targets) {
            return Err(err("configuration", "Task targets are invalid."));
        }
        self.targets = targets;
        self.targets_newer = None;
        Ok(())
    }

    /// The computers' own names, by alias, as last read: told with the
    /// targets that have one (`serve --set-up-later`, #1676).
    pub fn set_names(&mut self, names: BTreeMap<String, String>) {
        self.names = names;
    }

    /// What is known of each target's computer, by alias, as last read
    /// (`serve --engines-from-machines`, #5199): a `prepare` to a computer
    /// known offline, or to an engine not found there or known not signed in, is
    /// refused at once; anything unknown hands over as before.
    pub fn set_readiness(&mut self, readiness: BTreeMap<String, crate::readiness::Computer>) {
        self.readiness = readiness;
    }

    /// There is no Harness program to hand over with: every hand-over is
    /// refused, with why, until the part starts again with one.
    pub fn no_harness(&mut self) {
        self.no_harness = true;
    }

    /// The name a newer build's store was set aside under as this one
    /// opened, if it was (#1505).
    pub fn set_aside(&self) -> Option<&str> {
        self.set_aside.as_deref()
    }

    /// Whether `request` is the last mutation's exact retry, answered from
    /// its receipt and not done again: whoever asks it gets that receipt,
    /// whoever asked first (the Reviewer's P3 on #9130).
    pub fn replays(&self, request: &Request) -> bool {
        self.state
            .last_receipt
            .as_ref()
            .is_some_and(|receipt| receipt.request == *request)
    }

    pub fn store_id(&self) -> &str {
        &self.state.store_id
    }
    /// The owner's "forget everything" now (#7930): this store and its
    /// newest task id, so every task it holds, on the work records yet or
    /// not, is left off them ([`Engine::works`]); one only prepared now is
    /// not, so a yes after the forget puts it on them.
    pub fn forget_mark(&self) -> crate::works::Forgotten {
        crate::works::Forgotten {
            store_id: self.state.store_id.clone(),
            through: self.state.next_task_id.saturating_sub(1),
            prepared: self
                .state
                .tasks
                .iter()
                .filter(|task| task.dispatch.state == DispatchState::Prepared)
                .map(|task| task.id)
                .collect(),
        }
    }
    pub fn session_id(&self) -> &str {
        &self.state.session_id
    }
    pub fn revision(&self) -> u64 {
        self.state.revision
    }
    pub fn failed(&self) -> bool {
        self.failed
    }

    fn clock(&mut self, now: &Clock) -> Result<(), Error> {
        if self.failed {
            return Err(storage());
        }
        if now.check().is_err()
            || now.boot_id != self.last_clock.boot_id
            || now.monotonic_ms < self.last_clock.monotonic_ms
        {
            self.failed = true;
            return Err(err(
                "clock",
                "The boot clock changed or moved backwards; restart Tasks.",
            ));
        }
        self.last_clock = now.clone();
        Ok(())
    }
    fn save(&mut self, mut next: State) -> Result<(), Error> {
        next.schema = next.schema_needed();
        next.check()?;
        let bytes = encode(&next)?;
        if bytes.len() > MAX_STATE_BYTES {
            return Err(exhausted());
        }
        if self.persistence.commit(&bytes).is_err() {
            self.failed = true;
            return Err(storage());
        }
        self.state = next;
        Ok(())
    }
    pub fn tick(&mut self, now: &Clock) -> Result<bool, Error> {
        self.clock(now)?;
        if !self.state.tasks.iter().any(|t| expired(t, now)) {
            return Ok(false);
        }
        let mut next = self.state.clone();
        let at = next_audit(&mut next, now)?;
        for task in &mut next.tasks {
            if expired(task, now) {
                task.dispatch.state = DispatchState::Invalidated;
                task.dispatch.code = Some("expired".into());
                task.dispatch.finished = Some(at.clone());
                task.updated = at.clone();
            }
        }
        self.save(next)?;
        Ok(true)
    }

    /// A public action carries only state and a private lookup key. Take
    /// these together at the same revision as the rest of the report.
    pub(crate) fn action_states(
        &self,
    ) -> std::collections::BTreeMap<u64, (&'static str, Option<u64>)> {
        self.state
            .tasks
            .iter()
            .map(|task| {
                let latest = task.observations.last();
                let state = match task.dispatch.state {
                    DispatchState::Queued => "queued",
                    DispatchState::Attempting | DispatchState::Pending => "starting",
                    DispatchState::Uncertain if checking(task) => "checking",
                    DispatchState::Cancelled => "cancelled",
                    DispatchState::Accepted => match latest {
                        Some(o) if stopped_by_person(&o.data) => "cancelled",
                        Some(o) if settled(&o.data) => match o.data.state.as_str() {
                            "idle" => "answered",
                            "needs-input" => "question",
                            _ => "failed",
                        },
                        _ => "working",
                    },
                    DispatchState::Prepared => "prepared",
                    _ => "failed",
                };
                (task.id, (state, latest.map(|o| o.id)))
            })
            .collect()
    }

    /// Each task's hand-over and newest result kept, without a word, for
    /// `brain/events` (#10724 step 2): pai-tasks publishes one whose
    /// revision changed.
    pub fn brain_events(&self) -> Vec<pai_msgs::BrainEvent> {
        self.state
            .tasks
            .iter()
            .map(|task| pai_msgs::BrainEvent {
                store_id: self.state.store_id.clone(),
                task: task.id,
                engine: engine_of(task).bus_name(),
                revision: task.updated.revision,
                hand_over: hand_over_of(task.dispatch.state),
                result: task.observations.last().map(|kept| pai_msgs::TaskResult {
                    observation: kept.id,
                    state: crate::progress::agent_state(&kept.data.state),
                    answer_bytes: u32::try_from(kept.data.answer.len()).unwrap_or(u32::MAX),
                }),
            })
            .collect()
    }

    pub fn summary(&self) -> Value {
        let count = |state| {
            self.state
                .tasks
                .iter()
                .filter(|t| t.dispatch.state == state)
                .count()
        };
        let speech = |state| {
            self.state
                .tasks
                .iter()
                .flat_map(|t| &t.observations)
                .filter(|o| o.speech.as_ref().is_some_and(|s| s.state == state))
                .count()
        };
        json!({"store_id":self.store_id(),"revision":self.revision(),"session_id":self.session_id(),"failed":self.failed,
            "retained":self.state.tasks.len(),"unread":self.state.unread.len(),"prepared":count(DispatchState::Prepared),"queued":count(DispatchState::Queued),
            "attempting":count(DispatchState::Attempting),"accepted":count(DispatchState::Accepted),"pending":count(DispatchState::Pending),
            "uncertain":count(DispatchState::Uncertain),"observations":self.state.tasks.iter().map(|t|t.observations.len()).sum::<usize>(),
            "speech_claimed":speech(SpeechState::Claimed),"speech_spoken":speech(SpeechState::Spoken),"speech_uncertain":speech(SpeechState::Uncertain),"completion":"unverified",
            "last_handover":self.last_handover.map(|handed| if handed { "handed" } else { "failed" }),
            "set_aside":self.kept_aside,"targets_newer":self.targets_newer,"targets":self.targets.len(),"no_harness":self.no_harness})
    }

    pub fn handle(
        &mut self,
        request: &Request,
        now: &Clock,
        trusted: bool,
    ) -> Result<Value, Error> {
        if request.trusted() && !trusted {
            return Err(err(
                "untrusted",
                "This operation requires the trusted Voice route.",
            ));
        }
        self.tick(now)?;
        if request
            .session_id()
            .is_some_and(|session| session != self.session_id())
        {
            return Err(err(
                "stale_session",
                "The service session changed; obtain a fresh confirmation or speech claim.",
            ));
        }
        let read = match request {
            Request::Status {} => Some(
                json!({"summary":self.summary(),"max_tasks":MAX_TASKS,"max_observations":MAX_OBSERVATIONS,
                "last_receipt":self.state.last_receipt.as_ref().map(|r| {
                    let mut response = r.response.clone();
                    if let Some(object) = response.as_object_mut() { object.remove("text"); }
                    json!({"request_id":r.request.guard().expect("checked receipt").request_id,"op":r.request.name(),"response":response})
                })}),
            ),
            // In alias order, as loaded. The machine and project stay here.
            // A name only where it has one (#1676).
            // `installed: false` only where its engine is said not
            // installed on that computer (#5199: an explicit `installed:
            // false`), so the voice names only agents some computer has.
            // Never for an unknown (#8283): Harness's CLI says `installed`
            // only as `true` or `null`, "`null` is unknown, never 'not
            // there'" (openharness `machineEngines.ts`), and a slow login
            // shell reads `installable: true` too.
            // `"lamp":"installing"` only with the lamp looked at and
            // no lamp Hermes target yet (#5978): the voice then says the
            // lamp's own helper is still being installed.
            Request::Targets {} => {
                let mut told = json!({"targets":self.targets.iter()
                .map(|(alias, target)| {
                    // The lamp's own: the app's choice (#6492).
                    let engine = self.lamp_engine(alias, target);
                    let mut told = match self.names.get(alias) {
                        Some(name) => json!({"alias":alias,"engine":engine,"name":name}),
                        None => json!({"alias":alias,"engine":engine}),
                    };
                    // And every engine of the lamp's, the default first
                    // (#6492), so the voice can name any of them.
                    if alias == crate::runtime::PAI_TARGET && !self.lamp_order.is_empty() {
                        told["engines"] = self
                            .lamp_order
                            .iter()
                            .map(|engine| engine.argument())
                            .collect::<Vec<_>>()
                            .into();
                    }
                    // The lamp's Codex or Claude Code taking a make on its
                    // direct path (#9646, #9647, `crate::direct::takes_runs`,
                    // as the make socket picks it): only then does the voice
                    // hand it a make. Absent otherwise, so every other lamp's
                    // answer is as before.
                    if alias == crate::runtime::PAI_TARGET
                        && matches!(engine, EngineKind::Codex | EngineKind::Claude)
                        && crate::direct::takes_runs(engine, false)
                    {
                        told["direct"] = true.into();
                    }
                    if self.readiness.get(alias).is_some_and(|known| known.missing(engine)) {
                        told["installed"] = false.into();
                    }
                    // A computer's agents known there now, whether it is
                    // online, and its last task, so the voice can route an
                    // agent the lamp doesn't run to it (rule 2a, 25 Nov).
                    let agents = self.computer_agents(alias);
                    if !agents.is_empty() {
                        told["agents"] = agents
                            .iter()
                            .map(|engine| engine.argument())
                            .collect::<Vec<_>>()
                            .into();
                    }
                    if alias != crate::runtime::PAI_TARGET {
                        match self.readiness.get(alias).and_then(|known| known.status.as_ref()) {
                            Some(status) if status.value == "offline" => {
                                told["status"] = "offline".into();
                            }
                            Some(status) if status.value == "running" => {
                                told["status"] = "online".into();
                            }
                            _ => {}
                        }
                        if let Some(used) = self
                            .state
                            .tasks
                            .iter()
                            .filter(|task| task.target_alias == *alias)
                            .map(|task| task.id)
                            .max()
                        {
                            told["used"] = used.into();
                        }
                    }
                    told
                })
                .collect::<Vec<_>>()});
                if self.hermes_on_lamp
                    && !self.targets.values().any(|target| {
                        target.engine == EngineKind::Hermes
                            && target.project == crate::runtime::PAI_PROJECT
                    })
                {
                    told["lamp"] = "installing".into();
                }
                // Before the first look settled, no target says nothing
                // yet: the lamp is still starting.
                if self.starting {
                    told["lamp"] = "starting".into();
                }
                // The person's default agent on a computer (#8697), so the
                // voice hands a plain ask there; the lamp's own target and
                // its engine above are unchanged by it.
                if let Some(remote) = &self.remote_default {
                    told["remote_default"] =
                        json!({"computer":remote.computer,"agent":remote.agent.argument()});
                }
                Some(told)
            }
            Request::List { after_id, limit } => {
                if !(1..=MAX_PAGE_SIZE).contains(limit) {
                    return Err(err("bad_request", "Page size must be between 1 and 8."));
                }
                let all: Vec<_> = self
                    .state
                    .tasks
                    .iter()
                    .filter(|t| t.id > *after_id)
                    .take(usize::from(*limit) + 1)
                    .collect();
                let items: Vec<_> = all
                    .iter()
                    .take(usize::from(*limit))
                    .map(|t| task_metadata(t))
                    .collect();
                let next_after_id = (all.len() > items.len()).then(|| all[items.len() - 1].id);
                Some(json!({"items":items,"next_after_id":next_after_id}))
            }
            Request::GetTask { id } => {
                let task = &self.state.tasks[find(&self.state, *id)?];
                Some(
                    json!({"task":task_metadata(task),"text":task.launch.prompt,"target":task.launch.target,
                    "label":task.launch.name,"prepared_digest":task.prepared_digest,"expires_monotonic_ms":task.expires_monotonic_ms,
                    "observations":task.observations.iter().map(observation_metadata).collect::<Vec<_>>()}),
                )
            }
            Request::GetObservation { id, observation_id } => {
                let task = &self.state.tasks[find(&self.state, *id)?];
                let observed = &task.observations[find_observation(task, *observation_id)?];
                Some(
                    json!({"id":id,"observation":observation_metadata(observed),"data":observed.data,"speech":observed.speech,"completion":"unverified"}),
                )
            }
            // Progress is held by the service around the engine, and only
            // with `--progress`; one that reaches here is not kept.
            Request::GetProgress { .. } | Request::TasksNow {} => {
                return Err(err(
                    "progress_off",
                    "Progress is not read; the service runs without --progress.",
                ));
            }
            // The work records are held by the service (#7930,
            // [`crate::works`]): one that reaches here is not read.
            Request::Work { .. } | Request::WorkList { .. } => {
                return Err(err("unsupported", "Work records are held by the service."));
            }
            // A look at a named session is held by the service, on a lane
            // of its own (#6274): one that reaches here is not looked at.
            Request::Session { .. } => {
                return Err(err(
                    "unsupported",
                    "Looks at a named session are held by the service.",
                ));
            }
            // The index of the sessions the lamp started is the service's
            // too (#6274).
            Request::ForgetSessions {} => {
                return Err(err(
                    "unsupported",
                    "The sessions the lamp started are kept by the service.",
                ));
            }
            // The sign-in, too, is held by the service, and only with
            // `--sign-in-by-code` (#1676).
            Request::SignInStart {}
            | Request::SignInState {}
            | Request::SignInTakeCode { .. }
            | Request::SignInAsked { .. }
            | Request::SignInAnswer { .. }
            | Request::AppSignInStart { .. }
            | Request::AppSignInState {}
            | Request::AppSignInAnswer { .. }
            | Request::AppSignInRelay { .. } => {
                return Err(err(
                    "sign_in_off",
                    "Signing in by a spoken code is off; the service runs without --sign-in-by-code.",
                ));
            }
            _ => None,
        };
        if let Some(body) = read {
            return self.reply(body);
        }
        let guard = request.guard().expect("mutation guard");
        if guard.store_id != self.store_id() || !request_id(&guard.request_id) {
            return Err(err(
                "bad_guard",
                "Use the current store identity and a valid request ID.",
            ));
        }
        // Without `--close-told` nothing is closed, so news told is kept
        // nowhere: the store and its revision stay as they are, and a guard
        // the model's tools just read still holds (the reviewer on #1425).
        if let Request::Told {
            id, observation_id, ..
        } = request
            && !self.close_told
        {
            return self.reply(json!({"id":id,"observation_id":observation_id,"told":false}));
        }
        if let Some(receipt) = &self.state.last_receipt {
            if same_request(&receipt.request, request) {
                if matches!(request, Request::ClaimSpeech { .. }) {
                    return Err(err(
                        "claim_uncertain",
                        "That speech claim was already handed out; inspect it without replaying audio.",
                    ));
                }
                return Ok(receipt.response.clone());
            }
            if receipt.request.guard().expect("checked receipt").request_id == guard.request_id {
                return Err(err(
                    "request_conflict",
                    "A request ID cannot name different operations.",
                ));
            }
        }
        // A person's stop needs no fresh revision: it names its task by id
        // and means the same whatever changed meanwhile (a running direct
        // task's looks move the revision on every few seconds), and every
        // outcome is read from the task as it is now. Its request id and
        // receipt above still hold, so a retry is never a second change.
        if guard.revision != self.revision() && !matches!(request, Request::Stop { .. }) {
            return Err(err(
                "conflict",
                "Tasks changed; inspect current state without silently retrying a mutation.",
            ));
        }
        // The person's stop of a task already handed over, or one not
        // here: answered from what is known, the store unchanged. One not
        // yet begun is dropped below, as `cancel` drops it.
        if let Request::Stop { id, .. } = request
            && let Some(said) = self.stop_without_change(*id)
        {
            return self.reply(said?);
        }
        let mut next = self.state.clone();
        let at = next_audit(&mut next, now)?;
        match request {
            Request::Prepare {
                text,
                target,
                session,
                engine: named,
                no_news,
                ..
            } => {
                // Targets written for a newer build: nothing is handed over
                // until they match this one (#1505).
                if self.targets_newer.is_some() {
                    return Err(err(
                        "targets_newer",
                        "The task targets were written for a newer build; hand-overs are off until they match this build.",
                    ));
                }
                if self.no_harness {
                    return Err(err(
                        "no_harness",
                        "Harness is not installed on this lamp; hand-overs are off until it is.",
                    ));
                }
                // Full: the oldest task that is over gives way. Only when
                // every task kept is still going is a new one refused.
                // Tasks this build can't read count too: they stay.
                if next.tasks.len() + next.unread.len() >= MAX_TASKS {
                    let oldest = next.tasks.iter().position(spent).ok_or_else(exhausted)?;
                    next.tasks.remove(oldest);
                }
                if next
                    .tasks
                    .iter()
                    .any(|t| t.prepare_request_id == guard.request_id)
                {
                    return Err(err(
                        "request_conflict",
                        "That preparation request ID was already used.",
                    ));
                }
                let mut target_value = self
                    .targets
                    .get(target)
                    .ok_or_else(|| err("target", "Choose a provisioned target alias."))?
                    .clone();
                // A start to this target that timed out is still being
                // checked (#8170): a retry or the same ask again is held, so
                // the work never runs twice; the person is told it is being
                // checked.
                if next
                    .tasks
                    .iter()
                    .any(|task| checking(task) && task.target_alias == *target)
                {
                    return Err(err(
                        START_CHECKING,
                        "A start there is still being checked; nothing is sent again until it is settled.",
                    ));
                }
                // One agent per lamp: the lamp's own target always runs on
                // the lamp's default engine, whatever engine the person
                // named; a name never moves the lamp's work to another
                // engine, and is never refused. A computer runs the engine
                // named only while it is known to have it there
                // ([`Self::computer_agents`], the owner's 25 Nov rule 2a:
                // the voice hands an agent the lamp doesn't run to a
                // computer that has it); else, as before, its target's.
                target_value.engine = self.lamp_engine(target, &target_value);
                if let Some(engine) = named
                    .as_deref()
                    .and_then(crate::runtime::engine_named)
                    .filter(|engine| self.computer_agents(target).contains(engine))
                {
                    target_value.engine = engine;
                }
                // Known to fail on that computer (#5199): refused now, with
                // why, rather than after the person's yes. A session the
                // person named is already running there (#5535): its
                // engine's sign-in is not asked about. Nor is it for the
                // lamp's own Codex or Claude Code on its direct session
                // (#9646, #9647): installed by the app's tap, its login is
                // kept only in its namespace, so Harness's look of the lamp
                // says it signed out; the session's own fence gate decides
                // where it runs, and a real logout is learned only at run time.
                let direct_here = *target == crate::runtime::PAI_TARGET
                    && matches!(target_value.engine, EngineKind::Codex | EngineKind::Claude)
                    && crate::direct::takes_runs(target_value.engine, false);
                if let Some((code, message)) = self
                    .readiness
                    .get(target)
                    .filter(|_| session.is_none())
                    .and_then(|known| known.refusal(target_value.engine))
                    .filter(|(code, _)| {
                        !(direct_here && *code == crate::readiness::ENGINE_NOT_SIGNED_IN)
                    })
                {
                    return Err(err(code, message));
                }
                let id = take(&mut next.next_task_id)?;
                let launch = Launch {
                    name: task_label(&next.store_id, id),
                    prompt: text.clone(),
                    target: target_value,
                    session: session.clone(),
                };
                if launch
                    .validate()
                    .is_err_and(|code| code == "invalid_session")
                {
                    return Err(err(
                        "bad_session",
                        "The session named is not valid: a name or a few words.",
                    ));
                }
                if launch.validate().is_err() || !prompt_fits(text) {
                    return Err(err(
                        "bad_text",
                        "Task text or provisioned target is not valid.",
                    ));
                }
                let prepared_digest = digest(&(&next.store_id, id, target, &launch));
                let expires_monotonic_ms = now
                    .monotonic_ms
                    .checked_add(CONFIRM_MS)
                    .ok_or_else(exhausted)?;
                next.tasks.push(Task {
                    id,
                    target_alias: target.clone(),
                    no_news: *no_news,
                    launch,
                    prepared_digest,
                    prepare_request_id: guard.request_id.clone(),
                    created: at.clone(),
                    updated: at.clone(),
                    expires_monotonic_ms,
                    dispatch: Dispatch::prepared(),
                    read: None,
                    observations: Vec::new(),
                    watch_idle: None,
                    background_since: None,
                    close: None,
                    closable: self.close_told,
                    gone: None,
                });
            }
            Request::Confirm {
                id,
                prepared_digest,
                ..
            } => {
                let task = &mut next.tasks[find(&self.state, *id)?];
                if task.dispatch.state != DispatchState::Prepared
                    || task.prepared_digest != *prepared_digest
                    || !task.created.in_session(self.session_id(), now)
                    || now.monotonic_ms >= task.expires_monotonic_ms
                {
                    return Err(err(
                        "stale_confirmation",
                        "The exact prepared task needs a fresh spoken confirmation.",
                    ));
                }
                task.dispatch.state = DispatchState::Queued;
                task.dispatch.confirmed = Some(at.clone());
                task.updated = at.clone();
            }
            Request::Cancel { id, .. } | Request::Stop { id, .. } => {
                let task = &mut next.tasks[find(&self.state, *id)?];
                if !matches!(
                    task.dispatch.state,
                    DispatchState::Prepared | DispatchState::Queued
                ) {
                    return Err(err(
                        "already_attempted",
                        "Only a task that has not begun dispatch can be cancelled here.",
                    ));
                }
                task.dispatch.state = DispatchState::Cancelled;
                task.dispatch.finished = Some(at.clone());
                task.updated = at.clone();
            }
            Request::Observe { id, .. } => {
                let index = find(&self.state, *id)?;
                let task = &next.tasks[index];
                // One given on (#7600): its session is the later task's.
                if task.dispatch.state != DispatchState::Accepted || given_on(task) {
                    return Err(err(
                        "unresolved",
                        "Only a task with an exact accepted agent ID can be observed.",
                    ));
                }
                if task.read.as_ref().is_some_and(|r| {
                    matches!(r.state, ReadState::Requested | ReadState::Attempting)
                }) {
                    return Err(err("busy", "An observation is already requested."));
                }
                if task.observations.len() >= MAX_OBSERVATIONS {
                    return Err(exhausted());
                }
                let request_id = take(&mut next.next_read_id)?;
                let task = &mut next.tasks[index];
                task.read = Some(Read {
                    request_id,
                    state: ReadState::Requested,
                    requested: at.clone(),
                    started: None,
                    finished: None,
                    observation_id: None,
                    code: None,
                    watch: false,
                    confirmed: false,
                });
                task.updated = at.clone();
            }
            Request::ClaimSpeech {
                id,
                observation_id,
                text,
                ..
            } => {
                if !speech_text(text) {
                    return Err(err(
                        "bad_text",
                        "Speech text must be nonempty and at most 1000 UTF-8 bytes.",
                    ));
                }
                let index = find(&self.state, *id)?;
                let oi = find_observation(&next.tasks[index], *observation_id)?;
                let observed = &next.tasks[index].observations[oi];
                if observed.speech.is_some() {
                    return Err(err(
                        "already_claimed",
                        "This observation already has a durable speech claim.",
                    ));
                }
                if !observed.observed.in_session(self.session_id(), now)
                    || now.monotonic_ms - observed.observed.monotonic_ms >= SPEECH_AGE_MS
                {
                    return Err(err(
                        "stale_observation",
                        "Speech requires a recent observation from this service session.",
                    ));
                }
                let claim_id = take(&mut next.next_claim_id)?;
                let task = &mut next.tasks[index];
                task.observations[oi].speech = Some(Speech {
                    claim_id,
                    text: text.clone(),
                    text_digest: text_digest(text),
                    state: SpeechState::Claimed,
                    claimed: at.clone(),
                    finished: None,
                });
                task.updated = at.clone();
            }
            Request::AckSpeech {
                id,
                observation_id,
                claim_id,
                text_digest,
                played,
                ..
            } => {
                let task = &mut next.tasks[find(&self.state, *id)?];
                let oi = find_observation(task, *observation_id)?;
                let speech = task.observations[oi]
                    .speech
                    .as_mut()
                    .ok_or_else(|| err("stale_claim", "That exact speech claim is not active."))?;
                if !played
                    || speech.state != SpeechState::Claimed
                    || speech.claim_id != *claim_id
                    || speech.text_digest != *text_digest
                    || !speech.claimed.in_session(self.session_id(), now)
                {
                    return Err(err(
                        "stale_claim",
                        "Only the exact qualified completed playout may acknowledge this claim.",
                    ));
                }
                speech.state = SpeechState::Spoken;
                speech.finished = Some(at.clone());
                task.updated = at.clone();
            }
            Request::Told {
                id, observation_id, ..
            } => {
                let task = &mut next.tasks[find(&self.state, *id)?];
                let oi = find_observation(task, *observation_id)?;
                if task.observations[oi].told.is_some() {
                    return Err(err("already_told", "This observation was already told."));
                }
                task.observations[oi].told = Some(at.clone());
                task.updated = at.clone();
            }
            _ => unreachable!("read requests returned above"),
        }
        let response = identity(receipt_body(&next, request)?, &next.store_id, next.revision);
        if serde_json::to_vec(&response).map_err(|_| storage())?.len() > MAX_REPLY_BYTES {
            return Err(err("too_long", "The response exceeds the protocol bound."));
        }
        next.last_receipt = Some(Receipt {
            request: as_kept(request, self.revision()),
            response: response.clone(),
            at,
        });
        self.save(next)?;
        Ok(response)
    }

    /// A read's reply with this store's identity, as every reply has it.
    pub fn identified(&self, body: Value) -> Result<Value, Error> {
        self.reply(body)
    }
    /// The person's `stop` of task `id` where the store does not change:
    /// none for one not yet begun (dropped as `cancel` drops it). A direct
    /// task at work is the direct session's to stop (`stopping`, with its
    /// agent, finished by the service with [`crate::direct::stop_finish`]);
    /// one Harness has on another computer is `remote`, and on the lamp's
    /// own agent with no direct session owning it (its direct switch off,
    /// a named session, or its direct run gone here) `cannot_stop` unless
    /// an end was read, nothing sent; one over or unknown, `not_running`; one being handed over now, refused
    /// `busy`. One the person's stop ended is `stopped`, so the same stop
    /// asked again after its answer timed out (the voice's retry) is told
    /// what it did, never that the task had already finished (the
    /// Reviewer-lead's P3 1 on #8996): a direct stop's answer comes from its
    /// own thread, never kept as this store's receipt.
    fn stop_without_change(&self, id: u64) -> Option<Result<Value, Error>> {
        let Some(task) = self.state.tasks.iter().find(|task| task.id == id) else {
            return Some(Ok(stop_body(id, "not_running")));
        };
        let by_person = task
            .observations
            .iter()
            .any(|seen| stopped_by_person(&seen.data))
            || task.dispatch.agent_id.as_deref().is_some_and(|agent| {
                crate::direct::lamp_owns(agent)
                    .is_some_and(|direct| direct.stopped_by_person(agent))
            });
        if by_person {
            return Some(Ok(stop_body(id, "stopped")));
        }
        let said = match task.dispatch.state {
            DispatchState::Prepared | DispatchState::Queued => return None,
            DispatchState::Attempting | DispatchState::Uncertain => {
                return Some(Err(err(
                    "busy",
                    "The task is being handed over now; ask again in a moment.",
                )));
            }
            // Still being created by Harness: on the lamp's own agent,
            // never "on your computer".
            DispatchState::Pending if task.target_alias == crate::runtime::PAI_TARGET => {
                "cannot_stop"
            }
            DispatchState::Pending => "remote",
            DispatchState::NotSent | DispatchState::Cancelled | DispatchState::Invalidated => {
                "not_running"
            }
            DispatchState::Accepted => {
                // Settled (a question is not: its agent waits, at work).
                let over = given_on(task)
                    || task.observations.last().is_some_and(|seen| {
                        settled(&seen.data) && seen.data.state != "needs-input"
                    });
                let agent = task.dispatch.agent_id.as_deref();
                // No longer followed, its end unknown (`direct::End::Abandoned`,
                // its words `direct::LOST_TRACK`): never "already finished".
                let lost = task
                    .observations
                    .last()
                    .is_some_and(|seen| seen.data.answer == crate::direct::LOST_TRACK);
                match agent
                    .and_then(|agent| crate::direct::lamp_owns(agent).map(|direct| (agent, direct)))
                {
                    _ if lost => "unresolved",
                    Some((agent, direct)) if direct.abandoned(agent) => "unresolved",
                    Some((agent, direct)) if !over && !direct.ended(agent) => {
                        let mut body = stop_body(id, crate::direct::STOPPING);
                        body["agent"] = agent.into();
                        return Some(Ok(body));
                    }
                    Some(_) => "not_running",
                    None if over => "not_running",
                    // The lamp's own agent, its work owned by no direct
                    // session here: Harness has it on the lamp (its direct
                    // switch off, or a named session, which bypasses the
                    // direct path), or the direct run is gone here (pruned,
                    // from before a restart). With no end read it may be at
                    // work, and the lamp cannot stop it: never "on your
                    // computer", never "finished" (the Reviewer's P2 6 on
                    // #8996: a missing direct entry alone is no end).
                    None if task.target_alias == crate::runtime::PAI_TARGET => "cannot_stop",
                    None => "remote",
                }
            }
        };
        Some(Ok(stop_body(id, said)))
    }
    fn reply(&self, body: Value) -> Result<Value, Error> {
        let response = identity(body, self.store_id(), self.revision());
        if serde_json::to_vec(&response).map_err(|_| storage())?.len() > MAX_REPLY_BYTES {
            return Err(err("too_long", "The response exceeds the protocol bound."));
        }
        Ok(response)
    }
    fn active(&self) -> bool {
        self.state.tasks.iter().any(|t| {
            t.dispatch.state == DispatchState::Attempting
                || t.read
                    .as_ref()
                    .is_some_and(|r| r.state == ReadState::Attempting)
                || t.close
                    .as_ref()
                    .is_some_and(|c| c.state == CloseState::Attempting)
        })
    }

    /// The queued tasks' launches, the next first (#7246's one session).
    pub fn queued_launches(&self) -> Vec<&Launch> {
        self.state
            .tasks
            .iter()
            .filter(|task| task.dispatch.state == DispatchState::Queued)
            .map(|task| &task.launch)
            .collect()
    }

    /// Whether the task launched as `name` is done with its session: spent
    /// (its answer read), not accepted, or no longer kept (#7246).
    pub fn launch_answer(&self, name: &str) -> Option<&str> {
        self.state
            .tasks
            .iter()
            .find(|task| task.launch.name == name)?
            .observations
            .last()
            .map(|seen| seen.data.answer.as_str())
    }

    /// Whether the launch `name` ended with its answer: its agent's last
    /// read idle with words (#7246: else the lamp's pane is closed).
    pub fn launch_answered(&self, name: &str) -> bool {
        self.state
            .tasks
            .iter()
            .find(|task| task.launch.name == name)
            .and_then(|task| task.observations.last())
            .is_some_and(|seen| seen.data.state == "idle" && !seen.data.answer.trim().is_empty())
    }

    /// Whether the spoken task launched as `name` may give the lamp's one
    /// pane (#7246) to the next turn: [`Engine::launch_done`], and its
    /// answer told by the voice, or kept [`UNTOLD_CLOSE_MS`] ago (or in an
    /// earlier boot) and still untold. #7258's P1-a: the next turn joined
    /// to the pane takes over its agent id, and the store keeps one task an
    /// agent, so a pane given on as soon as the answer was read lost that
    /// answer before it was told. A kit program's task (`no_news`, #9461's
    /// HOLD) is never told by the voice: it gives the pane on as soon as it
    /// is spent, its answer kept for the program at the join (#7600).
    pub fn launch_told(&self, name: &str, now: &Clock) -> bool {
        let Some(task) = self
            .state
            .tasks
            .iter()
            .find(|task| task.launch.name == name)
        else {
            return true;
        };
        if !matches!(
            task.dispatch.state,
            DispatchState::Attempting | DispatchState::Accepted
        ) {
            return true;
        }
        if !spent(task) {
            return false;
        }
        task.observations.last().is_none_or(|newest| {
            task.no_news
                || newest.observed.boot_id != now.boot_id
                || now
                    .monotonic_ms
                    .saturating_sub(newest.observed.monotonic_ms)
                    >= UNTOLD_CLOSE_MS
                || match &newest.speech {
                    // A playout under way is not told yet.
                    Some(speech) => speech.state != SpeechState::Claimed,
                    None => newest.told.is_some(),
                }
        })
    }

    /// Whether the spoken task launched as `name` asks something (its
    /// newest read `needs-input`) since at least [`UNTOLD_CLOSE_MS`] ago,
    /// or since an earlier boot: it would hold the lamp's one pane for
    /// good, since an accepted task is never cancelled and a question is
    /// never spent (Heron's P1 on #7258).
    pub fn launch_asking_past(&self, name: &str, now: &Clock) -> bool {
        self.state
            .tasks
            .iter()
            .find(|task| task.launch.name == name)
            .filter(|task| task.dispatch.state == DispatchState::Accepted)
            .and_then(|task| task.observations.last())
            .is_some_and(|newest| {
                newest.data.state == "needs-input"
                    && (newest.observed.boot_id != now.boot_id
                        || now
                            .monotonic_ms
                            .saturating_sub(newest.observed.monotonic_ms)
                            >= UNTOLD_CLOSE_MS)
            })
    }

    pub fn launch_done(&self, name: &str) -> bool {
        self.state
            .tasks
            .iter()
            .find(|task| task.launch.name == name)
            .is_none_or(|task| {
                spent(task)
                    || !matches!(
                        task.dispatch.state,
                        DispatchState::Attempting | DispatchState::Accepted
                    )
            })
    }

    /// The first start being checked (#8170) not looked at in the last
    /// `every_ms` of this boot (`looked`: each task's last look, on the
    /// boot clock), with what a look needs. Asks nothing of the store.
    pub fn check_due(
        &self,
        now: &Clock,
        looked: &BTreeMap<u64, u64>,
        every_ms: u64,
    ) -> Option<CheckJob> {
        let ago = |audit: Option<&Audit>| {
            audit
                .filter(|audit| audit.boot_id == now.boot_id)
                .map(|audit| now.monotonic_ms.saturating_sub(audit.monotonic_ms))
        };
        let task = self.state.tasks.iter().find(|task| {
            checking(task)
                && looked
                    .get(&task.id)
                    .is_none_or(|at| now.monotonic_ms.saturating_sub(*at) >= every_ms)
        })?;
        Some(CheckJob {
            task_id: task.id,
            launch: task.launch.clone(),
            ended_ago_ms: ago(task.dispatch.finished.as_ref()),
            known: self
                .state
                .tasks
                .iter()
                .filter(|other| other.id != task.id)
                .filter_map(|other| other.dispatch.agent_id.clone())
                .collect(),
        })
    }

    /// A start being checked, settled (#8170): found, followed from now on
    /// as any task handed over (an agent another task has is not sure,
    /// never shared); not started; or not sure. A task no longer being
    /// checked is left as it is.
    pub fn settle_start(
        &mut self,
        task_id: u64,
        settled: StartSettled,
        now: &Clock,
    ) -> Result<(), Error> {
        self.clock(now)?;
        let index = find(&self.state, task_id)?;
        if !checking(&self.state.tasks[index]) {
            return Ok(());
        }
        let settled = match settled {
            StartSettled::Started { agent_id: id, .. }
                if !agent_id(&id)
                    || self.state.tasks.iter().any(|task| {
                        task.id != task_id && task.dispatch.agent_id.as_ref() == Some(&id)
                    }) =>
            {
                StartSettled::Unsure
            }
            settled => settled,
        };
        let mut next = self.state.clone();
        let at = next_audit(&mut next, now)?;
        let task = &mut next.tasks[index];
        match settled {
            StartSettled::Started { agent_id: id } => {
                task.dispatch.state = DispatchState::Accepted;
                task.dispatch.agent_id = Some(id);
                task.dispatch.code = None;
            }
            StartSettled::NotStarted => {
                task.dispatch.state = DispatchState::NotSent;
                task.dispatch.code = Some(NOT_STARTED.into());
            }
            StartSettled::Unsure => {
                task.dispatch.code = Some(START_UNSURE.into());
            }
        }
        task.dispatch.finished = Some(at.clone());
        task.updated = at;
        self.save(next)
    }

    /// The returned job is permission for one invocation only. A caller that
    /// loses the return must reopen as uncertain, never obtain the job again.
    /// Whether a launch waits in the queue: a start being checked yields to
    /// it (#8170).
    pub fn launch_queued(&self) -> bool {
        self.state
            .tasks
            .iter()
            .any(|task| task.dispatch.state == DispatchState::Queued)
    }

    pub fn begin_launch(&mut self, now: &Clock) -> Result<Option<LaunchJob>, Error> {
        self.tick(now)?;
        if self.active() {
            return Ok(None);
        }
        let Some(index) = self
            .state
            .tasks
            .iter()
            .position(|t| t.dispatch.state == DispatchState::Queued)
        else {
            return Ok(None);
        };
        let mut next = self.state.clone();
        let at = next_audit(&mut next, now)?;
        let task = &mut next.tasks[index];
        task.dispatch.state = DispatchState::Attempting;
        task.dispatch.attempted = Some(at.clone());
        task.updated = at;
        let job = LaunchJob {
            task_id: task.id,
            launch: task.launch.clone(),
        };
        self.save(next)?;
        Ok(Some(job))
    }

    /// The launch under way back in the queue, where `begin_launch` takes
    /// it next, as its `new` was refused before anything started: no
    /// Harness daemon on this computer (`harness_not_running`). The owner
    /// starts the daemon first, and asks this at most once a task; any
    /// other outcome is final ([`Self::finish_launch`]).
    pub fn launch_again(&mut self, task_id: u64, now: &Clock) -> Result<(), Error> {
        self.clock(now)?;
        let index = find(&self.state, task_id)?;
        if self.state.tasks[index].dispatch.state != DispatchState::Attempting {
            return Err(err(
                "stale_job",
                "The launch is not the current committed attempt.",
            ));
        }
        let mut next = self.state.clone();
        let at = next_audit(&mut next, now)?;
        let task = &mut next.tasks[index];
        task.dispatch.state = DispatchState::Queued;
        task.dispatch.attempted = None;
        task.updated = at;
        self.save(next)
    }

    /// The launch `task_id` put back in the queue, in its place, with
    /// nothing sent (#7246): a spoken task the lamp's one pane could not
    /// take within its short wait on the worker, tried again later. The
    /// same move as [`Self::launch_again`].
    pub fn put_back_launch(&mut self, task_id: u64, now: &Clock) -> Result<(), Error> {
        self.launch_again(task_id, now)
    }

    pub fn finish_launch(
        &mut self,
        task_id: u64,
        outcome: LaunchOutcome,
        now: &Clock,
    ) -> Result<(), Error> {
        self.clock(now)?;
        let index = find(&self.state, task_id)?;
        if self.state.tasks[index].dispatch.state != DispatchState::Attempting {
            return Err(err(
                "stale_job",
                "The launch is not the current committed attempt.",
            ));
        }
        // Found on another machine (#5978): a join, followed there.
        let (outcome, joined_on) = match outcome {
            LaunchOutcome::JoinedOn {
                agent_id,
                session,
                on,
            } => (LaunchOutcome::Joined { agent_id, session }, Some(on)),
            outcome => (outcome, None),
        };
        let mut next = self.state.clone();
        let at = next_audit(&mut next, now)?;
        let reused = match &outcome {
            LaunchOutcome::Created { agent_id } => next
                .tasks
                .iter()
                .any(|task| task.dispatch.agent_id.as_ref() == Some(agent_id)),
            // A session the router chose that an earlier task of the lamp's
            // has: taken over once that task is spent (its answer settled)
            // and not being closed, below. One the store still sees working
            // is the race where the router saw it idle: uncertain, since the
            // words were typed (the local leader's P2 on #4422).
            LaunchOutcome::Joined { agent_id, .. } => next
                .tasks
                .iter()
                .any(|task| task.dispatch.agent_id.as_ref() == Some(agent_id) && !handed_on(task)),
            LaunchOutcome::Pending { creation_id } => next
                .tasks
                .iter()
                .any(|task| task.dispatch.creation_id.as_ref() == Some(creation_id)),
            _ => false,
        };
        let outcome = if reused {
            LaunchOutcome::Uncertain {
                code: "reused_remote_id".into(),
            }
        } else {
            outcome
        };
        // A follow-up the router typed into a session an earlier, spent task
        // of the lamp's had: that task gives the session to this one, so the
        // store keeps one task a session and this one watches and tells it.
        if let LaunchOutcome::Joined { agent_id: id, .. } = &outcome {
            let before = next.tasks.len();
            // #7600: one whose answer is still
            // untold is kept, given on, so the voice still tells it once;
            // told, it goes at the next join, as any.
            let keep = |task: &Task| self.keep_untold && untold_on_join(task, now);
            next.tasks.retain(|task| {
                task.id == task_id || task.dispatch.agent_id.as_ref() != Some(id) || keep(task)
            });
            let mut kept = 0;
            for task in next.tasks.iter_mut().filter(|task| {
                task.id != task_id && task.dispatch.agent_id.as_ref() == Some(id) && !given_on(task)
            }) {
                task.close = Some(Close {
                    state: CloseState::HandedOn,
                    tries: 0,
                    attempted: at.clone(),
                    finished: Some(at.clone()),
                    code: None,
                });
                // A read not yet begun would read the session's new turn.
                if let Some(read) = &mut task.read
                    && read.state == ReadState::Requested
                {
                    read.state = ReadState::Failed;
                    read.finished = Some(at.clone());
                    read.code = Some("handed_on".into());
                }
                task.watch_idle = None;
                task.background_since = None;
                task.updated = at.clone();
                kept += 1;
            }
            if kept > 0 {
                eprintln!(
                    "tasks: task {task_id} joins the session of {kept} earlier one(s) whose answer is still untold: kept for the voice"
                );
            }
            if next.tasks.len() < before {
                eprintln!(
                    "tasks: task {task_id} takes over the session of {} earlier one(s)",
                    before - next.tasks.len()
                );
            }
            if next.tasks.len() < before || kept > 0 {
                // A receipt for a task given away here (the voice told its
                // answer while this one was being typed) no longer
                // describes the store: dropped, as a replaced read's is
                // (`watch_read`), never a store that fails its own check.
                // So is one whose answer a task kept here changed (#7600).
                if next.last_receipt.as_ref().is_some_and(|receipt| {
                    receipt_effect(&next, &receipt.request).is_err()
                        || receipt_body(&next, &receipt.request)
                            .map(|body| identity(body, &next.store_id, receipt.at.revision))
                            .ok()
                            .as_ref()
                            != Some(&receipt.response)
                }) {
                    next.last_receipt = None;
                }
            }
        }
        let index = find(&next, task_id)?;
        let task = &mut next.tasks[index];
        match outcome {
            LaunchOutcome::Created { agent_id: id } if agent_id(&id) => {
                task.dispatch.state = DispatchState::Accepted;
                task.dispatch.agent_id = Some(id);
            }
            // The person's own session: told as any task's, never closed.
            LaunchOutcome::Joined {
                agent_id: id,
                session,
            } if agent_id(&id) => {
                task.dispatch.state = DispatchState::Accepted;
                task.dispatch.agent_id = Some(id);
                task.dispatch.joined = session;
                task.dispatch.joined_on = joined_on;
                task.closable = false;
            }
            LaunchOutcome::Pending { creation_id: id } if creation_id(&id) => {
                task.dispatch.state = DispatchState::Pending;
                task.dispatch.creation_id = Some(id);
            }
            LaunchOutcome::NotSent { code: value } if code(&value) => {
                task.dispatch.state = DispatchState::NotSent;
                task.dispatch.code = Some(value);
            }
            // A new start that timed out may still have begun there
            // (#8170): checked for, never sent again.
            LaunchOutcome::Uncertain { code: value }
                if value == "timeout" && checkable(&task.launch) =>
            {
                task.dispatch.state = DispatchState::Uncertain;
                task.dispatch.code = Some(START_CHECKING.into());
            }
            LaunchOutcome::Uncertain { code: value } if code(&value) => {
                task.dispatch.state = DispatchState::Uncertain;
                task.dispatch.code = Some(value);
            }
            _ => {
                task.dispatch.state = DispatchState::Uncertain;
                task.dispatch.code = Some("invalid_reply".into());
            }
        }
        let handed = matches!(
            task.dispatch.state,
            DispatchState::Accepted | DispatchState::Pending
        );
        task.dispatch.finished = Some(at.clone());
        task.updated = at;
        self.save(next)?;
        self.last_handover = Some(handed);
        Ok(())
    }

    /// Ask, on the watch's own account, for a read of one task handed over
    /// whose look is due: accepted, nothing being read, nothing settled
    /// kept yet, and its last look (or its acceptance) longer ago than
    /// [`WATCH_EARLY_MS`] or [`WATCH_LATER_MS`] in this boot. A task
    /// accepted more than [`WATCH_AT_MOST_MS`] ago in this boot is left.
    /// Whether one was asked for. The read itself goes as any other.
    pub fn watch(&mut self, now: &Clock) -> Result<bool, Error> {
        if self.active() {
            return Ok(false);
        }
        let since = |audit: &Audit| {
            (audit.boot_id == now.boot_id)
                .then(|| now.monotonic_ms.saturating_sub(audit.monotonic_ms))
        };
        let due =
            self.state.tasks.iter().position(|task| {
                let Some(accepted) = task.dispatch.finished.as_ref() else {
                    return false;
                };
                let age = watched_age(task, now);
                let follow = age.is_none() && following(task, now);
                if age.is_none() && !follow {
                    return false;
                }
                if task.read.as_ref().is_some_and(|r| {
                    matches!(r.state, ReadState::Requested | ReadState::Attempting)
                }) {
                    return false;
                }
                let every = if task.watch_idle.is_some() {
                    WATCH_CONFIRM_MS
                } else if follow {
                    WATCH_LATER_MS
                } else if age.flatten().is_some_and(|age| age < WATCH_EARLY_FOR_MS) {
                    WATCH_EARLY_MS
                } else {
                    WATCH_LATER_MS
                };
                let last = task
                    .read
                    .as_ref()
                    .and_then(|r| r.finished.as_ref())
                    .unwrap_or(accepted);
                since(last).is_none_or(|ago| ago >= every)
            });
        let Some(index) = due else {
            return Ok(false);
        };
        self.watch_read(index, false, now)?;
        Ok(true)
    }

    /// Harness's own `wait` (`serve --push-wait`) says the agent of `task_id`
    /// ended: ask for the watch's read of it now, not at its next look, and
    /// keep an idle answer it finds at once. Only for a task the watch looks
    /// at with nothing being read, and only while no launch or other read is
    /// in hand; whether one was asked for, so the caller tries again later.
    pub fn push(&mut self, task_id: u64, now: &Clock) -> Result<bool, Error> {
        if self.active() {
            return Ok(false);
        }
        let Some(index) = self.state.tasks.iter().position(|task| {
            task.id == task_id
                && watched_age(task, now).is_some()
                && !task.read.as_ref().is_some_and(|r| {
                    matches!(r.state, ReadState::Requested | ReadState::Attempting)
                })
        }) else {
            return Ok(false);
        };
        self.watch_read(index, true, now)?;
        Ok(true)
    }

    /// A direct OpenClaw or Hermes task: each
    /// watched task whose direct run
    /// has ended is read at once ([`Engine::push`]), as Harness's `watch`
    /// and `wait` push theirs, not at the watch's next read up to
    /// [`WATCH_EARLY_MS`] later (ee17: 23 s from the run's end to its
    /// observation). `pushed` holds the tasks already asked, so each is
    /// pushed once; one the engine can't take now is tried at the next turn.
    pub fn push_direct_ended(
        &mut self,
        now: &Clock,
        pushed: &mut std::collections::BTreeSet<u64>,
    ) -> Result<(), Error> {
        let lamps = crate::direct::lamps();
        if lamps.is_empty() {
            return Ok(());
        }
        let watched = self.watched(now);
        pushed.retain(|id| watched.iter().any(|task| task.task_id == *id));
        let ended: Vec<String> = lamps
            .iter()
            .flat_map(|direct| direct.ended_agents())
            .collect();
        if ended.is_empty() {
            return Ok(());
        }
        for task in watched {
            if pushed.contains(&task.task_id) || !ended.contains(&task.agent_id) {
                continue;
            }
            if self.push(task.task_id, now)? {
                pushed.insert(task.task_id);
            }
        }
        Ok(())
    }

    /// The tasks whose latest read was asked for by a push ([`Engine::push`]),
    /// whatever it found: one still watched after it was not settled by it,
    /// and is left out of `wait` until the watch's own next read replaces
    /// that read, so an agent Harness calls done while `show` finds it at
    /// work costs one read a watch period, not one every few seconds (the
    /// reviewer on #1157). Reads nothing and changes nothing.
    pub fn pushed(&self) -> std::collections::BTreeSet<u64> {
        self.state
            .tasks
            .iter()
            .filter(|task| task.read.as_ref().is_some_and(|read| read.confirmed))
            .map(|task| task.id)
            .collect()
    }

    fn watch_read(&mut self, index: usize, confirmed: bool, now: &Clock) -> Result<(), Error> {
        self.clock(now)?;
        let mut next = self.state.clone();
        let at = next_audit(&mut next, now)?;
        let request_id = take(&mut next.next_read_id)?;
        // A receipt for the read this one replaces no longer describes the
        // store. A retry of that request finds the revision moved on and is
        // refused, so it is never run twice.
        let task_id = next.tasks[index].id;
        if next.last_receipt.as_ref().is_some_and(
            |receipt| matches!(&receipt.request, Request::Observe { id, .. } if *id == task_id),
        ) {
            next.last_receipt = None;
        }
        let task = &mut next.tasks[index];
        task.read = Some(Read {
            request_id,
            state: ReadState::Requested,
            requested: at.clone(),
            started: None,
            finished: None,
            observation_id: None,
            code: None,
            watch: true,
            confirmed,
        });
        task.updated = at;
        self.save(next)
    }

    /// Every task whose newest observation is settled (#1021): finished with
    /// an answer, stopped to ask, stopped or failed, kept less than
    /// `within_ms` ago in this boot. The watch lets such a task go at once;
    /// this is what is said of it after. Only while the watch's read is the
    /// task's latest and did not find the agent back at work: what the
    /// person asked to have read, or anything read with the watch off or
    /// after it let the task go for its age, has been heard already or is
    /// not news (Fourth on #1048). Timed from when the answer was first kept
    /// (`observed`), which a later look that finds it again does not move:
    /// a task stays listed while such a look is under way, and does not
    /// come back with a new time after it (Ten on #1145, with its follow
    /// looks). Reads nothing and changes nothing.
    pub fn settled_within(&self, now: &Clock, within_ms: u64) -> Vec<Settled> {
        self.state
            .tasks
            .iter()
            .filter_map(|task| {
                let read = task.read.as_ref().filter(|read| read.watch)?;
                if read.state == ReadState::Failed && read.code.as_deref() == Some("working") {
                    return None;
                }
                let newest = task.observations.last()?;
                let found = &newest.observed;
                if !settled(&newest.data) || found.boot_id != now.boot_id {
                    return None;
                }
                let ago_ms = now.monotonic_ms.checked_sub(found.monotonic_ms)?;
                if ago_ms >= within_ms {
                    return None;
                }
                Some(Settled {
                    task_id: task.id,
                    engine: engine_of(task).bus_name(),
                    state: newest.data.state.clone(),
                    ago_ms,
                })
            })
            .collect()
    }

    /// Every task the watch looks at now ([`Watched`]), whether or not a
    /// look is due. Reads nothing and changes nothing.
    pub fn watched(&self, now: &Clock) -> Vec<Watched> {
        self.state
            .tasks
            .iter()
            .filter_map(|task| {
                let age = watched_age(task, now)?;
                Some(Watched {
                    task_id: task.id,
                    machine_id: machine_of(task).to_owned(),
                    agent_id: task.dispatch.agent_id.clone()?,
                    // As the target file names it; the same words as `new`.
                    engine: engine_of(task).bus_name(),
                    accepted_ago_ms: age,
                    store_id: self.state.store_id.clone(),
                })
            })
            .collect()
    }

    /// The words each of `watched` was handed over with (its launch's
    /// prompt), by task number, each cut to `most` bytes on a whole
    /// character: its step 0 on `tasks/step` (#9211, [`crate::steps`]).
    /// Reads nothing and changes nothing.
    pub fn prompts(&self, watched: &[Watched], most: usize) -> BTreeMap<u64, String> {
        self.state
            .tasks
            .iter()
            .filter(|task| watched.iter().any(|seen| seen.task_id == task.id))
            .map(|task| {
                (
                    task.id,
                    pai_msgs::cut_whole_chars(&task.launch.prompt, most).to_owned(),
                )
            })
            .collect()
    }

    /// Every task for "tasks now" ([`Recent`]): accepted, and watched, or
    /// with a settled newest answer kept in this boot. One settled in an
    /// earlier boot cannot be dated and is left out. Reads nothing and
    /// changes nothing.
    /// Each task handed over, for its work record (#7930,
    /// [`crate::works`]): one queued or being sent; one Harness has, while
    /// watched or once settled in this boot; one cancelled or not sent in
    /// this boot. Its words and answer cut to the record's bounds; its
    /// state the dispatch's or the newest settled observation's, none
    /// while the agent has it with nothing settled.
    /// None of a store task the owner's "forget everything" held
    /// (`forgotten`, [`crate::works::Forgotten`]).
    pub fn works(
        &self,
        now: &Clock,
        forgotten: Option<&crate::works::Forgotten>,
    ) -> Vec<crate::works::TaskWork> {
        use crate::works::{MOST_ANSWER_CHARS, MOST_WORDS_CHARS, State, cut};
        let this_boot = |audit: &Audit| audit.boot_id == now.boot_id;
        let ago = |audit: &Audit| {
            this_boot(audit).then(|| now.monotonic_ms.saturating_sub(audit.monotonic_ms))
        };
        self.state
            .tasks
            .iter()
            .filter(|task| !forgotten.is_some_and(|mark| mark.hides(&self.state.store_id, task.id)))
            .filter_map(|task| {
                let newest = task.observations.last();
                let settled_seen = newest.filter(|seen| settled(&seen.data));
                let state = match task.dispatch.state {
                    DispatchState::Prepared | DispatchState::Invalidated => return None,
                    DispatchState::Queued | DispatchState::Attempting | DispatchState::Pending => {
                        Some(State::Queued)
                    }
                    DispatchState::Cancelled if this_boot(&task.updated) => Some(State::Cancelled),
                    // A start that timed out, being checked (#8170): never
                    // shown failed while it may be running.
                    DispatchState::Uncertain if checking(task) => Some(State::Queued),
                    DispatchState::NotSent | DispatchState::Uncertain
                        if this_boot(&task.updated) =>
                    {
                        Some(State::Failed)
                    }
                    DispatchState::Cancelled
                    | DispatchState::NotSent
                    | DispatchState::Uncertain => return None,
                    DispatchState::Accepted => match settled_seen {
                        Some(seen) if this_boot(&seen.observed) => {
                            Some(State::of_settled(&seen.data.state))
                        }
                        Some(_) => return None,
                        None if watched_age(task, now).is_some() => None,
                        None => return None,
                    },
                };
                Some(crate::works::TaskWork {
                    task_id: task.id,
                    engine: engine_of(task),
                    words: cut(&task.launch.prompt, MOST_WORDS_CHARS),
                    state,
                    tools: newest.map_or(0, |seen| seen.data.tools),
                    // A person's stop has no answer: its reason says it.
                    answer: settled_seen
                        .filter(|seen| !stopped_by_person(&seen.data))
                        .map(|seen| seen.data.answer.as_str())
                        .filter(|answer| !answer.trim().is_empty())
                        .map(|answer| cut(answer, MOST_ANSWER_CHARS)),
                    // Once Harness made its agent: the machine it is
                    // followed on and that agent's id, never a path.
                    session: task
                        .dispatch
                        .agent_id
                        .as_ref()
                        .filter(|_| task.dispatch.state == DispatchState::Accepted)
                        .map(|agent| (machine_of(task).to_owned(), agent.clone())),
                    // When it was handed over (confirmed, else made), if
                    // in this boot: a pai-tasks restart keeps the
                    // monotonic clock, so its record keeps its start.
                    started_ago_ms: Some(task.dispatch.confirmed.as_ref().unwrap_or(&task.created))
                        .filter(|at| at.boot_id == now.boot_id)
                        .map(|at| now.monotonic_ms.saturating_sub(at.monotonic_ms)),
                    // When the store first saw it over, if in this boot:
                    // its settled observation, else its dispatch's end.
                    reason: settled_seen
                        .filter(|seen| stopped_by_person(&seen.data))
                        .map(|_| crate::direct::STOPPED_BY_PERSON.to_owned()),
                    ended_ago_ms: state.filter(|state| state.over()).and_then(|_| {
                        settled_seen.map_or_else(|| ago(&task.updated), |seen| ago(&seen.observed))
                    }),
                })
            })
            .collect()
    }

    pub fn recent(&self, now: &Clock) -> Vec<Recent> {
        let ago = |audit: &Audit| {
            (audit.boot_id == now.boot_id)
                .then(|| now.monotonic_ms.checked_sub(audit.monotonic_ms))
                .flatten()
        };
        self.state
            .tasks
            .iter()
            .filter_map(|task| {
                // Confirmed, waiting for its hand-over: going, not begun.
                if task.dispatch.state == DispatchState::Queued {
                    return Some(Recent {
                        task_id: task.id,
                        engine: engine_of(task).bus_name(),
                        target: alias_of(task).to_owned(),
                        watched: false,
                        settled: None,
                        settled_ago_ms: None,
                        told: false,
                        told_ago_ms: None,
                        reason: None,
                        queued: true,
                    });
                }
                if task.dispatch.state != DispatchState::Accepted
                    || task.dispatch.agent_id.is_none()
                {
                    return None;
                }
                let watched = watched_age(task, now).is_some();
                let newest = task.observations.last().filter(|seen| settled(&seen.data));
                let settled_ago_ms = newest.and_then(|seen| ago(&seen.observed));
                if !watched && settled_ago_ms.is_none() {
                    return None;
                }
                // Told, from the store, so it holds across a restart: its
                // telling played (a playout under way is not told yet), or
                // the voice told it in its own words, or its harness was
                // closed, which follows a telling (#1390) except on the
                // lamp's own agent, closed untold ([`closes_untold`]).
                let told_at = newest.and_then(|seen| {
                    seen.speech
                        .as_ref()
                        .filter(|speech| speech.state != SpeechState::Claimed)
                        .map(|speech| speech.finished.as_ref().unwrap_or(&speech.claimed))
                        .or(seen.told.as_ref())
                        .or(task
                            .close
                            .as_ref()
                            .filter(|_| !closes_untold(task, now) && !given_on(task))
                            .map(|close| &close.attempted))
                });
                Some(Recent {
                    task_id: task.id,
                    engine: engine_of(task).bus_name(),
                    target: alias_of(task).to_owned(),
                    watched,
                    settled: newest.map(|seen| seen.data.state.clone()),
                    settled_ago_ms,
                    told: told_at.is_some(),
                    // A telling that cannot be dated (an earlier boot) is
                    // taken as at the settle time: the earliest it can be.
                    told_ago_ms: told_at.and_then(|at| ago(at).or(settled_ago_ms)),
                    reason: newest
                        .filter(|seen| stopped_by_person(&seen.data))
                        .map(|_| crate::direct::STOPPED_BY_PERSON.to_owned()),
                    queued: false,
                })
            })
            .collect()
    }

    /// The next harness this lamp started whose work is done and told
    /// ([`close_due`]), its close recorded before it is handed on. The
    /// returned job is permission for one `harness close`.
    pub fn begin_close(&mut self, now: &Clock) -> Result<Option<CloseJob>, Error> {
        self.tick(now)?;
        if self.active() {
            return Ok(None);
        }
        let Some(index) = self.state.tasks.iter().position(|t| close_due(t, now)) else {
            return Ok(None);
        };
        let mut next = self.state.clone();
        let at = next_audit(&mut next, now)?;
        let task = &mut next.tasks[index];
        let tries = task.close.as_ref().map_or(0, |close| close.tries) + 1;
        task.close = Some(Close {
            state: CloseState::Attempting,
            tries,
            attempted: at.clone(),
            finished: None,
            code: None,
        });
        task.updated = at;
        let told = &task.observations.last().expect("a told answer").data;
        let job = CloseJob {
            task_id: task.id,
            machine_id: machine_of(task).to_owned(),
            agent_id: task.dispatch.agent_id.clone().expect("accepted task"),
            engine: engine_of(task),
            answer: told.answer.clone(),
            asked: told.ask.clone(),
            tries,
        };
        self.save(next)?;
        Ok(Some(job))
    }

    /// Whether [`Engine::finish_close`] would not count this try (#5689):
    /// the journal line says so only then ([`close_uncounted`]).
    pub fn close_uncounted(
        &self,
        job: &CloseJob,
        result: &Result<Closed, String>,
        now: &Clock,
    ) -> bool {
        find(&self.state, job.task_id)
            .is_ok_and(|index| close_uncounted(&self.state.tasks[index], result, now))
    }

    pub fn finish_close(
        &mut self,
        job: &CloseJob,
        result: Result<Closed, String>,
        now: &Clock,
    ) -> Result<(), Error> {
        self.clock(now)?;
        let index = find(&self.state, job.task_id)?;
        if self.state.tasks[index]
            .close
            .as_ref()
            .is_none_or(|close| close.state != CloseState::Attempting)
            || self.state.tasks[index].dispatch.agent_id.as_deref() != Some(&job.agent_id)
        {
            return Err(err("stale_job", "The close is not the current attempt."));
        }
        let mut next = self.state.clone();
        let at = next_audit(&mut next, now)?;
        let task = &mut next.tasks[index];
        // Background commands still running (#5689: the read before found
        // them, or Harness refused the close for them) are work not done
        // yet, not a failure: that try is not counted, so the close is
        // tried again every CLOSE_RETRY_MS, read first, never with `--now`,
        // until they end. Not past WATCH_AT_MOST_MS after the told answer
        // was kept, or after a restart: then it counts as any failure.
        let uncounted = close_uncounted(task, &result, now);
        let close = task.close.as_mut().expect("current close");
        if uncounted {
            close.tries = close.tries.saturating_sub(1);
        }
        (close.state, close.code) = match result {
            Ok(Closed::Closed) => (CloseState::Closed, None),
            Ok(Closed::Gone) => (CloseState::Closed, Some("gone".into())),
            Ok(Closed::Refused) => (CloseState::Refused, None),
            Ok(Closed::Left) => (CloseState::Left, None),
            Err(code) => (CloseState::Failed, Some(code)),
        };
        close.finished = Some(at.clone());
        task.updated = at;
        self.save(next)
    }

    pub fn begin_observation(&mut self, now: &Clock) -> Result<Option<ObservationJob>, Error> {
        self.tick(now)?;
        if self.active() {
            return Ok(None);
        }
        let Some(index) = self.state.tasks.iter().position(|t| {
            t.read
                .as_ref()
                .is_some_and(|r| r.state == ReadState::Requested)
        }) else {
            return Ok(None);
        };
        let mut next = self.state.clone();
        let at = next_audit(&mut next, now)?;
        let task = &mut next.tasks[index];
        let read = task.read.as_mut().expect("selected read");
        read.state = ReadState::Attempting;
        read.started = Some(at.clone());
        task.updated = at;
        let job = ObservationJob {
            task_id: task.id,
            request_id: read.request_id,
            machine_id: machine_of(task).to_owned(),
            agent_id: task.dispatch.agent_id.clone().expect("accepted task"),
            engine: engine_of(task),
        };
        self.save(next)?;
        Ok(Some(job))
    }

    pub fn finish_observation(
        &mut self,
        job: &ObservationJob,
        observation: Observation,
        now: &Clock,
    ) -> Result<(), Error> {
        self.clock(now)?;
        self.read_job(job)?;
        let index = find(&self.state, job.task_id)?;
        let (observation, background_since) =
            background_held(&self.state.tasks[index], observation, now);
        if !valid_observation(&observation) || observation.agent_id != job.agent_id {
            return self.observation_failed(job, "invalid_reply", now);
        }
        let observation = never_began(&self.state.tasks[index], observation, now);
        let observed_digest = digest(&observation);
        // The watch keeps only what the person would want to hear about:
        // an agent still at work is looked at again later, and an idle
        // answer only once a second look finds the same one.
        if self.state.tasks[index]
            .read
            .as_ref()
            .is_some_and(|read| read.watch)
        {
            let task = &self.state.tasks[index];
            let seen = task.watch_idle.as_ref();
            // An answer already kept needs no second look: it is only seen
            // again.
            let kept = task
                .observations
                .iter()
                .any(|o| o.digest == observed_digest);
            let confirmed = task.read.as_ref().is_some_and(|read| read.confirmed);
            let idle = observation.state == "idle" && settled(&observation) && !kept && !confirmed;
            // A direct turn's answer comes whole from the run's final event
            // (`crate::direct`): settled at once, no second look.
            let whole = crate::direct::lamp_owns(&observation.agent_id).is_some();
            if !settled(&observation) || (idle && !whole && seen != Some(&observed_digest)) {
                let watch_idle = idle.then(|| observed_digest.clone());
                let failure = if idle { "idle_once" } else { "working" };
                return self.watch_looked(job, watch_idle, background_since, failure, now);
            }
        }
        let mut next = self.state.clone();
        let at = next_audit(&mut next, now)?;
        let duplicate = next.tasks[index]
            .observations
            .iter()
            .position(|o| o.digest == observed_digest);
        let id = if let Some(oi) = duplicate {
            let observed = &mut next.tasks[index].observations[oi];
            observed.seen_count = observed.seen_count.checked_add(1).ok_or_else(exhausted)?;
            observed.last_seen = at.clone();
            observed.id
        } else {
            if next.tasks[index].observations.len() >= MAX_OBSERVATIONS {
                return self.observation_failed(job, "full", now);
            }
            let id = take(&mut next.next_observation_id)?;
            next.tasks[index].observations.push(Observed {
                id,
                digest: observed_digest,
                data: observation,
                observed: at.clone(),
                last_seen: at.clone(),
                seen_count: 1,
                speech: None,
                told: None,
            });
            id
        };
        let task = &mut next.tasks[index];
        task.watch_idle = None;
        task.background_since = background_since;
        task.gone = None;
        let read = task.read.as_mut().expect("current read");
        read.state = ReadState::Finished;
        read.finished = Some(at.clone());
        read.observation_id = Some(id);
        task.updated = at;
        self.save(next)
    }

    pub fn observation_failed(
        &mut self,
        job: &ObservationJob,
        failure: &str,
        now: &Clock,
    ) -> Result<(), Error> {
        self.clock(now)?;
        self.read_job(job)?;
        let index = find(&self.state, job.task_id)?;
        let task = &self.state.tasks[index];
        // Its run gone read after read, past the bound: ended as failed,
        // kept as its agent's last reading, so it is settled, no longer
        // watched or counted as work under way, and told once as stopped.
        if run_gone(job, failure) && gone_past_bound(task, now) {
            eprintln!(
                "tasks: task {}: its agent's run is gone, {} reads in a row: ended as failed, told once",
                task.id, GONE_READS
            );
            let ended = Observation {
                agent_id: job.agent_id.clone(),
                state: "failed".into(),
                ask: None,
                answer: String::new(),
                truncated: false,
                tools: 0,
            };
            return self.finish_observation(job, ended, now);
        }
        let (watch_idle, background_since) =
            (task.watch_idle.clone(), task.background_since.clone());
        self.watch_looked(job, watch_idle, background_since, failure, now)
    }

    /// A read that ends without an observation kept, with what the watch
    /// remembers of an idle answer seen once.
    fn watch_looked(
        &mut self,
        job: &ObservationJob,
        watch_idle: Option<String>,
        background_since: Option<Clock>,
        failure: &str,
        now: &Clock,
    ) -> Result<(), Error> {
        let index = find(&self.state, job.task_id)?;
        let mut next = self.state.clone();
        let at = next_audit(&mut next, now)?;
        let task = &mut next.tasks[index];
        task.watch_idle = watch_idle;
        task.background_since = background_since;
        task.gone = run_gone(job, failure).then(|| Gone {
            reads: task
                .gone
                .as_ref()
                .map_or(0, |gone| gone.reads)
                .saturating_add(1),
            since: task
                .gone
                .as_ref()
                .map_or_else(|| at.clone(), |gone| gone.since.clone()),
        });
        let read = task.read.as_mut().expect("current read");
        read.state = ReadState::Failed;
        read.finished = Some(at.clone());
        read.code = Some(
            if code(failure) {
                failure
            } else {
                "invalid_reply"
            }
            .into(),
        );
        task.updated = at;
        self.save(next)
    }
    fn read_job(&self, job: &ObservationJob) -> Result<(), Error> {
        let task = &self.state.tasks[find(&self.state, job.task_id)?];
        if task.dispatch.agent_id.as_ref() != Some(&job.agent_id)
            || !task.read.as_ref().is_some_and(|r| {
                r.state == ReadState::Attempting
                    && r.request_id == job.request_id
                    && r.requested.session_id == self.session_id()
            })
        {
            return Err(err(
                "stale_job",
                "The observation is not the current committed read.",
            ));
        }
        Ok(())
    }
}

/// Whether the watch looks at `task`: accepted, with room for an
/// observation, nothing settled kept, and handed over at most
/// [`WATCH_AT_MOST_MS`] ago in this boot (or in an earlier one, when it
/// cannot be dated). How long ago, if in this boot.
fn watched_age(task: &Task, now: &Clock) -> Option<Option<u64>> {
    let accepted = task.dispatch.finished.as_ref()?;
    if task.dispatch.state != DispatchState::Accepted
        || task.observations.len() >= MAX_OBSERVATIONS
        || task.observations.iter().any(|o| settled(&o.data))
    {
        return None;
    }
    let age = (accepted.boot_id == now.boot_id)
        .then(|| now.monotonic_ms.saturating_sub(accepted.monotonic_ms));
    if age.is_some_and(|age| age > WATCH_AT_MOST_MS) {
        return None;
    }
    Some(age)
}

/// Whether the watch still looks at `task` after it kept an idle answer or
/// a question for the person: that is its newest observation, kept in this
/// boot at most [`WATCH_FOLLOW_MS`] ago for an answer, or
/// [`WATCH_QUESTION_MS`] for a question, with room for another. A stop or a
/// failure ends it, and so does the lamp closing the harness itself once
/// its news was told (#1390): a look after that finds only the stop the
/// lamp made, and kept it as news told again (#4342 lamp run on c0a4,
/// 3 Nov). A close refused, left to the person or failed keeps it followed.
/// The same question seen again is only counted, never told twice. What
/// progress reads ([`Engine::watched`]) is unchanged.
fn following(task: &Task, now: &Clock) -> bool {
    let Some(newest) = task.observations.last() else {
        return false;
    };
    if task
        .close
        .as_ref()
        .is_some_and(|close| matches!(close.state, CloseState::Closed | CloseState::HandedOn))
    {
        return false;
    }
    let within = match newest.data.state.as_str() {
        "idle" if settled(&newest.data) => WATCH_FOLLOW_MS,
        "needs-input" => WATCH_QUESTION_MS,
        _ => return false,
    };
    task.dispatch.state == DispatchState::Accepted
        && task.observations.len() < MAX_OBSERVATIONS
        && newest.observed.boot_id == now.boot_id
        && now
            .monotonic_ms
            .saturating_sub(newest.observed.monotonic_ms)
            <= within
}

fn take(counter: &mut u64) -> Result<u64, Error> {
    let id = *counter;
    *counter = counter.checked_add(1).ok_or_else(exhausted)?;
    Ok(id)
}
fn next_audit(state: &mut State, now: &Clock) -> Result<Audit, Error> {
    state.revision = state.revision.checked_add(1).ok_or_else(exhausted)?;
    let at = Audit {
        boot_id: now.boot_id.clone(),
        session_id: state.session_id.clone(),
        monotonic_ms: now.monotonic_ms,
        revision: state.revision,
    };
    state.saved_at = at.clone();
    Ok(at)
}
fn find(state: &State, id: u64) -> Result<usize, Error> {
    state
        .tasks
        .iter()
        .position(|t| t.id == id)
        .ok_or_else(|| err("not_found", "No retained task has that ID."))
}
fn find_observation(task: &Task, id: u64) -> Result<usize, Error> {
    task.observations
        .iter()
        .position(|o| o.id == id)
        .ok_or_else(|| err("not_found", "No observation of that task has that ID."))
}
fn identity(mut body: Value, store_id: &str, revision: u64) -> Value {
    let object = body.as_object_mut().expect("object response");
    object.insert("ok".into(), true.into());
    object.insert("store_id".into(), store_id.into());
    object.insert("revision".into(), revision.into());
    object.insert("completion".into(), "unverified".into());
    body
}
fn task_metadata(task: &Task) -> Value {
    let mut metadata = json!({"id":task.id,"target_alias":task.target_alias,"prepare_request_id":task.prepare_request_id,"dispatch":task.dispatch,
        "created":task.created,"updated":task.updated,"observations":task.observations.len(),"read":task.read,"close":task.close,"completion":"unverified"});
    if task.no_news {
        metadata["no_news"] = true.into();
    }
    // Waiting for the lamp's one session (#7246): its place, 1 the next,
    // so the voice can say the earlier task is being finished.
    if task.dispatch.state == DispatchState::Queued
        && let Some(position) = crate::one_session::LAMP
            .get()
            .and_then(|one| one.queued_place(&task.launch.name))
    {
        metadata["queued"] = json!({"position": position});
    }
    metadata
}
fn observation_metadata(observed: &Observed) -> Value {
    json!({"id":observed.id,"digest":observed.digest,"state":observed.data.state,"observed":observed.observed,
        "last_seen":observed.last_seen,"seen_count":observed.seen_count,"truncated":observed.data.truncated,"tools":observed.data.tools,
        "speech":observed.speech.as_ref().map(|s|json!({"claim_id":s.claim_id,"text_digest":s.text_digest,"state":s.state,"claimed":s.claimed,"finished":s.finished})),"told":observed.told,"completion":"unverified"})
}

/// `request` as its receipt keeps it, taking effect at `revision`: a
/// stop's guard may be stale (it needs no fresh revision), so it is kept at
/// the revision it took effect on, as every receipt's guard is.
fn as_kept(request: &Request, revision: u64) -> Request {
    match request {
        Request::Stop { guard, id } => Request::Stop {
            guard: Guard {
                revision,
                ..guard.clone()
            },
            id: *id,
        },
        request => request.clone(),
    }
}
/// Whether `request` is the exact request `kept` was the receipt of: a
/// stop's whatever its guard's revision ([`as_kept`]).
fn same_request(kept: &Request, request: &Request) -> bool {
    match (kept, request) {
        (Request::Stop { guard: a, id: x }, Request::Stop { guard: b, id: y }) => {
            x == y && a.store_id == b.store_id && a.request_id == b.request_id
        }
        _ => kept == request,
    }
}
/// The `stop` op's answer for task `id`: `stop` the outcome, given at the
/// top level and as `data` (the voice reads `data.stop`).
fn stop_body(id: u64, stop: &str) -> Value {
    json!({"id":id,"stop":stop,"data":{"id":id,"stop":stop}})
}
/// Whether an observation is a run the person stopped (`stop`): state
/// `stopped`, its answer [`crate::direct::STOPPED_BY_PERSON`].
fn stopped_by_person(value: &Observation) -> bool {
    value.state == "stopped" && value.answer == crate::direct::STOPPED_BY_PERSON
}
fn receipt_effect<'a>(state: &'a State, request: &Request) -> Result<&'a Audit, Error> {
    let task = match request {
        Request::Prepare { guard, .. } => state
            .tasks
            .iter()
            .find(|task| task.prepare_request_id == guard.request_id),
        Request::Confirm { id, .. }
        | Request::Cancel { id, .. }
        | Request::Stop { id, .. }
        | Request::Observe { id, .. }
        | Request::ClaimSpeech { id, .. }
        | Request::AckSpeech { id, .. }
        | Request::Told { id, .. } => state.tasks.iter().find(|task| task.id == *id),
        _ => None,
    }
    .ok_or_else(storage)?;
    match request {
        Request::Prepare { .. } => Ok(&task.created),
        Request::Confirm { .. } => task.dispatch.confirmed.as_ref().ok_or_else(storage),
        Request::Cancel { .. } | Request::Stop { .. } => {
            task.dispatch.finished.as_ref().ok_or_else(storage)
        }
        Request::Observe { .. } => Ok(&task.read.as_ref().ok_or_else(storage)?.requested),
        Request::ClaimSpeech { observation_id, .. } | Request::AckSpeech { observation_id, .. } => {
            let observed = &task.observations
                [find_observation(task, *observation_id).map_err(|_| storage())?];
            let speech = observed.speech.as_ref().ok_or_else(storage)?;
            if matches!(request, Request::ClaimSpeech { .. }) {
                Ok(&speech.claimed)
            } else {
                speech.finished.as_ref().ok_or_else(storage)
            }
        }
        Request::Told { observation_id, .. } => {
            let oi = find_observation(task, *observation_id).map_err(|_| storage())?;
            task.observations[oi].told.as_ref().ok_or_else(storage)
        }
        _ => Err(storage()),
    }
}

fn receipt_body(state: &State, request: &Request) -> Result<Value, Error> {
    match request {
        Request::Prepare {
            guard,
            text,
            target,
            no_news,
            ..
        } => {
            let task = state
                .tasks
                .iter()
                .find(|t| t.prepare_request_id == guard.request_id)
                .ok_or_else(storage)?;
            if task.launch.prompt != *text
                || task.target_alias != *target
                || task.no_news != *no_news
            {
                return Err(storage());
            }
            Ok(
                json!({"id":task.id,"prepared_digest":task.prepared_digest,"label":task.launch.name,"expires_monotonic_ms":task.expires_monotonic_ms}),
            )
        }
        Request::Confirm {
            id,
            prepared_digest,
            session_id,
            ..
        } => {
            let task = &state.tasks[find(state, *id).map_err(|_| storage())?];
            if task.prepared_digest != *prepared_digest
                || task
                    .dispatch
                    .confirmed
                    .as_ref()
                    .is_none_or(|a| a.session_id != *session_id)
            {
                return Err(storage());
            }
            Ok(json!({"id":id,"queued":true,"prepared_digest":prepared_digest}))
        }
        Request::Cancel { id, .. } => {
            if state.tasks[find(state, *id).map_err(|_| storage())?]
                .dispatch
                .state
                != DispatchState::Cancelled
            {
                return Err(storage());
            }
            Ok(json!({"id":id,"cancelled":true,"remote_cancelled":false}))
        }
        Request::Stop { id, .. } => {
            if state.tasks[find(state, *id).map_err(|_| storage())?]
                .dispatch
                .state
                != DispatchState::Cancelled
            {
                return Err(storage());
            }
            Ok(stop_body(*id, "not_started"))
        }
        Request::Observe { id, .. } => {
            let task = &state.tasks[find(state, *id).map_err(|_| storage())?];
            let read = task.read.as_ref().ok_or_else(storage)?;
            Ok(json!({"id":id,"observation_request":read.request_id}))
        }
        Request::ClaimSpeech {
            id,
            observation_id,
            text,
            session_id,
            ..
        } => {
            let task = &state.tasks[find(state, *id).map_err(|_| storage())?];
            let observed = &task.observations
                [find_observation(task, *observation_id).map_err(|_| storage())?];
            let speech = observed.speech.as_ref().ok_or_else(storage)?;
            if speech.text != *text || speech.claimed.session_id != *session_id {
                return Err(storage());
            }
            Ok(
                json!({"id":id,"observation_id":observation_id,"claim_id":speech.claim_id,"text":text,"text_digest":speech.text_digest,"session_id":session_id}),
            )
        }
        Request::AckSpeech {
            id,
            observation_id,
            claim_id,
            text_digest,
            session_id,
            played,
            ..
        } => {
            let task = &state.tasks[find(state, *id).map_err(|_| storage())?];
            let observed = &task.observations
                [find_observation(task, *observation_id).map_err(|_| storage())?];
            let speech = observed.speech.as_ref().ok_or_else(storage)?;
            if !played
                || speech.state != SpeechState::Spoken
                || speech.claim_id != *claim_id
                || speech.text_digest != *text_digest
                || speech.claimed.session_id != *session_id
            {
                return Err(storage());
            }
            Ok(
                json!({"id":id,"observation_id":observation_id,"claim_id":claim_id,"text_digest":text_digest,"reported_spoken":true}),
            )
        }
        Request::Told {
            id, observation_id, ..
        } => {
            let task = &state.tasks[find(state, *id).map_err(|_| storage())?];
            if task.observations[find_observation(task, *observation_id).map_err(|_| storage())?]
                .told
                .is_none()
            {
                return Err(storage());
            }
            Ok(json!({"id":id,"observation_id":observation_id,"told":true}))
        }
        _ => Err(storage()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    const STORE: &str = "11111111111111111111111111111111";
    const SESSION: &str = "22222222222222222222222222222222";
    const RESTART: &str = "33333333333333333333333333333333";
    const AGENT: &str = "11111111-1111-4111-8111-111111111111";

    #[derive(Default)]
    struct MemoryState {
        bytes: Option<Vec<u8>>,
        /// What [`Persistence::set_aside`] kept, by its name.
        kept: Vec<(String, Vec<u8>)>,
        writes: usize,
        fail_before: bool,
        fail_after: bool,
    }
    #[derive(Clone, Default)]
    struct Memory(Rc<RefCell<MemoryState>>);
    impl Persistence for Memory {
        fn load(&self) -> io::Result<Option<Vec<u8>>> {
            Ok(self.0.borrow().bytes.clone())
        }
        fn kept_aside(&self) -> io::Result<Option<String>> {
            Ok(self.0.borrow().kept.last().map(|(name, _)| name.clone()))
        }
        fn set_aside(&mut self, label: &str) -> io::Result<String> {
            let mut state = self.0.borrow_mut();
            let bytes = state.bytes.take().unwrap_or_default();
            let name = format!("tasks.sqlite3.{label}");
            state.kept.push((name.clone(), bytes));
            Ok(name)
        }
        fn commit(&mut self, bytes: &[u8]) -> io::Result<()> {
            let mut state = self.0.borrow_mut();
            if state.fail_before {
                return Err(io::Error::other("injected before commit"));
            }
            state.bytes = Some(bytes.to_vec());
            state.writes += 1;
            if state.fail_after {
                return Err(io::Error::other("injected after commit"));
            }
            Ok(())
        }
    }
    fn clock(monotonic_ms: u64) -> Clock {
        Clock {
            boot_id: "test-boot".into(),
            monotonic_ms,
        }
    }
    fn targets() -> BTreeMap<String, Target> {
        BTreeMap::from([(
            "desk".into(),
            Target {
                machine_id: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                project: "review-project".into(),
                engine: EngineKind::Codex,
            },
        )])
    }
    fn opened() -> (Engine<Memory>, Memory) {
        let memory = Memory::default();
        let mut engine =
            Engine::open(memory.clone(), targets(), STORE, SESSION, &clock(0)).unwrap();
        engine.close_told(true);
        (engine, memory)
    }
    fn guard(engine: &Engine<Memory>, prefix: &str) -> Guard {
        Guard {
            store_id: engine.store_id().into(),
            revision: engine.revision(),
            request_id: format!("{prefix}-{}", engine.revision()),
        }
    }
    fn preparation(engine: &Engine<Memory>, text: &str) -> Request {
        Request::Prepare {
            guard: guard(engine, "prepare"),
            text: text.into(),
            target: "desk".into(),
            session: None,
            no_news: false,
            engine: None,
        }
    }
    fn prepare(engine: &mut Engine<Memory>, at: u64) -> u64 {
        let request = preparation(engine, "Review this project without changing files.");
        engine.handle(&request, &clock(at), false).unwrap()["id"]
            .as_u64()
            .unwrap()
    }
    fn confirmation(engine: &Engine<Memory>, id: u64) -> Request {
        Request::Confirm {
            guard: guard(engine, "confirm"),
            id,
            prepared_digest: engine.state.tasks[find(&engine.state, id).unwrap()]
                .prepared_digest
                .clone(),
            session_id: engine.session_id().into(),
        }
    }
    fn queued(engine: &mut Engine<Memory>, at: u64) -> u64 {
        let id = prepare(engine, at);
        engine
            .handle(&confirmation(engine, id), &clock(at), true)
            .unwrap();
        id
    }
    fn accepted(engine: &mut Engine<Memory>, at: u64) -> u64 {
        let id = queued(engine, at);
        assert_eq!(
            engine.begin_launch(&clock(at)).unwrap().unwrap().task_id,
            id
        );
        engine
            .finish_launch(
                id,
                LaunchOutcome::Created {
                    agent_id: AGENT.into(),
                },
                &clock(at),
            )
            .unwrap();
        id
    }
    fn data(answer: &str) -> Observation {
        Observation {
            agent_id: AGENT.into(),
            state: "idle".into(),
            ask: None,
            answer: answer.into(),
            truncated: false,
            tools: 2,
        }
    }
    fn request_read(engine: &mut Engine<Memory>, id: u64, at: u64) -> ObservationJob {
        let request = Request::Observe {
            guard: guard(engine, "observe"),
            id,
        };
        engine.handle(&request, &clock(at), false).unwrap();
        engine.begin_observation(&clock(at)).unwrap().unwrap()
    }
    fn observe(engine: &mut Engine<Memory>, id: u64, answer: &str, at: u64) -> u64 {
        let job = request_read(engine, id, at);
        engine
            .finish_observation(&job, data(answer), &clock(at))
            .unwrap();
        engine.state.tasks[find(&engine.state, id).unwrap()]
            .read
            .as_ref()
            .unwrap()
            .observation_id
            .unwrap()
    }
    fn claim(engine: &Engine<Memory>, id: u64, observation_id: u64) -> Request {
        Request::ClaimSpeech {
            guard: guard(engine, "claim"),
            id,
            observation_id,
            text: "The agent reports that its review is available.".into(),
            session_id: engine.session_id().into(),
        }
    }
    fn acknowledgement(engine: &Engine<Memory>, id: u64, observation_id: u64) -> Request {
        let task = &engine.state.tasks[find(&engine.state, id).unwrap()];
        let speech = task.observations[find_observation(task, observation_id).unwrap()]
            .speech
            .as_ref()
            .unwrap();
        Request::AckSpeech {
            guard: guard(engine, "ack"),
            id,
            observation_id,
            claim_id: speech.claim_id,
            text_digest: speech.text_digest.clone(),
            session_id: engine.session_id().into(),
            played: true,
        }
    }
    fn dispatch(engine: &Engine<Memory>, id: u64) -> DispatchState {
        engine.state.tasks[find(&engine.state, id).unwrap()]
            .dispatch
            .state
    }
    fn stored(memory: &Memory) -> State {
        serde_json::from_slice(memory.0.borrow().bytes.as_ref().unwrap()).unwrap()
    }

    #[test]
    fn bus_tasks_only_finishes_after_the_answer_and_keeps_words_private() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 10);
        assert_eq!(engine.action_states()[&id], ("working", None));
        let job = request_read(&mut engine, id, 20);
        let mut question = data("");
        question.state = "needs-input".into();
        question.ask = Some("private question".into());
        engine
            .finish_observation(&job, question, &clock(20))
            .unwrap();
        let (phase, key) = engine.action_states()[&id];
        assert_eq!(phase, "question");
        assert!(key.is_some());
        let answer = observe(&mut engine, id, "private answer", 30);
        assert_eq!(engine.action_states()[&id], ("answered", Some(answer)));
        let read = engine
            .handle(
                &Request::GetObservation {
                    id,
                    observation_id: answer,
                },
                &clock(31),
                false,
            )
            .unwrap();
        assert!(read.to_string().contains("private answer"));
        assert!(!format!("{:?}", engine.action_states()).contains("private"));
    }

    #[test]
    fn no_news_is_immutable_survives_restart_and_keeps_the_answer_readable() {
        for choice in [None, Some(false), Some(true)] {
            let (mut engine, memory) = opened();
            let mut wire = serde_json::to_value(preparation(&engine, "Plan my evening.")).unwrap();
            assert!(
                wire.get("no_news").is_none(),
                "legacy request stays unchanged"
            );
            if let Some(value) = choice {
                wire["no_news"] = value.into();
            }
            let request = Request::parse(&serde_json::to_vec(&wire).unwrap()).unwrap();
            let reply = engine.handle(&request, &clock(1), true).unwrap();
            assert_eq!(engine.handle(&request, &clock(2), true).unwrap(), reply);
            let id = reply["id"].as_u64().unwrap();
            let mut changed = request.clone();
            if let Request::Prepare { no_news, .. } = &mut changed {
                *no_news = !*no_news;
            }
            assert_eq!(
                engine.handle(&changed, &clock(2), true).unwrap_err().code,
                "request_conflict"
            );
            engine
                .handle(&confirmation(&engine, id), &clock(3), true)
                .unwrap();
            let launch = engine.begin_launch(&clock(4)).unwrap().unwrap();
            assert_eq!(launch.launch.prompt, "Plan my evening.");
            engine
                .finish_launch(
                    id,
                    LaunchOutcome::Created {
                        agent_id: AGENT.into(),
                    },
                    &clock(5),
                )
                .unwrap();
            let observation = observe(&mut engine, id, "Dinner, then a walk.", 6);
            let wanted = choice == Some(true);
            assert_eq!(stored(&memory).tasks[0].no_news, wanted);
            let raw: Value =
                serde_json::from_slice(memory.0.borrow().bytes.as_ref().unwrap()).unwrap();
            assert_eq!(
                raw["tasks"][0].get("no_news"),
                wanted.then_some(&Value::Bool(true))
            );
            let mut recovered =
                Engine::open(memory, targets(), STORE, RESTART, &clock(10)).unwrap();
            let task = recovered
                .handle(&Request::GetTask { id }, &clock(11), false)
                .unwrap();
            assert_eq!(
                task["task"].get("no_news"),
                wanted.then_some(&Value::Bool(true))
            );
            let list = recovered
                .handle(
                    &Request::List {
                        after_id: 0,
                        limit: 8,
                    },
                    &clock(11),
                    false,
                )
                .unwrap();
            assert_eq!(
                list["items"][0].get("no_news"),
                wanted.then_some(&Value::Bool(true))
            );
            let answer = recovered
                .handle(
                    &Request::GetObservation {
                        id,
                        observation_id: observation,
                    },
                    &clock(11),
                    false,
                )
                .unwrap();
            assert_eq!(answer["data"]["answer"], "Dinner, then a walk.");
        }
    }

    #[test]
    fn preparation_is_immutable_and_exact_retry_is_a_receipt_not_another_task() {
        let (mut engine, memory) = opened();
        let request = preparation(&engine, "Check the parser.");
        let response = engine.handle(&request, &clock(10), false).unwrap();
        assert_eq!(
            engine.handle(&request, &clock(20), false).unwrap(),
            response
        );
        assert_eq!(engine.state.tasks.len(), 1);
        assert_eq!(memory.0.borrow().writes, 2);
        let original = engine.state.tasks[0].launch.clone();
        engine.targets.get_mut("desk").unwrap().project = "different-project".into();
        engine
            .handle(&confirmation(&engine, 1), &clock(30), true)
            .unwrap();
        assert_eq!(
            engine.begin_launch(&clock(40)).unwrap().unwrap().launch,
            original
        );
        assert_eq!(response["completion"], "unverified");
    }

    #[test]
    fn guards_refuse_changed_retry_old_revision_and_wrong_store() {
        let (mut engine, _) = opened();
        let request = preparation(&engine, "Original");
        engine.handle(&request, &clock(0), false).unwrap();
        let mut changed = request.clone();
        if let Request::Prepare { text, .. } = &mut changed {
            *text = "Changed".into();
        }
        assert_eq!(
            engine.handle(&changed, &clock(0), false).unwrap_err().code,
            "request_conflict"
        );
        let mut stale = preparation(&engine, "Another");
        if let Request::Prepare { guard, .. } = &mut stale {
            guard.revision = 0;
        }
        assert_eq!(
            engine.handle(&stale, &clock(0), false).unwrap_err().code,
            "conflict"
        );
        if let Request::Prepare { guard, .. } = &mut stale {
            guard.store_id = RESTART.into();
        }
        assert_eq!(
            engine.handle(&stale, &clock(0), false).unwrap_err().code,
            "bad_guard"
        );
        assert_eq!(engine.state.tasks.len(), 1);
    }

    #[test]
    fn trusted_confirmation_binds_digest_session_and_exact_expiry() {
        let (mut engine, _) = opened();
        let id = prepare(&mut engine, 100);
        let original = confirmation(&engine, id);
        assert_eq!(
            engine
                .handle(&original, &clock(101), false)
                .unwrap_err()
                .code,
            "untrusted"
        );
        let mut altered = original.clone();
        if let Request::Confirm {
            prepared_digest, ..
        } = &mut altered
        {
            *prepared_digest = "0".repeat(64);
        }
        assert_eq!(
            engine.handle(&altered, &clock(101), true).unwrap_err().code,
            "stale_confirmation"
        );
        if let Request::Confirm { session_id, .. } = &mut altered {
            *session_id = RESTART.into();
        }
        assert_eq!(
            engine.handle(&altered, &clock(101), true).unwrap_err().code,
            "stale_session"
        );
        engine
            .handle(&original, &clock(100 + CONFIRM_MS - 1), true)
            .unwrap();
        // Queued, it lives [`QUEUED_MS`] from its prepare (#8105's hold).
        engine.tick(&clock(100 + QUEUED_MS - 1)).unwrap();
        assert_eq!(dispatch(&engine, id), DispatchState::Queued);
        assert!(
            engine
                .begin_launch(&clock(100 + QUEUED_MS))
                .unwrap()
                .is_none()
        );
        assert_eq!(dispatch(&engine, id), DispatchState::Invalidated);
        assert_eq!(
            engine.state.tasks[0].dispatch.code.as_deref(),
            Some("expired")
        );
    }

    #[test]
    fn automatic_expiry_preserves_last_mutation_receipt_but_never_requeues_it() {
        let (mut engine, _) = opened();
        let id = prepare(&mut engine, 0);
        let request = confirmation(&engine, id);
        let receipt = engine.handle(&request, &clock(0), true).unwrap();
        engine.tick(&clock(QUEUED_MS)).unwrap();
        assert_eq!(
            engine.handle(&request, &clock(QUEUED_MS), true).unwrap(),
            receipt
        );
        assert_eq!(dispatch(&engine, id), DispatchState::Invalidated);
        assert!(engine.begin_launch(&clock(QUEUED_MS)).unwrap().is_none());
    }

    /// #8601: a queued task lives [`QUEUED_MS`] from its prepare, so one
    /// held for OpenClaw's cold Gateway (about 220 s) is still handed over.
    /// Its store checks and opens again at a restart, written as schema 9
    /// (a build before would refuse an attempt past `expires_monotonic_ms`
    /// and sets it aside instead); a store whose attempts are all within
    /// [`CONFIRM_MS`] keeps its old schema, so a rollback reads it. An
    /// attempt past [`QUEUED_MS`] is refused.
    #[test]
    fn a_queued_task_held_past_the_confirm_bound_is_launched_and_its_store_checks() {
        let (mut engine, memory) = opened();
        let early = accepted(&mut engine, 0);
        assert_eq!(engine.state.schema, OLDEST_SCHEMA, "an old-shaped store");
        let held = queued(&mut engine, 1_000);
        engine.tick(&clock(1_000 + CONFIRM_MS)).unwrap();
        assert_eq!(dispatch(&engine, held), DispatchState::Queued);
        let job = engine
            .begin_launch(&clock(221_000))
            .unwrap()
            .expect("handed over at 220 s");
        assert_eq!(job.task_id, held);
        engine
            .finish_launch(
                held,
                LaunchOutcome::NotSent {
                    code: "openclaw_gateway_not_ready".into(),
                },
                &clock(221_001),
            )
            .unwrap();
        assert_eq!(engine.state.schema, 9);
        engine.state.check().unwrap();
        let recovered = Engine::open(memory, targets(), STORE, RESTART, &clock(222_000)).unwrap();
        assert_eq!(dispatch(&recovered, early), DispatchState::Accepted);
        assert_eq!(dispatch(&recovered, held), DispatchState::NotSent);
        let attempted_at = |at: u64| {
            let mut late = recovered.state.clone();
            late.saved_at.monotonic_ms = at + 10;
            let index = find(&late, held).unwrap();
            let task = &mut late.tasks[index];
            for audit in [
                task.dispatch.attempted.as_mut(),
                task.dispatch.finished.as_mut(),
            ]
            .into_iter()
            .flatten()
            {
                audit.monotonic_ms = at;
            }
            task.updated.monotonic_ms = at;
            late.check()
        };
        let past = 1_000 + QUEUED_MS;
        assert!(attempted_at(past - 1).is_ok(), "within its queued life");
        assert!(
            attempted_at(past).is_err(),
            "attempted past its queued life"
        );
    }

    /// #8601's family (lamp-ee17, task 85): a task whose agent's run is
    /// gone (`observe_failed`, read after read) is ended as failed once
    /// [`GONE_READS`] reads in a row found it gone over [`GONE_AFTER_MS`]:
    /// its agent's last reading is `failed`, kept once, so it is settled,
    /// no longer watched nor counted as work under way, and told once. A
    /// gone read followed by a good one starts the count again, and the
    /// count holds across a restart.
    #[test]
    fn a_task_whose_run_stays_gone_is_ended_failed_once_across_a_restart() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        let gone = |engine: &mut Engine<Memory>, at: u64| {
            let job = request_read(engine, id, at);
            engine
                .observation_failed(&job, HARNESS_GONE, &clock(at))
                .unwrap();
        };
        let failed = |engine: &Engine<Memory>| {
            engine.state.tasks[find(&engine.state, id).unwrap()]
                .observations
                .iter()
                .filter(|o| o.data.state == "failed")
                .count()
        };
        let watched = |engine: &Engine<Memory>, at: u64| {
            engine
                .watched(&clock(at))
                .iter()
                .any(|task| task.task_id == id)
        };
        // A transient failure, then a good read: the row starts again.
        gone(&mut engine, 1_000);
        gone(&mut engine, 121_000);
        let job = request_read(&mut engine, id, 241_000);
        let working = Observation {
            state: "working".into(),
            ..data("")
        };
        engine
            .finish_observation(&job, working, &clock(241_000))
            .unwrap();
        gone(&mut engine, 400_000);
        gone(&mut engine, 520_000);
        assert_eq!(failed(&engine), 0, "a good read between: not ended");
        assert!(watched(&engine, 520_000));
        // Restarted: the row is kept.
        let mut engine = Engine::open(memory, targets(), STORE, RESTART, &clock(600_000)).unwrap();
        engine.close_told(true);
        // The third in a row, 360 s after the first: ended, failed, once.
        gone(&mut engine, 760_000);
        assert_eq!(failed(&engine), 1);
        assert_eq!(dispatch(&engine, id), DispatchState::Accepted);
        assert!(!watched(&engine, 760_000), "no longer watched");
        engine.state.check().unwrap();
        // Three in a row inside the bound are not enough.
        let (mut early, _) = opened();
        let early_id = accepted(&mut early, 0);
        for at in [1_000, 61_000, 121_000, 181_000] {
            let job = request_read(&mut early, early_id, at);
            early
                .observation_failed(&job, HARNESS_GONE, &clock(at))
                .unwrap();
        }
        assert!(
            early
                .watched(&clock(181_000))
                .iter()
                .any(|task| task.task_id == early_id),
            "inside {GONE_AFTER_MS} ms: still watched"
        );
    }

    /// lamp-ee17's task 85: an Accepted task hours old, its store written
    /// before the gone count existed (no `gone`), reloaded after a
    /// restart. The count starts fresh with the first read after it; reads
    /// every 120 s end it at the first one 5 min or more after the first,
    /// as `failed`, in a store `check` and `save` accept, and its work
    /// record says failed, no longer work under way.
    #[test]
    fn an_old_accepted_task_whose_run_is_gone_ends_failed_after_a_restart() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        assert!(engine.state.tasks[0].gone.is_none());
        let start = 4 * 3_600_000;
        let mut engine = Engine::open(memory, targets(), STORE, RESTART, &clock(start)).unwrap();
        engine.close_told(true);
        let mut ended_at = None;
        for read in 1..=6 {
            let at = start + read * 120_000;
            let job = request_read(&mut engine, id, at);
            engine
                .observation_failed(&job, HARNESS_GONE, &clock(at))
                .unwrap();
            let task = &engine.state.tasks[find(&engine.state, id).unwrap()];
            if task.observations.iter().any(|o| o.data.state == "failed") {
                ended_at = Some(read);
                break;
            }
        }
        // Reads 1-3 (0, 120, 240 s from the first) are within 5 min; read 4
        // at 360 s ends it.
        assert_eq!(ended_at, Some(4));
        engine.state.check().unwrap();
        let at = start + 4 * 120_000;
        assert!(engine.watched(&clock(at)).is_empty());
        let works = engine.works(&clock(at), None);
        let work = works.iter().find(|work| work.task_id == id).unwrap();
        assert_eq!(work.state, Some(crate::works::State::Failed));
        // Restarted again: still ended, one `failed` reading, never read
        // nor ended a second time.
        let memory = engine.persistence.clone();
        let again = Engine::open(memory, targets(), STORE, SESSION, &clock(at + 60_000)).unwrap();
        let task = &again.state.tasks[find(&again.state, id).unwrap()];
        assert_eq!(
            task.observations
                .iter()
                .filter(|o| o.data.state == "failed")
                .count(),
            1
        );
        assert!(again.watched(&clock(at + 60_000)).is_empty());
    }

    /// lamp-ee17 task 91: a task settled idle with its answer and told,
    /// then a pai-tasks restart, then its run gone read after read (the
    /// follow's looks): it stays idle with its answer, is never ended as
    /// failed, and nothing new is kept to be told again.
    #[test]
    fn a_settled_and_told_task_whose_run_is_gone_is_never_ended_again() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        let observation = observe(&mut engine, id, "Vienna.", 10);
        engine
            .handle(&claim(&engine, id, observation), &clock(11), true)
            .unwrap();
        engine
            .handle(&acknowledgement(&engine, id, observation), &clock(12), true)
            .unwrap();
        let mut engine = Engine::open(memory, targets(), STORE, RESTART, &clock(60_000)).unwrap();
        engine.close_told(true);
        for read in 1..=6 {
            let at = 60_000 + read * 120_000;
            let job = request_read(&mut engine, id, at);
            engine
                .observation_failed(&job, HARNESS_GONE, &clock(at))
                .unwrap();
        }
        let task = &engine.state.tasks[find(&engine.state, id).unwrap()];
        assert_eq!(task.observations.len(), 1, "nothing new kept to tell");
        assert_eq!(task.observations[0].data.state, "idle");
        assert_eq!(task.observations[0].data.answer, "Vienna.");
        let works = engine.works(&clock(60_000 + 6 * 120_000), None);
        let work = works.iter().find(|work| work.task_id == id).unwrap();
        assert_eq!(work.answer.as_deref(), Some("Vienna."));
    }

    /// Twelve's P2 on #8666: a computer's task whose computer is offline
    /// (`harness show` refused `DISCONNECTED`, read `observe_failed`) for
    /// well over [`GONE_AFTER_MS`], read after read, is never ended as
    /// failed: it waits, and once the computer is back its answer is kept,
    /// once, to be told. Only Harness having no such agent
    /// ([`HARNESS_GONE`]) counts as gone.
    #[test]
    fn a_computer_offline_for_long_is_waited_out_and_its_answer_kept_once() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        for read in 1..=15 {
            let at = read * 120_000;
            let job = request_read(&mut engine, id, at);
            engine
                .observation_failed(&job, RUN_GONE, &clock(at))
                .unwrap();
        }
        let task = &engine.state.tasks[find(&engine.state, id).unwrap()];
        assert!(task.observations.is_empty(), "never ended while offline");
        assert!(task.gone.is_none(), "offline is not gone");
        assert!(
            engine
                .watched(&clock(30 * 60_000))
                .iter()
                .any(|task| task.task_id == id)
        );
        // Back: its answer read and kept once.
        observe(&mut engine, id, "Vienna.", 31 * 60_000);
        let task = &engine.state.tasks[find(&engine.state, id).unwrap()];
        assert_eq!(task.observations.len(), 1);
        assert_eq!(task.observations[0].data.state, "idle");
        assert_eq!(task.observations[0].data.answer, "Vienna.");
        assert!(!task.observations.iter().any(|o| o.data.state == "failed"));
    }

    #[test]
    fn attempt_is_durable_before_job_and_is_never_issued_twice() {
        let (mut engine, memory) = opened();
        let id = queued(&mut engine, 0);
        let job = engine.begin_launch(&clock(1)).unwrap().unwrap();
        assert_eq!(job.task_id, id);
        assert_eq!(
            stored(&memory).tasks[0].dispatch.state,
            DispatchState::Attempting
        );
        assert!(engine.begin_launch(&clock(2)).unwrap().is_none());
        let request = Request::Cancel {
            guard: guard(&engine, "cancel"),
            id,
        };
        assert_eq!(
            engine.handle(&request, &clock(2), false).unwrap_err().code,
            "already_attempted"
        );
    }

    #[test]
    fn failed_attempt_commit_releases_no_job_and_latches_failure() {
        for after in [false, true] {
            let (mut engine, memory) = opened();
            queued(&mut engine, 0);
            if after {
                memory.0.borrow_mut().fail_after = true;
            } else {
                memory.0.borrow_mut().fail_before = true;
            }
            assert_eq!(engine.begin_launch(&clock(1)).unwrap_err().code, "storage");
            assert!(engine.failed());
            assert_eq!(engine.begin_launch(&clock(2)).unwrap_err().code, "storage");
            memory.0.borrow_mut().fail_after = false;
            memory.0.borrow_mut().fail_before = false;
            let mut recovered = Engine::open(memory, targets(), STORE, RESTART, &clock(3)).unwrap();
            assert_eq!(
                dispatch(&recovered, 1),
                if after {
                    DispatchState::Uncertain
                } else {
                    DispatchState::Invalidated
                }
            );
            assert!(recovered.begin_launch(&clock(3)).unwrap().is_none());
        }
    }

    #[test]
    fn restart_invalidates_unattempted_work_and_marks_inflight_uncertain() {
        for phase in [
            DispatchState::Prepared,
            DispatchState::Queued,
            DispatchState::Attempting,
        ] {
            let (mut engine, memory) = opened();
            let id = prepare(&mut engine, 0);
            let request = confirmation(&engine, id);
            if phase != DispatchState::Prepared {
                engine.handle(&request, &clock(1), true).unwrap();
            }
            if phase == DispatchState::Attempting {
                engine.begin_launch(&clock(2)).unwrap();
            }
            let mut recovered = Engine::open(memory, targets(), STORE, RESTART, &clock(3)).unwrap();
            assert_eq!(
                dispatch(&recovered, id),
                if phase == DispatchState::Attempting {
                    DispatchState::Uncertain
                } else {
                    DispatchState::Invalidated
                }
            );
            assert_eq!(
                recovered
                    .handle(&request, &clock(3), true)
                    .unwrap_err()
                    .code,
                "stale_session"
            );
            assert!(recovered.begin_launch(&clock(3)).unwrap().is_none());
            assert_eq!(
                recovered
                    .finish_launch(
                        id,
                        LaunchOutcome::Created {
                            agent_id: AGENT.into()
                        },
                        &clock(3)
                    )
                    .unwrap_err()
                    .code,
                "stale_job"
            );
        }
    }

    /// A task the person said yes to, still queued when pai-tasks restarts
    /// (an update), ends `invalidated` `restart` with its yes kept and the
    /// end stamped at the restart, never sent: what the voice tells once as
    /// one that did not reach its agent. A second restart leaves it as it
    /// was, so the end the voice reads never moves. This pins what `open`
    /// already did before #8715; the voice's test is the one that fails
    /// without the change.
    #[test]
    fn a_queued_task_said_yes_to_ends_restart_with_its_yes_kept() {
        let (mut engine, memory) = opened();
        let id = queued(&mut engine, 1);
        let prepared = prepare(&mut engine, 2);
        drop(engine);
        let recovered =
            Engine::open(memory.clone(), targets(), STORE, RESTART, &clock(60_000)).unwrap();
        let ended = |engine: &Engine<Memory>, id: u64| {
            engine.state.tasks[find(&engine.state, id).unwrap()]
                .dispatch
                .clone()
        };
        let task = ended(&recovered, id);
        assert_eq!(task.state, DispatchState::Invalidated);
        assert_eq!(task.code.as_deref(), Some("restart"));
        assert!(task.confirmed.is_some());
        assert!(task.attempted.is_none());
        let finished = task.finished.clone().unwrap();
        assert_eq!(finished.monotonic_ms, 60_000);
        assert_eq!(finished.session_id, RESTART);
        // Never said yes to: no yes on record, so the voice keeps it unsaid.
        let unsaid = ended(&recovered, prepared);
        assert_eq!(unsaid.state, DispatchState::Invalidated);
        assert_eq!(unsaid.code.as_deref(), Some("restart"));
        assert!(unsaid.confirmed.is_none());
        drop(recovered);
        let again = Engine::open(
            memory,
            targets(),
            STORE,
            "55555555555555555555555555555555",
            &clock(120_000),
        )
        .unwrap();
        assert_eq!(ended(&again, id).finished, Some(finished));
    }

    #[test]
    fn final_dispatch_outcomes_never_automatically_resend() {
        for outcome in [
            LaunchOutcome::Created {
                agent_id: AGENT.into(),
            },
            LaunchOutcome::Pending {
                creation_id: "creation-key-00000001".into(),
            },
            LaunchOutcome::NotSent {
                code: "policy_refused".into(),
            },
            LaunchOutcome::Uncertain {
                code: "lost_reply".into(),
            },
        ] {
            let (mut engine, memory) = opened();
            let id = queued(&mut engine, 0);
            engine.begin_launch(&clock(0)).unwrap();
            engine.finish_launch(id, outcome, &clock(1)).unwrap();
            assert!(engine.begin_launch(&clock(2)).unwrap().is_none());
            let mut recovered = Engine::open(memory, targets(), STORE, RESTART, &clock(3)).unwrap();
            assert!(recovered.begin_launch(&clock(3)).unwrap().is_none());
            assert_eq!(recovered.summary()["completion"], "unverified");
        }
    }

    #[test]
    fn the_summary_says_whether_the_newest_hand_over_reached_harness() {
        for (outcome, said) in [
            (
                LaunchOutcome::Created {
                    agent_id: AGENT.into(),
                },
                "handed",
            ),
            (
                LaunchOutcome::Pending {
                    creation_id: "creation-key-00000001".into(),
                },
                "handed",
            ),
            (
                LaunchOutcome::NotSent {
                    code: "policy_refused".into(),
                },
                "failed",
            ),
            (
                LaunchOutcome::Uncertain {
                    code: "new_failed".into(),
                },
                "failed",
            ),
        ] {
            let (mut engine, memory) = opened();
            assert!(engine.summary()["last_handover"].is_null());
            let id = queued(&mut engine, 0);
            engine.begin_launch(&clock(0)).unwrap();
            engine.finish_launch(id, outcome, &clock(1)).unwrap();
            assert_eq!(engine.summary()["last_handover"], said);
            // A new run has not handed anything over yet.
            let recovered = Engine::open(memory, targets(), STORE, RESTART, &clock(3)).unwrap();
            assert!(recovered.summary()["last_handover"].is_null());
        }
    }

    #[test]
    fn malformed_launch_reply_is_uncertain_without_leaking_private_text() {
        let (mut engine, _) = opened();
        let id = queued(&mut engine, 0);
        engine.begin_launch(&clock(0)).unwrap();
        engine
            .finish_launch(
                id,
                LaunchOutcome::NotSent {
                    code: "secret error / account".into(),
                },
                &clock(0),
            )
            .unwrap();
        assert_eq!(dispatch(&engine, id), DispatchState::Uncertain);
        assert_eq!(
            engine.state.tasks[0].dispatch.code.as_deref(),
            Some("invalid_reply")
        );
        assert!(!engine.summary().to_string().contains("secret"));
    }

    #[test]
    fn cancellation_is_local_and_only_before_the_attempt() {
        for confirm in [false, true] {
            let (mut engine, _) = opened();
            let id = if confirm {
                queued(&mut engine, 0)
            } else {
                prepare(&mut engine, 0)
            };
            let request = Request::Cancel {
                guard: guard(&engine, "cancel"),
                id,
            };
            let reply = engine.handle(&request, &clock(1), false).unwrap();
            assert_eq!(reply["remote_cancelled"], false);
            assert_eq!(engine.handle(&request, &clock(2), false).unwrap(), reply);
            assert!(engine.begin_launch(&clock(2)).unwrap().is_none());
        }
    }

    fn stop(engine: &mut Engine<Memory>, id: u64, at: u64) -> Result<Value, Error> {
        let request = Request::Stop {
            guard: guard(engine, "stop"),
            id,
        };
        engine.handle(&request, &clock(at), true)
    }

    /// The `stop` op's reply word, as the voice reads it (`data.stop`).
    fn stop_word(reply: &Value) -> &str {
        assert_eq!(reply["data"]["id"], reply["id"], "{reply}");
        assert_eq!(reply["data"]["stop"], reply["stop"], "{reply}");
        reply["data"]["stop"].as_str().unwrap()
    }

    /// The person's "stop that task" before it began (prepared, or queued
    /// for its yes's hand-over): dropped as `cancel` drops it, `not_started`,
    /// the same answer to the same request again, never handed over.
    #[test]
    fn a_stop_before_the_task_began_is_not_started() {
        let parsed = Request::parse(
            br#"{"op":"stop","guard":{"store_id":"s","revision":0,"request_id":"r"},"id":1}"#,
        )
        .unwrap();
        assert_eq!(parsed.name(), "stop");
        assert!(parsed.trusted() && parsed.guard().is_some());
        for confirm in [false, true] {
            let (mut engine, _) = opened();
            let id = if confirm {
                queued(&mut engine, 0)
            } else {
                prepare(&mut engine, 0)
            };
            let request = Request::Stop {
                guard: guard(&engine, "stop"),
                id,
            };
            let reply = engine.handle(&request, &clock(1), true).unwrap();
            assert_eq!(stop_word(&reply), "not_started");
            assert_eq!(reply["id"], id);
            assert_eq!(dispatch(&engine, id), DispatchState::Cancelled);
            assert_eq!(engine.handle(&request, &clock(2), true).unwrap(), reply);
            assert!(engine.begin_launch(&clock(2)).unwrap().is_none());
        }
    }

    /// A stop of a task Harness has on another computer: `remote`, nothing
    /// sent anywhere, the
    /// store as it was. One unknown or already over: `not_running`.
    #[test]
    fn a_stop_of_a_harness_task_is_remote_and_of_an_ended_one_not_running() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 10);
        // A lamp session that does not own the task's agent.
        let (lamp, _turn) = crate::direct::tests::lamp_running(pai_agent_gateway::Engine::Openclaw);
        crate::direct::set_test_lamp(Some(lamp.direct.clone()));
        let revision = engine.revision();
        let reply = stop(&mut engine, id, 20);
        let unknown = stop(&mut engine, 999, 20);
        crate::direct::set_test_lamp(None);
        let reply = reply.unwrap();
        assert_eq!(stop_word(&reply), "remote");
        assert_eq!(engine.revision(), revision);
        assert!(lamp.fake.aborted().is_empty());
        assert_eq!(dispatch(&engine, id), DispatchState::Accepted);
        assert_eq!(stop_word(&unknown.unwrap()), "not_running");
        // Finished with an answer: over.
        observe(&mut engine, id, "Lumi, Sunny and Archie.", 30);
        assert_eq!(
            stop_word(&stop(&mut engine, id, 40).unwrap()),
            "not_running"
        );
    }

    /// A task handed to the lamp's own OpenClaw or Hermes directly, at
    /// work: the store's `stop` says it is the direct session's
    /// (`stopping`, its agent), and the service finishes it there
    /// (`direct::stop_finish`, as `runtime`'s owner does on a thread of
    /// its own): aborted, confirmed, `stopped`. Its end is read into the
    /// store as `stopped` with `stopped_by_person`, which "tasks now" and
    /// the work record give as its `reason`: over, never failed. The
    /// kept session is never reset.
    #[test]
    fn a_stop_of_a_running_direct_task_is_stopped_by_the_person() {
        for engine_kind in [
            pai_agent_gateway::Engine::Openclaw,
            pai_agent_gateway::Engine::Hermes,
        ] {
            let (mut engine, _) = opened();
            let (lamp, agent) = crate::direct::tests::lamp_running(engine_kind);
            let id = queued(&mut engine, 10);
            engine.begin_launch(&clock(10)).unwrap().unwrap();
            engine
                .finish_launch(
                    id,
                    LaunchOutcome::Joined {
                        agent_id: agent.clone(),
                        session: None,
                    },
                    &clock(10),
                )
                .unwrap();
            crate::direct::set_test_lamp(Some(lamp.direct.clone()));
            let reply = stop(&mut engine, id, 20).unwrap();
            assert_eq!(reply["stop"], crate::direct::STOPPING, "{reply}");
            let reply = crate::direct::stop_finish(reply, std::time::Duration::from_secs(5));
            assert_eq!(stop_word(&reply), "stopped", "{engine_kind:?}");
            assert!(reply.get("agent").is_none(), "{reply}");
            assert_eq!(lamp.fake.aborted().len(), 1);
            assert_eq!(lamp.fake.resets(), 0);
            // The store reads the end at once, as the service's turn does.
            let mut pushed = std::collections::BTreeSet::new();
            engine.push_direct_ended(&clock(30), &mut pushed).unwrap();
            let job = engine.begin_observation(&clock(30)).unwrap().unwrap();
            let seen = lamp.direct.observe(&agent).unwrap();
            engine.finish_observation(&job, seen, &clock(31)).unwrap();
            // Asked again (the voice's retry after a timeout, the
            // Reviewer-lead's P3 1 on #8996): the person's stop ended it,
            // so `stopped`, never `not_running`; before its end is read
            // into the store too.
            let again = stop(&mut engine, id, 32);
            crate::direct::set_test_lamp(None);
            assert_eq!(stop_word(&again.unwrap()), "stopped");
            let task = &engine.state.tasks[find(&engine.state, id).unwrap()];
            let newest = &task.observations.last().unwrap().data;
            assert_eq!(newest.state, "stopped");
            assert_eq!(newest.answer, crate::direct::STOPPED_BY_PERSON);
            assert_eq!(task.observations.len(), 1, "one end");
            let recent = engine.recent(&clock(33));
            assert_eq!(recent[0].settled.as_deref(), Some("stopped"));
            assert_eq!(
                recent[0].reason.as_deref(),
                Some(crate::direct::STOPPED_BY_PERSON)
            );
            let works = engine.works(&clock(33), None);
            assert_eq!(works[0].state, Some(crate::works::State::Stopped));
            assert_eq!(
                works[0].reason.as_deref(),
                Some(crate::direct::STOPPED_BY_PERSON)
            );
            assert_eq!(works[0].answer, None);
        }
    }

    /// A stop the engine never confirms: `unconfirmed` at the bound, the
    /// task not marked stopped (its agent still at work).
    #[test]
    fn a_stop_never_confirmed_is_unconfirmed_and_the_task_runs_on() {
        let (mut engine, _) = opened();
        let (lamp, agent) = crate::direct::tests::lamp_running(pai_agent_gateway::Engine::Openclaw);
        lamp.fake.ignore_aborts();
        let id = queued(&mut engine, 10);
        engine.begin_launch(&clock(10)).unwrap().unwrap();
        engine
            .finish_launch(
                id,
                LaunchOutcome::Joined {
                    agent_id: agent.clone(),
                    session: None,
                },
                &clock(10),
            )
            .unwrap();
        crate::direct::set_test_lamp(Some(lamp.direct.clone()));
        let reply = stop(&mut engine, id, 20).unwrap();
        let reply = crate::direct::stop_finish(reply, std::time::Duration::from_millis(200));
        crate::direct::set_test_lamp(None);
        assert_eq!(stop_word(&reply), "unconfirmed");
        assert_eq!(lamp.direct.observe(&agent).unwrap().state, "working");
    }

    /// While a direct task runs, its looks move the store's revision on, so
    /// the guard the voice read a moment before is stale. The person's stop
    /// still takes: a stop names its task by id and is the same whatever
    /// changed meanwhile, so it never needs a fresh revision. Its request
    /// id and receipt still hold: the same request again is the same answer.
    #[test]
    fn a_stop_with_a_stale_revision_still_stops_a_running_direct_task() {
        let (mut engine, _) = opened();
        let (lamp, agent) = crate::direct::tests::lamp_running(pai_agent_gateway::Engine::Openclaw);
        let id = queued(&mut engine, 10);
        engine.begin_launch(&clock(10)).unwrap().unwrap();
        engine
            .finish_launch(
                id,
                LaunchOutcome::Joined {
                    agent_id: agent.clone(),
                    session: None,
                },
                &clock(10),
            )
            .unwrap();
        let stale = guard(&engine, "stop");
        // A look at the running task: the revision moves on.
        let job = request_read(&mut engine, id, 12);
        let seen = lamp.direct.observe(&agent).unwrap();
        assert_eq!(seen.state, "working");
        engine.finish_observation(&job, seen, &clock(13)).unwrap();
        assert_ne!(engine.revision(), stale.revision);
        crate::direct::set_test_lamp(Some(lamp.direct.clone()));
        let request = Request::Stop { guard: stale, id };
        let reply = engine.handle(&request, &clock(20), true);
        crate::direct::set_test_lamp(None);
        let reply = reply.unwrap();
        assert_eq!(reply["stop"], crate::direct::STOPPING, "{reply}");
        // Another store's guard is still refused.
        let mut other = guard(&engine, "stop-other");
        other.store_id = "ffffffffffffffffffffffffffffffff".into();
        assert_eq!(
            engine
                .handle(&Request::Stop { guard: other, id }, &clock(21), true)
                .unwrap_err()
                .code,
            "bad_guard"
        );
    }

    /// A stale stop of a task not yet begun drops it as a fresh one does,
    /// and the same request again is the same receipt, never a second drop.
    #[test]
    fn a_stale_stop_before_the_task_began_is_not_started_once() {
        let (mut engine, _) = opened();
        let id = queued(&mut engine, 0);
        let stale = guard(&engine, "stop");
        prepare(&mut engine, 1);
        assert_ne!(engine.revision(), stale.revision);
        let request = Request::Stop { guard: stale, id };
        let reply = engine.handle(&request, &clock(2), true).unwrap();
        assert_eq!(stop_word(&reply), "not_started");
        assert_eq!(dispatch(&engine, id), DispatchState::Cancelled);
        assert_eq!(engine.handle(&request, &clock(3), true).unwrap(), reply);
    }

    /// The service's finish of a stop whose agent no turn here owns (its
    /// run pruned, or another session's): `not_running`, the agent gone
    /// from the reply.
    #[test]
    fn a_stop_finish_of_an_unknown_agent_is_not_running() {
        crate::direct::set_test_lamp(None);
        let mut body = stop_body(5, crate::direct::STOPPING);
        body["agent"] = "lamp-nobody".into();
        let reply = crate::direct::stop_finish(body, std::time::Duration::from_millis(50));
        assert_eq!(stop_word(&reply), "not_running");
        assert!(reply.get("agent").is_none(), "{reply}");
    }

    /// A stop while the task is being handed over (`attempting`), or its
    /// hand-over is being checked (`uncertain`): `busy`, the store as it
    /// was.
    #[test]
    fn a_stop_while_the_hand_over_is_under_way_is_busy() {
        let (mut engine, memory) = opened();
        let id = queued(&mut engine, 0);
        engine.begin_launch(&clock(1)).unwrap().unwrap();
        assert_eq!(dispatch(&engine, id), DispatchState::Attempting);
        let revision = engine.revision();
        assert_eq!(stop(&mut engine, id, 2).unwrap_err().code, "busy");
        assert_eq!(engine.revision(), revision);
        let mut recovered = Engine::open(memory, targets(), STORE, RESTART, &clock(3)).unwrap();
        assert_eq!(dispatch(&recovered, id), DispatchState::Uncertain);
        assert_eq!(stop(&mut recovered, id, 4).unwrap_err().code, "busy");
        assert_eq!(dispatch(&recovered, id), DispatchState::Uncertain);
    }

    /// A task on the lamp's own agent with no direct session here (its
    /// switch off, so Harness has it on the lamp): never "on your
    /// computer", and never "finished" while it may be at work. It is
    /// `cannot_stop`, nothing sent. With the direct session on and the run
    /// gone here (from before a restart), still `cannot_stop`: no end was
    /// read, so it may be at work (the Reviewer's P2 6 on #8996); once its
    /// end is read, `not_running`.
    #[test]
    fn a_stop_of_a_lamp_task_without_its_direct_session_cannot_stop() {
        let (mut engine, id) = lamp_accepted(EngineKind::Openclaw, 10);
        crate::direct::set_test_lamp(None);
        let revision = engine.revision();
        assert_eq!(
            stop_word(&stop(&mut engine, id, 20).unwrap()),
            "cannot_stop"
        );
        assert_eq!(engine.revision(), revision);
        assert_eq!(dispatch(&engine, id), DispatchState::Accepted);
        let (lamp, _turn) = crate::direct::tests::lamp_running(pai_agent_gateway::Engine::Openclaw);
        crate::direct::set_test_lamp(Some(lamp.direct.clone()));
        let reply = stop(&mut engine, id, 21);
        assert_eq!(stop_word(&reply.unwrap()), "cannot_stop");
        assert!(lamp.fake.aborted().is_empty());
        observe(&mut engine, id, "Apples, bananas.", 30);
        let reply = stop(&mut engine, id, 40);
        crate::direct::set_test_lamp(None);
        assert_eq!(stop_word(&reply.unwrap()), "not_running");
    }

    /// The Reviewer's P2 6 on #8996: a lamp task in a named session
    /// (`docs`), which bypasses the direct path for Harness, accepted with
    /// Harness's agent id and nothing read yet, while the direct session is
    /// on: `cannot_stop`, never `not_running`; nothing aborted.
    #[test]
    fn a_stop_of_a_lamp_task_in_a_named_session_cannot_stop() {
        let (mut engine, id) = lamp_launched_in(
            EngineKind::Openclaw,
            10,
            Some("docs"),
            LaunchOutcome::Created {
                agent_id: AGENT.into(),
            },
        );
        assert_eq!(dispatch(&engine, id), DispatchState::Accepted);
        let (lamp, _turn) = crate::direct::tests::lamp_running(pai_agent_gateway::Engine::Openclaw);
        crate::direct::set_test_lamp(Some(lamp.direct.clone()));
        let revision = engine.revision();
        let reply = stop(&mut engine, id, 20);
        crate::direct::set_test_lamp(None);
        assert_eq!(stop_word(&reply.unwrap()), "cannot_stop");
        assert_eq!(engine.revision(), revision);
        assert!(lamp.fake.aborted().is_empty());
    }

    /// The Reviewer's P2 5 on #8996: a confirmed task waiting in the
    /// dispatch queue (a cold gateway) is in "tasks now" through
    /// `Engine::recent` and `Now::body`, as `"state":"queued"`, so the
    /// person's stop finds it; that stop says `not_started` and it is
    /// never launched; then it leaves the record. One only prepared is not
    /// in it.
    #[test]
    fn a_confirmed_queued_task_is_in_tasks_now_and_its_stop_prevents_the_launch() {
        let (mut engine, _) = opened();
        let prepared = prepare(&mut engine, 0);
        let id = queued(&mut engine, 1);
        assert_eq!(dispatch(&engine, id), DispatchState::Queued);
        let tracker = crate::progress::Tracker::started(1);
        let mut now = crate::now::Now::new();
        now.refresh(&engine.recent(&clock(2)), &tracker, 1_000);
        let body = now.body(1_000);
        let tasks = body["tasks"].as_array().unwrap();
        assert_eq!(tasks.len(), 1, "{body}");
        assert_eq!(tasks[0]["task"], id);
        assert_eq!(tasks[0]["state"], "queued", "{body}");
        assert_ne!(tasks[0]["task"], prepared);
        let reply = stop(&mut engine, id, 3).unwrap();
        assert_eq!(stop_word(&reply), "not_started");
        assert!(engine.begin_launch(&clock(4)).unwrap().is_none());
        now.refresh(&engine.recent(&clock(5)), &tracker, 2_000);
        assert!(now.body(2_000)["tasks"].as_array().unwrap().is_empty());
    }

    /// A task for the lamp's own agent still being created by Harness
    /// (`Pending`, no direct session yet): never "on your computer", and
    /// never "finished". It is `cannot_stop`, nothing sent, the store as it
    /// was.
    #[test]
    fn a_stop_of_a_pending_lamp_task_cannot_stop() {
        let (mut engine, id) = lamp_launched(
            EngineKind::Openclaw,
            10,
            LaunchOutcome::Pending {
                creation_id: "creation-key-00000001".into(),
            },
        );
        assert_eq!(dispatch(&engine, id), DispatchState::Pending);
        crate::direct::set_test_lamp(None);
        let revision = engine.revision();
        assert_eq!(
            stop_word(&stop(&mut engine, id, 20).unwrap()),
            "cannot_stop"
        );
        assert_eq!(engine.revision(), revision);
        assert_eq!(dispatch(&engine, id), DispatchState::Pending);
    }

    #[test]
    fn pending_creation_is_unresolved_and_cannot_be_observed_by_name() {
        let (mut engine, _) = opened();
        let id = queued(&mut engine, 0);
        engine.begin_launch(&clock(0)).unwrap();
        engine
            .finish_launch(
                id,
                LaunchOutcome::Pending {
                    creation_id: "creation-key-00000001".into(),
                },
                &clock(0),
            )
            .unwrap();
        let request = Request::Observe {
            guard: guard(&engine, "observe"),
            id,
        };
        assert_eq!(
            engine.handle(&request, &clock(1), false).unwrap_err().code,
            "unresolved"
        );
        assert!(engine.begin_observation(&clock(1)).unwrap().is_none());
    }

    #[test]
    fn observations_are_explicit_exact_identity_and_current_job_only() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        assert!(engine.begin_observation(&clock(1)).unwrap().is_none());
        let job = request_read(&mut engine, id, 2);
        assert_eq!(job.agent_id, AGENT);
        assert_eq!(
            stored(&memory).tasks[0].read.as_ref().unwrap().state,
            ReadState::Attempting
        );
        let mut other = job.clone();
        other.request_id += 1;
        assert_eq!(
            engine
                .finish_observation(&other, data("wrong job"), &clock(3))
                .unwrap_err()
                .code,
            "stale_job"
        );
        let mut wrong = data("wrong agent");
        wrong.agent_id = "22222222-2222-4222-8222-222222222222".into();
        engine.finish_observation(&job, wrong, &clock(3)).unwrap();
        assert_eq!(
            engine.state.tasks[0].read.as_ref().unwrap().code.as_deref(),
            Some("invalid_reply")
        );
        assert!(engine.state.tasks[0].observations.is_empty());
        assert_eq!(
            engine
                .finish_observation(&job, data("late"), &clock(4))
                .unwrap_err()
                .code,
            "stale_job"
        );
    }

    /// #6577: a task handed to the lamp's own `engine`, accepted at `at`.
    fn lamp_accepted(engine_kind: EngineKind, at: u64) -> (Engine<Memory>, u64) {
        lamp_launched(
            engine_kind,
            at,
            LaunchOutcome::Created {
                agent_id: AGENT.into(),
            },
        )
    }

    /// A task for the lamp's own agent, its launch finished with `outcome`.
    fn lamp_launched(
        engine_kind: EngineKind,
        at: u64,
        outcome: LaunchOutcome,
    ) -> (Engine<Memory>, u64) {
        lamp_launched_in(engine_kind, at, None, outcome)
    }

    /// [`lamp_launched`] in the named `session`, if any.
    fn lamp_launched_in(
        engine_kind: EngineKind,
        at: u64,
        session: Option<&str>,
        outcome: LaunchOutcome,
    ) -> (Engine<Memory>, u64) {
        let targets = BTreeMap::from([(
            crate::runtime::PAI_TARGET.to_owned(),
            Target {
                machine_id: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
                project: "lamp-project".into(),
                engine: engine_kind,
            },
        )]);
        let mut engine =
            Engine::open(Memory::default(), targets, STORE, SESSION, &clock(0)).unwrap();
        engine.close_told(true);
        let request = Request::Prepare {
            guard: guard(&engine, "prepare"),
            text: "List five fruits that are good when you're sick.".into(),
            target: crate::runtime::PAI_TARGET.into(),
            session: session.map(str::to_owned),
            no_news: false,
            engine: None,
        };
        let id = engine.handle(&request, &clock(at), false).unwrap()["id"]
            .as_u64()
            .unwrap();
        engine
            .handle(&confirmation(&engine, id), &clock(at), true)
            .unwrap();
        assert_eq!(
            engine.begin_launch(&clock(at)).unwrap().unwrap().task_id,
            id
        );
        engine.finish_launch(id, outcome, &clock(at)).unwrap();
        (engine, id)
    }

    /// What `show` reads of a harness that has not begun its task.
    fn not_begun() -> Observation {
        Observation {
            tools: 0,
            ..data("")
        }
    }

    /// The newest kept reading's state after a read of `seen` at `at`.
    fn read_as(engine: &mut Engine<Memory>, id: u64, seen: Observation, at: u64) -> String {
        let job = request_read(engine, id, at);
        engine.finish_observation(&job, seen, &clock(at)).unwrap();
        let task = &engine.state.tasks[find(&engine.state, id).unwrap()];
        task.observations.last().unwrap().data.state.clone()
    }

    /// #6577: the lamp's OpenClaw still idle with nothing asked, answered
    /// or used past the bound is a failure, told and then closed once with
    /// the reading it really gave; before the bound it is as it was read.
    #[test]
    fn a_lamp_openclaw_task_never_begun_past_the_bound_is_failed_and_closed() {
        let (mut engine, id) = lamp_accepted(EngineKind::Openclaw, 1_000);
        assert_eq!(read_as(&mut engine, id, not_begun(), 31_000), "idle");
        assert_eq!(
            read_as(
                &mut engine,
                id,
                not_begun(),
                1_000 + OPENCLAW_BEGIN_WITHIN_MS - 1
            ),
            "idle"
        );
        let at = 1_000 + OPENCLAW_BEGIN_WITHIN_MS;
        assert_eq!(read_as(&mut engine, id, not_begun(), at), "failed");
        let task = &engine.state.tasks[find(&engine.state, id).unwrap()];
        assert!(settled(&task.observations.last().unwrap().data));
        // Not told yet: left open until the lamp's own untold bound.
        assert!(engine.begin_close(&clock(at + 1)).unwrap().is_none());
        let job = engine
            .begin_close(&clock(at + UNTOLD_CLOSE_MS))
            .unwrap()
            .expect("the empty harness is closed");
        assert_eq!(job.answer, "");
        assert_eq!(job.asked, None);
    }

    /// #6577: a slow first prompt that shows up just before the bound, or a
    /// tool used, is a task begun: never failed after it.
    #[test]
    fn a_slow_real_first_prompt_is_never_taken_as_never_begun() {
        let (mut engine, id) = lamp_accepted(EngineKind::Openclaw, 0);
        let asked = Observation {
            ask: Some("List five fruits that are good when you're sick.".into()),
            state: "working".into(),
            ..not_begun()
        };
        assert_eq!(
            read_as(&mut engine, id, asked, OPENCLAW_BEGIN_WITHIN_MS - 1),
            "working"
        );
        assert_eq!(
            read_as(&mut engine, id, not_begun(), OPENCLAW_BEGIN_WITHIN_MS + 1),
            "idle"
        );
        let (mut engine, id) = lamp_accepted(EngineKind::Openclaw, 0);
        let used = Observation {
            tools: 1,
            ..not_begun()
        };
        assert_eq!(
            read_as(&mut engine, id, used, OPENCLAW_BEGIN_WITHIN_MS + 1),
            "idle"
        );
    }

    /// #560: the lamp's Hermes never begun is as it was read through a
    /// slow Harness start ([`START_WINDOW_MS`], not OpenClaw's bound), and a
    /// failure from then on, told as stopped.
    #[test]
    fn hermes_never_begun_past_the_start_window_is_failed() {
        let (mut engine, id) = lamp_accepted(EngineKind::Hermes, 0);
        assert_eq!(
            read_as(&mut engine, id, not_begun(), START_WINDOW_MS - 1),
            "idle"
        );
        assert_eq!(
            read_as(&mut engine, id, not_begun(), START_WINDOW_MS),
            "failed"
        );
    }

    /// #560: a computer's agent (Claude Code here) that accepted work and
    /// never began it is a failure past [`START_WINDOW_MS`], kept settled so
    /// the voice tells it once as stopped (its own test); until then it is
    /// as read. One that
    /// began (asked), or one accepted in an earlier boot, is never failed.
    #[test]
    fn a_computers_agent_never_begun_past_the_start_window_is_failed_and_told() {
        let mut engine = opened().0;
        let id = accepted(&mut engine, 0);
        assert_eq!(
            read_as(&mut engine, id, not_begun(), OPENCLAW_BEGIN_WITHIN_MS),
            "idle"
        );
        assert_eq!(
            read_as(&mut engine, id, not_begun(), START_WINDOW_MS - 1),
            "idle"
        );
        assert_eq!(
            read_as(&mut engine, id, not_begun(), START_WINDOW_MS),
            "failed"
        );
        let task = &engine.state.tasks[find(&engine.state, id).unwrap()];
        assert!(settled(&task.observations.last().unwrap().data));
        // Accepted in an earlier boot: how long ago is not known.
        let mut engine = opened().0;
        let id = accepted(&mut engine, 0);
        let index = find(&engine.state, id).unwrap();
        engine.state.tasks[index]
            .dispatch
            .finished
            .as_mut()
            .unwrap()
            .boot_id = "boot-earlier".into();
        assert_eq!(
            read_as(&mut engine, id, not_begun(), 2 * START_WINDOW_MS),
            "idle"
        );
        // Begun: asked, then idle with nothing more, is never failed.
        let mut engine = opened().0;
        let id = accepted(&mut engine, 0);
        let asked = Observation {
            ask: Some("Write a two-line poem about coffee.".into()),
            ..not_begun()
        };
        assert_eq!(read_as(&mut engine, id, asked, 2 * START_WINDOW_MS), "idle");
    }

    /// A task read in `state`, as Harness's `show` gives it (its `ask` is
    /// the task's own text), and its telling played: (`at`, `at + 2`).
    fn told(engine: &mut Engine<Memory>, state: &str, at: u64) -> u64 {
        let id = accepted(engine, 0);
        let job = request_read(engine, id, at);
        let mut answer = data("A poem about coffee, in poem.txt.");
        answer.state = state.into();
        answer.ask = Some("Write a two-line poem about coffee.".into());
        engine.finish_observation(&job, answer, &clock(at)).unwrap();
        let observation = engine.state.tasks[0]
            .read
            .as_ref()
            .unwrap()
            .observation_id
            .unwrap();
        engine
            .handle(&claim(engine, id, observation), &clock(at + 1), true)
            .unwrap();
        engine
            .handle(
                &acknowledgement(engine, id, observation),
                &clock(at + 2),
                true,
            )
            .unwrap();
        id
    }

    /// #4342: "tasks now" lists a task watched, and one settled in this
    /// boot with when it settled and whether and when it was told; one
    /// settled in an earlier boot cannot be dated and is left out. Listing
    /// changes nothing.
    #[test]
    fn recent_tasks_are_the_watched_and_those_settled_in_this_boot() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        let revision = engine.revision();
        let working = engine.recent(&clock(5));
        assert_eq!(
            working,
            vec![Recent {
                task_id: id,
                engine: "codex".into(),
                target: "desk".into(),
                watched: true,
                settled: None,
                settled_ago_ms: None,
                told: false,
                told_ago_ms: None,
                reason: None,
                queued: false,
            }]
        );
        assert_eq!(engine.revision(), revision);
        let (mut engine, _) = opened();
        let id = told(&mut engine, "idle", 10);
        let recent = engine.recent(&clock(1_010));
        assert_eq!(recent.len(), 1);
        let task = &recent[0];
        assert_eq!(task.task_id, id);
        assert!(!task.watched);
        assert_eq!(task.settled.as_deref(), Some("idle"));
        assert_eq!(task.settled_ago_ms, Some(1_000));
        assert!(task.told);
        assert_eq!(task.told_ago_ms, Some(998));
        let other = Clock {
            boot_id: "next-boot".into(),
            monotonic_ms: 1,
        };
        assert!(engine.recent(&other).is_empty());
    }

    /// #7930: a task handed over is on the work records from the store:
    /// queued, then working while Harness has it, then overwritten by its
    /// settled observation (done, its tools and its answer); one prepared
    /// only is not; one settled in an earlier boot is not.
    #[test]
    fn a_task_handed_over_is_on_the_work_records_queued_working_then_done() {
        use crate::works::{Board, State};
        let none = |_: u64| None;
        let mut board = Board::new();
        let (mut engine, _) = opened();
        let prepared = prepare(&mut engine, 0);
        assert!(engine.works(&clock(0), None).is_empty(), "prepared only");
        engine
            .handle(&confirmation(&engine, prepared), &clock(0), true)
            .unwrap();
        let queued = engine.works(&clock(0), None);
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].state, Some(State::Queued));
        board.tasks(&queued, none, 1_000);
        let id = prepared.to_string();
        let record = board.get(&id, 1_000).unwrap();
        assert_eq!(record["state"], "queued");
        assert_eq!(record["who"], "Codex");
        assert_eq!(
            record["words"],
            "Review this project without changing files."
        );
        // No agent yet: no session.
        assert_eq!(record["session"], Value::Null);
        engine.begin_launch(&clock(1)).unwrap().unwrap();
        engine
            .finish_launch(
                prepared,
                LaunchOutcome::Created {
                    agent_id: AGENT.into(),
                },
                &clock(1),
            )
            .unwrap();
        let working = engine.works(&clock(2), None);
        assert_eq!(working[0].state, None);
        board.tasks(&working, none, 2_000);
        let record = board.get(&id, 2_000).unwrap();
        assert_eq!(record["state"], "working");
        // Its machine and Harness agent, ids only.
        assert_eq!(
            record["session"],
            json!({"machine": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "agent": AGENT})
        );
        // The watch's read says idle once: the record says so.
        board.tasks(
            &working,
            |_| Some((Some(State::Idle), Some(1_900), false)),
            3_000,
        );
        assert_eq!(board.get(&id, 3_000).unwrap()["state"], "idle");
        observe(&mut engine, prepared, "Reviewed: two typos.", 40);
        // Read as it settled: its end the store's, at this read.
        let settled = engine.works(&clock(40), None);
        assert_eq!(settled[0].state, Some(State::Done));
        board.tasks(&settled, none, 41_000);
        let done = board.get(&id, 50_000).unwrap();
        assert_eq!(done["state"], "done");
        assert_eq!(done["done"], true);
        assert_eq!(done["tools"], 2);
        assert_eq!(done["answer"], "Reviewed: two typos.");
        assert_eq!(done["elapsed_s"], 40);
        assert_eq!(board.list(10, 50_000).len(), 1);
        let other = Clock {
            boot_id: "next-boot".into(),
            monotonic_ms: 1,
        };
        assert!(engine.works(&other, None).is_empty());
    }

    /// #8510, the computer path (Harness, not OpenClaw direct): a voice
    /// hand-over is `queued` while its launch is under way (a cold pane,
    /// `ENGINE_NOT_READY` retried), so the 20 s line finds it. Once Harness
    /// accepted it, the record's state comes from the watch's `ps`, read at
    /// once: an agent still `starting` or `installing` there reads `working`
    /// with `waiting` true, so the line still fires; `working` there is with
    /// its agent, `waiting` false.
    #[test]
    fn a_computer_hand_over_waits_until_harness_ps_reads_its_agent_working() {
        use crate::harness::Listed;
        use crate::progress::Tracker;
        use crate::works::{Board, State, line_of};
        let mut board = Board::new();
        let (mut engine, _) = opened();
        let prepared = prepare(&mut engine, 0);
        engine
            .handle(&confirmation(&engine, prepared), &clock(0), true)
            .unwrap();
        let id = prepared.to_string();
        engine.begin_launch(&clock(1)).unwrap().unwrap();
        // The launch under way on a cold pane: queued, the store's own.
        let attempting = engine.works(&clock(5_000), None);
        assert_eq!(attempting[0].state, Some(State::Queued));
        board.tasks(&attempting, |_| None, 5_000);
        let record = board.get(&id, 5_000).unwrap();
        assert_eq!(
            (record["state"].as_str(), record["waiting"].as_bool()),
            (Some("queued"), Some(false))
        );
        engine
            .finish_launch(
                prepared,
                LaunchOutcome::Created {
                    agent_id: AGENT.into(),
                },
                &clock(15_000),
            )
            .unwrap();
        let watched = engine.watched(&clock(16_000));
        assert_eq!(watched.len(), 1);
        let machine = watched[0].machine_id.clone();
        let mut tracker = Tracker::started(1);
        for (n, (listed, waiting)) in [("starting", true), ("installing", true), ("working", false)]
            .into_iter()
            .enumerate()
        {
            let at = 20_000 + n as u64 * 1_000;
            let row = Listed {
                agent_id: AGENT.into(),
                state: listed.into(),
                last_active_unix_ms: None,
                about: None,
                agent: None,
            };
            let _ = tracker.read(&machine, Ok(vec![row]), &watched, at, 10);
            let accepted = engine.works(&clock(at), None);
            assert_eq!(accepted[0].state, None, "{listed}");
            board.tasks(&accepted, |task| line_of(Some(&tracker), task), at);
            let record = board.get(&id, at).unwrap();
            assert_eq!(record["state"], "working", "{listed}");
            assert_eq!(record["waiting"], waiting, "{listed}");
        }
    }

    /// #7930: a task's work record dates from when it was handed over, by
    /// the store's own clock, so pai-tasks opened again in the same boot
    /// gives its record the same start; another boot cannot date it.
    #[test]
    fn a_task_on_the_work_records_is_dated_from_its_hand_over_across_a_restart() {
        let (mut engine, memory) = opened();
        let prepared = prepare(&mut engine, 0);
        engine
            .handle(&confirmation(&engine, prepared), &clock(10), true)
            .unwrap();
        assert_eq!(engine.works(&clock(10), None)[0].started_ago_ms, Some(0));
        engine.begin_launch(&clock(11)).unwrap().unwrap();
        engine
            .finish_launch(
                prepared,
                LaunchOutcome::Created {
                    agent_id: AGENT.into(),
                },
                &clock(12),
            )
            .unwrap();
        drop(engine);
        let recovered = Engine::open(memory, targets(), STORE, RESTART, &clock(90_010)).unwrap();
        let seen = recovered.works(&clock(90_010), None);
        assert_eq!(seen[0].task_id, prepared);
        assert_eq!(seen[0].started_ago_ms, Some(90_000));
    }

    /// #7930 (Heron's P2 1): the owner's "forget everything" covers every
    /// task the store holds then, one confirmed a moment before and not
    /// yet on the records too, and one opened again over the same store
    /// after a restart; a task handed over after it is on them. Its
    /// settled end is the store's, so a finished task keeps its own time.
    #[test]
    fn forget_everything_leaves_every_store_task_off_the_work_records() {
        use crate::works::Board;
        let none = |_: u64| None;
        let (mut engine, memory) = opened();
        let prepared = prepare(&mut engine, 0);
        engine
            .handle(&confirmation(&engine, prepared), &clock(0), true)
            .unwrap();
        // Forgotten before any refresh put it on the records.
        let mut board = Board::new();
        let mark = engine.forget_mark();
        board.forget_all();
        board.tasks(&engine.works(&clock(1), Some(&mark)), none, 1_000);
        assert!(board.list(10, 1_000).is_empty());
        // A fresh pai-tasks over the same store, the mark read back.
        drop(engine);
        let mut engine = Engine::open(memory, targets(), STORE, RESTART, &clock(5)).unwrap();
        let mut board = Board::new();
        board.tasks(&engine.works(&clock(5), Some(&mark)), none, 5_000);
        assert!(board.get(&prepared.to_string(), 5_000).is_none());
        // Handed over after the forget: on the records.
        let later = prepare(&mut engine, 6);
        engine
            .handle(&confirmation(&engine, later), &clock(6), true)
            .unwrap();
        board.tasks(&engine.works(&clock(6), Some(&mark)), none, 6_000);
        let ids: Vec<Value> = board
            .list(10, 6_000)
            .iter()
            .map(|w| w["id"].clone())
            .collect();
        assert_eq!(ids, [json!(later.to_string())]);
    }

    /// A task a router (an older build's `serve --route`) typed into a session the person
    /// already had is accepted with that session as its agent, told as any
    /// task, and never closed, even with `--close-told`; stored with no
    /// `closable`, which an older build also reads as never closed.
    #[test]
    fn a_task_that_joined_the_persons_session_is_told_and_never_closed() {
        let (mut engine, memory) = opened();
        let id = queued(&mut engine, 0);
        engine.begin_launch(&clock(0)).unwrap().unwrap();
        engine
            .finish_launch(
                id,
                LaunchOutcome::Joined {
                    agent_id: AGENT.into(),
                    session: None,
                },
                &clock(0),
            )
            .unwrap();
        assert_eq!(
            engine.state.tasks[0].dispatch.state,
            DispatchState::Accepted
        );
        assert_eq!(
            engine.state.tasks[0].dispatch.agent_id.as_deref(),
            Some(AGENT)
        );
        assert!(!engine.state.tasks[0].closable);
        assert!(
            !serde_json::to_string(&stored(&memory).tasks[0])
                .unwrap()
                .contains("closable")
        );
        let job = request_read(&mut engine, id, 10);
        let mut answer = data("Fixed the login page.");
        answer.ask = Some("Fix the login page".into());
        engine.finish_observation(&job, answer, &clock(10)).unwrap();
        let observation = engine.state.tasks[0]
            .read
            .as_ref()
            .unwrap()
            .observation_id
            .unwrap();
        engine
            .handle(&claim(&engine, id, observation), &clock(11), true)
            .unwrap();
        engine
            .handle(&acknowledgement(&engine, id, observation), &clock(12), true)
            .unwrap();
        assert!(engine.begin_close(&clock(13)).unwrap().is_none());
        assert!(engine.begin_close(&clock(10_000_000)).unwrap().is_none());
    }

    /// The Reviewer-lead's P2 on #5784 at 71bf964baa: how the person knows
    /// the session a named hand-over joined is kept on its dispatch, saved
    /// and listed, for the voice to say at once; a join without one, and a
    /// store from before it, keep none.
    #[test]
    fn a_joined_sessions_name_and_first_ask_are_kept_and_listed() {
        let (mut engine, memory) = opened();
        let id = queued(&mut engine, 0);
        engine.begin_launch(&clock(0)).unwrap().unwrap();
        let session = JoinedSession {
            name: Some("Docs-Update".into()),
            ask: Some("Update the setup page".into()),
            resumed: None,
        };
        engine
            .finish_launch(
                id,
                LaunchOutcome::Joined {
                    agent_id: AGENT.into(),
                    session: Some(session.clone()),
                },
                &clock(0),
            )
            .unwrap();
        assert_eq!(engine.state.tasks[0].dispatch.joined, Some(session));
        assert_eq!(
            stored(&memory).tasks[0].dispatch,
            engine.state.tasks[0].dispatch
        );
        let page = engine
            .handle(
                &Request::List {
                    after_id: 0,
                    limit: 8,
                },
                &clock(0),
                false,
            )
            .unwrap();
        assert_eq!(
            page["items"][0]["dispatch"]["joined"],
            json!({"name":"Docs-Update","ask":"Update the setup page"})
        );
        // None kept: not written, and read back as none.
        let mut dispatch = serde_json::to_value(&engine.state.tasks[0].dispatch).unwrap();
        dispatch.as_object_mut().unwrap().remove("joined");
        let older: Dispatch = serde_json::from_value(dispatch).unwrap();
        assert_eq!(older.joined, None);
        assert!(!serde_json::to_string(&older).unwrap().contains("joined"));
    }

    /// #5978: a named session found on another machine than the launch's
    /// (`JoinedOn`): the task is followed there, told as that machine's
    /// target and engine, never closed, and stored as schema 6, which the
    /// build before refuses rather than follow it on the wrong machine.
    #[test]
    fn a_session_joined_on_another_machine_is_followed_there() {
        let (mut engine, memory) = opened();
        let id = queued(&mut engine, 0);
        engine.begin_launch(&clock(0)).unwrap().unwrap();
        let on = JoinedOn {
            alias: "laptop".into(),
            machine_id: "f".repeat(32),
            engine: EngineKind::Claude,
        };
        engine
            .finish_launch(
                id,
                LaunchOutcome::JoinedOn {
                    agent_id: AGENT.into(),
                    session: None,
                    on: on.clone(),
                },
                &clock(0),
            )
            .unwrap();
        let task = &engine.state.tasks[0];
        assert_eq!(task.dispatch.state, DispatchState::Accepted);
        assert_eq!(task.dispatch.joined_on, Some(on));
        assert!(!task.closable);
        assert_eq!(stored(&memory).schema, 6);
        let watched = engine.watched(&clock(0));
        assert_eq!(watched[0].machine_id, "f".repeat(32));
        assert_eq!(watched[0].engine, "claude");
        let job = request_read(&mut engine, id, 1);
        assert_eq!(job.machine_id, "f".repeat(32));
        // Not joined elsewhere: the launch's own machine, schema as before.
        let (mut plain, memory) = opened();
        let id = queued(&mut plain, 0);
        plain.begin_launch(&clock(0)).unwrap().unwrap();
        plain
            .finish_launch(
                id,
                LaunchOutcome::Joined {
                    agent_id: AGENT.into(),
                    session: None,
                },
                &clock(0),
            )
            .unwrap();
        assert!(stored(&memory).schema < 6);
        let job = request_read(&mut plain, id, 1);
        assert_eq!(
            job.machine_id,
            plain.state.tasks[0].launch.target.machine_id
        );
    }

    /// A follow-up the router typed into a session an earlier task of the
    /// lamp's had (the local leader's P2 on #4422): that task gives the
    /// session over once it is spent, so the follow-up watches and tells
    /// it, and is never closed. One the store still sees working (the router
    /// saw it idle) keeps it, and the follow-up is uncertain.
    /// #7258's P1-a: a spoken task holds the lamp's one pane until its
    /// answer is told, not only read: the next turn joined to the pane
    /// would take its place in the store before it was told. Untold, it
    /// gives the pane on after [`UNTOLD_CLOSE_MS`] (or a restart).
    /// Heron's P1 on #7258: a spoken task whose agent asks something is
    /// never spent, so it lets the lamp's pane go once its newest read has
    /// asked for [`UNTOLD_CLOSE_MS`] (or since an earlier boot).
    #[test]
    fn a_pane_turn_asking_past_the_bound_lets_the_pane_go() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        let name = engine.state.tasks[0].launch.name.clone();
        assert!(!engine.launch_asking_past(&name, &clock(5)), "no read");
        let job = request_read(&mut engine, id, 10);
        let mut asking = data("");
        asking.state = "needs-input".into();
        asking.ask = Some("Allow the command?".into());
        engine.finish_observation(&job, asking, &clock(10)).unwrap();
        assert!(!engine.launch_told(&name, &clock(10 + UNTOLD_CLOSE_MS)));
        assert!(!engine.launch_asking_past(&name, &clock(11)), "just asked");
        assert!(engine.launch_asking_past(&name, &clock(10 + UNTOLD_CLOSE_MS)));
        let mut other_boot = clock(11);
        other_boot.boot_id = "another-boot".into();
        assert!(engine.launch_asking_past(&name, &other_boot), "a restart");
    }

    #[test]
    fn a_pane_turn_is_held_until_its_answer_is_told() {
        let (mut engine, _) = opened();
        let id = queued(&mut engine, 0);
        let name = engine.state.tasks[0].launch.name.clone();
        engine.begin_launch(&clock(0)).unwrap().unwrap();
        engine
            .finish_launch(
                id,
                LaunchOutcome::Joined {
                    agent_id: AGENT.into(),
                    session: None,
                },
                &clock(0),
            )
            .unwrap();
        assert!(!engine.launch_told(&name, &clock(5)), "working");
        let job = request_read(&mut engine, id, 10);
        engine
            .finish_observation(&job, data("It is 21 degrees outside."), &clock(10))
            .unwrap();
        assert!(engine.launch_done(&name));
        assert!(!engine.launch_told(&name, &clock(11)), "read, not told");
        assert!(
            engine.launch_told(&name, &clock(10 + UNTOLD_CLOSE_MS)),
            "bounded"
        );
        let mut other_boot = clock(11);
        other_boot.boot_id = "another-boot".into();
        assert!(engine.launch_told(&name, &other_boot), "a restart");
        let observation = engine.state.tasks[0]
            .read
            .as_ref()
            .unwrap()
            .observation_id
            .unwrap();
        engine
            .handle(&claim(&engine, id, observation), &clock(12), true)
            .unwrap();
        assert!(!engine.launch_told(&name, &clock(13)), "being spoken");
        engine
            .handle(&acknowledgement(&engine, id, observation), &clock(14), true)
            .unwrap();
        assert!(engine.launch_told(&name, &clock(15)), "told");
        assert!(engine.launch_told("gone", &clock(15)), "no longer kept");
    }

    #[test]
    fn a_follow_up_takes_over_a_spent_tasks_session_and_never_a_working_one() {
        let join = |engine: &mut Engine<Memory>, at: u64| {
            let id = queued(engine, at);
            engine.begin_launch(&clock(at)).unwrap().unwrap();
            engine
                .finish_launch(
                    id,
                    LaunchOutcome::Joined {
                        agent_id: AGENT.into(),
                        session: None,
                    },
                    &clock(at),
                )
                .unwrap();
            id
        };
        let dispatch = |engine: &Engine<Memory>, id: u64| {
            engine
                .state
                .tasks
                .iter()
                .find(|task| task.id == id)
                .map(|task| {
                    (
                        task.dispatch.state,
                        task.dispatch.code.clone(),
                        task.closable,
                    )
                })
        };
        // Spent (idle with its answer, told): the follow-up takes it over.
        let (mut engine, memory) = opened();
        let first = told(&mut engine, "idle", 10);
        let second = join(&mut engine, 20);
        assert_eq!(
            dispatch(&engine, first),
            None,
            "the earlier task gave it over"
        );
        assert_eq!(
            dispatch(&engine, second),
            Some((DispatchState::Accepted, None, false))
        );
        assert_eq!(stored(&memory).tasks.len(), 1);
        // The follow-up's answer is read and told as any task's, never closed.
        let read = request_read(&mut engine, second, 30);
        let mut answer = data("A rhyming two-line poem about coffee.");
        answer.ask = Some("Now make it rhyme".into());
        engine
            .finish_observation(&read, answer, &clock(30))
            .unwrap();
        assert_eq!(engine.state.tasks[0].observations.len(), 1);
        assert!(engine.begin_close(&clock(10_000_000)).unwrap().is_none());
        // Still working in the store: the race; uncertain, the earlier untouched.
        let (mut engine, _) = opened();
        let first = accepted(&mut engine, 0);
        let read = request_read(&mut engine, first, 5);
        let mut working = data("");
        working.state = "working".into();
        engine
            .finish_observation(&read, working, &clock(5))
            .unwrap();
        let second = join(&mut engine, 6);
        assert_eq!(
            dispatch(&engine, second),
            Some((
                DispatchState::Uncertain,
                Some("reused_remote_id".into()),
                true
            ))
        );
        assert_eq!(dispatch(&engine, first).unwrap().0, DispatchState::Accepted);
        // A close under way holds every launch until it ends (`active`), so
        // a follow-up never lands while the earlier task is being closed.
        let (mut engine, _) = opened();
        told(&mut engine, "idle", 10);
        engine.begin_close(&clock(13)).unwrap().unwrap();
        queued(&mut engine, 20);
        assert!(engine.begin_launch(&clock(20)).unwrap().is_none());
    }

    /// Seen on lamp-c0a4 (openharness#4393): the voice told the first
    /// task's answer while the follow-up was being typed into its session.
    /// The receipt then named the task the follow-up took over; the store
    /// failed its own check and pai-tasks exited. The receipt is dropped.
    #[test]
    fn a_follow_up_takes_over_a_session_told_while_it_was_typed() {
        let (mut engine, memory) = opened();
        let first = accepted(&mut engine, 0);
        let job = request_read(&mut engine, first, 10);
        let mut answer = data("A poem about coffee, in poem.txt.");
        answer.ask = Some("Write a two-line poem about coffee.".into());
        engine.finish_observation(&job, answer, &clock(10)).unwrap();
        let observation = engine.state.tasks[0]
            .read
            .as_ref()
            .unwrap()
            .observation_id
            .unwrap();
        engine
            .handle(&claim(&engine, first, observation), &clock(11), true)
            .unwrap();
        let second = queued(&mut engine, 20);
        engine.begin_launch(&clock(20)).unwrap().unwrap();
        engine
            .handle(
                &acknowledgement(&engine, first, observation),
                &clock(21),
                true,
            )
            .unwrap();
        engine
            .finish_launch(
                second,
                LaunchOutcome::Joined {
                    agent_id: AGENT.into(),
                    session: None,
                },
                &clock(22),
            )
            .unwrap();
        assert!(engine.state.tasks.iter().all(|task| task.id != first));
        assert!(engine.state.last_receipt.is_none());
        assert_eq!(stored(&memory).tasks.len(), 1);
        assert!(engine.state.check().is_ok());
    }

    /// #7600 (lamp-c0a4, 18 Nov): in one session every spoken task joins
    /// the same agent. A's idle answer waited untold (nobody seen, nothing
    /// heard within 120 s), its pane was let go after [`UNTOLD_CLOSE_MS`],
    /// and B's join took the session: A must stay listed with its answer,
    /// no longer watched or read, until the voice tells it; told, the next
    /// join drops it as before.
    #[test]
    fn a_joining_turn_keeps_an_earlier_answer_still_untold() {
        let (mut engine, memory) = opened();
        engine.keep_untold(true);
        let first = accepted(&mut engine, 0);
        let observation = observe(&mut engine, first, "Purple.", 10);
        let late = 10 + UNTOLD_CLOSE_MS + 1;
        let name = engine.state.tasks[0].launch.name.clone();
        assert!(engine.launch_told(&name, &clock(late)), "the pane let go");
        let second = queued(&mut engine, late);
        engine.begin_launch(&clock(late)).unwrap().unwrap();
        engine
            .finish_launch(
                second,
                LaunchOutcome::Joined {
                    agent_id: AGENT.into(),
                    session: None,
                },
                &clock(late),
            )
            .unwrap();
        let listed = engine
            .handle(&Request::GetTask { id: first }, &clock(late + 1), false)
            .expect("A is still listed");
        assert_eq!(listed["observations"][0]["id"], observation);
        let got = engine
            .handle(
                &Request::GetObservation {
                    id: first,
                    observation_id: observation,
                },
                &clock(late + 1),
                false,
            )
            .unwrap();
        assert_eq!(got["data"]["answer"], "Purple.");
        assert_eq!(dispatch(&engine, second), DispatchState::Accepted);
        let kept = &engine.state.tasks[find(&engine.state, first).unwrap()];
        assert_eq!(kept.close.as_ref().unwrap().state, CloseState::HandedOn);
        assert!(!following(kept, &clock(late + 1)), "no longer followed");
        assert!(
            engine
                .watched(&clock(late + 1))
                .iter()
                .all(|watched| watched.task_id != first)
        );
        assert!(
            engine
                .handle(
                    &Request::Observe {
                        guard: guard(&engine, "observe"),
                        id: first,
                    },
                    &clock(late + 1),
                    false,
                )
                .is_err(),
            "never read again: its session is B's"
        );
        assert!(engine.begin_close(&clock(late + 2)).unwrap().is_none());
        assert_eq!(stored(&memory).tasks.len(), 2);
        assert_eq!(stored(&memory).schema, 8, "a build before can't read it");
        assert!(engine.state.check().is_ok());

        // Told by the voice, then the next join drops it as any told one.
        engine
            .handle(
                &Request::Told {
                    guard: guard(&engine, "told"),
                    id: first,
                    observation_id: observation,
                    session_id: engine.session_id().into(),
                },
                &clock(late + 3),
                true,
            )
            .unwrap();
        observe(&mut engine, second, "Green.", late + 4);
        let third = queued(&mut engine, late + 5);
        engine.begin_launch(&clock(late + 5)).unwrap().unwrap();
        engine
            .finish_launch(
                third,
                LaunchOutcome::Joined {
                    agent_id: AGENT.into(),
                    session: None,
                },
                &clock(late + 5),
            )
            .unwrap();
        assert!(engine.state.tasks.iter().all(|task| task.id != first));
        // B's "Green." is untold in turn: kept, given on, for the voice.
        assert_eq!(
            engine
                .state
                .tasks
                .iter()
                .map(|task| task.id)
                .collect::<Vec<_>>(),
            [second, third]
        );
        assert!(engine.state.check().is_ok());
    }

    /// #7600: an earlier answer told by the voice is dropped at the join as
    /// before, and with the switch off (a task each) an untold one is too.
    #[test]
    fn a_joining_turn_drops_an_earlier_told_answer() {
        let join = |engine: &mut Engine<Memory>, at: u64| {
            let next = queued(engine, at);
            engine.begin_launch(&clock(at)).unwrap().unwrap();
            engine
                .finish_launch(
                    next,
                    LaunchOutcome::Joined {
                        agent_id: AGENT.into(),
                        session: None,
                    },
                    &clock(at),
                )
                .unwrap();
            next
        };
        let late = 10 + UNTOLD_CLOSE_MS + 1;
        // Told in the voice's own words.
        let (mut engine, memory) = opened();
        engine.keep_untold(true);
        let first = accepted(&mut engine, 0);
        let observation = observe(&mut engine, first, "Purple.", 10);
        engine
            .handle(
                &Request::Told {
                    guard: guard(&engine, "told"),
                    id: first,
                    observation_id: observation,
                    session_id: engine.session_id().into(),
                },
                &clock(11),
                true,
            )
            .unwrap();
        let second = join(&mut engine, late);
        assert_eq!(
            engine
                .state
                .tasks
                .iter()
                .map(|task| task.id)
                .collect::<Vec<_>>(),
            [second]
        );
        assert_eq!(stored(&memory).tasks.len(), 1);
        // Its telling played.
        let (mut engine, _) = opened();
        engine.keep_untold(true);
        told(&mut engine, "idle", 10);
        let second = join(&mut engine, late);
        assert_eq!(engine.state.tasks.len(), 1);
        assert_eq!(engine.state.tasks[0].id, second);
        // Switch off: untold, and still dropped, as before #7600.
        let (mut engine, _) = opened();
        let first = accepted(&mut engine, 0);
        observe(&mut engine, first, "Purple.", 10);
        let second = join(&mut engine, late);
        assert_eq!(engine.state.tasks.len(), 1);
        assert_eq!(engine.state.tasks[0].id, second);
        assert!(engine.state.check().is_ok());
    }

    /// #1390: the harness this lamp started is closed once its answer is told,
    /// by its own agent id, carrying the told turn for the read just before;
    /// nothing before the telling played, and never again after.
    #[test]
    fn a_harness_done_and_told_is_closed_once() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        let read = request_read(&mut engine, id, 10);
        engine
            .finish_observation(&read, data("Done."), &clock(10))
            .unwrap();
        assert!(
            engine.begin_close(&clock(11)).unwrap().is_none(),
            "not told yet"
        );

        let (mut engine, memory) = opened();
        let id = told(&mut engine, "idle", 10);
        let job = engine.begin_close(&clock(13)).unwrap().unwrap();
        assert_eq!((job.task_id, job.agent_id.as_str()), (id, AGENT));
        assert_eq!(
            job.machine_id,
            engine.state.tasks[0].launch.target.machine_id
        );
        assert_eq!(
            (job.answer.as_str(), job.asked.as_deref()),
            (
                "A poem about coffee, in poem.txt.",
                Some("Write a two-line poem about coffee.")
            )
        );
        // Recorded before it is handed on, and one at a time.
        assert_eq!(
            stored(&memory).tasks[0].close.as_ref().unwrap().state,
            CloseState::Attempting
        );
        assert!(engine.begin_close(&clock(14)).unwrap().is_none());
        engine
            .finish_close(&job, Ok(Closed::Closed), &clock(15))
            .unwrap();
        assert!(engine.begin_close(&clock(10_000_000)).unwrap().is_none());
        assert_eq!(
            engine
                .finish_close(&job, Ok(Closed::Closed), &clock(10_000_001))
                .unwrap_err()
                .code,
            "stale_job"
        );
    }

    /// #4342 lamp run on c0a4 (13:26–13:28): news told, harness closed
    /// `Ok(Closed)`, then the watch's follow look read the agent this lamp
    /// itself stopped and kept a `stopped` observation, told as news again.
    /// A harness the lamp closed is not followed any more.
    #[test]
    fn a_harness_closed_after_its_news_is_not_followed_or_told_again() {
        let (mut engine, memory) = opened();
        let id = told(&mut engine, "idle", 10);
        let job = engine.begin_close(&clock(14)).unwrap().unwrap();
        assert_eq!(job.task_id, id);
        engine
            .finish_close(&job, Ok(Closed::Closed), &clock(15))
            .unwrap();
        let observations = stored(&memory).tasks[0].observations.len();
        for at in [15 + WATCH_LATER_MS, 15 + 2 * WATCH_LATER_MS] {
            assert!(!engine.watch(&clock(at)).unwrap(), "followed at {at}");
            assert!(engine.begin_observation(&clock(at)).unwrap().is_none());
        }
        assert_eq!(stored(&memory).tasks[0].observations.len(), observations);
        // A close that failed leaves it followed, as before.
        let (mut engine, _) = opened();
        told(&mut engine, "idle", 10);
        let job = engine.begin_close(&clock(14)).unwrap().unwrap();
        engine
            .finish_close(&job, Err("timeout".into()), &clock(15))
            .unwrap();
        assert!(engine.watch(&clock(15 + WATCH_LATER_MS)).unwrap());
    }

    /// The first builder on #1390, lamp-4ace: the voice tells news as a turn
    /// its model says in its own words, so it claims no text. It says the
    /// news was `told`, on the trusted route only, and that closes the
    /// harness, though hours after the read. An exact retry is its receipt;
    /// another `told` of the same news is refused.
    #[test]
    fn news_the_voice_told_in_its_own_words_closes_the_harness() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        let read = request_read(&mut engine, id, 10);
        engine
            .finish_observation(&read, data("Done."), &clock(10))
            .unwrap();
        let observation_id = engine.state.tasks[0]
            .read
            .as_ref()
            .unwrap()
            .observation_id
            .unwrap();
        let told = |engine: &Engine<Memory>| Request::Told {
            guard: guard(engine, "told"),
            id,
            observation_id,
            session_id: engine.session_id().into(),
        };
        let request = told(&engine);
        assert_eq!(
            engine.handle(&request, &clock(11), false).unwrap_err().code,
            "untrusted"
        );
        assert!(engine.begin_close(&clock(12)).unwrap().is_none());

        // News waits for someone at the lamp: three hours here.
        let later = 10 + 3 * 3_600_000;
        let reply = engine.handle(&request, &clock(later), true).unwrap();
        assert_eq!(reply["told"], true);
        assert_eq!(
            engine.handle(&request, &clock(later + 1), true).unwrap(),
            reply
        );
        assert_eq!(
            engine
                .handle(&told(&engine), &clock(later + 2), true)
                .unwrap_err()
                .code,
            "already_told"
        );
        assert!(stored(&memory).tasks[0].observations[0].told.is_some());
        let job = engine.begin_close(&clock(later + 3)).unwrap().unwrap();
        assert_eq!((job.task_id, job.agent_id.as_str()), (id, AGENT));

        // The reviewer on #1425: with the switch off, `told` is answered and
        // nothing is written, so the revision a tool's guard read holds.
        let (mut engine, memory) = opened();
        engine.close_told(false);
        let id = accepted(&mut engine, 0);
        let read = request_read(&mut engine, id, 10);
        engine
            .finish_observation(&read, data("Done."), &clock(10))
            .unwrap();
        let observation_id = engine.state.tasks[0]
            .read
            .as_ref()
            .unwrap()
            .observation_id
            .unwrap();
        let request = Request::Told {
            guard: guard(&engine, "told"),
            id,
            observation_id,
            session_id: engine.session_id().into(),
        };
        let (revision, before) = (engine.revision(), stored(&memory));
        let reply = engine.handle(&request, &clock(11), true).unwrap();
        assert_eq!(reply["told"], false);
        assert_eq!(engine.revision(), revision);
        assert_eq!(stored(&memory), before);
    }

    /// #6530: the lamp's own agent is closed a minute after its one turn is
    /// done and kept, its news still untold (on 52e6 a telling cut short left a
    /// Hermes chat open seven minutes). One still working, or idle with no
    /// answer yet, is not; a computer's harness still waits for its telling;
    /// and the news of the closed one is still to tell.
    #[test]
    fn the_lamps_own_agent_is_closed_once_done_its_news_untold() {
        // Handed to the lamp's own agent: its alias, and the digest kept
        // with it.
        let lamp = |engine: &mut Engine<Memory>| {
            let store_id = engine.state.store_id.clone();
            let task = &mut engine.state.tasks[0];
            task.target_alias = crate::runtime::PAI_TARGET.into();
            task.prepared_digest = digest(&(&store_id, task.id, &task.target_alias, &task.launch));
        };
        let keep = |engine: &mut Engine<Memory>, id, at, state: &str, answer: &str| {
            let read = request_read(engine, id, at);
            let mut seen = data(answer);
            seen.state = state.into();
            engine.finish_observation(&read, seen, &clock(at)).unwrap();
        };

        // Still working, then idle with nothing said yet: left open.
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        lamp(&mut engine);
        keep(&mut engine, id, 10, "working", "");
        assert!(engine.begin_close(&clock(11)).unwrap().is_none());
        keep(&mut engine, id, 20, "idle", "");
        assert!(engine.begin_close(&clock(21)).unwrap().is_none());

        // Done in one turn: left open a minute for a follow-up, then
        // closed, told or not.
        keep(&mut engine, id, 30, "idle", "Done.");
        assert!(engine.begin_close(&clock(31)).unwrap().is_none());
        assert!(
            engine
                .begin_close(&clock(30 + UNTOLD_CLOSE_MS - 1))
                .unwrap()
                .is_none()
        );
        let job = engine
            .begin_close(&clock(30 + UNTOLD_CLOSE_MS))
            .unwrap()
            .unwrap();
        assert_eq!((job.task_id, job.agent_id.as_str()), (id, AGENT));
        assert!(
            engine.state.tasks[0]
                .observations
                .last()
                .unwrap()
                .told
                .is_none()
        );
        engine
            .finish_close(
                &job,
                Ok(crate::harness::Closed::Closed),
                &clock(31 + UNTOLD_CLOSE_MS),
            )
            .unwrap();
        // Its news is not taken as told by the close.
        let recent = engine.recent(&clock(32 + UNTOLD_CLOSE_MS));
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].settled.as_deref(), Some("idle"));
        assert!(!recent[0].told);

        // A computer's harness, done the same way, waits for its telling.
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        keep(&mut engine, id, 30, "idle", "Done.");
        assert!(
            engine
                .begin_close(&clock(30 + 10 * UNTOLD_CLOSE_MS))
                .unwrap()
                .is_none()
        );
    }

    /// #9461's HOLD: a kit program's task (`no_news`) is never told by the
    /// voice, so on the lamp's own agent it lets the agent go as soon as
    /// its turn is done, not [`UNTOLD_CLOSE_MS`] after: its pane is given
    /// on ([`Engine::launch_told`]) and its harness closed at once, the
    /// close not taken as a telling. An ordinary task still waits.
    #[test]
    fn a_kit_task_on_the_lamp_lets_its_agent_go_once_done() {
        for no_news in [false, true] {
            let (mut engine, id) = lamp_accepted(EngineKind::Openclaw, 0);
            engine.state.tasks[0].no_news = no_news;
            let name = engine.state.tasks[0].launch.name.clone();
            observe(&mut engine, id, "Sunny, 24 degrees.", 10);
            assert_eq!(engine.launch_told(&name, &clock(11)), no_news);
            let job = engine.begin_close(&clock(11)).unwrap();
            assert_eq!(job.is_some(), no_news);
            if let Some(job) = job {
                engine
                    .finish_close(&job, Ok(Closed::Closed), &clock(12))
                    .unwrap();
                assert!(!engine.recent(&clock(13))[0].told);
            }
        }
    }

    /// One that waits for the person is left to them, however long; one the
    /// person went on with (the read before the close found another turn) is
    /// never asked again; and a task from a store before this version is
    /// never closed at all.
    #[test]
    fn a_harness_the_person_has_is_left_to_them() {
        let (mut engine, _) = opened();
        told(&mut engine, "needs-input", 10);
        assert!(engine.begin_close(&clock(100_000_000)).unwrap().is_none());

        let (mut engine, _) = opened();
        told(&mut engine, "idle", 10);
        let job = engine.begin_close(&clock(13)).unwrap().unwrap();
        engine
            .finish_close(&job, Ok(Closed::Left), &clock(14))
            .unwrap();
        assert!(engine.begin_close(&clock(100_000_000)).unwrap().is_none());

        let (mut engine, _) = opened();
        told(&mut engine, "idle", 10);
        engine.state.tasks[0].closable = false;
        assert!(engine.begin_close(&clock(13)).unwrap().is_none());
        // Such a task loads from a store written before the field.
        let mut task = serde_json::to_value(&engine.state.tasks[0]).unwrap();
        task.as_object_mut().unwrap().remove("closable");
        let loaded: Task = serde_json::from_value(task).unwrap();
        assert!(!loaded.closable);
    }

    /// The reviewer on #1395, 22:06: the agent answered, and before the
    /// lamp told it the person asked it more at the computer ("Now make it
    /// longer."). That newer turn, kept and told, is the person's: never
    /// closed. A task made while `--close-told` was off is never closed
    /// either, though the switch is on later.
    #[test]
    fn a_turn_the_person_asked_or_a_task_from_before_the_switch_is_never_closed() {
        let (mut engine, _) = opened();
        let id = told(&mut engine, "idle", 10);
        let job = request_read(&mut engine, id, 20);
        let mut theirs = data("A longer poem about coffee.");
        theirs.ask = Some("Now make it longer.".into());
        engine.finish_observation(&job, theirs, &clock(20)).unwrap();
        let newest = engine.state.tasks[0]
            .read
            .as_ref()
            .unwrap()
            .observation_id
            .unwrap();
        engine
            .handle(&claim(&engine, id, newest), &clock(21), true)
            .unwrap();
        engine
            .handle(&acknowledgement(&engine, id, newest), &clock(22), true)
            .unwrap();
        assert!(engine.begin_close(&clock(100_000_000)).unwrap().is_none());

        let (mut engine, _) = opened();
        engine.close_told(false);
        told(&mut engine, "idle", 10);
        engine.close_told(true);
        assert!(!engine.state.tasks[0].closable);
        assert!(engine.begin_close(&clock(13)).unwrap().is_none());
    }

    /// A close that failed is tried again a minute later, three times in
    /// all; one Harness refused never again.
    #[test]
    fn a_failed_close_is_tried_three_times_and_a_refused_one_never() {
        let (mut engine, _) = opened();
        told(&mut engine, "idle", 10);
        let mut at = 13;
        for _ in 0..CLOSE_TRIES {
            let job = engine.begin_close(&clock(at)).unwrap().unwrap();
            engine
                .finish_close(&job, Err("close_failed".into()), &clock(at))
                .unwrap();
            assert!(
                engine
                    .begin_close(&clock(at + CLOSE_RETRY_MS - 1))
                    .unwrap()
                    .is_none()
            );
            at += CLOSE_RETRY_MS;
        }
        assert!(engine.begin_close(&clock(at * 10)).unwrap().is_none());

        let (mut engine, _) = opened();
        told(&mut engine, "idle", 10);
        let job = engine.begin_close(&clock(13)).unwrap().unwrap();
        engine
            .finish_close(&job, Ok(Closed::Refused), &clock(14))
            .unwrap();
        assert!(engine.begin_close(&clock(10_000_000)).unwrap().is_none());
    }

    /// `show` of the told turn, as Harness 0.6.52 writes it: idle with
    /// `background` as its `backgroundCommands` (absent for `None`), read
    /// as the CLI adapter reads it (#5689).
    fn shown_idle(background: Option<serde_json::Value>) -> Observation {
        let mut reply = serde_json::json!({"id": AGENT, "state": "idle",
            "ask": "Write a two-line poem about coffee.",
            "answer": "A poem about coffee, in poem.txt.", "truncated": false, "tools": 2});
        if let Some(background) = background {
            reply["backgroundCommands"] = background;
        }
        crate::harness::parse_reading(reply.to_string().as_bytes(), AGENT).unwrap()
    }

    /// One pushed read of task `id` at `at` that finds `seen`.
    fn pushed_read(engine: &mut Engine<Memory>, id: u64, seen: Observation, at: u64) {
        assert!(engine.push(id, &clock(at)).unwrap());
        let job = engine.begin_observation(&clock(at)).unwrap().unwrap();
        engine.finish_observation(&job, seen, &clock(at)).unwrap();
    }

    /// #5689 (Harness 0.6.52, openharness#4229): an agent idle with its
    /// answer while two background commands it started still run has not
    /// finished. The read keeps nothing, nothing is listed settled, told or
    /// closed. Once none runs, the same answer is kept, told once and its
    /// harness closed once.
    #[test]
    fn an_agent_idle_with_background_commands_running_is_told_and_closed_only_once_they_end() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        let running = shown_idle(Some(serde_json::json!(2)));
        assert_eq!(running.state, crate::harness::BACKGROUND_STATE);
        assert!(!settled(&running));
        pushed_read(&mut engine, id, running, 10);
        assert!(engine.state.tasks[0].observations.is_empty());
        assert!(engine.settled_within(&clock(11), u64::MAX).is_empty());
        assert!(engine.begin_close(&clock(11)).unwrap().is_none());
        // Still running at the watch's own looks: still nothing.
        pushed_read(&mut engine, id, shown_idle(Some(serde_json::json!(1))), 20);
        assert!(engine.state.tasks[0].observations.is_empty());
        // None left: kept on that read, told, then closed, once each.
        pushed_read(&mut engine, id, shown_idle(Some(serde_json::json!(0))), 30);
        let task = &engine.state.tasks[0];
        assert_eq!(task.observations.len(), 1);
        assert!(settled(&task.observations[0].data));
        let observation = task.observations[0].id;
        assert!(engine.begin_close(&clock(31)).unwrap().is_none(), "untold");
        engine
            .handle(&claim(&engine, id, observation), &clock(32), true)
            .unwrap();
        engine
            .handle(&acknowledgement(&engine, id, observation), &clock(33), true)
            .unwrap();
        assert!(
            engine
                .handle(&claim(&engine, id, observation), &clock(34), true)
                .is_err(),
            "told once"
        );
        let job = engine.begin_close(&clock(35)).unwrap().unwrap();
        engine
            .finish_close(&job, Ok(Closed::Closed), &clock(36))
            .unwrap();
        assert!(engine.begin_close(&clock(10_000_000)).unwrap().is_none());
    }

    /// Heron's P2 on #6997: an agent that leaves a long-lived background
    /// command (a dev server, `tail -f`) is held as at work only
    /// BACKGROUND_HOLD_MS from the first such read; past it the idle answer
    /// is kept as any, told once, and the close still waits
    /// for the commands to end, never with `--now`.
    #[test]
    fn a_long_lived_background_command_holds_the_answer_only_a_while() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        let first = 10;
        let mut at = first;
        while at <= first + BACKGROUND_HOLD_MS {
            pushed_read(&mut engine, id, shown_idle(Some(serde_json::json!(1))), at);
            assert!(
                engine.state.tasks[0].observations.is_empty(),
                "held at {at}"
            );
            at += WATCH_FOLLOW_MS / 4;
        }
        // Past the bound, the idle answer is kept on that read (a pushed
        // one keeps it at once), once, and the watch ends.
        pushed_read(&mut engine, id, shown_idle(Some(serde_json::json!(1))), at);
        assert!(!engine.push(id, &clock(at + 1)).unwrap());
        let task = &engine.state.tasks[0];
        assert_eq!(task.observations.len(), 1);
        assert!(settled(&task.observations[0].data));
        assert_eq!(task.observations[0].data.state, "idle");
        assert_eq!(engine.settled_within(&clock(at + 3), u64::MAX).len(), 1);
        let observation = task.observations[0].id;
        engine
            .handle(&claim(&engine, id, observation), &clock(at + 4), true)
            .unwrap();
        engine
            .handle(
                &acknowledgement(&engine, id, observation),
                &clock(at + 5),
                true,
            )
            .unwrap();
        assert!(
            engine
                .handle(&claim(&engine, id, observation), &clock(at + 6), true)
                .is_err(),
            "told once"
        );
        // The close finds them still running: tried again, uncounted.
        let job = engine.begin_close(&clock(at + 7)).unwrap().unwrap();
        engine
            .finish_close(
                &job,
                Err("observe_background_commands".into()),
                &clock(at + 7),
            )
            .unwrap();
        let job = engine
            .begin_close(&clock(at + 7 + CLOSE_RETRY_MS))
            .unwrap()
            .unwrap();
        assert_eq!(job.tries, 1);
    }

    /// #5689: a read that finds no background commands starts the hold
    /// over: a later idle-with-background read is held again.
    #[test]
    fn the_background_hold_starts_over_after_any_other_read() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        pushed_read(&mut engine, id, shown_idle(Some(serde_json::json!(1))), 10);
        assert_eq!(engine.state.tasks[0].background_since, Some(clock(10)));
        let mut working = shown_idle(None);
        working.state = "working".into();
        pushed_read(&mut engine, id, working, 20);
        assert!(engine.state.tasks[0].background_since.is_none());
        let later = 30 + BACKGROUND_HOLD_MS;
        pushed_read(
            &mut engine,
            id,
            shown_idle(Some(serde_json::json!(1))),
            later,
        );
        assert!(engine.state.tasks[0].observations.is_empty());
        assert_eq!(engine.state.tasks[0].background_since, Some(clock(later)));
    }

    /// #5689: `backgroundCommands` unknown (`null`: Codex, OpenClaw,
    /// Windows) or absent (Harness before 0.6.52) never holds a finish: the
    /// idle answer is kept on the read and its harness closed once told, as
    /// before.
    #[test]
    fn background_commands_unknown_or_absent_finish_as_before() {
        for background in [None, Some(serde_json::Value::Null)] {
            let seen = shown_idle(background.clone());
            assert_eq!(seen.state, "idle", "{background:?}");
            let (mut engine, _) = opened();
            let id = accepted(&mut engine, 0);
            pushed_read(&mut engine, id, seen, 10);
            assert_eq!(engine.state.tasks[0].observations.len(), 1);
            assert_eq!(engine.settled_within(&clock(11), u64::MAX).len(), 1);
            let observation = engine.state.tasks[0].observations[0].id;
            engine
                .handle(&claim(&engine, id, observation), &clock(12), true)
                .unwrap();
            engine
                .handle(&acknowledgement(&engine, id, observation), &clock(13), true)
                .unwrap();
            assert!(engine.begin_close(&clock(14)).unwrap().is_some());
        }
    }

    /// #5689: a close that finds background commands still running, in the
    /// read before it or in Harness's refusal, is not done: tried again a
    /// minute later, read first, for as long as they run, without counting
    /// as a try, until the close goes through. A day after the told answer
    /// was kept, such a try counts as any failure, and three end it.
    #[test]
    fn a_close_held_by_background_commands_is_tried_again_until_they_end() {
        let (mut engine, _) = opened();
        told(&mut engine, "idle", 10);
        let mut at = 13;
        let codes = ["observe_background_commands", "close_background_commands"];
        for round in 0..2 * usize::from(CLOSE_TRIES) {
            let job = engine.begin_close(&clock(at)).unwrap().unwrap();
            assert_eq!(job.tries, 1, "round {round}");
            engine
                .finish_close(&job, Err(codes[round % 2].into()), &clock(at))
                .unwrap();
            let close = engine.state.tasks[0].close.as_ref().unwrap();
            assert_eq!(close.state, CloseState::Failed);
            assert!(
                engine
                    .begin_close(&clock(at + CLOSE_RETRY_MS - 1))
                    .unwrap()
                    .is_none()
            );
            at += CLOSE_RETRY_MS;
        }
        let job = engine.begin_close(&clock(at)).unwrap().unwrap();
        engine
            .finish_close(&job, Ok(Closed::Closed), &clock(at))
            .unwrap();
        assert!(engine.begin_close(&clock(at * 10)).unwrap().is_none());

        // A day on, they count: three, then it is left open.
        let (mut engine, _) = opened();
        told(&mut engine, "idle", 10);
        let mut at = 10 + WATCH_AT_MOST_MS + 1;
        for tries in 1..=CLOSE_TRIES {
            let job = engine.begin_close(&clock(at)).unwrap().unwrap();
            assert_eq!(job.tries, tries);
            engine
                .finish_close(&job, Err(codes[0].into()), &clock(at))
                .unwrap();
            at += CLOSE_RETRY_MS;
        }
        assert!(engine.begin_close(&clock(at * 10)).unwrap().is_none());
    }

    /// A restart while a close was under way leaves it not known, and so
    /// tried again: the try reads the agent first.
    #[test]
    fn a_close_under_way_at_a_restart_is_tried_again() {
        let (mut engine, memory) = opened();
        told(&mut engine, "idle", 10);
        engine.begin_close(&clock(13)).unwrap().unwrap();
        let mut recovered = Engine::open(memory, targets(), STORE, RESTART, &clock(20)).unwrap();
        let close = recovered.state.tasks[0].close.as_ref().unwrap();
        assert_eq!(
            (close.state, close.code.as_deref()),
            (CloseState::Failed, Some("restart"))
        );
        assert!(
            recovered
                .begin_close(&clock(20 + CLOSE_RETRY_MS))
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn duplicate_observation_preserves_identity_first_age_and_speech_state() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        let first = observe(&mut engine, id, "Review available", 10);
        engine
            .handle(&claim(&engine, id, first), &clock(11), true)
            .unwrap();
        engine
            .handle(&acknowledgement(&engine, id, first), &clock(12), true)
            .unwrap();
        let second = observe(&mut engine, id, "Review available", 20);
        assert_eq!(first, second);
        let observed = &engine.state.tasks[0].observations[0];
        assert_eq!(observed.observed.monotonic_ms, 10);
        assert_eq!(observed.last_seen.monotonic_ms, 20);
        assert_eq!(observed.seen_count, 2);
        assert_eq!(observed.speech.as_ref().unwrap().state, SpeechState::Spoken);
        assert_eq!(engine.summary()["observations"], 1);
        assert_eq!(engine.summary()["completion"], "unverified");
    }

    #[test]
    fn duplicate_observation_after_restart_does_not_rejuvenate_speech_age() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        let observation = observe(&mut engine, id, "same result", 1);
        let mut recovered = Engine::open(memory, targets(), STORE, RESTART, &clock(2)).unwrap();
        assert_eq!(observe(&mut recovered, id, "same result", 3), observation);
        assert_eq!(
            recovered
                .handle(&claim(&recovered, id, observation), &clock(4), true)
                .unwrap_err()
                .code,
            "stale_observation"
        );
        let new = observe(&mut recovered, id, "changed result", 5);
        recovered
            .handle(&claim(&recovered, id, new), &clock(6), true)
            .unwrap();
    }

    #[test]
    fn restart_cancels_requested_and_inflight_reads_without_automatic_poll() {
        for begin in [false, true] {
            let (mut engine, memory) = opened();
            let id = accepted(&mut engine, 0);
            let request = Request::Observe {
                guard: guard(&engine, "observe"),
                id,
            };
            engine.handle(&request, &clock(1), false).unwrap();
            if begin {
                engine.begin_observation(&clock(2)).unwrap();
            }
            let mut recovered = Engine::open(memory, targets(), STORE, RESTART, &clock(3)).unwrap();
            assert_eq!(
                recovered.state.tasks[0].read.as_ref().unwrap().state,
                ReadState::Failed
            );
            assert_eq!(
                recovered.state.tasks[0]
                    .read
                    .as_ref()
                    .unwrap()
                    .code
                    .as_deref(),
                Some("restart")
            );
            assert!(recovered.begin_observation(&clock(4)).unwrap().is_none());
            // The old receipt describes the old request; it cannot queue a new read.
            recovered.handle(&request, &clock(4), false).unwrap();
            assert!(recovered.begin_observation(&clock(4)).unwrap().is_none());
        }
    }

    #[test]
    fn jobs_are_serial_and_queued_launches_expire_while_a_read_is_inflight() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        let job = request_read(&mut engine, id, 1);
        let queued_id = queued(&mut engine, 2);
        assert!(engine.begin_launch(&clock(3)).unwrap().is_none());
        assert!(engine.begin_observation(&clock(3)).unwrap().is_none());
        engine
            .finish_observation(&job, data("after slow read"), &clock(2 + QUEUED_MS))
            .unwrap();
        assert!(
            engine
                .begin_launch(&clock(2 + QUEUED_MS))
                .unwrap()
                .is_none()
        );
        assert_eq!(dispatch(&engine, queued_id), DispatchState::Invalidated);
    }

    #[test]
    fn speech_requires_trusted_route_and_recent_original_observation() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        let observation = observe(&mut engine, id, "result", 10);
        let request = claim(&engine, id, observation);
        assert_eq!(
            engine.handle(&request, &clock(11), false).unwrap_err().code,
            "untrusted"
        );
        observe(&mut engine, id, "result", 10 + SPEECH_AGE_MS - 1);
        let request = claim(&engine, id, observation);
        assert_eq!(
            engine
                .handle(&request, &clock(10 + SPEECH_AGE_MS), true)
                .unwrap_err()
                .code,
            "stale_observation"
        );
        assert!(engine.state.tasks[0].observations[0].speech.is_none());
    }

    #[test]
    fn lost_speech_claim_reply_and_voice_only_restart_never_reissue_playback_grant() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        let observation = observe(&mut engine, id, "result", 0);
        let request = claim(&engine, id, observation);
        let grant = engine.handle(&request, &clock(1), true).unwrap();
        assert_eq!(
            grant["text"],
            "The agent reports that its review is available."
        );
        assert_eq!(
            stored(&memory).tasks[0].observations[0]
                .speech
                .as_ref()
                .unwrap()
                .state,
            SpeechState::Claimed
        );
        // The Voice caller may have played the first grant before losing its state.
        assert_eq!(
            engine.handle(&request, &clock(2), true).unwrap_err().code,
            "claim_uncertain"
        );
        let fresh_request = claim(&engine, id, observation);
        assert_eq!(
            engine
                .handle(&fresh_request, &clock(2), true)
                .unwrap_err()
                .code,
            "already_claimed"
        );
        let status = engine
            .handle(&Request::Status {}, &clock(2), false)
            .unwrap();
        assert!(status["last_receipt"]["response"].get("text").is_none());
    }

    #[test]
    fn uncertain_claim_commit_never_grants_and_recovers_as_uncertain() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        let observation = observe(&mut engine, id, "result", 0);
        memory.0.borrow_mut().fail_after = true;
        assert_eq!(
            engine
                .handle(&claim(&engine, id, observation), &clock(1), true)
                .unwrap_err()
                .code,
            "storage"
        );
        assert!(engine.failed());
        memory.0.borrow_mut().fail_after = false;
        let mut recovered = Engine::open(memory, targets(), STORE, RESTART, &clock(2)).unwrap();
        assert_eq!(recovered.summary()["speech_uncertain"], 1);
        assert_eq!(
            recovered
                .handle(&claim(&recovered, id, observation), &clock(2), true)
                .unwrap_err()
                .code,
            "already_claimed"
        );
    }

    #[test]
    fn qualified_playout_receipt_requires_exact_tuple_digest_and_completed_flag() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        let observation = observe(&mut engine, id, "result", 0);
        engine
            .handle(&claim(&engine, id, observation), &clock(1), true)
            .unwrap();
        let original = acknowledgement(&engine, id, observation);
        assert_eq!(
            engine.handle(&original, &clock(2), false).unwrap_err().code,
            "untrusted"
        );
        for variant in 0..3 {
            let mut changed = original.clone();
            if let Request::AckSpeech {
                claim_id,
                text_digest,
                played,
                ..
            } = &mut changed
            {
                match variant {
                    0 => *claim_id += 1,
                    1 => *text_digest = "0".repeat(64),
                    _ => *played = false,
                }
            }
            assert_eq!(
                engine.handle(&changed, &clock(2), true).unwrap_err().code,
                "stale_claim"
            );
        }
        let reply = engine.handle(&original, &clock(2), true).unwrap();
        assert_eq!(reply["reported_spoken"], true);
        assert_eq!(reply["completion"], "unverified");
        assert_eq!(engine.handle(&original, &clock(3), true).unwrap(), reply);
        assert_eq!(engine.summary()["speech_spoken"], 1);
    }

    #[test]
    fn tasks_restart_never_accepts_old_claim_or_playout_acknowledgement() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        let observation = observe(&mut engine, id, "result", 0);
        let request = claim(&engine, id, observation);
        engine.handle(&request, &clock(1), true).unwrap();
        let ack = acknowledgement(&engine, id, observation);
        let mut recovered = Engine::open(memory, targets(), STORE, RESTART, &clock(2)).unwrap();
        assert_eq!(
            recovered
                .handle(&request, &clock(2), true)
                .unwrap_err()
                .code,
            "stale_session"
        );
        assert_eq!(
            recovered.handle(&ack, &clock(2), true).unwrap_err().code,
            "stale_session"
        );
        let fresh_ack = acknowledgement(&recovered, id, observation);
        assert_eq!(
            recovered
                .handle(&fresh_ack, &clock(2), true)
                .unwrap_err()
                .code,
            "stale_claim"
        );
        assert_eq!(recovered.summary()["speech_uncertain"], 1);
    }

    #[test]
    fn a_full_store_lets_its_oldest_finished_task_go_and_refuses_only_live_ones() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        for n in 0..MAX_OBSERVATIONS {
            observe(&mut engine, id, &format!("result {n}"), 0);
        }
        let request = Request::Observe {
            guard: guard(&engine, "observe"),
            id,
        };
        assert_eq!(
            engine.handle(&request, &clock(0), false).unwrap_err().code,
            "full"
        );
        for _ in 1..MAX_TASKS {
            prepare(&mut engine, 0);
        }
        assert_eq!(engine.state.tasks.len(), MAX_TASKS);
        assert_eq!(engine.state.tasks[0].observations.len(), MAX_OBSERVATIONS);
        // The first task's agent has finished: it gives way to a new one.
        engine
            .handle(&preparation(&engine, "one more"), &clock(0), false)
            .unwrap();
        assert_eq!(engine.state.tasks.len(), MAX_TASKS);
        assert!(engine.state.tasks.iter().all(|task| task.id != id));
        assert!(engine.state.check().is_ok());
        // Every task kept now waits for a yes: none is over, so the next is
        // refused and nothing is lost.
        assert_eq!(
            engine
                .handle(&preparation(&engine, "too many"), &clock(0), false)
                .unwrap_err()
                .code,
            "full"
        );
        assert_eq!(engine.state.tasks.len(), MAX_TASKS);
    }

    #[test]
    fn list_and_diagnostics_are_bounded_metadata_and_get_returns_one_observation() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        let observation = observe(&mut engine, id, "PRIVATE ANSWER", 0);
        for _ in 1..10 {
            prepare(&mut engine, 0);
        }
        let page = engine
            .handle(
                &Request::List {
                    after_id: 0,
                    limit: 8,
                },
                &clock(0),
                false,
            )
            .unwrap();
        assert_eq!(page["items"].as_array().unwrap().len(), 8);
        assert_eq!(page["next_after_id"], 8);
        assert!(!page.to_string().contains("PRIVATE ANSWER"));
        assert!(!page.to_string().contains("Review this project"));
        assert!(!engine.summary().to_string().contains("Review this project"));
        let page = engine
            .handle(
                &Request::List {
                    after_id: 8,
                    limit: 8,
                },
                &clock(0),
                false,
            )
            .unwrap();
        assert_eq!(page["items"].as_array().unwrap().len(), 2);
        assert!(page["next_after_id"].is_null());
        let reply = engine
            .handle(
                &Request::GetObservation {
                    id,
                    observation_id: observation,
                },
                &clock(0),
                false,
            )
            .unwrap();
        assert_eq!(reply["data"]["answer"], "PRIVATE ANSWER");
        assert_eq!(reply["completion"], "unverified");
        assert_eq!(
            engine
                .handle(
                    &Request::List {
                        after_id: 0,
                        limit: 0
                    },
                    &clock(0),
                    false
                )
                .unwrap_err()
                .code,
            "bad_request"
        );
    }

    #[test]
    fn the_targets_are_named_by_alias_and_engine_and_never_by_machine_or_project() {
        let target = |engine| Target {
            machine_id: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
            project: "pai-tasks".into(),
            engine,
        };
        let staff = BTreeMap::from([
            ("office-codex".to_owned(), target(EngineKind::Codex)),
            ("office-claude".to_owned(), target(EngineKind::Claude)),
            ("office-opencode".to_owned(), target(EngineKind::Opencode)),
        ]);
        let mut engine = Engine::open(Memory::default(), staff, STORE, SESSION, &clock(0)).unwrap();
        let before = engine.revision();
        let reply = engine
            .handle(&Request::Targets {}, &clock(0), false)
            .unwrap();
        assert_eq!(
            reply["targets"],
            json!([{"alias":"office-claude","engine":"claude"},{"alias":"office-codex","engine":"codex"},
                {"alias":"office-opencode","engine":"opencode"}])
        );
        assert_eq!(reply["store_id"], STORE);
        assert!(!reply.to_string().contains("bbbbbbbb"));
        assert!(!reply.to_string().contains("pai-tasks"));
        // A read: nothing is written.
        assert_eq!(engine.revision(), before);
        assert!(reply.get("lamp").is_none(), "switch off: no lamp field");
        // #9210: no agent switch state here; the voice says no switch line.
        assert!(reply.get("gateway").is_none());
    }

    /// #6492: the lamp's own target with both engines in its order and the
    /// targets file saying OpenClaw.
    fn lamp_engine_rig(order: Vec<EngineKind>, app: Option<EngineKind>) -> Engine<Memory> {
        let targets = BTreeMap::from([
            (
                crate::runtime::PAI_TARGET.to_owned(),
                Target {
                    machine_id: "cccccccccccccccccccccccccccccccc".into(),
                    project: crate::runtime::PAI_PROJECT.into(),
                    engine: EngineKind::Openclaw,
                },
            ),
            (
                "desk".to_owned(),
                Target {
                    machine_id: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                    project: "review-project".into(),
                    engine: EngineKind::Codex,
                },
            ),
        ]);
        let mut engine =
            Engine::open(Memory::default(), targets, STORE, SESSION, &clock(0)).unwrap();
        engine.set_lamp_engines(order, app);
        engine
    }

    fn lamp_prepare(engine: &Engine<Memory>, target: &str, named: Option<&str>) -> Request {
        Request::Prepare {
            guard: guard(engine, "prepare"),
            text: "Sort the photos from yesterday.".into(),
            target: target.into(),
            session: None,
            no_news: false,
            engine: named.map(str::to_owned),
        }
    }

    fn launched_engine(engine: &Engine<Memory>) -> EngineKind {
        engine.state.tasks.last().unwrap().launch.target.engine
    }

    /// The Reviewer-lead's P2 on #7036: before a look, the app's choice of
    /// a third engine (outside the switched-on Hermes/OpenClaw order) can't
    /// be checked, so it is not overruled by the build's order: the lamp's
    /// work runs on the targets file's engine, which the last look wrote
    /// from that choice.
    #[test]
    fn before_a_look_an_app_choice_of_a_third_engine_keeps_the_targets_files_engine() {
        use crate::runtime::{LampSide, lamp_default, lamp_order};
        let side = LampSide::new(std::path::PathBuf::new());
        *side.app.lock().unwrap() = Some(EngineKind::Claude);
        assert_eq!(side.reported(), None);
        assert_eq!(lamp_default(&side), None);
        let targets = BTreeMap::from([(
            crate::runtime::PAI_TARGET.to_owned(),
            Target {
                machine_id: "cccccccccccccccccccccccccccccccc".into(),
                project: crate::runtime::PAI_PROJECT.into(),
                engine: EngineKind::Claude,
            },
        )]);
        let mut engine =
            Engine::open(Memory::default(), targets, STORE, SESSION, &clock(0)).unwrap();
        engine.set_lamp_engines(lamp_order(&side), lamp_default(&side));
        let request = lamp_prepare(&engine, "lamp", None);
        engine.handle(&request, &clock(0), false).unwrap();
        assert_eq!(launched_engine(&engine), EngineKind::Claude);
    }

    /// One agent per lamp: an engine the person names for the lamp's own
    /// work is not read; the work runs on the lamp's default even when the
    /// named one is installed and in the lamp's order.
    #[test]
    fn a_named_engine_still_runs_the_lamps_work_on_its_default() {
        use EngineKind::{Hermes, Openclaw};
        // OpenClaw the default, Hermes installed: "hermes" named, OpenClaw.
        let mut engine = lamp_engine_rig(vec![Openclaw, Hermes], Some(Openclaw));
        let request = lamp_prepare(&engine, "lamp", Some("hermes"));
        engine.handle(&request, &clock(0), false).unwrap();
        assert_eq!(launched_engine(&engine), Openclaw);
        assert_eq!(
            engine.state.tasks.last().unwrap().launch.target.project,
            crate::runtime::PAI_PROJECT
        );
        // Hermes the default, OpenClaw installed: "openclaw" named, Hermes.
        let mut engine = lamp_engine_rig(vec![Hermes, Openclaw], Some(Hermes));
        let request = lamp_prepare(&engine, "lamp", Some("openclaw"));
        engine.handle(&request, &clock(0), false).unwrap();
        assert_eq!(launched_engine(&engine), Hermes);
        // No choice in the app: the build's default, Hermes
        // (`runtime::lamp_default`), "openclaw" named or not.
        use crate::runtime::{LampSide, lamp_default, lamp_order};
        let side = LampSide::new(std::path::PathBuf::new());
        let mut engine = lamp_engine_rig(lamp_order(&side), lamp_default(&side));
        let request = lamp_prepare(&engine, "lamp", Some("openclaw"));
        engine.handle(&request, &clock(0), false).unwrap();
        assert_eq!(launched_engine(&engine), Hermes);
    }

    /// One agent per lamp: an engine named that is not among the lamp's
    /// engines, unknown, or blank is never refused and never moved to
    /// Harness or another computer: the lamp's work runs on its default.
    #[test]
    fn a_named_engine_not_in_the_lamps_order_runs_on_the_default_never_refused() {
        use EngineKind::{Hermes, Openclaw};
        for (default, other) in [(Openclaw, "hermes"), (Hermes, "openclaw")] {
            for named in [other, "codex", "claude", "pi", "cursor", "", "  "] {
                let mut engine = lamp_engine_rig(vec![default], Some(default));
                let request = lamp_prepare(&engine, "lamp", Some(named));
                engine.handle(&request, &clock(0), false).unwrap();
                assert_eq!(launched_engine(&engine), default, "{named:?}");
                let task = engine.state.tasks.last().unwrap();
                assert_eq!(
                    task.launch.target.project,
                    crate::runtime::PAI_PROJECT,
                    "{named:?}"
                );
                assert_eq!(engine.state.tasks.len(), 1, "{named:?}");
            }
        }
    }

    /// Rule 2a (25 Nov): a computer known to have Hermes and OpenClaw (its
    /// engines look says installed) lists them as `agents`, and a prepare
    /// naming one runs it there; one it isn't known to have, or none named,
    /// keeps the target's own engine, as before. The lamp's own target
    /// still runs its default, both ways.
    #[test]
    fn a_computer_runs_an_agent_named_only_while_it_is_known_to_have_it() {
        use crate::readiness::{Computer, EngineKnown, Reading};
        use EngineKind::{Codex, Hermes, Openclaw};
        let installed = || EngineKnown {
            installed: Some(Reading {
                value: true,
                read_ms: 0,
            }),
            ..EngineKnown::default()
        };
        let desk = Computer {
            engines: BTreeMap::from([
                ("hermes".to_owned(), installed()),
                ("openclaw".to_owned(), installed()),
            ]),
            ..Computer::default()
        };
        for (default, other) in [(Hermes, "openclaw"), (Openclaw, "hermes")] {
            let mut engine = lamp_engine_rig(vec![default], Some(default));
            engine.set_readiness(BTreeMap::from([("desk".to_owned(), desk.clone())]));
            let told = engine
                .handle(&Request::Targets {}, &clock(0), false)
                .unwrap();
            assert!(
                told["targets"].as_array().unwrap().contains(
                    &json!({"alias":"desk","engine":"codex","agents":["hermes","openclaw"]})
                ),
                "{told}"
            );
            for (named, runs) in [
                (Some("hermes"), Hermes),
                (Some("openclaw"), Openclaw),
                (Some("claude"), Codex),
                (None, Codex),
            ] {
                let request = lamp_prepare(&engine, "desk", named);
                engine.handle(&request, &clock(0), false).unwrap();
                assert_eq!(launched_engine(&engine), runs, "{named:?}");
            }
            let request = lamp_prepare(&engine, "lamp", Some(other));
            engine.handle(&request, &clock(0), false).unwrap();
            assert_eq!(launched_engine(&engine), default, "{other}");
            // The desk's last task is said, for the voice's most recent.
            let told = engine
                .handle(&Request::Targets {}, &clock(0), false)
                .unwrap();
            let desk_told = told["targets"]
                .as_array()
                .unwrap()
                .iter()
                .find(|target| target["alias"] == "desk")
                .unwrap()
                .clone();
            assert!(desk_told["used"].as_u64().is_some(), "{told}");
            // Offline: its agents still listed, its status said, and a
            // prepare there refused as before.
            let mut offline = desk.clone();
            offline.status = Some(Reading {
                value: "offline".into(),
                read_ms: 0,
            });
            engine.set_readiness(BTreeMap::from([("desk".to_owned(), offline)]));
            let told = engine
                .handle(&Request::Targets {}, &clock(0), false)
                .unwrap();
            assert!(
                told["targets"].as_array().unwrap().iter().any(|target| {
                    target["alias"] == "desk"
                        && target["status"] == "offline"
                        && target["agents"] == json!(["hermes", "openclaw"])
                }),
                "{told}"
            );
            let request = lamp_prepare(&engine, "desk", Some(other));
            assert_eq!(
                engine.handle(&request, &clock(0), false).unwrap_err().code,
                crate::readiness::COMPUTER_OFFLINE
            );
        }
    }

    /// #9646, #9647: the lamp's own Codex, installed by the app's tap and
    /// on its fenced direct session, is said signed out by Harness's look
    /// (its login lives only in its namespace): a spoken task there still
    /// prepares. A computer's Codex said signed out, or the lamp's with its
    /// direct session off or not fenced, is refused as before.
    #[test]
    fn the_lamps_fenced_direct_codex_said_signed_out_still_prepares() {
        use crate::readiness::{Computer, ENGINE_NOT_SIGNED_IN, EngineKnown, Reading};
        use EngineKind::Codex;
        let signed_out = Computer {
            engines: BTreeMap::from([(
                "codex".to_owned(),
                EngineKnown {
                    installed: Some(Reading {
                        value: true,
                        read_ms: 0,
                    }),
                    signed_in: Some(Reading {
                        value: false,
                        read_ms: 0,
                    }),
                    ..EngineKnown::default()
                },
            )]),
            ..Computer::default()
        };
        let mut engine = lamp_engine_rig(vec![Codex], Some(Codex));
        engine.set_readiness(BTreeMap::from([
            ("lamp".to_owned(), signed_out.clone()),
            ("desk".to_owned(), signed_out),
        ]));
        let root = tempfile::tempdir().unwrap();
        crate::direct::tests::put_fenced(
            root.path(),
            Codex,
            &crate::direct::tests::fenced_wrapper(Codex),
            crate::direct::tests::FENCED_SCRIPT,
        );
        let unfenced = tempfile::tempdir().unwrap();
        let direct = std::sync::Arc::new(crate::direct::Direct::new(
            Box::new(crate::direct::tests::Fake::of(
                pai_agent_gateway::Engine::Codex,
            )),
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
        ));
        let prepared = |engine: &mut Engine<Memory>, target: &str| {
            let request = lamp_prepare(engine, target, None);
            engine
                .handle(&request, &clock(0), false)
                .map(|_| launched_engine(engine))
                .map_err(|error| error.code)
        };
        crate::direct::set_test_lamp(Some(direct));
        crate::direct::set_test_root(Some(root.path().to_path_buf()));
        let lamp = prepared(&mut engine, "lamp");
        let desk = prepared(&mut engine, "desk");
        crate::direct::set_test_root(Some(unfenced.path().to_path_buf()));
        let lamp_unfenced = prepared(&mut engine, "lamp");
        crate::direct::set_test_lamp(None);
        crate::direct::set_test_root(Some(root.path().to_path_buf()));
        let lamp_direct_off = prepared(&mut engine, "lamp");
        crate::direct::set_test_root(None);
        assert_eq!(lamp, Ok(Codex));
        assert_eq!(desk, Err(ENGINE_NOT_SIGNED_IN));
        assert_eq!(lamp_unfenced, Err(ENGINE_NOT_SIGNED_IN));
        assert_eq!(lamp_direct_off, Err(ENGINE_NOT_SIGNED_IN));
    }

    /// #9646, #9647 (P2 on #9947): the targets answer says `"direct":true`
    /// on the lamp's target only while its Codex takes a make on its direct
    /// path (session on, namespaced wrapper here), so the voice hands it a
    /// make only then; off or not fenced, and on any other lamp, the field
    /// is absent and the answer is as before.
    #[test]
    fn the_targets_answer_says_direct_only_while_the_lamps_codex_takes_a_make() {
        use EngineKind::{Codex, Openclaw};
        let lamp_direct = |engine: &mut Engine<Memory>| {
            let told = engine
                .handle(&Request::Targets {}, &clock(0), false)
                .unwrap();
            let targets = told["targets"].as_array().unwrap().clone();
            let lamp = targets.iter().find(|t| t["alias"] == "lamp").unwrap();
            let desk = targets.iter().find(|t| t["alias"] == "desk").unwrap();
            assert!(desk.get("direct").is_none(), "{told}");
            (lamp["engine"].clone(), lamp.get("direct").cloned())
        };
        let root = tempfile::tempdir().unwrap();
        crate::direct::tests::put_fenced(
            root.path(),
            Codex,
            &crate::direct::tests::fenced_wrapper(Codex),
            crate::direct::tests::FENCED_SCRIPT,
        );
        let unfenced = tempfile::tempdir().unwrap();
        let direct = std::sync::Arc::new(crate::direct::Direct::new(
            Box::new(crate::direct::tests::Fake::of(
                pai_agent_gateway::Engine::Codex,
            )),
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
        ));
        let mut codex = lamp_engine_rig(vec![Codex], Some(Codex));
        let mut openclaw = lamp_engine_rig(vec![Openclaw], None);
        crate::direct::set_test_root(Some(root.path().to_path_buf()));
        let off = lamp_direct(&mut codex);
        crate::direct::set_test_lamp(Some(direct));
        let on = lamp_direct(&mut codex);
        let on_openclaw = lamp_direct(&mut openclaw);
        crate::direct::set_test_root(Some(unfenced.path().to_path_buf()));
        let not_fenced = lamp_direct(&mut codex);
        crate::direct::set_test_lamp(None);
        crate::direct::set_test_root(None);
        assert_eq!(on, (json!("codex"), Some(json!(true))));
        assert_eq!(off, (json!("codex"), None));
        assert_eq!(not_fenced, (json!("codex"), None));
        assert_eq!(on_openclaw, (json!("openclaw"), None));
        // Claude Code the same: direct only on its fenced direct session.
        let root = tempfile::tempdir().unwrap();
        crate::direct::tests::put_fenced(
            root.path(),
            EngineKind::Claude,
            &crate::direct::tests::fenced_wrapper(EngineKind::Claude),
            crate::direct::tests::FENCED_SCRIPT,
        );
        let direct = std::sync::Arc::new(crate::direct::Direct::new(
            Box::new(crate::direct::tests::Fake::of(
                pai_agent_gateway::Engine::Claude,
            )),
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
        ));
        let mut claude = lamp_engine_rig(vec![EngineKind::Claude], Some(EngineKind::Claude));
        crate::direct::set_test_root(Some(root.path().to_path_buf()));
        let off = lamp_direct(&mut claude);
        crate::direct::set_test_lamp(Some(direct));
        let on = lamp_direct(&mut claude);
        crate::direct::set_test_lamp(None);
        crate::direct::set_test_root(None);
        assert_eq!(on, (json!("claude"), Some(json!(true))));
        assert_eq!(off, (json!("claude"), None));
    }

    /// #8697: the person's default agent on a computer is kept in its own
    /// file, said in the targets answer as `remote_default`, and cleared in
    /// one step; the lamp's own target and default engine are untouched by
    /// it (one agent per lamp, #8665 route 5), and a prepare for the lamp
    /// still runs there on its default.
    #[test]
    fn a_remote_default_is_kept_apart_from_the_lamps_own_default_and_cleared_in_one_step() {
        use crate::readiness::{Computer, EngineKnown, Reading};
        use EngineKind::{Hermes, Openclaw};
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(crate::runtime::REMOTE_DEFAULT_FILE);
        let mut engine = lamp_engine_rig(vec![Openclaw, Hermes], Some(Openclaw));
        engine.set_readiness(BTreeMap::from([(
            "desk".to_owned(),
            Computer {
                engines: BTreeMap::from([(
                    "hermes".to_owned(),
                    EngineKnown {
                        installed: Some(Reading {
                            value: true,
                            read_ms: 0,
                        }),
                        ..EngineKnown::default()
                    },
                )]),
                ..Computer::default()
            },
        )]));
        let lamp_before = engine
            .handle(&Request::Targets {}, &clock(0), false)
            .unwrap()["targets"]
            .clone();
        let set = Request::RemoteDefault {
            computer: "desk".into(),
            agent: "Hermes".into(),
        };
        let told = crate::runtime::remote_default_operation(&set, &mut engine, &file).unwrap();
        assert_eq!(
            told["remote_default"],
            json!({"computer":"desk","agent":"hermes"})
        );
        assert_eq!(
            serde_json::from_slice::<Value>(&std::fs::read(&file).unwrap()).unwrap(),
            json!({"version":1,"computer":"desk","agent":"hermes"})
        );
        assert_eq!(
            crate::runtime::read_remote_default(&file),
            Some(RemoteDefault {
                computer: "desk".into(),
                agent: Hermes,
            })
        );
        let targets = engine
            .handle(&Request::Targets {}, &clock(0), false)
            .unwrap();
        assert_eq!(
            targets["remote_default"],
            json!({"computer":"desk","agent":"hermes"})
        );
        // The lamp's own entry, its engine and order, unchanged.
        assert_eq!(targets["targets"], lamp_before);
        let request = lamp_prepare(&engine, "lamp", None);
        engine.handle(&request, &clock(0), false).unwrap();
        assert_eq!(launched_engine(&engine), Openclaw);
        // Cleared: the file gone, nothing said, the lamp's own again.
        let cleared = crate::runtime::remote_default_operation(
            &Request::RemoteDefaultClear {},
            &mut engine,
            &file,
        )
        .unwrap();
        assert_eq!(cleared["remote_default"], Value::Null);
        assert!(!file.exists());
        assert_eq!(engine.remote_default(), None);
        let targets = engine
            .handle(&Request::Targets {}, &clock(0), false)
            .unwrap();
        assert_eq!(targets.get("remote_default"), None, "{targets}");
        // Cleared again: still fine, nothing to remove.
        crate::runtime::remote_default_operation(
            &Request::RemoteDefaultClear {},
            &mut engine,
            &file,
        )
        .unwrap();
        // Never on an untrusted route.
        assert_eq!(
            engine.handle(&set, &clock(0), false).unwrap_err().code,
            "untrusted"
        );
    }

    /// #8697: a remote default is refused for the lamp's own target, a
    /// computer not among the targets, or an agent that computer is not
    /// known to have; nothing is kept. The computer's own engine (Codex on
    /// the desk) is always among its agents.
    #[test]
    fn a_remote_default_is_refused_for_the_lamp_an_unknown_computer_or_an_agent_not_there() {
        use EngineKind::Openclaw;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(crate::runtime::REMOTE_DEFAULT_FILE);
        let mut engine = lamp_engine_rig(vec![Openclaw], Some(Openclaw));
        for (computer, agent, code) in [
            ("lamp", "openclaw", COMPUTER_UNKNOWN),
            ("nowhere", "hermes", COMPUTER_UNKNOWN),
            ("", "hermes", COMPUTER_UNKNOWN),
            ("desk", "hermes", AGENT_NOT_THERE),
            ("desk", "cursor", AGENT_NOT_THERE),
            ("desk", "", AGENT_NOT_THERE),
        ] {
            let set = Request::RemoteDefault {
                computer: computer.into(),
                agent: agent.into(),
            };
            let refused =
                crate::runtime::remote_default_operation(&set, &mut engine, &file).unwrap_err();
            assert_eq!(refused.code, code, "{computer} {agent}");
            assert!(!file.exists());
            assert_eq!(engine.remote_default(), None);
        }
        let own = Request::RemoteDefault {
            computer: "desk".into(),
            agent: "codex".into(),
        };
        crate::runtime::remote_default_operation(&own, &mut engine, &file).unwrap();
        assert_eq!(
            engine.remote_default(),
            Some(&RemoteDefault {
                computer: "desk".into(),
                agent: EngineKind::Codex,
            })
        );
    }

    /// #7019 (a): no app choice and no look yet after a start, the targets
    /// file saying OpenClaw: work naming no engine runs on the build's
    /// default, Hermes, and the targets answer says it.
    #[test]
    fn with_no_app_choice_and_no_look_yet_the_builds_default_wins_over_the_targets_file() {
        use crate::runtime::{LampSide, lamp_default, lamp_order};
        let side = LampSide::new(std::path::PathBuf::new());
        assert_eq!(side.app_choice(), None);
        assert_eq!(side.reported(), None);
        let mut engine = lamp_engine_rig(lamp_order(&side), lamp_default(&side));
        let request = lamp_prepare(&engine, "lamp", None);
        engine.handle(&request, &clock(0), false).unwrap();
        assert_eq!(launched_engine(&engine), EngineKind::Hermes);
        let told = engine
            .handle(&Request::Targets {}, &clock(0), false)
            .unwrap();
        assert!(
            told["targets"].as_array().unwrap().contains(
                &json!({"alias":"lamp","engine":"hermes","engines":["hermes","openclaw"]})
            ),
            "{told}"
        );
    }

    #[test]
    fn no_engine_named_runs_on_the_lamps_default_and_another_target_ignores_it() {
        use EngineKind::{Codex, Hermes, Openclaw};
        // No app choice: the targets file's engine.
        let mut engine = lamp_engine_rig(vec![Openclaw, Hermes], None);
        let request = lamp_prepare(&engine, "lamp", None);
        engine.handle(&request, &clock(0), false).unwrap();
        assert_eq!(launched_engine(&engine), Openclaw);
        // The default is Hermes: work naming none runs on it, and the
        // targets answer says it, with every engine of the lamp's.
        let mut engine = lamp_engine_rig(vec![Hermes, Openclaw], Some(Hermes));
        let request = lamp_prepare(&engine, "lamp", None);
        engine.handle(&request, &clock(0), false).unwrap();
        assert_eq!(launched_engine(&engine), Hermes);
        let told = engine
            .handle(&Request::Targets {}, &clock(0), false)
            .unwrap();
        assert!(
            told["targets"].as_array().unwrap().contains(
                &json!({"alias":"lamp","engine":"hermes","engines":["hermes","openclaw"]})
            ),
            "{told}"
        );
        // The app's choice not in the order: the file's.
        let mut engine = lamp_engine_rig(vec![Openclaw], Some(Hermes));
        let request = lamp_prepare(&engine, "lamp", None);
        engine.handle(&request, &clock(0), false).unwrap();
        assert_eq!(launched_engine(&engine), Openclaw);
        // Another target: an engine it is not known to have is ignored, it
        // lists no engines, and its last task is said (`used`).
        let mut engine = lamp_engine_rig(vec![Openclaw], None);
        let request = lamp_prepare(&engine, "desk", Some("hermes"));
        engine.handle(&request, &clock(0), false).unwrap();
        assert_eq!(launched_engine(&engine), Codex);
        let told = engine
            .handle(&Request::Targets {}, &clock(0), false)
            .unwrap();
        assert!(
            told["targets"]
                .as_array()
                .unwrap()
                .contains(&json!({"alias":"desk","engine":"codex","used":1})),
            "{told}"
        );
        // No lamp engines: no `engines` on the lamp's entry.
        let mut engine = lamp_engine_rig(Vec::new(), None);
        let told = engine
            .handle(&Request::Targets {}, &clock(0), false)
            .unwrap();
        assert!(
            told["targets"]
                .as_array()
                .unwrap()
                .contains(&json!({"alias":"lamp","engine":"openclaw"})),
            "{told}"
        );
    }

    /// #6492: an engine Harness reports on the lamp that is neither Hermes
    /// nor OpenClaw (Claude) is the default when it is first; naming it no
    /// longer picks it (one agent per lamp). The targets answer lists the
    /// lamp's engines in that order.
    #[test]
    fn a_third_engine_harness_reports_on_the_lamp_can_be_the_default_but_not_named() {
        use EngineKind::{Claude, Hermes, Openclaw};
        let mut engine = lamp_engine_rig(vec![Hermes, Claude, Openclaw], Some(Hermes));
        let request = lamp_prepare(&engine, "lamp", Some("claude"));
        engine.handle(&request, &clock(0), false).unwrap();
        assert_eq!(launched_engine(&engine), Hermes);
        assert_eq!(
            engine.state.tasks.last().unwrap().launch.target.project,
            crate::runtime::PAI_PROJECT
        );
        // Claude the default: work naming none runs on it.
        let mut engine = lamp_engine_rig(vec![Claude, Hermes, Openclaw], Some(Claude));
        let request = lamp_prepare(&engine, "lamp", None);
        engine.handle(&request, &clock(0), false).unwrap();
        assert_eq!(launched_engine(&engine), Claude);
        let told = engine
            .handle(&Request::Targets {}, &clock(0), false)
            .unwrap();
        assert!(
            told["targets"].as_array().unwrap().contains(&json!({
                "alias":"lamp","engine":"claude","engines":["claude","hermes","openclaw"]
            })),
            "{told}"
        );
    }

    #[test]
    fn the_targets_say_the_lamp_is_installing_only_with_the_switch_on_and_no_lamp_hermes() {
        let office = Target {
            machine_id: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
            project: "pai-tasks".into(),
            engine: EngineKind::Claude,
        };
        let lamp = Target {
            machine_id: "cccccccccccccccccccccccccccccccc".into(),
            project: crate::runtime::PAI_PROJECT.into(),
            engine: EngineKind::Hermes,
        };
        let answer = |targets: BTreeMap<String, Target>, on: bool| {
            let mut engine =
                Engine::open(Memory::default(), targets, STORE, SESSION, &clock(0)).unwrap();
            engine.hermes_on_lamp(on);
            engine
                .handle(&Request::Targets {}, &clock(0), false)
                .unwrap()
        };
        let installing = answer(BTreeMap::new(), true);
        assert_eq!(installing["lamp"], "installing");
        assert_eq!(installing["targets"], json!([]));
        let with_office = answer(
            BTreeMap::from([("office".to_owned(), office.clone())]),
            true,
        );
        assert_eq!(with_office["lamp"], "installing");
        // Switch off: as before.
        assert!(answer(BTreeMap::new(), false).get("lamp").is_none());
        // Hermes installed on the lamp: as before.
        let installed = answer(
            BTreeMap::from([
                ("office".to_owned(), office),
                (crate::runtime::PAI_TARGET.to_owned(), lamp),
            ]),
            true,
        );
        assert!(installed.get("lamp").is_none());
    }

    /// Just after a start, before the first targets look settled, the
    /// targets answer says the lamp is starting, and not once it settled:
    /// then an empty list is "not set up" (or "installing") as before.
    #[test]
    fn the_targets_say_the_lamp_is_starting_before_the_first_look_only() {
        let mut engine = Engine::open(
            Memory::default(),
            BTreeMap::new(),
            STORE,
            SESSION,
            &clock(0),
        )
        .unwrap();
        engine.hermes_on_lamp(true);
        engine.starting(true);
        let before = engine
            .handle(&Request::Targets {}, &clock(0), false)
            .unwrap();
        assert_eq!(before["lamp"], "starting", "{before}");
        engine.starting(false);
        let after = engine
            .handle(&Request::Targets {}, &clock(0), false)
            .unwrap();
        assert_eq!(after["lamp"], "installing", "{after}");
        engine.hermes_on_lamp(false);
        let after = engine
            .handle(&Request::Targets {}, &clock(0), false)
            .unwrap();
        assert!(after.get("lamp").is_none(), "{after}");
    }

    #[test]
    fn worst_case_json_escaped_observation_fits_reply_bound() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 0);
        let job = request_read(&mut engine, id, 0);
        let mut observed = data(&"\u{0001}".repeat(MAX_ANSWER_BYTES));
        observed.ask = Some("\u{0002}".repeat(MAX_ASK_BYTES));
        engine
            .finish_observation(&job, observed, &clock(0))
            .unwrap();
        let reply = engine
            .handle(
                &Request::GetObservation {
                    id,
                    observation_id: 1,
                },
                &clock(0),
                false,
            )
            .unwrap();
        let bytes = serde_json::to_vec(&reply).unwrap();
        assert!(bytes.len() > 32 * 1024);
        assert!(bytes.len() < MAX_REPLY_BYTES);
    }

    #[test]
    fn invalid_or_oversized_transcripts_do_not_enter_the_ledger() {
        for variant in 0..4 {
            let (mut engine, _) = opened();
            let id = accepted(&mut engine, 0);
            let job = request_read(&mut engine, id, 0);
            let mut observed = data("result");
            match variant {
                0 => observed.answer = "x".repeat(MAX_ANSWER_BYTES + 1),
                1 => observed.ask = Some("x".repeat(MAX_ASK_BYTES + 1)),
                2 => observed.state = "completed".into(),
                _ => observed.agent_id = "same-name".into(),
            }
            engine
                .finish_observation(&job, observed, &clock(0))
                .unwrap();
            assert!(engine.state.tasks[0].observations.is_empty());
            assert_eq!(
                engine.state.tasks[0].read.as_ref().unwrap().state,
                ReadState::Failed
            );
        }
    }

    #[test]
    fn clock_regression_boot_change_and_reused_process_identity_fail_closed() {
        for now in [
            Clock {
                boot_id: "other-boot".into(),
                monotonic_ms: 100,
            },
            clock(9),
        ] {
            let (mut engine, _) = opened();
            engine.tick(&clock(10)).unwrap();
            assert_eq!(engine.tick(&now).unwrap_err().code, "clock");
            assert!(engine.failed());
            assert_eq!(
                engine
                    .handle(&Request::Status {}, &clock(100), false)
                    .unwrap_err()
                    .code,
                "storage"
            );
        }
        let (_, memory) = opened();
        assert_eq!(
            Engine::open(memory, targets(), STORE, SESSION, &clock(1))
                .err()
                .unwrap()
                .code,
            "clock"
        );
        assert!(
            Clock {
                boot_id: "bad:clock".into(),
                monotonic_ms: 0
            }
            .check()
            .is_err()
        );
        assert!(
            Clock {
                boot_id: "a".repeat(129),
                monotonic_ms: 0
            }
            .check()
            .is_err()
        );
    }

    #[test]
    fn boot_restart_preserves_history_but_cannot_fabricate_observation_age() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 100);
        let observed = observe(&mut engine, id, "result", 101);
        let now = Clock {
            boot_id: "new-boot".into(),
            monotonic_ms: 0,
        };
        let mut recovered = Engine::open(memory, targets(), STORE, RESTART, &now).unwrap();
        assert_eq!(dispatch(&recovered, id), DispatchState::Accepted);
        assert_eq!(
            recovered
                .handle(&claim(&recovered, id, observed), &now, true)
                .unwrap_err()
                .code,
            "stale_observation"
        );
    }

    #[test]
    fn prompt_target_speech_and_checked_arithmetic_bounds_are_enforced() {
        let (mut engine, _) = opened();
        for text in [
            String::new(),
            "--force".into(),
            "x".repeat(MAX_PROMPT_BYTES + 1),
            "é".repeat(MAX_PROMPT_BYTES / 2 + 1),
            // Escaped to 6 bytes each, past the request line (P3 on #3239).
            "\u{1}".repeat(MAX_PROMPT_BYTES),
        ] {
            assert_eq!(
                engine
                    .handle(&preparation(&engine, &text), &clock(0), false)
                    .unwrap_err()
                    .code,
                "bad_text"
            );
        }
        // At the bound, in bytes, it is taken (2,000 since #2813; #7245,
        // 18 Nov: 3,000, the user's call, room for the make's reading list).
        assert_eq!(MAX_PROMPT_BYTES, 3000);
        engine
            .handle(
                &preparation(&engine, &"é".repeat(MAX_PROMPT_BYTES / 2)),
                &clock(0),
                false,
            )
            .unwrap();
        // 2,000 bytes escaped to 4,000 are taken, and the widest such
        // prepare still fits one request line.
        let escaped = "\"\n".repeat(MAX_PROMPT_BYTES / 2);
        let mut widest = preparation(&engine, &escaped);
        if let Request::Prepare { guard, target, .. } = &mut widest {
            guard.request_id = "r".repeat(64);
            *target = "t".repeat(64);
        }
        assert!(serde_json::to_string(&widest).unwrap().len() <= crate::protocol::MAX_LINE_BYTES);
        engine
            .handle(&preparation(&engine, &escaped), &clock(0), false)
            .unwrap();
        let mut request = preparation(&engine, "safe text");
        if let Request::Prepare { target, .. } = &mut request {
            *target = "not-provisioned".into();
        }
        assert_eq!(
            engine.handle(&request, &clock(0), false).unwrap_err().code,
            "target"
        );
        let id = accepted(&mut engine, 0);
        let observation = observe(&mut engine, id, "result", 0);
        let mut request = claim(&engine, id, observation);
        if let Request::ClaimSpeech { text, .. } = &mut request {
            *text = "é".repeat(501);
        }
        assert_eq!(
            engine.handle(&request, &clock(0), true).unwrap_err().code,
            "bad_text"
        );
        let memory = Memory::default();
        let mut engine = Engine::open(memory, targets(), STORE, SESSION, &clock(u64::MAX)).unwrap();
        assert_eq!(
            engine
                .handle(&preparation(&engine, "safe"), &clock(u64::MAX), false)
                .unwrap_err()
                .code,
            "full"
        );
        assert!(engine.state.tasks.is_empty());
    }

    /// The state the release after this one writes, as #1425's did on
    /// lamp-4ace on 18 October (#1505): a field on every stored type this
    /// build does not know, beside #1425's `Observed.told`, and a last
    /// receipt for a request this build has no `op` for, as #1425's `told`
    /// was to the builds before it.
    /// It opens: the tasks are kept, the receipt is dropped, and the next
    /// save writes none of what this build does not know.
    #[test]
    fn the_next_releases_state_opens_and_keeps_its_tasks() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        let observation = observe(&mut engine, id, "result", 0);
        engine
            .handle(&claim(&engine, id, observation), &clock(0), true)
            .unwrap();
        let mut next: Value =
            serde_json::from_slice(memory.0.borrow().bytes.as_ref().unwrap()).unwrap();
        let audit = next["saved_at"].clone();
        next["tasks"][0]["observations"][0]["told"] = audit.clone();
        // A task closing its harness, so `Close` is read past a later field
        // too (the reviewer on #1512).
        next["tasks"][0]["close"] = json!({"state": "attempting", "tries": 1, "attempted": audit,
                                           "finished": null, "code": null});
        // What this build knows of the task, to compare once it is saved again.
        let known = next["tasks"][0].clone();
        for path in [
            "",
            "/saved_at",
            "/tasks/0",
            "/tasks/0/dispatch",
            "/tasks/0/read",
            "/tasks/0/observations/0",
            "/tasks/0/observations/0/speech",
            "/tasks/0/close",
        ] {
            next.pointer_mut(path).unwrap()["later_field"] = json!({"from": "the next release"});
        }
        next["last_receipt"] = json!({
            "request": {"op": "a_later_op", "guard": {"store_id": STORE, "revision": 1,
                        "request_id": "later-1"}, "id": id, "observation_id": observation,
                        "session_id": SESSION},
            "response": {"ok": true, "told": true},
            "at": audit,
        });
        // A task's target, its launch and an observation's data stay strict:
        // the target is the targets file's type too, and the launch and the
        // data are under digests (the person's yes, and what was seen), so a
        // field added to them needs a `schema` bump (Jarvis on #1512). One
        // added without a bump leaves that task unread and kept, and the
        // store opens (#1680).
        for path in [
            "/tasks/0/launch/target",
            "/tasks/0/launch",
            "/tasks/0/observations/0/data",
        ] {
            let mut strict = next.clone();
            strict.pointer_mut(path).unwrap()["later_field"] = json!(1);
            let memory = Memory::default();
            memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&strict).unwrap());
            let engine = Engine::open(memory.clone(), targets(), STORE, RESTART, &clock(1))
                .unwrap_or_else(|error| panic!("{path}: {error}"));
            assert!(engine.state.tasks.is_empty(), "{path}");
            assert_eq!(written(&memory)["tasks"][0], strict["tasks"][0], "{path}");
        }
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&next).unwrap());
        let mut engine = Engine::open(memory.clone(), targets(), STORE, RESTART, &clock(1))
            .expect("the next release's state opens");
        assert_eq!(engine.set_aside(), None);
        assert_eq!(engine.state.tasks.len(), 1);
        assert_eq!(engine.state.tasks[0].id, id);
        assert!(
            engine.state.last_receipt.is_none(),
            "the later receipt is dropped"
        );
        // It goes on: a new hand-over is prepared and saved.
        prepare(&mut engine, 2);
        let saved = String::from_utf8(memory.0.borrow().bytes.clone().unwrap()).unwrap();
        assert!(!saved.contains("later_field"), "{saved}");
        // Nothing this build knows of the task is lost: the task as saved
        // again is the task as it was before the later fields, but for what
        // the restart itself moves on (its `updated`, and a close that was
        // under way when it stopped).
        let resaved: Value = serde_json::from_str(&saved).unwrap();
        let task = &resaved["tasks"][0];
        for field in [
            "id",
            "launch",
            "dispatch",
            "read",
            "prepared_digest",
            "created",
        ] {
            assert_eq!(task[field], known[field], "{field}");
        }
        // An observation's own record; its speech is moved on by the restart
        // (a claim under way becomes uncertain).
        for field in ["id", "digest", "data", "observed", "told", "seen_count"] {
            assert_eq!(
                task["observations"][0][field], known["observations"][0][field],
                "observation {field}"
            );
        }
        assert_eq!(task["close"]["tries"], known["close"]["tries"]);
        assert!(task["close"].is_object(), "the close is kept");
    }

    /// A receipt this build reads but that does not hold for it, as a later
    /// release's reply with a field added to it would be, is dropped and the
    /// store opens (the reviewer on #1512); before, the whole store was
    /// refused, as at 13:51.
    #[test]
    fn a_receipt_that_does_not_hold_is_dropped_and_the_store_opens() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        let observation = observe(&mut engine, id, "result", 0);
        engine
            .handle(&claim(&engine, id, observation), &clock(0), true)
            .unwrap();
        let original: Value =
            serde_json::from_slice(memory.0.borrow().bytes.as_ref().unwrap()).unwrap();
        for altered in [
            {
                let mut later = original.clone();
                later["last_receipt"]["response"]["later_field"] = json!(true);
                later
            },
            {
                let mut odd = original.clone();
                odd["last_receipt"]["response"]["claim_id"] = json!(999);
                odd
            },
        ] {
            let memory = Memory::default();
            memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&altered).unwrap());
            let engine = Engine::open(memory, targets(), STORE, RESTART, &clock(1))
                .expect("the store opens");
            assert!(engine.state.last_receipt.is_none());
            assert_eq!(engine.state.tasks.len(), 1);
        }
        // A fault elsewhere in the state is still refused.
        let mut broken = original.clone();
        broken["next_task_id"] = json!(1);
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&broken).unwrap());
        assert_eq!(
            Engine::open(memory, targets(), STORE, RESTART, &clock(1))
                .err()
                .unwrap()
                .code,
            "storage"
        );
    }

    /// #1505: a store set aside is said in the summary while its kept file
    /// is there, across a reopen, and not once it is gone (looked at again
    /// as the runtime does once a minute).
    #[test]
    fn a_store_kept_aside_is_in_the_summary_until_it_is_gone() {
        let (mut engine, memory) = opened();
        accepted(&mut engine, 0);
        assert!(engine.summary()["set_aside"].is_null());
        let mut newer: Value =
            serde_json::from_slice(memory.0.borrow().bytes.as_ref().unwrap()).unwrap();
        newer["schema"] = json!(SCHEMA + 1);
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&newer).unwrap());
        let engine = Engine::open(
            memory.clone(),
            targets(),
            "f".repeat(32).as_str(),
            RESTART,
            &clock(1),
        )
        .unwrap();
        let kept = engine.summary()["set_aside"].as_str().unwrap().to_owned();
        assert!(
            kept.starts_with(&format!("tasks.sqlite3.newer-{}-", SCHEMA + 1)),
            "{kept}"
        );
        drop(engine);
        let mut engine = Engine::open(
            memory.clone(),
            targets(),
            "f".repeat(32).as_str(),
            "4".repeat(32).as_str(),
            &clock(2),
        )
        .unwrap();
        assert_eq!(
            engine.summary()["set_aside"],
            json!(kept),
            "said after a reopen"
        );
        memory.0.borrow_mut().kept.clear();
        engine.look_aside();
        assert!(
            engine.summary()["set_aside"].is_null(),
            "gone: said no more"
        );
    }

    /// #1505: with targets for a newer build, a task offered is refused with
    /// why, nothing is kept, and the summary says the version.
    #[test]
    fn with_targets_for_a_newer_build_a_task_offered_is_refused() {
        let (mut engine, _memory) = opened();
        engine.targets_newer(2);
        let refused = engine
            .handle(
                &preparation(&engine, "Review this project."),
                &clock(0),
                false,
            )
            .unwrap_err();
        assert_eq!(refused.code, "targets_newer");
        assert!(engine.state.tasks.is_empty());
        assert_eq!(engine.summary()["targets_newer"], 2);
    }

    /// #1676: targets read again are used by the next hand-over, while a
    /// task handed over before keeps its own; targets that are not valid
    /// are refused and the ones before kept; and none at all leave nothing
    /// to hand over to.
    #[test]
    fn targets_read_again_are_used_from_then_on_and_a_task_keeps_its_own() {
        let (mut engine, _memory) = opened();
        let first = prepare(&mut engine, 10);
        let mut moved = targets();
        moved.get_mut("desk").unwrap().project = "moved-project".into();
        engine.set_targets(moved.clone()).unwrap();
        let second = prepare(&mut engine, 20);
        let project = |id: u64| {
            engine
                .state
                .tasks
                .iter()
                .find(|t| t.id == id)
                .unwrap()
                .launch
                .target
                .project
                .clone()
        };
        assert_eq!(project(first), "review-project");
        assert_eq!(project(second), "moved-project");
        let mut bad = moved.clone();
        bad.get_mut("desk").unwrap().machine_id = "not-a-machine".into();
        assert_eq!(engine.set_targets(bad).unwrap_err().code, "configuration");
        assert_eq!(engine.targets, moved, "the ones before are kept");
        engine.set_targets(BTreeMap::new()).unwrap();
        assert_eq!(engine.summary()["targets"], 0);
        let refused = engine
            .handle(
                &preparation(&engine, "Review this project."),
                &clock(30),
                false,
            )
            .unwrap_err();
        assert_eq!(refused.code, "target");
    }

    /// #1676: targets for a newer build read again turn hand-overs off and
    /// list none, and valid ones read after turn them on again.
    #[test]
    fn targets_for_a_newer_build_read_again_are_off_until_valid_ones_come() {
        let (mut engine, _memory) = opened();
        engine.targets_newer(2);
        assert_eq!(engine.summary()["targets"], 0);
        engine.set_targets(targets()).unwrap();
        assert!(engine.summary()["targets_newer"].is_null());
        prepare(&mut engine, 10);
    }

    /// #1676: with no Harness program, a task offered is refused with why
    /// and nothing is kept.
    #[test]
    fn with_no_harness_a_task_offered_is_refused_with_why() {
        let (mut engine, _memory) = opened();
        engine.no_harness();
        let refused = engine
            .handle(
                &preparation(&engine, "Review this project."),
                &clock(0),
                false,
            )
            .unwrap_err();
        assert_eq!(refused.code, "no_harness");
        assert!(engine.state.tasks.is_empty());
        assert_eq!(engine.summary()["no_harness"], true);
    }

    /// A task stored by a build that held it to the raw bound only still
    /// opens, though a new one like it is refused (the reviewer-lead on #3259).
    #[test]
    fn a_stored_task_over_the_escaped_bound_still_opens() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        let mut state = stored(&memory);
        let task = state.tasks.iter_mut().find(|task| task.id == id).unwrap();
        task.launch.prompt = "\u{1}".repeat(MAX_PROMPT_BYTES / 3 + 1);
        assert!(!prompt_fits(&task.launch.prompt));
        task.prepared_digest =
            digest(&(&state.store_id, task.id, &task.target_alias, &task.launch));
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&state).unwrap());
        let engine = Engine::open(memory, targets(), STORE, RESTART, &clock(1))
            .expect("the store opens with the task");
        assert_eq!(engine.state.tasks.len(), 1);
        assert_eq!(
            engine.state.tasks[0].launch.prompt,
            "\u{1}".repeat(MAX_PROMPT_BYTES / 3 + 1)
        );
    }

    /// A stored state with a field twice is refused, as before #1512, and
    /// not read with the last of the two: it is decoded from its bytes, never
    /// through a JSON value (found reading Second's #1562).
    #[test]
    fn a_stored_state_with_a_field_twice_is_refused() {
        let (mut engine, memory) = opened();
        accepted(&mut engine, 0);
        let text = String::from_utf8(memory.0.borrow().bytes.clone().unwrap()).unwrap();
        // A task with a field twice is not read either: it is kept as it is,
        // unread, and the store opens (#1680).
        let task = text.replacen("\"tasks\":[{", "\"tasks\":[{\"id\":9,", 1);
        assert_ne!(task, text);
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(task.into_bytes());
        let engine = Engine::open(memory.clone(), targets(), STORE, RESTART, &clock(1))
            .expect("the store opens without the task");
        assert!(engine.state.tasks.is_empty());
        let saved = String::from_utf8(memory.0.borrow().bytes.clone().unwrap()).unwrap();
        assert!(saved.contains("\"tasks\":[{\"id\":9,\"id\":"), "{saved}");
        for doubled in [
            text.replacen('{', "{\"next_task_id\":1,", 1),
            text.replacen('{', "{\"schema\":1,", 1),
        ] {
            assert_ne!(doubled, text);
            let memory = Memory::default();
            memory.0.borrow_mut().bytes = Some(doubled.into_bytes());
            assert_eq!(
                Engine::open(memory, targets(), STORE, RESTART, &clock(1))
                    .err()
                    .unwrap()
                    .code,
                "storage"
            );
        }
    }

    /// A receipt with a field written twice is dropped, not read with the
    /// last of the two, and the store opens (the reviewer on #1570).
    #[test]
    fn a_receipt_with_a_field_twice_is_dropped() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        let observation = observe(&mut engine, id, "result", 0);
        engine
            .handle(&claim(&engine, id, observation), &clock(0), true)
            .unwrap();
        let text = String::from_utf8(memory.0.borrow().bytes.clone().unwrap()).unwrap();
        let doubled = text.replacen("\"last_receipt\":{", "\"last_receipt\":{\"at\":null,", 1);
        assert_ne!(doubled, text);
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(doubled.into_bytes());
        let engine = Engine::open(memory, targets(), STORE, RESTART, &clock(1))
            .expect("the store opens without the receipt");
        assert!(engine.state.last_receipt.is_none());
        assert_eq!(engine.state.tasks.len(), 1);
    }

    /// The receipt's journal line names a plain `op` only: anything else is
    /// `unknown`, so nothing of a request's words reaches the journal (the
    /// first builder on #1512).
    #[test]
    fn a_dropped_receipt_names_only_a_plain_op() {
        let named = |op: Value| receipt_op(&json!({"request": {"op": op}})).to_owned();
        assert_eq!(named(json!("a_later_op")), "a_later_op");
        for odd in [
            json!("Told"),
            json!("told me the plan"),
            json!("x".repeat(33)),
            json!(""),
            json!(7),
            Value::Null,
        ] {
            assert_eq!(named(odd.clone()), "unknown", "{odd}");
        }
        assert_eq!(receipt_op(&json!({})), "unknown");
    }

    fn written(memory: &Memory) -> Value {
        serde_json::from_slice(memory.0.borrow().bytes.as_ref().unwrap()).unwrap()
    }

    /// #1854, the first builder on #1872: a store with no Devin task stays
    /// schema 1, so a rollback to a build before Devin keeps the person's
    /// hand-overs; one written as 2 whose Devin work is gone goes back to 1.
    #[test]
    fn a_store_with_no_devin_task_is_written_as_schema_one() {
        let (mut engine, memory) = opened();
        accepted(&mut engine, 0);
        assert_eq!(written(&memory)["schema"], 1);
        let mut later = written(&memory);
        later["schema"] = json!(2);
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&later).unwrap());
        let mut engine = Engine::open(memory.clone(), targets(), STORE, RESTART, &clock(1))
            .expect("a schema-2 store opens");
        assert!(engine.set_aside().is_none());
        assert_eq!(engine.state.tasks.len(), 1);
        assert_eq!(written(&memory)["schema"], 1);
        prepare(&mut engine, 2);
        assert_eq!(written(&memory)["schema"], 1);
    }

    /// #1854: a store that holds a Devin task is written as 2, which a build
    /// before Devin sets aside; one that names Devin under schema 1 is
    /// refused, never read.
    #[test]
    fn a_store_with_a_devin_task_is_written_as_schema_two() {
        let devin = || {
            let mut staff = targets();
            staff.get_mut("desk").unwrap().engine = EngineKind::Devin;
            staff
        };
        let memory = Memory::default();
        let mut engine = Engine::open(memory.clone(), devin(), STORE, SESSION, &clock(0)).unwrap();
        assert_eq!(written(&memory)["schema"], 1);
        prepare(&mut engine, 0);
        let stored = written(&memory);
        assert_eq!(stored["schema"], 2);
        assert_eq!(stored["tasks"][0]["launch"]["target"]["engine"], "devin");
        drop(engine);
        let engine = Engine::open(memory.clone(), devin(), STORE, RESTART, &clock(1))
            .expect("a schema-2 store opens");
        assert_eq!(engine.state.tasks.len(), 1);
        assert_eq!(written(&memory)["schema"], 2);
        drop(engine);
        let mut wrong = written(&memory);
        wrong["schema"] = json!(1);
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&wrong).unwrap());
        assert!(Engine::open(memory, devin(), STORE, RESTART, &clock(2)).is_err());
    }

    /// #1854: a store that holds a Devin Cloud task is written as 3, which a
    /// build before it sets aside; its `cloud_` agent id is kept and read
    /// back; one that names Devin Cloud under schema 2 is refused.
    #[test]
    fn a_store_with_a_devin_cloud_task_is_written_as_schema_three() {
        let cloud = || {
            let mut staff = targets();
            let desk = staff.get_mut("desk").unwrap();
            desk.engine = EngineKind::DevinCloud;
            desk.project = String::new();
            staff
        };
        let memory = Memory::default();
        let mut engine = Engine::open(memory.clone(), cloud(), STORE, SESSION, &clock(0)).unwrap();
        assert_eq!(written(&memory)["schema"], 1);
        prepare(&mut engine, 0);
        let stored = written(&memory);
        assert_eq!(stored["schema"], 3);
        assert_eq!(
            stored["tasks"][0]["launch"]["target"]["engine"],
            "devin-cloud"
        );
        assert_eq!(stored["tasks"][0]["launch"]["target"]["project"], "");
        drop(engine);
        let engine = Engine::open(memory.clone(), cloud(), STORE, RESTART, &clock(1))
            .expect("a schema-3 store opens");
        assert_eq!(engine.state.tasks.len(), 1);
        drop(engine);
        let mut wrong = written(&memory);
        wrong["schema"] = json!(2);
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&wrong).unwrap());
        assert!(Engine::open(memory, cloud(), STORE, RESTART, &clock(2)).is_err());
    }

    /// #3504: a store that holds a Hermes task is written as 4, which a
    /// build before it sets aside; one that names Hermes under schema 3 is
    /// refused. A store without one stays as low as its other tasks need.
    #[test]
    fn a_store_with_a_hermes_task_is_written_as_schema_four() {
        let hermes = || {
            let mut staff = targets();
            staff.get_mut("desk").unwrap().engine = EngineKind::Hermes;
            staff
        };
        let memory = Memory::default();
        let mut engine = Engine::open(memory.clone(), hermes(), STORE, SESSION, &clock(0)).unwrap();
        assert_eq!(written(&memory)["schema"], 1);
        prepare(&mut engine, 0);
        let stored = written(&memory);
        assert_eq!(stored["schema"], 4);
        assert_eq!(stored["tasks"][0]["launch"]["target"]["engine"], "hermes");
        drop(engine);
        let engine = Engine::open(memory.clone(), hermes(), STORE, RESTART, &clock(1))
            .expect("a schema-4 store opens");
        assert_eq!(engine.state.tasks.len(), 1);
        drop(engine);
        let mut wrong = written(&memory);
        wrong["schema"] = json!(3);
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&wrong).unwrap());
        assert!(Engine::open(memory, hermes(), STORE, RESTART, &clock(2)).is_err());
    }

    /// #6226: a store that holds an OpenClaw task is written as 7, which a
    /// build before it sets aside; one that names OpenClaw under schema 6 is
    /// refused. A store without one stays as low as its other tasks need.
    #[test]
    fn a_store_with_an_openclaw_task_is_written_as_schema_seven() {
        let openclaw = || {
            let mut staff = targets();
            staff.get_mut("desk").unwrap().engine = EngineKind::Openclaw;
            staff
        };
        let memory = Memory::default();
        let mut engine =
            Engine::open(memory.clone(), openclaw(), STORE, SESSION, &clock(0)).unwrap();
        assert_eq!(written(&memory)["schema"], 1);
        prepare(&mut engine, 0);
        let stored = written(&memory);
        assert_eq!(stored["schema"], 7);
        assert_eq!(stored["tasks"][0]["launch"]["target"]["engine"], "openclaw");
        drop(engine);
        let engine = Engine::open(memory.clone(), openclaw(), STORE, RESTART, &clock(1))
            .expect("a schema-7 store opens");
        assert_eq!(engine.state.tasks.len(), 1);
        drop(engine);
        let mut wrong = written(&memory);
        wrong["schema"] = json!(6);
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&wrong).unwrap());
        assert!(Engine::open(memory, openclaw(), STORE, RESTART, &clock(2)).is_err());
    }

    /// #5535: a task whose launch names the session the person asked for
    /// is stored with it and written as 5, which a build before it sets
    /// aside; one that names a session under schema 4 is refused. A task
    /// with none is stored and digested as before, with no `session` key.
    #[test]
    fn a_store_with_a_named_session_is_written_as_schema_five() {
        let memory = Memory::default();
        let mut engine =
            Engine::open(memory.clone(), targets(), STORE, SESSION, &clock(0)).unwrap();
        prepare(&mut engine, 0);
        let plain = written(&memory);
        assert_eq!(plain["schema"], 1);
        assert!(plain["tasks"][0]["launch"].get("session").is_none());
        let mut request = preparation(&engine, "Add a line to the readme.");
        if let Request::Prepare { session, .. } = &mut request {
            *session = Some("docs update".into());
        }
        engine.handle(&request, &clock(1), true).unwrap();
        let stored = written(&memory);
        assert_eq!(stored["schema"], 5);
        assert_eq!(stored["tasks"][1]["launch"]["session"], "docs update");
        drop(engine);
        let engine = Engine::open(memory.clone(), targets(), STORE, RESTART, &clock(2))
            .expect("a schema-5 store opens");
        assert_eq!(
            engine.state.tasks[1].launch.session.as_deref(),
            Some("docs update")
        );
        drop(engine);
        let mut wrong = written(&memory);
        wrong["schema"] = json!(4);
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&wrong).unwrap());
        assert!(Engine::open(memory, targets(), STORE, RESTART, &clock(3)).is_err());
        // Words that are not a session's name prepare nothing.
        let (mut engine, _) = opened();
        let mut request = preparation(&engine, "Add a line to the readme.");
        if let Request::Prepare { session, .. } = &mut request {
            *session = Some("docs\nrm".into());
        }
        let refused = engine.handle(&request, &clock(1), true).unwrap_err();
        assert_eq!(refused.code, "bad_session");
    }

    /// A store from a newer `schema` is set aside whole and this build
    /// starts with an empty one, never destroying it (#1505).
    #[test]
    fn a_newer_schema_is_set_aside_whole_and_a_new_store_begins() {
        let (mut engine, memory) = opened();
        accepted(&mut engine, 0);
        let mut newer: Value =
            serde_json::from_slice(memory.0.borrow().bytes.as_ref().unwrap()).unwrap();
        newer["schema"] = json!(SCHEMA + 1);
        newer["tasks"][0]["dispatch"]["state"] = json!("a_state_from_later");
        let bytes = serde_json::to_vec(&newer).unwrap();
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(bytes.clone());
        let engine = Engine::open(
            memory.clone(),
            targets(),
            "f".repeat(32).as_str(),
            RESTART,
            &clock(1),
        )
        .expect("a newer store is set aside, not refused");
        let kept = engine.set_aside().unwrap().to_owned();
        assert!(
            kept.starts_with(&format!("tasks.sqlite3.newer-{}-", SCHEMA + 1)),
            "{kept}"
        );
        assert_eq!(
            memory.0.borrow().kept,
            [(kept, bytes)],
            "kept byte for byte"
        );
        assert!(engine.state.tasks.is_empty());
        assert_eq!(engine.store_id(), "f".repeat(32), "a new store, its own id");
        assert_eq!(engine.state.schema, OLDEST_SCHEMA);
    }

    /// The states kept as fixtures, one for each change of the state's
    /// shape, each written by its day's build ([`write_a_state_fixture`]).
    /// Every later build reads each with its tasks as they were, so an
    /// update never leaves a lamp's tasks behind (the build row "Updates
    /// cover the whole lamp, V3 to V5"). Opened as an update's restart opens
    /// it, the same boot later, and after a reboot (the reviewer-lead's P3 on
    /// #2420).
    #[test]
    fn each_kept_state_reads_with_its_tasks() {
        let kept: [(&str, &[u8]); 1] = [(
            "2026-10-21",
            include_bytes!("../tests/fixtures/stores/state-2026-10-21.json"),
        )];
        let rebooted = Clock {
            boot_id: "later-boot".into(),
            monotonic_ms: 50,
        };
        for (day, bytes) in kept {
            for (how, opened) in [("later", clock(1_000)), ("rebooted", rebooted.clone())] {
                let day = format!("{day}, {how}");
                let memory = Memory::default();
                memory.0.borrow_mut().bytes = Some(bytes.to_vec());
                let engine =
                    Engine::open(memory, targets(), "f".repeat(32).as_str(), RESTART, &opened)
                        .unwrap_or_else(|error| panic!("{day}: {error}"));
                assert_eq!(engine.store_id(), STORE, "{day}: the same store");
                assert_eq!(engine.set_aside(), None, "{day}: nothing set aside");
                // The one still queued when its session ended is invalidated,
                // as at any restart; the others are as they were written.
                assert_eq!(
                    [1, 2, 3].map(|id| dispatch(&engine, id)),
                    [
                        DispatchState::Accepted,
                        DispatchState::Uncertain,
                        DispatchState::Invalidated
                    ],
                    "{day}"
                );
                let speech = engine.state.tasks[0].observations[0].speech.as_ref();
                assert_eq!(
                    speech.map(|speech| speech.text.as_str()),
                    Some("The agent reports that its review is available."),
                    "{day}"
                );
            }
        }
    }

    /// Writes this build's state, with a task told, one running and one
    /// still queued, to the path in `PAI_TASKS_STATE_FIXTURE`. Run by hand
    /// when the state's shape changes, keeping the fixtures already kept:
    /// each is read by every later build's
    /// [`each_kept_state_reads_with_its_tasks`].
    #[test]
    #[ignore = "writes a state fixture: run by hand with PAI_TASKS_STATE_FIXTURE set"]
    fn write_a_state_fixture() {
        let path = pai_env::var_os("PAI_TASKS_STATE_FIXTURE").expect("PAI_TASKS_STATE_FIXTURE");
        let (mut engine, memory) = opened();
        let told_id = told(&mut engine, "idle", 100);
        let running_id = accepted(&mut engine, 200);
        let queued_id = queued(&mut engine, 400);
        assert_eq!((told_id, running_id, queued_id), (1, 2, 3));
        std::fs::write(path, memory.0.borrow().bytes.as_ref().unwrap()).unwrap();
    }

    /// Requests stay strict: a request this build has no `op` for is
    /// refused, as before (#1505 relaxes the stored state only).
    #[test]
    fn a_request_from_a_later_release_is_still_refused() {
        assert!(serde_json::from_value::<Request>(json!({"op": "a_later_op"})).is_err());
        assert!(
            serde_json::from_value::<Request>(json!({"op": "status", "later_field": 1})).is_err()
        );
    }

    #[test]
    fn malformed_snapshots_fail_closed_before_writing() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        let observation = observe(&mut engine, id, "result", 0);
        engine
            .handle(&claim(&engine, id, observation), &clock(0), true)
            .unwrap();
        let original: Value =
            serde_json::from_slice(memory.0.borrow().bytes.as_ref().unwrap()).unwrap();
        // A newer `schema`, a field this build does not know, and a receipt
        // that does not hold (7) are read one release forward, not refused
        // (#1505's tests below).
        for variant in [2, 3, 4, 5, 6, 8] {
            let mut altered = original.clone();
            match variant {
                2 => altered["next_task_id"] = json!(1),
                3 => altered["tasks"][0]["prepared_digest"] = json!("0".repeat(64)),
                4 => altered["tasks"][0]["dispatch"]["state"] = json!("prepared"),
                5 => altered["tasks"][0]["observations"][0]["digest"] = json!("0".repeat(64)),
                6 => {
                    altered["tasks"][0]["observations"][0]["speech"]["text_digest"] =
                        json!("0".repeat(64))
                }
                _ => altered["tasks"][0]["read"]["observation_id"] = json!(999),
            }
            let memory = Memory::default();
            memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&altered).unwrap());
            assert_eq!(
                Engine::open(memory.clone(), targets(), STORE, RESTART, &clock(1))
                    .err()
                    .unwrap()
                    .code,
                "storage",
                "variant {variant}"
            );
            assert_eq!(memory.0.borrow().writes, 0);
        }
        for bytes in [Vec::new(), b"{}".to_vec(), vec![b' '; MAX_STATE_BYTES + 1]] {
            let memory = Memory::default();
            memory.0.borrow_mut().bytes = Some(bytes);
            assert_eq!(
                Engine::open(memory, targets(), STORE, RESTART, &clock(1))
                    .err()
                    .unwrap()
                    .code,
                "storage"
            );
        }
    }

    #[test]
    fn failed_prepare_or_observation_commit_is_not_installed_in_memory() {
        let (mut engine, memory) = opened();
        memory.0.borrow_mut().fail_before = true;
        assert_eq!(
            engine
                .handle(&preparation(&engine, "not committed"), &clock(0), false)
                .unwrap_err()
                .code,
            "storage"
        );
        assert!(engine.state.tasks.is_empty());
        assert!(stored(&memory).tasks.is_empty());
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 0);
        let job = request_read(&mut engine, id, 0);
        memory.0.borrow_mut().fail_before = true;
        assert_eq!(
            engine
                .finish_observation(&job, data("not committed"), &clock(1))
                .unwrap_err()
                .code,
            "storage"
        );
        assert!(engine.state.tasks[0].observations.is_empty());
        assert_eq!(
            stored(&memory).tasks[0].read.as_ref().unwrap().state,
            ReadState::Attempting
        );
    }

    #[test]
    fn reused_remote_agent_and_creation_ids_never_bind_distinct_tasks() {
        for outcome in [
            LaunchOutcome::Created {
                agent_id: AGENT.into(),
            },
            LaunchOutcome::Pending {
                creation_id: "creation-key-00000001".into(),
            },
        ] {
            let (mut engine, memory) = opened();
            let first = queued(&mut engine, 0);
            engine.begin_launch(&clock(0)).unwrap();
            engine
                .finish_launch(first, outcome.clone(), &clock(0))
                .unwrap();
            let second = queued(&mut engine, 0);
            engine.begin_launch(&clock(0)).unwrap();
            engine.finish_launch(second, outcome, &clock(0)).unwrap();
            assert_eq!(dispatch(&engine, second), DispatchState::Uncertain);
            assert_eq!(
                engine.state.tasks[1].dispatch.code.as_deref(),
                Some("reused_remote_id")
            );
            let mut invalid = stored(&memory);
            invalid.tasks[1].dispatch = invalid.tasks[0].dispatch.clone();
            assert_eq!(invalid.check().unwrap_err().code, "storage");
        }
    }

    #[test]
    fn receipt_revision_must_identify_the_actual_committed_effect() {
        let (mut engine, memory) = opened();
        prepare(&mut engine, 10);
        let mut invalid = stored(&memory);
        let receipt = invalid.last_receipt.as_mut().unwrap();
        receipt.at.monotonic_ms = 9;
        assert_eq!(invalid.check().unwrap_err().code, "storage");
    }

    /// #560, the first builder's bound (2026-10-16, 20:49): a person at the
    /// lamp who handed work to it hears the result within 20 s of its agent
    /// settling. The tasks part's share of that can be no more than the
    /// whole, so an agent that settles must be listed as settled
    /// ([`Engine::settled_within`], what `tasks/status` says) by then.
    /// The watch alone looks too seldom for it (30 s, then 2 min, and a
    /// second look 10 s later), so the end is pushed: Harness's own `wait`
    /// (`serve --push-wait`) comes back when the agent ends, after its two
    /// looks [`WAIT_LOOKS_MS`] apart, and [`Engine::push`] reads it at once.
    const RESULT_HEARD_WITHIN_MS: u64 = 20_000;
    /// Harness's `wait` looks every 3 s and calls an agent done on two looks
    /// at one turn (Harness 0.4.17), so it returns within two looks.
    const WAIT_LOOKS_MS: u64 = 2 * 3_000;

    #[test]
    fn an_agent_that_settles_is_listed_settled_within_the_time_the_result_is_owed() {
        let at_work = || Observation {
            state: "working".into(),
            tools: 0,
            ..data("")
        };
        let mut late = Vec::new();
        // Soon after the hand-over, while the watch looks often, and after
        // its first ten minutes, when it looks every two.
        for settles_after in [1_000, 45_000, WATCH_EARLY_FOR_MS + 5_000] {
            let (mut engine, _) = opened();
            let id = accepted(&mut engine, 10);
            let settled_at = 10 + settles_after;
            let owed_by = settled_at + RESULT_HEARD_WITHIN_MS;
            let mut listed = None;
            // The runtime asks whether a look is due every tick (10 ms);
            // each second here is generous to the watch. Harness answers at
            // once: at work before the agent settles, done after.
            let mut at = 10;
            let mut pushed = false;
            while listed.is_none() && at <= owed_by + WATCH_LATER_MS {
                // The wait comes back two looks after the agent settled; the
                // runtime pushes until a read is taken.
                let push = !pushed && at >= settled_at + WAIT_LOOKS_MS;
                let push = push && engine.push(id, &clock(at)).unwrap();
                pushed |= push;
                if push || engine.watch(&clock(at)).unwrap() {
                    let job = engine.begin_observation(&clock(at)).unwrap().unwrap();
                    let seen = if at < settled_at {
                        at_work()
                    } else {
                        data("The names: Lumi, Sunny and Archie.")
                    };
                    engine.finish_observation(&job, seen, &clock(at)).unwrap();
                }
                if !engine.settled_within(&clock(at), u64::MAX).is_empty() {
                    listed = Some(at);
                }
                at += 1_000;
            }
            if listed.is_none_or(|listed| listed > owed_by) {
                late.push(format!(
                    "settled {settles_after} ms after the hand-over, listed {} s after it settled",
                    listed.map_or("never".into(), |listed| ((listed - settled_at) / 1_000)
                        .to_string())
                ));
            }
        }
        assert!(
            late.is_empty(),
            "owed within {RESULT_HEARD_WITHIN_MS} ms: {late:?}"
        );
    }

    #[test]
    fn a_push_reads_at_once_keeps_an_idle_answer_and_is_refused_when_it_cannot_be_taken() {
        let (mut engine, memory) = opened();
        // Not handed over yet: nothing to push.
        let prepared = prepare(&mut engine, 5);
        assert!(!engine.push(prepared, &clock(5)).unwrap());
        let id = accepted(&mut engine, 10);
        // A read already asked for: refused, the caller tries again.
        let job = request_read(&mut engine, id, 20);
        assert!(!engine.push(id, &clock(20)).unwrap());
        engine
            .finish_observation(
                &job,
                Observation {
                    state: "working".into(),
                    ..data("Halfway.")
                },
                &clock(30),
            )
            .unwrap();
        // Long before the watch's own look: read now, stored as confirmed.
        assert!(engine.push(id, &clock(40)).unwrap());
        let saved = stored(&memory);
        let index = find(&saved, id).unwrap();
        assert!(saved.tasks[index].read.as_ref().unwrap().confirmed);
        assert_eq!(engine.pushed(), std::collections::BTreeSet::from([id]));
        let job = engine.begin_observation(&clock(40)).unwrap().unwrap();
        engine
            .finish_observation(&job, data("Lumi, Sunny and Archie."), &clock(41))
            .unwrap();
        // Kept on that one read, with no second look; settled, so no more.
        let task = &engine.state.tasks[find(&engine.state, id).unwrap()];
        assert_eq!(task.observations.len(), 2);
        assert!(task.watch_idle.is_none());
        assert!(!engine.push(id, &clock(50)).unwrap());
        assert!(!engine.push(999, &clock(50)).unwrap());
    }

    /// ee17 task 13: a direct run's end is read at once (a push), not at
    /// the watch's next read 30 s on; pushed once; with no direct session,
    /// nothing is pushed.
    #[test]
    fn a_direct_runs_end_is_read_at_once() {
        let (mut engine, _memory) = opened();
        let id = accepted(&mut engine, 10);
        let mut pushed = std::collections::BTreeSet::new();
        // No direct session: nothing pushed, the watch's schedule holds.
        engine.push_direct_ended(&clock(20), &mut pushed).unwrap();
        assert!(engine.begin_observation(&clock(20)).unwrap().is_none());
        crate::direct::set_test_lamp(Some(crate::direct::tests::lamp_owning(
            AGENT,
            "Lumi, Sunny and Archie.",
        )));
        engine.push_direct_ended(&clock(20), &mut pushed).unwrap();
        let job = engine.begin_observation(&clock(20));
        crate::direct::set_test_lamp(None);
        let job = job.unwrap().expect("read at once, 10 ms after the end");
        assert_eq!((job.task_id, job.agent_id.as_str()), (id, AGENT));
        assert_eq!(pushed.into_iter().collect::<Vec<_>>(), vec![id]);
    }

    /// ee17 2026-11-23 18:1x: a direct run failed by a gateway drop. Its
    /// observation, read from the direct session, carries the
    /// drop's "try again" words as `data.answer`, the field the voice's
    /// stopped-task news reads (`GetObservation`), state `failed`.
    #[test]
    fn a_dropped_direct_runs_observation_answer_is_the_try_again_words() {
        let (mut engine, _memory) = opened();
        let id = accepted(&mut engine, 10);
        let mut pushed = std::collections::BTreeSet::new();
        crate::direct::set_test_lamp(Some(crate::direct::tests::lamp_dropped(AGENT)));
        engine.push_direct_ended(&clock(20), &mut pushed).unwrap();
        let job = engine.begin_observation(&clock(20)).unwrap().unwrap();
        let observed = crate::direct::lamp_owns(AGENT).and_then(|direct| direct.observe(AGENT));
        crate::direct::set_test_lamp(None);
        let observed = observed.expect("the direct session's");
        engine
            .finish_observation(&job, observed, &clock(25))
            .unwrap();
        let task = &engine.state.tasks[find(&engine.state, id).unwrap()];
        let observation_id = task.observations[0].id;
        let got = engine
            .handle(
                &Request::GetObservation { id, observation_id },
                &clock(26),
                false,
            )
            .unwrap();
        assert_eq!(got["data"]["state"], "failed");
        assert_eq!(got["data"]["answer"], pai_agent_gateway::DROPPED);
    }

    /// U4 on the direct path: a direct turn's idle answer is the run's
    /// final event, whole, so the watch keeps it at its first look (no
    /// second identical read), stamped with this boot's clock, and it is in
    /// `settled[]` at once; the same read of a Harness agent is only seen
    /// once (`idle_once`).
    #[test]
    fn a_direct_turns_first_idle_answer_is_kept_and_settled_at_once() {
        for direct in [false, true] {
            let (mut engine, _memory) = opened();
            let id = accepted(&mut engine, 10);
            if direct {
                crate::direct::set_test_lamp(Some(crate::direct::tests::lamp_owning(
                    AGENT,
                    "Lumi, Sunny and Archie.",
                )));
            }
            let at = 10 + WATCH_EARLY_MS;
            assert!(engine.watch(&clock(at)).unwrap());
            let job = engine.begin_observation(&clock(at)).unwrap().unwrap();
            engine
                .finish_observation(&job, data("Lumi, Sunny and Archie."), &clock(at + 5))
                .unwrap();
            crate::direct::set_test_lamp(None);
            let task = &engine.state.tasks[find(&engine.state, id).unwrap()];
            if direct {
                assert_eq!(task.observations.len(), 1);
                assert_eq!(task.observations[0].observed.boot_id, "test-boot");
                assert_eq!(task.observations[0].observed.monotonic_ms, at + 5);
                let settled = engine.settled_within(&clock(at + 6), u64::MAX);
                assert_eq!(settled.len(), 1);
                assert_eq!(
                    (settled[0].task_id, settled[0].state.as_str()),
                    (id, "idle")
                );
            } else {
                assert!(task.observations.is_empty());
                assert_eq!(
                    task.read.as_ref().unwrap().code.as_deref(),
                    Some("idle_once")
                );
                assert!(engine.settled_within(&clock(at + 6), u64::MAX).is_empty());
            }
        }
    }

    #[test]
    fn the_watch_looks_on_its_own_keeps_only_what_is_settled_and_then_stops() {
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 10);
        let task =
            |engine: &Engine<Memory>| engine.state.tasks[find(&engine.state, id).unwrap()].clone();
        let at_work = || Observation {
            state: "working".into(),
            tools: 0,
            ..data("")
        };
        // Half a minute after it was handed over, not before.
        assert!(!engine.watch(&clock(10 + WATCH_EARLY_MS - 1)).unwrap());
        assert!(engine.watch(&clock(10 + WATCH_EARLY_MS)).unwrap());
        // One read at a time.
        assert!(!engine.watch(&clock(10 + WATCH_EARLY_MS)).unwrap());
        let job = engine
            .begin_observation(&clock(10 + WATCH_EARLY_MS))
            .unwrap()
            .unwrap();
        assert!(!engine.watch(&clock(10 + 3 * WATCH_EARLY_MS)).unwrap());
        // Still at work: nothing is kept, and the read ends `working`.
        let first = WATCH_EARLY_MS + 20;
        engine
            .finish_observation(&job, at_work(), &clock(first))
            .unwrap();
        assert!(task(&engine).observations.is_empty());
        assert_eq!(task(&engine).read.unwrap().code.as_deref(), Some("working"));
        // The next look half a minute after that one ended. An idle agent
        // with no answer has not begun.
        assert!(!engine.watch(&clock(first + WATCH_EARLY_MS - 1)).unwrap());
        assert!(engine.watch(&clock(first + WATCH_EARLY_MS)).unwrap());
        let job = engine
            .begin_observation(&clock(first + WATCH_EARLY_MS))
            .unwrap()
            .unwrap();
        let second = first + WATCH_EARLY_MS + 5;
        engine
            .finish_observation(&job, data("  "), &clock(second))
            .unwrap();
        assert!(task(&engine).observations.is_empty());
        // After ten minutes, every two.
        let late = 10 + WATCH_EARLY_FOR_MS;
        assert!(engine.watch(&clock(late)).unwrap());
        let job = engine.begin_observation(&clock(late)).unwrap().unwrap();
        engine
            .finish_observation(&job, at_work(), &clock(late))
            .unwrap();
        assert!(!engine.watch(&clock(late + WATCH_LATER_MS - 1)).unwrap());
        assert!(engine.watch(&clock(late + WATCH_LATER_MS)).unwrap());
        // Finished: seen once, not kept yet; looked at again soon.
        let job = engine
            .begin_observation(&clock(late + WATCH_LATER_MS))
            .unwrap()
            .unwrap();
        let once = late + WATCH_LATER_MS + 3_000;
        engine
            .finish_observation(&job, data("Lumi, Sunny and Archie."), &clock(once))
            .unwrap();
        assert!(task(&engine).observations.is_empty());
        assert_eq!(
            task(&engine).read.unwrap().code.as_deref(),
            Some("idle_once")
        );
        assert!(!engine.watch(&clock(once + WATCH_CONFIRM_MS - 1)).unwrap());
        assert!(engine.watch(&clock(once + WATCH_CONFIRM_MS)).unwrap());
        // The same answer again: kept, and the watch stops once it has
        // followed it for WATCH_FOLLOW_MS.
        let job = engine
            .begin_observation(&clock(once + WATCH_CONFIRM_MS))
            .unwrap()
            .unwrap();
        let done = once + WATCH_CONFIRM_MS + 3_000;
        engine
            .finish_observation(&job, data("Lumi, Sunny and Archie."), &clock(done))
            .unwrap();
        assert!(task(&engine).watch_idle.is_none());
        assert_eq!(task(&engine).observations.len(), 1);
        assert_eq!(
            task(&engine).observations[0].data.answer,
            "Lumi, Sunny and Archie."
        );
        // Let go, and said settled for a while after, by this boot's clock
        // (#1021); never by another boot's.
        assert!(engine.watched(&clock(done + 1_000)).is_empty());
        assert_eq!(
            engine.settled_within(&clock(done + 1_000), 120_000),
            [Settled {
                task_id: id,
                engine: "codex".into(),
                state: "idle".into(),
                ago_ms: 1_000,
            }]
        );
        assert!(
            engine
                .settled_within(&clock(done + 120_000), 120_000)
                .is_empty()
        );
        let elsewhere = Clock {
            boot_id: "another-boot".into(),
            monotonic_ms: done + 1_000,
        };
        assert!(engine.settled_within(&elsewhere, 120_000).is_empty());
        assert!(!engine.watch(&clock(done + WATCH_AT_MOST_MS / 2)).unwrap());
        // The watch's reads are stored as such and reopen.
        assert!(stored(&memory).tasks[0].read.as_ref().unwrap().watch);
        let reopened = Engine::open(memory, targets(), STORE, RESTART, &clock(done + 1)).unwrap();
        assert_eq!(reopened.state.tasks[0].observations.len(), 1);
    }

    /// Only the watch's own read makes a task settled news, and only while
    /// it is the task's latest (Fourth on #1048): what the person asked to
    /// have read, they have heard.
    #[test]
    fn only_the_watchs_own_latest_read_makes_a_task_settled_news() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 10);
        // Someone asks, and the read finds it finished: not news, and the
        // watch has nothing left to look at.
        let asked = Request::Observe {
            guard: guard(&engine, "observe"),
            id,
        };
        engine.handle(&asked, &clock(20), false).unwrap();
        let job = engine.begin_observation(&clock(20)).unwrap().unwrap();
        engine
            .finish_observation(&job, data("Lumi, Sunny and Archie."), &clock(30))
            .unwrap();
        assert!(engine.settled_within(&clock(40), 120_000).is_empty());
        assert!(!engine.watch(&clock(30 + WATCH_EARLY_MS)).unwrap());
        // Another (its own store: the agent is the same), which the watch
        // finds asking the person: news, until someone asks to have it read.
        let (mut engine, _) = opened();
        let other = accepted(&mut engine, 10);
        assert!(engine.watch(&clock(10 + WATCH_EARLY_MS)).unwrap());
        let job = engine
            .begin_observation(&clock(10 + WATCH_EARLY_MS))
            .unwrap()
            .unwrap();
        let found = 10 + WATCH_EARLY_MS + 5;
        let asks = Observation {
            state: "needs-input".into(),
            ask: Some("Which colour?".into()),
            ..data("I need one thing.")
        };
        engine
            .finish_observation(&job, asks, &clock(found))
            .unwrap();
        let said: Vec<(u64, String, u64)> = engine
            .settled_within(&clock(found + 10), 120_000)
            .into_iter()
            .map(|settled| (settled.task_id, settled.state, settled.ago_ms))
            .collect();
        assert_eq!(said, [(other, "needs-input".to_owned(), 10)]);
        let asked = Request::Observe {
            guard: guard(&engine, "observe"),
            id: other,
        };
        engine.handle(&asked, &clock(found + 20), false).unwrap();
        assert!(
            engine
                .settled_within(&clock(found + 20), 120_000)
                .is_empty()
        );
    }

    /// Ten on #1145 (its follow looks at an idle answer it kept): a later
    /// look of the watch at a task it found settled neither takes it off
    /// the list while under way nor gives it a new time when it finds the
    /// same answer again; one that finds the agent back at work does take
    /// it off. Its two minutes count from the first finding.
    #[test]
    fn a_later_look_neither_hides_a_settled_task_nor_moves_its_time() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 10);
        assert!(engine.watch(&clock(10 + WATCH_EARLY_MS)).unwrap());
        let job = engine
            .begin_observation(&clock(10 + WATCH_EARLY_MS))
            .unwrap()
            .unwrap();
        let found = 10 + WATCH_EARLY_MS + 5;
        // Asking the person: kept on the first look, with #1145 too (which
        // keeps an idle answer only on a second).
        let asks = Observation {
            state: "needs-input".into(),
            ask: Some("Which colour?".into()),
            ..data("I need one thing.")
        };
        engine
            .finish_observation(&job, asks, &clock(found))
            .unwrap();
        let listed = |engine: &Engine<Memory>, at: u64| -> Vec<(u64, u64)> {
            engine
                .settled_within(&clock(at), 120_000)
                .into_iter()
                .map(|settled| (settled.task_id, settled.ago_ms))
                .collect()
        };
        assert_eq!(listed(&engine, found + 1_000), [(id, 1_000)]);
        // A later look of the watch under way.
        let index = find(&engine.state, id).unwrap();
        let mut read = engine.state.tasks[index].read.clone().unwrap();
        read.state = ReadState::Attempting;
        read.finished = None;
        engine.state.tasks[index].read = Some(read.clone());
        assert_eq!(listed(&engine, found + 2_000), [(id, 2_000)]);
        // It found the same answer again: the first finding's time stands.
        read.state = ReadState::Finished;
        engine.state.tasks[index].read = Some(read.clone());
        engine.state.tasks[index].observations[0].seen_count += 1;
        assert_eq!(listed(&engine, found + 3_000), [(id, 3_000)]);
        assert!(listed(&engine, found + 120_000).is_empty());
        // It found the agent back at work: off the list at once.
        read.state = ReadState::Failed;
        read.code = Some("working".into());
        engine.state.tasks[index].read = Some(read);
        assert!(listed(&engine, found + 4_000).is_empty());
    }

    #[test]
    fn the_watch_keeps_an_idle_answer_only_when_the_next_look_finds_it_again() {
        // lamp-75c9, 2026-10-16: an agent that ran `sleep 25` in the
        // background ended its turn, read idle, went back to work when the
        // job ended, and only then was done.
        let (mut engine, memory) = opened();
        let id = accepted(&mut engine, 10);
        let task =
            |engine: &Engine<Memory>| engine.state.tasks[find(&engine.state, id).unwrap()].clone();
        let look = |engine: &mut Engine<Memory>, at: u64, seen: Observation| {
            assert!(engine.watch(&clock(at)).unwrap());
            let job = engine.begin_observation(&clock(at)).unwrap().unwrap();
            engine.finish_observation(&job, seen, &clock(at)).unwrap();
        };
        let waiting = data("Sleeping 25 s in the background; I'll say done after.");
        let at_work = Observation {
            state: "working".into(),
            ..waiting.clone()
        };
        let mut at = 10 + WATCH_EARLY_MS;
        look(&mut engine, at, waiting.clone());
        assert!(task(&engine).observations.is_empty());
        assert!(task(&engine).watch_idle.is_some());
        // The idle seen once is remembered across a restart.
        assert!(stored(&memory).tasks[0].watch_idle.is_some());
        // Back at work: forgotten, and the usual half minute again.
        at += WATCH_CONFIRM_MS;
        look(&mut engine, at, at_work);
        assert!(task(&engine).watch_idle.is_none());
        assert_eq!(task(&engine).read.unwrap().code.as_deref(), Some("working"));
        assert!(!engine.watch(&clock(at + WATCH_CONFIRM_MS)).unwrap());
        // Idle on the same line again: seen once more, still not kept.
        at += WATCH_EARLY_MS;
        look(&mut engine, at, waiting);
        assert!(task(&engine).observations.is_empty());
        // A different answer on the next look is a new turn, seen once.
        at += WATCH_CONFIRM_MS;
        look(&mut engine, at, data("Done."));
        assert!(task(&engine).observations.is_empty());
        assert_eq!(
            task(&engine).read.unwrap().code.as_deref(),
            Some("idle_once")
        );
        // A failed read keeps what was seen: the next look still confirms.
        at += WATCH_CONFIRM_MS;
        assert!(engine.watch(&clock(at)).unwrap());
        let job = engine.begin_observation(&clock(at)).unwrap().unwrap();
        engine
            .observation_failed(&job, "timeout", &clock(at))
            .unwrap();
        assert!(task(&engine).watch_idle.is_some());
        at += WATCH_CONFIRM_MS;
        look(&mut engine, at, data("Done."));
        assert_eq!(task(&engine).observations.len(), 1);
        assert_eq!(task(&engine).observations[0].data.answer, "Done.");
        assert!(task(&engine).watch_idle.is_none());
        // Kept, and still looked at every two minutes for ten: the same
        // answer is only seen again, with no second look.
        assert!(!engine.watch(&clock(at + WATCH_LATER_MS - 1)).unwrap());
        at += WATCH_LATER_MS;
        look(&mut engine, at, data("Done."));
        assert_eq!(task(&engine).observations.len(), 1);
        assert_eq!(task(&engine).observations[0].seen_count, 2);
        assert!(task(&engine).watch_idle.is_none());
        // Ten minutes after it was kept, the watch leaves it.
        let kept = at - WATCH_LATER_MS;
        assert!(!engine.watch(&clock(kept + WATCH_FOLLOW_MS + 1)).unwrap());
        // Progress reads it no longer either way.
        assert!(engine.watched(&clock(at)).is_empty());
        // A question for the person is kept on the first look.
        let (mut asking, _) = opened();
        accepted(&mut asking, 10);
        let question = Observation {
            state: "needs-input".into(),
            ..data("Which folder?")
        };
        look(&mut asking, 10 + WATCH_EARLY_MS, question);
        assert_eq!(asking.state.tasks[0].observations.len(), 1);
    }

    #[test]
    fn an_idle_wait_longer_than_the_second_look_is_followed_to_its_real_end() {
        // The #1145 review: the agent waits 25 s on its background `sleep`,
        // so both looks find it idle and its "I'll say done after" is kept.
        // The watch goes on looking and keeps what it really ends with.
        let (mut engine, _) = opened();
        accepted(&mut engine, 10);
        let look = |engine: &mut Engine<Memory>, at: u64, seen: Observation| {
            assert!(engine.watch(&clock(at)).unwrap());
            let job = engine.begin_observation(&clock(at)).unwrap().unwrap();
            engine.finish_observation(&job, seen, &clock(at)).unwrap();
        };
        let waiting = data("Sleeping 25 s in the background; I'll say done after.");
        let mut at = 10 + WATCH_EARLY_MS;
        look(&mut engine, at, waiting.clone());
        at += WATCH_CONFIRM_MS;
        look(&mut engine, at, waiting);
        assert_eq!(engine.state.tasks[0].observations.len(), 1);
        // Two minutes on, the agent has gone on and finished: a new answer,
        // confirmed by a second look, kept as a new observation.
        at += WATCH_LATER_MS;
        look(&mut engine, at, data("Done: slept 25 s."));
        assert_eq!(engine.state.tasks[0].observations.len(), 1);
        at += WATCH_CONFIRM_MS;
        look(&mut engine, at, data("Done: slept 25 s."));
        let observations = &engine.state.tasks[0].observations;
        assert_eq!(observations.len(), 2);
        assert_eq!(observations[1].data.answer, "Done: slept 25 s.");
        // A question is kept, and followed on: the person answers it at
        // the computer (lamp-75c9, 21 Oct).
        at += WATCH_LATER_MS;
        let question = Observation {
            state: "needs-input".into(),
            ..data("May I delete the log?")
        };
        look(&mut engine, at, question);
        assert_eq!(engine.state.tasks[0].observations.len(), 3);
        assert!(!engine.watch(&clock(at + WATCH_LATER_MS - 1)).unwrap());
        // A stop ends it.
        at += WATCH_LATER_MS;
        let stopped = Observation {
            state: "stopped".into(),
            ..data("Stopped.")
        };
        look(&mut engine, at, stopped);
        assert_eq!(engine.state.tasks[0].observations.len(), 4);
        assert!(!engine.watch(&clock(at + WATCH_LATER_MS)).unwrap());
    }

    /// lamp-75c9, 21 Oct: Claude Code first asked to trust its new folder,
    /// which the lamp told; the person trusted it at the computer, the agent
    /// finished, and the lamp never said so, since a question ended the
    /// watch. Now the watch goes on after a question, every two minutes for
    /// up to an hour: the question seen again is only counted, work in
    /// progress is passed over, and the answer it ends with is kept (after
    /// its second look) to be told.
    #[test]
    fn after_a_question_the_watch_goes_on_and_keeps_what_the_agent_ends_with() {
        let (mut engine, _) = opened();
        accepted(&mut engine, 10);
        let look = |engine: &mut Engine<Memory>, at: u64, seen: Observation| {
            assert!(engine.watch(&clock(at)).unwrap());
            let job = engine.begin_observation(&clock(at)).unwrap().unwrap();
            engine.finish_observation(&job, seen, &clock(at)).unwrap();
        };
        let question = Observation {
            state: "needs-input".into(),
            ..data("")
        };
        let mut at = 10 + WATCH_EARLY_MS;
        look(&mut engine, at, question.clone());
        let task = |engine: &Engine<Memory>| engine.state.tasks[0].clone();
        assert_eq!(task(&engine).observations.len(), 1);
        // Not looked at sooner than every two minutes.
        assert!(!engine.watch(&clock(at + WATCH_LATER_MS - 1)).unwrap());
        // Still waiting: the same question, only counted.
        at += WATCH_LATER_MS;
        look(&mut engine, at, question);
        assert_eq!(task(&engine).observations.len(), 1);
        assert_eq!(task(&engine).observations[0].seen_count, 2);
        // Answered at the computer: at work, passed over.
        at += WATCH_LATER_MS;
        look(
            &mut engine,
            at,
            Observation {
                state: "working".into(),
                ..data("Writing the tests.")
            },
        );
        assert_eq!(task(&engine).observations.len(), 1);
        // Done: kept after its second look, as the newest, to be told.
        at += WATCH_LATER_MS;
        look(&mut engine, at, data("All three tests pass."));
        at += WATCH_CONFIRM_MS;
        look(&mut engine, at, data("All three tests pass."));
        let observations = task(&engine).observations;
        assert_eq!(observations.len(), 2);
        assert_eq!(observations[1].data.answer, "All three tests pass.");
        assert!(observations[1].told.is_none());
        // A question left unanswered is followed for an hour, then left.
        let (mut waiting, _) = opened();
        accepted(&mut waiting, 10);
        let asked_at = 10 + WATCH_EARLY_MS;
        look(
            &mut waiting,
            asked_at,
            Observation {
                state: "needs-input".into(),
                ..data("Which folder?")
            },
        );
        assert!(waiting.watch(&clock(asked_at + WATCH_QUESTION_MS)).unwrap());
        let job = waiting
            .begin_observation(&clock(asked_at + WATCH_QUESTION_MS))
            .unwrap()
            .unwrap();
        waiting
            .observation_failed(&job, "timeout", &clock(asked_at + WATCH_QUESTION_MS))
            .unwrap();
        assert!(
            !waiting
                .watch(&clock(asked_at + WATCH_QUESTION_MS + WATCH_LATER_MS))
                .unwrap()
        );
    }

    #[test]
    fn the_watch_hears_a_question_leaves_a_day_old_task_and_an_asked_read_keeps_work_in_progress() {
        let (mut engine, _) = opened();
        let id = accepted(&mut engine, 10);
        // Someone asked for the read: what it finds is kept, at work or not.
        let asked = Request::Observe {
            guard: guard(&engine, "observe"),
            id,
        };
        engine.handle(&asked, &clock(20), false).unwrap();
        let job = engine.begin_observation(&clock(20)).unwrap().unwrap();
        let at_work = Observation {
            state: "working".into(),
            ..data("Halfway through.")
        };
        engine
            .finish_observation(&job, at_work, &clock(30))
            .unwrap();
        assert_eq!(engine.state.tasks[0].observations.len(), 1);
        // The agent stops to ask: settled and kept.
        assert!(engine.watch(&clock(30 + WATCH_EARLY_MS)).unwrap());
        // The asked read's receipt went with it: the same request again is
        // refused, never run a second time.
        assert!(
            engine
                .handle(&asked, &clock(30 + WATCH_EARLY_MS), false)
                .is_err()
        );
        let job = engine
            .begin_observation(&clock(30 + WATCH_EARLY_MS))
            .unwrap()
            .unwrap();
        let question = Observation {
            state: "needs-input".into(),
            ..data("Which folder should the names go in?")
        };
        engine
            .finish_observation(&job, question, &clock(40 + WATCH_EARLY_MS))
            .unwrap();
        assert_eq!(engine.state.tasks[0].observations.len(), 2);
        // Followed on for the person's answer, then left.
        assert!(
            engine
                .watch(&clock(40 + WATCH_EARLY_MS + WATCH_LATER_MS))
                .unwrap()
        );
        let job = engine
            .begin_observation(&clock(40 + WATCH_EARLY_MS + WATCH_LATER_MS))
            .unwrap()
            .unwrap();
        engine
            .observation_failed(
                &job,
                "timeout",
                &clock(40 + WATCH_EARLY_MS + WATCH_LATER_MS),
            )
            .unwrap();
        assert!(
            !engine
                .watch(&clock(41 + WATCH_EARLY_MS + WATCH_QUESTION_MS))
                .unwrap()
        );
        // A task handed over more than a day ago in this boot is left.
        let (mut old, _) = opened();
        accepted(&mut old, 10);
        assert!(!old.watch(&clock(11 + WATCH_AT_MOST_MS)).unwrap());
        assert!(old.watch(&clock(10 + WATCH_AT_MOST_MS)).unwrap());
    }

    #[test]
    fn progress_reads_the_tasks_the_watch_looks_at_and_nothing_else() {
        let (mut engine, _) = opened();
        // Prepared, not yet handed over: not watched.
        prepare(&mut engine, 5);
        assert!(engine.watched(&clock(5)).is_empty());
        let id = accepted(&mut engine, 10);
        let revision = engine.revision();
        assert_eq!(
            engine.watched(&clock(70_010)),
            vec![Watched {
                task_id: id,
                machine_id: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                agent_id: AGENT.into(),
                engine: "codex".into(),
                accepted_ago_ms: Some(70_000),
                store_id: engine.store_id().into(),
            }]
        );
        // Listing changes nothing.
        assert_eq!(engine.revision(), revision);
        // In another boot it cannot be dated, and is still watched.
        let other = Clock {
            boot_id: "next-boot".into(),
            monotonic_ms: 1,
        };
        assert_eq!(engine.watched(&other)[0].accepted_ago_ms, None);
        // More than a day old in this boot: left, as the watch leaves it.
        assert!(engine.watched(&clock(11 + WATCH_AT_MOST_MS)).is_empty());
        // Asked for progress without the service holding it: refused, and
        // nothing is changed.
        let asked = engine
            .handle(&Request::GetProgress { id }, &clock(20), false)
            .unwrap_err();
        assert_eq!(asked.code, "progress_off");
        assert_eq!(engine.revision(), revision);
        // Settled: no longer watched.
        let job = request_read(&mut engine, id, 30);
        engine
            .finish_observation(&job, data("Lumi, Sunny and Archie."), &clock(40))
            .unwrap();
        assert!(engine.watched(&clock(50)).is_empty());
    }
    /// #1680: a stored task with a value this build doesn't know, written
    /// with no `schema` bump, never stops the part. It is passed over with a
    /// line, kept in the store as it is (this one is at work on a computer)
    /// and counted; the part serves; and the build that wrote it finds it
    /// again, whole.
    #[test]
    fn a_task_this_build_cannot_read_is_kept_as_it_is_and_the_part_serves() {
        let (mut engine, memory) = opened();
        let at_work = accepted(&mut engine, 0);
        let other = prepare(&mut engine, 0);
        drop(engine);
        let mut later = written(&memory);
        later["tasks"][0]["dispatch"]["state"] = json!("a_state_from_later");
        let unread = later["tasks"][0].clone();
        assert_eq!(unread["id"], at_work);
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&later).unwrap());
        let mut engine = Engine::open(memory.clone(), targets(), STORE, RESTART, &clock(1))
            .expect("a task this build can't read does not stop the part");
        assert!(engine.set_aside().is_none(), "nothing is set aside");
        assert_eq!(engine.state.tasks.len(), 1);
        assert_eq!(engine.state.tasks[0].id, other);
        assert_eq!(engine.summary()["unread"], 1);
        assert_eq!(written(&memory)["tasks"][0], unread, "kept as it is");
        // It serves: a new hand-over is prepared and saved, the unread task
        // with it, in order.
        let new = prepare(&mut engine, 2);
        let saved = written(&memory);
        let tasks = saved["tasks"].as_array().unwrap();
        assert_eq!(tasks.len(), 3);
        assert_eq!(tasks[0], unread);
        assert_eq!(tasks[1]["id"], other);
        assert_eq!(tasks[2]["id"], new);
        drop(engine);
        // The build that wrote it, which knows the value, reads it again.
        let mut back = saved;
        back["tasks"][0]["dispatch"]["state"] = json!("accepted");
        let memory = Memory::default();
        memory.0.borrow_mut().bytes = Some(serde_json::to_vec(&back).unwrap());
        let engine = Engine::open(
            memory,
            targets(),
            STORE,
            "44444444444444444444444444444444",
            &clock(3),
        )
        .expect("the newer build reads its task again");
        assert_eq!(engine.state.tasks.len(), 3);
        assert_eq!(engine.state.tasks[0].id, at_work);
        assert_eq!(dispatch(&engine, at_work), DispatchState::Accepted);
        assert_eq!(
            engine.state.tasks[0].dispatch.agent_id.as_deref(),
            Some(AGENT)
        );
    }

    /// Every value a stored enum can hold, by `schema`. A new one can't be
    /// read by the build before it, so it raises [`SCHEMA`] (and
    /// [`State::schema_needed`]) and this line is written again: the
    /// `match`es below stop compiling on a new variant, and the line pins
    /// the vocabulary to the schema (#1680).
    #[test]
    fn a_new_stored_value_comes_with_a_schema_bump() {
        use DispatchState as D;
        use ReadState as R;
        use SpeechState as S;
        fn names<T: Serialize>(kind: &str, all: &[T]) -> String {
            let all: Vec<_> = all
                .iter()
                .map(|value| {
                    serde_json::to_value(value)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .to_owned()
                })
                .collect();
            format!("{kind}: {}", all.join(" "))
        }
        let dispatch = [
            D::Prepared,
            D::Queued,
            D::Attempting,
            D::Accepted,
            D::Pending,
            D::NotSent,
            D::Uncertain,
            D::Cancelled,
            D::Invalidated,
        ];
        for value in dispatch {
            match value {
                D::Prepared
                | D::Queued
                | D::Attempting
                | D::Accepted
                | D::Pending
                | D::NotSent
                | D::Uncertain
                | D::Cancelled
                | D::Invalidated => {}
            }
        }
        let read = [R::Requested, R::Attempting, R::Finished, R::Failed];
        for value in read {
            match value {
                R::Requested | R::Attempting | R::Finished | R::Failed => {}
            }
        }
        let speech = [S::Claimed, S::Spoken, S::Uncertain];
        for value in speech {
            match value {
                S::Claimed | S::Spoken | S::Uncertain => {}
            }
        }
        let close = [
            CloseState::Attempting,
            CloseState::Closed,
            CloseState::Refused,
            CloseState::Left,
            CloseState::Failed,
            CloseState::HandedOn,
        ];
        for value in close {
            match value {
                CloseState::Attempting
                | CloseState::Closed
                | CloseState::Refused
                | CloseState::Left
                | CloseState::Failed
                | CloseState::HandedOn => {}
            }
        }
        let engine = [
            EngineKind::Codex,
            EngineKind::Claude,
            EngineKind::Opencode,
            EngineKind::Devin,
            EngineKind::DevinCloud,
            EngineKind::Hermes,
            EngineKind::Openclaw,
        ];
        for value in engine {
            match value {
                EngineKind::Codex
                | EngineKind::Claude
                | EngineKind::Opencode
                | EngineKind::Devin
                | EngineKind::DevinCloud
                | EngineKind::Hermes
                | EngineKind::Openclaw => {}
            }
        }
        let vocabulary = [
            names("dispatch", &dispatch),
            names("read", &read),
            names("speech", &speech),
            names("close", &close),
            names("engine", &engine),
        ]
        .join("; ");
        assert_eq!(
            (SCHEMA, vocabulary.as_str()),
            (
                9,
                "dispatch: prepared queued attempting accepted pending not_sent uncertain cancelled invalidated; \
                 read: requested attempting finished failed; speech: claimed spoken uncertain; \
                 close: attempting closed refused left failed handed_on; engine: codex claude opencode devin devin-cloud hermes openclaw"
            ),
            "a new stored value needs a `schema` bump (see SCHEMA): raise it, then write this line again"
        );
    }

    /// #7246: a launch put back is queued again in its place, with nothing
    /// sent: it is the next launch again, before a later task, and a launch
    /// not attempted can't be put back.
    #[test]
    fn a_launch_put_back_is_queued_again_first_with_nothing_sent() {
        let (mut engine, _) = opened();
        let first = queued(&mut engine, 1);
        let second = queued(&mut engine, 2);
        let job = engine.begin_launch(&clock(3)).unwrap().unwrap();
        assert_eq!(job.task_id, first);
        assert_eq!(engine.queued_launches().len(), 1);
        engine.put_back_launch(first, &clock(4)).unwrap();
        assert_eq!(engine.queued_launches().len(), 2);
        let again = engine.begin_launch(&clock(5)).unwrap().unwrap();
        assert_eq!(again.task_id, first);
        assert_eq!(again.launch, job.launch);
        assert_eq!(
            engine.put_back_launch(second, &clock(6)).unwrap_err().code,
            "stale_job"
        );
    }

    /// #8170: a queued task whose `new` timed out, as lamp-06c1's on 21 Nov.
    fn timed_out(engine: &mut Engine<Memory>, at: u64) -> u64 {
        let id = queued(engine, at);
        engine.begin_launch(&clock(at)).unwrap().unwrap();
        engine
            .finish_launch(
                id,
                LaunchOutcome::Uncertain {
                    code: "timeout".into(),
                },
                &clock(at + 62_400),
            )
            .unwrap();
        id
    }
    fn code_of(engine: &Engine<Memory>, id: u64) -> Option<String> {
        engine.state.tasks[find(&engine.state, id).unwrap()]
            .dispatch
            .code
            .clone()
    }

    /// #8170: a new start that timed out is being checked, never sent
    /// again: no launch is begun for it, and a look is due at once, then
    /// once every spacing, with its times in this boot.
    #[test]
    fn a_start_that_timed_out_is_checked_and_never_sent_again() {
        let (mut engine, _) = opened();
        let id = timed_out(&mut engine, 1_000);
        assert_eq!(dispatch(&engine, id), DispatchState::Uncertain);
        assert_eq!(code_of(&engine, id).as_deref(), Some(START_CHECKING));
        assert!(engine.begin_launch(&clock(70_000)).unwrap().is_none());
        let mut looked = BTreeMap::new();
        let job = engine.check_due(&clock(70_000), &looked, 10_000).unwrap();
        assert_eq!(job.task_id, id);
        assert_eq!(job.ended_ago_ms, Some(70_000 - 63_400));
        looked.insert(id, 70_000);
        assert!(engine.check_due(&clock(75_000), &looked, 10_000).is_none());
        assert!(engine.check_due(&clock(80_000), &looked, 10_000).is_some());
        // In another boot, no times.
        let later = Clock {
            boot_id: "other-boot".into(),
            monotonic_ms: 5,
        };
        let job = engine.check_due(&later, &BTreeMap::new(), 10_000).unwrap();
        assert_eq!(job.ended_ago_ms, None);
    }

    /// Found, it is followed as any task handed over, and closed once
    /// told; not found, not started; being checked, shown queued;
    /// unsure, unsure for good. Each settles once.
    #[test]
    fn a_start_being_checked_settles_once_found_not_started_or_unsure() {
        let (mut engine, _) = opened();
        let found = timed_out(&mut engine, 1_000);
        engine
            .settle_start(
                found,
                StartSettled::Started {
                    agent_id: AGENT.into(),
                },
                &clock(80_000),
            )
            .unwrap();
        assert_eq!(dispatch(&engine, found), DispatchState::Accepted);
        let task = &engine.state.tasks[find(&engine.state, found).unwrap()];
        assert_eq!(task.dispatch.agent_id.as_deref(), Some(AGENT));
        assert!(task.closable);
        assert!(
            engine
                .check_due(&clock(90_000), &BTreeMap::new(), 0)
                .is_none()
        );
        // Settled again: left as it is.
        engine
            .settle_start(found, StartSettled::NotStarted, &clock(90_000))
            .unwrap();
        assert_eq!(dispatch(&engine, found), DispatchState::Accepted);

        // Being checked, it is on the work records as queued, never failed.
        let checked = timed_out(&mut engine, 100_000);
        let works = engine.works(&clock(170_000), None);
        let work = works.iter().find(|work| work.task_id == checked).unwrap();
        assert_eq!(work.state, Some(crate::works::State::Queued));
        engine
            .settle_start(checked, StartSettled::Unsure, &clock(180_000))
            .unwrap();

        let never = timed_out(&mut engine, 200_000);
        engine
            .settle_start(never, StartSettled::NotStarted, &clock(330_000))
            .unwrap();
        assert_eq!(dispatch(&engine, never), DispatchState::NotSent);
        assert_eq!(code_of(&engine, never).as_deref(), Some(NOT_STARTED));

        // An agent another task has is never shared: unsure.
        let shared = timed_out(&mut engine, 400_000);
        engine
            .settle_start(
                shared,
                StartSettled::Started {
                    agent_id: AGENT.into(),
                },
                &clock(480_000),
            )
            .unwrap();
        assert_eq!(dispatch(&engine, shared), DispatchState::Uncertain);
        assert_eq!(code_of(&engine, shared).as_deref(), Some(START_UNSURE));
        assert!(
            engine
                .check_due(&clock(490_000), &BTreeMap::new(), 0)
                .is_none()
        );
        assert!(engine.begin_launch(&clock(490_000)).unwrap().is_none());
    }

    /// While a start is checked, a retry or the same ask again to that
    /// target is held, with its own code; once settled, it may be asked.
    #[test]
    fn the_same_ask_while_a_start_is_checked_is_held() {
        let (mut engine, _) = opened();
        let id = timed_out(&mut engine, 1_000);
        let again = preparation(&engine, "Review this project without changing files.");
        let refused = engine.handle(&again, &clock(70_000), false).unwrap_err();
        assert_eq!(refused.code, START_CHECKING);
        let reworded = preparation(&engine, "Please review the project again.");
        assert_eq!(
            engine
                .handle(&reworded, &clock(70_000), false)
                .unwrap_err()
                .code,
            START_CHECKING
        );
        engine
            .settle_start(id, StartSettled::NotStarted, &clock(130_000))
            .unwrap();
        prepare(&mut engine, 130_000);
    }

    /// Only a new start whose words went with `new` is checked: a timeout
    /// of any other code, or of a named session's or Devin's hand-over,
    /// stays as it was.
    #[test]
    fn only_a_new_start_that_timed_out_is_checked() {
        let (mut engine, _) = opened();
        let id = queued(&mut engine, 1);
        engine.begin_launch(&clock(1)).unwrap().unwrap();
        engine
            .finish_launch(
                id,
                LaunchOutcome::Uncertain {
                    code: "route_uncertain".into(),
                },
                &clock(2),
            )
            .unwrap();
        assert_eq!(code_of(&engine, id).as_deref(), Some("route_uncertain"));
        assert!(engine.check_due(&clock(3), &BTreeMap::new(), 0).is_none());
        for (engine_kind, session) in [
            (EngineKind::Devin, None),
            (EngineKind::Openclaw, None),
            (EngineKind::DevinCloud, None),
            (EngineKind::Codex, Some("docs".to_owned())),
        ] {
            let mut launch = engine.state.tasks[0].launch.clone();
            launch.target.engine = engine_kind;
            launch.session = session;
            assert!(!checkable(&launch), "{engine_kind:?}");
        }
    }
}
