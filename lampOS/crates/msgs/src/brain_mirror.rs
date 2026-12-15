//! The brain's turns, replies and runs, mirrored on the bus (#10724 step 3):
//! `brain/turn` (a turn handed to an engine), `brain/reply` (its end coming
//! back) and `tasks/run` (each change of a run as it goes: phase, tool,
//! tools done). Copies of hops that keep their own transport: `lamp-tasks`
//! publishes them from a bounded queue off the turn's path. Numbers, ids and
//! codes from fixed lists only: never the words handed over or answered, nor
//! a tool's arguments or result (the Lead's ruling 2 on #10724).
//!
//! Steps 4-6 add receipts of the calls that keep their own transport, said
//! once answered: `brain/calls` (skill calls and starts, lamp-tasks'
//! Harness status and readiness calls), `brain/cut` (an abort sent to an
//! engine), `tasks/approvals` (an approval prompt answered),
//! `cloud/model_calls` (a model call or search through lamp-cloud's
//! forwarder), and a kept value, `brain/config` (each engine's settings,
//! guidance, skills and memory by their files, and lamp-tasks' store).
use crate::Invalid;
use crate::tasks::engine_named;
use lamp_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};

/// The most bytes of a mirror's tool name: a name, never its arguments.
pub const BRAIN_MOST_TOOL_BYTES: usize = 40;
/// The most bytes of an agent id: a UUID, or Harness's `cloud_` id.
pub const BRAIN_MOST_AGENT_BYTES: usize = 64;
/// Last millisecond of 9999-12-31 UTC.
const MOST_UNIX_MS: u64 = 253_402_300_799_999;

/// Which hop a mirror is of: a turn of the lamp's own engine handed over
/// directly (`lamp-tasks`' `direct`: a spoken task, a skill's `do.task` run
/// or a make), or one of lamp-tasks' Harness calls (the Lead's ruling on the
/// Harness path, c7728352461: the lamp's own hops only).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainHop {
    Spoken,
    SkillTask,
    Make,
    HarnessNew,
    HarnessReply,
    HarnessShow,
    HarnessWait,
    HarnessWatch,
    /// `harness close`: the lamp ends the agent's session (told, or
    /// cancelled).
    HarnessClose,
}

/// A code from a fixed list: 1..32 lowercase letters, digits or underscores.
fn code_named(code: &str) -> bool {
    engine_named(code)
}

/// An id: 1..64 ASCII letters, digits, `-` or `_`.
pub fn brain_agent_named(agent: &str) -> bool {
    !agent.is_empty()
        && agent.len() <= BRAIN_MOST_AGENT_BYTES
        && agent
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// A tool's name: at most 40 ASCII letters, digits or `_ . : -` (empty for
/// none). A name with anything else is left out, never cut.
pub fn brain_tool_named(tool: &str) -> bool {
    tool.len() <= BRAIN_MOST_TOOL_BYTES
        && tool
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b':' | b'-'))
}

fn check_common(engine: &str, agent: Option<&str>, at_unix_ms: u64) -> Result<(), Invalid> {
    if !engine_named(engine) {
        return Err(Invalid(
            "an engine is 1..32 lowercase letters, digits or underscores".into(),
        ));
    }
    if agent.is_some_and(|agent| !brain_agent_named(agent)) {
        return Err(Invalid(
            "an agent is 1..64 ASCII letters, digits, '-' or '_'".into(),
        ));
    }
    if at_unix_ms > MOST_UNIX_MS {
        return Err(Invalid("a time is within years 1970 through 9999".into()));
    }
    Ok(())
}

/// A turn handed to an engine (`brain/turn`): the hop, how many bytes of
/// words went in, and how long the hand-over took.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainTurn {
    /// The engine's bus name (`openclaw`, `hermes`, `codex`, `claude`), or
    /// `harness` for a Harness call.
    pub engine: String,
    /// The turn's agent id, as the store follows it; absent where the hop
    /// names none (`harness new` before Harness answers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub hop: BrainHop,
    /// How it went: `accepted` (a direct turn the engine took), `ok`, `exit`
    /// (Harness answered with a failure code) or Harness's call failure code.
    pub outcome: String,
    /// Bytes of the words handed over (a Harness call: of its arguments).
    pub bytes: u64,
    /// How long the hand-over took, in milliseconds.
    pub ms: u64,
    /// When it was handed over, in milliseconds since 1970 UTC.
    pub at_unix_ms: u64,
}

impl BrainTurn {
    pub const TYPE: &str = "lamp_msgs/BrainTurn";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "brain/turn";

