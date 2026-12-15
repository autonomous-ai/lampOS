//! Gemini CLI (#10676) as a [`process::Session`]: one `gemini --skip-trust
//! --output-format stream-json -p <words>` per task, its JSON lines (Gemini
//! CLI 0.73.0's `StreamJsonFormatter`, `packages/core/src/output/types.ts`;
//! the shapes in `tests/fixtures/gemini-0.73.0` are written from that
//! bundle, not recorded from a signed-in run) read as Hermes's run events:
//!
//! - `init {session_id, model}`: started;
//! - `message` with `role` `assistant`: the agent's words, sent as deltas
//!   (`delta` true), joined into the answer since the last tool; `role`
//!   `user` (the prompt echoed back) is nothing;
//! - `tool_use {tool_name, tool_id, parameters}`: a tool's start;
//!   `tool_result {tool_id, status}`: its end;
//! - `error {severity, message}` (a warning, a blocked call, an invalid
//!   stream): not an end, kept as the failure's words if the run fails;
//! - `result {status, error?, stats}`: done with the answer when `status`
//!   is `success`, else failed with `error.message` (an auth or API error,
//!   the turn limit, a cancel) or the last `error` said.
//!
//! No kept conversation, as Codex and Claude Code: Gemini CLI's own
//! `--resume` and `--session-id` are not used, each task starts fresh in its
//! own folder. That folder is new each turn, so Gemini CLI's folder trust
//! (on by default, fatal in headless mode for an untrusted folder) is
//! passed with `--skip-trust`: the folder is the turn's own, inside the
//! agent's namespace.

use serde_json::{Value, json};

use crate::process::{self, Config, Seen};
use crate::{Engine, TurnKind};

/// The program's name (`/usr/local/bin/gemini`, lamp-update's wrapper).
pub const NAME: &str = "gemini";

/// The skill-start launcher (`lamp_tasks::skill_start::LAUNCHER`): the one
/// command a skill's run may run.
pub const LAUNCHER: &str = crate::claude::LAUNCHER;

/// `gemini`'s arguments for one task's words, by its kind. A spoken task in
/// Gemini CLI's default approval mode (a tool that asks is refused, as no
/// one answers in headless mode); a skill's run may run only the launcher
/// (`--allowed-tools run_shell_command(<launcher>)`, which also denies
/// every other shell command); a make edits its folder and runs its shell
/// (`--approval-mode yolo`), in the namespace its program makes (only then
/// does lamp-tasks hand it one, `lamp_tasks::direct::takes_runs`). The
/// words come last, after `-p`.
pub fn args(words: &str, kind: TurnKind) -> Vec<String> {
    let launcher = format!("run_shell_command({LAUNCHER})");
    let allowed: &[&str] = match kind {
        TurnKind::Spoken => &[],
        TurnKind::SkillTask => &["--allowed-tools", &launcher],
        TurnKind::Make => &["--approval-mode", "yolo"],
    };
    ["--skip-trust", "--output-format", "stream-json"]
        .iter()
        .chain(allowed)
        .chain(&["-p", words])
        .map(|arg| (*arg).to_owned())
        .collect()
}

