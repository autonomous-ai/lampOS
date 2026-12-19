//! The brain's hops mirrored on the bus (#10724 step 3): each turn handed to
//! an engine (`brain/turn`), its end coming back (`brain/reply`) and each
//! change of its run (`brain/run`), for the four direct engines
//! ([`crate::direct`]) and pai-tasks' own Harness calls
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
use crate::harness::{EngineKind, WatchEvent};
use pai_agent_gateway::{Phase, Progress, TurnKind};
use pai_bus::{Bus, Publisher};
use pai_msgs::{BrainHop, BrainReply, BrainRun, BrainTurn, brain_agent_named, brain_tool_named};
use std::ffi::OsString;
use std::io;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::time::Duration;

/// The most copies waiting for the worker; one more is dropped.
pub const QUEUE: usize = 64;

pub enum Mirror {
    Turn(BrainTurn),
    Reply(BrainReply),
    Run(BrainRun),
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
            Mirror::Run(run) => (BrainRun::TOPIC, Some(run.agent.as_str())),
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

/// Declares the three topics and starts the worker (`serve`'s start). An
/// error leaves the mirrors off; the turns go on as ever.
pub fn start(bus: &Bus) -> io::Result<()> {
    let turn = bus.publisher_declared(BrainTurn::TOPIC, &BrainTurn::declaration(), "tasks")?;
    let reply = bus.publisher_declared(BrainReply::TOPIC, &BrainReply::declaration(), "tasks")?;
    let run = bus.publisher_declared(BrainRun::TOPIC, &BrainRun::declaration(), "tasks")?;
    let (send, receive) = mpsc::sync_channel(QUEUE);
    std::thread::Builder::new()
        .name("brain-mirrors".into())
        .spawn(move || publish_loop(receive, turn, reply, run))?;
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

fn publish_loop(
    receive: Receiver<Mirror>,
    mut turn: Publisher,
    mut reply: Publisher,
    mut run: Publisher,
) {
    let mut errors = 0u64;
    let mut said = (0u64, 0u64);
    loop {
        match receive.recv_timeout(Duration::from_secs(1)) {
            Ok(Mirror::Turn(value)) if value.check().is_ok() => {
                crate::runtime::publish(&mut turn, &value, &mut errors)
            }
            Ok(Mirror::Reply(value)) if value.check().is_ok() => {
                crate::runtime::publish(&mut reply, &value, &mut errors)
            }
            Ok(Mirror::Run(value)) if value.check().is_ok() => {
                crate::runtime::publish(&mut run, &value, &mut errors)
            }
            Ok(_) => errors = errors.saturating_add(1),
            Err(RecvTimeoutError::Timeout) => {
                let _ = (turn.alive(), reply.alive(), run.alive());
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
    tell(Mirror::Run(BrainRun {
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

/// One of pai-tasks' Harness calls, once it answered: `new`, `reply` and
/// `close` go to the agent (`brain/turn`), `show` and `wait` read a result
/// back (`brain/reply`); others (`ps`, `machines`, `login` …) are not
/// mirrored (`watch`'s events are, one by one: [`harness_watch`]).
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
    tell(Mirror::Run(BrainRun {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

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
            run: pai_agent_gateway::RunId("r".into()),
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
            last_tool: Some(pai_agent_gateway::ToolStep {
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
        let turn = bus
            .publisher_declared(BrainTurn::TOPIC, &BrainTurn::declaration(), "tasks")
            .unwrap();
        let reply = bus
            .publisher_declared(BrainReply::TOPIC, &BrainReply::declaration(), "tasks")
            .unwrap();
        let run = bus
            .publisher_declared(BrainRun::TOPIC, &BrainRun::declaration(), "tasks")
            .unwrap();
        let (send, receive) = mpsc::sync_channel(QUEUE);
        let worker = std::thread::spawn(move || publish_loop(receive, turn, reply, run));
        let mirrors = Mirrors::new(send);
        mirrors.tell(turn_message());
        let message = turns.recv(Duration::from_secs(2)).unwrap().unwrap();
        let got: BrainTurn = message.parse().unwrap();
        assert_eq!(got.engine, "hermes");
        assert_eq!(got.bytes, 1);
        drop(mirrors);
        worker.join().unwrap();
        drop(turns);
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
        assert!(
            harness_mirror(&args("ps"), "ok", 10, took).is_none(),
            "ps is not mirrored"
        );
        assert!(harness_mirror(&args("machines"), "ok", 10, took).is_none());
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
