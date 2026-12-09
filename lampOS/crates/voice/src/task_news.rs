//! News from the agents the lamp handed work to (`docs/tasks.md`, "Telling
//! the person").
//!
//! The lamp is the person's chief of staff: it hands work to Claude Code or
//! Codex on another computer ([`crate::agent_tasks`]) and tells the person
//! when the work comes back, unasked, the way someone at the next desk
//! would: "Oh, Claude Code just finished the names you asked for." The
//! tasks part watches each task handed over (unless `lamp-tasks serve --no-watch`)
//! and keeps what its agent came back with once it has finished, stopped,
//! or stopped to ask something. A thread of the voice's own reads that
//! every ten seconds, and at once when `tasks/status` lists a task newly
//! settled (#560), and offers each piece of news once; the coordinator
//! tells it at a good moment (someone there, nothing being said, the room
//! not busy) as a turn the lamp begins itself, and marks it told. What was
//! told is kept in a file, so a restart does not tell it again.
//!
//! On whenever the tasks part is ([`crate::agent_tasks::ENVIRONMENT`]).
//! `LAMP_TASKS_TOLD` names the file of what was told, [`DEFAULT_TOLD`]
//! unless set.
//!
//! **Progress** while an agent works (#732, #752) is told too, only with
//! [`PROGRESS_ENVIRONMENT`] `on`: the policy decides on `policy/decisions`
//! whether a change of the agent's progress line is worth telling now
//! (`lamp-policy --progress --act progress`), and a `say_now` that is fresh,
//! of this store and about the newest change on `tasks/status` is fetched
//! (`get_progress`) and offered here like any other news, under the same
//! gates.
//!
//! Tasks marked `no_news` stay available to explicit task reads and their
//! delivery bridge, but never become unsolicited news here, including progress.
use crate::skill_words::{NewsWords, fill};
use lamp_bus::{Bus, Subscriber};
use lamp_msgs::{AgentState, Decision, Sign, TaskStatus};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Where the coordinator reads the file of what was told.
pub const TOLD_ENVIRONMENT: &str = "LAMP_TASKS_TOLD";
/// `skill`: news of work finished, stopped or asking waits for a skill's
/// `from: tasks` ask, at most [`crate::say::SKILL_WAITS_US`], and is then
/// told with its ticket, or by the voice itself (#939, (c)). Progress is
/// the Policy's to time already, and is told as it was.
pub const BY_SKILL_ENVIRONMENT: &str = "LAMP_TASK_NEWS";

/// Whether news waits for a skill ([`BY_SKILL_ENVIRONMENT`]).
pub fn by_skill() -> bool {
    std::env::var(BY_SKILL_ENVIRONMENT).as_deref() == Ok("skill")
}
pub const DEFAULT_TOLD: &str = "/var/lib/lampOS/voice/tasks-told";
/// How often the tasks part is read.
const READ_EVERY: Duration = Duration::from_secs(10);
/// Each request to the tasks part, connecting included.
const ASK_DEADLINE: Duration = Duration::from_millis(1_500);
/// News older than this is not told unasked: the day it belonged to is over.
const OLDEST_MS: u64 = 12 * 3_600_000;
/// Within this the work has "just" finished; after it, it finished earlier.
const JUST_MS: u64 = 10 * 60_000;
/// The most of an agent's answer put before the model.
pub(crate) const MOST_ANSWER_CHARS: usize = 1_200;
/// The most of the task's own words.
pub(crate) const MOST_TASK_CHARS: usize = 300;
/// When a note is too long, the task's words are cut to this many first:
/// the person knows their task from a few words, and the gist is in the
/// answer. With a task of 300 characters the note kept 163 bytes of a
/// long answer; on lamp-4ace on 2026-10-15 at 08:02 the lamp then told a
/// 300-word story as only "the rest is waiting on your computer" (#757).
const TASK_CHARS_KEPT_FIRST: usize = 100;
/// At most this many finished tasks are told in one turn
/// ([`TaskNews::tell_together`]): one sentence each, from one note.
pub const TOGETHER_MOST: usize = 3;
/// Told together, each task's words are kept to this many characters: what
/// it was, for the person to know it by.
const TOGETHER_TASK_CHARS: usize = 60;
/// Told together, each answer keeps at least this many characters, or
/// fewer tasks are told together: less is no gist. One note holds
/// `lamp_gemini::wire::MAX_NOTE_BYTES`.
const TOGETHER_ANSWER_LEAST: usize = 120;
/// Nothing said by or to the lamp for this long before news is told.
pub const QUIET_US: u64 = 15_000_000;
/// News of a task's agent that settled waits for a quiet moment at most
/// this long from when it came in (#8240; ten minutes since #8783, the
/// product owner's rule of 26 Nov: the lamp never talks into people's
/// talk, and others' talk still never holds it for good). Past it, it is
/// its one short line only ([`News::short`]), at the first pause of
/// [`LONG_PAUSE_US`] in anyone's speech, a busy room no longer holding it,
/// never over the lamp's own words. Before that, the lamp answering
/// someone ("Hey Lamp, ...") tells it right after, as "By the way, ..."
/// ([`TaskNews::overdue`]). Only with someone there now
/// ([`someone_there`]); else it waits.
pub const WAITS_AT_MOST: Duration = Duration::from_secs(10 * 60);
/// News is told only at a pause this long in people's talk: nobody heard
/// speaking, and no turn, for as long (#8783: a breath between two
/// people's lines, or a person listening on a call, is not a pause to talk
/// into); [`talk_paused`]. After the lamp answered someone, its own pause
/// ([`PAUSE_US`]) is enough: they are talking to it.
pub const LONG_PAUSE_US: u64 = 5_000_000;
/// A finished answer this short (in characters, whole) is one short line
/// already: past [`WAITS_AT_MOST`] it is told as it is, with no short line
/// first.
pub const SHORT_FITS_CHARS: usize = 80;
/// The short lines said to a room still talking past [`WAITS_AT_MOST`]:
/// fixed, one for each kind of news, never the agent's answer.
pub const SHORT_DONE: &str = "Excuse me: the work you handed over is done.";
pub const SHORT_ASKING: &str = "Excuse me: the work you handed over needs your answer.";
pub const SHORT_STOPPED: &str = "Excuse me: the work you handed over has stopped.";
/// A room busy with other people's talk holds news only until the talk is
/// over: nobody heard speaking and no turn for this long (#8783). The room
/// itself stays busy 30 s (`body_link`'s forget), past the
/// [`HEARD_WITHIN_US`] the speakers count as there for, so news after a
/// talk with no face in view would wait for the next voice.
pub const TALK_OVER_US: u64 = 10_000_000;
const _: () = assert!(TALK_OVER_US > LONG_PAUSE_US && TALK_OVER_US < HEARD_WITHIN_US);
/// The short lines said right after the lamp answered someone while the
/// news waited (#8783), one for each of the lines above.
pub const BY_THE_WAY_DONE: &str = "By the way, the work you handed over is done.";
pub const BY_THE_WAY_ASKING: &str = "By the way, the work you handed over needs your answer.";
pub const BY_THE_WAY_STOPPED: &str = "By the way, the work you handed over has stopped.";
/// `on`: news is told at the first pause of [`PAUSE_US`] instead of after
/// [`QUIET_US`] with no turn (#560). The first builder's bound (20:49 on
/// #560): a person at the lamp who handed work to it hears the result
/// within 20 s of the agent settling, at their first pause of at least 1 s
/// if they are talking. Read at start; off unless set.
pub const AT_PAUSE_ENVIRONMENT: &str = "LAMP_TASK_NEWS_AT_PAUSE";
/// The pause news waits for with [`AT_PAUSE_ENVIRONMENT`] after someone
/// spoke: nobody heard speaking for this long, and the turn over as long,
/// as a due reminder waits (`coordinator::reminder_quiet`).
pub const PAUSE_US: u64 = 1_000_000;
/// After the lamp's own words, news waits this long with nobody starting:
/// 1 s after the lamp stops is the person's turn to answer it, not a pause
/// (someone answering begins 0.2 to 1.5 s after), and a friend with news
/// lets them have it (the first builder on #1161).
pub const AFTER_LAMP_US: u64 = 3_000_000;
/// Speech heard this soon after the lamp's own words stop is their tail,
/// not someone starting: the detector fires on the lamp's own cancelled
/// voice, and the microphone took up to 270 ms to fall back to its floor
/// after a reply (`duplex-listening.md`). The duplex mask's wait before it
/// hears anyone in the clear (`Hearing::clear_after_blocks`, 10 ms each).
pub const LAMP_TAIL_US: u64 =
    lamp_audio::duplex::Hearing::EVALUATED.clear_after_blocks as u64 * 10_000;

/// `on`: settled news (done, failed, stopped, or waiting for the person)
/// taken to tell but not heard whole is told once more (#4342). On
/// lamp-c0a4 a task's done news rode on a `check_agent_task` answer that
/// the person cut short (`user_interrupted`); the answer had kept it as
/// told already, the Task news skill's ask expired, and the person never
/// heard it. With this on, such news is told once more, by the voice, at
/// the next quiet pause: nothing said by or to the lamp for [`QUIET_US`]
/// (no conversation going on, whatever [`AT_PAUSE_ENVIRONMENT`] says),
/// someone there, within [`RETELL_WITHIN_MS`] of the work settling. Not
/// heard whole again, it is never told again unasked: two tries at most,
/// the first one included. It stays answerable by `check_agent_task` and
/// `tasks_now`. Progress and a sign-in's news are never told again this
/// way. Read at start; off unless set.
pub const RETELL_ENVIRONMENT: &str = "LAMP_TASK_NEWS_RETELL";
/// News is told once more only within this of its work settling
/// ([`RETELL_ENVIRONMENT`]): later, the moment it belonged to has passed.
pub const RETELL_WITHIN_MS: u64 = 30 * 60_000;

/// Whether news not heard whole is told once more
/// ([`RETELL_ENVIRONMENT`]): `on`, and nothing else.
pub fn retell_on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// Whether the news `key` may be told once more ([`RETELL_ENVIRONMENT`]):
/// a settled observation or a hand-over that failed; never progress (the
/// Policy's to time, and old once missed) nor a sign-in's question (asked
/// again its own way, `crate::sign_in::AskAgain`).
fn retellable(key: &str) -> bool {
    !crate::sign_in::is_news(key) && !key.contains(":progress-") && News::task_of(key).is_some()
}

thread_local! {
    /// The news whose turn was cut short ([`cut_short`]), for the
    /// coordinator to hand to [`TaskNews::not_heard`] at its next tick: a
    /// reply is let go in many places that hold no task news. Of the
    /// coordinator's own thread.
    static CUT_SHORT: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The news `keys` a turn was telling when it was cut short.
pub(crate) fn cut_short(keys: &[String]) {
    CUT_SHORT.with(|cut| cut.borrow_mut().extend(keys.iter().cloned()));
}

/// The news cut short since the last call ([`cut_short`]).
pub(crate) fn take_cut_short() -> Vec<String> {
    CUT_SHORT.with(|cut| std::mem::take(&mut *cut.borrow_mut()))
}

thread_local! {
    /// The news whose telling began ([`begun`]), for the coordinator to
    /// hand to [`TaskNews::begun`] at its next tick. Of the coordinator's
    /// own thread.
    static BEGUN: std::cell::RefCell<Vec<(u64, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The news `keys` the voice's `request` began to tell: its words reached
/// the speaker (#6530), heard whole or not.
pub(crate) fn begun(request: u64, keys: &[String]) {
    BEGUN.with(|begun| {
        begun
            .borrow_mut()
            .extend(keys.iter().map(|key| (request, key.clone())));
    });
}

/// The news begun since the last call ([`begun`]), each with its request.
pub(crate) fn take_begun() -> Vec<(u64, String)> {
    BEGUN.with(|begun| std::mem::take(&mut *begun.borrow_mut()))
}

/// Whether news is told at the first pause ([`AT_PAUSE_ENVIRONMENT`]):
/// `on`, and nothing else.
pub fn at_pause(value: Option<&str>) -> bool {
    value == Some("on")
}

/// Whether it is quiet enough now (`now_us`) to tell news: [`QUIET_US`]
/// since the last talk: the lamp's words, a person's, or any speech (`last_turn_us`); or, `at_pause`,
/// the first pause: [`PAUSE_US`] since the turn, with nobody heard speaking
/// for as long (`speech_paused`, as the coordinator judges it for a
/// reminder), and, unless anyone's speech (`last_speech_us`) was heard past
/// the tail of the lamp's own words (`lamp_spoke_us`, [`LAMP_TAIL_US`]),
/// [`AFTER_LAMP_US`] since them.
pub fn quiet_for_news(
    at_pause: bool,
    now_us: u64,
    last_turn_us: u64,
    lamp_spoke_us: Option<u64>,
    last_speech_us: u64,
    speech_paused: bool,
) -> bool {
    let since_turn = now_us.saturating_sub(last_turn_us);
    if !at_pause {
        return since_turn >= QUIET_US;
    }
    let after_the_lamp = lamp_spoke_us.is_none_or(|spoke| {
        spoke.saturating_add(LAMP_TAIL_US) < last_speech_us
            || now_us.saturating_sub(spoke) >= AFTER_LAMP_US
    });
    speech_paused && since_turn >= PAUSE_US && after_the_lamp
}

/// Whether people's talk leaves room for news now (#8783: the lamp never
/// talks into it): at the voice's pause for news (`paused`), and, unless
/// the lamp answered someone since the news came in (`answered`: they are
/// talking to it), only once nobody was heard (`last_speech_us`) and no
/// turn was (`last_turn_us`) for [`LONG_PAUSE_US`]. A sign-in's news, which
/// the person just asked for, waits only for the voice's pause.
pub fn talk_paused(
    paused: bool,
    answered: bool,
    now_us: u64,
    last_turn_us: u64,
    last_speech_us: u64,
) -> bool {
    paused && (answered || now_us.saturating_sub(last_turn_us.max(last_speech_us)) >= LONG_PAUSE_US)
}

/// Whether the lamp's answer to someone, its words ended at `answered_us`,
/// still counts for news at `now_us` (#8812's HOLD, the first builder's
/// P2): only right after it, within the reply window
/// ([`crate::follows_on::WITHIN_US`]) and until anyone's next line
/// (`said_at_us`, a line said ended after it), whichever ends first. An
/// answer minutes old, two people now talking, is no one talking to the
/// lamp.
pub fn answer_counts(answered_us: u64, now_us: u64, said_at_us: Option<u64>) -> bool {
    now_us.saturating_sub(answered_us) <= crate::follows_on::WITHIN_US
        && said_at_us.is_none_or(|said| said <= answered_us)
}

/// Whether other people's talk is over, for a busy room's hold on news
/// (#8783): nobody heard (`last_speech_us`) and no turn (`last_turn_us`)
/// for [`TALK_OVER_US`] by `now_us`.
pub fn talk_over(now_us: u64, last_turn_us: u64, last_speech_us: u64) -> bool {
    now_us.saturating_sub(last_turn_us.max(last_speech_us)) >= TALK_OVER_US
}

/// Without eyes that say someone is there, something said this recently
/// says it: about 15 s (#8783, the product owner's rule of 26 Nov: no
/// sensor holds a person; two minutes, as before, told an empty desk).
pub const HEARD_WITHIN_US: u64 = 15_000_000;

/// Whether someone is at the lamp now (`now_us`), for its news (#8783): a
/// face seen (`present`), or anyone heard speaking (`last_speech_us`) or
/// a line said (`said_at_us`) within [`HEARD_WITHIN_US`]. Nothing heard
/// since the voice began (`0`) is nobody, so a restart is no one speaking.
pub fn someone_there(
    now_us: u64,
    present: bool,
    last_speech_us: u64,
    said_at_us: Option<u64>,
) -> bool {
    someone_since(
        now_us.saturating_sub(HEARD_WITHIN_US).max(1),
        present,
        last_speech_us,
        said_at_us,
    )
}
/// Progress news is told only with this set to `on` (the policy's),
/// `still` (the beats, [`Still`]) or `on,still`, read at start (#752).
/// Off unless set: without it no decision is subscribed to and no progress
/// is asked for or kept. `tasks/status` is listened to either way, only for
/// a task newly settled (#560).
pub const PROGRESS_ENVIRONMENT: &str = "LAMP_PROGRESS_NEWS";
/// With `still`: the first beat, seconds after the hand-over (60); then
/// the gap to the next, in seconds (90), each later gap a third of it
/// longer ([`beat_after`]); at most this many a task (2).
pub const STILL_FIRST_ENVIRONMENT: &str = "LAMP_PROGRESS_STILL_FIRST_S";
pub const STILL_EVERY_ENVIRONMENT: &str = "LAMP_PROGRESS_STILL_EVERY_S";
pub const STILL_MOST_ENVIRONMENT: &str = "LAMP_PROGRESS_STILL_MOST";

/// The still-working beats (`still`): while a task's agent works, a fixed
/// line ([`note_beat`]) at `first` after the hand-over, then at gaps that
/// begin at `every` and grow ([`beat_after`]), at most `most`, with no
/// policy decision and the strict [`QUIET_US`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Still {
    pub first: Duration,
    pub every: Duration,
    pub most: u32,
}

impl Still {
    fn from_environment() -> Self {
        let read = |name| std::env::var(name).ok();
        Self::of(
            read(STILL_FIRST_ENVIRONMENT).as_deref(),
            read(STILL_EVERY_ENVIRONMENT).as_deref(),
            read(STILL_MOST_ENVIRONMENT).as_deref(),
        )
    }

    /// From the settings' values, each unset at its default: the product
    /// owner chose "quieter" (#9308), so the first beat at 60 s and at most
    /// 2 a task.
    fn of(first: Option<&str>, every: Option<&str>, most: Option<&str>) -> Self {
        Self {
            first: Duration::from_secs(setting(STILL_FIRST_ENVIRONMENT, first, 1..=3_600, 60)),
            every: still_every(every),
            most: u32::try_from(setting(STILL_MOST_ENVIRONMENT, most, 1..=20, 2)).unwrap_or(2),
        }
    }
}

/// The least `EVERY` (#8977 review): at 10 s the gap from one beat to the
/// next was the 10 s a beat waits after talk ([`TALK_OVER_US`]); over the
/// quiet window ([`QUIET_US`]) always.
const EVERY_LEAST_S: u64 = 20;
const _: () = assert!(EVERY_LEAST_S * 1_000_000 > QUIET_US);

/// `EVERY` ([`STILL_EVERY_ENVIRONMENT`]): seconds 1 to 3600, else 90; one
/// under [`EVERY_LEAST_S`] is that, with a journal line.
fn still_every(value: Option<&str>) -> Duration {
    let every = setting(STILL_EVERY_ENVIRONMENT, value, 1..=3_600, 90);
    if every < EVERY_LEAST_S {
        eprintln!(
            "lamp-voice: {STILL_EVERY_ENVIRONMENT} is under {EVERY_LEAST_S}: {EVERY_LEAST_S} instead"
        );
    }
    Duration::from_secs(every.max(EVERY_LEAST_S))
}

/// A setting's `value`: a whole number in `range`, else `default`, with a
/// journal line when it was set to something else.
fn setting(
    name: &str,
    value: Option<&str>,
    range: std::ops::RangeInclusive<u64>,
    default: u64,
) -> u64 {
    match value.map(|value| value.trim().parse::<u64>()) {
        None => default,
        Some(Ok(read)) if range.contains(&read) => read,
        Some(_) => {
            eprintln!("lamp-voice: {name} is not a whole number in {range:?}: {default} instead");
            default
        }
    }
}

/// What progress news tells: the policy's, and the beats. `true` is the
/// policy's alone, as before the beats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub policy: bool,
    pub still: Option<Still>,
}

impl From<bool> for Progress {
    fn from(policy: bool) -> Self {
        Self {
            policy,
            still: None,
        }
    }
}
/// A decision to say progress is let go this long after it was made: told
/// later, it would be old news.
pub const PROGRESS_FRESH_MS: u64 = 60_000;
/// The most of the agent's progress line put before the model.
pub(crate) const MOST_ABOUT_CHARS: usize = 400;
/// How long the progress reader waits for a decision before it looks again
/// whether it is to stop.
const PROGRESS_WAIT: Duration = Duration::from_millis(200);
/// How long the settled watcher waits for a status before it looks again
/// whether it is to stop.
const SETTLED_WAIT: Duration = Duration::from_millis(200);
/// The least time between two reads a settled task wakes: a settled list
/// that keeps changing never has the tasks part read back to back (the
/// first builder on #1156).
const WOKEN_GAP: Duration = Duration::from_secs(1);

/// What wakes the reading thread before its next read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Wake {
    /// News just told: kept in the file at once.
    Told(String),
    /// A task newly settled on `tasks/status` (#560): read now, not at the
    /// next of [`READ_EVERY`].
    Settled,
    /// News not heard whole, to tell once more ([`RETELL_ENVIRONMENT`]):
    /// offered again at the next read though it is kept as told.
    Retell(String),
    /// A sign-in's question told (`Told` before) but talked over or cut
    /// short, its key (#5198): offered again at once, to be asked at the
    /// next pause, not once [`crate::sign_in::ASK_AGAIN_AFTER`] is past.
    Cut(String),
}

/// A sign-in by voice followed by the news (#1676), with its switch: the
/// sign-ins whose question was heard whole, as `send_heard` passes it on,
/// and how long after a question not heard it is offered again
/// ([`crate::sign_in::ASK_AGAIN_AFTER`] on a lamp).
#[derive(Clone)]
struct SignInFollow {
    on: bool,
    /// The code said more slowly (`LAMP_TASKS_SIGN_IN_APP=on`, #5198).
    slow: bool,
    heard: Arc<Mutex<BTreeSet<u64>>>,
    again_after: Duration,
}

/// One piece of news, ready to tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct News {
    /// The tasks part's store, task and observation (or `hand-over`, or
    /// `progress-<run>-<change>`): what is told once.
    pub key: String,
    /// The note the model is given.
    pub note: String,
    /// Let go if not told by then: progress is told fresh or not at all.
    pub until: Option<Instant>,
    /// For progress, which change of which task it tells: withdrawn once
    /// `tasks/status` no longer shows that change of that task at work.
    pub progress: Option<ProgressOf>,
    /// For a task finished with an answer, what its note is made of, so
    /// that several can be told in one turn.
    pub finished: Option<Finished>,
    /// The keys of the news told with this, in the same turn.
    pub also: Vec<String>,
    /// For a task's agent that settled: the one short line said in its
    /// place to a room still talking once it has waited [`WAITS_AT_MOST`]
    /// (#8240), the whole news following when the person answers or asks;
    /// none when the news fits one short line already, or for other news.
    pub short: Option<String>,
}

impl News {
    /// The task it is news of, from its key (`<store>:<task>:<what>`): a
    /// skill's ask for that task takes it (`say::Says::take_from`).
    pub fn task(&self) -> Option<u64> {
        Self::task_of(&self.key)
    }

    /// The still-working beat it is ([`Still`]), if one.
    fn beat(&self) -> Option<u32> {
        self.progress.as_ref().and_then(|of| of.beat)
    }

    /// One journal line on a still-working beat, never its words:
    /// `task news still beat <what>: task <id> b<n><more>`.
    fn journal_beat(&self, what: &str, more: &str) {
        if let Some(beat) = self.beat() {
            eprintln!(
                "lamp-voice: task news still beat {what}: task {} b{beat}{more}",
                self.task().map_or("?".into(), |task| task.to_string())
            );
        }
    }

    /// `keep`, with a beat not kept journaled as dropped, and `why`.
    fn kept(&self, keep: bool, why: &str) -> bool {
        if !keep {
            self.journal_beat("dropped", &format!(", {why}"));
        }
        keep
    }

    /// [`Self::task`], of a key.
    fn task_of(key: &str) -> Option<u64> {
        let mut fields = key.rsplitn(3, ':');
        fields.next()?;
        let task = fields.next()?;
        fields.next()?;
        task.parse().ok()
    }
}

/// What a finished task's news is made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    who: &'static str,
    asked: String,
    answer: String,
    /// The answer was cut before it came here.
    cut: bool,
    /// Within [`JUST_MS`]: "just now", not "a while ago".
    just: bool,
}

/// The piece of progress a note tells: a change is named by its count and
/// the run of the tasks part that counted it, since counts begin again at
/// each run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressOf {
    pub store: String,
    pub task: u64,
    pub change: u32,
    pub run: u64,
    /// A still-working beat's number: current while its task works,
    /// whatever its progress line does.
    pub beat: Option<u32>,
}

/// Whether `status` shows `task`'s agent at work.
fn still_working(status: &TaskStatus, task: u64) -> bool {
    (status.tasks.iter()).any(|entry| entry.task == task && entry.state == AgentState::Working)
}

/// Whether `of` is still the newest change of a task whose agent works,
/// as the newest `tasks/status` says: what a progress note may still say.
/// A beat needs only the task at work.
fn still_current(status: Option<&TaskStatus>, of: &ProgressOf) -> bool {
    status.is_some_and(|status| {
        status.store_id == of.store
            && status.run == of.run
            && status.tasks.iter().any(|entry| {
                entry.task == of.task
                    && entry.state == AgentState::Working
                    && (of.beat.is_some() || entry.changes == of.change)
            })
    })
}

/// Where news not heard whole stands ([`RETELL_ENVIRONMENT`]), and since
/// when: kept [`RETELL_WITHIN_MS`], then forgotten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Retelling {
    /// To tell once more: offered again though kept as told.
    Due(Instant),
    /// Taken to tell the second time: never again unasked.
    Retold(Instant),
    /// Not heard twice, or heard after all: never again unasked.
    Spent(Instant),
}

impl Retelling {
    fn since(self) -> Instant {
        match self {
            Self::Due(since) | Self::Retold(since) | Self::Spent(since) => since,
        }
    }
}

/// Where a turn's news not heard whole goes ([`TaskNews::not_heard`]):
/// kept on the turn, so a turn cancelled anywhere tells it (#5198).
#[derive(Debug, Clone)]
pub struct NotHeard(pub(crate) Sender<Wake>);

impl NotHeard {
    /// [`TaskNews::not_heard`]. Never waits.
    pub fn not_heard(&self, keys: Vec<String>) {
        for key in keys {
            if crate::sign_in::asked_of(&key).is_some() {
                let _ = self.0.send(Wake::Cut(key));
            }
        }
    }
}

pub struct TaskNews {
    offered: Receiver<News>,
    told: Sender<Wake>,
    waiting: VecDeque<News>,
    /// When each piece waiting came in, by key ([`Self::found_at`]).
    found: BTreeMap<String, Instant>,
    /// What the file says was told, as the reading thread last found it:
    /// news the person asked for and heard ([`crate::agent_tasks`]) is not
    /// told again.
    told_already: Arc<Mutex<BTreeSet<String>>>,
    /// Set when this is let go, so that the progress reader and the
    /// settled watcher end.
    stopping: Arc<AtomicBool>,
    /// The newest `tasks/status` the progress reader has: a queued note is
    /// checked against it, never waited on.
    status: Arc<Mutex<Option<TaskStatus>>>,
    /// News heard whole, for the tasks part to be told ([`Self::heard`]).
    heard: Sender<(String, u64)>,
    /// [`RETELL_ENVIRONMENT`] is on.
    retell: bool,
    /// News not heard whole, by key ([`Self::not_heard`]).
    retelling: BTreeMap<String, Retelling>,
    /// The newest news sent to the tasks part as begun ([`Self::begun`]),
    /// at most [`BEGUN_KEPT`]: each is sent once.
    begun: VecDeque<String>,
    /// The news first in line and why it was last journaled as held
    /// ([`Self::held`]): a hold is said once, and again only when its
    /// reason changes.
    held_said: Option<(String, &'static str)>,
    /// News whose short line was said to a room still talking, by key,
    /// with when (the voice's clock, µs): its whole news waits for the
    /// person to answer or ask ([`Self::overdue`], #8240).
    short_said: BTreeMap<String, u64>,
    /// When a line of each task's progress was last told, by store and
    /// task, for [`QUIET_US`], and whether it was a beat: a beat waiting
    /// then after a policy note, or a policy note after a beat, is let go,
    /// so the two are never said back to back. Two policy notes, or two
    /// beats (spaced by [`beat_after`]), are as before.
    progress_told: BTreeMap<(String, u64), (Instant, bool)>,
    /// When each still beat was told, across all tasks, for
    /// [`LAMP_BEATS_WITHIN`]: at most [`LAMP_BEATS_MOST`] in it.
    beats_told: VecDeque<Instant>,
}

/// At most this many still beats told in any [`LAMP_BEATS_WITHIN`] across
/// all tasks (#8977 review): one beat a quiet window is a rate, and five
/// tasks at work would give up to twenty in six and a half minutes. A beat
/// due past it is dropped (`lamp cap`).
const LAMP_BEATS_MOST: usize = 4;
const LAMP_BEATS_WITHIN: Duration = Duration::from_secs(300);

/// How news first in line that has waited [`WAITS_AT_MOST`] is told
/// (#8240).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Overdue {
    /// Its one short line, to a room still talking: the note.
    Short(String),
    /// The whole news, at the next pause.
    Whole,
}

/// What the voice's loop found this tick of the gates news waits for
/// (#8240): only for the journal, never to decide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gates {
    /// A reminder is held for its moment.
    pub reminder: bool,
    /// The lamp's agent is still wording the news.
    pub wording: bool,
    /// Not quiet enough: someone spoke, or the lamp did, too lately.
    pub not_quiet: bool,
    /// Nobody seen at the lamp, nor heard lately.
    pub nobody: bool,
    /// People around the lamp talking to each other.
    pub room_busy: bool,
    /// The lamp is answering.
    pub replying: bool,
    /// A turn is open or still being sent.
    pub turn_open: bool,
    /// Listening not ready, or no session to speak in.
    pub not_ready: bool,
}

impl Gates {
    /// Why news is held, the first gate shut in the order the voice's loop
    /// looks at them; `None` when all are open.
    pub fn reason(self) -> Option<&'static str> {
        [
            (self.reminder, "reminder_waiting"),
            (self.wording, "agent_wording"),
            (self.not_quiet, "speech_not_paused"),
            (self.nobody, "nobody_there"),
            (self.room_busy, "room_busy"),
            (self.replying, "lamp_replying"),
            (self.turn_open, "turn_open"),
            (self.not_ready, "not_ready"),
        ]
        .into_iter()
        .find_map(|(shut, why)| shut.then_some(why))
    }
}

/// How many keys of news begun [`TaskNews`] keeps, so that one is sent to
/// the tasks part once: more than are told in any one stretch of talk.
const BEGUN_KEPT: usize = 64;

impl Drop for TaskNews {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Relaxed);
    }
}

/// Whether the policy's progress news is on: `on` or `on,still`.
pub fn progress_on(value: Option<&str>) -> bool {
    progress_words(value).is_some_and(|words| words.contains(&"on"))
}

/// Whether the still-working beats are on: `still` or `on,still`.
pub fn still_on(value: Option<&str>) -> bool {
    progress_words(value).is_some_and(|words| words.contains(&"still"))
}

/// The words of [`PROGRESS_ENVIRONMENT`], if each is `on` or `still`: a
/// value with any other word turns nothing on.
fn progress_words(value: Option<&str>) -> Option<Vec<&str>> {
    let words: Vec<&str> = value?.split(',').map(str::trim).collect();
    words
        .iter()
        .all(|word| matches!(*word, "on" | "still"))
        .then_some(words)
}

/// The file of what was told.
pub fn told_file() -> PathBuf {
    std::env::var_os(TOLD_ENVIRONMENT)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| PathBuf::from(DEFAULT_TOLD))
}

/// Keep `key` as told.
pub fn keep_told(file: &Path, key: &str) {
    let kept = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .and_then(|mut file| writeln!(file, "{key}"));
    if let Err(error) = kept {
        eprintln!(
            "lamp-voice: task news told, not kept in {}: {error}",
            file.display()
        );
    }
}

/// The store, task and observation that the news `key` tells
/// (`<store>:<task>:<observation>`); none for a hand-over or progress.
fn observation_of(key: &str) -> Option<(&str, u64, u64)> {
    let mut fields = key.rsplitn(3, ':');
    let observation = fields.next()?.parse().ok()?;
    let task = fields.next()?.parse().ok()?;
    Some((fields.next()?, task, observation))
}

/// What became of one `told` for the tasks part.
#[derive(Debug, PartialEq, Eq)]
enum Sent {
    /// Taken, taken before, or of nothing the tasks part still keeps: never
    /// sent again.
    Done,
    /// It couldn't be reached, or stayed busy: sent again at the next pass.
    Again,
}

/// How many times [`send_told`] reads the store and sends again in one pass,
/// while the tasks part changed in between or was busy.
const TOLD_TRIES: usize = 3;
/// How many passes, [`READ_EVERY`] apart, a `told` the tasks part couldn't
/// take is kept for: an hour, as through a restart of the tasks part.
const TOLD_PASSES: u32 = 360;

/// Tell the tasks part in `directory`, on its trusted socket, that the news
/// `key` of a task's observation was heard (#1390): with
/// `lamp-tasks serve --close-told` the harness the lamp started for it is
/// then closed. The model says the news in its own words, so no text is
/// claimed, as `claim_speech` would. News of another store than the one
/// kept now is of a task gone.
fn send_told(directory: &Path, key: &str) -> Sent {
    let Some((store, id, observation_id)) = observation_of(key) else {
        return Sent::Done;
    };
    for _ in 0..TOLD_TRIES {
        let Some(status) = ask(&directory.join("request.sock"), &json!({"op":"status"})) else {
            return Sent::Again;
        };
        if status["store_id"] != json!(store) {
            return Sent::Done;
        }
        let (Some(revision), Some(session)) = (
            status["revision"].as_u64(),
            status["summary"]["session_id"].as_str(),
        ) else {
            return Sent::Again;
        };
        let line = json!({"op":"told","guard":{"store_id":store,"revision":revision,
            "request_id":format!("voice-told-{id}-{observation_id}-{revision}")},
            "id":id,"observation_id":observation_id,"session_id":session});
        let Some(answer) = crate::tools::exchange_up_to(
            &directory.join("voice.sock"),
            &line,
            ASK_DEADLINE,
            crate::tools::MAX_TASKS_ANSWER_BYTES,
        ) else {
            return Sent::Again;
        };
        if answer["ok"] == json!(true) || answer["error"] == json!("already_told") {
            return Sent::Done;
        }
        // Changed since the read, not sure it was kept, or the tasks part
        // restarted in between (a new session) or was not taking requests:
        // read again. One kept meanwhile is then `already_told`.
        let code = answer["error"].as_str().unwrap_or_default();
        if ![
            "conflict",
            "uncertain",
            "busy",
            "timeout",
            "stale_session",
            "unavailable",
        ]
        .contains(&code)
        {
            eprintln!("lamp-voice: the tasks part did not take the news heard ({key}): {code}");
            return Sent::Done;
        }
    }
    Sent::Again
}

