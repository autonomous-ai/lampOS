//! [`Session`]: the [`AgentSession`] for an agent with no gateway of its
//! own (Codex, Claude Code, Gemini CLI, Grok and OpenCode; #9646, #9647, #10676, #10734, #10733): each turn is one process of the
//! agent's CLI, started in its turn's own folder (a spoken turn in a fresh
//! folder under the work root, removed when it ends; a skill's run in its
//! `skill-*` run folder; a make in its `make-` folder) through
//! the program
//! lamp-update wrote for it on the app's tap (`/usr/local/bin/<engine>`,
//! which runs the agent only inside `/usr/local/lib/pai/<engine>-ns`:
//! its own user, mount and PID namespace, built as Hermes's gateway's), so
//! it runs as pai-tasks' user (`lampos`), shown only its own folder,
//! pai-tasks' work folder, the skills and the skill-start launcher, as
//! Hermes's direct runs are. A skill's run or a make goes to it only while
//! that wrapper is lamp-update's namespaced one
//! (`pai_tasks::direct::takes_runs`); its arguments follow the turn's
//! kind ([`Args`]). No kept
//! conversation: every task starts fresh, so [`AgentSession::reset`] has
//! nothing to do.
//!
//! - Hand-over: the process started in a process group of its own, stdin
//!   closed, its stdout's JSON lines read on a thread of its own and
//!   turned by the engine's [`Translate`] ([`crate::codex`],
//!   [`crate::claude`], [`crate::gemini`]; Grok's by Claude Code's) into Hermes's run events (`message.interim`,
//!   `tool.started`, `tool.completed`, `run.completed`, `run.failed`), so
//!   a run moves exactly as a Hermes run does (`hermes::runs`).
//! - Done: the stream's terminal event; the process ending without one
//!   fails the run with the last error it said. Its exit is handed to the
//!   engine's [`Translate`] first as one more line ([`EXITED`]), for an
//!   engine whose stream says no end of its own (OpenCode, #10733).
//!   Codex's and Claude Code's say nothing of it.
//! - Stop: SIGTERM to the run's process group, then SIGKILL after
//!   [`Config::grace`]; the run ends aborted (confirmed) once the process
//!   is gone, as Hermes's `cancelled`.
//! - At most [`Config::max_runs`] runs at once; another send is
//!   [`Error::NotReady`] until one ends, as Hermes's server's 429.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rustix::process::{Pid, Signal, kill_process_group};
use serde_json::Value;

use crate::hermes::Logger;
use crate::hermes::runs::Runs;
use crate::{AgentSession, Engine, Error, Outcome, Progress, RunId, Turn};

/// Codex's work root (`lampos`'s, 0700, made by the
/// tap install, #9671): each turn works in a fresh folder of its own in it
/// ([`TurnFolder`]), never in the agent's config home, so nothing a turn
/// writes is read by a later one as the agent's config.
pub const CODEX_WORK: &str = "/var/lib/pai-codex/work";
/// Claude Code's work root, as [`CODEX_WORK`].
pub const CLAUDE_WORK: &str = "/var/lib/pai-claude/work";

/// The work root of the agent `name` (`codex`, `claude`, `gemini`, `grok`, `opencode`):
/// [`CODEX_WORK`], [`CLAUDE_WORK`], else `/var/lib/pai-<name>/work`
/// (Gemini CLI's, Grok's and OpenCode's, lamp-update's `gemini_install::WORK`,
/// `grok_install::WORK` and `opencode_install::WORK`).
pub fn work_of(name: &str) -> PathBuf {
    match name {
        crate::codex::NAME => PathBuf::from(CODEX_WORK),
        crate::claude::NAME => PathBuf::from(CLAUDE_WORK),
        _ => PathBuf::from(format!("/var/lib/pai-{name}/work")),
    }
}
/// Where lamp-update writes each agent's program (its wrapper).
pub const BIN: &str = "/usr/local/bin";

