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

use crate::Engine;
use crate::process::{self, Config, Seen};

/// The program's name (`/usr/local/bin/claude`, lamp-update's wrapper).
pub const NAME: &str = "claude";

/// The tools a fenced run has: Bash, held to the fence by [`FENCE_SETTINGS`],
/// and the file tools, held to the run's folder by `--restricted`. No
/// WebFetch, no WebSearch.
pub const FENCE_TOOLS: &str = "Bash,Read,Edit,Write,Glob,Grep";

/// A fenced run's permissions (`--settings`): Bash only for the skill-start
/// fence ([`process::SKILL_START`]) with any arguments, the file tools, and
/// WebFetch and WebSearch denied. With `--permission-mode dontAsk` every
/// other use (`curl`, a fence command joined to another with `&&` or
/// `$(...)`) is refused, not asked (checked against Claude Code 2.1.293 with
/// a stub model: `tests/fixtures/claude-2.1.293/fenced.jsonl`).
pub const FENCE_SETTINGS: &str = concat!(
    r#"{"permissions":{"allow":["Bash("#,
    "/usr/local/lib/lampos/skill-start",
    r#":*)","Read","Edit","Write","Glob","Grep"],"deny":["WebFetch","WebSearch"]}}"#
);

/// `claude -p`'s arguments for one task's words. Fenced, also
/// `--restricted` (no user, project or local settings, so the run cannot
/// widen its own rules for the next; the file tools only in its folder),
/// `--strict-mcp-config` (no MCP server), only [`FENCE_TOOLS`],
/// `--permission-mode dontAsk` and [`FENCE_SETTINGS`].
pub fn args(words: &str, fence: bool) -> Vec<String> {
    let mut args: Vec<String> = ["-p", "--output-format", "stream-json", "--verbose"]
        .map(str::to_owned)
        .to_vec();
    if fence {
        args.extend(
            [
                "--restricted",
                "--strict-mcp-config",
                "--tools",
                FENCE_TOOLS,
                "--permission-mode",
                "dontAsk",
                "--settings",
                FENCE_SETTINGS,
            ]
            .map(str::to_owned),
        );
    }
    args.push(words.to_owned());
    args
}

/// The lamp's Claude Code session ([`Config::lamp`]); a fenced run needs
/// nothing in its folder.
pub fn session(cfg: Config) -> process::Session {
    process::Session::new(Engine::Claude, cfg, args, |_| Ok(()), translate)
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
        assert_eq!(
            args("New task t1: hi", false),
            [
                "-p",
                "--output-format",
                "stream-json",
                "--verbose",
                "New task t1: hi"
            ]
        );
    }
}
