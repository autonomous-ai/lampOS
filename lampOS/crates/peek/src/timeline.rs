//! The timeline (#5883's second piece): each turn as V1's Flow Monitor
//! showed it, heard, understood, did, said, joined by the request number
//! `voice/heard`, `voice/turn` and `voice/said` share. What it did is the
//! light asked for (`light/command`, when it changes) and the skills'
//! stages (`skills/events`) that come inside the turn. The tools the voice
//! called come with its decision (below).
//!
//! Words are kept only when the timeline is made with them, which only
//! monitor mode does: then the finished words heard and said, cut to
//! [`WORD_CHARS`], in memory the newest [`KEPT`] turns, and on the lamp's
//! disk in the kept history (#9211, below). Never a skill's `why`. The
//! page escapes everything it shows of it.
//!
//! #7267 adds what the lamp decided (`voice/decision`: the tools, or the
//! hand-over to an engine's task), what that task's agent did
//! (`tasks/step`), joined by the task's number, and which tasks settled
//! (`tasks/status`). A step's arguments and result are words: kept only
//! with words on. Tool names, numbers and codes are not words.
//!
//! #9211: in monitor mode each turn, once over, is also sent to the kept
//! history ([`crate::history`]), and the turns kept there are read back at
//! start ([`Timeline::keep_history`]), so a restart keeps them.
//!
//! #9211 adds each turn's exchange with the second voice's model
//! (`voice/exchange`: its calls in order and its stages' times) and a
//! task's prompt as its step 0, the agent's reply as its whole answer. The
//! bus carries none of their words: those come only to lamp-peek's own
//! words socket in monitor mode ([`crate::words`], [`Timeline::take_words`]),
//! and are kept only with words on.
use crate::{history::Counts, watch::plain};
use lamp_bus::Message;
use lamp_msgs::{
    AgentState, DecisionKind, HandStage, Light, LineBy, SaidLine, SkillEvent, SkillStage,
    SkillTask, SkillTaskStage, Speech, StepKind, TASK_STEP_MOST_ANSWER_BYTES, TaskStatus, TaskStep,
    TurnVerdict, VoiceDecision, VoiceExchange, VoiceTurn, cut_whole_chars,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{SyncSender, TrySendError},
    },
};

/// The most turns kept in memory for the live page (#9211: 500, from 30);
/// older ones are paged from the kept history in monitor mode.
pub const KEPT: usize = 500;
/// The most tasks' agents, and skills' runs, kept in memory.
pub const TASKS_KEPT: usize = 30;
/// The most characters of words kept of a line heard or said.
pub const WORD_CHARS: usize = 300;
/// How long after its first step a turn takes what the lamp did, and a
/// step of the same request number: a number seen again later is another
/// turn (the voice counts again from its start).
pub const TURN_LASTS_MS: u64 = 60_000;
/// The topics only the timeline reads: not on `/bus`. One nobody
/// publishes (an older lamp) only leaves its part of a card empty.
/// `voice/line` is the lamp's whole reply to a request (#9211): its words,
/// with words on, are the card's OUT. `voice/exchange` is the turn's
/// exchange with the model, with no words on the bus (#9211).
pub const TOPICS: [&str; 8] = [
    Light::TOPICS[0],
    SkillEvent::TOPIC,
    VoiceDecision::TOPIC,
    TaskStep::TOPIC,
    TaskStatus::TOPIC,
    SkillTask::TOPIC,
    SaidLine::TOPIC,
    VoiceExchange::TOPIC,
];
/// The most requests whose reply pieces (`voice/said`, not finished) are
/// gathered at once, with words on (#9211); the oldest goes first.
pub const MOST_REPLIES: usize = 8;
/// The voice's tools that run a skill now, whose `do.task` the turn then
/// began (#7873): `make_skill`'s run of a made skill, `use_skill`'s.
pub const RUNS_A_SKILL: [&str; 2] = ["make_skill", "use_skill"];
/// The most steps kept of one task; later ones are only counted.
pub const MOST_STEPS: usize = 50;
/// The most bytes kept of a tool's or a code's name.
pub const NAME_BYTES: usize = 40;
/// The most bytes kept of a step's arguments or result, cut on a whole
/// character; a reply's text and a prompt are kept to
/// [`TASK_STEP_MOST_ANSWER_BYTES`] (#9211).
pub const STEP_WORD_BYTES: usize = 120;
/// The most tools kept of one decision.
pub const MOST_TOOLS: usize = 8;

/// What a task's agent did: its first [`MOST_STEPS`] steps by number; past
/// them, how many calls came and its newest reply or error (`end`), kept
/// so the card's status and ⏱ stay right; how the tasks part found it
/// settled, and when; and when the tasks part last listed it as going.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agent {
    pub steps: Vec<TaskStep>,
    pub more: u32,
    pub end: Option<TaskStep>,
    /// The settled state (`idle`, `needs_input`, `stopped`, `failed`) and
    /// when, by the tasks part's clock.
    pub settled: Option<(AgentState, u64)>,
    /// When `tasks/status` last listed it working or unread, by the bus.
    pub seen_unix_ms: u64,
    /// Who has the work, as `tasks/status` or `tasks/step` name it, a plain
    /// name or `?` (#9211: a task made outside a voice turn shows it).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub engine: String,
}

impl Agent {
    /// Its steps and, past them, its kept end.
    fn all(&self) -> impl Iterator<Item = &TaskStep> {
        self.steps.iter().chain(&self.end)
    }

    /// Whether the agent is done: it replied, failed, or settled. Its
    /// prompt (step 0) is no end.
    pub fn ended(&self) -> bool {
        self.settled.is_some() || self.all().any(ends)
    }

    /// Whether it failed: an error step, or settled `failed`.
    pub fn failed(&self) -> bool {
        matches!(self.settled, Some((AgentState::Failed, _)))
            || self.all().any(|step| step.kind == StepKind::Error)
    }

    /// When it ended: its last reply or error, or its settling.
    pub fn ended_at(&self) -> Option<u64> {
        self.all()
            .filter(|step| ends(step))
            .map(|step| step.at_unix_ms)
            .chain(self.settled.map(|(_, at)| at))
            .max()
    }

    /// Its newest sign of life: a step, its settling, or a listing.
    pub fn last_heard(&self) -> u64 {
        self.all()
            .map(|step| step.at_unix_ms)
            .chain(self.settled.map(|(_, at)| at))
            .fold(self.seen_unix_ms, u64::max)
    }
}

/// Whether `step` ends its agent's work: a reply or an error.
fn ends(step: &TaskStep) -> bool {
    matches!(step.kind, StepKind::Reply | StepKind::Error)
}

