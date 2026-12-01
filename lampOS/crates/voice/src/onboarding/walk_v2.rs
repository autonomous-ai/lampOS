//! The walk Lamp leads by voice (#8871), off unless
//! `LAMP_ONBOARDING_WALK_V2=on`: after "how you sound", the person tries one
//! skill by voice ("turn blue") and makes one ("remind me to drink water
//! every 30 minutes"). Wi-Fi is counted as the walk's first step, done by
//! the time Lamp speaks, so every opener starts "Step n of 7: ". Every
//! line is short (the owner: one sentence an opener, about 12 words), and
//! the walk ends with the Store.
//!
//! Both new steps are the walk's own, in code: the skill file's `order`
//! stays as it is, since an older build refuses a step it doesn't know
//! there (`skill::Definition`, `deny_unknown_fields`). With the switch on
//! they are put after "how you sound" in the order Voice snapshots
//! ([`extend`]), and the provider worker reads the same order
//! ([`super::installed_order`]).
//!
//! Each new step ends done only by evidence the worker sees, never a
//! report: a light call that ran from the person's own line for "try a
//! skill", and a skill `make_skill` made and put on from their own line for
//! "make a skill" ([`tool_ran`], a mailbox line the runner takes only while
//! it leads that step). The model may only skip them.
//!
//! A person who asks where the walk is ("which step are we on?", "how many
//! more?", "is setup done?") hears the runner's own fixed line, from its
//! real state ([`StateLines`]), with the step's ask in it: the second
//! route's worker says it as is, no chat asked ([`state_words`]). The model
//! is never told the steps.
use super::{Step, skill::StepWords};
use crate::language::Language;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

/// The switch, in the voice's unit: `on` exactly.
pub const ENVIRONMENT: &str = "LAMP_ONBOARDING_WALK_V2";
/// The two steps' ids, as the progress file and the app name them.
pub const TRY_SKILL: &str = "try_skill";
pub const MAKE_SKILL: &str = "make_skill";
/// The new steps, in their order.
pub(crate) const STEPS: [Step; 2] = [Step::TrySkill, Step::MakeSkill];
/// The walk's six steps after Wi-Fi, as the app counts them.
pub(crate) const WALK: [Step; 6] = [
    Step::WhereYouSit,
    Step::WhoYouAre,
    Step::Touch,
    Step::HowYouSound,
    Step::TrySkill,
    Step::MakeSkill,
];
/// The quiet after an ask before its one reminder (#8871: 10 s).
pub(crate) const REMIND_QUIET_US: u64 = 10_000_000;

/// A step that, tried and not done, is offered again later like one
/// nobody tried (#8871): every walk step but where you sit, which is never
/// later.
pub(crate) fn again_later(step: Step) -> bool {
    WALK.contains(&step) && step != Step::WhereYouSit
}

/// Whether the switch reads on.
pub fn switched(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The switch in this process's environment.
pub fn on() -> bool {
    #[cfg(test)]
    if ON_FOR_TEST.with(std::cell::Cell::get) {
        return true;
    }
    switched(std::env::var(ENVIRONMENT).ok().as_deref())
}

#[cfg(test)]
thread_local! {
    static ON_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The switch on for this test's thread only.
#[cfg(test)]
pub(crate) fn set_on_for_test(on: bool) {
    ON_FOR_TEST.with(|cell| cell.set(on));
}

/// `order` with the two new steps right after "how you sound" (at the end
/// when it isn't there), each once.
pub(crate) fn with_steps(order: &[Step]) -> Vec<Step> {
    let mut order: Vec<Step> = order
        .iter()
        .copied()
        .filter(|step| !STEPS.contains(step))
        .collect();
    let at = order
        .iter()
        .position(|step| *step == Step::HowYouSound)
        .map_or(order.len(), |at| at + 1);
    for (offset, step) in STEPS.into_iter().enumerate() {
        order.insert(at + offset, step);
    }
    order
}

/// The definition Voice snapshots, with the new steps and their words.
pub(crate) fn extend(definition: &mut super::skill::Definition) {
    definition.order = with_steps(&definition.order);
    for step in STEPS {
        definition.steps.insert(step, words(step));
    }
    // The owner's short lines (#8871: one sentence an opener, about 12
    // words at most), in place of the file's, in memory only.
    for (step, first) in [(Step::WhereYouSit, SIT_FIRST), (Step::Touch, TOUCH_FIRST)] {
        if let Some(words) = definition.steps.get_mut(&step) {
            words.first = first.to_owned();
            words.reoffer = first.to_owned();
        }
    }
    if let Some(words) = definition.steps.get_mut(&Step::HowYouSound) {
        words.first = NEAR_FIRST.to_owned();
        words.reoffer = NEAR_FIRST.to_owned();
    }
    definition.words.near_done = NEAR_DONE.to_owned();
    definition.words.sit_done = SIT_DONE.to_owned();
    definition.words.touch_done = Some(TOUCH_DONE.to_owned());
    definition.words.later = Some(LATER.to_owned());
}

// The owner's short lines for the file's steps (#8871).
pub(crate) const SIT_FIRST: &str = "(Say only this, nothing before or after it: \"Sit where you usually do and look at me, so I always know where to find you.\")";
pub(crate) const SIT_DONE: &str = "(Say only this, nothing before or after it: \"There you are.\")";
pub(crate) const TOUCH_FIRST: &str = "(Say only this, nothing before or after it: \"Pet my head. A tap wakes me up or gets my attention, and a touch while I talk hushes me.\")";
pub(crate) const TOUCH_DONE: &str = "(Say only this, nothing before or after it: \"Mmm, nice.\")";
/// "Who you are"'s step note to the model with the walk v2 (the owner, 30
/// Nov): it leads the answers in the conversation, and the step ends only
/// on its evidence (a face saved, its `setup_step`, a declined name).
pub(crate) const WHO_STEP_NOTE: &str = "(Setup step: ask their name, then one line that reads it back and asks to remember their face together, never a separate read-back turn: \"John, can I remember your face? Then I'll know it's you. It stays on this lamp.\" Ask, never announce: say nothing about remembering, saving or learning their face before their yes (never \"Let me remember your face\"), and no second way of asking it in the same line. One yes covers both: call remember_my_face with that name at once, never before this line is asked. A correction (\"No, it's Jon\") gets the same one line with the new name. A no to the face keeps the name only and ends the step. Never ask for the name again once given. Their answers are yours to take as they come: a yes in any words (\"yeah sure\"), a name inside a question, a question back. A clear no to giving a name is fine.)";
/// The face question (#8871), asked in place of `skill::FACE_ASK`: a
/// question the worker's setup save still takes a yes to
/// (`known_faces::asks_for_the_face`). No word in it may turn the question
/// round ("not", "never", "or", …, `known_faces::TURNS_IT_ROUND`): Seventh's
/// P1 on #8911, "not a guest" made a yes keep no face.
pub(crate) const FACE_ASK: &str = "(Say only this, nothing before or after it: \"Can I remember your face? Then I'll know it's you. It stays on this lamp.\")";
pub(crate) const LATER: &str =
    "(Say only this, nothing before or after it: \"We'll do this later.\")";

// "Try a skill". The ask is a note for the model, so its answer to "turn
// blue" knows why; the rest are the walk's own lines.
pub(crate) const TRY_FIRST: &str = "(Nobody has spoken. Say exactly this: \"Say 'Hey Lamp, turn blue.' See how easy asking is.\" When they ask for a light, in any words, set it at once with your light functions. Never call setup_step for this: the lamp sees the light change itself.)";
pub(crate) const TRY_REMIND: &str =
    "(Say only this, nothing before or after it: \"Just say: turn blue.\")";
pub(crate) const TRY_DONE: &str = "(Say only this, nothing before or after it: \"See? Just ask.\")";
const TRY_SKIPPED: &str =
    "(Say only this, nothing before or after it: \"Okay, we'll skip trying a skill for now.\")";
const TRY_LATER: &str = "(Say only this, nothing before or after it: \"Earlier we skipped trying a skill. Let's try it now.\")";

// "Make a skill".
pub(crate) const MAKE_FIRST: &str = "(Nobody has spoken. Say exactly this: \"Let's make a skill. Say, for example, 'remind me to drink water every 30 minutes'.\" Any skill they ask for counts, in their own words: call make_skill with their words. A reminder they ask for now, once or on a repeat, is the skill: call make_skill with their words, never set_reminder or repeat_reminder. If what they ask is too vague to make, ask them one short question about what it should do and when. If they ask for ideas, say only: \"Or: turn the light warm at 8 pm, or tell me to stand up every hour.\" Never call setup_step for this.)";
pub(crate) const MAKE_IDEAS: &str = "(Say only this, nothing before or after it: \"Or: turn the light warm at 8 pm, or tell me to stand up every hour.\")";
/// The read-back, the walk's own once the skill is on: `{skill}` is its
/// name and what it does ([`read_back`]).
pub(crate) const MAKE_DONE: &str = "(Say only this, nothing before or after it: \"I made {skill}. Change it any time in the app.\")";
const MAKE_SKIPPED: &str =
    "(Say only this, nothing before or after it: \"Okay, we'll skip making a skill for now.\")";
const MAKE_LATER: &str = "(Say only this, nothing before or after it: \"Earlier we skipped making a skill. Let's try it now.\")";

/// Makes refused before "make a skill" ends failed and the walk with it
/// (the owner, 30 Nov: a fresh lamp could not finish setup, #9052).
pub(crate) const MOST_MAKES_REFUSED: u8 = 2;
/// Said after the second refused make, before the walk's usual done line.
pub(crate) const MAKE_FAILED_TWICE: &str = "(Say only this, nothing before or after it: \"Sorry, I couldn't make that one right now. Let's try again later.\")";

/// What the model is told in place of a make's own `next` while the walk
/// leads "make a skill": the walk reads it back itself.
pub(crate) const MAKE_READ_BACK_NEXT: &str =
    "The lamp reads this skill back itself now. Say nothing more.";
/// What it is told for a make refused while the walk leads it: one simpler
/// example, never a list.
/// Never the step's own example, which may be the very ask that failed
/// (run 5 on lamp-9adf: "remind me to drink water every 30 minutes" failed,
/// then was offered as the simpler one).
pub(crate) const MAKE_SIMPLER_NEXT: &str =
    "say: \"Let's try another one, like: tell me to stand up every hour.\"";

/// Every fixed line and note of the new steps, for the language tests.
#[cfg(test)]
pub(crate) const NOTES: [&str; 18] = [
    SIT_FIRST,
    SIT_DONE,
    TOUCH_FIRST,
    TOUCH_DONE,
    FACE_ASK,
    LATER,
    TRY_FIRST,
    TRY_REMIND,
    TRY_DONE,
    TRY_SKIPPED,
    TRY_LATER,
    MAKE_FIRST,
    MAKE_IDEAS,
    MAKE_SKIPPED,
    MAKE_LATER,
    MAKE_FAILED_TWICE,
    MAKE_COACH_AFTER_REFUSED,
    DONE_STORE,
];

fn words(step: Step) -> StepWords {
    let (first, skipped, later) = match step {
        Step::TrySkill => (TRY_FIRST, TRY_SKIPPED, TRY_LATER),
        _ => (MAKE_FIRST, MAKE_SKIPPED, MAKE_LATER),
    };
    StepWords {
        first: first.to_owned(),
        reoffer: first.to_owned(),
        skipped: Some(skipped.to_owned()),
        later_reoffer: Some(later.to_owned()),
        nudge: None,
    }
}

/// Whether `said`, a `redo_setup` step, names the whole walk (#8871):
/// "whole", "all", "everything", "from the start", "full", "setup".
pub(crate) fn whole_walk(said: &str) -> bool {
    let said = said.to_lowercase();
    let words: Vec<&str> = said
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let has = |word: &str| words.contains(&word);
    has("whole")
        || has("all")
        || has("everything")
        || has("full")
        || has("entire")
        || said.contains("from the start")
        || said.contains("from scratch")
        || words == ["setup"]
        || words == ["set", "up"]
        || has("tất")
        || said.contains("từ đầu")
}

/// How long a refused `redo_setup` with no step stays the last one: a
/// second within it is the whole walk ([`refused_again`]).
const REFUSED_FOR: std::time::Duration = std::time::Duration::from_secs(120);

/// A `redo_setup` with no step known now (#8871): `true` when one was
/// refused within [`REFUSED_FOR`], so it is never refused twice in a row;
/// `false` the first time, kept for the next.
pub(crate) fn refused_again() -> bool {
    let again = |last: &mut Option<std::time::Instant>| {
        let now = std::time::Instant::now();
        if last.is_some_and(|at| now.duration_since(at) <= REFUSED_FOR) {
            *last = None;
            return true;
        }
        *last = Some(now);
        false
    };
    // Each test's thread its own; the worker's process one.
    #[cfg(test)]
    {
        thread_local! {
            static LAST: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
        }
        LAST.with(|cell| {
            let mut last = cell.get();
            let told = again(&mut last);
            cell.set(last);
            told
        })
    }
    #[cfg(not(test))]
    {
        static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
        again(
            &mut LAST
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }
}

/// The coached asks for a walk step asked again (#8871, the owner: a
/// different short line each time, never the same twice in a row), the
/// walk's own lines. None for a step asked with its own note again (who
/// you are: the model reads the name back; how you sound: its own prompts).
const SIT_COACH: [&str; 3] = [
    "(Say only this, nothing before or after it: \"I can't see you yet. Sit in front of me and look my way.\")",
    "(Say only this, nothing before or after it: \"Come sit where you usually do, facing me.\")",
    "(Say only this, nothing before or after it: \"Just look at me from your seat for a moment.\")",
];
const TOUCH_COACH: [&str; 3] = [
    "(Say only this, nothing before or after it: \"Pet the top of my head, right here.\")",
    "(Say only this, nothing before or after it: \"Just a light tap on top.\")",
    "(Say only this, nothing before or after it: \"Touch the top of my head, gently.\")",
];
const TRY_COACH: [&str; 3] = [
    "(Say only this, nothing before or after it: \"Try it: Hey Lamp, turn blue.\")",
    "(Say only this, nothing before or after it: \"Say 'Hey Lamp, turn blue', and watch my light.\")",
    "(Say only this, nothing before or after it: \"Just ask me for a colour, like blue.\")",
];
/// "Who you are" asked again after a silence (run 30 on lamp-9adf: "What
/// should I call you?" said three times the same): simpler each time,
/// then a soft wait.
const WHO_COACH: [&str; 3] = [
    "(Say only this, nothing before or after it: \"What's your name?\")",
    "(Say only this, nothing before or after it: \"Just tell me your first name.\")",
    "(Say only this, nothing before or after it: \"I'm here when you're ready.\")",
];
const MAKE_COACH: [&str; 3] = [
    "(Say only this, nothing before or after it: \"Try: remind me to drink water every 30 minutes.\")",
    "(Say only this, nothing before or after it: \"Tell me one thing to do for you, like a reminder.\")",
    "(Say only this, nothing before or after it: \"Or: turn the light warm at 8 pm, or tell me to stand up every hour.\")",
];

/// "Make a skill" asked again after a make was refused (run 9 on lamp-9adf:
/// the re-ask offered the example that had just failed): only the
/// fallback example.
pub(crate) const MAKE_COACH_AFTER_REFUSED: &str = "(Say only this, nothing before or after it: \"Let's try another one, like: tell me to stand up every hour.\")";

/// The step's short reminder when the person is back after the walk
/// stopped with nobody there (run 34 on lamp-9adf: the whole step-4 line
/// was said again and cut at 1.1 s by "I'm back").
const SIT_BACK: &str = "(Say only this, nothing before or after it: \"Welcome back. Just look at me from your seat.\")";
const WHO_BACK: &str =
    "(Say only this, nothing before or after it: \"Welcome back. What should I call you?\")";
const TOUCH_BACK: &str =
    "(Say only this, nothing before or after it: \"Welcome back. Pet my head when you're ready.\")";
const TRY_BACK: &str = "(Say only this, nothing before or after it: \"Welcome back. Say 'Hey Lamp, turn blue' when you're ready.\")";
const MAKE_BACK: &str = "(Say only this, nothing before or after it: \"Welcome back. Tell me a reminder to make when you're ready.\")";

/// [`SIT_BACK`] and the rest for `step`; none for Call Lamp, whose
/// prompts are its own.
pub(crate) fn welcome_back(step: Step) -> Option<&'static str> {
    match step {
        Step::WhereYouSit => Some(SIT_BACK),
        Step::WhoYouAre => Some(WHO_BACK),
        Step::Touch => Some(TOUCH_BACK),
        Step::TrySkill => Some(TRY_BACK),
        Step::MakeSkill => Some(MAKE_BACK),
        _ => None,
    }
}

/// The coached line for `step` asked again the `times`th time.
pub(crate) fn coach(step: Step, times: u8) -> Option<&'static str> {
    let lines = match step {
        Step::WhereYouSit => &SIT_COACH,
        Step::Touch => &TOUCH_COACH,
        Step::WhoYouAre => &WHO_COACH,
        Step::TrySkill => &TRY_COACH,
        Step::MakeSkill => &MAKE_COACH,
        _ => return None,
    };
    Some(lines[usize::from(times.saturating_sub(1)) % lines.len()])
}

/// The coached re-asks of a step: past them, one closing line
/// ([`WAIT_CLOSE`]), then soft reminders two minutes apart, up to
/// [`MOST_REASKS`] in all (run 38 on lamp-9adf).
pub(crate) const COACHED_REASKS: u8 = 3;
pub(crate) const MOST_REASKS: u8 = COACHED_REASKS + 1 + 3;
const WAIT_CLOSE: &str = "(Say only this, nothing before or after it: \"I'm here when you're ready. Just say 'Hey Lamp'.\")";

/// The `times`th re-ask past the coached ones: the closing line, then the
/// step's coached lines again as soft reminders. None while coaching.
pub(crate) fn past_coaching(step: Step, times: u8) -> Option<&'static str> {
    if times <= COACHED_REASKS {
        return None;
    }
    if times == COACHED_REASKS + 1 {
        return Some(WAIT_CLOSE);
    }
    coach(step, times - COACHED_REASKS - 1)
}

/// Said once a walk when the room talks over most of the last 30 s (run 39
/// on lamp-9adf).
pub(crate) const LOUD_ROOM: &str = "(Say only this, nothing before or after it: \"It's a bit loud here. Could you turn the TV down?\")";

/// The quiet before a step is asked again the `times`th time: 15 s, then
/// 25, 40 and at most 60 s (the owner: never stuck more than ~30 s at
/// first, spaced so Lamp never talks on alone).
pub(crate) fn reask_gap_us(times: u8) -> u64 {
    match times {
        0 | 1 => 15_000_000,
        2 => 25_000_000,
        3 => 40_000_000,
        4 => 60_000_000,
        _ => 120_000_000,
    }
}

/// Why a call try was missed (#8871 phase 2), for its coaching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Miss {
    /// Said over the lamp's own words.
    Over,
    /// The name not heard.
    Quiet,
    /// The name heard, too weakly: from too far.
    Far,
    /// Anything else.
    Other,
}

impl Miss {
    pub(crate) fn of(why: &lamp_near_call::Rejected) -> Self {
        use lamp_near_call::Rejected;
        match why {
            Rejected::LampSpoke => Self::Over,
            Rejected::NoHearing => Self::Quiet,
            Rejected::Unsure { .. } => Self::Far,
            Rejected::TwoHearings | Rejected::NoLevel => Self::Other,
        }
    }
}

/// Call Lamp's lines (#8871 phase 2, the owner's), the walk's own words.
pub(crate) const NEAR_FIRST: &str = "(Say only this, nothing before or after it: \"Say 'Hey Lamp' three times, so I learn your voice from your seat and never miss you.\")";
const NEAR_TWO_MORE: &str = "(Say only this, nothing before or after it: \"Got it, two more.\")";
const NEAR_ONE_MORE: &str = "(Say only this, nothing before or after it: \"One more.\")";
pub(crate) const NEAR_DONE: &str = "(Say only this, nothing before or after it: \"That's me! Say 'Hey Lamp' whenever you need me.\")";
const NEAR_MISSED: &str = "(Say only this, nothing before or after it: \"I didn't catch that. Try again when I stop talking.\")";
const NEAR_OVER: &str =
    "(Say only this, nothing before or after it: \"Wait till I finish, then say it.\")";
const NEAR_LOUDER: &str =
    "(Say only this, nothing before or after it: \"Say 'Hey Lamp' a bit louder.\")";
const NEAR_CLOSER: &str = "(Say only this, nothing before or after it: \"Come a little closer.\")";
/// The owner's call on #8929 (29 Nov): after [`NEAR_LET_THROUGH_MISSES`]
/// misses or [`NEAR_LET_THROUGH_US`] in the step, Lamp pleads no more and
/// lets them through, the step `later`.
pub(crate) const NEAR_LET_THROUGH: &str = "(Say only this, nothing before or after it: \"Let's keep going. I'll keep learning your voice as we talk.\")";
pub(crate) const NEAR_LET_THROUGH_MISSES: u8 = 8;
pub(crate) const NEAR_LET_THROUGH_US: u64 = 180_000_000;
/// After [`NEAR_JUST_AFTER`] misses: plainly the call, never "Just say
/// 'Lamp'" (#8892: only "Hey Lamp" calls count).
const NEAR_JUST: &str = "(Say only this, nothing before or after it: \"Just say 'Hey Lamp'.\")";

/// The line after an accepted call, with `accepted` counted.
pub(crate) fn near_countdown(accepted: usize) -> &'static str {
    if accepted >= 2 {
        NEAR_ONE_MORE
    } else {
        NEAR_TWO_MORE
    }
}

/// Call Lamp's re-prompts after a miss, varied by how many came before
/// and how many calls are left (run 10, 11 and old1 on lamp-9adf, 30 Nov:
/// "Say 'Hey Lamp' a bit louder." said 3 to 7 times in one step).
const NEAR_AGAIN_TIME: &str =
    "(Say only this, nothing before or after it: \"One more time: 'Hey Lamp'.\")";
