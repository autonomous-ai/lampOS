//! The direct path against a fake [`AgentSession`]: every turn, its
//! progress and its end scripted by the test. Each scenario runs once per
//! engine (`<scenario>::openclaw`, `<scenario>::hermes`, [`both_engines`]):
//! the path is the same for both, only the fake's engine and its
//! engine's own answers (Hermes: no allow-list, its own turn and token
//! counts) differ.
use super::*;
use crate::harness::Target;
use lamp_agent_gateway::{Engine, PlanItem, ToolStep};
use std::collections::BTreeMap;

const MACHINE: &str = "0b5b8c1e-5d8a-4c3e-9f1a-2b3c4d5e6f70";

/// Called as a turn is sent.
type OnSend = Box<dyn Fn(&Turn) + Send>;

#[derive(Default)]
pub(crate) struct FakeState {
    /// The fake's engine; `None` is OpenClaw.
    engine: Option<Engine>,
    /// `ready()` answers NotReady this many more times.
    not_ready: u32,
    readies: u32,
    /// The next `wait` answers Lost, and the runs are forgotten (a
    /// gateway restart that lost them) when `forget` is set.
    lose_next_wait: bool,
    forget: bool,
    sent: Vec<Turn>,
    runs: BTreeMap<RunId, (Progress, Option<Outcome>)>,
    next: u32,
    resets: u32,
    aborted: Vec<RunId>,
    allowlisted: bool,
    allow_adds: u32,
    /// The next sends fail with this, one each.
    fail_sends: Vec<Error>,
    /// The next sends are taken (the run registered, as the gateway's
    /// `chat.send` that started it) and then fail with this, one each: a
    /// reply that timed out or a link that broke after the gateway took it.
    taken_then_fail: Vec<Error>,
    /// Called at each `send`, with the turn: the agent's side (the
    /// launcher's claim, a make's `answer.md`).
    on_send: Option<OnSend>,
    /// The next send is refused after `on_send`, never taken (a 4xx).
    refused_after_hook: bool,
    /// The next send is answered busy after `on_send`, never taken.
    busy_after_hook: bool,
    /// The next send's link breaks after `on_send`, the turn never taken
    /// (Hermes's POST closed before the server took any run).
    lost_after_hook: bool,
    /// The kept session's size as the gateway reads it: tokens, messages.
    gateway_size: Option<(u64, u64)>,
    /// Size reads asked of the gateway.
    size_reads: u32,
    /// Hermes's own count of its kept session: turns, tokens.
    counts: (u64, u64),
    /// Reconnect back-offs forgotten ([`AgentSession::reset_backoff`]).
    backoff_resets: u32,
    /// The longest back-off last told ([`AgentSession::set_backoff_most`]).
    backoff_most: Option<Duration>,
    /// Each reset takes this long (OpenClaw's of a large transcript).
    reset_for: Duration,
    /// The next resets fail with this, one each.
    fail_resets: Vec<Error>,
    /// Resets and sends in the order they happened: `reset-start`,
    /// `reset`, `reset-failed`, `send`.
    log: Vec<String>,
    /// When each reset started.
    reset_starts: Vec<Instant>,
    /// The gateway's count stays as it was after a reset (a size read
    /// that lags the reset).
    size_stays: bool,
    /// Each readiness look takes this long.
    ready_for: Duration,
    /// `abort` is taken and answers, but the gateway never ends the run
    /// (OpenClaw's "nothing to abort", a Hermes stop that never lands).
    abort_ignored: bool,
    /// The run ends answered with these words just as the abort comes: a
    /// stop racing the run's own end, which the end wins.
    answered_at_abort: Option<String>,
    /// `abort` is refused (the gateway said no).
    abort_refused: bool,
    /// `abort` is taken and the run ends aborted, confirmed, but its reply
    /// is lost (the link broke after the gateway took it).
    abort_lost: bool,
    /// `abort` ends the run here with no end from the engine (Hermes's
    /// settle that passed while its server still said `stopping`):
    /// `Outcome::Aborted { confirmed: false }`.
    abort_unconfirmed: bool,
}

#[derive(Clone, Default)]
pub(crate) struct Fake(Arc<Mutex<FakeState>>);

/// lamp-tasks' engine for the fake's.
fn kind(engine: Engine) -> EngineKind {
    engine_kind(engine)
}

impl Fake {
    /// A fake of `engine`'s gateway.
    pub(crate) fn of(engine: Engine) -> Self {
        let fake = Fake::default();
        fake.state().engine = Some(engine);
        fake
    }
    /// The runs aborted, in order.
    pub(crate) fn aborted(&self) -> Vec<RunId> {
        self.state().aborted.clone()
    }
    /// The kept session's resets.
    pub(crate) fn resets(&self) -> u32 {
        self.state().resets
    }
    /// Aborts taken from now on, but the run never ended by them.
    pub(crate) fn ignore_aborts(&self) {
        self.state().abort_ignored = true;
    }
    fn hermes(&self) -> bool {
        self.state().engine == Some(Engine::Hermes)
    }
    fn state(&self) -> MutexGuard<'_, FakeState> {
        self.0.lock().unwrap()
    }
    fn run_of(&self, n: usize) -> RunId {
        RunId(format!("run-{n}"))
    }
    fn set(&self, run: &RunId, change: impl FnOnce(&mut Progress)) {
        let mut state = self.state();
        let (progress, _) = state.runs.get_mut(run).unwrap();
        change(progress);
        progress.updated_at = SystemTime::now();
    }
    fn answer(&self, run: &RunId, text: &str) {
        let mut state = self.state();
        let (progress, outcome) = state.runs.get_mut(run).unwrap();
        progress.phase = Phase::Done;
        *outcome = Some(Outcome::Answered {
            text: text.into(),
            progress: progress.clone(),
        });
    }
}

impl AgentSession for Fake {
    fn engine(&self) -> Engine {
        self.state().engine.unwrap_or(Engine::Openclaw)
    }
    fn ready(&mut self, _within: Duration) -> Result<(), Error> {
        let ready_for = self.state().ready_for;
        std::thread::sleep(ready_for);
        let mut state = self.state();
        state.readies += 1;
        if state.not_ready > 0 {
            state.not_ready -= 1;
            return Err(Error::NotReady("the gateway is starting".into()));
        }
        Ok(())
    }
    fn send(&mut self, turn: &Turn) -> Result<RunId, Error> {
        {
            let mut state = self.state();
            if state.not_ready > 0 {
                return Err(Error::NotReady("the gateway is starting".into()));
            }
            if !state.fail_sends.is_empty() {
                return Err(state.fail_sends.remove(0));
            }
        }
        let hook = self.state().on_send.take();
        if let Some(hook) = &hook {
            hook(turn);
        }
        let mut state = self.state();
        state.on_send = hook;
        if std::mem::take(&mut state.refused_after_hook) {
            return Err(Error::Refused("the gateway refused the turn".into()));
        }
        if std::mem::take(&mut state.busy_after_hook) {
            return Err(Error::Busy(SESSION_CHANGED.into()));
        }
        if std::mem::take(&mut state.lost_after_hook) {
            return Err(Error::Lost(
                "the link broke before the turn was taken".into(),
            ));
        }
        state.log.push("send".into());
        state.next += 1;
        let run = RunId(format!("run-{}", state.next));
        state.sent.push(turn.clone());
        let now = SystemTime::now();
        state.runs.insert(
            run.clone(),
            (
                Progress {
                    run: run.clone(),
                    task_id: turn.task_id.clone(),
                    phase: Phase::Queued,
                    started_at: now,
                    updated_at: now,
                    tools_done: 0,
                    last_tool: None,
                    last_text: None,
                    plan: Vec::new(),
                },
                None,
            ),
        );
        if !state.taken_then_fail.is_empty() {
            return Err(state.taken_then_fail.remove(0));
        }
        Ok(run)
    }
    fn wait(&mut self, run: &RunId, within: Duration) -> Result<Outcome, Error> {
        {
            let mut state = self.state();
            if std::mem::take(&mut state.lose_next_wait) {
                if state.forget {
                    state.runs.clear();
                }
                return Err(Error::Lost("the gateway restarted".into()));
            }
            match state.runs.get(run) {
                None => return Err(Error::UnknownRun(run.clone())),
                Some((_, Some(outcome))) => return Ok(outcome.clone()),
                Some(_) => {}
            }
        }
        std::thread::sleep(within.min(Duration::from_millis(10)));
        Err(Error::TimedOut)
    }
    fn progress(&self, run: &RunId) -> Option<Progress> {
        self.state()
            .runs
            .get(run)
            .map(|(progress, _)| progress.clone())
    }
    fn running(&self) -> Vec<Progress> {
        self.state()
            .runs
            .values()
            .filter(|(_, outcome)| outcome.is_none())
            .map(|(progress, _)| progress.clone())
            .collect()
    }
    fn known(&self, task_id: &str) -> Option<RunId> {
        self.state()
            .runs
            .values()
            .find(|(progress, _)| progress.task_id == task_id)
            .map(|(progress, _)| progress.run.clone())
    }
    fn abort(&mut self, run: &RunId) -> Result<(), Error> {
        let mut state = self.state();
        state.aborted.push(run.clone());
        if state.abort_refused {
            return Err(Error::Refused("the gateway refused the abort".into()));
        }
        if state.abort_lost {
            if let Some((progress, outcome)) = state.runs.get_mut(run) {
                *outcome = Some(Outcome::Aborted {
                    progress: progress.clone(),
                    confirmed: true,
                });
            }
            return Err(Error::Lost("the link broke after the abort".into()));
        }
        if state.abort_ignored {
            return Ok(());
        }
        if let Some(text) = state.answered_at_abort.clone() {
            if let Some((progress, outcome)) = state.runs.get_mut(run) {
                progress.phase = Phase::Done;
                outcome.get_or_insert(Outcome::Answered {
                    text,
                    progress: progress.clone(),
                });
            }
            return Ok(());
        }
        let confirmed = !state.abort_unconfirmed;
        if let Some((progress, outcome)) = state.runs.get_mut(run) {
            *outcome = Some(Outcome::Aborted {
                progress: progress.clone(),
                confirmed,
            });
        }
        Ok(())
    }
    fn reset(&mut self) -> Result<(), Error> {
        let reset_for = {
            let mut state = self.state();
            state.log.push("reset-start".into());
            state.reset_starts.push(Instant::now());
            state.reset_for
        };
        std::thread::sleep(reset_for);
        let mut state = self.state();
        if !state.fail_resets.is_empty() {
            state.log.push("reset-failed".into());
            return Err(state.fail_resets.remove(0));
        }
        state.log.push("reset".into());
        state.resets += 1;
        // A fresh conversation: the gateway's count starts again.
        if !state.size_stays {
            state.gateway_size = None;
        }
        Ok(())
    }
    fn reset_backoff(&mut self) {
        self.state().backoff_resets += 1;
    }
    fn set_backoff_most(&mut self, most: Duration) {
        self.state().backoff_most = Some(most);
    }
}

impl DirectSession for Fake {
    fn skill_start_allowed(&mut self) -> Result<bool, Error> {
        // Hermes has no allow-list: always allowed, as the real session.
        Ok(self.hermes() || self.state().allowlisted)
    }
    fn allow_skill_start(&mut self) -> Result<(), Error> {
        if self.hermes() {
            return Ok(());
        }
        let mut state = self.state();
        state.allow_adds += 1;
        state.allowlisted = true;
        Ok(())
    }
    fn session_size(&mut self) -> Option<crate::harness::SessionSize> {
        let mut state = self.state();
        state.size_reads += 1;
        state
            .gateway_size
            .map(|(tokens, messages)| crate::harness::SessionSize {
                messages,
                bytes: tokens * 4,
            })
    }
    fn rotation_counts(&self) -> Option<(u64, u64)> {
        // Hermes counts its kept session's turns and tokens itself.
        self.hermes().then(|| self.state().counts)
    }
}

/// Each scenario `fn name(engine: Engine)` run as two tests,
/// `name::openclaw` and `name::hermes`.
macro_rules! both_engines {
    ($($name:ident),* $(,)?) => {
        $(
            mod $name {
                #[test]
                fn openclaw() {
                    super::$name(lamp_agent_gateway::Engine::Openclaw);
                }
                #[test]
                fn hermes() {
                    super::$name(lamp_agent_gateway::Engine::Hermes);
                }
            }
        )*
    };
}

both_engines!(
    progress_maps_to_the_ps_and_show_rows,
    ready_at_boot_with_backoff_and_no_wait_for_the_first_ask,
    a_spoken_task_is_handed_over_and_answered,
    how_far_along_mid_run_with_tool_progress,
    a_skill_do_task_runs_through_the_skill_start_fence,
    a_skill_do_task_whose_start_was_never_claimed_fails_closed,
    a_make_goes_through_the_kept_session,
    not_ready_then_ready_tells_getting_ready_once,
    readiness_on_the_bus_follows_not_ready_switch_reset_and_ready,
    never_ready_is_not_sent_as_not_ready,
    lost_then_the_next_task_after_reconnect,
    lost_then_resynced_run_is_still_answered,
    a_cancelled_run_is_aborted,
    near_the_context_limit_the_session_is_reset,
    the_gateways_own_size_near_the_context_limit_resets_the_session,
    a_drop_fails_the_run_and_the_queued_turns_with_the_try_again_words,
    other_engines_keep_the_harness_path,
    a_stuck_run_is_ended_and_the_next_turn_goes_on,
    a_retried_send_adopts_the_run_the_gateway_already_took,
    a_broken_session_is_reset_and_the_turn_tried_again,
    a_refused_session_is_reset_once_then_the_turn_fails,
    gateway_down_then_up,
    a_handed_over_run_reads_working_before_its_first_event,
    a_make_with_no_run_id_still_has_a_task_id,
    the_bus_status_follows_a_direct_run_without_ps,
    a_failed_rotation_reset_sends_nothing_until_a_reset_answers,
    a_busy_send_is_retried_not_reset_as_broken,
    a_rotation_failing_every_time_ends_the_turn_after_its_tries,
    a_broken_sessions_failed_reset_costs_the_turn_no_try,
    a_full_session_is_rotated_while_idle_and_the_next_task_goes_at_once,
    a_session_not_full_is_never_rotated_while_idle,
    a_full_session_is_never_rotated_under_a_run_in_flight,
    a_failed_idle_rotation_is_tried_again_at_a_later_idle_look,
    a_refused_rotation_reset_sends_the_turn_as_before,
    a_refused_idle_rotation_is_not_tried_again,
    an_idle_rotation_is_once_until_a_turn_is_sent,
    a_turn_is_rotated_once_though_the_size_still_reads_full,
    a_person_stops_a_running_turn_and_the_kept_session_stays,
    a_stop_the_engine_never_confirms_is_unconfirmed_after_the_bound,
    a_stop_racing_the_runs_own_end_leaves_one_end,
    a_turn_stopped_before_it_is_handed_over_is_never_sent,
    a_stop_the_gateway_refuses_leaves_a_later_abort_its_engines,
    a_late_confirmation_after_a_stop_that_timed_out_is_the_persons,
    a_stop_its_adapter_only_abandoned_is_unconfirmed,
    a_stop_during_an_unresolved_send_aborts_the_run_it_started,
    a_refused_second_stop_keeps_the_first_stops_abort_the_persons,
    a_stop_during_a_send_the_gateway_refuses_ends_it_without_a_reset,
    a_stop_between_the_pumps_pick_and_its_send_never_sends_it,
    a_stop_while_its_turn_waits_on_a_rotation_drops_it_at_once,
    a_stop_during_the_last_busy_send_is_the_persons,
    a_stop_of_a_maybe_taken_turn_past_the_queued_bound_is_unresolved,
    a_stop_left_unresolved_holds_the_next_turn_and_never_resets_the_session,
    a_stopped_turn_whose_run_already_ended_keeps_that_end,
    a_stop_whose_abort_reply_is_lost_stays_the_persons,
    a_stalled_bus_never_holds_a_turn,
    a_stop_is_said_on_brain_cut,
);