/// Tell the tasks part in `directory` of each piece of news heard as it
/// comes from `heard`, and again every [`READ_EVERY`] while it can't take
/// one, for [`TOLD_PASSES`] passes; a sign-in's question as heard whole in
/// `heard_whole`, so it isn't offered again. Ends when the news is let go.
fn send_heard(
    directory: &Path,
    heard: &Receiver<(String, u64)>,
    stopping: &AtomicBool,
    heard_whole: &Mutex<BTreeSet<u64>>,
) {
    let mut unsent: Vec<(String, u32)> = Vec::new();
    loop {
        match heard.recv_timeout(READ_EVERY) {
            Ok((key, request)) => {
                // A sign-in's question heard whole: its answer may come in a
                // later request (#1676). Told once; a question not taken
                // there (done, or another sign-in) opens nothing.
                if let Some(id) = crate::sign_in::asked_of(&key) {
                    // Heard whole: never offered again (`AskAgain`).
                    if let Ok(mut heard_whole) = heard_whole.lock() {
                        heard_whole.insert(id);
                    }
                    if !crate::sign_in::tell_asked(directory, id, request) {
                        eprintln!(
                            "lamp-voice: the sign-in question heard ({key}) was not taken by the tasks part"
                        );
                    }
                    continue;
                }
                if observation_of(&key).is_some() && !unsent.iter().any(|(kept, _)| *kept == key) {
                    unsent.push((key, 0));
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        if stopping.load(Ordering::Relaxed) {
            return;
        }
        unsent.retain_mut(|(key, passes)| {
            if send_told(directory, key) == Sent::Done {
                return false;
            }
            *passes += 1;
            if *passes < TOLD_PASSES {
                return true;
            }
            eprintln!("lamp-voice: the news heard ({key}) could not be told to the tasks part");
            false
        });
    }
}

/// Whether `key` is in the file of what was told: news told unasked, or
/// heard when the person asked.
pub(crate) fn was_told(file: &Path, key: &str) -> bool {
    read_told(file).contains(key)
}

fn read_told(file: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(file)
        .map(|text| text.lines().map(str::to_owned).collect())
        .unwrap_or_default()
}

/// News for the answers to texts from the Autonomous app (#1673,
/// `crate::messages`): what there is now that the file says was not told,
/// read on a thread of its own every [`READ_EVERY`], so that a text never
/// waits on the tasks part. A reply that gives it keeps it as told, and the
/// voice's own reader, which reads the file at each pass, then lets it go
/// rather than telling it aloud after. Within one pass of that reader the
/// two can still both tell it.
pub struct ForTexts {
    directory: PathBuf,
    told_file: PathBuf,
    /// The tasks asked for by text ([`typed_file`]): only their news is
    /// given in a text.
    typed_file: PathBuf,
    read: Arc<Mutex<Vec<News>>>,
    stopping: Arc<AtomicBool>,
}

/// The tasks asked for and started by text in this process (#1673),
/// `<store>:<task>` each: only their news is given in a text, and the rest
/// is told at the lamp as before (the first builder, 19 Oct: another
/// person's work must not reach the owner's phone). Kept in [`typed_file`]
/// too, for a worker started again.
static TYPED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// The file of the tasks asked for by text, beside the file of what was told.
pub fn typed_file() -> PathBuf {
    told_file().with_file_name("tasks-typed")
}

/// Keep task `id` of `store` as one asked for and started by text.
pub fn keep_typed(store: &str, id: u64) {
    let task = format!("{store}:{id}");
    if let Ok(mut typed) = TYPED.lock() {
        typed.insert(task.clone());
    }
    let file = typed_file();
    let kept = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
        .and_then(|mut file| writeln!(file, "{task}"));
    if let Err(error) = kept {
        eprintln!(
            "lamp-voice: a task asked for by text, not kept in {}: {error}",
            file.display()
        );
    }
}

/// Whether the news `key` (`<store>:<task>:<what>`) is of a task asked for
/// by text: in this process, or in `file`.
pub fn is_typed(key: &str, file: &Path) -> bool {
    let Some((task, _)) = key.rsplit_once(':') else {
        return false;
    };
    TYPED.lock().is_ok_and(|typed| typed.contains(task)) || read_told(file).contains(task)
}

impl Drop for ForTexts {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Relaxed);
    }
}

impl ForTexts {
    /// For the tasks part at `place`, keeping what is given in the voice's
    /// file of what was told; none if its thread can't start.
    pub fn for_tasks(place: &crate::agent_tasks::Place) -> Option<Self> {
        Self::start(&place.directory, told_file(), typed_file(), boot_clock)
    }

    /// Read the tasks part in `directory`, keeping what is given in
    /// `told_file`, on the clock `clock` reads.
    pub fn start(
        directory: &Path,
        told_file: PathBuf,
        typed_file: PathBuf,
        clock: fn() -> Option<BootClock>,
    ) -> Option<Self> {
        let read = Arc::new(Mutex::new(Vec::new()));
        let stopping = Arc::new(AtomicBool::new(false));
        {
            let socket = directory.join("request.sock");
            let (file, read, stopping) = (told_file.clone(), read.clone(), stopping.clone());
            std::thread::Builder::new()
                .name("lamp-voice-text-news".into())
                .spawn(move || {
                    while !stopping.load(Ordering::Relaxed) {
                        if let Some(now) = clock() {
                            let news =
                                read_once(&socket, &now, &read_told(&file), &BTreeSet::new());
                            if let Ok(mut read) = read.lock() {
                                *read = news;
                            }
                        }
                        // In short steps, so that letting this go ends it soon.
                        let next = Instant::now() + READ_EVERY;
                        while Instant::now() < next && !stopping.load(Ordering::Relaxed) {
                            std::thread::sleep(Duration::from_millis(100));
                        }
                    }
                })
                .ok()?;
        }
        Some(Self {
            directory: directory.to_path_buf(),
            told_file,
            typed_file,
            read,
            stopping,
        })
    }

    /// The news not told yet, at most [`TOGETHER_MOST`]: the last read,
    /// less what the file says was told since. Never waits on the tasks
    /// part.
    pub fn untold(&self) -> Vec<News> {
        let told = read_told(&self.told_file);
        let Ok(read) = self.read.lock() else {
            return Vec::new();
        };
        read.iter()
            .filter(|news| !told.contains(&news.key) && is_typed(&news.key, &self.typed_file))
            .take(TOGETHER_MOST)
            .cloned()
            .collect()
    }

    /// The news `keys`, given in a reply: kept as told at once, and the
    /// tasks part told so once, on a thread of its own (with
    /// `lamp-tasks serve --close-told` the harness its task started is then
    /// closed, as for news heard, #1390).
    pub fn given(&self, keys: &[String]) {
        for key in keys {
            keep_told(&self.told_file, key);
        }
        if let Ok(mut read) = self.read.lock() {
            read.retain(|news| !keys.contains(&news.key));
        }
        let (directory, keys) = (self.directory.clone(), keys.to_vec());
        let _ = std::thread::Builder::new()
            .name("lamp-voice-text-news-told".into())
            .spawn(move || {
                for key in keys {
                    let _ = send_told(&directory, &key);
                }
            });
    }
}

impl TaskNews {
    /// Reading starts on a thread of its own when the tasks part is set,
    /// woken by a task newly settled on the lamp's bus (#560); progress
    /// too, with [`PROGRESS_ENVIRONMENT`] `on`.
    pub fn from_environment() -> Option<Self> {
        let directory = std::env::var_os(crate::agent_tasks::ENVIRONMENT)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())?;
        let switch = std::env::var(PROGRESS_ENVIRONMENT).ok();
        let progress = Progress {
            policy: progress_on(switch.as_deref()),
            still: still_on(switch.as_deref()).then(Still::from_environment),
        };
        let bus = match Bus::from_environment() {
            Ok(bus) => Some(bus),
            Err(error) => {
                eprintln!(
                    "lamp-voice: task news cannot use the bus, so it reads every {} s{}: {error}",
                    READ_EVERY.as_secs(),
                    if progress.policy || progress.still.is_some() {
                        " and tells no progress"
                    } else {
                        ""
                    }
                );
                None
            }
        };
        Self::start(&directory, told_file(), bus.as_ref(), progress)
    }

    /// Read the tasks part in `directory` and keep what is told in
    /// `told_file`. With a `bus`, a task newly settled on `tasks/status`
    /// has it read at once (#560); with `progress` as well, progress
    /// decisions and beats are taken from it too. Without a bus
    /// nothing is subscribed to, it is read every [`READ_EVERY`], and no
    /// progress is asked for.
    pub fn start(
        directory: &Path,
        told_file: PathBuf,
        bus: Option<&Bus>,
        progress: impl Into<Progress>,
    ) -> Option<Self> {
        Self::start_with_clock(directory, told_file, bus, progress, boot_clock)
    }

    /// [`Self::start`], with the tasks part's clock read from `clock`: a
    /// test's own, where there is no `/proc` (the first builder on #1156).
    pub fn start_with_clock(
        directory: &Path,
        told_file: PathBuf,
        bus: Option<&Bus>,
        progress: impl Into<Progress>,
        clock: fn() -> Option<BootClock>,
    ) -> Option<Self> {
        let progress = progress.into();
        let directory = directory.to_path_buf();
        // A sign-in by voice is followed only with its switch (#1676).
        let sign_in = SignInFollow {
            on: std::env::var(crate::agent_tasks::SIGN_IN_ENVIRONMENT).as_deref() == Ok("on"),
            slow: std::env::var(crate::agent_tasks::SIGN_IN_APP_ENVIRONMENT).as_deref() == Ok("on"),
            heard: Arc::new(Mutex::new(BTreeSet::new())),
            again_after: crate::sign_in::ASK_AGAIN_AFTER,
        };
        let (offer, offered) = mpsc::channel();
        let (told, heard_told) = mpsc::channel();
        let told_already = Arc::new(Mutex::new(BTreeSet::new()));
        let stopping = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(None));
        if let Some(bus) = bus {
            // Subscribed before this returns, as progress is: the kept
            // status comes first, and a task settled after is not missed.
            match bus.subscribe_typed(TaskStatus::TOPIC, "voice", TaskStatus::TYPE) {
                Ok(statuses) => {
                    let (wake, stopping) = (told.clone(), stopping.clone());
                    // Without the watcher news is still read every
                    // `READ_EVERY` (the first builder on #1156).
                    if let Err(error) = std::thread::Builder::new()
                        .name("lamp-voice-task-settled".into())
                        .spawn(move || wake_on_settled(statuses, &wake, &stopping))
                    {
                        eprintln!(
                            "lamp-voice: task news cannot watch {}, so it reads every {} s: {error}",
                            TaskStatus::TOPIC,
                            READ_EVERY.as_secs()
                        );
                    }
                }
                Err(error) => eprintln!(
                    "lamp-voice: task news cannot subscribe to {}, so it reads every {} s: {error}",
                    TaskStatus::TOPIC,
                    READ_EVERY.as_secs()
                ),
            }
        }
        if let Some(bus) = bus.filter(|_| progress.policy || progress.still.is_some()) {
            // Subscribed before this returns: nothing published after it is
            // missed, and `tasks/status`'s kept value comes first. The
            // beats alone take no decision.
            let made = progress
                .policy
                .then(|| bus.subscribe_typed(Decision::TOPIC, "voice", Decision::TYPE))
                .transpose()
                .and_then(|decisions| {
                    Ok((
                        decisions,
                        bus.subscribe_typed(TaskStatus::TOPIC, "voice", TaskStatus::TYPE)?,
                    ))
                });
            match made {
                Ok((decisions, statuses)) => {
                    let reader = ProgressReader {
                        socket: directory.join("request.sock"),
                        offer: offer.clone(),
                        told: told_already.clone(),
                        stopping: stopping.clone(),
                        status: status.clone(),
                        still: progress.still,
                    };
                    std::thread::Builder::new()
                        .name("lamp-voice-progress-news".into())
                        .spawn(move || reader.run(decisions, statuses))
                        .ok()?;
                }
                Err(error) => {
                    eprintln!("lamp-voice: progress news cannot subscribe: {error}");
                }
            }
        }
        // News heard whole is told to the tasks part on a thread of its own
        // (#1390), so that neither the coordinator nor the reading of news
        // waits on it.
        let (heard, to_send) = mpsc::channel();
        {
            let (directory, stopping) = (directory.clone(), stopping.clone());
            let asked = sign_in.heard.clone();
            std::thread::Builder::new()
                .name("lamp-voice-task-heard".into())
                .spawn(move || send_heard(&directory, &to_send, &stopping, &asked))
                .ok()?;
        }
        let shared = told_already.clone();
        std::thread::Builder::new()
            .name("lamp-voice-task-news".into())
            .spawn(move || {
                read_forever(
                    &directory,
                    &told_file,
                    &offer,
                    &heard_told,
                    &shared,
                    &clock,
                    WOKEN_GAP,
                    &sign_in,
                )
            })
            .ok()?;
        Some(Self {
            offered,
            told,
            waiting: VecDeque::new(),
            found: BTreeMap::new(),
            told_already,
            stopping,
            status,
            heard,
            retell: retell_on(std::env::var(RETELL_ENVIRONMENT).ok().as_deref()),
            retelling: BTreeMap::new(),
            begun: VecDeque::new(),
            held_said: None,
            short_said: BTreeMap::new(),
            progress_told: BTreeMap::new(),
            beats_told: VecDeque::new(),
        })
    }

    /// News told in a turn that was heard whole, on the proof a say's
    /// `spoken` takes (`coordinator`), in the voice's `request`: the tasks
    /// part is told so, so that with `--close-told` the harness its task
    /// started is closed (#1390), and a sign-in's question may be answered
    /// in a later request (#1676). News taken to tell but cut short, or not
    /// heard, never comes here ([`Self::not_heard`]). Heard, it is never
    /// told once more. One sent as begun already ([`Self::begun`]) is not
    /// sent again. Never waits.
    pub fn heard(&mut self, request: u64, keys: Vec<String>) {
        for key in keys {
            if let Some(retelling) = self.retelling.get_mut(&key)
                && matches!(retelling, Retelling::Due(_))
            {
                *retelling = Retelling::Spent(retelling.since());
            }
            if crate::sign_in::asked_of(&key).is_none() && self.begun.contains(&key) {
                continue;
            }
            let _ = self.heard.send((key, request));
        }
    }

    /// News whose telling began: the turn's words reached the speaker,
    /// heard whole or not (#6530). The tasks part is told so at once, as
    /// for news heard ([`Self::heard`]), so that with `--close-told` the
    /// finished task's harness is closed a few seconds after its news
    /// begins. On a lamp on 12 Nov a news played with gaps
    /// (`audio_written_with_playback_gaps_unscored`) kept its harness open
    /// 71 s after the task went idle. Whether it was heard whole still
    /// decides only whether it is told once more ([`Self::not_heard`],
    /// [`RETELL_ENVIRONMENT`]): this leaves that as it is, and news told
    /// once more is read from the tasks part's store, which a closed
    /// harness leaves as it was. The tasks part closes only an agent idle
    /// with an answer: one waiting for the person or failed stays open. A
    /// sign-in's question is never sent here: its answer waits on it being
    /// heard whole (#1676). Each key is sent once. Never waits.
    pub fn begun(&mut self, request: u64, keys: Vec<String>) {
        for key in keys {
            if crate::sign_in::asked_of(&key).is_some()
                || observation_of(&key).is_none()
                || self.begun.contains(&key)
            {
                continue;
            }
            if self.begun.len() >= BEGUN_KEPT {
                self.begun.pop_front();
            }
            self.begun.push_back(key.clone());
            let _ = self.heard.send((key, request));
        }
    }

    /// News taken to tell, unasked or in an answer, whose turn was not
    /// heard whole (talked over, cut short, never played or played with
    /// gaps), as the turn ends (`coordinator`). A sign-in's question among
    /// it is offered again now, to be asked at the next pause (#5198), not
    /// [`crate::sign_in::ASK_AGAIN_AFTER`] later, whatever
    /// [`RETELL_ENVIRONMENT`] says. With [`RETELL_ENVIRONMENT`]
    /// on, each other settled piece is told once more at the next quiet pause
    /// ([`Self::retelling_first`]), offered again by the reader though it
    /// is kept as told. One not heard a second time is never told again
    /// unasked: two tries at most. Off, other news is left as it was.
    /// Never waits.
    pub fn not_heard(&mut self, keys: Vec<String>) {
        let (asked, keys): (Vec<String>, Vec<String>) = keys
            .into_iter()
            .partition(|key| crate::sign_in::asked_of(key).is_some());
        self.not_heard_by().not_heard(asked);
        if !self.retell {
            return;
        }
        let now = Instant::now();
        self.forget_old(now);
        for key in keys.into_iter().filter(|key| retellable(key)) {
            match self.retelling.get(&key).copied() {
                None => {
                    eprintln!(
                        "lamp-voice: the news ({key}) was not heard whole: told once more at the next quiet pause"
                    );
                    self.retelling.insert(key.clone(), Retelling::Due(now));
                    let _ = self.told.send(Wake::Retell(key));
                }
                Some(Retelling::Spent(_)) => {}
                Some(retelling) => {
                    eprintln!(
                        "lamp-voice: the news ({key}) was not heard whole twice: not told again unasked"
                    );
                    self.retelling
                        .insert(key, Retelling::Spent(retelling.since()));
                }
            }
        }
    }

    /// [`Self::not_heard`] for a sign-in's question, to be called where
    /// only the turn is at hand: put on the turn that tells the news, for
    /// when it is cancelled (#5198).
    pub fn not_heard_by(&self) -> NotHeard {
        NotHeard(self.told.clone())
    }

    /// Whether the news first in line is news told once more
    /// ([`Self::not_heard`]): told only when nothing was said by or to the
    /// lamp for [`QUIET_US`], by the voice itself, and alone. Call after
    /// [`Self::waiting`]; it never blocks.
    pub fn retelling_first(&self) -> bool {
        self.waiting
            .front()
            .is_some_and(|news| matches!(self.retelling.get(&news.key), Some(Retelling::Due(_))))
    }

    /// Whether the news first in line is a beat ([`Still`]): told only
    /// once the talk is over ([`talk_over`]), never at a pause, whatever
    /// [`AT_PAUSE_ENVIRONMENT`] says.
    pub fn beat_first(&self) -> bool {
        self.waiting.front().and_then(News::beat).is_some()
    }

    /// Whether the news `key` was taken to tell a second time
    /// ([`Self::not_heard`]).
    pub fn retold(&self, key: &str) -> bool {
        matches!(self.retelling.get(key), Some(Retelling::Retold(_)))
    }

    /// News not heard whole is let go [`RETELL_WITHIN_MS`] after: one still
    /// due is then not told again (it is kept as told).
    fn forget_old(&mut self, now: Instant) {
        let within = Duration::from_millis(RETELL_WITHIN_MS);
        self.retelling
            .retain(|_, retelling| now.saturating_duration_since(retelling.since()) < within);
    }

    /// The news `key` taken to tell: one due to be told once more is now
    /// told the second time.
    fn taken(&mut self, key: &str) {
        if let Some(retelling) = self.retelling.get_mut(key)
            && matches!(retelling, Retelling::Due(_))
        {
            *retelling = Retelling::Retold(retelling.since());
        }
    }

    /// Whether any news waits, as the last [`Self::waiting`] left it, without
    /// taking in what came since. Never blocks.
    pub fn has_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// The news waiting to be told, if any. Call every tick: it never blocks.
    pub fn waiting(&mut self) -> Option<&News> {
        while let Ok(news) = self.offered.try_recv() {
            if !self.waiting.iter().any(|waiting| waiting.key == news.key) {
                self.found
                    .entry(news.key.clone())
                    .or_insert_with(Instant::now);
                self.waiting.push_back(news);
            }
        }
        // News due to be told once more is kept as told already
        // ([`Self::not_heard`]); it is let go once its time is over.
        if !self.retelling.is_empty() {
            self.forget_old(Instant::now());
        }
        if let Ok(told) = self.told_already.try_lock() {
            let retelling = &self.retelling;
            self.waiting.retain(|news| {
                !told.contains(&news.key)
                    || matches!(retelling.get(&news.key), Some(Retelling::Due(_)))
            });
        }
        // Progress not told in time is old news, and progress whose task
        // has finished, gone or moved on would say what is no longer so:
        // let go. The status is looked at only if it is free this tick.
        // A beat is let go, too, once its task's own news waits.
        let now = Instant::now();
        let settled: BTreeSet<_> = (self.waiting.iter())
            .filter(|news| news.progress.is_none())
            .filter_map(News::task)
            .collect();
        self.waiting.retain(|news| {
            news.kept(news.until.is_none_or(|until| now < until), "slot passed")
                && news.kept(
                    news.beat().is_none()
                        || !news.task().is_some_and(|task| settled.contains(&task)),
                    "task settled",
                )
        });
        // With `LAMP_PROGRESS_NEWS=on,still`, a task's policy note and
        // its beat are never said back to back: one a quiet window.
        let window = Duration::from_micros(QUIET_US);
        self.progress_told
            .retain(|_, (at, _)| now.saturating_duration_since(*at) < window);
        // Nor two tasks' beats: one "still on it" a quiet window, not one
        // for each task, now that a beat waits only 10 s after talk.
        let told = &self.progress_told;
        let beat_told = told.iter().map(|((_, task), (_, beat))| (*task, *beat));
        let other_beat = |task: u64| beat_told.clone().any(|(at, beat)| beat && at != task);
        self.waiting.retain(|news| {
            news.kept(
                news.progress.as_ref().is_none_or(|of| {
                    told.get(&(of.store.clone(), of.task))
                        .is_none_or(|(_, beat)| *beat == of.beat.is_some())
                        && (of.beat.is_none() || !other_beat(of.task))
                }),
                "just told",
            )
        });
        // Nor more than a few beats in all, however many tasks work.
        self.beats_told
            .retain(|at| now.saturating_duration_since(*at) < LAMP_BEATS_WITHIN);
        let capped = self.beats_told.len() >= LAMP_BEATS_MOST;
        self.waiting
            .retain(|news| news.kept(!capped || news.beat().is_none(), "lamp cap"));
        if self.waiting.iter().any(|news| news.progress.is_some())
            && let Ok(status) = self.status.try_lock()
        {
            self.waiting.retain(|news| {
                let current = news.progress.as_ref();
                news.kept(
                    current.is_none_or(|of| still_current(status.as_ref(), of)),
                    "task settled",
                )
            });
        }
        // Only what still waits keeps when it came in, and whether its
        // short line was said.
        let waiting = &self.waiting;
        self.found
            .retain(|key, _| waiting.iter().any(|news| news.key == *key));
        self.short_said
            .retain(|key, _| waiting.iter().any(|news| news.key == *key));
        self.waiting.front()
    }

    /// When the piece of news `key` came in, while it waits: about when its
    /// work settled, as the voice knows it ([`Self::waiting`] is called at
    /// each tick of the voice's loop but while a reminder is held for its
    /// skill). The Task news skill asks for it then, so the voice's wait
    /// for that ask is counted from here (`coordinator`, the reviewer's P2
    /// on #1667).
    pub fn found_at(&self, key: &str) -> Option<Instant> {
        self.found.get(key).copied()
    }

    /// Whether a sign-in's news waits, as [`Self::sign_in_first`] says,
    /// without putting it first: for the journal's look at the gates.
    pub fn sign_in_waits(&self) -> bool {
        self.waiting
            .iter()
            .any(|news| crate::sign_in::is_news(&news.key))
    }

    /// Whether a sign-in's news waits (#2602, finding 4), put first if so:
    /// it is told at the next pause, as [`AT_PAUSE_ENVIRONMENT`] tells all
    /// news, whatever that switch says. The person just asked for it, and
    /// it has a deadline: on lamp-75c9 on 21 October it waited for a quiet
    /// room like a task's news, and a sign-in's question goes unanswered in
    /// two minutes. Others keep their order behind it. Call after
    /// [`Self::waiting`]; it never blocks.
    pub fn sign_in_first(&mut self) -> bool {
        let Some(place) = self
            .waiting
            .iter()
            .position(|news| crate::sign_in::is_news(&news.key))
        else {
            return false;
        };
        if let Some(news) = self.waiting.remove(place) {
            self.waiting.push_front(news);
        }
        true
    }

    /// For a test of the voice's turn: `news` waiting, come in `ago`.
    #[cfg(test)]
    pub(crate) fn waiting_for_test(news: News, ago: Duration) -> Self {
        Self::waiting_for_test_heard(news, ago).0
    }

    /// [`Self::waiting_for_test`], with what the voice says was heard
    /// ([`Self::heard`]) coming out of the receiver.
    #[cfg(test)]
    pub(crate) fn waiting_for_test_heard(
        news: News,
        ago: Duration,
    ) -> (Self, Receiver<(String, u64)>) {
        Self::all_waiting_for_test(vec![news], ago)
    }

    /// [`Self::waiting_for_test_heard`], with all of `news` waiting in
    /// order.
    #[cfg(test)]
    pub(crate) fn all_waiting_for_test(
        news: Vec<News>,
        ago: Duration,
    ) -> (Self, Receiver<(String, u64)>) {
        let (heard, heard_out) = mpsc::channel();
        let came = Instant::now()
            .checked_sub(ago)
            .expect("a clock that has run that long");
        let news = Self {
            offered: mpsc::channel().1,
            told: mpsc::channel().0,
            found: news.iter().map(|news| (news.key.clone(), came)).collect(),
            waiting: VecDeque::from(news),
            told_already: Arc::new(Mutex::new(BTreeSet::new())),
            stopping: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(None)),
            heard,
            retell: false,
            retelling: BTreeMap::new(),
            begun: VecDeque::new(),
            held_said: None,
            short_said: BTreeMap::new(),
            progress_told: BTreeMap::new(),
            beats_told: VecDeque::new(),
        };
        (news, heard_out)
    }

    /// For a test of the voice's turn: `status` as the newest
    /// `tasks/status`, for progress waiting.
    #[cfg(test)]
    pub(crate) fn status_for_test(self, status: TaskStatus) -> Self {
        if let Ok(mut newest) = self.status.lock() {
            *newest = Some(status);
        }
        self
    }

    /// For a test of the voice's turn: [`RETELL_ENVIRONMENT`] on, and the
    /// news `keys` not heard whole once already, so due to be told once
    /// more.
    #[cfg(test)]
    pub(crate) fn retelling_for_test(mut self, keys: &[&str]) -> Self {
        self.retell = true;
        let now = Instant::now();
        for key in keys {
            self.retelling
                .insert((*key).to_owned(), Retelling::Due(now));
        }
        self
    }

    /// Take the news waiting, as it is being told: it is not offered again.
    /// Progress is looked at once more first: one past its time, or whose
    /// task finished, went or moved on while the lamp waited for its moment
    /// (`coordinator`: quiet, someone there, a provider ready), is let go
    /// and nothing is told this tick; one whose status is being written
    /// just now is kept for the next tick. Never waits.
    pub fn tell(&mut self) -> Option<News> {
        let front = self.waiting.front()?;
        let past = front.until.is_some_and(|until| Instant::now() >= until);
        let moved_on = match (&front.progress, past) {
            (Some(of), false) => match self.status.try_lock() {
                Ok(status) => !still_current(status.as_ref(), of),
                Err(_) => return None,
            },
            _ => false,
        };
        let news = self.waiting.pop_front()?;
        let landed = self.found.get(&news.key).copied();
        self.taken(&news.key);
        self.held_said = None;
        if past || moved_on {
            news.kept(false, if past { "slot passed" } else { "task settled" });
            return None;
        }
        news.journal_beat("told", "");
        if news.beat().is_some() {
            self.beats_told.push_back(Instant::now());
        }
        if let Some(of) = news.progress.as_ref() {
            self.progress_told.insert(
                (of.store.clone(), of.task),
                (Instant::now(), of.beat.is_some()),
            );
        }
        // One line a telling (#8240): its task and how long it waited since
        // it came in, never what it says.
        eprintln!(
            "lamp-voice: task news told: task {}, {} ms after it landed",
            news.task().map_or("?".into(), |task| task.to_string()),
            landed.map_or("?".into(), |at| at.elapsed().as_millis().to_string())
        );
        let _ = self.told.send(Wake::Told(news.key.clone()));
        Some(news)
    }

    /// Whether the news first in line is told now past the gates news
    /// waits for, and how (#8240, #8783): once it has waited
    /// [`WAITS_AT_MOST`] since it came in, or once the lamp answered someone
    /// since (`answered_us`, the voice's clock: "Hey Lamp, ..." while it
    /// waits). Its short line first, if it has one and none was said ("By
    /// the way, ..." after an answer); after that the whole news only once
    /// the lamp answered someone since the short line. None for progress,
    /// for news told once more (the person speaking always wins, #4342) and
    /// for news neither waited so long nor asked over: those wait as
    /// before. Never blocks.
    pub fn overdue(&self, answered_us: Option<u64>) -> Option<Overdue> {
        let front = self.waiting.front()?;
        if front.progress.is_some() || self.retelling_first() {
            return None;
        }
        let waited = self.found.get(&front.key)?.elapsed() >= WAITS_AT_MOST;
        match (self.short_said.get(&front.key), &front.short) {
            (Some(at), _) => answered_us
                .is_some_and(|answered| answered > *at)
                .then_some(Overdue::Whole),
            (None, Some(note)) if answered_us.is_some() => Some(Overdue::Short(by_the_way(note))),
            (None, Some(note)) => waited.then(|| Overdue::Short(note.clone())),
            (None, None) => (waited || answered_us.is_some()).then_some(Overdue::Whole),
        }
    }

    /// Whether the short line of the news first in line was said and the
    /// lamp answered no one since (`answered_us`, as [`Self::overdue`]
    /// takes it): its whole news waits for that answer, in a quiet room
    /// too (#8783).
    pub fn short_unanswered(&self, answered_us: Option<u64>) -> bool {
        self.waiting
            .front()
            .and_then(|front| self.short_said.get(&front.key))
            .is_some_and(|at| answered_us.is_none_or(|answered| answered <= *at))
    }

    /// When the news first in line came in, on the voice's clock (`now_us`
    /// now), if it waits.
    pub fn landed_us(&self, now_us: u64) -> Option<u64> {
        let found = self.found.get(&self.waiting.front()?.key)?;
        Some(now_us.saturating_sub(u64::try_from(found.elapsed().as_micros()).unwrap_or(u64::MAX)))
    }

    /// The short line of the news first in line was said at `now_us`
    /// (#8240): it stays first in line, its whole news still to tell.
    pub fn short_told(&mut self, now_us: u64) {
        let Some(front) = self.waiting.front() else {
            return;
        };
        eprintln!(
            "lamp-voice: task news short line told: task {}, {} ms after it landed",
            front.task().map_or("?".into(), |task| task.to_string()),
            self.found
                .get(&front.key)
                .map_or("?".into(), |at| at.elapsed().as_millis().to_string())
        );
        self.short_said.insert(front.key.clone(), now_us);
        self.held_said = None;
    }

    /// Journal why the news first in line is held this tick (#8240): once
    /// for each reason it is held for, with its task and how long it has
    /// waited since it came in; nothing while nothing waits or nothing
    /// holds it. Never what it says. Changes nothing told.
    pub fn held(&mut self, gates: Gates) {
        let Some(front) = self.waiting.front() else {
            self.held_said = None;
            return;
        };
        let Some(why) = gates.reason() else {
            self.held_said = None;
            return;
        };
        if self
            .held_said
            .as_ref()
            .is_some_and(|(key, said)| *key == front.key && *said == why)
        {
            return;
        }
        front.journal_beat("held", &format!(", {why}"));
        eprintln!(
            "lamp-voice: task news held: task {}, {why}, {} ms since it landed",
            front.task().map_or("?".into(), |task| task.to_string()),
            self.found
                .get(&front.key)
                .map_or("?".into(), |at| at.elapsed().as_millis().to_string())
        );
        self.held_said = Some((front.key.clone(), why));
    }

    /// [`Self::tell`], with other tasks that finished told in the same
    /// turn, at most [`TOGETHER_MOST`] in all (`LAMP_TASK_NEWS_AT_PAUSE=on`,
    /// the reviewer on #1161). A person would say them together. Told one
    /// by one, each 3 s after the lamp's words before it, three were told
    /// at about 1, 9 and 17 s, each "Oh, Claude Code just finished…", and a
    /// fourth missed the 20 s bound. Only finished tasks with an answer go
    /// together; one waiting for the person, one that stopped, a hand-over
    /// that failed and progress are told on their own. Fewer go together
    /// when one note would keep too little of each answer
    /// ([`TOGETHER_ANSWER_LEAST`]). The coordinator does not tell
    /// together while news waits for a skill ([`by_skill`]), which tells
    /// each task in its own run (#1042).
    pub fn tell_together(&mut self) -> Option<News> {
        let mut news = self.tell()?;
        let Some(first) = news.finished.clone() else {
            return Some(news);
        };
        // Where the finished ones wait in line. How many go together is
        // settled before any is taken out, so what is left keeps its place:
        // put back at the front, a task left out went ahead of one waiting
        // for the person that came before it (the reviewer on #1223).
        let mut places: Vec<usize> = self
            .waiting
            .iter()
            .enumerate()
            .filter(|(_, waiting)| waiting.finished.is_some())
            .map(|(place, _)| place)
            .take(TOGETHER_MOST - 1)
            .collect();
        let words = NewsWords::installed();
        while !places.is_empty() {
            let note = {
                let parts: Vec<&Finished> = std::iter::once(&first)
                    .chain(
                        places
                            .iter()
                            .filter_map(|place| self.waiting[*place].finished.as_ref()),
                    )
                    .collect();
                note_together(&words, &parts)
            };
            if let Some(note) = note {
                // From the back, so that the places before stay right.
                let mut others: Vec<News> = places
                    .iter()
                    .rev()
                    .filter_map(|place| self.waiting.remove(*place))
                    .collect();
                others.reverse();
                for other in &others {
                    self.taken(&other.key);
                    let _ = self.told.send(Wake::Told(other.key.clone()));
                }
                news.note = note;
                news.also = others.into_iter().map(|other| other.key).collect();
                return Some(news);
            }
            places.pop();
        }
        Some(news)
    }
}

