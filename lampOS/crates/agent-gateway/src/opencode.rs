//! OpenCode (#10733) as a [`process::Session`]: one `opencode run --format
//! json -- <words>` per task, its JSON lines (OpenCode 1.19.6's `run`
//! command, `packages/opencode/src/cli/cmd/run.ts`, each `{type,
//! timestamp, sessionID, ...}`; the shapes in
//! `tests/fixtures/opencode-1.19.6` are written from that source, not
//! recorded from a signed-in run) read as Hermes's run events:
//!
//! - `step_start`: a model step started, a sign of life;
//! - `text {part.text}`: one finished text part, the agent's words; the
//!   last since the last tool is the answer;
//! - `tool_use {part.tool, part.state}`: a tool that ended (completed or
//!   failed; OpenCode says a tool only at its end), so its start and end;
//! - `error {error}`: kept as the failure's words (a model or sign-in
//!   error ends the run with exit 1);
//! - `step_finish`, `reasoning`: nothing.
//!
//! OpenCode says no end of its own: `opencode run` exits once its session
//! is idle, 0 unless an error was said. So the end is the process's exit
//! ([`process::EXITED`]): exit 0 with words and no error is done with
//! those words; anything else fails with the error said, as any process
//! that ends with no end.
//!
//! No kept conversation, as Codex and Claude Code: no `--continue` or
//! `--session`, each task starts fresh in its own folder.

use serde_json::{Value, json};

use crate::process::{self, Config, Seen};
use crate::{Engine, TurnKind};

/// The program's name (`/usr/local/bin/opencode`, lamp-update's wrapper).
pub const NAME: &str = "opencode";

/// The agent of lamp-update's OpenCode config a skill's run starts as
/// (lamp-update's `opencode_install::SKILL_AGENT`): it may run only the
/// skill-start launcher (`lamp_tasks::skill_start::LAUNCHER`).
pub const SKILL_AGENT: &str = "lamp-skill";

/// `opencode run`'s arguments for one task's words, by its kind. A spoken
/// task in OpenCode's default permissions less what lamp-update's config
/// denies (its shell and edits allowed, held in by the namespace; the web
/// tools denied; anything that would ask refused: no one answers a run); a
/// skill's run as [`SKILL_AGENT`]; a
/// make with `--auto` (every permission not denied granted: it edits its
/// folder and runs its shell), in the namespace its program makes (only
/// then does lamp-tasks hand it one, `lamp_tasks::direct::takes_runs`).
/// The words come last, after `--`, one argument per space-separated piece:
/// OpenCode joins its message's arguments with spaces and wraps any that
/// holds a space in quotes, so pieces with none give the words back as
/// they were, and after `--` none is read as an option.
pub fn args(words: &str, kind: TurnKind) -> Vec<String> {
    let kind: &[&str] = match kind {
        TurnKind::Spoken => &[],
        TurnKind::SkillTask => &["--agent", SKILL_AGENT],
        TurnKind::Make => &["--auto"],
    };
    ["run", "--format", "json"]
        .iter()
        .chain(kind)
        .chain(&["--"])
        .map(|arg| (*arg).to_owned())
        .chain(words.split(' ').map(str::to_owned))
        .collect()
}

