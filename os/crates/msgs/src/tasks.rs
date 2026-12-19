//! How the work the lamp handed over is going (`tasks/status`,
//! `docs/tasks.md`, "Progress on the bus"). Typed state only: the agent's
//! own words stay in the tasks part, which hands them over on its socket
//! when the lamp is about to say them, and never put them on the bus.
use crate::Invalid;
use pai_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};

/// An agent's id as Harness gives it: a UUID for one on a computer, or
/// `cloud_` and 16 hex digits for a cloud one (Harness 0.4.27). The tasks
/// part's check of every agent id, and the voice's of one the memory kept
/// for a past task, which a follow-up names as its session (#10738).
pub fn harness_agent_id(value: &str) -> bool {
    harness_uuid(value)
        || value.strip_prefix("cloud_").is_some_and(|hex| {
            hex.len() == 16
                && hex
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        })
}

/// A UUID as Harness writes one: 36 characters, lowercase hex and hyphens.
pub fn harness_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
            }
        })
}

/// No more tasks than the tasks part keeps (`pai-tasks`, `MAX_TASKS`).
pub const TASK_STATUS_MOST_TASKS: usize = 16;
/// Last millisecond of 9999-12-31 UTC.
const MOST_UNIX_MS: u64 = 253_402_300_799_999;

/// How an agent stands, as Harness last listed it (`harness ps`). An agent
/// not in the list at all is `missing`: Harness leaves out one that has
/// stopped, and one that is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    Working,
    Idle,
    NeedsInput,
    Starting,
    Installing,
    Stopped,
    Offline,
    Failed,
    Unknown,
    Missing,
}

/// A cheap sign, read without any model from the agent's progress line,
/// that its work took a step forward. Words matched, not understood: a
/// sign is a hint for the policy, never a claim that the step happened.
/// The phrases behind each are in `pai-tasks` (`progress::SIGNS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sign {
    /// "tests pass", "all 42 tests passed".
    TestsPass,
    /// "build succeeds", "it compiles".
    BuildWorks,
    /// "fixed", "resolved".
    Fixed,
    /// "found the cause", "root cause".
    Found,
    /// "done", "finished", "implemented".
    Done,
    /// "opened a pull request", "PR #12".
    PullRequest,
}

/// One task handed over, as its agent was last read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TaskProgress {
    /// The task's number in the tasks part's store: what `get_task` and
    /// `get_progress` take.
    pub task: u64,
    /// Who has the work, as the task's target names it on the bus
    /// (`lamp_tasks`' `EngineKind::bus_name`): `claude`, `codex`, `opencode`,
    /// `devin`, `devin_cloud` or `hermes`.
    pub engine: String,
    pub state: AgentState,
    /// Seconds since the task was handed over, if that was in this boot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_s: Option<u64>,
    /// When Harness last saw the agent do anything, in milliseconds since
    /// 1970 UTC, by the agent's machine's clock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_active_unix_ms: Option<u64>,
    /// When the tasks part read this, in milliseconds since 1970 UTC.
    pub read_unix_ms: u64,
    /// How many times the agent's progress line has changed since the
    /// tasks part began to read it. The first line read is where counting
    /// begins, not a change.
    pub changes: u32,
    /// Whether the line changed at the read this message was made from.
    pub changed: bool,
    /// How much of the line was new at its latest change: the share of its
    /// words that were not in the line before, from 0 to 1.
    pub new_share: f32,
    /// Signs in the line at its latest change that were not in the line
    /// before it.
    pub signs: Vec<Sign>,
    /// Every sign seen in the line since the tasks part began to read it.
    pub signs_seen: Vec<Sign>,
}