pub(crate) struct Started {
    pub(crate) direct: Arc<Direct>,
    pub(crate) fake: Fake,
    told: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Started {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn started(fake: Fake) -> Started {
    started_with(fake, Duration::from_secs(600), Duration::from_secs(600))
}

fn started_with(fake: Fake, stuck_after: Duration, queued_most: Duration) -> Started {
    started_full(fake, stuck_after, queued_most, IDLE_READY_EVERY)
}

/// Started with the ready, idle gateway looked at every `idle_every`.
fn started_idle(fake: Fake, idle_every: Duration) -> Started {
    started_full(
        fake,
        Duration::from_secs(600),
        Duration::from_secs(600),
        idle_every,
    )
}

fn started_full(
    fake: Fake,
    stuck_after: Duration,
    queued_most: Duration,
    idle_every: Duration,
) -> Started {
    let stop = Arc::new(AtomicBool::new(false));
    let told = Arc::new(Mutex::new(Vec::new()));
    let heard = told.clone();
    let direct = Arc::new(
        Direct::new(Box::new(fake.clone()), stop.clone())
            .with_bounds(
                Duration::from_millis(5),
                Duration::from_millis(5),
                Duration::from_millis(5),
            )
            .with_getting_ready(
                Duration::from_millis(100),
                Box::new(move |why| heard.lock().unwrap().push(why.to_owned())),
            )
            .with_limits(stuck_after, queued_most)
            .with_idle_every(idle_every),
    );
    direct.set_lamp_machine(Box::new(|| Some(MACHINE.to_owned())));
    direct.start().unwrap();
    Started {
        direct,
        fake,
        told,
        stop,
    }
}

fn until(what: &str, done: impl Fn() -> bool) {
    let by = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < by, "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn launch(engine: EngineKind, words: &str) -> Launch {
    Launch {
        name: "lamp-0123456789abcdef0123456789abcdef".into(),
        prompt: words.into(),
        target: Target {
            machine_id: MACHINE.into(),
            project: "/var/lib/lampos-tasks/work".into(),
            engine,
        },
        session: None,
    }
}

/// A spoken launch as the tasks-harness worker makes it: the session's
/// readiness waited for, at most `within`, by `gateway::launch_with`.
/// As runtime.rs's launch job: OpenClaw waits on `gateway::launch_with`'s
/// Gateway wait, any other engine on its own session ([`not_ready_for`]'s
/// `ready_by`), not sent with the same code when not ready in `within`.
fn spoken_within(lamp: &Started, launch: &Launch, within: Duration) -> Option<LaunchOutcome> {
    if lamp.direct.engine != EngineKind::Openclaw {
        if lamp
            .direct
            .ready_by(Instant::now() + within, &|| false)
            .is_err()
        {
            return Some(LaunchOutcome::NotSent {
                code: crate::gateway::NOT_READY.into(),
            });
        }
        return Some(lamp.direct.spoken_launch(launch).unwrap());
    }
    let mut gateway = lamp.direct.gateway(within);
    Some(crate::gateway::launch_with(
        Some(&mut gateway),
        launch,
        || lamp.direct.spoken_launch(launch).unwrap(),
    ))
}

fn joined(outcome: Option<LaunchOutcome>) -> String {
    match outcome {
        Some(LaunchOutcome::Joined { agent_id, .. }) => agent_id,
        other => panic!("not joined: {other:?}"),
    }
}

fn watched(engine: Engine, task: u64, agent: &str) -> Watched {
    Watched {
        task_id: task,
        machine_id: MACHINE.into(),
        agent_id: agent.into(),
        engine: kind(engine).bus_name(),
        accepted_ago_ms: Some(30_000),
        store_id: String::new(),
    }
}

fn skill_run(id: &str, deadline: Duration) -> crate::skill_task::SkillRun {
    crate::skill_task::SkillRun {
        run: id.into(),
        skill: "weather".into(),
        prompt: "Run skill-start".into(),
        folder: "/tmp/skill".into(),
        script: "/tmp/skill/run.py".into(),
        task: "{}".into(),
        env: Vec::new(),
        deadline,
        started: AtomicBool::new(false),
        write: false,
        not_made: AtomicBool::new(false),
        start_in: None,
        env_file: None,
        answer: OnceLock::new(),
        net: false,
        tells: true,
        watch: false,
        cancel: Arc::new(AtomicBool::new(false)),
    }
}

fn grant() -> crate::skill_start::Grant {
    crate::skill_start::Grant {
        script: "/tmp/skill/run.py".into(),
        interpreter: "python3".into(),
        skill: "/tmp/skill".into(),
        run: "/tmp/run".into(),
        socket: String::new(),
        pythonpath: String::new(),
        token: "secret".into(),
        egress: None,
    }
}

fn mid_run(run: RunId) -> Progress {
    let now = SystemTime::now();
    Progress {
        run,
        task_id: "lamp-x".into(),
        phase: Phase::Tool,
        started_at: now,
        updated_at: now,
        tools_done: 2,
        last_tool: Some(ToolStep {
            name: "web_search".into(),
            brief: "cheapest flight Hanoi\nDecember".into(),
            running: true,
        }),
        last_text: Some("Looking at three airlines".into()),
        plan: vec![
            PlanItem {
                text: "search flights".into(),
                done: true,
            },
            PlanItem {
                text: "compare prices".into(),
                done: false,
            },
            PlanItem {
                text: "write the answer".into(),
                done: false,
            },
        ],
    }
}

/// The progress mapping (fail-first): a run mid-tool reads `working`, with
/// the plan's step, the tool and its brief made plain; tools counted; no
/// answer and never idle while it runs; idle with its answer once answered.
fn progress_maps_to_the_ps_and_show_rows(engine: Engine) {
    let progress = mid_run(RunId("run-1".into()));
    let row = listed_of(kind(engine), "a", Some(&progress), None);
    assert_eq!(row.state, "working");
    assert_eq!(
        row.about.as_deref(),
        Some("on step 2 of 3: compare prices; running web_search: cheapest flight Hanoi December")
    );
    assert_eq!(row.agent.as_deref(), Some(kind(engine).argument()));
    assert!(row.last_active_unix_ms.is_some());
    let seen = observation_of("a", Some(&progress), None);
    assert_eq!((seen.state.as_str(), seen.tools), ("working", 2));
    assert!(seen.answer.is_empty());
    assert_eq!(step_of(&progress), Some((3, "web_search".into())));
    // No tool, no plan: the tail of what it wrote, at most 160 characters.
    let mut writing = progress.clone();
    writing.plan.clear();
    writing.last_tool = None;
    writing.phase = Phase::Writing;
    writing.last_text = Some(format!("{}END", "x".repeat(300)));
    let about = listed_of(kind(engine), "a", Some(&writing), None)
        .about
        .unwrap();
    assert_eq!(about.chars().count(), ABOUT_MOST);
    assert!(about.ends_with("END"));
    // Answered: idle with the answer, cut to the store's bound, truncated.
    let long = "y".repeat(MAX_ANSWER_BYTES + 10);
    let end = End::Answered(long);
    let done = observation_of("a", Some(&progress), Some(&end));
    assert_eq!(done.state, "idle");
    assert_eq!(done.answer.len(), MAX_ANSWER_BYTES);
    assert!(done.truncated);
    // An empty answer, a failure and an abort settle, never idle unanswered.
    let empty = End::Answered(" ".into());
    assert_eq!(state_of(false, None, Some(&empty)), "failed");
    assert_eq!(state_of(false, None, Some(&End::Aborted)), "stopped");
    assert_eq!(state_of(true, None, None), "starting");
}

/// The line never carries a file path nor a word the sign matcher reads as
/// the work done (`Sign::Done`), so no unasked turn is started mid-run.
#[test]
fn about_leaves_out_paths_and_done_words() {
    let mut progress = mid_run(RunId("run-1".into()));
    progress.plan.iter_mut().for_each(|item| item.done = true);
    progress.last_tool = Some(ToolStep {
        name: "write".into(),
        brief: "/home/lampos/notes.md finished, done.".into(),
        running: false,
    });
    let line = about(&progress).unwrap();
    assert_eq!(line, "past step 3 of 3; ran write");
    assert!(crate::progress::signs_in(&line).is_empty(), "{line}");
    progress.plan.clear();
    progress.last_tool = None;
    progress.last_text = Some("Implemented it in ~/x.py, all done".into());
    let line = about(&progress).unwrap();
    assert_eq!(line, "it in all");
    assert!(crate::progress::signs_in(&line).is_empty());
}

/// U1: the pump connects at once, with no ask; a gateway not up at boot is
/// looked at again with backoff until ready; the first ask then does not
/// wait.
fn ready_at_boot_with_backoff_and_no_wait_for_the_first_ask(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().not_ready = 3;
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    assert!(lamp.fake.state().readies >= 4);
    // Nothing waited: no getting-ready line.
    assert!(lamp.told.lock().unwrap().is_empty());
    let began = Instant::now();
    joined(spoken_within(
        &lamp,
        &launch(kind(engine), "What's the weather?"),
        crate::gateway::READY_WITHIN,
    ));
    assert!(began.elapsed() < Duration::from_millis(100));
}

/// U2 + U4: a spoken ask handed into the kept session with its header and
/// words; followed by its own agent id; idle with the answer at its end,
/// which is what settles the store's task and fires the unasked news.
fn a_spoken_task_is_handed_over_and_answered(engine: Engine) {
    let lamp = started(Fake::of(engine));
    until("ready", || lamp.direct.is_ready());
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Plan my trip")),
    );
    assert!(crate::harness::agent_id(&agent), "{agent}");
    until("sent", || lamp.fake.state().sent.len() == 1);
    let turn = lamp.fake.state().sent[0].clone();
    assert_eq!(turn.kind, TurnKind::Spoken);
    assert!(
        turn.message
            .starts_with("New task lamp-0123456789abcdef0123456789abcdef:\n")
    );
    assert!(turn.message.ends_with("\nPlan my trip"));
    let seen = lamp.direct.observe(&agent).unwrap();
    assert_ne!(seen.state, "idle");
    assert_eq!(seen.ask.as_deref(), Some("Plan my trip"));
    lamp.fake
        .answer(&lamp.fake.run_of(1), "Hanoi on the 3rd, 120 dollars.");
    until("answered", || {
        lamp.direct.observe(&agent).unwrap().state == "idle"
    });
    let seen = lamp.direct.observe(&agent).unwrap();
    assert_eq!(seen.answer, "Hanoi on the 3rd, 120 dollars.");
    assert!(!seen.truncated);
}

/// The module's mirrors queue held full and never read (a bus that never
/// takes a message), shared by every test in this binary.
fn stalled_mirrors() -> &'static crate::brain_bus::Mirrors {
    crate::brain_bus::test_mirrors(|| {
        let (send, receive) = std::sync::mpsc::sync_channel(crate::brain_bus::QUEUE);
        // Never read: the worker of a bus that never answers.
        std::mem::forget(receive);
        let mirrors = crate::brain_bus::Mirrors::new(send);
        while mirrors.dropped() == 0 {
            mirrors.tell(crate::brain_bus::Mirror::Run(lamp_msgs::TaskRun {
                engine: "hermes".into(),
                agent: "a".into(),
                hop: lamp_msgs::BrainHop::Spoken,
                phase: "tool".into(),
                tool: String::new(),
                running: false,
                tools_done: 0,
                at_unix_ms: 0,
            }));
        }
        mirrors
    })
}

/// #10724 step 5: each approval prompt the fence policy answers is said on
/// `tasks/approvals`, its answer unchanged.
#[test]
fn an_approval_answered_is_said_on_tasks_approvals() {
    use lamp_agent_gateway::hermes::{ApprovalRequest, Decision};
    let mirrors = stalled_mirrors();
    let approvals = || {
        mirrors
            .told
            .lock()
            .unwrap()
            .iter()
            .filter(|told| **told == ("tasks/approvals", Some("hermes".to_string())))
            .count()
    };
    let before = approvals();
    let policy = crate::brain_bus::said_policy(
        EngineKind::Hermes,
        lamp_agent_gateway::hermes::fence_policy("/usr/local/lib/lampos/skill-start".into()),
        Decision::Once,
    );
    let ask = ApprovalRequest {
        request_id: "r1".into(),
        command: "rm -rf /".into(),
        description: String::new(),
        pattern_keys: Vec::new(),
        choices: vec!["once".into(), "deny".into()],
        raw: serde_json::Value::Null,
    };
    assert_eq!(policy(&ask), Decision::Deny);
    assert_eq!(approvals(), before + 1);
}

/// #10724 step 5: the person's stop's abort is said on `brain/cut` with
/// its turn's agent, after the engine took it, and a stalled bus costs the
/// stop nothing.
fn a_stop_is_said_on_brain_cut(engine: Engine) {
    let mirrors = stalled_mirrors();
    let lamp = started(Fake::of(engine));
    let agent = running_turn(&lamp, engine, "Plan my trip");
    let began = Instant::now();
    assert_eq!(
        lamp.direct.stop(&agent, Duration::from_secs(5)),
        Stop::Stopped
    );
    assert!(began.elapsed() < Duration::from_secs(5));
    let told: Vec<&'static str> = mirrors
        .told
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, of)| of.as_deref() == Some(agent.as_str()))
        .map(|(topic, _)| *topic)
        .collect();
    assert_eq!(
        told.iter().filter(|topic| **topic == "brain/cut").count(),
        1,
        "{told:?}"
    );
}

/// #10724 step 3: the turn, its run's step and its end are each copied to
/// the bus mirrors' queue, and a queue held full (a bus that never takes a
/// message, the same as a slow one) costs the turn nothing: it is handed
/// over and answered as ever, each copy dropped, never waited on.
fn a_stalled_bus_never_holds_a_turn(engine: Engine) {
    let mirrors = stalled_mirrors();
    let before = mirrors.dropped();
    let lamp = started(Fake::of(engine));
    until("ready", || lamp.direct.is_ready());
    let began = Instant::now();
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Find a flight")),
    );
    until("sent", || lamp.fake.state().sent.len() == 1);
    let run = lamp.fake.run_of(1);
    lamp.fake.set(&run, |progress| {
        *progress = Progress {
            started_at: progress.started_at,
            ..mid_run(run.clone())
        };
    });
    until("progress", || {
        lamp.direct.listed()[0]
            .about
            .as_deref()
            .is_some_and(|a| a.contains("web_search"))
    });
    lamp.fake.answer(&run, "Hanoi on the 3rd.");
    until("answered", || {
        lamp.direct.observe(&agent).unwrap().state == "idle"
    });
    assert!(began.elapsed() < Duration::from_secs(5));
    // This turn's own copies (other tests share the queue): its turn, its
    // run's step and its reply, each tried and dropped.
    assert!(
        mirrors.dropped() >= before + 3,
        "{} after {before}",
        mirrors.dropped()
    );
    let told: Vec<&'static str> = mirrors
        .told
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, of)| of.as_deref() == Some(agent.as_str()))
        .map(|(topic, _)| *topic)
        .collect();
    assert_eq!(told.first(), Some(&"brain/turn"), "{told:?}");
    assert!(told.contains(&"tasks/run"), "{told:?}");
    assert_eq!(told.last(), Some(&"brain/reply"), "{told:?}");
    assert_eq!(
        told.iter().filter(|topic| **topic == "brain/reply").count(),
        1
    );
}

/// U3: "how is it going?" mid-run: the tracker (`get_progress`), the work
/// record (`work`/`work_list`) and "tasks now" read from the run's own
/// progress at once: working, the plan's step and the tool, tools and step
/// counted, elapsed time; never done while it runs.
fn how_far_along_mid_run_with_tool_progress(engine: Engine) {
    let lamp = started(Fake::of(engine));
    until("ready", || lamp.direct.is_ready());
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Find a flight")),
    );
    until("sent", || lamp.fake.state().sent.len() == 1);
    let run = lamp.fake.run_of(1);
    lamp.fake.set(&run, |progress| {
        let mid = mid_run(run.clone());
        *progress = Progress {
            started_at: progress.started_at,
            ..mid
        };
    });
    until("progress", || {
        lamp.direct.listed()[0]
            .about
            .as_deref()
            .is_some_and(|a| a.contains("web_search"))
    });
    let task = 9_101;
    let watch = [watched(engine, task, &agent)];
    let mut tracker = crate::progress::Tracker::started(1);
    tracker.watching(&watch);
    lamp.direct.refresh(Some(&mut tracker), &watch);
    let words = tracker.words(task).unwrap();
    assert_eq!(words["state"], "working");
    assert!(
        words["about"]
            .as_str()
            .unwrap()
            .starts_with("on step 2 of 3: compare prices; running web_search")
    );
    // The work record, as `work` answers it.
    let work = crate::works::TaskWork {
        task_id: task,
        engine: kind(engine),
        words: "Find a flight".into(),
        state: None,
        tools: lamp.direct.observe(&agent).unwrap().tools,
        answer: None,
        session: Some((MACHINE.into(), agent.clone())),
        started_ago_ms: Some(30_000),
        ended_ago_ms: None,
        reason: None,
    };
    // As `works_refresh`: the records brought up to date, then the steps.
    crate::works::with(|board| {
        board.tasks(
            &[work],
            |id| crate::works::line_of(Some(&tracker), id),
            crate::works::unix_ms(),
        );
    });
    lamp.direct.record_steps(&watch);
    let record =
        crate::works::with(|board| board.get(&task.to_string(), crate::works::unix_ms())).unwrap();
    assert_eq!(record["state"], "working");
    assert_eq!(record["done"], false);
    assert_eq!(record["tools"], 2);
    assert_eq!(record["step"]["n"], 3);
    assert_eq!(record["step"]["tool"], "web_search");
    assert!(record["elapsed_s"].as_u64().unwrap() >= 30);
    assert!(record["answer"].is_null());
    // "Tasks now" takes the same line.
    let line = tracker.line(task).unwrap();
    assert_eq!(
        crate::now::step(line.about.unwrap(), ABOUT_MOST).as_deref(),
        Some("on step 2 of 3: compare prices; running web_search: cheapest flight Hanoi December")
    );
}

/// U5: a skill's `do.task`: the fence's allow-list put back over the
/// session first; the run handed over; its answer kept only once the
/// launcher claimed the start and the fence said the script started.
fn a_skill_do_task_runs_through_the_skill_start_fence(engine: Engine) {
    let fake = Fake::of(engine);
    let starts = crate::skill_start::Starts::default();
    let claims = starts.clone();
    fake.state().on_send = Some(Box::new(move |turn| {
        if turn.task_id == "run-fenced" {
            claims.claim("run-fenced").unwrap();
            claims.started_for_tests("run-fenced");
        }
    }));
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let answerer = lamp.fake.clone();
    std::thread::spawn(move || {
        until("sent", || answerer.state().sent.len() == 1);
        answerer.answer(&answerer.run_of(1), "It is 24 degrees.");
    });
    let run = skill_run("run-fenced", Duration::from_secs(5));
    let live = starts.open("run-fenced", grant()).unwrap();
    let began = Instant::now();
    let ended = skill_turn(
        &lamp.direct,
        &run,
        Some(&live),
        Path::new("/nonexistent"),
        "Run skill-start run-fenced",
        false,
        began,
        began + run.deadline,
        &|| false,
    );
    assert_eq!(ended, Ok(0));
    assert_eq!(
        run.answer.get().map(String::as_str),
        Some("It is 24 degrees.")
    );
    assert!(run.started.load(Ordering::Acquire));
    let state = lamp.fake.state();
    // OpenClaw's allow-list put back; Hermes has none to put back.
    let adds = u32::from(engine == Engine::Openclaw);
    assert_eq!(state.allow_adds, adds);
    assert_eq!(state.sent[0].kind, TurnKind::SkillTask);
}

/// A skill's `do.task` right after a Gateway start (PR review P3): the
/// launcher's allow-list add still in flight (`gateway::Adds`) is waited
/// for, and the run is handed over only once it landed.
#[test]
fn an_openclaw_skill_turn_waits_for_the_allowlist_add_in_flight() {
    let fake = Fake::of(Engine::Openclaw);
    let starts = crate::skill_start::Starts::default();
    let claims = starts.clone();
    let landed = crate::gateway::hold_add_for_tests(Duration::from_millis(800));
    let sent_after_landed = Arc::new(Mutex::new(None));
    let seen = sent_after_landed.clone();
    let at_send = landed.clone();
    fake.state().on_send = Some(Box::new(move |turn| {
        if turn.task_id == "run-after-add" {
            seen.lock()
                .unwrap()
                .get_or_insert(at_send.load(Ordering::Acquire));
            claims.claim("run-after-add").unwrap();
            claims.started_for_tests("run-after-add");
        }
    }));
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let answerer = lamp.fake.clone();
    std::thread::spawn(move || {
        until("sent", || answerer.state().sent.len() == 1);
        answerer.answer(&answerer.run_of(1), "It is 24 degrees.");
    });
    let run = skill_run("run-after-add", Duration::from_secs(5));
    let live = starts.open("run-after-add", grant()).unwrap();
    let began = Instant::now();
    let ended = skill_turn(
        &lamp.direct,
        &run,
        Some(&live),
        Path::new("/nonexistent"),
        "Run skill-start run-after-add",
        false,
        began,
        began + run.deadline,
        &|| false,
    );
    assert_eq!(ended, Ok(0));
    assert_eq!(
        *sent_after_landed.lock().unwrap(),
        Some(true),
        "handed over before the allow-list add landed"
    );
}

/// The fence fails closed: an agent that answered without claiming the
/// start never ran the skill's script, so no answer is kept.
fn a_skill_do_task_whose_start_was_never_claimed_fails_closed(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().allowlisted = true;
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let answerer = lamp.fake.clone();
    std::thread::spawn(move || {
        until("sent", || answerer.state().sent.len() == 1);
        answerer.answer(&answerer.run_of(1), "Done!");
    });
    let starts = crate::skill_start::Starts::default();
    let run = skill_run("run-unclaimed", Duration::from_secs(5));
    let live = starts.open("run-unclaimed", grant()).unwrap();
    let began = Instant::now();
    let ended = skill_turn(
        &lamp.direct,
        &run,
        Some(&live),
        Path::new("/nonexistent"),
        "Run skill-start run-unclaimed",
        false,
        began,
        began + run.deadline,
        &|| false,
    );
    assert_eq!(ended, Err(crate::gateway::NEVER_STARTED.to_owned()));
    assert!(run.answer.get().is_none());
    assert_eq!(lamp.fake.state().allow_adds, 0);
}

/// U5: a make goes through the kept session as a make turn, no allow-list asked,
/// and its answer is the make folder's `answer.md`.
fn a_make_goes_through_the_kept_session(engine: Engine) {
    let folder = tempfile::tempdir().unwrap();
    let answer = folder.path().join(crate::skill_make::ANSWER_FILE);
    let fake = Fake::of(engine);
    fake.state().on_send = Some(Box::new(move |turn| {
        if turn.kind == TurnKind::Make {
            std::fs::write(&answer, "I made the plant-watering skill.").unwrap();
        }
    }));
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let answerer = lamp.fake.clone();
    std::thread::spawn(move || {
        until("sent", || answerer.state().sent.len() == 1);
        answerer.answer(&answerer.run_of(1), "see answer.md");
    });
    let run = skill_run("make-1", Duration::from_secs(5));
    let began = Instant::now();
    let ended = skill_turn(
        &lamp.direct,
        &run,
        None,
        folder.path(),
        "Make a skill that waters the plant",
        true,
        began,
        began + run.deadline,
        &|| false,
    );
    assert_eq!(ended, Ok(0));
    assert_eq!(
        run.answer.get().map(String::as_str),
        Some("I made the plant-watering skill.")
    );
    let state = lamp.fake.state();
    assert_eq!(state.sent[0].kind, TurnKind::Make);
    assert_eq!(state.allow_adds, 0);
}

