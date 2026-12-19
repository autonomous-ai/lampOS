//! The brain's turns, replies and runs, mirrored on the bus (#10724 step 3):
//! `brain/turn` (a turn handed to an engine), `brain/reply` (its end coming
//! back) and `brain/run` (each change of a run as it goes: phase, tool,
//! tools done). Copies of hops that keep their own transport: `pai-tasks`
//! publishes them from a bounded queue off the turn's path. Numbers, ids and
//! codes from fixed lists only: never the words handed over or answered, nor
//! a tool's arguments or result (the Lead's ruling 2 on #10724).
use crate::Invalid;
use crate::tasks::engine_named;
use pai_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};

/// The most bytes of a mirror's tool name: a name, never its arguments.
pub const BRAIN_MOST_TOOL_BYTES: usize = 40;
/// The most bytes of an agent id: a UUID, or Harness's `cloud_` id.
pub const BRAIN_MOST_AGENT_BYTES: usize = 64;
/// Last millisecond of 9999-12-31 UTC.
const MOST_UNIX_MS: u64 = 253_402_300_799_999;

/// Which hop a mirror is of: a turn of the lamp's own engine handed over
/// directly (`pai-tasks`' `direct`: a spoken task, a skill's `do.task` run
/// or a make), or one of pai-tasks' Harness calls (the Lead's ruling on the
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
    pub const TYPE: &str = "pai_msgs/BrainTurn";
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
    pub const TYPE: &str = "pai_msgs/BrainReply";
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

/// A run's step as it goes (`brain/run`): its phase changed, a tool started
/// or finished; or a Harness `watch` event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainRun {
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

impl BrainRun {
    pub const TYPE: &str = "pai_msgs/BrainRun";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "brain/run";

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

/// The brain mirrors' topics (`pai-tasks serve`, #10724 step 3).
pub fn brain_mirror_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (BrainTurn::TOPIC, BrainTurn::declaration()),
        (BrainReply::TOPIC, BrainReply::declaration()),
        (BrainRun::TOPIC, BrainRun::declaration()),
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
        let run = BrainRun {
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
        let args = BrainRun {
            tool: "Bash(cat notes.txt)".into(),
            ..run.clone()
        };
        assert!(args.check().is_err());
        let long = BrainRun {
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
}