    /// One a turn handed over: no period is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        check_common(&self.engine, self.agent.as_deref(), self.at_unix_ms)?;
        if !code_named(&self.outcome) {
            return Err(Invalid("an outcome is a code from a fixed list".into()));
        }
        Ok(())
    }
}

/// A turn's end coming back from its engine (`brain/reply`), or a Harness
/// read of an agent's result (`show`, `wait`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainReply {
    /// As [`BrainTurn::engine`].
    pub engine: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub hop: BrainHop,
    /// `answered`, `failed`, `aborted`, `stopped`, `lost`, for a direct
    /// turn; `ok`, `exit` or Harness's call failure code, for a Harness read.
    pub outcome: String,
    /// Bytes of the answer (a Harness read: of its output).
    pub bytes: u64,
    /// Milliseconds from the hand-over to the end (a Harness read: the call).
    pub ms: u64,
    /// Tools the run finished (0 where not known).
    pub tools_done: u32,
    pub at_unix_ms: u64,
}

impl BrainReply {
    pub const TYPE: &str = "lamp_msgs/BrainReply";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "brain/reply";

    /// One a turn's end or a Harness read: no period is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        check_common(&self.engine, self.agent.as_deref(), self.at_unix_ms)?;
        if !code_named(&self.outcome) {
            return Err(Invalid("an outcome is a code from a fixed list".into()));
        }
        Ok(())
    }
}

/// A run's step as it goes (`tasks/run`): its phase changed, a tool started
/// or finished; or a Harness `watch` event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRun {
    /// As [`BrainTurn::engine`].
    pub engine: String,
    pub agent: String,
    pub hop: BrainHop,
    /// `queued`, `thinking`, `tool`, `writing`, `done`, `failed`,
    /// `aborted`; or the `watch` event (`started`, `working`, `done` …).
    pub phase: String,
    /// The tool running now or last, by name only (empty for none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tool: String,
    /// Whether that tool is running now.
    pub running: bool,
    /// Tools the run has finished so far.
    pub tools_done: u32,
    pub at_unix_ms: u64,
}

impl TaskRun {
    pub const TYPE: &str = "lamp_msgs/TaskRun";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "tasks/run";

    /// One a change of a run: no period is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        check_common(&self.engine, Some(&self.agent), self.at_unix_ms)?;
        if !code_named(&self.phase) {
            return Err(Invalid("a phase is a code from a fixed list".into()));
        }
        if !brain_tool_named(&self.tool) {
            return Err(Invalid(format!(
                "a tool is a name of at most {BRAIN_MOST_TOOL_BYTES} bytes"
            )));
        }
        Ok(())
    }
}

/// Which call a [`BrainCall`] receipt is of (#10724 steps 4 and 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainCallKind {
    /// A skill tool called by a brain on lamp-skills' `call.sock`
    /// (`lamp-tasks skill call`), and its result.
    SkillCall,
    /// A skill's run started through the skill-start launcher
    /// (`start.sock`).
    SkillStart,
    /// lamp-tasks ran `harness ps`: the agents' status.
    HarnessPs,
    /// lamp-tasks ran `harness machines --json`: the computers' readiness.
    HarnessMachines,
    /// lamp-tasks ran `harness login`: the sign-in.
    HarnessLogin,
    /// lamp-tasks wrote the computers' engines file
    /// (`targets.engines.json`) from the machines.
    HarnessEngines,
}

/// A call between the lamp and its brain, said once it answered
/// (`brain/calls`): the service keeps its own transport, which checks its
/// caller; this is its receipt. No arguments, results, names or words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainCall {
    pub kind: BrainCallKind,
    /// Who called, a code: `openclaw`, `hermes`, `tasks` (Codex or Claude
    /// Code, run by lamp-tasks), `other`; `tasks` for lamp-tasks' own
    /// Harness calls.
    pub caller: String,
    /// How it went, a code: `ok`, `refused`, `failed`, `timeout`, `exit`,
    /// `claimed`, `started`, `written` …
    pub outcome: String,
    /// Bytes asked (a call's line, a Harness call's arguments).
    pub bytes_in: u64,
    /// Bytes answered.
    pub bytes_out: u64,
    /// How long the call took, in milliseconds.
    pub ms: u64,
    pub at_unix_ms: u64,
}

impl BrainCall {
    pub const TYPE: &str = "lamp_msgs/BrainCall";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "brain/calls";

    /// One a call answered: no period is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        check_common(&self.caller, None, self.at_unix_ms)?;
        codes(&[&self.outcome])
    }
}