/// The gateway not ready: past the bound the getting-ready hook is told
/// once; once ready, the waiting task goes over.
fn not_ready_then_ready_tells_getting_ready_once(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().not_ready = 1_000;
    let lamp = started(fake);
    let gate = lamp.fake.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        gate.state().not_ready = 0;
    });
    let agent = joined(spoken_within(
        &lamp,
        &launch(kind(engine), "Hello"),
        crate::gateway::READY_WITHIN,
    ));
    assert!(lamp.direct.observe(&agent).is_some());
    let told = lamp.told.lock().unwrap().clone();
    assert_eq!(
        told,
        vec![Error::NotReady("the gateway is starting".into()).to_string()]
    );
    until("sent", || lamp.fake.state().sent.len() == 1);
}

/// #10724 step 1: `tasks/engines`' readiness of a session, as codes and
/// times, never the gateway's words: not ready with its code and since
/// when, ready with neither, not ready again through an agent switch and
/// a reset of the kept session.
fn readiness_on_the_bus_follows_not_ready_switch_reset_and_ready(engine: Engine) {
    use lamp_msgs::EngineNotReady;
    let fake = Fake::of(engine);
    fake.state().not_ready = u32::MAX;
    let lamp = started(fake);
    let name = kind(engine).bus_name();
    until("not ready read", || {
        lamp.direct.readiness().why == Some(EngineNotReady::NotReady)
    });
    let down = lamp.direct.readiness();
    assert_eq!((down.engine.as_str(), down.ready), (name.as_str(), false));
    let since = down.since_unix_ms.expect("since when");
    // The same stretch says the same time: nothing to publish again.
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(lamp.direct.readiness().since_unix_ms, Some(since));
    lamp.fake.state().not_ready = 0;
    until("ready", || lamp.direct.readiness().ready);
    let up = lamp.direct.readiness();
    assert_eq!((up.why, up.since_unix_ms), (None, None));
    // A reset of the kept session running: not ready, `resetting`.
    let at = Instant::now();
    lamp.direct.lock().resetting_since = Some(at);
    let resetting = lamp.direct.readiness();
    assert!(!resetting.ready);
    assert_eq!(resetting.why, Some(EngineNotReady::Resetting));
    assert_eq!(resetting.since_unix_ms, wall_ms(at));
    lamp.direct.lock().resetting_since = None;
    // An agent switch to it: not ready from the switch's start until its
    // gateway answers again.
    lamp.fake.state().not_ready = u32::MAX;
    lamp.direct.look_again_for_switch();
    let switching = lamp.direct.readiness();
    assert!(!switching.ready);
    assert_eq!(switching.why, Some(EngineNotReady::NotReady));
    assert!(switching.since_unix_ms.is_some());
    lamp.fake.state().not_ready = 0;
    until("ready after the switch", || lamp.direct.readiness().ready);
    let json = serde_json::to_string(&lamp.direct.readiness()).unwrap();
    assert_eq!(json, format!(r#"{{"engine":"{name}","ready":true}}"#));
}

/// Each gateway error is a code from the fixed list, never its words.
#[test]
fn a_gateway_error_is_a_code_never_its_words() {
    use lamp_msgs::EngineNotReady as Why;
    for (error, code) in [
        (
            Error::NotReady("the gateway is starting".into()),
            Why::NotReady,
        ),
        (Error::Refused("bad token for Leo".into()), Why::Refused),
        (Error::Lost("reset by peer".into()), Why::Lost),
        (Error::TimedOut, Why::TimedOut),
        (Error::Busy("sessions.reset".into()), Why::Busy),
        (Error::Unsupported("abort"), Why::Other),
    ] {
        assert_eq!(not_ready_code(&error), code, "{error}");
    }
}

/// Never ready within the spoken bound: not sent, `openclaw_gateway_not_ready`,
/// which task news tells as "still getting ready".
fn never_ready_is_not_sent_as_not_ready(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().not_ready = u32::MAX;
    let lamp = started(fake);
    let outcome = spoken_within(
        &lamp,
        &launch(kind(engine), "Hello"),
        Duration::from_millis(300),
    );
    assert_eq!(
        outcome.unwrap(),
        LaunchOutcome::NotSent {
            code: crate::gateway::NOT_READY.into()
        }
    );
    assert_eq!(lamp.told.lock().unwrap().len(), 1);
    assert!(lamp.fake.state().sent.is_empty());
}

/// Lost mid-run: the session reconnects; a run the restart lost ends
/// failed (told as failed, never waited on for ever), and the next task
/// goes over and is answered.
fn lost_then_the_next_task_after_reconnect(engine: Engine) {
    let lamp = started(Fake::of(engine));
    until("ready", || lamp.direct.is_ready());
    let first = joined(lamp.direct.spoken_launch(&launch(kind(engine), "First")));
    until("sent", || lamp.fake.state().sent.len() == 1);
    {
        let mut state = lamp.fake.state();
        state.lose_next_wait = true;
        state.forget = true;
        state.not_ready = 2;
    }
    until("first failed", || {
        lamp.direct.observe(&first).unwrap().state == "failed"
    });
    let second = joined(lamp.direct.spoken_launch(&launch(kind(engine), "Second")));
    until("second sent", || lamp.fake.state().sent.len() == 2);
    lamp.fake.answer(&lamp.fake.run_of(2), "Second done.");
    until("second answered", || {
        lamp.direct.observe(&second).unwrap().answer == "Second done."
    });
}

/// A run lost with the connection but kept by the gateway (resynced after
/// the reconnect) is answered as it would have been.
fn lost_then_resynced_run_is_still_answered(engine: Engine) {
    let lamp = started(Fake::of(engine));
    until("ready", || lamp.direct.is_ready());
    let agent = joined(lamp.direct.spoken_launch(&launch(kind(engine), "Long one")));
    until("sent", || lamp.fake.state().sent.len() == 1);
    lamp.fake.state().lose_next_wait = true;
    until("lost seen", || !lamp.fake.state().lose_next_wait);
    lamp.fake.answer(&lamp.fake.run_of(1), "Done after all.");
    until("answered", || {
        lamp.direct.observe(&agent).unwrap().answer == "Done after all."
    });
    assert_eq!(lamp.fake.state().sent.len(), 1);
}

/// A cancelled skill run is aborted on the gateway.
fn a_cancelled_run_is_aborted(engine: Engine) {
    let lamp = started(Fake::of(engine));
    until("ready", || lamp.direct.is_ready());
    let run = skill_run("make-2", Duration::from_millis(300));
    let began = Instant::now();
    // Cancelled at its deadline, once handed over: on a loaded runner the
    // pump may not have sent it in 300 ms, and a turn never sent has no
    // run to abort (`a_cancelled_run_is_aborted::openclaw`, #8996's full
    // suite). The abort may come from the hand-over's own end, after the
    // cancel: waited for.
    let ended = skill_turn(
        &lamp.direct,
        &run,
        None,
        Path::new("/nonexistent"),
        "Make something slow",
        true,
        began,
        began + Duration::from_secs(60),
        &|| began.elapsed() >= run.deadline && !lamp.fake.state().sent.is_empty(),
    );
    assert!(ended.unwrap_err().contains("deadline"));
    until("aborted", || !lamp.fake.state().aborted.is_empty());
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(lamp.fake.state().aborted, vec![lamp.fake.run_of(1)]);
}

/// Context hygiene: past the one session's bound, a fresh conversation
/// (`reset()`) before the next turn.
fn near_the_context_limit_the_session_is_reset(engine: Engine) {
    let lamp = started(Fake::of(engine));
    until("ready", || lamp.direct.is_ready());
    let big = "w".repeat(usize::try_from(crate::one_session::TASK_FRESH_TOKENS * 4).unwrap());
    let first = joined(lamp.direct.spoken_launch(&launch(kind(engine), &big)));
    until("sent", || lamp.fake.state().sent.len() == 1);
    lamp.fake.answer(&lamp.fake.run_of(1), "ok");
    until("answered", || {
        lamp.direct.observe(&first).unwrap().state == "idle"
    });
    assert_eq!(lamp.fake.state().resets, 0);
    joined(lamp.direct.spoken_launch(&launch(kind(engine), "Next")));
    until("second sent", || lamp.fake.state().sent.len() == 2);
    assert_eq!(lamp.fake.state().resets, 1);
    assert_eq!(lamp.direct.resets(), 1);
}

/// ee17: the gateway's own count of the kept session, read before the
/// turn, past the one session's bound for a task (85% of the 128k context,
/// under the old 150k) or past its 150 messages: a fresh conversation
/// before the next turn. Below both: none.
fn the_gateways_own_size_near_the_context_limit_resets_the_session(engine: Engine) {
    for (size, resets) in [((110_000, 10), 1), ((1_000, 151), 1), ((100_000, 150), 0)] {
        let fake = Fake::of(engine);
        fake.state().gateway_size = Some(size);
        let lamp = started(fake);
        until("ready", || lamp.direct.is_ready());
        joined(lamp.direct.spoken_launch(&launch(kind(engine), "Next")));
        until("sent", || lamp.fake.state().sent.len() == 1);
        assert_eq!(lamp.fake.state().resets, resets, "{size:?}");
        assert!(lamp.fake.state().size_reads >= 1, "read before the send");
    }
}

/// The owner's call (2026-11-23): a drop under the run (the client's
/// `DROPPED`) fails it at once with the person's "try again" words, as its
/// observation's last words for the voice's news, and the turn queued
/// behind it ends the same, never handed over.
fn a_drop_fails_the_run_and_the_queued_turns_with_the_try_again_words(engine: Engine) {
    let dropped = lamp_agent_gateway::DROPPED;
    let lamp = started(Fake::of(engine));
    until("ready", || lamp.direct.is_ready());
    let first = joined(lamp.direct.spoken_launch(&launch(kind(engine), "First")));
    until("sent", || lamp.fake.state().sent.len() == 1);
    let second = joined(lamp.direct.spoken_launch(&launch(kind(engine), "Second")));
    {
        let mut state = lamp.fake.state();
        let (progress, outcome) = state.runs.get_mut(&RunId("run-1".into())).unwrap();
        progress.phase = Phase::Failed {
            why: dropped.into(),
        };
        *outcome = Some(Outcome::Failed {
            why: dropped.into(),
            progress: progress.clone(),
        });
    }
    // The run's end itself, never its `failed` state: the run's phase can
    // read failed (the gateway's last event) before the pump sets its end
    // and its words.
    until("ended", || lamp.direct.ended(&first));
    let seen = lamp.direct.observe(&first).unwrap();
    assert_eq!(seen.state, "failed");
    assert_eq!(seen.answer, dropped);
    let queued = lamp.direct.observe(&second).unwrap();
    assert_eq!(
        (queued.state.as_str(), queued.answer.as_str()),
        ("failed", dropped)
    );
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(lamp.fake.state().sent.len(), 1, "never handed over");
}

/// The other engine, a named session or another machine is not this
/// session's path; and the crate's tests set no lamp session, so every
/// seam leaves the Harness path untouched.
fn other_engines_keep_the_harness_path(engine: Engine) {
    // The crate's tests never set the lamp's: every seam is skipped.
    assert!(LAMP.get().is_none());
    assert!(HERMES_LAMP.get().is_none());
    assert!(lamps().is_empty());
    assert!(!takes_runs(EngineKind::Openclaw, true));
    assert!(!takes_runs(EngineKind::Hermes, false));
    assert!(lamp_owns("0b5b8c1e-5d8a-4c3e-9f1a-2b3c4d5e6f70").is_none());
    let lamp = started(Fake::of(engine));
    assert_eq!(lamp.direct.engine(), kind(engine));
    let other = match engine {
        Engine::Openclaw => EngineKind::Hermes,
        _ => EngineKind::Openclaw,
    };
    assert!(lamp.direct.spoken_launch(&launch(other, "Hello")).is_none());
    assert!(
        lamp.direct
            .spoken_launch(&launch(EngineKind::Codex, "Hello"))
            .is_none()
    );
    let mut named = launch(kind(engine), "Hello");
    named.session = Some("docs".into());
    assert!(lamp.direct.spoken_launch(&named).is_none());
    let mut elsewhere = launch(kind(engine), "Hello");
    elsewhere.target.machine_id = "0123456789abcdef0123456789abcdef".into();
    assert!(lamp.direct.spoken_launch(&elsewhere).is_none());
    assert!(lamp.fake.state().sent.is_empty());
}

/// A run with no event past the stuck bound is checked, aborted and ended
/// failed with a short reason; the next turn goes on and is answered.
fn a_stuck_run_is_ended_and_the_next_turn_goes_on(engine: Engine) {
    let lamp = started_with(
        Fake::of(engine),
        Duration::from_millis(150),
        Duration::from_secs(600),
    );
    until("ready", || lamp.direct.is_ready());
    let stuck = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Stuck one")),
    );
    let next = joined(lamp.direct.spoken_launch(&launch(kind(engine), "Next one")));
    // One at a time: the second waits, and says so.
    until("first sent", || lamp.fake.state().sent.len() == 1);
    let waiting = lamp
        .direct
        .listed()
        .into_iter()
        .find(|row| row.agent_id == next)
        .unwrap();
    assert_eq!(waiting.about.as_deref(), Some(QUEUED_ABOUT));
    assert_eq!(waiting.state, "starting");
    until("stuck ended", || {
        lamp.direct.observe(&stuck).unwrap().state == "failed"
    });
    assert_eq!(lamp.fake.state().aborted, vec![lamp.fake.run_of(1)]);
    until("next sent", || lamp.fake.state().sent.len() == 2);
    lamp.fake.answer(&lamp.fake.run_of(2), "Next answered.");
    until("next answered", || {
        lamp.direct.observe(&next).unwrap().answer == "Next answered."
    });
}

/// A send the gateway took but whose reply timed out: the retried turn
/// adopts the run the gateway already has for it (by its task id), never
/// sends it twice; one run, answered once.
fn a_retried_send_adopts_the_run_the_gateway_already_took(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().taken_then_fail = vec![Error::TimedOut];
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let agent = joined(lamp.direct.spoken_launch(&launch(kind(engine), "Hello")));
    until("taken", || lamp.fake.state().sent.len() == 1);
    until("adopted", || {
        lamp.direct
            .lock()
            .find(&agent)
            .is_some_and(|run| run.run.is_some())
    });
    std::thread::sleep(Duration::from_millis(100));
    lamp.fake.answer(&lamp.fake.run_of(1), "Hi.");
    until("answered", || {
        lamp.direct.observe(&agent).unwrap().answer == "Hi."
    });
    let state = lamp.fake.state();
    assert_eq!(state.sent.len(), 1, "never sent twice");
    assert_eq!(state.runs.len(), 1, "one run");
}

/// Two sends failed in a row make the session broken: a fresh session,
/// and the waiting turn tried once more, answered.
fn a_broken_session_is_reset_and_the_turn_tried_again(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().fail_sends = vec![Error::TimedOut, Error::TimedOut];
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let agent = joined(lamp.direct.spoken_launch(&launch(kind(engine), "Hello")));
    until("sent", || lamp.fake.state().sent.len() == 1);
    assert_eq!(lamp.fake.state().resets, 1);
    lamp.fake.answer(&lamp.fake.run_of(1), "Hi.");
    until("answered", || {
        lamp.direct.observe(&agent).unwrap().answer == "Hi."
    });
}

/// A refused session is reset at once; refused again, the turn fails.
fn a_refused_session_is_reset_once_then_the_turn_fails(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().fail_sends = vec![
        Error::Refused("scope".into()),
        Error::Refused("scope".into()),
    ];
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let agent = joined(lamp.direct.spoken_launch(&launch(kind(engine), "Hello")));
    until("failed", || {
        lamp.direct.observe(&agent).unwrap().state == "failed"
    });
    assert_eq!(lamp.fake.state().resets, 1);
    assert!(lamp.fake.state().sent.is_empty());
}

/// The gateway down after it was ready: the queued turn waits, getting
/// ready is said once, and past the queued bound it ends not ready; once
/// the gateway is up again the next task goes over and is answered.
fn gateway_down_then_up(engine: Engine) {
    let lamp = started_with(
        Fake::of(engine),
        Duration::from_secs(600),
        Duration::from_millis(400),
    );
    until("ready", || lamp.direct.is_ready());
    lamp.fake.state().not_ready = u32::MAX;
    let first = joined(lamp.direct.spoken_launch(&launch(kind(engine), "First")));
    until("first ended", || {
        lamp.direct.observe(&first).unwrap().state == "failed"
    });
    assert_eq!(lamp.told.lock().unwrap().len(), 1);
    assert!(lamp.fake.state().sent.is_empty());
    lamp.fake.state().not_ready = 0;
    until("ready again", || lamp.direct.is_ready());
    let second = joined(lamp.direct.spoken_launch(&launch(kind(engine), "Second")));
    until("second sent", || lamp.fake.state().sent.len() == 1);
    lamp.fake.answer(&lamp.fake.run_of(1), "Up again.");
    until("second answered", || {
        lamp.direct.observe(&second).unwrap().answer == "Up again."
    });
    assert_eq!(lamp.told.lock().unwrap().len(), 1);
}

/// A spoken turn handed over and at work on `lamp`: its agent id.
fn running_turn(lamp: &Started, engine: Engine, words: &str) -> String {
    until("ready", || lamp.direct.is_ready());
    let before = lamp.fake.state().sent.len();
    let agent = joined(lamp.direct.spoken_launch(&launch(kind(engine), words)));
    until("sent", || lamp.fake.state().sent.len() == before + 1);
    until("handed over", || {
        lamp.direct.observe(&agent).unwrap().state == "working"
    });
    agent
}

/// The person's "stop that task" (the tasks part's `stop`): the running
/// turn aborted on its gateway, confirmed, and ended `stopped` with
/// [`STOPPED_BY_PERSON`] as its last words; the kept session is never reset
/// for it, and the next turn goes into the same one. A late answer from
/// the gateway changes nothing: one end.
fn a_person_stops_a_running_turn_and_the_kept_session_stays(engine: Engine) {
    let lamp = started(Fake::of(engine));
    let agent = running_turn(&lamp, engine, "Plan my trip");
    let said = lamp.direct.stop(&agent, Duration::from_secs(5));
    assert_eq!(said, Stop::Stopped);
    assert_eq!(said.word(), "stopped");
    assert_eq!(lamp.fake.state().aborted, vec![lamp.fake.run_of(1)]);
    let seen = lamp.direct.observe(&agent).unwrap();
    assert_eq!(seen.state, "stopped");
    assert_eq!(seen.answer, STOPPED_BY_PERSON);
    let row = lamp.direct.listed();
    assert_eq!(row[0].state, "stopped");
    // Never a fresh conversation for a stop.
    assert_eq!(lamp.fake.state().resets, 0);
    assert_eq!(lamp.direct.resets(), 0);
    // A late answer is not a second end.
    lamp.fake.answer(&lamp.fake.run_of(1), "Too late.");
    std::thread::sleep(Duration::from_millis(50));
    let seen = lamp.direct.observe(&agent).unwrap();
    assert_eq!(
        (seen.state.as_str(), seen.answer.as_str()),
        ("stopped", STOPPED_BY_PERSON)
    );
    // Stopped again: it has ended.
    assert_eq!(
        lamp.direct.stop(&agent, Duration::from_secs(1)),
        Stop::NotRunning
    );
    assert_eq!(
        lamp.direct.stop("not-a-turn", Duration::from_secs(1)),
        Stop::NotRunning
    );
    // The next turn goes into the same kept session.
    let next = running_turn(&lamp, engine, "And the hotel");
    lamp.fake.answer(&lamp.fake.run_of(2), "The Metropole.");
    until("answered", || {
        lamp.direct.observe(&next).unwrap().state == "idle"
    });
    assert_eq!(lamp.fake.state().resets, 0);
}

/// The gateway takes the abort but never ends the run: `unconfirmed` once
/// the bound passes, never sooner, and the turn is not marked stopped; it
/// goes on to whatever its engine says (here, its answer).
fn a_stop_the_engine_never_confirms_is_unconfirmed_after_the_bound(engine: Engine) {
    let lamp = started(Fake::of(engine));
    let agent = running_turn(&lamp, engine, "Plan my trip");
    lamp.fake.state().abort_ignored = true;
    let began = Instant::now();
    let said = lamp.direct.stop(&agent, Duration::from_millis(300));
    let took = began.elapsed();
    assert_eq!(said, Stop::Unconfirmed);
    assert!(took >= Duration::from_millis(300), "{took:?}");
    assert!(took < Duration::from_secs(3), "{took:?}");
    // The abort is on a thread of its own, which may take the session only
    // after the caller's bound (the pump holds it in a wait slice): waited
    // for on its own, apart from the caller's bound (CI, #8996).
    until("aborted once", || lamp.fake.state().aborted.len() == 1);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(lamp.fake.state().aborted.len(), 1);
    assert_eq!(lamp.direct.observe(&agent).unwrap().state, "working");
    lamp.fake.answer(&lamp.fake.run_of(1), "Hanoi on the 3rd.");
    until("answered", || {
        lamp.direct.observe(&agent).unwrap().state == "idle"
    });
    assert_eq!(
        lamp.direct.observe(&agent).unwrap().answer,
        "Hanoi on the 3rd."
    );
}

/// The gateway refuses the abort: `unconfirmed` at once (well before the
/// bound), and the turn is no longer the person's to stop. A later abort
/// of its own (a stuck run, a cancel) ends it `Aborted`, never as the
/// person's stop: its end is told as any other.
fn a_stop_the_gateway_refuses_leaves_a_later_abort_its_engines(engine: Engine) {
    let lamp = started(Fake::of(engine));
    let agent = running_turn(&lamp, engine, "Plan my trip");
    lamp.fake.state().abort_refused = true;
    let began = Instant::now();
    let said = lamp.direct.stop(&agent, Duration::from_secs(5));
    assert_eq!(said, Stop::Unconfirmed);
    assert!(
        began.elapsed() < Duration::from_secs(3),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(lamp.fake.state().aborted.len(), 1);
    assert!(
        !lamp.direct.lock().find(&agent).unwrap().stop_asked,
        "a refused stop is no longer asked"
    );
    // The run then ends aborted on its own.
    {
        let mut state = lamp.fake.state();
        let (progress, outcome) = state.runs.get_mut(&lamp.fake.run_of(1)).unwrap();
        *outcome = Some(Outcome::Aborted {
            progress: progress.clone(),
            confirmed: true,
        });
    }
    until("aborted", || {
        lamp.direct.observe(&agent).unwrap().state == "stopped"
    });
    assert_eq!(
        lamp.direct.lock().find(&agent).unwrap().end,
        Some(End::Aborted)
    );
    assert_ne!(
        lamp.direct.observe(&agent).unwrap().answer,
        STOPPED_BY_PERSON
    );
}

/// The Reviewer-lead's P3 2 on #8996: two stops of one turn at once, the
/// first's wait shorter. Its timeout never clears the abort's mark, so the
/// engine's confirmation that lands while the second still waits ends the
/// turn the person's (`Stopped`, [`STOPPED_BY_PERSON`]), never `Aborted`;
/// and so does one that lands after every wait gave up.
fn a_late_confirmation_after_a_stop_that_timed_out_is_the_persons(engine: Engine) {
    let confirm = |lamp: &Started| {
        let mut state = lamp.fake.state();
        let (progress, outcome) = state.runs.get_mut(&lamp.fake.run_of(1)).unwrap();
        *outcome = Some(Outcome::Aborted {
            progress: progress.clone(),
            confirmed: true,
        });
    };
    let lamp = started(Fake::of(engine));
    let agent = running_turn(&lamp, engine, "Plan my trip");
    lamp.fake.state().abort_ignored = true;
    let second = {
        let (direct, agent) = (lamp.direct.clone(), agent.clone());
        std::thread::spawn(move || direct.stop(&agent, Duration::from_secs(5)))
    };
    assert_eq!(
        lamp.direct.stop(&agent, Duration::from_millis(200)),
        Stop::Unconfirmed
    );
    confirm(&lamp);
    assert_eq!(second.join().unwrap(), Stop::Stopped);
    assert_eq!(
        lamp.direct.lock().find(&agent).unwrap().end,
        Some(End::Stopped)
    );
    assert_eq!(
        lamp.direct.observe(&agent).unwrap().answer,
        STOPPED_BY_PERSON
    );

    // One stop, its wait over, then the confirmation.
    let lamp = started(Fake::of(engine));
    let agent = running_turn(&lamp, engine, "Plan my trip");
    lamp.fake.state().abort_ignored = true;
    assert_eq!(
        lamp.direct.stop(&agent, Duration::from_millis(200)),
        Stop::Unconfirmed
    );
    confirm(&lamp);
    until("stopped", || lamp.direct.stopped_by_person(&agent));
    assert_eq!(
        lamp.direct.observe(&agent).unwrap().answer,
        STOPPED_BY_PERSON
    );
}

/// The Reviewer's P2 2 on #8996: the adapter ends the run here with no end
/// from its engine (Hermes's settle passed while its server still said
/// `stopping`: `Outcome::Aborted { confirmed: false }`). Never the
/// person's confirmed stop: `unconfirmed`, the turn ended `Aborted`
/// (`stopped`, no [`STOPPED_BY_PERSON`]), so its news is told as any
/// stopped task's.
fn a_stop_its_adapter_only_abandoned_is_unconfirmed(engine: Engine) {
    let lamp = started(Fake::of(engine));
    let agent = running_turn(&lamp, engine, "Plan my trip");
    lamp.fake.state().abort_unconfirmed = true;
    let began = Instant::now();
    assert_eq!(
        lamp.direct.stop(&agent, Duration::from_secs(5)),
        Stop::Unconfirmed
    );
    assert!(began.elapsed() < Duration::from_secs(3));
    assert_eq!(lamp.fake.aborted(), vec![lamp.fake.run_of(1)]);
    assert_eq!(
        lamp.direct.lock().find(&agent).unwrap().end,
        Some(End::Aborted)
    );
    assert!(!lamp.direct.stopped_by_person(&agent));
    let seen = lamp.direct.observe(&agent).unwrap();
    assert_eq!(seen.state, "stopped");
    assert_ne!(seen.answer, STOPPED_BY_PERSON);
}

/// A gate a fake `send` waits behind: [`Gate::hook`] tells it entered,
/// then holds the send until [`Gate::open`].
#[derive(Clone, Default)]
struct Gate(Arc<(Mutex<(bool, bool)>, Condvar)>);

impl Gate {
    fn hook(&self) -> OnSend {
        let gate = self.clone();
        Box::new(move |_| gate.hold())
    }
    /// Tells it entered, then waits for [`Gate::open`].
    fn hold(&self) {
        let (lock, changed) = &*self.0;
        let mut state = lock.lock().unwrap();
        state.0 = true;
        changed.notify_all();
        while !state.1 {
            state = changed.wait(state).unwrap();
        }
    }
    fn entered(&self) -> bool {
        self.0.0.lock().unwrap().0
    }
    fn open(&self) {
        let (lock, changed) = &*self.0;
        lock.lock().unwrap().1 = true;
        changed.notify_all();
    }
}

/// A spoken turn whose one send is held at the gateway (`gate`), then
/// taken and failed timed out: `lamp` and its agent id, with the send
/// under way.
fn held_send(engine: Engine, gate: &Gate) -> (Started, String) {
    let fake = Fake::of(engine);
    fake.state().on_send = Some(gate.hook());
    fake.state().taken_then_fail = vec![Error::TimedOut];
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Plan my trip")),
    );
    until("send under way", || gate.entered());
    (lamp, agent)
}

/// The Reviewer's P2 3 on #8996: a stop while the turn's send is under
/// way, the send then taken by the gateway and failed timed out. Never
/// `stopped` while that run goes on, and the stop's mark never keeps the
/// pump from adopting it: the gateway's run is adopted (never sent again)
/// and aborted for the person's stop, within the stop's bound.
fn a_stop_during_an_unresolved_send_aborts_the_run_it_started(engine: Engine) {
    let gate = Gate::default();
    let (lamp, agent) = held_send(engine, &gate);
    let stop = {
        let (direct, agent) = (lamp.direct.clone(), agent.clone());
        std::thread::spawn(move || direct.stop(&agent, Duration::from_secs(5)))
    };
    std::thread::sleep(Duration::from_millis(100));
    assert!(!stop.is_finished(), "never stopped while the send is open");
    assert!(lamp.fake.aborted().is_empty());
    gate.open();
    assert_eq!(stop.join().unwrap(), Stop::Stopped);
    assert_eq!(lamp.fake.aborted(), vec![lamp.fake.run_of(1)]);
    assert_eq!(lamp.fake.state().sent.len(), 1, "never sent again");
    assert!(lamp.direct.stopped_by_person(&agent));
    assert!(lamp.fake.running().is_empty(), "no run left open");

    // The bound passes first: `unconfirmed`, and the run the send started
    // is still adopted and aborted, the person's stop.
    let gate = Gate::default();
    let (lamp, agent) = held_send(engine, &gate);
    assert_eq!(
        lamp.direct.stop(&agent, Duration::from_millis(200)),
        Stop::Unconfirmed
    );
    assert!(lamp.fake.aborted().is_empty());
    gate.open();
    until("stopped", || lamp.direct.stopped_by_person(&agent));
    assert_eq!(lamp.fake.aborted(), vec![lamp.fake.run_of(1)]);
    assert_eq!(lamp.fake.state().sent.len(), 1, "never sent again");
    assert!(lamp.fake.running().is_empty(), "no run left open");
}

/// The Reviewer's P3 on #8996: a first stop's abort taken (no
/// confirmation within its bound), then a second stop's abort refused.
/// The refusal never clears the first's mark: the engine's confirmation
/// that lands later ends the turn the person's.
fn a_refused_second_stop_keeps_the_first_stops_abort_the_persons(engine: Engine) {
    let lamp = started(Fake::of(engine));
    let agent = running_turn(&lamp, engine, "Plan my trip");
    lamp.fake.state().abort_ignored = true;
    assert_eq!(
        lamp.direct.stop(&agent, Duration::from_millis(200)),
        Stop::Unconfirmed
    );
    until("first abort taken", || {
        lamp.direct.lock().find(&agent).unwrap().stop_taken
    });
    lamp.fake.state().abort_refused = true;
    assert_eq!(
        lamp.direct.stop(&agent, Duration::from_secs(5)),
        Stop::Unconfirmed
    );
    assert_eq!(lamp.fake.aborted().len(), 2);
    assert!(
        lamp.direct.lock().find(&agent).unwrap().stop_asked,
        "the first stop's abort is still out"
    );
    {
        let mut state = lamp.fake.state();
        let (progress, outcome) = state.runs.get_mut(&lamp.fake.run_of(1)).unwrap();
        *outcome = Some(Outcome::Aborted {
            progress: progress.clone(),
            confirmed: true,
        });
    }
    until("stopped", || lamp.direct.stopped_by_person(&agent));
    assert_eq!(
        lamp.direct.observe(&agent).unwrap().answer,
        STOPPED_BY_PERSON
    );
}

/// The independent read's P3 1 on #8996: a stop while the send is under
/// way, the send then refused (never taken): `stopped` at once, nothing
/// sent again, and the kept session never reset for it.
fn a_stop_during_a_send_the_gateway_refuses_ends_it_without_a_reset(engine: Engine) {
    let gate = Gate::default();
    let fake = Fake::of(engine);
    fake.state().on_send = Some(gate.hook());
    fake.state().refused_after_hook = true;
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Plan my trip")),
    );
    until("send under way", || gate.entered());
    let stop = {
        let (direct, agent) = (lamp.direct.clone(), agent.clone());
        std::thread::spawn(move || direct.stop(&agent, Duration::from_secs(5)))
    };
    until("stop asked", || {
        lamp.direct.lock().find(&agent).unwrap().stop_asked
    });
    gate.open();
    assert_eq!(stop.join().unwrap(), Stop::Stopped);
    assert!(lamp.direct.stopped_by_person(&agent));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(lamp.fake.resets(), 0, "never a reset for a stop");
    assert_eq!(lamp.direct.resets(), 0);
    assert!(lamp.fake.state().sent.is_empty(), "never sent again");
    assert!(lamp.fake.aborted().is_empty());
}