/// A skill's `do.task` run, or a skill's answer at its gate, as
/// `skills/tasks` told it (#7873): lamp-tasks' run of it, which
/// `tasks/status` never lists, and lamp-skills' gate.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillRun {
    pub skill: String,
    /// lamp-tasks' id of the run; none for an answer with no run kept (a
    /// read's).
    pub run: Option<String>,
    /// The engine it began on, as `tasks/status` names engines.
    pub engine: Option<String>,
    /// When its first news came, by the bus.
    pub at_unix_ms: u64,
    /// How the run ended, `ran` or `failed`, and when.
    pub ended: Option<(SkillTaskStage, u64)>,
    /// Why its answer waits for its gate: the newest reason.
    pub held: Option<String>,
    /// Its answer told or dropped, and when.
    pub answer: Option<(SkillTaskStage, u64)>,
}

/// One step of a turn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// The words heard, finished; the words only with words on.
    Heard(Option<String>),
    /// The voice's verdict: answered, or held back.
    Understood(TurnVerdict),
    /// What the voice decided (#7267).
    Decided(VoiceDecision),
    /// What the lamp did: `light blue at 3`, `skill wave done`.
    Did(String),
    /// The words said, finished; the words only with words on.
    Said(Option<String>),
    /// The turn's exchange with the model (#9211): its calls and stages'
    /// times; its words (sent, reply, each call's arguments and result)
    /// only with words on.
    Exchanged(VoiceExchange),
}

/// One turn, as far as the bus has told it: in monitor mode, also one
/// line of the kept history, as JSON (#9211).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub request: u64,
    /// Each step with its wall clock time, as it came.
    pub steps: Vec<(u64, Step)>,
    /// When it ended: said, or held back.
    pub ended_at: Option<u64>,
    /// What the agent of the task it handed over did, as
    /// [`Timeline::newest`] joins it by the task's number. Inside the
    /// timeline, the agent as it was when its task left the kept tasks, so
    /// the turn still knows how its task ended.
    pub agent: Option<Agent>,
    /// The skill's `do.task` run it began (#7873), as [`Timeline::newest`]
    /// joins it ([`RUNS_A_SKILL`]): a run goes to one turn at most.
    pub skill_run: Option<SkillRun>,
    /// A task made outside a voice turn (#9211: no hand-over on
    /// `voice/decision` names it): its number, and the card is the task's
    /// own, with its agent and no voice steps but when it was first seen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_task: Option<u64>,
}

impl Entry {
    /// Its decisions, oldest first.
    fn decisions(&self) -> impl DoubleEndedIterator<Item = &VoiceDecision> {
        let mut decisions: Vec<(u64, &VoiceDecision)> = self
            .steps
            .iter()
            .filter_map(|(at, step)| match step {
                Step::Decided(decision) => Some((*at, decision)),
                _ => None,
            })
            .collect();
        decisions.sort_by_key(|(at, _)| *at);
        decisions.into_iter().map(|(_, decision)| decision)
    }

    /// Its newest decision: the latest of a request wins.
    pub fn decision(&self) -> Option<&VoiceDecision> {
        self.decisions().next_back()
    }

    /// The task its newest decision handed over, or, for a task's own
    /// card, its task.
    pub fn task(&self) -> Option<u64> {
        self.handed_task().or(self.own_task)
    }

    /// Whether any of its decisions names `task` (#9211): its hand-over
    /// prepared or started, or the lamp's turn telling its result.
    pub fn names_task(&self, task: u64) -> bool {
        self.decisions().any(|decision| decision.task == Some(task))
    }

    /// Whether a decision of it started `task` (#9211): the hand-over the
    /// task's steps show under, not the one that prepared it.
    pub fn started_task(&self, task: u64) -> bool {
        self.decisions().any(|decision| {
            decision.task == Some(task) && decision.stage == Some(HandStage::Started)
        })
    }

    /// The task its newest decision handed over.
    pub fn handed_task(&self) -> Option<u64> {
        self.decision().and_then(|decision| decision.task)
    }

    /// ⚡: the newest decision's first reply, words heard to the answer's
    /// first audio. It may come in a later decision than the path's.
    pub fn first_reply_ms(&self) -> Option<u64> {
        self.decisions()
            .rev()
            .find_map(|decision| decision.first_reply_ms)
            .map(u64::from)
    }

    /// Its first step's time.
    pub fn start(&self) -> u64 {
        self.steps
            .iter()
            .map(|(at, _)| *at)
            .min()
            .unwrap_or_default()
    }

    /// The card's id on the page, the same for the life of the turn: its
    /// request and the time of the first step that came, which a step
    /// timed earlier but come later does not move (the page keeps an
    /// opened card open by it).
    pub fn id(&self) -> String {
        let first = self.steps.first().map_or(0, |(at, _)| *at);
        match self.own_task {
            Some(task) => format!("task-{task}-{first}"),
            None => format!("turn-{}-{first}", self.request),
        }
    }

    /// When the speech ended: the words heard, finished; or, for a turn the
    /// lamp began itself, its first step.
    pub fn speech_ended(&self) -> u64 {
        self.steps
            .iter()
            .find_map(|(at, step)| matches!(step, Step::Heard(_)).then_some(*at))
            .unwrap_or_else(|| self.start())
    }

    /// Its newest sign of life: a step of its own, or of its task's agent.
    pub fn last_heard(&self) -> u64 {
        self.steps
            .iter()
            .map(|(at, _)| *at)
            .chain(self.agent.as_ref().map(Agent::last_heard))
            .max()
            .unwrap_or_default()
    }

    /// Whether nothing more is to come of it (#9211), as the page's DONE
    /// reads it: it ended (said, or held back) and any task it handed
    /// over ended too, its agent joined as [`Timeline::newest`] gives it.
    pub fn finished(&self) -> bool {
        if self.own_task.is_some() {
            return self.agent.as_ref().is_some_and(Agent::ended);
        }
        let handed = self.decision().is_some_and(|decision| {
            decision.kind == DecisionKind::Handed && decision.stage != Some(HandStage::Declined)
        });
        self.ended_at.is_some() && (!handed || self.agent.as_ref().is_some_and(Agent::ended))
    }

    /// Whether `at` falls inside the turn.
    fn holds(&self, at: u64) -> bool {
        let start = self.start();
        self.own_task.is_none()
            && at >= start
            && at - start < TURN_LASTS_MS
            && self.ended_at.is_none_or(|ended| at <= ended)
    }
}

/// The newest turns, and the light last asked for.
#[derive(Debug, Default)]
pub struct Timeline {
    words: bool,
    /// Oldest first.
    entries: VecDeque<Entry>,
    light: Option<Light>,
    /// The tasks' agents, by task number: the newest [`TASKS_KEPT`].
    tasks: BTreeMap<u64, Agent>,
    /// The skills' runs and answers (#7873), oldest first: the newest
    /// [`TASKS_KEPT`].
    skill_runs: VecDeque<SkillRun>,
    /// The kept history's writer, in monitor mode only (#9211).
    history: Option<SyncSender<Entry>>,
    /// The ids of the turns in `entries` already in the kept history.
    stored: HashSet<String>,
    /// Whether the writer's queue was found full, said once.
    queue_full: bool,
    /// The reply pieces gathered so far, by request, with words on: the
    /// newest [`MOST_REPLIES`] requests, each cut to [`WORD_CHARS`].
    replies: BTreeMap<u64, String>,
    /// The kept history's turns by day and kind (#9211).
    counts: Option<Arc<Mutex<Counts>>>,
}