/// The lamp's OpenCode session ([`Config::lamp`]). Its sign-in is not
/// lamp-tasks' to give: the program's namespace (lamp-update's
/// `opencode-ns`) reads the lamp's forwarder token, as Codex's and Claude
/// Code's do, and its config names it as its one provider's key, so every
/// caller of `/usr/local/bin/opencode`, Harness's too, signs in the same
/// way.
pub fn session(cfg: Config) -> process::Session {
    process::Session::new(Engine::Opencode, cfg, args, translate)
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// One line of `opencode run --format json`, or its exit
/// ([`process::EXITED`]), as Hermes's run events.
pub fn translate(line: &Value, seen: &mut Seen) -> Vec<Value> {
    let part = &line["part"];
    match s(line, "type") {
        "step_start" => vec![json!({"event": "run.started"})],
        "text" if part["synthetic"] != true => {
            seen.answer = s(part, "text").to_owned();
            vec![json!({"event": "message.interim", "text": seen.answer})]
        }
        "tool_use" => {
            // Words before a tool are not the answer.
            seen.answer.clear();
            vec![
                json!({
                    "event": "tool.started",
                    "tool": s(part, "tool"),
                    "preview": part.pointer("/state/input").map(Value::to_string).unwrap_or_default(),
                }),
                json!({"event": "tool.completed"}),
            ]
        }
        "error" => {
            let error = &line["error"];
            seen.error = match error.pointer("/data/message").and_then(Value::as_str) {
                Some(message) if !message.is_empty() => message.to_owned(),
                _ => format!("OpenCode said an error ({})", s(error, "name")),
            };
            vec![json!({"event": "run.note"})]
        }
        process::EXITED
            if line["ok"] == true && seen.error.is_empty() && !seen.answer.trim().is_empty() =>
        {
            vec![json!({"event": "run.completed", "output": seen.answer})]
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(fixture: &str, ok: bool) -> Vec<Value> {
        let mut seen = Seen::default();
        fixture
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .chain([json!({"type": process::EXITED, "ok": ok})])
            .flat_map(|l| translate(&l, &mut seen))
            .collect()
    }

    fn names(events: &[Value]) -> Vec<&str> {
        events.iter().map(|e| s(e, "event")).collect()
    }

    #[test]
    fn a_tool_and_answer_read_as_run_events() {
        let got = events(
            include_str!("../tests/fixtures/opencode-1.19.6/tool-and-answer.jsonl"),
            true,
        );
        assert_eq!(
            names(&got),
            [
                "run.started",
                "message.interim",
                "tool.started",
                "tool.completed",
                "run.started",
                "message.interim",
                "run.completed"
            ]
        );
        assert_eq!(got[2]["tool"], "bash");
        assert!(s(&got[2], "preview").contains("echo hi"));
        // The words after the tool; the words before it dropped.
        assert_eq!(got[6]["output"], "Done: hi");
    }

    #[test]
    fn an_api_error_is_no_end_and_kept_as_the_failure() {
        let mut seen = Seen::default();
        let got: Vec<Value> = include_str!("../tests/fixtures/opencode-1.19.6/failed.jsonl")
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .chain([json!({"type": process::EXITED, "ok": false})])
            .flat_map(|l| translate(&l, &mut seen))
            .collect();
        assert!(!names(&got).contains(&"run.completed"));
        assert_eq!(seen.error, "Unauthorized: the forwarder token was refused");
    }

    #[test]
    fn a_clean_exit_with_no_words_or_an_error_said_is_no_end() {
        // No words: the process's end fails it, as any engine's.
        assert!(
            events("{\"type\":\"step_start\",\"part\":{}}\n", true)
                .iter()
                .all(|e| e["event"] != "run.completed")
        );
        // Words, but an error said: not an answer.
        let said = "{\"type\":\"text\",\"part\":{\"type\":\"text\",\"text\":\"hi\"}}\n\
                    {\"type\":\"error\",\"error\":{\"name\":\"UnknownError\"}}\n";
        let mut seen = Seen::default();
        let got: Vec<Value> = said
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .chain([json!({"type": process::EXITED, "ok": true})])
            .flat_map(|l| translate(&l, &mut seen))
            .collect();
        assert!(!names(&got).contains(&"run.completed"));
        assert_eq!(seen.error, "OpenCode said an error (UnknownError)");
        // Words and a clean exit: done; a failed exit: not.
        let words = "{\"type\":\"text\",\"part\":{\"type\":\"text\",\"text\":\"hi\"}}\n";
        assert_eq!(events(words, true).last().unwrap()["output"], "hi");
        assert!(!names(&events(words, false)).contains(&"run.completed"));
    }

    #[test]
    fn args_are_one_run_with_the_words_last_after_dashes() {
        let head = ["run", "--format", "json"];
        assert_eq!(
            args("New task t1: say  --hi", TurnKind::Spoken),
            [&head[..], &["--", "New", "task", "t1:", "say", "", "--hi"]].concat()
        );
        // The pieces joined by spaces are the words again.
        assert_eq!(
            args("a  \"b\"\nc", TurnKind::Spoken)[4..].join(" "),
            "a  \"b\"\nc"
        );
        let skill = args("hi", TurnKind::SkillTask);
        assert_eq!(skill[3..], ["--agent", SKILL_AGENT, "--", "hi"]);
        let make = args("hi", TurnKind::Make);
        assert_eq!(make[3..], ["--auto", "--", "hi"]);
    }
}