/// The Reviewer's P2 1 on #8996: the pump picks a queued turn, lets the
/// turns go, and a stop comes before its hand-over. That stop answers
/// `stopped` (nothing has reached the gateway), so the hand-over must not
/// send it: nothing sent after the stop, nothing aborted.
fn a_stop_between_the_pumps_pick_and_its_send_never_sends_it(engine: Engine) {
    let lamp = started(Fake::of(engine));
    until("ready", || lamp.direct.is_ready());
    let gate = Gate::default();
    {
        let gate = gate.clone();
        *lamp.direct.picked.lock().unwrap() = Some(Box::new(move |_| gate.hold()));
    }
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Plan my trip")),
    );
    until("picked", || gate.entered());
    let said = lamp.direct.stop(&agent, Duration::from_secs(2));
    gate.open();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(said, Stop::Stopped);
    let sent_after_stop = lamp.fake.state().sent.len();
    assert_eq!(sent_after_stop, 0, "sent after the stop");
    assert!(lamp.fake.running().is_empty(), "no run open");
    assert!(lamp.fake.aborted().is_empty());
    let seen = lamp.direct.observe(&agent).unwrap();
    assert_eq!(
        (seen.state.as_str(), seen.answer.as_str()),
        ("stopped", STOPPED_BY_PERSON)
    );
}

/// The rebase of #8996 onto lamp-voice's pump: `hand_over` claims the turn
/// (`sending`), then finds the session full and leaves it queued while the
/// rotation's reset runs on its own thread. Not being sent there, it is
/// safely queued again: a stop meanwhile drops it at once, `stopped`, and
/// it is never sent after the reset.
fn a_stop_while_its_turn_waits_on_a_rotation_drops_it_at_once(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().gateway_size = Some(FULL);
    fake.state().reset_for = Duration::from_secs(2);
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Write a packing list")),
    );
    until("reset under way", || {
        lamp.fake
            .state()
            .log
            .iter()
            .any(|step| step == "reset-start")
    });
    let said = lamp.direct.stop(&agent, Duration::from_millis(300));
    assert_eq!(said, Stop::Stopped, "nothing was sent: dropped at once");
    until("reset ended", || {
        lamp.fake.state().log.iter().any(|step| step == "reset")
    });
    std::thread::sleep(Duration::from_millis(300));
    assert!(lamp.fake.state().sent.is_empty(), "sent after the stop");
    let seen = lamp.direct.observe(&agent).unwrap();
    assert_eq!(
        (seen.state.as_str(), seen.answer.as_str()),
        ("stopped", STOPPED_BY_PERSON)
    );
}

/// Fifth's P3 1 on #9385: the person stops a turn during its last send,
/// which the gateway answers busy. The stop is theirs (`stopped`), never
/// `not_running` for a turn failed for busy, and the turn is never sent.
fn a_stop_during_the_last_busy_send_is_the_persons(engine: Engine) {
    let gate = Gate::default();
    let fake = Fake::of(engine);
    fake.state().fail_sends = (1..SEND_TRIES_MOST)
        .map(|_| Error::Busy(SESSION_CHANGED.into()))
        .collect();
    fake.state().on_send = Some(gate.hook());
    fake.state().busy_after_hook = true;
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Write a packing list")),
    );
    until("last send under way", || gate.entered());
    let stop = {
        let (direct, agent) = (lamp.direct.clone(), agent.clone());
        std::thread::spawn(move || direct.stop(&agent, Duration::from_secs(5)))
    };
    until("stop asked", || {
        lamp.direct.lock().find(&agent).unwrap().stop_asked
    });
    gate.open();
    assert_eq!(stop.join().unwrap(), Stop::Stopped);
    assert!(lamp.fake.state().sent.is_empty(), "sent after the stop");
    let seen = lamp.direct.observe(&agent).unwrap();
    assert_eq!(
        (seen.state.as_str(), seen.answer.as_str()),
        ("stopped", STOPPED_BY_PERSON)
    );
}

/// Fifth's P3 1 on #9385: the person stops a turn whose send broke after
/// the gateway may have taken it, and the gateway then stays down past
/// [`QUEUED_MOST`]. The stop is unresolved, as when the pump settles it,
/// never `not_running` for a turn expired as not ready.
fn a_stop_of_a_maybe_taken_turn_past_the_queued_bound_is_unresolved(engine: Engine) {
    let gate = Gate::default();
    let fake = Fake::of(engine);
    fake.state().on_send = Some(gate.hook());
    fake.state().lost_after_hook = true;
    let lamp = started_with(fake, Duration::from_secs(600), Duration::from_millis(800));
    until("ready", || lamp.direct.is_ready());
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Plan my trip")),
    );
    until("send under way", || gate.entered());
    let stop = {
        let (direct, agent) = (lamp.direct.clone(), agent.clone());
        std::thread::spawn(move || direct.stop(&agent, Duration::from_secs(5)))
    };
    until("stop asked", || {
        lamp.direct.lock().find(&agent).unwrap().stop_asked
    });
    lamp.fake.state().not_ready = u32::MAX;
    gate.open();
    assert_eq!(stop.join().unwrap(), Stop::Unresolved);
    assert!(lamp.fake.state().sent.is_empty(), "sent after the stop");
    assert_ne!(lamp.direct.observe(&agent).unwrap().state, "failed");
}

/// The independent read's Q1 on 2254a9879d: a stop left unresolved (the
/// turn's send broke before the gateway took it, no run of it followed)
/// answers `unresolved`, never `unconfirmed`: nothing was sent to the
/// engine. The run may still go on in the kept conversation, so the next
/// turn is held, not sent, until that stop expires at the stuck limit.
/// Just after, the gateway refusing the held turn (that run still busy
/// there) is never a broken session: no reset of the kept conversation;
/// the turn is held and sent again.
fn a_stop_left_unresolved_holds_the_next_turn_and_never_resets_the_session(engine: Engine) {
    let gate = Gate::default();
    let fake = Fake::of(engine);
    fake.state().on_send = Some(gate.hook());
    fake.state().lost_after_hook = true;
    let lamp = started_with(fake, Duration::from_millis(800), Duration::from_secs(600));
    until("ready", || lamp.direct.is_ready());
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Plan my trip")),
    );
    until("send under way", || gate.entered());
    let stop = {
        let (direct, agent) = (lamp.direct.clone(), agent.clone());
        std::thread::spawn(move || direct.stop(&agent, Duration::from_secs(5)))
    };
    until("stop asked", || {
        lamp.direct.lock().find(&agent).unwrap().stop_asked
    });
    gate.open();
    let said = stop.join().unwrap();
    assert_eq!(said, Stop::Unresolved, "nothing reached the engine");
    assert_eq!(said.word(), "unresolved");
    let next = lamp
        .direct
        .enqueue(
            "lamp-fedcba9876543210fedcba9876543210",
            TurnKind::Spoken,
            "And the hotel",
        )
        .unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        lamp.fake.state().sent.is_empty(),
        "the next turn is held while a run may be going"
    );
    // The held turn's first send after the expiry is refused.
    lamp.fake.state().refused_after_hook = true;
    // Its end unknown: `failed`, its words saying so, never `stopped`.
    until("expired", || {
        lamp.direct.observe(&agent).unwrap().state == "failed"
    });
    assert_eq!(lamp.direct.observe(&agent).unwrap().answer, LOST_TRACK);
    let by = Instant::now() + Duration::from_secs(8);
    while lamp.fake.state().sent.is_empty() {
        assert!(Instant::now() < by, "never: the held turn sent");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        lamp.fake.resets(),
        0,
        "never a reset after an unresolved stop"
    );
    assert_eq!(lamp.direct.resets(), 0);
    assert_ne!(lamp.direct.observe(&next).unwrap().state, "failed");
    assert_ne!(
        lamp.direct.observe(&agent).unwrap().answer,
        STOPPED_BY_PERSON
    );
}