/// Every task the tasks part is watching, as last read
/// (`pai-tasks serve --progress`). Published at start with none, after
/// every read, when one joins or leaves the watch, and when one joins or
/// leaves `settled` (at the end of its two minutes with nothing else
/// happening), so the one kept value always holds all of them and an empty
/// list means nothing is being worked on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TaskStatus {
    /// The tasks part's store: task numbers belong to it.
    pub store_id: String,
    /// Which run of the tasks part counted these changes: when it began to
    /// read progress, in milliseconds since 1970 UTC. Counts begin again at
    /// each run, so a change is named by its run and its count together.
    pub run: u64,
    pub tasks: Vec<TaskProgress>,
    /// Tasks being watched whose progress has not been read yet in this
    /// run: just handed over, or there when the run began, or every read of
    /// them has failed so far. Not in `tasks`; so `tasks` empty and this
    /// empty is nothing being worked on, and either alone is not (#793
    /// review, 2026-10-15). Added 2026-10-15; left out when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread: Vec<u64>,
    /// Tasks the watch let go because their agent settled, for a while
    /// after (#1021): the tasks part's own look, while it is the task's
    /// latest read, found the agent finished
    /// (`idle`, with an answer), stopped to ask (`needs_input`), `stopped`
    /// or `failed`. A task is let go then, so `tasks` never shows that end
    /// when no `ps` read came between; this does, for a skill (Task news)
    /// to act on, per task. Not in `tasks` or `unread`. Added 2026-10-16;
    /// left out when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settled: Vec<TaskSettled>,
}

/// One task whose agent settled ([`TaskStatus::settled`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskSettled {
    pub task: u64,
    /// Who had the work, as the task's target names it.
    pub engine: String,
    /// `idle` (finished), `needs_input`, `stopped` or `failed`.
    pub state: AgentState,
    /// Always true: a trigger may name it (`field = "settled"`).
    pub settled: bool,
    /// When the tasks part found it settled, in milliseconds since 1970
    /// UTC.
    pub at_unix_ms: u64,
}

impl TaskSettled {
    pub fn check(&self) -> Result<(), Invalid> {
        if self.task == 0 {
            return Err(Invalid("a task's number is positive".into()));
        }
        if !engine_named(&self.engine) {
            return Err(Invalid(
                "an engine is 1..32 lowercase letters, digits or underscores".into(),
            ));
        }
        if !matches!(
            self.state,
            AgentState::Idle | AgentState::NeedsInput | AgentState::Stopped | AgentState::Failed
        ) {
            return Err(Invalid(
                "a settled state is idle, needs_input, stopped or failed".into(),
            ));
        }
        if !self.settled {
            return Err(Invalid("a settled task says settled".into()));
        }
        if self.at_unix_ms > MOST_UNIX_MS {
            return Err(Invalid("a time is within years 1970 through 9999".into()));
        }
        Ok(())
    }
}

