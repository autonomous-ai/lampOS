//! The brain's hops mirrored on the bus (#10724 step 3): each turn handed to
//! an engine (`brain/turn`), its end coming back (`brain/reply`) and each
//! change of its run (`tasks/run`), for the four direct engines
//! ([`crate::direct`]) and lamp-tasks' own Harness calls
//! ([`crate::harness::Cli`]). Copies only: every hop keeps its transport.
//!
//! Never on the turn's path: a hop only tries a bounded queue
//! ([`QUEUE`], `try_send`) after it happened, and one worker thread owns the
//! publishers and does every write. A full queue, a slow bus or none at all
//! (`serve` never started the worker: the crate's tests) drops the copy
//! and never waits; the worker says the dropped count in the journal at
//! the next quiet second after it changes. Numbers, ids and codes only (the Lead's ruling
//! 2 on #10724): never the words handed over or answered, nor a tool's
//! arguments.
//!
//! Steps 4-6 put receipts on the same queue: `brain/calls` (a skill's run
//! started on `start.sock`, lamp-tasks' Harness status and readiness calls,
//! the computers' engines file written), `brain/cut` (each abort sent to an
//! engine), `tasks/approvals` (each approval prompt the fence policy
//! answered), and `brain/config`, a kept value the worker looks at every
//! [`CONFIG_EVERY`] (each engine's settings, guidance, skills and memory by
//! their files, the store, the copies lost).
use crate::harness::{EngineKind, WatchEvent};
use lamp_agent_gateway::{Phase, Progress, TurnKind};
use lamp_bus::{Bus, Publisher};
use lamp_msgs::{
    BrainCall, BrainCallKind, BrainConfig, BrainCut, BrainFile, BrainHop, BrainReply, BrainSetup,
    BrainTurn, TaskApproval, TaskRun, brain_agent_named, brain_tool_named,
};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

/// The most copies waiting for the worker; one more is dropped.
pub const QUEUE: usize = 64;
/// How often the worker looks at the brain's files for `brain/config`.
pub const CONFIG_EVERY: Duration = Duration::from_secs(30);

pub enum Mirror {
    Turn(BrainTurn),
    Reply(BrainReply),
    Run(TaskRun),
    Call(BrainCall),
    Cut(BrainCut),
    Approval(TaskApproval),
}

/// The queue's sending end, and how many copies it dropped.
pub struct Mirrors {
    send: SyncSender<Mirror>,
    dropped: AtomicU64,
    /// Each copy told, by topic and agent: what a test reads of a queue held
    /// full.
    #[cfg(test)]
    pub(crate) told: std::sync::Mutex<Vec<(&'static str, Option<String>)>>,
}

#[cfg(test)]
impl Mirror {
    fn topic_and_agent(&self) -> (&'static str, Option<&str>) {
        match self {
            Mirror::Turn(turn) => (BrainTurn::TOPIC, turn.agent.as_deref()),
            Mirror::Reply(reply) => (BrainReply::TOPIC, reply.agent.as_deref()),
            Mirror::Run(run) => (TaskRun::TOPIC, Some(run.agent.as_str())),
            Mirror::Call(call) => (BrainCall::TOPIC, Some(call.caller.as_str())),
            Mirror::Cut(cut) => (BrainCut::TOPIC, cut.agent.as_deref()),
            Mirror::Approval(approval) => (TaskApproval::TOPIC, Some(approval.engine.as_str())),
        }
    }
}

impl Mirrors {
    pub fn new(send: SyncSender<Mirror>) -> Self {
        Self {
            send,
            dropped: AtomicU64::new(0),
            #[cfg(test)]
            told: std::sync::Mutex::default(),
        }
    }