/// A brain's run cut by the lamp (`brain/cut`, #10724 step 5): the abort
/// lamp-tasks sent its engine (OpenClaw's `chat.abort`, Hermes'
/// `/v1/runs/{id}/stop`, a Codex or Claude Code process group's signal),
/// said once the engine took it or not. A copy: the abort keeps its way.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainCut {
    /// As [`BrainTurn::engine`].
    pub engine: String,
    /// The cut turn's agent id, as [`BrainTurn::agent`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Why, a code: `stop` (the person's), `cancel`, `stuck`, `switch`
    /// (the lamp's agent switched).
    pub reason: String,
    /// `ok` when the engine took it, else `failed`.
    pub outcome: String,
    /// How long the abort took, in milliseconds.
    pub ms: u64,
    pub at_unix_ms: u64,
}

impl BrainCut {
    pub const TYPE: &str = "lamp_msgs/BrainCut";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "brain/cut";

    /// One a cut: no period is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        check_common(&self.engine, self.agent.as_deref(), self.at_unix_ms)?;
        codes(&[&self.reason, &self.outcome])
    }
}

/// An engine's approval prompt answered (`tasks/approvals`, #10724 step
/// 5): OpenClaw's `exec.approval.resolve` or Hermes'
/// `/v1/runs/{id}/approval`, decided at once by lamp-tasks' fence policy
/// (allow once only the skill-start launcher, deny the rest) and said as
/// decided, before the answer is sent. OpenClaw's plugin prompts, denied by
/// its gateway session without the policy, are not said. Never the command
/// asked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskApproval {
    /// `openclaw` or `hermes`.
    pub engine: String,
    /// `allow_once` or `deny`.
    pub decision: String,
    pub at_unix_ms: u64,
}

impl TaskApproval {
    pub const TYPE: &str = "lamp_msgs/TaskApproval";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "tasks/approvals";

    /// One a prompt answered: no period is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        check_common(&self.engine, None, self.at_unix_ms)?;
        codes(&[&self.decision])
    }
}

/// A brain's model call or web search through lamp-cloud's forwarder
/// (`cloud/model_calls`, #10724 step 5), said once answered. Never a
/// body, a query, a token or a key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCall {
    /// Which of the forwarder's paths, a code: `chat` (OpenClaw, Hermes),
    /// `responses` (Codex), `messages` and `count_tokens` (Claude Code),
    /// `gemini` (Gemini CLI), `models`, `search` (OpenClaw, Hermes), `other`.
    pub route: String,
    /// The HTTP status answered; 0 when none was written.
    pub status: u16,
    /// Bytes of the request's body.
    pub bytes_in: u64,
    /// From the request read to the answer's end, in milliseconds.
    pub ms: u64,
    pub at_unix_ms: u64,
}

impl ModelCall {
    pub const TYPE: &str = "lamp_msgs/ModelCall";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "cloud/model_calls";

    /// One a request answered: no period is promised.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        check_common(&self.route, None, self.at_unix_ms)
    }
}

/// The most engines a [`BrainConfig`] lists.
pub const BRAIN_MOST_ENGINES: usize = 8;
/// The most bytes of a path a [`BrainConfig`] names.
pub const BRAIN_MOST_PATH_BYTES: usize = 160;

/// A file or folder a brain is given or keeps, by its path: a topic names
/// the file, never its content (the owner's rule, #10724).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainFile {
    /// An absolute path.
    pub path: String,
    /// Whether it is there now.
    pub there: bool,
    /// A file's bytes; a folder's entries.
    pub size: u64,
    /// Its last change, in milliseconds since 1970 UTC (0 when not there).
    pub modified_unix_ms: u64,
}

/// What one engine is given and keeps on the lamp.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainSetup {
    /// As [`BrainTurn::engine`].
    pub engine: String,
    /// Its settings file (`openclaw.json`, Hermes' `config.yaml`, Codex's
    /// `config.toml`, Claude Code's wrapper with its environment lines).
    pub config: BrainFile,
    /// The lamp's guidance it reads (`AGENTS.md` in the lamp's work
    /// folder); absent where none is written for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guidance: Option<BrainFile>,
    /// The lamp's skills folder it is shown.
    pub skills: BrainFile,
    /// Its own memory's folder; absent where it keeps none (a fresh
    /// process each task).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<BrainFile>,
}