pub(crate) fn engine_named(engine: &str) -> bool {
    !engine.is_empty()
        && engine.len() <= 32
        && engine
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn sorted_unique(signs: &[Sign]) -> bool {
    signs.windows(2).all(|pair| pair[0] < pair[1])
}

impl TaskProgress {
    pub fn check(&self) -> Result<(), Invalid> {
        if self.task == 0 {
            return Err(Invalid("a task's number is positive".into()));
        }
        if !engine_named(&self.engine) {
            return Err(Invalid(
                "an engine is 1..32 lowercase letters, digits or underscores".into(),
            ));
        }
        if self.read_unix_ms > MOST_UNIX_MS
            || self.last_active_unix_ms.is_some_and(|ms| ms > MOST_UNIX_MS)
        {
            return Err(Invalid("a time is within years 1970 through 9999".into()));
        }
        if !(0.0..=1.0).contains(&self.new_share) {
            return Err(Invalid(format!(
                "new_share is {}: from 0 to 1",
                self.new_share
            )));
        }
        if !sorted_unique(&self.signs) || !sorted_unique(&self.signs_seen) {
            return Err(Invalid("signs are listed once each, in order".into()));
        }
        if self
            .signs
            .iter()
            .any(|sign| !self.signs_seen.contains(sign))
        {
            return Err(Invalid("a new sign is also a sign seen".into()));
        }
        if self.changed && self.changes == 0 {
            return Err(Invalid("a changed line has been counted".into()));
        }
        Ok(())
    }
}

impl TaskStatus {
    pub const TYPE: &str = "pai_msgs/TaskStatus";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "tasks/status";

    /// A kept value, replaced when anything in it changes. No period is
    /// promised: its publisher says once a second that it is alive.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        if !store_named(&self.store_id) {
            return Err(Invalid(
                "a store_id is 32 lowercase hexadecimal characters".into(),
            ));
        }
        if self.run == 0 {
            return Err(Invalid("a run is named by a positive number".into()));
        }
        if self.tasks.len() > TASK_STATUS_MOST_TASKS {
            return Err(Invalid(format!(
                "{} tasks: at most {TASK_STATUS_MOST_TASKS}",
                self.tasks.len()
            )));
        }
        if !self
            .tasks
            .windows(2)
            .all(|pair| pair[0].task < pair[1].task)
        {
            return Err(Invalid("tasks are listed once each, in order".into()));
        }
        if self.unread.len() > TASK_STATUS_MOST_TASKS
            || !self.unread.windows(2).all(|pair| pair[0] < pair[1])
            || self
                .unread
                .iter()
                .any(|task| self.tasks.iter().any(|read| read.task == *task))
        {
            return Err(Invalid(
                "unread tasks are listed once each, in order, and not among the tasks read".into(),
            ));
        }
        if self.settled.len() > TASK_STATUS_MOST_TASKS
            || !self
                .settled
                .windows(2)
                .all(|pair| pair[0].task < pair[1].task)
            || self.settled.iter().any(|settled| {
                self.tasks.iter().any(|read| read.task == settled.task)
                    || self.unread.contains(&settled.task)
            })
        {
            return Err(Invalid(
                "settled tasks are listed once each, in order, and not among the watched".into(),
            ));
        }
        self.settled.iter().try_for_each(TaskSettled::check)?;
        self.tasks.iter().try_for_each(TaskProgress::check)
    }
}

/// The most bytes of a step's tool name.
pub const TASK_STEP_MOST_TOOL_BYTES: usize = 40;
/// The most bytes of a call's or an error's result, cut on a whole
/// character.
pub const TASK_STEP_MOST_RESULT_BYTES: usize = 120;
/// The most bytes of a reply's text (the agent's answer) and of the task's
/// prompt (step 0), cut on a whole character (#9211).
pub const TASK_STEP_MOST_ANSWER_BYTES: usize = 4_096;

/// One step an agent took on a task handed over (`tasks/step`, #7267), from
/// the engine's own session transcript: the tool it called and the start
/// of its result; step 0 is the task's prompt as handed over, and a reply
/// is the agent's answer (#9211). Published by `pai-tasks` with
/// pai-peek in monitor mode (#7267, `docs/tasks.md`). On the bus `args` and
/// `result` are always empty ([`TaskStep::without_words`], #9211): the
/// words go only to pai-peek's words socket, while it is in monitor mode (`pai_ipc::monitor`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskStep {
    /// The task's number, as `tasks/status` and `voice/decision` give it.
    pub task: u64,
    /// Who has the work, as `tasks/status` names it.
    pub engine: String,
    /// The step's number in the task, from 1; 0 is the task's prompt
    /// (#9211).
    pub n: u32,
    /// When the engine wrote it, in milliseconds since 1970 UTC.
    pub at_unix_ms: u64,
    /// A call, its reply, or an error.
    pub kind: StepKind,
    /// The tool called, at most [`TASK_STEP_MOST_TOOL_BYTES`]: required for
    /// a call, empty allowed for a reply or an error.
    pub tool: String,
    /// The start of its arguments, at most [`TASK_STEP_MOST_RESULT_BYTES`],
    /// cut on a whole character (`crate::cut_whole_chars`).
    pub args: String,
    /// The start of its result, at most [`TASK_STEP_MOST_RESULT_BYTES`]; a
    /// reply's text or a prompt at most [`TASK_STEP_MOST_ANSWER_BYTES`];
    /// cut on a whole character (`crate::cut_whole_chars`).
    pub result: String,
    /// Whether the call succeeded, when the transcript says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
    /// The store whose task it is, as `tasks/status` names it: a store
    /// made again counts its tasks from 1 again, so the number alone may
    /// name another store's task (the Reviewer's P2 on #9130). Absent from
    /// a pai-tasks before it; a reader that routes a step privately
    /// takes one without it as no task's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store_id: Option<String>,
}