/// The program's arguments for a turn's words and its kind.
pub type Args = fn(&str, crate::TurnKind) -> Vec<String>;

/// What one engine's CLI line says, in Hermes's run events, given what the
/// run's stream said before ([`Seen`]).
pub type Translate = fn(&Value, &mut Seen) -> Vec<Value>;

/// The `type` of the line [`Translate`] is handed once the stream ended
/// and the process exited, with the run not yet ended: `{"type": EXITED,
/// "ok": <exit 0>}`. Not a type any agent's CLI says.
pub const EXITED: &str = "lampos.exited";

/// What a run's stream said so far, for the events that need it.
#[derive(Debug, Default)]
pub struct Seen {
    /// The agent's last message: the answer when the run completes.
    pub answer: String,
    /// The last error it said, the run's failure if it ends with no end.
    pub error: String,
    /// Tool items started and not completed, by id.
    pub tools: std::collections::HashSet<String>,
}

#[derive(Clone, Debug)]
pub struct Config {
    /// The agent's program (lamp-update's wrapper).
    pub program: PathBuf,
    /// The work root ([`work_of`]): each turn with no folder of its own
    /// starts in a fresh folder in it, removed when its process ends.
    pub work_dir: PathBuf,
    /// The most runs at once.
    pub max_runs: usize,
    /// How long a stopped run's process group has after SIGTERM before
    /// SIGKILL, and after SIGKILL before the stop is left unconfirmed.
    pub grace: Duration,
    /// What else must hold before a turn is handed over, checked at each
    /// readiness look and send (pai-tasks': the agent's program is
    /// lamp-update's namespaced one, #9646, #9647); its words say why not.
    pub gate: Option<fn() -> Result<(), String>>,
}

impl Config {
    /// The lamp's: `<BIN>/<name>`, its turns in [`work_of`] `name`, two runs at
    /// once, 3 s to stop.
    pub fn lamp(name: &str) -> Config {
        Config {
            program: PathBuf::from(BIN).join(name),
            work_dir: work_of(name),
            max_runs: 2,
            grace: Duration::from_secs(3),
            gate: None,
        }
    }
}