/// The brain's setup on the lamp, a kept value (`brain/config`, #10724
/// step 6): each engine's settings, guidance, skills and memory by their
/// files, and lamp-tasks' own evidence (its store, the mirrors' losses).
/// Published by `lamp-tasks serve` at start and on each change, looked at
/// every 30 s off every turn's path. Paths and numbers only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainConfig {
    pub engines: Vec<BrainSetup>,
    /// lamp-tasks' store (`tasks.sqlite3`): the tasks' record.
    pub store: BrainFile,
    /// Brain copies dropped (queue full) since lamp-tasks started.
    pub dropped: u64,
    /// Brain copies not published (bad, or a failed write).
    pub not_published: u64,
}

impl BrainConfig {
    pub const TYPE: &str = "lamp_msgs/BrainConfig";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "brain/config";

    /// A kept value, replaced when it changes: no period, as
    /// `tasks/status`.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        if self.engines.len() > BRAIN_MOST_ENGINES {
            return Err(Invalid(format!("at most {BRAIN_MOST_ENGINES} engines")));
        }
        let files = self.engines.iter().flat_map(|setup| {
            [
                Some(&setup.config),
                setup.guidance.as_ref(),
                Some(&setup.skills),
                setup.memory.as_ref(),
            ]
        });
        for file in files.flatten().chain([&self.store]) {
            if !file.path.starts_with('/')
                || file.path.len() > BRAIN_MOST_PATH_BYTES
                || file.path.chars().any(char::is_control)
                || file.modified_unix_ms > MOST_UNIX_MS
            {
                return Err(Invalid(format!(
                    "a path is absolute, at most {BRAIN_MOST_PATH_BYTES} bytes, with a time within years 1970 through 9999"
                )));
            }
        }
        for setup in &self.engines {
            check_common(&setup.engine, None, 0)?;
        }
        Ok(())
    }
}

/// A [`BrainCall`]'s caller from the system service its process runs in
/// (`lamp_ipc::caller::unit_of`): the engines' gateways, lamp-tasks (which
/// runs Codex and Claude Code), or `other`.
pub fn brain_caller(unit: Option<&str>) -> &'static str {
    match unit {
        Some("lamp-openclaw-gateway.service") => "openclaw",
        Some("lamp-hermes-gateway.service") => "hermes",
        Some("lamp-tasks.service") => "tasks",
        _ => "other",
    }
}

/// Each a code's shape: 1..32 lowercase letters, digits or underscores, so
/// no sentence, path or id fits. The publishers pass only their own fixed
/// literals (and Harness's failure codes, held to the same shape).
fn codes(codes: &[&str]) -> Result<(), Invalid> {
    if codes.iter().all(|code| code_named(code)) {
        Ok(())
    } else {
        Err(Invalid(
            "a code is 1..32 lowercase letters, digits or underscores".into(),
        ))
    }
}