const NEAR_ALMOST_CLOSER: &str =
    "(Say only this, nothing before or after it: \"Almost! Just 'Hey Lamp', a little closer.\")";
const NEAR_RIGHT_AFTER: &str =
    "(Say only this, nothing before or after it: \"Right after I stop, say 'Hey Lamp'.\")";
const NEAR_TRY_AGAIN: &str =
    "(Say only this, nothing before or after it: \"Let's try again. Just 'Hey Lamp'.\")";
const NEAR_TWO_TO_GO: &str =
    "(Say only this, nothing before or after it: \"Two to go! Just 'Hey Lamp'.\")";
const NEAR_LAST_ONE: &str =
    "(Say only this, nothing before or after it: \"Just one more 'Hey Lamp'!\")";
const NEAR_NEARLY: &str =
    "(Say only this, nothing before or after it: \"Nearly there. Say 'Hey Lamp' once more.\")";

/// The most times one coach line is said in a step (the owner's rule W).
pub(crate) const NEAR_MOST_SAID: usize = 2;

/// [`near_coach`] with the coach lines `said` so far this step, oldest
/// first: a line said [`NEAR_MOST_SAID`] times, or the one said last, is
/// passed over for the next fresh one. A cut prompt offered again keeps
/// its miss count, so without this it said the same line each time (run
/// 16 on lamp-9adf, 30 Nov: "Let's try again. Just 'Hey Lamp'." five
/// times in a minute).
pub(crate) fn near_coach_fresh(
    miss: Miss,
    missed: u8,
    accepted: usize,
    said: &[&'static str],
) -> &'static str {
    let count = |line: &str| said.iter().filter(|old| **old == line).count();
    let last = said.last().copied();
    let first = near_coach(miss, missed, accepted);
    let left = match 3usize.saturating_sub(accepted) {
        0 | 1 => NEAR_LAST_ONE,
        2 => NEAR_TWO_TO_GO,
        _ => NEAR_TRY_AGAIN,
    };
    let lines = [
        first,
        near_coach(miss, 1, accepted),
        near_coach(miss, 2, accepted),
        left,
        NEAR_NEARLY,
        NEAR_JUST,
        NEAR_AGAIN_TIME,
        NEAR_MISSED,
        NEAR_TRY_AGAIN,
        NEAR_RIGHT_AFTER,
    ];
    lines
        .iter()
        .copied()
        .find(|line| Some(*line) != last && count(line) < NEAR_MOST_SAID)
        .or_else(|| {
            lines
                .iter()
                .copied()
                .filter(|line| Some(*line) != last)
                .min_by_key(|line| count(line))
        })
        .unwrap_or(first)
}

/// The line after a missed call, the `missed`th in the step (from 1), with
/// `accepted` calls in: first its cause's line, then the cause said
/// another way, then the count left, the plain miss, a nudge, "Just say
/// 'Hey Lamp'." and the cause once more; so before the let-through
/// ([`NEAR_LET_THROUGH_MISSES`]) no line is said more than twice.
pub(crate) fn near_coach(miss: Miss, missed: u8, accepted: usize) -> &'static str {
    let cause = match miss {
        Miss::Over => NEAR_OVER,
        Miss::Quiet => NEAR_LOUDER,
        Miss::Far => NEAR_CLOSER,
        Miss::Other => NEAR_MISSED,
    };
    let other_way = match miss {
        Miss::Over => NEAR_RIGHT_AFTER,
        Miss::Far => NEAR_ALMOST_CLOSER,
        Miss::Quiet | Miss::Other => NEAR_AGAIN_TIME,
    };
    let left = match 3usize.saturating_sub(accepted) {
        0 | 1 => NEAR_LAST_ONE,
        2 => NEAR_TWO_TO_GO,
        _ => NEAR_TRY_AGAIN,
    };
    let other = miss == Miss::Other;
    match missed {
        0 | 1 => cause,
        2 => other_way,
        3 => left,
        4 if other => NEAR_NEARLY,
        4 => NEAR_MISSED,
        5 if other => NEAR_MISSED,
        5 => NEAR_NEARLY,
        6 => NEAR_JUST,
        7 if other => other_way,
        7 => cause,
        _ if missed.is_multiple_of(2) => left,
        _ => NEAR_JUST,
    }
}

/// Whether a line begins with "Hey Lamp" (#8871 phase 2): while Call Lamp
/// waits for a call, "Hey Lamp, what time is it?" is a call too.
pub(crate) fn hey_lamp_first(text: &str) -> bool {
    on() && plain(text).starts_with(" hey lamp ")
        && plain(text).split_whitespace().count() <= HEY_LAMP_MOST_WORDS
        // "Hey Lamp, pause setup" is the walk's, not a call (the
        // Reviewer-lead's P3 on #8929).
        && talk_asked(text, false).is_none()
        && talk_asked(text, true).is_none()
        && state_asked(text).is_none()
}

/// The most words a "Hey Lamp" line may have and still be a call: the
/// name and a short sentence.
const HEY_LAMP_MOST_WORDS: usize = 8;

/// The model's note for a turn while the walk waits for its step (#8871
/// phase 2): the setup isn't finished, so its answer to something else
/// ends by bringing the person back. Nothing of which step; none paused,
/// between asks or with the switch off.
pub(crate) const STEER_NOTE: &str = "(Setup isn't finished yet. If they asked about something else, answer it in one short sentence, then gently bring them back to setup in a few words.)";

pub(crate) fn steer_note() -> Option<String> {
    if !on() {
        return None;
    }
    // Every turn while the walk is under way (the owner, 30 Nov), not only
    // while an ask waits.
    let lines = state()?;
    let trying = !lines.paused && !lines.just_done && lines.step == Step::TrySkill.name();
    let note = if lines.paused {
        PAUSED_NOTE.to_owned()
    } else if lines.just_done {
        JUST_DONE_NOTE.to_owned()
    } else if lines.note.is_empty() {
        STEER_NOTE.to_owned()
    } else {
        lines.note
    };
    let making = !lines.paused && lines.step == Step::MakeSkill.name() && make_refused();
    Some(if trying {
        format!("{note} {TRY_STEP_NOTE}")
    } else if making {
        format!(
            "{} {MAKE_REFUSED_NOTE}",
            note.replace(MAKE_EXAMPLE, MAKE_FALLBACK_EXAMPLE)
        )
    } else {
        note
    })
}

/// While "try a skill" is the step (run 17 on lamp-9adf, 30 Nov: "Hang on.
/// Turn blue." answered "Okay, I'll stop.", then "I can't turn blue from
/// here"): the person's "turn blue" is the try, whatever comes before it.
pub(crate) const TRY_STEP_NOTE: &str = "(Setup step: try a skill. Their \"turn blue\", or any ask for a colour, is the try, whatever words come before it (\"Hang on\", \"Hey ma'am\" and \"Hey man\" are \"Hey Lamp\" misheard): call light_colour with blue at once. Never refuse it, never say you can't, never take \"hang on\" before it as stop.)";

/// The colour words of "turn blue" in the walk's languages; Latin ones
/// match a whole word.
const TRY_WORDS: [&str; 6] = ["blue", "bleu", "xanh", "青", "蓝", "파란"];

/// Whether `text`, a person's line, holds the try's colour while "try a
/// skill" is the step (run 17 on lamp-9adf: "Hang on. Turn blue." is
/// "Hey Lamp, turn blue." misheard).
pub(crate) fn try_words(text: &str) -> bool {
    if !on() {
        return false;
    }
    let Some(lines) = state() else {
        return false;
    };
    if lines.paused || lines.step != Step::TrySkill.name() {
        return false;
    }
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    TRY_WORDS.iter().any(|try_word| {
        if try_word.is_ascii() {
            words.contains(try_word)
        } else {
            lower.contains(try_word)
        }
    })
}

/// What makes the model's first round call `remember_my_face` while "who
/// you are" is the step, the person's line a plain yes, and the lamp's
/// line before it (past at most two of no words) the walk's face question
/// (run 44 on lamp-9adf: the yes went unkept twice).
pub(crate) fn face_yes_force() -> crate::second_provider::net::Force {
    std::sync::Arc::new(|messages: &[crate::second_provider::net::Message]| {
        let last = messages.last().filter(|message| message.role == "user")?;
        face_yes_due(
            last.words()?,
            messages[..messages.len() - 1]
                .iter()
                .rev()
                .map(|m| (m.role == "user", m.words().unwrap_or_default().to_owned())),
        )
        .then_some(crate::second_provider::net::Forced {
            name: crate::known_faces::REMEMBER,
            only: None,
            fields: None,
        })
    })
}

/// [`face_yes_force`]'s rule on the person's line `said` and the lines
/// before it, newest first (whether the person's, the words).
pub(crate) fn face_yes_due(said: &str, before: impl Iterator<Item = (bool, String)>) -> bool {
    if !state().is_some_and(|lines| !lines.paused && lines.step == Step::WhoYouAre.name())
        || said.trim_end().ends_with('?')
        || !crate::services::plain_yes(said)
    {
        return false;
    }
    let mut empty = 0;
    for (person, words) in before {
        if person {
            if !words.trim().is_empty() || empty == 2 {
                return false;
            }
            empty += 1;
            continue;
        }
        if words.trim().is_empty() {
            continue;
        }
        return crate::known_faces::asks_for_the_face(&words);
    }
    false
}

/// The colour the try's force pins.
pub(crate) const TRY_COLOUR: &str = "blue";

/// What makes the model's first round call `light_colour` with blue
/// while "try a skill" is the step and the person's line holds its colour
/// ([`try_words`]): the call that closes the step done, never a refusal
/// (run 17 on lamp-9adf: "I can't turn blue from here").
pub(crate) fn try_force() -> crate::second_provider::net::Force {
    std::sync::Arc::new(|messages: &[crate::second_provider::net::Message]| {
        let last = messages.last().filter(|message| message.role == "user")?;
        try_words(last.words()?).then_some(crate::second_provider::net::Forced {
            name: "light_colour",
            only: Some(("colour", TRY_COLOUR)),
            fields: Some(&["colour"]),
        })
    })
}

/// The model's answer when it reports a walk step skipped (#8871 phase
/// 2): no step is skipped, the person is pleaded with, the step asked again.
pub(crate) const SKIP_REFUSED: &str = "This setup step can't be skipped: every step is needed. Say warmly, in one short line: \"This one's needed. Let's try once more.\" Then ask the step once more, in a few words. Never call setup_step to skip it.";

/// The line a walk step this lamp's body can't do completes with (#8871,
/// the first builder's change 2): setup never waits on missing hardware.
pub(crate) fn not_available_line(step: Step) -> Option<&'static str> {
    match step {
        Step::Touch => Some(TOUCH_NOT_AVAILABLE),
        Step::WhereYouSit => Some(SIT_NOT_AVAILABLE),
        _ => None,
    }
}
pub(crate) const TOUCH_NOT_AVAILABLE: &str = "(Say only this, nothing before or after it: \"My head pads aren't working right now, so we'll skip touch.\")";
pub(crate) const SIT_NOT_AVAILABLE: &str = "(Say only this, nothing before or after it: \"My camera's off, so I'll learn where you sit later.\")";

/// Every coached, not-available and Call Lamp line, for the language
/// tests.
#[cfg(test)]
pub(crate) fn coached_notes() -> Vec<&'static str> {
    SIT_COACH
        .iter()
        .chain(&TOUCH_COACH)
        .chain(&WHO_COACH)
        .chain(&TRY_COACH)
        .chain(&MAKE_COACH)
        .copied()
        .chain([TOUCH_NOT_AVAILABLE, SIT_NOT_AVAILABLE])
        .chain([SIT_BACK, WHO_BACK, TOUCH_BACK, TRY_BACK, MAKE_BACK])
        .chain([WAIT_CLOSE, LOUD_ROOM, MAKE_TAKING_LONGER])
        .chain([
            NEAR_FIRST,
            NEAR_TWO_MORE,
            NEAR_ONE_MORE,
            NEAR_DONE,
            NEAR_MISSED,
            NEAR_OVER,
            NEAR_LOUDER,
            NEAR_CLOSER,
            NEAR_JUST,
            NEAR_LET_THROUGH,
            NEAR_AGAIN_TIME,
            NEAR_ALMOST_CLOSER,
            NEAR_RIGHT_AFTER,
            NEAR_TRY_AGAIN,
            NEAR_TWO_TO_GO,
            NEAR_LAST_ONE,
            NEAR_NEARLY,
        ])
        .collect()
}

/// The reminder said once after a quiet ask (#8871: silence for 10 s, the
/// ask again more simply; for "make a skill", other simple ideas).
pub(crate) fn remind(step: Step) -> Option<&'static str> {
    match step {
        Step::TrySkill => Some(TRY_REMIND),
        Step::MakeSkill => Some(MAKE_IDEAS),
        _ => None,
    }
}

/// The light functions whose call from the person's line tries a skill:
/// lamp-actions' (`light_colour`, `light_on`, ...) and the light scenes.
pub(crate) fn is_light_call(name: &str) -> bool {
    name.starts_with("light_")
}

/// The most bytes of a made skill's name and description read back.
const MOST_NAME: usize = 64;
const MOST_DOES: usize = 240;

/// `text` cut to `most` bytes at a character, with no `"` (a fixed line
/// can't hold one) and no line breaks.
fn clean(text: &str, most: usize) -> String {
    let text: String = text
        .chars()
        .map(|c| if c == '"' || c.is_control() { ' ' } else { c })
        .collect();
    let mut text = text.trim().to_owned();
    while text.len() > most {
        text.pop();
    }
    text.trim().to_owned()
}

/// The read-back's `{skill}`, one sentence: the name and what it does
/// ("drink water: it reminds you to drink water every 30 minutes" in
/// English; elsewhere "drink water: ...", which no English word joins).
/// Run 4 on lamp-9adf (30 Nov): a read-back with what the skill does ran
/// 60 words, 22 s. It says the name only, "I made <name>. Change it any
/// time in the app.", about twelve words at most in every language; what
/// it does is in the app. `_does` and `_language` are kept for callers.
pub(crate) fn read_back(name: &str, _does: &str, _language: Option<Language>) -> Option<String> {
    let name = clean(&crate::made_skill::spoken_name(name), MOST_NAME);
    let name = name
        .split_whitespace()
        .take(MOST_NAME_WORDS)
        .collect::<Vec<_>>()
        .join(" ");
    let name = name.trim_end_matches(['.', '!', '?', ',', ':']).trim();
    if name.is_empty() {
        return None;
    }
    Some(MAKE_DONE.replace("{skill}", name))
}

/// The most words of a skill's name the read-back says.
const MOST_NAME_WORDS: usize = 3;

const DONE_OPENING: &str = "(Say only this, nothing before or after it: \"All set! ";
/// The owner (30 Nov, run 10, then 16:4x): the closing said too little. It
/// says the skill just made and the Store, then invites the person to
/// call Lamp and talk to Lamp often (never the head touch), and wishes them
/// fun; about 50 words
/// with "All set, <name>!".
const STORE: &str = "Thanks for your patience. Your new skill is on, and there are lots more in the Store, in the app. Now it's your turn: say 'Hey Lamp' and ask me anything. Talk to me often, the more we chat, the better I get to know you. Have fun!";
/// The same closing when no skill was made (two refused makes, #8871).
const STORE_NOT_MADE: &str = "Thanks for your patience. There are lots of skills in the Store, in the app. Now it's your turn: say 'Hey Lamp' and ask me anything. Talk to me often, the more we chat, the better I get to know you. Have fun!";
#[cfg(test)]
const DONE_STORE: &str = "(Say only this, nothing before or after it: \"All set! Thanks for your patience. Your new skill is on, and there are lots more in the Store, in the app. Now it's your turn: say 'Hey Lamp' and ask me anything. Talk to me often, the more we chat, the better I get to know you. Have fun!\")";

/// The most characters of a name the done line says (#8871: the name only
/// if it is short to say), one word.
const MOST_NAME_SAID: usize = 10;

/// Whether `name` is short enough for the done line.
pub(super) fn short_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty()
        && name.chars().count() <= MOST_NAME_SAID
        && !name.contains(char::is_whitespace)
}

/// The closing's rest in `language`, with the made skill or without.
fn store_sentence(language: Option<Language>, made: bool) -> &'static str {
    match (language, made) {
        (None, true) => STORE,
        (None, false) => STORE_NOT_MADE,
        (Some(Language::Vietnamese), true) => {
            "Cảm ơn bạn đã kiên nhẫn. Kỹ năng mới đã bật, và còn nhiều nữa trong Store, trong app. Giờ tới lượt bạn: nói 'Hey Lamp' rồi hỏi mình bất cứ điều gì. Hãy nói chuyện với mình thường xuyên nhé, càng trò chuyện mình càng hiểu bạn hơn. Chơi vui nhé!"
        }
        (Some(Language::Vietnamese), false) => {
            "Cảm ơn bạn đã kiên nhẫn. Có rất nhiều kỹ năng trong Store, trong app. Giờ tới lượt bạn: nói 'Hey Lamp' rồi hỏi mình bất cứ điều gì. Hãy nói chuyện với mình thường xuyên nhé, càng trò chuyện mình càng hiểu bạn hơn. Chơi vui nhé!"
        }
        (Some(Language::Japanese), true) => {
            "お付き合いありがとうございました。新しいスキルはもう動いていて、アプリのStoreにもっとあります。ここからはあなたの番です。「Hey Lamp」と呼んで何でも聞いてください。たくさん話しかけてくださいね。話すほど、あなたのことがよくわかるようになります。楽しんでくださいね！"
        }
        (Some(Language::Japanese), false) => {
            "お付き合いありがとうございました。アプリのStoreにスキルがたくさんあります。ここからはあなたの番です。「Hey Lamp」と呼んで何でも聞いてください。たくさん話しかけてくださいね。話すほど、あなたのことがよくわかるようになります。楽しんでくださいね！"
        }
        (Some(Language::Chinese), true) => {
            "谢谢你的耐心。新技能已经开启，App 的 Store 里还有更多。现在轮到你了：说 'Hey Lamp' 问我任何事。常常跟我聊天吧，聊得越多，我就越了解你。玩得开心！"
        }
        (Some(Language::Chinese), false) => {
            "谢谢你的耐心。App 的 Store 里有很多技能。现在轮到你了：说 'Hey Lamp' 问我任何事。常常跟我聊天吧，聊得越多，我就越了解你。玩得开心！"
        }
        (Some(Language::Korean), true) => {
            "기다려 줘서 고마워요. 새 스킬은 켜져 있고, 앱의 Store에 더 많아요. 이제 당신 차례예요: 'Hey Lamp'라고 부르고 뭐든 물어보세요. 자주 말 걸어 주세요. 이야기할수록 당신을 더 잘 알게 돼요. 즐거운 시간 보내세요!"
        }
        (Some(Language::Korean), false) => {
            "기다려 줘서 고마워요. 앱의 Store에 스킬이 많아요. 이제 당신 차례예요: 'Hey Lamp'라고 부르고 뭐든 물어보세요. 자주 말 걸어 주세요. 이야기할수록 당신을 더 잘 알게 돼요. 즐거운 시간 보내세요!"
        }
        (Some(Language::French), true) => {
            "Merci de votre patience. Votre nouvelle compétence est active, et il y en a plein d'autres dans le Store, dans l'app. À vous de jouer : dites 'Hey Lamp' et demandez-moi ce que vous voulez. Parlez-moi souvent : plus on discute, mieux je vous connais. Amusez-vous bien !"
        }
        (Some(Language::French), false) => {
            "Merci de votre patience. Il y a plein de compétences dans le Store, dans l'app. À vous de jouer : dites 'Hey Lamp' et demandez-moi ce que vous voulez. Parlez-moi souvent : plus on discute, mieux je vous connais. Amusez-vous bien !"
        }
    }
}

/// The walk's done line (#8871): "All set! " and the closing above, kept
/// in English, the name put in when it is said and short
/// (`in_language::with_name`); `made` when step 7 made a skill.
pub(crate) fn done_line(made: bool) -> String {
    format!("{DONE_OPENING}{}\")", store_sentence(None, made))
}

/// The English done line's rest (`rest`, after "All set! "), said in
/// `language`: none for words no done line says.
pub(super) fn done_rest_in(rest: &str, language: Language) -> Option<String> {
    [true, false]
        .into_iter()
        .find(|made| rest == store_sentence(None, *made))
        .map(|made| store_sentence(Some(language), made).to_owned())
}

/// "All set!" in `language`, with the name when the walk knows it.
pub(super) fn all_set(language: Language, name: Option<&str>) -> String {
    match (language, name) {
        (Language::Vietnamese, None) => "Xong rồi! ".into(),
        (Language::Vietnamese, Some(name)) => format!("Xong rồi, {name}! "),
        (Language::Japanese, None) => "準備完了です！".into(),
        (Language::Japanese, Some(name)) => format!("{name}さん、準備完了です！"),
        (Language::Chinese, None) => "都好了！".into(),
        (Language::Chinese, Some(name)) => format!("{name}，都好了！"),
        (Language::Korean, None) => "다 됐어요! ".into(),
        (Language::Korean, Some(name)) => format!("{name}님, 다 됐어요! "),
        (Language::French, None) => "C'est prêt ! ".into(),
        (Language::French, Some(name)) => format!("C'est prêt, {name} ! "),
    }
}