/// The lamp's Gemini CLI session ([`Config::lamp`]). Its sign-in is not
/// lamp-tasks' to give: the program's namespace (lamp-update's
/// `gemini-ns`) reads the lamp's forwarder token, as Codex's and Claude
/// Code's do, and gives it as `GEMINI_API_KEY` with the forwarder as
/// `GOOGLE_GEMINI_BASE_URL` (#10688), so every caller of
/// `/usr/local/bin/gemini`, Harness's too, signs in the same way.
pub fn session(cfg: Config) -> process::Session {
    process::Session::new(Engine::Gemini, cfg, args, translate)
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// One line of `gemini --output-format stream-json`, as Hermes's run
/// events.
pub fn translate(line: &Value, seen: &mut Seen) -> Vec<Value> {
    match s(line, "type") {
        "init" => vec![json!({"event": "run.started"})],
        "message" if s(line, "role") == "assistant" => {
            seen.answer.push_str(s(line, "content"));
            vec![json!({"event": "message.interim", "text": seen.answer})]
        }
        "tool_use" => {
            // Words before a tool are not the answer.
            seen.answer.clear();
            seen.tools.insert(s(line, "tool_id").to_owned());
            vec![json!({
                "event": "tool.started",
                "tool": s(line, "tool_name"),
                "preview": line.get("parameters").map(Value::to_string).unwrap_or_default(),
            })]
        }
        "tool_result" if seen.tools.remove(s(line, "tool_id")) => {
            vec![json!({"event": "tool.completed"})]
        }
        "error" => {
            seen.error = s(line, "message").to_owned();
            vec![json!({"event": "run.note"})]
        }
        "result" if s(line, "status") == "success" => vec![json!({
            "event": "run.completed",
            "output": seen.answer,
            "usage": line.get("stats"),
        })],
        "result" => {
            let why = match line.pointer("/error/message").and_then(Value::as_str) {
                Some(why) if !why.is_empty() => why.to_owned(),
                _ if !seen.error.is_empty() => seen.error.clone(),
                _ => "Gemini CLI ended the turn with an error".to_owned(),
            };
            vec![json!({"event": "run.failed", "error": why})]
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(fixture: &str) -> Vec<Value> {
        let mut seen = Seen::default();
        fixture
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .flat_map(|l| translate(&l, &mut seen))
            .collect()
    }

    fn names(events: &[Value]) -> Vec<&str> {
        events.iter().map(|e| s(e, "event")).collect()
    }

    #[test]
    fn a_tool_and_answer_read_as_run_events() {
        let got = events(include_str!(
            "../tests/fixtures/gemini-0.73.0/tool-and-answer.jsonl"
        ));
        assert_eq!(
            names(&got),
            [
                "run.started",
                "message.interim",
                "tool.started",
                "tool.completed",
                "message.interim",
                "message.interim",
                "run.completed"
            ]
        );
        assert_eq!(got[2]["tool"], "run_shell_command");
        assert!(s(&got[2], "preview").contains("echo hi"));
        // The deltas after the tool, joined; the words before it dropped.
        assert_eq!(got[6]["output"], "Done: hi");
        assert_eq!(got[6]["usage"]["input_tokens"], 20);
    }

    #[test]
    fn an_api_error_reads_as_failed() {
        let got = events(include_str!("../tests/fixtures/gemini-0.73.0/failed.jsonl"));
        let last = got.last().unwrap();
        assert_eq!(last["event"], "run.failed");
        assert_eq!(last["error"], "[API Error: 400 API key not valid]");
        assert!(!names(&got).contains(&"run.completed"));
    }

    #[test]
    fn an_error_result_with_no_words_keeps_the_last_error_said() {
        let got = events(
            "{\"type\":\"error\",\"severity\":\"error\",\"message\":\"Model stream ended with an empty response.\"}\n\
             {\"type\":\"result\",\"status\":\"error\",\"stats\":{}}\n",
        );
        assert_eq!(got[1]["event"], "run.failed");
        assert_eq!(
            got[1]["error"],
            "Model stream ended with an empty response."
        );
    }

    #[test]
    fn args_are_one_headless_run_with_the_words_last() {
        let head = ["--skip-trust", "--output-format", "stream-json"];
        let tail = ["-p", "New task t1: hi"];
        assert_eq!(
            args("New task t1: hi", TurnKind::Spoken),
            [&head[..], &tail[..]].concat()
        );
        // A skill's run may run the launcher alone.
        let skill = args("New task t1: hi", TurnKind::SkillTask);
        assert_eq!(skill[..3], head);
        assert_eq!(
            skill[3..5],
            [
                "--allowed-tools",
                "run_shell_command(/usr/local/lib/lampos/skill-start)"
            ]
        );
        assert_eq!(skill[5..], tail);
        let make = args("New task t1: hi", TurnKind::Make);
        assert_eq!(make[3..5], ["--approval-mode", "yolo"]);
        assert_eq!(make[5..], tail);
    }
}
