//! Claude Code (#9647) as a [`process::Session`]: one `claude -p
//! --output-format stream-json --verbose <words>` per task, its JSON lines
//! (Claude Code 2.1.293, recorded in `tests/fixtures/claude-2.1.293`) read
//! as Hermes's run events:
//!
//! - `system` (`init`, `api_retry`): started, a sign of life;
//! - `assistant` content: `text` the agent's words, `thinking` thinking,
//!   `tool_use {name, input}` a tool's start;
//! - `user` content `tool_result`: that tool's end;
//! - `result`: done with its `result` as the answer, or failed when
//!   `is_error` (an API error, `error_max_turns`, ...).

use serde_json::{Value, json};

use crate::process::{self, Config, Seen};
use crate::{Engine, TurnKind};

/// The program's name (`/usr/local/bin/claude`, lamp-update's wrapper).
pub const NAME: &str = "claude";

/// The skill-start launcher (`lamp_tasks::skill_start::LAUNCHER`): the one
/// command a skill's run may run.
pub const LAUNCHER: &str = "/usr/local/lib/lampos/skill-start";

/// `claude -p`'s arguments for one task's words, by its kind. A spoken task
/// as Claude Code is set up; a skill's run may run only the launcher
/// ([`LAUNCHER`]), as OpenClaw's exec allow-list holds; a make edits its
/// folder and runs its shell, in the namespace its program makes (only
/// then does lamp-tasks hand it one, `lamp_tasks::direct::takes_runs`).
/// The allow-list comes before `-p`, so it never takes the words.
pub fn args(words: &str, kind: TurnKind) -> Vec<String> {
    let launcher = format!("Bash({LAUNCHER}:*)");
    let allowed: &[&str] = match kind {
        TurnKind::Spoken => &[],
        TurnKind::SkillTask => &["--allowedTools", &launcher],
        TurnKind::Make => &["--permission-mode", "acceptEdits", "--allowedTools", "Bash"],
    };
    allowed
        .iter()
        .chain(&["-p", "--output-format", "stream-json", "--verbose", words])
        .map(|arg| (*arg).to_owned())
        .collect()
}

/// The lamp's Claude Code session ([`Config::lamp`]).
pub fn session(cfg: Config) -> process::Session {
    process::Session::new(Engine::Claude, cfg, args, translate)
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn content(line: &Value) -> &[Value] {
    line.pointer("/message/content")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// One line of `claude -p --output-format stream-json`, as Hermes's run
/// events.
pub fn translate(line: &Value, seen: &mut Seen) -> Vec<Value> {
    match s(line, "type") {
        "system" => {
            if s(line, "subtype") == "api_retry" {
                seen.error = format!("the model's API failed ({})", s(line, "error"));
            }
            vec![json!({"event": "run.started"})]
        }
        "assistant" => content(line)
            .iter()
            .map(|part| match s(part, "type") {
                "text" => {
                    seen.answer = s(part, "text").to_owned();
                    json!({"event": "message.interim", "text": seen.answer})
                }
                "tool_use" => {
                    seen.tools.insert(s(part, "id").to_owned());
                    json!({
                        "event": "tool.started",
                        "tool": s(part, "name"),
                        "preview": part.get("input").map(Value::to_string).unwrap_or_default(),
                    })
                }
                "thinking" | "redacted_thinking" => json!({"event": "reasoning.available"}),
                _ => json!({"event": "run.note"}),
            })
            .collect(),
        "user" => content(line)
            .iter()
            .filter(|part| s(part, "type") == "tool_result")
            .filter(|part| seen.tools.remove(s(part, "tool_use_id")))
            .map(|_| json!({"event": "tool.completed"}))
            .collect(),
        "result" => {
            let text = s(line, "result");
            if line.get("is_error").and_then(Value::as_bool) == Some(true) {
                let why = match text {
                    "" => s(line, "subtype"),
                    text => text,
                };
                vec![json!({"event": "run.failed", "error": why})]
            } else {
                vec![json!({
                    "event": "run.completed",
                    "output": if text.is_empty() { seen.answer.as_str() } else { text },
                    "usage": line.get("usage"),
                })]
            }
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
    fn a_recorded_tool_and_answer_read_as_run_events() {
        let got = events(include_str!(
            "../tests/fixtures/claude-2.1.293/tool-and-answer.jsonl"
        ));
        assert_eq!(
            names(&got),
            [
                "run.started",
                "tool.started",
                "tool.completed",
                "message.interim",
                "run.completed"
            ]
        );
        assert_eq!(got[1]["tool"], "Bash");
        assert!(s(&got[1], "preview").contains("echo hi"));
        assert_eq!(got[4]["output"], "Done: hi");
        assert_eq!(got[4]["usage"]["input_tokens"], 20);
    }

    #[test]
    fn a_recorded_api_error_reads_as_failed() {
        let got = events(include_str!(
            "../tests/fixtures/claude-2.1.293/failed.jsonl"
        ));
        let last = got.last().unwrap();
        assert_eq!(last["event"], "run.failed");
        assert_eq!(last["error"], "API Error: 400 model refused the key");
    }

    #[test]
    fn args_are_one_print_run_with_the_words_last() {
        let print = [
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "New task t1: hi",
        ];
        assert_eq!(args("New task t1: hi", TurnKind::Spoken), print);
        // A skill's run may run the launcher alone.
        let skill = args("New task t1: hi", TurnKind::SkillTask);
        assert_eq!(
            skill[..2],
            [
                "--allowedTools",
                "Bash(/usr/local/lib/lampos/skill-start:*)"
            ]
        );
        assert_eq!(skill[2..], print);
        let make = args("New task t1: hi", TurnKind::Make);
        assert_eq!(
            make[..4],
            ["--permission-mode", "acceptEdits", "--allowedTools", "Bash"]
        );
        assert_eq!(make[4..], print);
    }
}