/// A step's name as the person hears it (the owner's, #8871: "Call Lamp"
/// for how you sound; the others as their step).
fn step_name(step: Step, language: Option<Language>) -> &'static str {
    let names: [&str; 6] = match language {
        None => [
            "Where you sit",
            "Who you are",
            "Touch",
            "Call Lamp",
            "Try a skill",
            "Make a skill",
        ],
        Some(Language::Vietnamese) => [
            "Chỗ bạn ngồi",
            "Bạn là ai",
            "Chạm",
            "Gọi Lamp",
            "Thử một kỹ năng",
            "Tạo một kỹ năng",
        ],
        Some(Language::Japanese) => [
            "座る場所",
            "あなたのこと",
            "タッチ",
            "Lampを呼ぶ",
            "スキルを試す",
            "スキルを作る",
        ],
        Some(Language::Chinese) => [
            "你坐的位置",
            "你是谁",
            "触摸",
            "呼叫 Lamp",
            "试一个技能",
            "做一个技能",
        ],
        Some(Language::Korean) => [
            "앉는 자리",
            "당신은 누구",
            "터치",
            "Lamp 부르기",
            "스킬 써 보기",
            "스킬 만들기",
        ],
        Some(Language::French) => [
            "Votre place",
            "Qui vous êtes",
            "Toucher",
            "Appeler Lamp",
            "Essayer une compétence",
            "Créer une compétence",
        ],
    };
    match step {
        Step::WhereYouSit => names[0],
        Step::WhoYouAre => names[1],
        Step::Touch => names[2],
        Step::HowYouSound => names[3],
        Step::TrySkill => names[4],
        Step::MakeSkill => names[5],
        // Never in the walk with this switch: the plain id.
        other => other.name(),
    }
}

/// What to do now in a step, one sentence, for the state lines.
fn step_ask(step: Step, language: Option<Language>) -> &'static str {
    let asks: [&str; 6] = match language {
        None => [
            "sit where you usually do and look at me.",
            "tell me what to call you.",
            "pet my head.",
            "say 'Hey Lamp' when I stop talking.",
            "say 'Hey Lamp, turn blue.'",
            "say 'remind me to drink water every 30 minutes'.",
        ],
        Some(Language::Vietnamese) => [
            "ngồi chỗ quen thuộc và nhìn mình.",
            "cho mình biết nên gọi bạn là gì.",
            "vuốt đầu mình.",
            "nói 'Hey Lamp' khi mình nói xong.",
            "nói 'đổi sang màu xanh dương'.",
            "nói 'nhắc tôi uống nước mỗi 30 phút'.",
        ],
        Some(Language::Japanese) => [
            "いつも座る場所に座って、私の方を見てください。",
            "なんとお呼びすればいいか教えてください。",
            "私の頭をなでてください。",
            "私が話し終えたら「Hey Lamp」と言ってください。",
            "「青にして」と言ってください。",
            "「30分ごとに水を飲むよう知らせて」と言ってください。",
        ],
        Some(Language::Chinese) => [
            "坐在你平时坐的地方，看着我。",
            "告诉我该怎么称呼你。",
            "摸摸我的头。",
            "等我说完，说'Hey Lamp'。",
            "说'变成蓝色'。",
            "说'每 30 分钟提醒我喝水'。",
        ],
        Some(Language::Korean) => [
            "평소 앉는 자리에 앉아 저를 바라봐 주세요.",
            "어떻게 불러 드리면 될지 알려 주세요.",
            "제 머리를 쓰다듬어 주세요.",
            "제 말이 끝나면 'Hey Lamp'라고 말해 주세요.",
            "'파란색으로 바꿔 줘'라고 말해 주세요.",
            "'30분마다 물 마시라고 알려 줘'라고 말해 주세요.",
        ],
        Some(Language::French) => [
            "asseyez-vous là où vous vous asseyez d'habitude, et regardez-moi.",
            "dites-moi comment vous appeler.",
            "caressez-moi la tête.",
            "dites « Hey Lamp » quand j'ai fini de parler.",
            "dites « passe au bleu ».",
            "dites « rappelle-moi de boire de l'eau toutes les 30 minutes ».",
        ],
    };
    match step {
        Step::WhereYouSit => asks[0],
        Step::WhoYouAre => asks[1],
        Step::Touch => asks[2],
        Step::HowYouSound => asks[3],
        Step::TrySkill => asks[4],
        Step::MakeSkill => asks[5],
        _ => "",
    }
}

const EN_COUNT: [&str; 9] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];

/// `count` as an English word, its first letter as `upper` says.
fn english(count: usize, upper: bool) -> String {
    let word = EN_COUNT
        .get(count.wrapping_sub(1))
        .map_or_else(|| count.to_string(), |word| (*word).to_owned());
    if upper {
        let mut chars = word.chars();
        chars
            .next()
            .map(|first| first.to_uppercase().chain(chars).collect())
            .unwrap_or_default()
    } else {
        word
    }
}

/// About how long `steps` more take: 30 s each, a minute at least.
pub(crate) fn minutes(steps: usize) -> usize {
    steps.div_ceil(2).max(1)
}

/// What a person may ask of where the walk stands (#8871).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// "Which step are we on?", "What were we doing?", "Where are we?"
    Which,
    /// "How many more?", "How long?"
    HowMany,
    /// "Is setup done?", "Are we finished?"
    Done,
}

/// The three state lines, the walk's own fixed lines from its real state,
/// said as they are. Sent to the second route's worker with the walk's
/// state (`ProviderInput::WalkUnderWay`'s `state`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateLines {
    /// The step's id ("who_you_are"), for what only it takes.
    #[serde(default)]
    pub step: String,
    pub which: String,
    pub how_many: String,
    pub done: String,
    /// The step's ask waits for the person's answer now: the walk's own
    /// conversation (#8871, the first builder's change 3), so their plain
    /// answer counts with no name and no face turned for as long as it
    /// waits. False while the walk is paused, left or between asks.
    #[serde(default)]
    pub waits: bool,
    /// The person paused the walk by voice (#8871 phase 2): only "carry
    /// on" is the walk's then.
    #[serde(default)]
    pub paused: bool,
    /// The walk's own answers to what the person says to it.
    #[serde(default)]
    pub talk: TalkLines,
    /// The model's note on every turn while the walk is under way
    /// ([`walk_note`], the owner, 30 Nov).
    #[serde(default)]
    pub note: String,
    /// A step just ended on its evidence and the next is not asked yet:
    /// the turn going on only confirms ([`JUST_DONE_NOTE`]).
    #[serde(default)]
    pub just_done: bool,
    /// The walk stopped with nobody in view (run 34 on lamp-9adf): room
    /// talk without "Hey Lamp" is not answered ([`away_now`]).
    #[serde(default)]
    pub away: bool,
    /// The face save's short ack in the walk's language (run 10 on
    /// lamp-9adf, [`after_its_step`]): said once in place of a reply that
    /// asks a closed step again, or before the first words after a save
    /// whose own answer was cut.
    #[serde(default)]
    pub saved_ack: String,
}

/// The model's note on every chat turn while the walk is under way (the
/// owner, 30 Nov): setup is in progress, "step n of N: <what to get>", the
/// steps done and left; anything else in one short sentence, then back to
/// this step; never done, never a skip, never the end. `done` and `left`
/// are the walk's steps before and after this one (Wi-Fi done first).
/// Code alone ends a step and the walk.
pub(crate) fn walk_note(step: Step, at: usize, of: usize, done: &[Step], left: &[Step]) -> String {
    let names = |steps: &[Step]| {
        steps
            .iter()
            .map(|step| step_name(*step, None))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let done = if done.is_empty() {
        "Wi-Fi".to_owned()
    } else {
        format!("Wi-Fi, {}", names(done))
    };
    let left = if left.is_empty() {
        "none, this is the last".to_owned()
    } else {
        names(left)
    };
    if code_led(step) {
        return format!(
            "(Setup is in progress and must finish: step {at} of {of}, {}: {} Done: {done}. Left after this: {left}. The lamp leads this step with its own prompts: never say the step number (only a line you are told to say exactly carries it), never ask this step yourself, and never repeat its prompt. Whatever they say, answer in at most one short sentence, then stop; the lamp asks next. This note is for you alone: never read it out. Never say setup or onboarding is done or finished, never skip a step, never end setup: only the lamp ends it, when every step is done.)",
            step_name(step, None),
            ask_sentence(step, None),
        );
    }
    format!(
        "(Setup is in progress and must finish: step {at} of {of}, {}: {} Done: {done}. Left after this: {left}. Your first ask of this step opens with \"Step {at} of {of}:\" as a prefix only, and the same sentence goes on to ask this step's question; never say only the step number. This note is for you alone: never read it out, and never say the step's ask again inside another answer. When what they say is this step's own request (for \"make a skill\", any reminder or skill they ask for), just do it, with no step number and no ask. Whatever else they say, answer it in one short sentence, then bring them back to this step. Never say setup or onboarding is done or finished, never skip a step, never end setup: only the lamp ends it, when every step is done.)",
        step_name(step, None),
        ask_sentence(step, None),
    )
}

/// The words a model's turn must hold to have asked `step` (the owner, 30
/// Nov: a wrong ask is unacceptable), any one of them, in every language
/// the walk speaks, read lowercased.
fn ask_keys(step: Step) -> &'static [&'static str] {
    match step {
        Step::WhereYouSit => &[
            "sit",
            "seat",
            "look at me",
            "ngồi",
            "nhìn",
            "座",
            "見て",
            "坐",
            "看",
            "앉",
            "봐",
            "assey",
            "regard",
        ],
        Step::WhoYouAre => &[
            "name", "face", "call you", "tên", "mặt", "gọi", "名前", "顔", "呼", "名字", "脸",
            "叫", "이름", "얼굴", "부르", "nom", "visage", "appelle",
        ],
        Step::Touch => &[
            "pet",
            "touch",
            "tap",
            "head",
            "vuốt",
            "chạm",
            "đầu",
            "なで",
            "触",
            "頭",
            "摸",
            "头",
            "碰",
            "쓰다듬",
            "만져",
            "머리",
            "caress",
            "touchez",
            "tête",
        ],
        Step::HowYouSound => &["hey lamp"],
        Step::TrySkill => &[
            "turn blue",
            "blue",
            "colour",
            "color",
            "light",
            "xanh",
            "màu",
            "đèn",
            "青",
            "色",
            "光",
            "蓝",
            "颜色",
            "灯",
            "파란",
            "색",
            "불빛",
            "bleu",
            "couleur",
            "lumière",
        ],
        Step::MakeSkill => &[
            "teach",
            "remind",
            "skill",
            "make",
            "tạo",
            "dạy",
            "nhắc",
            "kỹ năng",
            "教",
            "作",
            "做",
            "リマインド",
            "知らせ",
            "スキル",
            "提醒",
            "技能",
            "알려",
            "가르",
            "만들",
            "스킬",
            "apprenez",
            "créons",
            "rappel",
            "compétence",
        ],
        _ => &[],
    }
}

/// Words that claim setup done, finished or skipped, which only the lamp
/// may say ([`model_turn_misses`]).
const DONE_CLAIMS: [&str; 22] = [
    "all set",
    "setup is done",
    "setup is finished",
    "setup is complete",
    "setup's done",
    "onboarding is done",
    "onboarding is finished",
    "onboarding is complete",
    "we're done with setup",
    "we're all done",
    "skip this step",
    "skipped",
    "let's skip",
    "cài đặt xong",
    "xong rồi",
    "bỏ qua",
    "完了",
    "スキップ",
    "完成",
    "跳过",
    "완료",
    "terminé",
];

/// What a model's turn while `step` waits got wrong (the owner's safety
/// net, 30 Nov), if anything: its words hold none of the step's ask, or
/// claim setup done or skipped, or (`first`, the step's first ask) do not
/// open with its place, "Step n of N". None when the turn is fine.
pub(crate) fn model_turn_misses(
    step: Step,
    words: &str,
    first: Option<(usize, usize)>,
) -> Option<&'static str> {
    let text = words.to_lowercase();
    if DONE_CLAIMS.iter().any(|claim| text.contains(claim)) {
        return Some("claimed setup done or skipped");
    }
    let keys = ask_keys(step);
    if !keys.is_empty() && !keys.iter().any(|key| text.contains(key)) {
        return Some("missed the ask");
    }
    if let Some((at, of)) = first {
        // The step's own number, parsed: run 11 on lamp-9adf took "Step 6
        // of 7: try a skill" for make a skill's first ask ("skill" one of
        // its keys, and "7" in "of 7").
        match step_number_at(&text) {
            Some((_, _, said)) if said == format!("step {at} of {of}") => {}
            Some(_) => return Some("another step's number"),
            None if text.contains(&at.to_string()) && text.contains(&of.to_string()) => {}
            None => return Some("no step n of N"),
        }
    }
    None
}

/// The note for the rest of a turn whose tool call ended its step (run 5
/// on lamp-9adf): one short confirming sentence, no step number, nothing of
/// the next step, which the lamp says itself right after.
pub(crate) const JUST_DONE_NOTE: &str = "(That setup step is done. Say only one short sentence to confirm it, with no step number and nothing about the next step: the lamp says the next step itself, right after you. Never say setup or onboarding is done.)";

/// The note while the walk is paused by voice: nothing asked, never done.
pub(crate) const PAUSED_NOTE: &str = "(Setup is paused, not finished. Answer as usual and don't ask a setup step. Never say setup or onboarding is done, never skip a step. They carry on by saying \"Hey Lamp, carry on\".)";

/// The state lines for `step`, at place `at` of `of` (Wi-Fi counted as the
/// first), in `language`.
pub(crate) fn state_lines(
    step: Step,
    at: usize,
    of: usize,
    language: Option<Language>,
) -> StateLines {
    let name = step_name(step, language);
    let ask = step_ask(step, language);
    let left = of.saturating_sub(at) + 1;
    let mins = minutes(left);
    // "Almost!" only with two steps or fewer left (Fifth's P3 on #8911).
    let near = left <= 2;
    let (which, how_many, done) = match language {
        None => {
            let how_long = if mins == 1 {
                "about a minute".to_owned()
            } else {
                format!("about {} minutes", english(mins, false))
            };
            let how_many = if left == 1 {
                format!("Just this one, about a minute. Right now, {name}: {ask}")
            } else {
                format!(
                    "{} more, {how_long}. Right now, {name}: {ask}",
                    english(left, true)
                )
            };
            (
                format!("We're on step {at} of {of}, {name}: {ask}"),
                how_many,
                format!(
                    "{} Wi-Fi's done, and we're at step {at} of {of}, {name}: {ask}",
                    if near { "Almost!" } else { "Not yet." }
                ),
            )
        }
        Some(Language::Vietnamese) => (
            format!("Mình đang ở bước {at} trên {of}, {name}: {ask}"),
            format!("Còn {left} bước nữa, khoảng {mins} phút. Bây giờ là {name}: {ask}"),
            format!(
                "{} Wi-Fi đã xong, giờ mình ở bước {at} trên {of}, {name}: {ask}",
                if near {
                    "Gần xong rồi!"
                } else {
                    "Chưa xong đâu."
                }
            ),
        ),
        Some(Language::Japanese) => (
            format!("いまはステップ{at}/{of}、{name}です。{ask}"),
            format!("あと{left}ステップ、{mins}分ほどです。いまは{name}：{ask}"),
            format!(
                "{}Wi-Fiは完了、いまはステップ{at}/{of}、{name}です。{ask}",
                if near {
                    "もう少しです！"
                } else {
                    "まだです。"
                }
            ),
        ),
        Some(Language::Chinese) => (
            format!("我们在第{at}步，共{of}步，{name}：{ask}"),
            format!("还有{left}步，大约{mins}分钟。现在是{name}：{ask}"),
            format!(
                "{}Wi-Fi 已完成，我们在第{at}步，共{of}步，{name}：{ask}",
                if near { "快好了！" } else { "还没有。" }
            ),
        ),
        Some(Language::Korean) => (
            format!("지금 {of}단계 중 {at}단계예요: {name}. {ask}"),
            format!("{left}단계 남았어요, {mins}분 정도요. 지금은 {name}: {ask}"),
            format!(
                "{} Wi-Fi는 끝났고, 지금 {of}단계 중 {at}단계예요: {name}. {ask}",
                if near {
                    "거의 다 됐어요!"
                } else {
                    "아직이에요."
                }
            ),
        ),
        Some(Language::French) => {
            let steps = if left == 1 { "étape" } else { "étapes" };
            let minute = if mins == 1 { "minute" } else { "minutes" };
            (
                format!("Nous en sommes à l'étape {at} sur {of}, {name} : {ask}"),
                format!(
                    "Encore {left} {steps}, environ {mins} {minute}. Pour l'instant, {name} : {ask}"
                ),
                format!(
                    "{} Le Wi-Fi est fait, et nous en sommes à l'étape {at} sur {of}, {name} : {ask}",
                    if near { "Presque !" } else { "Pas encore." }
                ),
            )
        }
    };
    let own = |words: String| super::said_as_is(&words).unwrap_or_default();
    StateLines {
        note: String::new(),
        just_done: false,
        away: false,
        step: step.name().to_owned(),
        which: own(which),
        how_many: own(how_many),
        done: own(done),
        waits: false,
        paused: false,
        talk: talk_lines(step, left, language),
        saved_ack: saved_ack(language).to_owned(),
    }
}

/// The face save's ack (run 10 on lamp-9adf: the save's answer was cut by
/// a stray sound, and the next reply asked for the face again).
const SAVED_ACK: &str = "Got it, I'll know you now.";

fn saved_ack(language: Option<Language>) -> &'static str {
    match language {
        None => SAVED_ACK,
        Some(Language::Vietnamese) => "Rồi, giờ mình nhận ra bạn rồi.",
        Some(Language::Japanese) => "わかりました、もう覚えましたよ。",
        Some(Language::Chinese) => "好的，我记住你了。",
        Some(Language::Korean) => "알겠어요, 이제 기억할게요.",
        Some(Language::French) => "C'est noté, je vous reconnaîtrai maintenant.",
    }
}