/// Read the tasks part every [`READ_EVERY`], and at once when a task newly
/// settled is seen on `tasks/status` ([`Wake::Settled`], #560), though
/// never sooner than `woken_gap` ([`WOKEN_GAP`] on the lamp) after the read
/// before, with the tasks part's own clock (`clock`). With `sign_in` on, a
/// sign-in's news too (#1676), its question offered again when it wasn't
/// heard whole ([`crate::sign_in::AskAgain`]).
#[allow(clippy::too_many_arguments)]
fn read_forever(
    directory: &Path,
    told_file: &Path,
    offer: &Sender<News>,
    told: &Receiver<Wake>,
    shared: &Mutex<BTreeSet<String>>,
    clock: &dyn Fn() -> Option<BootClock>,
    woken_gap: Duration,
    sign_in: &SignInFollow,
) {
    let socket = directory.join("request.sock");
    let mut offered = BTreeSet::new();
    let mut follow = crate::sign_in::Follow::saying_slowly(sign_in.slow);
    let mut again = crate::sign_in::AskAgain::default();
    // Told: kept in the file, but a sign-in's question only followed, so
    // that one not heard whole is offered again (`AskAgain`).
    let keep = |key: &str, again: &mut crate::sign_in::AskAgain| {
        if !again.told(key, std::time::Instant::now()) {
            keep_told(told_file, key);
        }
    };
    // News not heard whole, to offer once more at the next read though it
    // is kept as told ([`Wake::Retell`]).
    let mut retelling = BTreeSet::new();
    loop {
        // A settled task's wake waiting here is answered by the read just
        // below.
        while let Ok(wake) = told.try_recv() {
            match wake {
                Wake::Told(key) => keep(&key, &mut again),
                Wake::Retell(key) => {
                    offered.remove(&key);
                    retelling.insert(key);
                }
                Wake::Cut(key) => {
                    again.cut(&key);
                }
                Wake::Settled => {}
            }
        }
        // Read again each time: the provider worker keeps there what the
        // person asked for and heard.
        let told_keys = read_told(told_file);
        if let Ok(mut shared) = shared.lock() {
            shared.clone_from(&told_keys);
        }
        if let Some(now) = clock() {
            let unheard: BTreeSet<String> = told_keys.difference(&retelling).cloned().collect();
            for news in read_once_with(&socket, &now, &unheard, &offered, &retelling) {
                offered.insert(news.key.clone());
                if offer.send(news).is_err() {
                    return;
                }
            }
        }
        // Offered once more, or past telling: either way not again.
        retelling.clear();
        // A sign-in the person began by voice (#1676, `crate::sign_in`): its
        // code if it came late, the question once approved in Harness, and
        // how it ended, each told once; read again soon while one is open.
        let (sign_in_news, sign_in_open) = if sign_in.on {
            // A question taken to be told but not heard whole (cut short,
            // or its turn not heard) is offered again while it is asked.
            let heard = sign_in
                .heard
                .lock()
                .map(|heard| heard.clone())
                .unwrap_or_default();
            // Heard whole: kept as told from now, as other news is.
            for key in again.heard(&heard) {
                keep_told(told_file, &key);
            }
            for key in again.due(sign_in.again_after, std::time::Instant::now()) {
                eprintln!(
                    "lamp-voice: the sign-in's question ({key}) was not heard whole: offered again"
                );
                offered.remove(&key);
            }
            crate::sign_in::news(directory, &offered, &mut follow)
        } else {
            (Vec::new(), false)
        };
        for sign_in_note in sign_in_news {
            let crate::sign_in::SignInNews { key, note, until } = sign_in_note;
            if told_keys.contains(&key) {
                continue;
            }
            offered.insert(key.clone());
            let news = News {
                key,
                note,
                until,
                progress: None,
                finished: None,
                also: Vec::new(),
                short: None,
            };
            if offer.send(news).is_err() {
                return;
            }
        }
        // Wait for the next read, keeping what is told the moment it is
        // told: on lamp-4ace on 2026-10-15 a build whose provider ended
        // just after news was told told the same news three times, each
        // time before this thread's next pass had kept it. A task newly
        // settled ends the wait (#560), including one seen while the read
        // above was under way, though never sooner than `woken_gap` after
        // that read.
        let read_at = std::time::Instant::now();
        let mut next = read_at
            + if sign_in_open {
                crate::sign_in::READ_OPEN_EVERY
            } else {
                READ_EVERY
            };
        loop {
            let left = next.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                break;
            }
            match told.recv_timeout(left) {
                Ok(Wake::Told(key)) => keep(&key, &mut again),
                Ok(Wake::Settled) => next = next.min(read_at + woken_gap),
                Ok(Wake::Retell(key)) => {
                    offered.remove(&key);
                    retelling.insert(key);
                    next = next.min(read_at + woken_gap);
                }
                // A question talked over (#5198): read now, so it is
                // offered again by the next pause.
                Ok(Wake::Cut(key)) => {
                    if again.cut(&key) {
                        next = next.min(read_at + woken_gap);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

/// Whether `status` lists a task settled that `seen` does not have: its
/// store, task and when it settled (#560). `seen` becomes what `status`
/// lists, so it never holds more than one status does. A task stays listed
/// for the tasks part's `SETTLED_FOR_MS` on every status published, so it
/// wakes the reader once; one gone from a status and listed again wakes
/// it again, which costs only a read.
fn newly_settled(status: &TaskStatus, seen: &mut BTreeSet<(String, u64, u64)>) -> bool {
    let listed: BTreeSet<_> = status
        .settled
        .iter()
        .map(|settled| (status.store_id.clone(), settled.task, settled.at_unix_ms))
        .collect();
    let new = !listed.is_subset(seen);
    *seen = listed;
    new
}

/// Wake the reader (`wake`) each time `tasks/status` lists a task newly
/// settled (#560): the tasks part publishes one the moment it keeps it, so
/// the news is read then and not up to [`READ_EVERY`] later. Ends when
/// `stopping` is set or the reader has gone.
fn wake_on_settled(mut statuses: Subscriber, wake: &Sender<Wake>, stopping: &AtomicBool) {
    let mut seen = BTreeSet::new();
    while !stopping.load(Ordering::Relaxed) {
        match statuses.recv(SETTLED_WAIT) {
            Ok(Some(message)) => {
                if let Ok(status) = message.parse::<TaskStatus>()
                    && status.check().is_ok()
                    && newly_settled(&status, &mut seen)
                    && wake.send(Wake::Settled).is_err()
                {
                    return;
                }
            }
            Ok(None) => {}
            Err(_) => std::thread::sleep(SETTLED_WAIT),
        }
    }
}

/// The boot and its clock as the tasks part keeps them (`CLOCK_BOOTTIME`,
/// which `/proc/uptime` reads).
#[derive(Clone, Debug)]
pub struct BootClock {
    pub boot_id: String,
    pub ms: u64,
}

fn boot_clock() -> Option<BootClock> {
    let boot_id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    let uptime = std::fs::read_to_string("/proc/uptime").ok()?;
    let seconds: f64 = uptime.split_whitespace().next()?.parse().ok()?;
    Some(BootClock {
        boot_id: boot_id.trim().to_owned(),
        ms: (seconds * 1_000.0) as u64,
    })
}

fn ask(socket: &Path, line: &Value) -> Option<Value> {
    crate::tools::exchange_up_to(
        socket,
        line,
        ASK_DEADLINE,
        crate::tools::MAX_TASKS_ANSWER_BYTES,
    )
    .filter(|answer| answer["ok"] == json!(true))
}

/// Immutable task metadata, either a list item or a `get_task` answer.
/// Older Tasks builds omit it; only an explicit boolean true opts out.
fn no_news(task: &Value) -> bool {
    task["no_news"].as_bool() == Some(true) || task["task"]["no_news"].as_bool() == Some(true)
}

/// Every piece of news there is now that has not been told or offered.
fn read_once(
    socket: &Path,
    now: &BootClock,
    told: &BTreeSet<String>,
    offered: &BTreeSet<String>,
) -> Vec<News> {
    read_once_with(socket, now, told, offered, &BTreeSet::new())
}

/// Until when news settled `age_ms` ago may be told once more
/// ([`RETELL_WITHIN_MS`]); none when that is over already.
fn retell_until(age_ms: u64) -> Option<Instant> {
    let left = RETELL_WITHIN_MS
        .checked_sub(age_ms)
        .filter(|left| *left > 0)?;
    Instant::now().checked_add(Duration::from_millis(left))
}

/// [`read_once`], with the news in `retelling` being offered once more
/// ([`RETELL_ENVIRONMENT`]): only within [`RETELL_WITHIN_MS`] of its work
/// settling, let go when that is over.
fn read_once_with(
    socket: &Path,
    now: &BootClock,
    told: &BTreeSet<String>,
    offered: &BTreeSet<String>,
    retelling: &BTreeSet<String>,
) -> Vec<News> {
    // Read once there is news to put in words, not at each look.
    let words = std::cell::LazyCell::new(NewsWords::installed);
    let mut news = Vec::new();
    let mut after = 0;
    loop {
        let Some(page) = ask(socket, &json!({"op":"list","after_id":after})) else {
            return news;
        };
        let store = page["store_id"].as_str().unwrap_or_default().to_owned();
        for item in page["items"].as_array().into_iter().flatten() {
            if no_news(item) {
                continue;
            }
            let Some(id) = item["id"].as_u64() else {
                continue;
            };
            // Work the person said yes to that went into one of their
            // earlier sessions (lamp-tasks' `serve --reply-named`, #5535):
            // which one is told at once, so a wrong one is heard (the
            // Reviewer-lead's P2 on #5784 at 71bf964baa). Its finish is
            // news of its own, below.
            if let Some(session) = joined_hand_over(item, now) {
                let key = format!("{store}:{id}:joined");
                let until = if retelling.contains(&key) {
                    let ended = item["dispatch"]["finished"]["monotonic_ms"]
                        .as_u64()
                        .unwrap_or_default();
                    retell_until(now.ms.saturating_sub(ended)).map(Some)
                } else {
                    Some(None)
                };
                if let Some(until) = until
                    && !told.contains(&key)
                    && !offered.contains(&key)
                    && let Some(task) = ask(socket, &json!({"op":"get_task","id":id}))
                    && !no_news(&task)
                    && let Some(note) = note_joined(&words, &task, session)
                {
                    news.push(News {
                        key,
                        note,
                        until,
                        progress: None,
                        finished: None,
                        also: Vec::new(),
                        short: None,
                    });
                }
            }
            // A start that timed out, still being checked (lamp-tasks'
            // `start_checking`, #8170): said as being checked, never as
            // failed, and once settled told by what became of it.
            if checking_hand_over(item, now) {
                let key = format!("{store}:{id}:checking");
                if !retelling.contains(&key)
                    && !told.contains(&key)
                    && !offered.contains(&key)
                    && let Some(task) = ask(socket, &json!({"op":"get_task","id":id}))
                    && !no_news(&task)
                    && !crate::made_skill::is_brief(task["text"].as_str().unwrap_or_default())
                    && let Some(note) = note_checking(&words, &task)
                {
                    news.push(News {
                        key,
                        note,
                        until: None,
                        progress: None,
                        finished: None,
                        also: Vec::new(),
                        short: None,
                    });
                }
                continue;
            }
            // Work the person said yes to that never reached its agent is
            // news too: the lamp said it was handing it over.
            if let Some(failed) = failed_hand_over(item, now) {
                // A hand-over the person stopped (`crate::task_stop`): its
                // stop line was said, so it is never told as one that failed.
                if crate::task_stop::hand_over_ended_quietly(&store, item) {
                    continue;
                }
                let key = format!("{store}:{id}:hand-over");
                // The computer has no such folder, or the engine isn't
                // signed in on it: lamp-tasks says so only with `serve
                // --folder-missing` (#2840) and `serve --engines-ready`
                // (openharness#1788).
                let code = told_code(
                    item["dispatch"]["code"].as_str(),
                    item["dispatch"]["finished"]["monotonic_ms"].as_u64(),
                );
                // Told once more only within its time of the hand-over
                // ending, as `failed_hand_over` read it.
                let until = if retelling.contains(&key) {
                    let ended = item["dispatch"]["finished"]["monotonic_ms"]
                        .as_u64()
                        .unwrap_or_default();
                    match retell_until(now.ms.saturating_sub(ended)) {
                        Some(until) => Some(until),
                        None => continue,
                    }
                } else {
                    None
                };
                if !told.contains(&key)
                    && !offered.contains(&key)
                    && let Some(task) = ask(socket, &json!({"op":"get_task","id":id}))
                    && !no_news(&task)
                    // A make handed to the lamp's agent
                    // (`LAMP_MAKE_SKILL_AGENT`): the voice says what became
                    // of it, never this news.
                    && !crate::made_skill::is_brief(task["text"].as_str().unwrap_or_default())
                    && let Some(note) = note_failed(&words, &task, failed, code)
                {
                    news.push(News {
                        key,
                        note,
                        until,
                        progress: None,
                        finished: None,
                        also: Vec::new(),
                        short: None,
                    });
                }
                continue;
            }
            if item["observations"].as_u64().unwrap_or(0) == 0 {
                continue;
            }
            let Some(task) = ask(socket, &json!({"op":"get_task","id":id})) else {
                continue;
            };
            if no_news(&task) {
                continue;
            }
            let Some((observation_id, age_ms)) = newest_settled(&task, now) else {
                continue;
            };
            let key = format!("{store}:{id}:{observation_id}");
            // A skill's brief handed over before the lamp made skills
            // itself: its answer is files, never read out.
            if crate::made_skill::is_brief(task["text"].as_str().unwrap_or_default()) {
                continue;
            }
            if told.contains(&key) || offered.contains(&key) || age_ms > OLDEST_MS {
                continue;
            }
            let until = if retelling.contains(&key) {
                match retell_until(age_ms) {
                    Some(until) => Some(until),
                    None => continue,
                }
            } else {
                None
            };
            let Some(observation) = ask(
                socket,
                &json!({"op":"get_observation","id":id,"observation_id":observation_id}),
            ) else {
                continue;
            };
            let mut data = observation["data"].clone();
            // Work the person stopped ends quietly: its stop line was
            // said already (`crate::task_stop`).
            let end = crate::task_stop::EndSeen {
                observation: observation_id,
                at: std::time::Instant::now()
                    .checked_sub(Duration::from_millis(age_ms))
                    .unwrap_or_else(std::time::Instant::now),
            };
            if crate::task_stop::ended_quietly(&store, id, &data, Some(end)) {
                continue;
            }
            // Its stop was told "not confirmed yet", and is confirmed now
            // (`task_stop::TOLD_AGAIN_WITHIN`, the lamp row on #8996): that
            // one line only, never a stopped report.
            if crate::task_stop::says_stopped_by_person(&data) {
                news.push(News {
                    key,
                    note: unprompted(&crate::task_stop::say(&words.stopped_as_asked)),
                    until,
                    progress: None,
                    finished: None,
                    also: Vec::new(),
                    short: None,
                });
                continue;
            }
            // The watch follows an idle answer and keeps the end the agent
            // went on to; Harness gives that answer with the earlier one at
            // its front (lamp-75c9, 2026-10-16, "…once it finishes.done"),
            // which was told already: only what came after is news.
            if let Some(earlier) = earlier_idle(&task, observation_id).and_then(|earlier_id| {
                ask(
                    socket,
                    &json!({"op":"get_observation","id":id,"observation_id":earlier_id}),
                )
            }) && let Some(rest) = went_on(
                earlier["data"]["answer"].as_str().unwrap_or_default(),
                data["answer"].as_str().unwrap_or_default(),
            ) {
                data["answer"] = json!(rest);
            }
            let (note, finished) = (
                note(&words, &task, &data, age_ms),
                finished(&task, &data, age_ms),
            );
            if let Some(note) = note {
                news.push(News {
                    key,
                    note,
                    until,
                    progress: None,
                    finished,
                    also: Vec::new(),
                    short: short_note(&data),
                });
            }
        }
        match page["next_after_id"].as_u64() {
            Some(next) if next > after => after = next,
            _ => return news,
        }
    }
}

/// The newest observation before `observation_id` in which the task's agent
/// had finished with an answer: what a later answer may begin with.
fn earlier_idle(task: &Value, observation_id: u64) -> Option<u64> {
    task["observations"]
        .as_array()?
        .iter()
        .filter(|observation| observation["state"].as_str() == Some("idle"))
        .filter_map(|observation| observation["id"].as_u64())
        .filter(|id| *id < observation_id)
        .max()
}

/// What `answer` says after `earlier`, when it begins with it: the part of
/// the agent's answer that is new. None when it does not, or adds nothing.
fn went_on<'a>(earlier: &str, answer: &'a str) -> Option<&'a str> {
    let earlier = earlier.trim();
    let rest = answer.trim_start().strip_prefix(earlier)?.trim();
    (!earlier.is_empty() && !rest.is_empty()).then_some(rest)
}

/// The task's newest observation in which its agent had finished, stopped,
/// or stopped to ask, and how long ago it was seen: only one seen in this
/// boot can be dated.
fn newest_settled(task: &Value, now: &BootClock) -> Option<(u64, u64)> {
    task["observations"]
        .as_array()?
        .iter()
        .filter(|observation| {
            matches!(
                observation["state"].as_str(),
                Some("idle" | "needs-input" | "stopped" | "failed")
            )
        })
        .filter_map(|observation| {
            let seen = &observation["observed"];
            (seen["boot_id"].as_str() == Some(now.boot_id.as_str())).then_some(())?;
            Some((
                observation["id"].as_u64()?,
                now.ms.saturating_sub(seen["monotonic_ms"].as_u64()?),
            ))
        })
        .max_by_key(|(id, _)| *id)
}

/// Whether a task the person said yes to failed to reach its agent within
/// the last [`JUST_MS`] of this boot: `false` when it surely did not start,
/// `true` when it may have.
fn failed_hand_over(item: &Value, now: &BootClock) -> Option<bool> {
    let dispatch = &item["dispatch"];
    let unsure = match dispatch["state"].as_str()? {
        "not_sent" => false,
        // Still being checked (#8170): never a failure ([`checking_hand_over`]).
        "uncertain" if dispatch["code"].as_str() == Some(START_CHECKING) => return None,
        "uncertain" => true,
        // Said yes to, then never sent before its queued life ended
        // (`expired`, #8601, El's P2 on #8666: a task behind held ones in
        // the queue): told once as one that did not reach its agent. A
        // prepared task never said yes to expires too, and stays unsaid
        // (no `confirmed`, below).
        "invalidated" if dispatch["code"].as_str() == Some(EXPIRED) => false,
        // Said yes to, still queued when lamp-tasks restarted (an update),
        // so never sent (`restart`): told once the same way. Only when the
        // yes was in this boot as well: across a reboot how long ago it was
        // asked is not known, and "just now" could be hours late. And only
        // when the yes is at most a queued life plus "just now" old
        // ([`YES_MS`]): a lamp-tasks that stayed down for hours (its start
        // limit) and came back in the same boot ends the task at that late
        // start, and it is not told then. A task that was being sent at the
        // restart is `uncertain`, above.
        "invalidated"
            if dispatch["code"].as_str() == Some(RESTART)
                && dispatch["confirmed"]["boot_id"].as_str() == Some(now.boot_id.as_str())
                && dispatch["confirmed"]["monotonic_ms"]
                    .as_u64()
                    .is_some_and(|ms| now.ms.saturating_sub(ms) <= YES_MS) =>
        {
            false
        }
        _ => return None,
    };
    if dispatch["confirmed"].is_null() {
        return None;
    }
    let finished = &dispatch["finished"];
    (finished["boot_id"].as_str() == Some(now.boot_id.as_str())
        && now.ms.saturating_sub(finished["monotonic_ms"].as_u64()?) <= JUST_MS)
        .then_some(unsure)
}

/// lamp-tasks' code for a task past its life before it was sent
/// (`lamp_tasks::engine`'s `tick`).
const EXPIRED: &str = "expired";

/// lamp-tasks' code for work a restart of it ended (`Engine::open`): a
/// queued task is `invalidated`, one being sent `uncertain`.
const RESTART: &str = "restart";

/// lamp-tasks' queued life (`lamp_tasks::engine::QUEUED_MS`, never linked
/// here; a test keeps the two the same).
const QUEUED_MS: u64 = 30 * 60_000;

/// The oldest yes a task that a restart ended is told for: a task waits in
/// the queue at most [`QUEUED_MS`], and it is told within [`JUST_MS`] of
/// the restart.
const YES_MS: u64 = QUEUED_MS + JUST_MS;

/// lamp-tasks' code for a new start that timed out and is being checked
/// (#8170): its dispatch stays `uncertain`, and it is never sent again.
const START_CHECKING: &str = "start_checking";

/// Whether a task the person said yes to is a start that timed out, being
/// checked (#8170), ended within the last [`JUST_MS`] of this boot.
fn checking_hand_over(item: &Value, now: &BootClock) -> bool {
    let dispatch = &item["dispatch"];
    let finished = &dispatch["finished"];
    dispatch["state"].as_str() == Some("uncertain")
        && dispatch["code"].as_str() == Some(START_CHECKING)
        && !dispatch["confirmed"].is_null()
        && finished["boot_id"].as_str() == Some(now.boot_id.as_str())
        && finished["monotonic_ms"]
            .as_u64()
            .is_some_and(|ms| now.ms.saturating_sub(ms) <= JUST_MS)
}

/// A start being checked ([`checking_hand_over`]), fitted to one written
/// turn as a failed one is ([`note_failed`]).
fn note_checking(words: &NewsWords, task: &Value) -> Option<String> {
    let (asked, _) = quoted(asked_text(task)?, MOST_TASK_CHARS);
    let who = who(task);
    fitted(&asked, "", false, |asked, _, _| {
        unprompted(&fill(&words.checking, &[("asked", asked), ("who", who)]))
    })
}

/// The earlier session of the person's that a task they said yes to went
/// into within the last [`JUST_MS`] of this boot, as lamp-tasks keeps it
/// (`dispatch.joined`: its `name`, its first `ask`); none for a new
/// session, or one the router chose, which keep none.
fn joined_hand_over<'a>(item: &'a Value, now: &BootClock) -> Option<&'a Value> {
    let dispatch = &item["dispatch"];
    if dispatch["state"].as_str()? != "accepted"
        || dispatch["confirmed"].is_null()
        || !dispatch["joined"].is_object()
    {
        return None;
    }
    let finished = &dispatch["finished"];
    (finished["boot_id"].as_str() == Some(now.boot_id.as_str())
        && now.ms.saturating_sub(finished["monotonic_ms"].as_u64()?) <= JUST_MS)
        .then_some(&dispatch["joined"])
}

/// The most of a joined session's name or first ask quoted in its note:
/// lamp-tasks keeps 80 characters of an ask.
const MOST_SESSION_CHARS: usize = 80;

/// Which earlier session a task went into ([`joined_hand_over`]), fitted
/// to one written turn: by its name, or, with none, by what it was first
/// asked; none with neither.
fn note_joined(words: &NewsWords, task: &Value, session: &Value) -> Option<String> {
    let (asked, _) = quoted(asked_text(task)?, MOST_TASK_CHARS);
    let who = who(task);
    let said = |key: &str| {
        session[key]
            .as_str()
            .map(|text| quoted(text, MOST_SESSION_CHARS).0)
            .filter(|text| !text.is_empty())
    };
    let (line, slot, value) = match (said("name"), said("ask")) {
        (Some(name), _) => (&words.joined, "session", name),
        (None, Some(ask)) => (&words.joined_asked, "earlier", ask),
        (None, None) => return None,
    };
    // Closed, and reopened for it (lamp-tasks' `LAMP_TASKS_RESUME_CLOSED`):
    // said so, and whether its earlier conversation came back.
    let reopened = match session["resumed"].as_bool() {
        Some(true) => Some(&words.joined_reopened),
        Some(false) => Some(&words.joined_fresh),
        None => None,
    };
    fitted(&asked, "", false, |asked, _, _| {
        let said = fill(
            line,
            &[("asked", asked), ("who", who), (slot, value.as_str())],
        );
        unprompted(&match reopened {
            Some(reopened) => format!("{said} {reopened}"),
            None => said,
        })
    })
}

/// lamp-tasks' code for a task refused at once because its agent is not the
/// lamp's default now (`lamp_tasks::direct::NOT_DEFAULT`; lamp-tasks is
/// only a dev-dependency here, so a test holds the two the same).
const NOT_DEFAULT_CODE: &str = "agent_not_lamp_default";
/// lamp-tasks' last words for a task its agent switch ended
/// (`lamp_tasks::direct::SWITCHED`, held the same by a test).
const SWITCHED_WORDS: &str =
    "This task ended because the lamp switched to another agent. Please ask again.";
/// lamp-tasks' last words for a task whose stop it could not resolve in
/// time, ended `failed` with its end unknown (`lamp_tasks::direct::LOST_TRACK`,
/// the exact text: lamp-tasks gives no code for it).
const LOST_TRACK_WORDS: &str = "I lost track of this task after you asked me to stop it, so it may still be running. Please check on it.";

/// The refusal code a failed hand-over is told by: Harness not running
/// only when it was refused within
/// [`crate::skill_words::NOT_READY_WITHIN_MS`] of the lamp's start, at
/// `refused_ms` on lamp-tasks' boot clock; past it, none, so the plain
/// failure is told, as before (El's P2 on #7351). OpenClaw's Gateway not
/// ready is told as not ready at any time (#8601): lamp-update stops it on
/// a lamp whose default isn't OpenClaw, so a cold start long after boot is
/// the usual case, and lamp-tasks gives it up only after its own hold.
fn told_code(code: Option<&str>, refused_ms: Option<u64>) -> Option<&str> {
    match code {
        Some("harness_not_running") if !crate::skill_words::not_ready_told(refused_ms) => None,
        code => code,
    }
}

/// A hand-over that did not reach its agent, fitted to one written turn
/// like other news ([`fitted`]): the task's words are cut first
/// (reviewer-two's P2 on #2875). A missing folder's note with a computer
/// name that leaves no room says "their computer"; still over, it is told
/// as a plain failure. So is an engine not signed in on the computer.
fn note_failed(
    words: &NewsWords,
    task: &Value,
    unsure: bool,
    code: Option<&str>,
) -> Option<String> {
    let (asked, _) = quoted(asked_text(task)?, MOST_TASK_CHARS);
    let who = who(task);
    let say = |line: &str, computer: &str| {
        fitted(&asked, "", false, |asked, _, _| {
            unprompted(&fill(
                line,
                &[("asked", asked), ("who", who), ("computer", computer)],
            ))
        })
    };
    let refused = match code {
        Some("folder_missing") => Some(&words.failed_folder),
        Some("engine_signed_out") => Some(&words.failed_signed_out),
        Some("engine_no_prompt") => Some(&words.failed_no_prompt),
        // A session the person named that is busy (#5535, `serve
        // --reply-named`) is told as a busy routed one.
        Some("agent_busy" | "session_busy" | "reply_not_idle") => Some(&words.failed_busy),
        // A named session that is closed or only stopped (#5535, the first
        // builder's ruling on #5784's follow-up): how to open it again, or
        // a new one in the same project; nothing is started on its own.
        Some("session_closed" | "session_stopped") => Some(&words.failed_closed),
        // Reopening it could not be confirmed yet (`LAMP_TASKS_RESUME_CLOSED`):
        // the same, and that they may try again in a moment.
        Some("session_resume_unconfirmed") => Some(&words.failed_closed_soon),
        // The lamp is still getting ready: its OpenClaw Gateway did not
        // answer in time, or Harness is not running yet (#7282). Told so
        // at once, not as a hand-over that could not be started.
        Some("openclaw_gateway_not_ready" | "harness_not_running") => Some(&words.failed_not_ready),
        // The lamp's kept session got stuck under it and is being restarted
        // (#7906 sign 5): ended at once, the person asks again later.
        Some("one_session_stuck") => Some(&words.failed_stuck),
        // OpenClaw is not the lamp's agent now (the lamp runs Hermes):
        // refused at once by lamp-tasks, told as that, never as a
        // hand-over that failed.
        Some(NOT_DEFAULT_CODE) => Some(&words.failed_not_default),
        // A start that timed out, checked, and never begun (#8170).
        Some("not_started") => Some(&words.failed_not_started),
        _ => None,
    };
    // ...or checked, and not sure it began (#8170): never said as failed.
    if unsure && code == Some("start_unsure") {
        return say(&words.start_unsure, "");
    }
    if let Some(line) = refused
        && !unsure
    {
        let note = say(line, &their_computer(task)).or_else(|| say(line, "their computer"));
        if note.is_some() {
            return note;
        }
    }
    let line = if unsure {
        &words.failed_unsure
    } else {
        &words.failed
    };
    say(line, "")
}

/// News said unprompted, as the voice frames it: "(Nobody has spoken. "
/// opens it, which `messages` reads, and ")" closes it.
/// Whether anyone was at the lamp since news came in (`landed_us`, the
/// voice's clock): seen there now (`present`), or heard speaking
/// (`last_speech_us`) or speaking to it (`said_at_us`) since. News that has
/// waited [`WAITS_AT_MOST`] into a room with nobody waits as before
/// (#8240).
pub fn someone_since(
    landed_us: u64,
    present: bool,
    last_speech_us: u64,
    said_at_us: Option<u64>,
) -> bool {
    present || last_speech_us >= landed_us || said_at_us.is_some_and(|at| at >= landed_us)
}

/// The note for the one short line said in place of a settled agent's
/// news to a room still talking ([`WAITS_AT_MOST`], #8240): its fixed line
/// for the agent's state; none when the news fits one short line already
/// (an answer of at most [`SHORT_FITS_CHARS`], whole).
pub(crate) fn short_note(data: &Value) -> Option<String> {
    // Lost track of: one short line already, never "has stopped".
    if lost_track(data) {
        return None;
    }
    let answer = data["answer"].as_str().unwrap_or_default().trim();
    let line = match data["state"].as_str()? {
        "idle"
            if answer.chars().count() <= SHORT_FITS_CHARS && data["truncated"] != json!(true) =>
        {
            return None;
        }
        "idle" => SHORT_DONE,
        "needs-input" => SHORT_ASKING,
        _ => SHORT_STOPPED,
    };
    Some(unprompted(&format!(
        "People near you are still talking. Say only these words, once, and nothing more, then let them go on: \"{line}\""
    )))
}

/// The short line `short` ([`short_note`]) as said right after the lamp
/// answered someone (#8783): "By the way, ...", with nothing about a room
/// still talking. A line of no known kind is left as it is.
fn by_the_way(short: &str) -> String {
    [
        (SHORT_DONE, BY_THE_WAY_DONE),
        (SHORT_ASKING, BY_THE_WAY_ASKING),
        (SHORT_STOPPED, BY_THE_WAY_STOPPED),
    ]
    .into_iter()
    .find(|(line, _)| short.contains(line))
    .map_or_else(
        || short.to_owned(),
        |(_, line)| {
            unprompted(&format!(
                "Say only these words, once, and nothing more: \"{line}\""
            ))
        },
    )
}

pub(crate) fn unprompted(words: &str) -> String {
    format!("(Nobody has spoken. {words})")
}

/// Who the work went to, as the person calls them: the name the voice knows
/// the engine's agent by (`agent_tasks::KINDS`), so every engine it hands
/// work to is named in its news (a Hermes task was told as Claude Code's);
/// Claude Code, the default target's, for a task naming no known engine.
pub(crate) fn who(task: &Value) -> &'static str {
    // The lamp's own engine is never named to the person (the owner,
    // #7930): the lamp did it.
    if on_the_lamp(task) {
        return crate::agent_tasks::OWN_ENGINE;
    }
    engine_of(task)
        .as_str()
        .and_then(crate::agent_tasks::name_of)
        .unwrap_or("Claude Code")
}

/// Where the rest of a task's answer is: "their MacBook Air" for a computer
/// known by its own name (`LAMP_TASKS_MACHINE_NAMES`, #1676), else "their
/// computer", as without it; for Devin Cloud, which works on no computer,
/// "the Devin session in Harness".
pub(crate) fn their_computer(task: &Value) -> String {
    if engine_of(task) == "devin-cloud" {
        return "the Devin session in Harness".to_owned();
    }
    if on_the_lamp(task) {
        return "the lamp".to_owned();
    }
    alias_of(task)
        .as_str()
        .and_then(crate::agent_tasks::machine_name)
        .map_or_else(
            || "their computer".to_owned(),
            |name| format!("their {name}"),
        )
}

/// Whether the work was done on the lamp itself, by OpenClaw or Hermes
/// there (`lamp-tasks` with `LAMP_OPENCLAW_ON_LAMP` or `LAMP_HERMES_ON_LAMP`,
/// #5978, #6226), or by another of the lamp's own engines as the tasks
/// part last said them (Codex, Claude Code run directly, #9646, #9647;
/// `crate::agent_tasks::lamp_engines`), so a computer someone named `lamp`
/// by hand is still no lamp.
pub(crate) fn on_the_lamp(task: &Value) -> bool {
    *alias_of(task) == crate::agent_tasks::LAMP_TARGET
        && engine_of(task).as_str().is_some_and(|engine| {
            engine == "hermes"
                || engine == "openclaw"
                || crate::agent_tasks::lamp_engines()
                    .iter()
                    .any(|own| own == engine)
        })
}

/// Where the task's work is, as a `get_task` answer names it: the machine
/// its named session was found on (`task.dispatch.joined_on`, #5978) when
/// the lamp's hand-over joined one on a computer, else its target's alias
/// (`task.target_alias`, or `target_alias` as a shaped entry names it).
fn alias_of(task: &Value) -> &Value {
    let joined = &task["task"]["dispatch"]["joined_on"]["alias"];
    if joined.is_string() {
        return joined;
    }
    let alias = &task["task"]["target_alias"];
    if alias.is_string() {
        alias
    } else {
        &task["target_alias"]
    }
}

/// The engine of the agent doing the work: the joined session's (#5978),
/// else the launch target's.
fn engine_of(task: &Value) -> &Value {
    let joined = &task["task"]["dispatch"]["joined_on"]["engine"];
    if joined.is_string() {
        joined
    } else {
        &task["target"]["engine"]
    }
}

/// What a note of work done on the lamp itself adds (#5978): the person
/// hears that the lamp did it, here, and never which agent ran it (the
/// owner, #7930, [`crate::agent_tasks::NO_AGENT_NAME`]).
static ON_THE_LAMP: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        " It was done here on the lamp itself, not on their computer: say so in the same breath (\"I did it here on the lamp\"). {}",
        crate::agent_tasks::NO_AGENT_NAME
    )
});

/// At most `most` characters of `text` on one line, with no double quotes
/// to end the note's quotation early.
pub(crate) fn quoted(text: &str, most: usize) -> (String, bool) {
    let flat: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('"', "'");
    let cut = flat.chars().count() > most;
    (flat.chars().take(most).collect(), cut)
}

/// Whether settled look `data` is a task lamp-tasks lost track of after
/// the person's stop: `failed` (or `stopped`) with [`LOST_TRACK_WORDS`] as
/// its last words.
fn lost_track(data: &Value) -> bool {
    matches!(data["state"].as_str(), Some("failed" | "stopped"))
        && data["answer"].as_str().map(str::trim) == Some(LOST_TRACK_WORDS)
}

/// What the model is told, for the agent's state; none when there is
/// nothing to tell.
fn note(words: &NewsWords, task: &Value, data: &Value, age_ms: u64) -> Option<String> {
    let who = who(task);
    // A question task (`agent_tasks::QUESTION`) is told as its answer.
    let question = crate::agent_tasks::question_of(task["text"].as_str()?).is_some();
    let computer = their_computer(task);
    let lamp = on_the_lamp(task) && data["state"] == "idle";
    let (asked, _) = quoted(asked_text(task)?, MOST_TASK_CHARS);
    let (answer, cut) = quoted(
        data["answer"].as_str().unwrap_or_default(),
        MOST_ANSWER_CHARS,
    );
    let cut = cut || data["truncated"] == json!(true);
    let when = if age_ms <= JUST_MS {
        &words.just
    } else {
        &words.while_ago
    };
    // Devin Cloud is read as done whether or not it asked something
    // (openharness#1449, `harness::state_of`): a question in its answer is
    // said, with where they answer it, not told as a result (Jarvis's P2 on
    // #2240).
    let (no_question_cut, no_question) = if task["target"]["engine"] == "devin-cloud" {
        let asks = fill(&words.asks, &[("computer", &computer)]);
        (
            fill(&words.and_no_question_asks, &[("asks", &asks)]),
            fill(&words.no_question_asks, &[("asks", &asks)]),
        )
    } else {
        (words.and_no_question.clone(), words.no_question.clone())
    };
    let state = match data["state"].as_str()? {
        "idle" if !answer.is_empty() => "idle",
        state @ ("needs-input" | "stopped" | "failed") => state,
        _ => return None,
    };
    // Stopped or failed by the lamp's agent switch: lamp-tasks gives its
    // fixed words as the task's last (`direct::SWITCHED`).
    let switched = matches!(state, "stopped" | "failed")
        && data["answer"].as_str().map(str::trim) == Some(SWITCHED_WORDS);
    // Said as the lamp's exact line in its language, never a prompt the chat
    // model words (`agent_switch_told::ended_note`).
    if switched {
        return crate::agent_switch_told::ended_note(crate::language::at_start());
    }
    // Its stop was never resolved, so its end is unknown (lamp-tasks'
    // `direct::LOST_TRACK`, the Reviewer's P2 1 on #8996): Task news'
    // `lost_track` line, said whole. Never a stop told, and never the
    // lamp's own words quoted as the agent's.
    if lost_track(data) {
        let line = fill(&words.lost_track, &[("asked", &asked), ("who", who)]);
        return Some(unprompted(&crate::task_stop::say(&line)));
    }
    let say = |asked: &str, answer: &str, more: &str| {
        let said = format!("{answer}{more}");
        let (line, no_question, waiting) = match state {
            // Cut: the gist first, from what is kept, then where the rest is.
            "idle" if !more.is_empty() => {
                let line = if question {
                    &words.answered_cut
                } else {
                    &words.done_cut
                };
                (line, no_question_cut.as_str(), String::new())
            }
            "idle" => (
                if question {
                    &words.answered
                } else {
                    &words.done
                },
                no_question.as_str(),
                String::new(),
            ),
            "needs-input" if said.is_empty() => {
                (&words.asking, "", waiting(words, who, &computer, ""))
            }
            "needs-input" => (
                &words.asking_said,
                "",
                waiting(words, who, &computer, answer),
            ),
            _ => (&words.stopped, "", String::new()),
        };
        let filled = fill(
            line,
            &[
                ("who", who),
                ("when", when),
                ("asked", asked),
                ("answer", &said),
                ("computer", &computer),
                ("no_question", no_question),
                ("waiting", &waiting),
            ],
        );
        if lamp {
            unprompted(&format!("{filled}{}", *ON_THE_LAMP))
        } else {
            unprompted(&filled)
        }
    };
    fitted(&asked, &answer, cut, say)
}

/// What the person asked, as the news says it: a question task's own
/// question (`agent_tasks::question_of`), any other task's text.
fn asked_text(task: &Value) -> Option<&str> {
    let text = task["text"].as_str()?;
    Some(crate::agent_tasks::question_of(text).unwrap_or(text))
}

/// A task finished with an answer, as [`note`] reads it, for telling with
/// others; none for any other state.
fn finished(task: &Value, data: &Value, age_ms: u64) -> Option<Finished> {
    if data["state"].as_str()? != "idle" {
        return None;
    }
    let (asked, _) = quoted(asked_text(task)?, MOST_TASK_CHARS);
    let (answer, cut) = quoted(
        data["answer"].as_str().unwrap_or_default(),
        MOST_ANSWER_CHARS,
    );
    (!answer.is_empty()).then_some(Finished {
        who: who(task),
        asked,
        answer,
        cut: cut || data["truncated"] == json!(true),
        just: age_ms <= JUST_MS,
    })
}

/// The note for finished tasks told together: what each was and the
/// beginning of its answer, the answers cut alike to one written turn
/// (`lamp_gemini::wire::MAX_NOTE_BYTES`). None if each would keep less than
/// [`TOGETHER_ANSWER_LEAST`] of an answer that is longer.
fn note_together(words: &NewsWords, parts: &[&Finished]) -> Option<String> {
    let first = parts.first()?.who;
    let how_many = match parts.len() {
        2 => &words.two,
        3 => &words.three,
        _ => return None,
    };
    let say = |answer_most: usize| {
        let mut cut = false;
        let each: Vec<String> = parts
            .iter()
            .map(|part| {
                let asked: String = part.asked.chars().take(TOGETHER_TASK_CHARS).collect();
                let answer: String = part.answer.chars().take(answer_most).collect();
                let more = if part.cut || answer.len() < part.answer.len() {
                    cut = true;
                    GOES_ON
                } else {
                    ""
                };
                let when = if part.just {
                    &words.just_now
                } else {
                    &words.a_while_ago
                };
                fill(
                    &words.together_each,
                    &[
                        ("who", part.who),
                        ("asked", &asked),
                        ("when", when),
                        ("answer", &format!("{answer}{more}")),
                    ],
                )
            })
            .collect();
        // #757's guard, as for one cut answer: once the lamp told a story
        // as only "the rest is waiting on your computer" (the reviewer on
        // #1223).
        let goes_on = if cut {
            words.together_goes_on.as_str()
        } else {
            ""
        };
        unprompted(&fill(
            &words.together,
            &[
                ("how_many", how_many),
                ("each", &each.join(" ")),
                ("first", first),
                ("goes_on", goes_on),
            ],
        ))
    };
    let longest = parts.iter().map(|part| part.answer.chars().count()).max()?;
    let mut answer_most = longest;
    loop {
        let text = say(answer_most);
        let over = text.len().saturating_sub(lamp_gemini::wire::MAX_NOTE_BYTES);
        if over == 0 {
            return Some(text);
        }
        // A character is at least one byte: each answer at the most loses
        // its share of what is over.
        answer_most = answer_most.saturating_sub(over.div_ceil(parts.len()));
        if answer_most < TOGETHER_ANSWER_LEAST.min(longest) {
            return None;
        }
    }
}

/// What the model is told to say while the agent waits for the person
/// (`needs-input`), in both the news and `check_agent_task`. Harness
/// 0.4.6's `show` carries no question while it waits (probed 2026-10-15,
/// #770): `answer` is empty or the previous answer. So the model is never
/// asked to voice a question it was not given.
pub(crate) fn waiting(words: &NewsWords, who: &str, computer: &str, answer: &str) -> String {
    let line = if answer.is_empty() {
        &words.waiting
    } else {
        &words.waiting_said
    };
    fill(line, &[("who", who), ("computer", computer)])
}

/// A progress decision that is to be told: what it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Wanted {
    store: String,
    task: u64,
    change: u32,
    /// The run of the tasks part that counted the change.
    run: u64,
    /// Seconds the agent has been at it, as `tasks/status` says.
    working_s: Option<u64>,
}

impl Wanted {
    /// What is kept as told. The run is in it: a restart of the tasks part
    /// keeps the store and the task numbers and counts changes from
    /// nothing, and its change 1 is not the last run's (#765 review,
    /// 2026-10-15).
    fn key(&self) -> String {
        format!(
            "{}:{}:progress-{}-{}",
            self.store, self.task, self.run, self.change
        )
    }
}

/// Whether `decision`, made `age_ms` ago, is progress to tell: `progress`,
/// `say_now`, acting (not shadow), at most [`PROGRESS_FRESH_MS`] old, of
/// the store and the run `tasks/status` is of, and about that task's
/// newest change while its agent still works. Its `task` is
/// `<store>:<task>:<change>@<run>`. Why not, in one word, if not.
fn wanted(
    decision: &Decision,
    age_ms: u64,
    status: Option<&TaskStatus>,
) -> Result<Wanted, &'static str> {
    if decision.about != "progress" {
        return Err("not_progress");
    }
    if decision.choice != "say_now" {
        return Err("wait");
    }
    if decision.shadow {
        return Err("shadow");
    }
    let parts: Vec<&str> = decision
        .task
        .as_deref()
        .unwrap_or_default()
        .split(':')
        .collect();
    let [store, task, change_of_run] = parts[..] else {
        return Err("no_task");
    };
    let Some((change, run)) = change_of_run.split_once('@') else {
        return Err("no_task");
    };
    let (Ok(task), Ok(change), Ok(run)) = (
        task.parse::<u64>(),
        change.parse::<u32>(),
        run.parse::<u64>(),
    ) else {
        return Err("no_task");
    };
    if age_ms > PROGRESS_FRESH_MS {
        return Err("stale");
    }
    let Some(status) = status else {
        return Err("no_status");
    };
    if status.store_id != store {
        return Err("other_store");
    }
    if status.run != run {
        return Err("other_run");
    }
    let Some(entry) = status.tasks.iter().find(|entry| entry.task == task) else {
        return Err("not_watched");
    };
    if entry.changes > change {
        return Err("older_change");
    }
    if entry.state != AgentState::Working {
        return Err("not_working");
    }
    Ok(Wanted {
        store: store.to_owned(),
        task,
        change,
        run,
        working_s: entry.working_s,
    })
}

/// A sign in the words the person would use.
fn sign_words(words: &NewsWords, sign: Sign) -> &str {
    match sign {
        Sign::TestsPass => &words.tests_pass,
        Sign::BuildWorks => &words.build_works,
        Sign::Fixed => &words.fixed,
        Sign::Found => &words.found,
        Sign::Done => &words.part_done,
        Sign::PullRequest => &words.pull_request,
    }
}

/// What the model is told of progress: who, the task's words, the agent's
/// progress line, the signs not told yet in words and how long it has been
/// at it, cut to one written turn ([`fitted`]).
fn note_progress(
    words: &NewsWords,
    task: &Value,
    about: &str,
    signs: &BTreeSet<Sign>,
    working_s: Option<u64>,
) -> Option<String> {
    let who = who(task);
    let (asked, _) = quoted(asked_text(task)?, MOST_TASK_CHARS);
    let (about, cut) = quoted(about, MOST_ABOUT_CHARS);
    if about.is_empty() {
        return None;
    }
    let signs = if signs.is_empty() {
        String::new()
    } else {
        let each: Vec<&str> = signs.iter().map(|sign| sign_words(words, *sign)).collect();
        fill(&words.progress_signs, &[("signs", &each.join(", "))])
    };
    let time = match working_s.map(|s| (s + 30) / 60) {
        None => String::new(),
        Some(0 | 1) => words.progress_a_minute.clone(),
        Some(minutes) => fill(
            &words.progress_minutes,
            &[("minutes", &minutes.to_string())],
        ),
    };
    let say = |asked: &str, about: &str, more: &str| {
        unprompted(&fill(
            &words.progress,
            &[
                ("who", who),
                ("asked", asked),
                ("about", &format!("{about}{more}")),
                ("signs", &signs),
                ("time", &time),
            ],
        ))
    };
    fitted(&asked, &about, cut, say)
}

/// Reads progress decisions and offers each one to tell as news.
struct ProgressReader {
    socket: PathBuf,
    offer: Sender<News>,
    told: Arc<Mutex<BTreeSet<String>>>,
    stopping: Arc<AtomicBool>,
    /// Where the newest status is kept for [`TaskNews`].
    status: Arc<Mutex<Option<TaskStatus>>>,
    /// The still-working beats, when on.
    still: Option<Still>,
}

/// Each task seen at work, by store, run and task, for as long as
/// `tasks/status` lists it: its hand-over (when it was first seen at work;
/// its `working_s` counts from the ask, before the yes, lamp-ee17 27 Nov)
/// and its next beat, kept while it asks the person or reads as not at
/// work for a tick, so its beats stay at most `most` in all (#752 review).
/// Also the change count at its last beat (at first sight, before one).
type Beats = BTreeMap<(String, u64, u64), (Instant, u32, u32)>;

/// When beat `n` of `task` is due after the hand-over: `first`, then gaps
/// that grow, `every`, then a third longer each time (90, 120, 150 s by
/// default), each after the first a few seconds on by the task (0, 1 or 2
/// thirtieths of `every`), so two tasks' beats seldom fall together and
/// none comes like a clock.
fn beat_after(still: &Still, task: u64, n: u32) -> Duration {
    if n == 0 {
        return still.first;
    }
    let jitter = u32::try_from((task + u64::from(n)) % 3).unwrap_or_default();
    still.first + still.every * (n * (n + 5)) / 6 + still.every * jitter / 30
}