impl Timeline {
    /// A timeline that keeps the words heard and said only when `words`.
    pub fn new(words: bool) -> Self {
        Self {
            words,
            ..Self::default()
        }
    }

    pub fn words(&self) -> bool {
        self.words
    }

    /// Send each turn, once over, to the kept history through `history`
    /// (#9211), and take back `kept`, the turns it read at start, oldest
    /// first: they show as before the restart and are not sent again.
    /// `counts` are the history's turns by day and kind, as its writer
    /// keeps them, for the Turns tab ([`Self::kept_counts`]).
    pub fn keep_history(
        &mut self,
        history: SyncSender<Entry>,
        kept: Vec<Entry>,
        counts: Arc<Mutex<Counts>>,
    ) {
        for entry in kept {
            self.stored.insert(entry.id());
            self.entries.push_back(entry);
        }
        self.let_go();
        self.history = Some(history);
        self.counts = Some(counts);
    }

    /// The kept history's turns by day and kind, when there is one (monitor
    /// mode, #9211).
    pub fn kept_counts(&self) -> Option<Counts> {
        self.counts.as_ref().map(|counts| {
            counts
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        })
    }

    /// Stop sending to the kept history: its writer then ends once it
    /// wrote what it was sent.
    pub fn stop_history(&mut self) {
        self.history = None;
    }

    /// Send each kept turn not sent yet that is over at `now` to the kept
    /// history, with its task's agent and skill's run joined, as the page
    /// shows it: [`Entry::finished`], or quiet for over
    /// [`crate::page::STALE_MS`] (it reads STALE or NEVER SAID then). Called
    /// once a second by the watcher; never waits: with the writer's queue
    /// full, the rest wait for the next call. Without a history, nothing.
    pub fn store_finished(&mut self, now: u64) {
        let Some(history) = self.history.clone() else {
            return;
        };
        if self
            .entries
            .iter()
            .all(|entry| self.stored.contains(&entry.id()))
        {
            return;
        }
        for entry in self.newest().into_iter().rev() {
            let id = entry.id();
            let quiet = now.saturating_sub(entry.last_heard()) > crate::page::STALE_MS;
            if self.stored.contains(&id) || !(entry.finished() || quiet) {
                continue;
            }
            match history.try_send(entry) {
                Ok(()) => {
                    self.stored.insert(id);
                    self.queue_full = false;
                }
                Err(TrySendError::Full(_)) => {
                    if !self.queue_full {
                        eprintln!("lamp-peek: the kept history's queue is full: turns wait");
                    }
                    self.queue_full = true;
                    return;
                }
                Err(TrySendError::Disconnected(_)) => {
                    eprintln!("lamp-peek: the kept history's writer ended: no turn is kept");
                    self.history = None;
                    return;
                }
            }
        }
    }

    /// The oldest turns past [`KEPT`] go, and with them their ids.
    fn let_go(&mut self) {
        while self.entries.len() > KEPT {
            if let Some(gone) = self.entries.pop_front() {
                self.stored.remove(&gone.id());
            }
        }
    }

    /// The turns kept, newest first, each with its task's agent.
    pub fn newest(&self) -> Vec<Entry> {
        let mut runs = self.runs_begun();
        self.entries
            .iter()
            .zip(runs.iter_mut())
            .rev()
            .map(|(entry, run)| {
                let mut entry = entry.clone();
                let kept = entry.agent.take();
                entry.agent = entry
                    .task()
                    .and_then(|task| self.tasks.get(&task))
                    .cloned()
                    .or(kept);
                // A turn read back from the kept history keeps its own.
                entry.skill_run = run.take().or(entry.skill_run.take());
                entry
            })
            .collect()
    }

    /// The skill's run each kept turn began (#7873), by the turn's place
    /// in `entries`: a run lamp-tasks began goes to the nearest turn begun
    /// before it, within its minute ([`TURN_LASTS_MS`] from its first
    /// step), whose decision called one of [`RUNS_A_SKILL`] and that has no
    /// run yet; the newest run first, so a turn with two runs in its minute
    /// shows the newest. Two such turns in one minute never both take one
    /// run. No number joins them: lamp-skills runs the skill
    /// and lamp-tasks its task, neither knowing the turn.
    // ponytail: joined by time, so a trigger's run begun in that minute
    // would be taken for the turn's; carry the request in `skills/tasks`
    // if that is ever seen.
    fn runs_begun(&self) -> Vec<Option<SkillRun>> {
        let mut runs: Vec<Option<SkillRun>> = vec![None; self.entries.len()];
        let calls = |entry: &Entry| {
            entry.decision().is_some_and(|decision| {
                decision.kind == DecisionKind::Answered
                    && decision
                        .tools
                        .iter()
                        .any(|tool| RUNS_A_SKILL.contains(&tool.as_str()))
            })
        };
        for run in self.skill_runs.iter().rev().filter(|run| run.run.is_some()) {
            let turn = self
                .entries
                .iter()
                .enumerate()
                .filter(|(index, entry)| {
                    let start = entry.start();
                    runs[*index].is_none()
                        && entry.skill_run.is_none()
                        && calls(entry)
                        && run.at_unix_ms >= start
                        && run.at_unix_ms - start < TURN_LASTS_MS
                })
                .max_by_key(|(index, entry)| (entry.start(), *index))
                .map(|(index, _)| index);
            if let Some(turn) = turn {
                runs[turn] = Some(run.clone());
            }
        }
        runs
    }

    /// The skills' runs and answers kept, newest first (#7873).
    pub fn skill_runs(&self) -> Vec<SkillRun> {
        self.skill_runs.iter().rev().cloned().collect()
    }

    /// What `skills/tasks` said at `at` (#7873), when it checks: a run
    /// begun is a new one; its end goes to the run of its id; a hold, told
    /// or dropped to the skill's newest whose answer has not ended. One
    /// found nowhere is a new one: a read's answer has no run.
    pub fn skill_task(&mut self, news: SkillTask, at: u64) {
        if news.check().is_err() {
            return;
        }
        let found = match news.stage {
            SkillTaskStage::Started => None,
            SkillTaskStage::Ran | SkillTaskStage::Failed => self
                .skill_runs
                .iter()
                .rposition(|kept| kept.run.is_some() && kept.run == news.run),
            SkillTaskStage::Held | SkillTaskStage::Told | SkillTaskStage::Dropped => self
                .skill_runs
                .iter()
                .rposition(|kept| kept.skill == news.skill && kept.answer.is_none()),
        };
        let index = match found {
            Some(index) => index,
            None => {
                self.skill_runs.push_back(SkillRun {
                    skill: news.skill.clone(),
                    run: news.run.clone(),
                    at_unix_ms: at,
                    ..SkillRun::default()
                });
                while self.skill_runs.len() > TASKS_KEPT {
                    self.skill_runs.pop_front();
                }
                self.skill_runs.len() - 1
            }
        };
        let kept = &mut self.skill_runs[index];
        match news.stage {
            SkillTaskStage::Started => kept.engine = news.engine,
            SkillTaskStage::Ran | SkillTaskStage::Failed => kept.ended = Some((news.stage, at)),
            SkillTaskStage::Held => kept.held = news.gate,
            SkillTaskStage::Told | SkillTaskStage::Dropped => kept.answer = Some((news.stage, at)),
        }
    }