#[derive(Default)]
struct Shared {
    runs: Mutex<Runs>,
    cv: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Runs> {
        self.runs.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// A running process: its group, and whether a stop was asked.
struct Child {
    group: Pid,
    stopping: Arc<AtomicBool>,
}

/// One engine's runs, each its own process.
pub struct Session {
    engine: Engine,
    cfg: Config,
    args: Args,
    translate: Translate,
    shared: Arc<Shared>,
    children: HashMap<RunId, Child>,
    next_n: u64,
    log: Logger,
}

impl Session {
    /// `args` makes the program's arguments from a turn's words and kind.
    pub fn new(engine: Engine, cfg: Config, args: Args, translate: Translate) -> Session {
        let name = format!("{engine:?}").to_lowercase();
        Session {
            engine,
            cfg,
            args,
            translate,
            shared: Arc::default(),
            children: HashMap::new(),
            next_n: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64),
            log: Arc::new(move |line: &str| eprintln!("pai-tasks: {name}: {line}")),
        }
    }

    pub fn with_logger(mut self, log: Logger) -> Session {
        self.log = log;
        self
    }

    fn signal(&self, run: &RunId, signal: Signal) {
        if let Some(child) = self.children.get(run) {
            let _ = kill_process_group(child.group, signal);
        }
    }

    /// Waits until `run` is closed or `within` passes: whether it closed.
    fn closed_within(&self, run: &RunId, within: Duration) -> bool {
        let until = Instant::now() + within;
        let mut runs = self.shared.lock();
        while runs.is_open(run) {
            let Some(left) = until.checked_duration_since(Instant::now()) else {
                return false;
            };
            runs = self
                .shared
                .cv
                .wait_timeout(runs, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        true
    }
}

/// Reads `run`'s stream to its end, then its process's exit.
fn follow(
    shared: Arc<Shared>,
    run: RunId,
    mut child: std::process::Child,
    translate: Translate,
    stopping: Arc<AtomicBool>,
    folder: Option<TurnFolder>,
) {
    let mut seen = Seen::default();
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines() {
            let Ok(line) = line else { break };
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let events = translate(&v, &mut seen);
            let mut runs = shared.lock();
            for evt in &events {
                runs.on_event(&run, evt);
            }
            drop(runs);
            shared.cv.notify_all();
        }
    }
    let status = child.wait();
    // The turn's folder goes with its process, before its end is told.
    drop(folder);
    let mut runs = shared.lock();
    if runs.is_open(&run) && !stopping.load(Ordering::Acquire) {
        let ok = status.as_ref().is_ok_and(std::process::ExitStatus::success);
        for evt in translate(&serde_json::json!({"type": EXITED, "ok": ok}), &mut seen) {
            runs.on_event(&run, &evt);
        }
    }
    if runs.is_open(&run) {
        if stopping.load(Ordering::Acquire) {
            runs.abort(&run, true);
        } else {
            let why = if seen.error.trim().is_empty() {
                match status {
                    Ok(status) => format!("the agent ended with no answer ({status})"),
                    Err(e) => format!("the agent ended with no answer ({e})"),
                }
            } else {
                seen.error.clone()
            };
            runs.fail(&run, &why);
        }
    }
    drop(runs);
    shared.cv.notify_all();
}

/// A turn's fresh folder in the work root, made 0700 at its start and
/// removed whole when dropped: when its process has ended (answered,
/// failed or stopped), or when it never started.
struct TurnFolder(PathBuf);

impl TurnFolder {
    fn make(root: &std::path::Path, run: &RunId) -> std::io::Result<Self> {
        use std::os::unix::fs::DirBuilderExt;
        let path = root.join(&run.0);
        std::fs::DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self(path))
    }
}

impl Drop for TurnFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The words of a task id fit for a run id.
fn plain(task_id: &str) -> String {
    task_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(64)
        .collect()
}

impl AgentSession for Session {
    fn engine(&self) -> Engine {
        self.engine
    }

    /// Installed: the program an executable file, the work root there, and
    /// [`Config::gate`] holding.
    fn ready(&mut self, _within: Duration) -> Result<(), Error> {
        let program = std::fs::metadata(&self.cfg.program)
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        if !program {
            return Err(Error::NotReady(format!(
                "not installed (no {})",
                self.cfg.program.display()
            )));
        }
        if !self.cfg.work_dir.is_dir() {
            return Err(Error::NotReady(format!(
                "no work folder {}",
                self.cfg.work_dir.display()
            )));
        }
        if let Some(gate) = self.cfg.gate {
            gate().map_err(Error::NotReady)?;
        }
        Ok(())
    }

