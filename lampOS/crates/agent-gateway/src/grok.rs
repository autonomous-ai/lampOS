//! Grok (xAI's Grok Build CLI, #10734) as a [`process::Session`]: one
//! `grok -p <words> --output-format streaming-messages-json` per task. That
//! output is Claude Code's `stream-json` shape (the Messages API's
//! `system`/`assistant`/`user`/`result` lines, Grok Build's
//! `docs/user-guide/14-headless-mode.md`), so its lines are read by
//! [`crate::claude::translate`]. The shapes in `tests/fixtures/grok-1.0.98`
//! are written from those docs, not recorded from a signed-in run.
//!
//! No kept conversation, as Codex, Claude Code and Gemini CLI: each `-p`
//! run is a fresh Grok session in the turn's own folder; `--resume` is not
//! used. Each run is told `--no-auto-update` and `--disable-web-search`, so
//! a turn never reaches xAI for an update or a web search (its model is the
//! lamp's forwarder's, lamp-update's `grok_install::CONFIG_TEXT`).

use crate::process::{self, Config};
use crate::{Engine, TurnKind};

/// The program's name (`/usr/local/bin/grok`, lamp-update's wrapper).
pub const NAME: &str = "grok";

/// The skill-start launcher (`lamp_tasks::skill_start::LAUNCHER`): the one
/// command a skill's run may run.
pub const LAUNCHER: &str = crate::claude::LAUNCHER;

/// `grok`'s arguments for one task's words, by its kind. A spoken task
/// with `--permission-mode dontAsk`: a call no rule allows is refused,
/// never left waiting for an answer no one gives; a skill's run the same,
/// with the launcher alone allowed (`--allow Bash(<launcher>:*)`, which
/// Grok matches against every segment of a chained command); a make edits
/// its folder and runs its shell (`bypassPermissions`), in the namespace
/// its program makes (only then does lamp-tasks hand it one,
/// `lamp_tasks::direct::takes_runs`). The words come after `-p`, the
/// output flags last.
pub fn args(words: &str, kind: TurnKind) -> Vec<String> {
    let launcher = format!("Bash({LAUNCHER}:*)");
    let mode: &[&str] = match kind {
        TurnKind::Spoken => &["--permission-mode", "dontAsk"],
        TurnKind::SkillTask => &["--permission-mode", "dontAsk", "--allow", &launcher],
        TurnKind::Make => &["--permission-mode", "bypassPermissions"],
    };
    mode.iter()
        .chain(&[
            "-p",
            words,
            "--output-format",
            "streaming-messages-json",
            "--no-auto-update",
            "--disable-web-search",
        ])
        .map(|arg| (*arg).to_owned())
        .collect()
}

/// The lamp's Grok session ([`Config::lamp`]). Its sign-in is not
/// lamp-tasks' to give: the program's namespace (lamp-update's `grok-ns`)
/// reads the lamp's forwarder token, as Codex's does, and gives it as
/// `LAMP_HERMES_TOKEN`, which Grok's config names for its one model on the
/// forwarder's route; never as `XAI_API_KEY`, which Grok would send to xAI.
pub fn session(cfg: Config) -> process::Session {
    process::Session::new(Engine::Grok, cfg, args, crate::claude::translate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::Seen;
    use serde_json::Value;

    fn events(fixture: &str) -> Vec<Value> {
        let mut seen = Seen::default();
        fixture
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .flat_map(|l| crate::claude::translate(&l, &mut seen))
            .collect()
    }

    fn names(events: &[Value]) -> Vec<&str> {
        events
            .iter()
            .map(|e| e["event"].as_str().unwrap_or(""))
            .collect()
    }

    #[test]
    fn a_tool_and_answer_read_as_run_events() {
        let got = events(include_str!(
            "../tests/fixtures/grok-1.0.98/tool-and-answer.jsonl"
        ));
        assert_eq!(
            names(&got),
            [
                "run.started",
                "message.interim",
                "tool.started",
                "tool.completed",
                "message.interim",
                "run.completed"
            ]
        );
        assert_eq!(got[2]["tool"], "run_terminal_cmd");
        assert!(got[2]["preview"].as_str().unwrap().contains("echo hi"));
        assert_eq!(got[5]["output"], "Done: hi");
        assert_eq!(got[5]["usage"]["input_tokens"], 20);
    }

    #[test]
    fn an_error_result_reads_as_failed() {
        let got = events(include_str!("../tests/fixtures/grok-1.0.98/failed.jsonl"));
        let last = got.last().unwrap();
        assert_eq!(last["event"], "run.failed");
        assert_eq!(last["error"], "401 Unauthorized: invalid forwarder token");
        assert!(!names(&got).contains(&"run.completed"));
    }

    #[test]
    fn args_are_one_headless_run_that_never_reaches_xai() {
        let tail = [
            "-p",
            "New task t1: hi",
            "--output-format",
            "streaming-messages-json",
            "--no-auto-update",
            "--disable-web-search",
        ];
        assert_eq!(
            args("New task t1: hi", TurnKind::Spoken),
            [&["--permission-mode", "dontAsk"][..], &tail[..]].concat()
        );
        // A skill's run may run the launcher alone.
        assert_eq!(
            args("New task t1: hi", TurnKind::SkillTask),
            [
                &[
                    "--permission-mode",
                    "dontAsk",
                    "--allow",
                    "Bash(/usr/local/lib/lampos/skill-start:*)"
                ][..],
                &tail[..]
            ]
            .concat()
        );
        assert_eq!(
            args("New task t1: hi", TurnKind::Make),
            [&["--permission-mode", "bypassPermissions"][..], &tail[..]].concat()
        );
    }
}