    /// Whether a kept turn handed `task` over.
    fn claimed(&self, task: u64) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.handed_task() == Some(task))
    }

    /// A card of its own for `task`, first seen at `at`, unless a kept turn
    /// handed it over or it has one (#9211): a task made outside a voice
    /// turn, by an app, a skill or a written request, shows too. A
    /// hand-over that names it later takes it back ([`Self::add`]).
    fn task_card(&mut self, task: u64, at: u64) {
        if self.entries.iter().any(|entry| entry.task() == Some(task)) {
            return;
        }
        self.entries.push_back(Entry {
            request: 0,
            steps: vec![(at, Step::Did(format!("task {task} seen")))],
            ended_at: None,
            agent: None,
            skill_run: None,
            own_task: Some(task),
        });
        self.let_go();
    }

    /// The task's agent, within [`TASKS_KEPT`] tasks. A task no kept turn handed
    /// over goes first, the lowest number first; then the lowest number,
    /// its agent kept with the turns that handed it over, so they still
    /// know how it ended. Only `tasks/status` news of a task no turn
    /// handed over (`listed`) is let go rather than push out one a turn
    /// did. A task seen again takes back what its turn kept of it.
    fn agent(&mut self, task: u64, listed: bool) -> Option<&mut Agent> {
        if !self.tasks.contains_key(&task) {
            let unclaimed = |timeline: &Self| {
                timeline
                    .tasks
                    .keys()
                    .copied()
                    .find(|kept| !timeline.claimed(*kept))
            };
            if listed
                && self.tasks.len() >= TASKS_KEPT
                && !self.claimed(task)
                && unclaimed(self).is_none()
            {
                return None;
            }
            while self.tasks.len() >= TASKS_KEPT {
                let Some(gone) = unclaimed(self).or_else(|| self.tasks.keys().next().copied())
                else {
                    break;
                };
                let agent = self.tasks.remove(&gone);
                for entry in &mut self.entries {
                    if entry.task() == Some(gone) {
                        entry.agent.clone_from(&agent);
                    }
                }
            }
            let kept = self
                .entries
                .iter()
                .rev()
                .find(|entry| entry.task() == Some(task))
                .and_then(|entry| entry.agent.clone());
            self.tasks.insert(task, kept.unwrap_or_default());
        }
        self.tasks.get_mut(&task)
    }

    /// A step of a task's agent: its words only with words on, each part
    /// cut; one of the same number replaces it. Past [`MOST_STEPS`] a call
    /// is only counted, and a reply or error is kept as its end (the
    /// newest), so the card still knows how it ended.
    pub fn step(&mut self, mut step: TaskStep) {
        step.tool = cut_whole_chars(&step.tool, NAME_BYTES).to_owned();
        step.engine = plain(&step.engine);
        if self.words {
            let most = match step.kind {
                StepKind::Reply | StepKind::Prompt => TASK_STEP_MOST_ANSWER_BYTES,
                StepKind::Call | StepKind::Error => STEP_WORD_BYTES,
            };
            step.args = cut_whole_chars(&step.args, STEP_WORD_BYTES).to_owned();
            step.result = cut_whole_chars(&step.result, most).to_owned();
        } else {
            step.args.clear();
            step.result.clear();
        }
        self.task_card(step.task, step.at_unix_ms);
        let Some(agent) = self.agent(step.task, false) else {
            return;
        };
        if agent.engine.is_empty() {
            agent.engine.clone_from(&step.engine);
        }
        match agent.steps.binary_search_by_key(&step.n, |kept| kept.n) {
            // The bus's copy has no words (#9211): one that comes after
            // the words socket's keeps the words it had.
            Ok(at) => {
                let kept = &agent.steps[at];
                if step.kind == kept.kind {
                    if step.args.is_empty() {
                        step.args.clone_from(&kept.args);
                    }
                    if step.result.is_empty() {
                        step.result.clone_from(&kept.result);
                    }
                }
                agent.steps[at] = step;
            }
            Err(at) if agent.steps.len() < MOST_STEPS => agent.steps.insert(at, step),
            Err(_) if step.kind == StepKind::Call => agent.more += 1,
            Err(_) => {
                if agent.end.as_ref().is_none_or(|end| end.n <= step.n) {
                    agent.end = Some(step);
                }
            }
        }
    }

    /// What `tasks/status` said at `at`, published once a second while the
    /// tasks part runs: a task it lists is going, one it lets go has
    /// settled.
    ///
    /// A task going (`tasks` or `unread`) that no kept turn handed over
    /// gets a card of its own ([`Self::task_card`], #9211); one only seen
    /// settled does not (it may be any task of the last two minutes).
    pub fn task_status(&mut self, status: TaskStatus, at: u64) {
        let going = status
            .tasks
            .iter()
            .map(|progress| (progress.task, plain(&progress.engine)))
            .chain(status.unread.iter().map(|task| (*task, String::new())));
        for (task, engine) in going.collect::<Vec<_>>() {
            self.task_card(task, at);
            if let Some(agent) = self.agent(task, true) {
                agent.seen_unix_ms = at;
                if !engine.is_empty() {
                    agent.engine = engine;
                }
            }
        }
        for settled in status.settled {
            if let Some(agent) = self.agent(settled.task, true) {
                agent.settled = Some((settled.state, settled.at_unix_ms));
                agent.engine = plain(&settled.engine);
            }
        }
    }

    /// A piece of `voice/heard` (`heard`) or `voice/said` at `at`, with its
    /// request: a finished one is a step. The second route says its reply
    /// in pieces, then an empty finished one (#9211): with words on, the
    /// pieces are gathered and are the said step's words, never `""`.
    pub fn speech(&mut self, heard: bool, speech: Speech, at: u64) {
        let Some(request) = speech.request else {
            return;
        };
        if !speech.finished {
            if !heard && self.words {
                let kept = self.replies.entry(request).or_default();
                if kept.chars().count() < WORD_CHARS {
                    kept.push_str(&speech.text);
                }
                while self.replies.len() > MOST_REPLIES {
                    self.replies.pop_first();
                }
            }
            return;
        }
        let gathered = self.replies.remove(&request).unwrap_or_default();
        let step = if heard {
            Step::Heard(self.words.then(|| cut(&speech.text)))
        } else {
            Step::Said(self.words.then(|| cut(&(gathered + &speech.text))))
        };
        self.add(request, at, step);
    }

    /// A line the lamp said (`voice/line`) at `at`: the lamp's whole reply
    /// to a request is its turn's OUT, with words on (#9211). A computer's
    /// or a skill's line has no request, and is no reply.
    pub fn line(&mut self, line: &SaidLine, at: u64) {
        if let (LineBy::Lamp, Some(request), true) = (line.by, line.request, self.words) {
            self.reply(request, at, &line.text);
        }
    }

    /// Take what `message` says of a turn, if anything.
    pub fn take(&mut self, message: &Message) {
        let at = message.header.at_unix_ms;
        let topic = message.header.topic.as_str();
        if Speech::TOPICS.contains(&topic) {
            if let Ok(speech) = message.parse::<Speech>() {
                self.speech(topic == Speech::TOPICS[0], speech, at);
            }
        } else if topic == SaidLine::TOPIC {
            if let Ok(line) = message.parse::<SaidLine>() {
                self.line(&line, at);
            }
        } else if topic == VoiceDecision::TOPIC {
            if let Ok(mut decision) = message.parse::<VoiceDecision>() {
                decision.tools.truncate(MOST_TOOLS);
                for tool in &mut decision.tools {
                    *tool = cut_whole_chars(tool, NAME_BYTES).to_owned();
                }
                decision.engine = decision.engine.as_deref().map(plain);
                decision.error = decision.error.as_deref().map(plain);
                self.add(decision.request, at, Step::Decided(decision));
            }
        } else if topic == TaskStep::TOPIC {
            if let Ok(step) = message.parse::<TaskStep>() {
                self.step(step);
            }
        } else if topic == VoiceExchange::TOPIC {
            // The bus never carries its words; none are taken from it.
            if let Ok(exchange) = message.parse::<VoiceExchange>() {
                self.exchanged(exchange.without_words(), at);
            }
        } else if topic == TaskStatus::TOPIC {
            if let Ok(status) = message.parse::<TaskStatus>() {
                self.task_status(status, at);
            }
        } else if topic == VoiceTurn::TOPIC {
            if let Ok(turn) = message.parse::<VoiceTurn>() {
                self.add(turn.request, at, Step::Understood(turn.verdict));
            }
        } else if topic == Light::TOPICS[0] {
            // Asked for again each second: only a change is a thing done.
            let Ok(light) = message.parse::<Light>() else {
                return;
            };
            if self.light.as_ref() == Some(&light) {
                return;
            }
            let did = if light.on {
                format!("light {} at {}", plain(&light.colour), light.level)
            } else {
                "light off".to_owned()
            };
            self.light = Some(light);
            self.did(at, did);
        } else if topic == SkillTask::TOPIC {
            if let Ok(news) = message.parse::<SkillTask>() {
                self.skill_task(news, at);
            }
        } else if topic == SkillEvent::TOPIC
            && let Ok(event) = message.parse::<SkillEvent>()
        {
            let stage = match (event.stage, event.allowed) {
                (SkillStage::Triggered, _) => "triggered",
                (SkillStage::Asked, _) => "asked",
                (SkillStage::Answered, Some(false)) => "not allowed",
                (SkillStage::Answered, _) => "allowed",
                (SkillStage::Done, _) => "done",
            };
            self.did(at, format!("skill {} {stage}", plain(&event.skill)));
        }
    }

    /// A line from lamp-peek's words socket (#9211, [`crate::words`]): a
    /// turn's exchange or a task's step with its words, as
    /// `{"topic":…,"message":…}`. Taken only with words on, and only when
    /// its message checks; anything else is dropped.
    pub fn take_words(&mut self, line: &[u8], at: u64) {
        if !self.words {
            return;
        }
        let Ok(line) = serde_json::from_slice::<serde_json::Value>(line) else {
            return;
        };
        let message = line["message"].clone();
        match line["topic"].as_str() {
            Some(VoiceExchange::TOPIC) => {
                if let Ok(exchange) = serde_json::from_value::<VoiceExchange>(message)
                    && exchange.check().is_ok()
                {
                    self.exchanged(exchange, at);
                }
            }
            Some(TaskStep::TOPIC) => {
                if let Ok(step) = serde_json::from_value::<TaskStep>(message)
                    && step.check().is_ok()
                {
                    self.step(step);
                }
            }
            _ => {}
        }
    }

    /// A turn's exchange at `at` (#9211): its calls' names cut, its words
    /// dropped unless words are on. It comes twice in monitor mode, from
    /// the bus with no words and from the words socket with them, in
    /// either order: the one with words stays.
    pub fn exchanged(&mut self, mut exchange: VoiceExchange, at: u64) {
        exchange.calls.truncate(lamp_msgs::EXCHANGE_MOST_CALLS);
        for call in &mut exchange.calls {
            call.name = plain(&call.name);
        }
        if !self.words {
            exchange = exchange.without_words();
        }
        let request = exchange.request;
        let worded = exchange != exchange.clone().without_words();
        let kept = self
            .entries
            .iter_mut()
            .rev()
            .find(|entry| entry.request == request && at.abs_diff(entry.start()) < TURN_LASTS_MS)
            .and_then(|entry| {
                entry.steps.iter_mut().find_map(|(_, step)| match step {
                    Step::Exchanged(kept) => Some(kept),
                    _ => None,
                })
            });
        match kept {
            Some(kept) if worded => *kept = exchange,
            Some(_) => {}
            None => self.add(request, at, Step::Exchanged(exchange)),
        }
    }

    /// A step of `request` at `at`: of its turn, or of a new one.
    pub fn add(&mut self, request: u64, at: u64, step: Step) {
        let ends = matches!(
            step,
            Step::Said(_) | Step::Understood(TurnVerdict::HeldBack)
        );
        let found = self.entries.iter_mut().rev().find(|entry| {
            entry.own_task.is_none()
                && entry.request == request
                && at.abs_diff(entry.start()) < TURN_LASTS_MS
        });
        let entry = match found {
            Some(entry) => entry,
            None => {
                self.entries.push_back(Entry {
                    request,
                    steps: Vec::new(),
                    ended_at: None,
                    agent: None,
                    skill_run: None,
                    own_task: None,
                });
                self.let_go();
                self.entries.back_mut().expect("just pushed")
            }
        };
        if ends {
            entry.ended_at = Some(entry.ended_at.map_or(at, |ended| ended.max(at)));
        }
        // One OUT a turn (#9211): a second reply's end, or the whole line
        // after its pieces, joins the words said already.
        if let Step::Said(words) = &step
            && let Some(said) = entry.steps.iter_mut().find_map(|(_, kept)| match kept {
                Step::Said(said) => Some(said),
                _ => None,
            })
        {
            join(said, words.as_deref());
            return;
        }
        let task = entry.task();
        entry.steps.push((at, step));
        let handed = entry.handed_task();
        if entry.task() != task {
            // What it kept of another task's agent is not this one's.
            entry.agent = None;
        }
        // A task's own card, not yet kept, goes once a turn's hand-over
        // names its task: the turn's card shows it.
        if let Some(handed) = handed {
            let stored = &self.stored;
            self.entries
                .retain(|entry| entry.own_task != Some(handed) || stored.contains(&entry.id()));
        }
    }

    /// The lamp's whole reply to `request`, `text`, at `at` (`voice/line`):
    /// its turn's OUT, joined to what it said already, or its said step
    /// when none came yet. Its turn is the newest of that request begun
    /// before it, however long the reply played.
    fn reply(&mut self, request: u64, at: u64, text: &str) {
        let Some(entry) = self.entries.iter_mut().rev().find(|entry| {
            entry.own_task.is_none() && entry.request == request && entry.start() <= at
        }) else {
            return;
        };
        let text = cut(text);
        match entry.steps.iter_mut().find_map(|(_, kept)| match kept {
            Step::Said(said) => Some(said),
            _ => None,
        }) {
            Some(said) => join(said, Some(&text)),
            None => {
                entry.steps.push((at, Step::Said(Some(text))));
                entry.ended_at = Some(entry.ended_at.map_or(at, |ended| ended.max(at)));
            }
        }
    }

    /// What the lamp did at `at`, in the newest turn that holds it.
    pub fn did(&mut self, at: u64, what: String) {
        if let Some(entry) = self.entries.iter_mut().rev().find(|entry| entry.holds(at)) {
            entry.steps.push((at, Step::Did(what)));
        }
    }
}