/// The Reviewer's P2 2 at fd437915c4: a stop while the send is under way,
/// the send taken and its reply timed out, and the run's end (here its
/// answer, then an abort) already known to the session before the pump
/// settles the stop, so `running()` no longer lists it. That known end is
/// kept: the answer is told, an abort is the person's stop. Never
/// unresolved, never aborted again, never sent again.
fn a_stopped_turn_whose_run_already_ended_keeps_that_end(engine: Engine) {
    for (end, want) in [("answered", "idle"), ("aborted", "stopped")] {
        let gate = Gate::default();
        let (lamp, agent) = held_send(engine, &gate);
        {
            let fake = lamp.fake.clone();
            *lamp.direct.picked.lock().unwrap() = Some(Box::new(move |_| {
                let run = fake.run_of(1);
                let open = fake
                    .state()
                    .runs
                    .get(&run)
                    .is_some_and(|(_, outcome)| outcome.is_none());
                if !open {
                    return;
                }
                if end == "answered" {
                    fake.answer(&run, "Hanoi on the 3rd.");
                } else {
                    let mut state = fake.state();
                    let (progress, outcome) = state.runs.get_mut(&run).unwrap();
                    *outcome = Some(Outcome::Aborted {
                        progress: progress.clone(),
                        confirmed: true,
                    });
                }
            }));
        }
        let stop = {
            let (direct, agent) = (lamp.direct.clone(), agent.clone());
            std::thread::spawn(move || direct.stop(&agent, Duration::from_secs(5)))
        };
        until("stop asked", || {
            lamp.direct.lock().find(&agent).unwrap().stop_asked
        });
        gate.open();
        let said = stop.join().unwrap();
        until(end, || lamp.direct.observe(&agent).unwrap().state == want);
        let seen = lamp.direct.observe(&agent).unwrap();
        assert_eq!(lamp.fake.state().sent.len(), 1, "never sent again");
        assert!(
            lamp.fake.aborted().is_empty(),
            "an ended run is not aborted"
        );
        if end == "answered" {
            assert_eq!(seen.answer, "Hanoi on the 3rd.");
            assert_eq!(said, Stop::NotRunning);
        } else {
            assert_eq!(seen.answer, STOPPED_BY_PERSON);
            assert_eq!(said, Stop::Stopped);
        }
    }
}

/// The Reviewer's P3 at fd437915c4: the gateway takes the person's abort
/// and ends the run, but the abort's reply is lost (`Lost`). That is no
/// refusal: the stop stays the person's, and the run's confirmed end is
/// their stop (`stopped_by_person`), never `Aborted`.
fn a_stop_whose_abort_reply_is_lost_stays_the_persons(engine: Engine) {
    let lamp = started(Fake::of(engine));
    let agent = running_turn(&lamp, engine, "Plan my trip");
    lamp.fake.state().abort_lost = true;
    let said = lamp.direct.stop(&agent, Duration::from_secs(2));
    assert_ne!(said, Stop::NotRunning);
    until("ended", || {
        lamp.direct.lock().find(&agent).unwrap().end.is_some()
    });
    assert!(lamp.direct.stopped_by_person(&agent));
    assert_eq!(
        lamp.direct.observe(&agent).unwrap().answer,
        STOPPED_BY_PERSON
    );
}

/// The Reviewer's P2 1 at fd437915c4, through the real Hermes adapter: the
/// server took the run (its reply late), the stop is unresolved, and its
/// hold expires (the expiry stamp moved back, the server's run still
/// `running`). Lamp-tasks stops following it, but never says it ended:
/// not `stopped`, not `idle`, told in words, and a stop asked again is
/// `unresolved`, never `not_running` ("already finished").
#[test]
fn an_unresolved_hermes_stop_that_expires_never_says_the_work_ended() {
    let (direct, stop, server) = hermes_direct(Duration::from_millis(500), Duration::from_secs(2));
    server.knobs(|k| k.runs_delay = Duration::from_secs(3));
    let agent = joined(direct.spoken_launch(&launch(EngineKind::Hermes, "Plan my trip")));
    server.wait_req("POST", "/v1/runs", 1, Duration::from_secs(5));
    assert_eq!(
        direct.stop(&agent, Duration::from_secs(4)).word(),
        "unresolved"
    );
    direct.lock().find_mut(&agent).unwrap().unresolved_since = Some(
        Instant::now()
            .checked_sub(STUCK_AFTER + Duration::from_secs(1))
            .unwrap(),
    );
    until("expired", || {
        direct.lock().find(&agent).unwrap().end.is_some()
    });
    let local = direct.observe(&agent).unwrap();
    let retry = direct.stop(&agent, Duration::from_secs(1));
    let runs = server.run_ids();
    stop.store(true, Ordering::Release);
    assert_eq!(runs.len(), 1, "the server's run, still running");
    assert!(
        server
            .reqs("POST", &format!("/v1/runs/{}/stop", runs[0]))
            .is_empty()
    );
    assert_eq!(runs_posted(&server).len(), 1);
    assert_ne!(local.state, "stopped", "never a clean stop");
    assert_ne!(local.state, "idle", "never finished");
    assert!(!local.answer.is_empty(), "told in words");
    assert_ne!(retry, Stop::NotRunning, "never already finished");
    assert_eq!(retry.word(), "unresolved");
}

/// A direct Hermes session on the real adapter and its scripted API server,
/// its client's bounds `call_timeout` and `settle`: the session, its pump's
/// stop flag, and the server.
fn hermes_direct(
    call_timeout: Duration,
    settle: Duration,
) -> (
    Arc<Direct>,
    Arc<AtomicBool>,
    lamp_agent_gateway::hermes::fake::Fake,
) {
    use lamp_agent_gateway::hermes::{self, fake::Fake as Server};
    let server = Server::start();
    let session = hermes::Session::new(hermes::Config {
        url: server.url(),
        key_path: server.key_path(),
        state_path: Some(server.state_path()),
        call_timeout,
        stream_idle: Duration::from_secs(2),
        settle,
        poll: Duration::from_millis(50),
        recheck: Duration::from_millis(200),
        ..hermes::Config::default()
    })
    .with_logger(Arc::new(|_: &str| {}));
    let stop = Arc::new(AtomicBool::new(false));
    let direct = Arc::new(Direct::new(Box::new(session), stop.clone()).with_bounds(
        Duration::from_millis(5),
        Duration::from_millis(5),
        Duration::from_millis(5),
    ));
    direct.set_lamp_machine(Box::new(|| Some(MACHINE.to_owned())));
    direct.start().unwrap();
    until("ready", || direct.is_ready());
    (direct, stop, server)
}

/// The `POST /v1/runs` the server read (not its runs' `/stop`s).
fn runs_posted(server: &lamp_agent_gateway::hermes::fake::Fake) -> Vec<String> {
    server
        .reqs("POST", "/v1/runs")
        .into_iter()
        .filter(|post| post.path == "/v1/runs")
        .filter_map(|post| post.header("idempotency-key").map(str::to_owned))
        .collect()
}

/// The Reviewer's P2 2 on #8996, through the real Hermes adapter: the first
/// `POST /v1/runs` is held, then its connection closed before the server
/// took any run or key; the person stops meanwhile. A second POST with the
/// same key would start the run they stopped (idempotency stops a second
/// run, not a first), so none is sent: the stop is `unresolved` (the
/// adapter has no lookup that never creates one), and the turn is not
/// ended `stopped`.
#[test]
fn a_stop_after_a_hermes_send_lost_before_the_server_took_it_sends_nothing_again() {
    let (direct, stop, server) = hermes_direct(Duration::from_secs(3), Duration::from_secs(2));
    server.knobs(|k| k.runs_lost_after = Duration::from_millis(500));
    let agent = joined(direct.spoken_launch(&launch(EngineKind::Hermes, "Plan my trip")));
    server.wait_req("POST", "/v1/runs", 1, Duration::from_secs(5));
    let said = direct.stop(&agent, Duration::from_secs(4));
    std::thread::sleep(Duration::from_millis(300));
    let posts = runs_posted(&server);
    let runs_after_stop = server.run_ids();
    let local = direct.observe(&agent).unwrap().state;
    stop.store(true, Ordering::Release);
    assert_eq!(posts.len(), 1, "never sent again: {posts:?}");
    assert!(runs_after_stop.is_empty(), "{runs_after_stop:?}");
    assert_eq!(said, Stop::Unresolved);
    assert_eq!(local, "working");
    // Asked again: still unresolved, at once, and nothing sent.
    let again = Instant::now();
    assert_eq!(
        direct.stop(&agent, Duration::from_secs(4)),
        Stop::Unresolved
    );
    assert!(again.elapsed() < Duration::from_secs(1));
    assert_eq!(runs_posted(&server).len(), 1);
}

/// The control of the case above, through the real Hermes adapter: the
/// server took the run, but its reply came after the client's bound, so the
/// adapter follows no run of it and keeps only its key. Never sent again to
/// learn its run (that same send would start one had it never arrived):
/// `unresolved`, one POST, one run on the server, and the turn left at
/// work, never `stopped` while that run goes on.
#[test]
fn a_stop_after_a_hermes_send_timed_out_is_unresolved_and_never_sent_again() {
    let (direct, stop, server) = hermes_direct(Duration::from_millis(500), Duration::from_secs(2));
    server.knobs(|k| k.runs_delay = Duration::from_secs(3));
    let agent = joined(direct.spoken_launch(&launch(EngineKind::Hermes, "Plan my trip")));
    server.wait_req("POST", "/v1/runs", 1, Duration::from_secs(5));
    let said = direct.stop(&agent, Duration::from_secs(4));
    let local = direct.observe(&agent).unwrap().state;
    stop.store(true, Ordering::Release);
    assert_eq!(said, Stop::Unresolved);
    assert_eq!(runs_posted(&server).len(), 1, "never sent again");
    assert_eq!(server.run_ids().len(), 1, "the run the server took");
    assert_eq!(local, "working");
    assert!(!direct.stopped_by_person(&agent));
}

/// The Reviewer's P2 3 on #8996, through the real Hermes adapter: the
/// server takes the stop but never ends the run (`stopping`). The first
/// stop is `unconfirmed`, the turn is left at work (never `stopped`), a
/// second stop asks the server again (another attempt, never
/// `not_running`), and the run's later `cancelled` is still read: the
/// person's stop.
#[test]
fn a_hermes_stop_never_confirmed_can_be_asked_again() {
    let (direct, stop, server) = hermes_direct(Duration::from_secs(2), Duration::from_millis(500));
    let agent = joined(direct.spoken_launch(&launch(EngineKind::Hermes, "Plan my trip")));
    until("handed over", || {
        direct.observe(&agent).unwrap().state == "working" && server.run_ids().len() == 1
    });
    let run = server.run_ids()[0].clone();
    server.knobs(|k| k.stop_ignored = true);
    let first = direct.stop(&agent, Duration::from_secs(1));
    let local_state = direct.observe(&agent).unwrap().state;
    let retry = direct.stop(&agent, Duration::from_secs(1));
    let stops = server.reqs("POST", &format!("/v1/runs/{run}/stop")).len();
    assert_eq!(first, Stop::Unconfirmed);
    assert_ne!(retry, Stop::NotRunning, "a retry is another attempt");
    assert_eq!(retry, Stop::Unconfirmed);
    assert_ne!(local_state, "stopped");
    assert_eq!(direct.observe(&agent).unwrap().state, "working");
    assert_eq!(stops, 2, "the retry asks the server again");
    server.push(&run, "run.cancelled", serde_json::json!({}));
    until("stopped", || direct.stopped_by_person(&agent));
    stop.store(true, Ordering::Release);
    assert_eq!(direct.observe(&agent).unwrap().answer, STOPPED_BY_PERSON);
}

/// The run ends on its own just as the stop comes: its own end is the one
/// kept, the stop says `not_running`, and nothing says stopped.
fn a_stop_racing_the_runs_own_end_leaves_one_end(engine: Engine) {
    let lamp = started(Fake::of(engine));
    let agent = running_turn(&lamp, engine, "Plan my trip");
    lamp.fake.state().answered_at_abort = Some("Hanoi on the 3rd.".into());
    assert_eq!(
        lamp.direct.stop(&agent, Duration::from_secs(5)),
        Stop::NotRunning
    );
    let seen = lamp.direct.observe(&agent).unwrap();
    assert_eq!(
        (seen.state.as_str(), seen.answer.as_str()),
        ("idle", "Hanoi on the 3rd.")
    );
}

/// A turn still queued here (its gateway not ready) is dropped by a stop:
/// ended stopped by the person, never sent, nothing aborted.
fn a_turn_stopped_before_it_is_handed_over_is_never_sent(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().not_ready = u32::MAX;
    let lamp = started(fake);
    let agent = lamp
        .direct
        .enqueue(
            "lamp-0123456789abcdef0123456789abcdef",
            TurnKind::Spoken,
            "Plan my trip",
        )
        .unwrap();
    assert_eq!(
        lamp.direct.stop(&agent, Duration::from_secs(5)),
        Stop::Stopped
    );
    let seen = lamp.direct.observe(&agent).unwrap();
    assert_eq!(
        (seen.state.as_str(), seen.answer.as_str()),
        ("stopped", STOPPED_BY_PERSON)
    );
    lamp.fake.state().not_ready = 0;
    std::thread::sleep(Duration::from_millis(100));
    assert!(lamp.fake.state().sent.is_empty());
    assert!(lamp.fake.state().aborted.is_empty());
}

/// A started lamp session of `engine` with one spoken turn at work, for a
/// store test on this thread ([`set_test_lamp`]): the session with its
/// fake, and the turn's agent id. Dropped, its pump stops.
pub(crate) fn lamp_running(engine: Engine) -> (Started, String) {
    let lamp = started(Fake::of(engine));
    let agent = running_turn(&lamp, engine, "Plan my trip");
    (lamp, agent)
}

/// The lamp's session for a store test on this thread, owning `agent`
/// with `answer`: no pump, nothing sent.
/// The lamp's direct session with `agent`'s turn failed by a gateway drop.
pub(crate) fn lamp_dropped(agent: &str) -> Arc<Direct> {
    let direct = Arc::new(Direct::new(
        Box::new(Fake::default()),
        Arc::new(AtomicBool::new(true)),
    ));
    direct.ended_for_tests(agent, End::Failed(lamp_agent_gateway::DROPPED.into()));
    direct
}

pub(crate) fn lamp_owning(agent: &str, answer: &str) -> Arc<Direct> {
    let direct = Arc::new(Direct::new(
        Box::new(Fake::default()),
        Arc::new(AtomicBool::new(true)),
    ));
    direct.answered_for_tests(agent, answer);
    direct
}

/// A quiet run thinking (no tool open) is stuck at the base limit.
#[test]
fn a_quiet_thinking_run_is_stuck_at_the_base_limit() {
    let base = Duration::from_secs(300);
    let mut progress = mid_run(RunId("run-1".into()));
    progress.phase = Phase::Thinking;
    progress.last_tool.as_mut().unwrap().running = false;
    let at = progress.updated_at;
    assert_eq!(quiet_limit(base, &progress), base);
    assert!(!quiet_past(base, &progress, at + Duration::from_secs(299)));
    assert!(quiet_past(base, &progress, at + base));
    progress.last_tool = None;
    assert!(quiet_past(base, &progress, at + base));
}

/// A tool started with no result yet (a build, a `sleep`) is not stuck at
/// the base limit, only at six times it.
#[test]
fn a_running_tool_is_stuck_only_at_six_times_the_base_limit() {
    let base = Duration::from_secs(300);
    let progress = mid_run(RunId("run-1".into()));
    assert!(progress.last_tool.as_ref().unwrap().running);
    let at = progress.updated_at;
    assert_eq!(quiet_limit(base, &progress), Duration::from_secs(1800));
    assert!(!quiet_past(base, &progress, at + base));
    assert!(!quiet_past(
        base,
        &progress,
        at + Duration::from_secs(6 * 60)
    ));
    assert!(!quiet_past(base, &progress, at + Duration::from_secs(1799)));
    assert!(quiet_past(base, &progress, at + Duration::from_secs(1800)));
}

/// `LAMP_TASKS_DIRECT_STUCK_S`: whole seconds, 10 or more; else the default.
#[test]
fn the_stuck_limit_override_is_read() {
    assert_eq!(STUCK_SWITCH, "LAMP_TASKS_DIRECT_STUCK_S");
    assert_eq!(stuck_after_of(Some("60")), Some(Duration::from_secs(60)));
    assert_eq!(stuck_after_of(Some(" 10 ")), Some(Duration::from_secs(10)));
    for bad in [
        None,
        Some(""),
        Some("9"),
        Some("0"),
        Some("-5"),
        Some("1m"),
        Some("2.5"),
    ] {
        assert_eq!(stuck_after_of(bad), None, "{bad:?}");
    }
}

/// ee17 row, 13:58:48: a turn the gateway took reads `working` on the
/// status rows (the bus's `tasks/status`) and in its observation before
/// the run's first event, as `get_progress` did; `starting` is only a turn
/// not yet handed over.
fn a_handed_over_run_reads_working_before_its_first_event(engine: Engine) {
    let lamp = started(Fake::of(engine));
    until("ready", || lamp.direct.is_ready());
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Plan a trip")),
    );
    until("sent", || lamp.fake.state().sent.len() == 1);
    until("recorded", || {
        lamp.direct
            .listed()
            .iter()
            .any(|row| row.agent_id == agent && row.last_active_unix_ms.is_some())
            && lamp
                .direct
                .lock()
                .find(&agent)
                .is_some_and(|run| run.run.is_some())
    });
    let row = lamp
        .direct
        .listed()
        .into_iter()
        .find(|row| row.agent_id == agent)
        .unwrap();
    assert_eq!(row.state, "working");
    assert_eq!(lamp.direct.observe(&agent).unwrap().state, "working");
    // Not yet handed over: starting.
    assert_eq!(state_of(true, None, None), "starting");
    assert_eq!(state_of(false, None, None), "working");
    assert_eq!(state_of(false, Some(&Phase::Queued), None), "working");
}

/// ee17 row, 14:04:35: a make whose folder name has no run id still hands
/// over a turn with a task id, so its journal line names it.
fn a_make_with_no_run_id_still_has_a_task_id(engine: Engine) {
    let folder = tempfile::tempdir().unwrap();
    let answer = folder.path().join(crate::skill_make::ANSWER_FILE);
    let fake = Fake::of(engine);
    fake.state().on_send = Some(Box::new(move |_| {
        std::fs::write(&answer, "Made.").unwrap();
    }));
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let answerer = lamp.fake.clone();
    std::thread::spawn(move || {
        until("sent", || answerer.state().sent.len() == 1);
        answerer.answer(&answerer.run_of(1), "see answer.md");
    });
    let mut run = skill_run("", Duration::from_secs(5));
    run.skill = "make".into();
    let began = Instant::now();
    let ended = skill_turn(
        &lamp.direct,
        &run,
        None,
        folder.path(),
        "Make a skill",
        true,
        began,
        began + run.deadline,
        &|| false,
    );
    assert_eq!(ended, Ok(0));
    let task_id = lamp.fake.state().sent[0].task_id.clone();
    assert!(!task_id.trim().is_empty(), "task id: {task_id:?}");
    assert!(task_id.starts_with("make"), "task id: {task_id:?}");
}

