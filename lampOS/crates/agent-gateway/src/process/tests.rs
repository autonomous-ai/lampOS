//! The process runner against a fake `codex` / `claude`: a shell script
//! that prints a recorded stream (`tests/fixtures`) and then does what the
//! test needs (sleeps, ignores SIGTERM, starts a child of its own).

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{Config, Session};
use crate::{AgentSession, Error, Outcome, Phase, Turn, TurnKind};

const CODEX: &str = include_str!("../../tests/fixtures/codex-0.165/tool-and-answer.jsonl");
const CODEX_FAILED: &str = include_str!("../../tests/fixtures/codex-0.165/failed.jsonl");
const CLAUDE: &str = include_str!("../../tests/fixtures/claude-2.1.293/tool-and-answer.jsonl");
const CLAUDE_FAILED: &str = include_str!("../../tests/fixtures/claude-2.1.293/failed.jsonl");
/// Recorded from the real CLIs with the fence's arguments and a stub model
/// that asked for `curl`, then the fence's command, then more (Codex's
/// fence a stand-in script at a test path, allowed by its rule).
const CODEX_FENCED: &str = include_str!("../../tests/fixtures/codex-0.165/fenced.jsonl");
const CLAUDE_FENCED: &str = include_str!("../../tests/fixtures/claude-2.1.293/fenced.jsonl");

