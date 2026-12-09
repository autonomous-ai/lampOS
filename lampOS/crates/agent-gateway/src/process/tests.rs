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

/// #9646, #9647: a skill's run reaches the program with its kind's
/// arguments (Claude Code: the launcher alone allowed), the words last.
#[test]
fn a_skill_turn_reaches_the_program_with_its_kinds_arguments() {
    let (dir, cfg) = fake(CLAUDE, "");
    let mut s = quiet(crate::claude::session(cfg));
    let mut skill = turn("t1");
    skill.kind = TurnKind::SkillTask;
    let run = s.send(&skill).unwrap();
    assert!(matches!(
        s.wait(&run, Duration::from_secs(5)).unwrap(),
        Outcome::Answered { .. }
    ));
    let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        crate::claude::args("New task t1: say hi", TurnKind::SkillTask)
    );
    assert!(args.contains("Bash(/usr/local/lib/lampos/skill-start:*)\n-p\n"));
}

/// #9646, #9647: the lamp's work folder is the home the tap install makes
/// (`lamp_update::codex_install::HOME`, `claude_install::HOME`), so a
/// session is ready once that home is there, never on a folder no install
/// makes.
#[test]
fn the_lamps_work_folder_is_the_tap_installs_home() {
    assert_eq!(
        Config::lamp("codex").work_dir,
        Path::new("/var/lib/lampos-codex/home")
    );
    assert_eq!(
        Config::lamp("claude").work_dir,
        Path::new("/var/lib/lampos-claude/home")
    );
    let (dir, mut cfg) = fake(CODEX, "");
    cfg.work_dir = dir.path().join("home");
    let mut s = quiet(crate::codex::session(cfg));
    let Err(Error::NotReady(why)) = s.ready(Duration::ZERO) else {
        panic!("ready with no home")
    };
    assert!(why.contains("no work folder"), "{why}");
    std::fs::create_dir(dir.path().join("home")).unwrap();
    s.ready(Duration::ZERO).unwrap();
}
