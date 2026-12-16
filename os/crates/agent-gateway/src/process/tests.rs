//! The process runner against a fake `codex` / `claude` / `gemini` / `grok`: a shell script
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
const GEMINI: &str = include_str!("../../tests/fixtures/gemini-0.73.0/tool-and-answer.jsonl");
const GEMINI_FAILED: &str = include_str!("../../tests/fixtures/gemini-0.73.0/failed.jsonl");
const GROK: &str = include_str!("../../tests/fixtures/grok-1.0.98/tool-and-answer.jsonl");
const GROK_FAILED: &str = include_str!("../../tests/fixtures/grok-1.0.98/failed.jsonl");
const OPENCODE: &str = include_str!("../../tests/fixtures/opencode-1.19.6/tool-and-answer.jsonl");
const OPENCODE_FAILED: &str = include_str!("../../tests/fixtures/opencode-1.19.6/failed.jsonl");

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
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{0}/args'\npwd >> '{0}/cwd'\ncat '{0}/stream.jsonl'\n{then}\n",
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
        gate: None,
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
        folder: None,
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

/// #10676: Gemini CLI's stream-json, from a stub `gemini`: its deltas
/// after the last tool are the answer, its arguments one headless run in
/// the turn's own fresh folder (trusted for that run) with the words last.
#[test]
fn a_gemini_answer_is_its_words_after_the_last_tool() {
    let (dir, cfg) = fake(GEMINI, "");
    let mut s = quiet(crate::gemini::session(cfg));
    s.ready(Duration::ZERO).unwrap();
    let run = s.send(&turn("t1")).unwrap();
    let Outcome::Answered { text, progress } = s.wait(&run, Duration::from_secs(5)).unwrap() else {
        panic!("not answered")
    };
    assert_eq!(text, "Done: hi");
    assert_eq!(progress.tools_done, 1);
    assert_eq!(progress.last_tool.unwrap().name, "run_shell_command");
    let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        [
            "--skip-trust",
            "--output-format",
            "stream-json",
            "-p",
            "New task t1: say hi"
        ]
    );

    let (_dir, cfg) = fake(GEMINI_FAILED, "exit 1");
    let mut s = quiet(crate::gemini::session(cfg));
    let run = s.send(&turn("t2")).unwrap();
    let Outcome::Failed { why, .. } = s.wait(&run, Duration::from_secs(5)).unwrap() else {
        panic!("not failed")
    };
    assert_eq!(why, "[API Error: 400 API key not valid]");
}

/// #10734: Grok's streaming-messages-json, from a stub `grok`: its result
/// is the answer, its arguments one headless run that never reaches xAI
/// (no update, no web search), the words after `-p`.
#[test]
fn a_grok_answer_is_its_result() {
    let (dir, cfg) = fake(GROK, "");
    let mut s = quiet(crate::grok::session(cfg));
    s.ready(Duration::ZERO).unwrap();
    let run = s.send(&turn("t1")).unwrap();
    let Outcome::Answered { text, progress } = s.wait(&run, Duration::from_secs(5)).unwrap() else {
        panic!("not answered")
    };
    assert_eq!(text, "Done: hi");
    assert_eq!(progress.tools_done, 1);
    assert_eq!(progress.last_tool.unwrap().name, "run_terminal_cmd");
    let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        [
            "--permission-mode",
            "dontAsk",
            "-p",
            "New task t1: say hi",
            "--output-format",
            "streaming-messages-json",
            "--no-auto-update",
            "--disable-web-search"
        ]
    );

    let (_dir, cfg) = fake(GROK_FAILED, "exit 1");
    let mut s = quiet(crate::grok::session(cfg));
    let run = s.send(&turn("t2")).unwrap();
    let Outcome::Failed { why, .. } = s.wait(&run, Duration::from_secs(5)).unwrap() else {
        panic!("not failed")
    };
    assert_eq!(why, "401 Unauthorized: invalid forwarder token");
}

/// #10733: OpenCode's stream says no end of its own: a stub `opencode`
/// that exits 0 after its words is answered with the words after its last
/// tool, its arguments one `run` with the words last after `--`; one that
/// exits 1 after an error fails with that error's words.
#[test]
fn an_opencode_answer_is_its_words_at_a_clean_exit() {
    let (dir, cfg) = fake(OPENCODE, "exit 0");
    let mut s = quiet(crate::opencode::session(cfg));
    s.ready(Duration::ZERO).unwrap();
    let run = s.send(&turn("t1")).unwrap();
    let Outcome::Answered { text, progress } = s.wait(&run, Duration::from_secs(5)).unwrap() else {
        panic!("not answered")
    };
    assert_eq!(text, "Done: hi");
    assert_eq!(progress.tools_done, 1);
    assert_eq!(progress.last_tool.unwrap().name, "bash");
    let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        [
            "run", "--format", "json", "--", "New", "task", "t1:", "say", "hi"
        ]
    );

    let (_dir, cfg) = fake(OPENCODE_FAILED, "exit 1");
    let mut s = quiet(crate::opencode::session(cfg));
    let run = s.send(&turn("t2")).unwrap();
    let Outcome::Failed { why, .. } = s.wait(&run, Duration::from_secs(5)).unwrap() else {
        panic!("not failed")
    };
    assert_eq!(why, "Unauthorized: the forwarder token was refused");

    // Words, then a failed exit with no error said: no answer.
    let (_dir, cfg) = fake(OPENCODE, "exit 3");
    let mut s = quiet(crate::opencode::session(cfg));
    let run = s.send(&turn("t3")).unwrap();
    let Outcome::Failed { why, .. } = s.wait(&run, Duration::from_secs(5)).unwrap() else {
        panic!("not failed")
    };
    assert!(why.starts_with("the agent ended with no answer"), "{why}");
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
    assert!(args.contains("Bash(/usr/local/lib/pai/skill-start:*)\n-p\n"));
}

