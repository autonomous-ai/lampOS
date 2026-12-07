//! Codex (#9646) as a [`process::Session`]: one `codex exec --json
//! --skip-git-repo-check <words>` per task, its JSON lines (Codex 0.165,
//! recorded in `tests/fixtures/codex-0.165`) read as Hermes's run events:
//!
//! - `thread.started`, `turn.started`: started;
//! - `item.started`/`item.completed` of a tool item (`command_execution`,
//!   `mcp_tool_call`, `web_search`, `file_change`, ...): a tool's start and
//!   end;
//! - `item.completed` `agent_message {text}`: the agent's words, the last
//!   of them the answer; `reasoning`: thinking;
//! - `turn.completed {usage}`: done with that answer; `turn.failed
//!   {error.message}`: failed;
//! - a top-level `error` or an `error` item (a retry, a warning) is not an
//!   end: kept as the failure's words if the process ends with no end.

use serde_json::{Value, json};

use crate::Engine;
use crate::process::{self, Config, Seen};

/// The program's name (`/usr/local/bin/codex`, lamp-update's wrapper).
pub const NAME: &str = "codex";

/// The rule file a fenced run reads (`$CODEX_HOME/rules`, `CODEX_HOME`
/// unset so `$HOME/.codex`, and the agent's `HOME` is its work folder): the
/// skill-start fence ([`process::SKILL_START`]) with any arguments runs
/// outside Codex's sandbox, so with the web. Codex's `workspace-write`
/// sandbox keeps `.codex` read-only, so a run cannot add a rule of its own.
pub const RULES: &str = ".codex/rules/lamp-skill-start.rules";

/// [`RULES`]'s text.
pub const RULE: &str = concat!(
    r#"prefix_rule(pattern=[""#,
    "/usr/local/lib/lampos/skill-start",
    r#""], decision="allow")"#,
    "\n"
);

/// Writes [`RULES`] in the work folder `home` (before each fenced run).
pub fn prepare(home: &std::path::Path) -> std::io::Result<()> {
    let path = home.join(RULES);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, RULE)
}

/// `codex exec`'s arguments for one task's words. Fenced, also the
/// `workspace-write` sandbox with no network, no approval asked
/// (`approval_policy="never"`: what the sandbox refuses fails, never
/// escalated), and no web search tool; only [`RULE`]'s command runs outside
/// the sandbox (checked against Codex 0.165 with a stub model: `curl`
/// failed with no network, the fence's command reached the web, the two
/// joined with `&&` ran sandboxed, a write to `.codex/rules` was refused).
pub fn args(words: &str, fence: bool) -> Vec<String> {
    let mut args: Vec<String> = ["exec", "--json", "--skip-git-repo-check"]
        .map(str::to_owned)
        .to_vec();
    if fence {
        args.extend(
            [
                "--sandbox",
                "workspace-write",
                "-c",
                "approval_policy=\"never\"",
                "-c",
                "sandbox_workspace_write.network_access=false",
                "-c",
                "web_search=\"disabled\"",
            ]
            .map(str::to_owned),
        );
    }
    args.push(words.to_owned());
    args
}

/// The lamp's Codex session ([`Config::lamp`]); a fenced run first writes
/// its rule ([`prepare`]).
pub fn session(cfg: Config) -> process::Session {
    process::Session::new(Engine::Codex, cfg, args, prepare, translate)
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// One line of `codex exec --json`, as Hermes's run events.
pub fn translate(line: &Value, seen: &mut Seen) -> Vec<Value> {
    match s(line, "type") {
        "thread.started" | "turn.started" => vec![json!({"event": "run.started"})],
        "turn.completed" => vec![json!({
            "event": "run.completed",
            "output": seen.answer,
            "usage": line.get("usage"),
        })],
        "turn.failed" => {
            let why = line
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("");
            vec![json!({"event": "run.failed", "error": why})]
        }
        "error" => {
            seen.error = s(line, "message").to_owned();
            vec![json!({"event": "run.note"})]
        }
        kind @ ("item.started" | "item.updated" | "item.completed") => {
            let Some(item) = line.get("item") else {
                return Vec::new();
            };
            item_events(kind, item, seen)
        }
        _ => Vec::new(),
    }
}

fn item_events(kind: &str, item: &Value, seen: &mut Seen) -> Vec<Value> {
    let done = kind == "item.completed";
    match s(item, "type") {
        "agent_message" if done => {
            seen.answer = s(item, "text").to_owned();
            vec![json!({"event": "message.interim", "text": seen.answer})]
        }
        "reasoning" => vec![json!({"event": "reasoning.available"})],
        "error" => {
            seen.error = s(item, "message").to_owned();
            vec![json!({"event": "run.note"})]
        }
        "agent_message" | "todo_list" => vec![json!({"event": "run.note"})],
        tool => {
            let id = s(item, "id").to_owned();
            let name = match s(item, "tool") {
                "" => tool,
                named => named,
            };
            let preview = [s(item, "command"), s(item, "query")]
                .into_iter()
                .find(|p| !p.is_empty())
                .unwrap_or("");
            let start = json!({"event": "tool.started", "tool": name, "preview": preview});
            match kind {
                "item.started" if seen.tools.insert(id.clone()) => vec![start],
                // A tool item seen only at its end (a file change): its
                // start and end together.
                "item.completed" if !seen.tools.remove(&id) => {
                    vec![start, json!({"event": "tool.completed", "tool": name})]
                }
                "item.completed" => vec![json!({"event": "tool.completed", "tool": name})],
                _ => vec![json!({"event": "run.note"})],
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn events(fixture: &str) -> Vec<Value> {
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
            "../tests/fixtures/codex-0.165/tool-and-answer.jsonl"
        ));
        assert_eq!(
            names(&got),
            [
                "run.started",
                "run.note",
                "run.started",
                "tool.started",
                "tool.completed",
                "message.interim",
                "run.completed"
            ]
        );
        assert_eq!(got[3]["tool"], "command_execution");
        assert_eq!(got[3]["preview"], "/bin/zsh -lc 'echo hi'");
        assert_eq!(got[6]["output"], "Done: hi");
        assert_eq!(got[6]["usage"]["input_tokens"], 20);
    }

    #[test]
    fn a_recorded_refusal_reads_as_failed() {
        let got = events(include_str!("../tests/fixtures/codex-0.165/failed.jsonl"));
        let last = got.last().unwrap();
        assert_eq!(last["event"], "run.failed");
        assert!(s(last, "error").contains("model refused the key"));
        assert!(!names(&got).contains(&"run.completed"));
    }

    #[test]
    fn args_are_one_exec_with_the_words_last() {
        assert_eq!(
            args("New task t1: hi", false),
            ["exec", "--json", "--skip-git-repo-check", "New task t1: hi"]
        );
    }
}