/// `more` words said joined to those `kept` (#9211): taken when none were
/// kept, left when they are in them already, the kept ones when they hold
/// them, else after them; cut to [`WORD_CHARS`]. Without words, none.
fn join(kept: &mut Option<String>, more: Option<&str>) {
    let Some(more) = more.map(str::trim).filter(|more| !more.is_empty()) else {
        return;
    };
    let joined = match kept.as_deref().map(str::trim) {
        None | Some("") => more.to_owned(),
        Some(old) if old.contains(more) => return,
        Some(old) if more.contains(old) => more.to_owned(),
        Some(old) => format!("{old} {more}"),
    };
    *kept = Some(cut(&joined));
}

/// `text` cut to [`WORD_CHARS`], with a mark when it was.
fn cut(text: &str) -> String {
    let mut chars = text.chars();
    let mut cut: String = chars.by_ref().take(WORD_CHARS).collect();
    if chars.next().is_some() {
        cut.push('…');
    }
    cut
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_500_turns_are_kept() {
        assert_eq!((KEPT, TASKS_KEPT), (500, 30));
        let mut timeline = Timeline::new(false);
        for request in 1..=KEPT as u64 + 10 {
            timeline.add(request, request * 10, Step::Heard(None));
        }
        let newest = timeline.newest();
        assert_eq!(newest.len(), KEPT);
        assert_eq!(newest[0].request, KEPT as u64 + 10);
        assert_eq!(newest[KEPT - 1].request, 11);
    }

    /// #9211: a turn is sent to the kept history once, when it is over: a
    /// turn said at once; a handed one when its task's agent ends, with
    /// that agent; one that never ended once quiet for over
    /// [`crate::page::STALE_MS`]. Turns read back are shown and never sent
    /// again, and without a history nothing is sent.
    #[test]
    fn a_turn_is_kept_once_when_it_is_over() {
        let (sender, kept) = std::sync::mpsc::sync_channel(crate::history::QUEUE);
        let mut timeline = Timeline::new(true);
        let back = Entry {
            request: 1,
            steps: vec![(500, Step::Heard(Some("from before".into())))],
            ended_at: Some(600),
            agent: None,
            skill_run: Some(SkillRun {
                skill: "wave".into(),
                ..SkillRun::default()
            }),
            own_task: None,
        };
        timeline.keep_history(sender, vec![back.clone()], Arc::default());
        assert_eq!(timeline.newest(), [back]);
        timeline.add(2, 1_000, Step::Heard(Some("hello".into())));
        timeline.add(2, 1_500, Step::Said(Some("hi".into())));
        timeline.add(3, 2_000, Step::Heard(None));
        timeline.add(
            4,
            3_000,
            Step::Decided(VoiceDecision::handed(
                4,
                9,
                Some("openclaw"),
                HandStage::Started,
            )),
        );
        timeline.add(4, 3_100, Step::Said(None));
        timeline.store_finished(4_000);
        let sent: Vec<Entry> = kept.try_iter().collect();
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].request, 2);
        assert_eq!(sent[0].steps[0].1, Step::Heard(Some("hello".into())));
        timeline.store_finished(4_000);
        assert_eq!(kept.try_iter().count(), 0);
        // Task 9 ends: its turn goes, with its agent.
        timeline.task_status(settled(9, 5_000), 5_000);
        timeline.store_finished(5_000);
        let sent: Vec<Entry> = kept.try_iter().collect();
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].request, 4);
        assert!(sent[0].agent.as_ref().is_some_and(Agent::ended));
        // Turn 3 never ended: kept once quiet past STALE_MS.
        timeline.store_finished(2_000 + crate::page::STALE_MS);
        assert_eq!(kept.try_iter().count(), 0);
        timeline.store_finished(2_001 + crate::page::STALE_MS);
        let sent: Vec<u64> = kept.try_iter().map(|entry| entry.request).collect();
        assert_eq!(sent, [3]);
        // Without a history, nothing is sent and nothing is kept.
        let mut timeline = Timeline::new(false);
        timeline.add(5, 1_000, Step::Said(None));
        timeline.store_finished(1_000 + crate::page::STALE_MS * 2);
        assert!(timeline.stored.is_empty());
    }

    #[test]
    fn what_the_lamp_did_goes_to_the_turn_that_holds_it() {
        let mut timeline = Timeline::new(false);
        timeline.did(500, "light red at 2".into());
        timeline.add(4, 1_000, Step::Heard(None));
        timeline.did(1_200, "light blue at 3".into());
        timeline.add(4, 1_500, Step::Said(None));
        timeline.did(2_000, "light off".into());
        let newest = timeline.newest();
        assert_eq!(
            newest[0].steps,
            vec![
                (1_000, Step::Heard(None)),
                (1_200, Step::Did("light blue at 3".into())),
                (1_500, Step::Said(None)),
            ]
        );
        // A turn held back ends there too.
        timeline.add(5, 3_000, Step::Understood(TurnVerdict::HeldBack));
        timeline.did(3_100, "skill wave done".into());
        assert_eq!(timeline.newest()[0].steps.len(), 1);
    }

    #[test]
    fn a_number_seen_again_much_later_is_another_turn() {
        let mut timeline = Timeline::new(false);
        timeline.add(1, 1_000, Step::Heard(None));
        timeline.add(1, 1_000 + TURN_LASTS_MS, Step::Heard(None));
        assert_eq!(timeline.newest().len(), 2);
    }

    fn speech(text: &str, finished: bool, request: u64) -> Speech {
        Speech {
            text: text.into(),
            finished,
            locale: None,
            request: Some(request),
        }
    }

    fn line(text: &str, by: LineBy, request: Option<u64>) -> SaidLine {
        SaidLine {
            text: text.into(),
            by,
            source: lamp_msgs::LineSource::Reply,
            app: None,
            request,
            cut: false,
            scope: None,
        }
    }

    /// Each said step of `request`'s turn, its words.
    fn said(timeline: &Timeline, request: u64) -> Vec<Option<String>> {
        timeline
            .newest()
            .into_iter()
            .filter(|entry| entry.request == request)
            .flat_map(|entry| entry.steps)
            .filter_map(|(_, step)| match step {
                Step::Said(words) => Some(words),
                _ => None,
            })
            .collect()
    }

    /// #9211, Leo's OUT `""` on 52e6: the second route says its reply in
    /// pieces, then an empty finished one, which was all peek kept. The
    /// pieces are the OUT now; the whole reply on `voice/line` joins it
    /// once, or is the OUT where no piece came (the Live route's line); a
    /// skill's line is no reply; and without words none is kept.
    #[test]
    fn the_out_line_is_the_reply_from_its_pieces_or_its_line_never_empty() {
        let mut timeline = Timeline::new(true);
        timeline.speech(true, speech("what's the weather", true, 3), 1_000);
        timeline.speech(false, speech("It is ", false, 3), 1_500);
        timeline.speech(false, speech("sunny.", false, 3), 1_600);
        timeline.speech(false, speech("", true, 3), 1_700);
        assert_eq!(said(&timeline, 3), [Some("It is sunny.".to_owned())]);
        timeline.line(&line("It is sunny.", LineBy::Lamp, Some(3)), 1_800);
        assert_eq!(said(&timeline, 3), [Some("It is sunny.".to_owned())]);
        // A second reply to the same request joins the first.
        timeline.line(&line("Take a hat.", LineBy::Lamp, Some(3)), 1_900);
        assert_eq!(
            said(&timeline, 3),
            [Some("It is sunny. Take a hat.".to_owned())]
        );
        // Only an empty end, then the line: the line is the OUT.
        timeline.speech(true, speech("tell me a joke", true, 4), 2_000);
        timeline.speech(false, speech("", true, 4), 2_500);
        assert_eq!(said(&timeline, 4), [Some(String::new())]);
        timeline.line(
            &line("Why did the lamp blink?", LineBy::Lamp, Some(4)),
            2_600,
        );
        assert_eq!(
            said(&timeline, 4),
            [Some("Why did the lamp blink?".to_owned())]
        );
        // The line before any end: one said step, its end joins it.
        timeline.speech(true, speech("hello", true, 5), 3_000);
        timeline.line(&line("Hi there.", LineBy::Lamp, Some(5)), 3_400);
        timeline.speech(false, speech("", true, 5), 3_500);
        assert_eq!(said(&timeline, 5), [Some("Hi there.".to_owned())]);
        // A skill's line is no reply.
        timeline.line(&line("Stretch!", LineBy::Skill, None), 3_600);
        assert!(!format!("{:?}", timeline.newest()).contains("Stretch"));
        // Without words: none gathered, none kept.
        let mut off = Timeline::new(false);
        off.speech(true, speech("hello", true, 6), 1_000);
        off.speech(false, speech("Hi ", false, 6), 1_100);
        off.speech(false, speech("", true, 6), 1_200);
        off.line(&line("Hi there.", LineBy::Lamp, Some(6)), 1_300);
        assert_eq!(said(&off, 6), [None]);
        assert!(off.replies.is_empty());
    }

    /// #9211, tasks 102 and 103 on 52e6: a task going that no voice turn
    /// handed over has a card of its own, with its engine; a hand-over that
    /// names one later takes it to its turn's card; settled, its card is
    /// over and kept. A task only seen settled gets none.
    #[test]
    fn a_task_made_outside_a_voice_turn_has_its_own_card() {
        let (sender, kept) = std::sync::mpsc::sync_channel(crate::history::QUEUE);
        let mut timeline = Timeline::new(false);
        timeline.keep_history(sender, Vec::new(), Arc::default());
        let progress = lamp_msgs::TaskProgress {
            task: 102,
            engine: "hermes".into(),
            state: AgentState::Working,
            working_s: Some(30),
            last_active_unix_ms: None,
            read_unix_ms: 5_000,
            changes: 0,
            changed: false,
            new_share: 0.0,
            signs: Vec::new(),
            signs_seen: Vec::new(),
        };
        let mut status = settled(90, 4_000);
        status.tasks = vec![progress];
        status.unread = vec![103];
        timeline.task_status(status, 5_000);
        let own: Vec<Option<u64>> = timeline
            .newest()
            .iter()
            .map(|entry| entry.own_task)
            .collect();
        assert_eq!(own, [Some(103), Some(102)]);
        let card = timeline.newest().pop().unwrap();
        assert_eq!(
            card.agent.as_ref().map(|agent| agent.engine.as_str()),
            Some("hermes")
        );
        assert_eq!(card.id(), "task-102-5000");
        let html = crate::page::timeline(
            &timeline.newest(),
            &crate::turns::Snapshot::default(),
            false,
        );
        assert!(html.contains("Hermes · task 102"), "{html}");
        assert!(html.contains("not a voice turn"), "{html}");
        assert!(!html.contains(crate::page::NO_DECISION), "{html}");
        // A hand-over naming 103: its turn shows it, its own card goes.
        timeline.add(
            7,
            6_000,
            Step::Decided(VoiceDecision::handed(
                7,
                103,
                Some("openclaw"),
                HandStage::Started,
            )),
        );
        let newest = timeline.newest();
        assert_eq!(newest.len(), 2);
        assert_eq!(newest[0].task(), Some(103));
        assert_eq!(newest[0].own_task, None);
        // Task 102 settles: its card is over, and kept.
        timeline.task_status(
            TaskStatus {
                settled: vec![lamp_msgs::TaskSettled {
                    task: 102,
                    engine: "hermes".into(),
                    state: AgentState::Idle,
                    settled: true,
                    at_unix_ms: 9_000,
                }],
                ..settled(90, 4_000)
            },
            9_000,
        );
        timeline.store_finished(9_500);
        let sent: Vec<Option<u64>> = kept.try_iter().map(|entry| entry.own_task).collect();
        assert_eq!(sent, [Some(102)]);
    }

    /// #9211: what the lamp did never joins a task's own card.
    #[test]
    fn what_the_lamp_did_never_joins_a_tasks_card() {
        let mut timeline = Timeline::new(false);
        timeline.task_card(55, 1_000);
        timeline.did(1_200, "light blue at 3".into());
        assert_eq!(timeline.newest()[0].steps.len(), 1);
    }

    fn settled(task: u64, at: u64) -> TaskStatus {
        TaskStatus {
            store_id: "0123456789abcdef0123456789abcdef".into(),
            run: 1,
            tasks: Vec::new(),
            unread: Vec::new(),
            settled: vec![lamp_msgs::TaskSettled {
                task,
                engine: "openclaw".into(),
                state: AgentState::Idle,
                settled: true,
                at_unix_ms: at,
            }],
        }
    }

    /// A turn whose task settled keeps how it ended after the task leaves
    /// the newest [`TASKS_KEPT`] tasks, and tasks the tasks part lists that no
    /// turn handed over never push out one a turn did.
    #[test]
    fn a_handed_turn_keeps_its_tasks_end_past_the_kept_tasks() {
        let mut timeline = Timeline::new(false);
        timeline.add(1, 1_000, Step::Heard(None));
        timeline.add(
            1,
            1_100,
            Step::Decided(VoiceDecision::handed(
                1,
                5,
                Some("openclaw"),
                lamp_msgs::HandStage::Started,
            )),
        );
        timeline.add(1, 1_200, Step::Said(None));
        timeline.task_status(settled(5, 9_000), 9_000);
        // Tasks no turn handed over, listed by the tasks part: task 5
        // stays.
        for task in 100..100 + 2 * TASKS_KEPT as u64 {
            timeline.task_status(settled(task, 10_000), 10_000);
        }
        assert!(timeline.tasks.contains_key(&5));
        let agent = timeline.newest()[0].agent.clone().expect("its agent");
        assert_eq!(agent.settled, Some((AgentState::Idle, 9_000)));
        // More turns' tasks than are kept, then an agent's steps of a task
        // no kept turn handed over yet: task 5 goes, its turn keeps its end.
        for request in 2..=TASKS_KEPT as u64 {
            let at = request * 2_000;
            timeline.add(
                request,
                at,
                Step::Decided(VoiceDecision::handed(
                    request,
                    request + 1_000,
                    Some("openclaw"),
                    lamp_msgs::HandStage::Started,
                )),
            );
            timeline.task_status(settled(request + 1_000, at), at);
        }
        for task in 2_000..2_002 {
            timeline.step(TaskStep {
                task,
                engine: "openclaw".into(),
                n: 1,
                at_unix_ms: 70_000,
                kind: StepKind::Call,
                tool: "look".into(),
                args: String::new(),
                result: String::new(),
                ok: None,
                store_id: None,
            });
        }
        assert!(!timeline.tasks.contains_key(&5));
        let first = timeline
            .newest()
            .into_iter()
            .find(|entry| entry.request == 1);
        let agent = first.and_then(|entry| entry.agent).expect("its kept agent");
        assert!(agent.ended());
        assert_eq!(agent.ended_at(), Some(9_000));
    }

    fn exchange(request: u64, words: bool) -> VoiceExchange {
        let of = lamp_msgs::ExchangeWords::of;
        let exchange = VoiceExchange {
            request,
            calls: vec![lamp_msgs::ExchangeCall {
                name: "weather".into(),
                args: Some(of("{}")),
                result: Some(of("Warm")),
            }],
            words_ms: Some(300),
            cue_ms: None,
            chat_first_ms: Some(900),
            first_answer_audio_ms: Some(1_400),
            sent: Some(of("Weather?")),
            reply: Some(of("Warm today.")),
        };
        if words {
            exchange
        } else {
            exchange.without_words()
        }
    }

    fn exchanged(timeline: &Timeline) -> Option<VoiceExchange> {
        timeline.newest().first().and_then(|entry| {
            entry.steps.iter().find_map(|(_, step)| match step {
                Step::Exchanged(exchange) => Some(exchange.clone()),
                _ => None,
            })
        })
    }

    /// #9211: an exchange comes from the bus with no words and from the
    /// words socket with them, in either order; the words stay, once.
    /// Without words on, none are kept even from the socket.
    #[test]
    fn an_exchanges_words_stay_whichever_copy_comes_first() {
        for socket_first in [true, false] {
            let mut timeline = Timeline::new(true);
            timeline.add(3, 1_000, Step::Heard(None));
            let line = format!(
                "{{\"topic\":\"voice/exchange\",\"message\":{}}}",
                serde_json::to_string(&exchange(3, true)).unwrap()
            );
            if socket_first {
                timeline.take_words(line.as_bytes(), 1_500);
                timeline.exchanged(exchange(3, false), 1_510);
            } else {
                timeline.exchanged(exchange(3, false), 1_500);
                timeline.take_words(line.as_bytes(), 1_510);
            }
            assert_eq!(exchanged(&timeline), Some(exchange(3, true)));
            let count = timeline.newest()[0]
                .steps
                .iter()
                .filter(|(_, step)| matches!(step, Step::Exchanged(_)))
                .count();
            assert_eq!(count, 1);
        }
        let mut timeline = Timeline::new(false);
        let line = format!(
            "{{\"topic\":\"voice/exchange\",\"message\":{}}}",
            serde_json::to_string(&exchange(4, true)).unwrap()
        );
        timeline.take_words(line.as_bytes(), 1_500);
        timeline.exchanged(exchange(4, true), 1_510);
        assert_eq!(exchanged(&timeline), Some(exchange(4, false)));
    }

    fn step(n: u32, kind: StepKind, result: &str) -> TaskStep {
        TaskStep {
            task: 5,
            engine: "openclaw".into(),
            n,
            at_unix_ms: 2_000 + u64::from(n),
            kind,
            tool: if kind == StepKind::Call {
                "exec".into()
            } else {
                String::new()
            },
            args: String::new(),
            result: result.into(),
            ok: None,
            store_id: None,
        }
    }

    /// #9211: a task's prompt (step 0) is shown but ends nothing; a reply
    /// is kept to 4 KB, not 120 bytes; a step's words stay when its bus
    /// copy, with none, comes after the words socket's.
    #[test]
    fn a_prompt_ends_nothing_and_a_reply_keeps_its_answer() {
        let mut timeline = Timeline::new(true);
        timeline.step(step(0, StepKind::Prompt, "Find three papers."));
        let agent = &timeline.tasks[&5];
        assert!(!agent.ended());
        assert_eq!(agent.ended_at(), None);
        let answer = "\u{e9}".repeat(1_000);
        timeline.step(step(1, StepKind::Reply, &answer));
        timeline.step(step(1, StepKind::Reply, ""));
        let agent = &timeline.tasks[&5];
        assert_eq!(agent.steps[0].result, "Find three papers.");
        assert_eq!(agent.steps[1].result, answer);
        assert!(agent.ended());
        // A call's result stays cut at 120 bytes.
        timeline.step(step(2, StepKind::Call, &"x".repeat(500)));
        assert_eq!(timeline.tasks[&5].steps[2].result.len(), STEP_WORD_BYTES);
    }

    #[test]
    fn words_are_cut() {
        let long = "a".repeat(WORD_CHARS + 5);
        let cut = cut(&long);
        assert_eq!(cut.chars().count(), WORD_CHARS + 1);
        assert!(cut.ends_with('…'));
    }
}