/// The bus's `tasks/status` follows a direct run as its row changes, with
/// no `ps` read: handed over, the tracker's status says working; read again
/// unchanged, nothing new to publish.
fn the_bus_status_follows_a_direct_run_without_ps(engine: Engine) {
    let lamp = started(Fake::of(engine));
    until("ready", || lamp.direct.is_ready());
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Plan a trip")),
    );
    until("handed over", || {
        lamp.direct
            .lock()
            .find(&agent)
            .is_some_and(|run| run.run.is_some())
    });
    let watch = vec![watched(engine, 5, &agent)];
    let mut tracker = crate::progress::Tracker::started(1);
    tracker.watching(&watch);
    lamp.direct.refresh_if_changed(Some(&mut tracker), &watch);
    let status = tracker.take("store").expect("a fresh status");
    let task = status.tasks.iter().find(|task| task.task == 5).unwrap();
    assert_eq!(task.state, lamp_msgs::AgentState::Working);
    lamp.direct.refresh_if_changed(Some(&mut tracker), &watch);
    assert!(tracker.take("store").is_none());
}

/// Per engine: OpenClaw's bounds are exactly the one session's (128k, no
/// count of turns); Hermes's are its own context's, plus V1's backstop of
/// 40 turns, since Hermes compacts on its own and its gateway's size is
/// after that. A turn's tokens are no bound: one web search turn counts
/// every model call's prompt (past 250k alone on ee17, 24 Nov).
#[test]
fn each_engine_has_its_own_context_limits() {
    use crate::harness::SessionSize;
    use crate::one_session::{ROTATE_TOKENS, ROTATE_TURNS, TASK_FRESH_TOKENS};
    let (openclaw, hermes) = (EngineKind::Openclaw, EngineKind::Hermes);
    assert_eq!(context_tokens(openclaw), crate::one_session::CONTEXT_TOKENS);
    assert_eq!(context_tokens(hermes), HERMES_CONTEXT_TOKENS);
    let small = Some(SessionSize {
        messages: 10,
        bytes: 4_000,
    });
    let big = Some(SessionSize {
        messages: 10,
        bytes: 110_000 * 4,
    });
    for (size, tokens, make) in [
        (None, 0, false),
        (None, TASK_FRESH_TOKENS, false),
        (small, 0, true),
        (big, 0, false),
        (small, ROTATE_TOKENS, false),
    ] {
        let counts = (ROTATE_TURNS, ROTATE_TOKENS);
        assert_eq!(
            near_limit(openclaw, size, tokens, counts, make),
            crate::one_session::near_context_limit(size, tokens, make),
            "{size:?} {tokens} {make}"
        );
    }
    assert!(near_limit(hermes, big, 0, (1, 0), false));
    assert!(near_limit(hermes, None, TASK_FRESH_TOKENS, (1, 0), false));
    assert!(!near_limit(
        hermes,
        small,
        0,
        (ROTATE_TURNS - 1, ROTATE_TOKENS - 1),
        false
    ));
    assert!(near_limit(hermes, small, 0, (ROTATE_TURNS, 0), false));
    assert!(!near_limit(hermes, small, 0, (1, ROTATE_TOKENS * 2), false));
}

/// Hermes is told to run the launcher by its full path (never a bare
/// `skill-start`: its `terminal` tool's PATH is a login shell's, without
/// the gateway's link, ee17 24 Nov), with its `terminal` tool in the
/// foreground for as long as the run may take (at most Hermes's foreground
/// bound); OpenClaw's words are as they were.
#[test]
fn hermes_is_told_to_run_the_skill_start_launcher_in_the_foreground() {
    let run = skill_run("run-7", Duration::from_secs(120));
    let prompt = crate::gateway::prompt(Path::new(crate::skill_start::LAUNCHER), &run);
    assert!(prompt.contains(&format!("{} run-7", crate::skill_start::LAUNCHER)));
    assert_eq!(
        skill_words(EngineKind::Openclaw, &prompt, run.deadline),
        prompt
    );
    let words = skill_words(EngineKind::Hermes, &prompt, run.deadline);
    assert!(
        words.contains(&format!("{} run-7", crate::skill_start::LAUNCHER)),
        "{words}"
    );
    assert!(!words.contains("`skill-start run-7`"), "{words}");
    assert!(words.contains("`terminal` tool"), "{words}");
    assert!(words.contains("`background` false"), "{words}");
    assert!(words.contains("`timeout` 120,"), "{words}");
    let long = skill_words(EngineKind::Hermes, &prompt, Duration::from_secs(3_600));
    assert!(long.contains("`timeout` 600,"), "{long}");
}

/// V1's backstop on Hermes: a kept session its own count says is at 40
/// turns (kept across restarts by the session) is rotated before the next
/// turn; one turn short, it is not. OpenClaw, counting none, never is.
#[test]
fn hermes_kept_session_is_rotated_at_forty_turns() {
    use crate::one_session::ROTATE_TURNS;
    for (engine, turns, resets) in [
        (Engine::Hermes, ROTATE_TURNS, 1),
        (Engine::Hermes, ROTATE_TURNS - 1, 0),
        (Engine::Openclaw, ROTATE_TURNS, 0),
    ] {
        let fake = Fake::of(engine);
        fake.state().counts = (turns, 1_000);
        let lamp = started(fake);
        until("ready", || lamp.direct.is_ready());
        joined(lamp.direct.spoken_launch(&launch(kind(engine), "Next")));
        until("sent", || lamp.fake.state().sent.len() == 1);
        assert_eq!(lamp.fake.state().resets, resets, "{engine:?} {turns}");
    }
}

/// A direct Hermes task waits on its own session's readiness before it is
/// queued (never OpenClaw's Gateway wait), and is not sent when it is not
/// ready in time; an OpenClaw launch is left to `gateway::launch_with`.
#[test]
fn a_hermes_launch_waits_on_its_own_session() {
    let fake = Fake::of(Engine::Hermes);
    fake.state().not_ready = u32::MAX;
    let lamp = started(fake);
    set_test_lamp(Some(lamp.direct.clone()));
    let hermes = launch(EngineKind::Hermes, "Hello");
    let openclaw = launch(EngineKind::Openclaw, "Hello");
    let refused = not_ready_for(&hermes, Duration::from_millis(200));
    let left = not_ready_for(&openclaw, Duration::from_millis(200));
    lamp.fake.state().not_ready = 0;
    until("ready", || lamp.direct.is_ready());
    let ready = not_ready_for(&hermes, Duration::from_millis(200));
    set_test_lamp(None);
    assert_eq!(
        refused,
        Some(LaunchOutcome::NotSent {
            code: crate::gateway::NOT_READY.into()
        })
    );
    assert_eq!(left, None);
    assert_eq!(ready, None);
}

/// #8431 HOLD (P2): a Hermes launch while OpenClaw is the lamp's default
/// (one prepared just before the default moved; a new lamp task always
/// runs on the default) is not the direct path's (lamp-update runs Hermes's
/// gateway only while Hermes is the default): no 60 s wait and "still
/// getting ready", Harness's path and its progress keep it. Hermes the default, or none
/// read (no lamp side), the direct session takes it as before.
#[test]
fn a_hermes_task_on_an_openclaw_default_lamp_keeps_harnesss_path() {
    let fake = Fake::of(Engine::Hermes);
    fake.state().not_ready = u32::MAX;
    let lamp = started(fake);
    set_test_lamp(Some(lamp.direct.clone()));
    let hermes = launch(EngineKind::Hermes, "Ask Hermes the time");
    let mut seen = Vec::new();
    for default in [
        Some(Some(EngineKind::Openclaw)),
        Some(Some(EngineKind::Hermes)),
        None,
    ] {
        set_test_default(default);
        let started_at = Instant::now();
        let waited = not_ready_for(&hermes, Duration::from_millis(200));
        seen.push((
            default,
            lamp.direct.takes(&hermes),
            lamp_path("hermes", MACHINE, "no-such-agent"),
            waited.is_some(),
            started_at.elapsed() < Duration::from_millis(150),
        ));
    }
    set_test_default(None);
    set_test_lamp(None);
    assert_eq!(
        seen,
        vec![
            (Some(Some(EngineKind::Openclaw)), false, false, false, true),
            (Some(Some(EngineKind::Hermes)), true, true, true, false),
            (None, true, true, true, false),
        ]
    );
}

/// The agent switch (owner's rule), in place of #8431's read (P3), which
/// kept a running Hermes turn on the direct path when the default moved
/// under it: a turn still running no longer keeps the path once Hermes is
/// not the default (the switch ends it rather than keeping it), while one
/// of its own that has ended still reads from here, never from Harness,
/// which never had it; a task of another agent then is Harness's.
#[test]
fn a_running_turn_does_not_keep_its_path_when_the_default_moves_under_it() {
    let lamp = started(Fake::of(Engine::Hermes));
    set_test_lamp(Some(lamp.direct.clone()));
    set_test_default(Some(Some(EngineKind::Hermes)));
    until("ready", || lamp.direct.is_ready());
    let running = joined(
        lamp.direct
            .spoken_launch(&launch(EngineKind::Hermes, "Next")),
    );
    lamp.direct
        .ended_for_tests("an-ended-agent", End::Failed(SWITCHED.into()));
    set_test_default(Some(Some(EngineKind::Openclaw)));
    let own_running = lamp_path("hermes", MACHINE, &running);
    let own_ended = lamp_path("hermes", MACHINE, "an-ended-agent");
    let other = lamp_path("hermes", MACHINE, "a-harness-agent");
    let looked = lamp_observe("hermes", MACHINE, "an-ended-agent").is_some();
    set_test_default(None);
    set_test_lamp(None);
    assert_eq!(
        (own_running, own_ended, other, looked),
        (false, true, false, true)
    );
}

/// The agent switch (owner's rule): when the lamp's default moves from
/// this session's engine, its turns, the running one and the one queued
/// behind it, end at once with the switch's words, told as a stopped task
/// (the observation's answer, state `failed`), the running one aborted on
/// its gateway; the turns stay on the direct path for their last look; a
/// new task for the old agent is no longer taken. The first look (a
/// start) and a look with no change end nothing.
#[test]
fn a_switch_ends_the_old_agents_running_and_queued_turns() {
    let lamp = started(Fake::of(Engine::Hermes));
    set_test_lamp(Some(lamp.direct.clone()));
    set_test_default(Some(Some(EngineKind::Hermes)));
    until("ready", || lamp.direct.is_ready());
    let first_look = switch_check();
    let running = joined(
        lamp.direct
            .spoken_launch(&launch(EngineKind::Hermes, "Tell me a story")),
    );
    until("handed over", || lamp.fake.state().sent.len() == 1);
    let queued = joined(
        lamp.direct
            .spoken_launch(&launch(EngineKind::Hermes, "And the weather")),
    );
    let no_change = switch_check();
    set_test_default(Some(Some(EngineKind::Openclaw)));
    let switched = switch_check();
    let seen: Vec<(String, String, bool)> = [&running, &queued]
        .into_iter()
        .map(|agent| {
            let look = lamp_observe("hermes", MACHINE, agent).unwrap().unwrap();
            (look.state, look.answer, lamp_path("hermes", MACHINE, agent))
        })
        .collect();
    let taken = lamp.direct.takes(&launch(EngineKind::Hermes, "Again"));
    until("aborted", || lamp.fake.state().aborted.len() == 1);
    set_test_default(None);
    set_test_lamp(None);
    assert_eq!((first_look, no_change), (None, None));
    assert_eq!(
        switched,
        Some(Switched {
            from: Some(EngineKind::Hermes),
            to: Some(EngineKind::Openclaw)
        })
    );
    let told = ("failed".to_owned(), SWITCHED.to_owned(), true);
    assert_eq!(seen, vec![told.clone(), told]);
    assert!(!taken);
    assert_eq!(lamp.fake.state().aborted, vec![lamp.fake.run_of(1)]);
    assert_eq!(lamp.fake.state().sent.len(), 1);
}

/// A default not read (start-up, before Harness's first engine report, or a
/// passing gap in the read) is no switch: going from it to an engine, or
/// from an engine through it back to the same one, ends nothing.
#[test]
fn a_default_not_read_is_never_a_switch() {
    set_test_default(Some(None));
    let unread_first = switch_check();
    set_test_default(Some(Some(EngineKind::Hermes)));
    let then_hermes = switch_check();
    set_test_default(Some(None));
    let gap = switch_check();
    set_test_default(Some(Some(EngineKind::Hermes)));
    let back = switch_check();
    set_test_default(Some(Some(EngineKind::Openclaw)));
    let real = switch_check();
    set_test_default(None);
    assert_eq!(
        (unread_first, then_hermes, gap, back),
        (None, None, None, None)
    );
    assert_eq!(
        real,
        Some(Switched {
            from: Some(EngineKind::Hermes),
            to: Some(EngineKind::Openclaw)
        })
    );
}

/// The agent switch's state for the app: `switching` from the moment the
/// default moves to this session's engine, though the pump last found it
/// ready, until its gateway answers ready again, then `ready`; the
/// engines' default read carries it as `gateway`. Within about
/// [`RETRY_WAITING_MOST`] of the gateway coming up.
#[test]
fn the_gateway_says_switching_until_the_new_defaults_gateway_answers() {
    let lamp = started(Fake::of(Engine::Hermes));
    set_test_lamp(Some(lamp.direct.clone()));
    set_test_default(Some(Some(EngineKind::Openclaw)));
    until("ready", || lamp.direct.is_ready());
    switch_check();
    let before = gateway_said();
    let wall = unix_ms(SystemTime::now()).unwrap();
    lamp.fake.state().not_ready = u32::MAX;
    set_test_default(Some(Some(EngineKind::Hermes)));
    switch_check();
    let dir = tempfile::tempdir().unwrap();
    let side = crate::runtime::LampSide::with_order(
        std::path::PathBuf::new(),
        vec![EngineKind::Hermes, EngineKind::Openclaw],
    );
    let answer = crate::runtime::app_engine_default_operation(
        &crate::protocol::Request::AppEngineDefaultState {},
        Some(&side),
        &dir.path().join(crate::runtime::ENGINE_DEFAULT_FILE),
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(50));
    let still = (gateway_said().0, lamp.direct.is_ready());
    let up = Instant::now();
    lamp.fake.state().not_ready = 0;
    until("ready again", || gateway_said().0 == "ready");
    let took = up.elapsed();
    set_test_default(None);
    set_test_lamp(None);
    assert_eq!(before, ("ready", None));
    assert_eq!(answer["gateway"], "switching");
    // #9210: since when, the switch's start, as wall-clock ms.
    let at = answer["gateway_at_unix_ms"].as_u64().unwrap_or(0);
    assert!(at + 1_000 >= wall && at <= wall + 5_000, "{answer}");
    assert_eq!(still, ("switching", false));
    assert!(took < RETRY_WAITING_MOST, "{took:?}");
    assert!(lamp.direct.is_ready());
}

/// #9210: with no switch, the default's gateway down or still starting
/// (here never ready: a crash and its restart, a try again from the app,
/// or lamp-tasks' own start) reads `switching` with since when, never
/// `ready`, until it answers; then `ready` with no time. lamp-ee17, 1 Dec:
/// `ready` was said while a restarted gateway still booted, and a task in
/// between was held 199 s.
#[test]
fn the_gateway_says_switching_while_the_defaults_gateway_is_down_with_no_switch() {
    let fake = Fake::of(Engine::Hermes);
    fake.state().not_ready = u32::MAX;
    let lamp = started(fake);
    set_test_lamp(Some(lamp.direct.clone()));
    set_test_default(Some(Some(EngineKind::Hermes)));
    let wall = unix_ms(SystemTime::now()).unwrap();
    until("found down", || {
        lamp.direct.lock().not_ready_since.is_some()
    });
    let (down, since) = gateway_said();
    lamp.fake.state().not_ready = 0;
    until("ready", || lamp.direct.is_ready());
    let up = gateway_said();
    set_test_default(None);
    set_test_lamp(None);
    assert_eq!(down, "switching");
    assert!(
        since.is_some_and(|at| at + 1_000 >= wall && at <= wall + 5_000),
        "{since:?}"
    );
    assert_eq!(up, ("ready", None));
}

/// The switch's wall time is the same on every read (#9210, Seventh's P3):
/// the heartbeat journals each change of it.
#[test]
fn a_stretchs_wall_time_reads_the_same_each_time() {
    let at = Instant::now();
    let first = wall_ms(at);
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(wall_ms(at), first);
    assert!(first.is_some());
}

/// The agent switch: the new default's session forgets the reconnect
/// back-off its gateway's refused connects grew (up to 30 s), and while its
/// engine is the default it is told [`RETRY_WAITING_MOST`] as the longest,
/// so its gateway is seen ready within about 2 s of coming up, not at the
/// back-off's end (15:40:01 up, 15:40:12 seen on a lamp).
#[test]
fn a_switch_resets_the_new_defaults_backoff_and_caps_it_at_two_seconds() {
    let lamp = started(Fake::of(Engine::Hermes));
    set_test_lamp(Some(lamp.direct.clone()));
    set_test_default(Some(Some(EngineKind::Openclaw)));
    until("ready", || lamp.direct.is_ready());
    switch_check();
    let before = lamp.fake.state().backoff_resets;
    let most = lamp.fake.state().backoff_most;
    lamp.fake.state().not_ready = u32::MAX;
    set_test_default(Some(Some(EngineKind::Hermes)));
    switch_check();
    let reset = (0..400).any(|_| {
        std::thread::sleep(Duration::from_millis(5));
        lamp.fake.state().backoff_resets > before
    });
    set_test_default(None);
    set_test_lamp(None);
    assert_eq!(before, 0);
    // The pump's thread sees no test default, so it reads its engine as the
    // default here: this pins that the bound is told, not which engine gets
    // which bound ([`the_back_off_bound_is_two_seconds_only_for_the_default`]).
    assert_eq!(most, Some(RETRY_WAITING_MOST));
    assert!(reset, "the switch never reset the session's back-off");
}

/// The bound the pump tells a session's back-off ([`backoff_most_for`]):
/// 2 s for the lamp's
/// default engine or a session something waits on, 30 s for the other
/// engine, so the gateway lamp-update doesn't run is not dialled every 2 s.
#[test]
fn the_back_off_bound_is_two_seconds_only_for_the_default() {
    set_test_default(Some(Some(EngineKind::Hermes)));
    let hermes = backoff_most_for(EngineKind::Hermes, false);
    let openclaw = backoff_most_for(EngineKind::Openclaw, false);
    let openclaw_waited_on = backoff_most_for(EngineKind::Openclaw, true);
    set_test_default(Some(None));
    let none_known = backoff_most_for(EngineKind::Openclaw, false);
    set_test_default(None);
    assert_eq!(hermes, RETRY_WAITING_MOST);
    assert_eq!(openclaw, RETRY_MOST);
    assert_eq!(openclaw_waited_on, RETRY_WAITING_MOST);
    assert_eq!(none_known, RETRY_MOST);
}