/// The beats due `now`, with when each is let go, the time since the
/// hand-over, and whether the progress line changed since the last beat:
/// beat `n` is due [`beat_after`] the hand-over and let go [`BEAT_LATE`]
/// after, never told late or twice; only while the task is at work, as a
/// status published within [`STATUS_STALE`] (`status_age`) says.
fn beats_due(
    still: &Still,
    status: Option<&TaskStatus>,
    status_age: Duration,
    beats: &mut Beats,
    now: Instant,
) -> Vec<(ProgressOf, Instant, Duration, bool)> {
    let Some(status) = status else {
        beats.clear();
        return Vec::new();
    };
    beats.retain(|(store, run, task), _| {
        *store == status.store_id
            && *run == status.run
            && status.tasks.iter().any(|entry| entry.task == *task)
    });
    let mut due = Vec::new();
    for entry in (status.tasks.iter()).filter(|entry| still_working(status, entry.task)) {
        let (handed, next, last) = beats
            .entry((status.store_id.clone(), status.run, entry.task))
            .or_insert((now, 0, entry.changes));
        let since = now.saturating_duration_since(*handed);
        // The newest beat whose time has come.
        let Some(slot) = (0..still.most)
            .take_while(|n| beat_after(still, entry.task, *n) <= since)
            .last()
        else {
            continue;
        };
        if slot < *next {
            continue;
        }
        // Slots past before they were looked at: never told late.
        for skipped in *next..slot {
            eprintln!(
                "lamp-voice: task news still beat dropped: task {} b{skipped}, slot passed",
                entry.task
            );
        }
        *next = slot + 1;
        if status_age > STATUS_STALE {
            eprintln!(
                "lamp-voice: task news still beat dropped: task {} b{slot}, status stale",
                entry.task
            );
            continue;
        }
        let until = *handed + beat_after(still, entry.task, slot) + BEAT_LATE.min(still.every);
        if now >= until {
            eprintln!(
                "lamp-voice: task news still beat dropped: task {} b{slot}, slot passed",
                entry.task
            );
            continue;
        }
        let rose = entry.changes > *last;
        *last = entry.changes;
        due.push((
            ProgressOf {
                store: status.store_id.clone(),
                task: entry.task,
                change: entry.changes,
                run: status.run,
                beat: Some(slot),
            },
            until,
            since,
            rose,
        ));
    }
    due
}

/// A beat falls due only while the newest `tasks/status` was published
/// within this (#8977 review): lamp-tasks quiet, the task it last showed
/// at work may have settled since. It publishes after each read, every
/// 30 s in a machine's first ten minutes of a task, then every two
/// minutes (`lamp_tasks::engine::WATCH_LATER_MS`, 120 s; checked above it
/// in `no_beat_once_the_task_settles_or_its_news_waits_or_its_slot_passed`):
/// above its slowest read, with room for the read itself, so a status on
/// time is never stale.
const STATUS_STALE: Duration = Duration::from_secs(150);

/// A beat not said within this of its time is dropped, not said late: on
/// lamp-ee17 (27 Nov) a beat held 12 s was said 4 s before its task's
/// result, and cut. Past the 10 s a beat waits after talk
/// ([`TALK_OVER_US`]), with room to spare (lamp-ee17, 28 Nov: at 10 s,
/// all three beats of a long task were dropped).
const BEAT_LATE: Duration = Duration::from_secs(15);
const _: () = assert!(BEAT_LATE.as_micros() > TALK_OVER_US as u128);

/// Whether an agent's line reads as what it is doing, not the tail of its
/// answer (OpenClaw on lamp-ee17, 27 Nov: "se:** Rewrite the frequency
/// counter to return `Result<(), MyError>` …", or plain prose such as
/// "Here are the three laptops I found …") nor a tool's line ("running
/// exec: command=…", never spoken). Only a narrow shape of doing is taken
/// (#8977 review: "Let me know if you'd like me to book …" and "I'm happy
/// to report …" are an answer's last sentence): the `-ing` of a verb of
/// [`DOING`] first ("Searching …", "Reading …") or after "I'm" or "I am",
/// or "I'll", "I will" or "Let me" and a verb of [`DOING`]; any other
/// `-ing` opens an answer too (#9308: "Having compared them all, …", "I'm
/// going to recommend …"). One clause: an answer's verdict follows a comma
/// ("Comparing them all, the MacBook Air wins …"). Never with a digit or
/// money, an apology or failure, or markdown, code, tool or path marks.
fn reads_as_progress(about: &str) -> bool {
    // An apology or a failure reads as the answer ("I'm sorry, I couldn't
    // find …"), never as what the agent is doing.
    const FAILS: [&str; 7] = [
        "sorry",
        "couldn't",
        "could not",
        "can't",
        "cannot",
        "unable",
        "failed",
    ];
    // A price or an amount is the answer ("book it for 999 dollars").
    const MONEY: [&str; 9] = [
        "dollar", "dollars", "euro", "euros", "pound", "pounds", "yen", "dong", "usd",
    ];
    let plain = about.replace('\u{2019}', "'");
    let lower = plain.to_lowercase();
    // The `-ing` of a verb of DOING: "comparing", "putting", "running".
    let doing_ing = |word: &str| {
        let word = word
            .trim_end_matches(|c: char| !c.is_alphabetic())
            .to_lowercase();
        DOING.iter().any(|verb| {
            let stem = match *verb {
                "put" | "run" => format!("{verb}{}", &verb[verb.len() - 1..]),
                _ => verb.strip_suffix('e').unwrap_or(verb).to_owned(),
            };
            word == format!("{stem}ing")
        })
    };
    let after = |lead: &str| {
        (plain.strip_prefix(lead))
            .and_then(|rest| rest.split_whitespace().next())
            .map(|word| {
                word.trim_end_matches(|c: char| !c.is_alphabetic())
                    .to_owned()
            })
    };
    // An `-ing` first with "is" in the line is its subject, a verdict
    // ("Reading reviews is the best way to decide.").
    let verdict =
        (lower.split_whitespace()).any(|word| ["is", "are", "was", "were"].contains(&word));
    let first = plain.split_whitespace().next().unwrap_or_default();
    let doing =
        (first.chars().next().is_some_and(char::is_uppercase) && doing_ing(first) && !verdict)
            || ["I'm ", "I am "]
                .iter()
                .any(|lead| after(lead).is_some_and(|word| doing_ing(&word)))
            || ["I'll ", "I will ", "Let me "]
                .iter()
                .any(|lead| after(lead).is_some_and(|verb| DOING.contains(&verb.as_str())));
    doing
        && !FAILS.iter().any(|fail| lower.contains(fail))
        && !plain.chars().any(|c| c.is_numeric() || "$€£¥".contains(c))
        && !(lower.split(|c: char| !c.is_alphanumeric())).any(|word| MONEY.contains(&word))
        && !plain.trim_end().trim_end_matches('.').contains('.')
        && ![
            "`", "**", "#", "](", "\n", ":", "=", "/", "\\", "{", "exec", ",", ";", "?", "!",
        ]
        .iter()
        .any(|mark| about.contains(mark))
}

/// The verbs of doing a beat tells, and their `-ing` ([`reads_as_progress`]):
/// "Let me know …" is not one, nor "go" ("I'll go with the MacBook Air",
/// "I'm going to recommend …").
const DOING: [&str; 20] = [
    "search",
    "look",
    "check",
    "read",
    "compare",
    "pull",
    "write",
    "gather",
    "find",
    "fetch",
    "open",
    "draft",
    "summarise",
    "summarize",
    "review",
    "collect",
    "run",
    "start",
    "put",
    "make",
];

/// Added to the progress note for a beat that tells the agent's line.
const BEAT_ABOUT: &str = "Say it in one short sentence: what it is doing now. Do not read URLs, raw arguments or file paths, and do not say it is finished.";

/// The one place a beat's words are chosen, and the length of the agent's
/// line they tell: with a `task` and its agent's `about` line not empty,
/// the progress note ([`note_progress`]) asked for in one short sentence
/// ([`BEAT_ABOUT`]); otherwise the fixed line ([`note_beat`]).
fn beat_words(
    words: &NewsWords,
    beat: u32,
    most: u32,
    told: Option<(&Value, &str)>,
    at: Duration,
) -> (String, Option<usize>) {
    if let Some((task, about)) = told.map(|(task, about)| (task, about.trim()))
        && reads_as_progress(about)
        && let Some(note) = note_progress(
            &NewsWords {
                progress: format!("{} {BEAT_ABOUT}", words.progress),
                ..words.clone()
            },
            task,
            about,
            &BTreeSet::new(),
            Some(at.as_secs()),
        )
    {
        return (note, Some(about.chars().count()));
    }
    (note_beat(words, beat, most), None)
}

/// Beat `beat` of `most`'s fixed line: `still_0`, then `still_1` and
/// `still_2` in turn, `still_3` last.
fn note_beat(words: &NewsWords, beat: u32, most: u32) -> String {
    let line = match beat {
        0 => &words.still_0,
        last if last + 1 >= most => &words.still_3,
        n if n % 2 == 1 => &words.still_1,
        _ => &words.still_2,
    };
    unprompted(&format!(
        "Work you handed over for the person is still going. Say only these words, once, and nothing more: \"{line}\""
    ))
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

impl ProgressReader {
    fn run(self, mut decisions: Option<Subscriber>, mut statuses: Subscriber) {
        let mut status: Option<TaskStatus> = None;
        // The signs already put in a note, for each store and task: a note
        // names only those not told yet.
        let mut mentioned: BTreeMap<(String, u64), BTreeSet<Sign>> = BTreeMap::new();
        let mut beats = Beats::new();
        // When the newest status was published, by the bus's wall clock.
        let mut status_at_ms = 0;
        while !self.stopping.load(Ordering::Relaxed) {
            // Without the policy's decisions, the beats look as often.
            let received = match decisions.as_mut() {
                Some(decisions) => decisions.recv(PROGRESS_WAIT),
                None => {
                    std::thread::sleep(PROGRESS_WAIT);
                    Ok(None)
                }
            };
            // The newest status, taken after the wait: a decision is made
            // after the status it is about was published.
            while let Ok(Some(message)) = statuses.recv(Duration::ZERO) {
                if let Ok(newer) = message.parse::<TaskStatus>()
                    && newer.check().is_ok()
                {
                    // Kept for the notes already queued as well: a task that
                    // finishes or moves on withdraws them (#765 review).
                    if let Ok(mut shared) = self.status.lock() {
                        *shared = Some(newer.clone());
                    }
                    status = Some(newer);
                    status_at_ms = message.header.at_unix_ms;
                }
            }
            let status_age = Duration::from_millis(unix_ms().saturating_sub(status_at_ms));
            if let Some(still) = self.still
                && !self.beat(&still, status.as_ref(), status_age, &mut beats)
            {
                return;
            }
            let message = match received {
                Ok(Some(message)) => message,
                Ok(None) => continue,
                Err(_) => {
                    std::thread::sleep(PROGRESS_WAIT);
                    continue;
                }
            };
            let Ok(decision) = message.parse::<Decision>() else {
                continue;
            };
            let age_ms = unix_ms().saturating_sub(message.header.at_unix_ms);
            // The one time it is let go, counted from when it was made: the
            // words fetched below take time of their own.
            let expires =
                Instant::now() + Duration::from_millis(PROGRESS_FRESH_MS.saturating_sub(age_ms));
            let wanted = match wanted(&decision, age_ms, status.as_ref()) {
                Ok(wanted) => wanted,
                Err(why) => {
                    if decision.about == "progress" && decision.choice == "say_now" {
                        eprintln!("lamp-voice: progress to say let go ({why})");
                    }
                    continue;
                }
            };
            if self
                .told
                .lock()
                .is_ok_and(|told| told.contains(&wanted.key()))
            {
                continue;
            }
            let said = mentioned
                .entry((wanted.store.clone(), wanted.task))
                .or_default();
            match self.news(&wanted, said, expires) {
                Ok(news) => {
                    eprintln!("lamp-voice: progress to say offered ({})", news.key);
                    if self.offer.send(news).is_err() {
                        return;
                    }
                }
                Err(why) => eprintln!("lamp-voice: progress to say let go ({why})"),
            }
        }
    }

    /// Offer each beat due now and not told, the agent's line and task
    /// fetched only when the line changed since the last beat (`rose`). Task
    /// metadata is checked for every beat, including fixed words: a kit task
    /// never produces unsolicited speech. False once nobody takes news.
    fn beat(
        &self,
        still: &Still,
        status: Option<&TaskStatus>,
        status_age: Duration,
        beats: &mut Beats,
    ) -> bool {
        for (of, until, at, rose) in beats_due(still, status, status_age, beats, Instant::now()) {
            let (task, beat) = (of.task, of.beat.unwrap_or_default());
            let key = format!(
                "{}:{task}:progress-{}-{}-b{beat}",
                of.store, of.run, of.change
            );
            if self.told.lock().is_ok_and(|told| told.contains(&key)) {
                continue;
            }
            // Both replies of the store, and the progress of the run, the
            // beat is of, as `news` checks them: lamp-tasks restarted, or
            // another store, between the status and these asks may answer a
            // reused task id with another task's words (#8977 review).
            let of_store = |reply: &Value| reply["store_id"].as_str() == Some(of.store.as_str());
            let ask_for = |op| ask(&self.socket, &json!({"op":op,"id":task})).filter(of_store);
            let progress = rose
                .then(|| ask_for("get_progress"))
                .flatten()
                .filter(|progress| {
                    progress["progress"]["run"].as_u64() == Some(of.run)
                        && progress["progress"]["state"].as_str() == Some("working")
                });
            let about = progress
                .as_ref()
                .and_then(|progress| progress["progress"]["about"].as_str());
            // Even a fixed beat must prove this task allows product news.
            // An unreadable task or a different store cannot establish that.
            let Some(task) = ask_for("get_task").filter(|task| !no_news(task)) else {
                continue;
            };
            let words = NewsWords::installed();
            let (note, about) = beat_words(
                &words,
                beat,
                still.most,
                about.map(|about| (&task, about)),
                at,
            );
            let news = News {
                key,
                note,
                until: Some(until),
                progress: Some(of),
                finished: None,
                also: Vec::new(),
                short: None,
            };
            let kind = about.map_or("fixed".into(), |chars| format!("about {chars} chars"));
            news.journal_beat("offered", &format!(" at {} s, {kind}", at.as_secs()));
            if self.offer.send(news).is_err() {
                return false;
            }
        }
        true
    }

    /// The words, fetched now that the lamp will say them: the progress
    /// line (`get_progress`) and the task (`get_task`), both of the store
    /// decided about, the agent still at work, and exactly the change
    /// decided about. A snapshot of anything else is let go: the task
    /// finished, or moved on, while the decision travelled. So is one that
    /// comes back at or past `expires`.
    fn news(
        &self,
        wanted: &Wanted,
        said: &mut BTreeSet<Sign>,
        expires: Instant,
    ) -> Result<News, &'static str> {
        let progress = ask(&self.socket, &json!({"op":"get_progress","id":wanted.task}))
            .ok_or("no_progress")?;
        let task =
            ask(&self.socket, &json!({"op":"get_task","id":wanted.task})).ok_or("no_task")?;
        if progress["store_id"].as_str() != Some(wanted.store.as_str())
            || task["store_id"].as_str() != Some(wanted.store.as_str())
        {
            return Err("other_store");
        }
        if no_news(&task) {
            return Err("no_news");
        }
        if Instant::now() >= expires {
            return Err("stale");
        }
        let progress = &progress["progress"];
        if progress["run"].as_u64() != Some(wanted.run) {
            return Err("other_run");
        }
        if progress["state"].as_str() != Some("working") {
            return Err("not_working");
        }
        if progress["changes"].as_u64() != Some(u64::from(wanted.change)) {
            return Err("other_change");
        }
        let seen: BTreeSet<Sign> =
            serde_json::from_value(progress["signs_seen"].clone()).unwrap_or_default();
        let new: BTreeSet<Sign> = seen.difference(said).copied().collect();
        let note = note_progress(
            &NewsWords::installed(),
            &task,
            progress["about"].as_str().unwrap_or_default(),
            &new,
            wanted.working_s,
        )
        .ok_or("nothing_to_say")?;
        said.extend(new);
        Ok(News {
            key: wanted.key(),
            note,
            until: Some(expires),
            progress: Some(ProgressOf {
                store: wanted.store.clone(),
                task: wanted.task,
                change: wanted.change,
                run: wanted.run,
                beat: None,
            }),
            finished: None,
            also: Vec::new(),
            short: None,
        })
    }
}

/// Said after an answer that was cut.
const GOES_ON: &str = " …(it goes on)";

