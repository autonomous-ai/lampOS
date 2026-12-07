//! [`Session`]: the [`AgentSession`] for an agent with no gateway of its
//! own (Codex, Claude Code; #9646, #9647): each turn is one process of the
//! agent's CLI, started in the agent's work folder through the program
//! lamp-update wrote for it (`/usr/local/bin/<engine>`, the agent
//! namespace's wrapper), so it runs as lamp-tasks' user (`lampos`) inside
//! the same namespace and fence as Hermes's and OpenClaw's runs. No kept
//! conversation: every task starts fresh, so [`AgentSession::reset`] has
//! nothing to do.
//!
//! - Hand-over: the process started in a process group of its own, stdin
//!   closed, its stdout's JSON lines read on a thread of its own and
//!   turned by the engine's [`Translate`] ([`crate::codex`],
//!   [`crate::claude`]) into Hermes's run events (`message.interim`,
//!   `tool.started`, `tool.completed`, `run.completed`, `run.failed`), so
//!   a run moves exactly as a Hermes run does (`hermes::runs`).
//! - Done: the stream's terminal event; the process ending without one
//!   fails the run with the last error it said.
//! - Stop: SIGTERM to the run's process group, then SIGKILL after
//!   [`Config::grace`]; the run ends aborted (confirmed) once the process
//!   is gone, as Hermes's `cancelled`.
//! - At most [`Config::max_runs`] runs at once; another send is
//!   [`Error::NotReady`] until one ends, as Hermes's server's 429.
//! - Fenced ([`Config::fence`]): the run reaches the web only through the
//!   skill-start fence ([`SKILL_START`]), the same one command OpenClaw's
//!   allow-list and Hermes's approvals let run (`openclaw::SKILL_START`,
//!   `hermes::fence_policy`); each engine says how in its own arguments
//!   ([`crate::codex::args`], [`crate::claude::args`]) and its
//!   [`Prepare`].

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

/// The lamp's folder of agent homes (`lamp_update::agent_ns::wrapper::HOMES`):
/// an agent's work folder is `<HOMES>/<engine>`.
pub const HOMES: &str = "/var/lib/lampos-agents";
/// Where lamp-update writes each agent's program (its wrapper).
pub const BIN: &str = "/usr/local/bin";

/// What one engine's CLI line says, in Hermes's run events, given what the
/// run's stream said before ([`Seen`]).
pub type Translate = fn(&Value, &mut Seen) -> Vec<Value>;

/// The program's arguments for a turn's words, fenced or not
/// ([`Config::fence`]).
pub type Args = fn(&str, bool) -> Vec<String>;

/// What a fenced run needs in the work folder before it starts (Codex's
/// rule file); run before each fenced send.
pub type Prepare = fn(&std::path::Path) -> std::io::Result<()>;

/// The skill-start fence, the only command a fenced run may run with the
/// web.
pub const SKILL_START: &str = crate::openclaw::SKILL_START;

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
    /// The folder each run starts in.
    pub work_dir: PathBuf,
    /// The most runs at once.
    pub max_runs: usize,
    /// How long a stopped run's process group has after SIGTERM before
    /// SIGKILL, and after SIGKILL before the stop is left unconfirmed.
    pub grace: Duration,
    /// Whether each run is fenced: the web only through [`SKILL_START`]
    /// (lamp-tasks' `LAMP_TASKS_CODEX_FENCE`, `LAMP_TASKS_CLAUDE_FENCE`).
    pub fence: bool,
}

impl Config {
    /// The lamp's: `<BIN>/<name>`, run in `<HOMES>/<name>`, two runs at
    /// once, 3 s to stop.
    pub fn lamp(name: &str) -> Config {
        Config {
            program: PathBuf::from(BIN).join(name),
            work_dir: PathBuf::from(HOMES).join(name),
            max_runs: 2,
            grace: Duration::from_secs(3),
            fence: false,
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
    prepare: Prepare,
    translate: Translate,
    shared: Arc<Shared>,
    children: HashMap<RunId, Child>,
    next_n: u64,
    log: Logger,
}

impl Session {
    /// `args` makes the program's arguments from a turn's words; `prepare`
    /// runs in the work folder before each fenced run.
    pub fn new(
        engine: Engine,
        cfg: Config,
        args: Args,
        prepare: Prepare,
        translate: Translate,
    ) -> Session {
        let name = format!("{engine:?}").to_lowercase();
        Session {
            engine,
            cfg,
            args,
            prepare,
            translate,
            shared: Arc::default(),
            children: HashMap::new(),
            next_n: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64),
            log: Arc::new(move |line: &str| eprintln!("lamp-tasks: {name}: {line}")),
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
    let mut runs = shared.lock();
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

    /// Installed: the program an executable file, the work folder there.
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
        if self.cfg.fence {
            (self.prepare)(&self.cfg.work_dir).map_err(|e| {
                (self.log)(&format!("task {} not fenced: {e}", turn.task_id));
                Error::NotReady(format!("its fence not set: {e}"))
            })?;
        }
        let n = self.next_n;
        self.next_n += 1;
        let run = RunId(format!(
            "{}-{n}-{}",
            format!("{:?}", self.engine).to_lowercase(),
            plain(&turn.task_id)
        ));
        let child = Command::new(&self.cfg.program)
            .args((self.args)(&turn.message, self.cfg.fence))
            .current_dir(&self.cfg.work_dir)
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
            .spawn(move || follow(shared, id, child, translate, stopping));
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