/// A fake program in its own folder: prints `stream`, then runs `then`.
/// Its arguments are kept in `args` there.
fn fake(stream: &str, then: &str) -> (tempfile::TempDir, Config) {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::fs::write(d.join("stream.jsonl"), stream).unwrap();
    let program = d.join("agent");
    std::fs::write(
        &program,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{0}/args'\ncat '{0}/stream.jsonl'\n{then}\n",
            d.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cfg = Config {
        program,
        work_dir: d.to_path_buf(),
        max_runs: 2,
        grace: Duration::from_millis(300),
        fence: false,
    };
    (dir, cfg)
}

fn quiet(s: Session) -> Session {
    s.with_logger(Arc::new(|_: &str| {}))
}

fn turn(id: &str) -> Turn {
    Turn {
        task_id: id.to_owned(),
        message: format!("New task {id}: say hi"),
        kind: TurnKind::Spoken,
    }
}

fn until(what: &str, ok: impl Fn() -> bool) {
    let by = Instant::now() + Duration::from_secs(5);
    while !ok() {
        assert!(Instant::now() < by, "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn alive(pid: &str) -> bool {
    std::process::Command::new("kill")
        .args(["-0", pid.trim()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[test]
fn a_codex_answer_and_its_tool_are_read_from_the_stream() {
    let (dir, cfg) = fake(CODEX, "");
    let mut s = quiet(crate::codex::session(cfg));
    s.ready(Duration::ZERO).unwrap();
    let run = s.send(&turn("t1")).unwrap();
    let Outcome::Answered { text, progress } = s.wait(&run, Duration::from_secs(5)).unwrap() else {
        panic!("not answered")
    };
    assert_eq!(text, "Done: hi");
    assert_eq!(progress.tools_done, 1);
    assert_eq!(progress.last_tool.unwrap().name, "command_execution");
    let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        [
            "exec",
            "--json",
            "--skip-git-repo-check",
            "New task t1: say hi"
        ]
    );
}

#[test]
fn a_claude_answer_is_its_result() {
    let (_dir, cfg) = fake(CLAUDE, "");
    let mut s = quiet(crate::claude::session(cfg));
    let run = s.send(&turn("t1")).unwrap();
    let Outcome::Answered { text, progress } = s.wait(&run, Duration::from_secs(5)).unwrap() else {
        panic!("not answered")
    };
    assert_eq!(text, "Done: hi");
    assert_eq!(progress.last_tool.unwrap().name, "Bash");
}

#[test]
fn a_running_tool_shows_in_progress() {
    let started = "{\"type\":\"turn.started\"}\n{\"type\":\"item.started\",\"item\":{\"id\":\"item_1\",\"type\":\"command_execution\",\"command\":\"make\",\"status\":\"in_progress\"}}\n";
    let (_dir, cfg) = fake(started, "sleep 30");
    let mut s = quiet(crate::codex::session(cfg));
    let run = s.send(&turn("t1")).unwrap();
    until("the tool", || {
        s.progress(&run).is_some_and(|p| p.phase == Phase::Tool)
    });
    let tool = s.progress(&run).unwrap().last_tool.unwrap();
    assert!(tool.running);
    assert_eq!(tool.brief, "make");
    s.abort(&run).unwrap();
}

#[test]
fn an_error_end_fails_the_run_with_its_words() {
    let (_dir, cfg) = fake(CODEX_FAILED, "exit 1");
    let mut s = quiet(crate::codex::session(cfg));
    let run = s.send(&turn("t1")).unwrap();
    let Outcome::Failed { why, .. } = s.wait(&run, Duration::from_secs(5)).unwrap() else {
        panic!("not failed")
    };
    assert!(why.contains("model refused the key"), "{why}");

    let (_dir, cfg) = fake(CLAUDE_FAILED, "exit 1");
    let mut s = quiet(crate::claude::session(cfg));
    let run = s.send(&turn("t2")).unwrap();
    let Outcome::Failed { why, .. } = s.wait(&run, Duration::from_secs(5)).unwrap() else {
        panic!("not failed")
    };
    assert_eq!(why, "API Error: 400 model refused the key");
}

#[test]
fn a_process_gone_with_no_end_fails_with_the_last_error_it_said() {
    let retry = "{\"type\":\"turn.started\"}\n{\"type\":\"error\",\"message\":\"Reconnecting... waiting for network\"}\n";
    let (_dir, cfg) = fake(retry, "exit 1");
    let mut s = quiet(crate::codex::session(cfg));
    let run = s.send(&turn("t1")).unwrap();
    let Outcome::Failed { why, .. } = s.wait(&run, Duration::from_secs(5)).unwrap() else {
        panic!("not failed")
    };
    assert_eq!(why, "Reconnecting... waiting for network");
}

#[test]
fn a_stop_mid_run_kills_the_whole_group_and_says_stopped() {
    let (dir, cfg) = fake(
        "{\"type\":\"turn.started\"}\n",
        "sleep 300 &\necho $! > \"$(dirname \"$0\")/child\"\nwait",
    );
    let mut s = quiet(crate::codex::session(cfg));
    let run = s.send(&turn("t1")).unwrap();
    let pid_file = dir.path().join("child");
    until("the child started", || {
        std::fs::read_to_string(&pid_file).is_ok_and(|p| p.ends_with('\n'))
    });
    let pid = std::fs::read_to_string(&pid_file).unwrap();
    assert!(alive(&pid));
    s.abort(&run).unwrap();
    let Outcome::Aborted { confirmed, .. } = s.wait(&run, Duration::ZERO).unwrap() else {
        panic!("not aborted")
    };
    assert!(confirmed, "stopped, as Hermes's cancelled");
    until("the group's child gone", || !alive(&pid));
}

#[test]
fn a_process_that_ignores_sigterm_is_killed_after_the_grace() {
    let (_dir, cfg) = fake(
        "{\"type\":\"turn.started\"}\n",
        "trap '' TERM\nwhile :; do sleep 0.1; done",
    );
    let mut s = quiet(crate::codex::session(cfg));
    let run = s.send(&turn("t1")).unwrap();
    until("started", || {
        s.progress(&run).is_some_and(|p| p.phase == Phase::Thinking)
    });
    let began = Instant::now();
    s.abort(&run).unwrap();
    assert!(
        began.elapsed() >= Duration::from_millis(300),
        "SIGKILL after the grace"
    );
    assert!(matches!(
        s.wait(&run, Duration::ZERO).unwrap(),
        Outcome::Aborted {
            confirmed: true,
            ..
        }
    ));
}

#[test]
fn runs_past_the_cap_wait_until_one_ends() {
    let (_dir, mut cfg) = fake("{\"type\":\"turn.started\"}\n", "sleep 30");
    cfg.max_runs = 1;
    let mut s = quiet(crate::claude::session(cfg));
    let first = s.send(&turn("t1")).unwrap();
    assert!(matches!(s.send(&turn("t2")), Err(Error::NotReady(_))));
    assert_eq!(s.running().len(), 1);
    s.abort(&first).unwrap();
    let second = s.send(&turn("t2")).unwrap();
    assert_eq!(s.known("t2"), Some(second.clone()));
    s.abort(&second).unwrap();
}

#[test]
fn not_ready_until_installed() {
    let mut s = quiet(crate::codex::session(Config::lamp("codex-not-here")));
    let Err(Error::NotReady(why)) = s.ready(Duration::ZERO) else {
        panic!("ready with no program")
    };
    assert!(why.contains("not installed"), "{why}");
    assert!(matches!(s.send(&turn("t1")), Err(Error::NotReady(_))));
    assert!(!Path::new("/usr/local/bin/codex-not-here").exists());
}

fn lines(stream: &str) -> Vec<serde_json::Value> {
    stream
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// The fence off: the run's arguments exactly as before, no rule written.
#[test]
fn unfenced_runs_are_as_before() {
    assert_eq!(
        crate::claude::args("hi", false),
        ["-p", "--output-format", "stream-json", "--verbose", "hi"]
    );
    assert_eq!(
        crate::codex::args("hi", false),
        ["exec", "--json", "--skip-git-repo-check", "hi"]
    );
    let (dir, cfg) = fake(CODEX, "");
    let mut s = quiet(crate::codex::session(cfg));
    let run = s.send(&turn("t1")).unwrap();
    s.wait(&run, Duration::from_secs(5)).unwrap();
    assert!(!dir.path().join(crate::codex::RULES).exists());
}

/// A fenced Claude Code run: Bash only for skill-start, no web tools, and
/// its stream (recorded from Claude Code 2.1.293) shows `curl` refused,
/// the fence's command run, WebFetch not there, and the run answered.
#[test]
fn a_fenced_claude_run_refuses_curl_and_runs_skill_start() {
    let settings: serde_json::Value = serde_json::from_str(crate::claude::FENCE_SETTINGS).unwrap();
    assert_eq!(
        settings["permissions"]["allow"][0],
        format!("Bash({}:*)", super::SKILL_START)
    );
    assert_eq!(
        settings["permissions"]["deny"],
        serde_json::json!(["WebFetch", "WebSearch"])
    );
    assert!(!crate::claude::FENCE_TOOLS.contains("Web"));

    let recorded = lines(CLAUDE_FENCED);
    let denied: Vec<String> =
        recorded.iter().find(|l| l["type"] == "result").unwrap()["permission_denials"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["tool_input"]["command"].as_str().map(str::to_owned))
            .collect();
    assert!(denied.iter().any(|c| c.starts_with("curl ")));
    assert!(denied.iter().any(|c| c.contains("skill-start x && curl")));
    assert!(!denied.iter().any(|c| c.ends_with("skill-start x")));
    assert!(CLAUDE_FENCED.contains("No such tool available: WebFetch"));

    let (dir, mut cfg) = fake(CLAUDE_FENCED, "");
    cfg.fence = true;
    let mut s = quiet(crate::claude::session(cfg));
    let run = s.send(&turn("t1")).unwrap();
    let Outcome::Answered { text, .. } = s.wait(&run, Duration::from_secs(5)).unwrap() else {
        panic!("not answered")
    };
    assert_eq!(text, "Done");
    let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
    let args: Vec<&str> = args.lines().collect();
    assert_eq!(args, crate::claude::args("New task t1: say hi", true));
    for flag in ["--restricted", "--strict-mcp-config", "dontAsk"] {
        assert!(args.contains(&flag), "{flag}");
    }
}

/// A fenced Codex run: no network in its sandbox, no approvals, no web
/// search, and its rule (skill-start outside the sandbox) written before it
/// starts; its stream (recorded from Codex 0.165) shows `curl` with no
/// network, the fence's command reaching the web, and the run answered.
#[test]
fn a_fenced_codex_run_has_no_network_but_skill_start() {
    assert!(crate::codex::RULE.contains(&format!("[\"{}\"]", super::SKILL_START)));
    let recorded = lines(CODEX_FENCED);
    let outputs: Vec<(&str, &str)> = recorded
        .iter()
        .filter(|l| l["type"] == "item.completed" && l["item"]["type"] == "command_execution")
        .map(|l| {
            (
                l["item"]["command"].as_str().unwrap(),
                l["item"]["aggregated_output"].as_str().unwrap(),
            )
        })
        .collect();
    assert!(outputs[0].0.contains("curl") && outputs[0].1 == "000");
    assert_eq!(outputs[1].1, "fence-net: 200\n");
    assert!(outputs[2].0.contains("&& curl") && outputs[2].1.starts_with("fence-net: 000"));

    let (dir, mut cfg) = fake(CODEX_FENCED, "");
    cfg.fence = true;
    let mut s = quiet(crate::codex::session(cfg));
    let run = s.send(&turn("t1")).unwrap();
    let Outcome::Answered { text, .. } = s.wait(&run, Duration::from_secs(5)).unwrap() else {
        panic!("not answered")
    };
    assert_eq!(text, "Done");
    let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
    let args: Vec<&str> = args.lines().collect();
    assert_eq!(args, crate::codex::args("New task t1: say hi", true));
    for flag in [
        "workspace-write",
        "approval_policy=\"never\"",
        "sandbox_workspace_write.network_access=false",
        "web_search=\"disabled\"",
    ] {
        assert!(args.contains(&flag), "{flag}");
    }
    assert_eq!(
        std::fs::read_to_string(dir.path().join(crate::codex::RULES)).unwrap(),
        crate::codex::RULE
    );
}