    /// Queues `mirror`, never waiting: full, or its worker gone, it is dropped.
    pub fn tell(&self, mirror: Mirror) {
        #[cfg(test)]
        {
            let (topic, agent) = mirror.topic_and_agent();
            let entry = (topic, agent.map(str::to_string));
            self.told
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(entry);
        }
        if self.send.try_send(mirror).is_err() {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

static MIRRORS: OnceLock<Mirrors> = OnceLock::new();

/// The worker's publishers, one a topic.
struct Publishers {
    turn: Publisher,
    reply: Publisher,
    run: Publisher,
    call: Publisher,
    cut: Publisher,
    approval: Publisher,
    config: Publisher,
}

/// The worker's publishers, each topic declared (`serve`'s start).
fn publishers(bus: &Bus) -> io::Result<Publishers> {
    let turn = bus.publisher_declared(BrainTurn::TOPIC, &BrainTurn::declaration(), "tasks")?;
    let reply = bus.publisher_declared(BrainReply::TOPIC, &BrainReply::declaration(), "tasks")?;
    let run = bus.publisher_declared(TaskRun::TOPIC, &TaskRun::declaration(), "tasks")?;
    let call = bus.publisher_declared(BrainCall::TOPIC, &BrainCall::declaration(), "tasks")?;
    let cut = bus.publisher_declared(BrainCut::TOPIC, &BrainCut::declaration(), "tasks")?;
    let approval =
        bus.publisher_declared(TaskApproval::TOPIC, &TaskApproval::declaration(), "tasks")?;
    let config =
        bus.publisher_declared(BrainConfig::TOPIC, &BrainConfig::declaration(), "tasks")?;
    Ok(Publishers {
        turn,
        reply,
        run,
        call,
        cut,
        approval,
        config,
    })
}

impl Publishers {
    fn alive(&mut self) {
        for publisher in [
            &mut self.turn,
            &mut self.reply,
            &mut self.run,
            &mut self.call,
            &mut self.cut,
            &mut self.approval,
            &mut self.config,
        ] {
            let _ = publisher.alive();
        }
    }
}

/// Declares the topics and starts the worker (`serve`'s start); `store` is
/// lamp-tasks' state folder, whose store `brain/config` names. An error
/// leaves the mirrors off; the turns go on as ever.
pub fn start(bus: &Bus, store: &Path) -> io::Result<()> {
    let publishers = publishers(bus)?;
    let store = store.join(crate::store::DATABASE);
    let (send, receive) = mpsc::sync_channel(QUEUE);
    std::thread::Builder::new()
        .name("brain-mirrors".into())
        .spawn(move || publish_loop(receive, publishers, &store))?;
    let _ = MIRRORS.set(Mirrors::new(send));
    Ok(())
}

/// The module's queue for a test: set once a test binary, to the first
/// caller's (`direct`'s test holds it full and unread, a stalled bus).
#[cfg(test)]
pub(crate) fn test_mirrors(mirrors: impl FnOnce() -> Mirrors) -> &'static Mirrors {
    MIRRORS.get_or_init(mirrors)
}

fn tell(mirror: Mirror) {
    if let Some(mirrors) = MIRRORS.get() {
        mirrors.tell(mirror);
    }
}

fn publish_loop(receive: Receiver<Mirror>, mut out: Publishers, store: &Path) {
    let mut errors = 0u64;
    let mut said = (0u64, 0u64);
    let mut config: Option<BrainConfig> = None;
    let mut looked: Option<Instant> = None;
    loop {
        // The config looked at first, then every CONFIG_EVERY, between
        // copies: the files' stats and the folders' entries counted,
        // published when it changed (a change that fails its check counted
        // as not published, said with the others).
        if looked.is_none_or(|at| at.elapsed() >= CONFIG_EVERY) {
            looked = Some(Instant::now());
            let dropped = MIRRORS.get().map_or(0, Mirrors::dropped);
            let now = brain_config(&lamp_files(), store, dropped, errors);
            // A change of the files or the store, never of the losses
            // alone (a failed check counted would otherwise feed itself).
            let same = |old: &BrainConfig| old.engines == now.engines && old.store == now.store;
            if !config.as_ref().is_some_and(same) {
                // A write that failed is tried again at the next look; a
                // check that failed is not (it would fail again).
                let before = errors;
                let checked = now.check().is_ok();
                if checked {
                    crate::runtime::publish(&mut out.config, &now, &mut errors);
                } else {
                    errors = errors.saturating_add(1);
                }
                if !checked || errors == before {
                    config = Some(now);
                }
            }
        }
        match receive.recv_timeout(Duration::from_secs(1)) {
            Ok(Mirror::Turn(value)) if value.check().is_ok() => {
                crate::runtime::publish(&mut out.turn, &value, &mut errors)
            }
            Ok(Mirror::Reply(value)) if value.check().is_ok() => {
                crate::runtime::publish(&mut out.reply, &value, &mut errors)
            }
            Ok(Mirror::Run(value)) if value.check().is_ok() => {
                crate::runtime::publish(&mut out.run, &value, &mut errors)
            }
            Ok(Mirror::Call(value)) if value.check().is_ok() => {
                crate::runtime::publish(&mut out.call, &value, &mut errors)
            }
            Ok(Mirror::Cut(value)) if value.check().is_ok() => {
                crate::runtime::publish(&mut out.cut, &value, &mut errors)
            }
            Ok(Mirror::Approval(value)) if value.check().is_ok() => {
                crate::runtime::publish(&mut out.approval, &value, &mut errors)
            }
            Ok(_) => errors = errors.saturating_add(1),
            Err(RecvTimeoutError::Timeout) => {
                out.alive();
                // Copies lost, said once a change: a full queue or a write
                // that failed.
                let dropped = MIRRORS.get().map_or(0, Mirrors::dropped);
                if (dropped, errors) != said {
                    said = (dropped, errors);
                    eprintln!(
                        "tasks: brain mirrors: {dropped} dropped (queue full), {errors} not published"
                    );
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn hop_of(kind: TurnKind) -> BrainHop {
    match kind {
        TurnKind::Spoken => BrainHop::Spoken,
        TurnKind::SkillTask => BrainHop::SkillTask,
        TurnKind::Make => BrainHop::Make,
    }
}

fn agent_of(agent: &str) -> Option<String> {
    brain_agent_named(agent).then(|| agent.to_string())
}

fn ms(took: Duration) -> u64 {
    u64::try_from(took.as_millis()).unwrap_or(u64::MAX)
}

/// A direct turn the engine took ([`crate::direct`]'s hand-over).
pub fn turn(engine: EngineKind, agent: &str, kind: TurnKind, bytes: usize, took: Duration) {
    tell(Mirror::Turn(BrainTurn {
        engine: engine.bus_name(),
        agent: agent_of(agent),
        hop: hop_of(kind),
        outcome: "accepted".into(),
        bytes: bytes as u64,
        ms: ms(took),
        at_unix_ms: crate::works::unix_ms(),
    }));
}

/// A direct turn's end as its engine told it.
pub fn reply(
    engine: EngineKind,
    agent: &str,
    kind: TurnKind,
    outcome: &'static str,
    bytes: usize,
    took: Duration,
    tools_done: u32,
) {
    tell(Mirror::Reply(BrainReply {
        engine: engine.bus_name(),
        agent: agent_of(agent),
        hop: hop_of(kind),
        outcome: outcome.into(),
        bytes: bytes as u64,
        ms: ms(took),
        tools_done,
        at_unix_ms: crate::works::unix_ms(),
    }));
}

fn phase_code(phase: &Phase) -> &'static str {
    match phase {
        Phase::Queued => "queued",
        Phase::Thinking => "thinking",
        Phase::Tool => "tool",
        Phase::Writing => "writing",
        Phase::Done => "done",
        Phase::Failed { .. } => "failed",
        Phase::Aborted => "aborted",
    }
}

/// Whether `new` is a step on from `old`: its phase, its tool, or the tools
/// done changed. A new text alone is no step (one a sentence would flood).
pub fn run_changed(old: Option<&Progress>, new: &Progress) -> bool {
    old.is_none_or(|old| {
        phase_code(&old.phase) != phase_code(&new.phase)
            || old.tools_done != new.tools_done
            || old
                .last_tool
                .as_ref()
                .map(|tool| (&tool.name, tool.running))
                != new
                    .last_tool
                    .as_ref()
                    .map(|tool| (&tool.name, tool.running))
    })
}

/// A direct run's step ([`run_changed`]).
pub fn run(engine: EngineKind, agent: &str, kind: TurnKind, progress: &Progress) {
    let Some(agent) = agent_of(agent) else {
        return;
    };
    let (tool, running) = progress
        .last_tool
        .as_ref()
        .map_or((String::new(), false), |tool| {
            // A name that is not a plain name is left out, never cut.
            let name = if brain_tool_named(&tool.name) {
                tool.name.clone()
            } else {
                String::new()
            };
            (name, tool.running)
        });
    tell(Mirror::Run(TaskRun {
        engine: engine.bus_name(),
        agent,
        hop: hop_of(kind),
        phase: phase_code(&progress.phase).into(),
        tool,
        running,
        tools_done: progress.tools_done,
        at_unix_ms: crate::works::unix_ms(),
    }));
}

/// One of lamp-tasks' Harness calls, once it answered: `new`, `reply` and
/// `close` go to the agent (`brain/turn`), `show` and `wait` read a result
/// back (`brain/reply`), `ps` (status), `machines` and `login`
/// (readiness) are said as calls (`brain/calls`); others are not mirrored
/// (`watch`'s events are, one by one: [`harness_watch`]).
pub fn harness_call(args: &[OsString], outcome: &str, out_bytes: usize, took: Duration) {
    if let Some(mirror) = harness_mirror(args, outcome, out_bytes, took) {
        tell(mirror);
    }
}

fn harness_mirror(
    args: &[OsString],
    outcome: &str,
    out_bytes: usize,
    took: Duration,
) -> Option<Mirror> {
    let verb = args.first().and_then(|arg| arg.to_str());
    let kind = match verb {
        Some("ps") => Some(BrainCallKind::HarnessPs),
        Some("machines") => Some(BrainCallKind::HarnessMachines),
        Some("login") => Some(BrainCallKind::HarnessLogin),
        _ => None,
    };
    if let Some(kind) = kind {
        return Some(Mirror::Call(BrainCall {
            kind,
            caller: "tasks".into(),
            outcome: outcome.into(),
            bytes_in: args.iter().map(|arg| arg.len() as u64).sum(),
            bytes_out: out_bytes as u64,
            ms: ms(took),
            at_unix_ms: crate::works::unix_ms(),
        }));
    }
    let hop = match verb {
        Some("new") => BrainHop::HarnessNew,
        Some("reply") => BrainHop::HarnessReply,
        Some("show") => BrainHop::HarnessShow,
        Some("wait") => BrainHop::HarnessWait,
        Some("close") => BrainHop::HarnessClose,
        _ => return None,
    };
    // The agent follows `--machine ID` (a `wait` on several names a list,
    // which is no id); `new`'s is not named yet, and a kept session's
    // `close` names it by its name: none.
    let agent = args
        .iter()
        .position(|arg| arg == "--machine")
        .and_then(|at| args.get(at + 2))
        .and_then(|arg| arg.to_str())
        .filter(|agent| crate::harness::agent_id(agent))
        .map(str::to_string)
        .filter(|_| hop != BrainHop::HarnessNew);
    let engine = "harness".to_string();
    let at_unix_ms = crate::works::unix_ms();
    let outcome = outcome.to_string();
    Some(match hop {
        BrainHop::HarnessNew | BrainHop::HarnessReply | BrainHop::HarnessClose => {
            Mirror::Turn(BrainTurn {
                engine,
                agent,
                hop,
                outcome,
                bytes: args.iter().map(|arg| arg.len() as u64).sum(),
                ms: ms(took),
                at_unix_ms,
            })
        }
        _ => Mirror::Reply(BrainReply {
            engine,
            agent,
            hop,
            outcome,
            bytes: out_bytes as u64,
            ms: ms(took),
            tools_done: 0,
            at_unix_ms,
        }),
    })
}

/// One `harness watch` event on `agent`: its progress back.
pub fn harness_watch(agent: &str, event: WatchEvent) {
    let Some(agent) = agent_of(agent) else {
        return;
    };
    tell(Mirror::Run(TaskRun {
        engine: "harness".into(),
        agent,
        hop: BrainHop::HarnessWatch,
        phase: event.name().into(),
        tool: String::new(),
        running: false,
        tools_done: 0,
        at_unix_ms: crate::works::unix_ms(),
    }));
}

/// Each engine's files on the lamp, as lamp-update installs them and
/// lamp-tasks writes them: (engine, settings, guidance, skills, memory).
type EngineFiles = (
    &'static str,
    PathBuf,
    Option<PathBuf>,
    PathBuf,
    Option<PathBuf>,
);

/// The lamp's: OpenClaw's and Hermes' settings and guidance (`AGENTS.md`
/// in the lamp's work folder), their own memory folders; Codex and Claude
/// Code keep no memory (a fresh process each task) and read no guidance
/// file lamp-tasks writes. ponytail: the memory folders are the engines'
/// defaults (OpenClaw's is `<workspace>/memory`, the workspace being
/// the lamp's work folder `lamp`, not its state folder; Hermes'
/// `memories` in its home); a lamp's check says whether they are there.
fn lamp_files() -> Vec<EngineFiles> {
    use lamp_update::{claude_install, codex_install, hermes_install, openclaw_install};
    let workspace = Path::new(hermes_install::WORK).join("lamp");
    let guidance = workspace.join(crate::hermes_config::GUIDANCE_FILE);
    let skills = PathBuf::from(crate::hermes_config::SKILLS_DIR);
    vec![
        (
            "openclaw",
            openclaw_install::CONFIG.into(),
            Some(guidance.clone()),
            skills.clone(),
            Some(workspace.join("memory")),
        ),
        (
            "hermes",
            Path::new(hermes_install::HERMES_HOME).join("config.yaml"),
            Some(guidance),
            skills.clone(),
            Some(Path::new(hermes_install::HERMES_HOME).join("memories")),
        ),
        (
            "codex",
            codex_install::CONFIG.into(),
            None,
            skills.clone(),
            None,
        ),
        ("claude", claude_install::NS.into(), None, skills, None),
    ]
}

/// `path` as it is now: a file's bytes, a folder's entries, its last
/// change; not there, all 0.
fn file_seen(path: &Path) -> BrainFile {
    let metadata = std::fs::metadata(path).ok();
    let there = metadata.is_some();
    let size = match &metadata {
        Some(metadata) if metadata.is_dir() => {
            std::fs::read_dir(path).map_or(0, |dir| dir.count() as u64)
        }
        Some(metadata) => metadata.len(),
        None => 0,
    };
    let modified_unix_ms = metadata
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, ms);
    BrainFile {
        path: path.to_string_lossy().into_owned(),
        there,
        size,
        modified_unix_ms,
    }
}

/// `brain/config` now, from `files`, the store and the copies lost.
fn brain_config(
    files: &[EngineFiles],
    store: &Path,
    dropped: u64,
    not_published: u64,
) -> BrainConfig {
    BrainConfig {
        engines: files
            .iter()
            .map(|(engine, config, guidance, skills, memory)| BrainSetup {
                engine: (*engine).into(),
                config: file_seen(config),
                guidance: guidance.as_deref().map(file_seen),
                skills: file_seen(skills),
                memory: memory.as_deref().map(file_seen),
            })
            .collect(),
        store: file_seen(store),
        dropped,
        not_published,
    }
}

/// A call's receipt (`brain/calls`), once it answered; `caller` as
/// [`lamp_msgs::brain_caller`] names it.
pub fn call(
    kind: BrainCallKind,
    caller: &str,
    outcome: &str,
    bytes_in: usize,
    bytes_out: usize,
    took: Duration,
) {
    tell(Mirror::Call(BrainCall {
        kind,
        caller: caller.into(),
        outcome: outcome.into(),
        bytes_in: bytes_in as u64,
        bytes_out: bytes_out as u64,
        ms: ms(took),
        at_unix_ms: crate::works::unix_ms(),
    }));
}

/// An abort sent to `engine`'s run of `agent`'s turn, once it answered
/// (`brain/cut`): `reason` `stop`, `cancel`, `stuck` or `switch`.
pub fn cut<T, E>(
    engine: EngineKind,
    agent: &str,
    reason: &'static str,
    aborted: &Result<T, E>,
    took: Duration,
) {
    tell(Mirror::Cut(BrainCut {
        engine: engine.bus_name(),
        agent: agent_of(agent),
        reason: reason.into(),
        outcome: if aborted.is_ok() { "ok" } else { "failed" }.into(),
        ms: ms(took),
        at_unix_ms: crate::works::unix_ms(),
    }));
}

/// `policy` as it is, each answer said on `tasks/approvals` once given
/// (`allows`: its allow-once answer). Never the prompt's command.
#[allow(clippy::type_complexity)]
pub fn said_policy<A: 'static, D: Copy + PartialEq + Send + Sync + 'static>(
    engine: EngineKind,
    policy: std::sync::Arc<dyn Fn(&A) -> D + Send + Sync>,
    allows: D,
) -> std::sync::Arc<dyn Fn(&A) -> D + Send + Sync> {
    std::sync::Arc::new(move |ask| {
        let decision = policy(ask);
        approval(engine, decision == allows);
        decision
    })
}

/// An approval prompt of `engine` answered (`tasks/approvals`).
fn approval(engine: EngineKind, allowed: bool) {
    tell(Mirror::Approval(TaskApproval {
        engine: engine.bus_name(),
        decision: if allowed { "allow_once" } else { "deny" }.into(),
        at_unix_ms: crate::works::unix_ms(),
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// OpenClaw's memory is `<workspace>/memory` (the lamp's work folder),
    /// never under its state folder, which has no such folder.
    #[test]
    fn openclaw_memory_is_in_its_workspace() {
        let files = lamp_files();
        let (_, _, guidance, _, memory) = files.iter().find(|f| f.0 == "openclaw").unwrap();
        let memory = memory.as_ref().unwrap();
        assert_eq!(memory.parent(), guidance.as_ref().unwrap().parent());
        assert!(memory.ends_with("lamp/memory"));
        assert!(!memory.starts_with(lamp_update::openclaw_install::STATE));
    }

    fn turn_message() -> Mirror {
        Mirror::Turn(BrainTurn {
            engine: "hermes".into(),
            agent: None,
            hop: BrainHop::Spoken,
            outcome: "accepted".into(),
            bytes: 1,
            ms: 1,
            at_unix_ms: 1,
        })
    }

    /// A queue nobody reads (a stalled bus) or whose worker is gone never
    /// holds the caller: the copies past [`QUEUE`] are dropped, counted.
    #[test]
    fn a_stalled_or_gone_worker_never_blocks_a_hop() {
        let (send, receive) = mpsc::sync_channel(QUEUE);
        let mirrors = Mirrors::new(send);
        let began = Instant::now();
        for _ in 0..QUEUE + 10 {
            mirrors.tell(turn_message());
        }
        assert_eq!(mirrors.dropped(), 10);
        drop(receive);
        mirrors.tell(turn_message());
        assert_eq!(mirrors.dropped(), 11);
        assert!(began.elapsed() < Duration::from_millis(200));
    }

    #[test]
    fn a_run_step_is_a_new_phase_tool_or_count_never_new_text() {
        let at = std::time::SystemTime::UNIX_EPOCH;
        let old = Progress {
            run: lamp_agent_gateway::RunId("r".into()),
            task_id: "t".into(),
            phase: Phase::Thinking,
            started_at: at,
            updated_at: at,
            tools_done: 0,
            last_tool: None,
            last_text: None,
            plan: Vec::new(),
        };
        assert!(run_changed(None, &old));
        let text = Progress {
            last_text: Some("more words".into()),
            ..old.clone()
        };
        assert!(!run_changed(Some(&old), &text));
        let tool = Progress {
            phase: Phase::Tool,
            last_tool: Some(lamp_agent_gateway::ToolStep {
                name: "exec".into(),
                brief: "ls".into(),
                running: true,
            }),
            ..old.clone()
        };
        assert!(run_changed(Some(&old), &tool));
        let done = Progress {
            tools_done: 1,
            ..tool.clone()
        };
        assert!(run_changed(Some(&tool), &done));
    }

    /// The worker publishes each copy on its own topic, numbers only.
    #[test]
    fn the_worker_publishes_each_mirror_on_its_topic() {
        let root = std::env::temp_dir().join(format!(
            "brain-bus-{}-{}",
            std::process::id(),
            crate::works::unix_ms()
        ));
        let bus = Bus::new(&root).unwrap();
        let mut turns = bus
            .subscribe_typed(BrainTurn::TOPIC, "check", BrainTurn::TYPE)
            .unwrap();
        let mut cuts = bus
            .subscribe_typed(BrainCut::TOPIC, "check", BrainCut::TYPE)
            .unwrap();
        let publishers = publishers(&bus).unwrap();
        let store = root.join("tasks.sqlite3");
        std::fs::write(&store, b"12345").unwrap();
        let (send, receive) = mpsc::sync_channel(QUEUE);
        let looked = store.clone();
        let worker = std::thread::spawn(move || publish_loop(receive, publishers, &looked));
        let mirrors = Mirrors::new(send);
        mirrors.tell(turn_message());
        let message = turns.recv(Duration::from_secs(2)).unwrap().unwrap();
        let got: BrainTurn = message.parse().unwrap();
        assert_eq!(got.engine, "hermes");
        assert_eq!(got.bytes, 1);
        mirrors.tell(Mirror::Cut(BrainCut {
            engine: "codex".into(),
            agent: None,
            reason: "stop".into(),
            outcome: "ok".into(),
            ms: 4,
            at_unix_ms: 1,
        }));
        let cut: BrainCut = cuts
            .recv(Duration::from_secs(2))
            .unwrap()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            (cut.engine.as_str(), cut.reason.as_str()),
            ("codex", "stop")
        );
        // The config was published at the worker's start, the store by its
        // path and size, never its content.
        let config: BrainConfig = bus
            .latest(BrainConfig::TOPIC)
            .unwrap()
            .expect("brain/config is kept")
            .parse()
            .unwrap();
        assert_eq!(config.store.path, store.to_string_lossy());
        assert_eq!((config.store.there, config.store.size), (true, 5));
        assert_eq!(config.engines.len(), 4);
        drop(mirrors);
        worker.join().unwrap();
        drop((turns, cuts));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_harness_call_mirrors_hand_overs_and_reads_only() {
        let args = |verb: &str| -> Vec<OsString> {
            vec![
                verb.into(),
                "--machine".into(),
                "m1".into(),
                "5f0c2a8e-1b2d-4c3e-8f4a-0123456789ab".into(),
                "--".into(),
                "private words".into(),
            ]
        };
        let took = Duration::from_millis(3);
        for (verb, kind) in [
            ("ps", BrainCallKind::HarnessPs),
            ("machines", BrainCallKind::HarnessMachines),
            ("login", BrainCallKind::HarnessLogin),
        ] {
            let Some(Mirror::Call(call)) = harness_mirror(&args(verb), "ok", 10, took) else {
                panic!("{verb} is said as a call");
            };
            assert_eq!((call.kind, call.bytes_out), (kind, 10));
            assert!(call.check().is_ok());
            let text = serde_json::to_string(&call).unwrap();
            assert!(!text.contains("private") && !text.contains("m1"), "{text}");
        }
        assert!(harness_mirror(&args("watch"), "ok", 10, took).is_none());
        let Some(Mirror::Turn(turn)) = harness_mirror(&args("reply"), "ok", 10, took) else {
            panic!("a reply is a turn handed over");
        };
        assert_eq!(turn.hop, BrainHop::HarnessReply);
        assert_eq!(
            turn.agent.as_deref(),
            Some("5f0c2a8e-1b2d-4c3e-8f4a-0123456789ab")
        );
        let text = serde_json::to_string(&turn).unwrap();
        assert!(!text.contains("private"), "{text}");
        assert!(turn.check().is_ok());
        let Some(Mirror::Reply(read)) = harness_mirror(&args("show"), "timeout", 0, took) else {
            panic!("a show is a result read back");
        };
        assert_eq!(
            (read.hop, read.outcome.as_str()),
            (BrainHop::HarnessShow, "timeout")
        );
        let Some(Mirror::Reply(wait)) = harness_mirror(&args("wait"), "ok", 5, took) else {
            panic!("a wait is a result read back");
        };
        assert!(wait.agent.is_some(), "a wait on one agent names it");
        let mut several = args("wait");
        several[3] =
            "5f0c2a8e-1b2d-4c3e-8f4a-0123456789ab,6f0c2a8e-1b2d-4c3e-8f4a-0123456789ab".into();
        let Some(Mirror::Reply(wait)) = harness_mirror(&several, "ok", 5, took) else {
            panic!("a wait is a result read back");
        };
        assert_eq!(wait.agent, None, "a list is no one agent");
        let Some(Mirror::Turn(close)) = harness_mirror(&args("close"), "ok", 0, took) else {
            panic!("a close goes to the agent");
        };
        assert_eq!(close.hop, BrainHop::HarnessClose);
        let Some(Mirror::Turn(new)) = harness_mirror(&args("new"), "ok", 0, took) else {
            panic!("a new is a turn handed over");
        };
        assert_eq!(new.agent, None);
    }
}