/// Owner's rule: OpenClaw's session follows the default too (lamp-update no
/// longer keeps its gateway up on a Hermes lamp). A spoken OpenClaw task on
/// a Hermes lamp is refused at once with [`NOT_DEFAULT`], never left 60 s
/// on a gateway that never starts, and is not the direct path's; a skill
/// run for it is refused at once in words that say why. OpenClaw the
/// default, or none read, it takes them as before.
#[test]
fn an_openclaw_task_on_a_hermes_default_lamp_is_refused_at_once() {
    let fake = Fake::of(Engine::Openclaw);
    fake.state().not_ready = u32::MAX;
    let lamp = started(fake);
    set_test_lamp(Some(lamp.direct.clone()));
    let openclaw = launch(EngineKind::Openclaw, "Ask OpenClaw the time");
    let mut seen = Vec::new();
    for default in [
        Some(Some(EngineKind::Hermes)),
        Some(Some(EngineKind::Openclaw)),
        None,
    ] {
        set_test_default(default);
        let began = Instant::now();
        let refused = not_default_for(&openclaw);
        let run = skill_run("run-not-default", Duration::from_millis(300));
        let skill = skill_turn(
            &lamp.direct,
            &run,
            None,
            Path::new("/nonexistent"),
            "Run skill-start run-not-default",
            false,
            began,
            began + Duration::from_millis(300),
            &|| false,
        );
        seen.push((
            default,
            lamp.direct.takes(&openclaw),
            lamp_path("openclaw", MACHINE, "no-such-agent"),
            refused,
            skill.is_err_and(|why| why.contains(NOT_DEFAULT)),
            began.elapsed() < Duration::from_millis(100),
        ));
    }
    set_test_default(None);
    set_test_lamp(None);
    let not_sent = Some(LaunchOutcome::NotSent {
        code: NOT_DEFAULT.into(),
    });
    assert_eq!(
        seen,
        vec![
            (
                Some(Some(EngineKind::Hermes)),
                false,
                false,
                not_sent,
                true,
                true
            ),
            (
                Some(Some(EngineKind::Openclaw)),
                true,
                true,
                None,
                false,
                false
            ),
            (None, true, true, None, false, false),
        ]
    );
}

/// Leg R on lamp-ee17: the queue's hold for OpenClaw's gateway (#8105, up
/// to 480 s) never holds an OpenClaw task on a Hermes-default lamp, so it
/// reaches the worker's refusal at once; OpenClaw the default, it is held
/// for its cold gateway as before.
#[test]
fn the_queue_never_holds_an_openclaw_task_for_a_gateway_not_the_default() {
    use crate::runtime::{PlaceWait, gateway_wait};
    let fake = Fake::of(Engine::Openclaw);
    fake.state().not_ready = u32::MAX;
    let lamp = started(fake);
    set_test_lamp(Some(lamp.direct.clone()));
    let openclaw = launch(EngineKind::Openclaw, "Ask OpenClaw the time");
    let mut seen = Vec::new();
    for default in [Some(EngineKind::Hermes), Some(EngineKind::Openclaw)] {
        set_test_default(Some(default));
        let mut held = None;
        let wait = gateway_wait(
            Some(&openclaw),
            crate::gateway::Asking::Yes,
            || false,
            &mut held,
            Instant::now(),
            crate::gateway::COLD_WITHIN,
        );
        seen.push((default, wait, held.is_some()));
    }
    set_test_default(None);
    set_test_lamp(None);
    assert_eq!(
        seen,
        vec![
            (Some(EngineKind::Hermes), PlaceWait::Go, false),
            (Some(EngineKind::Openclaw), PlaceWait::Hold, true),
        ]
    );
}

/// Ready fast: the most pause between readiness looks is 2 s while
/// something waits or the session's engine is the lamp's default, 30 s
/// only for the other agent with nothing waiting.
#[test]
fn the_defaults_session_looks_at_least_every_two_seconds() {
    assert_eq!(retry_most(false, false), RETRY_MOST);
    assert_eq!(retry_most(false, true), RETRY_WAITING_MOST);
    assert_eq!(retry_most(true, false), RETRY_WAITING_MOST);
    assert_eq!(RETRY_WAITING_MOST, Duration::from_secs(2));
}

/// Ready fast: a launch that starts waiting for readiness wakes a pump
/// resting through a long back-off, so it looks at once and the launch is
/// ready within its short wait, not at the pump's next retry.
#[test]
fn a_launch_waiting_for_readiness_wakes_a_resting_pump() {
    let fake = Fake::of(Engine::Hermes);
    fake.state().not_ready = 1;
    let stop = Arc::new(AtomicBool::new(false));
    let direct = Arc::new(
        Direct::new(Box::new(fake.clone()), stop.clone()).with_bounds(
            Duration::from_millis(5),
            Duration::from_millis(5),
            Duration::from_secs(3),
        ),
    );
    direct.start().unwrap();
    until("first look failed", || fake.state().readies == 1);
    std::thread::sleep(Duration::from_millis(50));
    let began = Instant::now();
    let ready = direct.ready_by(Instant::now() + Duration::from_millis(600), &|| false);
    let took = began.elapsed();
    stop.store(true, Ordering::Release);
    assert_eq!(ready, Ok(()));
    assert!(took < Duration::from_millis(300), "{took:?}");
}

/// The kept session's size past the one session's bound (85% of 128k): a
/// rotation before the next turn.
const FULL: (u64, u64) = (110_000, 10);

/// The gateway's words for a send held behind a reset (ee17, 30 Nov 16:29).
const SESSION_CHANGED: &str = "INVALID_REQUEST: SessionMutationAuthorizationChangedError: session changed before chat.send; retry";

/// ee17, 30 Nov 16:29: the rotation's reset timed out on the client while
/// OpenClaw still ran it, and the turn was sent at once into it. A reset
/// that fails (timed out, or the gateway busy with another) sends nothing
/// in that pass: the turn stays queued and goes only after a reset that
/// answered.
fn a_failed_rotation_reset_sends_nothing_until_a_reset_answers(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().gateway_size = Some(FULL);
    fake.state().fail_resets = vec![
        Error::TimedOut,
        Error::Busy("UNAVAILABLE: another lifecycle mutation in progress; try again".into()),
    ];
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Write a packing list")),
    );
    // A failed reset is tried again after `BUSY_RETRY`, well within 2.5 s.
    let by = Instant::now() + Duration::from_millis(2_500);
    while lamp.fake.state().reset_starts.len() < 2 && Instant::now() < by {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        lamp.fake.state().reset_starts.len(),
        2,
        "a failed reset not tried again within 2.5 s"
    );
    until("sent", || lamp.fake.state().sent.len() == 1);
    assert_eq!(
        lamp.fake.state().log,
        [
            "reset-start",
            "reset-failed",
            "reset-start",
            "reset-failed",
            "reset-start",
            "reset",
            "send"
        ]
    );
    // Each try after a failed reset waits `BUSY_RETRY`, no more.
    let starts = lamp.fake.state().reset_starts.clone();
    for gap in starts.windows(2).map(|w| w[1] - w[0]) {
        assert!(gap >= Duration::from_millis(900), "{gap:?}");
        assert!(gap < Duration::from_millis(2_500), "{gap:?}");
    }
    lamp.fake.answer(&lamp.fake.run_of(1), "Socks, shirts.");
    until("answered", || {
        lamp.direct.observe(&agent).unwrap().answer == "Socks, shirts."
    });
}

/// A rotation whose reset never answers costs the turn one of its
/// [`SEND_TRIES_MOST`] each time: it ends failed after four, never sent.
fn a_rotation_failing_every_time_ends_the_turn_after_its_tries(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().gateway_size = Some(FULL);
    fake.state().fail_resets = vec![Error::TimedOut; 10];
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Write a packing list")),
    );
    // Four failed resets take about 3 s (`BUSY_RETRY` between them).
    let by = Instant::now() + Duration::from_secs(6);
    while lamp.direct.observe(&agent).unwrap().state != "failed" && Instant::now() < by {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        lamp.direct.observe(&agent).unwrap().state,
        "failed",
        "each failed rotation reset counts as one of the turn's tries"
    );
    let state = lamp.fake.state();
    assert_eq!(state.reset_starts.len(), SEND_TRIES_MOST as usize);
    assert!(state.sent.is_empty());
}

/// A broken session's reset that fails is not one of the turn's tries (the
/// sends that broke it were): three sends timed out and the reset failed,
/// the fourth send still goes and is answered.
fn a_broken_sessions_failed_reset_costs_the_turn_no_try(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().fail_sends = vec![Error::TimedOut, Error::TimedOut, Error::TimedOut];
    fake.state().fail_resets = vec![Error::TimedOut];
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let agent = joined(lamp.direct.spoken_launch(&launch(kind(engine), "Hello")));
    let by = Instant::now() + Duration::from_secs(4);
    while lamp.fake.state().sent.is_empty()
        && lamp.direct.observe(&agent).unwrap().state != "failed"
        && Instant::now() < by
    {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_ne!(
        lamp.direct.observe(&agent).unwrap().state,
        "failed",
        "the broken session's failed reset cost the turn a try"
    );
    until("sent", || lamp.fake.state().sent.len() == 1);
    lamp.fake.answer(&lamp.fake.run_of(1), "Hi.");
    until("answered", || {
        lamp.direct.observe(&agent).unwrap().answer == "Hi."
    });
    assert_eq!(
        lamp.fake.state().log.first().map(String::as_str),
        Some("reset-start")
    );
}

/// A send answered "session changed before chat.send; retry" while a reset
/// ran is tried again after a short pause: never reset as a broken
/// session, never failed, never a readiness look (the reconnect back-off
/// neither grown nor forgotten).
fn a_busy_send_is_retried_not_reset_as_broken(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().fail_sends = vec![Error::Busy(SESSION_CHANGED.into())];
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let readies = lamp.fake.state().readies;
    let began = Instant::now();
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Write a packing list")),
    );
    until("sent", || lamp.fake.state().sent.len() == 1);
    assert!(
        began.elapsed() >= Duration::from_millis(500),
        "{:?}",
        began.elapsed()
    );
    lamp.fake.answer(&lamp.fake.run_of(1), "Socks, shirts.");
    until("answered", || {
        lamp.direct.observe(&agent).unwrap().answer == "Socks, shirts."
    });
    let state = lamp.fake.state();
    assert_eq!(state.resets, 0, "not a broken session");
    assert_eq!(state.readies, readies, "no readiness look");
    assert_eq!(state.backoff_resets, 0);
    assert!(lamp.told.lock().unwrap().is_empty());
}

/// A 12 s rotation (OpenClaw's reset of a large transcript took 20.4 s on
/// ee17) never holds the pump: while it runs, the getting-ready hook is
/// told within a second, another task is taken at once and followed, and
/// "how far along" is read at once. The first turn goes when the reset
/// answers, the second after it, each once.
#[test]
fn a_slow_rotation_reset_never_holds_the_pump() {
    let fake = Fake::of(Engine::Openclaw);
    fake.state().gateway_size = Some(FULL);
    fake.state().reset_for = Duration::from_secs(12);
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let first = joined(
        lamp.direct
            .spoken_launch(&launch(EngineKind::Openclaw, "Write a packing list")),
    );
    until("resetting", || {
        lamp.fake.state().log.first().map(String::as_str) == Some("reset-start")
    });
    let began = Instant::now();
    until("getting ready told", || {
        !lamp.told.lock().unwrap().is_empty()
    });
    let told = began.elapsed();
    let second = joined(
        lamp.direct
            .spoken_launch(&launch(EngineKind::Openclaw, "What time is it")),
    );
    assert_ne!(lamp.direct.observe(&first).unwrap().state, "failed");
    assert_ne!(lamp.direct.observe(&second).unwrap().state, "failed");
    assert!(lamp.direct.is_ready());
    let held = began.elapsed();
    assert!(told < Duration::from_secs(1), "told after {told:?}");
    assert!(held < Duration::from_secs(2), "the pump held {held:?}");
    assert!(lamp.fake.state().sent.is_empty(), "nothing under the reset");
    let by = Instant::now() + Duration::from_secs(20);
    while lamp.fake.state().sent.is_empty() {
        assert!(Instant::now() < by, "never sent after the reset");
        std::thread::sleep(Duration::from_millis(20));
    }
    lamp.fake.answer(&lamp.fake.run_of(1), "Socks.");
    until("second sent", || lamp.fake.state().sent.len() == 2);
    assert_eq!(
        lamp.fake.state().log,
        ["reset-start", "reset", "send", "send"]
    );
    assert_eq!(lamp.told.lock().unwrap().len(), 1, "told once");
}

/// The owner's call (30 Nov): a kept session at its bounds is rotated while
/// the lamp is idle, at the pump's idle look, so the next task is sent with
/// no reset before it.
fn a_full_session_is_rotated_while_idle_and_the_next_task_goes_at_once(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().gateway_size = Some(FULL);
    let lamp = started_idle(fake, Duration::from_millis(50));
    until("rotated while idle", || lamp.fake.state().resets == 1);
    assert_eq!(lamp.fake.state().log, ["reset-start", "reset"]);
    assert_eq!(lamp.direct.resets(), 1);
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Write a packing list")),
    );
    until("sent", || lamp.fake.state().sent.len() == 1);
    assert_eq!(
        lamp.fake.state().log,
        ["reset-start", "reset", "send"],
        "the task waited on no reset"
    );
    lamp.fake.answer(&lamp.fake.run_of(1), "Socks, shirts.");
    until("answered", || {
        lamp.direct.observe(&agent).unwrap().answer == "Socks, shirts."
    });
    assert_eq!(lamp.fake.state().resets, 1);
}

/// Below the bounds the idle look reads the size and resets nothing.
fn a_session_not_full_is_never_rotated_while_idle(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().gateway_size = Some((1_000, 10));
    let lamp = started_idle(fake, Duration::from_millis(50));
    until("looked at while idle", || lamp.fake.state().size_reads >= 2);
    assert_eq!(lamp.fake.state().resets, 0);
    assert!(lamp.fake.state().log.is_empty());
}

/// A run in flight: the session grows full under it, and no idle look
/// rotates it; the turn's own check does, before the next turn.
fn a_full_session_is_never_rotated_under_a_run_in_flight(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().gateway_size = Some((1_000, 10));
    let lamp = started_idle(fake, Duration::from_millis(50));
    until("ready", || lamp.direct.is_ready());
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Research heat pumps")),
    );
    until("sent", || lamp.fake.state().sent.len() == 1);
    lamp.fake.state().gateway_size = Some(FULL);
    std::thread::sleep(Duration::from_millis(1_500));
    assert_eq!(lamp.fake.state().resets, 0, "rotated under a run");
    lamp.fake.answer(&lamp.fake.run_of(1), "Air to water.");
    until("answered", || {
        lamp.direct.observe(&agent).unwrap().answer == "Air to water."
    });
    until("rotated once idle", || lamp.fake.state().resets == 1);
}

/// A failed idle rotation is said and looked at again at a later idle look,
/// after the failed reset's pause ([`BUSY_RETRY`]), never in a tight loop.
fn a_failed_idle_rotation_is_tried_again_at_a_later_idle_look(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().gateway_size = Some(FULL);
    fake.state().fail_resets = vec![Error::TimedOut];
    let lamp = started_idle(fake, Duration::from_millis(50));
    until("rotated after a failure", || lamp.fake.state().resets == 1);
    assert_eq!(
        lamp.fake.state().log,
        ["reset-start", "reset-failed", "reset-start", "reset"]
    );
    let starts = lamp.fake.state().reset_starts.clone();
    let gap = starts[1] - starts[0];
    assert!(gap >= Duration::from_millis(900), "{gap:?}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(lamp.fake.state().reset_starts.len(), 2, "no loop after");
}

/// A rotation's reset answered, but the gateway's size still reads full
/// (a read that lags the reset): the turn goes after that one reset, never
/// a second, as before the reset ran off the pump.
fn a_turn_is_rotated_once_though_the_size_still_reads_full(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().gateway_size = Some(FULL);
    fake.state().size_stays = true;
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Write a packing list")),
    );
    until("reset", || lamp.fake.state().resets >= 1);
    std::thread::sleep(Duration::from_millis(300));
    let state = lamp.fake.state();
    assert_eq!(state.resets, 1, "rotated once, not again for the same turn");
    assert_eq!(state.log, ["reset-start", "reset", "send"]);
}

/// #9121 read: a gateway that refuses the rotation's reset (not busy, not
/// timed out; e.g. a build that doesn't take `sessions.reset`) never fails
/// the turn: it is sent into the kept session as it is, as before the
/// reset ran off the pump.
fn a_refused_rotation_reset_sends_the_turn_as_before(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().gateway_size = Some(FULL);
    fake.state().fail_resets = vec![Error::Refused("INVALID_REQUEST: unknown method".into()); 10];
    let lamp = started(fake);
    until("ready", || lamp.direct.is_ready());
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Write a packing list")),
    );
    until("sent", || lamp.fake.state().sent.len() == 1);
    assert_eq!(
        lamp.fake.state().log,
        ["reset-start", "reset-failed", "send"]
    );
    lamp.fake.answer(&lamp.fake.run_of(1), "Socks, shirts.");
    until("answered", || {
        lamp.direct.observe(&agent).unwrap().answer == "Socks, shirts."
    });
}

/// An idle rotation the gateway refused is not tried again at every idle
/// look: no reset loop against a gateway that won't do it.
fn a_refused_idle_rotation_is_not_tried_again(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().gateway_size = Some(FULL);
    fake.state().fail_resets = vec![Error::Refused("INVALID_REQUEST: unknown method".into()); 10];
    let lamp = started_idle(fake, Duration::from_millis(50));
    until("tried while idle", || {
        lamp.fake.state().reset_starts.len() == 1
    });
    std::thread::sleep(Duration::from_millis(1_500));
    assert_eq!(lamp.fake.state().reset_starts.len(), 1, "tried again");
}

/// #9121 second read: the size still reads full after an idle rotation that
/// answered (`size_stays`): one rotation, never one at every idle look,
/// until a turn has been sent.
fn an_idle_rotation_is_once_until_a_turn_is_sent(engine: Engine) {
    let fake = Fake::of(engine);
    fake.state().gateway_size = Some(FULL);
    fake.state().size_stays = true;
    let lamp = started_idle(fake, Duration::from_millis(100));
    until("rotated while idle", || lamp.fake.state().resets == 1);
    std::thread::sleep(Duration::from_millis(1_000));
    assert_eq!(lamp.fake.state().resets, 1, "rotated again while idle");
    let agent = joined(
        lamp.direct
            .spoken_launch(&launch(kind(engine), "Write a packing list")),
    );
    until("sent", || !lamp.fake.state().sent.is_empty());
    lamp.fake.answer(&lamp.fake.run_of(1), "Socks.");
    until("answered", || {
        lamp.direct.observe(&agent).unwrap().answer == "Socks."
    });
    // A turn sent: the next idle look may rotate again.
    until("rotated after the turn", || lamp.fake.state().resets >= 2);
}

/// #9121 second read: a switch that lands while a readiness look is in
/// flight, the look then answering: ready, and the switch's back-off flag
/// cleared, so the pump rests rather than spins until the next look.
#[test]
fn a_switch_during_a_look_leaves_no_flag_to_spin_on() {
    let lamp = started(Fake::of(Engine::Openclaw));
    until("ready", || lamp.direct.is_ready());
    lamp.fake.state().ready_for = Duration::from_millis(400);
    let before = lamp.fake.state().readies;
    lamp.direct.look_again_for_switch();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(lamp.fake.state().readies, before, "the look not yet ended");
    lamp.direct.look_again_for_switch();
    until("ready again", || lamp.direct.is_ready());
    std::thread::sleep(Duration::from_millis(500));
    assert!(lamp.direct.is_ready());
    assert!(
        !lamp.direct.lock().backoff_reset_due,
        "a flag left set: the pump spins"
    );
}

/// A virtual lamp's own gateway (lamp-sim `--tasks`): only `ws://127.0.0.1:PORT`, never another host or a bad port.
#[test]
fn a_desk_gateway_is_loopback_only() {
    assert_eq!(
        desk_gateway(Some("ws://127.0.0.1:28789")).as_deref(),
        Some("ws://127.0.0.1:28789")
    );
    for not in [
        None,
        Some(""),
        Some("ws://10.0.0.2:18789"),
        Some("ws://localhost:18789"),
        Some("wss://127.0.0.1:18789"),
        Some("ws://127.0.0.1:0"),
        Some("ws://127.0.0.1:99999"),
        Some("ws://127.0.0.1:1/x"),
    ] {
        assert_eq!(desk_gateway(not), None, "{not:?}");
    }
}