/// The note `say` makes, cut to what one written turn may hold
/// (`lamp_gemini::wire::MAX_NOTE_BYTES`). The transport refuses a longer
/// one as `InvalidConfiguration`, and the provider worker ends on that
/// refusal: on lamp-4ace on 2026-10-15 the voice ended so 4 ms after
/// committing news, three times in three.
/// The task's words are cut to [`TASK_CHARS_KEPT_FIRST`] first, then the
/// agent's answer, then the rest of the task's words, by whole characters,
/// and a cut answer is said to go on. A note that fits is exactly what
/// `say` makes.
fn fitted(
    asked: &str,
    answer: &str,
    cut: bool,
    say: impl Fn(&str, &str, &str) -> String,
) -> Option<String> {
    let (asked_chars, answer_chars) = (asked.chars().count(), answer.chars().count());
    let (mut asked_kept, mut answer_kept) = (asked_chars, answer_chars);
    loop {
        let more = if cut || answer_kept < answer_chars {
            GOES_ON
        } else {
            ""
        };
        let text = say(
            &asked.chars().take(asked_kept).collect::<String>(),
            &answer.chars().take(answer_kept).collect::<String>(),
            more,
        );
        // A character is at least one byte: leaving out this many is enough
        // for what is over, or more than enough.
        let over = text.len().saturating_sub(lamp_gemini::wire::MAX_NOTE_BYTES);
        if over == 0 {
            return Some(text);
        }
        if asked_kept > TASK_CHARS_KEPT_FIRST {
            asked_kept = asked_kept.saturating_sub(over).max(TASK_CHARS_KEPT_FIRST);
        } else if answer_kept > 0 {
            answer_kept = answer_kept.saturating_sub(over);
        } else if asked_kept > 0 {
            asked_kept = asked_kept.saturating_sub(over);
        } else {
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        os::unix::net::UnixListener,
    };

    /// Task news' own words, as the repository has them.
    /// lamp-tasks' code for a folder that isn't on the computer (#2840).
    const FOLDER: Option<&str> = Some("folder_missing");

    fn own() -> NewsWords {
        NewsWords::in_dir(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills"))
    }

    /// #7930 (the owner): news of work the lamp's own engine did never
    /// names that engine, and carries the one rule; a task about Hermes
    /// keeps "Hermes" in its own words.
    #[test]
    fn the_lamps_own_engine_is_never_named_in_its_news() {
        let task = json!({"text":"Research Hermes, the Greek god, in three lines",
            "target":{"engine":"openclaw"},"task":{"target_alias":"lamp"}});
        assert_eq!(who(&task), crate::agent_tasks::OWN_ENGINE);
        assert!(ON_THE_LAMP.contains(crate::agent_tasks::NO_AGENT_NAME));
        // #8729: news keeps the strict rule; only the hand-over's
        // description has the exception for a person asking.
        assert!(!ON_THE_LAMP.contains("unless asked"));
        assert!(!ON_THE_LAMP.contains(crate::agent_tasks::NO_AGENT_NAME_UNLESS_ASKED));
        assert!(!ON_THE_LAMP.contains("OpenClaw") && !ON_THE_LAMP.contains("Hermes"));
        let (asked, _) = quoted(asked_text(&task).unwrap(), MOST_TASK_CHARS);
        assert!(asked.contains("Hermes"), "{asked}");
        let computer = json!({"text":"Fix the parser","target":{"engine":"claude"},
            "task":{"target_alias":"coding"}});
        assert_eq!(who(&computer), "Claude Code");
    }

    /// What the voice said before its words were Task news' (#940), kept
    /// here as it was: the byte-for-byte test below holds the skill's
    /// words to it.
    mod before {
        use super::super::*;

        pub fn note_failed(task: &Value, unsure: bool) -> Option<String> {
            let who = who(task);
            let (asked, _) = quoted(task["text"].as_str()?, MOST_TASK_CHARS);
            let what = if unsure {
                format!("may not have reached {who}: you cannot tell whether it started")
            } else {
                format!("did not reach {who}: it could not be started just now")
            };
            Some(format!(
                "(Nobody has spoken. The work the person asked you to hand over, \"{asked}\", {what}. \
                 Tell them in one plain, light sentence, with no technical words, and offer to try again.)"
            ))
        }

        pub fn note(task: &Value, data: &Value, age_ms: u64) -> Option<String> {
            let who = who(task);
            let computer = their_computer(task);
            let (asked, _) = quoted(task["text"].as_str()?, MOST_TASK_CHARS);
            let (answer, cut) = quoted(
                data["answer"].as_str().unwrap_or_default(),
                MOST_ANSWER_CHARS,
            );
            let cut = cut || data["truncated"] == json!(true);
            let when = if age_ms <= JUST_MS {
                "just"
            } else {
                "a while ago, and you have not told them yet:"
            };
            let opening = "(Nobody has spoken. News from work you handed over for the person.";
            let (no_question_cut, no_question) = if task["target"]["engine"] == "devin-cloud" {
                let asks = format!(
                    "If its answer asks them something, say what it asks, and that they answer it in {computer}."
                );
                (
                    format!("and no question of your own. {asks}"),
                    format!("No question of your own at the end. {asks}"),
                )
            } else {
                (
                    "and no question.".to_owned(),
                    "No question at the end.".to_owned(),
                )
            };
            let state = match data["state"].as_str()? {
                "idle" if !answer.is_empty() => "idle",
                state @ ("needs-input" | "stopped" | "failed") => state,
                _ => return None,
            };
            let say = |asked: &str, answer: &str, more: &str| match state {
                "idle" if !more.is_empty() => format!(
                    "{opening} {who} {when} finished the task they gave it: \"{asked}\". Its answer is long; it begins: \"{answer}{more}\". \
                     Tell them now in one or two natural spoken sentences, as a good chief of staff would: \"Oh, {who} just finished…\" (\"earlier\" if it was a while ago), \
                     then its gist in one plain line from that beginning (a story: who it is about and what happens; code: what it does now), \
                     then that the rest is on {computer}. Never only that. No code, lists, file paths or links, {no_question_cut})"
                ),
                "idle" => format!(
                    "{opening} {who} {when} finished the task they gave it: \"{asked}\". What it came back with: \"{answer}{more}\". \
                     Tell them now, the way a good chief of staff tells the person they work for: one or two natural spoken sentences, \
                     starting with something like \"Oh, {who} just finished…\" (or \"earlier\" if it was a while ago), then the gist of the result in plain words. \
                     Do not read out code, lists, file paths or links; if there is more than fits, say the rest is on {computer}. {no_question})"
                ),
                "needs-input" if answer.is_empty() && more.is_empty() => format!(
                    "{opening} {who} has stopped and is waiting for them about the task they gave it: \"{asked}\". {})",
                    waiting(who, &computer, "")
                ),
                "needs-input" => format!(
                    "{opening} {who} has stopped and is waiting for them about the task they gave it: \"{asked}\". What it last said: \"{answer}{more}\". {})",
                    waiting(who, &computer, answer)
                ),
                _ => format!(
                    "{opening} {who} stopped without finishing the task they gave it: \"{asked}\". What it last said: \"{answer}{more}\". \
                     Tell them in one short, plain sentence, without alarm.)"
                ),
            };
            fitted(&asked, &answer, cut, say)
        }

        pub fn note_together(parts: &[&Finished]) -> Option<String> {
            let first = parts.first()?.who;
            let how_many = match parts.len() {
                2 => "two",
                3 => "three",
                _ => return None,
            };
            let say = |answer_most: usize| {
                let mut cut = false;
                let each: Vec<String> = parts
                    .iter()
                    .map(|part| {
                        let asked: String = part.asked.chars().take(TOGETHER_TASK_CHARS).collect();
                        let answer: String = part.answer.chars().take(answer_most).collect();
                        let more = if part.cut || answer.len() < part.answer.len() {
                            cut = true;
                            GOES_ON
                        } else {
                            ""
                        };
                        let when = if part.just { "just now" } else { "a while ago" };
                        format!(
                            "{} finished \"{asked}\" {when}: \"{answer}{more}\".",
                            part.who
                        )
                    })
                    .collect();
                format!(
                    "(Nobody has spoken. News from {how_many} pieces of work you handed over for the person. {} \
                     Tell them now, together, in one turn: one plain spoken sentence for each, starting with something like \
                     \"Oh, {first} just finished…\" (\"earlier\" for one a while ago), each with the gist of its result. \
                     No code, lists, file paths or links.{} No question.)",
                    each.join(" "),
                    if cut {
                        " Where an answer goes on, give its gist in one plain line from that beginning, \
                         then that the rest is on their computer: never only that."
                    } else {
                        ""
                    }
                )
            };
            let longest = parts.iter().map(|part| part.answer.chars().count()).max()?;
            let mut answer_most = longest;
            loop {
                let text = say(answer_most);
                let over = text.len().saturating_sub(lamp_gemini::wire::MAX_NOTE_BYTES);
                if over == 0 {
                    return Some(text);
                }
                answer_most = answer_most.saturating_sub(over.div_ceil(parts.len()));
                if answer_most < TOGETHER_ANSWER_LEAST.min(longest) {
                    return None;
                }
            }
        }

        pub fn waiting(who: &str, computer: &str, answer: &str) -> String {
            let tell = format!(
                "Tell them once, in one short sentence, that {who} is waiting for them on {computer} and that they can answer it there."
            );
            if answer.is_empty() {
                format!(
                    "{tell} It did not say what it is asking: do not ask a question for it or guess one."
                )
            } else {
                format!(
                    "{tell} If what it last said is a question to them, you may pass it on in your own words; otherwise do not ask a question for it or guess one."
                )
            }
        }

        fn sign_words(sign: Sign) -> &'static str {
            match sign {
                Sign::TestsPass => "the tests pass",
                Sign::BuildWorks => "the build works",
                Sign::Fixed => "something was fixed",
                Sign::Found => "something was found",
                Sign::Done => "a part was done",
                Sign::PullRequest => "a pull request was opened",
            }
        }

        pub fn note_progress(
            task: &Value,
            about: &str,
            signs: &BTreeSet<Sign>,
            working_s: Option<u64>,
        ) -> Option<String> {
            let who = who(task);
            let (asked, _) = quoted(task["text"].as_str()?, MOST_TASK_CHARS);
            let (about, cut) = quoted(about, MOST_ABOUT_CHARS);
            if about.is_empty() {
                return None;
            }
            let signs = if signs.is_empty() {
                String::new()
            } else {
                let words: Vec<&str> = signs.iter().map(|sign| sign_words(*sign)).collect();
                format!(" Signs of a step forward in it: {}.", words.join(", "))
            };
            let time = match working_s.map(|s| (s + 30) / 60) {
                None => String::new(),
                Some(0 | 1) => " It has been at it for about a minute.".to_owned(),
                Some(minutes) => format!(" It has been at it for about {minutes} minutes."),
            };
            let say = |asked: &str, about: &str, more: &str| {
                format!(
                    "(Nobody has spoken. Progress on work you handed over for the person: {who} is still working on the task they gave it: \"{asked}\". \
                     Its latest progress line: \"{about}{more}\".{signs}{time} \
                     Tell them how it is going in one short, natural sentence, the way a good chief of staff mentions it in passing, \
                     starting with something like \"Oh, {who} has…\". Do not read the line out word for word, and no code, file paths or links. \
                     No question at the end.)"
                )
            };
            fitted(&asked, &about, cut, say)
        }
    }

    /// #940's move of Task news' words is a move, not a change: its
    /// `[news.words]`, filled from their slots, are what the voice said
    /// before, byte for byte, for every line: done, whole and cut; waiting,
    /// with and without what it said; stopped and failed; a hand-over that
    /// did not, or may not have, reached its agent; two and three told
    /// together, cut or not, just or a while ago; progress with and
    /// without signs and time; each for each
    /// agent, Devin Cloud's question among them, just and a while ago.
    #[test]
    fn task_news_words_are_what_the_voice_said_before_byte_for_byte() {
        let words = own();
        assert_eq!(words, NewsWords::built_in());
        let mut all = String::new();
        let mut said = |new: Option<String>, old: Option<String>| {
            assert_eq!(new, old);
            if let Some(new) = new {
                all.push_str(&new);
                all.push('\n');
            }
        };
        let long = "an answer that goes on {and} on ".repeat(60);
        let all_signs: BTreeSet<Sign> = [
            Sign::TestsPass,
            Sign::BuildWorks,
            Sign::Fixed,
            Sign::Found,
            Sign::Done,
            Sign::PullRequest,
        ]
        .into();
        for engine in ["claude", "codex", "opencode", "devin", "devin-cloud"] {
            for text in ["Write a \"story\" about {who}", &"a long task ".repeat(40)] {
                let task =
                    json!({"text":text,"target":{"engine":engine},"target_alias":"macbook-air"});
                for (state, answer, truncated) in [
                    ("idle", "Done: it {works} now.", false),
                    ("idle", long.as_str(), false),
                    ("idle", "Short.", true),
                    ("needs-input", "", false),
                    ("needs-input", "", true),
                    ("needs-input", "Which one, A or B?", false),
                    ("stopped", "I stopped here.", false),
                    ("failed", "", false),
                    ("working", "x", false),
                    ("idle", "", false),
                ] {
                    for age_ms in [0, JUST_MS + 1] {
                        let data = json!({"state":state,"answer":answer,"truncated":truncated});
                        said(
                            note(&words, &task, &data, age_ms),
                            before::note(&task, &data, age_ms),
                        );
                    }
                }
                for unsure in [false, true] {
                    said(
                        note_failed(&words, &task, unsure, None),
                        before::note_failed(&task, unsure),
                    );
                }
                for signs in [BTreeSet::new(), [Sign::Fixed].into(), all_signs.clone()] {
                    for working_s in [None, Some(20), Some(600)] {
                        for about in ["Running the {tests}", long.as_str(), " "] {
                            said(
                                note_progress(&words, &task, about, &signs, working_s),
                                before::note_progress(&task, about, &signs, working_s),
                            );
                        }
                    }
                }
            }
        }
        let part = |who: &'static str, answer: &str, cut: bool, just: bool| Finished {
            who,
            asked: "Name {three} \"cats\"".into(),
            answer: answer.into(),
            cut,
            just,
        };
        for answer in ["Tom, Kit and Mo.", long.as_str()] {
            for (cut, just) in [(false, true), (true, false)] {
                let one = part("Claude Code", answer, cut, just);
                let two = part("Codex", "Done.", false, !just);
                let three = part("Devin", answer, false, true);
                for parts in [
                    vec![&one, &two],
                    vec![&one, &two, &three],
                    vec![&one],
                    vec![&one, &two, &three, &one],
                ] {
                    said(note_together(&words, &parts), before::note_together(&parts));
                }
            }
        }
        for answer in ["", "Which one?"] {
            let new = waiting(&words, "Codex", "their computer", answer);
            said(
                Some(new),
                Some(before::waiting("Codex", "their computer", answer)),
            );
        }
        // Every line was said at least once.
        for line in [
            "What it came back with:",
            "Its answer is long; it begins:",
            "It did not say what it is asking",
            "If what it last said is a question to them",
            "has stopped and is waiting for them",
            "What it last said: \"Which one, A or B?\"",
            "stopped without finishing",
            " just finished the task",
            "a while ago, and you have not told them yet:",
            "No question at the end.)",
            "and no question.)",
            "No question of your own at the end. If its answer asks them something",
            "and no question of your own. If its answer asks",
            "did not reach Codex: it could not be started just now",
            "may not have reached Codex: you cannot tell whether it started",
            "News from two pieces of work",
            "News from three pieces of work",
            "\" just now: \"",
            "\" a while ago: \"",
            "Where an answer goes on, give its gist",
            "Progress on work you handed over",
            " Signs of a step forward in it: something was fixed.",
            "the tests pass, the build works, something was fixed, something was found, a part was done, a pull request was opened",
            " It has been at it for about a minute.",
            " It has been at it for about 10 minutes.",
        ] {
            assert!(all.contains(line), "{line}");
        }
    }

    /// The reviewer's P3 1 on #2137: the sign-in question heard whole is
    /// told to the tasks part with the very request it was heard in, the
    /// number the worker's tools get as `request`, so a yes in a later one
    /// is taken.
    #[test]
    fn a_sign_in_question_heard_is_told_with_its_own_request() {
        let _one = crate::agent_tasks::tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let directory =
            std::env::temp_dir().join(format!("voice-news-asked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let seen = crate::agent_tasks::tests::tasks_part(
            &directory,
            vec![(
                "voice.sock",
                serde_json::json!({"ok":true,"sign_in":"asking"}),
            )],
        );
        let (heard, hearing) = mpsc::channel();
        let stopping = AtomicBool::new(false);
        heard.send(("sign-in-5-asking".to_owned(), 42)).unwrap();
        drop(heard);
        send_heard(
            &directory,
            &hearing,
            &stopping,
            &Mutex::new(BTreeSet::new()),
        );
        assert_eq!(
            seen.recv_timeout(Duration::from_secs(5)).unwrap(),
            serde_json::json!({"op":"sign_in_asked","id":5,"request":42})
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// A question task (`agent_tasks::QUESTION`) that finished is told as
    /// its answer, "Devin says…", quoting the person's own question with
    /// neither the opening nor the past-work line; cut, with
    /// the cut words. Any other task is told as before, and a question that
    /// failed quotes the question too.
    #[test]
    fn a_finished_question_task_is_told_as_its_answer() {
        use crate::agent_tasks::{PAST_WORK, QUESTION};
        let words = own();
        for engine in ["devin-cloud", "devin"] {
            let records = PAST_WORK;
            let mut asked = task(engine, json!([]));
            asked["text"] = json!(format!(
                "{QUESTION} what did Devin build last week? {records}"
            ));
            let done =
                json!({"state":"idle","answer":"A settings page and two fixes.","truncated":false});
            let note = super::note(&words, &asked, &done, 0).unwrap();
            assert!(
                note.contains("Devin just answered the question they asked it: \"what did Devin build last week?\"")
                    && note.contains("Its answer: \"A settings page and two fixes.\"")
                    && note.contains("\"Devin says…\""),
                "{note}"
            );
            for left_out in [QUESTION, records, "finished the task"] {
                assert!(!note.contains(left_out), "{left_out}: {note}");
            }
            let long = json!({"state":"idle","answer":"A settings page.","truncated":true});
            let cut = super::note(&words, &asked, &long, 0).unwrap();
            assert!(
                cut.contains("Its answer is long; it begins: \"A settings page."),
                "{cut}"
            );
            assert!(cut.contains("\"Devin says…\""), "{cut}");
            let failed = super::note_failed(&words, &asked, false, None).unwrap();
            assert!(
                failed.contains("\"what did Devin build last week?\""),
                "{failed}"
            );
            assert!(!failed.contains(QUESTION), "{failed}");
        }
        let work = task("claude", json!([]));
        let done = json!({"state":"idle","answer":"Lumi, Sunny and Archie.","truncated":false});
        let note = super::note(&words, &work, &done, 0).unwrap();
        assert!(note.contains("finished the task they gave it"), "{note}");
        assert!(!note.contains("says…"), "{note}");
    }

    fn task(engine: &str, observations: Value) -> Value {
        json!({"ok":true,"text":"Suggest three \"friendly\" names for a desk lamp",
            "target":{"engine":engine,"machine_id":"c533fbfda3de5f8f1fdb6619ae2e30b5","project":"lamp-tasks"},
            "observations":observations})
    }
    fn seen(id: u64, state: &str, boot: &str, ms: u64) -> Value {
        json!({"id":id,"state":state,"observed":{"boot_id":boot,"monotonic_ms":ms}})
    }
    const NOW: u64 = 50_000_000;
    fn now() -> BootClock {
        BootClock {
            boot_id: "boot-a".into(),
            ms: NOW,
        }
    }

    #[test]
    fn the_newest_finished_look_in_this_boot_is_the_news_and_work_in_progress_is_not() {
        let observations = json!([
            seen(1, "working", "boot-a", NOW - 9_000),
            seen(2, "idle", "boot-a", NOW - 5_000),
            seen(3, "working", "boot-a", NOW - 1_000),
        ]);
        assert_eq!(
            newest_settled(&task("claude", observations), &now()),
            Some((2, 5_000))
        );
        // A look from before the lamp last started cannot be dated: not news.
        let earlier = json!([seen(1, "idle", "boot-b", 10)]);
        assert_eq!(newest_settled(&task("claude", earlier), &now()), None);
        let asking = json!([
            seen(1, "idle", "boot-a", 10),
            seen(4, "needs-input", "boot-a", NOW)
        ]);
        assert_eq!(newest_settled(&task("codex", asking), &now()), Some((4, 0)));
    }

    #[test]
    fn an_answer_that_went_on_is_told_from_where_the_earlier_one_ended() {
        let earlier = "The sleep is running in the background, and I'll reply once it finishes.";
        assert_eq!(
            went_on(
                earlier,
                "The sleep is running in the background, and I'll reply once it finishes.done"
            ),
            Some("done")
        );
        assert_eq!(
            went_on(earlier, &format!("{earlier}\n\nAll done.")),
            Some("All done.")
        );
        // Not the same beginning, the same answer, or nothing earlier: as is.
        assert_eq!(went_on(earlier, "Done: slept 90 s."), None);
        assert_eq!(went_on(earlier, earlier), None);
        assert_eq!(went_on("", "done"), None);
        // Only an earlier finished answer is looked at, the newest before.
        let observations = json!([
            seen(1, "idle", "boot-a", 10),
            seen(2, "needs-input", "boot-a", 20),
            seen(3, "idle", "boot-a", 30),
            seen(5, "idle", "boot-a", 50),
        ]);
        let task = task("claude", observations);
        assert_eq!(earlier_idle(&task, 5), Some(3));
        assert_eq!(earlier_idle(&task, 3), Some(1));
        assert_eq!(earlier_idle(&task, 1), None);
    }

    #[test]
    fn the_note_names_the_agent_quotes_safely_and_says_how_fresh_it_is() {
        let finished = json!({"state":"idle","answer":"Here are three:\n\n1. **Lumi**\n2. \"Sunny\"\n3. Archie","truncated":false});
        let note = note(&own(), &task("claude", json!([])), &finished, 60_000).unwrap();
        assert!(
            note.contains("Claude Code just finished the task"),
            "{note}"
        );
        assert!(
            note.contains("\"Suggest three 'friendly' names for a desk lamp\""),
            "{note}"
        );
        assert!(
            note.contains("1. **Lumi** 2. 'Sunny' 3. Archie\""),
            "{note}"
        );
        assert!(!note.contains("(it goes on)"));
        let later = super::note(&own(), &task("codex", json!([])), &finished, JUST_MS + 1).unwrap();
        assert!(later.contains("Codex a while ago"), "{later}");
        // Asking, and stopped.
        // Asking with words: waiting on their computer, by name; what it
        // last said may be passed on only if it is a question.
        let asking = json!({"state":"needs-input","answer":"Which folder?"});
        let waits = super::note(&own(), &task("claude", json!([])), &asking, 0).unwrap();
        assert!(
            waits.contains("Claude Code is waiting for them on their computer")
                && waits.contains("What it last said: \"Which folder?\"")
                && waits.contains("you may pass it on")
                && !waits.contains("ask its question"),
            "{waits}"
        );
        let stopped = json!({"state":"stopped","answer":"I could not reach the repository.","truncated":true});
        let told = super::note(&own(), &task("claude", json!([])), &stopped, 0).unwrap();
        assert!(told.contains("stopped without finishing") && told.contains("(it goes on)"));
        // An idle agent with nothing to say, or one at work: nothing to tell.
        assert_eq!(
            super::note(
                &own(),
                &task("claude", json!([])),
                &json!({"state":"idle","answer":" "}),
                0
            ),
            None
        );
        assert_eq!(
            super::note(
                &own(),
                &task("claude", json!([])),
                &json!({"state":"working","answer":"x"}),
                0
            ),
            None
        );
        // A long answer is cut and says so.
        let long = json!({"state":"idle","answer":"word ".repeat(400)});
        let long = super::note(&own(), &task("claude", json!([])), &long, 0).unwrap();
        assert!(
            long.contains("(it goes on)") && long.len() <= lamp_gemini::wire::MAX_NOTE_BYTES,
            "{}",
            long.len()
        );
    }

    /// Every note is one written turn, which the transport takes only up
    /// to `MAX_NOTE_BYTES`; a longer one is refused as
    /// `InvalidConfiguration`, which ends the provider worker, as the voice
    /// ended 4 ms after committing news on lamp-4ace on 2026-10-15. Long answers
    /// and long tasks, in letters of one byte or of several, fit and are
    /// taken by the transport; a note that fits is as it was.
    #[test]
    fn every_note_fits_in_one_written_turn() {
        let english = "Here is what I found and changed, file by file. ".repeat(40);
        let vietnamese = "Đây là những gì tôi đã tìm thấy và sửa, từng tệp một. ".repeat(40);
        // What the transport does with a note one byte over.
        let over = "x".repeat(lamp_gemini::wire::MAX_NOTE_BYTES + 1);
        assert!(matches!(
            lamp_gemini::wire::encode_written_turn(&over, None),
            Err(lamp_gemini::Error::InvalidConfiguration)
        ));
        let asks = [
            "Suggest three names for a desk lamp".to_owned(),
            "Đề xuất ba cái tên thân thiện cho một chiếc đèn bàn. ".repeat(10),
        ];
        for asked in &asks {
            for answer in [&english, &vietnamese] {
                for state in ["idle", "needs-input", "stopped"] {
                    for age_ms in [0, JUST_MS + 1] {
                        let task = json!({"text": asked, "target": {"engine": "claude"}});
                        let data = json!({"state": state, "answer": answer});
                        let told = note(&own(), &task, &data, age_ms).unwrap();
                        assert!(
                            told.len() <= lamp_gemini::wire::MAX_NOTE_BYTES,
                            "{state}: {} bytes",
                            told.len()
                        );
                        lamp_gemini::wire::encode_written_turn(&told, None).unwrap();
                        assert!(told.contains("(it goes on)"), "{told}");
                        assert!(told.ends_with(".)"), "{told}");
                    }
                }
            }
        }
        // As on lamp-4ace: a task of about a hundred characters and an
        // answer of six hundred, well within what is taken of each. The
        // note of both whole is over the bound: the answer is cut to fit.
        let asked = "Ask Claude Code on my office computer to look at why the build is slow and tell me what it finds";
        let answer =
            "The build spends most of its time compiling the same dependencies again. ".repeat(8);
        assert!(answer.chars().count() < MOST_ANSWER_CHARS);
        let told = note(
            &own(),
            &json!({"text": asked, "target": {"engine": "claude"}}),
            &json!({"state": "idle", "answer": answer}),
            0,
        )
        .unwrap();
        lamp_gemini::wire::encode_written_turn(&told, None).unwrap();
        assert!(told.contains("(it goes on)"), "{told}");
        assert!(told.contains("\"Ask Claude Code on my office computer to look at why the build is slow and tell me what it finds\""));
        // A note that fits is exactly as before.
        let finished = json!({"state":"idle","answer":"Lumi, Sunny and Archie.","truncated":false});
        assert_eq!(
            note(&own(), &task("claude", json!([])), &finished, 0).unwrap(),
            "(Nobody has spoken. News from work you handed over for the person. Claude Code just finished the task they gave it: \
             \"Suggest three 'friendly' names for a desk lamp\". What it came back with: \"Lumi, Sunny and Archie.\". \
             Tell them now, the way a good chief of staff tells the person they work for: one or two natural spoken sentences, \
             starting with something like \"Oh, Claude Code just finished…\" (or \"earlier\" if it was a while ago), then the gist of the result in plain words. \
             Do not read out code, lists, file paths or links; if there is more than fits, say the rest is on their computer. No question at the end.)"
        );
    }

    /// Harness 0.4.6 in auto mode, waiting on a question (#770): `show`
    /// says `needs-input` with no question text. The person is told the
    /// agent, by name, is waiting for them on their computer, and the
    /// model is never asked to voice a question it was not given.
    #[test]
    fn an_agent_waiting_with_no_question_is_told_as_waiting_on_their_computer() {
        let waiting = json!({"state":"needs-input","answer":"","truncated":false});
        for (engine, who) in [
            ("claude", "Claude Code"),
            ("codex", "Codex"),
            ("opencode", "OpenCode"),
            ("hermes", "Hermes"),
            ("openclaw", "OpenClaw"),
        ] {
            let told = note(&own(), &task(engine, json!([])), &waiting, 0).unwrap();
            assert_eq!(
                told,
                format!(
                    "(Nobody has spoken. News from work you handed over for the person. {who} has stopped and is waiting for them about the task they gave it: \
                     \"Suggest three 'friendly' names for a desk lamp\". \
                     Tell them once, in one short sentence, that {who} is waiting for them on their computer and that they can answer it there. \
                     It did not say what it is asking: do not ask a question for it or guess one.)"
                )
            );
            assert!(!told.contains("What it last said") && !told.contains("ask its question"));
        }
    }

    /// News names the agent of every engine the voice hands work to: a
    /// Hermes task was told as Claude Code's. A task naming no engine the
    /// voice knows is the default target's, Claude Code.
    #[test]
    fn news_names_every_engine_the_voice_hands_work_to() {
        for (engine, name) in [
            ("claude", "Claude Code"),
            ("codex", "Codex"),
            ("opencode", "OpenCode"),
            ("devin", "Devin"),
            ("devin-cloud", "Devin"),
            ("hermes", "Hermes"),
            ("openclaw", "OpenClaw"),
        ] {
            assert_eq!(who(&json!({"target":{"engine":engine}})), name, "{engine}");
        }
        assert_eq!(who(&json!({"target":{}})), "Claude Code");
        assert_eq!(who(&json!({"target":{"engine":"cursor"}})), "Claude Code");
    }

    /// The other states' notes are byte for byte what they were before
    /// #770 (idle is pinned in `every_note_fits_in_one_written_turn`).
    #[test]
    fn a_stop_or_a_failure_is_told_as_before() {
        for state in ["stopped", "failed"] {
            let data = json!({"state":state,"answer":"I could not reach the repository.","truncated":false});
            assert_eq!(
                note(&own(), &task("claude", json!([])), &data, 0).unwrap(),
                "(Nobody has spoken. News from work you handed over for the person. Claude Code stopped without finishing the task they gave it: \
                 \"Suggest three 'friendly' names for a desk lamp\". What it last said: \"I could not reach the repository.\". \
                 Tell them in one short, plain sentence, without alarm.)"
            );
        }
    }

    /// On lamp-4ace on 2026-10-15 at 08:02 a 300-word story was told as only
    /// "the rest is waiting on your computer" (#757): the note kept 163 bytes
    /// of it after a long task, and asked for the gist only in passing. A
    /// cut answer now keeps the task's words to a hundred characters first,
    /// keeps more of the answer, and asks for the gist in one line before
    /// where the rest is.
    #[test]
    fn a_long_result_keeps_enough_for_a_gist_and_asks_for_it_first() {
        let story =
            "Every night, when the office emptied, the desk lamp hummed a little tune to itself. "
                .repeat(20);
        let long_task =
            "Write me a short story of about three hundred words about a desk lamp that \
                         learns to sing at night when everyone has gone home, with a happy ending, \
                         something gentle I could read to my daughter before bed, and keep the \
                         words simple enough for a six year old to follow along"
                .to_owned();
        assert!(long_task.chars().count() > 250);
        for asked in [long_task.as_str(), "Write a story about a lamp"] {
            for age_ms in [0, JUST_MS + 1] {
                let told = note(
                    &own(),
                    &json!({"text": asked, "target": {"engine": "claude"}}),
                    &json!({"state": "idle", "answer": story}),
                    age_ms,
                )
                .unwrap();
                lamp_gemini::wire::encode_written_turn(&told, None).unwrap();
                // The gist first, in one line, then where the rest is.
                assert!(
                    told.contains("then its gist in one plain line from that beginning")
                        && told
                            .contains("then that the rest is on their computer. Never only that."),
                    "{told}"
                );
                // At least 300 characters of the story to make it from,
                // even after a long task.
                let kept = told
                    .split("it begins: \"")
                    .nth(1)
                    .and_then(|rest| rest.split(" …(it goes on)").next())
                    .unwrap();
                assert!(
                    kept.chars().count() >= 300,
                    "{} kept: {told}",
                    kept.chars().count()
                );
                // The task's words are cut to a hundred characters, no fewer.
                let quoted_task = told
                    .split("finished the task they gave it: \"")
                    .nth(1)
                    .and_then(|rest| rest.split('"').next())
                    .unwrap();
                assert_eq!(
                    quoted_task.chars().count(),
                    asked.chars().count().min(TASK_CHARS_KEPT_FIRST),
                    "{told}"
                );
            }
        }
        // A question or a stop that is cut is as it was: the task first,
        // then the answer, by the same rule.
        let asking = note(
            &own(),
            &json!({"text": long_task, "target": {"engine": "codex"}}),
            &json!({"state": "needs-input", "answer": story}),
            0,
        )
        .unwrap();
        assert!(
            asking.contains("is waiting for them on their computer"),
            "{asking}"
        );
        assert!(!asking.contains("gist"), "{asking}");
    }

    /// A local Tasks stand-in with recorded reads and a joined worker on drop.
    struct NoNewsSocket {
        socket: PathBuf,
        requests: Arc<Mutex<Vec<Value>>>,
        worker: Option<std::thread::JoinHandle<()>>,
    }

    impl NoNewsSocket {
        fn new(name: &str, reply: impl Fn(&Value) -> Value + Send + 'static) -> Self {
            // Keep the Unix socket path short on macOS as well as Linux.
            let socket = PathBuf::from(format!(
                "/tmp/lv-no-news-{name}-{}.sock",
                std::process::id()
            ));
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).unwrap();
            let requests = Arc::new(Mutex::new(Vec::new()));
            let recorded = requests.clone();
            let worker = std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let mut stream = stream.unwrap();
                    let mut line = String::new();
                    BufReader::new(&stream).read_line(&mut line).unwrap();
                    let request: Value = serde_json::from_str(&line).unwrap();
                    if request["op"] == "fixture_stop" {
                        writeln!(stream, "{{\"ok\":true}}").unwrap();
                        return;
                    }
                    recorded.lock().unwrap().push(request.clone());
                    writeln!(stream, "{}", reply(&request)).unwrap();
                }
            });
            Self {
                socket,
                requests,
                worker: Some(worker),
            }
        }
    }

    impl Drop for NoNewsSocket {
        fn drop(&mut self) {
            let _ = ask(&self.socket, &json!({"op":"fixture_stop"}));
            let _ = self.worker.take().unwrap().join();
            let _ = std::fs::remove_file(&self.socket);
        }
    }

    #[test]
    fn no_news_suppresses_every_kind_and_keeps_pagination_and_ordinary_news() {
        // Each group contains joined + final, checking, failed hand-over,
        // and each settled state. The first page is entirely suppressed;
        // the following pages contain false and absent ordinary controls.
        for list_marks_it in [true, false] {
            let fixture = NoNewsSocket::new(
                if list_marks_it { "list" } else { "detail" },
                move |request| {
                    let kind = |id: u64| (id - 1) % 7;
                    let state = |id: u64| match kind(id) {
                        4 => "needs-input",
                        5 => "stopped",
                        6 => "failed",
                        _ => "idle",
                    };
                    let metadata = |id: u64| {
                        let mut item = json!({"id":id,"observations":1,"dispatch":{
                            "state":"accepted", "confirmed":{"boot_id":"boot-a"},
                            "finished":{"boot_id":"boot-a","monotonic_ms":NOW - 1_000}}});
                        match kind(id) {
                            0 => item["dispatch"]["joined"] = json!({"name":"Docs"}),
                            1 => {
                                item["dispatch"]["state"] = json!("uncertain");
                                item["dispatch"]["code"] = json!("start_checking");
                            }
                            2 => item["dispatch"]["state"] = json!("not_sent"),
                            _ => {}
                        }
                        if id <= 7 {
                            item["no_news"] = json!(true);
                        } else if id <= 14 {
                            item["no_news"] = json!(false);
                        }
                        item
                    };
                    match request["op"].as_str().unwrap() {
                        "list" => {
                            let after = request["after_id"].as_u64().unwrap();
                            let ids = (after + 1)..=(after + 7);
                            let items: Vec<_> = ids
                                .map(|id| {
                                    let mut item = metadata(id);
                                    if !list_marks_it {
                                        item.as_object_mut().unwrap().remove("no_news");
                                    }
                                    item
                                })
                                .collect();
                            json!({"ok":true,"store_id":"s1","items":items,
                                "next_after_id":if after < 14 { json!(after + 7) } else { Value::Null }})
                        }
                        "get_task" => {
                            let id = request["id"].as_u64().unwrap();
                            let mut task =
                                task("claude", json!([seen(1, state(id), "boot-a", NOW - 1_000)]));
                            task["task"] = metadata(id);
                            task
                        }
                        "get_observation" => {
                            let id = request["id"].as_u64().unwrap();
                            json!({"ok":true,"data":{"state":state(id),
                                "answer":"Lumi, Sunny and Archie.","truncated":false}})
                        }
                        _ => panic!("unexpected request: {request}"),
                    }
                },
            );
            let news = read_once(&fixture.socket, &now(), &BTreeSet::new(), &BTreeSet::new());
            let keys: Vec<_> = news.iter().map(|news| news.key.as_str()).collect();
            assert_eq!(
                keys,
                [
                    "s1:8:joined",
                    "s1:8:1",
                    "s1:9:checking",
                    "s1:10:hand-over",
                    "s1:11:1",
                    "s1:12:1",
                    "s1:13:1",
                    "s1:14:1",
                    "s1:15:joined",
                    "s1:15:1",
                    "s1:16:checking",
                    "s1:17:hand-over",
                    "s1:18:1",
                    "s1:19:1",
                    "s1:20:1",
                    "s1:21:1"
                ],
                "list_marks_it={list_marks_it}"
            );
            let requests = fixture.requests.lock().unwrap().clone();
            let pages: Vec<_> = requests
                .iter()
                .filter(|request| request["op"] == "list")
                .map(|request| request["after_id"].as_u64().unwrap())
                .collect();
            assert_eq!(pages, [0, 7, 14]);
            assert!(!requests.iter().any(|request| {
                request["id"].as_u64().is_some_and(|id| id <= 7)
                    && (list_marks_it || request["op"] == "get_observation")
            }));
            // Suppression belongs to news, not the read protocol: the task
            // and its answer remain available to explicit reads/the bridge.
            let task = ask(&fixture.socket, &json!({"op":"get_task","id":1})).unwrap();
            assert_eq!(task["task"]["no_news"], true);
            assert!(task["text"].is_string());
            let observation = ask(
                &fixture.socket,
                &json!({"op":"get_observation","id":1,"observation_id":1}),
            )
            .unwrap();
            assert_eq!(observation["data"]["answer"], "Lumi, Sunny and Archie.");
        }
    }

    #[test]
    fn no_news_suppresses_changed_and_fixed_still_beats() {
        for mode in ["silent", "ordinary", "legacy", "missing", "other-store"] {
            for changes in [0, 1] {
                let fixture =
                    NoNewsSocket::new(&format!("beat-{mode}-{changes}"), move |request| {
                        match request["op"].as_str().unwrap() {
                            "get_progress" => json!({"ok":true,"store_id":"s1",
                            "progress":{"state":"working","run":1,"changes":changes,
                                "about":"Comparing the other laptops","signs_seen":[]}}),
                            "get_task" => {
                                let mut answer = json!({"ok":mode != "missing",
                                "store_id":if mode == "other-store" { "s2" } else { "s1" },
                                "task":{"id":2},"text":"Find a laptop",
                                "target":{"engine":"openclaw"}});
                                if mode == "silent" || mode == "ordinary" {
                                    answer["task"]["no_news"] = json!(mode == "silent");
                                }
                                answer
                            }
                            _ => panic!("unexpected request: {request}"),
                        }
                    });
                let (offer, offered) = mpsc::channel();
                let reader = ProgressReader {
                    socket: fixture.socket.clone(),
                    offer,
                    told: Arc::new(Mutex::new(BTreeSet::new())),
                    stopping: Arc::new(AtomicBool::new(false)),
                    status: Arc::new(Mutex::new(None)),
                    still: Some(still()),
                };
                let status = status_of(AgentState::Working, changes, Some(0));
                let mut beats = Beats::new();
                beats.insert(
                    ("s1".into(), 1, 2),
                    (Instant::now() - Duration::from_secs(31), 0, 0),
                );
                assert!(reader.beat(&still(), Some(&status), Duration::ZERO, &mut beats));
                assert_eq!(
                    offered.try_recv().is_ok(),
                    mode == "ordinary" || mode == "legacy",
                    "{mode}, changes={changes}"
                );
                assert_eq!(
                    fixture
                        .requests
                        .lock()
                        .unwrap()
                        .iter()
                        .filter(|request| request["op"] == "get_task")
                        .count(),
                    1,
                    "fixed beats also check task metadata"
                );
            }
        }
    }

    #[test]
    fn no_news_suppresses_progress_without_consuming_signs_and_keeps_ordinary_progress() {
        let fixture = NoNewsSocket::new("progress", |request| {
            let id = request["id"].as_u64().unwrap();
            match request["op"].as_str().unwrap() {
                "get_progress" => json!({"ok":true,"store_id":STORE,
                    "progress":{"state":"working","run":RUN,"changes":4,
                        "about":"All tests pass","signs_seen":["tests_pass"]}}),
                "get_task" => {
                    let mut task = task("claude", json!([]));
                    task["store_id"] = json!(STORE);
                    task["task"] = json!({"id":id});
                    match id {
                        1 => task["task"]["no_news"] = json!(true),
                        2 => task["task"]["no_news"] = json!(false),
                        _ => {}
                    }
                    task
                }
                _ => panic!("unexpected request: {request}"),
            }
        });
        let (offer, _offered) = mpsc::channel();
        let reader = ProgressReader {
            socket: fixture.socket.clone(),
            offer,
            told: Arc::new(Mutex::new(BTreeSet::new())),
            stopping: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(None)),
            still: None,
        };
        for id in 1..=3 {
            let wanted = Wanted {
                store: STORE.into(),
                task: id,
                change: 4,
                run: RUN,
                working_s: Some(600),
            };
            let mut said = BTreeSet::new();
            let news = reader.news(&wanted, &mut said, Instant::now() + Duration::from_secs(60));
            if id == 1 {
                assert_eq!(news.unwrap_err(), "no_news");
                assert!(said.is_empty());
            } else {
                let news = news.unwrap();
                assert_eq!(news.key, wanted.key());
                assert!(news.note.contains("All tests pass"));
                assert_eq!(said, BTreeSet::from([Sign::TestsPass]));
            }
        }
        let requests = fixture.requests.lock().unwrap();
        let ops: Vec<_> = requests
            .iter()
            .map(|request| request["op"].as_str().unwrap())
            .collect();
        assert_eq!(
            ops,
            [
                "get_progress",
                "get_task",
                "get_progress",
                "get_task",
                "get_progress",
                "get_task"
            ]
        );
    }

    #[test]
    fn each_piece_of_news_is_offered_once_and_told_news_is_kept() {
        let root = std::env::temp_dir().join(format!("task-news-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let socket = root.join("request.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        // The tasks part: two tasks, one with news, one still at work.
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let answer = match (asked["op"].as_str().unwrap(), asked["id"].as_u64()) {
                    ("list", _) => json!({"ok":true,"store_id":"s1","items":[
                        {"id":1,"observations":1},{"id":2,"observations":1},{"id":3,"observations":0}]}),
                    ("get_task", Some(1)) => {
                        task("claude", json!([seen(1, "idle", "boot-a", NOW - 1_000)]))
                    }
                    ("get_task", Some(2)) => {
                        task("claude", json!([seen(2, "working", "boot-a", NOW - 1_000)]))
                    }
                    ("get_observation", Some(1)) => {
                        json!({"ok":true,"data":{"state":"idle","answer":"Lumi, Sunny and Archie.","truncated":false}})
                    }
                    _ => json!({"ok":false}),
                };
                writeln!(stream, "{answer}").unwrap();
            }
        });
        let told = BTreeSet::new();
        let mut offered = BTreeSet::new();
        let news = read_once(&socket, &now(), &told, &offered);
        assert_eq!(news.len(), 1);
        assert_eq!(news[0].key, "s1:1:1");
        assert!(news[0].note.contains("Lumi, Sunny and Archie."));
        offered.insert(news[0].key.clone());
        assert!(read_once(&socket, &now(), &told, &offered).is_empty());
        // Told before a restart: not told again.
        let told = BTreeSet::from(["s1:1:1".to_owned()]);
        assert!(read_once(&socket, &now(), &told, &BTreeSet::new()).is_empty());
        // Too old to tell unasked.
        let late = BootClock {
            boot_id: "boot-a".into(),
            ms: NOW + OLDEST_MS,
        };
        assert!(read_once(&socket, &late, &BTreeSet::new(), &BTreeSet::new()).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    fn test_clock() -> Option<BootClock> {
        Some(now())
    }

    #[test]
    fn news_for_texts_is_read_beside_them_and_kept_told_once_given() {
        let root = std::env::temp_dir().join(format!("task-news-texts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let socket = root.join("request.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let answer = match (asked["op"].as_str().unwrap(), asked["id"].as_u64()) {
                    ("list", _) => json!({"ok":true,"store_id":"s1","items":[
                        {"id":1,"observations":1},{"id":2,"observations":1}]}),
                    ("get_task", Some(id)) => {
                        task("claude", json!([seen(id, "idle", "boot-a", NOW - 1_000)]))
                    }
                    ("get_observation", Some(1)) => {
                        json!({"ok":true,"data":{"state":"idle","answer":"Lumi, Sunny and Archie.","truncated":false}})
                    }
                    ("get_observation", Some(2)) => {
                        json!({"ok":true,"data":{"state":"idle","answer":"Someone else's work.","truncated":false}})
                    }
                    _ => json!({"ok":false}),
                };
                writeln!(stream, "{answer}").unwrap();
            }
        });
        let told = root.join("told");
        // Task 1 was asked for by text; task 2 at the lamp, by anyone: its
        // news is told there, never given in a text (the first builder,
        // 19 Oct).
        let typed = root.join("typed");
        std::fs::write(&typed, "s1:1\n").unwrap();
        let texts = ForTexts::start(&root, told.clone(), typed.clone(), test_clock).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while texts.untold().is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let untold = texts.untold();
        assert_eq!(untold.len(), 1);
        assert_eq!(untold[0].key, "s1:1:1");
        assert!(
            untold[0].note.starts_with("(Nobody has spoken. "),
            "{}",
            untold[0].note
        );
        let typed = crate::messages::typed(&untold[0].note);
        assert!(!typed.contains("Nobody has spoken"), "{typed}");
        assert!(typed.starts_with("(News from work"), "{typed}");
        assert!(typed.contains("Lumi, Sunny and Archie."), "{typed}");
        texts.given(&["s1:1:1".to_owned()]);
        assert!(texts.untold().is_empty());
        assert!(was_told(&told, "s1:1:1"));
        // The voice's reader reads the same file: the text's news is not
        // offered aloud, and the other task's still is, at the lamp.
        let aloud = read_once(&socket, &now(), &read_told(&told), &BTreeSet::new());
        let keys: Vec<&str> = aloud.iter().map(|news| news.key.as_str()).collect();
        assert_eq!(keys, ["s1:2:2"]);
        drop(texts);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// #8601 (El's P2 on #8666): a task said yes to that passed its queued
    /// life before it was sent (`invalidated` `expired`: a task behind held
    /// ones) is told once, as one that did not reach its agent, under its
    /// one hand-over key; a prepared task never said yes to that expired is
    /// not news.
    #[test]
    fn an_expired_hand_over_said_yes_to_is_told_once() {
        let item = |state: &str, confirmed: bool, boot: &str, ms: u64| {
            json!({"id":3,"observations":0,"dispatch":{"state":state,
                "confirmed": if confirmed { json!({"boot_id":boot}) } else { Value::Null },
                "finished":{"boot_id":boot,"monotonic_ms":ms}}})
        };
        // #8601 (El's P2 on #8666): said yes to and expired before it was
        // sent, told once as not reaching its agent; prepared and never said
        // yes to, not news. A restart's end: see the test below.
        let ended = |code: &str, confirmed: bool| {
            let mut item = item("invalidated", confirmed, "boot-a", NOW - 5_000);
            item["dispatch"]["code"] = json!(code);
            item
        };
        assert_eq!(
            failed_hand_over(&ended("expired", true), &now()),
            Some(false)
        );
        assert_eq!(failed_hand_over(&ended("expired", false), &now()), None);
        let told =
            note_failed(&own(), &task("openclaw", json!([])), false, Some("expired")).unwrap();
        assert!(
            told.contains("did not reach") && told.contains("offer to try again"),
            "{told}"
        );
    }

    /// A task said yes to that was still queued when lamp-tasks restarted
    /// (`invalidated` `restart`, an update) is told once, as one that did
    /// not reach its agent, under its one hand-over key; never said yes to,
    /// or said yes to before a reboot (how long ago is not known), it is
    /// not news. Told is kept in the file, so a restart of the voice does
    /// not tell it again.
    #[test]
    fn a_hand_over_said_yes_to_that_a_restart_ended_is_told_once() {
        let ended = |confirmed: Value, code: &str| {
            json!({"id":3,"observations":0,"dispatch":{"state":"invalidated",
                "code":code,"confirmed":confirmed,
                "finished":{"boot_id":"boot-a","monotonic_ms":NOW - 5_000}}})
        };
        assert_eq!(QUEUED_MS, lamp_tasks::engine::QUEUED_MS);
        let yes = json!({"boot_id":"boot-a","monotonic_ms":NOW - 60_000});
        assert_eq!(
            failed_hand_over(&ended(yes.clone(), "restart"), &now()),
            Some(false)
        );
        // A yes a whole queued life plus "just now" old is still told.
        let edge = json!({"boot_id":"boot-a","monotonic_ms":NOW - YES_MS});
        assert_eq!(
            failed_hand_over(&ended(edge, "restart"), &now()),
            Some(false)
        );
        // A yes in this boot but older (lamp-tasks stayed down past its
        // start limit, then started hours later): silent.
        let old = json!({"boot_id":"boot-a","monotonic_ms":NOW - YES_MS - 1});
        assert_eq!(failed_hand_over(&ended(old, "restart"), &now()), None);
        // A yes with no time on it: silent.
        assert_eq!(
            failed_hand_over(&ended(json!({"boot_id":"boot-a"}), "restart"), &now()),
            None
        );
        assert_eq!(
            failed_hand_over(&ended(Value::Null, "restart"), &now()),
            None
        );
        assert_eq!(
            failed_hand_over(&ended(json!({"boot_id":"boot-z"}), "restart"), &now()),
            None
        );
        // Past "just now" of the restart: not told unasked.
        let mut late = ended(yes, "restart");
        late["dispatch"]["finished"]["monotonic_ms"] = json!(NOW - JUST_MS - 1);
        assert_eq!(failed_hand_over(&late, &now()), None);
        let told =
            note_failed(&own(), &task("openclaw", json!([])), false, Some("restart")).unwrap();
        assert!(
            told.contains("did not reach") && told.contains("offer to try again"),
            "{told}"
        );
        // Read from lamp-tasks as the voice reads it: offered once; once
        // kept as told, a voice started again (reading the same file) does
        // not offer it again.
        let root = std::env::temp_dir().join(format!("task-news-restart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let socket = root.join("request.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let item = ended(
            json!({"boot_id":"boot-a","monotonic_ms":NOW - 60_000}),
            "restart",
        );
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let answer = match asked["op"].as_str().unwrap() {
                    "list" => json!({"ok":true,"store_id":"s1","items":[item.clone()]}),
                    "get_task" => task("openclaw", json!([])),
                    _ => json!({"ok":false}),
                };
                writeln!(stream, "{answer}").unwrap();
            }
        });
        let file = root.join("told");
        let first = read_once(&socket, &now(), &read_told(&file), &BTreeSet::new());
        let keys: Vec<&str> = first.iter().map(|news| news.key.as_str()).collect();
        assert_eq!(keys, ["s1:3:hand-over"]);
        assert!(first[0].note.contains("did not reach"), "{}", first[0].note);
        keep_told(&file, &first[0].key);
        assert!(read_once(&socket, &now(), &read_told(&file), &BTreeSet::new()).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn work_said_yes_to_that_never_reached_its_agent_is_told_soon_after() {
        let item = |state: &str, confirmed: bool, boot: &str, ms: u64| {
            json!({"id":3,"observations":0,"dispatch":{"state":state,
                "confirmed": if confirmed { json!({"boot_id":boot}) } else { Value::Null },
                "finished":{"boot_id":boot,"monotonic_ms":ms}}})
        };
        assert_eq!(
            failed_hand_over(&item("not_sent", true, "boot-a", NOW - 5_000), &now()),
            Some(false)
        );
        assert_eq!(
            failed_hand_over(&item("uncertain", true, "boot-a", NOW - 5_000), &now()),
            Some(true)
        );
        // Never said yes to, long ago, another boot, or started: not news.
        assert_eq!(
            failed_hand_over(&item("not_sent", false, "boot-a", NOW), &now()),
            None
        );
        assert_eq!(
            failed_hand_over(&item("not_sent", true, "boot-a", NOW - JUST_MS - 1), &now()),
            None
        );
        assert_eq!(
            failed_hand_over(&item("not_sent", true, "boot-b", NOW), &now()),
            None
        );
        assert_eq!(
            failed_hand_over(&item("accepted", true, "boot-a", NOW), &now()),
            None
        );
        let told = note_failed(&own(), &task("claude", json!([])), false, None).unwrap();
        assert!(
            told.contains("did not reach Claude Code") && told.contains("offer to try again"),
            "{told}"
        );
        assert!(
            note_failed(&own(), &task("codex", json!([])), true, None)
                .unwrap()
                .contains("may not have reached Codex")
        );
    }

    /// `serve --folder-missing` (#2840): a hand-over Harness refused for a
    /// folder that isn't on the computer is told as that, in plain words,
    /// naming the computer; only a sure failure is.
    #[test]
    fn a_hand_over_to_a_missing_folder_says_the_folder_is_not_on_that_computer() {
        let told = note_failed(&own(), &task("claude", json!([])), false, FOLDER).unwrap();
        assert!(
            told.contains("did not reach Claude Code")
                && told.contains("the folder it works in isn't on their computer")
                && told.contains("no technical words or paths")
                && !told.contains("lamp-tasks"),
            "{told}"
        );
        // Not sure it didn't start: told as before.
        assert_eq!(
            note_failed(&own(), &task("claude", json!([])), true, FOLDER),
            note_failed(&own(), &task("claude", json!([])), true, None)
        );
    }

    /// `serve --reply-named` (#5535): a session the person named that is
    /// busy is told as a busy one, as the router's pick is; the other ends
    /// of a named session are told as a plain failure.
    #[test]
    fn a_busy_named_session_is_told_as_busy_and_its_other_ends_as_a_failure() {
        let busy = note_failed(
            &own(),
            &task("claude", json!([])),
            false,
            Some("agent_busy"),
        );
        assert!(
            busy.as_deref().is_some_and(|told| told.contains("is busy")),
            "{busy:?}"
        );
        for code in ["session_busy", "reply_not_idle"] {
            assert_eq!(
                note_failed(&own(), &task("claude", json!([])), false, Some(code)),
                busy,
                "{code}"
            );
        }
        let plain = note_failed(&own(), &task("claude", json!([])), false, None);
        for code in [
            "session_not_found",
            "session_ambiguous",
            "reply_off",
            "reply_named_off",
        ] {
            assert_eq!(
                note_failed(&own(), &task("claude", json!([])), false, Some(code)),
                plain,
                "{code}"
            );
        }
    }

    /// `serve --reply-named` (#5535), the first builder's ruling on #5784's
    /// follow-up: a named session that is closed (`session_closed`, Harness's
    /// `NOT_RUNNING`) or only stopped (`session_stopped`) is told with the
    /// plain line of how to open it again or start a new one, never as a
    /// plain failure; one the lamp can't be sure of is told as before.
    #[test]
    fn a_closed_named_session_is_told_how_to_open_it_again() {
        const LINE: &str = "That session is closed. Open it in the Harness app and ask me again, or I can start a new one in the same project.";
        let plain = note_failed(&own(), &task("claude", json!([])), false, None);
        for code in ["session_closed", "session_stopped"] {
            let told = note_failed(&own(), &task("claude", json!([])), false, Some(code));
            assert!(
                told.as_deref().is_some_and(|told| told.contains(LINE)),
                "{code}: {told:?}"
            );
            assert_ne!(told, plain, "{code}");
            assert_eq!(
                note_failed(&own(), &task("claude", json!([])), true, Some(code)),
                note_failed(&own(), &task("claude", json!([])), true, None),
                "{code}"
            );
        }
    }

    /// #7906 sign 5: a spoken task ended as the lamp's kept session got
    /// stuck and was restarted under it (`one_session_stuck`) is told the
    /// owner's line once, never as a plain failure.
    #[test]
    fn a_task_ended_by_a_stuck_restart_is_told_to_ask_again_in_a_few_minutes() {
        let task = task("openclaw", json!([]));
        let told = note_failed(&own(), &task, false, Some("one_session_stuck")).unwrap();
        assert!(told.contains(crate::skill_words::STUCK_LINE), "{told}");
        assert_eq!(
            crate::skill_words::STUCK_LINE,
            "I can't handle that right now; please ask me again in a few minutes."
        );
        assert_ne!(Some(told), note_failed(&own(), &task, false, None));
    }

    /// A task for OpenClaw refused at once because OpenClaw is not the
    /// lamp's agent now (lamp-tasks' `agent_not_lamp_default`) is told the
    /// lamp's short line, never as a hand-over that did not reach its agent.
    #[test]
    fn a_task_for_an_agent_not_the_lamps_now_is_told_so() {
        assert_eq!(NOT_DEFAULT_CODE, lamp_tasks::direct::NOT_DEFAULT);
        assert_eq!(SWITCHED_WORDS, lamp_tasks::direct::SWITCHED);
        let task = task("openclaw", json!([]));
        let code = told_code(Some(lamp_tasks::direct::NOT_DEFAULT), Some(3_600_000));
        let told = note_failed(&own(), &task, false, code).unwrap();
        assert!(
            told.contains(crate::skill_words::NOT_DEFAULT_LINE)
                && !told.contains("did not reach")
                && !told.contains("offer to try again"),
            "{told}"
        );
        assert_eq!(
            crate::skill_words::NOT_DEFAULT_LINE,
            "OpenClaw isn't the lamp's agent right now."
        );
        assert_ne!(Some(told), note_failed(&own(), &task, false, None));
    }

    /// A task whose stop the tasks part lost track of (failed, its last words
    /// lamp-tasks' `direct::LOST_TRACK`, the Reviewer's P2 1 on #8996) is
    /// told Task news' `lost_track` line, said whole: never a stop told and
    /// never those words quoted as the agent's; nor its short line "has
    /// stopped". Another failure keeps the plain words.
    #[test]
    fn a_task_whose_stop_was_lost_track_of_is_told_so() {
        // The words are the tasks part's own: a change there must fail here.
        assert_eq!(LOST_TRACK_WORDS, lamp_tasks::direct::LOST_TRACK);
        let task = task("hermes", json!([]));
        let data = json!({"state":"failed","answer":LOST_TRACK_WORDS,"truncated":false});
        let told = super::note(&own(), &task, &data, 0).unwrap();
        let asked = quoted(asked_text(&task).unwrap(), MOST_TASK_CHARS).0;
        let line = own()
            .lost_track
            .replace("{asked}", &asked)
            .replace("{who}", who(&task));
        assert!(told.contains(&line), "{told}");
        assert!(told.contains("Say only this, once"), "{told}");
        assert!(!told.contains("stopped without finishing"), "{told}");
        assert!(!told.contains("What it last said"), "{told}");
        assert!(!told.contains(LOST_TRACK_WORDS), "{told}");
        assert_eq!(short_note(&data), None);
        let other = json!({"state":"failed","answer":"I could not reach the repository."});
        let told = super::note(&own(), &task, &other, 0).unwrap();
        assert!(told.contains("What it last said"), "{told}");
        assert!(short_note(&other).is_some());
    }

    /// A task ended by the lamp's agent switch (its last words lamp-tasks'
    /// `direct::SWITCHED`, stopped or failed) is told the lamp's short line,
    /// never as a plain stop; another stop keeps the plain words.
    #[test]
    fn a_task_ended_by_the_agent_switch_is_told_to_ask_again() {
        let task = task("openclaw", json!([]));
        for state in ["stopped", "failed"] {
            let data =
                json!({"state":state,"answer":lamp_tasks::direct::SWITCHED,"truncated":false});
            let told = super::note(&own(), &task, &data, 0).unwrap();
            // The lamp's exact line, said as written: never a prompt for
            // the chat model to word (lamp, Hermes to OpenClaw: the model
            // answered with its own small talk).
            assert_eq!(
                crate::onboarding::own_words(&told),
                Some(crate::skill_words::SWITCHED_LINE),
                "{state}: {told}"
            );
            assert_eq!(
                Some(told),
                crate::agent_switch_told::ended_note(crate::language::at_start())
            );
        }
        let other = json!({"state":"stopped","answer":"I could not reach the repository.","truncated":false});
        let plain = super::note(&own(), &task, &other, 0).unwrap();
        assert!(
            !plain.contains(crate::skill_words::SWITCHED_LINE),
            "{plain}"
        );
        assert!(plain.contains("stopped without finishing"), "{plain}");
    }

    /// `LAMP_TASKS_RESUME_CLOSED` (openharness#3606): a named session that was
    /// closed and reopened for the work is said reopened, and whether it
    /// starts fresh; one whose reopening wasn't confirmed is told closed,
    /// and to try again in a moment.
    #[test]
    fn a_reopened_named_session_is_said_reopened_and_an_unconfirmed_one_closed() {
        let task = task("claude", json!([]));
        let open = note_joined(&own(), &task, &json!({"name":"docs"})).unwrap();
        assert!(!open.contains("reopened"), "{open}");
        let back = note_joined(&own(), &task, &json!({"name":"docs","resumed":true})).unwrap();
        assert!(back.contains("\"I reopened that session\""), "{back}");
        assert!(
            back.contains("\"docs\"") && !back.contains("fresh"),
            "{back}"
        );
        let fresh = note_joined(&own(), &task, &json!({"ask":"Fix it","resumed":false})).unwrap();
        assert!(fresh.contains("\"I reopened that session\""), "{fresh}");
        assert!(
            fresh.contains("starts fresh, without the earlier conversation"),
            "{fresh}"
        );
        let soon = note_failed(&own(), &task, false, Some("session_resume_unconfirmed")).unwrap();
        assert!(soon.contains("That session is closed. Open it in the Harness app and ask me again, or I can start a new one in the same project. Or try again in a moment."), "{soon}");
    }

    /// `serve --reply-named` (#5535), the Reviewer-lead's P2 on #5784 at
    /// 71bf964baa: work said yes to that went into one of the person's
    /// earlier sessions is told at once, naming that session by its name,
    /// or else by what it was first asked, so a wrong one is heard: once,
    /// beside its later finish, never for a new session, one not said yes
    /// to, or one from long ago.
    #[test]
    fn work_that_joined_an_earlier_session_names_that_session_once() {
        let root = std::env::temp_dir().join(format!("task-news-joined-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let socket = root.join("request.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let joined = |id: u64, joined: Value, confirmed: bool, ms: u64| {
            json!({"id":id,"observations": if id == 1 { 1 } else { 0 },"dispatch":{"state":"accepted",
                "confirmed": if confirmed { json!({"boot_id":"boot-a"}) } else { Value::Null },
                "finished":{"boot_id":"boot-a","monotonic_ms":ms},"joined":joined}})
        };
        let items = json!([
            joined(
                1,
                json!({"name":"Docs-Update","ask":"Update the setup page"}),
                true,
                NOW - 5_000
            ),
            joined(
                2,
                json!({"ask":"Write a short book program."}),
                true,
                NOW - 5_000
            ),
            // A new session the lamp started: no `joined`.
            joined(3, Value::Null, true, NOW - 5_000),
            joined(4, json!({"name":"Docs-Update"}), false, NOW - 5_000),
            joined(5, json!({"name":"Docs-Update"}), true, NOW - JUST_MS - 1),
        ]);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let answer = match (asked["op"].as_str().unwrap(), asked["id"].as_u64()) {
                    ("list", _) => json!({"ok":true,"store_id":"s1","items":items}),
                    ("get_task", Some(1)) => {
                        task("claude", json!([seen(1, "idle", "boot-a", NOW - 1_000)]))
                    }
                    ("get_task", Some(_)) => task("claude", json!([])),
                    ("get_observation", Some(1)) => {
                        json!({"ok":true,"data":{"state":"idle","answer":"Lumi, Sunny and Archie.","truncated":false}})
                    }
                    _ => json!({"ok":false}),
                };
                writeln!(stream, "{answer}").unwrap();
            }
        });
        let news = read_once(&socket, &now(), &BTreeSet::new(), &BTreeSet::new());
        let keys: Vec<&str> = news.iter().map(|news| news.key.as_str()).collect();
        assert_eq!(keys, ["s1:1:joined", "s1:1:1", "s1:2:joined"]);
        let named = &news[0].note;
        assert!(
            named.starts_with("(Nobody has spoken. ")
                && named.contains("\"Docs-Update\"")
                && !named.contains("Update the setup page")
                && named.contains("wrong one")
                && named.contains("Claude Code"),
            "{named}"
        );
        let asked = &news[2].note;
        assert!(
            asked.contains("asked to \"Write a short book program.\"")
                && asked.contains("wrong one")
                && !asked.contains("Docs-Update"),
            "{asked}"
        );
        for note in [named, asked] {
            assert!(!note.contains("lamp-") && !note.contains('/'), "{note}");
        }
        // Told once: offered or told, not again; the finish is its own.
        let offered: BTreeSet<String> = keys.iter().map(|key| (*key).to_owned()).collect();
        assert!(read_once(&socket, &now(), &BTreeSet::new(), &offered).is_empty());
        let told = BTreeSet::from(["s1:1:joined".to_owned(), "s1:2:joined".to_owned()]);
        let keys: Vec<String> = read_once(&socket, &now(), &told, &BTreeSet::new())
            .into_iter()
            .map(|news| news.key)
            .collect();
        assert_eq!(keys, ["s1:1:1"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// `serve --engines-ready` (openharness#1788): a hand-over refused as
    /// the engine isn't signed in on the computer is told as that, naming
    /// the computer; only a sure failure is, and any other code is told as
    /// a plain failure.
    #[test]
    fn a_hand_over_to_an_engine_signed_out_says_it_is_not_signed_in_there() {
        let signed_out = Some("engine_signed_out");
        let told = note_failed(&own(), &task("codex", json!([])), false, signed_out).unwrap();
        assert!(
            told.contains("did not reach Codex, as it isn't signed in on their computer")
                && told.contains("it has to be signed in there first")
                && !told.contains("lamp-tasks"),
            "{told}"
        );
        assert_eq!(
            note_failed(&own(), &task("codex", json!([])), true, signed_out),
            note_failed(&own(), &task("codex", json!([])), true, None)
        );
        // No retry helps one Harness can't start with work: said so, and no
        // retry offered (the Reviewer-lead's P3 on #4033).
        let no_prompt = note_failed(
            &own(),
            &task("codex", json!([])),
            false,
            Some("engine_no_prompt"),
        )
        .unwrap();
        assert!(
            no_prompt.contains("trying again won't help")
                && no_prompt.contains("has to be updated first")
                && !no_prompt.contains("offer to try again"),
            "{no_prompt}"
        );
    }

    /// A hand-over not sent as the lamp is still getting ready (its
    /// OpenClaw Gateway not answering yet, or Harness not running yet,
    /// #7282) is told with the not-ready sentence, not as one that did not
    /// reach its agent.
    #[test]
    fn a_hand_over_to_a_lamp_still_getting_ready_is_told_so() {
        for code in ["openclaw_gateway_not_ready", "harness_not_running"] {
            let told =
                note_failed(&own(), &task("openclaw", json!([])), false, Some(code)).unwrap();
            assert!(
                told.contains(crate::skill_words::NOT_READY_LINE)
                    && !told.contains("did not reach")
                    && !told.contains("offer to try again"),
                "{code}: {told}"
            );
        }
    }

    /// El's P2 on #7351: a not-ready refusal is told as one only within
    /// the start window; one past it (a Gateway or Harness that stays
    /// down) is told as the plain failure, never "give me a minute" for
    /// good. Other codes pass as they are.
    #[test]
    fn a_not_ready_refusal_past_the_start_window_is_told_as_a_plain_failure() {
        let window = crate::skill_words::NOT_READY_WITHIN_MS;
        {
            let code = "harness_not_running";
            assert_eq!(told_code(Some(code), Some(60_000)), Some(code));
            assert_eq!(told_code(Some(code), Some(window)), Some(code));
            assert_eq!(told_code(Some(code), Some(window + 1)), None);
            assert_eq!(told_code(Some(code), None), None);
            let plain = note_failed(
                &own(),
                &task("openclaw", json!([])),
                false,
                told_code(Some(code), Some(3_600_000)),
            )
            .unwrap();
            assert!(
                !plain.contains(crate::skill_words::NOT_READY_LINE),
                "{code}: {plain}"
            );
        }
        assert_eq!(
            told_code(Some("folder_missing"), Some(3_600_000)),
            Some("folder_missing")
        );
        assert_eq!(told_code(None, Some(1)), None);
    }

    /// #8601: OpenClaw's Gateway not ready is told with the not-ready line
    /// whatever the lamp's uptime: lamp-update stops the Gateway on a lamp
    /// whose default isn't OpenClaw, so its cold start hours after boot is
    /// the usual case, and the person hears why, not a plain failure.
    #[test]
    fn a_gateway_not_ready_refusal_is_told_as_not_ready_whatever_the_uptime() {
        let code = "openclaw_gateway_not_ready";
        for refused in [Some(60_000), Some(3_600_000), Some(86_400_000), None] {
            let told = told_code(Some(code), refused);
            assert_eq!(told, Some(code), "{refused:?}");
            let said = note_failed(&own(), &task("openclaw", json!([])), false, told).unwrap();
            assert!(
                said.contains(crate::skill_words::NOT_READY_LINE)
                    && !said.contains("did not reach"),
                "{refused:?}: {said}"
            );
        }
    }

    /// Reviewer-two's P2 on #2875: a valid task of 250 three-byte
    /// characters made a missing folder's note of 1,043 bytes, which Live
    /// refuses after the news is marked told. Each failed note fits one
    /// written turn, cut on whole characters, and keeps its explanation,
    /// with the shipped words and with the longest a skill may give.
    #[test]
    fn a_failed_hand_over_note_fits_one_written_turn_whatever_the_task() {
        let most = lamp_gemini::wire::MAX_NOTE_BYTES;
        let mut long = task("claude", json!([]));
        long["text"] = json!("界".repeat(250));
        let mut longest = own();
        longest.failed_folder = format!(
            "{} \"{{asked}}\" {{who}} {{computer}}: the folder isn't there.",
            "x".repeat(840)
        );
        assert!(longest.failed_folder.len() <= 900);
        // The longest words leave no room for the task's: they are cut away.
        for (words, kept) in [(own(), true), (longest, false)] {
            for (unsure, folder) in [(false, true), (false, false), (true, false)] {
                let told =
                    note_failed(&words, &long, unsure, folder.then_some("folder_missing")).unwrap();
                assert!(told.len() <= most, "{} bytes", told.len());
                assert!(told.ends_with(')'), "{told}");
                assert_eq!(told.contains('界'), kept || !folder, "{told}");
                if folder {
                    assert!(told.contains("their computer"), "{told}");
                    assert!(
                        told.contains("isn't on") || told.contains("the folder isn't there"),
                        "{told}"
                    );
                }
            }
        }
        // A short one is as before: nothing cut.
        let short = note_failed(&own(), &task("claude", json!([])), false, FOLDER).unwrap();
        assert!(short.contains("Suggest three 'friendly' names for a desk lamp"));
    }

    /// #8170: a start that timed out and is being checked is never told
    /// as failed: it is said as being checked, with no retry offered. Once
    /// settled, not started is said plainly, and not sure never as failed.
    #[test]
    fn a_start_being_checked_is_never_told_as_failed() {
        let item = |code: &str, ms: u64| {
            json!({"id":3,"observations":0,"dispatch":{"state":"uncertain","code":code,
                "confirmed":{"boot_id":"boot-a"},
                "finished":{"boot_id":"boot-a","monotonic_ms":ms}}})
        };
        let checking = item("start_checking", NOW - 5_000);
        assert_eq!(failed_hand_over(&checking, &now()), None);
        assert!(checking_hand_over(&checking, &now()));
        assert!(!checking_hand_over(
            &item("start_checking", NOW - JUST_MS - 1),
            &now()
        ));
        assert!(!checking_hand_over(
            &item("start_unsure", NOW - 5_000),
            &now()
        ));
        assert_eq!(
            failed_hand_over(&item("start_unsure", NOW - 5_000), &now()),
            Some(true)
        );
        let task = task("claude", json!([]));
        let said = note_checking(&own(), &task).unwrap();
        // The ruling's honest line (#8240, 04:16): not sure yet, told if it
        // does; never "did not start" before the window ends.
        assert!(said.contains("not sure yet whether it started"), "{said}");
        assert!(said.contains("I'll tell you if it does."), "{said}");
        assert!(
            said.contains("never that it did not start or failed"),
            "{said}"
        );
        assert!(!said.contains("offer to try again"), "{said}");
        let unsure = note_failed(&own(), &task, true, Some("start_unsure")).unwrap();
        assert!(unsure.contains("not sure"), "{unsure}");
        assert!(unsure.contains("never that it failed"), "{unsure}");
        assert!(!unsure.contains("did not reach"), "{unsure}");
        let never = note_failed(&own(), &task, false, Some("not_started")).unwrap();
        assert!(never.contains("did not start"), "{never}");
        assert!(never.contains("fifteen minutes"), "{never}");
        // The built-in words are the skill's own.
        let built_in = NewsWords::built_in();
        assert_eq!(own().checking, built_in.checking);
        assert_eq!(own().failed_not_started, built_in.failed_not_started);
        assert_eq!(own().start_unsure, built_in.start_unsure);
    }

    /// #560, V1's third lesson: Harness accepted work and its agent never
    /// answered (V1 held the run 15 minutes and said nothing). Here work the
    /// person said yes to was accepted half an hour ago, and every look since
    /// finds its agent `offline`: the person should hear that it isn't
    /// answering, in plain words, as a failed hand-over is told. Today an
    /// accepted agent that goes silent is watched for a day and never told.
    #[test]
    #[ignore = "#560: accepted work whose agent never answers is never told"]
    fn work_whose_agent_never_answers_after_it_was_accepted_is_told() {
        let root = std::env::temp_dir().join(format!("task-news-silent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let socket = root.join("request.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        const ACCEPTED: u64 = NOW - 30 * 60_000;
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let answer = match (asked["op"].as_str().unwrap(), asked["id"].as_u64()) {
                    ("list", _) => json!({"ok":true,"store_id":"s1","items":[
                        {"id":4,"observations":3,"dispatch":{"state":"accepted",
                            "confirmed":{"boot_id":"boot-a"},
                            "finished":{"boot_id":"boot-a","monotonic_ms":ACCEPTED}}}]}),
                    ("get_task", Some(4)) => task(
                        "claude",
                        json!([
                            seen(1, "offline", "boot-a", ACCEPTED + 30_000),
                            seen(2, "offline", "boot-a", ACCEPTED + 600_000),
                            seen(3, "offline", "boot-a", NOW - 60_000),
                        ]),
                    ),
                    _ => json!({"ok":false}),
                };
                writeln!(stream, "{answer}").unwrap();
            }
        });
        let news = read_once(&socket, &now(), &BTreeSet::new(), &BTreeSet::new());
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(
            news.len(),
            1,
            "half an hour without an answer from the agent is news"
        );
        assert!(news[0].note.contains("Claude Code"), "{}", news[0].note);
    }

    const RUN: u64 = 1_791_964_000_000;

    fn status(store: &str, changes: u32, state: AgentState) -> TaskStatus {
        TaskStatus {
            store_id: store.into(),
            run: RUN,
            unread: vec![],
            settled: Vec::new(),
            tasks: vec![lamp_msgs::TaskProgress {
                task: 3,
                engine: "claude".into(),
                state,
                working_s: Some(125),
                last_active_unix_ms: None,
                read_unix_ms: 0,
                changes,
                changed: changes > 0,
                new_share: 0.5,
                signs: vec![],
                signs_seen: vec![],
            }],
        }
    }
    fn decided(choice: &str, shadow: bool, task: &str) -> Decision {
        Decision {
            about: "progress".into(),
            choice: choice.into(),
            probability: 0.9,
            answers: Default::default(),
            by: "stand-in".into(),
            took_ms: 1,
            shadow,
            request: None,
            task: Some(task.into()),
            arrival: None,
            ask: None,
            proposal: None,
        }
    }
    const STORE: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn only_a_fresh_acting_say_now_about_the_newest_change_of_this_store_is_told() {
        let key = format!("{STORE}:3:4@{RUN}");
        let now = status(STORE, 4, AgentState::Working);
        let good = wanted(&decided("say_now", false, &key), 1_000, Some(&now)).unwrap();
        assert_eq!(good.key(), format!("{STORE}:3:progress-{RUN}-4"));
        assert_eq!(good.run, RUN);
        assert_eq!(good.working_s, Some(125));
        // A status that lags behind the decision is no reason to drop it.
        let behind = status(STORE, 3, AgentState::Working);
        assert!(wanted(&decided("say_now", false, &key), 0, Some(&behind)).is_ok());
        let attention = Decision {
            about: "attention".into(),
            ..decided("say_now", false, &key)
        };
        // An add-on's say decision (#2530 part 2) naming this very work.
        let addon = Decision {
            about: "addon".into(),
            proposal: Some(7),
            ..decided("say_now", false, &key)
        };
        for (decision, age, status, why) in [
            (attention, 0, Some(&now), "not_progress"),
            (addon, 0, Some(&now), "not_progress"),
            (decided("wait", false, &key), 0, Some(&now), "wait"),
            (decided("say_now", true, &key), 0, Some(&now), "shadow"),
            (decided("say_now", false, "3:4"), 0, Some(&now), "no_task"),
            // Without its run a count names no change.
            (
                decided("say_now", false, &format!("{STORE}:3:4")),
                0,
                Some(&now),
                "no_task",
            ),
            // Another run of the tasks part: its count 4 is another change.
            (
                decided("say_now", false, &format!("{STORE}:3:4@{}", RUN + 1)),
                0,
                Some(&now),
                "other_run",
            ),
            (
                decided("say_now", false, &key),
                PROGRESS_FRESH_MS + 1,
                Some(&now),
                "stale",
            ),
            (decided("say_now", false, &key), 0, None, "no_status"),
            (
                decided("say_now", false, &key),
                0,
                Some(&status(&"f".repeat(32), 4, AgentState::Working)),
                "other_store",
            ),
            (
                decided("say_now", false, &key),
                0,
                Some(&status(STORE, 5, AgentState::Working)),
                "older_change",
            ),
            (
                decided("say_now", false, &key),
                0,
                Some(&status(STORE, 4, AgentState::Idle)),
                "not_working",
            ),
            (
                decided("say_now", false, &format!("{STORE}:9:4@{RUN}")),
                0,
                Some(&now),
                "not_watched",
            ),
        ] {
            assert_eq!(wanted(&decision, age, status), Err(why));
        }
        assert!(
            wanted(
                &decided("say_now", false, &key),
                PROGRESS_FRESH_MS,
                Some(&now)
            )
            .is_ok()
        );
    }

    /// A progress note is one written turn too: long tasks and long lines,
    /// in letters of one byte or of several, fit and are taken.
    #[test]
    fn a_progress_note_says_who_what_how_far_and_fits_in_one_written_turn() {
        let signs = BTreeSet::from([Sign::TestsPass, Sign::PullRequest]);
        let short = note_progress(
            &own(),
            &task("claude", json!([])),
            "Fixed the tokenizer / all 118 tests pass",
            &signs,
            Some(600),
        )
        .unwrap();
        assert_eq!(
            short,
            "(Nobody has spoken. Progress on work you handed over for the person: Claude Code is still working on the task they gave it: \
             \"Suggest three 'friendly' names for a desk lamp\". Its latest progress line: \"Fixed the tokenizer / all 118 tests pass\". \
             Signs of a step forward in it: the tests pass, a pull request was opened. It has been at it for about 10 minutes. \
             Tell them how it is going in one short, natural sentence, the way a good chief of staff mentions it in passing, \
             starting with something like \"Oh, Claude Code has…\". Do not read the line out word for word, and no code, file paths or links. \
             No question at the end.)"
        );
        // No signs, a minute, Codex; nothing to say without a line.
        let bare = note_progress(
            &own(),
            &task("codex", json!([])),
            "Reading the parser",
            &BTreeSet::new(),
            Some(40),
        )
        .unwrap();
        assert!(
            bare.contains("Codex is still working")
                && bare.contains("about a minute.")
                && !bare.contains("Signs")
        );
        assert!(note_progress(&own(), &task("claude", json!([])), "  ", &signs, None).is_none());
        let english =
            "Read src/parser.rs and the failing test, fixed the end index, ran the suite. "
                .repeat(20);
        let vietnamese =
            "Đã đọc tệp phân tích cú pháp, sửa chỉ số cuối và chạy lại toàn bộ kiểm thử. "
                .repeat(20);
        let asks = [
            "Fix the quoted string bug in the parser".to_owned(),
            "Sửa lỗi chuỗi trong ngoặc kép ở bộ phân tích cú pháp, rồi chạy lại kiểm thử. "
                .repeat(10),
        ];
        for asked in &asks {
            for about in [&english, &vietnamese] {
                let told = note_progress(
                    &own(),
                    &json!({"text": asked, "target": {"engine": "claude"}}),
                    about,
                    &BTreeSet::from([
                        Sign::TestsPass,
                        Sign::BuildWorks,
                        Sign::Fixed,
                        Sign::Found,
                        Sign::Done,
                        Sign::PullRequest,
                    ]),
                    Some(86_400),
                )
                .unwrap();
                assert!(
                    told.len() <= lamp_gemini::wire::MAX_NOTE_BYTES,
                    "{} bytes",
                    told.len()
                );
                lamp_gemini::wire::encode_written_turn(&told, None).unwrap();
                assert!(
                    told.contains("(it goes on)") && told.ends_with("No question at the end.)"),
                    "{told}"
                );
            }
        }
    }

    /// #765 review: words that come back at or past the decision's time
    /// are let go, however long the fetching took.
    #[test]
    fn words_that_come_back_past_the_decisions_time_are_let_go() {
        let root = std::env::temp_dir().join(format!("task-news-late-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let socket = root.join("request.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let answer = json!({"ok":true,"store_id":STORE,"text":"Fix the parser",
                    "target":{"engine":"claude"},"progress":{"state":"working","run":RUN,"changes":4,
                    "about":"All tests pass","signs_seen":[]}});
                writeln!(stream, "{answer}").unwrap();
            }
        });
        let (offer, _offered) = mpsc::channel();
        let reader = ProgressReader {
            socket,
            offer,
            told: Arc::new(Mutex::new(BTreeSet::new())),
            stopping: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(None)),
            still: None,
        };
        let wanted = Wanted {
            store: STORE.into(),
            task: 3,
            change: 4,
            run: RUN,
            working_s: None,
        };
        let mut said = BTreeSet::new();
        assert_eq!(
            reader.news(&wanted, &mut said, Instant::now()).unwrap_err(),
            "stale"
        );
        let fresh = Instant::now() + Duration::from_secs(60);
        let news = reader.news(&wanted, &mut said, fresh).unwrap();
        assert_eq!(news.until, Some(fresh));
        assert_eq!(
            news.progress,
            Some(ProgressOf {
                store: STORE.into(),
                task: 3,
                change: 4,
                run: RUN,
                beat: None,
            })
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn progress_not_told_in_time_is_let_go() {
        let (offer, offered) = mpsc::channel();
        let (told, _heard) = mpsc::channel();
        let mut news = TaskNews {
            offered,
            told,
            waiting: VecDeque::new(),
            found: BTreeMap::new(),
            told_already: Arc::new(Mutex::new(BTreeSet::new())),
            stopping: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(None)),
            heard: mpsc::channel().0,
            retell: false,
            retelling: BTreeMap::new(),
            begun: VecDeque::new(),
            held_said: None,
            short_said: BTreeMap::new(),
            progress_told: BTreeMap::new(),
            beats_told: VecDeque::new(),
        };
        let soon = News {
            key: "s:3:progress-1".into(),
            note: "(…)".into(),
            until: Some(Instant::now() + Duration::from_millis(50)),
            progress: None,
            finished: None,
            also: Vec::new(),
            short: None,
        };
        offer.send(soon.clone()).unwrap();
        assert_eq!(news.waiting(), Some(&soon));
        std::thread::sleep(Duration::from_millis(60));
        assert!(news.waiting().is_none());
    }

    /// #2602, finding 4: a sign-in's news goes ahead of a task's, and the
    /// task's keeps its place behind it.
    #[test]
    fn a_sign_ins_news_is_put_first() {
        let (offer, offered) = mpsc::channel();
        let mut news = TaskNews {
            offered,
            told: mpsc::channel().0,
            waiting: VecDeque::new(),
            found: BTreeMap::new(),
            told_already: Arc::new(Mutex::new(BTreeSet::new())),
            stopping: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(None)),
            heard: mpsc::channel().0,
            retell: false,
            retelling: BTreeMap::new(),
            begun: VecDeque::new(),
            held_said: None,
            short_said: BTreeMap::new(),
            progress_told: BTreeMap::new(),
            beats_told: VecDeque::new(),
        };
        let waiting = |key: &str| News {
            key: key.into(),
            note: "(…)".into(),
            until: None,
            progress: None,
            finished: None,
            also: Vec::new(),
            short: None,
        };
        for key in ["s:1:1", "s:2:1", "sign-in-3-asking"] {
            offer.send(waiting(key)).unwrap();
        }
        assert_eq!(news.waiting().unwrap().key, "s:1:1");
        assert!(news.sign_in_first());
        let order: Vec<String> = std::iter::from_fn(|| news.tell().map(|told| told.key)).collect();
        assert_eq!(order, ["sign-in-3-asking", "s:1:1", "s:2:1"]);
        offer.send(waiting("s:4:1")).unwrap();
        assert!(news.waiting().is_some());
        assert!(!news.sign_in_first());
    }

    #[test]
    fn news_waits_once_and_telling_takes_it() {
        let (offer, offered) = mpsc::channel();
        let (told, heard) = mpsc::channel();
        let told_already = Arc::new(Mutex::new(BTreeSet::new()));
        let mut news = TaskNews {
            offered,
            told,
            waiting: VecDeque::new(),
            found: BTreeMap::new(),
            told_already: told_already.clone(),
            stopping: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(None)),
            heard: mpsc::channel().0,
            retell: false,
            retelling: BTreeMap::new(),
            begun: VecDeque::new(),
            held_said: None,
            short_said: BTreeMap::new(),
            progress_told: BTreeMap::new(),
            beats_told: VecDeque::new(),
        };
        assert!(news.waiting().is_none());
        let one = News {
            key: "s:1:1".into(),
            note: "(…)".into(),
            until: None,
            progress: None,
            finished: None,
            also: Vec::new(),
            short: None,
        };
        offer.send(one.clone()).unwrap();
        offer.send(one.clone()).unwrap();
        assert_eq!(news.waiting(), Some(&one));
        assert_eq!(news.tell(), Some(one));
        assert_eq!(heard.try_recv().unwrap(), Wake::Told("s:1:1".into()));
        assert!(news.waiting().is_none());
        // Asked for and heard before it was told: it is not told.
        let two = News {
            key: "s:2:1".into(),
            note: "(…)".into(),
            until: None,
            progress: None,
            finished: None,
            also: Vec::new(),
            short: None,
        };
        offer.send(two.clone()).unwrap();
        assert_eq!(news.waiting(), Some(&two));
        told_already.lock().unwrap().insert("s:2:1".into());
        assert!(news.waiting().is_none());
    }

    /// The reviewer's P2 on #1667: each piece keeps when it came in while it
    /// waits, the first time only, however often it is offered again, and
    /// lets it go once told.
    #[test]
    fn news_keeps_when_it_came_in_while_it_waits() {
        let (mut news, offer, _heard) = waiting_news();
        let one = News {
            key: "s:1:1".into(),
            note: "(…)".into(),
            until: None,
            progress: None,
            finished: None,
            also: Vec::new(),
            short: None,
        };
        let before = Instant::now();
        offer.send(one.clone()).unwrap();
        assert_eq!(news.waiting(), Some(&one));
        let came = news.found_at("s:1:1").expect("when it came in");
        assert!(came >= before && came <= Instant::now());
        std::thread::sleep(Duration::from_millis(5));
        offer.send(one.clone()).unwrap();
        assert_eq!(news.waiting(), Some(&one));
        assert_eq!(news.found_at("s:1:1"), Some(came));
        assert_eq!(news.found_at("s:2:1"), None);
        assert_eq!(news.tell(), Some(one));
        assert!(news.waiting().is_none());
        assert_eq!(news.found_at("s:1:1"), None);
    }

    /// The task a piece of news is of, from its key, as each kind is made:
    /// a settled observation, a failed hand-over, and progress; a store
    /// with a colon in it is read from the right.
    #[test]
    fn news_names_its_task_from_its_key() {
        let of = |key: &str| {
            News {
                key: key.into(),
                note: String::new(),
                until: None,
                progress: None,
                finished: None,
                also: Vec::new(),
                short: None,
            }
            .task()
        };
        assert_eq!(of("s:12:34"), Some(12));
        assert_eq!(of("s:5:hand-over"), Some(5));
        assert_eq!(of("s:3:progress-7-4"), Some(3));
        assert_eq!(of("a:b:9:1"), Some(9));
        assert_eq!(of("s:x:1"), None);
        assert_eq!(of("s:1"), None);
    }

    /// News waiting to be told, with nothing behind it: its channels.
    fn waiting_news() -> (TaskNews, mpsc::Sender<News>, mpsc::Receiver<Wake>) {
        let (offer, offered) = mpsc::channel();
        let (told, heard) = mpsc::channel();
        let news = TaskNews {
            offered,
            told,
            waiting: VecDeque::new(),
            found: BTreeMap::new(),
            told_already: Arc::new(Mutex::new(BTreeSet::new())),
            stopping: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(None)),
            heard: mpsc::channel().0,
            retell: false,
            retelling: BTreeMap::new(),
            begun: VecDeque::new(),
            held_said: None,
            short_said: BTreeMap::new(),
            progress_told: BTreeMap::new(),
            beats_told: VecDeque::new(),
        };
        (news, offer, heard)
    }

    /// The news of task `id` for `engine` in `state`, as the reader makes
    /// it, with an answer of `answer_chars` characters.
    fn news_of(id: u64, engine: &str, state: &str, answer_chars: usize) -> News {
        let mut task = task(engine, json!([]));
        task["text"] = json!(format!("Task number {id}: suggest names for a desk lamp"));
        let answer: String = format!("Answer {id}. ")
            .chars()
            .chain(std::iter::repeat('a'))
            .take(answer_chars)
            .collect();
        let data = json!({"state":state,"answer":answer,"truncated":false});
        News {
            key: format!("s:{id}:1"),
            note: note(&own(), &task, &data, 0).unwrap(),
            until: None,
            progress: None,
            finished: finished(&task, &data, 0),
            also: Vec::new(),
            short: None,
        }
    }

    /// The reviewer's P3 on #1161: tasks that finished together are told
    /// in one turn, at most three, in one note; one waiting for the person
    /// is told on its own, in its place; a fourth waits for the next turn.
    #[test]
    fn tasks_finished_together_are_told_in_one_turn() {
        let (mut news, offer, heard) = waiting_news();
        let (one, two) = (
            news_of(1, "claude", "idle", 80),
            news_of(2, "codex", "idle", 80),
        );
        let waits = news_of(3, "claude", "needs-input", 80);
        let (four, five) = (
            news_of(4, "claude", "idle", 80),
            news_of(5, "opencode", "idle", 80),
        );
        assert!(waits.finished.is_none());
        for each in [&one, &two, &waits, &four, &five] {
            offer.send(each.clone()).unwrap();
        }
        assert_eq!(news.waiting(), Some(&one));
        let told = news.tell_together().unwrap();
        assert_eq!(
            (told.key.as_str(), told.also.clone()),
            ("s:1:1", vec!["s:2:1".to_owned(), "s:4:1".to_owned()])
        );
        assert!(told.note.len() <= lamp_gemini::wire::MAX_NOTE_BYTES);
        assert!(told.note.contains("three pieces of work"), "{}", told.note);
        for (who, id) in [("Claude Code", 1), ("Codex", 2), ("Claude Code", 4)] {
            assert!(
                told.note.contains(&format!(
                    "{who} finished \"Task number {id}: suggest names for a desk lamp\" just now: \"Answer {id}."
                )),
                "{}",
                told.note
            );
        }
        let keys: Vec<Wake> = heard.try_iter().collect();
        assert_eq!(
            keys,
            ["s:1:1", "s:2:1", "s:4:1"].map(|key| Wake::Told(key.into()))
        );
        // The one waiting for the person, on its own and as it was.
        assert_eq!(news.waiting(), Some(&waits));
        assert_eq!(news.tell_together(), Some(waits));
        // The fifth, alone now: its own note.
        assert_eq!(news.tell_together(), Some(five));
        assert!(news.waiting().is_none());
    }

    /// Without the switch each is told on its own, as before.
    #[test]
    fn tasks_finished_together_are_told_one_by_one_without_the_switch() {
        let (mut news, offer, _heard) = waiting_news();
        let (one, two) = (
            news_of(1, "claude", "idle", 80),
            news_of(2, "codex", "idle", 80),
        );
        offer.send(one.clone()).unwrap();
        offer.send(two.clone()).unwrap();
        assert!(news.waiting().is_some());
        assert_eq!(news.tell(), Some(one));
        assert_eq!(news.tell(), Some(two));
    }

    /// One note holds 1,024 bytes. Three long answers would keep under 120
    /// characters each: two are told together, keeping more of each, and
    /// the third waits for the next turn, where it is told whole as ever.
    #[test]
    fn long_answers_told_together_each_keep_their_gist() {
        let (mut news, offer, _heard) = waiting_news();
        let long: Vec<News> = (1..=3)
            .map(|id| news_of(id, "claude", "idle", MOST_ANSWER_CHARS))
            .collect();
        for each in &long {
            offer.send(each.clone()).unwrap();
        }
        assert!(news.waiting().is_some());
        let told = news.tell_together().unwrap();
        assert_eq!(told.also, vec!["s:2:1".to_owned()]);
        assert!(told.note.len() <= lamp_gemini::wire::MAX_NOTE_BYTES);
        assert!(told.note.contains("two pieces of work"), "{}", told.note);
        for id in [1, 2] {
            let kept = told
                .note
                .split(&format!("\"Answer {id}. "))
                .nth(1)
                .and_then(|rest| rest.split(GOES_ON).next())
                .unwrap();
            assert!(
                kept.chars().count() + "Answer 1. ".len() >= TOGETHER_ANSWER_LEAST,
                "{kept:?}"
            );
        }
        assert_eq!(news.tell_together(), Some(long[2].clone()));
    }

    /// The reviewer on #1223: five wait, 1 and 2 finished with long
    /// answers, 3 waiting for the person, 4 finished with a long answer and
    /// 5 with a short one. Three long ones would keep too little, so 1 and
    /// 2 go together; 4, left out, keeps its place behind 3, which is told
    /// next and not a turn later; then 4 and 5. A cut answer told together
    /// keeps #757's guard: its gist from its beginning, never only that the
    /// rest is on their computer.
    #[test]
    fn a_task_left_out_of_a_turn_keeps_its_place_and_cut_answers_keep_their_gist() {
        let (mut news, offer, _heard) = waiting_news();
        let line = [
            news_of(1, "claude", "idle", MOST_ANSWER_CHARS),
            news_of(2, "codex", "idle", MOST_ANSWER_CHARS),
            news_of(3, "claude", "needs-input", 80),
            news_of(4, "claude", "idle", MOST_ANSWER_CHARS),
            news_of(5, "claude", "idle", 80),
        ];
        for each in &line {
            offer.send(each.clone()).unwrap();
        }
        assert!(news.waiting().is_some());
        let first = news.tell_together().unwrap();
        assert_eq!(
            (first.key.as_str(), first.also.clone()),
            ("s:1:1", vec!["s:2:1".to_owned()])
        );
        assert!(first.note.contains("never only that"), "{}", first.note);
        assert_eq!(news.tell_together(), Some(line[2].clone()));
        let third = news.tell_together().unwrap();
        assert_eq!(
            (third.key.as_str(), third.also.clone()),
            ("s:4:1", vec!["s:5:1".to_owned()])
        );
        assert!(third.note.len() <= lamp_gemini::wire::MAX_NOTE_BYTES);
        assert!(third.note.contains("never only that"), "{}", third.note);
        assert!(news.waiting().is_none());
        // Nothing cut, nothing said of the rest.
        let (mut news, offer, _heard) = waiting_news();
        offer.send(news_of(6, "claude", "idle", 80)).unwrap();
        offer.send(news_of(7, "codex", "idle", 80)).unwrap();
        assert!(news.waiting().is_some());
        let whole = news.tell_together().unwrap();
        assert_eq!(whole.also, vec!["s:7:1".to_owned()]);
        assert!(!whole.note.contains("never only that"), "{}", whole.note);
    }

    fn settled(task: u64) -> lamp_msgs::TaskSettled {
        lamp_msgs::TaskSettled {
            task,
            engine: "claude".into(),
            state: AgentState::Idle,
            settled: true,
            at_unix_ms: RUN + task,
        }
    }

    /// #560: a task settled wakes the reader once, while it stays listed;
    /// another task, or the same one settled again later, wakes it again.
    #[test]
    fn a_task_newly_settled_wakes_the_reader_once() {
        let mut seen = BTreeSet::new();
        let mut at = status(STORE, 4, AgentState::Working);
        assert!(!newly_settled(&at, &mut seen));
        at.settled = vec![settled(7)];
        assert!(newly_settled(&at, &mut seen));
        assert!(!newly_settled(&at, &mut seen));
        at.settled.push(settled(8));
        assert!(newly_settled(&at, &mut seen));
        assert!(!newly_settled(&at, &mut seen));
        // Task 8 found settled again, later, as a new observation.
        at.settled[1].at_unix_ms += 60_000;
        assert!(newly_settled(&at, &mut seen));
        // Gone from the topic: nothing, and `seen` holds no more than this.
        at.settled.clear();
        assert!(!newly_settled(&at, &mut seen));
        assert!(seen.is_empty());
    }

    /// The reviewer on #1425: the tasks part restarted between the voice's
    /// `status` and its `told`, so the `told` names the old session and is
    /// refused as `stale_session`. The store is read again, and the `told`
    /// sent with the new session is taken.
    #[test]
    fn a_told_refused_across_a_restart_of_the_tasks_part_is_sent_again() {
        let root = std::env::temp_dir().join(format!("task-told-restart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (sent, lines) = mpsc::channel();
        for (name, answers) in [
            (
                "request.sock",
                vec![
                    json!({"ok":true,"store_id":"s1","revision":4,"summary":{"session_id":"old"}}),
                    json!({"ok":true,"store_id":"s1","revision":4,"summary":{"session_id":"new"}}),
                ],
            ),
            (
                "voice.sock",
                vec![
                    json!({"ok":false,"error":"stale_session"}),
                    json!({"ok":true,"told":true}),
                ],
            ),
        ] {
            let listener = UnixListener::bind(root.join(name)).unwrap();
            let sent = sent.clone();
            std::thread::spawn(move || {
                for (stream, answer) in listener.incoming().zip(answers) {
                    let mut stream = stream.unwrap();
                    let mut line = String::new();
                    BufReader::new(&stream).read_line(&mut line).unwrap();
                    let _ = sent.send(serde_json::from_str::<Value>(&line).unwrap());
                    writeln!(stream, "{answer}").unwrap();
                }
            });
        }
        assert_eq!(send_told(&root, "s1:2:4"), Sent::Done);
        let told: Vec<Value> = lines
            .try_iter()
            .filter(|line| line["op"] == "told")
            .collect();
        assert_eq!(told.len(), 2);
        assert_eq!(
            (told[0]["session_id"].clone(), told[1]["session_id"].clone()),
            (json!("old"), json!("new"))
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The 21 Oct lamp-75c9 rerun's (3), #2602: a sign-in's question cut
    /// short (taken to be told, never heard whole) is offered again once
    /// [`crate::sign_in::ASK_AGAIN_AFTER`] has passed while the tasks part
    /// still says `asking`, and not kept as told until it is heard whole.
    /// Heard whole the second time, it isn't offered again, and it is kept. 150 ms here, where the lamp waits 30 s.
    #[test]
    fn a_sign_ins_question_cut_short_is_offered_again_until_heard_whole() {
        let root = std::env::temp_dir().join(format!("task-news-ask-again-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        // The tasks part: no tasks, and a sign-in asking all along.
        for (name, answer) in [
            (
                "request.sock",
                json!({"ok":true,"store_id":"s1","items":[]}),
            ),
            (
                "voice.sock",
                json!({"ok":true,"sign_in":"asking","email":"someone@example.com","id":7}),
            ),
        ] {
            let listener = UnixListener::bind(root.join(name)).unwrap();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let mut stream = stream.unwrap();
                    let mut line = String::new();
                    BufReader::new(&stream).read_line(&mut line).unwrap();
                    writeln!(stream, "{answer}").unwrap();
                }
            });
        }
        let (offer, offered) = mpsc::channel();
        let (wake, woken) = mpsc::channel();
        let told_file = root.join("told");
        let follow = SignInFollow {
            on: true,
            slow: false,
            heard: Arc::new(Mutex::new(BTreeSet::new())),
            again_after: Duration::from_millis(150),
        };
        let reader = {
            let (directory, told_file, follow) = (root.clone(), told_file.clone(), follow.clone());
            std::thread::spawn(move || {
                let shared = Mutex::new(BTreeSet::new());
                read_forever(
                    &directory,
                    &told_file,
                    &offer,
                    &woken,
                    &shared,
                    &|| Some(now()),
                    Duration::from_millis(20),
                    &follow,
                );
            })
        };
        let question = |offered: &Receiver<News>| {
            let news = offered.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(news.key, "sign-in-7-asking");
            assert!(
                news.note.contains("someone at example dot com"),
                "{}",
                news.note
            );
        };
        question(&offered);
        // Taken to be told, and cut short: nothing comes to `heard`.
        wake.send(Wake::Told("sign-in-7-asking".into())).unwrap();
        std::thread::sleep(Duration::from_millis(60));
        wake.send(Wake::Settled).unwrap();
        assert!(
            offered.recv_timeout(Duration::from_millis(60)).is_err(),
            "offered again before its wait"
        );
        std::thread::sleep(Duration::from_millis(150));
        wake.send(Wake::Settled).unwrap();
        question(&offered);
        assert!(!read_told(&told_file).contains("sign-in-7-asking"));
        // Told again and heard whole this time: never offered again.
        wake.send(Wake::Told("sign-in-7-asking".into())).unwrap();
        follow.heard.lock().unwrap().insert(7);
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(120));
            wake.send(Wake::Settled).unwrap();
        }
        assert!(offered.recv_timeout(Duration::from_millis(200)).is_err());
        // Kept as told once heard, so a restart doesn't say it again.
        assert!(read_told(&told_file).contains("sign-in-7-asking"));
        drop(wake);
        reader.join().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// #5198: a sign-in's question talked over ([`Wake::Cut`], from
    /// [`TaskNews::not_heard`]) is offered again at once, to be asked at
    /// the next pause, not [`crate::sign_in::ASK_AGAIN_AFTER`] later: the
    /// person's "Yes." to the question asked again is taken. Here the wait
    /// is the lamp's own 30 s, and the question comes back within a second.
    #[test]
    fn a_sign_ins_question_talked_over_is_offered_again_at_once() {
        let root = std::env::temp_dir().join(format!("task-news-ask-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        for (name, answer) in [
            (
                "request.sock",
                json!({"ok":true,"store_id":"s1","items":[]}),
            ),
            (
                "voice.sock",
                json!({"ok":true,"sign_in":"asking","email":"someone@example.com","id":7}),
            ),
        ] {
            let listener = UnixListener::bind(root.join(name)).unwrap();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let mut stream = stream.unwrap();
                    let mut line = String::new();
                    BufReader::new(&stream).read_line(&mut line).unwrap();
                    writeln!(stream, "{answer}").unwrap();
                }
            });
        }
        let (offer, offered) = mpsc::channel();
        let (wake, woken) = mpsc::channel();
        let told_file = root.join("told");
        let follow = SignInFollow {
            on: true,
            slow: false,
            heard: Arc::new(Mutex::new(BTreeSet::new())),
            again_after: crate::sign_in::ASK_AGAIN_AFTER,
        };
        let reader = {
            let (directory, told_file, follow) = (root.clone(), told_file.clone(), follow.clone());
            std::thread::spawn(move || {
                let shared = Mutex::new(BTreeSet::new());
                read_forever(
                    &directory,
                    &told_file,
                    &offer,
                    &woken,
                    &shared,
                    &|| Some(now()),
                    Duration::from_millis(20),
                    &follow,
                );
            })
        };
        let first = offered.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(first.key, "sign-in-7-asking");
        // Taken to be told, then talked over as the turn ends.
        wake.send(Wake::Told("sign-in-7-asking".into())).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let cut_at = Instant::now();
        wake.send(Wake::Cut("sign-in-7-asking".into())).unwrap();
        let again = offered
            .recv_timeout(Duration::from_secs(1))
            .expect("the question talked over is offered again within a second");
        assert_eq!(again.key, "sign-in-7-asking");
        assert!(cut_at.elapsed() < crate::sign_in::ASK_AGAIN_AFTER / 10);
        assert!(!read_told(&told_file).contains("sign-in-7-asking"));
        // Told again and heard whole: never offered again, and kept.
        wake.send(Wake::Told("sign-in-7-asking".into())).unwrap();
        follow.heard.lock().unwrap().insert(7);
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(60));
            wake.send(Wake::Settled).unwrap();
        }
        assert!(offered.recv_timeout(Duration::from_millis(200)).is_err());
        assert!(read_told(&told_file).contains("sign-in-7-asking"));
        drop(wake);
        reader.join().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// #560: the tasks part is read at once when a task settles, not at the
    /// next of the ten-second reads; news told is kept at once and has
    /// nothing read. The least gap between two woken reads is 200 ms here,
    /// where the lamp's [`WOKEN_GAP`] is a second: the same wait, and the
    /// test is a second and a half shorter.
    #[test]
    fn a_task_newly_settled_is_read_at_once_and_told_news_reads_nothing() {
        let woken_gap = Duration::from_millis(200);
        let root = std::env::temp_dir().join(format!("task-news-wake-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let listener = UnixListener::bind(root.join("request.sock")).unwrap();
        let (listed, lists) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let _ = listed.send(Instant::now());
                writeln!(stream, "{}", json!({"ok":true,"store_id":"s1","items":[]})).unwrap();
            }
        });
        let (offer, _offered) = mpsc::channel();
        let (wake, woken) = mpsc::channel();
        let told_file = root.join("told");
        let reader = {
            let (directory, told_file) = (root.clone(), told_file.clone());
            std::thread::spawn(move || {
                let shared = Mutex::new(BTreeSet::new());
                read_forever(
                    &directory,
                    &told_file,
                    &offer,
                    &woken,
                    &shared,
                    &|| Some(now()),
                    woken_gap,
                    &SignInFollow {
                        on: false,
                        slow: false,
                        heard: Arc::new(Mutex::new(BTreeSet::new())),
                        again_after: crate::sign_in::ASK_AGAIN_AFTER,
                    },
                );
            })
        };
        // The first read, as the reader starts.
        lists.recv_timeout(Duration::from_secs(5)).unwrap();
        wake.send(Wake::Told("s1:1:1".into())).unwrap();
        assert!(lists.recv_timeout(Duration::from_millis(300)).is_err());
        assert!(read_told(&told_file).contains("s1:1:1"));
        let woke = Instant::now();
        wake.send(Wake::Settled).unwrap();
        let read = lists.recv_timeout(READ_EVERY).unwrap();
        assert!(
            read.duration_since(woke) < READ_EVERY / 2,
            "{:?}",
            read.duration_since(woke)
        );
        // Woken again at once: read again, but not sooner than the gap
        // after that read (the first builder on #1156).
        wake.send(Wake::Settled).unwrap();
        let again = lists.recv_timeout(READ_EVERY).unwrap();
        let gap = again.duration_since(read);
        assert!(gap >= woken_gap && gap < READ_EVERY / 2, "{gap:?}");
        drop(wake);
        reader.join().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// #560: on the bus, a task settled on `tasks/status` wakes the reader
    /// once while it stays listed, and another task wakes it again.
    #[test]
    fn a_task_settled_on_the_bus_wakes_the_reader_once() {
        // A short root: a bus socket's path must fit in a socket address.
        let root = PathBuf::from(format!("/tmp/lv-settled-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let bus = Bus::new(&root).unwrap();
        let statuses = bus
            .subscribe_typed(TaskStatus::TOPIC, "voice", TaskStatus::TYPE)
            .unwrap();
        let mut out = bus
            .publisher_declared(TaskStatus::TOPIC, &TaskStatus::declaration(), "tasks")
            .unwrap();
        let (wake, woken) = mpsc::channel();
        let stopping = Arc::new(AtomicBool::new(false));
        let watcher = {
            let stopping = stopping.clone();
            std::thread::spawn(move || wake_on_settled(statuses, &wake, &stopping))
        };
        let quiet = Duration::from_millis(400);
        let mut at = status(STORE, 4, AgentState::Working);
        out.publish_json(1, &at).unwrap();
        assert!(woken.recv_timeout(quiet).is_err());
        at.settled = vec![settled(7)];
        out.publish_json(2, &at).unwrap();
        assert_eq!(
            woken.recv_timeout(Duration::from_secs(5)),
            Ok(Wake::Settled)
        );
        // The next status, task 7 still listed: no second wake.
        at.tasks[0].changes = 5;
        out.publish_json(3, &at).unwrap();
        assert!(woken.recv_timeout(quiet).is_err());
        at.settled.push(settled(8));
        out.publish_json(4, &at).unwrap();
        assert_eq!(
            woken.recv_timeout(Duration::from_secs(5)),
            Ok(Wake::Settled)
        );
        stopping.store(true, Ordering::Relaxed);
        watcher.join().unwrap();
        let _ = std::fs::remove_dir_all(root);
    }

    /// When news is first told, stepping every 100 ms from `from` to 40 s
    /// on: a person speaks over `person`, the lamp over `lamp` (start and
    /// end), and the turn lasts while either does. In tenths of a second
    /// after `from`.
    fn first_told(
        at_pause: bool,
        from: u64,
        person: &[(u64, u64)],
        lamp: &[(u64, u64)],
    ) -> Option<u64> {
        const S: u64 = 1_000_000;
        let last = |spans: &[(u64, u64)], now: u64| {
            spans
                .iter()
                .filter(|(start, _)| *start <= now)
                .map(|(_, end)| (*end).min(now))
                .max()
        };
        (from..=from + 40 * S).step_by(100_000).find_map(|now| {
            let speech = last(person, now).unwrap_or(0);
            let spoke = last(lamp, now);
            let turn = speech.max(spoke.unwrap_or(0));
            let paused = now.saturating_sub(speech) >= PAUSE_US;
            quiet_for_news(at_pause, now, turn, spoke, speech, paused)
                .then_some((now - from) / 100_000)
        })
    }

    /// #560, the first builder's bound, the eighth's case: someone talks
    /// with the lamp until 18 s after the agent settled, and the lamp says
    /// nothing after. With `LAMP_TASK_NEWS_AT_PAUSE=on` the news is told at
    /// their first pause of a second, about 19 s; without it, 15 s after the
    /// last turn, about 33 s, as before.
    #[test]
    fn news_is_told_at_the_first_pause_of_a_second_only_with_the_switch() {
        const S: u64 = 1_000_000;
        let settled = 100 * S;
        let person = [(settled, settled + 18 * S)];
        assert_eq!(first_told(true, settled, &person, &[]), Some(190));
        assert_eq!(first_told(false, settled, &person, &[]), Some(330));
        // Only `on` turns it on.
        for value in [None, Some(""), Some("off"), Some("ON"), Some("1")] {
            assert!(!at_pause(value), "{value:?}");
        }
        assert!(at_pause(Some("on")));
    }

    /// The first builder on #1161: 1 s after the lamp's own reply is the
    /// person's turn, not a pause. The lamp's reply ends; the person starts
    /// at 1.2 s and talks 2 s: the news waits for that line to end and 1 s
    /// more (4.2 s), never told at 1 s. Nobody starts: it is told 3 s after
    /// the lamp's words (`AFTER_LAMP_US`), not at 1 s.
    #[test]
    fn after_the_lamps_own_words_news_waits_for_the_persons_turn() {
        const S: u64 = 1_000_000;
        let ended = 200 * S;
        let lamp = [(ended - 4 * S, ended)];
        let answered = [
            (ended - 6 * S, ended - 5 * S),
            (ended + 1_200_000, ended + 3_200_000),
        ];
        assert_eq!(first_told(true, ended, &answered, &lamp), Some(42));
        let asked = [(ended - 6 * S, ended - 5 * S)];
        assert_eq!(first_told(true, ended, &asked, &lamp), Some(30));
        // The reviewer on #1161: the lamp's own voice, scored as speech for
        // 0.2 s after its words end while the microphone falls back to its
        // floor, is not someone starting: still 3 s, not 1.2 s.
        let echoed = [(ended - 6 * S, ended - 5 * S), (ended, ended + 200_000)];
        assert_eq!(first_told(true, ended, &echoed, &lamp), Some(30));
        // A quick "yes" begun inside that tail and ending past it is the
        // person's: told 1 s after it, at 1.6 s.
        let yes = [
            (ended - 6 * S, ended - 5 * S),
            (ended + 250_000, ended + 600_000),
        ];
        assert_eq!(first_told(true, ended, &yes, &lamp), Some(16));
        // Without the switch, 15 s after the last turn either way.
        assert_eq!(first_told(false, ended, &asked, &lamp), Some(150));
    }

    /// #1854: news of Devin's work names Devin, as each engine's names its
    /// own agent; an engine the voice doesn't know is Claude Code, as before.
    #[test]
    fn news_names_the_agent_each_engine_is() {
        for (engine, name) in [
            ("claude", "Claude Code"),
            ("codex", "Codex"),
            ("opencode", "OpenCode"),
            ("devin", "Devin"),
            ("devin-cloud", "Devin"),
            ("a_later_engine", "Claude Code"),
        ] {
            assert_eq!(who(&json!({"target":{"engine":engine}})), name, "{engine}");
        }
        // A question in Devin Cloud's answer is said, with where it's
        // answered; other engines' news is as before.
        let task =
            |engine: &str| json!({"text":"Reply in the release thread","target":{"engine":engine}});
        let done = json!({"state":"idle","answer":"Which release do you mean, 2.1 or 2.2?"});
        let cloud = note(&own(), &task("devin-cloud"), &done, 0).unwrap();
        assert!(
            cloud.contains("If its answer asks them something"),
            "{cloud}"
        );
        assert!(
            cloud.contains("answer it in the Devin session in Harness"),
            "{cloud}"
        );
        let plain = note(&own(), &task("claude"), &done, 0).unwrap();
        assert!(!plain.contains("asks them something"), "{plain}");
        // Devin Cloud's work is on no computer of theirs.
        assert_eq!(
            their_computer(&json!({"target":{"engine":"devin-cloud"},"target_alias":"devin"})),
            "the Devin session in Harness"
        );
        assert_eq!(
            their_computer(&json!({"target":{"engine":"devin"},"target_alias":"devin"})),
            "their computer"
        );
    }

    /// News of task `id` waiting for the person, keyed `s:<id>:1`.
    fn plain_news(key: &str) -> News {
        News {
            key: key.into(),
            note: "(Claude Code just finished.)".into(),
            until: None,
            progress: None,
            finished: None,
            also: Vec::new(),
            short: None,
        }
    }

    /// #4342 (b), lamp-c0a4: news taken to tell but not heard whole is
    /// offered once more though it is kept as told, is first in line as
    /// news told once more, and taken the second time is never told a
    /// third: not heard again, it is let go. Two tries at most.
    #[test]
    fn news_not_heard_whole_is_told_once_more_and_never_a_third_time() {
        let (mut news, offer, wakes) = waiting_news();
        news.retell = true;
        let one = plain_news("s:1:1");
        offer.send(one.clone()).unwrap();
        assert_eq!(news.waiting(), Some(&one));
        assert!(!news.retelling_first());
        assert_eq!(news.tell(), Some(one.clone()));
        assert_eq!(wakes.try_recv().unwrap(), Wake::Told("s:1:1".into()));
        // Kept as told by the reader from here on.
        news.told_already.lock().unwrap().insert("s:1:1".into());
        // Cut short: the reader is asked to offer it once more.
        news.not_heard(vec!["s:1:1".into()]);
        assert_eq!(wakes.try_recv().unwrap(), Wake::Retell("s:1:1".into()));
        offer.send(one.clone()).unwrap();
        assert_eq!(
            news.waiting(),
            Some(&one),
            "kept as told, yet due once more"
        );
        assert!(news.retelling_first());
        assert!(!news.retold("s:1:1"));
        assert_eq!(news.tell(), Some(one.clone()));
        assert!(news.retold("s:1:1"));
        assert_eq!(wakes.try_recv().unwrap(), Wake::Told("s:1:1".into()));
        // Cut short the second time: never again unasked.
        news.not_heard(vec!["s:1:1".into()]);
        assert!(wakes.try_recv().is_err());
        offer.send(one.clone()).unwrap();
        assert!(news.waiting().is_none());
        news.not_heard(vec!["s:1:1".into()]);
        assert!(wakes.try_recv().is_err());
    }

    /// #6530, on a lamp on 12 Nov: news played with gaps kept its finished
    /// task's harness open 71 s after the task went idle. News whose telling
    /// began is sent to the tasks part at once, heard whole or not, so its
    /// harness closes; each key once, and never a sign-in's question,
    /// progress or a hand-over, which close nothing. Whether it was heard
    /// whole still decides alone whether it is told once more.
    #[test]
    fn news_begun_closes_its_harness_at_once_and_is_still_told_once_more() {
        let (mut news, offer, wakes) = waiting_news();
        let (heard, sent) = mpsc::channel();
        news.heard = heard;
        news.retell = true;
        let one = plain_news("s:1:1");
        offer.send(one.clone()).unwrap();
        assert_eq!(news.waiting(), Some(&one));
        assert_eq!(news.tell(), Some(one.clone()));
        assert_eq!(wakes.try_recv().unwrap(), Wake::Told("s:1:1".into()));
        news.told_already.lock().unwrap().insert("s:1:1".into());
        // Its first words reach the speaker: sent at once, before the turn
        // ends, and once only.
        news.begun(
            3,
            vec![
                "s:1:1".into(),
                "s:1:1".into(),
                "sign-in-1-asking".into(),
                "s:3:progress-1-2".into(),
                "s:4:hand-over".into(),
            ],
        );
        news.begun(4, vec!["s:1:1".into()]);
        assert_eq!(sent.try_iter().collect::<Vec<_>>(), [("s:1:1".into(), 3)]);
        // Not heard whole: told once more all the same.
        news.not_heard(vec!["s:1:1".into()]);
        assert_eq!(wakes.try_recv().unwrap(), Wake::Retell("s:1:1".into()));
        offer.send(one.clone()).unwrap();
        assert_eq!(news.waiting(), Some(&one), "due once more");
        assert!(news.retelling_first());
        assert_eq!(news.tell(), Some(one.clone()));
        // Heard whole the second time: spent, and not sent again.
        news.heard(9, vec!["s:1:1".into()]);
        assert!(sent.try_recv().is_err());
        news.not_heard(vec!["s:1:1".into()]);
        assert!(!matches!(
            news.retelling.get("s:1:1"),
            Some(Retelling::Due(_))
        ));

        // Heard whole the first time, without a begun before: sent as heard.
        let (mut news, _offer, _wakes) = waiting_news();
        let (heard, sent) = mpsc::channel();
        news.heard = heard;
        news.heard(7, vec!["s:2:1".into()]);
        assert_eq!(sent.try_iter().collect::<Vec<_>>(), [("s:2:1".into(), 7)]);
    }

    /// Only the newest [`BEGUN_KEPT`] keys are kept to send each once.
    #[test]
    fn news_begun_keeps_a_bounded_list() {
        let (mut news, _offer, _wakes) = waiting_news();
        news.begun(
            1,
            (0..BEGUN_KEPT as u64 + 5)
                .map(|id| format!("s:{id}:1"))
                .collect(),
        );
        assert_eq!(news.begun.len(), BEGUN_KEPT);
        assert_eq!(news.begun.front().map(String::as_str), Some("s:5:1"));
    }

    /// #4342 (b): without `LAMP_TASK_NEWS_RETELL=on` news not heard whole is
    /// as before: kept as told, never offered again. Heard after all (the
    /// person asked and heard the answer whole), news due once more is not
    /// told again. Progress and a sign-in's question never are (the
    /// question is offered again at once instead, #5198).
    #[test]
    fn news_is_told_once_more_only_with_the_switch_and_not_once_heard() {
        let (mut news, offer, wakes) = waiting_news();
        news.told_already.lock().unwrap().insert("s:1:1".into());
        news.not_heard(vec!["s:1:1".into()]);
        assert!(wakes.try_recv().is_err());
        offer.send(plain_news("s:1:1")).unwrap();
        assert!(news.waiting().is_none());

        let (mut news, offer, wakes) = waiting_news();
        news.retell = true;
        news.told_already.lock().unwrap().insert("s:2:1".into());
        news.not_heard(vec!["s:2:1".into()]);
        assert_eq!(wakes.try_recv().unwrap(), Wake::Retell("s:2:1".into()));
        news.heard(7, vec!["s:2:1".into()]);
        offer.send(plain_news("s:2:1")).unwrap();
        assert!(news.waiting().is_none(), "heard after all");

        news.not_heard(vec![
            "s:3:progress-1-2".into(),
            "sign-in-1-asking".into(),
            "nonsense".into(),
        ]);
        // A sign-in's question is offered again at once instead (#5198),
        // never told once more.
        assert_eq!(
            wakes.try_recv().unwrap(),
            Wake::Cut("sign-in-1-asking".into())
        );
        assert!(wakes.try_recv().is_err());
        assert_eq!(
            news.retelling.keys().collect::<Vec<_>>(),
            ["s:2:1"],
            "only the settled news"
        );
    }

    /// #4342 (b): news is told once more only within 30 minutes of its
    /// work settling: the reader offers it with that as its `until`, and
    /// not at all after. One kept as told and not due is not offered.
    #[test]
    fn news_is_told_once_more_only_within_thirty_minutes_of_settling() {
        let root = std::env::temp_dir().join(format!("task-news-retell-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let socket = root.join("request.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let answer = match asked["op"].as_str().unwrap() {
                    "list" => {
                        json!({"ok":true,"store_id":"s1","items":[{"id":1,"observations":1}]})
                    }
                    "get_task" => task("claude", json!([seen(1, "idle", "boot-a", NOW - 60_000)])),
                    "get_observation" => {
                        json!({"ok":true,"data":{"state":"idle","answer":"Lumi, Sunny and Archie.","truncated":false}})
                    }
                    _ => json!({"ok":false}),
                };
                writeln!(stream, "{answer}").unwrap();
            }
        });
        let none = BTreeSet::new();
        let due = BTreeSet::from(["s1:1:1".to_owned()]);
        // Kept as told, and due once more: the reader leaves it out of the
        // told it reads with.
        let news = read_once_with(&socket, &now(), &none, &none, &due);
        assert_eq!(news.len(), 1);
        let until = news[0].until.expect("told once more until");
        let left = until.saturating_duration_since(Instant::now());
        assert!(
            left > Duration::from_secs(28 * 60) && left <= Duration::from_secs(29 * 60),
            "{left:?}"
        );
        // Not due: as before, nothing until.
        assert_eq!(read_once(&socket, &now(), &none, &none)[0].until, None);
        // Settled more than 30 minutes ago: not told once more.
        let late = BootClock {
            boot_id: "boot-a".into(),
            ms: NOW + RETELL_WITHIN_MS,
        };
        assert!(read_once_with(&socket, &late, &none, &none, &due).is_empty());
        assert!(retell_until(RETELL_WITHIN_MS).is_none());
        assert!(retell_until(0).is_some());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// #4342 (c): a task the person handed over that stops to ask them
    /// something is said once, as waiting for them on their computer, the
    /// same question never again; and with `LAMP_TASK_NEWS_RETELL=on`, cut
    /// short, it is offered once more ([`Wake::Retell`]) and then not again.
    #[test]
    fn a_task_waiting_for_the_person_is_said_once_and_once_more_if_cut_short() {
        let root =
            std::env::temp_dir().join(format!("task-news-needs-input-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let listener = UnixListener::bind(root.join("request.sock")).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let answer = match asked["op"].as_str().unwrap() {
                    "list" => {
                        json!({"ok":true,"store_id":"s1","items":[{"id":3,"observations":1}]})
                    }
                    "get_task" => task(
                        "claude",
                        json!([seen(1, "needs-input", "boot-a", NOW - 5_000)]),
                    ),
                    "get_observation" => {
                        json!({"ok":true,"data":{"state":"needs-input","answer":"","truncated":false}})
                    }
                    _ => json!({"ok":false}),
                };
                writeln!(stream, "{answer}").unwrap();
            }
        });
        let (offer, offered) = mpsc::channel();
        let (wake, woken) = mpsc::channel();
        let told_file = root.join("told");
        let reader = {
            let (directory, told_file) = (root.clone(), told_file.clone());
            std::thread::spawn(move || {
                let shared = Mutex::new(BTreeSet::new());
                read_forever(
                    &directory,
                    &told_file,
                    &offer,
                    &woken,
                    &shared,
                    &|| Some(now()),
                    Duration::from_millis(20),
                    &SignInFollow {
                        on: false,
                        slow: false,
                        heard: Arc::new(Mutex::new(BTreeSet::new())),
                        again_after: crate::sign_in::ASK_AGAIN_AFTER,
                    },
                );
            })
        };
        let first = offered.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(first.key, "s1:3:1");
        assert!(
            first
                .note
                .contains("that Claude Code is waiting for them on their computer"),
            "{}",
            first.note
        );
        assert_eq!(first.until, None);
        // Told; the same question is never offered again.
        wake.send(Wake::Told("s1:3:1".into())).unwrap();
        for _ in 0..2 {
            std::thread::sleep(Duration::from_millis(40));
            wake.send(Wake::Settled).unwrap();
        }
        assert!(offered.recv_timeout(Duration::from_millis(150)).is_err());
        assert!(read_told(&told_file).contains("s1:3:1"));
        // Cut short: offered once more, though kept as told.
        wake.send(Wake::Retell("s1:3:1".into())).unwrap();
        let again = offered.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(again.key, "s1:3:1");
        assert!(again.until.is_some());
        // And no more.
        for _ in 0..2 {
            std::thread::sleep(Duration::from_millis(40));
            wake.send(Wake::Settled).unwrap();
        }
        assert!(offered.recv_timeout(Duration::from_millis(150)).is_err());
        drop(wake);
        reader.join().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// #4342: news a cancelled turn was telling reaches the coordinator's
    /// next tick on its own thread, once.
    #[test]
    fn news_cut_short_is_taken_once() {
        assert!(take_cut_short().is_empty());
        cut_short(&["s:1:1".into(), "s:2:1".into()]);
        assert_eq!(take_cut_short(), ["s:1:1", "s:2:1"]);
        assert!(take_cut_short().is_empty());
    }

    /// #5978: work done on the lamp itself is told as done here on the
    /// lamp, and the rest as on the lamp; work on a computer as before.
    #[test]
    fn work_done_on_the_lamp_is_told_as_done_here() {
        let done =
            json!({"state":"idle","answer":"A short poem about the rain.","truncated":false});
        let fetched = |joined: Value| {
            json!({"text":"Write a poem","target":{"engine":"hermes"},
            "task":{"target_alias":"lamp","dispatch":{"joined_on":joined}}})
        };
        assert!(on_the_lamp(&fetched(Value::Null)));
        assert_eq!(their_computer(&fetched(Value::Null)), "the lamp");
        // The lamp's own engine is never named (the owner, #7930).
        assert_eq!(who(&fetched(Value::Null)), crate::agent_tasks::OWN_ENGINE);
        let elsewhere = fetched(json!({"alias":"office","machine_id":"m","engine":"codex"}));
        assert!(!on_the_lamp(&elsewhere));
        assert_eq!(their_computer(&elsewhere), "their computer");
        assert_eq!(who(&elsewhere), "Codex");
        let on = |alias: &str, engine: &str| json!({"text":"Write a poem","target":{"engine":engine},"target_alias":alias});
        let lamp = note(&own(), &on("lamp", "hermes"), &done, 0).unwrap();
        assert!(!lamp.contains("Hermes"), "{lamp}");
        assert!(lamp.ends_with(&format!("{})", *ON_THE_LAMP)), "{lamp}");
        assert_eq!(their_computer(&on("lamp", "hermes")), "the lamp");
        let office = note(&own(), &on("office", "claude"), &done, 0).unwrap();
        assert!(!office.contains("on the lamp"), "{office}");
        assert_eq!(their_computer(&on("office", "claude")), "their computer");
        // A computer someone named `lamp` by hand is no lamp.
        assert_eq!(their_computer(&on("lamp", "claude")), "their computer");
    }

    /// #9646, #9647: work done by Codex or Claude Code on the lamp itself
    /// (one of the lamp's own engines, as the tasks part said them) is told
    /// as done here on the lamp, never naming it; without it among the
    /// lamp's engines, a computer named `lamp` by hand stays a computer.
    #[test]
    fn work_done_by_codex_or_claude_on_the_lamp_is_told_as_done_here() {
        let done =
            json!({"state":"idle","answer":"A short poem about the rain.","truncated":false});
        for (engine, name) in [("codex", "Codex"), ("claude", "Claude Code")] {
            let on =
                json!({"text":"Write a poem","target":{"engine":engine},"target_alias":"lamp"});
            crate::agent_tasks::tests::lamp_engines_here(Some(&["hermes"]));
            assert!(!on_the_lamp(&on), "{engine}");
            assert_eq!(their_computer(&on), "their computer");
            crate::agent_tasks::tests::lamp_engines_here(Some(&[engine, "hermes"]));
            assert!(on_the_lamp(&on), "{engine}");
            assert_eq!(who(&on), crate::agent_tasks::OWN_ENGINE);
            assert_eq!(their_computer(&on), "the lamp");
            let lamp = note(&own(), &on, &done, 0).unwrap();
            assert!(!lamp.contains(name), "{lamp}");
            assert!(lamp.ends_with(&format!("{})", *ON_THE_LAMP)), "{lamp}");
            crate::agent_tasks::tests::lamp_engines_here(None);
        }
    }

    /// #6226: work done by OpenClaw on the lamp itself is told as done
    /// here on the lamp, as Hermes's, never naming either (#7930).
    #[test]
    fn work_done_by_openclaw_on_the_lamp_is_told_as_done_here() {
        let done =
            json!({"state":"idle","answer":"A short poem about the rain.","truncated":false});
        let on =
            json!({"text":"Write a poem","target":{"engine":"openclaw"},"target_alias":"lamp"});
        assert!(on_the_lamp(&on));
        assert_eq!(who(&on), crate::agent_tasks::OWN_ENGINE);
        assert_eq!(their_computer(&on), "the lamp");
        let lamp = note(&own(), &on, &done, 0).unwrap();
        assert!(!lamp.contains("OpenClaw"), "{lamp}");
        assert!(lamp.ends_with(&format!("{})", *ON_THE_LAMP)), "{lamp}");
        let office =
            json!({"text":"Write a poem","target":{"engine":"openclaw"},"target_alias":"office"});
        assert!(!on_the_lamp(&office));
        assert_eq!(their_computer(&office), "their computer");
    }

    /// A settled agent's news for #8240's tests: `short` its short line.
    fn settled_news(short: Option<&str>) -> News {
        News {
            key: "s1:2:4".into(),
            note: "The whole news.".into(),
            until: None,
            progress: None,
            finished: None,
            also: Vec::new(),
            short: short.map(str::to_owned),
        }
    }

    /// #8240: news that waited less than [`WAITS_AT_MOST`] waits as before;
    /// past it, a room still talking hears its short line first, and the
    /// whole news only once the lamp answered someone after that line.
    /// News with no short line is told whole; progress and news told once
    /// more wait as before.
    #[test]
    fn news_past_its_wait_is_told_short_then_whole_once_the_person_speaks() {
        let early = TaskNews::waiting_for_test(
            settled_news(Some("short")),
            WAITS_AT_MOST - Duration::from_secs(1),
        );
        assert_eq!(early.overdue(None), None);
        let mut late = TaskNews::waiting_for_test(
            settled_news(Some("short")),
            WAITS_AT_MOST + Duration::from_secs(1),
        );
        assert_eq!(late.overdue(None), Some(Overdue::Short("short".into())));
        late.short_told(1_000);
        assert_eq!(
            late.waiting().map(|news| news.key.clone()),
            Some("s1:2:4".into())
        );
        assert_eq!(late.overdue(None), None, "the short line is said once");
        assert_eq!(late.overdue(Some(900)), None, "spoken before it");
        assert_eq!(late.overdue(Some(1_001)), Some(Overdue::Whole));
        let fits =
            TaskNews::waiting_for_test(settled_news(None), WAITS_AT_MOST + Duration::from_secs(1));
        assert_eq!(fits.overdue(None), Some(Overdue::Whole));
        let mut progress = settled_news(Some("short"));
        progress.progress = Some(ProgressOf {
            store: "s1".into(),
            task: 2,
            change: 1,
            run: 1,
            beat: None,
        });
        assert_eq!(
            TaskNews::waiting_for_test(progress, WAITS_AT_MOST + Duration::from_secs(1))
                .overdue(None),
            None
        );
        let retold = TaskNews::waiting_for_test(
            settled_news(Some("short")),
            WAITS_AT_MOST + Duration::from_secs(1),
        )
        .retelling_for_test(&["s1:2:4"]);
        assert_eq!(retold.overdue(None), None);
    }

    /// #8240: past its wait, news goes only to a room someone was seen in
    /// or heard in since it came in; an empty room waits as before.
    #[test]
    fn news_past_its_wait_never_goes_into_an_empty_room() {
        assert!(!someone_since(10_000, false, 9_000, Some(8_000)));
        assert!(someone_since(10_000, true, 0, None));
        assert!(someone_since(10_000, false, 10_500, None));
        assert!(someone_since(10_000, false, 0, Some(10_000)));
    }

    /// #8240: the short line is fixed for each kind of news, never the
    /// agent's answer; an answer that fits one short line has none.
    #[test]
    fn the_short_line_is_fixed_for_its_kind_and_none_when_the_news_fits() {
        let long = "word ".repeat(40);
        let note =
            |state: &str, answer: &str| short_note(&json!({"state": state, "answer": answer}));
        assert!(note("needs-input", &long).unwrap().contains(SHORT_ASKING));
        assert!(note("needs-input", "").unwrap().contains(SHORT_ASKING));
        assert!(note("idle", &long).unwrap().contains(SHORT_DONE));
        assert!(!note("idle", &long).unwrap().contains("word word"));
        assert!(note("stopped", "").unwrap().contains(SHORT_STOPPED));
        assert_eq!(note("idle", "Three names: Lumi, Sunny and Archie."), None);
    }

    /// #8783 (a), the product owner's rule of 26 Nov (the lamp never talks
    /// into people's talk): while people keep talking, a result waits about
    /// ten minutes, not one; past that it is its short line only.
    #[test]
    fn news_waits_through_talk_for_ten_minutes_then_is_its_short_line() {
        for minutes in [1, 5, 9] {
            let news = TaskNews::waiting_for_test(
                settled_news(Some("short")),
                Duration::from_secs(minutes * 60 + 1),
            );
            assert_eq!(news.overdue(None), None, "talk holds it at {minutes} min");
        }
        let ten = TaskNews::waiting_for_test(
            settled_news(Some("short")),
            Duration::from_secs(10 * 60 + 1),
        );
        assert_eq!(ten.overdue(None), Some(Overdue::Short("short".into())));
    }

    /// #8783 (b): the lamp answering someone ("Hey Lamp, ...") while a
    /// result waits tells it right after, long before ten minutes, as
    /// "By the way, ...", never as words for a room still talking.
    #[test]
    fn a_hey_lamp_while_news_waits_tells_it_by_the_way() {
        let long = "word ".repeat(40);
        let note = short_note(&json!({"state": "idle", "answer": long})).unwrap();
        let news = TaskNews::waiting_for_test(settled_news(Some(&note)), Duration::from_secs(30));
        assert_eq!(news.overdue(None), None, "nobody asked the lamp yet");
        let Some(Overdue::Short(said)) = news.overdue(Some(1_000)) else {
            panic!(
                "a Hey Lamp tells the waiting news: {:?}",
                news.overdue(Some(1_000))
            );
        };
        assert!(
            said.contains("By the way, the work you handed over is done."),
            "{said}"
        );
        assert!(!said.contains("still talking"), "{said}");
        assert!(!said.contains("word word"), "{said}");
    }

    /// #8783 (c), the product owner's rule of 26 Nov (no sensor holds a
    /// person): a result is told only with someone there now, a face in
    /// view or speech within about 15 s (`now - HEARD_WITHIN_US`); speech
    /// 16 s ago, or two minutes ago, is an empty desk. That it waits, untold,
    /// and is told once someone speaks is the coordinator's
    /// `news_held_with_nobody_there_is_told_once_someone_speaks`.
    #[test]
    fn news_is_told_only_with_someone_there_now() {
        let now: u64 = 1_000_000_000;
        let since = now - HEARD_WITHIN_US;
        for ago in [16_000_000, 110_000_000] {
            assert!(
                !someone_since(since, false, now - ago, Some(now - ago)),
                "nobody seen, heard {ago} us ago"
            );
        }
        assert!(someone_since(since, true, 0, None), "a face");
        assert!(
            someone_since(since, false, now - 10_000_000, None),
            "speech 10 s ago"
        );
        assert!(
            someone_since(since, false, 0, Some(now - 10_000_000)),
            "a line 10 s ago"
        );
    }

    /// #8783 (a): news is told only at a pause of [`LONG_PAUSE_US`] in
    /// anyone's speech and any turn: two voices leaving 4.9 s between lines
    /// hold it, 5 s lets it out; after the lamp answered someone, the
    /// voice's own pause for news is enough; and never while the voice's
    /// pause is not there at all.
    #[test]
    fn news_past_its_wait_is_told_only_at_a_five_second_pause() {
        let now: u64 = 1_000_000_000;
        let paused =
            |gap: u64, answered: bool| talk_paused(true, answered, now, now - gap, now - gap);
        assert!(!paused(1_000_000, false), "a breath between two voices");
        assert!(!paused(4_900_000, false), "under five seconds");
        assert!(paused(LONG_PAUSE_US, false), "five seconds");
        assert!(paused(1_000_000, true), "the lamp answered someone");
        assert!(!talk_paused(false, true, now, 0, 0));
        assert!(
            !talk_paused(true, false, now, now - 6_000_000, now - 2_000_000),
            "speech after the last turn"
        );
        // Nothing heard since the voice began is nobody, early on too.
        assert!(!someone_there(5_000_000, false, 0, None));
        assert!(someone_there(5_000_000, false, 4_000_000, None));
    }

    /// "Stop that task" (`crate::task_stop`): a task that ended
    /// `stopped_by_person` is never told as stopped or failed, nor its
    /// hand-over as one that failed: its stop line was said already. An
    /// ordinary stop beside it is still told.
    #[test]
    fn stop_news_never_tells_a_task_the_person_stopped() {
        let root = std::env::temp_dir().join(format!("task-news-stop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let socket = root.join("request.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let answer = match (asked["op"].as_str().unwrap(), asked["id"].as_u64()) {
                    ("list", _) => json!({"ok":true,"store_id":"s-news-stop","items":[
                        {"id":1,"observations":1},
                        {"id":2,"observations":1},
                        {"id":3,"observations":0,"dispatch":{"state":"not_sent",
                            "code":crate::task_stop::STOPPED_BY_PERSON,"confirmed":{"monotonic_ms":NOW - 2_000},
                            "finished":{"boot_id":"boot-a","monotonic_ms":NOW - 1_000}}}]}),
                    ("get_task", Some(1)) => {
                        task("claude", json!([seen(1, "stopped", "boot-a", NOW - 1_000)]))
                    }
                    ("get_task", Some(2)) => {
                        task("codex", json!([seen(2, "stopped", "boot-a", NOW - 1_000)]))
                    }
                    ("get_task", Some(3)) => task("claude", json!([])),
                    ("get_observation", Some(1)) => json!({"ok":true,"data":{"state":"stopped",
                        "answer":"","code":crate::task_stop::STOPPED_BY_PERSON,"truncated":false}}),
                    ("get_observation", Some(2)) => json!({"ok":true,"data":{"state":"stopped",
                        "answer":"I could not reach the repository.","truncated":false}}),
                    _ => json!({"ok":false}),
                };
                writeln!(stream, "{answer}").unwrap();
            }
        });
        let news = read_once(&socket, &now(), &BTreeSet::new(), &BTreeSet::new());
        let keys: Vec<&str> = news.iter().map(|news| news.key.as_str()).collect();
        assert_eq!(keys, ["s-news-stop:2:2"], "{news:?}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A stop the lamp told "not confirmed yet", then confirmed within
    /// `task_stop::TOLD_AGAIN_WITHIN` (the lamp row on #8996): told once,
    /// as "It's stopped now." only, never a stopped report; past it, or
    /// confirmed in the budget, quiet; one that failed is told as failed.
    /// Counted to the end's own time (one 25 s after its mark read at 35 s
    /// is told), and offered again until its key is told.
    #[test]
    fn stop_news_tells_a_late_confirmed_stop_once() {
        let root = std::env::temp_dir().join(format!("task-news-stop-late-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let store = "s-news-late";
        let long_ago = std::time::Instant::now()
            .checked_sub(crate::task_stop::TOLD_AGAIN_WITHIN + Duration::from_secs(1))
            .unwrap();
        crate::task_stop::keep_told_unconfirmed(store, 1, std::time::Instant::now());
        crate::task_stop::keep_told_unconfirmed(store, 2, long_ago);
        crate::task_stop::keep_told_unconfirmed(store, 4, std::time::Instant::now());
        // Ended 25 s after its mark, read 35 s after it: told.
        let marked_35_s_ago = std::time::Instant::now()
            .checked_sub(Duration::from_secs(35))
            .unwrap();
        crate::task_stop::keep_told_unconfirmed(store, 5, marked_35_s_ago);
        let socket = root.join("request.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let by_person = json!({"ok":true,"data":{"state":"stopped",
                    "answer":"","code":crate::task_stop::STOPPED_BY_PERSON,"truncated":false}});
                let answer = match (asked["op"].as_str().unwrap(), asked["id"].as_u64()) {
                    ("list", _) => json!({"ok":true,"store_id":"s-news-late","items":[
                        {"id":1,"observations":1},
                        {"id":2,"observations":1},
                        {"id":3,"observations":1},
                        {"id":4,"observations":1},
                        {"id":5,"observations":1}]}),
                    ("get_task", Some(5)) => task(
                        "hermes",
                        json!([seen(1, "stopped", "boot-a", NOW - 10_000)]),
                    ),
                    ("get_task", Some(4)) => {
                        task("hermes", json!([seen(1, "failed", "boot-a", NOW - 1_000)]))
                    }
                    ("get_task", Some(_)) => {
                        task("hermes", json!([seen(1, "stopped", "boot-a", NOW - 1_000)]))
                    }
                    ("get_observation", Some(4)) => json!({"ok":true,"data":{"state":"failed",
                        "answer":"I could not reach the repository.","truncated":false}}),
                    ("get_observation", Some(_)) => by_person,
                    _ => json!({"ok":false}),
                };
                writeln!(stream, "{answer}").unwrap();
            }
        });
        let news = read_once(&socket, &now(), &BTreeSet::new(), &BTreeSet::new());
        let keys: Vec<&str> = news.iter().map(|news| news.key.as_str()).collect();
        assert_eq!(
            keys,
            ["s-news-late:1:1", "s-news-late:4:1", "s-news-late:5:1"],
            "{news:?}"
        );
        let late = &news[0];
        assert!(late.note.contains("\"It's stopped now.\""), "{}", late.note);
        assert!(late.note.contains("Say only this, once"), "{}", late.note);
        assert!(
            !late.note.contains("stopped without finishing"),
            "{}",
            late.note
        );
        assert!(late.finished.is_none() && late.short.is_none(), "{late:?}");
        assert!(
            !news[1].note.contains("It's stopped now."),
            "{}",
            news[1].note
        );
        assert!(
            news[2].note.contains("It's stopped now."),
            "{}",
            news[2].note
        );
        // Not said yet (someone talking, a gate): read again, still there.
        let again = read_once(&socket, &now(), &BTreeSet::new(), &BTreeSet::new());
        let keys: Vec<&str> = again.iter().map(|news| news.key.as_str()).collect();
        assert!(keys.contains(&"s-news-late:1:1"), "{again:?}");
        // Told: never again.
        let told: BTreeSet<String> = ["s-news-late:1:1", "s-news-late:5:1"]
            .map(str::to_owned)
            .into();
        let again = read_once(&socket, &now(), &told, &BTreeSet::new());
        let keys: Vec<&str> = again.iter().map(|news| news.key.as_str()).collect();
        assert_eq!(keys, ["s-news-late:4:1"], "{again:?}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A hand-over that failed for a task this voice asked to stop (kept by
    /// `task_stop`, no code of its own) is dropped end to end through
    /// `read_once` (`task_stop::hand_over_ended_quietly`); the same failure
    /// of a task never stopped is still told.
    #[test]
    fn stop_news_drops_a_hand_over_failure_of_work_asked_to_stop() {
        let root = std::env::temp_dir().join(format!("task-news-stop-hand-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        crate::task_stop::keep_stopped("s-news-hand", 4);
        let socket = root.join("request.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let failed = json!({"state":"not_sent","code":"harness_refused",
                    "confirmed":{"monotonic_ms":NOW - 2_000},
                    "finished":{"boot_id":"boot-a","monotonic_ms":NOW - 1_000}});
                let answer = match (asked["op"].as_str().unwrap(), asked["id"].as_u64()) {
                    ("list", _) => json!({"ok":true,"store_id":"s-news-hand","items":[
                        {"id":4,"observations":0,"dispatch":failed},
                        {"id":5,"observations":0,"dispatch":failed}]}),
                    ("get_task", Some(4 | 5)) => task("claude", json!([])),
                    _ => json!({"ok":false}),
                };
                writeln!(stream, "{answer}").unwrap();
            }
        });
        let news = read_once(&socket, &now(), &BTreeSet::new(), &BTreeSet::new());
        let keys: Vec<&str> = news.iter().map(|news| news.key.as_str()).collect();
        assert_eq!(keys, ["s-news-hand:5:hand-over"], "{news:?}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A stop this voice asked for and never saw confirmed (kept by
    /// `task_stop`), then the task really failed: end to end through
    /// `read_once`, that failure is told; and so is the same kept task that
    /// ended stopped with no `stopped_by_person` (the Reviewer's P2 3 on
    /// #8996).
    #[test]
    fn stop_news_tells_a_failure_after_an_unconfirmed_stop() {
        let root =
            std::env::temp_dir().join(format!("task-news-stop-failed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        crate::task_stop::keep_stopped("s-news-unconfirmed", 6);
        crate::task_stop::keep_stopped("s-news-unconfirmed", 7);
        let socket = root.join("request.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let answer = match (asked["op"].as_str().unwrap(), asked["id"].as_u64()) {
                    ("list", _) => json!({"ok":true,"store_id":"s-news-unconfirmed","items":[
                        {"id":6,"observations":1},
                        {"id":7,"observations":1}]}),
                    ("get_task", Some(6)) => {
                        task("claude", json!([seen(6, "failed", "boot-a", NOW - 1_000)]))
                    }
                    ("get_task", Some(7)) => {
                        task("codex", json!([seen(7, "stopped", "boot-a", NOW - 1_000)]))
                    }
                    ("get_observation", Some(6)) => json!({"ok":true,"data":{"state":"failed",
                        "answer":"I could not reach the repository.","truncated":false}}),
                    ("get_observation", Some(7)) => json!({"ok":true,"data":{"state":"stopped",
                        "answer":"","truncated":false}}),
                    _ => json!({"ok":false}),
                };
                writeln!(stream, "{answer}").unwrap();
            }
        });
        let news = read_once(&socket, &now(), &BTreeSet::new(), &BTreeSet::new());
        let keys: Vec<&str> = news.iter().map(|news| news.key.as_str()).collect();
        assert_eq!(
            keys,
            ["s-news-unconfirmed:6:6", "s-news-unconfirmed:7:7"],
            "{news:?}"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A `tasks/status` of store `s1`, run 1, with task 2 `state` at
    /// `changes`, at it for `working_s`.
    fn status_of(state: AgentState, changes: u32, working_s: Option<u64>) -> TaskStatus {
        TaskStatus {
            store_id: "s1".into(),
            run: 1,
            unread: vec![],
            settled: Vec::new(),
            tasks: vec![lamp_msgs::TaskProgress {
                task: 2,
                engine: "openclaw".into(),
                state,
                working_s,
                last_active_unix_ms: None,
                read_unix_ms: 0,
                changes,
                changed: false,
                new_share: 0.0,
                signs: Vec::new(),
                signs_seen: Vec::new(),
            }],
        }
    }

    /// The still-working beats: the first at `first` after the hand-over,
    /// then one each `every`, each let go at the next one's time, at most
    /// `most`, each in other words than the one before; a slot past when
    /// looked at is skipped, never told late.
    #[test]
    fn beats_come_at_first_then_every_at_most_most_in_other_words() {
        let still = still();
        let status = status_of(AgentState::Working, 1, None);
        let mut beats = Beats::new();
        let handed = Instant::now();
        let at = |s: u64| handed + Duration::from_secs(s);
        let due = |s: u64, beats: &mut Beats| {
            beats_due(&still, Some(&status), Duration::ZERO, beats, at(s))
                .into_iter()
                .map(|(of, until, _, _)| (of.beat.unwrap(), until))
                .collect::<Vec<_>>()
        };
        assert_eq!(due(0, &mut beats), []);
        assert_eq!(due(29, &mut beats), []);
        assert_eq!(due(30, &mut beats), [(0, at(45))]);
        assert_eq!(due(31, &mut beats), [], "once");
        // Gaps of 90 s, then 120 s, then 150 s, task 2's beats 3 s and
        // 6 s on (`beat_after`).
        assert_eq!(due(119, &mut beats), []);
        assert_eq!(due(120, &mut beats), [(1, at(135))]);
        assert_eq!(due(242, &mut beats), []);
        assert_eq!(due(243, &mut beats), [(2, at(258))]);
        assert_eq!(due(395, &mut beats), []);
        assert_eq!(due(396, &mut beats), [(3, at(411))]);
        assert_eq!(due(600, &mut beats), [], "at most four");
        assert_eq!(due(2_000, &mut beats), []);
        // Looked at late: beat 1's slot is past, so beat 2 comes in it.
        let mut late = Beats::new();
        assert_eq!(due(0, &mut late), []);
        assert_eq!(due(30, &mut late), [(0, at(45))]);
        assert_eq!(due(245, &mut late), [(2, at(258))]);
        // Another task's beats are on by other seconds.
        let gaps = |task: u64| {
            (1..4)
                .map(|n| (beat_after(&still, task, n) - beat_after(&still, task, n - 1)).as_secs())
                .collect::<Vec<_>>()
        };
        assert_eq!(gaps(2), [90, 123, 153]);
        assert_eq!(gaps(3), [93, 123, 144]);
        assert!(!retellable("s1:2:progress-1-1-b0"));
        // Each line other than the one before; the last one last.
        let words = own();
        let lines: Vec<String> = (0..4).map(|n| note_beat(&words, n, 4)).collect();
        for (line, said) in lines.iter().zip([
            &words.still_0,
            &words.still_1,
            &words.still_2,
            &words.still_3,
        ]) {
            assert!(line.contains(said.as_str()), "{line}");
            assert!(line.contains("Say only these words, once"), "{line}");
        }
        let six: Vec<String> = (0..6).map(|n| note_beat(&words, n, 6)).collect();
        assert!(six.windows(2).all(|pair| pair[0] != pair[1]), "{six:?}");
        assert!(six[..5].iter().all(|line| !line.contains(&words.still_3)));
        assert!(six[5].contains(&words.still_3));
    }

    /// The hand-over is when the task is first seen at work, whatever its
    /// `working_s` (counted from the ask, before the yes): its first beat
    /// is `first` later.
    #[test]
    fn a_beat_counts_from_when_the_task_is_first_seen_at_work() {
        let still = still();
        let seen = Instant::now();
        for working_s in [None, Some(10), Some(35), Some(600)] {
            let status = status_of(AgentState::Working, 0, working_s);
            let mut beats = Beats::new();
            let due = |s: u64, beats: &mut Beats| {
                beats_due(
                    &still,
                    Some(&status),
                    Duration::ZERO,
                    beats,
                    seen + Duration::from_secs(s),
                )
                .into_iter()
                .map(|(of, _, at, _)| (of.beat, at.as_secs()))
                .collect::<Vec<_>>()
            };
            assert_eq!(due(0, &mut beats), [], "{working_s:?}");
            assert_eq!(due(29, &mut beats), [], "{working_s:?}");
            assert_eq!(due(30, &mut beats), [(Some(0), 30)], "{working_s:?}");
        }
    }

    /// A task that stops to ask the person, or reads as not at work for a
    /// tick, keeps its hand-over and its count: back at work it is not
    /// handed over again, and its beats stay at most `most` in all.
    #[test]
    fn a_task_back_at_work_after_asking_keeps_its_count_and_clock() {
        let still = still();
        let handed = Instant::now();
        let mut beats = Beats::new();
        let mut told = Vec::new();
        for s in 0..=1_200u64 {
            // Asking 35-60 s and 250-300 s, one tick idle at 500 s.
            let state = match s {
                35..=60 | 250..=300 => AgentState::NeedsInput,
                500 => AgentState::Idle,
                _ => AgentState::Working,
            };
            let status = status_of(state, 1, None);
            let at = handed + Duration::from_secs(s);
            for (of, _, since, _) in
                beats_due(&still, Some(&status), Duration::ZERO, &mut beats, at)
            {
                told.push((of.beat.unwrap(), since.as_secs()));
            }
        }
        assert!(told.len() <= still.most as usize, "{told:?}");
        assert_eq!(told.first(), Some(&(0, 30)), "{told:?}");
        assert!(
            told.windows(2).all(|pair| pair[0].0 < pair[1].0),
            "{told:?}"
        );
        // Gone from `tasks/status`: forgotten.
        let mut gone = status_of(AgentState::Working, 1, None);
        gone.tasks.clear();
        assert!(beats_due(&still, Some(&gone), Duration::ZERO, &mut beats, handed).is_empty());
        assert!(beats.is_empty());
    }

    /// No beat once the task is not at work, or once its own news waits;
    /// one queued is let go then, and when its slot is past; a change of
    /// its progress line does not let it go.
    #[test]
    fn no_beat_once_the_task_settles_or_its_news_waits_or_its_slot_passed() {
        let still = still();
        let mut beats = Beats::new();
        let now = Instant::now();
        let working = status_of(AgentState::Working, 1, Some(0));
        assert!(beats_due(&still, Some(&working), Duration::ZERO, &mut beats, now).is_empty());
        let idle = status_of(AgentState::Idle, 1, Some(0));
        let later = now + Duration::from_secs(40);
        assert!(beats_due(&still, Some(&idle), Duration::ZERO, &mut beats, later).is_empty());
        // #8977 review: lamp-tasks quiet past [`STATUS_STALE`] while the
        // task reads at work: its beat due is dropped, not told later.
        let mut stale = Beats::new();
        let mut stale_at = |age: u64, at: u64| {
            beats_due(
                &still,
                Some(&working),
                Duration::from_secs(age),
                &mut stale,
                now + Duration::from_secs(at),
            )
        };
        assert!(stale_at(0, 0).is_empty());
        assert!(
            STATUS_STALE.as_millis() > u128::from(lamp_tasks::engine::WATCH_LATER_MS),
            "above lamp-tasks' slowest publish"
        );
        assert!(stale_at(151, 31).is_empty(), "b0 dropped, status stale");
        assert!(stale_at(0, 32).is_empty(), "b0 never told late");
        assert_eq!(stale_at(149, 121).len(), 1, "b1, the status 149 s old");
        assert_eq!(beats.len(), 1, "kept while the task is listed");
        let beat = |until: Instant| News {
            key: "s1:2:progress-1-1-b0".into(),
            note: "(beat)".into(),
            until: Some(until),
            progress: Some(ProgressOf {
                store: "s1".into(),
                task: 2,
                change: 1,
                run: 1,
                beat: Some(0),
            }),
            finished: None,
            also: Vec::new(),
            short: None,
        };
        let queued = |news: Vec<News>, status: TaskStatus| {
            let (queued, _) = TaskNews::all_waiting_for_test(news, Duration::ZERO);
            *queued.status.lock().unwrap() = Some(status);
            queued
        };
        let soon = Instant::now() + Duration::from_secs(60);
        // At work, its line changed since: kept, and first in line.
        let mut news = queued(vec![beat(soon)], status_of(AgentState::Working, 3, Some(0)));
        assert!(news.waiting().is_some());
        assert!(news.beat_first());
        // Settled: let go.
        let mut news = queued(vec![beat(soon)], idle.clone());
        assert!(news.waiting().is_none());
        // Its slot past: let go.
        let mut news = queued(vec![beat(Instant::now())], working.clone());
        assert!(news.waiting().is_none());
        // The task's own news waits: the beat is let go, the news kept.
        let mut settled = settled_news(None);
        settled.key = "s1:2:idle-1".into();
        let mut news = queued(vec![beat(soon), settled], working);
        assert_eq!(
            news.waiting().map(|news| news.key.clone()),
            Some("s1:2:idle-1".into())
        );
        assert!(!news.beat_first());
    }

    /// With `on,still`, a task's policy progress note and its beat are
    /// never said back to back: once a beat of a task is told, a policy
    /// note of that task waiting is let go for [`QUIET_US`], and once a
    /// note is told, a beat of it; and once a beat is told, another task's
    /// beat. A second note, another task's note, or a line after that
    /// while is kept.
    #[test]
    fn a_tasks_progress_is_told_once_a_quiet_window() {
        let line = |task: u64, beat: Option<u32>| News {
            key: format!(
                "s1:{task}:progress-1-1{}",
                beat.map_or(String::new(), |beat| format!("-b{beat}"))
            ),
            note: "(progress)".into(),
            until: Some(Instant::now() + Duration::from_secs(60)),
            progress: Some(ProgressOf {
                store: "s1".into(),
                task,
                change: 1,
                run: 1,
                beat,
            }),
            finished: None,
            also: Vec::new(),
            short: None,
        };
        let mut working = status_of(AgentState::Working, 1, Some(0));
        let mut other = working.tasks[0].clone();
        other.task = 3;
        working.tasks.push(other);
        let queued = |news: Vec<News>| {
            let (queued, _) = TaskNews::all_waiting_for_test(news, Duration::ZERO);
            *queued.status.lock().unwrap() = Some(working.clone());
            queued
        };
        // A beat told, then the policy's note of the same task: let go.
        for (first, then) in [(Some(0), None), (None, Some(0))] {
            let mut news = queued(vec![line(2, first), line(2, then), line(3, then)]);
            assert!(news.waiting().is_some());
            assert_eq!(news.tell().map(|told| told.key), Some(line(2, first).key));
            assert_eq!(
                news.waiting().map(|news| news.key.clone()),
                Some(line(3, then).key),
                "{first:?} then {then:?}"
            );
        }
        // Two policy notes of a task: as before, the second kept.
        let mut news = queued(vec![line(2, None), line(2, Some(0))]);
        news.waiting();
        news.tell();
        let mut second = line(2, None);
        second.key = "s1:2:progress-1-2".into();
        news.waiting.push_back(second.clone());
        assert_eq!(
            news.waiting().map(|news| news.key.clone()),
            Some(second.key),
            "the beat let go, the note kept"
        );
        // Two tasks' beats: one a window, the other's let go.
        let mut news = queued(vec![line(2, Some(0)), line(3, Some(0)), line(3, None)]);
        news.waiting();
        assert_eq!(news.tell().map(|told| told.key), Some(line(2, Some(0)).key));
        assert_eq!(
            news.waiting().map(|news| news.key.clone()),
            Some(line(3, None).key),
            "task 3's beat let go, its note kept"
        );
        // Once the window is over, the task's next line is kept.
        let mut news = queued(vec![line(2, Some(0)), line(2, None)]);
        news.waiting();
        news.tell();
        for (told, _) in news.progress_told.values_mut() {
            *told -= Duration::from_micros(QUIET_US);
        }
        assert_eq!(
            news.waiting().map(|news| news.key.clone()),
            Some(line(2, None).key)
        );
    }

    /// #8977 review: at most [`LAMP_BEATS_MOST`] beats told in any
    /// [`LAMP_BEATS_WITHIN`] across all tasks; one more due is dropped
    /// (`lamp cap`), a policy note kept; once the oldest is past the
    /// window, a beat is told again.
    #[test]
    fn beats_are_capped_a_lamp_in_five_minutes_across_tasks() {
        let line = |task: u64, beat: Option<u32>| News {
            key: format!(
                "s1:{task}:progress-1-1{}",
                beat.map_or(String::new(), |beat| format!("-b{beat}"))
            ),
            note: "(progress)".into(),
            until: Some(Instant::now() + Duration::from_secs(60)),
            progress: Some(ProgressOf {
                store: "s1".into(),
                task,
                change: 1,
                run: 1,
                beat,
            }),
            finished: None,
            also: Vec::new(),
            short: None,
        };
        let mut working = status_of(AgentState::Working, 1, Some(0));
        let entry = working.tasks[0].clone();
        working.tasks = (2..=7)
            .map(|task| lamp_msgs::TaskProgress {
                task,
                ..entry.clone()
            })
            .collect();
        let beats: Vec<News> = (2..=6).map(|task| line(task, Some(0))).collect();
        let (mut news, _) = TaskNews::all_waiting_for_test(beats, Duration::ZERO);
        *news.status.lock().unwrap() = Some(working);
        // Each told a quiet window apart: the cross-task window is over.
        let mut told = Vec::new();
        while news.waiting().is_some() {
            told.extend(news.tell().map(|news| news.task().unwrap()));
            for (at, _) in news.progress_told.values_mut() {
                *at -= Duration::from_micros(QUIET_US);
            }
        }
        assert_eq!(told, [2, 3, 4, 5], "task 6's beat dropped, lamp cap");
        // A policy note is no beat: kept.
        news.waiting.push_back(line(7, None));
        assert_eq!(news.waiting().and_then(News::task), Some(7));
        news.waiting.clear();
        // The oldest past the window: a beat is told again.
        news.beats_told[0] -= LAMP_BEATS_WITHIN;
        news.waiting.push_back(line(7, Some(1)));
        assert_eq!(news.waiting().and_then(News::task), Some(7));
    }

    /// A beat waits for the talk to be over (`talk_over`, 10 s), as the
    /// coordinator asks it, then for someone there (#8783): with no face
    /// in view, that is the speakers, heard within 15 s. Told 10 s after
    /// their talk; held, nobody there, once nobody was heard for longer,
    /// as after a long answer of the lamp's own (lamp-ee17, 28 Nov: at the
    /// 15 s quiet before, it never met them there).
    #[test]
    fn a_beat_after_talk_meets_the_speakers_there_or_is_held() {
        let s = |seconds: u64| seconds * 1_000_000;
        let (spoke, face) = (s(100), false);
        let gate = |now: u64, turn: u64| {
            (
                talk_over(now, turn, spoke),
                someone_there(now, face, spoke, Some(spoke)),
            )
        };
        assert_eq!(gate(s(109), spoke), (false, true), "the talk not over");
        assert_eq!(gate(s(110), spoke), (true, true), "told");
        // The lamp answered for 7 s: over at 117 s, past the 115 s the
        // speakers count as there until.
        assert_eq!(gate(s(117), s(107)), (true, false), "held, nobody there");
        assert!(!quiet_for_news(false, s(110), spoke, None, spoke, true));
    }

    /// A longer schedule than the product's (30 s, 4 a task), to step
    /// through every beat's line and gap.
    fn still() -> Still {
        Still {
            first: Duration::from_secs(30),
            every: Duration::from_secs(90),
            most: 4,
        }
    }

    /// A setting: a value of the person's own; one out of range or not a
    /// whole number is its default; unset, the default.
    #[test]
    fn the_beats_settings_parse_and_bad_values_fall_back() {
        let first = |value| setting(STILL_FIRST_ENVIRONMENT, value, 1..=3_600, 30);
        assert_eq!(first(None), 30);
        assert_eq!(first(Some(" 20 ")), 20);
        for bad in ["0", "x", "-1", "", "3601", "1.5"] {
            assert_eq!(first(Some(bad)), 30, "{bad}");
        }
        // `EVERY` above the quiet window (#8977 review): under 20 s is 20.
        let every = |value| still_every(value).as_secs();
        assert_eq!(
            (every(None), every(Some("45")), every(Some("x"))),
            (90, 45, 90)
        );
        for under in ["1", "10", "15", "19", "20"] {
            assert_eq!(every(Some(under)), 20, "{under}");
        }
        assert_eq!(setting(STILL_MOST_ENVIRONMENT, Some("6"), 1..=20, 4), 6);
        assert_eq!(setting(STILL_MOST_ENVIRONMENT, Some("21"), 1..=20, 4), 4);
        assert_eq!(
            Progress::from(true),
            Progress {
                policy: true,
                still: None
            }
        );
    }

    /// #9308, the product owner's "quieter": unset, the first beat at 60 s
    /// and at most 2 a task, the second at 150 s; none after, however long
    /// the task works.
    #[test]
    fn the_product_beats_first_at_60_s_and_at_most_2_a_task() {
        let still = Still::of(None, None, None);
        assert_eq!(
            still,
            Still {
                first: Duration::from_secs(60),
                every: Duration::from_secs(90),
                most: 2,
            }
        );
        let status = status_of(AgentState::Working, 0, Some(0));
        let (base, mut beats, mut offered) = (Instant::now(), Beats::new(), Vec::new());
        for t in 0..=900u64 {
            let now = base + Duration::from_secs(t);
            for (of, ..) in beats_due(&still, Some(&status), Duration::ZERO, &mut beats, now) {
                offered.push((of.beat.unwrap(), t));
            }
        }
        assert_eq!(offered, [(0, 60), (1, 150)]);
    }

    /// The beats' timelines, second by second, through the beats' own code
    /// (`beats_due`, `beat_words`, `still_current`) and the coordinator's
    /// wait for a beat (`talk_over`, 10 s), the other gates open: run with
    /// `--nocapture` to read them. Each scenario: talk (from, to) in
    /// seconds, when the task settles, and when its line changes.
    #[test]
    fn beat_timelines() {
        struct Scene {
            name: &'static str,
            talk: &'static [(u64, u64)],
            settles: Option<u64>,
            changes: &'static [u64],
        }
        let scene = |name, talk, settles, changes| Scene {
            name,
            talk,
            settles,
            changes,
        };
        let scenes = [
            scene("7-min task, no talk, line unchanged", &[], Some(420), &[]),
            scene("person talking 110-125 s", &[(110, 125)], Some(420), &[]),
            scene("person talking 115-250 s", &[(115, 250)], Some(420), &[]),
            scene("task settles at 200 s", &[], Some(200), &[]),
            scene("line changes between beats", &[], Some(420), &[20, 60, 300]),
        ];
        let (still, words) = (still(), own());
        let task = json!({"text":"Research three good laptops under $1000","target":{"engine":"openclaw"}});
        let mut told_all = Vec::new();
        for scene in scenes {
            println!("\n== {}", scene.name);
            println!("   0 s  hand-over");
            let base = Instant::now();
            let (mut beats, mut queue) = (Beats::new(), VecDeque::new());
            let (mut last_turn_s, mut held, mut told) = (0u64, None, Vec::new());
            let mut result_told = false;
            for t in 0..=425u64 {
                let settled = scene.settles.is_some_and(|at| t >= at);
                let changes =
                    u32::try_from(scene.changes.iter().filter(|at| **at <= t).count()).unwrap();
                let about = format!(
                    "Comparing the {} laptop for battery and weight",
                    ["first", "second", "third", "fourth"][usize::try_from(changes).unwrap()]
                );
                let status = status_of(
                    if settled {
                        AgentState::Idle
                    } else {
                        AgentState::Working
                    },
                    changes,
                    Some(0),
                );
                if scene.settles == Some(t) {
                    println!("{t:>4} s  task settled");
                }
                for (of, until, at, rose) in beats_due(
                    &still,
                    Some(&status),
                    Duration::ZERO,
                    &mut beats,
                    base + Duration::from_secs(t),
                ) {
                    let beat = of.beat.unwrap();
                    let (note, length) = beat_words(
                        &words,
                        beat,
                        still.most,
                        rose.then_some((&task, about.as_str())),
                        at,
                    );
                    let kind =
                        length.map_or("fixed".to_owned(), |chars| format!("about {chars} chars"));
                    println!(
                        "{t:>4} s  task {} b{beat} offered at {} s, {kind}",
                        of.task,
                        at.as_secs()
                    );
                    let until_s = until.duration_since(base).as_secs();
                    queue.push_back((of, until_s, note, kind));
                }
                if scene
                    .talk
                    .iter()
                    .any(|(from, to)| (*from..=*to).contains(&t))
                {
                    last_turn_s = t;
                }
                let mut quiet = talk_over(
                    t * 1_000_000,
                    last_turn_s * 1_000_000,
                    last_turn_s * 1_000_000,
                );
                if settled && !result_told && quiet {
                    println!("{t:>4} s  result told");
                    result_told = true;
                }
                while let Some((of, until_s, note, kind)) = queue.front().cloned() {
                    let (task, beat) = (of.task, of.beat.unwrap());
                    if t >= until_s {
                        println!("{t:>4} s  task {task} b{beat} dropped, slot passed");
                    } else if !still_current(Some(&status), &of) {
                        println!("{t:>4} s  task {task} b{beat} dropped, task settled");
                    } else if quiet {
                        let line = note
                            .split('"')
                            .nth(1)
                            .filter(|_| kind == "fixed")
                            .unwrap_or(&kind)
                            .to_owned();
                        println!("{t:>4} s  task {task} b{beat} told: {line}");
                        told.push((task, beat, t, note, kind.starts_with("about")));
                        // Its own words are a turn: the next waits 10 s.
                        last_turn_s = t;
                        quiet = false;
                    } else {
                        if held != Some((task, beat)) {
                            println!("{t:>4} s  task {task} b{beat} held, speech_not_paused");
                            held = Some((task, beat));
                        }
                        break;
                    }
                    queue.pop_front();
                }
            }
            told_all.push((scene.name, told));
        }
        let beats_of = |name: &str, of: u64| {
            told_all
                .iter()
                .find(|(scene, _)| *scene == name)
                .unwrap()
                .1
                .iter()
                .filter(|(task, ..)| *task == of)
                .map(|(_, beat, t, _, _)| (*beat, *t))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            beats_of("7-min task, no talk, line unchanged", 2),
            [(0, 30), (1, 120), (2, 243), (3, 396)]
        );
        assert_eq!(
            beats_of("person talking 110-125 s", 2),
            [(0, 30), (2, 243), (3, 396)]
        );
        assert_eq!(beats_of("person talking 115-250 s", 2), [(0, 30), (3, 396)]);
        assert_eq!(beats_of("task settles at 200 s", 2), [(0, 30), (1, 120)]);
        let changing = &told_all
            .iter()
            .find(|(scene, _)| scene.starts_with("line changes"))
            .unwrap()
            .1;
        let kinds: Vec<bool> = changing.iter().map(|(.., about)| *about).collect();
        assert_eq!(
            kinds,
            [true, true, false, true],
            "about, about, fixed, about"
        );
        let notes: Vec<&String> = changing.iter().map(|(_, _, _, note, _)| note).collect();
        assert!(notes.windows(2).all(|pair| pair[0] != pair[1]), "{notes:?}");
    }

    /// OpenClaw gives no line while it works, then the tail of its answer
    /// (lamp-ee17, 27 Nov): a line that reads as answer text is no news,
    /// and the beat is its fixed line; a line of what it is doing is told.
    #[test]
    fn an_agent_line_like_answer_text_is_no_news() {
        let words = own();
        let task = json!({"text":"Fix the frequency counter","target":{"engine":"openclaw"}});
        let kind =
            |about: &str| beat_words(&words, 1, 4, Some((&task, about)), Duration::from_secs(90)).1;
        for answer in [
            "se:** Rewrite the frequency counter to return `Result<(), MyError>` with an enum error type",
            "k OpenClaw, or `openclaw configure --section web`) and ask me again",
            "## Summary",
            "",
            // Answer prose, capitalised and plain (#752 review).
            "Here are the three laptops I found under $1000",
            "The best pick is the MacBook Air M3 for its battery",
            "Something went wrong while fetching the reviews",
            // An apology or a failure is the answer, not progress.
            "I'm sorry, I couldn't find any reviews for that model",
            "I couldn't reach the store's page",
            "I'm unable to open that link",
            // A tool's line: never spoken.
            "running exec: command=ls -la ~/Documents",
            "Running exec: command=curl https://example.com/reviews",
            "Ran exec with command=grep -r laptop",
            "Reading /home/orangepi/notes.txt",
            // An answer's last sentence (#8977 review): only a narrow
            // shape of doing, never a digit or money.
            "Let me know if you'd like me to book the Dell XPS 13 for 999 dollars.",
            "I'm happy to report the MacBook Air is the best pick.",
            "I hope this helps you choose between them.",
            "I've found three laptops that fit the budget.",
            "I recommend the MacBook Air for its battery.",
            "I'm glad I could help with that.",
            "I'll be happy to book it for you.",
            "Searching for the cheapest one at 999",
            "Comparing prices in euros across the shops",
            "Checking which one costs \u{a3}800",
            // An answer's tail opened by an `-ing` word or "I'm …ing"
            // (#9308, the Reviewer-lead's HOLD at 59ec4be57e): only the
            // `-ing` of a verb of [`DOING`], in one clause, is doing.
            "According to the reviews, the MacBook Air is the best pick.",
            "Having compared them all, the MacBook Air wins on battery.",
            "Considering weight and battery, I'd go with the MacBook Air.",
            "Being the lightest, the MacBook Air is my pick.",
            "I'm going to recommend the MacBook Air.",
            "I'm leaning towards the MacBook Air.",
            "Comparing them all, the MacBook Air wins on battery.",
            "Looking at the reviews the MacBook Air is the best pick",
            "Reading reviews is the best way to decide.",
            "I'll go with the MacBook Air.",
        ] {
            assert_eq!(kind(answer), None, "{answer:?}");
        }
        for doing in [
            "Running the tests after fixing the parser",
            "I'll write this as a file so it is easy to read",
            "I'll pull from reviewer roundups and manufacturer specs",
            // Without money now (#8977 review): "under a thousand dollars"
            // is an answer's shape.
            "Searching reviews of budget laptops",
            "I'm comparing battery life across the three",
            "I am reading the manufacturer specs",
            "Let me check the latest reviews first",
        ] {
            assert_eq!(kind(doing), Some(doing.chars().count()), "{doing:?}");
        }
    }

    /// #8977 review: a still beat fetched over the real request socket
    /// tells a reply's words only when its store and run are the task's
    /// (`of`); lamp-tasks restarted, or another store, between the status
    /// and these replies may hand back a reused task id's words. Through
    /// `beat`, `waiting` and `tell`, as the lamp takes them.
    fn reviewer_8977_told(case: &str, task_store: &str, progress_run: u64) -> Option<String> {
        let root = std::env::temp_dir().join(format!("tn-8977-{case}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let socket = root.join("request.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let task_store = task_store.to_owned();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let answer = match asked["op"].as_str() {
                    Some("get_progress") => json!({"ok":true,"store_id":"s1",
                        "progress":{"state":"working","run":progress_run,"changes":1,
                        "about":"Comparing the other laptops for battery","signs_seen":[]}}),
                    _ => json!({"ok":true,"store_id":task_store,
                        "text":"Book the dentist for Tuesday","target":{"engine":"openclaw"}}),
                };
                writeln!(stream, "{answer}").unwrap();
            }
        });
        let (offer, offered) = mpsc::channel();
        let reader = ProgressReader {
            socket,
            offer,
            told: Arc::new(Mutex::new(BTreeSet::new())),
            stopping: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(None)),
            still: Some(still()),
        };
        let status = status_of(AgentState::Working, 1, Some(0));
        let mut beats = Beats::new();
        let handed = Instant::now() - Duration::from_secs(31);
        beats.insert(("s1".into(), 1, 2), (handed, 0, 0));
        assert!(reader.beat(&still(), Some(&status), Duration::ZERO, &mut beats));
        let told = offered.try_recv().ok().map(|beat| {
            let (mut news, _) = TaskNews::all_waiting_for_test(vec![beat], Duration::ZERO);
            *news.status.lock().unwrap() = Some(status);
            assert!(news.waiting().is_some());
            news.tell().expect("beat 0 told").note
        });
        std::fs::remove_dir_all(root).unwrap();
        told
    }

    #[test]
    fn reviewer_8977_identity_matching_store_and_run_tells_the_agents_line() {
        let told = reviewer_8977_told("same", "s1", 1).expect("ordinary beat");
        assert!(told.contains("Comparing the other laptops"), "{told}");
        assert!(told.contains("Book the dentist"), "{told}");
    }

    #[test]
    fn reviewer_8977_identity_task_of_another_store_is_no_words() {
        assert!(reviewer_8977_told("store", "s2", 1).is_none());
    }

    #[test]
    fn reviewer_8977_identity_progress_of_another_run_is_no_words() {
        let told = reviewer_8977_told("run", "s1", 2).expect("ordinary fixed beat");
        assert!(!told.contains("Comparing the other laptops"), "{told}");
        assert!(!told.contains("Book the dentist"), "{told}");
        assert!(told.contains("Say only these words, once"), "{told}");
    }
}