/// #9646, #9647 (P3-1): the lamp's work root is `/var/lib/pai-<engine>/work`,
/// never the agent's config home; a session is ready only with it there.
#[test]
fn the_lamps_work_root_is_not_the_config_home() {
    assert_eq!(
        Config::lamp("codex").work_dir,
        Path::new("/var/lib/pai-codex/work")
    );
    assert_eq!(
        Config::lamp("claude").work_dir,
        Path::new("/var/lib/pai-claude/work")
    );
    // lamp-update's `gemini_install::WORK` (#10676).
    assert_eq!(
        Config::lamp("gemini").work_dir,
        Path::new("/var/lib/pai-gemini/work")
    );
    // lamp-update's `grok_install::WORK` (#10734).
    assert_eq!(
        Config::lamp("grok").work_dir,
        Path::new("/var/lib/pai-grok/work")
    );
    // lamp-update's `opencode_install::WORK` (#10733).
    assert_eq!(
        Config::lamp("opencode").work_dir,
        Path::new("/var/lib/pai-opencode/work")
    );
    let (dir, mut cfg) = fake(CODEX, "");
    cfg.work_dir = dir.path().join("work");
    let mut s = quiet(crate::codex::session(cfg));
    let Err(Error::NotReady(why)) = s.ready(Duration::ZERO) else {
        panic!("ready with no work root")
    };
    assert!(why.contains("no work folder"), "{why}");
    std::fs::create_dir(dir.path().join("work")).unwrap();
    s.ready(Duration::ZERO).unwrap();
}

/// The folders the fake program ran in, in order.
fn cwds(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("cwd"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// #9646, #9647 (P3-1): each turn works in a fresh folder of its own in the
/// work root, gone once its process ended, answered or stopped; a make's
/// turn works in its own folder, which stays (pai-tasks removes it).
#[test]
fn each_turn_works_in_a_fresh_folder_gone_after_it() {
    let (dir, cfg) = fake(CODEX, "");
    let mut s = quiet(crate::codex::session(cfg));
    for id in ["t1", "t2"] {
        let run = s.send(&turn(id)).unwrap();
        assert!(matches!(
            s.wait(&run, Duration::from_secs(5)).unwrap(),
            Outcome::Answered { .. }
        ));
    }
    let seen = cwds(dir.path());
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert_ne!(seen[0], seen[1]);
    let root = std::fs::canonicalize(dir.path()).unwrap();
    for cwd in &seen {
        let cwd = Path::new(cwd);
        assert_eq!(cwd.parent(), Some(root.as_path()), "{cwd:?}");
        until("its folder gone", || !cwd.exists());
    }
    // A stopped turn's folder goes too.
    let (dir, cfg) = fake("{\"type\":\"turn.started\"}\n", "sleep 30");
    let mut s = quiet(crate::codex::session(cfg));
    let run = s.send(&turn("t3")).unwrap();
    until("started", || cwds(dir.path()).len() == 1);
    let cwd = cwds(dir.path())[0].clone();
    assert!(Path::new(&cwd).is_dir());
    s.abort(&run).unwrap();
    until("the stopped turn's folder gone", || {
        !Path::new(&cwd).exists()
    });
    // A make's or a skill run's turn: the run's own folder, left in place.
    for (kind, name) in [(TurnKind::Make, "make-1"), (TurnKind::SkillTask, "skill-1")] {
        let (dir, cfg) = fake(CLAUDE, "");
        let mut s = quiet(crate::claude::session(cfg));
        let own = dir.path().join(name);
        std::fs::create_dir(&own).unwrap();
        let mut its = turn("t4");
        its.kind = kind;
        its.folder = Some(own.clone());
        let run = s.send(&its).unwrap();
        let _ = s.wait(&run, Duration::from_secs(5)).unwrap();
        assert_eq!(
            cwds(dir.path()),
            [std::fs::canonicalize(&own).unwrap().display().to_string()]
        );
        assert!(own.is_dir());
    }
}

/// #9646, #9647 (P2-2 on #9947): a session whose gate says no (pai-tasks':
/// the agent's program is not lamp-update's namespaced one) is not ready,
/// and a spoken turn is refused with nothing started.
#[test]
fn a_closed_gate_refuses_every_turn() {
    let (dir, mut cfg) = fake(CODEX, "");
    cfg.gate = Some(|| Err("not in its own namespace".into()));
    let mut s = quiet(crate::codex::session(cfg));
    let Err(Error::NotReady(why)) = s.ready(Duration::ZERO) else {
        panic!("ready with the gate closed")
    };
    assert_eq!(why, "not in its own namespace");
    assert!(matches!(s.send(&turn("t1")), Err(Error::NotReady(_))));
    assert!(!dir.path().join("args").exists(), "nothing started");
    let (_dir, mut cfg) = fake(CODEX, "");
    cfg.gate = Some(|| Ok(()));
    let mut s = quiet(crate::codex::session(cfg));
    s.ready(Duration::ZERO).unwrap();
}