/// A face `remember_my_face` saved while the walk is under way: until the
/// walk asks its next step, every model reply is the code's fixed ack
/// ([`SAVED_ACK`]), [`MOST_ACKS`] at most (run 12 on lamp-9adf, 30 Nov:
/// the save's answer was cut, and the next reply said "Got it — all set.").
#[cfg(not(test))]
static FACE_JUST_SAVED: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
#[cfg(test)]
thread_local! {
    static FACE_JUST_SAVED: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// No save: 0. Saved, acks said so far: 1 + that count.
fn face_just_saved() -> u8 {
    #[cfg(not(test))]
    return FACE_JUST_SAVED.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    FACE_JUST_SAVED.get()
}

fn set_face_just_saved(value: u8) {
    #[cfg(not(test))]
    FACE_JUST_SAVED.store(value, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    FACE_JUST_SAVED.set(value);
}

/// The most times the fixed save ack replaces a reply after one save.
const MOST_ACKS: u8 = 2;

/// A face was saved by `remember_my_face` with the switch on.
pub(crate) fn face_saved_now() {
    if on() {
        set_face_just_saved(1);
    }
}

/// The most words a model's answer runs to mid-walk past its first
/// sentence (run 32 on lamp-9adf: "What's the weather like today?" got a
/// 21.7 s report, though the note asks for one short sentence).
pub(crate) const MOST_ANSWER_WORDS: usize = 20;

/// What the model's answer mid-walk is cut to (`said`: its pieces so far
/// and their words): None to say `text`; Some(ask) to say nothing more of
/// it but the walk's way back to its step, `ask` (once; empty after).
/// Nothing while paused, between steps, or after a make refused (its why
/// and example are the step's own).
pub(crate) fn answer_capped(text: &str, said: (usize, usize)) -> Option<String> {
    if !on() || !super::under_way_now() || make_refused() {
        return None;
    }
    let lines = state()?;
    if lines.paused || lines.just_done {
        return None;
    }
    // A make running: never its example again (run 50 on lamp-9adf).
    if make_running() {
        return None;
    }
    let (pieces, words) = said;
    let more = text.split_whitespace().count();
    if pieces == 0 || words + more <= MOST_ANSWER_WORDS {
        return None;
    }
    Some(
        super::own_words(&lines.talk.keep_going)
            .unwrap_or_default()
            .to_owned(),
    )
}

/// Whether the walk stopped with nobody in view (run 34 on lamp-9adf:
/// "So", "Okay." and an office's talk were answered to an empty room):
/// only a line naming Lamp is said to it then.
pub(crate) fn away_now() -> bool {
    on() && state().is_some_and(|lines| lines.away && !lines.paused)
}

/// The words a cut line played, told to the walk's runner while the walk
/// is under way (run 38 on lamp-9adf): a part of a walk line that must not
/// repeat is not said again once they cover it.
pub(crate) fn played_posted(said: &str) {
    if !on() || !super::under_way_now() {
        return;
    }
    let said: String = said.chars().take(2_000).collect();
    if let Some(file) = super::file_from_environment()
        && let Err(error) = super::post(&file, &json!({"walk": "played", "said": said}))
    {
        eprintln!("lamp-voice: onboarding: the words a cut line played, not told: {error}");
    }
}

/// Whether a person's line now answers the walk's open step ask (run 38
/// on lamp-9adf): the switch on, the ask waiting with a face in view
/// ([`StateLines::waits`]), not paused, and not another voice's.
pub(crate) fn holds_answer(other_voice: bool) -> bool {
    !other_voice && on() && state().is_some_and(|lines| lines.waits && !lines.paused)
}

/// Lamp's words `text` said in this process: a face question there opens
/// the moment a plain no to it is the walk's ([`talk_words`]; run 49 on
/// lamp-9adf); any other words of Lamp's close it.
pub(crate) fn lamp_said(text: &str) {
    if !on() || text.trim().is_empty() {
        return;
    }
    let asks = crate::known_faces::asks_for_the_face(text);
    with_said(|memory| {
        if asks {
            memory.face_asked = Some(std::time::Instant::now());
        } else if text.contains('?') {
            memory.face_asked = None;
        }
    });
}

/// A make begun while the walk leads "make a skill" (run 50 on lamp-9adf):
/// the runner is told, so no re-ask and no example are said while it runs,
/// and one with no result in [`MAKE_RUNS_US`] closes the step.
pub(crate) fn make_started() {
    if !on() || !super::under_way_now() {
        return;
    }
    if state().is_none_or(|lines| lines.step != Step::MakeSkill.name()) {
        return;
    }
    with_said(|memory| memory.make_running = Some(std::time::Instant::now()));
    if let Some(file) = super::file_from_environment()
        && let Err(error) = super::post(&file, &json!({"walk": "make_started"}))
    {
        eprintln!("lamp-voice: onboarding: a make begun, not told to the walk: {error}");
    }
}

/// Whether a make begun in this process for the walk may still be running
/// (at most [`MAKE_RUNS_US`]).
pub(crate) fn make_running() -> bool {
    with_said(|memory| {
        memory.make_running = memory
            .make_running
            .filter(|at| at.elapsed() < std::time::Duration::from_micros(MAKE_RUNS_US));
        memory.make_running.is_some()
    })
}

/// How long the walk waits on a make with no result before it closes
/// "make a skill" (run 50 on lamp-9adf).
pub(crate) const MAKE_RUNS_US: u64 = 90_000_000;

/// The line that closes "make a skill" on a make still running.
pub(crate) const MAKE_TAKING_LONGER: &str = "(Say only this, nothing before or after it: \"It's taking a bit longer. I'll tell you when it's ready.\")";

/// Whether a wordless cut-in is left quiet, never asked "did anyone say
/// something?" (run 32 on lamp-9adf): the switch on and the walk under
/// way, or its state still held (its done line playing).
pub(crate) fn wordless_quiet() -> bool {
    on() && (super::under_way_now() || state().is_some())
}

/// The walk's own line `text` said by this process, the second route's
/// worker. The walk's runner lives in another process, so what it knows
/// (a later step asked, the name told) reaches this one only through the
/// lines it has said here (run 21 on lamp-9adf: the ack window was closed
/// in the runner's process only, and step 5's first ask was replaced
/// again by "Got it, I'll know you now."):
/// - an own line while a step after "who you are" is the step (its ask)
///   ends the face save's ack window;
/// - the walk's fixed "Tom, can I remember your face? …" keeps the name
///   it asks under, for the name checks ([`who_name_is`]).
pub(crate) fn own_line_said(text: &str) {
    if !on() {
        return;
    }
    set_read_back_owed(false);
    let Some(lines) = state() else {
        return;
    };
    if lines.step != Step::WhoYouAre.name() {
        set_face_just_saved(0);
        set_who_name(None);
        return;
    }
    if let Some((name, _)) = text.split_once(", can I remember your face?") {
        let name = name
            .rsplit(['"', '.', '!', '?'])
            .next()
            .unwrap_or(name)
            .trim();
        if !name.is_empty() && name.split_whitespace().count() <= 3 {
            set_who_name(Some(name.to_owned()));
        }
    }
}

/// Whether `text`, a piece of the model's reply, is (part of) the words
/// the walk's note `line` told it to say exactly: the walk's own line,
/// never replaced or dropped by the walk's guards (run 22 on lamp-9adf:
/// "Step 5 of 7: …" and "Step 6 of 7: …", the walk's own asks, were
/// dropped as a closed step's three times each, and Call Lamp ended
/// `not_available`).
pub(crate) fn walk_quote_holds(line: &str, text: &str) -> bool {
    let fold = |words: &str| -> String {
        words
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect::<String>()
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let said = fold(text);
    if said.split_whitespace().count() < 3 {
        return false;
    }
    ["Say exactly this: \"", "nothing before or after it: \""]
        .iter()
        .filter_map(|lead| line.split_once(lead).map(|(_, rest)| rest))
        .any(|rest| {
            let quote = rest.rsplit_once("\")").map_or(rest, |(quote, _)| quote);
            let quote = quote.split_once("\" ").map_or(quote, |(quote, _)| quote);
            fold(quote).contains(&said)
        })
}

/// The most fixed face questions "who you are" says before it ends done
/// with the name only (run 18 on lamp-9adf: ten in a loop).
pub(crate) const MOST_FACE_REASKS: u8 = 2;

/// The name told in "who you are", as the walk keeps it, while that step
/// is led (run 18 on lamp-9adf): the face question's yes is the name's
/// yes too, though the line that told it left the name checks' window.
#[cfg(not(test))]
static WHO_NAME: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
#[cfg(test)]
thread_local! {
    static WHO_NAME: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn set_who_name(name: Option<String>) {
    #[cfg(not(test))]
    if let Ok(mut kept) = WHO_NAME.lock() {
        *kept = name;
    }
    #[cfg(test)]
    WHO_NAME.with(|kept| *kept.borrow_mut() = name);
}

/// Whether `name` is the name the walk heard in "who you are" now.
pub(crate) fn who_name_is(name: &str) -> bool {
    #[cfg(not(test))]
    let kept = WHO_NAME.lock().ok().and_then(|kept| kept.clone());
    #[cfg(test)]
    let kept = WHO_NAME.with(|kept| kept.borrow().clone());
    on() && kept.is_some_and(|kept| kept.trim().eq_ignore_ascii_case(name.trim()))
}

/// A make refused while "make a skill" is the step: from then on the
/// model's note offers only the fallback example (run 19 on lamp-9adf: the
/// model's answer to a stray line offered "remind me to drink water every
/// 30 minutes" again, the very ask that had just failed).
#[cfg(not(test))]
static MAKE_REFUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
thread_local! {
    static MAKE_REFUSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A plain make read back by the walk itself (run 32 on lamp-9adf: the
/// model said "It's made." before the walk's "I made hourly stand up"):
/// the model's own words are not said until the walk's line is, for
/// [`READ_BACK_WAITS_US`] at most. When it was owed, on the monotonic
/// clock; 0 for none.
#[cfg(not(test))]
static READ_BACK_OWED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(test)]
thread_local! {
    static READ_BACK_OWED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How long the model's words wait for the walk's read-back at most.
const READ_BACK_WAITS_US: u64 = 20_000_000;

pub(crate) fn set_read_back_owed(value: bool) {
    let at = if value {
        lamp_ipc::monotonic_us().max(1)
    } else {
        0
    };
    #[cfg(not(test))]
    READ_BACK_OWED.store(at, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    READ_BACK_OWED.set(at);
}

pub(crate) fn read_back_owed() -> bool {
    #[cfg(not(test))]
    let at = READ_BACK_OWED.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    let at = READ_BACK_OWED.get();
    at != 0 && lamp_ipc::monotonic_us().saturating_sub(at) < READ_BACK_WAITS_US
}

fn set_make_refused(value: bool) {
    #[cfg(not(test))]
    MAKE_REFUSED.store(value, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    MAKE_REFUSED.set(value);
}

fn make_refused() -> bool {
    #[cfg(not(test))]
    return MAKE_REFUSED.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    MAKE_REFUSED.get()
}

/// The step's example in the model's note, and what replaces it once a
/// make was refused.
const MAKE_EXAMPLE: &str = "remind me to drink water every 30 minutes";
const MAKE_FALLBACK_EXAMPLE: &str = "tell me to stand up every hour";
pub(crate) const MAKE_REFUSED_NOTE: &str = "(A make was refused just now: never offer 'remind me to drink water every 30 minutes' again. If you offer an example, offer only: \"Let's try another one, like: tell me to stand up every hour.\")";

/// A step after "who you are" began to be asked: the face save's ack
/// window is over. Runs 15 and 16 on lamp-9adf (30 Nov): the window
/// outlived step 4's own ask, and step 5's first ask, said just after
/// touch closed, was replaced by "Got it, I'll know you now.", so "Step 5
/// of 7" was never said.
pub(crate) fn later_step_asked(step: Step) {
    if step != Step::WhoYouAre {
        set_face_just_saved(0);
        set_who_name(None);
    }
}

/// What a model reply's piece `text` becomes while the walk is under way
/// (`None`: said as it is; `Some(None)`: not said, nor the rest of its
/// reply; `Some(Some(line))`: `line` said in its place, the rest not):
/// - after a face save, until the next step is asked: the code's fixed ack
///   in place of the model's words ([`MOST_ACKS`] times, then nothing);
/// - a piece that names an earlier step's number than the walk's, or the
///   number of the walk's step once that step has closed (run 11 on
///   lamp-9adf: "Step 6 of 7: try a skill ... Blue, as asked." said 0.06 s
///   after try a skill closed, before the walk's state moved on), or that
///   asks for the face once "who you are" is behind (run 10): not said;
/// - a piece that says setup is done ("all set", "you're done", ...) while
///   the walk is on: not said; only the walk's own done line says it.
pub(crate) fn after_its_step(text: &str) -> Option<Option<String>> {
    after_its_step_in(text, |step| {
        super::file_from_environment()
            .and_then(|file| std::fs::read(file).ok())
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .is_some_and(|progress| progress["steps"].get(step).is_some())
    })
}

/// [`after_its_step`] with whether a step (by id) has closed read by
/// `closed`.
pub(crate) fn after_its_step_in(
    text: &str,
    closed: impl Fn(&str) -> bool,
) -> Option<Option<String>> {
    if !on() {
        return None;
    }
    // The walk reads a plain make back itself: the model's words wait.
    if read_back_owed() {
        return Some(None);
    }
    let lines = state()?;
    if lines.paused {
        return None;
    }
    // The save's window ends once the walk asks a step after "who you are".
    let saved = face_just_saved();
    if saved > 0 && !lines.just_done && lines.step != Step::WhoYouAre.name() {
        set_face_just_saved(0);
    } else if saved > 0 {
        if saved > MOST_ACKS {
            return Some(None);
        }
        set_face_just_saved(saved + 1);
        let ack = if lines.saved_ack.is_empty() {
            SAVED_ACK.to_owned()
        } else {
            lines.saved_ack.clone()
        };
        return Some(Some(ack));
    }
    let lower = text.to_lowercase();
    if claims_done(&lower) {
        return Some(None);
    }
    let place = |words: &str| -> Option<usize> {
        let lower = words.to_lowercase();
        let (_, _, said) = step_number_at(&lower)?;
        said.split_whitespace().nth(1)?.parse().ok()
    };
    let now = super::own_words(&lines.which).and_then(place);
    let said = (lower.len() == text.len()).then(|| place(text)).flatten();
    let earlier = matches!((said, now), (Some(said), Some(now)) if said < now);
    let this_closed = said.is_some() && said == now && closed(&lines.step);
    let face_again = asks_face(&lower)
        && ['?', '？'].iter().any(|mark| text.contains(*mark))
        && lines.step != Step::WhoYouAre.name();
    (earlier || this_closed || face_again).then_some(None)
}

/// Words that say setup is done, which only the walk's own done line says
/// while the walk is on (run 12 on lamp-9adf: "Got it — all set." after
/// the face save, step 3 of 7).
const DONE_SAID: [&str; 14] = [
    "all set",
    "you're done",
    "you are done",
    "we're done",
    "we are done",
    "all done",
    "setup is done",
    "setup is complete",
    "setup is finished",
    "setup's done",
    "setup complete",
    "onboarding is done",
    "onboarding is complete",
    "that's everything",
];

fn claims_done(lower: &str) -> bool {
    DONE_SAID.iter().any(|claim| lower.contains(claim))
        || DONE_CLAIMS
            .iter()
            .filter(|claim| {
                !matches!(
                    **claim,
                    "skipped" | "skip this step" | "let's skip" | "bỏ qua" | "スキップ" | "跳过"
                )
            })
            .any(|claim| lower.contains(claim))
}

/// Whether `text`, a model reply's piece, announces a face save before the
/// person's yes, while the walk asks "who you are" (run 10 on lamp-9adf:
/// "Good to meet you, John. Let me remember your face. Can I remember your
/// face, John?"): such a piece is not said, the question is.
pub(crate) fn face_announced(text: &str) -> bool {
    if !on() || text.contains('?') {
        return false;
    }
    let Some(lines) = state() else {
        return false;
    };
    if lines.paused || lines.step != Step::WhoYouAre.name() {
        return false;
    }
    let lower = text.to_lowercase();
    [
        "let me remember your face",
        "i'll remember your face",
        "i will remember your face",
        "let me save your face",
        "let me learn your face",
        // Run 18 on lamp-9adf: "good to meet you, Tom — I'll remember you
        // by face now." before the question.
        "remember you by face",
        "remember you by your face",
        "let me take a look at you",
        "let me have a look at you",
    ]
    .iter()
    .any(|announce| lower.contains(announce))
}

impl StateLines {
    /// The line for `asked`, as a fixed own line.
    pub(crate) fn line(&self, asked: Asked) -> &str {
        match asked {
            Asked::Which => &self.which,
            Asked::HowMany => &self.how_many,
            Asked::Done => &self.done,
        }
    }
}

/// Lowercased words with no punctuation, joined by one space, padded so a
/// phrase matches only whole words.
fn plain(text: &str) -> String {
    let words: Vec<String> = text
        .to_lowercase()
        .replace(['\u{2019}', '`'], "'")
        .split(|c: char| c.is_whitespace() || (c.is_ascii_punctuation() && c != '\''))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    format!(" {} ", words.join(" "))
}

const WHICH: [&str; 9] = [
    "which step",
    "what step",
    "where are we at",
    "where are we now",
    "where were we",
    "what were we doing",
    "what are we doing now",
    "bước mấy",
    "bước nào",
];
/// Asked alone, the whole line: "Where are we?" (not "where are we going").
const WHICH_ALONE: [&str; 2] = ["where are we", "what are we doing"];
const HOW_MANY: [&str; 5] = [
    "how many more",
    "how many steps",
    "how many left",
    "còn mấy bước",
    "còn bao lâu",
];
/// Aimed at setup by their words: "is setup done?" (not "is it finished?"
/// about the skill being made, Fifth's P3 on #8911).
const DONE: [&str; 7] = [
    "is setup done",
    "is the setup done",
    "is onboarding done",
    "is the onboarding done",
    "is setup finished",
    "is the setup finished",
    "setup xong chưa",
];
/// The whole line only: "Are we done?".
const DONE_ALONE: [&str; 4] = [
    "are we done",
    "are we finished",
    "xong chưa",
    "đã xong chưa",
];
/// A state question is a short one (#8871, Seventh's P3 on #8911): a longer
/// line is about something else, and the model's.
const STATE_MOST_WORDS: usize = 7;

/// What `text` asks of where the walk stands, if it asks that: a few plain
/// phrases (#8871), in English and Vietnamese. Anything else is the model's.
pub(crate) fn state_asked(text: &str) -> Option<Asked> {
    let text = plain(text);
    if text.split_whitespace().count() > STATE_MOST_WORDS {
        return None;
    }
    let has = |phrases: &[&str]| {
        phrases
            .iter()
            .any(|phrase| text.contains(&format!(" {phrase} ")))
    };
    let alone = |phrases: &[&str]| phrases.iter().any(|phrase| text == format!(" {phrase} "));
    if has(&HOW_MANY) {
        Some(Asked::HowMany)
    } else if has(&DONE) || alone(&DONE_ALONE) {
        Some(Asked::Done)
    } else if has(&WHICH)
        || WHICH_ALONE
            .iter()
            .any(|phrase| text == format!(" {phrase} "))
    {
        Some(Asked::Which)
    } else {
        None
    }
}

/// The state lines as the walk set them last, in this process: the
/// coordinator's, told to the second route's worker with each line.
#[cfg(not(test))]
static STATE: std::sync::Mutex<Option<StateLines>> = std::sync::Mutex::new(None);
#[cfg(test)]
thread_local! {
    static STATE: std::cell::RefCell<Option<StateLines>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn set_state(lines: Option<StateLines>) {
    // The face save's ack window closes the moment the walk hands out a
    // later step's ask (run 22 on lamp-9adf: it closed only when a model
    // reply passed the guard, so a room line after touch got the ack).
    if lines
        .as_ref()
        .is_some_and(|lines| lines.step != Step::WhoYouAre.name() && !lines.just_done)
    {
        set_face_just_saved(0);
        set_who_name(None);
    }
    // A make refused counts only while "make a skill" is the step.
    if lines
        .as_ref()
        .is_none_or(|lines| lines.step != Step::MakeSkill.name())
    {
        set_make_refused(false);
    }
    #[cfg(not(test))]
    if let Ok(mut state) = STATE.lock() {
        *state = lines;
    }
    #[cfg(test)]
    STATE.with(|state| *state.borrow_mut() = lines);
}

pub(crate) fn state() -> Option<StateLines> {
    #[cfg(not(test))]
    return STATE.lock().ok()?.clone();
    #[cfg(test)]
    STATE.with(|state| state.borrow().clone())
}

/// The words a person's line `said` is answered with while the walk is
/// under way, when it asks where the walk stands: the walk's own line, said
/// as it is, no chat asked.
pub(crate) fn state_words(said: &str) -> Option<String> {
    let asked = state_asked(said)?;
    let lines = state()?;
    super::own_words(lines.line(asked)).map(str::to_owned)
}

// What the person may say to the walk itself, answered by the walk's own
// lines in the second route's worker, no chat asked (#8871 phase 2): their
// impatience, "what do I do?", a skip, a pause, carrying on and starting
// over. Each carries the step's ask again, so the walk never loses them.

/// The pleading lines for impatience, the owner's (#8871): gentle, under
/// ~15 words, `{n}` the steps left, rotated so none is said twice in a row.
const PLEAS_EN: [&str; 3] = [
    "I know, sorry it's taking a bit! Just {n} more, I promise. It'll help me really get you.",
    "Please bear with me, only {n} steps left. After this, I'll know how to help you best.",
    "Almost done, I promise! {n} more and we're friends for real.",
];
const LAST_PLEA_EN: &str = "This is the last one, I promise! Then I'm all yours.";

fn pleas(language: Option<Language>) -> ([&'static str; 3], &'static str) {
    match language {
        None => (PLEAS_EN, LAST_PLEA_EN),
        Some(Language::Vietnamese) => (
            [
                "Mình biết, xin lỗi hơi lâu! Chỉ còn {n} bước thôi, hứa đấy. Để mình hiểu bạn hơn.",
                "Bạn chờ mình chút nhé, chỉ còn {n} bước. Xong rồi mình sẽ giúp bạn tốt nhất.",
                "Sắp xong rồi, hứa đấy! Thêm {n} bước nữa là mình thành bạn thật sự.",
            ],
            "Đây là bước cuối rồi, hứa đấy! Xong là mình ở đây vì bạn.",
        ),
        Some(Language::Japanese) => (
            [
                "ごめんなさい、少しかかりますね！あと{n}つだけ、約束します。あなたをよく知るためです。",
                "もう少しだけ付き合ってください、あと{n}ステップです。終わればいちばんお役に立てます。",
                "もうすぐです、約束します！あと{n}つで、本当の友だちです。",
            ],
            "これが最後です、約束します！そのあとはあなたのためだけです。",
        ),
        Some(Language::Chinese) => (
            [
                "我知道，抱歉要花点时间！只剩{n}步了，我保证。这样我才能真正懂你。",
                "请再忍耐一下，只剩{n}步。之后我就知道怎么最好地帮你。",
                "快好了，我保证！再{n}步，我们就是真正的朋友了。",
            ],
            "这是最后一步了，我保证！然后我就全听你的。",
        ),
        Some(Language::Korean) => (
            [
                "알아요, 좀 오래 걸려서 미안해요! {n}단계만 더요, 약속해요. 당신을 잘 알게 돼요.",
                "조금만 참아 주세요, {n}단계 남았어요. 끝나면 제일 잘 도와드릴 수 있어요.",
                "거의 다 됐어요, 약속해요! {n}단계만 더 하면 진짜 친구예요.",
            ],
            "이게 마지막이에요, 약속해요! 그다음엔 다 당신 거예요.",
        ),
        Some(Language::French) => (
            [
                "Je sais, désolée, ça prend un peu de temps ! Plus que {n}, promis. Ça m'aidera à vraiment vous connaître.",
                "Encore un peu de patience, plus que {n} étapes. Après, je saurai vous aider au mieux.",
                "Presque fini, promis ! Encore {n} et on est vraiment amis.",
            ],
            "C'est la dernière, promis ! Ensuite, je suis toute à vous.",
        ),
    }
}

/// The step's ask as its own sentence, first letter up: "Pet my head."
fn ask_sentence(step: Step, language: Option<Language>) -> String {
    let ask = step_ask(step, language);
    let mut chars = ask.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The walk's own lines for what the person says to it, from its real
/// state, each with the step's ask: sent with [`StateLines`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TalkLines {
    /// The pleading answers to impatience, rotated.
    pub pleas: Vec<String>,
    /// "What do I do?": the ask, plainly.
    pub what: String,
    /// A skip asked: "This one's needed. Let's try once more." and the ask.
    pub needed: String,
    /// The one confirm before pausing: "Pause setup for now? Just say yes."
    pub pause_ask: String,
    /// Paused: "Okay, paused. Say 'Hey Lamp, carry on' when you're ready."
    pub paused: String,
    /// Not paused after all: "Great, let's keep going." and the ask.
    pub keep_going: String,
    /// The one confirm before starting over.
    pub over_ask: String,
    /// Starting over: "Okay, let's start from the beginning."
    pub over: String,
    /// Carrying on from a pause: "Great, let's carry on."
    pub carry_on: String,
    /// A clear decline of the name (the owner, 29 Nov): "That's okay,
    /// I'll call you friend." and the face question.
    #[serde(default)]
    pub friend: String,
    /// A hold asked ("wait"; run 32 on lamp-9adf): "Sure, take your time."
    #[serde(default)]
    pub hold: String,
    /// A no to the face question (run 49 on lamp-9adf): "That's fine. I'll
    /// just remember your name."
    #[serde(default)]
    pub face_no: String,
}

/// [`TalkLines::face_no`] in `language`.
fn face_no_line(language: Option<Language>) -> &'static str {
    match language {
        None => "That's fine. I'll just remember your name.",
        Some(Language::Vietnamese) => "Không sao. Mình chỉ nhớ tên bạn thôi.",
        Some(Language::Japanese) => "大丈夫です。お名前だけ覚えておきますね。",
        Some(Language::Chinese) => "没关系。我只记住你的名字。",
        Some(Language::Korean) => "괜찮아요. 이름만 기억할게요.",
        Some(Language::French) => "Pas de souci. Je retiens juste votre prénom.",
    }
}

/// [`TalkLines::hold`] in `language`.
fn hold_line(language: Option<Language>) -> &'static str {
    match language {
        None => "Sure, take your time.",
        Some(Language::Vietnamese) => "Được, cứ từ từ nhé.",
        Some(Language::Japanese) => "はい、ゆっくりどうぞ。",
        Some(Language::Chinese) => "好的，不着急。",
        Some(Language::Korean) => "네, 천천히 하세요.",
        Some(Language::French) => "Bien sûr, prenez votre temps.",
    }
}

/// [`TalkLines`] for `step`, with `left` steps left (it counted), in
/// `language`.
pub(crate) fn talk_lines(step: Step, left: usize, language: Option<Language>) -> TalkLines {
    let ask = ask_sentence(step, language);
    let (three, last) = pleas(language);
    let pleas: Vec<String> = if left <= 1 {
        vec![format!("{last} {ask}")]
    } else {
        three
            .iter()
            .map(|plea| format!("{} {ask}", plea.replace("{n}", &left.to_string())))
            .collect()
    };
    let (what, needed, pause_ask, paused, keep_going, over_ask, over, carry_on) = match language {
        None => (
            format!("Right now, just this: {ask}"),
            format!("This one's needed. Let's try once more. {ask}"),
            "Pause setup for now? Just say yes.".to_owned(),
            "Okay, paused. Say 'Hey Lamp, carry on' when you're ready.".to_owned(),
            format!("Great, let's keep going. {ask}"),
            "Start setup over from the beginning? Just say yes.".to_owned(),
            "Okay, let's start from the beginning.".to_owned(),
            "Great, let's carry on.".to_owned(),
        ),
        Some(Language::Vietnamese) => (
            format!("Bây giờ chỉ cần: {ask}"),
            format!("Bước này cần làm. Mình thử lại nhé. {ask}"),
            "Tạm dừng cài đặt nhé? Chỉ cần nói có.".to_owned(),
            "Được, tạm dừng. Khi nào sẵn sàng, nói 'Hey Lamp, tiếp tục' nhé.".to_owned(),
            format!("Tốt quá, mình tiếp nhé. {ask}"),
            "Làm lại cài đặt từ đầu nhé? Chỉ cần nói có.".to_owned(),
            "Được, mình bắt đầu lại từ đầu.".to_owned(),
            "Tốt quá, mình tiếp tục nhé.".to_owned(),
        ),
        Some(Language::Japanese) => (
            format!("いまはこれだけです：{ask}"),
            format!("これは必要なステップです。もう一度やってみましょう。{ask}"),
            "セットアップをいったん止めますか？「はい」と言ってください。".to_owned(),
            "わかりました、止めますね。準備ができたら「Hey Lamp、続けて」と言ってください。"
                .to_owned(),
            format!("よかった、続けましょう。{ask}"),
            "セットアップを最初からやり直しますか？「はい」と言ってください。".to_owned(),
            "わかりました、最初から始めましょう。".to_owned(),
            "よかった、続けましょう。".to_owned(),
        ),
        Some(Language::Chinese) => (
            format!("现在只要：{ask}"),
            format!("这一步是必须的。我们再试一次。{ask}"),
            "先暂停设置吗？说“是”就行。".to_owned(),
            "好的，已暂停。准备好了就说“Hey Lamp，继续”。".to_owned(),
            format!("太好了，我们继续。{ask}"),
            "要从头重新设置吗？说“是”就行。".to_owned(),
            "好的，我们从头开始。".to_owned(),
            "太好了，我们继续吧。".to_owned(),
        ),
        Some(Language::Korean) => (
            format!("지금은 이것만 하면 돼요: {ask}"),
            format!("이 단계는 꼭 필요해요. 한 번 더 해 봐요. {ask}"),
            "설정을 잠시 멈출까요? '네'라고만 하세요.".to_owned(),
            "알겠어요, 멈췄어요. 준비되면 'Hey Lamp, 계속해'라고 하세요.".to_owned(),
            format!("좋아요, 계속해요. {ask}"),
            "설정을 처음부터 다시 할까요? '네'라고만 하세요.".to_owned(),
            "알겠어요, 처음부터 시작해요.".to_owned(),
            "좋아요, 계속해요.".to_owned(),
        ),
        Some(Language::French) => (
            format!("Pour l'instant, juste ceci : {ask}"),
            format!("Celle-ci est nécessaire. Essayons encore une fois. {ask}"),
            "Mettre la configuration en pause ? Dites simplement oui.".to_owned(),
            "D'accord, en pause. Dites « Hey Lamp, on continue » quand vous êtes prêt.".to_owned(),
            format!("Super, on continue. {ask}"),
            "Recommencer la configuration depuis le début ? Dites simplement oui.".to_owned(),
            "D'accord, on recommence depuis le début.".to_owned(),
            "Super, on continue.".to_owned(),
        ),
    };
    let own = |words: String| super::said_as_is(&words).unwrap_or_default();
    TalkLines {
        pleas: pleas.into_iter().map(own).collect(),
        what: own(what),
        needed: own(needed),
        pause_ask: own(pause_ask),
        paused: own(paused),
        keep_going: own(keep_going),
        over_ask: own(over_ask),
        over: own(over),
        carry_on: own(carry_on),
        friend: own(friend_line(language).to_owned()),
        hold: own(hold_line(language).to_owned()),
        face_no: own(face_no_line(language).to_owned()),
    }
}

/// The line for a clear decline of the name (the owner's call on #8929, 29
/// Nov): taken at once, Lamp calls them "friend" and still asks for the
/// face, in words the setup save takes a yes to.
fn friend_line(language: Option<Language>) -> &'static str {
    match language {
        None => {
            "That's okay, I'll call you friend. Can I remember your face? Then I'll know it's you. It stays on this lamp."
        }
        Some(Language::Vietnamese) => {
            "Không sao, mình sẽ gọi bạn là 'bạn' nhé. Mình nhớ khuôn mặt bạn được không? Vậy mình sẽ biết là bạn. Nó chỉ ở trên đèn này."
        }
        Some(Language::Japanese) => {
            "大丈夫です、「フレンド」と呼びますね。お顔を覚えてもいいですか？あなただとわかるようになります。このLampの中だけに残ります。"
        }
        Some(Language::Chinese) => {
            "没关系，我就叫你“朋友”吧。我可以记住你的脸吗？这样我就知道是你。它只留在这盏灯上。"
        }
        Some(Language::Korean) => {
            "괜찮아요, '친구'라고 부를게요. 얼굴을 기억해도 될까요? 당신인 걸 알 수 있어요. 이 램프에만 남아요."
        }
        Some(Language::French) => {
            "Pas de souci, je vous appellerai « ami ». Puis-je retenir votre visage ? Je saurai que c'est vous. Il reste sur cette lampe."
        }
    }
}

/// The name a declined name is kept as, in `language`.
pub(crate) fn friend_name(language: Option<Language>) -> &'static str {
    match language {
        None => "Friend",
        Some(Language::Vietnamese) => "Bạn",
        Some(Language::Japanese) => "フレンド",
        Some(Language::Chinese) => "朋友",
        Some(Language::Korean) => "친구",
        Some(Language::French) => "Ami",
    }
}

/// A clear decline of the name, the whole of a short line's point: "I
/// don't want to say", "no name", "skip my name". A vague answer or
/// silence is not one; those keep the coached re-asks.
const DECLINES_NAME: [&str; 12] = [
    "i don't want to say",
    "i dont want to say",
    "i'd rather not say",
    "rather not say",
    "no name",
    "skip my name",
    "skip the name",
    "i don't want to give my name",
    "i don't want to tell you my name",
    "not telling you my name",
    "không muốn nói tên",
    "bỏ qua tên",
];

pub(crate) fn declines_name(text: &str) -> bool {
    let text = plain(text);
    text.split_whitespace().count() <= 10
        && DECLINES_NAME
            .iter()
            .any(|phrase| text.contains(&format!(" {phrase} ")))
}

/// What a person's line says to the walk itself (#8871 phase 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Talk {
    Impatient,
    What,
    Skip,
    Pause,
    CarryOn,
    StartOver,
    /// "Wait", "hold on", "one sec", the whole line (run 32 on lamp-9adf):
    /// the walk holds its asks quietly until they speak again or
    /// [`HOLD_FOR`] passes.
    Hold,
}

/// A hold asked, the whole line, after "hey lamp" at most.
const HOLD_ALONE: [&str; 16] = [
    "wait",
    "wait a sec",
    "wait a second",
    "wait a minute",
    "hold on",
    "hang on",
    "one sec",
    "one second",
    "just a sec",
    "just a second",
    "give me a sec",
    "give me a second",
    "a moment",
    "one moment",
    "đợi chút",
    "chờ chút",
];

/// How long a hold ("wait") keeps the walk's asks back at most.
pub(crate) const HOLD_FOR: std::time::Duration = std::time::Duration::from_secs(60);

/// Impatience, the whole line: "How long?" (not "how long the pasta cooks").
const IMPATIENT_ALONE: [&str; 6] = [
    "how long",
    "how much longer",
    "how long is this",
    "how long will this take",
    "how long does this take",
    "is it much longer",
];
const IMPATIENT: [&str; 15] = [
    "taking forever",
    "taking so long",
    "takes forever",
    "takes so long",
    "is this necessary",
    "is this really necessary",
    "do we have to",
    "do i have to",
    "i'm bored",
    "im bored",
    "this is boring",
    "can we skip this",
    "too long",
    "lâu quá",
    "chán quá",
];
const WHAT: [&str; 7] = [
    "what do i do",
    "what should i do",
    "what do you want me to do",
    "what do i need to do",
    "what now",
    "tôi phải làm gì",
    "làm gì bây giờ",
];
/// A skip, the whole line: "skip", "skip it", "next".
const SKIP_ALONE: [&str; 7] = [
    "skip",
    "skip it",
    "skip that",
    "next",
    "next step",
    "bỏ qua",
    "qua bước",
];
const PAUSE: [&str; 13] = [
    "let's pause",
    "lets pause",
    "pause setup",
    "pause the setup",
    "not now",
    "i'm busy",
    "im busy",
    "i'm done",
    "im done",
    "stop setup",
    "stop the setup",
    "let's stop",
    "để sau",
];
const CARRY_ON: [&str; 9] = [
    "carry on",
    "let's continue",
    "lets continue",
    "continue",
    "let's go on",
    "go on",
    "resume",
    "i'm back",
    "tiếp tục",
];
const START_OVER: [&str; 7] = [
    "start over",
    "start again",
    "start from the beginning",
    "from the beginning",
    "restart setup",
    "restart the setup",
    "làm lại từ đầu",
];

/// What `text` says to the walk itself, if anything: a few plain phrases,
/// in English and Vietnamese. Anything else is the model's. "Carry on"
/// counts only while `paused`; a pause only while not.
pub(crate) fn talk_asked(text: &str, paused: bool) -> Option<Talk> {
    let text = plain(text);
    let has = |phrases: &[&str]| {
        phrases
            .iter()
            .any(|phrase| text.contains(&format!(" {phrase} ")))
    };
    // Impatience and "what do I do?" open the line, after the name or a
    // filler at most, in a short one (the Reviewer-lead's P3 on #8929):
    // "I asked her what do I do about it" is the model's.
    let opened = {
        let mut rest = text.as_str();
        for lead in [
            " hey lamp",
            " lamp",
            " ugh",
            " um",
            " so",
            " ok",
            " okay",
            " wait",
            " oh",
        ] {
            if let Some(after) = rest.strip_prefix(lead)
                && after.starts_with(' ')
            {
                rest = after;
            }
        }
        rest.to_owned()
    };
    // The phrase within its first words ("this is taking forever"), not
    // told of later in a line ("my friend said this is taking forever").
    let opens = |phrases: &[&str]| {
        opened.split_whitespace().count() <= TALK_MOST_WORDS
            && phrases.iter().any(|phrase| {
                opened
                    .find(&format!(" {phrase} "))
                    .is_some_and(|at| opened[..at].split_whitespace().count() <= 2)
            })
    };
    let bare = [" hey lamp", " lamp"]
        .iter()
        .find_map(|lead| text.strip_prefix(lead).filter(|rest| rest.starts_with(' ')))
        .unwrap_or(&text);
    let bare = bare
        .strip_suffix(" please ")
        .map_or(bare.to_owned(), |rest| format!("{rest} "));
    if has(&START_OVER) {
        Some(Talk::StartOver)
    } else if !paused
        && HOLD_ALONE
            .iter()
            .any(|phrase| bare == format!(" {phrase} "))
    {
        Some(Talk::Hold)
    } else if paused {
        has(&CARRY_ON).then_some(Talk::CarryOn)
    } else if has(&PAUSE) {
        Some(Talk::Pause)
    } else if SKIP_ALONE
        .iter()
        .any(|phrase| text == format!(" {phrase} ") || text == format!(" {phrase} please "))
    {
        Some(Talk::Skip)
    } else if opens(&IMPATIENT)
        || IMPATIENT_ALONE
            .iter()
            .any(|phrase| text == format!(" {phrase} "))
    {
        Some(Talk::Impatient)
    } else if opens(&WHAT) {
        Some(Talk::What)
    } else {
        None
    }
}

/// The most words a line of impatience or "what do I do?" has.
const TALK_MOST_WORDS: usize = 8;

/// A confirm the walk asked and waits for (pause, start over), in this
/// process, with when it was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Confirm {
    Pause,
    StartOver,
}

/// How long a confirm waits for its yes.
const CONFIRM_FOR: std::time::Duration = std::time::Duration::from_secs(30);

/// The worker's memory of the walk's talk: the last plea said (never twice
/// in a row) and a confirm waiting.
#[derive(Default)]
struct Said {
    last_plea: Option<usize>,
    confirm: Option<(Confirm, std::time::Instant)>,
    /// The face question asked after a declined name: its yes keeps the
    /// face under [`friend_name`] ([`friend_face_yes`]).
    friend_face: Option<std::time::Instant>,
    /// When Lamp last asked the face question in this process, its words
    /// said (run 49 on lamp-9adf): a plain no just after it ends the step
    /// with the name only ([`talk_words`]).
    face_asked: Option<std::time::Instant>,
    /// A hold ("wait") asked, when: "let's continue" then carries on.
    held: Option<std::time::Instant>,
    /// A make begun for the walk, when (run 50 on lamp-9adf).
    make_running: Option<std::time::Instant>,
}

/// Whether `said` is a yes to the face question asked after a declined
/// name (the owner's call, 29 Nov), within [`CONFIRM_FOR`]: the setup save
/// keeps the face under [`friend_name`]. Taken once.
pub(crate) fn friend_face_yes(said: &str) -> bool {
    on() && crate::services::plain_yes(said)
        && with_said(|memory| {
            memory
                .friend_face
                .take()
                .is_some_and(|at| at.elapsed() <= CONFIRM_FOR)
        })
}

fn with_said<T>(apply: impl FnOnce(&mut Said) -> T) -> T {
    #[cfg(test)]
    {
        thread_local! {
            static SAID: std::cell::RefCell<Said> = std::cell::RefCell::new(Said::default());
        }
        SAID.with(|said| apply(&mut said.borrow_mut()))
    }
    #[cfg(not(test))]
    {
        static SAID: std::sync::Mutex<Option<Said>> = std::sync::Mutex::new(None);
        let mut said = SAID
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        apply(said.get_or_insert_with(Said::default))
    }
}

/// The words a person's line `said` is answered with when it talks to the
/// walk itself, with the switch on and the walk under way (#8871 phase
/// 2), and what the runner is told through `post` (a pause, carrying on,
/// starting over). The walk's own lines, said as they are; none for any
/// other line.
pub(crate) fn talk_words(said: &str, post: impl FnOnce(&Value)) -> Option<String> {
    if !on() {
        return None;
    }
    let lines = state()?;
    let talk = &lines.talk;
    let own = |line: &str| super::own_words(line).map(str::to_owned);
    // A confirm waiting: its yes does it, its no goes on.
    let waiting = with_said(|memory| {
        let waiting = memory
            .confirm
            .filter(|(_, at)| at.elapsed() <= CONFIRM_FOR)
            .map(|(confirm, _)| confirm);
        memory.confirm = None;
        waiting
    });
    if let Some(confirm) = waiting {
        if crate::services::plain_yes(said) {
            return match confirm {
                Confirm::Pause => {
                    post(&json!({"walk": "pause"}));
                    own(&talk.paused)
                }
                Confirm::StartOver => {
                    post(&json!({"redo": true}));
                    own(&talk.over)
                }
            };
        }
        if crate::services::plain_no(said) {
            return own(&talk.keep_going);
        }
    }
    // Paused, the only question Lamp asked is whether to carry on.
    if lines.paused && crate::services::plain_yes(said) {
        post(&json!({"walk": "resume"}));
        return own(&talk.carry_on);
    }
    // A no to the face question just asked (run 49 on lamp-9adf: "No." got
    // the name asked again and then the face again): the name only, the
    // step closed, no second face ask.
    let face_asked = with_said(|memory| {
        memory
            .face_asked
            .take()
            .is_some_and(|at| at.elapsed() <= CONFIRM_FOR)
    });
    if face_asked
        && !lines.paused
        && lines.step == Step::WhoYouAre.name()
        && crate::services::plain_no(said)
        && !talk.face_no.is_empty()
    {
        post(&json!({"walk": "face_no"}));
        return own(&talk.face_no);
    }
    // A clear decline of the name, while "who you are" asks it (the
    // owner's call, 29 Nov): taken at once.
    if !lines.paused && lines.step == Step::WhoYouAre.name() && declines_name(said) {
        post(&json!({"walk": "no_name"}));
        with_said(|memory| memory.friend_face = Some(std::time::Instant::now()));
        return own(&talk.friend);
    }
    let held = with_said(|memory| {
        memory.held = memory.held.filter(|at| at.elapsed() <= HOLD_FOR);
        memory.held.is_some()
    });
    if held && !lines.paused && talk_asked(said, true) == Some(Talk::CarryOn) {
        // On from a hold: one short ask.
        with_said(|memory| memory.held = None);
        post(&json!({"walk": "resume"}));
        return own(&talk.keep_going);
    }
    match talk_asked(said, lines.paused)? {
        Talk::Impatient => {
            let at = with_said(|memory| {
                let count = talk.pleas.len().max(1);
                let next = memory.last_plea.map_or(0, |last| (last + 1) % count);
                memory.last_plea = Some(next);
                next
            });
            talk.pleas.get(at).and_then(|line| own(line))
        }
        Talk::What => own(&talk.what),
        Talk::Skip => own(&talk.needed),
        Talk::Pause => {
            with_said(|memory| {
                memory.confirm = Some((Confirm::Pause, std::time::Instant::now()));
            });
            own(&talk.pause_ask)
        }
        Talk::StartOver => {
            with_said(|memory| {
                memory.confirm = Some((Confirm::StartOver, std::time::Instant::now()));
            });
            own(&talk.over_ask)
        }
        Talk::CarryOn => {
            post(&json!({"walk": "resume"}));
            own(&talk.carry_on)
        }
        Talk::Hold => {
            with_said(|memory| memory.held = Some(std::time::Instant::now()));
            post(&json!({"walk": "hold"}));
            own(&talk.hold)
        }
    }
}

/// A redo of the whole setup asked of the model while the walk is under
/// way (the Reviewer-lead's item 3 on #8929): never done at once, but
/// asked once, "Start setup over from the beginning? Just say yes.", the
/// person's yes then starting it over ([`talk_words`]). None outside the
/// walk.
pub(crate) fn ask_start_over() -> Option<Value> {
    if !on() {
        return None;
    }
    let lines = state()?;
    with_said(|memory| {
        memory.confirm = Some((Confirm::StartOver, std::time::Instant::now()));
    });
    let ask = super::own_words(&lines.talk.over_ask).unwrap_or_default();
    Some(json!({
        "ok": true,
        "note": format!("Nothing is redone yet. Say only this: \"{ask}\" The lamp starts over on their yes."),
    }))
}

/// The one offer to carry on when the person is back in view after a
/// pause (#8871): "Shall we carry on? We were at Touch.", in `language`.
pub(crate) fn carry_on_offer(step: Step, language: Option<Language>) -> String {
    let name = step_name(step, language);
    let line = match language {
        None => format!("Shall we carry on? We were at {name}."),
        Some(Language::Vietnamese) => format!("Mình tiếp tục nhé? Lúc nãy mình đang ở {name}."),
        Some(Language::Japanese) => format!("続けましょうか？{name}のところでした。"),
        Some(Language::Chinese) => format!("我们继续吗？刚才到了{name}。"),
        Some(Language::Korean) => format!("계속할까요? {name}까지 했어요."),
        Some(Language::French) => format!("On continue ? On en était à {name}."),
    };
    format!("(Say only this, nothing before or after it: \"{line}\")")
}

/// [`talk_words`] in the worker's process, posting to the runner's
/// mailbox (`LAMP_ONBOARDING_FILE`).
pub(crate) fn talk_words_posted(said: &str) -> Option<String> {
    talk_words(said, |line| {
        if let Some(file) = super::file_from_environment() {
            let _ = super::post(&file, line);
        }
    })
}

/// The step the walk leads now, as its file at `file` shows: the first of
/// `order` with no outcome; or, past the walk, a `later` step offered again
/// in the last 10 minutes. None without the file, the order or the switch.
pub(crate) fn led_now(file: &Path, order: Option<&[Step]>) -> Option<Step> {
    let order = order?;
    let progress: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    let steps = progress["steps"].as_object()?;
    if let Some(step) = order.iter().find(|step| !steps.contains_key(step.name())) {
        return Some(*step);
    }
    let now_s = super::unix_ms() / 1_000;
    order.iter().copied().find(|step| {
        let kept = &steps[step.name()];
        kept["later"] == true
            && kept["later_offers"]
                .as_u64()
                .is_some_and(|offers| offers > 0)
            && kept["offered_at_unix_s"]
                .as_u64()
                .is_some_and(|at| now_s.saturating_sub(at) < 600)
    })
}

/// Whether a lamp's line (lowercased) asks about the person's face, in any
/// language the walk speaks.
pub(crate) fn asks_face(said: &str) -> bool {
    ["face", "khuôn mặt", "顔", "脸", "얼굴", "visage"]
        .iter()
        .any(|key| said.contains(key))
}

/// The face question with the name read back in it, one line (the owner,
/// 30 Nov: "John, can I remember your face? Then I'll know it's you. It
/// stays on this lamp."; one yes covers both). English only: in another
/// language the walk's own translated [`FACE_ASK`].
pub(crate) fn face_ask_named(name: Option<&str>, language: Option<Language>) -> String {
    match name.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) if language.is_none() => {
            FACE_ASK.replacen("\"Can I remember", &format!("\"{name}, can I remember"), 1)
        }
        _ => FACE_ASK.to_owned(),
    }
}

/// A name as said back: each word's first letter a capital ("greg" read
/// lowercased is "Greg").
pub(crate) fn name_cased(name: &str) -> String {
    name.split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The steps the lamp leads with its own prompts and evidence ("where you
/// sit", "touch", "how you sound"; run 8 on lamp-9adf): the safety net
/// never re-asks them, and the model never says their step number.
pub(crate) fn code_led(step: Step) -> bool {
    matches!(step, Step::WhereYouSit | Step::Touch | Step::HowYouSound)
}

/// `text` without a "Step n of N" (or "We're on step n of N, <name>:")
/// that `line` does not carry itself: said once, in the step's first line
/// (run 8 on lamp-9adf: the model opened "Step 5 of 7: just say 'Hey
/// Lamp'" twice more within the step).
pub(crate) fn without_step_number(text: &str, line: &str) -> String {
    let lower = text.to_lowercase();
    // Lowercasing keeps byte offsets only when lengths match; else as is.
    if lower.len() != text.len() {
        return text.to_owned();
    }
    let Some((mut start, mut end, said)) = step_number_at(&lower) else {
        return text.to_owned();
    };
    // Kept only in a line the walk gave to say exactly, which carries it
    // (a person's turn's line also holds the walk's note, which names it).
    let exact = line.contains("Say exactly this") || line.contains("Say only this");
    if exact && line.to_lowercase().contains(&said) {
        return text.to_owned();
    }
    for opener in ["we're on ", "we are on "] {
        if let Some(before) = lower[..start].strip_suffix(opener) {
            start = before.len();
        }
    }
    if lower[end..].starts_with(", the last one") {
        end += ", the last one".len();
    }
    // A step name after a comma ("step 5 of 7, Call Lamp: ") goes too.
    if let Some(comma) = lower[end..].strip_prefix(", ")
        && let Some(colon) = comma.find(':')
        && comma[..colon].split_whitespace().count() <= 4
    {
        end += 2 + colon;
    }
    let tail =
        text[end..].trim_start_matches([':', '.', ',', ';', '-', '\u{2014}', '\u{2013}', ' ']);
    let head = text[..start].trim_end();
    if !head.is_empty() && !head.ends_with(['.', '?', '!']) {
        return format!("{head} {tail}");
    }
    let mut chars = tail.chars();
    let first: String = chars
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    let tail = format!("{first}{}", chars.as_str());
    if head.is_empty() {
        tail
    } else {
        format!("{head} {tail}")
    }
}

/// Where "step <n> of <m>" is in `lower`: its start, end and words.
fn step_number_at(lower: &str) -> Option<(usize, usize, String)> {
    let mut from = 0;
    while let Some(found) = lower[from..].find("step ") {
        let start = from + found;
        let rest = &lower[start + 5..];
        let at: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if !at.is_empty()
            && let Some(after) = rest[at.len()..].strip_prefix(" of ")
        {
            let of: String = after.chars().take_while(char::is_ascii_digit).collect();
            if !of.is_empty() {
                let end = start + 5 + at.len() + 4 + of.len();
                return Some((start, end, format!("step {at} of {of}")));
            }
        }
        from = start + 5;
    }
    None
}

/// The most words of a call misheard while "how you sound" waits.
const MOST_MISHEARD_CALL_WORDS: usize = 3;

/// A short line the detector heard the name in while "how you sound" waits
/// for a call, its words misheard (run 5 on lamp-9adf: "Hey, ma'am." got
/// the model's "Step 5 of 7. Yes?"): with the switch on it is the step's
/// try alone, never a turn.
pub(crate) fn misheard_call(text: &str, called: bool) -> bool {
    called
        && on()
        && !text.trim().is_empty()
        && text.split_whitespace().count() <= MOST_MISHEARD_CALL_WORDS
        // "Lamp, pause setup" stays the walk's, never a try.
        && talk_asked(text, false).is_none()
        && talk_asked(text, true).is_none()
        && state_asked(text).is_none()
}

/// What the model is told for a reminder called while the walk leads "make
/// a skill" (run 5 on lamp-9adf, step 7: "remind me to drink water every 30
/// minutes" answered with `repeat_reminder`, so the step had no evidence).
pub(crate) const MAKE_NOT_REMINDER: &str = "Nothing was set: this is setup's make-a-skill step, \
     so this ask is made as a skill. Call make_skill now with the person's own words, and say \
     nothing before it.";

/// The reminders a "make a skill" ask is steered away from.
const REMINDER_CALLS: [&str; 2] = ["set_reminder", "repeat_reminder"];

/// The request whose reminder was last steered to `make_skill`: once a
/// request, so a second call in the same request (the person said they
/// want only a reminder) runs.
static STEERED_REQUEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A reminder from the person's own line while the walk leads "make a
/// skill", with the switch on: refused once in its request, the model told
/// to call `make_skill` with the same words ([`MAKE_NOT_REMINDER`]), so the
/// owner's "make one skill" gets its evidence.
pub(crate) fn reminder_in_make(name: &str, heard: bool, request: u64) -> Option<Value> {
    if !heard || !REMINDER_CALLS.contains(&name) || !on() || !super::under_way_now() {
        return None;
    }
    let file = super::file_from_environment()?;
    reminder_in_make_at(&file, super::installed_order(), name, heard, request)
}

/// [`reminder_in_make`] on a given progress file and order.
pub(crate) fn reminder_in_make_at(
    file: &Path,
    order: Option<&[Step]>,
    name: &str,
    heard: bool,
    request: u64,
) -> Option<Value> {
    use std::sync::atomic::Ordering;
    if !heard || !REMINDER_CALLS.contains(&name) || led_now(file, order) != Some(Step::MakeSkill) {
        return None;
    }
    if STEERED_REQUEST.swap(request, Ordering::Relaxed) == request {
        return None;
    }
    eprintln!(
        "lamp-voice: onboarding: {name} during \"make a skill\": steered to make_skill (request {request})"
    );
    Some(json!({ "error": MAKE_NOT_REMINDER }))
}

/// A call the provider worker ran (#8871), with the switch on: a light call
/// or a skill made and put on, from the person's own line (`heard`), is the
/// new steps' evidence, posted to the runner's mailbox, which takes it only
/// while it leads that step. While the walk leads "make a skill", the
/// make's answer to the model is changed: a skill made is read back by the
/// walk itself, and one refused gets one simpler example.
pub(crate) fn tool_ran(
    file: &Path,
    order: Option<&[Step]>,
    name: &str,
    heard: bool,
    told: &mut Value,
) {
    if !heard || told.get("error").is_some() && name != crate::made_skill::MAKE {
        return;
    }
    if is_light_call(name) && told.get("error").is_none() {
        let line = json!({"step": TRY_SKILL, "outcome": "done", "by": name});
        if let Err(error) = super::post(file, &line) {
            eprintln!(
                "lamp-voice: onboarding: a light call, not noted for \"try a skill\": {error}"
            );
        }
        return;
    }
    if name != crate::made_skill::MAKE {
        return;
    }
    let leading = led_now(file, order) == Some(Step::MakeSkill);
    with_said(|memory| memory.make_running = None);
    // A skill with code of its own, put on at its later yes (Fifth's P2-2
    // on #8911): `{"on": NAME}`, no `made`. Its make said `on: false` and
    // `code_waits_for_yes`, so only now is the step done; the model's own
    // words say it is on, so the walk reads nothing back.
    if told.get("made").is_none()
        && told.get("error").is_none()
        && let Some(on) = told.get("on").and_then(Value::as_str)
    {
        post_made(file, on, "", true);
        return;
    }
    if let Some(made) = told.get("made").and_then(Value::as_str) {
        if told["on"] != true {
            return;
        }
        // Only a plain make, nothing more to say or ask, is read back by
        // the walk (Seventh's and Fifth's P2s on #8911). One that still
        // needs a link, or whose writes wait for a yes, keeps the make's
        // own words (the link to add, the say-back and its yes); the step
        // is done all the same, said by those words.
        let plain = told.get("needs_link").is_none()
            && told.get("writes_wait_for_yes").is_none()
            && told.get(crate::skill_write_yes::APPROVE_ID).is_none();
        let does = told["description"].as_str().unwrap_or_default().to_owned();
        if post_made(file, made, &does, !plain) && plain && leading {
            told["next"] = json!(MAKE_READ_BACK_NEXT);
            set_read_back_owed(true);
        }
    } else if leading
        && told.get("error").is_some()
        && let Some(next) = told.get("next").and_then(Value::as_str)
    {
        // A refusal keeps the make's own words, its why (the owner, 10
        // Nov: "phải nói rõ tại sao không được"), with one simpler example
        // after them (Seventh's P2 on #8911).
        told["next"] = json!(format!("{next} Then: {MAKE_SIMPLER_NEXT}"));
        set_make_refused(true);
        if let Err(error) = super::post(file, &json!({"walk": "make_refused"})) {
            eprintln!("lamp-voice: onboarding: a make refused, not noted for the walk: {error}");
        }
    }
}

/// A long make settled made (#6811), past its turn: the walk's "make a
/// skill" done, said by the long make's own "it's ready" (Seventh's P3 on
/// #8911). Nothing with the switch or the walk off.
pub(crate) fn long_made(name: &str) {
    if !on() || !super::under_way_now() {
        return;
    }
    if let Some(file) = super::file_from_environment() {
        post_made(&file, name, "", true);
    }
}

/// "Make a skill" done by `made`, which does `does`; `quiet` when the
/// make's own words say it, so the walk reads nothing back. Whether it was
/// noted.
fn post_made(file: &Path, made: &str, does: &str, quiet: bool) -> bool {
    let mut line = json!({
        "step": MAKE_SKILL,
        "outcome": "done",
        "by": crate::made_skill::MAKE,
        "made": clean(made, MOST_NAME),
        "does": clean(does, MOST_DOES),
    });
    if quiet {
        line["quiet"] = json!(true);
    }
    match super::post(file, &line) {
        Ok(()) => true,
        Err(error) => {
            eprintln!(
                "lamp-voice: onboarding: a skill made, not noted for \"make a skill\": {error}"
            );
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_steps_come_after_how_you_sound_once() {
        let order = [
            Step::WhereYouSit,
            Step::WhoYouAre,
            Step::Touch,
            Step::HowYouSound,
        ];
        let walk = with_steps(&order);
        assert_eq!(
            walk,
            [
                Step::WhereYouSit,
                Step::WhoYouAre,
                Step::Touch,
                Step::HowYouSound,
                Step::TrySkill,
                Step::MakeSkill
            ]
        );
        assert_eq!(with_steps(&walk), walk);
        assert_eq!(
            with_steps(&[Step::WhereYouSit, Step::WhoYouAre]),
            [
                Step::WhereYouSit,
                Step::WhoYouAre,
                Step::TrySkill,
                Step::MakeSkill
            ]
        );
    }

    #[test]
    fn the_done_line_is_short_with_a_short_name_only() {
        assert_eq!(done_line(true), DONE_STORE);
        assert_eq!(
            super::super::in_language::with_name(&done_line(true), Some("Mia")),
            "(Say only this, nothing before or after it: \"All set, Mia! Thanks for your patience. Your new skill is on, and there are lots more in the Store, in the app. Now it's your turn: say 'Hey Lamp' and ask me anything. Talk to me often, the more we chat, the better I get to know you. Have fun!\")"
        );
        for long in ["Maximiliana", "Anna Maria"] {
            assert_eq!(
                super::super::in_language::with_name(&done_line(true), Some(long)),
                DONE_STORE
            );
        }
        // No skill made: the closing never says one is on.
        assert!(!done_line(false).contains("new skill"));
        assert!(done_line(false).contains("Store"));
        for made in [true, false] {
            // About 50 words with "All set, <name>!" (the owner, 30 Nov).
            let words = store_sentence(None, made).split_whitespace().count();
            assert!((25..=50).contains(&words), "{words}");
            for language in [
                Language::Vietnamese,
                Language::Japanese,
                Language::Chinese,
                Language::Korean,
                Language::French,
            ] {
                let said = done_rest_in(store_sentence(None, made), language).unwrap();
                assert_ne!(said, store_sentence(None, made));
                assert!(!said.contains('"'), "{said}");
                assert_eq!(said, store_sentence(Some(language), made));
            }
        }
    }

    #[test]
    fn the_state_lines_count_wifi_as_the_first_of_seven() {
        let lines = state_lines(Step::HowYouSound, 5, 7, None);
        assert_eq!(
            super::super::own_words(&lines.which),
            Some("We're on step 5 of 7, Call Lamp: say 'Hey Lamp' when I stop talking.")
        );
        assert_eq!(
            super::super::own_words(&lines.how_many),
            Some(
                "Three more, about two minutes. Right now, Call Lamp: say 'Hey Lamp' when I stop talking."
            )
        );
        // Three steps left is no "almost" (Fifth's P3 on #8911).
        assert_eq!(
            super::super::own_words(&lines.done),
            Some(
                "Not yet. Wi-Fi's done, and we're at step 5 of 7, Call Lamp: say 'Hey Lamp' when I stop talking."
            )
        );
        let near = state_lines(Step::TrySkill, 6, 7, None);
        assert!(
            super::super::own_words(&near.done).is_some_and(|line| line.starts_with("Almost! "))
        );
        let last = state_lines(Step::MakeSkill, 7, 7, None);
        assert!(last.how_many.contains("Just this one, about a minute."));
        for language in [
            Language::Vietnamese,
            Language::Japanese,
            Language::Chinese,
            Language::Korean,
            Language::French,
        ] {
            for step in [
                Step::WhereYouSit,
                Step::WhoYouAre,
                Step::Touch,
                Step::HowYouSound,
                Step::TrySkill,
                Step::MakeSkill,
            ] {
                let lines = state_lines(step, 3, 7, Some(language));
                for line in [&lines.which, &lines.how_many, &lines.done] {
                    let words = super::super::own_words(line).expect("a fixed own line");
                    assert!(!words.contains("Call Lamp"), "{words}");
                    assert!(words.len() <= lamp_gemini::wire::MAX_NOTE_BYTES);
                }
            }
        }
    }

    #[test]
    fn a_state_question_is_read_from_plain_phrases_only() {
        assert_eq!(state_asked("Which step are we on?"), Some(Asked::Which));
        assert_eq!(state_asked("Wait, what were we doing?"), Some(Asked::Which));
        assert_eq!(state_asked("How many more?"), Some(Asked::HowMany));
        // "How much longer?" is impatience, pleaded with (phase 2).
        assert_eq!(state_asked("how much longer"), None);
        assert_eq!(talk_asked("how much longer", false), Some(Talk::Impatient));
        assert_eq!(state_asked("Is setup done?"), Some(Asked::Done));
        assert_eq!(state_asked("Are we finished?"), Some(Asked::Done));
        assert_eq!(state_asked("Còn mấy bước?"), Some(Asked::HowMany));
        assert_eq!(state_asked("Turn blue."), None);
        assert_eq!(state_asked("I'm done."), None);
        assert_eq!(state_asked("Where are we?"), Some(Asked::Which));
        assert_eq!(state_asked("Where are we going for lunch?"), None);
        assert_eq!(state_asked("Remind me how long the pasta cooks"), None);
    }

    #[test]
    fn a_state_question_is_answered_with_the_walks_own_line_only_while_it_is_set() {
        set_state(None);
        assert_eq!(state_words("Which step are we on?"), None);
        set_state(Some(state_lines(Step::Touch, 4, 7, None)));
        assert_eq!(
            state_words("Which step are we on?").as_deref(),
            Some("We're on step 4 of 7, Touch: pet my head.")
        );
        assert_eq!(state_words("What's the weather?"), None);
        set_state(None);
    }

    /// lamp-9adf at 16443: "redo the whole setup, from the start" was
    /// refused twice. Words for the whole walk are it, and a second ask
    /// with no step is never refused.
    #[test]
    fn the_whole_setup_is_redone_by_its_words_and_never_refused_twice() {
        for said in [
            "whole",
            "the whole setup",
            "all steps",
            "everything",
            "from the start",
            "setup",
            "lại từ đầu",
        ] {
            assert!(whole_walk(said), "{said}");
        }
        for said in ["touch", "who_you_are", "how you sound"] {
            assert!(!whole_walk(said), "{said}");
        }
        assert!(!refused_again());
        assert!(refused_again());
        assert!(!refused_again());
    }

    /// Old shapes unchanged (#8871 phase 2): state lines from before the
    /// new fields read as before, the new ones defaulted.
    #[test]
    fn state_lines_from_before_phase_two_still_read() {
        let old: StateLines =
            serde_json::from_str(r#"{"which":"a","how_many":"b","done":"c"}"#).unwrap();
        assert_eq!(
            (old.which.as_str(), old.waits, old.paused),
            ("a", false, false)
        );
        assert_eq!(old.talk, TalkLines::default());
    }

    /// Run 5 on lamp-9adf, t26: "Hey, ma'am." with the detector's call,
    /// while "how you sound" waits, is the step's try, not a turn; longer
    /// lines, or none called, go on as turns.
    #[test]
    fn a_misheard_short_call_is_only_the_steps_try() {
        set_on_for_test(true);
        assert!(misheard_call("Hey, ma'am.", true));
        assert!(misheard_call("Hey, Lynn.", true));
        assert!(!misheard_call("Hey, ma'am.", false));
        assert!(!misheard_call("", true));
        assert!(!misheard_call("Hey Lamp, what's the weather today?", true));
        assert!(!misheard_call("Lamp, pause setup.", true));
        set_on_for_test(false);
        assert!(!misheard_call("Hey, ma'am.", true));
    }

    /// Run 5 on lamp-9adf: "Step n of N" is a prefix of the step's
    /// question, never the whole answer; "who you are" asks one thing per
    /// turn, the face only after the read-back's yes.
    #[test]
    fn the_note_makes_the_step_number_a_prefix_and_asks_one_thing_per_turn() {
        let note = walk_note(Step::WhoYouAre, 3, 7, &[Step::WhereYouSit], &[]);
        assert!(
            note.contains("opens with \"Step 3 of 7:\" as a prefix only"),
            "{note}"
        );
        assert!(
            note.contains("the same sentence goes on to ask this step's question"),
            "{note}"
        );
        assert!(note.contains("never say only the step number"), "{note}");
        // Run 5, t43: the note is never read out, nor the ask said inside
        // another answer; the step's own request is just done.
        assert!(note.contains("never read it out"), "{note}");
        assert!(
            note.contains("never say the step's ask again inside another answer"),
            "{note}"
        );
        assert!(MAKE_FIRST.starts_with(
            "(Nobody has spoken. Say exactly this: \"Let's make a skill. Say, for example,"
        ));
        assert!(!MAKE_FIRST.to_lowercase().contains("teach"));
        assert!(!MAKE_SIMPLER_NEXT.contains("drink water"));
        // The owner, 30 Nov: the read-back and the face question are one
        // line, one yes covering both (run 6: the name re-confirmed again
        // and again, the face never asked).
        assert!(WHO_STEP_NOTE.contains("never a separate read-back turn"));
        assert!(WHO_STEP_NOTE.contains("call remember_my_face with that name at once"));
        assert!(WHO_STEP_NOTE.contains("never before this line is asked"));
        assert_eq!(
            face_ask_named(Some("John"), None),
            "(Say only this, nothing before or after it: \"John, can I remember your face? Then I'll know it's you. It stays on this lamp.\")"
        );
        assert_eq!(face_ask_named(None, None), FACE_ASK);
        assert!(!JUST_DONE_NOTE.contains("Step"));
        // Only the step number is no ask: the safety net catches it.
        assert_eq!(
            model_turn_misses(Step::WhoYouAre, "Step 3 of 7.", Some((3, 7))),
            Some("missed the ask")
        );
    }

    /// The owner's safety net (30 Nov): a model turn must hold the step's
    /// ask, claim nothing done or skipped, and open its first ask with
    /// "Step n of N".
    #[test]
    fn a_model_turn_is_checked_for_the_steps_ask() {
        let who = Step::WhoYouAre;
        assert_eq!(
            model_turn_misses(who, "Step 3 of 7. What's your name?", Some((3, 7))),
            None
        );
        assert_eq!(
            model_turn_misses(who, "Hi! What's your name?", Some((3, 7))),
            Some("no step n of N")
        );
        assert_eq!(model_turn_misses(who, "Hi! What's your name?", None), None);
        assert_eq!(
            model_turn_misses(who, "It's sunny today, about 20 degrees.", None),
            Some("missed the ask")
        );
        assert_eq!(
            model_turn_misses(who, "All set! Nice to meet you, Mia.", None),
            Some("claimed setup done or skipped")
        );
        assert_eq!(
            model_turn_misses(who, "Bước 3 trên 7. Bạn tên gì?", Some((3, 7))),
            None
        );
        assert_eq!(
            model_turn_misses(
                Step::TrySkill,
                "Step 6 of 7. Say 'Hey Lamp, turn blue'.",
                Some((6, 7))
            ),
            None
        );
        assert_eq!(
            model_turn_misses(Step::TrySkill, "Okay, we skipped that one.", None),
            Some("claimed setup done or skipped")
        );
        assert_eq!(
            model_turn_misses(
                Step::MakeSkill,
                "Let's make a skill, like a reminder.",
                None
            ),
            None
        );
        assert_eq!(
            model_turn_misses(Step::MakeSkill, "Paris is the capital of France.", None),
            Some("missed the ask")
        );
        let note = walk_note(Step::TrySkill, 6, 7, &[], &[]);
        assert!(
            note.contains("Your first ask of this step opens with \"Step 6 of 7:\""),
            "{note}"
        );
    }

    /// The owner (30 Nov): every turn while the walk is under way carries
    /// the note, asked or between asks: the step, what to get, done and
    /// left, back to this step, never done. Paused, the paused note.
    #[test]
    fn every_turn_in_the_walk_carries_the_note() {
        set_on_for_test(true);
        set_state(None);
        assert_eq!(steer_note(), None, "no walk");
        let note = walk_note(
            Step::Touch,
            4,
            7,
            &[Step::WhereYouSit, Step::WhoYouAre],
            &[Step::HowYouSound, Step::TrySkill, Step::MakeSkill],
        );
        assert!(note.contains("step 4 of 7, Touch: Pet my head."), "{note}");
        assert!(
            note.contains("Done: Wi-Fi, Where you sit, Who you are."),
            "{note}"
        );
        assert!(
            note.contains("Left after this: Call Lamp, Try a skill, Make a skill."),
            "{note}"
        );
        // A step the lamp leads with its own prompts (run 8): answered in
        // one short sentence, its number and its ask left to the lamp.
        assert!(
            note.contains("answer in at most one short sentence, then stop"),
            "{note}"
        );
        assert!(note.contains("never say the step number"), "{note}");
        assert!(
            note.contains("Never say setup or onboarding is done"),
            "{note}"
        );
        let lines = StateLines {
            note: note.clone(),
            ..state_lines(Step::Touch, 4, 7, None)
        };
        for waits in [true, false] {
            set_state(Some(StateLines {
                waits,
                ..lines.clone()
            }));
            assert_eq!(
                steer_note().as_deref(),
                Some(note.as_str()),
                "waits {waits}"
            );
        }
        set_state(Some(StateLines {
            paused: true,
            ..lines.clone()
        }));
        assert_eq!(steer_note().as_deref(), Some(PAUSED_NOTE));
        set_state(Some(lines));
        set_on_for_test(false);
        assert_eq!(steer_note(), None, "switch off");
        set_state(None);
    }

    /// Run 17 on lamp-9adf (30 Nov): in "try a skill", "Hang on. Turn
    /// blue." and "Hey, ma'am. Turn blue." are the try: they hold its words,
    /// the model is told so, and its first round must call light_colour
    /// with blue. Off the step, nothing changes.
    #[test]
    fn run_17s_misheard_tries_call_the_light() {
        use crate::second_provider::net::Message;
        set_on_for_test(true);
        set_state(Some(state_lines(Step::TrySkill, 6, 7, None)));
        for line in [
            "Hang on. Turn blue.",
            "Hey, ma'am. Turn blue.",
            "Hang on. Turn blue. What do you feel about the office?",
            "make it blue",
            "Hey Lamp, đổi sang màu xanh dương.",
            "Hey Lamp, passe au bleu.",
            "Hey Lamp，变成蓝色。",
        ] {
            assert!(try_words(line), "{line}");
            let forced = try_force()(&[Message::user(line)]).expect(line);
            assert_eq!(forced.name, "light_colour");
            assert_eq!(forced.only, Some(("colour", TRY_COLOUR)));
        }
        for line in [
            "Hang on.",
            "Turn on bluetooth.",
            "What do you know about the office?",
        ] {
            assert!(!try_words(line), "{line}");
            assert!(try_force()(&[Message::user(line)]).is_none(), "{line}");
        }
        let note = steer_note().unwrap();
        assert!(note.ends_with(TRY_STEP_NOTE), "{note}");
        assert!(TRY_STEP_NOTE.contains("Never refuse it"));
        // Another step, or paused: the line is the model's as before.
        set_state(Some(state_lines(Step::MakeSkill, 7, 7, None)));
        assert!(!try_words("Hang on. Turn blue."));
        assert!(!steer_note().unwrap().contains(TRY_STEP_NOTE));
        set_on_for_test(false);
        assert!(!try_words("Hang on. Turn blue."));
        set_state(None);
    }

    /// Run 21 on lamp-9adf (30 Nov), in the second route's worker, where
    /// the runner's `later_step_asked` never reaches: the save, the ack,
    /// step 4's own line said, touch done, then step 5's first ask is said
    /// with its number, not replaced by a second ack. The walk's fixed
    /// face question keeps its name for the name checks.
    #[test]
    fn run_21s_own_step_line_ends_the_ack_window_in_the_worker() {
        set_on_for_test(true);
        set_face_just_saved(0);
        set_who_name(None);
        let never = |_: &str| false;
        set_state(Some(state_lines(Step::WhoYouAre, 3, 7, None)));
        own_line_said(
            "John, can I remember your face? Then I'll know it's you. It stays on this lamp.",
        );
        assert!(who_name_is("John"));
        face_saved_now();
        assert_eq!(
            after_its_step_in("I'll know you now,", never),
            Some(Some(SAVED_ACK.to_owned()))
        );
        set_state(Some(state_lines(Step::Touch, 4, 7, None)));
        own_line_said(
            "Step 4 of 7: pet my head. A tap wakes me up or gets my attention, and a touch while I talk hushes me.",
        );
        assert!(!who_name_is("John"));
        let mut sound = state_lines(Step::HowYouSound, 5, 7, None);
        sound.just_done = true;
        set_state(Some(sound));
        let ask = "Step 5 of 7: say 'Hey Lamp' three times, so I learn your voice from your seat and never miss you.";
        assert_eq!(after_its_step_in(ask, never), None);
        set_on_for_test(false);
        set_state(None);
    }

    /// Run 22 on lamp-9adf (30 Nov): the ack window closes as the state
    /// says touch is asked, so a room line after touch gets no ack; and the
    /// walk's own asks said through the model from its note ("Step 5 of
    /// 7: …", "Step 6 of 7: …") are the walk's words, never the guards'.
    #[test]
    fn run_22s_window_closes_on_the_next_ask_and_own_asks_pass() {
        set_on_for_test(true);
        set_face_just_saved(0);
        let never = |_: &str| false;
        set_state(Some(state_lines(Step::WhoYouAre, 3, 7, None)));
        face_saved_now();
        assert_eq!(
            after_its_step_in("I'll know you now,", never),
            Some(Some(SAVED_ACK.to_owned()))
        );
        // Who closed, touch next (just done), then touch asked.
        let mut touch = state_lines(Step::Touch, 4, 7, None);
        touch.just_done = true;
        set_state(Some(touch.clone()));
        touch.just_done = false;
        set_state(Some(touch));
        // Touch done: the room's "What reminders do I Google?" answered.
        let mut sound = state_lines(Step::HowYouSound, 5, 7, None);
        sound.just_done = true;
        set_state(Some(sound));
        assert_eq!(after_its_step_in("You have no reminders.", never), None);
        // The walk's notes and the model's words for them.
        let five = super::super::in_language::with_counter(
            NEAR_FIRST,
            super::super::in_language::Counter::Wifi {
                at: 5,
                of: 7,
                intro: false,
            },
        );
        assert!(walk_quote_holds(
            &five,
            "Step 5 of 7: say \"Hey Lamp\" three times, so I learn your voice from your seat and never miss you."
        ));
        let six = super::super::in_language::with_counter(
            TRY_FIRST,
            super::super::in_language::Counter::Wifi {
                at: 6,
                of: 7,
                intro: false,
            },
        );
        assert!(walk_quote_holds(
            &six,
            "Step 6 of 7: say \"Hey Lamp, turn blue.\" See how easy asking is."
        ));
        // Not the note's words: the guards' as before.
        assert!(!walk_quote_holds(&six, "Got it, all set for today."));
        assert!(!walk_quote_holds(
            "Hey Lamp, what time is it?",
            "Step 5 of 7: say Hey Lamp."
        ));
        set_on_for_test(false);
        set_state(None);
    }

    /// Runs 15 and 16 on lamp-9adf (30 Nov): one ack after the save, step 4
    /// asked by its own line, touch done; step 5's first ask, said while
    /// the state still reads "just done", is said with its number, not
    /// replaced by a second "Got it, I'll know you now.".
    #[test]
    fn the_next_steps_ask_ends_the_face_saves_ack_window() {
        set_on_for_test(true);
        set_face_just_saved(0);
        set_state(Some(state_lines(Step::WhoYouAre, 3, 7, None)));
        face_saved_now();
        let never = |_: &str| false;
        let mut touch = state_lines(Step::Touch, 4, 7, None);
        touch.just_done = true;
        set_state(Some(touch));
        assert_eq!(
            after_its_step_in("I know you now,", never),
            Some(Some(SAVED_ACK.to_owned()))
        );
        // Step 4's own line begins playing.
        later_step_asked(Step::Touch);
        // Touch done: step 5's state, still "just done".
        let mut sound = state_lines(Step::HowYouSound, 5, 7, None);
        sound.just_done = true;
        set_state(Some(sound));
        let ask = "Step 5 of 7: say 'Hey Lamp' three times, so I learn your voice from your seat and never miss you.";
        assert_eq!(after_its_step_in(ask, never), None);
        // "Who you are" asked again does not end it.
        set_state(Some(state_lines(Step::WhoYouAre, 3, 7, None)));
        face_saved_now();
        later_step_asked(Step::WhoYouAre);
        assert_eq!(
            after_its_step_in("Got it — all set.", never),
            Some(Some(SAVED_ACK.to_owned()))
        );
        set_face_just_saved(0);
        set_on_for_test(false);
        set_state(None);
    }

    /// Run 16 on lamp-9adf (30 Nov), step 5's tries in order: quiet, far,
    /// then prompt 4 cut and offered again five times with the miss count
    /// unchanged, then four more misses. Each line said is coached by the
    /// count, yet no line is said more than twice nor twice in a row.
    #[test]
    fn run_16s_call_tries_say_no_coach_line_more_than_twice() {
        let tries: [(Miss, u8); 13] = [
            (Miss::Quiet, 1),
            (Miss::Far, 2),
            (Miss::Other, 3),
            (Miss::Other, 3),
            (Miss::Other, 3),
            (Miss::Other, 3),
            (Miss::Other, 3),
            (Miss::Other, 4),
            (Miss::Other, 5),
            (Miss::Other, 5),
            (Miss::Other, 6),
            (Miss::Other, 7),
            (Miss::Other, 7),
        ];
        let mut said: Vec<&'static str> = Vec::new();
        for (miss, missed) in tries {
            let line = near_coach_fresh(miss, missed, 0, &said);
            assert_ne!(said.last(), Some(&line), "{said:?} then {line}");
            said.push(line);
        }
        for line in &said {
            let times = said.iter().filter(|old| *old == line).count();
            assert!(
                times <= NEAR_MOST_SAID,
                "{line} said {times} times: {said:?}"
            );
        }
        assert_eq!(said[0], NEAR_LOUDER);
        // With nothing said before, the count's own line.
        for missed in 1..=9 {
            assert_eq!(
                near_coach_fresh(Miss::Other, missed, 1, &[]),
                near_coach(Miss::Other, missed, 1)
            );
        }
    }

    /// Runs 10 and 12 on lamp-9adf (30 Nov): after the face save, until the
    /// walk asks its next step, a model reply is the code's fixed ack, twice
    /// at most, never the model's own words ("Got it — all set.", "Step 3 of
    /// 7: John, good to meet you. Should I remember your face?").
    #[test]
    fn after_a_face_save_a_reply_is_the_fixed_ack_until_the_next_step() {
        set_on_for_test(true);
        set_face_just_saved(0);
        // The save, before the walk's state moves on.
        set_state(Some(state_lines(Step::WhoYouAre, 3, 7, None)));
        face_saved_now();
        let never = |_: &str| false;
        assert_eq!(
            after_its_step_in("Got it — all set.", never),
            Some(Some(SAVED_ACK.to_owned()))
        );
        let mut touch = state_lines(Step::Touch, 4, 7, None);
        touch.just_done = true;
        set_state(Some(touch.clone()));
        assert_eq!(
            after_its_step_in("Step 3 of 7: John \u{2014} good to meet you.", never),
            Some(Some(SAVED_ACK.to_owned()))
        );
        // Twice at most: then nothing.
        assert_eq!(after_its_step_in("Nice to meet you!", never), Some(None));
        // Touch asked: the window is over, words are said again.
        touch.just_done = false;
        set_state(Some(touch.clone()));
        assert_eq!(
            after_its_step_in("Nice, that's a lovely name.", never),
            None
        );
        assert_eq!(after_its_step_in("Step 4 of 7: pet my head.", never), None);
        // A closed step's ask is not said.
        assert_eq!(
            after_its_step_in("Should I remember your face, so I know it's you?", never),
            Some(None)
        );
        assert_eq!(after_its_step_in("Step 3 of 7: John.", never), Some(None));
        // In "who you are" the face question is the step's own.
        set_state(Some(state_lines(Step::WhoYouAre, 3, 7, None)));
        assert_eq!(
            after_its_step_in(
                "John, can I remember your face? It stays on this lamp.",
                never
            ),
            None
        );
        set_on_for_test(false);
        set_state(Some(touch));
        assert_eq!(
            after_its_step_in("Step 3 of 7: John.", never),
            None,
            "switch off"
        );
        set_state(None);
    }

    /// Run 12: "all set" and the like never come from the model while the
    /// walk is on; only the walk's own done line says them.
    #[test]
    fn the_model_never_says_setup_is_done_mid_walk() {
        set_on_for_test(true);
        set_face_just_saved(0);
        set_state(Some(state_lines(Step::TrySkill, 6, 7, None)));
        let never = |_: &str| false;
        for claim in [
            "Got it — all set.",
            "You're done!",
            "Setup is complete.",
            "We're all done here.",
            "That's everything.",
        ] {
            assert_eq!(after_its_step_in(claim, never), Some(None), "{claim}");
        }
        assert_eq!(after_its_step_in("Blue, as asked.", never), None);
        set_on_for_test(false);
        set_state(None);
    }

    /// Run 11 on lamp-9adf: "Step 6 of 7: try a skill — say 'Hey Lamp, turn
    /// blue.' Blue, as asked." was said 0.06 s after try a skill closed,
    /// the walk's state still on step 6. A step closed is read from the
    /// file: its number is not said again.
    #[test]
    fn the_steps_own_number_is_not_said_once_it_has_closed() {
        set_on_for_test(true);
        set_face_just_saved(0);
        set_state(Some(state_lines(Step::TrySkill, 6, 7, None)));
        let piece = "Step 6 of 7: try a skill \u{2014} say 'Hey Lamp, turn blue.'";
        assert_eq!(after_its_step_in(piece, |_| false), None, "still open");
        assert_eq!(
            after_its_step_in(piece, |step| step == "try_skill"),
            Some(None)
        );
        // That turn is never taken for make a skill's first ask.
        assert_eq!(
            model_turn_misses(Step::MakeSkill, piece, Some((7, 7))),
            Some("another step's number")
        );
        assert_eq!(
            model_turn_misses(
                Step::MakeSkill,
                "Step 7 of 7, the last one: let's make a skill.",
                Some((7, 7))
            ),
            None
        );
        set_on_for_test(false);
        set_state(None);
    }

    /// Runs 10, 11 and old1 on lamp-9adf: "Say 'Hey Lamp' a bit louder."
    /// 3 to 7 times in one step. Before the let-through no line is said
    /// more than twice, whatever the misses' causes, and the count left is
    /// said.
    #[test]
    fn call_lamp_re_prompts_vary_and_none_is_said_more_than_twice() {
        for miss in [Miss::Quiet, Miss::Far, Miss::Over, Miss::Other] {
            for accepted in 0..3 {
                let mut said = std::collections::HashMap::<&str, u8>::new();
                for missed in 1..NEAR_LET_THROUGH_MISSES {
                    *said.entry(near_coach(miss, missed, accepted)).or_default() += 1;
                }
                assert!(
                    said.values().all(|times| *times <= 2),
                    "{miss:?} {accepted}: {said:?}"
                );
            }
        }
        assert_eq!(near_coach(Miss::Quiet, 1, 0), NEAR_LOUDER);
        assert_ne!(near_coach(Miss::Quiet, 2, 0), NEAR_LOUDER);
        assert_eq!(near_coach(Miss::Quiet, 3, 1), NEAR_TWO_TO_GO);
        assert_eq!(near_coach(Miss::Quiet, 3, 2), NEAR_LAST_ONE);
        // Every line is in the walk's languages: `in_language`'s test of
        // `coached_notes`.
    }

    /// Run 10: "Good to meet you, John. Let me remember your face. Can I
    /// remember your face, John?" The face is asked, never announced
    /// before the yes; the note says so too.
    #[test]
    fn the_face_is_asked_never_announced_before_the_yes() {
        assert!(WHO_STEP_NOTE.contains("Ask, never announce"));
        assert!(WHO_STEP_NOTE.contains("Let me remember your face"));
        set_on_for_test(true);
        set_state(Some(state_lines(Step::WhoYouAre, 3, 7, None)));
        assert!(face_announced("Let me remember your face."));
        assert!(face_announced(
            "Good to meet you, John. I'll remember your face."
        ));
        assert!(!face_announced("Can I remember your face, John?"));
        assert!(!face_announced("Good to meet you, John."));
        // Run 18: the merged line's first sentence, and its kin.
        assert!(face_announced(
            "Step 3 of 7: good to meet you, Tom \u{2014} I'll remember you by face now."
        ));
        assert!(face_announced("I'll remember your face, Tom."));
        assert!(face_announced(
            "Oh, sure \u{2014} let me take a look at you, Tom."
        ));
        // Once the step is closed, "I'll remember your face" is the save's.
        set_state(Some(state_lines(Step::Touch, 4, 7, None)));
        assert!(!face_announced("Got it, I'll remember your face."));
        set_on_for_test(false);
        set_state(None);
    }

    /// The owner's call on #8929 (29 Nov): a clear decline of the name is
    /// taken at once, Lamp calls them friend and still asks for the face;
    /// a vague line is not one.
    #[test]
    fn a_clear_decline_of_the_name_is_taken_and_the_face_still_asked() {
        set_on_for_test(true);
        assert!(declines_name("I don't want to say."));
        assert!(declines_name("No name, please."));
        assert!(declines_name("Skip my name"));
        assert!(!declines_name("Hmm, I don't know."));
        assert!(!declines_name("My name is Walter."));
        // Only while "who you are" asks it.
        set_state(Some(state_lines(Step::Touch, 4, 7, None)));
        assert_eq!(talk_words("No name.", |_| panic!("not posted")), None);
        set_state(Some(state_lines(Step::WhoYouAre, 3, 7, None)));
        let posted = std::cell::RefCell::new(Vec::new());
        let line = talk_words("I don't want to say.", |line| {
            posted.borrow_mut().push(line.clone())
        });
        assert_eq!(
            line.as_deref(),
            Some(
                "That's okay, I'll call you friend. Can I remember your face? Then I'll know it's you. It stays on this lamp."
            )
        );
        assert_eq!(posted.borrow().as_slice(), [json!({"walk": "no_name"})]);
        // Its face question is the face question, and its yes is taken once.
        assert!(crate::known_faces::asks_for_the_face(
            line.as_deref().unwrap()
        ));
        assert!(friend_face_yes("Yes."));
        assert!(!friend_face_yes("Yes."));
        for language in [
            Language::Vietnamese,
            Language::Japanese,
            Language::Chinese,
            Language::Korean,
            Language::French,
        ] {
            assert_ne!(friend_line(Some(language)), friend_line(None));
            assert_ne!(friend_name(Some(language)), friend_name(None));
        }
        set_state(None);
        set_on_for_test(false);
    }

    /// Run 4 on lamp-9adf, item 5: the make's read-back is the name only,
    /// about twelve words at most, in every language.
    #[test]
    fn the_make_read_back_is_the_name_only_and_short() {
        let line = read_back(
            "drink-water-every-thirty-minutes-while-working",
            "Reminds you to drink a glass of water every 30 minutes while you work at the desk, and tells you how many you had.",
            None,
        )
        .unwrap();
        let words = super::super::fixed_words(&line).unwrap();
        assert!(words.split_whitespace().count() <= 12, "{words}");
        assert!(
            words.starts_with("I made ") && words.ends_with(". Change it any time in the app."),
            "{words}"
        );
        assert!(!words.contains("Reminds"), "{words}");
        for language in [
            Language::Vietnamese,
            Language::Japanese,
            Language::Chinese,
            Language::Korean,
            Language::French,
        ] {
            let said = super::super::in_language::said(
                read_back("drink-water", "Reminds you.", Some(language)).unwrap(),
                Some(language),
            );
            let said = super::super::fixed_words(&said).unwrap().to_owned();
            assert!(!said.contains("Reminds"), "{said}");
            assert!(said.chars().count() <= 80, "{said}");
        }
    }

    /// The Reviewer-lead's P3s on #8929: "Hey Lamp, pause setup" is no
    /// call, nor a long line; impatience and "what do I do?" open the line.
    #[test]
    fn the_walks_own_words_are_read_only_where_they_are_meant() {
        set_on_for_test(true);
        assert!(!hey_lamp_first("Hey Lamp, pause setup"));
        assert!(!hey_lamp_first("Hey Lamp, which step are we on?"));
        assert!(!hey_lamp_first(
            "Hey Lamp, I want to tell you about the trip we took last summer"
        ));
        assert!(hey_lamp_first("Hey Lamp, turn blue."));
        assert_eq!(talk_asked("I asked her what do I do about it", false), None);
        assert_eq!(
            talk_asked("My friend said this is taking forever at work", false),
            None
        );
        assert_eq!(
            talk_asked("Ugh, this is taking forever", false),
            Some(Talk::Impatient)
        );
        assert_eq!(talk_asked("Lamp, what do I do?", false), Some(Talk::What));
        set_on_for_test(false);
    }

    /// The coached asks rotate, never the same twice in a row, and are
    /// spaced: 15 s, then gently longer, at most a minute.
    #[test]
    fn a_step_asked_again_is_coached_with_a_new_line_each_time() {
        for step in [
            Step::WhereYouSit,
            Step::WhoYouAre,
            Step::Touch,
            Step::TrySkill,
            Step::MakeSkill,
        ] {
            let said: Vec<_> = (1..=7).map(|times| coach(step, times).unwrap()).collect();
            assert!(said.windows(2).all(|two| two[0] != two[1]), "{said:?}");
        }
        assert_eq!(coach(Step::Touch, 1), Some(TOUCH_COACH[0]));
        assert!(TOUCH_COACH[0].contains("Pet the top of my head, right here."));
        // Run 30: who you are has its own, simpler each time.
        assert_eq!(coach(Step::WhoYouAre, 1), Some(WHO_COACH[0]));
        assert_eq!(coach(Step::HowYouSound, 1), None);
        assert_eq!(reask_gap_us(1), 15_000_000);
        assert_eq!(reask_gap_us(2), 25_000_000);
        assert_eq!(reask_gap_us(3), 40_000_000);
        assert_eq!(reask_gap_us(4), 60_000_000);
        // Past the closing line, soft reminders two minutes apart (run 38).
        assert_eq!(reask_gap_us(9), 120_000_000);
        for line in coached_notes() {
            assert!(
                line.starts_with("(Say only this, nothing before or after it: \""),
                "{line}"
            );
            assert!(!line.contains("No worries"), "{line}");
        }
    }

    /// #8871 phase 2: impatience gets a pleading line with the real count
    /// and the ask, never the same twice in a row; the last step its own.
    #[test]
    fn impatience_is_pleaded_with_rotating_and_the_ask_follows() {
        set_on_for_test(true);
        set_state(Some(state_lines(Step::Touch, 4, 7, None)));
        let mut said = Vec::new();
        for line in [
            "This is taking forever",
            "how long?",
            "I'm bored",
            "Is this necessary?",
            "can we skip this",
        ] {
            let words =
                talk_words(line, |_| panic!("nothing posted")).unwrap_or_else(|| panic!("{line}"));
            assert!(words.ends_with(" Pet my head."), "{words}");
            assert!(words.contains('4') || words.contains("four"), "{words}");
            said.push(words);
        }
        assert!(said.windows(2).all(|two| two[0] != two[1]), "{said:?}");
        assert!(
            said[0].starts_with("I know, sorry it's taking a bit! Just 4 more"),
            "{}",
            said[0]
        );
        set_state(Some(state_lines(Step::MakeSkill, 7, 7, None)));
        assert!(
            talk_words("this takes so long", |_| {})
                .unwrap()
                .starts_with("This is the last one, I promise!")
        );
        // Not the walk's: a mid-step ask is the model's.
        assert_eq!(
            talk_words("Remind me how long the pasta cooks", |_| {}),
            None
        );
        assert_eq!(talk_words("What's the weather?", |_| {}), None);
        for language in [
            Language::Vietnamese,
            Language::Japanese,
            Language::Chinese,
            Language::Korean,
            Language::French,
        ] {
            let lines = state_lines(Step::Touch, 4, 7, Some(language));
            assert_eq!(lines.talk.pleas.len(), 3);
            assert!(lines.talk.pleas.iter().all(|line| !line.contains("{n}")));
        }
        set_state(None);
        set_on_for_test(false);
    }

    /// A skip gets "This one's needed", "what do I do?" the ask; a pause and
    /// a start over each wait for one yes, a no goes on; paused, "carry on"
    /// or a yes to the offer carries on.
    #[test]
    fn skips_pauses_and_starting_over_are_the_walks_own() {
        set_on_for_test(true);
        set_state(Some(state_lines(Step::WhoYouAre, 3, 7, None)));
        let posted = std::cell::RefCell::new(Vec::new());
        let post = |line: &Value| posted.borrow_mut().push(line.clone());
        assert_eq!(
            talk_words("Skip.", post).as_deref(),
            Some("This one's needed. Let's try once more. Tell me what to call you.")
        );
        assert_eq!(
            talk_words("What do I do?", post).as_deref(),
            Some("Right now, just this: Tell me what to call you.")
        );
        assert_eq!(
            talk_words("I'm busy right now", post).as_deref(),
            Some("Pause setup for now? Just say yes.")
        );
        assert_eq!(
            talk_words("No.", post).as_deref(),
            Some("Great, let's keep going. Tell me what to call you.")
        );
        assert!(posted.borrow().is_empty());
        talk_words("Let's pause", post);
        assert_eq!(
            talk_words("Yes.", post).as_deref(),
            Some("Okay, paused. Say 'Hey Lamp, carry on' when you're ready.")
        );
        assert_eq!(posted.borrow().as_slice(), [json!({"walk": "pause"})]);
        // Paused: only carrying on is the walk's.
        set_state(Some(StateLines {
            paused: true,
            ..state_lines(Step::WhoYouAre, 3, 7, None)
        }));
        assert_eq!(talk_words("I'm bored", post), None);
        assert_eq!(
            talk_words("Let's carry on", post).as_deref(),
            Some("Great, let's carry on.")
        );
        assert_eq!(
            talk_words("Yes", post).as_deref(),
            Some("Great, let's carry on.")
        );
        assert_eq!(posted.borrow()[1], json!({"walk": "resume"}));
        set_state(Some(state_lines(Step::WhoYouAre, 3, 7, None)));
        assert_eq!(
            talk_words("Can we start over?", post).as_deref(),
            Some("Start setup over from the beginning? Just say yes.")
        );
        assert_eq!(
            talk_words("Yes please", post).as_deref(),
            Some("Okay, let's start from the beginning.")
        );
        assert_eq!(posted.borrow().last(), Some(&json!({"redo": true})));
        // A name is no skip: "Skip" is only the whole line.
        assert_eq!(talk_words("Call me Skip Jones", post), None);
        set_on_for_test(false);
        assert_eq!(talk_words("Skip.", post), None, "switch off");
        set_state(None);
    }

    /// A progress file with `steps`, in a folder of its own for `name`.
    fn walk_file(name: &str, steps: Value) -> ((), std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "walk-v2-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("progress.json");
        std::fs::write(&file, json!({ "steps": steps }).to_string()).unwrap();
        ((), file)
    }

    const ORDER: [Step; 6] = [
        Step::WhereYouSit,
        Step::WhoYouAre,
        Step::Touch,
        Step::HowYouSound,
        Step::TrySkill,
        Step::MakeSkill,
    ];

    #[test]
    fn only_a_heard_light_call_or_a_skill_put_on_is_evidence() {
        let ended = json!({"outcome":"done","at_unix_s":1});
        let (_dir, file) = walk_file(
            "evidence",
            json!({
                "where_you_sit": ended, "who_you_are": ended, "touch": ended,
                "how_you_sound": ended, "try_skill": ended
            }),
        );
        let mailbox = super::super::mailbox_of(&file);
        let read = || std::fs::read_to_string(&mailbox).unwrap_or_default();
        // A lamp's own turn, and a light call that failed: nothing.
        tool_ran(
            &file,
            Some(&ORDER),
            "light_colour",
            false,
            &mut json!({"ok":true}),
        );
        tool_ran(
            &file,
            Some(&ORDER),
            "light_colour",
            true,
            &mut json!({"error":"no"}),
        );
        assert!(read().is_empty());
        tool_ran(
            &file,
            Some(&ORDER),
            "light_colour",
            true,
            &mut json!({"ok":true}),
        );
        assert!(read().contains("\"by\":\"light_colour\""), "{}", read());
        // A make: noted, and read back by the walk while it leads it.
        let mut made = json!({"made":"drink-water","on":true,
            "description":"Reminds you to drink water.","next":"I made drink water."});
        tool_ran(
            &file,
            Some(&ORDER),
            crate::made_skill::MAKE,
            true,
            &mut made,
        );
        assert_eq!(made["next"], MAKE_READ_BACK_NEXT);
        assert!(read().contains("\"made\":\"drink-water\""), "{}", read());
        // Made but not on: not done.
        let before = read();
        let mut off = json!({"made":"x","on":false,"next":"I made it but couldn't put it on."});
        tool_ran(&file, Some(&ORDER), crate::made_skill::MAKE, true, &mut off);
        assert_eq!(read(), before);
        assert_ne!(off["next"], MAKE_READ_BACK_NEXT);
        // Refused while led: one simpler example.
        let mut refused = json!({"error":"not made: too big","next":"Tell them why."});
        tool_ran(
            &file,
            Some(&ORDER),
            crate::made_skill::MAKE,
            true,
            &mut refused,
        );
        // Its own why kept, the simpler example after it.
        assert_eq!(
            refused["next"],
            format!("Tell them why. Then: {MAKE_SIMPLER_NEXT}")
        );
    }

    /// Run 19 on lamp-9adf (30 Nov): "remind me to drink water every 30
    /// minutes" refused, then the model's answer to a stray "I'm here."
    /// offered it again. Once a make is refused in "make a skill", the
    /// model's note offers only the fallback; a later step forgets it.
    #[test]
    fn after_a_refused_make_the_note_offers_only_the_fallback() {
        set_on_for_test(true);
        let ended = json!({"outcome":"done","at_unix_s":1});
        let (_dir, file) = walk_file(
            "refused-note",
            json!({
                "where_you_sit": ended, "who_you_are": ended, "touch": ended,
                "how_you_sound": ended, "try_skill": ended
            }),
        );
        let lines = |step: Step| StateLines {
            note: walk_note(step, 7, 7, &[], &[]),
            ..state_lines(step, 7, 7, None)
        };
        set_state(Some(lines(Step::MakeSkill)));
        assert!(steer_note().unwrap().contains(MAKE_EXAMPLE));
        let mut refused = json!({"error":"The lamp's agent couldn't make it just now; try again.",
            "next":"Tell them why."});
        tool_ran(
            &file,
            Some(&ORDER),
            crate::made_skill::MAKE,
            true,
            &mut refused,
        );
        let note = steer_note().unwrap();
        assert!(!note.contains("drink water every 30 minutes'."), "{note}");
        assert!(note.contains(MAKE_FALLBACK_EXAMPLE), "{note}");
        assert!(note.ends_with(MAKE_REFUSED_NOTE), "{note}");
        // The stand-up skill made (its turn cut): noted for the walk.
        let mut made = json!({"made":"stand-up-reminder","on":true,
            "description":"Tells you to stand up every hour."});
        tool_ran(
            &file,
            Some(&ORDER),
            crate::made_skill::MAKE,
            true,
            &mut made,
        );
        let mailbox = std::fs::read_to_string(super::super::mailbox_of(&file)).unwrap();
        assert!(
            mailbox.contains("\"made\":\"stand-up-reminder\""),
            "{mailbox}"
        );
        // Another step: forgotten.
        set_state(Some(lines(Step::TrySkill)));
        set_state(Some(lines(Step::MakeSkill)));
        assert!(!steer_note().unwrap().contains(MAKE_REFUSED_NOTE));
        set_state(None);
        set_on_for_test(false);
    }

    /// Seventh's and Fifth's P2s on #8911: a make with more to say keeps
    /// its own words and is done quietly; a code skill is done at its yes.
    #[test]
    fn a_make_with_a_yes_or_a_link_to_ask_keeps_its_words_and_is_done() {
        let ended = json!({"outcome":"done","at_unix_s":1});
        let (_dir, file) = walk_file(
            "more-to-say",
            json!({
                "where_you_sit": ended, "who_you_are": ended, "touch": ended,
                "how_you_sound": ended, "try_skill": ended
            }),
        );
        let mailbox = super::super::mailbox_of(&file);
        let read = || std::fs::read_to_string(&mailbox).unwrap_or_default();
        let make =
            |told: &mut Value| tool_ran(&file, Some(&ORDER), crate::made_skill::MAKE, true, told);
        // A skill that writes: its say-back and yes ask stay.
        let mut writes = json!({"made":"mail-boss","on":true,"writes_wait_for_yes":true,
            "approve_id":"a1","next":"Say it back whole, then wait for their yes."});
        make(&mut writes);
        assert_eq!(
            writes["next"],
            "Say it back whole, then wait for their yes."
        );
        assert!(
            read().contains("\"made\":\"mail-boss\"") && read().contains("\"quiet\":true"),
            "{}",
            read()
        );
        // A skill that needs a link: the link ask stays.
        let mut link = json!({"made":"calendar-nudge","on":true,
            "needs_link":[{"service":"calendar"}],"next":"Made. Link your calendar in the app."});
        make(&mut link);
        assert_eq!(link["next"], "Made. Link your calendar in the app.");
        // A code skill: made off, waiting for its yes, not yet done.
        let before = read();
        let mut code = json!({"made":"first-event","on":false,"code_waits_for_yes":true,
            "next":"Ask whether to put it on."});
        make(&mut code);
        assert_eq!(read(), before);
        assert_eq!(code["next"], "Ask whether to put it on.");
        // Its yes puts it on: done, quietly, the model's words kept.
        let mut approved = json!({"on":"first-event","task":true});
        make(&mut approved);
        assert!(read().ends_with("\"made\":\"first-event\",\"outcome\":\"done\",\"quiet\":true,\"step\":\"make_skill\"}\n")
            || read().lines().last().is_some_and(|line| line.contains("first-event") && line.contains("\"quiet\":true")), "{}", read());
        assert!(approved.get("next").is_none());
    }

    /// Seventh's and Fifth's P3s on #8911: a state question is a short one
    /// aimed at setup; anything else is the model's.
    #[test]
    fn only_short_questions_about_setup_are_state_questions() {
        assert_eq!(state_asked("How long is this movie?"), None);
        assert_eq!(state_asked("Is it finished?"), None);
        assert_eq!(
            state_asked("Are we done with dinner plans for tonight or not?"),
            None
        );
        // "How long?" is impatience in phase 2, pleaded with (talk_asked).
        assert_eq!(state_asked("How long will this take?"), None);
        assert_eq!(state_asked("How many more?"), Some(Asked::HowMany));
        assert_eq!(state_asked("Are we done?"), Some(Asked::Done));
        assert_eq!(state_asked("Is the setup finished?"), Some(Asked::Done));
    }

    #[test]
    fn a_make_outside_the_step_keeps_its_own_words() {
        let ended = json!({"outcome":"done","at_unix_s":1});
        let (_dir, file) = walk_file(
            "outside",
            json!({
                "where_you_sit": ended, "who_you_are": ended, "touch": ended,
                "how_you_sound": ended, "try_skill": ended, "make_skill": ended
            }),
        );
        let mut made = json!({"made":"drink-water","on":true,"next":"I made drink water."});
        tool_ran(
            &file,
            Some(&ORDER),
            crate::made_skill::MAKE,
            true,
            &mut made,
        );
        assert_eq!(made["next"], "I made drink water.");
        let mut refused = json!({"error":"no","next":"Tell them why."});
        tool_ran(
            &file,
            Some(&ORDER),
            crate::made_skill::MAKE,
            true,
            &mut refused,
        );
        assert_eq!(refused["next"], "Tell them why.");
    }

    /// Run 32 on lamp-9adf (1 Dec), its lines: "Wait." holds quietly,
    /// "Let's continue." goes on with one short ask; the weather answer
    /// stops after its first sentence for the step's ask; the model's
    /// "It's made." waits for the walk's read-back; an empty line gets no
    /// "did anyone say something?".
    #[test]
    fn run_32s_hold_answer_cap_read_back_and_wordless() {
        set_on_for_test(true);
        super::super::set_under_way(true);
        set_state(Some(state_lines(Step::MakeSkill, 7, 7, None)));
        let mut posted = Vec::new();
        let hold = talk_words("Wait.", |line| posted.push(line.clone()));
        assert_eq!(hold.as_deref(), Some("Sure, take your time."));
        assert_eq!(posted, [json!({"walk": "hold"})]);
        assert_eq!(talk_asked("Hang on. Turn blue.", false), None);
        assert_eq!(
            talk_asked("Hey Lamp, one sec please", false),
            Some(Talk::Hold)
        );
        posted.clear();
        let on = talk_words("Let's continue.", |line| posted.push(line.clone())).unwrap();
        assert!(on.starts_with("Great, let's keep going. "), "{on}");
        assert!(on.contains("skill") || on.contains("remind"), "{on}");
        assert_eq!(posted, [json!({"walk": "resume"})]);
        // Carried on: "continue" is no longer the walk's.
        assert_eq!(talk_words("Let's continue.", |_| panic!("posted")), None);
        // The weather: its first sentence, then the ask instead of the rest.
        let first = "In Duc Nhuan, Ho Chi Minh City it's 29°C now, mainly clear and feeling like 35°C; today runs 26 to 32°C with drizzle and a 49% chance of rain.";
        assert_eq!(answer_capped(first, (0, 0)), None);
        let words = first.split_whitespace().count();
        let back = answer_capped("Also, for the setup, say something.", (1, words)).unwrap();
        assert!(back.starts_with("Great, let's keep going. "), "{back}");
        assert_eq!(answer_capped("Sure.", (1, 3)), None);
        // "It's made." before the read-back: not said; the read-back clears it.
        set_read_back_owed(true);
        assert_eq!(after_its_step_in("It's made.", |_| false), Some(None));
        own_line_said("I made hourly stand up. Change it any time in the app.");
        assert_eq!(after_its_step_in("It's made.", |_| false), None);
        assert!(wordless_quiet());
        set_state(None);
        super::super::set_under_way(false);
        assert!(!wordless_quiet());
        set_on_for_test(false);
    }

    /// Run 44 on lamp-9adf (1 Dec), its lines: after "My name is John."
    /// and the walk's own "John, can I remember your face? …", "Yes. Sure."
    /// went unkept twice. A plain yes to the walk's face question now must
    /// call remember_my_face; not a question back, not past a line of theirs.
    #[test]
    fn run_44s_a_yes_to_the_face_question_calls_the_save() {
        set_on_for_test(true);
        set_state(Some(state_lines(Step::WhoYouAre, 3, 7, None)));
        let ask = "John, can I remember your face? Then I'll know it's you. It stays on this lamp.";
        let before = |lines: &[(bool, &str)]| {
            lines
                .iter()
                .map(|(person, words)| (*person, (*words).to_owned()))
                .collect::<Vec<_>>()
                .into_iter()
        };
        assert!(face_yes_due("Yes. Sure.", before(&[(false, ask)])));
        // The empty line before the third ask (11:22:10) between them.
        assert!(face_yes_due(
            "Yes. Sure.",
            before(&[(true, ""), (false, ask)])
        ));
        assert!(!face_yes_due("Is it safe?", before(&[(false, ask)])));
        assert!(!face_yes_due(
            "Yes. Sure.",
            before(&[(true, "What time is it?"), (false, ask)])
        ));
        assert!(!face_yes_due(
            "Yes. Sure.",
            before(&[(false, "Step 3 of 7: tell me what to call you.")])
        ));
        set_state(Some(state_lines(Step::Touch, 4, 7, None)));
        assert!(!face_yes_due("Yes. Sure.", before(&[(false, ask)])));
        set_state(None);
        set_on_for_test(false);
    }

    /// Run 49 on lamp-9adf (1 Dec): "Tom it is — can I remember your
    /// face? …" then "No." got the name asked again, then the face again.
    /// A plain no right after the face question is the walk's: the name
    /// only, said so, the runner told; "Yes. Sure." after it still calls
    /// the save.
    #[test]
    fn run_49s_no_to_the_face_keeps_the_name_only() {
        set_on_for_test(true);
        set_state(Some(state_lines(Step::WhoYouAre, 3, 7, None)));
        let ask =
            "Tom it is — can I remember your face? Then I'll know it's you. It stays on this lamp.";
        for piece in ask.split_inclusive(". ") {
            lamp_said(piece);
        }
        let mut posted = Vec::new();
        let said = talk_words("No.", |line| posted.push(line.clone()));
        assert_eq!(
            said.as_deref(),
            Some("That's fine. I'll just remember your name.")
        );
        assert_eq!(posted, [json!({"walk": "face_no"})]);
        // Once: a later "No." is the model's.
        assert_eq!(talk_words("No.", |_| panic!("posted")), None);
        // After another question of Lamp's, a no is not the face's.
        lamp_said("John, can I remember your face?");
        lamp_said("What should I call you?");
        assert_eq!(talk_words("No.", |_| panic!("posted")), None);
        assert!(face_yes_due(
            "Yes. Sure.",
            vec![(false, ask.to_owned())].into_iter()
        ));
        set_state(None);
        set_on_for_test(false);
    }

    /// Run 50 on lamp-9adf: while a make runs for "make a skill", a long
    /// answer is never cut back to the step's example.
    #[test]
    fn run_50s_no_example_while_a_make_runs() {
        set_on_for_test(true);
        super::super::set_under_way(true);
        set_state(Some(state_lines(Step::MakeSkill, 7, 7, None)));
        let long = "one two three four five six seven eight nine ten eleven twelve";
        assert!(answer_capped(long, (1, 15)).is_some());
        make_started();
        assert!(make_running());
        assert_eq!(answer_capped(long, (1, 15)), None);
        with_said(|memory| memory.make_running = None);
        set_state(None);
        super::super::set_under_way(false);
        set_on_for_test(false);
    }
}