/// Whether `id` is a store's id: 32 lowercase hexadecimal characters.
fn store_named(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// What a [`TaskStep`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Call,
    Reply,
    Error,
    /// Step 0: the task's prompt as pai-tasks handed it over (#9211,
    /// `VERSION` 2).
    Prompt,
}

impl TaskStep {
    pub const TYPE: &str = "pai_msgs/TaskStep";
    /// 2 since #9211: step 0, `prompt`.
    pub const VERSION: u32 = 2;
    pub const TOPIC: &str = "tasks/step";

    /// One a step, as it is read: no period is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    /// The same step with no words: its tool, number, kind, time and
    /// `ok` only, as it goes on the bus (#9211).
    pub fn without_words(&self) -> Self {
        Self {
            args: String::new(),
            result: String::new(),
            ..self.clone()
        }
    }

    pub fn check(&self) -> Result<(), Invalid> {
        if self.task == 0 || (self.n == 0) != (self.kind == StepKind::Prompt) {
            return Err(Invalid(
                "a task's number is positive, and a step's too but the prompt's, 0".into(),
            ));
        }
        if !engine_named(&self.engine) {
            return Err(Invalid(
                "an engine is 1..32 lowercase letters, digits or underscores".into(),
            ));
        }
        if self.at_unix_ms > MOST_UNIX_MS {
            return Err(Invalid("a time is within years 1970 through 9999".into()));
        }
        if self.store_id.as_deref().is_some_and(|id| !store_named(id)) {
            return Err(Invalid(
                "a store_id is 32 lowercase hexadecimal characters".into(),
            ));
        }
        // A call names its tool; a reply or an error may not. A reply's
        // text and the prompt may be longer than a call's result (#9211).
        let most_result = match self.kind {
            StepKind::Reply | StepKind::Prompt => TASK_STEP_MOST_ANSWER_BYTES,
            StepKind::Call | StepKind::Error => TASK_STEP_MOST_RESULT_BYTES,
        };
        if (self.kind == StepKind::Call && self.tool.is_empty())
            || self.tool.len() > TASK_STEP_MOST_TOOL_BYTES
            || self.result.len() > most_result
            || self.args.len() > TASK_STEP_MOST_RESULT_BYTES
        {
            return Err(Invalid(format!(
                "a call's tool is 1..{TASK_STEP_MOST_TOOL_BYTES} bytes (a reply's or an error's at most that), its args and result at most {TASK_STEP_MOST_RESULT_BYTES}, a reply's or a prompt's text at most {TASK_STEP_MOST_ANSWER_BYTES}"
            )));
        }
        Ok(())
    }
}

/// The most engines [`TaskEngines`] lists: the lamp's own (OpenClaw,
/// Hermes, Codex, Claude Code), with room for the next ones.
pub const TASK_ENGINES_MOST: usize = 8;

/// Why an engine's kept session is not ready, from a fixed list
/// (pai-tasks' `pai_agent_gateway::Error`, #10724). Never the gateway's
/// own words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineNotReady {
    /// Not up or not serving yet (starting, or down).
    NotReady,
    /// Up, but it refused the session (sign-in, protocol, scope).
    Refused,
    /// The connection broke.
    Lost,
    /// The look ran out of time.
    TimedOut,
    /// Serving, its kept session busy with a change.
    Busy,
    /// The kept session is being made again (a reset).
    Resetting,
    /// Any other.
    Other,
}

/// One engine of the lamp's own, as pai-tasks last looked at it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineReadiness {
    /// As `tasks/status` names engines: `openclaw`, `hermes`, `codex` or
    /// `claude`.
    pub engine: String,
    /// Its session is up and takes turns now.
    pub ready: bool,
    /// Why not, when not ready and looked at; absent when ready.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<EngineNotReady>,
    /// Since when not ready, in milliseconds since 1970 UTC; absent when
    /// ready or not looked at yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since_unix_ms: Option<u64>,
}