/// A direct Codex or Claude Code session on the real process session
/// (`lamp_agent_gateway::process`), its program a fake CLI that prints
/// `stream` and then runs `then`: the session, its pump's stop flag, and
/// the fake's folder.
pub(crate) fn process_direct(
    engine: EngineKind,
    stream: &str,
    then: &str,
) -> (Arc<Direct>, Arc<AtomicBool>, tempfile::TempDir) {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("stream.jsonl"), stream).unwrap();
    let program = dir.path().join("agent");
    std::fs::write(
        &program,
        format!("#!/bin/sh\npwd -P >> \"$(dirname \"$0\")/cwd\"\ncat \"$(dirname \"$0\")/stream.jsonl\"\n{then}\n"),
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cfg = lamp_agent_gateway::process::Config {
        program,
        work_dir: dir.path().to_path_buf(),
        max_runs: 2,
        grace: Duration::from_millis(300),
        gate: None,
    };
    let quiet: lamp_agent_gateway::hermes::Logger = Arc::new(|_: &str| {});
    let session: Box<dyn DirectSession> = match engine {
        EngineKind::Codex => Box::new(lamp_agent_gateway::codex::session(cfg).with_logger(quiet)),
        _ => Box::new(lamp_agent_gateway::claude::session(cfg).with_logger(quiet)),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let direct = Arc::new(Direct::new(session, stop.clone()).with_bounds(
        Duration::from_millis(5),
        Duration::from_millis(5),
        Duration::from_millis(5),
    ));
    direct.set_lamp_machine(Box::new(|| Some(MACHINE.to_owned())));
    direct.start().unwrap();
    until("ready", || direct.is_ready());
    (direct, stop, dir)
}

pub(crate) const CODEX_STREAM: &str =
    include_str!("../../../agent-gateway/tests/fixtures/codex-0.165/tool-and-answer.jsonl");
pub(crate) const CLAUDE_STREAM: &str =
    include_str!("../../../agent-gateway/tests/fixtures/claude-2.1.293/tool-and-answer.jsonl");

/// #9646, #9647: a spoken task for Codex or Claude Code
/// on the lamp is one run of its CLI, answered from its stream as a Hermes
/// run is.
#[test]
fn codex_and_claude_spoken_tasks_run_directly_and_answer() {
    assert!(CODEX_LAMP.get().is_none() && CLAUDE_LAMP.get().is_none());
    assert!(!takes_runs(EngineKind::Codex, true));
    assert!(!takes_runs(EngineKind::Claude, true));
    for (engine, stream) in [
        (EngineKind::Codex, CODEX_STREAM),
        (EngineKind::Claude, CLAUDE_STREAM),
    ] {
        let (direct, stop, _dir) = process_direct(engine, stream, "");
        assert_eq!(direct.engine, engine);
        let agent = joined(direct.spoken_launch(&launch(engine, "New task t1: say hi")));
        until("answered", || {
            direct.observe(&agent).unwrap().state == "idle"
        });
        assert_eq!(direct.observe(&agent).unwrap().answer, "Done: hi");
        stop.store(true, Ordering::Release);
    }
}

/// The person's stop (#8995) of a running Codex or Claude Code task: its
/// process group killed, the abort confirmed, the turn `stopped` with
/// [`STOPPED_BY_PERSON`], as Hermes's.
#[test]
fn a_person_stops_a_running_codex_or_claude_task() {
    for engine in [EngineKind::Codex, EngineKind::Claude] {
        let (direct, stop, dir) = process_direct(
            engine,
            "",
            "sleep 300 &\necho $! > \"$(dirname \"$0\")/child\"\nwait",
        );
        let agent = joined(direct.spoken_launch(&launch(engine, "New task t1: plan my trip")));
        let pid_file = dir.path().join("child");
        until("running", || {
            std::fs::read_to_string(&pid_file).is_ok_and(|p| p.ends_with('\n'))
        });
        let said = direct.stop(&agent, Duration::from_secs(5));
        assert_eq!(said, Stop::Stopped);
        let seen = direct.observe(&agent).unwrap();
        assert_eq!(seen.state, "stopped");
        assert_eq!(seen.answer, STOPPED_BY_PERSON);
        assert!(direct.stopped_by_person(&agent));
        let pid = std::fs::read_to_string(&pid_file).unwrap();
        until("the group gone", || {
            !std::process::Command::new("kill")
                .args(["-0", pid.trim()])
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        });
        stop.store(true, Ordering::Release);
    }
}

/// #9671's first, plain tap wrapper for Codex (`lamp_update::codex_install::WRAPPER_TEXT`
/// at a3d4a70c31, now its `OLD_WRAPPER_TEXT`, which a round rewrites): no
/// namespace, so never one that takes runs.
pub(crate) const PLAIN_TAP_CODEX: &str = r#"#!/bin/sh
# lampOS: Codex on the lamp, installed on the app's tap only (#9646; lampOS/docs/install.md, "Codex and Claude Code on
# the lamp"). Written by lamp-update. It runs as its caller (lampos) on the lamp's model route, lamp-cloud's local
# forwarder, given only the forwarder's local token, in its environment; its config names no key.
T=$(cat /var/lib/lampos-cloud/hermes-token 2>/dev/null) && [ -n "$T" ] || {
  echo "codex: no forwarder token at /var/lib/lampos-cloud/hermes-token; lamp-cloud makes it with OpenClaw on" >&2
  exit 1
}
export LAMP_HERMES_TOKEN="$T" CODEX_HOME=/var/lib/lampos-codex/home PATH="/var/lib/lampos-openclaw/node/bin:$PATH"
unset T OPENAI_API_KEY
exec /var/lib/lampos-openclaw/node/bin/node /var/lib/lampos-codex/npm/node_modules/@openai/codex/bin/codex.js "$@"
"#;

/// lamp-update's namespaced wrapper for `engine`, as [`fenced`] reads it.
pub(crate) fn fenced_wrapper(engine: EngineKind) -> String {
    let name = engine.argument();
    format!(
        "#!/bin/sh\n{}T=$(cat /var/lib/lampos-cloud/hermes-token)\n{FENCED_UNSET}{}",
        FENCED_MARK.replace("@E@", name),
        FENCED_EXEC.replace("@E@", name)
    )
}

/// A namespace script showing the skill-start folder.
pub(crate) const FENCED_SCRIPT: &str = "#!/bin/sh\nS=/tmp/.lampos-ns\nQ=/run/lampos-skill-start\n";

/// Puts `wrapper` and `script` for `engine` under `root`, as on a lamp.
pub(crate) fn put_fenced(root: &Path, engine: EngineKind, wrapper: &str, script: &str) {
    let name = engine.argument();
    let bin = root.join("usr/local/bin");
    let lib = root.join("usr/local/lib/lampos");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(bin.join(name), wrapper).unwrap();
    std::fs::write(lib.join(format!("{name}-ns")), script).unwrap();
}

/// RL P2 on #9947 16b63a103f: the lamp's Codex and Claude Code sessions
/// are built with [`fence_gate`] as their process gate
/// ([`process_config`], [`lamp_session`]): no wrapper or #9671's first,
/// plain one is refused, lamp-update's namespaced one is let through.
#[test]
fn the_lamps_codex_and_claude_sessions_are_gated_on_the_namespaced_wrapper() {
    for engine in [EngineKind::Codex, EngineKind::Claude] {
        let root = tempfile::tempdir().unwrap();
        set_test_root(Some(root.path().to_path_buf()));
        let gate = process_config(engine)
            .and_then(|cfg| cfg.gate)
            .expect("a gate");
        assert!(gate().is_err(), "{engine:?}: no wrapper");
        put_fenced(
            root.path(),
            engine,
            &PLAIN_TAP_CODEX.replace("codex", engine.argument()),
            FENCED_SCRIPT,
        );
        assert!(gate().is_err(), "{engine:?}: the plain wrapper");
        put_fenced(root.path(), engine, &fenced_wrapper(engine), FENCED_SCRIPT);
        assert_eq!(gate(), Ok(()), "{engine:?}: the namespaced wrapper");
        assert!(lamp_session(engine).is_some(), "{engine:?}");
        set_test_root(None);
    }
    assert!(process_config(EngineKind::Hermes).is_none());
}

/// #9646, #9647: Codex and Claude Code take a skill's run or a make only
/// with their direct session on AND their program lamp-update's namespaced
/// one: #9671's first, plain tap wrapper, a wrapper with anything after its
/// `exec`, one lacking a line, another engine's, or a namespace script
/// that doesn't show the skill-start folder are each refused, so the
/// switch never puts an agent outside a namespace on a skill's run.
#[test]
fn codex_and_claude_take_runs_only_through_the_namespaced_wrapper() {
    for engine in [EngineKind::Codex, EngineKind::Claude] {
        let root = tempfile::tempdir().unwrap();
        set_test_root(Some(root.path().to_path_buf()));
        let wrapper = fenced_wrapper(engine);
        // No session: never, whatever the wrapper.
        put_fenced(root.path(), engine, &wrapper, FENCED_SCRIPT);
        assert!(!takes_runs(engine, false));
        let (direct, _stop, _dir) = process_direct(engine, CODEX_STREAM, "");
        set_test_lamp(Some(direct));
        assert!(takes_runs(engine, false), "{engine:?}");
        assert!(takes_runs(engine, true), "{engine:?}");
        let refused = |wrapper: &str, script: &str| {
            put_fenced(root.path(), engine, wrapper, script);
            assert!(
                !takes_runs(engine, false),
                "{engine:?}: {wrapper}\n{script}"
            );
        };
        refused(
            &PLAIN_TAP_CODEX.replace("codex", engine.argument()),
            FENCED_SCRIPT,
        );
        refused(&format!("{wrapper}echo after\n"), FENCED_SCRIPT);
        refused(&wrapper.replace(FENCED_UNSET, ""), FENCED_SCRIPT);
        refused(&wrapper.replacen("#!/bin/sh\n", "", 1), FENCED_SCRIPT);
        let other = match engine {
            EngineKind::Codex => EngineKind::Claude,
            _ => EngineKind::Codex,
        };
        refused(&fenced_wrapper(other), FENCED_SCRIPT);
        refused(&wrapper, "#!/bin/sh\nS=/tmp/.lampos-ns\n");
        // Nothing there at all.
        std::fs::remove_file(root.path().join("usr/local/bin").join(engine.argument())).unwrap();
        assert!(!takes_runs(engine, false));
        // Back in place: taken again.
        put_fenced(root.path(), engine, &wrapper, FENCED_SCRIPT);
        assert!(takes_runs(engine, false));
        set_test_lamp(None);
        set_test_root(None);
    }
    assert!(fenced(
        EngineKind::Codex,
        &fenced_wrapper(EngineKind::Codex),
        FENCED_SCRIPT
    ));
    assert!(!fenced(EngineKind::Codex, PLAIN_TAP_CODEX, FENCED_SCRIPT));
}

/// #9646, #9647: a skill's run on Codex or Claude Code is handed to its CLI
/// as a skill turn and fails closed as on the gateways: its answer kept
/// only when the launcher claimed the start and the fence said the script
/// started, else [`crate::gateway::NEVER_STARTED`]. Their words tell them
/// to wait for the launcher in the foreground; the launcher the Claude
/// Code allow-list names is lamp-tasks' own.
#[test]
fn codex_and_claude_skill_turns_fail_closed_on_the_launchers_word() {
    assert_eq!(
        lamp_agent_gateway::claude::LAUNCHER,
        crate::skill_start::LAUNCHER
    );
    for engine in [EngineKind::Codex, EngineKind::Claude] {
        let stream = match engine {
            EngineKind::Codex => CODEX_STREAM,
            _ => CLAUDE_STREAM,
        };
        let run = skill_run("run-7", Duration::from_secs(120));
        let prompt = crate::gateway::prompt(Path::new(crate::skill_start::LAUNCHER), &run);
        let words = skill_words(engine, &prompt, run.deadline);
        assert_eq!(words, format!("{prompt}\n{FOREGROUND_WORDS}"));
        for claimed in [false, true] {
            let (direct, _stop, _dir) = process_direct(engine, stream, "");
            let starts = crate::skill_start::Starts::default();
            let id = format!("run-{claimed}");
            let run = skill_run(&id, Duration::from_secs(5));
            let live = starts.open(&id, grant()).unwrap();
            if claimed {
                starts.claim(&id).unwrap();
                starts.started_for_tests(&id);
            }
            let began = Instant::now();
            let folder = tempfile::tempdir().unwrap();
            let ended = skill_turn(
                &direct,
                &run,
                Some(&live),
                folder.path(),
                &words,
                false,
                began,
                began + run.deadline,
                &|| false,
            );
            if claimed {
                assert_eq!(ended, Ok(0), "{engine:?}");
                assert!(
                    run.answer.get().is_some_and(|a| !a.is_empty()),
                    "{engine:?}"
                );
            } else {
                assert_eq!(
                    ended,
                    Err(crate::gateway::NEVER_STARTED.to_owned()),
                    "{engine:?}"
                );
                assert!(run.answer.get().is_none());
            }
        }
    }
}

/// A Harness runner on a lamp whose default is `engine` (Codex or Claude
/// Code) under `dir`, its wrappers folder holding `wrapper`, as a skill's
/// run would find it (`runtime::serve`'s, the default agent switch on).
pub(crate) fn codex_runner(
    dir: &Path,
    engine: EngineKind,
    wrapper: &str,
) -> crate::skill_task::HarnessRunner {
    use crate::skill_task::{HarnessRunner, SkillHarness, SkillHarnessSlot};
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join(engine.argument()), wrapper).unwrap();
    // A Harness program that is never asked on the direct path: every
    // call fails, so a run reaching it would fail.
    let program = dir.join("harness");
    std::fs::write(&program, "#!/bin/sh\nexit 1\n").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let harness: SkillHarnessSlot = Default::default();
    let _ = harness.set(
        SkillHarness::new(
            crate::harness::CliConfig::new(program),
            "session".into(),
            Box::new(move || {
                Some(Target {
                    machine_id: MACHINE.into(),
                    project: "/".into(),
                    engine,
                })
            }),
        )
        .with_default_engine(Box::new(move || Some(engine))),
    );
    HarnessRunner {
        project: dir.join("project"),
        runs: dir.join("runs"),
        harness,
        held_by: None,
        retry: Duration::from_millis(20),
        lost_look: crate::skill_task::LOST_START_LOOK,
        answer_wait: Duration::from_millis(200),
        default_agent: true,
        wrappers: Some(bin),
        agent_ns: None,
        login: None,
        stopping: std::sync::OnceLock::new(),
        no_harness: Default::default(),
        starts: Default::default(),
        one_session: None,
        skill_start_allowed: crate::gateway::SkillStartAllowed::new(
            Box::new(|| Err("not read here".into())),
            Box::new(|| None),
        ),
        makes: false,
        egress: None,
        gateway_net: None,
    }
}

/// #9646, #9647 (G2): Codex or Claude Code the lamp's default, its direct
/// switch on and its program lamp-update's namespaced one: a skill's run
/// goes the direct path (its CLI, no Harness pane) with the run's
/// skill-start grant, and its answer is kept only when the launcher
/// claimed the start and the fence said the script started; unclaimed, it
/// fails [`crate::gateway::NEVER_STARTED`]. With #9671's first, plain wrapper
/// the same run is refused in words and nothing reaches the agent.
#[test]
fn a_skill_run_on_codex_or_claude_goes_direct_only_through_the_namespaced_wrapper() {
    use crate::skill_task::{Runner, TOKEN_ENV};
    for engine in [EngineKind::Codex, EngineKind::Claude] {
        let stream = match engine {
            EngineKind::Codex => CODEX_STREAM,
            _ => CLAUDE_STREAM,
        };
        for claimed in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().join("root");
            set_test_root(Some(root.clone()));
            let wrapper = fenced_wrapper(engine);
            put_fenced(&root, engine, &wrapper, FENCED_SCRIPT);
            // Its stream only after a while, so the launcher's claim (or
            // none) is in before the turn ends.
            let (direct, _stop, fake) =
                process_direct(engine, "", "sleep 1; cat \"$(dirname \"$0\")/late.jsonl\"");
            std::fs::write(fake.path().join("late.jsonl"), stream).unwrap();
            set_test_lamp(Some(direct));
            let runner = codex_runner(dir.path(), engine, &wrapper);
            let id = format!("run-{}-{claimed}", engine.argument());
            let mut run = skill_run(&id, Duration::from_secs(10));
            run.env.push((TOKEN_ENV, "secret".into()));
            let claims = runner.starts.clone();
            let claimer = std::thread::spawn({
                let id = id.clone();
                move || {
                    if !claimed {
                        return;
                    }
                    let by = Instant::now() + Duration::from_secs(5);
                    while claims.claim(&id).is_err() {
                        if Instant::now() > by {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    claims.started_for_tests(&id);
                }
            });
            let ended = runner.run(&run, &|| {});
            claimer.join().unwrap();
            // The turn worked in the run's own folder, `skill-<run id>`
            // right in the project, the one folder its namespace binds
            // writable for a skill run (#9671).
            let cwd = std::fs::read_to_string(fake.path().join("cwd")).unwrap();
            let own = runner
                .project
                .join(format!("{}{id}", crate::skill_task::RUN_FOLDER_PREFIX));
            assert_eq!(
                cwd.trim(),
                std::fs::canonicalize(runner.project.as_path())
                    .unwrap()
                    .join(own.file_name().unwrap())
                    .display()
                    .to_string(),
                "{engine:?}"
            );
            if claimed {
                assert_eq!(ended, Ok(0), "{engine:?}");
                assert!(run.started.load(Ordering::Acquire));
                assert!(
                    run.answer.get().is_some_and(|answer| !answer.is_empty()),
                    "{engine:?}"
                );
            } else {
                assert_eq!(
                    ended,
                    Err(crate::gateway::NEVER_STARTED.to_owned()),
                    "{engine:?}"
                );
                assert!(run.answer.get().is_none());
            }
            set_test_lamp(None);
            set_test_root(None);
        }
        // #9671's first, plain tap wrapper: refused, nothing handed to the agent.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        set_test_root(Some(root.clone()));
        let plain = PLAIN_TAP_CODEX.replace("codex", engine.argument());
        put_fenced(&root, engine, &plain, FENCED_SCRIPT);
        let (direct, _stop, _fake) = process_direct(engine, stream, "");
        set_test_lamp(Some(direct.clone()));
        let runner = codex_runner(dir.path(), engine, &plain);
        let mut run = skill_run("run-plain", Duration::from_secs(10));
        run.env.push((TOKEN_ENV, "secret".into()));
        let why = runner.run(&run, &|| {}).unwrap_err();
        assert!(why.contains("no fenced run path"), "{engine:?}: {why}");
        assert!(!run.started.load(Ordering::Acquire));
        assert!(direct.lock().runs.is_empty(), "{engine:?}");
        set_test_lamp(None);
        set_test_root(None);
    }
}

/// #9646, #9647 (P2-2 on #9947): the gate every Codex or Claude Code turn
/// (a spoken one too) passes in `lamp_session`: open only with
/// lamp-update's namespaced wrapper; #9671's first, plain wrapper, or none,
/// keeps it closed, in words naming the wrapper.
#[test]
fn the_fence_gate_closes_on_the_plain_tap_wrapper() {
    for engine in [EngineKind::Codex, EngineKind::Claude] {
        let root = tempfile::tempdir().unwrap();
        set_test_root(Some(root.path().to_path_buf()));
        let why = fence_gate(engine).unwrap_err();
        assert!(why.contains("namespaced wrapper"), "{why}");
        put_fenced(
            root.path(),
            engine,
            &PLAIN_TAP_CODEX.replace("codex", engine.argument()),
            FENCED_SCRIPT,
        );
        assert!(fence_gate(engine).is_err(), "{engine:?}");
        put_fenced(root.path(), engine, &fenced_wrapper(engine), FENCED_SCRIPT);
        assert_eq!(fence_gate(engine), Ok(()));
        set_test_root(None);
    }
}