    fn send(&mut self, turn: &Turn) -> Result<RunId, Error> {
        self.ready(Duration::ZERO)?;
        let open = self.shared.lock().running().len();
        if open >= self.cfg.max_runs {
            return Err(Error::NotReady(format!(
                "{open} runs already, the most at once"
            )));
        }
        let n = self.next_n;
        self.next_n += 1;
        let run = RunId(format!(
            "{}-{n}-{}",
            format!("{:?}", self.engine).to_lowercase(),
            plain(&turn.task_id)
        ));
        // A make's own folder, else a fresh one of this turn's alone.
        let folder = match &turn.folder {
            Some(_) => None,
            None => Some(TurnFolder::make(&self.cfg.work_dir, &run).map_err(|e| {
                (self.log)(&format!("task {} has no folder: {e}", turn.task_id));
                Error::NotReady(format!("no folder for the turn: {e}"))
            })?),
        };
        let cwd = match (&turn.folder, &folder) {
            (Some(own), _) => own.clone(),
            (None, Some(fresh)) => fresh.0.clone(),
            (None, None) => self.cfg.work_dir.clone(),
        };
        let child = Command::new(&self.cfg.program)
            .args((self.args)(&turn.message, turn.kind))
            .current_dir(&cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .process_group(0)
            .spawn()
            .map_err(|e| {
                (self.log)(&format!("task {} not started: {e}", turn.task_id));
                Error::NotReady(e.to_string())
            })?;
        let group = Pid::from_child(&child);
        let stopping = Arc::new(AtomicBool::new(false));
        self.shared
            .lock()
            .register(run.clone(), &turn.task_id, &turn.message, turn.kind);
        self.children.insert(
            run.clone(),
            Child {
                group,
                stopping: stopping.clone(),
            },
        );
        let (shared, id, translate) = (self.shared.clone(), run.clone(), self.translate);
        let spawned = std::thread::Builder::new()
            .name(format!("{}-run", run.0))
            .spawn(move || follow(shared, id, child, translate, stopping, folder));
        if let Err(e) = spawned {
            let _ = kill_process_group(group, Signal::KILL);
            self.shared.lock().fail(&run, &e.to_string());
            return Err(Error::NotReady(e.to_string()));
        }
        (self.log)(&format!(
            "task {} started as {} (pid {})",
            turn.task_id,
            run.0,
            group.as_raw_nonzero()
        ));
        Ok(run)
    }

    fn wait(&mut self, run: &RunId, within: Duration) -> Result<Outcome, Error> {
        let until = Instant::now() + within;
        let mut runs = self.shared.lock();
        loop {
            if !runs.contains(run) {
                return Err(Error::UnknownRun(run.clone()));
            }
            if let Some(outcome) = runs.outcome(run) {
                drop(runs);
                self.children.remove(run);
                return Ok(outcome);
            }
            let Some(left) = until.checked_duration_since(Instant::now()) else {
                return Err(Error::TimedOut);
            };
            runs = self
                .shared
                .cv
                .wait_timeout(runs, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    fn progress(&self, run: &RunId) -> Option<Progress> {
        self.shared.lock().progress(run)
    }

    fn running(&self) -> Vec<Progress> {
        self.shared.lock().running()
    }

    fn known(&self, task_id: &str) -> Option<RunId> {
        self.shared.lock().known(task_id)
    }

    /// SIGTERM to the run's group, SIGKILL after [`Config::grace`]; ended
    /// aborted once its process is gone. Still there after another grace:
    /// left open and followed, its later end still read.
    fn abort(&mut self, run: &RunId) -> Result<(), Error> {
        {
            let runs = self.shared.lock();
            if !runs.contains(run) {
                return Err(Error::UnknownRun(run.clone()));
            }
            if !runs.is_open(run) {
                return Ok(());
            }
        }
        if let Some(child) = self.children.get(run) {
            child.stopping.store(true, Ordering::Release);
        }
        self.signal(run, Signal::TERM);
        let mut stopped = self.closed_within(run, self.cfg.grace);
        if !stopped {
            self.signal(run, Signal::KILL);
            stopped = self.closed_within(run, self.cfg.grace);
        }
        (self.log)(&format!(
            "abort {}: {}",
            run.0,
            if stopped {
                "stopped"
            } else {
                "its process is still there; still followed"
            }
        ));
        Ok(())
    }

    /// No kept conversation: each task is its own process.
    fn reset(&mut self) -> Result<(), Error> {
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let runs = self.shared.lock();
        for (run, child) in &self.children {
            if runs.is_open(run) {
                child.stopping.store(true, Ordering::Release);
                let _ = kill_process_group(child.group, Signal::KILL);
            }
        }
    }
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("engine", &self.engine)
            .field("program", &self.cfg.program)
            .field(
                "running",
                &self.children.keys().map(|r| &r.0).collect::<Vec<_>>(),
            )
            .finish()
    }
}

#[cfg(test)]
mod tests;