/// The lamp's own engines' health and readiness and the engine choice
/// (`tasks/engines`, #10724 step 1): the lamp's default agent now and, for
/// each engine with a session in pai-tasks, whether it is ready, why not
/// and since when. Published by `pai-tasks serve --progress` at start and
/// on each change, never on a timer. Names from fixed lists and numbers only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskEngines {
    /// The engine the lamp's work runs on (the owner's choice in the app,
    /// else the build's), as pai-tasks last read one; absent until one is
    /// read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// Each engine with a session in pai-tasks, in pai-tasks' order.
    pub engines: Vec<EngineReadiness>,
}

impl TaskEngines {
    pub const TYPE: &str = "pai_msgs/TaskEngines";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "tasks/engines";

    /// A kept value, replaced when it changes: no period, as `tasks/status`.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        if self
            .default
            .as_deref()
            .is_some_and(|name| !engine_named(name))
        {
            return Err(Invalid(
                "an engine is 1..32 lowercase letters, digits or underscores".into(),
            ));
        }
        if self.engines.len() > TASK_ENGINES_MOST {
            return Err(Invalid(format!(
                "{} engines: at most {TASK_ENGINES_MOST}",
                self.engines.len()
            )));
        }
        for (at, one) in self.engines.iter().enumerate() {
            if !engine_named(&one.engine) {
                return Err(Invalid(
                    "an engine is 1..32 lowercase letters, digits or underscores".into(),
                ));
            }
            if self.engines[..at].iter().any(|e| e.engine == one.engine) {
                return Err(Invalid("engines are listed once each".into()));
            }
            if one.ready && (one.why.is_some() || one.since_unix_ms.is_some()) {
                return Err(Invalid("a ready engine has no why and no since".into()));
            }
            if one.since_unix_ms.is_some_and(|ms| ms > MOST_UNIX_MS) {
                return Err(Invalid("a time is within years 1970 through 9999".into()));
            }
        }
        Ok(())
    }
}

/// Where a task's hand-over stands (pai-tasks' dispatch states).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandOver {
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

/// A task's newest result kept (an observation), without its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskResult {
    /// The observation's number, as `get_observation` takes it.
    pub observation: u64,
    /// The agent's state in it: `idle` is finished with an answer.
    pub state: AgentState,
    /// The answer's size in bytes; never its words.
    pub answer_bytes: u32,
}

/// A task handed to a brain changed (`brain/events`, #10724 step 2): its
/// store revision moved (its hand-over, a new result kept, or anything else
/// of it). The voice reads its news on the tasks part's socket at once (the
/// words stay there) instead of every ten seconds. Published by
/// `pai-tasks serve --progress` once for every task at its start and then
/// once each change. Ids, numbers and fixed lists only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainEvent {
    /// The tasks part's store, as `tasks/status` names it.
    pub store_id: String,
    /// The task's number in it.
    pub task: u64,
    /// Who has the work, as `tasks/status` names it.
    pub engine: String,
    /// The store's revision at the task's last change: a later one is
    /// newer.
    pub revision: u64,
    pub hand_over: HandOver,
    /// The newest result kept; absent when none is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<TaskResult>,
}

impl BrainEvent {
    pub const TYPE: &str = "pai_msgs/BrainEvent";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "brain/events";

    /// One a change, as it happens: no period.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        if !store_named(&self.store_id) {
            return Err(Invalid(
                "a store_id is 32 lowercase hexadecimal characters".into(),
            ));
        }
        if self.task == 0 || self.result.is_some_and(|result| result.observation == 0) {
            return Err(Invalid(
                "a task's and an observation's numbers are positive".into(),
            ));
        }
        if !engine_named(&self.engine) {
            return Err(Invalid(
                "an engine is 1..32 lowercase letters, digits or underscores".into(),
            ));
        }
        Ok(())
    }
}

/// The tasks part's optional topics, apart from the first topics.
pub fn tasks_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (TaskStatus::TOPIC, TaskStatus::declaration()),
        (TaskStep::TOPIC, TaskStep::declaration()),
        (TaskEngines::TOPIC, TaskEngines::declaration()),
        (BrainEvent::TOPIC, BrainEvent::declaration()),
    ]
}