/// The brain's topics (#10724 steps 3-6): `lamp-tasks serve`'s, and
/// `brain/calls`' and `cloud/model_calls`' other publishers (lamp-skills,
/// lamp-cloud).
pub fn brain_mirror_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (BrainTurn::TOPIC, BrainTurn::declaration()),
        (BrainReply::TOPIC, BrainReply::declaration()),
        (TaskRun::TOPIC, TaskRun::declaration()),
        (BrainCall::TOPIC, BrainCall::declaration()),
        (BrainCut::TOPIC, BrainCut::declaration()),
        (TaskApproval::TOPIC, TaskApproval::declaration()),
        (ModelCall::TOPIC, ModelCall::declaration()),
        (BrainConfig::TOPIC, BrainConfig::declaration()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn() -> BrainTurn {
        BrainTurn {
            engine: "hermes".into(),
            agent: Some("5f0c2a8e-1b2d-4c3e-8f4a-0123456789ab".into()),
            hop: BrainHop::Spoken,
            outcome: "accepted".into(),
            bytes: 42,
            ms: 7,
            at_unix_ms: 1_796_227_200_000,
        }
    }

    #[test]
    fn a_turn_carries_ids_and_numbers_only() {
        assert!(turn().check().is_ok());
        let json = serde_json::to_value(turn()).unwrap();
        let keys: Vec<&String> = json.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            [
                "agent",
                "at_unix_ms",
                "bytes",
                "engine",
                "hop",
                "ms",
                "outcome"
            ]
        );
        assert_eq!(json["hop"], "spoken");
        let words = BrainTurn {
            outcome: "the agent said hello".into(),
            ..turn()
        };
        assert!(words.check().is_err());
        let agent = BrainTurn {
            agent: Some("my name is Leo".into()),
            ..turn()
        };
        assert!(agent.check().is_err());
    }

    #[test]
    fn a_run_names_a_tool_and_never_its_arguments() {
        let run = TaskRun {
            engine: "claude".into(),
            agent: "5f0c2a8e-1b2d-4c3e-8f4a-0123456789ab".into(),
            hop: BrainHop::SkillTask,
            phase: "tool".into(),
            tool: "mcp__lamp__light_on".into(),
            running: true,
            tools_done: 2,
            at_unix_ms: 1,
        };
        assert!(run.check().is_ok());
        let args = TaskRun {
            tool: "Bash(cat notes.txt)".into(),
            ..run.clone()
        };
        assert!(args.check().is_err());
        let long = TaskRun {
            tool: "x".repeat(BRAIN_MOST_TOOL_BYTES + 1),
            ..run
        };
        assert!(long.check().is_err());
    }

    #[test]
    fn a_reply_outcome_is_a_code() {
        let reply = BrainReply {
            engine: "harness".into(),
            agent: None,
            hop: BrainHop::HarnessShow,
            outcome: "timeout".into(),
            bytes: 0,
            ms: 30_000,
            tools_done: 0,
            at_unix_ms: 1,
        };
        assert!(reply.check().is_ok());
        assert!(
            BrainReply {
                outcome: String::new(),
                ..reply
            }
            .check()
            .is_err()
        );
    }

    /// No receipt carries free text (the Lead's ruling 2 on #10724): every
    /// code field refuses words, and the keys are the fixed ones.
    #[test]
    fn no_receipt_carries_free_text() {
        let words = "the person said turn the light off";
        let call = BrainCall {
            kind: BrainCallKind::SkillCall,
            caller: "hermes".into(),
            outcome: "ok".into(),
            bytes_in: 40,
            bytes_out: 12,
            ms: 3,
            at_unix_ms: 1,
        };
        assert!(call.check().is_ok());
        let json = serde_json::to_value(&call).unwrap();
        let keys: Vec<&String> = json.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            [
                "at_unix_ms",
                "bytes_in",
                "bytes_out",
                "caller",
                "kind",
                "ms",
                "outcome"
            ]
        );
        assert!(
            BrainCall {
                outcome: words.into(),
                ..call.clone()
            }
            .check()
            .is_err()
        );
        assert!(
            BrainCall {
                caller: words.into(),
                ..call
            }
            .check()
            .is_err()
        );
        let cut = BrainCut {
            engine: "codex".into(),
            agent: None,
            reason: "stop".into(),
            outcome: "ok".into(),
            ms: 2,
            at_unix_ms: 1,
        };
        assert!(cut.check().is_ok());
        assert!(
            BrainCut {
                reason: words.into(),
                ..cut.clone()
            }
            .check()
            .is_err()
        );
        assert!(
            BrainCut {
                outcome: words.into(),
                ..cut.clone()
            }
            .check()
            .is_err()
        );
        assert!(
            BrainCut {
                agent: Some(words.into()),
                ..cut
            }
            .check()
            .is_err()
        );
        let approval = TaskApproval {
            engine: "openclaw".into(),
            decision: "allow_once".into(),
            at_unix_ms: 1,
        };
        assert!(approval.check().is_ok());
        assert!(
            TaskApproval {
                decision: "rm -rf /".into(),
                ..approval
            }
            .check()
            .is_err()
        );
        let model = ModelCall {
            route: "messages".into(),
            status: 200,
            bytes_in: 900,
            ms: 1200,
            at_unix_ms: 1,
        };
        assert!(model.check().is_ok());
        assert!(
            ModelCall {
                route: "/v1/search/token123?q=words".into(),
                ..model
            }
            .check()
            .is_err()
        );
    }

    #[test]
    fn a_config_names_files_by_absolute_path_only() {
        let file = |path: &str| BrainFile {
            path: path.into(),
            there: true,
            size: 10,
            modified_unix_ms: 1,
        };
        let config = BrainConfig {
            engines: vec![BrainSetup {
                engine: "hermes".into(),
                config: file("/var/lib/lampos-hermes/.hermes/config.yaml"),
                guidance: None,
                skills: file("/var/lib/lampOS/skills"),
                memory: None,
            }],
            store: file("/var/lib/lampos-tasks/tasks.sqlite3"),
            dropped: 0,
            not_published: 0,
        };
        assert!(config.check().is_ok());
        let mut words = config.clone();
        words.store = file("my notes about Leo");
        assert!(words.check().is_err());
        let mut long = config;
        long.engines[0].skills = file(&format!("/{}", "x".repeat(BRAIN_MOST_PATH_BYTES)));
        assert!(long.check().is_err());
    }
}
