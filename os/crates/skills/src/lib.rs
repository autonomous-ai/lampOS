//! Physical skills (`docs/skills.md`). A skill is a folder; this crate loads
//! one, decides from what the bus carries when it runs, and says which calls
//! its steps make. Sending them is the program's (`main.rs`).
//!
//! Time here is microseconds of one monotonic clock, given by the caller:
//! the program's own clock when a message arrives, a message's `at_us` when
//! a recording is replayed.
use pai_bus::Header;
use pai_msgs::{
    Activity, Faces, Light, LightPattern, LightRequest, NameHeard, PatternKind, RoomActivity,
    RoomPresence, SkillEvent, SkillStage, Speech, StoodUp, TouchEvent, Voice, VoiceState,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Every journal line of this crate goes through [`journal::line`], so a
/// skill that reads `humans/doing_more` is not named there unless
/// `PAI_SEEN_JOURNAL_LABELS=on` (the privacy read on #8375).
macro_rules! eprintln {
    () => {
        ::std::eprintln!()
    };
    ($($arg:tt)*) => {
        $crate::journal::line(::std::format!($($arg)*))
    };
}

pub mod addon;
pub mod app_package;
pub mod app_views;
pub mod clock;
pub mod core_agent;
pub mod daily;
pub mod did;
pub mod glow;
pub mod holds;
pub mod journal;
pub mod knowledge;
pub mod known;
pub mod limits;
pub mod package;
pub mod product_env;
pub mod relay_share;
pub mod remind;
pub mod requested_audio;
pub mod routine;
pub mod service_read;
pub mod service_write;
pub mod task;
pub mod task_sure;
pub mod unplug;
pub mod usage;
pub mod visits;
pub mod watch;

/// Whether the body plays `name` on its mood socket: one of the clips in its
/// own table (`pai_body::clips::ALL`), but `idle`, which is the body's own.
pub fn gesture_known(name: &str) -> bool {
    name != "idle" && pai_body::clips::named(name).is_some()
}

/// How long the body's clip `name` plays, if it is one.
pub fn clip_us(name: &str) -> Option<u64> {
    pai_body::clips::named(name).map(pai_body::clips::Clip::duration_us)
}

/// With `PAI_BODY_REQUESTS=on`, each gesture and move a skill sends on the
/// body's mood socket says who asks (#940).
pub const BODY_REQUESTS_ENVIRONMENT: &str = "PAI_BODY_REQUESTS";

/// `PAI_ADDONS=on`: skills of kind `addon` run and write their proposals
/// on `addon/proposal` (`docs/addons.md`). Off unless set: without it they
/// are not loaded, and nothing new is published.
pub const ADDONS_ENVIRONMENT: &str = "PAI_ADDONS";

/// `pai-cloud`'s switch for the app's "needs a part" mark (#9668).
/// `pai-skills` itself always keeps by needs ([`Parts::keep_by_needs`]).
pub const NEEDS_ENVIRONMENT: &str = "PAI_SKILL_NEEDS";

/// The installer writes one marker per declared part here (#10751).
pub const PARTS_DIR: &str = "/etc/pai/parts";

/// Only these fixed names are ever looked up on disk, never manifest input.
pub const NEED_PARTS: [&str; 8] = [
    "voice",
    "body",
    "eyes",
    "light",
    "ears",
    "air",
    "expression",
    "controls",
];

/// The formats of `skill.toml` this build reads: 1 (no `format` key, or
/// `format = 1`) and 2 (`format = 2`, #3822's gap 7). In format 2 `look` is
/// presence alone and `camera` the only picture; any other is refused by
/// name, never guessed at.
pub const FORMATS: [u32; 2] = [1, 2];

/// What format 2's `look` gives without `topics` naming them: who is there,
/// how near and which way they face, and someone standing up to leave (the
/// protocol's `person.*` events, docs/control.md). The same two a pushed
/// skill's `look` reads (`dev::PUSHED_TOPICS`, #3879), so presence has one
/// definition.
pub const PRESENCE_TOPICS: [&str; 2] = ["humans/faces/tracked", "room/stood_up"];

/// `PAI_DESK_TIME=on` (#7694): a note's [`SITTING_SLOT`] says the person's
/// current sitting at the desk, from `room/activity`'s `sitting_s`, so the
/// voice's follow-up to a nudge knows what the nudge was about. The voice's
/// `desk_time` function goes with the same switch. Off unless set: the slot
/// is dropped and the note is said as before.
pub const DESK_TIME_ENVIRONMENT: &str = "PAI_DESK_TIME";

/// Where a note says the current sitting ([`DESK_TIME_ENVIRONMENT`]): any
/// plain `say` that holds it. A skill opts in by writing it in its note, no
/// list of skills here; it is filled only for a core skill that may read
/// `room/activity`, from its newest value that lasts, and dropped otherwise
/// (`sitting_now`, `sitting_told`).
pub const SITTING_SLOT: &str = "{sitting}";

/// Topics no skill may read, whatever it lists (#7267): an agent's steps
/// carry its tool's arguments and the start of its results (`tasks/step`),
/// and a turn's decision names the tools the lamp called for what was said
/// (`voice/decision`); only the owner's dev monitor shows them. A skill
/// that lists one is refused at load, and [`Permissions::refuses_reading`]
/// refuses it too. `robot/did` is the third (#7757): what the lamp did, and why,
/// is the voice's own to keep, and a skill triggered by it would be triggered
/// by its own runs. `voice/exchange` is the fourth (#9211): a turn's
/// exchange with the model, its tools' names and times (its words never go
/// on the bus), shown by the owner's dev monitor only. `brain/events` and
/// `tasks/engines` are the fifth and sixth (#10724): a task handed to a
/// brain and the engines' readiness are the owner's brain state, and a skill
/// whose run hands work to a brain would be woken by its own hand-over. The
/// brain's mirrors (#10724) are the rest: `brain/turn`, `brain/reply` and
/// `brain/run` (a run's phases and its tools' names, the same kind of data as
/// `tasks/step`), and a skill's own `do.task` publishes all three, so a skill
/// triggered by them would be triggered by its own runs. So are the receipts
/// of what a skill's runs make: its start and its tool calls (`brain/calls`),
/// its brain's model calls (`cloud/model_calls`), stops (`brain/cut`) and
/// approvals (`tasks/approvals`); and `brain/config`, the brain's setup by
/// its files, is no skill's business. `humans/seems` is the fifteenth (#1671):
/// how the near face seems is read on the lamp for Mood, and a skill can send
/// what it reads off the lamp. `humans/doing_now` is the sixteenth (#10529), for
/// the same reason: what the person at the desk is doing, as the lamp's own
/// eyes read it, stays on the lamp.
pub const NEVER_READ: [&str; 16] = [
    "tasks/step",
    "voice/decision",
    "robot/did",
    "voice/exchange",
    "brain/events",
    "tasks/engines",
    pai_msgs::BrainTurn::TOPIC,
    pai_msgs::BrainReply::TOPIC,
    pai_msgs::BrainRun::TOPIC,
    pai_msgs::BrainCall::TOPIC,
    pai_msgs::BrainCut::TOPIC,
    pai_msgs::TaskApproval::TOPIC,
    pai_msgs::ModelCall::TOPIC,
    pai_msgs::BrainConfig::TOPIC,
    "humans/seems",
    "humans/doing_now",
];

/// The topics a `[[while]]`'s `broken_by` may name, each with its rule
/// ([`breaks`]): words heard, the lamp's name heard, a new push on the
/// lamp, and a touch.
pub const BROKEN_BY: [&str; 4] = ["voice/heard", "name/heard", "body/hand", "controls/touch"];

/// Why a skill reads a `broken_by` topic ([`Skill::listens`]).
const BROKEN_BY_READ: &str = "a [[while]]'s broken_by";
/// How a `drops_kept` `[[while]]` reads the privacy slide (#7668): told by
/// the program on a change ([`Engine::privacy`]), from the bus's newest
/// `voice/privacy` as the watches read it, never subscribed (the voice
/// renews that lease every 10 ms: Heron's P2 on #7668).
const PRIVACY_TOLD: &str = "the privacy slide, told by the program";
/// The topic a `drops_kept` `[[while]]` reads ([`Engine::privacy`]).
pub const PRIVACY_TOPIC: &str = "voice/privacy";

/// Whether `value` on `topic` begins again a clock carried `through`: what
/// was heard, only with a letter or a digit in it (a sound heard as no words
/// does not); the lamp's name, any hearing of it, written down or not (El's
/// and reviewer-two's P2 on #3092: "Hey Lamp" from out of view may come with
/// no words); a hand, only a new push, pushing where `before` (the topic's
/// last value that still lasts) was not or there was none (#1672's lamp row
/// on lamp-06c1: a push held or reported steadily restarted the clock at
/// every message); a touch, any one the controls say is on (reviewer-two on
/// #3092: a tap on an awake lamp).
fn breaks(topic: &str, value: &Value, before: Option<&Value>) -> bool {
    match topic {
        "voice/heard" => value["text"]
            .as_str()
            .is_some_and(|text| text.chars().any(char::is_alphanumeric)),
        "name/heard" => serde_json::from_value::<NameHeard>(value.clone())
            .is_ok_and(|name| name.check().is_ok()),
        "body/hand" => {
            let pushed = |value: &Value| value["pushed"].as_bool() == Some(true);
            pushed(value) && !before.is_some_and(pushed)
        }
        "controls/touch" => serde_json::from_value::<TouchEvent>(value.clone())
            .is_ok_and(|touch| touch.enabled && touch.check().is_ok()),
        _ => false,
    }
}

/// The engine's local clock value, produced internally rather than by a
/// bus publisher. Clock triggers still pass the usual conditions and gate.
pub const LOCAL_CLOCK_TOPIC: &str = "clock/local";

/// A gesture's or a move's datagram for the body's mood socket. With
/// `skill`, it says who asks, `skill:<name>` at `skill` priority, as a body
/// with `--arbitration on` weighs it (#940); with its switch off, a body
/// with #1239 ignores the two fields (except a `skill:` source on one of the
/// five long dances, which it keeps), and only an older one refuses them.
pub fn body_ask(mut ask: Value, skill: Option<&str>) -> String {
    if let Some(skill) = skill {
        ask["source"] = json!(format!("skill:{skill}"));
        ask["priority"] = json!(pai_msgs::Priority::Skill);
    }
    ask.to_string()
}

/// The body's step: `pai_body::body::TICK`, which is built for Linux alone.
pub const BODY_STEP_US: u64 = 20_000;

/// A clip's length and this is when the body would have played it out had
/// it begun the clip as it was sent: the earliest the light is given back
/// after the last clip, and, with 3 s more, how long the next waits for
/// `body/gesture` to say `over`. The body reads a gesture once, at a step,
/// and lets a clip go at the first step that reaches its length, after that
/// step's read (`crates/body/src/body.rs`); 5 steps (100 ms) cover that and
/// steps run late on a loaded lamp. The next clip itself is sent on `over`
/// (#1199).
pub const CLIP_GAP_US: u64 = 5 * BODY_STEP_US;
// A few of the body's steps, and at least 60 ms (the reviewer on #1012).
const _: () = assert!(CLIP_GAP_US >= 3 * BODY_STEP_US && CLIP_GAP_US >= 60_000);

/// What the voice keeps of what a person said (`crates/voice/src/thread.rs`):
/// the most bytes, and how long a piece not finished waits for more.
const HEARD_BYTES: usize = 300;
const HEARD_WITHIN_US: u64 = 20_000_000;

/// Adds `text` to `to` as the voice's thread does: control characters and
/// whitespace as one space, and nothing past `most` bytes.
fn add_heard(to: &mut String, text: &str, most: usize) {
    for c in text.chars() {
        let c = if c.is_control() || c.is_whitespace() {
            ' '
        } else {
            c
        };
        if to.len() + c.len_utf8() > most || (c == ' ' && to.ends_with(' ')) {
            continue;
        }
        to.push(c);
    }
}

/// The whole words of `text`, lowercase: what is between characters that
/// are not letters or digits.
pub(crate) fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}
/// The most values a tool's choice may have.
const MOST_CHOICES: usize = 16;
/// The pose a skill may hold on the body's mood socket (#1011): `reading`
/// looks down at the desk and leans forward while it is said again, at
/// least every 1.5 s. The voice's own moods are not a skill's.
pub const MOODS: [&str; 1] = ["reading"];
/// How long a skill may hold a pose.
pub const MOOD_AT_MOST_US: u64 = 120_000_000;
/// A light show's frames (#1679): 2 to 30 of them, each shown 2 to 20 s,
/// the whole show a minute at most. Slow enough to read as a light that
/// changes, never a flicker: a lamp is not a machine.
pub const SHOW_FRAMES: std::ops::RangeInclusive<usize> = 2..=30;
pub const SHOW_FRAME_US: std::ops::RangeInclusive<u64> = 2_000_000..=20_000_000;
pub const SHOW_AT_MOST_US: u64 = 60_000_000;
/// The longest a held-back chance may wait for its conditions.
const MOST_WAIT_US: u64 = 3_600_000_000;
/// How long a face message counts when its header names no lifespan: the
/// eyes' two seconds. A value on another topic counts until it is replaced.
pub(crate) const FACE_LIFESPAN_MS: u64 = 2_000;
const ROUTINE_VOICE_FRESH_US: u64 = 3_000_000;
/// How long a held run's trigger topic may say nothing, when its newest
/// value names no lifespan, before the run ends (#1021: until the air part
/// says its readings expire).
pub const SILENT_ENDS_US: u64 = 15 * 60 * 1_000_000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillFile {
    /// The rules' format ([`FORMATS`]): left out, format 1.
    format: Option<u32>,
    /// Installed core skills can remain disabled until their lamp check.
    #[serde(default = "enabled_by_default")]
    enabled: bool,
    #[serde(default)]
    needs: Vec<String>,
    /// `core` (comes with the lamp and is never removed) or `installable`
    /// (put on and taken off by its owner); `installable` without it.
    kind: Option<String>,
    /// The skill's own version, `MAJOR.MINOR.PATCH`: what a package says.
    version: Option<String>,
    /// What the skill may read and use; nothing without it.
    #[serde(default)]
    permissions: Permissions,
    /// One `[trigger]` table, or `[[trigger]]` tables.
    trigger: Option<toml::Value>,
    #[serde(default, rename = "while")]
    conditions: Vec<TestFile>,
    ask: Option<AskFile>,
    /// A function the model may call, which runs the steps.
    tool: Option<String>,
    /// The phrases that ask for the skill (#6772): a heard line that is one
    /// of them, said plainly, calls its tool in code on the voice's second
    /// route (`PAI_SKILL_NAMED`), as its tool's name said does
    /// ([`checked_asks`]).
    #[serde(default)]
    asks: Vec<String>,
    /// A file of the skill's folder whose section the choice names is told
    /// to the tool's call after its note (#5790, [`knowledge`]).
    knowledge: Option<String>,
    /// The tool's one argument the model picks from named values.
    choice: Option<ChoiceFile>,
    /// The tool's one argument that is yes or no.
    flag: Option<FlagFile>,
    /// When the tool runs again soon after it ran.
    again: Option<AgainFile>,
    /// What the model is told of a call while the tool's run, which holds
    /// no pose, is under way.
    still: Option<String>,
    /// What a skill granted `prepare_unplug` says at each outcome
    /// ([`UnplugLines`]).
    unplug: Option<UnplugLines>,
    /// What the room's presence was over the last hours, for the model
    /// (#1685, "was anyone here while I was out?").
    history: Option<HistoryFile>,
    /// What the voice says of the news a `say = { from = "tasks" }` asks
    /// for, in the skill's own words (`[news.words]`, #940): the voice
    /// reads them from the installed file; here they are checked.
    news: Option<pai_voice::skill_words::Section<pai_voice::skill_words::NewsWords>>,
    /// The same for a `say = { from = "schedule" }`, a due reminder
    /// (`[reminder.words]`, #940).
    reminder: Option<pai_voice::skill_words::Section<pai_voice::skill_words::ReminderWords>>,
    /// The core onboarding runner's order and words, checked by the same
    /// validator Voice uses when it takes its service-start snapshot.
    onboarding: Option<pai_voice::onboarding::skill::Definition>,
    /// The startle's move (#2822): Expression reads it from the installed
    /// file and plays it as its reflex; here it is checked by Expression's
    /// own check, and the skill is never run.
    startle: Option<pai_expression::startle::Startle>,
    /// Local hours when the skill never starts itself.
    quiet: Option<QuietFile>,
    /// The most runs it starts itself a local day (#1685's nudges).
    most_a_day: Option<u32>,
    /// Local hours when alone it may start itself: `[quiet]`'s opposite.
    active: Option<QuietFile>,
    /// A budget of runs an hour, shared by every skill of its group.
    budget: Option<BudgetFile>,
    /// A rest until the next morning after runs nobody noticed.
    rest: Option<RestFile>,
    /// A search a person asked for (#1685): its looks, and what the model
    /// is told past the last.
    search: Option<SearchFile>,
    /// A function the model calls to snooze the skill or turn it off.
    stop: Option<StopFile>,
    /// `[apart]` (#9053): the skill joins a group's `apart` from outside
    /// its `[stop] group` (the seen reactions; Stuffy air is not one).
    #[serde(default)]
    apart: Option<ApartFile>,
    /// A watch, turned on and off by the skill's tool ([`watch`]).
    watch: Option<watch::WatchFile>,
    /// Output ceilings are independent of a presentation's permission.
    limits: Option<routine::LimitsFile>,
    /// What a `do.task`'s script may reach through pai-control, each one
    /// of its grants ([`task::grants_of`], #6305): only beside a `do.task`.
    grants: Option<Vec<String>>,
    /// The variables' names its `do.task`'s run needs, their values given
    /// in the app and kept by pai-services (`PAI_SKILL_SECRETS`,
    /// `pai_services::skill_secrets`): only beside a `do.task`, never a
    /// value. pai-tasks reads them through pai-services, not here.
    secrets: Option<Vec<String>>,
    #[serde(rename = "do", default)]
    steps: Vec<StepFile>,
}

/// `[budget]`: the skills naming one `group` start at most `per_hour` runs
/// an hour between them (#1685: one nudge an hour, the lamp's whole).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BudgetFile {
    group: String,
    per_hour: u32,
    /// The least time between two runs of the group (#5207).
    gap: Option<String>,
    /// A run that said nothing gives its place in the group's hour back
    /// (#5207, Fourteen's finding on #5208).
    #[serde(default)]
    give_back_unsaid: bool,
    /// The most runs the group starts a local day between its skills,
    /// counted from the lamp's local day start as `most_a_day` is (#6543).
    per_day: Option<u32>,
    /// A `follows` word of a member counts as one of the group's runs: it
    /// spends the group's hour, day and gap, and waits for them (#6543).
    #[serde(default)]
    follows_count: bool,
}

/// `[rest]`: after `after_ignored` runs in a row that nobody noticed within
/// `within` of each, the skill rests until the next morning.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestFile {
    after_ignored: u32,
    within: Option<String>,
}

/// `[rest]` as loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rest {
    pub after_ignored: u32,
    pub within_us: u64,
}

/// The most runs a day a skill may say it starts itself.
pub const MOST_A_DAY_AT_MOST: u32 = 24;
/// The most runs an hour a group may share.
pub const PER_HOUR_AT_MOST: u32 = 6;
/// The most runs a day a group may share (#6543).
pub const PER_DAY_AT_MOST: u32 = 48;
/// The least `[budget] gap` a skill may name.
const BUDGET_GAP_LEAST_US: u64 = 60_000_000;
/// How long after a run a look or a movement counts as noticing it, when
/// `[rest]` names no `within`.
pub const NOTICED_WITHIN_US: u64 = 60_000_000;
/// The morning a rest or a snooze lasts until, local minutes of the day: 06:00.
pub const MORNING: u16 = 6 * 60;
/// A face that moved this share of the picture across or down since the
/// run, or grew or shrank by this share of its height, has moved.
pub const NOTICED_MOVE: f32 = 0.15;
pub const NOTICED_SIZE: f32 = 0.25;
const HOUR_US: u64 = 3_600_000_000;
/// A `[stop] group` skill's line never heard keeps its chance
/// ([`Engine::unsaid`]), but runs again no sooner than this after the try
/// (the owner, 27 Nov, ~17:15: "Retry no sooner than 30 s"): a lamp whose
/// voice refuses its line does not turn to the face each few seconds. Behind
/// the privacy slide or a mute an `apart` member lets it pass instead
/// ([`Engine::let_pass`], #9053).
pub const UNHEARD_RETRY_US: u64 = 30_000_000;
/// How long a member's wait for its group's hour still counts after it was
/// last held back for it: past that it is not waiting any more (its trigger
/// ended, or something else holds it back).
pub const BUDGET_WAIT_LIVE_US: u64 = 120_000_000;
/// `[stop]`: the function by which a person snoozes what the skill starts
/// itself, or turns it off or on again (#1685).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StopFile {
    tool: String,
    about: String,
    #[serde(default)]
    when: Option<String>,
    #[serde(default)]
    done: Option<StopDoneFile>,
    #[serde(default)]
    group: Option<String>,
    /// Never within this of another member's line (the owner, 27 Nov).
    #[serde(default)]
    apart: Option<String>,
    /// The most lines its `apart` group says a local day (#9053).
    #[serde(default)]
    per_day: Option<u32>,
    /// The word a shared stop names this skill by (#6543), beside its name.
    #[serde(default)]
    kind: Option<String>,
}

/// `[stop.done]`: a way of the `[stop]` function that says the person just
/// did what the skill nudges them to (c6972988862: "I just had water"),
/// which rests this skill alone for a while.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StopDoneFile {
    how: String,
    #[serde(rename = "for")]
    rest: String,
    about: String,
}

/// `[apart]` (#9053): never within `for` of another line of a skill of
/// `group`, as a `[stop] apart` of that group, from a skill outside the
/// `[stop] group` (or with none).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ApartFile {
    group: String,
    #[serde(rename = "for")]
    apart: String,
    /// The most lines the group says a local day (#9053).
    #[serde(default)]
    per_day: Option<u32>,
}

/// `[stop]` as loaded: the function's name and when to call it, as the
/// model is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stop {
    pub tool: String,
    pub about: String,
    /// When to call it and when not, in short (#6218): the tools file's
    /// `when` with [`SUMMARY_ENVIRONMENT`] on.
    pub when: Option<String>,
    /// `[stop.done]`: its own way, beside [`STOP_WAYS`].
    pub done: Option<StopDone>,
    /// `[stop] group` (#7401): the skills under the skills folder that name
    /// it share the function as a `[budget]` group's do, in a skill with no
    /// `[budget]` (the seen reactions and the wellbeing nudges, with no
    /// limit of their own). Named as a `[budget]` group is, the function is
    /// that group's too (#8377: Posture keeps the wellbeing nudges' stop
    /// without their hour; the owner, 27 Nov: the wellbeing nudges in no
    /// budget).
    pub group: Option<String>,
    /// `[stop] apart` (the owner, 27 Nov: "it must not sound like a machine
    /// reading out a list"): a member of the `[stop] group` never starts
    /// within this of any member's start, its own included save its retry
    /// of a line never heard (#9053), by the largest any member names; held back, its chance is kept and taken once it has passed,
    /// if its trigger still holds. No count: no hour's, no day's. 0 when
    /// not named.
    pub apart_us: u64,
    /// `[stop] per_day` (#9053): the most lines its `apart` group says a
    /// local day ([`Skill::apart_per_day`]).
    pub apart_per_day: Option<u32>,
    /// The word a call of a shared stop may name this skill by, beside its
    /// name, as [`STOP_KIND`] (#6543): "drinks" for "stop telling me about
    /// drinks". Declared by any skill sharing the function, the function
    /// offers the choice; with none declared it is as before, byte for byte.
    pub kind: Option<String>,
}

/// `[stop.done]` as loaded: a value of the function's `how` that rests only
/// the skills declaring it, each for its `for`, from the call on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StopDone {
    /// The value, a lowercase letter, then at most 31 lowercase letters,
    /// digits and `_`, none of [`STOP_WAYS`].
    pub how: String,
    /// How long the skill starts nothing itself, 1 minute to 6 hours.
    pub for_us: u64,
    /// What the value means, told to the model with `how`'s values.
    pub about: String,
}

/// The longest a `[stop.done]` rests its skill.
pub const STOP_DONE_MOST_US: u64 = 6 * 3_600_000_000;
/// The most a `[stop.done]`'s `about` may say.
pub const STOP_DONE_ABOUT_MOST_BYTES: usize = 160;

/// The one argument of a `[stop]` function, and its values: `snooze` until
/// the next local morning, `off` until it is asked for again, `on` again.
pub const STOP_CHOICE: &str = pai_voice::use_skill::STOP_CHOICE;
pub const STOP_WAYS: [&str; 3] = pai_voice::use_skill::STOP_WAYS;
/// The yes-or-no of a `[stop]` function its group's skills share: true for
/// every one of them, as "the nudges", plural or in general, asks (#7473);
/// left out for the one that nudged last, as "that one" or "this nudge".
pub const STOP_ALL: &str = "all";
/// The word of a shared `[stop]` function naming one kind of its skills
/// (#6543): a skill's `[stop] kind`, or its name. Given, only the skills of
/// that kind are stopped or put on again, and `all` is not read. The same
/// name `use_skill` passes on ([`pai_voice::use_skill::KIND`]). A list of
/// kinds is taken too, each one's skills (#7473: the voice sets it from the
/// person's own words, "the water and eye nudges").
pub const STOP_KIND: &str = pai_voice::use_skill::KIND;
/// The most a `[stop] kind` may say: lowercase letters, digits and hyphens.
pub const STOP_KIND_MOST_BYTES: usize = 32;
/// Said after a shared stop's `about` when it offers a [`STOP_KIND`]
/// (#7473): on lamp-06c1 the model, told only the `about`, stopped the last
/// nudge for "snooze only the eyes nudges", 3 of 3, and never passed a kind.
pub const STOP_KIND_LEAD: &str = "When they name a kind ('stop the water nudge', 'no more eye nudges'), give that kind: never all, and never the one that came last.";
/// The most a `[stop]`'s `about` may say.
pub const STOP_ABOUT_MOST_BYTES: usize = 512;
/// The most a `when` may say: `SKILL.md`'s, or a `[stop]`'s (#6218).
pub const WHEN_MOST_BYTES: usize = 200;

/// Whether `kind` is a `[stop] kind`: a lowercase letter, then lowercase
/// letters, digits and single hyphens between them, at most
/// [`STOP_KIND_MOST_BYTES`].
fn stop_kind_word(kind: &str) -> bool {
    kind.len() <= STOP_KIND_MOST_BYTES
        && kind.starts_with(|c: char| c.is_ascii_lowercase())
        && !kind.ends_with('-')
        && !kind.contains("--")
        && kind
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// A kind as a call's and a skill's are matched: its case, and a hyphen,
/// underscore or space between words, not told apart.
fn stop_kind_folded(kind: &str) -> String {
    kind.trim()
        .to_lowercase()
        .split(['-', '_', ' '])
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// A `when` as kept: some text, at most [`WHEN_MOST_BYTES`], with no
/// control characters. Any other is left out with a journal line, never a
/// refusal: the skill loads as it did without one, so a Store skill's
/// stray `when:` never stops it loading with the switch off (Twelve's P3
/// on #6521). The repo's own are held to the bound by its tests.
fn checked_when(when: Option<String>, whose: &str) -> Option<String> {
    match when {
        Some(when)
            if when.trim().is_empty()
                || when.len() > WHEN_MOST_BYTES
                || when.chars().any(char::is_control) =>
        {
            eprintln!(
                "pai-skills: {whose} when is left out: at most {WHEN_MOST_BYTES} bytes, not empty, with no control characters"
            );
            None
        }
        when => when,
    }
}
/// The file in `--state-dir` that keeps the skills turned off: one line
/// each, the skill's name, and nothing else.
pub const OFF_FILE: &str = "off";
/// What the model is told when it calls the function of a skill turned
/// off by a person, by voice or in the app ([`Engine::tool`]): it ran
/// nothing. The voice's own text (`pai_voice::made_turn::FUNCTION_OFF`),
/// which knows such an answer by it and, for the owner's heard ask, turns
/// the skill on and runs it again in the same turn (#7562).
pub const TOOL_TURNED_OFF: &str = pai_voice::made_turn::FUNCTION_OFF;
/// The file in `--state-dir` beside [`OFF_FILE`] that keeps the core skills
/// shipped off that the person turned on (#2585, `lamp-update`'s
/// `product_skills::ON`): one name a line, kept on through a round.
pub const ON_FILE: &str = "on";
/// The file in `--state-dir` beside [`OFF_FILE`] that keeps the owner's yes
/// to a skill seeing the camera's picture (#3504, the look/camera split's
/// piece C): one name a line, written only by the manage helper
/// ([`package::camera`]). A skill that is not core sees the picture only
/// while its name is here ([`Engine::picture_refused`]), and the Store
/// installs a package that asks it only once it is.
pub const CAMERA_FILE: &str = "camera";
/// The file in `--state-dir` beside [`CAMERA_FILE`] that keeps the owner's
/// yes to a skill hearing [`SEEN_MORE_TOPIC`] (#6543, the `seen_more` use):
/// one name a line, written only by the manage helper
/// ([`package::seen_more`]), as the camera's. A skill, core or not, that
/// names the topic receives nothing from it while its name is not here: no
/// trigger, no `[[while]]`, no `sooner` reads it ([`Engine::reread_seen_more`]),
/// but for [`SEEN_PRODUCT`] while the desk-noticing yes stands.
pub const SEEN_MORE_FILE: &str = "seen_more";
/// The file in `--state-dir` beside [`OFF_FILE`] that keeps which one-time
/// carries were made, one name a line ([`read_names`], [`keep_names`]): only
/// [`CARRIED_POSTURE`] for now. A carry named here is never made again.
pub const CARRIED_FILE: &str = "carried";
/// The carry of a stop from Sit back to Posture (#6543, the Reviewer-lead's
/// P2 on #8377): until Posture was its own skill, "posture" and "slouch"
/// were Sit back's stop words, so a person who said "stop the posture
/// nudges" has `sit-back` off or snoozed. At the first load of this build
/// ([`Engine::keep_off_in`]) that off, snooze or `[stop.done]` rest is given
/// to `posture` too, once: the name is then kept in [`CARRIED_FILE`], so
/// `posture` turned on again stays on.
pub const CARRIED_POSTURE: &str = "posture";
/// The skill whose stops [`CARRIED_POSTURE`] carries from.
const CARRIED_POSTURE_FROM: &str = "sit-back";
/// What the owner's [`SEEN_MORE_FILE`] yes gives: tiredness, desk work and
/// celebrating (`pai_msgs::HumanDoingMore`, `PAI_SEEN_MORE_DOINGS=on`).
pub const SEEN_MORE_TOPIC: &str = pai_msgs::HumanDoingMore::TOPIC;
/// The four seen reactions retained on earlier installs (#6543). The owner's call (23 Nov on #7668):
/// the desk-noticing yes covers them, so a core skill of one of these names,
/// not pushed, hears [`SEEN_MORE_TOPIC`] while that yes stands
/// ([`DESK_NOTICING_YES`], [`desk_covers`]), as if its name were in
/// [`SEEN_MORE_FILE`]. Taking the yes back or a forget (which removes it)
/// takes that away. Each keeps its own off and the shared `seen_remarks`
/// stop; any other skill still needs its own `seen_more` yes.
pub const SEEN_PRODUCT: [&str; 4] = ["seen-celebrate", "seen-drink", "seen-eat", "seen-tired"];
/// The owner's desk-noticing yes (`pai_msgs::consent::SEEN_ACTIVITY`'s
/// file), the one `pai-seen` takes on `consent/state` before it looks:
/// read from the file by [`desk_noticing_yes`] with
/// `pai_msgs::consent::allowed`'s rule only for the app's skills list
/// (pai-cloud); pai-skills takes it on the topic, as pai-seen does.
/// `pai-seen` says [`SEEN_MORE_TOPIC`] only once the on line that names
/// tiredness, desk work and celebrating has begun for this yes, so nothing
/// reaches [`SEEN_PRODUCT`] before the person heard what the lamp reads.
pub const DESK_NOTICING_YES: &str = "/var/lib/pai/consent/seen-activity.json";

/// Whether the desk-noticing yes at `path` stands, by
/// `pai_msgs::consent::allowed`'s rule with `PAI_NOTICING_BY_DEFAULT`'s
/// default, as the voice reads it for `consent/state`: the app's skills
/// list's read (pai-cloud).
pub fn desk_noticing_yes(path: &Path) -> bool {
    pai_msgs::consent::allowed(
        path,
        pai_msgs::consent::SEEN_ACTIVITY,
        pai_msgs::consent::noticing_by_default(),
    )
}

/// Whether the desk-noticing yes covers `skill` ([`SEEN_PRODUCT`]): one of
/// the four names, core and not pushed.
pub fn desk_covers(skill: &Skill) -> bool {
    SEEN_PRODUCT.contains(&skill.name.as_str())
        && skill.kind == SkillKind::Core
        && skill.pushed_by.is_none()
}

/// Whether `skill` hears [`SEEN_MORE_TOPIC`]: its name kept in
/// [`SEEN_MORE_FILE`] (`kept`), or covered by the desk-noticing yes while
/// it stands (`desk`, [`desk_covers`]).
fn hears_more_with(kept: &BTreeSet<String>, desk: bool, skill: &Skill) -> bool {
    kept.contains(&skill.name) || (desk && desk_covers(skill))
}

/// The most a names file ([`read_names`]) is read to: far more than every
/// skill's name, one a line.
pub const NAMES_MOST: u64 = 256 * 1024;

/// The names kept in `file` ([`OFF_FILE`], [`ON_FILE`], [`CAMERA_FILE`],
/// [`SEEN_MORE_FILE`] or [`CARRIED_FILE`]),
/// one a line; a line that is not a skill's name is passed over, and no
/// file is none. The one reader of each, for the running program and the
/// manage helper.
/// Read through its folder's handle as a regular file only: never through a
/// link, never waiting on what is there, and at most [`NAMES_MOST`] bytes
/// (`pai_bus::files`); anything else is an error.
pub fn read_names(file: &Path) -> std::io::Result<BTreeSet<String>> {
    let read = || -> std::io::Result<String> {
        let invalid =
            |why: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, why.to_owned());
        let name = file.file_name().ok_or_else(|| invalid("no file name"))?;
        let folder = pai_bus::files::dir(file.parent().unwrap_or(Path::new(".")))?;
        let bytes = pai_bus::files::read_regular_at(&folder, name, NAMES_MOST)?
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;
        if bytes.len() as u64 > NAMES_MOST {
            return Err(invalid("over its bound"));
        }
        String::from_utf8(bytes).map_err(|_| invalid("not UTF-8"))
    };
    match read() {
        Ok(text) => Ok(text
            .lines()
            .map(str::trim)
            .filter(|name| plain_name(name))
            .map(str::to_owned)
            .collect()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeSet::new()),
        Err(error) => Err(error),
    }
}

/// `names` written whole to `file`, one a line: a file beside it, synced,
/// then moved over it, and the folder synced, so a power cut leaves the
/// old file or the new one whole, never an empty one, and the move itself
/// holds (the reviewer's P3 on #1837, as #1732's daily journal does). The
/// one writer of [`OFF_FILE`], [`ON_FILE`], [`CAMERA_FILE`],
/// [`SEEN_MORE_FILE`] and [`CARRIED_FILE`]: a `[stop]`'s off and on, the
/// app's ([`package::turn`], [`package::camera`], [`package::seen_more`]),
/// and the one-time carries made ([`Engine::keep_off_in`]). Root's helper writes it in a folder
/// another user owns (the reviewer's P2 on #2878), so the file beside is
/// only ever made new (`O_CREAT | O_EXCL`, which never follows a link): a
/// file left there by a cut-off run is removed first, and a link there is
/// refused, its target untouched.
pub fn keep_names(file: &Path, names: &BTreeSet<String>) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let lines: String = names.iter().map(|name| format!("{name}\n")).collect();
    let new = file.with_extension("new");
    match fs::symlink_metadata(&new) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(std::io::Error::other(format!(
                "{} is a link: refused",
                new.display()
            )));
        }
        Ok(_) => fs::remove_file(&new)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(libc::O_NOFOLLOW)
        .mode(0o644)
        .open(&new)?;
    std::io::Write::write_all(&mut out, lines.as_bytes())?;
    out.sync_all()?;
    fs::rename(&new, file)?;
    if let Some(folder) = file.parent() {
        fs::File::open(folder)?.sync_all()?;
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QuietFile {
    from: String,
    to: String,
}

/// A trigger's `days` (#6066): a list of day names, or one name alone
/// (`days = "weekdays"`).
#[derive(Deserialize)]
#[serde(untagged)]
enum DaysFile {
    One(String),
    List(Vec<String>),
}

/// A trigger's `rearm`: a word, or a line its field must stay past for a
/// while.
#[derive(Deserialize)]
#[serde(untagged)]
enum RearmFile {
    Word(String),
    Line(RearmLine),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RearmLine {
    above: Option<f64>,
    below: Option<f64>,
    #[serde(rename = "for")]
    lasting: Option<String>,
    /// `{ still = D }` (#7668, the owner's call): again only once the
    /// trigger's `rise` has not risen for D, one chance a stretch.
    still: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChoiceFile {
    name: String,
    about: String,
    one_of: Vec<String>,
    /// The value a call that gives none is made as (#1679: a light show
    /// asked with no hint is a party). Without it, such a call has none.
    default: Option<String>,
    /// In a skill with a trigger and no tool (#1669 (e), watching someone
    /// leave): the choice is this field of the message that fired it, as
    /// it is when the steps are made. A message whose value is not in
    /// `one_of`, or has none, does not hold the trigger ([`chooses`]).
    field: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct FlagFile {
    name: String,
    about: String,
}

/// `[search]`: a tool's calls that are one search (#1685, "look for my
/// keys"): at most `looks` of them, the first at the choice's default.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchFile {
    looks: u32,
    give_up: String,
    #[serde(default)]
    found: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    walk: Vec<String>,
    #[serde(default)]
    looked: BTreeMap<String, String>,
}

/// A search a person asked for, as loaded: its calls are the looks of one
/// run, the first starting it and the others made while it is under way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    /// The most looks of one search: one past them is refused with `give_up`.
    pub looks: u32,
    /// What the model is told, as an error, of a look past the last: to say
    /// kindly that it cannot see the thing from here.
    pub give_up: String,
    /// What the model is told when it calls with the choice [`FOUND`]:
    /// the thing is seen, so nothing is looked at again, nothing moves and
    /// nothing is counted, and the head stays held where it found it.
    pub found: Option<String>,
    /// What the second voice route tells the model, once a search, of a
    /// look it left with no call (docs/second-voice.md, the look's note).
    pub note: Option<String>,
    /// The places the second route's walk goes on to after the note, in
    /// order, each once a search: a place already looked at is skipped.
    pub walk: Vec<String>,
    /// By place, where a walked look's turn says it looked ("to the left").
    pub looked: BTreeMap<String, String>,
}

/// The longest a search's `looked` may say a place in: a few words.
const LOOKED_AT_MOST: usize = 64;

/// The choice a search's model calls with once it sees the thing (#1871):
/// a place that is no place, so the search can tell "found" from a look
/// that was not made.
pub const FOUND: &str = "found";

/// What the model is told of a `found` with no look held (#2262): before
/// the search's first look, or after it ended.
pub const FOUND_BEFORE_A_LOOK: &str =
    "Nothing is being looked at now: look first, with a place, and say found only once you see it.";

/// What the model is told of a call to a skill that asks the camera's
/// picture while the owner's yes to it is not kept (#3504's piece C,
/// [`Engine::picture_refused`]): the whole call is refused, nothing moved.
pub const CAMERA_NOT_ALLOWED: &str =
    "The owner hasn't allowed this skill's camera; they can allow it in the app.";

/// What the model is told of a call that turns the reading pose toward a
/// place while the body has no measured gaze (#5766's P2: a factory lamp's
/// body runs without `--gaze`, and would not turn, saying nothing).
pub const CANNOT_TURN: &str = "I can't turn toward it: my turn isn't measured yet. Say so in a few words and ask them to move it in front of you; never search for it.";

/// What the model is told, before why, of a call that would move the body
/// while the body is down (#6834: a customer lamp's body stopped, every
/// gesture dropped, and the voice still said it was dancing).
/// pai-voice knows this refusal by its start (`CANNOT_MOVE_SAID`, #8640):
/// keep "I can't move right now" first.
pub const CANNOT_MOVE: &str = "I can't move right now, so I did nothing. Say so in a few words; never say you are moving or dancing. Why:";

/// What the model is told, before why, of a call whose whole run is a
/// `do.task` the lamp would not hand over now (lamp-9adf, 15 Nov: "Your
/// study block is running." with the day's runs spent): nothing ran.
pub const TASK_NOT_RUN: &str = "I didn't start it, so nothing is running. Say so in a few words, and why; never say it is running or done. Why:";

/// Why the body can't move a skill's gesture, move or stand now, if it
/// can't: the lamp's `health` says its body has stopped, is let go asking
/// for a hand, has gone quiet or never came up; or the body says on
/// `body/limits` that it does not stand this run (`stands`), which drops
/// every gesture. Unknown (no fresh health, no limits) is not down.
pub fn body_down(health: Option<&pai_msgs::Health>, stands: Option<bool>) -> Option<String> {
    use pai_msgs::Level;
    if let Some(health) = health {
        if health.missing.iter().any(|part| part == "body") {
            return Some("my body has not started.".into());
        }
        if let Some(body) = health.items.iter().find(|item| item.name == "body") {
            match body.level {
                // A body stopped on purpose (`pai-health`'s "stopped; down
                // for N s", #8640) is said as a person would.
                Level::Error if body.message.starts_with("stopped") => {
                    return Some("my body has stopped.".into());
                }
                Level::Error if !body.message.is_empty() => return Some(body.message.clone()),
                Level::Error => return Some("my body has stopped.".into()),
                Level::Stale => return Some("my body is not running.".into()),
                Level::Ok | Level::Warn => {}
            }
        }
    }
    (stands == Some(false)).then(|| "my arm can't stand this time.".into())
}

/// The most looks a search may say it takes: a living thing looks at a few
/// places and lets it go (CLAUDE.md's rule 8).
pub const SEARCH_LOOKS_AT_MOST: u32 = 8;

/// `[history]`: a tool's call is told who was at the lamp over the last
/// `within` (#1685), from `room/presence`, times only.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryFile {
    topic: String,
    within: String,
    /// What the record says, in the skill's own words
    /// ([`visits::Words`]); a file from before them says the built-in
    /// ones, for one release.
    words: Option<visits::Words>,
}

/// `[again]`: within `within` of the tool's last run, a call runs only if
/// what was heard since asks for it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AgainFile {
    within: String,
    if_heard: Vec<String>,
    /// What the model is told when a call is refused.
    told: Option<String>,
}

/// `[again]` as loaded: each entry as its whole words, lowercase.
#[derive(Clone, Debug, PartialEq)]
struct Again {
    within_us: u64,
    if_heard: Vec<Vec<String>>,
    told: String,
}

/// What the model is told of a call while the run is under way, when the
/// skill does not say.
const STILL_TOLD: &str = "I'm still doing that.";

/// What the model is told of a call `[again]` refused, when the skill does
/// not say.
const AGAIN_TOLD: &str = "Not done: you just did this. Do it again only if they ask for it again.";

// Resolve aliases before comparing grants, indexing state, or subscribing.
// Keep the original manifest bytes for signature and digest checks.
fn native_topic<'de, D: serde::Deserializer<'de>>(de: D) -> Result<String, D::Error> {
    let name = String::deserialize(de)?;
    Ok(pai_bus::compat::native(&name).to_owned())
}

fn native_topics<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Vec<String>, D::Error> {
    let mut names = Vec::<String>::deserialize(de)?;
    for name in &mut names {
        let native = pai_bus::compat::native(name);
        if native != name {
            *name = native.to_owned();
        }
    }
    Ok(names)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TriggerFile {
    #[serde(deserialize_with = "native_topic")]
    topic: String,
    /// The trigger's name, which a step's `on` names.
    name: Option<String>,
    /// A field that is a list: each of its items is watched on its own.
    each: Option<String>,
    /// The field of an item that names it, with `each`.
    key: Option<String>,
    when: Option<String>,
    /// Scalar field paths compared together by `when = "changes"`.
    changes: Option<Vec<String>>,
    field: Option<String>,
    equals: Option<toml::Value>,
    above: Option<f64>,
    below: Option<f64>,
    /// On `humans/faces/tracked`: only a face at least this share of the
    /// picture's height counts.
    near: Option<f32>,
    /// An explicitly observed empty face list, never a missing camera.
    present: Option<bool>,
    /// Local hours in which this trigger can hold.
    during: Option<QuietFile>,
    /// The local days of the week its `during` opens on (#6066).
    days: Option<DaysFile>,
    /// Consume at most one chance per local window, durably before acting.
    #[serde(default)]
    once_per_day: bool,
    /// No chance once something was heard on `voice/heard` since its
    /// `during` window opened today: the person already spoke to the lamp.
    #[serde(default)]
    unless_heard: bool,
    absent_for: Option<String>,
    #[serde(rename = "for")]
    lasting: Option<String>,
    gap: Option<String>,
    rearm: Option<RearmFile>,
    cooldown: Option<String>,
    /// Its `cooldown` and `rearm` follow the character's energy level
    /// (`pai_body::energy::GESTURE`, #6893): level 1 as written.
    #[serde(default)]
    lively: bool,
    /// A chance held back by a `[[while]]` condition waits this long, while
    /// the trigger still holds, for the conditions to hold.
    wait: Option<String>,
    /// The field rose at least this much within this while (#1684).
    rise: Option<RiseFile>,
    /// After a night the lamp rested, a chance waits for another skill's
    /// daily trigger to be judged first (#1672): its greeting comes first.
    yields_to: Option<YieldFile>,
    /// A shorter `for` while another topic's field is above a line (#3709);
    /// one table or a list of them (#6543).
    sooner: Option<SoonersFile>,
    /// Holds only within a while after another of the skill's triggers
    /// ran, once for each of its runs: a word after a nudge (#3504).
    follows: Option<FollowsFile>,
    /// A daily trigger whose run stands in for another of the skill's
    /// triggers, named, at the same moment (#5207: the day's first hello).
    instead_of: Option<String>,
    /// A `follows` word that stands in for the nudges of its skill's own
    /// `[budget]` group (#5620): while it is still to come, their due
    /// chances wait for it.
    stands_in_for_group: Option<bool>,
}

/// `sooner = { topic = "room/activity", field = "yawns", above = 0, for = "30m" }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SoonerFile {
    #[serde(deserialize_with = "native_topic")]
    topic: String,
    field: String,
    above: f64,
    #[serde(rename = "for")]
    lasting: String,
}

/// A `sooner`: one table, as before, or a list of them (#6543): a
/// trigger's ([`SoonerFile`]) or a `[[while]]`'s ([`WhileSoonerFile`]).
/// Read by its shape, so a single table's errors read as they always did.
struct SoonersFile<T = SoonerFile>(Vec<T>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for SoonersFile<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Shape<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Shape<T> {
            type Value = SoonersFile<T>;
            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a sooner table or a list of them")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<SoonersFile<T>, A::Error> {
                T::deserialize(serde::de::value::MapAccessDeserializer::new(map))
                    .map(|one| SoonersFile(vec![one]))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                seq: A,
            ) -> Result<SoonersFile<T>, A::Error> {
                Vec::deserialize(serde::de::value::SeqAccessDeserializer::new(seq)).map(SoonersFile)
            }
        }
        deserializer.deserialize_any(Shape(std::marker::PhantomData))
    }
}

/// A `[[while]]`'s `sooner` (#6543): `{ topic = "humans/doing_more", field =
/// "drank_seen", above = 0, above_to = 3599 }`. While the sooner's own field
/// is above its `above`, the `[[while]]`'s own `above` is `above_to`: the
/// number lowered, never what the `[[while]]` watches.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WhileSoonerFile {
    #[serde(deserialize_with = "native_topic")]
    topic: String,
    field: String,
    above: f64,
    above_to: f64,
}

/// `follows = { trigger = "leaned_in", within = "15m" }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FollowsFile {
    trigger: String,
    within: String,
}

/// `yields_to = { skill = "bedtime-morning", trigger = "morning" }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct YieldFile {
    skill: String,
    trigger: String,
}

/// `rise = { by = 100, within = "3m" }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RiseFile {
    by: f64,
    within: String,
}

/// A `[[while]]` condition.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TestFile {
    #[serde(deserialize_with = "native_topic")]
    topic: String,
    field: Option<String>,
    equals: Option<toml::Value>,
    /// Holds while the field is anything else (#1140: the lamp not
    /// speaking, whatever else the room's talk does).
    not_equals: Option<toml::Value>,
    above: Option<f64>,
    below: Option<f64>,
    present: Option<bool>,
    /// On `humans/faces/tracked` alone: at most this many faces in view
    /// (#3504: a comfort break is said with nobody else there).
    faces_at_most: Option<u32>,
    /// It has held this long.
    #[serde(rename = "for")]
    lasting: Option<String>,
    /// `"holds"`: it holds while its topic has said nothing yet (#1677: a
    /// rule's topic on a lamp without the rules); a value that has run out
    /// still does not hold. Left out, a silent topic never holds.
    /// `"holds_stale"` (#6543): it also holds on a value that has run out,
    /// as a topic gone quiet (`humans/doing`); a fresh value is judged as
    /// ever, its `for` counted from that value.
    unknown: Option<String>,
    /// Values of the field its clock is carried through (#1672): during a
    /// spell of one of them it does not hold, so nothing runs then, but its
    /// `for` is not begun again either. With `equals` and `for`, and only
    /// with rest through sounds on; off, read and ignored.
    through: Option<Vec<toml::Value>>,
    /// Topics whose messages begin that clock again ([`BROKEN_BY`]): words
    /// heard, a new push. With `through`.
    broken_by: Option<Vec<String>>,
    /// A lower `above` while another topic's field is above a line (#6543):
    /// one table or a list of them, each naming its own `above_to`.
    sooner: Option<SoonersFile<WhileSoonerFile>>,
    /// `true` (#6543, the seen reactions' privacy slide): once its topic
    /// says a value it does not hold on, every chance the skill's triggers
    /// keep (`wait`) is dropped, and a `rise` forgets the readings before
    /// it, so nothing seen before is said once it holds again. A chance
    /// held back by it is dropped, never kept. With a field's test, without
    /// `for` or `unknown`.
    drops_kept: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskFile {
    policy: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StepFile {
    body: Option<BodyFile>,
    light: Option<LightStep>,
    /// A note in words, or `{ from = "schedule" | "tasks" }` for words the
    /// voice keeps itself (#939): read by hand ([`say_step`]), so that a
    /// wrong one is told in plain words.
    say: Option<toml::Value>,
    /// A file in `sounds/`, by its name without `.wav`.
    sound: Option<String>,
    /// A fixed quiet cue rendered by the Say owner, without an asset file.
    cue: Option<String>,
    /// A leased rest intent, admitted by Expression's existing owner.
    rest: Option<routine::RestFile>,
    /// A fixed local WAV for a spoken tool request, after its confirmation.
    requested_audio: Option<String>,
    look: Option<bool>,
    /// The body's stand a person asked for, a percent of its own stand
    /// (#4135): read as a plain integer so that one out of range is told.
    stand: Option<i64>,
    /// `"say"`: this step and every one after it wait for the say to end.
    after: Option<String>,
    /// The name of the trigger this step is made for; for every one without.
    on: Option<String>,
    /// The values of the tool's `[choice]` this step is made for: only in a
    /// call that chose one of them (#1679: a scene's own light and pose).
    if_choice: Option<Vec<String>>,
    /// A light show, `shows/NAME.toml`: its frames in turn (#1679).
    show: Option<String>,
    /// An add-on's proposal (`kind = "addon"` only, `docs/addons.md`): what
    /// it suggests, which a judge keeps or drops.
    propose: Option<ProposeFile>,
    /// A read of one of the owner's linked services, said to them alone
    /// ([`service_read`], #5288).
    read: Option<service_read::ReadFile>,
    /// A fixed write to one of the owner's linked services, sent only as
    /// the owner said yes to it ([`service_write`], #6066).
    write: Option<service_write::WriteFile>,
    /// A timer or reminder set in the schedule, its words the skill's own
    /// ([`remind`], #6066).
    remind: Option<remind::RemindFile>,
    /// A task handed to the lamp's agent, its script in the skill's own
    /// `scripts/` ([`task`], #6305): alone in its `[[do]]` table.
    task: Option<task::TaskFile>,
    /// `run = "scripts/main.py"` (#8158): the skill's own script run by
    /// pai-tasks itself, with no agent ([`task::TaskStep::run_step`]),
    /// held to everything a `do.task` is; alone in its `[[do]]` table, and
    /// a skill's one task.
    run: Option<String>,
}

/// `propose = { ... }`: what an add-on suggests, as its folder writes it.
/// Every word in it is the folder's, read when the skill is installed.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposeFile {
    act: String,
    why: String,
    sure: f32,
    /// How long it stays worth doing: `"30s"`, at most 30 s.
    holds: String,
    light: Option<ProposeLightFile>,
    gesture: Option<String>,
    mood: Option<ProposeMoodFile>,
    note: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposeLightFile {
    colour: String,
    level: u8,
    pattern: Option<PatternFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposeMoodFile {
    energy: Option<f32>,
    warmth: Option<f32>,
    /// How long the nudge lasts: `"10m"`, at most 10 minutes.
    #[serde(rename = "for")]
    lasting: String,
}

/// Which runs a step is made in, when not every one: those its trigger
/// started (`on`), or a call that chose one of these values (`if_choice`).
#[derive(Clone, Debug, PartialEq)]
enum Only {
    Trigger(String),
    Choice(Vec<String>),
}

/// A show's file, `shows/NAME.toml`: its frames, each a light held a while.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShowFile {
    #[serde(rename = "light")]
    frames: Vec<FrameFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FrameFile {
    colour: String,
    level: u8,
    #[serde(rename = "for")]
    lasting: String,
    pattern: Option<PatternFile>,
}

/// One light of a show, held `lasting_us` before the next.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub colour: String,
    pub level: u8,
    pub pattern: Option<LightPattern>,
    pub lasting_us: u64,
}

/// The say service's priority for a skill's own words when its say names
/// none: the voice's normal one (`pai_voice::say::NORMAL_PRIORITY`).
pub const SAY_PRIORITY: u8 = 5;
/// The highest priority a skill's say may ask (#1684): 8, a due reminder's,
/// which the voice says after a second of quiet. 9 is the voice's own.
pub const MOST_SAY_PRIORITY: u8 = 8;
/// How long a say may wait for the voice when it names no `expires`: not
/// begun by then, it is of no use, the moment has passed.
pub const SAY_EXPIRES_MS: u64 = 30_000;
/// The longest a say may wait (the voice's `LONGEST_EXPIRY_MS`), held
/// while a person talks with the lamp or not (`PAI_SKILL_SAY_WAITS`, #8773).
pub const MOST_SAY_EXPIRES_MS: u64 = 3_600_000;
/// The most bytes of a skill's own words the voice takes
/// (`pai_voice::say::MOST_WORDS_BYTES`).
pub const MOST_WORDS_BYTES: usize = 900;

/// The keys a `say` table of words may have (`say = { note = "…", … }`):
/// docs/skill-format.schema.json lists the same (tests/it/format.rs).
pub const SAY_TABLE_KEYS: [&str; 6] = [
    "text",
    "note",
    "priority",
    "expires",
    "question",
    "may_end_unsaid",
];

/// How the voice's `unsaid` outcome is written in a run's outcome
/// ([`ended_unsaid`]).
pub const UNSAID: &str = "say: unsaid";

/// The `[stop] group` of `skill`, in no `[budget]` group (#7401).
fn stop_group(skill: &Skill) -> Option<&str> {
    skill
        .stop
        .as_ref()
        .and_then(|stop| stop.group.as_deref())
        .filter(|_| skill.budget.is_none())
}

/// The largest `apart` any of `skills` names for `group` (#9053): by
/// `[stop] apart` or `[apart]`.
fn apart_of(skills: &[Skill], group: &str) -> u64 {
    skills
        .iter()
        .filter_map(|skill| skill.apart.as_ref())
        .filter(|(named, _)| named == group)
        .map(|(_, apart_us)| *apart_us)
        .max()
        .unwrap_or(0)
}

/// The most lines a local day `group`'s `apart` members start between them
/// (#9053), the least any member names; none named, no count.
fn apart_per_day_of(skills: &[Skill], group: &str) -> Option<u32> {
    skills
        .iter()
        .filter(|skill| {
            skill
                .apart
                .as_ref()
                .is_some_and(|(named, _)| named == group)
        })
        .filter_map(|skill| skill.apart_per_day)
        .min()
}

/// The key of `group`'s day count in `Engine::group_day` for an `apart`
/// group (#9053): set apart from a `[budget]` group's of the same name
/// (the Reviewer-lead's P3 on #9062), so the two never share one count.
fn apart_day_key(group: &str) -> String {
    format!("apart:{group}")
}

/// How long after the person last talked with the lamp a member of an
/// `apart` group starts nothing itself (#9053, our person, 30 Nov: 1
/// minute).
pub const AFTER_TALK_US: u64 = 60_000_000;

/// Whether a run's outcome, as pai-skills writes it, holds its note let go
/// unsaid by the voice, never begun, as the moment for it passed
/// (`say.may_end_unsaid`, #6543): `say: unsaid (why)`.
pub fn ended_unsaid(outcome: &str) -> bool {
    outcome
        .split("; ")
        .any(|part| part == UNSAID || part.starts_with("say: unsaid ("))
}

/// The longest a news say (`say = { from = "tasks" }`) refused because the
/// lamp is muted or listening is held, and asked again, before it is
/// dropped (lamp-c0a4, 16 Nov 15:35: a task settled while the voice was
/// restarting, its say service refused "the lamp is muted", and the news
/// waited 12 minutes for the person's next line).
pub const NEWS_HELD_MOST_MS: u64 = 5 * 60_000;
/// How often held news is asked of the voice again ([`say_held`]).
pub const NEWS_HELD_RETRY_MS: u64 = 2_000;
/// The say outcomes, as pai-skills writes them, that hold news for later:
/// the voice's own refusals while the microphones are closed (its privacy
/// wait, a restart's included) or someone is heard (`pai_voice::say`),
/// never one for any other reason.
const NEWS_HELD_FOR: [&str; 2] = [
    "say: refused (the lamp is muted)",
    "say: refused (the lamp is listening)",
];

/// Asks `ask` (one say of the voice for `task`'s news, its outcome as
/// pai-skills writes it) and, while the voice refuses it because the lamp
/// is muted or listening, holds it and asks again each
/// [`NEWS_HELD_RETRY_MS`], so the news is told once the lamp is free. The
/// skill's runs queue behind this one, so held news is told in order.
/// Told once: each ask is the voice's one piece of news, which it tells
/// once whoever asks. With the lamp private (`private`, the privacy switch
/// closed or the voice muted by the person) it is not held, and waits for
/// the next reply as before. Bounded: past [`NEWS_HELD_MOST_MS`] from the
/// first refusal it is dropped, and the outcome says so. `journal` is
/// given one line when it is held and one when it is told, let go or
/// dropped: the task's number, counts and codes, never the news's words.
pub fn say_held(
    task: Option<u64>,
    mut ask: impl FnMut() -> String,
    mut private: impl FnMut() -> Option<&'static str>,
    mut now_ms: impl FnMut() -> u64,
    mut wait: impl FnMut(std::time::Duration),
    mut journal: impl FnMut(String),
) -> String {
    let mut outcome = ask();
    if !NEWS_HELD_FOR.contains(&outcome.as_str()) || private().is_some() {
        return outcome;
    }
    let task = task.map_or_else(|| "no task named".to_owned(), |task| format!("task {task}"));
    let first_ms = now_ms();
    let mut asks = 1_u64;
    journal(format!(
        "news held ({task}): {outcome}; asked again each {} s, at most {} s",
        NEWS_HELD_RETRY_MS / 1_000,
        NEWS_HELD_MOST_MS / 1_000
    ));
    loop {
        let held_ms = now_ms().saturating_sub(first_ms);
        if held_ms >= NEWS_HELD_MOST_MS {
            let dropped = format!(
                "dropped: held {} s ({asks} asks) for the lamp to be free, past its {} s bound",
                held_ms / 1_000,
                NEWS_HELD_MOST_MS / 1_000
            );
            journal(format!("news {dropped} ({task})"));
            return format!("{outcome}; {dropped}");
        }
        wait(std::time::Duration::from_millis(
            NEWS_HELD_RETRY_MS.min(NEWS_HELD_MOST_MS - held_ms),
        ));
        if let Some(why) = private() {
            journal(format!(
                "news let go after {} s held ({task}, {asks} asks): {why}, so it waits for the next reply",
                now_ms().saturating_sub(first_ms) / 1_000
            ));
            return outcome;
        }
        outcome = ask();
        asks += 1;
        if !NEWS_HELD_FOR.contains(&outcome.as_str()) {
            journal(format!(
                "news asked again after {} s held ({task}, {asks} asks): {outcome}",
                now_ms().saturating_sub(first_ms) / 1_000
            ));
            return outcome;
        }
    }
}

/// What a skill granted `prepare_unplug` says at each of the operation's
/// outcomes, in its own `skill.toml`'s `[unplug]` (#940: the first move of
/// "Everything is a skill"). The fold, its readiness check and the voice's
/// guard are the core grant's; the words are the skill's.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct UnplugLines {
    /// Said as written, once the fold and the asleep look are confirmed.
    pub ready: String,
    /// Said as written (#5777) when the fold isn't confirmed.
    pub failed: String,
    /// Said as written (#5777) when the person says to stay plugged in.
    pub stay: String,
    /// Said as written (#5777) when it gets back up after the wait.
    pub timeout: String,
    /// Said as written (#5777), once when a preparation that was Ready
    /// fails before any cancel, or when the body fails one after the cancel
    /// (no stand within 60 s): it can't get up by itself.
    pub check: String,
    /// Said as written (#5777) when a confirmed fold could not turn the lamp
    /// off (`unplug::OFF_SOCKET_ENVIRONMENT` set, the helper refused or
    /// was not reached, #5763): it must not be unplugged yet. A file from
    /// before it says the built-in words.
    #[serde(default = "UnplugLines::built_in_not_off")]
    pub not_off: String,
    /// Said as written (#5777) at a confirmed fold with a turn-off socket,
    /// asking whether to turn off: only a spoken yes to it turns the lamp
    /// off (#5774's P2). A file from before it says the built-in words.
    #[serde(default = "UnplugLines::built_in_ask_off")]
    pub ask_off: String,
    /// Said as written (#5777) when an update holds the turn-off: the lamp
    /// can't turn off yet, stands up and asks to be told again (#5763's
    /// call (a), point 5; #5777's P2: an update restarts pai-skills, so
    /// nothing waits for it).
    #[serde(default = "UnplugLines::built_in_updating")]
    pub updating: String,
}

impl UnplugLines {
    /// The words pai-skills said before they were the skill's, said for
    /// one release by a skill granted `prepare_unplug` whose file has no
    /// `[unplug]` (the first builder's P2 on #2632): a lamp can keep an
    /// older `skill.toml` past a newer pai-skills, by an updater from
    /// before the skills bundle, a lamp's own `--dir` (lamp-4ace's), or a
    /// file changed on the lamp, which a round keeps (#1913). The next
    /// release removes them, and such a file is then refused. Their English
    /// is the voice's, which says them in the owner's language (#5777's P3).
    pub fn built_in() -> Self {
        Self {
            ready: pai_voice::language::UNPLUG_READY.into(),
            failed: pai_voice::language::UNPLUG_FAILED.into(),
            stay: pai_voice::language::UNPLUG_STAY.into(),
            timeout: pai_voice::language::UNPLUG_TIMEOUT.into(),
            check: pai_voice::language::UNPLUG_CHECK.into(),
            not_off: Self::built_in_not_off(),
            ask_off: Self::built_in_ask_off(),
            updating: Self::built_in_updating(),
        }
    }

    fn built_in_not_off() -> String {
        pai_voice::language::UNPLUG_NOT_OFF.into()
    }

    fn built_in_ask_off() -> String {
        pai_voice::language::UNPLUG_ASK_OFF.into()
    }

    fn built_in_updating() -> String {
        pai_voice::language::UNPLUG_UPDATING.into()
    }

    /// Each line is words, as a say's own are: 1 to [`MOST_WORDS_BYTES`]
    /// bytes, with no control characters.
    fn checked(self) -> Result<Self, String> {
        for (name, line) in [
            ("ready", &self.ready),
            ("failed", &self.failed),
            ("stay", &self.stay),
            ("timeout", &self.timeout),
            ("check", &self.check),
            ("not_off", &self.not_off),
            ("ask_off", &self.ask_off),
            ("updating", &self.updating),
        ] {
            if line.trim().is_empty()
                || line.len() > MOST_WORDS_BYTES
                || line.chars().any(char::is_control)
            {
                return Err(format!(
                    "[unplug] {name} is words, 1 to {MOST_WORDS_BYTES} bytes, with no control characters"
                ));
            }
        }
        Ok(self)
    }
}

/// Each skill granted `prepare_unplug`, by name, with its words: its own
/// `[unplug]`, or, for this release only, the built-in ones, with a line
/// for the journal saying so ([`UnplugLines::built_in`]).
pub fn unplug_words(skills: &[Skill]) -> (HashMap<String, UnplugLines>, Vec<String>) {
    let mut said = Vec::new();
    let words = skills
        .iter()
        .filter(|skill| skill.prepares_unplug())
        .map(|skill| {
            let lines = skill.unplug.clone().unwrap_or_else(|| {
                said.push(format!(
                    "{} is granted prepare_unplug and says no [unplug] words: the built-in ones are said, for this release only (#940)",
                    skill.name
                ));
                UnplugLines::built_in()
            });
            (skill.name.clone(), lines)
        })
        .collect();
    (words, said)
}

/// What the journal says of each `yields_to` among `skills`, the loaded and
/// enabled ones (#1672): one naming a skill or daily trigger that is not
/// among them is ignored, and says so. Disabled, or a routine with
/// `PAI_SKILL_ROUTINES` off, its skill is not loaded.
pub fn yield_notes(skills: &[Skill]) -> Vec<String> {
    let mut notes = Vec::new();
    for skill in skills {
        for trigger in &skill.triggers {
            let Some((other, name)) = &trigger.yields_to else {
                continue;
            };
            let found = skills.iter().any(|loaded| {
                &loaded.name == other
                    && loaded.triggers.iter().any(|daily| {
                        daily.name.as_ref() == Some(name)
                            && daily.once_per_day
                            && daily.during.is_some()
                    })
            });
            if !found {
                notes.push(format!(
                    "{}: yields_to {other}'s {name}, which is not a loaded daily trigger: ignored, it does not wait",
                    skill.name
                ));
            }
        }
    }
    notes
}

/// The most lines a say's `text` or `note` may list, one picked each run
/// (#3997: Head pat's seven).
pub const MOST_SAY_LINES: usize = 16;

/// Why a new skill's plain say or exact words with a `{field}` is not made:
/// they are said as written ([`Skill::made_refuses`]).
const COUNT_IN_A_TABLE: &str =
    "a {field} is filled in a note only: say = { note = \"... {field} ...\" }";

/// Why a new skill's note with braces that are no number slot is not made:
/// one already on a lamp says them as written ([`Skill::made_refuses`]).
const NOTE_BRACES: &str = "a note's braces are one {field} that every trigger running it tests \
                           as a number with above, below or rise; any other brace is said as written";

/// Why a new skill's `do.task` whose words are empty, too long or not plain
/// is not made ([`Skill::made_refuses`], #7874).
const TASK_WORDS_NOT_PLAIN: &str = "a task's words: one plain sentence of at most 120 characters, \
                                    read back whole to the owner for their yes";

/// The longest field name a note's `{field}` may give.
const MOST_COUNT_FIELD_BYTES: usize = 64;

/// The most bytes a number filled in a note adds: [`MOST_COUNT`]'s digits.
const MOST_COUNT_BYTES: usize = 7;

/// The largest number a note says ([`whole`]): a count of a person's
/// moments is far below it, so one above is a wrong reading, dropped.
const MOST_COUNT: i64 = 1_000_000;

/// A note's one number (#6543, B3): `{field}` names a number field of the
/// topic whose reading fired the run, and the note is said with that
/// reading's value there, as a whole number ("drink {drank_seen} this
/// sitting" → "drink 2 this sitting"). Only a number is ever filled: every
/// trigger that can run the note tests the field as a number (checked at
/// load), and a reading whose field is missing, `null`, a word, negative,
/// above [`MOST_COUNT`] or anything but a number drops the slot, so the note
/// is said without it ("drink this sitting"), never with `{drank_seen}` or
/// `None` in it. No word or label of a topic reaches a note this way. Read
/// leniently ([`note_count`]): a note whose braces are anything else is said
/// as written, as before slots, so a skill already on a lamp never stops
/// loading for a brace; a new skill is refused it ([`Skill::made_refuses`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Count {
    /// The field, as a trigger's `field` names it (a dot steps in).
    pub field: String,
    /// The note's words before the number, and after it.
    before: String,
    after: String,
}

impl Count {
    /// The note with `reading`'s field in it, or, with no number there,
    /// without it.
    fn said(&self, reading: Option<&Value>) -> String {
        match reading.and_then(|reading| whole(at(reading, &self.field))) {
            Some(number) => format!("{}{number}{}", self.before, self.after),
            None => self.without(),
        }
    }

    /// The note as written, its `{field}` in it: what a note whose field no
    /// trigger gives says ([`manifest`]).
    fn written(&self) -> String {
        format!("{}{{{}}}{}", self.before, self.field, self.after)
    }

    /// The note with its slot dropped: one space where the slot stood
    /// between words, none at an end.
    fn without(&self) -> String {
        let (before, after) = (self.before.trim_end(), self.after.trim_start());
        let spaced = self.before.len() != before.len() || self.after.len() != after.len();
        if spaced && !before.is_empty() && !after.is_empty() {
            format!("{before} {after}")
        } else {
            format!("{before}{after}")
        }
    }
}

/// A reading's value as a whole number, rounded down: the count as the topic
/// holds it (a `_s` field stays whole seconds, which the model phrases).
/// Anything but a finite number from 0 to [`MOST_COUNT`] is none.
fn whole(value: &Value) -> Option<i64> {
    let number = match value.as_i64() {
        Some(number) => number,
        None => value
            .as_f64()
            // Bounded first, so the whole number fits an i64.
            .filter(|number| number.is_finite() && number.abs() <= MOST_COUNT as f64)?
            .floor() as i64,
    };
    (0..=MOST_COUNT).contains(&number).then_some(number)
}

/// A note's slot, read leniently: a note with exactly one `{`, one `}` after
/// it, a field name between them and words besides is a [`Count`]. Any
/// other note is none, and is said as written, braces and all (a lone `}`,
/// `{a short break}`, two slots, `{{`).
fn note_count(note: &str) -> Option<Count> {
    let open = note.find('{')?;
    let close = note.find('}')?;
    if close < open || note.matches('{').count() != 1 || note.matches('}').count() != 1 {
        return None;
    }
    let field = &note[open + 1..close];
    let named = field.len() <= MOST_COUNT_FIELD_BYTES
        && field.split('.').all(|name| {
            name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
    let count = Count {
        field: field.to_owned(),
        before: note[..open].to_owned(),
        after: note[close + 1..].to_owned(),
    };
    let without = count.without();
    (named && !without.trim().is_empty() && without.len() + MOST_COUNT_BYTES <= MOST_WORDS_BYTES)
        .then_some(count)
}

/// What a `say` asks of the voice: a note it phrases, its exact words, or
/// what it keeps; or one of several lines of words, picked as it runs.
fn say_step(say: toml::Value) -> Result<Step, String> {
    say_call(say).map(|(call, lines)| match lines {
        Some(lines) => Step::Lines(lines),
        None => Step::Call(call),
    })
}

/// A say's call, and with a list of lines, each line's.
fn say_call(say: toml::Value) -> Result<(Call, Option<Vec<Words>>), String> {
    const WHAT: &str = "say is a note in words, or { from = \"schedule\" } or { from = \"tasks\" }, \
                        or { text = ... } or { note = ... } with an optional priority and expires";
    match say {
        toml::Value::String(note) if note.trim().is_empty() => Err(WHAT.into()),
        toml::Value::String(note) => Ok((Call::Say(note), None)),
        toml::Value::Table(table) if table.contains_key("from") => {
            if table.len() != 1 {
                return Err(format!("{WHAT}: a say table has from and nothing else"));
            }
            match table["from"].as_str() {
                Some("schedule") => Ok((Call::SayFrom(Source::Schedule, None), None)),
                Some("tasks") => Ok((Call::SayFrom(Source::Tasks, None), None)),
                Some("onboarding") => Ok((Call::SayFrom(Source::Onboarding, None), None)),
                Some(other) => Err(format!(
                    "say.from is \"schedule\" or \"tasks\", not {other:?}"
                )),
                None => Err(format!("{WHAT}: from is a word")),
            }
        }
        toml::Value::Table(table) => {
            if let Some(key) = table
                .keys()
                .find(|key| !SAY_TABLE_KEYS.contains(&key.as_str()))
            {
                return Err(format!("{WHAT}: say.{key} is not known"));
            }
            let (words, exact) = match (table.get("text"), table.get("note")) {
                (Some(text), None) => (text, true),
                (None, Some(note)) => (note, false),
                _ => return Err(format!("{WHAT}: one of text or note")),
            };
            let line = |words: &toml::Value| {
                words
                    .as_str()
                    .filter(|words| {
                        !words.trim().is_empty()
                            && words.len() <= MOST_WORDS_BYTES
                            && !words.chars().any(char::is_control)
                    })
                    .map(str::to_owned)
                    .ok_or(format!(
                        "say's text or note is words, 1 to {MOST_WORDS_BYTES} bytes, with no control characters, \
                         or a list of 2 to {MOST_SAY_LINES} different lines of them, one said each run"
                    ))
            };
            // A list: one of its lines each run (#3997), so its words stay
            // in the skill's file, never in code.
            let lines = match words {
                toml::Value::Array(lines) => {
                    let lines = lines.iter().map(line).collect::<Result<Vec<_>, _>>()?;
                    let different: BTreeSet<&String> = lines.iter().collect();
                    if !(2..=MOST_SAY_LINES).contains(&lines.len())
                        || different.len() != lines.len()
                    {
                        return Err(format!(
                            "say's list of lines has 2 to {MOST_SAY_LINES} different lines"
                        ));
                    }
                    lines
                }
                one => vec![line(one)?],
            };
            let priority = match table.get("priority") {
                None => SAY_PRIORITY,
                Some(priority) => priority
                    .as_integer()
                    .and_then(|priority| u8::try_from(priority).ok())
                    .filter(|priority| *priority <= MOST_SAY_PRIORITY)
                    .ok_or(format!(
                        "say.priority is a whole number from 0 to {MOST_SAY_PRIORITY}: 9 is the voice's own"
                    ))?,
            };
            let expires_ms = match table.get("expires") {
                None => SAY_EXPIRES_MS,
                Some(expires) => {
                    expires
                        .as_str()
                        .ok_or_else(|| "say.expires is a duration".to_owned())
                        .and_then(duration_us)?
                        / 1_000
                }
            };
            if !(1_000..=MOST_SAY_EXPIRES_MS).contains(&expires_ms) {
                return Err("say.expires is 1s to 1h".into());
            }
            // The hello's one question its note asks (#5207): a note's, in
            // a skill given `who` (checked once the skill is read).
            let question = match table.get("question") {
                None => false,
                Some(toml::Value::Boolean(question)) => *question,
                Some(_) => return Err("say.question is true or false".into()),
            };
            if question && exact {
                return Err("say.question goes with a note, never exact words".into());
            }
            // A note the voice may let go, unsaid, once its moment has
            // passed (#6543): someone heard, or the face gone, since it was
            // asked. Its run is then given back ([`Engine::unwritten`]).
            let may_end_unsaid = match table.get("may_end_unsaid") {
                None => false,
                Some(toml::Value::Boolean(may)) => *may,
                Some(_) => return Err("say.may_end_unsaid is true or false".into()),
            };
            if may_end_unsaid && exact {
                return Err("say.may_end_unsaid goes with a note, never exact words".into());
            }
            // A note's one number from the reading that fired it (#6543,
            // B3), read leniently: exact words, and a note with any other
            // braces, are said as written.
            let mut lines: Vec<Words> = lines
                .into_iter()
                .map(|line| {
                    let count = if exact { None } else { note_count(&line) };
                    Words {
                        words: count.as_ref().map_or(line, Count::without),
                        exact,
                        priority,
                        expires_ms,
                        question,
                        may_end_unsaid,
                        count,
                    }
                })
                .collect();
            let first = Call::Words(lines[0].clone());
            Ok(if lines.len() == 1 {
                (first, None)
            } else {
                lines.shrink_to_fit();
                (first, Some(lines))
            })
        }
        _ => Err(WHAT.into()),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BodyFile {
    /// Request the body's guarded, latched fold before unplugging.
    prepare_unplug: Option<bool>,
    look_at: Option<String>,
    gesture: Option<GestureFile>,
    /// The flag's name: the gesture is played twice when the call sets it.
    again_if: Option<String>,
    /// A file in `moves/`.
    #[serde(rename = "move")]
    clip: Option<String>,
    mood: Option<String>,
    #[serde(rename = "for")]
    lasting: Option<String>,
    /// With the reading pose: the base turned toward this place in the
    /// camera's picture, -1 its left edge to 1 its right (#1679).
    toward: Option<f32>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum GestureFile {
    One(String),
    /// For each value of the choice, the clips one is picked from.
    ByChoice(BTreeMap<String, Vec<String>>),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LightStep {
    /// A file in `lights/`.
    Named(String),
    Inline(LightFile),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LightFile {
    colour: Option<String>,
    level: Option<u8>,
    #[serde(rename = "for")]
    lasting: Option<String>,
    dim: Option<u8>,
    /// `true`: the light goes out, asked of the ring (#1677).
    out: Option<bool>,
    /// How slowly the ring fades into it, with `out`.
    over: Option<String>,
    until: Option<String>,
    pattern: Option<PatternFile>,
    /// The person's own light, set as they asked and never given back
    /// (#1679: a scene). Only in a skill its tool alone starts.
    keep: Option<bool>,
    /// `true`: never brighter than the person's light as the run begins
    /// (#3691): the level, and a breath's low, are at most the person's.
    no_brighter: Option<bool>,
    /// Steps from the person's light as the ring shows it now, read as the
    /// run begins (#1672: the evening glow), in place of a colour.
    relative: Option<RelativeFile>,
}

/// `relative = { warmer = 1, dimmer = 1 }`: steps along the ring's own
/// scales, warmth ([`glow::EVENING_WARMTH`]) and level (1 to 5).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RelativeFile {
    warmer: Option<u8>,
    dimmer: Option<u8>,
    /// `true`, with `warmer = 1`: at the person's dimmest level, where
    /// there is no level under it, the warmth alone, steady (#3691).
    warm_at_dimmest: Option<bool>,
}

/// How a skill's light moves, as its file says it (#940 item 3):
/// `{ kind = "breathe", period = "6s", low = 1 }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PatternFile {
    kind: String,
    period: Option<String>,
    low: Option<u8>,
}

/// Whether a skill comes with the lamp or is its owner's to put on and take
/// off: like a phone's own apps and the apps one installs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkillKind {
    /// Ships with the product (`lamp-update install` writes it), always
    /// there, and `pai-skills remove` refuses it.
    Core,
    /// Installed and removed on a running lamp (`pai-skills install`,
    /// `pai-skills remove`), from a folder or a package.
    #[default]
    Installable,
    /// A partner's add-on (`docs/addons.md`): installed and removed as an
    /// installable skill, but it only proposes. It reads the add-on topics
    /// alone ([`pai_msgs::ADDON_TOPICS`]), its steps are proposals that
    /// `pai-skills` writes on `addon/proposal` for a judge, and it runs
    /// only with `PAI_ADDONS=on` ([`ADDONS_ENVIRONMENT`]).
    Addon,
}

impl SkillKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Installable => "installable",
            Self::Addon => "addon",
        }
    }

    /// `kind` as `skill.toml` writes it; `installable` when it says none.
    pub fn read(kind: Option<&str>) -> Result<Self, String> {
        match kind {
            Some("core") => Ok(Self::Core),
            None | Some("installable") => Ok(Self::Installable),
            Some("addon") => Ok(Self::Addon),
            Some(other) => Err(format!(
                "kind = {other:?}: \"core\", \"installable\" or \"addon\""
            )),
        }
    }
}

/// The actions part's functions a skill's light steps call (a colour, a
/// step brighter or dimmer) and its give-back (off again): what
/// `light = true` lets it call.
pub const LIGHT_ACTIONS: [&str; 4] = [
    "light_colour",
    "light_brighter",
    "light_dimmer",
    "light_off",
];

/// The most entries of each `[permissions]` list.
const MOST_PERMITTED: usize = 32;

/// `[permissions]`: what a skill may read and use, and nothing else (least
/// privilege: a skill without the table may do nothing). Checked when it
/// loads, a skill reading or doing anything undeclared being refused with
/// why, and again where each call leaves the program ([`Permissions::refuses`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    /// The topics it reads: those its triggers and `[[while]]` conditions
    /// name, `humans/faces/tracked` for a look at a face, `voice/heard`
    /// for a tool's `[again]`, `voice/state` for a routine's quiet gate,
    /// and `schedule/due` or `tasks/status` for a say from the voice's
    /// reminder or task news ([`Skill::reads`]).
    #[serde(default, deserialize_with = "native_topics")]
    pub topics: Vec<String>,
    /// The actions part's functions it may call by name, beyond the
    /// light's own, which `light` gives: a `remind` step's `set_reminder`
    /// or `set_timer` ([`remind`], #6066).
    #[serde(default)]
    pub actions: Vec<String>,
    /// It may speak: a note or the voice's own words (`say`), or a sound.
    #[serde(default)]
    pub speak: bool,
    /// It may change the light (`light`).
    #[serde(default)]
    pub light: bool,
    /// It may move the body: look at a face, a gesture, a move, a pose.
    #[serde(default)]
    pub body: bool,
    /// Presence and face position only, the protocol's `look`
    /// (docs/control.md): who is there, how near, which way they face,
    /// never the picture. In format 1 it also still gives the picture, as
    /// `camera` does ([`Permissions::sees_picture`]), so a skill written
    /// before `camera` keeps working; the app shows it as the camera.
    #[serde(default)]
    pub look: bool,
    /// The model may see a picture through the lamp's camera: the voice's
    /// full look of what is in front of the lamp (a `look = true` step).
    /// Its own grant, shown apart with a strong warning, never given by
    /// default (#3822's gap 1, the helper's decision on #3504).
    #[serde(default)]
    pub camera: bool,
    /// The skill says `format = 2`: its `look` is presence alone, never the
    /// picture, and gives the presence topics ([`PRESENCE_TOPICS`]).
    /// Format 1 (the key left out) when false.
    #[serde(skip)]
    pub format_2: bool,
    /// It may send a short text for the person's phone, unasked
    /// (`messages/out`, a watch's news: [`watch`]).
    #[serde(default)]
    pub messages: bool,
    /// It may know whether a face at the lamp is one the eyes know, and
    /// whether it is the person who asked it, never whose (a watch's: the
    /// eyes' known file, read by the program).
    #[serde(default)]
    pub known_faces: bool,
    /// Its note to the voice is told who is at the lamp, after it: a known
    /// face's name, and to be one beat warmer to someone who comes by often
    /// (#2825, Welcome back). The skill itself is never told. Off by
    /// default, so no other skill's words can name anyone.
    #[serde(default)]
    pub who: bool,
    /// It may install declarative light and volume ceilings. This grants
    /// no presentation or generic action, and no restoration of a setting.
    #[serde(default)]
    pub output_limits: bool,
    /// What an add-on may propose ([`pai_msgs::ADDON_ACTS`]): its only
    /// output, and an add-on's alone.
    #[serde(default)]
    pub propose: Vec<String>,
    /// An add-on's say grant (#2530 part 2): `"quoted"`, the only value. An
    /// add-on that proposes `say` declares it as well, so the person reads
    /// at install that its words may reach the voice, quoted and untrusted;
    /// any other kind declaring it is refused when it loads.
    #[serde(default)]
    pub say: Option<String>,
    /// Core-only grants ([`CORE_GRANTS`]): what a skill that comes with the
    /// lamp may do that no other may, declared here rather than known by its
    /// name. Any other kind declaring one is refused when it loads, and a
    /// copy of the skill without the declaration gets nothing of it.
    #[serde(default)]
    pub core: Vec<String>,
    /// The owner's linked services it may use, each with how: `"read"`
    /// (#5288), or `"write"` with `PAI_SKILL_WRITES=on` (#6066). A `read`
    /// step reads only a service listed here as a read ([`service_read`]),
    /// a `write` step writes only to one listed as a write
    /// ([`service_write`]).
    #[serde(default)]
    pub services: BTreeMap<String, String>,
}

/// The core-only grants a `kind = "core"` skill may list in `[permissions]
/// core`: `onboarding`, a say from the voice's onboarding invitations
/// (`say = { from = "onboarding" }`) and their first snapshot; and
/// `prepare_unplug`, the composite unplug operation (`body = {
/// prepare_unplug = true }`), its reads and the reserved never-mind tool;
/// and `sleep`, the night's sleep (#940, Night sleep): the creature's own,
/// so its runs ask nobody, the Policy or `PAI_SKILLS_ASK`, and its steps
/// are its rest alone, no light, sound or words; and `startle`, the glance
/// at a sudden sound (#2822): its `[startle]` is the move Expression plays
/// as a reflex, and the skill has nothing else.
pub const CORE_GRANTS: [&str; 4] = ["onboarding", "prepare_unplug", "sleep", "startle"];

/// An add-on's say grant, the one value of `[permissions] say`: its words
/// reach the voice quoted and untrusted, never as an instruction.
pub const ADDON_SAY_GRANT: &str = "quoted";

impl Permissions {
    /// Why a skill with these permissions may not make `call`, if not.
    pub fn refuses(&self, call: &Call) -> Option<String> {
        // The composite unplug operation moves the body, reads completion
        // evidence and speaks separately; none of those can be undeclared.
        if *call == Call::PrepareUnplug {
            if !self.grants("prepare_unplug") {
                return Some(
                    "body.prepare_unplug needs core = [\"prepare_unplug\"] in [permissions]".into(),
                );
            }
            if !self.body || !self.speak {
                return Some(
                    "body.prepare_unplug needs body = true and speak = true in [permissions]"
                        .into(),
                );
            }
            return unplug::READ_TOPICS
                .iter()
                .find_map(|topic| self.refuses_reading(topic));
        }
        if matches!(call, Call::SayFrom(Source::Onboarding, _)) && !self.grants("onboarding") {
            return Some(
                "a say from onboarding needs core = [\"onboarding\"] in [permissions]".into(),
            );
        }
        let (key, given) = match call {
            Call::Gaze { .. }
            | Call::Gesture(_)
            | Call::Move(_)
            | Call::Mood { .. }
            | Call::Stand(_)
            | Call::Rest(_) => ("body", self.body),
            Call::Light { .. }
            | Call::Relative { .. }
            | Call::Dim { .. }
            | Call::Out { .. }
            | Call::Show { .. } => ("light", self.light),
            Call::Say(_)
            | Call::Words(_)
            | Call::SayFrom(..)
            | Call::Sound { .. }
            | Call::Cue
            | Call::RequestedAudio(_) => ("speak", self.speak),
            Call::Look => ("camera", self.sees_picture()),
            Call::Text(_) => ("messages", self.messages),
            // A write needs its service listed as a write, and the switch.
            Call::ServiceWrite(write) => {
                if self.services.get(&write.service).map(String::as_str) != Some("write") {
                    return Some(format!(
                        "write to {0} needs services = {{ {0} = \"write\" }} in [permissions], which it does not give",
                        write.service
                    ));
                }
                if !service_write::on() {
                    return Some(service_write::OFF.into());
                }
                return None;
            }
            // A read is said aloud: it needs its service listed as a read,
            // and the voice.
            Call::ServiceRead(read) => {
                if self.services.get(&read.service).map(String::as_str) != Some("read") {
                    return Some(format!(
                        "read of {0} needs services = {{ {0} = \"read\" }} in [permissions], which it does not give",
                        read.service
                    ));
                }
                ("speak", self.speak)
            }
            Call::Propose(proposal) => {
                return (!self.propose.contains(&proposal.act)).then(|| {
                    format!(
                        "propose {} needs {:?} in [permissions] propose, which it does not give",
                        proposal.act, proposal.act
                    )
                });
            }
            // Its function, which [permissions] actions must list.
            Call::Remind(remind) => return self.refuses_action(remind.action()),
            Call::PrepareUnplug => unreachable!("handled above"),
            // Its reach is its `grants`, held by the owner's yes and
            // pai-control's one-run token (#6304), not `[permissions]`.
            Call::AfterSay | Call::Ends | Call::Task(_) => return None,
        };
        (!given).then(|| {
            format!(
                "{} needs {key} = true in [permissions], which it does not give",
                call.named().0
            )
        })
    }

    /// Whether the model may see the camera's picture: `camera`, or format
    /// 1's `look`, which gave it before `camera` was its own grant.
    pub fn sees_picture(&self) -> bool {
        self.camera || (self.look && !self.format_2)
    }

    /// Whether it lists the core-only grant `grant` ([`CORE_GRANTS`]).
    pub fn grants(&self, grant: &str) -> bool {
        self.core.iter().any(|given| given == grant)
    }

    /// Core-only grants are known ones, once each, and a core skill's alone.
    fn check_core(&self, kind: SkillKind) -> Result<(), String> {
        if let Some(wrong) = self
            .core
            .iter()
            .find(|grant| !CORE_GRANTS.contains(&grant.as_str()))
        {
            return Err(format!(
                "[permissions] core: {wrong:?} is not one of {CORE_GRANTS:?}"
            ));
        }
        if (1..self.core.len()).any(|at| self.core[..at].contains(&self.core[at])) {
            return Err("[permissions] core lists one twice".into());
        }
        match self.core.first() {
            Some(grant) if kind != SkillKind::Core => Err(format!(
                "[permissions] core = [{grant:?}] requires kind = core: the core {grant} grant \
                 is the lamp's own skills' alone, never an {} skill's",
                kind.name()
            )),
            _ => Ok(()),
        }
    }

    /// The add-on's say grant ([`Permissions::say`]): `"quoted"` only, an
    /// add-on's alone, and declared by every add-on that proposes `say`.
    fn check_say(&self, kind: SkillKind) -> Result<(), String> {
        let proposes_say = self.propose.iter().any(|act| act == "say");
        match self.say.as_deref() {
            Some(given) if given != ADDON_SAY_GRANT => Err(format!(
                "[permissions] say is {ADDON_SAY_GRANT:?} only, not {given:?}"
            )),
            Some(_) if kind != SkillKind::Addon => Err(
                "[permissions] say = \"quoted\" is an add-on's say grant, never another kind's"
                    .into(),
            ),
            Some(_) if !proposes_say => {
                Err("[permissions] say = \"quoted\" goes with propose naming \"say\"".into())
            }
            None if proposes_say => {
                Err("an add-on that proposes say declares say = \"quoted\" in [permissions]".into())
            }
            _ => Ok(()),
        }
    }

    /// Why new output ceilings may not be installed. Cleanup of ceilings
    /// already accepted belongs to the service even after this is revoked.
    pub fn refuses_output_limits(&self) -> Option<String> {
        (!self.output_limits).then(|| {
            "[limits] needs output_limits = true in [permissions], which it does not give".into()
        })
    }

    /// Why a skill with these permissions may not read `topic`, if not.
    pub fn refuses_reading(&self, topic: &str) -> Option<String> {
        if NEVER_READ.contains(&topic) {
            return Some(format!("{topic} is never a skill's to read"));
        }
        // Format 2's `look` is the protocol's: the presence topics with it.
        if self.format_2 && self.look && PRESENCE_TOPICS.contains(&topic) {
            return None;
        }
        (!self.topics.iter().any(|given| given == topic))
            .then(|| format!("{topic} is not in [permissions] topics"))
    }

    /// Why a skill with these permissions may not call the actions part's
    /// function `name`, if not.
    pub fn refuses_action(&self, name: &str) -> Option<String> {
        let light = self.light && LIGHT_ACTIONS.contains(&name);
        (!light && !self.actions.iter().any(|given| given == name)).then(|| {
            if LIGHT_ACTIONS.contains(&name) {
                format!("the actions part's {name} needs light = true in [permissions]")
            } else {
                format!("the actions part's {name} is not in [permissions] actions")
            }
        })
    }

    /// What they give, in words, for a list of skills: `nothing` for none.
    pub fn said(&self) -> String {
        let mut parts = Vec::new();
        if !self.topics.is_empty() {
            parts.push(format!("reads {}", self.topics.join(", ")));
        }
        let may: Vec<&str> = [
            ("speak", self.speak),
            ("light", self.light),
            ("body", self.body),
            ("look", self.look && self.format_2),
            ("camera", self.sees_picture()),
            ("messages", self.messages),
            ("known faces", self.known_faces),
            ("who is at the lamp", self.who),
            ("output_limits", self.output_limits),
        ]
        .into_iter()
        .filter_map(|(name, given)| given.then_some(name))
        .collect();
        if !may.is_empty() {
            parts.push(may.join(", "));
        }
        if !self.actions.is_empty() {
            parts.push(format!("actions {}", self.actions.join(", ")));
        }
        if !self.propose.is_empty() {
            parts.push(format!("proposes {}", self.propose.join(", ")));
        }
        if !self.core.is_empty() {
            parts.push(format!("core {}", self.core.join(", ")));
        }
        if parts.is_empty() {
            "nothing".into()
        } else {
            parts.join("; ")
        }
    }

    /// Each list's entries well formed, once each.
    fn check(&self) -> Result<(), String> {
        // A service a skill may read (#5288), or with the switch write to
        // (#6066).
        for (service, how) in &self.services {
            match how.as_str() {
                "read" => {
                    if let Some(why) = pai_services::spoken::not_readable(service) {
                        return Err(format!(
                            "[permissions] services: {why}, so a skill can't read it"
                        ));
                    }
                }
                "write" if !service_write::on() => {
                    return Err(format!(
                        "[permissions] services: {service} = \"write\": a skill's writes are off on this lamp ({} is not on)",
                        service_write::ENVIRONMENT
                    ));
                }
                "write" if !pai_services::skill_writes::writable(service) => {
                    return Err(format!(
                        "[permissions] services: {service} = \"write\": a skill can't write to {service}"
                    ));
                }
                "write" => {}
                _ => {
                    return Err(format!(
                        "[permissions] services: {service} = {how:?}: only \"read\" or \"write\""
                    ));
                }
            }
        }
        for (what, list, ok) in [
            ("topics", &self.topics, topic_name as fn(&str) -> bool),
            ("actions", &self.actions, function_name),
        ] {
            if list.len() > MOST_PERMITTED {
                return Err(format!(
                    "[permissions] {what} lists at most {MOST_PERMITTED}"
                ));
            }
            if let Some(wrong) = list.iter().find(|entry| !ok(entry)) {
                return Err(format!(
                    "[permissions] {what}: {wrong:?} is not {}",
                    if what == "topics" {
                        "a topic: tokens of [a-z][a-z0-9_]{0,31} joined by /"
                    } else {
                        "a function: a lowercase letter, then at most 47 lowercase letters, digits and _"
                    }
                ));
            }
            if (1..list.len()).any(|at| list[..at].contains(&list[at])) {
                return Err(format!("[permissions] {what} lists one twice"));
            }
        }
        if let Some(never) = self
            .topics
            .iter()
            .find(|topic| NEVER_READ.contains(&topic.as_str()))
        {
            return Err(format!(
                "[permissions] topics: {never} is never a skill's to read"
            ));
        }
        if let Some(wrong) = self
            .propose
            .iter()
            .find(|act| !pai_msgs::ADDON_ACTS.contains(&act.as_str()))
        {
            return Err(format!(
                "[permissions] propose: {wrong:?} is not one of {:?}",
                pai_msgs::ADDON_ACTS
            ));
        }
        if (1..self.propose.len()).any(|at| self.propose[..at].contains(&self.propose[at])) {
            return Err("[permissions] propose lists one twice".into());
        }
        // A note's words would ride on the person's next turn, which has
        // every function: refused until notes are typed, never words
        // (the first builder, 21 Oct, #2530).
        if self.propose.iter().any(|act| act == "note") {
            return Err(
                "[permissions] propose: \"note\" is refused for now: its words would reach the person's next turn, which has every function"
                    .into(),
            );
        }
        Ok(())
    }
}

/// A topic's name as the bus takes it (`lamp_bus`'s rule): tokens of
/// `[a-z][a-z0-9_]{0,31}` joined by `/`, 96 bytes at most.
fn topic_name(name: &str) -> bool {
    name.len() <= pai_bus::MOST_TOPIC_BYTES
        && name.split('/').all(|token| {
            (1..=32).contains(&token.len())
                && token.as_bytes()[0].is_ascii_lowercase()
                && token
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        })
}

/// A function's name as the provider link takes it: a lowercase letter,
/// then at most 47 lowercase letters, digits and `_`.
fn function_name(name: &str) -> bool {
    let mut letters = name.bytes();
    letters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase())
        && name.len() <= 48
        && letters.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

/// What a skill of kind `addon` may not have (`docs/addons.md`, "The
/// `addon` kind's manifest"): it only proposes, it starts itself by its
/// triggers alone, and every proposal goes to a judge, so no output of its
/// own, no tool a model could call, no Policy's question and no step but a
/// proposal.
fn addon_file(file: &SkillFile, no_triggers: bool) -> Result<(), String> {
    let refused = |what: &str| {
        Err(format!(
            "an add-on only proposes: {what} is refused for kind = \"addon\""
        ))
    };
    if file.version.is_none() {
        return Err("an add-on says its version: version = \"MAJOR.MINOR.PATCH\"".into());
    }
    if no_triggers {
        return Err("an add-on starts itself by its triggers alone: it needs one".into());
    }
    let p = &file.permissions;
    for (given, what) in [
        (p.speak, "speak"),
        (p.light, "light"),
        (p.body, "body"),
        (p.look, "look"),
        (p.camera, "camera"),
        (p.messages, "messages"),
        (p.known_faces, "known_faces"),
        (p.who, "who"),
        (p.output_limits, "output_limits"),
        (!p.actions.is_empty(), "actions"),
    ] {
        if given {
            return refused(&format!("{what} in [permissions]"));
        }
    }
    if p.propose.is_empty() {
        return Err("an add-on lists what it may propose in [permissions] propose".into());
    }
    if let Some(topic) = p
        .topics
        .iter()
        .find(|topic| !pai_msgs::ADDON_TOPICS.contains(&topic.as_str()))
    {
        return refused(&format!(
            "reading {topic} (an add-on reads only {:?})",
            pai_msgs::ADDON_TOPICS
        ));
    }
    for (there, what) in [
        (
            file.ask.is_some(),
            "[ask] (its judge is asked about every proposal)",
        ),
        (
            file.tool.is_some(),
            "a tool (a person's call is the model's, not a partner's)",
        ),
        (file.choice.is_some(), "[choice]"),
        (file.flag.is_some(), "[flag]"),
        (file.again.is_some(), "[again]"),
        (file.still.is_some(), "still"),
        (file.history.is_some(), "[history]"),
        (file.knowledge.is_some(), "knowledge"),
        (file.search.is_some(), "[search]"),
        (file.stop.is_some(), "[stop]"),
        (file.watch.is_some(), "[watch]"),
        (file.limits.is_some(), "[limits]"),
        (file.rest.is_some(), "[rest]"),
    ] {
        if there {
            return refused(what);
        }
    }
    for step in &file.steps {
        if step.propose.is_none()
            || step.body.is_some()
            || step.light.is_some()
            || step.say.is_some()
            || step.sound.is_some()
            || step.cue.is_some()
            || step.rest.is_some()
            || step.requested_audio.is_some()
            || step.look.is_some()
            || step.show.is_some()
            || step.stand.is_some()
            || step.read.is_some()
            || step.after.is_some()
            || step.if_choice.is_some()
        {
            return refused("a step that is not a proposal");
        }
    }
    Ok(())
}

/// A proposal as an add-on's folder writes it, checked as the judge will
/// read it, under the add-on's name and version. Numbered when it is sent.
fn proposal(
    file: ProposeFile,
    addon: &str,
    version: &str,
) -> Result<pai_msgs::AddonProposal, String> {
    let holds_ms = u32::try_from(duration_us(&file.holds)? / 1_000).unwrap_or(u32::MAX);
    let light = match file.light {
        None => None,
        Some(light) => Some(pai_msgs::AddonLight {
            pattern: light
                .pattern
                .map(|pattern| pattern_of(pattern, Some(light.level)))
                .transpose()?,
            colour: light.colour,
            level: light.level,
        }),
    };
    let mood = match file.mood {
        None => None,
        Some(mood) => Some(pai_msgs::AddonMood {
            energy: mood.energy,
            warmth: mood.warmth,
            for_ms: u32::try_from(duration_us(&mood.lasting)? / 1_000).unwrap_or(u32::MAX),
        }),
    };
    if let Some(gesture) = &file.gesture
        && !gesture_known(gesture)
    {
        return Err(format!(
            "propose: gesture {gesture:?} is not one of the body's"
        ));
    }
    let proposal = pai_msgs::AddonProposal {
        // A placeholder that passes the check: the program numbers it.
        proposal: 1,
        addon: addon.into(),
        version: version.into(),
        act: file.act,
        why: file.why,
        sure: file.sure,
        holds_ms,
        light,
        gesture: file.gesture,
        mood,
        note: file.note,
    };
    proposal
        .check()
        .map_err(|pai_msgs::Invalid(why)| format!("propose: {why}"))?;
    Ok(pai_msgs::AddonProposal {
        proposal: 0,
        ..proposal
    })
}

/// `MAJOR.MINOR.PATCH`, each a whole number without a sign or a leading
/// zero (`1.0.0`, `2.13.4`).
pub fn version_ok(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.len() <= 9
                && part.bytes().all(|byte| byte.is_ascii_digit())
                && (*part == "0" || !part.starts_with('0'))
        })
}

/// A skill as loaded: everything in it checked.
#[derive(Clone, Debug, PartialEq)]
pub struct Skill {
    pub name: String,
    pub description: String,
    /// `SKILL.md`'s `when`, if it has one (#6218): when to call its tool and
    /// when not, in short, at most [`WHEN_MOST_BYTES`].
    pub when: Option<String>,
    pub enabled: bool,
    pub limits: Option<routine::Limits>,
    pub needs: Vec<String>,
    /// The computer that pushed it over pai-control, for a skill in the
    /// developer folder ([`PUSHED_DIR`]); `None` for every other skill.
    pub pushed_by: Option<String>,
    /// Core or installable.
    pub kind: SkillKind,
    /// Its version, if `skill.toml` says one.
    pub version: Option<String>,
    /// What it may read and use, every read and step within them.
    pub permissions: Permissions,
    pub triggers: Vec<Trigger>,
    conditions: Vec<Condition>,
    /// The Policy's question; empty for a skill started by its tool alone.
    pub policy: String,
    /// The function the model may call to run the steps, described to it
    /// with the skill's description.
    pub tool: Option<String>,
    /// `asks = [...]`: the phrases that ask for its tool (#6772,
    /// [`checked_asks`]); empty without them.
    pub asks: Vec<String>,
    choice: Option<ChoiceFile>,
    flag: Option<FlagFile>,
    again: Option<Again>,
    still: String,
    /// A search a person asked for (#1685): its calls are one run's looks.
    pub search: Option<Search>,
    /// With `[history]`: how far back a call is told who was at the lamp
    /// (#1685), and in what words (#940).
    pub history: Option<visits::History>,
    /// With `knowledge`: the product knowledge a call is told, the section
    /// its choice names (#5790, [`knowledge`]).
    pub knowledge: Option<knowledge::Knowledge>,
    /// Local minutes of the day, from and to, when it never starts itself.
    quiet: Option<(u16, u16)>,
    /// The most runs it starts itself a local day.
    pub most_a_day: Option<u32>,
    /// Local minutes of the day, from and to, when alone it may start itself.
    active: Option<(u16, u16)>,
    /// Its group and that group's runs an hour, as this skill names them.
    pub budget: Option<(String, u32)>,
    /// The least time between two of its group's runs, as this skill names
    /// it; 0 without a `[budget] gap` (#5207).
    pub budget_gap_us: u64,
    /// With `[budget] give_back_unsaid = true`: a run of its group that
    /// said nothing gives its place in the hour back ([`Engine::unsaid`]).
    pub budget_gives_back: bool,
    /// With `[budget] per_day`: the most runs its group starts a local day,
    /// as this skill names it (#6543).
    pub budget_per_day: Option<u32>,
    /// With `[budget] follows_count = true`: its group counts a `follows`
    /// word of a member as one of its runs (#6543).
    pub budget_follows_count: bool,
    /// When it rests after runs nobody noticed.
    pub rest: Option<Rest>,
    /// The function that snoozes it or turns it off (#1685).
    pub stop: Option<Stop>,
    /// The group whose lines it never starts within this long of
    /// (microseconds), by `[stop] group` with `[stop] apart`, or by
    /// `[apart]` (#9053); the largest any skill of the group names holds
    /// each. None with neither.
    pub apart: Option<(String, u64)>,
    /// `per_day` beside its `apart` (#9053, the owner, 30 Nov: one an hour
    /// and at most 6 a day): the most lines a local day the members of its
    /// `apart` group start between them, by the least any member names.
    pub apart_per_day: Option<u32>,
    /// Each step, and the runs it is made in when not every one: one
    /// trigger's, or a call's that chose one of its values.
    steps: Vec<(Option<Only>, Step)>,
    /// A watch, on only while a person asked for it ([`watch`]).
    pub watch: Option<watch::Spec>,
    /// With the `prepare_unplug` grant, what it says ([`UnplugLines`]).
    pub unplug: Option<UnplugLines>,
    /// `grants = [...]`: what its `do.task`'s script may reach ([`task`],
    /// #6305); empty without one.
    pub grants: Vec<String>,
    /// The lamp's old limits a skill made here was written with and that
    /// are ignored as it loads ([`shed_made_manners`]), as said; empty for
    /// every other skill.
    pub manners_shed: Vec<&'static str>,
    /// Whether it was made on this lamp ([`made_on_the_lamp`]): with
    /// `PAI_MADE_SKILL_ASKS` on, one with no tool is listed in the tools
    /// file by its name (`made_asks`), its asks or none, so the voice runs
    /// it when its name is said (`pai_voice::skill_named`, #7233).
    pub made_here: bool,
}

impl Skill {
    /// Its `do.task` step, if it has one ([`task`], #6305): one a skill.
    pub fn task_step(&self) -> Option<&task::TaskStep> {
        self.steps.iter().find_map(|(_, step)| match step {
            Step::Call(Call::Task(task)) => Some(task.as_ref()),
            _ => None,
        })
    }

    /// Its write to a linked service, if it has one ([`service_write`],
    /// #6066): a skill's only step.
    pub fn write_step(&self) -> Option<&service_write::WriteStep> {
        self.steps.iter().find_map(|(_, step)| match step {
            Step::Call(Call::ServiceWrite(write)) => Some(write.as_ref()),
            _ => None,
        })
    }

    pub fn is_routine(&self) -> bool {
        self.limits.is_some()
            || self
                .steps
                .iter()
                .any(|(_, step)| matches!(step, Step::Call(Call::Rest(_))))
    }

    /// Why it is not made, packed or installed though it loads: a read's
    /// `query` that is an order ([`service_read::ReadStep::made_refuses`]).
    /// A skill already on a lamp loads with that order read as no query,
    /// so a stricter check never strands it, nor holds the lamp's update
    /// back (build 10300's round on lamp-9adf, 5 Nov).
    ///
    /// Also a note's braces that are no number slot, and a `{field}` in a
    /// plain say or exact words (#6543): a skill already on a lamp says them
    /// as written ([`Count`]), and a new one is told its slot is never
    /// filled.
    pub fn made_refuses(&self) -> Option<&'static str> {
        self.read_refuses()
            .or_else(|| self.note_refuses())
            .or_else(|| self.task_refuses())
    }

    /// [`Skill::made_refuses`]'s `do.task` whose words are not one plain
    /// sentence the owner hears whole (#7874): the voice's own rule
    /// (`pai_voice::made_skill::task_words_plain`).
    fn task_refuses(&self) -> Option<&'static str> {
        self.task_step()
            .filter(|task| !task.direct && !pai_voice::made_skill::task_words_plain(&task.words))
            .map(|_| TASK_WORDS_NOT_PLAIN)
    }

    /// [`Skill::made_refuses`]'s read's `query` that is an order alone.
    pub fn read_refuses(&self) -> Option<&'static str> {
        self.steps.iter().find_map(|(_, step)| match step {
            Step::Call(Call::ServiceRead(read)) => read.made_refuses(),
            _ => None,
        })
    }

    /// [`Skill::made_refuses`]'s braces said as written (#6543).
    fn note_refuses(&self) -> Option<&'static str> {
        let refuses = |words: &Words| {
            if words.exact {
                note_count(&words.words).map(|_| COUNT_IN_A_TABLE)
            } else if words.count.is_none() && words.words.contains(['{', '}']) {
                Some(NOTE_BRACES)
            } else {
                None
            }
        };
        self.steps.iter().find_map(|(_, step)| match step {
            Step::Call(Call::Say(note)) => note_count(note).map(|_| COUNT_IN_A_TABLE),
            Step::Call(Call::Words(words)) => refuses(words),
            Step::Lines(lines) => lines.iter().find_map(refuses),
            _ => None,
        })
    }

    fn scheduled_run(&self, trigger: Option<&Trigger>) -> bool {
        self.is_routine()
            || trigger.is_some_and(|trigger| trigger.during.is_some() || trigger.once_per_day)
    }
    /// Every topic the skill reads, once each, and what reads it: what the
    /// program listens to for it ([`Skill::listens`]), and the topic of what
    /// a `say = { from = … }` has the voice say, `schedule/due` for the
    /// person's reminder and `tasks/status` for the news of their work
    /// ([`Source::topic`]). A skill may have the person's own words said at
    /// its moment only if it declares them. A routine also declares the
    /// voice state its quiet gate requires, even without a `[[while]]`.
    /// Output-owner receipts and other safety bookkeeping (the light shown,
    /// the body's clips, a hand, the pause) belong to the program itself.
    pub fn reads(&self) -> Vec<(String, &'static str)> {
        let mut reads = self.listens();
        // The privacy switch, looked at as it goes, never listened to: the
        // voice says it a hundred times a second.
        if self.watch.is_some() {
            reads.push((watch::PRIVACY.to_owned(), "a watch"));
        }
        if self.prepares_unplug() {
            for topic in unplug::READ_TOPICS {
                if !reads.iter().any(|(read, _)| read == topic) {
                    reads.push((topic.to_owned(), "unplug preparation"));
                }
            }
        }
        for (_, step) in &self.steps {
            if let Step::Call(Call::SayFrom(source, _)) = step
                && !reads.iter().any(|(topic, _)| topic == source.topic())
            {
                let by = match source {
                    Source::Schedule => "a say from schedule",
                    Source::Tasks => "a say from tasks",
                    Source::Onboarding => "a say from onboarding",
                };
                reads.push((source.topic().to_owned(), by));
            }
        }
        reads
    }

    /// The topics the program subscribes to for the skill ([`Engine::topics`]),
    /// once each, and what reads it: its triggers, its `[[while]]`
    /// conditions and what begins their clocks again (`broken_by`), a look
    /// at a face (the faces the eyes see), and a tool's
    /// `[again]` (what was heard), and a routine's quiet Voice gate. A say's
    /// words come from the voice, so their topic is read ([`Skill::reads`])
    /// and not listened to.
    fn listens(&self) -> Vec<(String, &'static str)> {
        let looks = self
            .steps
            .iter()
            .any(|(_, step)| matches!(step, Step::Call(Call::Gaze { .. })));
        let mut reads: Vec<(String, &'static str)> = self
            .triggers
            .iter()
            .map(|trigger| (trigger.topic.clone(), "a trigger"))
            .chain(self.conditions.iter().map(|test| {
                (
                    test.topic.clone(),
                    if test.drops_kept {
                        PRIVACY_TOLD
                    } else {
                        "a [[while]]"
                    },
                )
            }))
            .chain(looks.then(|| (Faces::TOPIC.to_owned(), "a look at a face")))
            .chain(
                self.history
                    .is_some()
                    .then(|| (RoomPresence::TOPIC.to_owned(), "[history]")),
            )
            .chain(
                self.again
                    .is_some()
                    .then(|| (Speech::TOPICS[0].to_owned(), "[again]")),
            )
            .chain(self.triggers.iter().flat_map(|trigger| {
                trigger
                    .sooner
                    .iter()
                    .map(|sooner| (sooner.topic.clone(), "a trigger's sooner"))
            }))
            .chain(self.conditions.iter().flat_map(|condition| {
                condition
                    .sooner
                    .iter()
                    .map(|sooner| (sooner.topic.clone(), "a [[while]]'s sooner"))
            }))
            .chain(
                self.triggers
                    .iter()
                    .any(|trigger| trigger.unless_heard)
                    .then(|| (Speech::TOPICS[0].to_owned(), "a trigger's unless_heard")),
            )
            .chain(
                self.watch
                    .iter()
                    .flat_map(|_| watch::LISTENS)
                    .map(|topic| (topic.to_owned(), "a watch")),
            )
            // A watch's arrivals by sound, only where its permissions name
            // the ears' room sound classes (#2562).
            .chain(
                self.watch
                    .iter()
                    .filter(|_| self.permissions.refuses_reading(watch::SOUNDS).is_none())
                    .map(|_| (watch::SOUNDS.to_owned(), "a watch's arrivals by sound")),
            )
            // And the voice's state beside them, where they name it too: a
            // window the ears scored with the lamp's own voice unknown is
            // taken only when it says the lamp wasn't speaking (#2562).
            .chain(
                self.watch
                    .iter()
                    .filter(|_| {
                        self.permissions.refuses_reading(watch::SOUNDS).is_none()
                            && self.permissions.refuses_reading(watch::VOICE).is_none()
                    })
                    .map(|_| (watch::VOICE.to_owned(), "a watch's arrivals by sound")),
            )
            .chain(
                (self.is_routine() && !self.steps.is_empty())
                    .then(|| (VoiceState::TOPIC.to_owned(), "a routine's quiet gate")),
            )
            // Last, so a topic read for anything else keeps that reason, and
            // only this one is left unheard with the switch off.
            .chain(self.conditions.iter().flat_map(|test| {
                test.broken_by
                    .iter()
                    .map(|topic| (topic.clone(), BROKEN_BY_READ))
            }))
            .collect();
        let mut seen = Vec::new();
        reads.retain(|(topic, _)| {
            let new = !seen.contains(topic);
            seen.push(topic.clone());
            new
        });
        reads
    }

    /// What the model is told of a call that says the search found the
    /// thing (`[search]`'s `found`, #1871): its choice [`FOUND`]. None for
    /// any other call, or a skill with no search or no `found`.
    pub fn search_found(&self, args: &Value) -> Option<&str> {
        let found = self.search.as_ref()?.found.as_deref()?;
        let choice = self.choice.as_ref()?;
        (args.get(&choice.name).and_then(Value::as_str) == Some(FOUND)).then_some(found)
    }

    /// Whether a step of it hands the model the camera's picture (a `look =
    /// true` step), whatever its choice: what the owner's yes to its camera
    /// is asked of (#3504's piece C, [`Engine::picture_refused`]).
    pub fn looks(&self) -> bool {
        self.steps
            .iter()
            .any(|(_, step)| *step == Step::Call(Call::Look))
    }

    /// The arguments a search's next look is made with, after `looked` of
    /// its looks (#1685): each as asked, the first at the choice's default
    /// (the desk, where a thing is looked for first) only when the call
    /// names no place, so a place the person named is where the lamp looks
    /// (the peer read on #1766); none past `looks`, the model told
    /// `give_up` instead. A skill with no search takes every call as asked.
    pub fn search_look(&self, args: &Value, looked: u32) -> Result<Value, String> {
        let Some(search) = &self.search else {
            return Ok(args.clone());
        };
        if looked >= search.looks {
            return Err(search.give_up.clone());
        }
        let mut args = args.clone();
        if looked == 0
            && let Some(choice) = &self.choice
            && let Some(default) = &choice.default
            && args.get(&choice.name).is_none()
        {
            if !args.is_object() {
                args = json!({});
            }
            args[&choice.name] = json!(default);
        }
        Ok(args)
    }

    /// The core unplug skill is not advertised until all parts are enabled.
    /// An add-on's proposals, as its folder writes them, not yet numbered.
    pub fn proposals(&self) -> Vec<&pai_msgs::AddonProposal> {
        self.steps
            .iter()
            .filter_map(|(_, step)| match step {
                Step::Call(Call::Propose(proposal)) => Some(proposal.as_ref()),
                _ => None,
            })
            .collect()
    }

    pub fn prepares_unplug(&self) -> bool {
        self.steps
            .iter()
            .any(|(_, step)| *step == Step::Call(Call::PrepareUnplug))
    }

    /// Whether a step holds something until its trigger stops holding.
    fn holds_until_ends(&self) -> bool {
        self.steps
            .iter()
            .any(|(_, step)| matches!(step, Step::Call(call) if call.held_until_ends()))
    }

    /// Whether its run is a read of a linked service, its only step (#5288).
    fn reads_a_service(&self) -> bool {
        matches!(
            self.steps.as_slice(),
            [(_, Step::Call(Call::ServiceRead(_)))]
        )
    }

    /// Whether its run is a write to a linked service, its only step
    /// (#6066): nothing else of it is seen or heard.
    fn writes_a_service(&self) -> bool {
        matches!(
            self.steps.as_slice(),
            [(_, Step::Call(Call::ServiceWrite(_)))]
        )
    }

    /// Whether a note of its own may end unsaid (`say.may_end_unsaid`,
    /// #6543): its start is kept, to be given back if it does.
    fn may_end_unsaid(&self) -> bool {
        self.steps.iter().any(|(_, step)| match step {
            Step::Call(Call::Words(words)) => words.may_end_unsaid,
            Step::Lines(lines) => lines.iter().any(|words| words.may_end_unsaid),
            _ => false,
        })
    }
}

/// The line a trigger's field must stay past for a while before the trigger
/// runs again; with no line (`still`, #7668), the while its `rise` must
/// not have risen: a meal or a drinking stretch has one chance, and the
/// next is a new one.
#[derive(Clone, Debug, PartialEq)]
pub struct Rearm {
    test: Option<Test>,
    pub for_us: u64,
}

/// A step as loaded, made into calls when the skill runs.
#[derive(Clone, Debug, PartialEq)]
enum Step {
    Call(Call),
    /// One clip, picked from those listed for the call's choice, or from all
    /// of them when the call gives none; twice when `again` and the call sets
    /// the flag. A gesture written as one name is listed under "".
    Gesture {
        by: Vec<(String, Vec<String>)>,
        again: bool,
    },
    /// One of a say's lines, picked as the run is made (#3997).
    Lines(Vec<Words>),
}

/// What a message must show for a trigger or a condition to hold.
#[derive(Clone, Debug, PartialEq)]
enum Test {
    /// A face in the list of `humans/faces/tracked`, at least this share of
    /// the picture's height.
    Faces(f32),
    NoFaces,
    /// At most this many faces in `humans/faces/tracked`, by a list the
    /// eyes said whole (#3504).
    FacesAtMost(usize),
    Equals(String, Value),
    NotEquals(String, Value),
    Above(String, f64),
    Below(String, f64),
    /// The field is a number: a rise with no level of its own.
    Number(String),
}

impl Test {
    /// The field it tests, if it tests one.
    fn field(&self) -> Option<&str> {
        match self {
            Self::Equals(field, _)
            | Self::NotEquals(field, _)
            | Self::Above(field, _)
            | Self::Below(field, _)
            | Self::Number(field) => Some(field),
            Self::Faces(_) | Self::NoFaces | Self::FacesAtMost(_) => None,
        }
    }

    /// The field this tests as a number (`above`, `below`, or a `rise`'s).
    fn number(&self) -> Option<&String> {
        match self {
            Self::Above(field, _) | Self::Below(field, _) | Self::Number(field) => Some(field),
            _ => None,
        }
    }

    /// Whether `value` says a level test's field is not known: the field
    /// there and `null`, as the air part sends a CO2 its sensor does not
    /// know yet (`crates/air/src/lib.rs`'s `reading`). Such a message says
    /// nothing of the level, so a trigger passes it over (#6592). A field
    /// left out is not this: `robot/health` leaves `quiet_ms` out at 0.
    fn unknown_in(&self, value: &Value) -> bool {
        match self {
            Self::Above(field, _) | Self::Below(field, _) => field
                .split('.')
                .try_fold(value, |value, name| value.get(name))
                .is_some_and(Value::is_null),
            _ => false,
        }
    }

    fn holds(&self, value: &Value) -> bool {
        match self {
            Self::NoFaces => serde_json::from_value::<Faces>(value.clone())
                .is_ok_and(|faces| faces.check().is_ok() && faces.faces.is_empty()),
            Self::FacesAtMost(most) => serde_json::from_value::<Faces>(value.clone())
                .is_ok_and(|faces| faces.check().is_ok() && faces.faces.len() <= *most),
            Self::Faces(near) => value["faces"].as_array().is_some_and(|faces| {
                faces.iter().any(|face| {
                    face["ymax"].as_f64().unwrap_or(0.0) - face["ymin"].as_f64().unwrap_or(0.0)
                        >= f64::from(*near)
                })
            }),
            Self::Equals(field, wanted) => equal(at(value, field), wanted),
            Self::NotEquals(field, unwanted) => !equal(at(value, field), unwanted),
            Self::Above(field, line) => at(value, field).as_f64().is_some_and(|got| got > *line),
            Self::Below(field, line) => at(value, field).as_f64().is_some_and(|got| got < *line),
            Self::Number(field) => at(value, field).as_f64().is_some(),
        }
    }
}

impl Test {
    /// What stopped being so when the test no longer holds, for the
    /// journal: `present no longer false`, `level no longer above 35`.
    fn lapsed(&self) -> String {
        fn shown(value: &Value) -> String {
            value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned)
        }
        match self {
            Self::NoFaces => "present no longer false".into(),
            Self::Faces(_) => "present no longer true".into(),
            Self::FacesAtMost(most) => format!("more than {most} faces in view"),
            Self::Equals(field, wanted) => format!("{field} no longer {}", shown(wanted)),
            Self::NotEquals(field, unwanted) => format!("{field} now {}", shown(unwanted)),
            Self::Above(field, line) => format!("{field} no longer above {line}"),
            Self::Below(field, line) => format!("{field} no longer below {line}"),
            Self::Number(field) => format!("{field} no longer a number"),
        }
    }

    /// What it wants, for the journal: `state resting`, `a face`.
    fn shows(&self) -> String {
        fn shown(value: &Value) -> String {
            value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned)
        }
        match self {
            Self::NoFaces => "no face".into(),
            Self::Faces(_) => "a face".into(),
            Self::FacesAtMost(most) => format!("at most {most} faces"),
            Self::Equals(field, wanted) => format!("{field} {}", shown(wanted)),
            Self::NotEquals(field, unwanted) => format!("{field} not {}", shown(unwanted)),
            Self::Above(field, line) => format!("{field} above {line}"),
            Self::Below(field, line) => format!("{field} below {line}"),
            Self::Number(field) => format!("{field} a number"),
        }
    }
}

/// A once-a-day trigger's watch reset after it had begun holding, said once
/// in the journal with why and for how long it held: on lamp-06c1 bedtime
/// never came in 23 minutes and nothing said why (#1672, row 7). For a skill
/// that reads what stays on the lamp the why is not said: it can be
/// `felt.kind no longer low` (#1671).
fn watch_reset(skill: &Skill, trigger: &Trigger, held_us: u64, why: String) -> Run {
    let why = if skill.reads_what_stays_on_the_lamp() {
        "what it reads stays on the lamp".to_owned()
    } else {
        why
    };
    Run {
        held: None,
        generation: None,
        skill: skill.name.clone(),
        events: vec![event(
            &skill.name,
            SkillStage::Answered,
            format!(
                "{} watch reset after {} s: {why}",
                said_name(skill, trigger),
                held_us / 1_000_000
            ),
            Some(false),
        )],
        calls: Vec::new(),
        ask: None,
        queue: false,
        from: None,
    }
}

/// Why a trigger with `during` is out of it: outside its window, or no
/// trusted local moment to tell. None while inside.
fn out_of_window(trigger: &Trigger, moment: Option<&daily::Moment>) -> Option<String> {
    let window = trigger.during.as_ref()?;
    match moment {
        None => Some("no trusted local moment".into()),
        Some(moment) if !window.contains(moment.minute) => Some(format!(
            "left its window {}\u{2013}{}",
            window.opens(),
            window.closes()
        )),
        // The day its window opened is the one its `days` names (#6066):
        // an overnight window's hours after midnight are the evening's.
        Some(moment) => {
            let days = trigger.days.as_ref()?;
            let opened = window.occurrence_day(moment.day, moment.minute)?;
            (!days.contains(opened)).then(|| {
                format!(
                    "not one of its days: its window opened on {}",
                    daily::Weekdays::name(opened)
                )
            })
        }
    }
}

/// The field `path` names in `value`: a dot steps into an object, so
/// `scores.music` is the `music` of `scores` (#1669: `ears/classes` keeps its
/// scores in one object). A field that is not there is null.
fn at<'a>(value: &'a Value, path: &str) -> &'a Value {
    path.split('.').fold(value, |value, name| &value[name])
}

/// A number is compared as a number, anything else exactly.
fn equal(got: &Value, wanted: &Value) -> bool {
    match (got.as_f64(), wanted.as_f64()) {
        (Some(got), Some(wanted)) => got == wanted,
        _ => got == wanted,
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Condition {
    topic: String,
    test: Test,
    for_us: u64,
    /// It holds while its topic has said nothing yet (`unknown = "holds"`).
    unknown_holds: bool,
    /// It holds too on a value that has run out (`unknown = "holds_stale"`,
    /// #6543): never said or gone stale, the same.
    stale_holds: bool,
    /// The values its clock is carried through (`through`, #1672).
    through: Vec<Value>,
    /// The topics that begin its clock again (`broken_by`).
    broken_by: Vec<String>,
    /// Its lower `above`s, each while another topic's field is above a line
    /// (#6543); empty without `sooner`. Of those
    /// holding, the lowest wins. Only on an `above` without `for`.
    sooner: Vec<WhileSooner>,
    /// Failing, it drops the skill's kept chances (`drops_kept`, #6543).
    drops_kept: bool,
}

/// A `[[while]]`'s `sooner` (#6543): while `test` holds on `topic`'s newest
/// value that lasts, the `[[while]]`'s own `above` is `above`.
#[derive(Clone, Debug, PartialEq)]
struct WhileSooner {
    topic: String,
    test: Test,
    above: f64,
}

impl Condition {
    /// Whether `value` holds, on `lowered` in place of its own `above`
    /// when a sooner lowered it ([`Engine::lowered`]).
    fn holds_on(&self, value: &Value, lowered: Option<f64>) -> bool {
        match (&self.test, lowered) {
            (Test::Above(field, _), Some(line)) => {
                at(value, field).as_f64().is_some_and(|got| got > line)
            }
            _ => self.test.holds(value),
        }
    }

    /// Whether `value` is one its clock is carried through (`through`).
    fn carries(&self, value: &Value) -> bool {
        match &self.test {
            Test::Equals(field, _) => {
                let got = at(value, field);
                self.through.iter().any(|through| equal(got, through))
            }
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Holds where it did not just before: once each time.
    Appears,
    /// Holds, and has for `for`.
    Present,
    /// First eligible observation, changed selected values, or eligibility
    /// restored after the trigger or one of its while conditions stopped.
    Changes,
}

const MOST_CHANGE_FIELDS: usize = 8;
const MOST_CHANGE_PATH_BYTES: usize = 128;
const MOST_CHANGE_STRING_BYTES: usize = 256;

#[derive(Clone, Debug, PartialEq)]
pub struct Trigger {
    pub topic: String,
    /// What a step's `on` calls it.
    pub name: Option<String>,
    /// The list each of whose items is watched on its own, and the field
    /// that names an item. The test is then of an item.
    pub each: Option<(String, String)>,
    test: Test,
    pub when: When,
    /// Selected scalar fields; empty for the existing trigger modes.
    pub changes: Vec<String>,
    pub absent_for_us: u64,
    pub for_us: u64,
    pub gap_us: u64,
    /// Once each time it holds; again only after it stopped.
    pub rearm: bool,
    /// And, with a line, only after its field stayed past it for a while.
    pub rearm_line: Option<Rearm>,
    pub cooldown_us: u64,
    /// Its cooldown and rearm follow the energy level ([`Engine::set_energy`],
    /// #6893); level 1, these as written.
    pub lively: bool,
    /// How long a chance held back by a `[[while]]` condition is kept, while
    /// the trigger still holds, and taken the moment the conditions hold:
    /// someone talking when the moment comes, and the lamp acts once the
    /// talk ends. 0: a chance held back is spent.
    pub wait_us: u64,
    pub during: Option<daily::Window>,
    /// The local days of the week `during` opens on (#6066); None, every
    /// day. An overnight window's hours after midnight are the day it
    /// opened's.
    pub days: Option<daily::Weekdays>,
    pub once_per_day: bool,
    /// No chance once something was heard since `during` opened today; a
    /// daily trigger's day is spent then, said once.
    pub unless_heard: bool,
    /// It holds only while its field rose this much within a while (#1684).
    pub rise: Option<Rise>,
    /// The skill and its daily trigger this one's chance waits for, after a
    /// night the lamp rested (#1672): `yields_to`.
    pub yields_to: Option<(String, String)>,
    /// Its shorter `for`s, each while another topic's field is above a line
    /// (#3709); empty without `sooner`. Of those
    /// holding, the shortest `for` wins (#6543).
    pub sooner: Vec<Sooner>,
    /// Another trigger of the skill, by name, and how long after its run
    /// this one may hold (#3504, `follows`): once for each of its runs.
    pub follows: Option<(String, u64)>,
    /// Another trigger of the skill, by name, whose chance this one's run
    /// takes (#5207, `instead_of`): that trigger's cooldown begins with it.
    pub instead_of: Option<String>,
    /// The skills of this skill's own `[budget]` group (never a warning,
    /// never one that itself stands in) whose due chances wait while this
    /// `follows` word is still to come, and whose cooldowns begin with the
    /// word (#5620, `stands_in_for_group`).
    pub stands_in_for_group: bool,
}

/// A trigger's `sooner` (#3709): while `test` holds on `topic`'s newest
/// value that still lasts, the trigger needs to have held only `for_us`.
/// With `rearm`, it still takes one chance each time it holds: brought
/// forward, never a second time.
#[derive(Clone, Debug, PartialEq)]
pub struct Sooner {
    pub topic: String,
    test: Test,
    pub for_us: u64,
}

/// A trigger's `rise` (#1684): the field's newest reading is at least `by`
/// above the lowest of the readings of its topic in the `within_us` before
/// it. Smoke near the lamp raises PM2.5 by hundreds within minutes; a city's
/// haze raises it by tens over hours, so a rise tells them apart where a
/// level can't.
#[derive(Clone, Debug, PartialEq)]
pub struct Rise {
    pub field: String,
    pub by: f64,
    pub within_us: u64,
}

/// Whether reading `paths` of `topic` reads what stays on the lamp (#1671): a
/// topic of `pai_msgs::STAYS_ON_THE_LAMP`, or a field of
/// `pai_msgs::FIELDS_STAY_ON_THE_LAMP` or one inside it (`mood/state`'s
/// `felt.kind`).
fn reads_what_stays<'a>(topic: &str, mut paths: impl Iterator<Item = &'a str>) -> bool {
    if pai_msgs::STAYS_ON_THE_LAMP.contains(&topic) {
        return true;
    }
    let inside = |path: &str, field: &str| {
        path.strip_prefix(field)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    paths.any(|path| {
        pai_msgs::FIELDS_STAY_ON_THE_LAMP
            .iter()
            .any(|(of, field)| *of == topic && inside(path, field))
    })
}

impl Trigger {
    /// Whether it reads what stays on the lamp (#1671), as the feelings
    /// skill's `glad`, `lively` and `low` read `mood/state`'s `felt`: in its
    /// own test, `rise`, `each` or `changes`, or in a `sooner` on another
    /// topic. Its `rearm` line tests its own field, so it is the test's.
    pub fn reads_what_stays_on_the_lamp(&self) -> bool {
        reads_what_stays(
            &self.topic,
            self.test
                .field()
                .into_iter()
                .chain(self.rise.as_ref().map(|rise| rise.field.as_str()))
                .chain(self.each.as_ref().map(|(list, _)| list.as_str()))
                .chain(self.changes.iter().map(String::as_str)),
        ) || self
            .sooner
            .iter()
            .any(|sooner| reads_what_stays(&sooner.topic, sooner.test.field().into_iter()))
    }
}

impl Skill {
    /// Whether any of its triggers or `[[while]]` conditions reads what
    /// stays on the lamp (#1671), a `[[while]]`'s `sooner` included. Its
    /// lines on `skills/events`, which the developer kit's bridge serves to
    /// any client, then never name a trigger or say what held one back, a
    /// run a trigger held says only [`HIDDEN_DONE`] when it is done, and that
    /// run's moves and light go out as [`UNNAMED`]'s.
    pub fn reads_what_stays_on_the_lamp(&self) -> bool {
        self.triggers
            .iter()
            .any(Trigger::reads_what_stays_on_the_lamp)
            || self.conditions.iter().any(|condition| {
                reads_what_stays(&condition.topic, condition.test.field().into_iter())
                    || condition.sooner.iter().any(|sooner| {
                        reads_what_stays(&sooner.topic, sooner.test.field().into_iter())
                    })
            })
    }
}

/// `trigger`'s name as `skills/events` says it: `trigger`, as for a trigger
/// with no name, for a skill that reads what stays on the lamp, so that "low
/// chance dropped" never tells a laptop that the lamp felt low (#1671).
fn said_name<'a>(skill: &Skill, trigger: &'a Trigger) -> &'a str {
    match &trigger.name {
        Some(name) if !skill.reads_what_stays_on_the_lamp() => name,
        _ => "trigger",
    }
}

/// What `skills/events` says when a run of a skill that reads what stays on
/// the lamp, held by one of its triggers, is done (#1671): the run's own line
/// would say what the lamp felt, by its moves and by its light (breathing
/// every 6000 ms for glad, steady for low), so that line goes only to the
/// lamp's journal and `robot/did`.
pub const HIDDEN_DONE: &str = "made: what it did stays on the lamp";

/// The name such a run's moves are sent to the body under, and its light is
/// asked of the ring for (`skill:unnamed`), one for every such run (#1671):
/// `body/gesture`, `light/request` and `light/reached` leave the lamp through
/// the bridge, and `low-droop` or `skill:feelings` would say what it felt.
pub const UNNAMED: &str = "unnamed";

/// The most readings a rise keeps: an hour of readings every second. Past
/// it the oldest goes, which can only make a rise smaller, never larger.
const MOST_RISE_READINGS: usize = 3_600;

/// The readings a rise compares with, as a sliding minimum: each kept
/// reading is lower than every one kept after it, so the first is the
/// lowest of the while.
#[derive(Debug, Default)]
struct Readings {
    kept: std::collections::VecDeque<(u64, f64)>,
    /// Whether the newest reading rose, for an answer that comes later.
    risen: bool,
}

impl Readings {
    /// Whether `value` at `now_us` is at least `rise.by` above the lowest
    /// reading of the `rise.within_us` before it; then it is kept. With no
    /// reading in that while (the sensor was silent, or the program has
    /// just started or reloaded), nothing rose.
    fn rose(&mut self, value: f64, now_us: u64, rise: &Rise) -> bool {
        let from = now_us.saturating_sub(rise.within_us);
        while self.kept.front().is_some_and(|(at, _)| *at < from) {
            self.kept.pop_front();
        }
        self.risen = self
            .kept
            .front()
            .is_some_and(|(_, lowest)| value - lowest >= rise.by);
        while self.kept.back().is_some_and(|(_, kept)| *kept >= value) {
            self.kept.pop_back();
        }
        self.kept.push_back((now_us, value));
        if self.kept.len() > MOST_RISE_READINGS {
            self.kept.pop_front();
        }
        self.risen
    }
}

fn enabled_by_default() -> bool {
    true
}

/// One call a step makes, as the program sends it and a test expects it.
#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    /// The body folds and proves it is safe before the skill says ready.
    PrepareUnplug,
    /// To the body, in the form pai-eyes sends a face on the gaze socket
    /// (`body/gaze_command` on a lamp, the gaze socket elsewhere, #10709): its centre from
    /// the middle of the picture (-1 to 1) and its height as a share of it.
    /// Before a run it names no face.
    Gaze {
        face: Option<(f32, f32, f32)>,
    },
    /// A gesture by name, to the body's mood socket.
    Gesture(String),
    /// A move of the skill's own (`moves/NAME.json`), checked as the body
    /// checks it, sent whole to the body's mood socket and played there as
    /// a gesture.
    Move(pai_body::moves::Move),
    /// A pose held on the body's mood socket for `lasting_us`, said again
    /// every second; the body comes back when it is no longer said. With
    /// `toward`, the reading pose's base is turned toward that place in the
    /// camera's picture (#1679).
    Mood {
        mood: String,
        lasting_us: u64,
        toward: Option<f32>,
        /// A search's pose (#1685): let go within a fifth of a second of the
        /// voice listening to someone, and the run with it.
        until_spoken: bool,
    },
    /// The stand a person asked for, a percent of the body's own (#4135):
    /// one [`pai_msgs::StandAsked`] on `body/stand_asked`, kept by the bus
    /// until the next. Made only with [`pai_body::stand_in::ENVIRONMENT`]
    /// on in pai-skills' environment.
    Stand(u8),
    /// A colour, to the actions part's `light_colour`, then stepped to its
    /// level; held for its while in a run with no say. With `keep`, it is
    /// the person's light, set as they asked and never given back (#1679).
    Light {
        colour: String,
        level: Option<u8>,
        lasting: Option<String>,
        /// How it moves, asked of the ring with `PAI_LIGHT_REQUESTS=on`.
        pattern: Option<LightPattern>,
        keep: bool,
        /// Held until the trigger stops holding, then given back (#1681:
        /// the pale breath of a lamp that is a little unwell).
        until_ends: bool,
        /// Never brighter than the person's light as the run begins
        /// (#3691): made so by [`glow::relative`] then, its level and a
        /// breath's low at most the person's, and nothing over a light
        /// that is off.
        no_brighter: bool,
    },
    /// A light some steps warmer and dimmer than the person's own as the
    /// run begins (#1672), made into a [`Call::Light`] by
    /// [`glow::relative`] then: with a breath, the light breathes from the
    /// person's level down `dimmer` steps and back; without, it is steady
    /// `dimmer` steps down. Always at least a level down, never up: at
    /// level 1 nothing is asked, unless `warm_at_dimmest` and the colour
    /// can still warm, when the warmth alone is asked, steady (#3691).
    /// Given back as any skill's light.
    Relative {
        warmer: u8,
        dimmer: u8,
        lasting: Option<String>,
        breathe_ms: Option<u32>,
        warm_at_dimmest: bool,
    },
    /// A light show (`shows/NAME.toml`): each frame's light in turn, held
    /// its while, then the light given back (#1679). Only in a skill its
    /// tool alone starts: never on its own.
    Show {
        name: String,
        frames: Vec<Frame>,
    },
    /// Steps dimmer, to the actions part's `light_dimmer`; with
    /// `until_ends`, held until the trigger stops holding, then given back.
    Dim {
        steps: u8,
        until_ends: bool,
    },
    /// The light goes out (#1677): asked of the ring only
    /// (`PAI_LIGHT_REQUESTS=on`) as the light shown, off, faded into over
    /// `over_ms` when given; with `until_ends`, held until the trigger stops
    /// holding, then given back, and the person's light comes back by itself.
    Out {
        over_ms: Option<u32>,
        until_ends: bool,
    },
    /// A note for the voice to say in its own words.
    Say(String),
    /// A skill's own words as its say table sets them out (#1684): said as
    /// written (`text`) or phrased by the model (`note`), at a priority, and
    /// spent if not begun within a while.
    Words(Words),
    /// Words the voice keeps itself and says when asked (#939, (c)): the
    /// reminder due, or the news of work handed over. The voice keeps the
    /// words and their delivery (a reminder's acknowledgement, news told
    /// once); the skill says when, and moves with them.
    /// With the task an item's run is for (a trigger with `each` and a
    /// numeric key), sent as `"task"` so the voice gives that task's news
    /// and no other (#1237).
    SayFrom(Source, Option<u64>),
    /// The voice's full look (#836), which it takes when the lamp says it
    /// will look. Only in a skill its tool starts.
    Look,
    /// A short sound of the skill's own, `sounds/NAME.wav` (checked at load,
    /// [`check_sound`]), played by the voice through its say service.
    Sound {
        name: String,
        path: PathBuf,
    },
    Cue,
    Rest(routine::Rest),
    /// Only a private offer is returned to Voice. Skills never dispatches it.
    RequestedAudio(requested_audio::Asset),
    /// The calls after this wait for the say to end: the skill's own say, or
    /// in a skill its tool starts, the line the model says after the call.
    AfterSay,
    /// A short text for the person's phone, on `messages/out`: only a
    /// watch's ([`watch`]), never a step.
    Text(String),
    /// An add-on's proposal (`docs/addons.md`), written on `addon/proposal`
    /// with its number stamped as it is sent: never an output by itself.
    Propose(Box<pai_msgs::AddonProposal>),
    /// The trigger of a run that holds something until it ends stopped
    /// holding: what it held is given back. Alone in its run.
    Ends,
    /// A read of one of the owner's linked services, said to them alone
    /// behind its gate ([`service_read`], #5288). Its skill's only step.
    ServiceRead(Box<service_read::ReadStep>),
    /// A fixed write to one of the owner's linked services, sent as the
    /// owner said yes to it ([`service_write`], #6066). Its skill's only
    /// step.
    ServiceWrite(Box<service_write::WriteStep>),
    /// A timer or reminder set in the schedule through the actions part's
    /// `set_timer` or `set_reminder` ([`remind`], #6066).
    Remind(remind::Remind),
    /// A task handed to the lamp's agent, its script the skill's own, on
    /// the owner's yes to its folder and grants ([`task`], #6305): on its
    /// own beside the run's other steps, which go on at once.
    Task(Box<task::TaskStep>),
}

/// A say written as a table: `{ text = "..." }` or `{ note = "..." }`, with
/// its `priority` and `expires` (#1684).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    /// The words, or the note.
    pub words: String,
    /// `text`: the voice says them as they are written, never in words of
    /// the model's own (the say service's `text`). `note`: a note it phrases.
    pub exact: bool,
    /// The say service's priority, 0 to [`MOST_SAY_PRIORITY`].
    pub priority: u8,
    /// Not begun within this, it is spent. Time the voice holds it while a
    /// person talks with the lamp does not count (`PAI_SKILL_SAY_WAITS`,
    /// #8773), up to [`MOST_SAY_EXPIRES_MS`] from when it was asked.
    pub expires_ms: u64,
    /// `question = true`: a hello (a skill given `who`) whose note asks one
    /// question may ask it; the voice is told so (#5207).
    pub question: bool,
    /// `may_end_unsaid = true`: a note the voice may let go, never begun,
    /// once its moment has passed (#6543); the voice is told so.
    pub may_end_unsaid: bool,
    /// A note's one number from the reading that fired its run (#6543):
    /// `words` is the note without it, and the run fills it ([`Count`]).
    pub count: Option<Count>,
}

impl Words {
    /// The say service's ask, without the skill's name.
    pub fn ask(&self) -> Value {
        let mut ask = json!({ "priority": self.priority, "expires_in_ms": self.expires_ms });
        ask[self.key()] = json!(self.words);
        if self.question {
            ask["question"] = json!(true);
        }
        if self.may_end_unsaid {
            ask["may_end_unsaid"] = json!(true);
        }
        ask
    }

    /// `text` for exact words, `note` for a note.
    pub fn key(&self) -> &'static str {
        if self.exact { "text" } else { "note" }
    }
}

/// Where the words of a [`Call::SayFrom`] are kept, in the voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The reminder Schedule has due (`schedule/due`).
    Schedule,
    /// The news of work handed to an agent (`tasks/status`).
    Tasks,
    /// A current invitation owned by the onboarding runner.
    Onboarding,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::Schedule => "schedule",
            Self::Tasks => "tasks",
            Self::Onboarding => "onboarding",
        }
    }

    /// The topic its words are of, which a skill having the voice say them
    /// reads ([`Skill::reads`]): the person's reminder due, or the news of
    /// their work.
    pub fn topic(self) -> &'static str {
        match self {
            Self::Schedule => pai_msgs::ScheduleDue::TOPIC,
            Self::Tasks => pai_msgs::TaskStatus::TOPIC,
            Self::Onboarding => pai_msgs::OnboardingPending::TOPIC,
        }
    }

    /// The say service's priority: a reminder at its time, after a second
    /// of quiet (8, as the voice's own reminders); news in a pause, after
    /// 15 s of quiet (5, as the voice's own news).
    pub fn priority(self) -> u8 {
        match self {
            Self::Schedule => 8,
            Self::Tasks | Self::Onboarding => 5,
        }
    }
}

impl Call {
    /// Whether it holds the light until its trigger stops holding.
    pub fn held_until_ends(&self) -> bool {
        matches!(
            self,
            Self::Light {
                until_ends: true,
                ..
            } | Self::Dim {
                until_ends: true,
                ..
            } | Self::Out {
                until_ends: true,
                ..
            }
        )
    }

    /// The call's name and its arguments, as a test names them.
    pub fn named(&self) -> (&'static str, Value) {
        match self {
            Self::PrepareUnplug => ("body.prepare_unplug", json!({})),
            Self::Gaze { face } => {
                let mut args = json!({ "look_at": "face" });
                if let Some((x, y, size)) = face {
                    args["x"] = json!(x);
                    args["y"] = json!(y);
                    args["size"] = json!(size);
                }
                ("body.gaze", args)
            }
            Self::Gesture(name) => ("body.gesture", json!({ "gesture": name })),
            Self::Move(clip) => ("body.move", json!({ "move": clip.name })),
            Self::Stand(share) => ("body.stand", json!({ "share": share })),
            Self::Mood {
                mood,
                lasting_us,
                toward,
                until_spoken,
            } => {
                let mut args = json!({ "mood": mood, "for_ms": lasting_us / 1_000 });
                if let Some(toward) = toward {
                    args["toward"] = json!(toward);
                }
                if *until_spoken {
                    args["until_spoken"] = json!(true);
                }
                ("body.mood", args)
            }
            Self::Light {
                colour,
                level,
                lasting,
                pattern,
                keep,
                until_ends,
                no_brighter,
            } => {
                let mut args = json!({ "colour": colour });
                if let Some(level) = level {
                    args["level"] = json!(level);
                }
                if let Some(lasting) = lasting {
                    args["for"] = json!(lasting);
                }
                if let Some(pattern) = pattern {
                    args["pattern"] = json!(pattern);
                }
                if *keep {
                    args["keep"] = json!(true);
                }
                if *until_ends {
                    args["until"] = json!("ends");
                }
                if *no_brighter {
                    args["no_brighter"] = json!(true);
                }
                ("light", args)
            }
            Self::Show { name, frames } => {
                ("show", json!({ "show": name, "frames": frames.len() }))
            }
            Self::Dim { steps, until_ends } => {
                let mut args = json!({ "dim": steps });
                if *until_ends {
                    args["until"] = json!("ends");
                }
                ("light", args)
            }
            Self::Out {
                over_ms,
                until_ends,
            } => {
                let mut args = json!({ "out": true });
                if let Some(over_ms) = over_ms {
                    args["over_ms"] = json!(over_ms);
                }
                if *until_ends {
                    args["until"] = json!("ends");
                }
                ("light", args)
            }
            Self::Say(note) => ("say", json!({ "note": note })),
            Self::Words(words) => {
                let mut args =
                    json!({ "priority": words.priority, "expires_ms": words.expires_ms });
                args[words.key()] = json!(words.words);
                ("say", args)
            }
            Self::SayFrom(source, task) => {
                let mut args = json!({ "from": source.name() });
                if let Some(task) = task {
                    args[if *source == Source::Onboarding {
                        "invitation"
                    } else {
                        "task"
                    }] = json!(task);
                }
                ("say", args)
            }
            Self::Look => ("look", json!({})),
            Self::Sound { name, .. } => ("sound", json!({ "sound": name })),
            Self::Cue => ("sound", json!({ "cue": "hum" })),
            Self::Rest(rest) => ("rest", json!({ "op": rest.op })),
            Self::Relative {
                warmer,
                dimmer,
                lasting,
                breathe_ms,
                warm_at_dimmest,
            } => {
                let mut args = json!({ "relative": { "warmer": warmer, "dimmer": dimmer } });
                if *warm_at_dimmest {
                    args["relative"]["warm_at_dimmest"] = json!(true);
                }
                if let Some(lasting) = lasting {
                    args["for"] = json!(lasting);
                }
                // A case names the breath its light keeps (#3691: Glad's
                // and Lively's breaths, Low's steady light).
                if let Some(period_ms) = breathe_ms {
                    args["breathe_ms"] = json!(period_ms);
                }
                ("light", args)
            }
            Self::RequestedAudio(_) => ("requested_audio", json!({})),
            Self::AfterSay => ("after_say", json!({})),
            Self::Text(text) => ("text", json!({ "text": text })),
            Self::Propose(proposal) => {
                let mut args = json!(proposal);
                // Numbered as it is sent: a test names what it proposes.
                if let Some(args) = args.as_object_mut() {
                    args.remove("proposal");
                }
                ("propose", args)
            }
            Self::Ends => ("ends", json!({})),
            Self::ServiceRead(read) => ("read", read.named()),
            Self::ServiceWrite(write) => ("write", write.named()),
            Self::Remind(remind) => ("remind", remind.named()),
            Self::Task(task) => ("task", json!({"task": task.task, "run": task.run})),
        }
    }
}

/// `"5m"` and the like: a whole number of `ms`, `s`, `m` or `h`.
pub fn duration_us(text: &str) -> Result<u64, String> {
    let digits = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let per_unit: u64 = match &text[digits.len()..] {
        "ms" => 1_000,
        "s" => 1_000_000,
        "m" => 60_000_000,
        "h" => 3_600_000_000,
        _ => {
            return Err(format!(
                "{text:?} is not a duration: a whole number of ms, s, m or h"
            ));
        }
    };
    digits
        .parse::<u64>()
        .ok()
        .and_then(|count| count.checked_mul(per_unit))
        .ok_or_else(|| format!("{text:?} is not a duration: a whole number of ms, s, m or h"))
}

/// The most phrases a skill's `asks` lists (#6772).
pub const MOST_ASKS: usize = 8;
/// The fewest and the most words an ask phrase is said in.
pub const ASK_WORDS: std::ops::RangeInclusive<usize> = 2..=8;

/// `asks` as a skill may give them (#6772, the first builder's ruling on
/// #6059): only beside a tool that takes no choice and no flag, since the
/// voice calls it with nothing (`plain_tool`); at most [`MOST_ASKS`], each [`ASK_WORDS`]
/// words of letters, digits and apostrophes, one space between them, and
/// none the same as another, whatever its letters' case. Never ordinary
/// speech (Thirteen's P1 and P2s and the Reviewer-lead's P2 on #6842): a
/// phrase that is or holds a yes, a no or a consent's words, a negation or
/// a question, a stop, the lamp's own words for what it does itself or its
/// first-round rules' phrases, or only words said around an ask, is
/// refused by the voice's own check, which matches it
/// (`pai_voice::skill_named::ask_refused`). One that holds another
/// skill's name is left out of the tools file ([`tools_file_summary`]).
///
/// With `PAI_MADE_SKILL_ASKS` on (`by_words`, [`started_by_words`]) a
/// skill with no tool may give them too: its own words, which start its
/// steps through the voice's run now (`pai_voice::made_run`, the call
/// socket's `run`), as a skill made on the lamp (`made: here`) alone.
fn checked_asks(asks: &[String], plain_tool: bool, by_words: bool) -> Result<(), String> {
    if asks.is_empty() {
        return Ok(());
    }
    if !plain_tool && !by_words {
        return Err(
            "asks are the phrases that call the skill's tool with nothing: a skill with a tool and no choice or flag"
                .into(),
        );
    }
    if asks.len() > MOST_ASKS {
        return Err(format!("asks lists at most {MOST_ASKS} phrases"));
    }
    let mut seen = BTreeSet::new();
    for ask in asks {
        let words: Vec<&str> = ask.split(' ').collect();
        if !ASK_WORDS.contains(&words.len())
            || words.iter().any(|word| {
                word.is_empty()
                    || !word
                        .chars()
                        .all(|letter| letter.is_alphanumeric() || letter == '\'')
            })
        {
            return Err(format!(
                "ask {ask:?}: 2 to 8 words of letters, digits and apostrophes, one space between them"
            ));
        }
        if !seen.insert(ask.to_lowercase()) {
            return Err(format!("ask {ask:?} is listed twice"));
        }
        if let Some(why) = pai_voice::skill_named::ask_refused(ask) {
            return Err(format!("ask {ask:?}: {why}"));
        }
    }
    Ok(())
}

/// Whether a skill with `asks` and no tool is started by its own words
/// (`PAI_MADE_SKILL_ASKS`, `pai_voice::made_skill::asks_on`): only one
/// made on this lamp ([`made_on_the_lamp`]), whose words the voice runs now
/// (`pai_voice::made_run`, which runs only the person's own made skill).
/// Off, or any other skill (core, Store, pushed, added from a file), it is
/// refused as before (sim-2's P2 on #7249: a Store skill's words would
/// reach "isn't a skill they made").
fn started_by_words(asks: &[String], tool: Option<&String>, made: bool) -> bool {
    !asks.is_empty() && tool.is_none() && made && pai_voice::made_skill::asks_on()
}

/// The one predicate of which skills need no yes for their grants, and
/// its sources (#8180), from pai-voice, for pai-control's mint.
pub use pai_voice::made_skill::{SkillSource, grants_need_no_yes};

thread_local! {
    /// [`no_yes_switch_on`] as a test of this thread sets it (other
    /// crates' tests too, so not only under `cfg(test)`).
    static NO_YES_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether a skill whose source needs no yes ([`grants_need_no_yes`]) is
/// given its declared grants with none in this process (#8180): only with
/// `PAI_MADE_CODE_ON_AT_ONCE=on`
/// (`pai_voice::made_skill::CODE_AT_ONCE_ENVIRONMENT`), on in the product's
/// pai-voice and pai-control units. Off, every skill's grants wait for
/// the owner's kept yes, as before.
pub fn no_yes_switch_on() -> bool {
    if let Some(on) = NO_YES_HERE.with(std::cell::Cell::get) {
        return on;
    }
    pai_env::var(pai_voice::made_skill::CODE_AT_ONCE_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on")
}

/// [`no_yes_switch_on`] for this test's thread alone: tests only.
#[doc(hidden)]
pub fn set_no_yes_switch_here(on: Option<bool>) {
    NO_YES_HERE.with(|here| here.set(on));
}

/// The key pai-control stamps on a run's call line to pai-services for a
/// run minted for the owner's named ask (#8475,
/// `pai_services::task_no_yes::ASKED_ALOUD_RUN`), here for pai-control,
/// which reads `pai-services` only through this crate.
pub const TASK_ASKED_ALOUD_RUN: &str = pai_services::task_no_yes::ASKED_ALOUD_RUN;

/// What the voice's model is told of its call of a skill's task the owner
/// didn't name (#8475, [`task_call_refused`]): nothing ran, and how to
/// answer in words.
pub const NOT_NAMED: &str = "Nothing ran: the person didn't name this skill, and a skill's task runs only when they ask for it by its name. Say what you heard and ask them to say the skill's name if they want it run.";

/// The voice's word on its call of a skill (#8475, #10046), read from the
/// call line from the voice's peer alone, never from the call's `args`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Named {
    /// Neither: a half match, or a model's call nobody named.
    #[default]
    Not,
    /// The owner named it aloud (`pai_voice::tools::SPOKEN_ASK`): it runs,
    /// its hand-over marked asked aloud ([`task_call_asked_aloud`]).
    Aloud,
    /// The owner's newest make, by its name, taken as named for a model's
    /// run of it on a heard line within the window
    /// (`pai_voice::tools::JUST_MADE`, #10046): it runs, but is never
    /// handed over as asked aloud, so each of its sends keeps its own yes
    /// even when the voice's record names the skill from an earlier named
    /// ask (the pre-review's P1 on 7d286cf7dc). A word for that skill
    /// alone ([`Named::for_skill`]).
    JustMade(String),
}

impl Named {
    /// The word of a line saying `spoken_ask` (`true`) and `just_made` (a
    /// made skill's name), each only from the voice's peer; a named ask
    /// wins.
    pub fn of(spoken_ask: bool, just_made: Option<&str>) -> Self {
        match (spoken_ask, just_made) {
            (true, _) => Self::Aloud,
            (false, Some(made)) => Self::JustMade(made.to_owned()),
            (false, None) => Self::Not,
        }
    }

    /// The word for a run of `skill`: a just-made word for another skill is
    /// none, so a call whose function pai-skills gives to a skill other
    /// than the make (one that took the same tool first, so the make's own
    /// copy was never loaded) runs nothing nobody named (the pre-review of
    /// e4091148f5 on #10328).
    pub fn for_skill(self, skill: &str) -> Self {
        match self {
            Self::JustMade(made) if made != skill => Self::Not,
            word => word,
        }
    }

    /// Whether a run with a task goes ([`task_call_refused`]).
    pub fn runs(&self) -> bool {
        *self != Self::Not
    }

    /// Whether its hand-over is the named ask's ([`task_call_asked_aloud`]).
    pub fn aloud(&self) -> bool {
        *self == Self::Aloud
    }
}

/// Why the voice's call of a skill whose run would hand a task over is
/// refused for a voice task without a named ask. Naming a task is
/// independent of agreeing to the exact folder and its grants.
pub fn task_call_refused(voice: bool, task: bool, spoken_ask: bool) -> Option<&'static str> {
    (voice && task && !spoken_ask).then_some(NOT_NAMED)
}

/// Preserve the origin of the request for the handover. This mark
/// never authorizes a service write.
pub fn task_call_asked_aloud(voice: bool, task: bool, spoken_ask: bool) -> bool {
    voice && task && spoken_ask
}

/// Where the skill in `folder` came from, as far as its grants' yes goes
/// (#8180, `pai_voice::made_skill::grants_need_no_yes`): pushed (under
/// [`PUSHED_DIR`] or with a [`PUSHED_FROM`] record), from the Store (its
/// [`package::INSTALLED_FROM`] record says so), made on this lamp
/// ([`made_on_the_lamp`]) and put on with an install record not from the
/// Store, as [`made_by_ask`] requires, else other; a folder that doesn't
/// load is other.
pub fn source_of(folder: &Path) -> pai_voice::made_skill::SkillSource {
    use pai_voice::made_skill::SkillSource;
    if folder.starts_with(PUSHED_DIR) || folder.join(PUSHED_FROM).exists() {
        return SkillSource::Pushed;
    }
    if package::installed_from(folder).is_some_and(|installed| installed.from_store) {
        return SkillSource::Store;
    }
    let (Ok(skill), Ok(card)) = (
        load_with(folder, false),
        fs::read_to_string(folder.join("SKILL.md")),
    ) else {
        return SkillSource::Other;
    };
    // Made only once put on by the manage helper, with its install record
    // (as [`made_by_ask`] holds it): a `made: here` folder put on by hand
    // from a folder has none, so is never Made.
    if made_on_the_lamp(folder, skill.kind, &card)
        && package::installed_from(folder).is_some_and(|installed| !installed.from_store)
    {
        SkillSource::Made
    } else {
        SkillSource::Other
    }
}

/// Whether the skill in `dir` (of `kind`, its `SKILL.md` `card`) was made
/// on this lamp, by voice or in the app: installable, never pushed (no
/// [`PUSHED_FROM`] record, not under [`PUSHED_DIR`]), its front matter
/// `made: here` (the lamp's own line, inside the package its SHA-256 binds)
/// and neither added from a file nor written in the app, and, once put on,
/// a [`package::INSTALLED_FROM`] record not from the Store. As
/// [`made_by_ask`] holds it, but read as it loads, so `pai-skills pack`
/// checks a made skill before it has a record.
fn made_on_the_lamp(dir: &Path, kind: SkillKind, card: &str) -> bool {
    if kind != SkillKind::Installable
        || dir.starts_with(PUSHED_DIR)
        || dir.join(PUSHED_FROM).exists()
    {
        return false;
    }
    let Some((front, _)) = card
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---"))
    else {
        return false;
    };
    let marks: Vec<&str> = front.lines().map(str::trim).collect();
    marks.contains(&"made: here")
        && !marks.contains(&pai_voice::made_skill::ADDED_FROM_FILE)
        && !marks.contains(&pai_voice::made_skill::WRITTEN_MARK)
        && package::installed_from(dir).is_none_or(|installed| !installed.from_store)
}

/// The most bytes of a plain name ([`plain_name`]): a skill's, as its
/// folder and `SKILL.md` name it ([`load_with`]), a trigger's, a choice's.
/// What a told ledger keeps is bounded by it (`task::MOST_LEDGER_RECORDS`).
pub const MOST_NAME_BYTES: usize = 64;

fn plain_name(name: &str) -> bool {
    (1..=MOST_NAME_BYTES).contains(&name.len())
        && name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
        })
}

/// `name` and `description` from `SKILL.md`'s front matter (Agent Skills),
/// and its `when`, if it has one (#6218).
fn front_matter(text: &str) -> Result<(String, String, Option<String>), String> {
    let body = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---"))
        .ok_or("SKILL.md begins with front matter between two --- lines")?
        .0;
    let optional = |key: &str| {
        body.lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    };
    let field = |key: &str| optional(key).ok_or(format!("SKILL.md's front matter has no {key}"));
    let when = checked_when(optional("when"), "SKILL.md's");
    Ok((field("name")?, field("description")?, when))
}

/// A field's path: names joined by dots, none empty (Jarvis on #1920: a
/// typo as `scores.` loaded and never held).
fn path(field: &str) -> Result<(), String> {
    if field.split('.').any(str::is_empty) {
        return Err(format!(
            "field {field:?}: names joined by dots, none of them empty"
        ));
    }
    Ok(())
}

/// A test from `field` and one of `equals`, `above`, `below`; or, on
/// `humans/faces/tracked` with none of them, a face in view.
fn test(
    topic: &str,
    field: Option<String>,
    equals: Option<toml::Value>,
    above: Option<f64>,
    below: Option<f64>,
) -> Result<Test, String> {
    let equals = equals
        .map(|value| serde_json::to_value(value).map_err(|error| error.to_string()))
        .transpose()?;
    if let Some(field) = &field {
        path(field)?;
    }
    match (field, equals, above, below) {
        (None, None, None, None) if topic == Faces::TOPIC => Ok(Test::Faces(0.0)),
        (Some(field), Some(value), None, None) => Ok(Test::Equals(field, value)),
        (Some(field), None, Some(line), None) => Ok(Test::Above(field, line)),
        (Some(field), None, None, Some(line)) => Ok(Test::Below(field, line)),
        _ => Err(format!(
            "on {topic}: a field and one of equals, above or below \
             (only {} can do without, for a face in view)",
            Faces::TOPIC
        )),
    }
}

fn trigger(file: TriggerFile) -> Result<Trigger, String> {
    let optional = |text: &Option<String>| text.as_deref().map_or(Ok(0), duration_us);
    let when = match file.when.as_deref() {
        Some("appears") => When::Appears,
        None | Some("present") => When::Present,
        Some("changes") => When::Changes,
        Some(other) => {
            return Err(format!(
                "when = {other:?}: only \"appears\", \"present\" and \"changes\" are known"
            ));
        }
    };
    let changes = match (when, file.changes) {
        (When::Changes, Some(fields)) if (1..=MOST_CHANGE_FIELDS).contains(&fields.len()) => {
            for (index, field) in fields.iter().enumerate() {
                path(field)?;
                if field.len() > MOST_CHANGE_PATH_BYTES
                    || field.chars().any(char::is_control)
                    || fields[..index].contains(field)
                {
                    return Err(format!(
                        "changes: distinct field paths of at most {MOST_CHANGE_PATH_BYTES} bytes, without control characters"
                    ));
                }
            }
            fields
        }
        (When::Changes, _) => {
            return Err(format!(
                "when = \"changes\" requires changes with 1 to {MOST_CHANGE_FIELDS} field paths"
            ));
        }
        (_, Some(_)) => return Err("changes goes only with when = \"changes\"".into()),
        (_, None) => Vec::new(),
    };
    if when == When::Changes
        && (file.field.is_none()
            || file.each.is_some()
            || file.key.is_some()
            || file.near.is_some()
            || file.present.is_some()
            || file.absent_for.is_some()
            || file.lasting.is_some()
            || file.gap.is_some()
            || file.rearm.is_some()
            || file.cooldown.is_some()
            || file.wait.is_some()
            || file.rise.is_some()
            || file.during.is_some()
            || file.once_per_day
            || file.unless_heard
            || file.yields_to.is_some()
            || file.sooner.is_some())
    {
        return Err(
            "when = \"changes\" needs a field test, without each, key, near, present, absent_for, for, gap, rearm, cooldown, wait, rise, during, once_per_day, unless_heard, yields_to or sooner"
                .into(),
        );
    }
    let rearm_given = file.rearm.is_some();
    let (rearm, rearm_line) = match file.rearm {
        None => (false, None),
        Some(RearmFile::Word(word)) if word == "leaves" || word == "ends" => (true, None),
        Some(RearmFile::Word(other)) => {
            return Err(format!(
                "rearm = {other:?}: \"leaves\", \"ends\" or {{ below or above, for }}"
            ));
        }
        Some(RearmFile::Line(RearmLine {
            above: None,
            below: None,
            lasting: None,
            still: Some(still),
        })) => {
            if file.rise.is_none() {
                return Err("rearm = { still }: on a trigger with a rise".into());
            }
            let for_us = duration_us(&still)?;
            if !(60_000_000..=HOUR_US).contains(&for_us) {
                return Err("rearm = { still }: 1m to 1h".into());
            }
            (true, Some(Rearm { test: None, for_us }))
        }
        Some(RearmFile::Line(RearmLine { still: Some(_), .. })) => {
            return Err("rearm = { still }: alone, without below, above or for".into());
        }
        Some(RearmFile::Line(line)) => {
            let test = match (file.field.clone(), line.above, line.below) {
                (Some(field), Some(above), None) => Test::Above(field, above),
                (Some(field), None, Some(below)) => Test::Below(field, below),
                _ => {
                    return Err(
                        "rearm = { below or above, for }: one line, on a trigger with a field"
                            .into(),
                    );
                }
            };
            let for_us = line.lasting.as_deref().map_or(Ok(0), duration_us)?;
            (
                true,
                Some(Rearm {
                    test: Some(test),
                    for_us,
                }),
            )
        }
    };
    let wait_us = optional(&file.wait)?;
    if wait_us > MOST_WAIT_US {
        return Err("wait is at most 1h".into());
    }
    if wait_us > 0 && !(rearm || when == When::Appears) {
        return Err(
            "wait goes with rearm or when = \"appears\": without them every message is a chance"
                .into(),
        );
    }
    if let Some(name) = &file.name
        && (!plain_name(name) || name.contains('-'))
    {
        return Err(format!(
            "trigger name {name:?}: 1 to 64 lowercase letters, digits and _"
        ));
    }
    let during = file
        .during
        .map(|window| daily::Window::parse(&window.from, &window.to))
        .transpose()
        .map_err(|error| format!("during: {error}"))?;
    let days = match file.days {
        None => None,
        Some(_) if during.is_none() => {
            return Err("days goes with during: the days its window opens on".into());
        }
        Some(DaysFile::One(name)) => Some(daily::Weekdays::parse(&[name])?),
        Some(DaysFile::List(names)) => Some(daily::Weekdays::parse(&names)?),
    };
    if file.once_per_day && (during.is_none() || file.name.is_none() || file.each.is_some()) {
        return Err("once_per_day needs a named trigger with during, and no each".into());
    }
    if file.unless_heard && during.is_none() {
        return Err("unless_heard goes with during: heard since the window opened".into());
    }
    // An item's run is planned apart from the topic's, and hearing is
    // checked only for the topic's (the reviewer on #2664) (chosen, until a
    // skill needs both).
    if file.unless_heard && file.each.is_some() {
        return Err("unless_heard goes with a trigger on the whole topic, not each".into());
    }
    // A face that came is what waits for the other skill's greeting: the
    // chance is kept while it stays, as `wait` keeps one.
    let yields_to = match file.yields_to {
        None => None,
        Some(_) if when != When::Appears || file.each.is_some() => {
            return Err("yields_to goes with when = \"appears\" on the whole topic".into());
        }
        Some(to) => {
            if !plain_name(&to.skill) {
                return Err(format!(
                    "yields_to.skill {:?} is not a skill's name",
                    to.skill
                ));
            }
            if !plain_name(&to.trigger) || to.trigger.contains('-') {
                return Err(format!(
                    "yields_to.trigger {:?} is not a trigger's name",
                    to.trigger
                ));
            }
            Some((to.skill, to.trigger))
        }
    };
    // A word after another trigger's run (#3504): once each time it holds,
    // on the whole topic, and only for a while after that run.
    let follows = match file.follows {
        None => None,
        Some(_)
            if !(rearm || when == When::Appears)
                || file.each.is_some()
                || file.once_per_day
                || file.unless_heard
                || yields_to.is_some() =>
        {
            return Err(
                "follows goes with rearm or when = \"appears\", on the whole topic, \
                 without once_per_day, unless_heard or yields_to"
                    .into(),
            );
        }
        Some(follows) => {
            if !plain_name(&follows.trigger) || follows.trigger.contains('-') {
                return Err(format!(
                    "follows.trigger {:?} is not a trigger's name",
                    follows.trigger
                ));
            }
            let within_us = duration_us(&follows.within)?;
            if !(FOLLOWS_LEAST_US..=FOLLOWS_MOST_US).contains(&within_us) {
                return Err("follows.within is 10s to 1h".into());
            }
            Some((follows.trigger, within_us))
        }
    };
    // The day's run in place of another trigger's (#5207): a daily trigger
    // only, so the other is the one every other time.
    let instead_of = match file.instead_of {
        None => None,
        Some(_) if !file.once_per_day || file.each.is_some() => {
            return Err("instead_of goes with once_per_day, on the whole topic".into());
        }
        Some(other) => {
            if !plain_name(&other) || other.contains('-') {
                return Err(format!("instead_of {other:?} is not a trigger's name"));
            }
            Some(other)
        }
    };
    // A word that stands in for its group's nudges (#5620): a `follows`
    // word only, so what it waits on is bounded by its `within`.
    let stands_in_for_group = file.stands_in_for_group.unwrap_or(false);
    if stands_in_for_group && follows.is_none() {
        return Err("stands_in_for_group goes with follows".into());
    }
    let each = match (file.each, file.key) {
        (None, None) => None,
        (Some(list), Some(key)) if !list.is_empty() && !key.is_empty() => {
            path(&list)?;
            path(&key)?;
            // An item's edge is its own: what is timed or counted over the
            // whole topic means nothing for one item (chosen).
            if when != When::Appears
                || file.near.is_some()
                || file.absent_for.is_some()
                || file.lasting.is_some()
                || file.gap.is_some()
                || rearm_given
                || file.cooldown.is_some()
                || file.wait.is_some()
            {
                return Err(
                    "each goes with when = \"appears\", and with no near, absent_for, \
                            for, gap, rearm, cooldown or wait"
                        .into(),
                );
            }
            if file.field.is_none() {
                return Err(
                    "each tests a field of an item, with one of equals, above or below".into(),
                );
            }
            Some((list, key))
        }
        _ => {
            return Err(
                "each names a list field, and key the field that names one of its items".into(),
            );
        }
    };
    let rise = match file.rise {
        None => None,
        Some(rise) => {
            let Some(field) = file.field.clone() else {
                return Err("rise is of a field: name it".into());
            };
            if file.equals.is_some() || file.below.is_some() || each.is_some() {
                return Err(
                    "rise goes with a field and, for a level too, above: not with equals, below or each"
                        .into(),
                );
            }
            if !(rise.by.is_finite() && rise.by > 0.0) {
                return Err("rise.by is a number above 0".into());
            }
            let within_us = duration_us(&rise.within)?;
            if !(1_000_000..=MOST_WAIT_US).contains(&within_us) {
                return Err("rise.within is 1s to 1h".into());
            }
            Some(Rise {
                field,
                by: rise.by,
                within_us,
            })
        }
    };
    let mut test = match file.present {
        None => match (&rise, &file.field, file.above) {
            (Some(_), Some(field), None) => {
                path(field)?;
                Test::Number(field.clone())
            }
            _ => test(&file.topic, file.field, file.equals, file.above, file.below)?,
        },
        Some(present)
            if file.topic == Faces::TOPIC
                && file.field.is_none()
                && file.equals.is_none()
                && file.above.is_none()
                && file.below.is_none() =>
        {
            if present {
                Test::Faces(0.0)
            } else {
                Test::NoFaces
            }
        }
        Some(_) => return Err("present is only for a face trigger without a field test".into()),
    };
    match (file.near, &mut test) {
        (None, _) => {}
        (Some(near), Test::Faces(least)) if (0.0..=1.0).contains(&near) => *least = near,
        _ => {
            return Err(format!(
                "near is a share of the picture from 0 to 1, on {} alone",
                Faces::TOPIC
            ));
        }
    }
    let for_us = optional(&file.lasting)?;
    let soonest = match file.sooner {
        None => Vec::new(),
        Some(SoonersFile(each)) if each.is_empty() => {
            return Err("sooner is a table or a list of them, not an empty list".into());
        }
        Some(SoonersFile(each)) => each,
    };
    let mut sooner = Vec::with_capacity(soonest.len());
    for one in soonest {
        if for_us == 0 {
            return Err("sooner shortens a trigger's for: give the trigger a for".into());
        }
        if !one.above.is_finite() {
            return Err("sooner.above is a number".into());
        }
        let sooner_us = duration_us(&one.lasting)?;
        if sooner_us == 0 || sooner_us >= for_us {
            return Err("sooner.for is shorter than the trigger's for, and above 0".into());
        }
        sooner.push(Sooner {
            test: crate::test(&one.topic, Some(one.field), None, Some(one.above), None)?,
            topic: one.topic,
            for_us: sooner_us,
        });
    }
    // A compound comparison can turn false because a selected child is
    // malformed, incorrectly rearming its unchanged valid scalar tuple.
    if when == When::Changes && matches!(&test, Test::Equals(_, Value::Array(_) | Value::Object(_)))
    {
        return Err("when = \"changes\" needs a scalar comparison, not an array or object".into());
    }
    Ok(Trigger {
        test,
        topic: file.topic,
        name: file.name,
        each,
        when,
        changes,
        absent_for_us: optional(&file.absent_for)?,
        for_us,
        gap_us: optional(&file.gap)?,
        rearm,
        rearm_line,
        cooldown_us: optional(&file.cooldown)?,
        lively: file.lively,
        wait_us,
        rise,
        during,
        days,
        once_per_day: file.once_per_day,
        unless_heard: file.unless_heard,
        yields_to,
        sooner,
        follows,
        instead_of,
        stands_in_for_group,
    })
}

/// A trigger's `follows.within` (#3504): long enough for a person to sit
/// back after a nudge, short enough that the word still answers it.
const FOLLOWS_LEAST_US: u64 = 10_000_000;
const FOLLOWS_MOST_US: u64 = HOUR_US;

/// The keys a `[present]` table may give: when and how often a skill starts
/// itself and what it does then, never what it may read or use.
pub const PRESENT_KEYS: [&str; 10] = [
    "enabled",
    "trigger",
    "while",
    "most_a_day",
    "active",
    "quiet",
    "budget",
    "rest",
    "ask",
    "do",
];

/// One skill folder, or why it cannot be loaded, with its `[present]`
/// values ([`load_with`]).
pub fn load(dir: &Path) -> Result<Skill, String> {
    load_with(dir, true)
}

/// One skill folder, with its `[present]` values standing in for its own
/// when `present`. Each key of `[present]` replaces the same key of the file
/// whole. Both the file as written and the file with them are checked
/// either way, so a `[present]` that would not load refuses the skill.
pub fn load_with(dir: &Path, present: bool) -> Result<Skill, String> {
    let read =
        |file: &str| fs::read_to_string(dir.join(file)).map_err(|error| format!("{file}: {error}"));
    let description_text = read("SKILL.md")?;
    let (name, description, when) = front_matter(&description_text)?;
    if dir.file_name().and_then(|folder| folder.to_str()) != Some(name.as_str()) {
        return Err(format!(
            "SKILL.md names {name:?}, which is not its folder's name"
        ));
    }
    if !plain_name(&name) || name.contains('_') {
        return Err(format!(
            "{name:?}: a name is 1 to 64 lowercase letters, digits and hyphens"
        ));
    }
    if dir.join("run.py").exists() {
        return Err("run.py is not run yet: a skill with one is not loaded".into());
    }
    let manifest_text = read("skill.toml")?;
    let mut table: toml::Table =
        toml::from_str(&manifest_text).map_err(|error| format!("skill.toml: {error}"))?;
    let texts = (description_text.as_str(), manifest_text.as_str());
    let read_file = |table: toml::Table| {
        toml::Value::Table(table)
            .try_into::<SkillFile>()
            .map_err(|error| format!("skill.toml: {error}"))
    };
    let Some(overlay) = table.remove("present") else {
        let file =
            toml::from_str(&manifest_text).map_err(|error| format!("skill.toml: {error}"))?;
        return manifest(dir, name, description, texts, file).map(|skill| Skill { when, ..skill });
    };
    let toml::Value::Table(overlay) = overlay else {
        return Err("skill.toml: [present] is a table".into());
    };
    if let Some(key) = overlay
        .keys()
        .find(|key| !PRESENT_KEYS.contains(&key.as_str()))
    {
        return Err(format!(
            "skill.toml: [present] gives only {PRESENT_KEYS:?}, not {key:?}"
        ));
    }
    let own = read_file(table.clone())?;
    table.extend(overlay);
    let with = read_file(table).map_err(|why| format!("[present]: {why}"))?;
    let own = manifest(dir, name.clone(), description.clone(), texts, own)?;
    let with =
        manifest(dir, name, description, texts, with).map_err(|why| format!("[present]: {why}"))?;
    Ok(Skill {
        when,
        ..if present { with } else { own }
    })
}

/// A skill's `skill.toml`, as [`load_with`] has it, loaded; `texts` are
/// its `SKILL.md` and `skill.toml` as read.
fn manifest(
    dir: &Path,
    name: String,
    description: String,
    (description_text, manifest_text): (&str, &str),
    mut file: SkillFile,
) -> Result<Skill, String> {
    let read =
        |file: &str| fs::read_to_string(dir.join(file)).map_err(|error| format!("{file}: {error}"));
    match file.format {
        None | Some(1) => {}
        Some(2) => file.permissions.format_2 = true,
        Some(other) => {
            return Err(format!(
                "skill.toml: format {other} is not one this lamp reads (1 or 2)"
            ));
        }
    }
    let kind = SkillKind::read(file.kind.as_deref())?;
    file.permissions.check_core(kind)?;
    file.permissions.check_say(kind)?;
    if kind == SkillKind::Addon {
        addon_file(&file, file.trigger.is_none())?;
    } else if !file.permissions.propose.is_empty() {
        return Err("[permissions] propose is an add-on's: kind = \"addon\"".into());
    }
    if file.steps.iter().any(|step| step.requested_audio.is_some()) {
        let only_say = |step: &StepFile| {
            matches!(&step.say, Some(toml::Value::String(note)) if !note.trim().is_empty() && note.len() <= requested_audio::MOST_CONFIRMATION_BYTES && !note.chars().any(char::is_control))
                && step.body.is_none()
                && step.light.is_none()
                && step.sound.is_none()
                && step.cue.is_none()
                && step.rest.is_none()
                && step.look.is_none()
                && step.requested_audio.is_none()
                && step.stand.is_none()
                && step.after.is_none()
                && step.on.is_none()
                && step.if_choice.is_none()
                && step.show.is_none()
                && step.propose.is_none()
        };
        let only_audio = |step: &StepFile| {
            step.requested_audio.is_some()
                && step.after.as_deref() == Some("say")
                && step.body.is_none()
                && step.light.is_none()
                && step.sound.is_none()
                && step.cue.is_none()
                && step.rest.is_none()
                && step.look.is_none()
                && step.say.is_none()
                && step.stand.is_none()
                && step.on.is_none()
                && step.if_choice.is_none()
                && step.show.is_none()
                && step.propose.is_none()
        };
        if file.tool.is_none()
            || file.trigger.is_some()
            || file.ask.is_some()
            || !file.conditions.is_empty()
            || file.choice.is_some()
            || file.flag.is_some()
            || file.limits.is_some()
            || file.history.is_some()
            || file.most_a_day.is_some()
            || file.active.is_some()
            || file.budget.is_some()
            || file.rest.is_some()
            || file.search.is_some()
            || file.stop.is_some()
            || file.watch.is_some()
            || file.unplug.is_some()
            || file.steps.len() != 2
            || !only_say(&file.steps[0])
            || !only_audio(&file.steps[1])
        {
            return Err("requested_audio needs a tool alone, one short say confirmation then one requested_audio with after = \"say\", and no other actions, limits, triggers, conditions, arguments, history, search or watch behavior".into());
        }
    }
    // Started by its own words (`PAI_MADE_SKILL_ASKS`): its `asks` and no
    // tool, with or without a trigger beside them ([`started_by_words`]).
    let made_here = made_on_the_lamp(dir, kind, description_text);
    let by_words = started_by_words(&file.asks, file.tool.as_ref(), made_here);
    let triggers = match file.trigger {
        None => Vec::new(),
        Some(toml::Value::Array(many)) => many,
        Some(one) => vec![one],
    };
    let triggers = triggers
        .into_iter()
        .map(|value| {
            trigger(
                value
                    .try_into()
                    .map_err(|error| format!("skill.toml: trigger: {error}"))?,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    // A watch is turned on and off by its tool alone, and does what its
    // `[watch]` says: no trigger and no steps ([`watch`]).
    if file.watch.is_some() {
        if !triggers.is_empty() {
            return Err(
                "a watch is turned on only by its tool, when a person asks: never on its own, so no trigger"
                    .into(),
            );
        }
        if file.tool.is_none() {
            return Err("a watch is turned on and off by its tool: it needs one".into());
        }
        if !file.steps.is_empty() {
            return Err("a watch has no [[do]]: what it does is its [watch]".into());
        }
        if file.flag.is_some()
            || file.again.is_some()
            || file.still.is_some()
            || file.quiet.is_some()
            || !file.conditions.is_empty()
            || file.ask.is_some()
        {
            return Err(
                "a watch takes no [flag], [again], still, [quiet], [[while]] or [ask]".into(),
            );
        }
        match &file.choice {
            Some(choice)
                if choice.default.is_none() && {
                    let mut values = choice.one_of.clone();
                    values.sort();
                    values == ["off", "on"]
                } => {}
            _ => {
                return Err(
                    "a watch's tool has one [choice] of exactly \"on\" and \"off\", with no default"
                        .into(),
                );
            }
        }
    } else if file.permissions.grants("startle") {
        // The startle (#2822) is Expression's reflex: its move is this
        // file's `[startle]`, and pai-skills never runs it.
        match &file.startle {
            Some(startle) => {
                startle.checked().map_err(|error| error.0)?;
            }
            None => return Err("a skill granted core = [\"startle\"] needs [startle]".into()),
        }
        if !triggers.is_empty()
            || file.tool.is_some()
            || !file.steps.is_empty()
            || file.ask.is_some()
            || !file.conditions.is_empty()
        {
            return Err(
                "a skill granted core = [\"startle\"] is Expression's reflex: no trigger, tool, [ask], [[while]] or [[do]]"
                    .into(),
            );
        }
    } else if file.startle.is_some() {
        return Err("[startle] belongs only to a skill granted core = [\"startle\"]".into());
    } else if file.limits.is_some()
        && kind == SkillKind::Core
        && triggers.is_empty()
        && file.tool.is_none()
        && !by_words
        && file.steps.is_empty()
    {
        // A core night schedule can publish ceilings without any presentation.
        // Validate the limits and their grant below, just like an active routine.
        if file.ask.is_some() || !file.conditions.is_empty() {
            return Err("limits alone take no [ask] or [[while]]".into());
        }
    } else if (triggers.is_empty() && file.tool.is_none() && !by_words) || file.steps.is_empty() {
        return Err("skill.toml needs a trigger or a tool, and at least one [[do]]".into());
    }
    let watch = file.watch.map(watch::spec).transpose()?;
    let policy = file
        .ask
        .as_ref()
        .map(|ask| ask.policy.clone())
        .unwrap_or_default();
    // An add-on asks nobody here: each proposal goes to its judge. Nor
    // does the night's sleep (#940): it is the creature's own.
    let sleep = file.permissions.grants("sleep");
    if sleep && file.ask.is_some() {
        return Err("a skill granted core = [\"sleep\"] asks nobody: no [ask]".into());
    }
    if !triggers.is_empty() && policy.is_empty() && kind != SkillKind::Addon && !sleep {
        return Err("[ask] names the Policy's question".into());
    }
    if let Some(tool) = &file.tool {
        // What the provider link takes (`pai_gemini::Tool::validate`).
        let mut letters = tool.bytes();
        let first = letters
            .next()
            .is_some_and(|first| first.is_ascii_lowercase());
        if !first
            || tool.len() > 48
            || !letters
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        {
            return Err(format!(
                "tool {tool:?}: a lowercase letter, then at most 47 lowercase letters, digits and _"
            ));
        }
        if tool == unplug::STAY_TOOL {
            return Err(format!(
                "tool {tool:?} is reserved for the unplug cancel of prepare-unplug"
            ));
        }
        if description.len() > 1_024 {
            return Err("a skill with a tool has a description of at most 1,024 bytes".into());
        }
    }
    checked_asks(
        &file.asks,
        file.tool.is_some() && file.choice.is_none() && file.flag.is_none(),
        by_words,
    )?;
    let argument = |name: &str, about: &str| -> Result<(), String> {
        if file.tool.is_none() {
            return Err("a choice or a flag is an argument of the skill's tool".into());
        }
        let mut letters = name.bytes();
        if !letters
            .next()
            .is_some_and(|first| first.is_ascii_lowercase())
            || name.len() > 32
            || !letters
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        {
            return Err(format!(
                "argument {name:?}: a lowercase letter, then at most 31 lowercase letters, digits and _"
            ));
        }
        if about.trim().is_empty() || about.len() > 256 {
            return Err(format!(
                "argument {name:?}: its about is what it means, in at most 256 bytes"
            ));
        }
        Ok(())
    };
    if let Some(choice) = &file.choice {
        match &choice.field {
            None => argument(&choice.name, &choice.about)?,
            Some(field) => {
                if file.tool.is_some() || triggers.is_empty() || choice.default.is_some() {
                    return Err(
                        "a choice read from a field is a trigger's: a skill with a trigger, no tool and no default"
                            .into(),
                    );
                }
                if !plain_name(&choice.name) || field.is_empty() {
                    return Err(format!(
                        "choice {:?}: a plain name, and the trigger's field it is read from",
                        choice.name
                    ));
                }
            }
        }
        let mut values = choice.one_of.clone();
        values.sort();
        values.dedup();
        if choice.one_of.is_empty()
            || choice.one_of.len() > MOST_CHOICES
            || values.len() != choice.one_of.len()
            || !values.iter().all(|value| plain_name(value))
        {
            return Err(format!(
                "choice {:?}: one_of is 1 to {MOST_CHOICES} different plain names",
                choice.name
            ));
        }
        if let Some(default) = &choice.default
            && !choice.one_of.contains(default)
        {
            return Err(format!(
                "choice {:?}: its default {default:?} must be one of {:?}",
                choice.name, choice.one_of
            ));
        }
    }
    if let Some(flag) = &file.flag {
        argument(&flag.name, &flag.about)?;
        if file
            .choice
            .as_ref()
            .is_some_and(|choice| choice.name == flag.name)
        {
            return Err("the choice and the flag have different names".into());
        }
    }
    let again = match file.again {
        None => None,
        Some(_) if file.tool.is_none() => {
            return Err("[again] is about the skill's tool: a skill with one".into());
        }
        Some(again) => {
            let within_us = duration_us(&again.within).map_err(|why| format!("[again]: {why}"))?;
            let if_heard: Vec<Vec<String>> =
                again.if_heard.iter().map(|entry| words(entry)).collect();
            if if_heard.is_empty() || if_heard.iter().any(Vec::is_empty) {
                return Err("[again]: if_heard lists at least one word, none of them empty".into());
            }
            let told = again.told.unwrap_or_else(|| AGAIN_TOLD.into());
            if told.trim().is_empty() || told.len() > 256 {
                return Err("[again]: told is what the model is told, in at most 256 bytes".into());
            }
            Some(Again {
                within_us,
                if_heard,
                told,
            })
        }
    };
    let still = match file.still {
        None => STILL_TOLD.to_owned(),
        Some(_) if file.tool.is_none() => {
            return Err("still is about the skill's tool: a skill with one".into());
        }
        Some(still) if still.trim().is_empty() || still.len() > 256 => {
            return Err("still is what the model is told, in at most 256 bytes".into());
        }
        Some(still) => still,
    };
    let mut conditions = Vec::new();
    for condition in file.conditions {
        let alone = condition.topic == Faces::TOPIC
            && condition.field.is_none()
            && condition.equals.is_none()
            && condition.not_equals.is_none()
            && condition.above.is_none()
            && condition.below.is_none()
            && condition.present.is_none();
        let test = match (condition.present, condition.not_equals) {
            _ if condition.faces_at_most.is_some() => match condition.faces_at_most {
                Some(most @ 1..=8) if alone => Test::FacesAtMost(most as usize),
                _ => {
                    return Err(format!(
                        "faces_at_most, 1 to 8, is known only on {}, alone",
                        Faces::TOPIC
                    ));
                }
            },
            (None, Some(unwanted)) => match (
                condition.field,
                condition.equals,
                condition.above,
                condition.below,
            ) {
                (Some(field), None, None, None) => Test::NotEquals(
                    {
                        path(&field)?;
                        field
                    },
                    serde_json::to_value(unwanted).map_err(|error| error.to_string())?,
                ),
                _ => {
                    return Err(format!(
                        "on {}: not_equals takes a field and nothing else of equals, above or below",
                        condition.topic
                    ));
                }
            },
            (Some(_), Some(_)) => {
                return Err("not_equals and present are one or the other".into());
            }
            (None, None) => test(
                &condition.topic,
                condition.field,
                condition.equals,
                condition.above,
                condition.below,
            )?,
            (Some(true), None) if condition.topic == Faces::TOPIC && condition.field.is_none() => {
                Test::Faces(0.0)
            }
            (Some(_), None) => {
                return Err(format!(
                    "present = true is known only on {}, alone",
                    Faces::TOPIC
                ));
            }
        };
        let (unknown_holds, stale_holds) = match condition.unknown.as_deref() {
            None => (false, false),
            Some("holds") if condition.lasting.is_none() && condition.present.is_none() => {
                (true, false)
            }
            Some("holds") => {
                return Err(format!(
                    "on {}: unknown = \"holds\" goes with a field's test, without for or present",
                    condition.topic
                ));
            }
            // A fresh value's `for` counts from that value (#6543).
            Some("holds_stale") if condition.present.is_none() => (true, true),
            Some("holds_stale") => {
                return Err(format!(
                    "on {}: unknown = \"holds_stale\" goes with a field's test, without present",
                    condition.topic
                ));
            }
            Some(other) => {
                return Err(format!(
                    "on {}: unknown is \"holds\", \"holds_stale\" or left out, not {other:?}",
                    condition.topic
                ));
            }
        };
        let through = match condition.through {
            None => Vec::new(),
            Some(_) if !matches!(test, Test::Equals(..)) || condition.lasting.is_none() => {
                return Err(format!(
                    "on {}: through goes with a field's equals and a for",
                    condition.topic
                ));
            }
            Some(values) if values.is_empty() => {
                return Err(format!(
                    "on {}: through lists at least one value",
                    condition.topic
                ));
            }
            Some(values) => {
                let values: Vec<Value> = values
                    .into_iter()
                    .map(|value| serde_json::to_value(value).map_err(|error| error.to_string()))
                    .collect::<Result<_, _>>()?;
                // A value it is carried through never holds (reviewer-two's
                // P3 on #3092).
                if let Test::Equals(_, wanted) = &test
                    && values.iter().any(|value| equal(value, wanted))
                {
                    return Err(format!(
                        "on {}: through lists values other than the one it equals",
                        condition.topic
                    ));
                }
                values
            }
        };
        let broken_by = match condition.broken_by {
            None => Vec::new(),
            Some(_) if through.is_empty() => {
                return Err(format!(
                    "on {}: broken_by goes with through: it begins again the clock through carries",
                    condition.topic
                ));
            }
            Some(topics) => {
                if let Some(other) = topics
                    .iter()
                    .find(|topic| !BROKEN_BY.contains(&topic.as_str()))
                {
                    return Err(format!(
                        "on {}: broken_by takes {BROKEN_BY:?}, not {other:?}",
                        condition.topic
                    ));
                }
                topics
            }
        };
        // An invalid selected value must not reset a while's clock and
        // rearm the unchanged tuple. Keep those inputs independent instead
        // of introducing a second set of condition clocks for Changes.
        for trigger in triggers
            .iter()
            .filter(|trigger| trigger.when == When::Changes && trigger.topic == condition.topic)
        {
            let field = match &test {
                Test::Equals(field, _)
                | Test::NotEquals(field, _)
                | Test::Above(field, _)
                | Test::Below(field, _)
                | Test::Number(field) => field,
                Test::Faces(_) | Test::NoFaces | Test::FacesAtMost(_) => continue,
            };
            if let Some(selected) = trigger.changes.iter().find(|selected| {
                selected.as_str() == field.as_str()
                    || selected
                        .strip_prefix(field.as_str())
                        .is_some_and(|rest| rest.starts_with('.'))
                    || field
                        .strip_prefix(selected.as_str())
                        .is_some_and(|rest| rest.starts_with('.'))
            }) {
                return Err(format!(
                    "when = \"changes\": selected field {selected:?} overlaps a while field {field:?} on {}",
                    condition.topic
                ));
            }
        }
        // A sooner lowers this condition's own `above`, never what it
        // watches (#6543): the lowered topic and field are always its own.
        let soonest = match condition.sooner {
            None => Vec::new(),
            Some(SoonersFile(each)) if each.is_empty() => {
                return Err(format!(
                    "on {}: sooner is a table or a list of them, not an empty list",
                    condition.topic
                ));
            }
            Some(SoonersFile(each)) => each,
        };
        let mut sooner = Vec::with_capacity(soonest.len());
        for one in soonest {
            let Test::Above(_, own) = &test else {
                return Err(format!(
                    "on {}: sooner lowers a [[while]]'s above: give it an above",
                    condition.topic
                ));
            };
            if condition.lasting.is_some() {
                return Err(format!(
                    "on {}: sooner lowers a [[while]]'s above, not with its for",
                    condition.topic
                ));
            }
            if !one.above.is_finite() || !one.above_to.is_finite() {
                return Err(format!(
                    "on {}: sooner.above and sooner.above_to are numbers",
                    condition.topic
                ));
            }
            if one.above_to >= *own {
                return Err(format!(
                    "on {}: sooner.above_to is below the [[while]]'s above",
                    condition.topic
                ));
            }
            sooner.push(WhileSooner {
                test: crate::test(&one.topic, Some(one.field), None, Some(one.above), None)?,
                topic: one.topic,
                above: one.above_to,
            });
        }
        let drops_kept = condition.drops_kept.unwrap_or(false);
        if drops_kept
            && (condition.topic != PRIVACY_TOPIC
                || condition.lasting.is_some()
                || condition.unknown.is_some()
                || matches!(test, Test::Faces(_) | Test::NoFaces | Test::FacesAtMost(_)))
        {
            return Err(format!(
                "on {}: drops_kept is for {PRIVACY_TOPIC}, a field's test without for or unknown",
                condition.topic
            ));
        }
        conditions.push(Condition {
            topic: condition.topic,
            test,
            for_us: condition.lasting.as_deref().map_or(Ok(0), duration_us)?,
            unknown_holds,
            stale_holds,
            through,
            broken_by,
            sooner,
            drops_kept,
        });
    }
    let quiet = match file.quiet {
        None => None,
        Some(_) if triggers.is_empty() => {
            return Err("quiet hours are for a skill with a trigger".into());
        }
        Some(quiet) => {
            let (from, to) = (minute_of_day(&quiet.from)?, minute_of_day(&quiet.to)?);
            if from == to {
                return Err("quiet: from and to are different times".into());
            }
            Some((from, to))
        }
    };
    // The nudges' limits (#1685): each on what the lamp starts itself, so
    // only in a skill with a trigger, and not with an each trigger, whose
    // items' runs are news, not nudges (chosen).
    let limited = file.most_a_day.is_some()
        || file.active.is_some()
        || file.budget.is_some()
        || file.rest.is_some();
    if limited && (triggers.is_empty() || triggers.iter().any(|trigger| trigger.each.is_some())) {
        return Err(
            "most_a_day, [active], [budget] and [rest] limit what a skill starts itself: in a skill with a trigger, not an each trigger"
                .into(),
        );
    }
    if file
        .most_a_day
        .is_some_and(|most| !(1..=MOST_A_DAY_AT_MOST).contains(&most))
    {
        return Err(format!("most_a_day is 1 to {MOST_A_DAY_AT_MOST}"));
    }
    let active = match file.active {
        None => None,
        Some(active) => {
            let (from, to) = (minute_of_day(&active.from)?, minute_of_day(&active.to)?);
            if from == to {
                return Err("active: from and to are different times".into());
            }
            Some((from, to))
        }
    };
    let budget = match file.budget {
        None => None,
        Some(budget) => {
            if !plain_name(&budget.group) || budget.group.contains('_') {
                return Err(format!(
                    "[budget] group {:?}: lowercase letters, digits and hyphens",
                    budget.group
                ));
            }
            if !(1..=PER_HOUR_AT_MOST).contains(&budget.per_hour) {
                return Err(format!("[budget] per_hour is 1 to {PER_HOUR_AT_MOST}"));
            }
            if budget
                .per_day
                .is_some_and(|most| !(1..=PER_DAY_AT_MOST).contains(&most))
            {
                return Err(format!("[budget] per_day is 1 to {PER_DAY_AT_MOST}"));
            }
            Some(budget)
        }
    };
    let (budget, budget_gap_us, budget_gives_back, budget_per_day, budget_follows_count) =
        match budget {
            None => (None, 0, false, None, false),
            Some(budget) => {
                let gap_us = budget
                    .gap
                    .as_deref()
                    .map(duration_us)
                    .transpose()?
                    .unwrap_or(0);
                if budget.gap.is_some() && !(BUDGET_GAP_LEAST_US..=HOUR_US).contains(&gap_us) {
                    return Err("[budget] gap is 1m to 1h".into());
                }
                (
                    Some((budget.group, budget.per_hour)),
                    gap_us,
                    budget.give_back_unsaid,
                    budget.per_day,
                    budget.follows_count,
                )
            }
        };
    let rest = match file.rest {
        None => None,
        Some(rest) => {
            if !(1..=5).contains(&rest.after_ignored) {
                return Err("[rest] after_ignored is 1 to 5".into());
            }
            let within_us = rest
                .within
                .as_deref()
                .map_or(Ok(NOTICED_WITHIN_US), duration_us)?;
            if !(10_000_000..=300_000_000).contains(&within_us) {
                return Err("[rest] within is 10s to 5m".into());
            }
            Some(Rest {
                after_ignored: rest.after_ignored,
                within_us,
            })
        }
    };
    // What a person stops is what the lamp starts itself, so only in a
    // skill with a trigger, and not with an each trigger, whose items' runs
    // are news they asked for (chosen, as `[quiet]` is not with one).
    let stop = match file.stop {
        None => None,
        Some(_) if triggers.is_empty() || triggers.iter().any(|trigger| trigger.each.is_some()) => {
            return Err(
                "[stop] stops what a skill starts itself: in a skill with a trigger, not an each trigger"
                    .into(),
            );
        }
        Some(stop) => {
            if !function_name(&stop.tool) {
                return Err(format!(
                    "[stop] tool {:?}: a lowercase letter, then at most 47 lowercase letters, digits and _",
                    stop.tool
                ));
            }
            if file.tool.as_deref() == Some(stop.tool.as_str()) {
                return Err("[stop] tool is a function of its own, not the skill's tool".into());
            }
            if stop.about.trim().is_empty()
                || stop.about.len() > STOP_ABOUT_MOST_BYTES
                || stop.about.chars().any(char::is_control)
            {
                return Err(format!(
                    "[stop] about is 1 to {STOP_ABOUT_MOST_BYTES} bytes, with no control characters: when the model calls it"
                ));
            }
            if let Some(kind) = &stop.kind
                && !stop_kind_word(kind)
            {
                return Err(format!(
                    "[stop] kind {kind:?}: 1 to {STOP_KIND_MOST_BYTES} lowercase letters, digits and hyphens, beginning with a letter"
                ));
            }
            let done = match stop.done {
                None => None,
                Some(done) => {
                    let named = done.how.len() <= 32
                        && done.how.starts_with(|c: char| c.is_ascii_lowercase())
                        && done
                            .how
                            .chars()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
                    if !named || STOP_WAYS.contains(&done.how.as_str()) {
                        return Err(format!(
                            "[stop.done] how {:?}: a lowercase letter, then at most 31 lowercase letters, digits and _, none of snooze, off or on",
                            done.how
                        ));
                    }
                    let for_us = duration_us(&done.rest)?;
                    if !(60_000_000..=STOP_DONE_MOST_US).contains(&for_us) {
                        return Err("[stop.done] for is 1m to 6h".into());
                    }
                    if done.about.trim().is_empty()
                        || done.about.len() > STOP_DONE_ABOUT_MOST_BYTES
                        || done.about.chars().any(char::is_control)
                    {
                        return Err(format!(
                            "[stop.done] about is 1 to {STOP_DONE_ABOUT_MOST_BYTES} bytes, with no control characters"
                        ));
                    }
                    Some(StopDone {
                        how: done.how,
                        for_us,
                        about: done.about,
                    })
                }
            };
            let apart_us = match &stop.apart {
                None => 0,
                Some(apart) => {
                    if stop.group.is_none() {
                        return Err("[stop] apart goes with [stop] group".into());
                    }
                    let apart_us = duration_us(apart)?;
                    if !(1_000_000..=HOUR_US).contains(&apart_us) {
                        return Err("[stop] apart is 1s to 1h".into());
                    }
                    apart_us
                }
            };
            if stop.per_day.is_some() && apart_us == 0 {
                return Err("[stop] per_day goes with [stop] apart".into());
            }
            if let Some(group) = &stop.group {
                if budget.is_some() {
                    return Err(
                        "[stop] group is for a skill in no [budget] group: its group shares it already"
                            .into(),
                    );
                }
                if !plain_name(group) || group.contains('_') {
                    return Err(format!(
                        "[stop] group {group:?}: lowercase letters, digits and hyphens"
                    ));
                }
            }
            Some(Stop {
                tool: stop.tool,
                about: stop.about,
                when: checked_when(stop.when, "[stop]"),
                done,
                group: stop.group,
                apart_us,
                apart_per_day: stop.per_day,
                kind: stop.kind,
            })
        }
    };
    // `[apart]` (#9053): a skill outside a `[stop] group` joins its gap.
    let (apart, apart_per_day) = match file.apart {
        None => (
            stop.as_ref()
                .filter(|stop| stop.apart_us > 0)
                .and_then(|stop| stop.group.clone().map(|group| (group, stop.apart_us))),
            stop.as_ref().and_then(|stop| stop.apart_per_day),
        ),
        Some(apart) => {
            if budget.is_some() {
                return Err("[apart] is for a skill in no [budget] group".into());
            }
            if stop.as_ref().is_some_and(|stop| stop.apart_us > 0) {
                return Err("[apart] or [stop] apart, not both".into());
            }
            if !plain_name(&apart.group) || apart.group.contains('_') {
                return Err(format!(
                    "[apart] group {:?}: lowercase letters, digits and hyphens",
                    apart.group
                ));
            }
            let apart_us = duration_us(&apart.apart)?;
            if !(1_000_000..=HOUR_US).contains(&apart_us) {
                return Err("[apart] for is 1s to 1h".into());
            }
            (Some((apart.group, apart_us)), apart.per_day)
        }
    };
    if apart_per_day.is_some_and(|most| !(1..=PER_DAY_AT_MOST).contains(&most)) {
        return Err(format!(
            "an apart group's per_day is 1 to {PER_DAY_AT_MOST}"
        ));
    }
    let names: Vec<&String> = triggers
        .iter()
        .filter_map(|trigger| trigger.name.as_ref())
        .collect();
    if (1..names.len()).any(|at| names[..at].contains(&names[at])) {
        return Err("two triggers have one name".into());
    }
    for trigger in &triggers {
        if let Some((other, _)) = &trigger.follows
            && (!names.contains(&other) || trigger.name.as_ref() == Some(other))
        {
            return Err(format!(
                "follows.trigger {other:?} names none of the skill's other triggers"
            ));
        }
    }
    // The group it stands in for is its own (#5620, the PM's call (a)).
    if budget.is_none() && triggers.iter().any(|trigger| trigger.stands_in_for_group) {
        return Err("stands_in_for_group needs the skill's own [budget] group".into());
    }
    // Before the trigger it stands in for, so at one message it is judged
    // first, and on the same topic, so they hold at one message.
    for (at, trigger) in triggers.iter().enumerate() {
        if let Some(other) = &trigger.instead_of
            && !triggers[at + 1..]
                .iter()
                .any(|later| later.name.as_ref() == Some(other) && later.topic == trigger.topic)
        {
            return Err(format!(
                "instead_of {other:?} names none of the skill's later triggers on {}",
                trigger.topic
            ));
        }
    }
    let any_on = file.steps.iter().any(|step| step.on.is_some());
    // A tool alone starts it: a person asked, so what it does may be kept
    // or played as they asked, never on its own (#1679).
    let asked_alone = file.tool.is_some() && triggers.is_empty();
    let mut steps = Vec::new();
    // The runs each step is for, beside it: one for each step made.
    let mut ons: Vec<Option<Only>> = Vec::new();
    let mut said = false;
    let mut after_say = false;
    // A read of a linked service (#5288) is its skill's whole run: its one
    // step, alone in it, started by a trigger and never by the model, and
    // said by this program behind its gate ([`service_read`]).
    let writes = file.steps.iter().any(|step| step.write.is_some());
    if writes && !service_write::on() {
        return Err(service_write::OFF.into());
    }
    if writes || file.steps.iter().any(|step| step.read.is_some()) {
        let alone = |step: &StepFile| {
            (step.read.is_none() || step.write.is_none())
                && step.body.is_none()
                && step.light.is_none()
                && step.say.is_none()
                && step.sound.is_none()
                && step.cue.is_none()
                && step.rest.is_none()
                && step.requested_audio.is_none()
                && step.look.is_none()
                && step.show.is_none()
                && step.stand.is_none()
                && step.propose.is_none()
                && step.remind.is_none()
                && step.task.is_none()
                && step.run.is_none()
                && step.on.is_none()
                && step.after.is_none()
                && step.if_choice.is_none()
        };
        if !matches!(file.steps.as_slice(), [step] if alone(step))
            || file.tool.is_some()
            || (triggers.is_empty() && !by_words)
            || triggers.iter().any(|trigger| trigger.each.is_some())
        {
            return Err(format!(
                "{} is its skill's only step, alone in it, in a skill a trigger starts (no each) and with no tool",
                if writes { "write" } else { "read" }
            ));
        }
    }
    // A task handed to the lamp's agent (#6305): one a skill, its grants
    // beside it and nowhere else, in an installable skill only.
    // A `run` step (#8158) is a task too: one a skill, its grants beside it.
    let tasks = file
        .steps
        .iter()
        .filter(|step| step.task.is_some() || step.run.is_some())
        .count();
    if tasks > 1 {
        return Err("do.task: a skill hands over one task, so it has one do.task step".into());
    }
    if tasks == 1 && kind != SkillKind::Installable {
        return Err(format!(
            "do.task: only an installable skill hands a task over, never kind = \"{}\"",
            kind.name()
        ));
    }
    let grants = match (tasks, file.grants.take()) {
        (0, Some(_)) => {
            return Err("grants: what a do.task's script may reach, only beside one".into());
        }
        (_, grants) => task::grants_of(&grants.unwrap_or_default())?,
    };
    if let Some(secrets) = file.secrets.take() {
        if tasks == 0 {
            return Err("secrets: what a do.task's run needs, only beside one".into());
        }
        let mut seen = std::collections::BTreeSet::new();
        if secrets.len() > pai_services::skill_secrets::MOST_NAMES
            || !secrets.iter().all(|name| {
                pai_services::skill_secrets::name_ok(name) && seen.insert(name.as_str())
            })
        {
            return Err(format!(
                "secrets: at most {} variables' names (A-Z, 0-9 and _, 3 to 64, not the run's own), once each",
                pai_services::skill_secrets::MOST_NAMES
            ));
        }
    }
    for step in file.steps {
        if let Some(read) = step.read {
            steps.push(Step::Call(Call::ServiceRead(Box::new(read.step(quiet)?))));
            ons.resize(steps.len(), None);
            continue;
        }
        if let Some(run) = &step.run {
            if step.task.is_some()
                || step.body.is_some()
                || step.light.is_some()
                || step.say.is_some()
                || step.sound.is_some()
                || step.cue.is_some()
                || step.rest.is_some()
                || step.requested_audio.is_some()
                || step.look.is_some()
                || step.show.is_some()
                || step.stand.is_some()
                || step.propose.is_some()
                || step.remind.is_some()
                || step.write.is_some()
                || step.on.is_some()
                || step.after.is_some()
                || step.if_choice.is_some()
            {
                return Err(
                    "do.run is alone in its [[do]] table: the light, a cue or a say are steps of their own"
                        .into(),
                );
            }
            steps.push(Step::Call(Call::Task(Box::new(task::TaskStep::run_step(
                dir, run, quiet,
            )?))));
            ons.resize(steps.len(), None);
            continue;
        }
        if let Some(task) = step.task {
            if step.body.is_some()
                || step.light.is_some()
                || step.say.is_some()
                || step.sound.is_some()
                || step.cue.is_some()
                || step.rest.is_some()
                || step.requested_audio.is_some()
                || step.look.is_some()
                || step.show.is_some()
                || step.stand.is_some()
                || step.propose.is_some()
                || step.remind.is_some()
                || step.write.is_some()
                || step.on.is_some()
                || step.after.is_some()
                || step.if_choice.is_some()
            {
                return Err(
                    "do.task is alone in its [[do]] table: the light, a cue or a say are steps of their own"
                        .into(),
                );
            }
            if let Some(on) = &step.on
                && !names.contains(&on)
            {
                return Err(format!("on = {on:?} names none of the skill's triggers"));
            }
            steps.push(Step::Call(Call::Task(Box::new(task.step(dir, quiet)?))));
            ons.resize(steps.len() - 1, None);
            ons.push(step.on.clone().map(Only::Trigger));
            continue;
        }
        if let Some(write) = step.write {
            steps.push(Step::Call(Call::ServiceWrite(Box::new(write.step()?))));
            ons.resize(steps.len(), None);
            continue;
        }
        if step.body.is_none()
            && step.light.is_none()
            && step.say.is_none()
            && step.sound.is_none()
            && step.cue.is_none()
            && step.rest.is_none()
            && step.requested_audio.is_none()
            && step.look.is_none()
            && step.show.is_none()
            && step.stand.is_none()
            && step.propose.is_none()
            && step.remind.is_none()
        {
            return Err(
                "a [[do]] step names body, light, say, sound, cue, rest, requested_audio, look, show, stand, propose, remind, read or task"
                    .into(),
            );
        }
        if let Some(on) = &step.on
            && !names.contains(&on)
        {
            return Err(format!("on = {on:?} names none of the skill's triggers"));
        }
        // Steps for one trigger and steps after the say are not put together
        // until a skill needs both (chosen).
        if any_on && step.after.is_some() {
            return Err("after = \"say\" in a skill whose steps name their trigger".into());
        }
        let on = match (step.on.clone(), &step.if_choice) {
            (Some(_), Some(_)) => {
                return Err(
                    "a step names its trigger (on) or its choice (if_choice), not both".into(),
                );
            }
            (Some(on), None) => Some(Only::Trigger(on)),
            (None, Some(values)) => {
                let Some(choice) = &file.choice else {
                    return Err("if_choice needs a [choice]".into());
                };
                if values.is_empty()
                    || values.iter().any(|value| !choice.one_of.contains(value))
                    || (1..values.len()).any(|at| values[..at].contains(&values[at]))
                {
                    return Err(format!(
                        "if_choice lists values of the choice, each once: {:?}",
                        choice.one_of
                    ));
                }
                // One note to the model a call: what it says is the same for
                // every choice.
                if step.say.is_some()
                    || step.sound.is_some()
                    || step.cue.is_some()
                    || step.rest.is_some()
                    || step.requested_audio.is_some()
                    || step.look.is_some()
                    || step.remind.is_some()
                {
                    return Err(
                        "a step for some choices only makes body, light, show or stand".into(),
                    );
                }
                Some(Only::Choice(values.clone()))
            }
            (None, None) => None,
        };
        match step.after.as_deref() {
            None => {}
            Some("say") if after_say => {}
            // The skill's say in an earlier step, or the model's line.
            Some("say") if (said || file.tool.is_some()) && step.say.is_none() => {
                after_say = true;
                steps.push(Step::Call(Call::AfterSay));
                // The wait for the say is every run's, whatever this step's
                // own choice: the steps after it wait in each (#1679).
                ons.push(None);
            }
            Some("say") => {
                return Err(
                    "after = \"say\" follows a say: one in an earlier step, or the model's line \
                     in a skill with a tool"
                        .into(),
                );
            }
            Some(other) => return Err(format!("after = {other:?}: only \"say\"")),
        }
        if after_say && step.say.is_some() {
            return Err("a say after the say ends".into());
        }
        match step.look {
            None => {}
            Some(true) if file.tool.is_some() && triggers.is_empty() => {
                steps.push(Step::Call(Call::Look))
            }
            Some(_) => {
                return Err(
                    "look = true, in a skill started by its tool alone: the model takes the look"
                        .into(),
                );
            }
        }
        if let Some(body) = step.body {
            if let Some(prepare) = body.prepare_unplug {
                if !prepare || file.tool.is_none() || !triggers.is_empty() {
                    return Err("prepare_unplug = true needs a tool and no trigger".into());
                }
                if !file.permissions.grants("prepare_unplug") {
                    return Err(
                        "prepare_unplug belongs only to a core skill granted core = [\"prepare_unplug\"] in [permissions]".into(),
                    );
                }
                steps.push(Step::Call(Call::PrepareUnplug));
            }
            match body.look_at.as_deref() {
                None => {}
                Some("face") => steps.push(Step::Call(Call::Gaze { face: None })),
                Some(other) => return Err(format!("look_at = {other:?}: only \"face\"")),
            }
            let again = match (&body.again_if, &file.flag) {
                (None, _) => false,
                (Some(name), Some(flag)) if *name == flag.name && body.gesture.is_some() => true,
                (Some(name), _) => {
                    return Err(format!(
                        "again_if = {name:?} names the skill's flag, beside a gesture"
                    ));
                }
            };
            if let Some(gesture) = body.gesture {
                let by = match gesture {
                    GestureFile::One(name) => vec![(String::new(), vec![name])],
                    GestureFile::ByChoice(by) => {
                        let Some(choice) = &file.choice else {
                            return Err("a gesture by choice needs a [choice]".into());
                        };
                        let mut values = choice.one_of.clone();
                        values.sort();
                        if by.keys().cloned().collect::<Vec<_>>() != values
                            || by.values().any(Vec::is_empty)
                        {
                            return Err(format!(
                                "a gesture by choice lists clips for each of {:?}, and only those",
                                choice.one_of
                            ));
                        }
                        by.into_iter().collect()
                    }
                };
                for name in by.iter().flat_map(|(_, names)| names) {
                    if !gesture_known(name) {
                        return Err(format!(
                            "gesture {name:?} is not one of the body's clips (pai_body::clips::ALL)"
                        ));
                    }
                }
                steps.push(Step::Gesture { by, again });
            }
            if let Some(clip) = body.clip {
                steps.push(Step::Call(Call::Move(move_file(dir, &clip)?)));
            }
            match (body.mood, body.lasting) {
                (None, None) if body.toward.is_some() => {
                    return Err(
                        "toward turns the reading pose: it goes with mood = \"reading\"".into(),
                    );
                }
                (None, None) => {}
                (Some(mood), Some(lasting)) => {
                    if !MOODS.contains(&mood.as_str()) {
                        return Err(format!("mood {mood:?} is not one of {MOODS:?}"));
                    }
                    let lasting_us = duration_us(&lasting)?;
                    if lasting_us == 0 || lasting_us > MOOD_AT_MOST_US {
                        return Err("a mood's for is more than 0 and at most 2m".into());
                    }
                    if body
                        .toward
                        .is_some_and(|toward| !toward.is_finite() || toward.abs() > 1.0)
                    {
                        return Err("toward is a place across the picture, -1 to 1".into());
                    }
                    steps.push(Step::Call(Call::Mood {
                        mood,
                        lasting_us,
                        toward: body.toward,
                        // A search's poses end when someone speaks (#1685).
                        until_spoken: file.search.is_some(),
                    }));
                }
                _ => return Err("a body mood goes with its for, and a for with a mood".into()),
            }
        }
        if let Some(light) = step.light {
            let with_tool = file.tool.is_some();
            let (file, place) = match light {
                LightStep::Named(light) => {
                    if !plain_name(&light) {
                        return Err(format!("light {light:?} is not a file name in lights/"));
                    }
                    let place = format!("lights/{light}.toml");
                    let file: LightFile = toml::from_str(&read(&place)?)
                        .map_err(|error| format!("{place}: {error}"))?;
                    (file, place)
                }
                LightStep::Inline(file) => (file, "a light step".into()),
            };
            let call = light_call(file).map_err(|why| format!("{place}: {why}"))?;
            // Made against the light shown as an automatic run begins.
            if matches!(call, Call::Relative { .. }) && with_tool {
                return Err(format!(
                    "{place}: relative is only for a skill its triggers start, without a tool"
                ));
            }
            if matches!(call, Call::Light { keep: true, .. }) && !asked_alone {
                return Err(format!(
                    "{place}: keep = true only in a skill started by its tool alone: only a light a person asked for is theirs to keep"
                ));
            }
            steps.push(Step::Call(call));
        }
        if let Some(share) = step.stand {
            let least = i64::from(pai_msgs::StandAsked::LEAST);
            let most = i64::from(pai_msgs::StandAsked::MOST);
            if !(least..=most).contains(&share) {
                return Err(format!(
                    "stand = {share}: a percent of the lamp's own stand, {least} to {most}"
                ));
            }
            // Kept until the next ask or power-up: only a person asks it.
            if !asked_alone {
                return Err(
                    "stand only in a skill started by its tool alone: a stand is kept, so only a person asks it"
                        .into(),
                );
            }
            steps.push(Step::Call(Call::Stand(share as u8)));
        }
        if let Some(show) = step.show {
            // A made skill started by its own words alone
            // (`PAI_MADE_SKILL_ASKS`, [`started_by_words`], no trigger) is
            // asked by a person too, so it may play a show (#7245).
            if !(asked_alone || (by_words && triggers.is_empty())) {
                return Err(
                    "show only in a skill started by its tool or its own words alone: a light show is played only when a person asks"
                        .into(),
                );
            }
            if !plain_name(&show) {
                return Err(format!("show {show:?} is not a file name in shows/"));
            }
            let place = format!("shows/{show}.toml");
            let file: ShowFile =
                toml::from_str(&read(&place)?).map_err(|error| format!("{place}: {error}"))?;
            let frames = show_frames(file).map_err(|why| format!("{place}: {why}"))?;
            steps.push(Step::Call(Call::Show { name: show, frames }));
        }
        if let Some(say) = step.say {
            let step = say_step(say)?;
            let call = match &step {
                Step::Lines(lines) => Call::Words(lines[0].clone()),
                Step::Call(call) => call.clone(),
                Step::Gesture { .. } => unreachable!("a say is never a gesture"),
            };
            if matches!(call, Call::SayFrom(Source::Onboarding, _)) {
                let canonical = file.permissions.grants("onboarding")
                    && conditions.is_empty()
                    && triggers.len() == 1
                    && triggers[0].test == Test::Equals("ready".into(), json!(true))
                    && triggers[0].topic == pai_msgs::OnboardingPending::TOPIC
                    && triggers[0]
                        .each
                        .as_ref()
                        .is_some_and(|(list, key)| list == "invitations" && key == "invitation");
                if !canonical {
                    return Err("say.from onboarding belongs only to a core onboarding skill, granted core = [\"onboarding\"] in [permissions], on its invitation trigger".into());
                }
            }
            // A tool's run tells the model what to say, and what the voice
            // keeps is not the model's to say (Fourth on #1033).
            if matches!(call, Call::SayFrom(..)) && file.tool.is_some() {
                return Err(
                    "say.from, in a skill with a tool: what the voice keeps is said when a trigger starts the skill, never from the model's call"
                        .into(),
                );
            }
            // A tool's say is the note for the model's own answer, said in
            // its turn: there is no say of the skill's to word or rank.
            if matches!(call, Call::Words(_)) && file.tool.is_some() {
                return Err(
                    "say as a table of text or note, in a skill with a tool: the model answers the call in its own turn, so its say is a note"
                        .into(),
                );
            }
            said = true;
            steps.push(step);
        }
        if let Some(name) = step.sound {
            // A tool is called while the voice answers: a sound would always
            // be refused as the lamp speaking.
            if file.tool.is_some() {
                return Err(
                    "sound, in a skill with a tool: the voice is answering the call, so the lamp is speaking"
                        .into(),
                );
            }
            if !plain_name(&name) {
                return Err(format!("sound {name:?} is not a file name in sounds/"));
            }
            let place = format!("sounds/{name}.wav");
            let path = std::path::absolute(dir.join(&place))
                .map_err(|error| format!("{place}: {error}"))?;
            check_sound(&path).map_err(|why| format!("{place}: {why}"))?;
            steps.push(Step::Call(Call::Sound { name, path }));
        }
        if let Some(cue) = step.cue {
            if cue != "hum" || file.tool.is_some() {
                return Err("cue is hum, only in a skill without a tool".into());
            }
            steps.push(Step::Call(Call::Cue));
        }
        if let Some(rest) = step.rest {
            if file.tool.is_some() || triggers.iter().any(|trigger| trigger.each.is_some()) {
                return Err("rest is only for automatic, non-item triggers".into());
            }
            steps.push(Step::Call(Call::Rest(rest.checked()?)));
        }
        if let Some(propose) = step.propose {
            if kind != SkillKind::Addon {
                return Err("propose is an add-on's step: kind = \"addon\"".into());
            }
            let version = file.version.clone().unwrap_or_default();
            steps.push(Step::Call(Call::Propose(Box::new(proposal(
                propose, &name, &version,
            )?))));
        }
        if let Some(relative) = step.requested_audio {
            let asset = requested_audio::Asset::load(dir, &relative)?;
            if !asset.matches_definition(description_text, manifest_text) {
                return Err("requested audio definition changed while loading".into());
            }
            steps.push(Step::Call(Call::RequestedAudio(asset)));
        }
        if let Some(remind) = step.remind {
            // A person who asks for a reminder asks the voice, which sets it
            // and says its time back: a skill's is set by its trigger.
            if file.tool.is_some() {
                return Err(
                    "remind, in a skill with a tool: a person asks the voice for a reminder, which sets it and says its time back; a skill's remind is set when its trigger starts it"
                        .into(),
                );
            }
            steps.push(Step::Call(Call::Remind(remind.step()?)));
        }
        ons.resize(steps.len(), on);
    }
    let steps: Vec<(Option<Only>, Step)> = ons.into_iter().zip(steps).collect();
    // A kept light is the person's: a light given back, a dim, an out or a
    // show in the same skill would give back the light from before the run
    // over it at the run's end (the review on #1730).
    let kept = steps
        .iter()
        .any(|(_, step)| matches!(step, Step::Call(Call::Light { keep: true, .. })));
    if kept
        && steps.iter().any(|(_, step)| {
            matches!(
                step,
                Step::Call(
                    Call::Light { keep: false, .. }
                        | Call::Dim { .. }
                        | Call::Out { .. }
                        | Call::Show { .. }
                )
            )
        })
    {
        return Err(
            "keep = true goes with no light given back, dim, out or show in the same skill: its run would give back the light from before it over the one kept"
                .into(),
        );
    }
    if steps
        .iter()
        .any(|(_, step)| *step == Step::Call(Call::PrepareUnplug))
        && (steps.len() != 1 || file.choice.is_some() || file.flag.is_some())
    {
        return Err("prepare_unplug is the skill's only step, without choice or flag".into());
    }
    // One say or sound a run: for each trigger, its own steps and those for
    // all. A step for some choices makes none.
    let says = |name: Option<&String>| {
        steps
            .iter()
            .filter(|(on, step)| {
                matches!(
                    step,
                    Step::Call(
                        Call::Say(_)
                            | Call::Words(_)
                            | Call::SayFrom(..)
                            | Call::Sound { .. }
                            | Call::Cue
                    ) | Step::Lines(_)
                ) && match on {
                    None => true,
                    Some(Only::Trigger(on)) => Some(on) == name,
                    Some(Only::Choice(_)) => false,
                }
            })
            .count()
    };
    if says(None) > 1 || names.iter().any(|name| says(Some(name)) > 1) {
        return Err(
            "one say or sound a skill (or one for each trigger its steps name): its other steps are made, \
             in their order, when the voice begins it"
                .into(),
        );
    }
    // A tool's run has no trigger to end it: what it held would be held for
    // good.
    if (triggers.is_empty() || file.tool.is_some())
        && steps
            .iter()
            .any(|(_, step)| matches!(step, Step::Call(call) if call.held_until_ends()))
    {
        return Err(
            "until = \"ends\" is the end of a trigger: in a skill with one and no tool".into(),
        );
    }
    // An item's run has no quiet hours and no end of its own: quiet would be
    // passed over, and a dim held until it ends would hold the skill busy
    // (the reviewer on #1042, chosen until a skill needs them).
    if triggers.iter().any(|trigger| trigger.each.is_some()) {
        if quiet.is_some() {
            return Err("[quiet] in a skill with an each trigger: an item's run has none".into());
        }
        if steps
            .iter()
            .any(|(_, step)| matches!(step, Step::Call(call) if call.held_until_ends()))
        {
            return Err(
                "until = \"ends\" in a skill with an each trigger: an item's run has no end".into(),
            );
        }
    }
    if file.limits.is_some() {
        limits::source(&name)?;
        if let Some(why) = file.permissions.refuses_output_limits() {
            return Err(format!("not permitted: {why}"));
        }
    }
    if let Some(version) = &file.version
        && !version_ok(version)
    {
        return Err(format!(
            "version = {version:?}: MAJOR.MINOR.PATCH, three whole numbers (\"1.0.0\")"
        ));
    }
    file.permissions.check()?;
    // A search is a person's ask (#1685): a tool alone starts it, each call
    // is a look, and its first is at the choice's default (the desk).
    let search = match file.search {
        None => None,
        Some(search) => {
            if !asked_alone
                || !steps
                    .iter()
                    .any(|(_, step)| *step == Step::Call(Call::Look))
            {
                return Err(
                    "[search] is a tool's looks: in a skill started by its tool alone, with look = true"
                        .into(),
                );
            }
            if file
                .choice
                .as_ref()
                .is_none_or(|choice| choice.default.is_none())
            {
                return Err(
                    "[search] begins at its choice's default: a [choice] with a default".into(),
                );
            }
            if !(1..=SEARCH_LOOKS_AT_MOST).contains(&search.looks) {
                return Err(format!(
                    "[search] looks is 1 to {SEARCH_LOOKS_AT_MOST}: a few places, then it lets it go"
                ));
            }
            if search.give_up.trim().is_empty() || search.give_up.len() > 256 {
                return Err(
                    "[search] give_up is what the model is told, in at most 256 bytes".into(),
                );
            }
            if let Some(found) = &search.found {
                if found.trim().is_empty() || found.len() > 256 {
                    return Err(
                        "[search] found is what the model is told, in at most 256 bytes".into(),
                    );
                }
                if file
                    .choice
                    .as_ref()
                    .is_none_or(|choice| !choice.one_of.iter().any(|one| one == FOUND))
                {
                    return Err(format!(
                        "[search] found is called with the choice {FOUND:?}: one_of names it"
                    ));
                }
            }
            if let Some(note) = &search.note
                && (note.trim().is_empty() || note.len() > 256)
            {
                return Err("[search] note is what the model is told, in at most 256 bytes".into());
            }
            if !search.walk.is_empty() && search.note.is_none() {
                return Err("[search] walk goes on after its note: a note with it".into());
            }
            let places = file
                .choice
                .as_ref()
                .map(|choice| choice.one_of.as_slice())
                .unwrap_or_default();
            let is_place = |place: &String| place != FOUND && places.contains(place);
            for (at, place) in search.walk.iter().enumerate() {
                if !is_place(place) || search.walk[..at].contains(place) {
                    return Err(format!(
                        "[search] walk names each place once, from its choice's one_of: {place:?}"
                    ));
                }
            }
            for (place, words) in &search.looked {
                if !is_place(place) || words.trim().is_empty() || words.len() > LOOKED_AT_MOST {
                    return Err(format!(
                        "[search] looked says a place of its choice's one_of in at most {LOOKED_AT_MOST} bytes: {place:?}"
                    ));
                }
            }
            let default = file
                .choice
                .as_ref()
                .and_then(|choice| choice.default.as_ref());
            if !search.walk.is_empty()
                && let Some(place) = search
                    .walk
                    .iter()
                    .chain(default)
                    .find(|place| !search.looked.contains_key(*place))
            {
                return Err(format!(
                    "[search] looked says each place of its walk and its default: {place:?}"
                ));
            }
            Some(Search {
                looks: search.looks,
                give_up: search.give_up,
                found: search.found,
                note: search.note,
                walk: search.walk,
                looked: search.looked,
            })
        }
    };
    // Who was at the lamp (#1685): a person asks, so a tool alone starts
    // it, and it reads `room/presence` alone, which carries times only.
    let history = match file.history {
        None => None,
        Some(history) => {
            if file.tool.is_none() || !triggers.is_empty() {
                return Err(
                    "[history] is told to a tool's call: in a skill started by its tool alone"
                        .into(),
                );
            }
            if history.topic != RoomPresence::TOPIC {
                return Err(format!(
                    "[history] topic is {}: who was at the lamp, times only",
                    RoomPresence::TOPIC
                ));
            }
            let within_us = duration_us(&history.within)?;
            if !(60_000_000..=visits::KEPT_US).contains(&within_us) {
                return Err("[history] within is 1m to 24h: what the lamp keeps".into());
            }
            Some(visits::History {
                within_us,
                built_in_words: history.words.is_none(),
                words: history
                    .words
                    .map_or_else(|| Ok(visits::Words::built_in()), visits::Words::checked)?,
            })
        }
    };
    // Product knowledge (#5790, the core FAQ): a person asks, so a tool
    // alone starts it; its choice names the section told, with a default
    // for a call that names none; its one say is the note the section
    // follows, the same for every call.
    let knowledge = match &file.knowledge {
        None => None,
        Some(name) => {
            if file.tool.is_none() || !triggers.is_empty() {
                return Err(
                    "knowledge is told to a tool's call: in a skill started by its tool alone"
                        .into(),
                );
            }
            let Some(choice) = file
                .choice
                .as_ref()
                .filter(|choice| choice.default.is_some())
            else {
                return Err(
                    "knowledge goes with a [choice] with a default: its words name the sections"
                        .into(),
                );
            };
            // A tool's say is a note (a say table is refused with a tool).
            let notes: Vec<(bool, &str)> = steps
                .iter()
                .filter_map(|(only, step)| match step {
                    Step::Call(Call::Say(note)) => Some((only.is_none(), note.as_str())),
                    _ => None,
                })
                .collect();
            let [(true, note)] = notes.as_slice() else {
                return Err("knowledge goes with one say, a note, in every call".into());
            };
            // Nothing in it is anyone's, and the answer is bounded here,
            // at load, whole: a `[history]` record told beside it is about
            // people and grows with the visits, so the two together could
            // pass what the link carries (Reviewer-three on #5822).
            if history.is_some() {
                return Err(
                    "knowledge is the same words for everyone: not with [history], which is told who was here"
                        .into(),
                );
            }
            let looks = steps
                .iter()
                .any(|(_, step)| *step == Step::Call(Call::Look));
            let loaded = knowledge::read(dir, name, &choice.one_of)?;
            if let Some(why) = loaded.too_long(note, looks) {
                return Err(why);
            }
            Some(loaded)
        }
    };
    // The words the voice says for a `say = { from = ... }` are the skill
    // whose say it is (#940): checked here as the voice checks them, and
    // only in a skill with that say.
    let says_from = |source: Source| {
        steps
            .iter()
            .any(|(_, step)| matches!(step, Step::Call(Call::SayFrom(from, _)) if *from == source))
    };
    if let Some(news) = file.news {
        if !says_from(Source::Tasks) {
            return Err(
                "[news] is the words of a say = { from = \"tasks\" }: only with one".into(),
            );
        }
        news.words.checked()?;
    }
    if let Some(reminder) = file.reminder {
        if !says_from(Source::Schedule) {
            return Err(
                "[reminder] is the words of a say = { from = \"schedule\" }: only with one".into(),
            );
        }
        reminder.words.checked()?;
    }
    match (file.onboarding, file.permissions.grants("onboarding")) {
        (Some(definition), true) => {
            if manifest_text.len() as u64 > pai_voice::onboarding::skill::MOST_MANIFEST_BYTES {
                return Err("onboarding skill manifest exceeds 65536 bytes".into());
            }
            definition.checked()?;
        }
        (None, true) => return Err("a core onboarding skill requires [onboarding] data".into()),
        (Some(_), false) => {
            return Err("[onboarding] data belongs only to a core onboarding skill".into());
        }
        (None, false) => {}
    }
    // The words are the grant's: a skill granted it says them all, and no
    // other skill has them (#940).
    let unplug = match (file.unplug, file.permissions.grants("prepare_unplug")) {
        (Some(lines), true) => Some(lines.checked()?),
        (Some(_), false) => {
            return Err(
                "[unplug] is what a skill granted core = [\"prepare_unplug\"] says: only with that grant"
                    .into(),
            );
        }
        // A file from before `[unplug]` says the built-in words, for this
        // release only ([`UnplugLines::built_in`], [`unplug_words`]).
        (None, _) => None,
    };
    // The night's sleep is its rest alone: nothing a person sees or hears
    // comes from it beyond what Expression's sleep does (#940).
    if file.permissions.grants("sleep")
        && (file.tool.is_some()
            || steps
                .iter()
                .any(|(_, step)| !matches!(step, Step::Call(Call::Rest(_)))))
    {
        return Err("a skill granted core = [\"sleep\"] has only rest steps and no tool".into());
    }
    let mut skill = Skill {
        name,
        description,
        when: None,
        pushed_by: None,
        enabled: file.enabled,
        limits: file.limits.map(routine::LimitsFile::checked).transpose()?,
        needs: file.needs,
        kind,
        version: file.version,
        permissions: file.permissions,
        triggers,
        conditions,
        policy,
        tool: file.tool,
        asks: file.asks,
        choice: file.choice,
        flag: file.flag,
        again,
        still,
        search,
        history,
        knowledge,
        quiet,
        most_a_day: file.most_a_day,
        active,
        budget,
        budget_gap_us,
        budget_gives_back,
        budget_per_day,
        budget_follows_count,
        rest,
        stop,
        apart,
        apart_per_day,
        steps,
        watch,
        unplug,
        grants,
        manners_shed: Vec::new(),
        made_here,
    };
    // A watch shows a faint mark while it is on, texts the person, and
    // tells a known face from one it does not know: each needs its key.
    if let Some(watch) = &skill.watch {
        for (given, why) in [
            (
                skill.permissions.light,
                "a watch shows its mark while on, which needs light = true",
            ),
            (
                skill.permissions.messages,
                "a watch texts the person, which needs messages = true",
            ),
            (
                skill.permissions.known_faces,
                "a watch tells a known face from one it does not know, which needs known_faces = true",
            ),
        ] {
            if !given {
                return Err(format!("not permitted: {why} in [permissions]"));
            }
        }
        if let Some(why) = skill.permissions.refuses(&watch.mark) {
            return Err(format!("not permitted: {why}"));
        }
    }
    // Least privilege: every read and every step within what it declares,
    // or it is not loaded, and the journal says what it lacks.
    for (topic, by) in skill.reads() {
        if let Some(why) = skill.permissions.refuses_reading(&topic) {
            return Err(format!("not permitted: {by} reads {topic}, and {why}"));
        }
        if skill.kind == SkillKind::Addon && !pai_msgs::ADDON_TOPICS.contains(&topic.as_str()) {
            return Err(format!(
                "not permitted: {by} reads {topic}, and an add-on reads only {:?}",
                pai_msgs::ADDON_TOPICS
            ));
        }
    }
    // A hello's one question goes with the voice's `who` (#5207).
    if !skill.permissions.who
        && skill.steps.iter().any(|(_, step)| match step {
            Step::Call(Call::Words(words)) => words.question,
            Step::Lines(lines) => lines.iter().any(|words| words.question),
            _ => false,
        })
    {
        return Err(
            "not permitted: say.question is a hello's one question, only in a skill given who = true"
                .into(),
        );
    }
    // A note's number is a number (#6543): every trigger that can run the
    // note tests its field as a number, so no word or label of a topic is
    // ever said through it, whichever trigger fired. An `each` trigger's
    // field is an item's, not the message's, and a choice's run or a tool's
    // has no reading of its own: none gives one. A note whose field no such
    // trigger gives is said as written, braces and all, as before slots: a
    // skill already on a lamp loads, and a new one is refused it
    // ([`Skill::made_refuses`]).
    let triggers = &skill.triggers;
    for (on, step) in &mut skill.steps {
        let lines: &mut [Words] = match step {
            Step::Call(Call::Words(words)) => std::slice::from_mut(words),
            Step::Lines(lines) => lines,
            _ => &mut [],
        };
        for words in lines {
            let Some(count) = &words.count else { continue };
            let mut running = triggers
                .iter()
                .filter(|trigger| match on {
                    None => true,
                    Some(Only::Trigger(name)) => trigger.name.as_ref() == Some(name),
                    Some(Only::Choice(_)) => false,
                })
                .peekable();
            let numbered = running.peek().is_some()
                && running.all(|trigger| {
                    trigger.each.is_none() && trigger.test.number() == Some(&count.field)
                });
            if !numbered {
                words.words = count.written();
                words.count = None;
            }
        }
    }
    for (_, step) in &skill.steps {
        // A gesture's clip is picked as it runs; any clip needs the body.
        let call = match step {
            Step::Call(call) => call.clone(),
            Step::Gesture { .. } => Call::Gesture(String::new()),
            // Each line asks the same of the voice.
            Step::Lines(lines) => Call::Words(lines[0].clone()),
        };
        if let Some(why) = skill.permissions.refuses(&call) {
            return Err(format!("not permitted: {why}"));
        }
    }
    Ok(skill)
}

/// Whether `path` is a sound the voice will play, by the voice's own check
/// (`pai_voice::say::read_sound`: a regular file, not a link, of 16-bit
/// mono PCM at 24 kHz, at most 3 s, no 10 ms louder than -30 dBFS RMS and
/// no peak past -12 dBFS), so that the two never differ.
pub fn check_sound(path: &Path) -> Result<(), String> {
    pai_voice::say::read_sound(path).map(drop)
}

/// `moves/NAME.json`, held to what the body takes (`pai_body::moves::check`):
/// the body's own clips' bounds, length and rate. Whether it may play from
/// the pose the lamp is in is the body's to judge as it begins.
fn move_file(dir: &Path, name: &str) -> Result<pai_body::moves::Move, String> {
    if !plain_name(name) {
        return Err(format!("move {name:?} is not a file name in moves/"));
    }
    let place = format!("moves/{name}.json");
    // The body's own reader: a regular file of at most 256 KiB, looked at
    // before it is read, so a pipe or a huge file never stalls the load.
    let clip = pai_body::moves::read(&dir.join(&place)).map_err(|why| format!("{place}: {why}"))?;
    if clip.name != name {
        return Err(format!("{place} names {:?}, not {name:?}", clip.name));
    }
    pai_body::moves::check(&clip).map_err(|why| format!("{place}: {why}"))?;
    Ok(clip)
}

/// `"22:00"`: minutes since midnight.
fn minute_of_day(text: &str) -> Result<u16, String> {
    let wrong = || format!("{text:?} is not a time of day: HH:MM, from 00:00 to 23:59");
    let (hours, minutes) = text.split_once(':').ok_or_else(wrong)?;
    if hours.len() != 2 || minutes.len() != 2 {
        return Err(wrong());
    }
    match (hours.parse::<u16>(), minutes.parse::<u16>()) {
        (Ok(hours), Ok(minutes)) if hours < 24 && minutes < 60 => Ok(hours * 60 + minutes),
        _ => Err(wrong()),
    }
}

/// Whether `minute` is from `from` up to, not including, `to`, past
/// midnight when `to` comes first.
fn within(minute: u16, (from, to): (u16, u16)) -> bool {
    if from < to {
        (from..to).contains(&minute)
    } else {
        minute >= from || minute < to
    }
}

/// How an item of a list is named by its key field: a text or a number.
fn item_name(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// Each item of the trigger's list in `value`, by name, and whether it holds.
fn items_of(trigger: &Trigger, list: &str, key: &str, value: &Value) -> BTreeMap<String, bool> {
    at(value, list)
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| Some((item_name(at(item, key))?, trigger.test.holds(item))))
        .collect()
}

/// The order items' runs go in: by number when the names are numbers (task
/// 9 before task 10, as the voice reads them), else by text, numbers first.
fn item_order(name: &str) -> (bool, u64, &str) {
    match name.parse::<u64>() {
        Ok(number) => (false, number, name),
        Err(_) => (true, 0, name),
    }
}

fn light_call(file: LightFile) -> Result<Call, String> {
    if let Some(relative) = file.relative {
        if file.colour.is_some()
            || file.level.is_some()
            || file.dim.is_some()
            || file.out.is_some()
            || file.over.is_some()
            || file.until.is_some()
            || file.keep.is_some()
            || file.no_brighter.is_some()
        {
            return Err(
                "relative takes only for and a breathe pattern: its colour and level are the person's light, stepped"
                    .into(),
            );
        }
        let warmer = relative.warmer.unwrap_or(0);
        let dimmer = relative.dimmer.unwrap_or(0);
        if warmer > 1 || dimmer > 4 || warmer + dimmer == 0 {
            return Err("relative is warmer = 0 or 1 and dimmer = 0 to 4, not both 0".into());
        }
        let warm_at_dimmest = match relative.warm_at_dimmest {
            None => false,
            Some(true) if warmer == 1 => true,
            Some(true) => {
                return Err("warm_at_dimmest goes with warmer = 1: it is the warmth alone".into());
            }
            Some(false) => return Err("warm_at_dimmest is true or left out".into()),
        };
        let Some(lasting) = file.lasting else {
            return Err("relative needs a for: it is a glow, given back".into());
        };
        if duration_us(&lasting)? > 600_000_000 {
            return Err("a light's for is at most 10m".into());
        }
        let breathe_ms = file
            .pattern
            .map(|pattern| {
                if pattern.kind != "breathe" || pattern.low.is_some() {
                    return Err(
                        "relative takes a breathe pattern with no low: it breathes down its dimmer steps"
                            .to_owned(),
                    );
                }
                let ms = match &pattern.period {
                    Some(period) => u32::try_from(duration_us(period)? / 1_000)
                        .map_err(|_| format!("pattern period {period:?} is too long"))?,
                    None => LightPattern::BREATHE_DEFAULT_MS,
                };
                if !LightPattern::BREATHE_MS.contains(&ms) {
                    return Err(format!(
                        "a breath takes {} to {} ms",
                        LightPattern::BREATHE_MS.start(),
                        LightPattern::BREATHE_MS.end()
                    ));
                }
                Ok(ms)
            })
            .transpose()?;
        return Ok(Call::Relative {
            warmer,
            dimmer,
            lasting: Some(lasting),
            breathe_ms,
            warm_at_dimmest,
        });
    }
    let until_ends = match file.until.as_deref() {
        None => false,
        Some("ends") => true,
        Some(other) => return Err(format!("until = {other:?}: only \"ends\"")),
    };
    if let Some(lasting) = &file.lasting
        && duration_us(lasting)? > 600_000_000
    {
        return Err("a light's for is at most 10m".into());
    }
    if file.over.is_some() && file.out != Some(true) {
        return Err("over goes with out = true".into());
    }
    match file.out {
        Some(true) => {
            if file.colour.is_some()
                || file.dim.is_some()
                || file.level.is_some()
                || file.lasting.is_some()
                || file.pattern.is_some()
                || file.no_brighter.is_some()
            {
                return Err(
                    "out takes no colour, dim, level, for, pattern or no_brighter: only over and until"
                        .into(),
                );
            }
            // As the ring takes a fade (`LightRequest::FADE_MS`), whole ms.
            let over_ms = file
                .over
                .as_deref()
                .map(|over| {
                    let ms = duration_us(over)? / 1_000;
                    u32::try_from(ms)
                        .ok()
                        .filter(|ms| LightRequest::FADE_MS.contains(ms))
                        .ok_or_else(|| {
                            format!(
                                "over = {over:?}: from {} s to {} s",
                                LightRequest::FADE_MS.start() / 1_000,
                                LightRequest::FADE_MS.end() / 1_000
                            )
                        })
                })
                .transpose()?;
            return Ok(Call::Out {
                over_ms,
                until_ends,
            });
        }
        Some(false) => return Err("out is true or left out".into()),
        None => {}
    }
    match (file.colour, file.dim) {
        (Some(colour), None) => {
            if !Light::COLOURS.contains(&colour.as_str()) {
                return Err(format!(
                    "colour {colour:?} is not one of {:?}",
                    Light::COLOURS
                ));
            }
            if file.level.is_some_and(|level| !(1..=5).contains(&level)) {
                return Err("level is 1 to 5".into());
            }
            let keep = file.keep == Some(true);
            // Held until the trigger ends, a light has no while of its own,
            // and it is given back, so it is never the person's (#1681).
            if until_ends && (file.lasting.is_some() || keep) {
                return Err(
                    "until = \"ends\" with a colour takes no for and no keep: it is held until the trigger ends, then given back"
                        .into(),
                );
            }
            // A kept light is the person's own, steady and for good: it has
            // no while and no pattern, which are a skill's light's.
            if keep && (file.lasting.is_some() || file.pattern.is_some()) {
                return Err(
                    "a kept light takes no for and no pattern: it is the person's own light".into(),
                );
            }
            // Never brighter than the person's: against a level it caps,
            // on a skill's light, not the person's own (#3691).
            let no_brighter = match file.no_brighter {
                None => false,
                Some(true) if file.level.is_some() && !keep => true,
                Some(true) => {
                    return Err(
                        "no_brighter goes with a colour's level, not keep: it caps the level at the person's"
                            .into(),
                    );
                }
                Some(false) => return Err("no_brighter is true or left out".into()),
            };
            let pattern = file
                .pattern
                .map(|pattern| pattern_of(pattern, file.level))
                .transpose()?;
            Ok(Call::Light {
                colour,
                level: file.level,
                lasting: file.lasting,
                pattern,
                keep,
                until_ends,
                no_brighter,
            })
        }
        (None, Some(steps)) if (1..=4).contains(&steps) => {
            if file.level.is_some() || file.lasting.is_some() {
                return Err("dim takes no level and no for".into());
            }
            if file.keep.is_some() {
                return Err("keep goes with a colour: a dim is given back".into());
            }
            if file.pattern.is_some() {
                return Err("dim takes no pattern".into());
            }
            if file.no_brighter.is_some() {
                return Err("dim takes no no_brighter: a dim is never brighter".into());
            }
            Ok(Call::Dim { steps, until_ends })
        }
        _ => {
            Err("a light is a colour (with a level and a for), dim = 1 to 4, or out = true".into())
        }
    }
}

/// A show's frames as its file says them (#1679): 2 to 30, each a colour,
/// a level and a while of 2 to 20 s, with a pattern the ring plays if any,
/// the whole show a minute at most.
fn show_frames(file: ShowFile) -> Result<Vec<Frame>, String> {
    if !SHOW_FRAMES.contains(&file.frames.len()) {
        return Err(format!(
            "a show has {} to {} [[light]] frames",
            SHOW_FRAMES.start(),
            SHOW_FRAMES.end()
        ));
    }
    let mut frames = Vec::new();
    for (at, frame) in file.frames.into_iter().enumerate() {
        let number = at + 1;
        if !Light::COLOURS.contains(&frame.colour.as_str()) {
            return Err(format!(
                "frame {number}: colour {:?} is not one of {:?}",
                frame.colour,
                Light::COLOURS
            ));
        }
        if !(1..=5).contains(&frame.level) {
            return Err(format!("frame {number}: level is 1 to 5"));
        }
        let lasting_us =
            duration_us(&frame.lasting).map_err(|why| format!("frame {number}: {why}"))?;
        if !SHOW_FRAME_US.contains(&lasting_us) {
            return Err(format!(
                "frame {number}: a frame is shown 2s to 20s: slow enough to read as a light, never a flicker"
            ));
        }
        let pattern = frame
            .pattern
            .map(|pattern| pattern_of(pattern, Some(frame.level)))
            .transpose()
            .map_err(|why| format!("frame {number}: {why}"))?;
        frames.push(Frame {
            colour: frame.colour,
            level: frame.level,
            pattern,
            lasting_us,
        });
    }
    if frames.iter().map(|frame| frame.lasting_us).sum::<u64>() > SHOW_AT_MOST_US {
        return Err("a show lasts a minute at most".into());
    }
    Ok(frames)
}

/// A light file's pattern for a light at `level` (#940 item 3): a kind the
/// ring plays, its period in its kind's bounds (its default when none),
/// for a breath a low from 1 to under the level, 1 when none, and for a
/// candle a level of 3 or more. A pattern needs the light's level named:
/// it is the top a breath rises to, a candle dips under and a pulse rises
/// over.
fn pattern_of(file: PatternFile, level: Option<u8>) -> Result<LightPattern, String> {
    let kind = match file.kind.as_str() {
        "breathe" => PatternKind::Breathe,
        "candle" => PatternKind::Candle,
        "pulse" => PatternKind::Pulse,
        other => {
            return Err(format!(
                "pattern kind {other:?} is not breathe, candle or pulse (no blink, flash or rainbow: a lamp is not a machine)"
            ));
        }
    };
    let Some(level) = level else {
        return Err("a pattern needs the light's level, the top it moves up to".into());
    };
    let period_ms = match &file.period {
        Some(period) => u32::try_from(duration_us(period)? / 1_000)
            .map_err(|_| format!("pattern period {period:?} is too long"))?,
        None => LightPattern::default_ms(kind),
    };
    if file.low.is_some() && kind != PatternKind::Breathe {
        return Err("only a breath takes low: a candle dips a fifth under its level, and a pulse rises over it".into());
    }
    let pattern = LightPattern {
        kind,
        period_ms,
        low: file.low.unwrap_or(1),
    };
    pattern.check(level).map_err(|why| why.0)?;
    Ok(pattern)
}

/// The developer folder: skills a paired computer pushed over pai-control
/// (`docs/control.md`, "Skills pushed from a computer"), apart from the
/// Store's and the core skills, written only by the manage helper.
pub const PUSHED_DIR: &str = "/var/lib/pai/skills-dev";

/// Who pushed a skill, `{"computer": NAME, ...}`, which the manage helper
/// writes into the skill's folder (a dot file: never part of the skill).
pub const PUSHED_FROM: &str = ".pushed.json";

/// The `[budget] group` a folder's `skill.toml` names, read on its own,
/// at most 64 KiB and never through a link: `None` without one.
fn budget_group_in(folder: &Path) -> Option<String> {
    use std::{io::Read, os::unix::fs::OpenOptionsExt};
    let mut text = String::new();
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(folder.join("skill.toml"))
        .and_then(|file| file.take(65_536).read_to_string(&mut text))
        .ok()?;
    let table: toml::Table = toml::from_str(&text).ok()?;
    table
        .get("budget")?
        .get("group")?
        .as_str()
        .map(str::to_owned)
}

/// The `apart` group a skill's `skill.toml` names, by `[apart] group` or by
/// `[stop] group` beside a `[stop] apart` (#9053), read as
/// [`budget_group_in`] reads a `[budget]` group.
fn apart_group_in(folder: &Path) -> Option<String> {
    use std::{io::Read, os::unix::fs::OpenOptionsExt};
    let mut text = String::new();
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(folder.join("skill.toml"))
        .and_then(|file| file.take(65_536).read_to_string(&mut text))
        .ok()?;
    let table: toml::Table = toml::from_str(&text).ok()?;
    if let Some(group) = table.get("apart").and_then(|apart| apart.get("group")) {
        return group.as_str().map(str::to_owned);
    }
    let stop = table.get("stop")?;
    stop.get("apart")?;
    stop.get("group")?.as_str().map(str::to_owned)
}

/// The computer a pushed skill's [`PUSHED_FROM`] names, read without
/// following a link and at most 1 KiB; "a computer" when it says none.
pub(crate) fn pushed_by(folder: &Path) -> String {
    pushed_computer(folder).unwrap_or_else(|| "a computer".to_owned())
}

/// The computer a pushed skill's [`PUSHED_FROM`] names, as [`pushed_by`]
/// reads it; none when the file is missing, unreadable or names nobody.
pub(crate) fn pushed_computer(folder: &Path) -> Option<String> {
    use std::{io::Read, os::unix::fs::OpenOptionsExt};
    #[derive(Deserialize)]
    struct From {
        computer: String,
    }
    let mut text = Vec::new();
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(folder.join(PUSHED_FROM))
        .and_then(|file| file.take(1024).read_to_end(&mut text))
        .ok()
        .and_then(|_| serde_json::from_slice::<From>(&text).ok())
        .map(|from| {
            from.computer
                .chars()
                .filter(|c| !c.is_control())
                .take(64)
                .collect::<String>()
        })
        .filter(|name| !name.trim().is_empty())
}

/// The topics a pushed skill may read: presence, the protocol's `look`
/// grant, and those the protocol's events take with no grant (`time`,
/// `lamp.changed`, `touch`). Not `voice/heard`, `name/heard` or
/// `ears/classes`: the protocol's `hear` and `sound` wait for the skill
/// format's phrase and class lists, since a format 1 topic gives every one
/// (Fourteen on #3869).
pub const PUSHED_TOPICS: [&str; 6] = [
    "humans/faces/tracked",
    "room/stood_up",
    LOCAL_CLOCK_TOPIC,
    "voice/state",
    "robot/pause",
    "controls/touch",
];

/// Whether `skill`'s `stands_in_for_group` word may hold `held`'s chance
/// (#5620, the PM's call (a), the reviewer's P1 on #5704): only another
/// skill of its own `[budget]` group, never a `warning`, never one that
/// itself stands in for the group, and never from a pushed skill. So a word
/// that never comes holds back no smoke warning, reminder or nudge of
/// another group. Judged each time a chance is ([`Engine`]'s
/// `stood_in_by`), since skills come and go in any order.
fn stands_in_holds(skill: &Skill, held: &Skill) -> bool {
    let group = |skill: &Skill| skill.budget.as_ref().map(|(group, _)| group.clone());
    skill.name != held.name
        && held.policy != "warning"
        && group(skill).is_some()
        && group(skill) == group(held)
        && skill.pushed_by.is_none()
        && !held
            .triggers
            .iter()
            .any(|trigger| trigger.stands_in_for_group)
}

/// Why a pushed skill may not run, held to the protocol's grants
/// (`docs/control.md`, "Skills pushed from a computer"); `None` if it may.
/// The manage helper checks the same at install, and this check holds a
/// folder put there by any other path to it too.
pub fn pushed_refuses(skill: &Skill) -> Option<String> {
    if let Some(why) = kit_refuses(skill) {
        return Some(why);
    }
    let permissions = &skill.permissions;
    let beyond = [
        ("actions", !permissions.actions.is_empty()),
        ("messages", permissions.messages),
        ("known_faces", permissions.known_faces),
        ("who", permissions.who),
        ("output_limits", permissions.output_limits),
        ("propose", !permissions.propose.is_empty()),
        ("say", permissions.say.is_some()),
        ("core", !permissions.core.is_empty()),
    ];
    if let Some((what, _)) = beyond.iter().find(|(_, asked)| *asked) {
        return Some(format!(
            "a pushed skill may not ask {what}: only the protocol's grants"
        ));
    }
    if let Some(topic) = permissions
        .topics
        .iter()
        .find(|topic| !PUSHED_TOPICS.contains(&topic.as_str()))
    {
        return Some(format!(
            "a pushed skill may not read {topic}: only presence and the topics no grant needs"
        ));
    }
    None
}

/// Why a skill the developer kit pushed may not run (its
/// [`PUSHED_FROM`] names [`package::KIT_CLIENT`]), or none: the load
/// checks of [`pushed_refuses`] but its grant limit. The kit turned on is the
/// owner's yes to whatever its `[permissions]` ask, the camera included,
/// and the app shows them as for any skill (`docs/skills.md`, "Skills
/// pushed from the developer kit"). It is still installable, and never
/// holds a lamp skill's chance.
pub fn kit_refuses(skill: &Skill) -> Option<String> {
    if skill.kind != SkillKind::Installable {
        return Some(format!(
            "a pushed skill is installable, never kind = \"{}\"",
            skill.kind.name()
        ));
    }
    // Never another skill's chance held for its word (#5620, the
    // reviewer's P1 on #5704).
    if skill
        .triggers
        .iter()
        .any(|trigger| trigger.stands_in_for_group)
    {
        return Some(
            "a pushed skill may not use stands_in_for_group: it never holds a lamp skill's chance"
                .into(),
        );
    }
    None
}

/// Every enabled skill under `root` and, with `pushed`, the developer
/// folder's, and why each other folder did not load ([`load_each_with`]).
pub fn load_all_with(root: &Path, pushed: Option<Pushed>) -> (Vec<Skill>, Vec<String>) {
    let (mut skills, mut errors) = (Vec::new(), Vec::new());
    for (folder, loaded) in load_each_with(root, pushed) {
        match loaded {
            Ok(skill) if skill.enabled => skills.push(skill),
            Ok(_) => {}
            Err(why) => errors.push(format!("{}: {why}", folder.display())),
        }
    }
    (skills, errors)
}

/// The parts `health` says this lamp has none of (#9668): each item whose
/// message begins "not fitted", as pai-air says it with no sensor
/// (`crates/air/src/watch.rs`'s `NOT_FITTED`, read so by the app's air
/// readout too, #9608).
pub fn parts_lacked(health: &pai_msgs::Health) -> BTreeSet<String> {
    let not_fitted = pai_msgs::Verdict::NotFitted.words();
    health
        .items
        .iter()
        .filter(|item| item.message.starts_with(not_fitted))
        .map(|item| item.name.clone())
        .collect()
}

/// A single snapshot for a reload or listing. An absent directory means
/// legacy health-only discovery. An empty directory declares no parts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    declared: Option<BTreeSet<&'static str>>,
    not_fitted: Option<BTreeSet<String>>,
}

impl Parts {
    /// Service and management commands use the same last known health.
    /// Unavailable bus or unreadable health leaves marker checks intact.
    pub fn on_bus(dir: &Path, bus: Option<&pai_bus::Bus>) -> Self {
        let health = bus
            .and_then(|bus| bus.latest(pai_msgs::Health::TOPIC).ok().flatten())
            .and_then(|message| message.parse::<pai_msgs::Health>().ok());
        Self::read(dir, health.as_ref())
    }

    fn installed() -> Self {
        Self::on_bus(
            Path::new(PARTS_DIR),
            pai_bus::Bus::from_environment().ok().as_ref(),
        )
    }

    pub fn read(dir: &Path, health: Option<&pai_msgs::Health>) -> Self {
        // Only a missing directory selects legacy behavior. A malformed
        // directory or unreadable marker cannot establish that a part exists.
        let declared = match fs::symlink_metadata(dir) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Ok(meta) if meta.is_dir() => Some(
                NEED_PARTS
                    .into_iter()
                    .filter(|name| fs::symlink_metadata(dir.join(name)).is_ok_and(|m| m.is_file()))
                    .collect(),
            ),
            _ => Some(BTreeSet::new()),
        };
        Self {
            declared,
            not_fitted: health.map(parts_lacked),
        }
    }

    /// First unmet need in manifest order. A marker never overrides a
    /// sensor reporting that it is not fitted.
    pub fn missing<'a>(&self, needs: &'a [String]) -> Option<&'a str> {
        needs.iter().map(String::as_str).find(|&part| {
            self.declared
                .as_ref()
                .is_some_and(|set| !set.contains(part))
                || (NEED_PARTS.contains(&part)
                    && self
                        .not_fitted
                        .as_ref()
                        .is_some_and(|set| set.contains(part)))
        })
    }

    /// Leave the folders intact so a changed part can bring a skill back.
    pub fn keep_by_needs(&self, skills: &mut Vec<Skill>) -> Vec<String> {
        let mut told = Vec::new();
        skills.retain(|skill| {
            if let Some(part) = self.missing(&skill.needs) {
                told.push(format!(
                    "skill {} not loaded: needs {part}, which this lamp lacks",
                    skill.name
                ));
                return false;
            }
            if self.declared.is_none() {
                for need in &skill.needs {
                    if !NEED_PARTS.contains(&need.as_str()) {
                        told.push(format!(
                            "skill {} needs {need:?}, not a part this build knows: loaded",
                            skill.name
                        ));
                    }
                }
            }
            true
        });
        if self.declared.is_none() && self.not_fitted.is_none() {
            told.push(
                "no robot/health to read this lamp's parts from: every skill loads".to_string(),
            );
        }
        told
    }
}

/// The developer folder, and the pushed skills the owner said yes to
/// seeing the picture (`--state-dir`'s [`ON_FILE`]): one that sees it is
/// held off without that yes.
#[derive(Clone, Copy)]
pub struct Pushed<'a> {
    pub dir: &'a Path,
    pub picture_yes: &'a BTreeSet<String>,
}

/// Every enabled skill under `root`, and why each other folder did not
/// load. Disabled skills are still validated and reserve their tool names
/// in the complete inventory ([`load_each`]).
pub fn load_all(root: &Path) -> (Vec<Skill>, Vec<String>) {
    let (mut skills, mut errors) = (Vec::new(), Vec::new());
    for (folder, loaded) in load_each(root) {
        match loaded {
            Ok(skill) if skill.enabled => skills.push(skill),
            Ok(_) => {}
            Err(why) => errors.push(format!("{}: {why}", folder.display())),
        }
    }
    (skills, errors)
}

/// Every skill folder under `root` but those whose name begins with a dot,
/// in the folders' order, including disabled skills, each loaded or why
/// not. A tool's name is one skill's: the core skills take theirs first,
/// then the installable ones,
/// each in the folders' order, and a skill whose tool's name is taken is not
/// loaded. So an installable skill never takes a core skill's function from
/// the model, and no second skill of a name is passed over without a word
/// ([`tools_file`] and [`Engine::tool`] would give the name to the first).
pub fn load_each(root: &Path) -> Vec<(PathBuf, Result<Skill, String>)> {
    load_each_with(root, None)
}

/// Whether the skill in `folder` was made on this lamp by voice or in the
/// app and put on by the manage helper (`package::install_made`): an
/// installable skill under the skills folder, never pushed, whose
/// `SKILL.md` front matter says `made: here` (the lamp's own line, inside
/// the package its SHA-256 binds; the model's is dropped, and a shared one
/// has it taken out, `pai-cloud`'s `share`) and not `added: file`,
/// `written: app` nor `limits: asked`, with a [`package::INSTALLED_FROM`]
/// record not from the Store. A core, Store, add-on, pushed, file-added or
/// written skill is none, nor one whose request asked for limits
/// (`made_skill::LIMITS_ASKED`, written on its card as it was made): its
/// limits, the defaults among them, are the person's own.
pub fn made_by_ask(skill: &Skill, folder: &Path) -> bool {
    if skill.kind != SkillKind::Installable || skill.pushed_by.is_some() {
        return false;
    }
    let Ok(card) = fs::read_to_string(folder.join("SKILL.md")) else {
        return false;
    };
    let Some((front, _)) = card
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---"))
    else {
        return false;
    };
    let marks: Vec<&str> = front.lines().map(str::trim).collect();
    marks.contains(&"made: here")
        && !marks.contains(&pai_voice::made_skill::ADDED_FROM_FILE)
        && !marks.contains(&pai_voice::made_skill::WRITTEN_MARK)
        && !marks.contains(&pai_voice::made_skill::LIMITS_ASKED)
        && package::installed_from(folder).is_some_and(|installed| !installed.from_store)
}

/// With `PAI_MADE_SKILL_LOOSE=on` (`pai_voice::made_skill::loose_on`),
/// the two limits the switch no longer writes on a new make, ignored as a
/// skill made before it loads ([`made_by_ask`]), never written to its
/// folder: its files, the SHA-256 its package and a task's yes are bound
/// to ([`task::folder_sha256`]), stay as they were put on. Only a value the
/// lamp wrote by default is ignored: a `[budget]` of the nudges' group
/// (`made_skill::MANNERS_GROUP`) at `made_skill::MANNERS_PER_HOUR` an hour
/// with no `gap`, no `give_back_unsaid` and no `[stop]`, and `most_a_day`
/// at `made_skill::MANNERS_MOST_A_DAY`. Any other value is kept, as the
/// person's ask; `[rest]`, `[quiet]`, a trigger's `cooldown` and `rearm`
/// are kept whole. What was ignored is kept on the skill
/// ([`Skill::manners_shed`]) for the program's one line.
pub fn shed_made_manners(skill: &mut Skill, folder: &Path) {
    use pai_voice::made_skill::{MANNERS_GROUP, MANNERS_MOST_A_DAY, MANNERS_PER_HOUR};
    let lamp_budget =
        skill.budget.as_ref().is_some_and(|(group, per_hour)| {
            group == MANNERS_GROUP && *per_hour == MANNERS_PER_HOUR
        }) && skill.budget_gap_us == 0
            && !skill.budget_gives_back
            && skill.budget_per_day.is_none()
            && !skill.budget_follows_count
            && skill.stop.is_none();
    let lamp_most = skill.most_a_day == Some(MANNERS_MOST_A_DAY);
    if !(lamp_budget || lamp_most) || !made_by_ask(skill, folder) {
        return;
    }
    if lamp_budget {
        skill.budget = None;
        skill
            .manners_shed
            .push("[budget] group \"wellbeing\" per_hour = 1");
    }
    if lamp_most {
        skill.most_a_day = None;
        skill.manners_shed.push("most_a_day = 3");
    }
}

/// The skill folders under `root`, sorted, but those whose name begins
/// with a dot.
fn folders_in(root: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders
}

/// [`load_each`], and with `pushed` the developer folder's skills after
/// `root`'s: each held to [`pushed_refuses`], said as pushed by its
/// computer, never with the name of a skill under `root`, and claiming its
/// tool's name only after every skill under `root` has, so a pushed skill
/// never takes a core or Store skill's function.
pub fn load_each_with(
    root: &Path,
    pushed: Option<Pushed>,
) -> Vec<(PathBuf, Result<Skill, String>)> {
    let folders = pushed.map(|pushed| folders_in(pushed.dir));
    load_each_among(
        root,
        pushed
            .zip(folders.as_deref())
            .map(|(pushed, folders)| (folders, pushed.picture_yes)),
    )
}

/// [`load_each_with`] with the developer folder's skill folders given as
/// `folders`, in the order the running program takes them (by their
/// names), with the pushed skills the owner said yes to seeing the
/// picture: what the lamp would load with a skill put among them, before it
/// is (`package::install_kit_at`, `package::kit_check_in`).
pub fn load_each_among(
    root: &Path,
    pushed: Option<(&[PathBuf], &BTreeSet<String>)>,
) -> Vec<(PathBuf, Result<Skill, String>)> {
    let mut loaded: Vec<(PathBuf, Result<Skill, String>)> = folders_in(root)
        .into_iter()
        .map(|folder| {
            let skill = load(&folder).and_then(|skill| match skill.task_step() {
                // A script only from the Store here (#6305).
                Some(_) => task::origin_refuses(&folder, false).map_or(Ok(skill), Err),
                None => Ok(skill),
            });
            let skill = skill.map(|mut skill| {
                if pai_voice::made_skill::loose_on() {
                    shed_made_manners(&mut skill, &folder);
                }
                skill
            });
            (folder, skill)
        })
        // A bundle update writes the new set but leaves former core folders
        // in place. Ignore only those old manifests. Explicit installations
        // of the same names have kind = "installable" and still run.
        .filter(|(_, result)| {
            const RETIRED: &[&str] = &[
                "comfort-break",
                "dusty-air",
                "rest-your-eyes",
                "sip-of-water",
                "stand-up",
                "stretch-break",
                "stuffy-air",
                "wind-down",
            ];
            !result.as_ref().is_ok_and(|skill| {
                skill.kind == SkillKind::Core && RETIRED.contains(&skill.name.as_str())
            })
        })
        .collect();
    let here = loaded.len();
    // The `[budget]` groups the skills under `root` use: a pushed skill
    // never joins one, so it can't spend a group's hour (the Reviewer-lead's
    // P2 on #3879: a pushed `wellbeing` member quieting sip-of-water).
    // Read from each folder's own `skill.toml`, whether it loads or not, as
    // a tool's name is kept: a lamp skill that fails to load just then still
    // holds its group (the Reviewer-lead's P3 on #3879).
    let groups: BTreeSet<String> = loaded
        .iter()
        .filter_map(|(folder, skill)| match skill {
            Ok(skill) => skill.budget.as_ref().map(|(group, _)| group.clone()),
            Err(_) => budget_group_in(folder),
        })
        .collect();
    // The `apart` groups they use (#9053, Thirteen's P2-3 on #9062): a
    // pushed skill never joins one either, so it can't take the shared
    // hour or lower the day's most for the lamp's own wellbeing lines.
    let apart_groups: BTreeSet<String> = loaded
        .iter()
        .filter_map(|(folder, skill)| match skill {
            Ok(skill) => skill.apart.as_ref().map(|(group, _)| group.clone()),
            Err(_) => apart_group_in(folder),
        })
        .collect();
    if let Some((folders, picture_yes)) = pushed {
        for folder in folders.iter().cloned() {
            let name = folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            // Anything of that name under `root`, a file or a link too
            // (`task::lamp_has_skill_named`, the rule pai-control and
            // pai-tasks hold): pai-control would hash that one at the
            // mint, never this (SubDarren's P2/P3 on #6608).
            let taken = folder
                .file_name()
                .is_some_and(|name| task::lamp_has_skill_named(root, name))
                || loaded[..here].iter().any(|(other, _)| {
                    other
                        .file_name()
                        .map(|other| other.to_string_lossy().into_owned())
                        == name
                });
            let skill = if taken {
                Err("a skill of that name is already on the lamp: a pushed skill never takes its place".to_owned())
            } else {
                load(&folder).and_then(|mut skill| {
                    // The developer kit's own push: the kit turned on was
                    // the owner's yes to what it asks (`package::install_kit_at`).
                    let kit = package::kit_pushed(&folder);
                    let refused = if kit {
                        kit_refuses(&skill)
                    } else {
                        pushed_refuses(&skill)
                    };
                    if let Some(why) = refused {
                        return Err(why);
                    }
                    // Pushed by the owner's computer, never made here (#6305).
                    if skill.task_step().is_some()
                        && let Some(why) = task::origin_refuses(&folder, true)
                    {
                        return Err(why);
                    }
                    if let Some((group, _)) = skill.budget.as_ref().filter(|(group, _)| groups.contains(group)) {
                        return Err(format!(
                            "its [budget] group {group:?} is a skill's on the lamp: a pushed skill never joins one"
                        ));
                    }
                    if let Some((group, _)) =
                        skill.apart.as_ref().filter(|(group, _)| apart_groups.contains(group))
                    {
                        return Err(format!(
                            "its apart group {group:?} is a skill's on the lamp: a pushed skill never joins one"
                        ));
                    }
                    skill.pushed_by = Some(pushed_by(&folder));
                    // Held off for the owner's yes: a push never grants the
                    // picture (#3859's split, #3869). A kit push's yes was
                    // the kit turned on, kept by its install.
                    if skill.permissions.sees_picture()
                        && !kit
                        && !picture_yes.contains(&skill.name)
                    {
                        skill.enabled = false;
                    }
                    Ok(skill)
                })
            };
            loaded.push((folder, skill));
        }
    }
    // Each tool's name, and the skill that has it.
    // With, for a `[stop]` function, the `[budget]` group of its skill: a
    // `[stop]` may be shared by the skills of one group (#1685), one
    // function for them all.
    let mut taken: BTreeMap<String, (String, SkillKind, Option<String>)> = BTreeMap::new();
    // Every skill under `root` by kind, core first; then the pushed ones.
    let passes = [
        (SkillKind::Core, false),
        (SkillKind::Installable, false),
        (SkillKind::Addon, false),
        (SkillKind::Installable, true),
    ];
    for (kind, pushed_pass) in passes {
        for (_, result) in &mut loaded {
            let Ok(skill) = result else { continue };
            if skill.kind != kind || skill.pushed_by.is_some() != pushed_pass {
                continue;
            }
            let group = skill.budget.as_ref().map(|(group, _)| group.clone());
            // Or a `[stop] group`'s (#7401); a pushed skill's never, so it
            // shares nothing. A `[stop] group` of a `[budget]` group's name
            // shares that group's function (#8377, Posture's with the
            // wellbeing nudges'; the owner, 27 Nov: the wellbeing nudges in
            // no budget, A meal check and Quiet focus still in theirs).
            let stop_shared = match skill.stop.as_ref().and_then(|stop| stop.group.as_ref()) {
                Some(named) => skill.pushed_by.is_none().then(|| named.clone()),
                None => group.clone(),
            };
            let functions: Vec<(String, Option<String>)> = skill
                .tool
                .iter()
                .map(|tool| (tool.clone(), None))
                .chain(
                    skill
                        .stop
                        .as_ref()
                        .map(|stop| (stop.tool.clone(), stop_shared.clone())),
                )
                .collect();
            if let Some((tool, mine, (owner, owner_kind, theirs))) =
                functions.iter().find_map(|(tool, shared)| {
                    taken
                        .get(tool)
                        // A pushed skill shares a `[stop]` only within its own
                        // group, and never joins a group of a skill under
                        // `root` (above), so it never shares one with them.
                        .filter(|(_, _, theirs)| shared.is_none() || theirs != shared)
                        .map(|owner| (tool, shared, owner))
                })
            {
                let stops = if mine.is_some() || theirs.is_some() {
                    "; a `[stop]` is shared only by the skills of one `[budget]` group or one `[stop] group`"
                } else {
                    ""
                };
                *result = Err(format!(
                    "its tool {tool:?} is the {} skill {owner}'s: a function the model calls is one skill's, \
                     a core skill's first{stops}",
                    owner_kind.name()
                ));
                continue;
            }
            for (tool, shared) in functions {
                taken
                    .entry(tool)
                    .or_insert((skill.name.clone(), kind, shared));
            }
        }
    }
    loaded
}

/// One bounded snapshot, never a history of publications. Invalid selected
/// values do not replace it or create another chance when valid data returns.
#[derive(Default)]
struct Changes {
    values: Option<Vec<Value>>,
    eligible: bool,
}

impl Changes {
    fn bounded_scalar(value: &Value) -> bool {
        match value {
            Value::Null | Value::Bool(_) | Value::Number(_) => true,
            Value::String(text) => text.len() <= MOST_CHANGE_STRING_BYTES,
            _ => false,
        }
    }

    fn scalar_at<'a>(value: &'a Value, field: &str) -> Option<&'a Value> {
        let value = field
            .split('.')
            .try_fold(value, |value, name| value.get(name))?;
        Self::bounded_scalar(value).then_some(value)
    }

    /// Invalid selected predicate/choice inputs are not eligibility changes.
    /// A valid false predicate needs no choice or other selected fields:
    /// pending=0 legitimately has no oldest.id or oldest.delivery.
    fn selected_inputs_valid(skill: &Skill, trigger: &Trigger, value: &Value) -> bool {
        let predicate_valid = match &trigger.test {
            Test::Equals(field, _)
            | Test::NotEquals(field, _)
            | Test::Above(field, _)
            | Test::Below(field, _)
            | Test::Number(field) => {
                !trigger.changes.contains(field) || Self::scalar_at(value, field).is_some()
            }
            Test::Faces(_) | Test::NoFaces | Test::FacesAtMost(_) => true,
        };
        predicate_valid
            && (!trigger.test.holds(value)
                || skill
                    .choice
                    .as_ref()
                    .and_then(|choice| choice.field.as_ref())
                    .is_none_or(|field| {
                        !trigger.changes.contains(field)
                            // Match chooses: a choice names a top-level field.
                            || value.get(field).is_some_and(Self::bounded_scalar)
                    }))
    }

    fn observe(&mut self, fields: &[String], value: &Value) -> bool {
        let values: Option<Vec<Value>> = fields
            .iter()
            .map(|field| Self::scalar_at(value, field).cloned())
            .collect();
        let Some(values) = values else {
            return false;
        };
        let changed = !self.eligible || self.values.as_ref() != Some(&values);
        self.values = Some(values);
        self.eligible = true;
        changed
    }
}

#[derive(Default)]
struct Watch {
    started_us: Option<u64>,
    last_held_us: Option<u64>,
    /// Since when it has held, through dropouts shorter than the gap.
    since_us: Option<u64>,
    /// How long it had not held before that: since [`Watch::visited_us`].
    away_us: u64,
    /// When it last held in a hold that lasted its `for`: what `away_us` is
    /// counted from. A hold shorter than `for` (a face glimpsed, lost past
    /// the `gap`, then back) is no visit, so the visit after it is not
    /// "away 3 s" (lamp-52e6, #2825).
    visited_us: Option<u64>,
    /// This time it holds has had its chance.
    spent: bool,
    /// This time's run was a write that waited for the owner's yes, and
    /// its cooldown was given back ([`Engine::unwritten`]): `spent` holds
    /// it, as it holds a trigger that runs once each time, until it holds
    /// again.
    unwritten: bool,
    /// Since when this time's chance has waited for the trigger's
    /// `[[while]]` conditions (`wait`).
    waiting_us: Option<u64>,
    /// The `waiting_us` of a kept rise whose `chance dropped` line was
    /// said at the message its `wait` ran out: said once a wait.
    wait_dropped: Option<u64>,
    ran_us: Option<u64>,
    /// With a rearm line: a chance was had, and the field has not stayed
    /// past the line long enough since.
    disarmed: bool,
    /// Since when the field has been past the rearm line.
    past_line_us: Option<u64>,
    /// A run that holds something until its trigger stops holding is out.
    open: bool,
    /// With `each`: whether each item in its last message held; none before its first.
    items: Option<BTreeMap<String, bool>>,
    /// With `rise`: the readings it compares with, since the start or the
    /// last reload.
    readings: Readings,
    /// `when = "changes"`: the last eligible selected values and whether
    /// the trigger and its while conditions have remained eligible.
    changes: Changes,
    /// With `yields_to`: when this time it holds first waited, and said so.
    yielded_us: Option<u64>,
    /// A `stands_in_for_group` word of its group is still to come (#5620): when
    /// this chance first waited for it, and said so.
    stood_in_us: Option<u64>,
    /// Each gate a due chance was said dropped by ([`dropped`], #2602): the
    /// hold it was said in and when. A run clears them.
    said: HashMap<&'static str, (Option<u64>, u64)>,
    /// Its hold was taken back from before a restart ([`holds`]): the next
    /// message of its topic must hold, or the hold is dropped, whatever its
    /// `gap`.
    restored: bool,
    /// Since when its topic's messages have not known the trigger's field
    /// (a sensor's `null`, #6592), which they are passed over for: a run
    /// held until the trigger ends ends once that lasts as long as a
    /// silence would end it ([`Engine::tick`]).
    unknown_us: Option<u64>,
}

/// Whether a trigger's hold is kept across a short restart ([`holds`]): a
/// plain `present` trigger with a `for` of at least [`holds::KEPT_FROM_US`],
/// with none of the state a restart forgets beside its own watch (`each`, a
/// `rise`, a rearm line, `once_per_day`), in a skill none of whose triggers
/// works with another (`follows`, `instead_of`, `yields_to`,
/// `stands_in_for_group`).
fn kept_hold(skill: &Skill, trigger: &Trigger) -> bool {
    trigger.when == When::Present
        && trigger.for_us >= holds::KEPT_FROM_US
        && trigger.each.is_none()
        && trigger.rise.is_none()
        && trigger.rearm_line.is_none()
        && !trigger.once_per_day
        && skill.triggers.iter().all(|any| {
            any.follows.is_none()
                && any.instead_of.is_none()
                && any.yields_to.is_none()
                && !any.stands_in_for_group
        })
}

/// A gate's line is not said again for the same trigger within this long,
/// even in a new hold: a face that flickers past its `gap` says it once.
const DROPPED_LINE_US: u64 = 60_000_000;
/// The most lines kept for a host that never takes them.
const DROPPED_LINES_KEPT: usize = 256;

/// A due chance a gate dropped or held back (#2602), for the journal:
/// `<skill> not run: <why>`, once a hold for each gate and not again for
/// that gate within [`DROPPED_LINE_US`]. Taken with [`Engine::take_dropped`].
fn dropped(
    lines: &mut Vec<String>,
    watch: &mut Watch,
    skill: &str,
    gate: &'static str,
    now_us: u64,
    why: impl FnOnce() -> String,
) {
    let hold = watch.since_us;
    if watch.said.get(gate).is_some_and(|(on, at)| {
        (hold.is_some() && *on == hold) || now_us.saturating_sub(*at) < DROPPED_LINE_US
    }) {
        return;
    }
    watch.said.insert(gate, (hold, now_us));
    if lines.len() < DROPPED_LINES_KEPT {
        lines.push(format!("{skill} not run: {}", why()));
    }
}

/// A read's run the engine made ([`Engine::reads`]): the local day it was
/// made, if the local time was known, and whether it is still under way
/// (until [`Engine::done`]).
#[derive(Clone, Copy, Debug, Default)]
struct ReadMade {
    day: Option<i64>,
    under_way: bool,
}

/// `skill`'s read made at `now_us`: under way, on its local day.
fn read_made(
    reads: &mut HashMap<String, ReadMade>,
    clock: Option<(i32, u64, u64)>,
    skill: &str,
    now_us: u64,
) {
    reads.insert(
        skill.to_owned(),
        ReadMade {
            day: clock.map(|_| day_of(clock, now_us)),
            under_way: true,
        },
    );
}

/// Why a read's chance at `now_us` is dropped, if it is: its last run is
/// still under way, or was made on this local day. The program's own once a
/// day ([`service_read`]) stays the read's rule; this only keeps a trigger
/// that holds from saying each second what the program would refuse.
fn read_spent(
    reads: &HashMap<String, ReadMade>,
    clock: Option<(i32, u64, u64)>,
    skill: &str,
    now_us: u64,
) -> Option<&'static str> {
    let read = reads.get(skill)?;
    if read.under_way {
        Some("its read is still under way")
    } else if clock.is_some() && read.day == Some(day_of(clock, now_us)) {
        Some("its read came due once today already")
    } else {
        None
    }
}

/// How long is left of `us`, for the journal: `7 min`, or `40 s` under one.
fn left(us: u64) -> String {
    if us >= 60_000_000 {
        format!("{} min", us.div_ceil(60_000_000))
    } else {
        format!("{} s", us.div_ceil(1_000_000))
    }
}

/// Where a `yields_to` trigger's chance stands against the daily trigger it
/// yields to (#1672).
enum Yield {
    /// Nothing to wait for: no rested night, the skill or its trigger not
    /// loaded, outside its window, no journal, or its day already claimed.
    No,
    /// Its day, not yet claimed, and nothing to wait for: its trigger does
    /// not hold, or its chance was dropped, or it cannot act. This chance
    /// is taken, and claims that day for it: one morning moment a day.
    Open(i64),
    /// Its trigger holds since `since_us`, its chance still to come on
    /// `day`: this chance waits while that hold lasts unbroken.
    Pending { since_us: u64, day: i64 },
    /// It took its chance today, at this time.
    Fired(u64),
}

/// A trigger that held: what was said of it, and the calls to make.
#[derive(Debug)]
pub struct Run {
    /// Scheduled runs belong to their original definitions. Ordinary runs
    /// retain legacy revalidation across reloads. An allocation identity
    /// cannot wrap back to an earlier generation.
    generation: Option<Arc<()>>,
    pub skill: String,
    pub events: Vec<SkillEvent>,
    pub calls: Vec<Call>,
    /// With the Policy asked (`PAI_SKILLS_ASK=policy`): the question for
    /// `skills/ask` (#958's `SkillAsk` without its number), and the calls
    /// wait for its answer.
    pub ask: Option<Value>,
    /// The run is one item's, from a trigger with `each`: with the skill's
    /// last run under way it waits its turn, where any other is let go.
    pub queue: bool,
    /// The trigger that held, by its place in the skill, and with `each`
    /// the item's name: what [`Engine::still`] asks again of the Policy's
    /// answer. None for a tool's run and an end.
    pub from: Option<(usize, Option<String>)>,
    /// What held its trigger, as the engine said it, kept when its events are
    /// published (they are taken then) so it travels with the run, queued or
    /// asked of the Policy, to the `robot/did` it is told on (#7757).
    pub held: Option<String>,
}

impl Run {
    /// A run made outside the engine's own triggers, with its `events` to say
    /// and its `calls` to make: for the tests of what the program does with a
    /// run it is handed.
    pub fn made(skill: &str, events: Vec<SkillEvent>, calls: Vec<Call>) -> Run {
        Run {
            held: None,
            generation: None,
            skill: skill.to_owned(),
            events,
            calls,
            ask: None,
            queue: false,
            from: None,
        }
    }
}

/// The newest values `$skill` may read: every topic's, but
/// [`SEEN_MORE_TOPIC`]'s only with the owner's `seen_more` yes for it
/// ([`SEEN_MORE_FILE`]) or the desk-noticing yes's cover ([`desk_covers`]).
/// Field by field, so it borrows beside a `&mut` of another of the
/// engine's fields.
macro_rules! seen {
    ($engine:ident, $skill:expr) => {
        if hears_more_with(&$engine.seen_more, $engine.desk_noticing, $skill) {
            &$engine.latest
        } else {
            &$engine.latest_without_more
        }
    };
}

pub struct Engine {
    generation: Arc<()>,
    skills: Vec<Skill>,
    /// By skill name and trigger, kept across reloads, so an edit does not
    /// forget a cooldown.
    watches: HashMap<(String, usize), Watch>,
    /// The newest value of each topic: when it came and how long it lasts.
    latest: HashMap<String, (Value, u64, Option<u64>)>,
    /// `latest` but [`SEEN_MORE_TOPIC`]: what a skill without the owner's
    /// `seen_more` yes reads (`seen!`), so it receives nothing from that
    /// topic.
    latest_without_more: HashMap<String, (Value, u64, Option<u64>)>,
    /// The skills the owner said yes to hearing [`SEEN_MORE_TOPIC`], kept
    /// in [`SEEN_MORE_FILE`] beside the off file: read at the start and
    /// again with the off file ([`Engine::reread_seen_more`]). None without
    /// a state folder.
    seen_more: BTreeSet<String>,
    /// The owner's desk-noticing yes stands ([`DESK_NOTICING_YES`]), so
    /// [`SEEN_PRODUCT`] hear [`SEEN_MORE_TOPIC`] ([`Engine::set_desk_noticing`]).
    /// False until said.
    desk_noticing: bool,
    /// The skills whose refusal of [`SEEN_MORE_TOPIC`] the journal said,
    /// once each until a yes is given.
    seen_more_said: BTreeSet<String>,
    /// Since when each skill's condition has held, by skill and condition.
    holding: HashMap<(String, usize), u64>,
    /// When each skill's tool last ran, by skill.
    tool_ran: HashMap<String, u64>,
    /// The newest thing heard on `voice/heard`, its pieces joined as the
    /// voice joins them. An event topic: the bus keeps no latest of it.
    heard: Heard,
    /// `room/presence` as a reader that acts on a leaving reads it: held
    /// 20 s, so a made skill's `rearm = "ends"`, Light out and Who was here
    /// never take a turn away for a leaving (`pai_msgs::HeldPresence`).
    presence_held: pai_msgs::HeldPresence,
    skip_ask: bool,
    ask_policy: bool,
    /// The local time: minutes east of UTC, and one moment on both clocks.
    clock: Option<(i32, u64, u64)>,
    /// The runs each skill with `most_a_day` started: its day and how many.
    day_runs: HashMap<String, (i64, u32)>,
    /// The runs each group with a `[budget] per_day` started: its day and
    /// how many (#6543); an `apart` group's with a `per_day` too, keyed by
    /// [`apart_day_key`] (#9053), so it never shares a `[budget]` group's.
    group_day: HashMap<String, (i64, u32)>,
    /// When each group's runs began, within the last hour, by group.
    group_runs: HashMap<String, std::collections::VecDeque<u64>>,
    /// By group, each member waiting for its hour: since when, and when it
    /// was last held back for it.
    budget_waits: HashMap<String, HashMap<String, (u64, u64)>>,
    /// By `[stop] group` with an `apart`, each member held back by it (or
    /// by another member waiting first): since when, and when last held,
    /// as [`Engine::budget_waits`] is, in memory only. First come, first
    /// served: a member whose own unheard retry is due never goes ahead of
    /// another waiting its minute (Twelve's HOLD on #8868), so each retries.
    apart_waits: HashMap<String, HashMap<String, (u64, u64)>>,
    /// By a skill with a `stands_in_for_group` word (#5620): how many
    /// windows for the word opened since it last ran, 2 once one closed
    /// without it (the trigger it `follows` ran again, or the word's chance
    /// was let go past its `wait`). From 2 its group is not held again
    /// until the word runs (the reviewer's bound on #5704): a word that
    /// never comes holds the group for one window at most.
    word_windows: HashMap<String, u8>,
    /// When each member of a group last started or was asked: of the
    /// skills sharing a `[stop]`, the latest is what a call without `all`
    /// stops.
    group_ran: HashMap<String, u64>,
    /// By `[stop] group` with an `apart`, the member that last started and
    /// when ([`Stop::apart_us`]); kept for a line never heard too, so the
    /// retries of different members stay apart (Twelve's HOLD on #8868).
    apart_ran: HashMap<String, (String, u64)>,
    /// Whether the person is talking with the lamp: `voice/state` went to
    /// listening or thinking and is not yet resting again (#9053).
    talk_open: bool,
    /// When the person last talked with the lamp: the last `voice/state`
    /// of an open talk, its end once it rests (#9053).
    talked_us: Option<u64>,
    /// By skill, its latest line counted in its `apart` group's day (#9053):
    /// the group and when it began, given back if never heard
    /// ([`Engine::give_back_apart_day`]).
    apart_day_from: HashMap<String, (String, u64)>,
    /// By skill, a line never heard whose chance was kept: not run again
    /// before this ([`UNHEARD_RETRY_US`]).
    unheard_until: HashMap<String, u64>,
    /// The members of an `apart` group whose latest line was never heard
    /// ([`Engine::unsaid`]): their own mark does not hold their next line,
    /// as a line heard's does (#9053, Seventh's P2 on #9062). Taken away
    /// at the member's next start; in memory only.
    unheard_own: HashSet<String>,
    /// By skill, when its latest run began, while that run is a nudge that
    /// spent its group's hour: what [`Engine::unsaid`] may give back. A
    /// later run of the skill that spends nothing (a `follows` word, a
    /// tool's run) clears it, so its unsaid say gives nothing back (#5207,
    /// Fourteen's and Thirteen's P2 on #5237).
    unsaid_from: HashMap<String, u64>,
    /// By a skill whose only step is a write (#6066), what its latest
    /// start spent: given back if the write waits for the owner's yes
    /// ([`Engine::unwritten`]).
    unwritten: HashMap<String, Spent>,
    /// The privacy slide as last told ([`Engine::privacy`]): closed or not.
    privacy_told: Option<bool>,
    /// Each resting skill's last nudge and how many in a row went unnoticed.
    nudges: HashMap<String, Nudge>,
    /// Until when each snoozed skill starts nothing itself, by skill: in
    /// memory, kept through a short restart beside the holds
    /// ([`holds::Limits`]); a reboot forgets it (#1685).
    snoozed: HashMap<String, u64>,
    /// Each skill whose snooze is a `[stop.done]`'s rest, and until when
    /// (the reviewer's P2 on #7753): while its snooze ends then, a chance
    /// that comes is kept, as in the quiet hours, not spent, so the rest is
    /// its `for` and no longer. Kept beside `snoozed`.
    done_until: HashMap<String, u64>,
    /// The skills turned off, by name, until they are asked for again.
    off: BTreeSet<String>,
    /// Where `off` is kept across a restart ([`OFF_FILE`]), if anywhere.
    off_file: Option<PathBuf>,
    /// Set at this start's [`Engine::keep_off_in`] when the
    /// [`CARRIED_POSTURE`] carry had not been made: Sit back's snooze read
    /// back after it ([`Engine::keep_holds_on`]) is carried too.
    posture_carry: bool,
    /// Who was at the lamp, from `room/presence`, for a `[history]` (#1685).
    visits: visits::Visits,
    /// Scheduled windows require a trusted sample; legacy quiet hours keep
    /// their raw local-clock semantics independently.
    daily_clock_trusted: bool,
    /// A daily chance is durable before its calls or Policy question leave.
    daily: Option<daily::Journal>,
    /// The first storage failure is reported once; reloads do not retry it.
    daily_faulted: bool,
    /// The local day the last night the lamp rested began, from the routine
    /// manager ([`Engine::rested`]): a `yields_to` waits only the morning
    /// after.
    rested_day: Option<i64>,
    /// Each daily trigger judged today, by skill and trigger name: its
    /// occurrence day, and when it took its chance (none: dropped or let
    /// go). In memory: the journal says a day was claimed, not when.
    judged: HashMap<(String, String), (i64, Option<u64>)>,
    /// The journal's lines of due chances dropped ([`dropped`]), not yet taken.
    dropped: Vec<String>,
    /// By skill whose run is a read of a linked service (#5288): its last
    /// run made ([`ReadMade`]). Its next chance is dropped while that run
    /// is under way and for the rest of its local day, so a trigger that
    /// holds says nothing each second the read could not run (lamp-9adf,
    /// 5 Nov: 912 journal lines a minute). In memory, as the program's own
    /// once a day is.
    reads: HashMap<String, ReadMade>,
    /// With rest through sounds on: a `[[while]]`'s
    /// `through` and `broken_by` are kept (#1672).
    rest_through_sounds: bool,
    /// With [`DESK_TIME_ENVIRONMENT`] on: a note's [`SITTING_SLOT`] says the
    /// current sitting (#7694).
    desk_time: bool,
    /// The `[[while]]` conditions, by skill and index, a `sooner` lowered at
    /// the last look, with the `above` it gave (#6543): a line in the
    /// journal as one is lowered, changes or goes back, never each tick.
    lowered: HashMap<(String, usize), f64>,
    /// The line each skill last picked from a list of lines, by skill: its
    /// next pick is one of the others, so a pet twice in a row never gets
    /// the same words twice (#3997). Behind a lock as [`Engine::still`]
    /// makes calls from a shared engine; in memory only.
    picked: std::sync::Mutex<HashMap<String, usize>>,
    /// Where the long holds are kept across a short restart ([`holds`]).
    holds: Option<holds::Keeper>,
    /// The holds read at the start, taken back at the first load of skills.
    restoring: Option<holds::Restored>,
    /// The character's energy level ([`Engine::set_energy`], #6893).
    energy: u8,
}

/// What a write skill's start spent, as it was before (#6066): what
/// [`Engine::unwritten`] gives back.
#[derive(Clone, Debug)]
struct Spent {
    /// When it started: its cooldown's, its group's and its hold's mark.
    at_us: u64,
    /// The trigger that started it, and since when that one held.
    index: usize,
    since_us: Option<u64>,
    /// Its trigger's last run, its day's count and its last in its group.
    ran_us: Option<u64>,
    day: Option<(i64, u32)>,
    group_ran: Option<u64>,
    /// Its group, where it spent a place in the hour.
    group: Option<String>,
    /// Its `[rest]` watch before it, once one was begun for it.
    nudge: Option<Option<Nudge>>,
    /// It disarmed a rearm line, given back with it (#7668: a meal whose
    /// line was never heard is not spent).
    disarmed: bool,
}

/// A skill's last run, for `[rest]`: when it began, whether anyone noticed
/// it within its while, and the unnoticed runs in a row before it. Kept
/// across a short restart with the holds ([`holds::Limits`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, serde::Serialize)]
#[serde(default)]
struct Nudge {
    at_us: u64,
    within_us: u64,
    after: u32,
    /// The largest face as the run began: its centre across and down, and
    /// its height, as shares of the picture.
    face: Option<[f32; 3]>,
    /// What the eyes said the person at the desk was doing as the run
    /// began (`room/activity`, #1678), if they said it with the sitting's
    /// baseline in: before it, a baseline coming in mid-run could say
    /// `head_down` of someone who did nothing (the reviewer's P3 on #1938).
    activity: Option<Activity>,
    noticed: bool,
    /// The newest faces in its while showed nobody: they got up.
    gone: bool,
    judged: bool,
    ignored: u32,
    resting_until_us: u64,
}

/// The largest face of a `humans/faces/tracked` value: its centre across
/// and down and its height, as shares of the picture.
fn largest_face(value: &Value) -> Option<[f32; 3]> {
    serde_json::from_value::<Faces>(value.clone())
        .ok()?
        .faces
        .into_iter()
        .max_by(|a, b| (a.ymax - a.ymin).total_cmp(&(b.ymax - b.ymin)))
        .map(|face| {
            [
                (face.xmin + face.xmax) / 2.0,
                (face.ymin + face.ymax) / 2.0,
                face.ymax - face.ymin,
            ]
        })
}

/// `skill`'s run was made at `now_us`: with `[rest]`, whether it is
/// noticed is watched for from now, from the largest face now in view.
fn nudged(
    nudges: &mut HashMap<String, Nudge>,
    latest: &HashMap<String, (Value, u64, Option<u64>)>,
    skill: &Skill,
    now_us: u64,
) {
    let Some(rest) = skill.rest else {
        return;
    };
    let face = Engine::fresh(latest, Faces::TOPIC, now_us).and_then(largest_face);
    let activity = Engine::fresh(latest, RoomActivity::TOPIC, now_us)
        .and_then(|value| serde_json::from_value::<RoomActivity>(value.clone()).ok())
        .filter(|activity| activity.baseline)
        .map(|activity| activity.state);
    let nudge = nudges.entry(skill.name.clone()).or_default();
    *nudge = Nudge {
        at_us: now_us,
        within_us: rest.within_us,
        after: rest.after_ignored,
        face,
        activity,
        noticed: false,
        gone: false,
        judged: false,
        ..*nudge
    };
}

/// The local day `now_us` is in: its date with the local time known, else
/// a day of the engine's own clock.
/// The most runs a day `group` starts, the least any member names
/// (`[budget] per_day`, #6543), as its hour is the least `per_hour`.
fn group_per_day(skills: &[Skill], group: &str) -> Option<u32> {
    skills
        .iter()
        .filter(|skill| {
            skill
                .budget
                .as_ref()
                .is_some_and(|(named, _)| named == group)
        })
        .filter_map(|skill| skill.budget_per_day)
        .min()
}

/// Whether `group` counts its members' `follows` words as its runs: any
/// member naming `[budget] follows_count = true` (#6543), as one naming
/// `give_back_unsaid` gives back for all.
fn group_follows_count(skills: &[Skill], group: &str) -> bool {
    skills.iter().any(|skill| {
        skill.budget_follows_count
            && skill
                .budget
                .as_ref()
                .is_some_and(|(named, _)| named == group)
    })
}

fn day_of(clock: Option<(i32, u64, u64)>, now_us: u64) -> i64 {
    match clock {
        Some((offset, at_us, unix_ms)) => {
            let ms = i128::from(unix_ms) + (i128::from(now_us) - i128::from(at_us)) / 1_000;
            (ms.div_euclid(60_000) + i128::from(offset)).div_euclid(1_440) as i64
        }
        None => (now_us / 86_400_000_000) as i64,
    }
}

/// The local moment at `now_us` and its Unix time, with a recent,
/// plausible local clock only: what new scheduled behaviour goes by.
fn trusted_moment(
    clock: Option<(i32, u64, u64)>,
    trusted: bool,
    now_us: u64,
) -> Option<(daily::Moment, u64)> {
    let (offset, at_us, unix_ms) = clock.filter(|_| trusted)?;
    let elapsed = now_us.checked_sub(at_us)?;
    if elapsed > 120_000_000 {
        return None;
    }
    let unix_ms = unix_ms.checked_add(elapsed / 1_000)?;
    let moment = daily::Moment::at(&pai_local_time::LocalTime::Offset(offset), unix_ms).ok()?;
    Some((moment, unix_ms))
}

/// How long before `now_us` the current occurrence of `window` opened, on
/// the engine's clock, if the local time is trusted and inside it.
fn opened_us_ago(
    clock: Option<(i32, u64, u64)>,
    trusted: bool,
    window: &daily::Window,
    now_us: u64,
) -> Option<u64> {
    let (moment, unix_ms) = trusted_moment(clock, trusted, now_us)?;
    window
        .opened_ms_ago(moment.minute, unix_ms % 60_000)
        .map(|ms| ms * 1_000)
}

/// When the next [`MORNING`] comes after `now_us`, on the engine's clock:
/// 12 h on with the local time not known.
fn next_morning_us(clock: Option<(i32, u64, u64)>, now_us: u64) -> u64 {
    let Some((offset, at_us, unix_ms)) = clock else {
        return now_us + 12 * HOUR_US;
    };
    let ms = i128::from(unix_ms) + (i128::from(now_us) - i128::from(at_us)) / 1_000;
    let of_day = (ms + i128::from(offset) * 60_000).rem_euclid(86_400_000);
    let morning = i128::from(MORNING) * 60_000;
    let wait = if of_day < morning {
        morning - of_day
    } else {
        86_400_000 - of_day + morning
    };
    now_us + (wait as u64) * 1_000
}

/// A chance let go past its `wait`: `<trigger> chance dropped: ...`, with
/// the condition that held it when `held_by` (#1672, #2861).
fn wait_dropped_run(skill: &Skill, trigger: &Trigger, held_by: Option<String>) -> Run {
    let mut why = format!(
        "{} chance dropped: it held, but the skill's conditions did not hold within its wait of {} s; it comes again only once the trigger ends and holds again",
        said_name(skill, trigger),
        trigger.wait_us / 1_000_000
    );
    if let Some(held_by) = held_by {
        why = format!("{why} (held by {held_by})");
    }
    Run {
        held: None,
        generation: None,
        skill: skill.name.clone(),
        events: vec![event(&skill.name, SkillStage::Answered, why, Some(false))],
        calls: Vec::new(),
        ask: None,
        queue: false,
        from: None,
    }
}

fn event(skill: &str, stage: SkillStage, why: String, allowed: Option<bool>) -> SkillEvent {
    SkillEvent {
        skill: skill.into(),
        stage,
        why,
        allowed,
    }
}

/// `skills` told to the journal: a skill that names `humans/doing_more`
/// hidden ([`journal`]), and each one's functions known, so a line naming
/// a hidden skill's function is redacted too ([`journal::know_tools`]).
/// At the start and at every [`Engine::replace`]: pai-skills loads its
/// skills by `replace` (the pre-review on #10750).
fn tell_the_journal(skills: &[Skill]) {
    journal::hide(
        skills
            .iter()
            .filter(|skill| {
                skill
                    .permissions
                    .topics
                    .iter()
                    .any(|topic| topic == SEEN_MORE_TOPIC)
            })
            .map(|skill| skill.name.as_str()),
    );
    journal::know_tools(skills.iter().map(|skill| {
        let functions = skill
            .tool
            .iter()
            .cloned()
            .chain(skill.stop.as_ref().map(|stop| stop.tool.clone()))
            .collect();
        (skill.name.as_str(), functions)
    }));
}

impl Engine {
    /// `skip_ask`: act without asking the Policy (`PAI_SKILLS_ASK=skip`),
    /// but for a skill whose `[ask]` is the Policy's `hello`, which is
    /// asked still ([`asks_anyway`]). Without it, or `asking_the_policy`,
    /// nothing a skill starts is done.
    pub fn new(skills: Vec<Skill>, skip_ask: bool) -> Self {
        tell_the_journal(&skills);
        Self {
            generation: Arc::new(()),
            skills: skills.into_iter().filter(|skill| skill.enabled).collect(),
            watches: HashMap::new(),
            latest: HashMap::new(),
            latest_without_more: HashMap::new(),
            seen_more: BTreeSet::new(),
            desk_noticing: false,
            seen_more_said: BTreeSet::new(),
            holding: HashMap::new(),
            tool_ran: HashMap::new(),
            heard: Heard::default(),
            presence_held: pai_msgs::HeldPresence::default(),
            skip_ask,
            ask_policy: false,
            clock: None,
            day_runs: HashMap::new(),
            group_day: HashMap::new(),
            group_runs: HashMap::new(),
            budget_waits: HashMap::new(),
            apart_waits: HashMap::new(),
            word_windows: HashMap::new(),
            group_ran: HashMap::new(),
            apart_ran: HashMap::new(),
            talk_open: false,
            talked_us: None,
            apart_day_from: HashMap::new(),
            unheard_until: HashMap::new(),
            unheard_own: HashSet::new(),
            unsaid_from: HashMap::new(),
            unwritten: HashMap::new(),
            privacy_told: None,
            nudges: HashMap::new(),
            snoozed: HashMap::new(),
            done_until: HashMap::new(),
            off: BTreeSet::new(),
            off_file: None,
            posture_carry: false,
            visits: visits::Visits::default(),
            daily_clock_trusted: false,
            daily: None,
            daily_faulted: false,
            rested_day: None,
            judged: HashMap::new(),
            dropped: Vec::new(),
            reads: HashMap::new(),
            rest_through_sounds: false,
            desk_time: false,
            lowered: HashMap::new(),
            picked: std::sync::Mutex::default(),
            holds: None,
            restoring: None,
            energy: 0,
        }
    }

    /// The character's energy level (`character/energy`, read under
    /// the energy level, #6893): a `lively` trigger's cooldown and
    /// rearm follow it (`pai_body::energy::GESTURE`); 0 or 1, as written.
    pub fn set_energy(&mut self, level: u8) {
        self.energy = level;
    }

    /// A `[[while]]` with `through` carries its clock through a spell of
    /// those values, and only a message its `broken_by` names begins it
    /// again (`PAI_REST_THROUGH_SOUNDS=on`, #1672). Without it both are
    /// ignored: any value that does not hold begins the clock again.
    pub fn resting_through_sounds(mut self) -> Self {
        self.rest_through_sounds = true;
        self
    }

    /// A note's [`SITTING_SLOT`] says the current sitting
    /// ([`DESK_TIME_ENVIRONMENT`], #7694). Without it the slot is dropped.
    pub fn telling_the_sitting(mut self) -> Self {
        self.desk_time = true;
        self
    }

    /// Says in the journal, once as it happens, each `[[while]]` a `sooner`
    /// lowered, lowered to another number, or let go back to its own
    /// `above` (#6543): `comfort-break while room/activity sitting_s above
    /// 7199 lowered to 3599 (sooner humans/doing_more drank_seen above 0)`.
    /// Numbers and the topics and fields only.
    fn note_lowered(&mut self, now_us: u64) {
        for skill in &self.skills {
            for (index, condition) in skill.conditions.iter().enumerate() {
                let Test::Above(field, own) = &condition.test else {
                    continue;
                };
                let key = (skill.name.clone(), index);
                let now = Self::lowered(seen!(self, skill), condition, now_us);
                let was = self.lowered.get(&key).copied();
                let line = match (was, now) {
                    (None, None) => continue,
                    (Some(was), Some(now)) if was == now.above => continue,
                    (was, Some(now)) => {
                        let field_of = match &now.test {
                            Test::Above(field, line) => format!("{field} above {line}"),
                            test => test.shows(),
                        };
                        self.lowered.insert(key, now.above);
                        format!(
                            "{} while {} {field} above {} lowered to {} (sooner {} {field_of})",
                            skill.name,
                            condition.topic,
                            was.unwrap_or(*own),
                            now.above,
                            now.topic,
                        )
                    }
                    (Some(was), None) => {
                        self.lowered.remove(&key);
                        format!(
                            "{} while {} {field} above {own} again, from {was}: no sooner holds",
                            skill.name, condition.topic,
                        )
                    }
                };
                if self.dropped.len() < DROPPED_LINES_KEPT {
                    self.dropped.push(line);
                }
            }
        }
    }

    /// The long holds kept on `bus`'s `skills/holds` across a short restart
    /// of the program ([`holds`], `docs/skills.md`, "A hold kept across a
    /// restart"), on the boot `boot`: what it keeps of this boot is read now, and taken
    /// back at the first load of skills; the nudges' limits kept with them
    /// ([`holds::Limits`]) are taken back now. From then on
    /// [`Engine::keep_holds`] writes both. How many holds were read is
    /// returned.
    pub fn keep_holds_on(
        &mut self,
        bus: &pai_bus::Bus,
        boot: String,
        now_us: u64,
    ) -> Result<usize, String> {
        let keeper = holds::Keeper::new(bus, boot).map_err(|error| error.to_string())?;
        let read = keeper.read(now_us);
        self.holds = Some(keeper);
        let mut read = read.map_err(|error| error.to_string())?;
        let count = read.as_ref().map_or(0, |read| read.holds.len());
        if let Some(read) = &mut read {
            self.restore_limits(std::mem::take(&mut read.limits), now_us);
        }
        self.restoring = read;
        self.restore_holds();
        if self.posture_carry {
            self.carry_posture_snooze();
        }
        Ok(count)
    }

    /// The long holds and the nudges' limits written where they are kept
    /// ([`Engine::keep_holds_on`]), when they changed, or every
    /// [`holds::WRITE_EVERY_US`] while any hold is kept. The program calls
    /// it at each turn of its loop.
    pub fn keep_holds(&mut self, now_us: u64) {
        if self.holds.is_none() {
            return;
        }
        let now = self.holds_now(now_us);
        let limits = self.limits_now(now_us);
        if let Some(keeper) = &mut self.holds {
            keeper.keep(now, limits, now_us);
        }
    }

    /// The nudges' limits that live in memory only, as they stand at
    /// `now_us`, to keep beside the holds: each skill's runs today (for its
    /// `most_a_day`), its last run in its group, its snooze still to end and
    /// its `[rest]` (a nudge still being judged, runs nobody noticed, or a
    /// rest still to end), and each group's runs within the hour and members
    /// still waiting for it. What no longer holds anything back is left out.
    fn limits_now(&self, now_us: u64) -> holds::Limits {
        let day = day_of(self.clock, now_us);
        let mut limits = holds::Limits::default();
        for (name, (on, count)) in &self.day_runs {
            if *on == day {
                limits.skills.entry(name.clone()).or_default().day = Some((*on, *count));
            }
        }
        for (name, at) in &self.group_ran {
            limits.skills.entry(name.clone()).or_default().ran_us = Some(*at);
        }
        for (name, until) in &self.snoozed {
            if now_us < *until {
                limits
                    .skills
                    .entry(name.clone())
                    .or_default()
                    .snoozed_until_us = Some(*until);
            }
        }
        for (name, until) in &self.done_until {
            if now_us < *until && self.snoozed.get(name) == Some(until) {
                limits.skills.entry(name.clone()).or_default().done_until_us = Some(*until);
            }
        }
        for (name, nudge) in &self.nudges {
            if !nudge.judged || nudge.ignored > 0 || now_us < nudge.resting_until_us {
                limits.skills.entry(name.clone()).or_default().rest = Some(*nudge);
            }
        }
        for (group, began) in &self.group_runs {
            let began: Vec<u64> = began
                .iter()
                .copied()
                .filter(|at| now_us.saturating_sub(*at) < HOUR_US)
                .collect();
            if !began.is_empty() {
                limits.groups.entry(group.clone()).or_default().began_us = began;
            }
        }
        for (group, (on, count)) in &self.group_day {
            if *on == day {
                limits.groups.entry(group.clone()).or_default().day = Some((*on, *count));
            }
        }
        for (group, waits) in &self.budget_waits {
            let waits: BTreeMap<String, (u64, u64)> = waits
                .iter()
                .filter(|(_, (_, last))| now_us.saturating_sub(*last) < BUDGET_WAIT_LIVE_US)
                .map(|(name, wait)| (name.clone(), *wait))
                .collect();
            if !waits.is_empty() {
                limits.groups.entry(group.clone()).or_default().waits = waits;
            }
        }
        // An `apart` group's last line while it holds another back, and the
        // end of a talk while a line waits after it (#9053). An open talk is
        // not written (its time moves at each message): after a restart the
        // voice's next `voice/state` says it again.
        for (group, (last, at)) in &self.apart_ran {
            if now_us.saturating_sub(*at) < apart_of(&self.skills, group) {
                limits.groups.entry(group.clone()).or_default().apart = Some((last.clone(), *at));
            }
        }
        if !self.talk_open
            && let Some(at) = self.talked_us
            && now_us.saturating_sub(at) < AFTER_TALK_US
        {
            limits.talked_us = Some(at);
        }
        limits
    }

    /// The nudges' limits read at the start taken back ([`holds::Limits`]):
    /// each only adds to what the engine holds already, never takes from it
    /// (the later snooze or rest, every group run), so a restart never
    /// brings a nudge sooner. A day's count of another day than today's is
    /// never counted ([`day_of`]), and is not written again. A member
    /// waiting for its group's hour waits from when it began to: when it was
    /// last held back is written on the cadence only, so it is taken as
    /// `now_us`, and the wait is live until its next message says.
    fn restore_limits(&mut self, limits: holds::Limits, now_us: u64) {
        let (skills, groups) = (limits.skills.len(), limits.groups.len());
        for (name, kept) in limits.skills {
            if let Some((on, count)) = kept.day {
                let now = self.day_runs.entry(name.clone()).or_insert((on, 0));
                if now.0 == on {
                    now.1 = now.1.max(count);
                }
            }
            if let Some(at) = kept.ran_us {
                let now = self.group_ran.entry(name.clone()).or_insert(at);
                *now = (*now).max(at);
            }
            if let Some(until) = kept.snoozed_until_us {
                let now = self.snoozed.entry(name.clone()).or_insert(until);
                *now = (*now).max(until);
            }
            // A rest is kept as one only while the snooze still ends with it.
            if let Some(until) = kept.done_until_us
                && self.snoozed.get(&name) == Some(&until)
            {
                self.done_until.insert(name.clone(), until);
            }
            if let Some(rest) = kept.rest {
                self.nudges.entry(name).or_insert(rest);
            }
        }
        for (group, kept) in limits.groups {
            if let Some((on, count)) = kept.day {
                let now = self.group_day.entry(group.clone()).or_insert((on, 0));
                if now.0 == on {
                    now.1 = now.1.max(count);
                }
            }
            if !kept.began_us.is_empty() {
                let began = self.group_runs.entry(group.clone()).or_default();
                began.extend(kept.began_us);
                began.make_contiguous().sort_unstable();
                let mut seen = std::collections::VecDeque::with_capacity(began.len());
                for at in began.drain(..) {
                    if seen.back() != Some(&at) {
                        seen.push_back(at);
                    }
                }
                *began = seen;
            }
            if let Some((last, at)) = kept.apart
                && self.apart_ran.get(&group).is_none_or(|(_, now)| *now < at)
            {
                self.apart_ran.insert(group.clone(), (last, at));
            }
            if !kept.waits.is_empty() {
                let waits = self.budget_waits.entry(group).or_default();
                for (name, (first, _)) in kept.waits {
                    waits.entry(name).or_insert((first, now_us));
                }
            }
        }
        if let Some(at) = limits.talked_us {
            self.talked_us = Some(self.talked_us.map_or(at, |now| now.max(at)));
        }
        if skills + groups > 0 {
            eprintln!(
                "pai-skills: the nudges' limits taken back from before the restart: {skills} skills, {groups} groups"
            );
        }
    }

    /// The holds to keep at `now_us`: each [`kept_hold`] trigger that holds,
    /// of a skill nothing a restart forgets holds back now (a word that
    /// stands in for its group still to come, a read of a service under way
    /// or made today: [`read_spent`]). Such a hold is not kept, and begins
    /// again after a restart, as before. A skill its nudges' limits hold
    /// back (a snooze, a rest or a nudge still being judged, its day's most,
    /// its group's hour or gap) keeps its hold: the limits are kept with it
    /// ([`Engine::limits_now`]) and hold it back after the restart as
    /// before, so a hold taken back never brings a nudge sooner than a lamp
    /// that never restarted.
    fn holds_now(&self, now_us: u64) -> Vec<holds::Hold> {
        let mut kept = Vec::new();
        for skill in &self.skills {
            let name = &skill.name;
            let held_back = self.stood_in_by(name, now_us).is_some()
                || read_spent(&self.reads, self.clock, name, now_us).is_some();
            if held_back {
                continue;
            }
            for (index, trigger) in skill.triggers.iter().enumerate() {
                if !kept_hold(skill, trigger) {
                    continue;
                }
                let Some(watch) = self.watches.get(&(name.clone(), index)) else {
                    continue;
                };
                if let (Some(since_us), Some(last_held_us)) = (watch.since_us, watch.last_held_us) {
                    kept.push(holds::Hold {
                        skill: name.clone(),
                        trigger: index,
                        fingerprint: holds::fingerprint(trigger),
                        since_us,
                        last_held_us,
                        spent: watch.spent,
                        ran_us: watch.ran_us,
                        waiting_us: watch.waiting_us,
                    });
                }
            }
        }
        kept
    }

    /// The holds read at the start taken back, once skills are loaded: each
    /// of a loaded skill whose trigger at that place is still [`kept_hold`]
    /// and has the same fingerprint, last seen holding within that trigger's
    /// `gap` of when the file was read, and not holding here already. The
    /// next message of its topic must hold, or it is dropped ([`Watch`]'s
    /// `restored`). The rest are let go.
    fn restore_holds(&mut self) {
        if self.skills.is_empty() {
            return;
        }
        let Some(read) = self.restoring.take() else {
            return;
        };
        for hold in read.holds {
            let Some(skill) = self.skills.iter().find(|skill| skill.name == hold.skill) else {
                continue;
            };
            let Some(trigger) = skill.triggers.get(hold.trigger) else {
                continue;
            };
            let sound = hold.since_us <= hold.last_held_us
                && hold.last_held_us <= read.written_us
                && hold.ran_us.is_none_or(|ran| ran <= read.written_us)
                && hold
                    .waiting_us
                    .is_none_or(|waiting| waiting <= read.written_us);
            if !sound
                || !kept_hold(skill, trigger)
                || holds::fingerprint(trigger) != hold.fingerprint
                || read.read_us.saturating_sub(hold.last_held_us) > trigger.gap_us
            {
                continue;
            }
            let watch = self
                .watches
                .entry((skill.name.clone(), hold.trigger))
                .or_default();
            if watch.since_us.is_some() {
                continue;
            }
            watch.since_us = Some(hold.since_us);
            watch.last_held_us = Some(hold.last_held_us);
            watch.spent = hold.spent;
            watch.ran_us = watch.ran_us.max(hold.ran_us);
            watch.waiting_us = hold.waiting_us;
            watch.restored = true;
            eprintln!(
                "pai-skills: {}: its hold taken back from before the restart, held {} s",
                skill.name,
                read.read_us.saturating_sub(hold.since_us) / 1_000_000
            );
        }
    }

    /// The lines of due chances dropped since the last take, each
    /// `<skill> not run: <why>` (#2602): the program says each in its journal.
    pub fn take_dropped(&mut self) -> Vec<String> {
        std::mem::take(&mut self.dropped)
    }

    /// The local day the last night the lamp rested began (the routine
    /// manager's [`routine::Manager::rested_day`]), or none.
    pub fn rested(&mut self, day: Option<i64>) {
        self.rested_day = day;
    }

    /// The loaded skill whose `stands_in_for_group` word, standing in for
    /// `name`'s group, is still to come (#5620): the trigger it `follows`
    /// ran within its `within`, the word has not run since, no window for it
    /// closed without it since it last ran ([`Engine`]'s `word_windows`),
    /// and nothing it can see would drop the word (off, snoozed, its day's
    /// most run, resting). Only for another skill of its own `[budget]`
    /// group, never for a warning, never from a pushed one
    /// ([`stands_in_holds`]). None on a lamp without such a skill, so there
    /// nothing changes.
    fn stood_in_by(&self, name: &str, now_us: u64) -> Option<&str> {
        let ran = |skill: &str, index: usize| {
            self.watches
                .get(&(skill.to_owned(), index))
                .and_then(|watch| watch.ran_us)
        };
        let day = day_of(self.clock, now_us);
        let held = self.skills.iter().find(|skill| skill.name == name)?;
        self.skills.iter().find_map(|skill| {
            if !stands_in_holds(skill, held)
                || self
                    .word_windows
                    .get(&skill.name)
                    .is_some_and(|windows| *windows >= 2)
                || self.off.contains(&skill.name)
                || self
                    .snoozed
                    .get(&skill.name)
                    .is_some_and(|until| now_us < *until)
                || skill.most_a_day.is_some_and(|most| {
                    self.day_runs
                        .get(&skill.name)
                        .is_some_and(|(on, count)| *on == day && *count >= most)
                })
                || self
                    .nudges
                    .get(&skill.name)
                    .is_some_and(|resting| now_us < resting.resting_until_us)
            {
                return None;
            }
            skill
                .triggers
                .iter()
                .enumerate()
                .find_map(|(index, trigger)| {
                    let (other, within_us) = trigger.follows.as_ref()?;
                    if !trigger.stands_in_for_group {
                        return None;
                    }
                    let at = skill
                        .triggers
                        .iter()
                        .position(|named| named.name.as_ref() == Some(other))?;
                    let focused = ran(&skill.name, at)?;
                    (now_us.saturating_sub(focused) <= *within_us
                        && ran(&skill.name, index).is_none_or(|word| word < focused))
                    .then_some(skill.name.as_str())
                })
        })
    }

    /// Where a `yields_to` chance stands now ([`Yield`]).
    fn yield_state(&self, (name, trigger): &(String, String), now_us: u64) -> Yield {
        let Some(moment) = self.local_moment(now_us) else {
            return Yield::No;
        };
        if self.rested_day.and_then(|day| day.checked_add(1)) != Some(moment.day) {
            return Yield::No;
        }
        let Some(skill) = self.skills.iter().find(|skill| &skill.name == name) else {
            return Yield::No;
        };
        let Some((index, window, days)) = skill
            .triggers
            .iter()
            .enumerate()
            .find(|(_, other)| other.name.as_ref() == Some(trigger) && other.once_per_day)
            .and_then(|(index, other)| Some((index, other.during.as_ref()?, other.days)))
        else {
            return Yield::No;
        };
        // Not one of its days (#6066), its greeting does not come today.
        let Some(day) = window
            .contains(moment.minute)
            .then(|| window.occurrence_day(moment.day, moment.minute))
            .flatten()
            .filter(|day| days.is_none_or(|days| days.contains(*day)))
        else {
            return Yield::No;
        };
        let judged = self.judged.get(&(name.clone(), trigger.clone()));
        if let Some((on, Some(at_us))) = judged
            && *on == day
        {
            return Yield::Fired(*at_us);
        }
        // Claimed on disk and not in this run's memory: taken before a
        // restart. A face here since is no news to an `appears` trigger,
        // and one that comes later is greeted as on any day.
        if self.daily_faulted
            || self
                .daily
                .as_ref()
                .is_none_or(|journal| journal.claimed(name, trigger, day))
        {
            return Yield::No;
        }
        let dropped = judged.is_some_and(|(on, _)| *on == day);
        // What cannot take its chance is not waited for: off, snoozed, or a
        // run that would not act.
        let acts = self.skip_ask
            || self.ask_policy
            || skill.kind == SkillKind::Addon
            || skill.permissions.grants("sleep");
        let able = acts
            && !self.off.contains(name)
            && self.snoozed.get(name).is_none_or(|until| now_us >= *until);
        // Waited for only while its trigger holds with its chance still to
        // come, in its `for` or its `wait` (the reviewer's P2 on #2757): a
        // face it never holds for is not waited for until 11:00.
        let holding = self
            .watches
            .get(&(name.clone(), index))
            .filter(|watch| !watch.spent && !watch.disarmed)
            .and_then(|watch| watch.since_us);
        match holding {
            Some(since_us) if able && !dropped => Yield::Pending { since_us, day },
            _ => Yield::Open(day),
        }
    }

    /// The skills turned off are kept in `dir` (`--state-dir`), one line
    /// each in [`OFF_FILE`], its skill's name and nothing else, and read
    /// from it now ([`read_names`]): off stays off across a restart, a
    /// snooze does not. The names read are returned. Without it, off lasts
    /// until the program stops.
    pub fn keep_off_in(&mut self, dir: &Path) -> Result<Vec<String>, String> {
        let file = dir.join(OFF_FILE);
        self.off = read_names(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        self.off_file = Some(file);
        // The owner's seen_more yeses beside it, kept across a restart: one
        // that can't be read gives none.
        let more = dir.join(SEEN_MORE_FILE);
        self.seen_more = read_names(&more).unwrap_or_else(|error| {
            eprintln!(
                "pai-skills: the seen_more yeses not read from {}: {error}",
                more.display()
            );
            BTreeSet::new()
        });
        journal::hide(self.seen_more.iter().map(String::as_str));
        self.carry_posture_once(dir);
        Ok(self.off.iter().cloned().collect())
    }

    /// The [`CARRIED_POSTURE`] carry, made once for a state folder: when
    /// [`CARRIED_FILE`] in `dir` does not name it, an off of Sit back
    /// also turns `posture` off (kept in the off file), its snooze is
    /// carried now and again once the holds are read back, and the name is
    /// kept in [`CARRIED_FILE`] whether anything was carried or not, but
    /// not when the off it carried could not be kept, so the next load
    /// carries again. The file not read, nothing is carried.
    fn carry_posture_once(&mut self, dir: &Path) {
        let file = dir.join(CARRIED_FILE);
        let mut carried = match read_names(&file) {
            Ok(carried) => carried,
            Err(error) => {
                eprintln!(
                    "pai-skills: the carries made not read from {}, so none is made: {error}",
                    file.display()
                );
                return;
            }
        };
        if carried.contains(CARRIED_POSTURE) {
            return;
        }
        let mut kept = true;
        if self.off.contains(CARRIED_POSTURE_FROM) && self.off.insert(CARRIED_POSTURE.to_owned()) {
            eprintln!(
                "pai-skills: posture is off as sit-back was, carried once from before posture was its own skill"
            );
            kept = self.keep_off();
        }
        self.posture_carry = true;
        self.carry_posture_snooze();
        // An off not kept is carried again at the next load (Friday's P3 on
        // #8377): the name is kept only once every write the carry needed
        // was made.
        if !kept {
            eprintln!(
                "pai-skills: posture's carried off not kept, so the carry is made again at the next start"
            );
            return;
        }
        carried.insert(CARRIED_POSTURE.to_owned());
        if let Err(error) = keep_names(&file, &carried) {
            eprintln!(
                "pai-skills: the carries made not kept in {}: {error}",
                file.display()
            );
        }
    }

    /// Sit back's snooze, and its `[stop.done]` rest, given to `posture` as
    /// well (the later of the two kept, as a snooze read back is), for the
    /// [`CARRIED_POSTURE`] carry.
    fn carry_posture_snooze(&mut self) {
        let Some(&until) = self.snoozed.get(CARRIED_POSTURE_FROM) else {
            return;
        };
        if self.off.contains(CARRIED_POSTURE) {
            return;
        }
        let kept = self
            .snoozed
            .entry(CARRIED_POSTURE.to_owned())
            .or_insert(until);
        *kept = (*kept).max(until);
        if *kept == until && self.done_until.get(CARRIED_POSTURE_FROM) == Some(&until) {
            self.done_until.insert(CARRIED_POSTURE.to_owned(), until);
        }
        eprintln!(
            "pai-skills: posture is snoozed as sit-back was, carried once from before posture was its own skill"
        );
    }

    /// The owner's yeses to hearing [`SEEN_MORE_TOPIC`] read again from
    /// [`SEEN_MORE_FILE`] beside the off file, which the app's
    /// `skills.seen_more` changes there ([`package::seen_more`]), as the
    /// off file is read again: `None` when they did not change, or can't be
    /// read (kept as they were). A skill whose yes was taken back lets go
    /// at once of what it held on the topic: its `[[while]]` clocks on it
    /// begin again, and a trigger on it no longer holds, a run held until it
    /// ends being ended (the runs returned).
    pub fn reread_seen_more(&mut self) -> Option<Vec<Run>> {
        let file = self.off_file.as_ref()?.with_file_name(SEEN_MORE_FILE);
        let yes = match read_names(&file) {
            Ok(yes) if yes != self.seen_more => yes,
            Ok(_) => return None,
            Err(error) => {
                eprintln!(
                    "pai-skills: the seen_more yeses not read again from {}: {error}",
                    file.display()
                );
                return None;
            }
        };
        let desk = self.desk_noticing;
        Some(self.hearing_changed(yes, desk))
    }

    /// The owner's desk-noticing yes as it now stands ([`DESK_NOTICING_YES`],
    /// [`desk_noticing_yes`]): while it does, [`SEEN_PRODUCT`] hear
    /// [`SEEN_MORE_TOPIC`]. `None` when it did not change; taken back (a
    /// forget's too), the runs ended, as [`Engine::reread_seen_more`]'s.
    pub fn set_desk_noticing(&mut self, yes: bool) -> Option<Vec<Run>> {
        if yes == self.desk_noticing {
            return None;
        }
        let kept = self.seen_more.clone();
        Some(self.hearing_changed(kept, yes))
    }

    /// The skills hearing [`SEEN_MORE_TOPIC`] now by the `seen_more` yeses
    /// `kept` and the desk-noticing yes `desk`: a skill that no longer hears
    /// it lets go of what it held on the topic (the runs returned).
    fn hearing_changed(&mut self, kept: BTreeSet<String>, desk: bool) -> Vec<Run> {
        journal::hide(kept.iter().map(String::as_str));
        let before = self.hearing_more();
        self.seen_more = kept;
        self.desk_noticing = desk;
        let after = self.hearing_more();
        let taken: BTreeSet<String> = before.difference(&after).cloned().collect();
        // A yes given: a later no is said again.
        self.seen_more_said.retain(|name| !after.contains(name));
        let mut ends = Vec::new();
        for skill in self
            .skills
            .iter()
            .filter(|skill| taken.contains(&skill.name))
        {
            for (index, condition) in skill.conditions.iter().enumerate() {
                if condition.topic == SEEN_MORE_TOPIC {
                    self.holding.remove(&(skill.name.clone(), index));
                }
            }
            for (index, trigger) in skill.triggers.iter().enumerate() {
                if trigger.topic != SEEN_MORE_TOPIC {
                    continue;
                }
                if let Some(watch) = self.watches.get_mut(&(skill.name.clone(), index)) {
                    if std::mem::take(&mut watch.open) {
                        ends.push(Run {
                            held: None,
                            generation: None,
                            skill: skill.name.clone(),
                            events: Vec::new(),
                            calls: vec![Call::Ends],
                            ask: None,
                            queue: false,
                            from: None,
                        });
                    }
                    watch.since_us = None;
                    watch.last_held_us = None;
                }
            }
        }
        ends
    }

    /// The skills loaded that hear [`SEEN_MORE_TOPIC`] now.
    fn hearing_more(&self) -> BTreeSet<String> {
        self.skills
            .iter()
            .filter(|skill| hears_more_with(&self.seen_more, self.desk_noticing, skill))
            .map(|skill| skill.name.clone())
            .collect()
    }

    /// Whether `skill` hears [`SEEN_MORE_TOPIC`]: with the owner's yes kept
    /// for its name ([`SEEN_MORE_FILE`]), a core skill's too, or, for one
    /// of [`SEEN_PRODUCT`] loaded as core and not pushed, while the
    /// desk-noticing yes stands ([`Engine::set_desk_noticing`]).
    pub fn hears_more(&self, skill: &str) -> bool {
        self.seen_more.contains(skill)
            || (self.desk_noticing
                && self
                    .skills
                    .iter()
                    .any(|loaded| loaded.name == skill && desk_covers(loaded)))
    }

    /// The skills turned off read again from where they are kept, which
    /// the app's off and on change there ([`package::turn`], #2815): true
    /// when they changed. Kept as they were when the file can't be read.
    pub fn reread_off(&mut self) -> bool {
        let Some(file) = &self.off_file else {
            return false;
        };
        match read_names(file) {
            Ok(off) if off != self.off => {
                self.off = off;
                true
            }
            Ok(_) => false,
            Err(error) => {
                eprintln!(
                    "pai-skills: the skills off not read again from {}: {error}",
                    file.display()
                );
                false
            }
        }
    }

    /// The skills turned off, written whole where they are kept
    /// ([`keep_names`]). False when they are not kept, or could not be.
    fn keep_off(&self) -> bool {
        let Some(file) = &self.off_file else {
            return false;
        };
        let kept = keep_names(file, &self.off);
        if let Err(error) = &kept {
            eprintln!(
                "pai-skills: the skills off not kept in {}: {error}",
                file.display()
            );
        }
        kept.is_ok()
    }

    /// Whether `skill` is snoozed at `now_us` or turned off.
    pub fn stopped(&self, skill: &str, now_us: u64) -> bool {
        self.off.contains(skill) || self.snoozed.get(skill).is_some_and(|until| now_us < *until)
    }

    /// Each skill sharing a `[stop]` function with its `[stop] kind`, if it
    /// declares one ([`STOP_KIND`]).
    fn stop_kinds(&self, sharing: &[String]) -> Vec<(String, Option<String>)> {
        sharing
            .iter()
            .map(|name| {
                let kind = self
                    .skills
                    .iter()
                    .find(|skill| skill.name == *name)
                    .and_then(|skill| skill.stop.as_ref())
                    .and_then(|stop| stop.kind.clone());
                (name.clone(), kind)
            })
            .collect()
    }

    /// A call of a `[stop]` function: `snooze`, `off` or `on` for its skill,
    /// and the words for the model to pass on, as the note of a tool's say.
    /// Shared by a group's skills (#1685), it stops the one of them that
    /// started or was asked last, or with `all` (or none of them yet) every
    /// one of them, or with a kind (#6543) the ones of that kind, and the
    /// words say which.
    fn stop(
        &mut self,
        sharing: &[String],
        function: &str,
        args: &Value,
        now_us: u64,
    ) -> Result<Run, String> {
        const HOW: &str = "Say how: snooze, off or on.";
        let shared = sharing.len() > 1;
        let kinds = self.stop_kinds(sharing);
        // A kind is taken only where the tools file offers one: a shared
        // stop one of whose skills declares a `[stop] kind`.
        let kinded = shared && kinds.iter().any(|(_, kind)| kind.is_some());
        // A kind is a word, or (#7473, the voice reading the person's own
        // words, "the water and eye nudges") a list of them, each its kind.
        fn kind_words(given: &Value) -> Option<Vec<&str>> {
            match given {
                Value::String(one) => Some(vec![one.as_str()]),
                Value::Array(many) if !many.is_empty() => many.iter().map(Value::as_str).collect(),
                _ => None,
            }
        }
        let (how, all, kind) = match args {
            Value::Object(given)
                if given.keys().all(|key| {
                    key == STOP_CHOICE
                        || (shared && key == STOP_ALL)
                        || (kinded && key == STOP_KIND)
                }) && given.get(STOP_ALL).is_none_or(Value::is_boolean)
                    && given
                        .get(STOP_KIND)
                        .is_none_or(|kind| kind_words(kind).is_some()) =>
            {
                (
                    given.get(STOP_CHOICE).and_then(Value::as_str),
                    given.get(STOP_ALL).and_then(Value::as_bool) == Some(true),
                    given.get(STOP_KIND).and_then(kind_words),
                )
            }
            _ => (None, false, None),
        };
        // A `[stop.done]` way of a skill sharing the function is a way too.
        let a_done_way = |how: &str| {
            self.skills.iter().any(|skill| {
                sharing.contains(&skill.name)
                    && skill
                        .stop
                        .as_ref()
                        .and_then(|stop| stop.done.as_ref())
                        .is_some_and(|done| done.how == how)
            })
        };
        if !how.is_some_and(|how| matches!(how, "snooze" | "off" | "on") || a_done_way(how)) {
            return Err(HOW.into());
        }
        // One kind named (#6543): the skills of that kind only, by their
        // `[stop] kind`, or by their name when no declared kind is it (so a
        // kind that is another skill's name stops only the kind); a kind
        // none of them is changes nothing, and the model is told the kinds
        // there are.
        let kind: Option<Vec<&str>> = kind.map(|kinds| kinds.into_iter().map(str::trim).collect());
        // An empty kind is refused, not read as none (the voice read on
        // #7473): the person named one, so the last one or every one is not
        // stopped in its place.
        let words = || {
            let mut words: Vec<&str> = Vec::new();
            for (skill, declared) in &kinds {
                let word = declared.as_deref().unwrap_or(skill);
                if !words.contains(&word) {
                    words.push(word);
                }
            }
            words.join(", ")
        };
        if kind.as_ref().is_some_and(|kinds| kinds.contains(&"")) {
            return Err(format!(
                "Nothing changed: the kind is empty. The kinds are {}; or leave the kind out.",
                words()
            ));
        }
        // Each kind's skills. A kind none of them is changes nothing when it
        // is the only one asked; in a list beside kinds they are, it is
        // left out and the rest are stopped, the words naming only those
        // (the second HOLD's P3 on #7473: a stale kind in the tools file).
        let of_kind = |kind: &str| -> Vec<String> {
            let kind = stop_kind_folded(kind);
            let of = |by_name: bool| -> Vec<String> {
                kinds
                    .iter()
                    .filter(|(skill, declared)| {
                        let word = if by_name {
                            Some(skill)
                        } else {
                            declared.as_ref()
                        };
                        word.is_some_and(|word| stop_kind_folded(word) == kind)
                    })
                    .map(|(skill, _)| skill.clone())
                    .collect()
            };
            let declared = of(false);
            if declared.is_empty() {
                of(true)
            } else {
                declared
            }
        };
        if let Some(asked) = &kind
            && asked.iter().all(|kind| of_kind(kind).is_empty())
            && let Some(kind) = asked.first()
        {
            return Err(format!(
                "Nothing changed: none of these is {kind:?}. The kinds are {}; or leave the kind out.",
                words()
            ));
        }
        let named: Option<Vec<String>> = kind.as_ref().map(|kinds| {
            let mut named: Vec<String> = Vec::new();
            for skill in kinds.iter().flat_map(|kind| of_kind(kind)) {
                if !named.contains(&skill) {
                    named.push(skill);
                }
            }
            named
        });
        let group = self
            .skills
            .iter()
            .find(|skill| skill.name == sharing[0])
            .and_then(|skill| {
                skill
                    .stop
                    .as_ref()
                    .and_then(|stop| stop.group.as_deref())
                    .or_else(|| skill.budget.as_ref().map(|(group, _)| group.as_str()))
            })
            .map(str::to_owned);
        let last = sharing
            .iter()
            .filter_map(|skill| self.group_ran.get(skill).map(|at| (*at, skill)))
            .max()
            .map(|(_, skill)| skill.clone())
            .filter(|_| shared && !all);
        let targets: Vec<String> = match &named {
            Some(named) => named.clone(),
            None => last.map_or_else(|| sharing.to_vec(), |one| vec![one]),
        };
        // The journal's line names each stopped skill's declared kind (else
        // its name), never the kind as the model sent it: a variant ("seen
        // drink", "Seen-Eat") is no hidden name (the RL HOLD on #10750).
        let journaled;
        let args = match (&named, args) {
            (Some(_), Value::Object(given)) => {
                let mut given = given.clone();
                let words: Vec<&str> = kinds
                    .iter()
                    .filter(|(skill, _)| targets.contains(skill))
                    .map(|(skill, declared)| declared.as_deref().unwrap_or(skill))
                    .collect();
                given.insert(STOP_KIND.into(), json!(words));
                journaled = Value::Object(given);
                &journaled
            }
            _ => args,
        };
        // What the person hears it is about: "these" for a skill's own, else
        // the one by its name, the kind named, or the group's.
        // A `[stop.done]` way rests only the skills that declare it, each
        // for its `for` from now, whichever came last and with or without
        // `all`; a longer snooze already there is kept.
        let done: Vec<(String, u64)> = self
            .skills
            .iter()
            .filter(|skill| sharing.contains(&skill.name))
            .filter_map(|skill| {
                let done = skill.stop.as_ref()?.done.as_ref()?;
                (how == Some(done.how.as_str())).then(|| (skill.name.clone(), done.for_us))
            })
            .collect();
        if let Some((first, for_us)) = done.first() {
            for (skill, for_us) in &done {
                let until = now_us + for_us;
                let kept = self.snoozed.entry(skill.clone()).or_insert(until);
                *kept = (*kept).max(until);
                if *kept == until {
                    self.done_until.insert(skill.clone(), until);
                } else {
                    self.done_until.remove(skill);
                }
            }
            let minutes = for_us / 60_000_000;
            let note = format!(
                "Done: no {} nudge for the next {minutes} minutes. Answer them as you would; no need to mention it.",
                first.replace('-', " ")
            );
            return Ok(Run {
                skill: first.clone(),
                events: vec![event(
                    first,
                    SkillStage::Triggered,
                    format!("the model called {function} with {args}, for {done:?}"),
                    None,
                )],
                calls: vec![Call::Say(note)],
                ask: None,
                queue: false,
                from: None,
                generation: None,
                held: None,
            });
        }
        // Each stopped skill by its `[stop] kind`, else its name, so the
        // words name exactly what changed (#7473: on lamp-06c1 "the rest
        // your eyes nudges" was said back as "the water nudges and the
        // rest", and the last one alone as "no nudges at all").
        let some = shared && (named.is_some() || targets.len() < sharing.len());
        let these = if !shared {
            "these".to_owned()
        } else if some {
            let mut said: Vec<String> = Vec::new();
            for (skill, declared) in kinds.iter().filter(|(skill, _)| targets.contains(skill)) {
                let word = declared
                    .as_deref()
                    .unwrap_or(skill)
                    .replace(['-', '_'], " ");
                if !said.contains(&word) {
                    said.push(word);
                }
            }
            let said = match said.split_last() {
                Some((last, [])) => last.clone(),
                Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
                None => String::new(),
            };
            format!("the {said} nudges")
        } else {
            format!("the {} nudges", group.as_deref().unwrap_or("wellbeing"))
        };
        // Only some of them: the others are said to be as they were, so the
        // reply never says every nudge changed.
        let only = if some && targets.len() < sharing.len() {
            " Only those: every other nudge is as it was, so never say all of them."
        } else {
            ""
        };
        // What the app turned since is kept: read again before writing.
        if matches!(how, Some("off" | "on")) {
            self.reread_off();
        }
        let note = match how {
            Some("snooze") => {
                let until = next_morning_us(self.clock, now_us);
                for skill in &targets {
                    self.snoozed.insert(skill.clone(), until);
                    self.done_until.remove(skill);
                }
                format!(
                    "Done: none of {these} until tomorrow morning.{only} Tell them so in a few words."
                )
            }
            Some("off") => {
                for skill in &targets {
                    self.snoozed.remove(skill);
                    self.done_until.remove(skill);
                    self.off.insert(skill.clone());
                }
                if self.keep_off() {
                    format!(
                        "Done: none of {these} until they ask for them again.{only} Tell them so in a few words."
                    )
                } else {
                    format!(
                        "Done, but only until the lamp restarts: none of {these} until then, or until they ask for them again.{only} Tell them so in a few words."
                    )
                }
            }
            Some("on") => {
                let mut changed = false;
                for skill in &targets {
                    self.snoozed.remove(skill);
                    self.done_until.remove(skill);
                    changed |= self.off.remove(skill);
                }
                if changed {
                    self.keep_off();
                }
                let these = if shared { these } else { "these".to_owned() };
                format!("Done: {these} come again as before.{only} Tell them so in a few words.")
            }
            _ => return Err(HOW.into()),
        };
        Ok(Run {
            held: None,
            skill: targets[0].clone(),
            events: vec![event(
                &targets[0],
                SkillStage::Triggered,
                format!("the model called {function} with {args}, for {targets:?}"),
                None,
            )],
            calls: vec![Call::Say(note)],
            ask: None,
            queue: false,
            from: None,
            generation: None,
        })
    }

    /// Ask the Policy's gate (#958, `pai-policy --gate`) on `skills/ask`
    /// and act only on its `say_now` (`PAI_SKILLS_ASK=policy`).
    pub fn asking_the_policy(mut self) -> Self {
        self.ask_policy = true;
        self
    }

    /// Without a writable journal, once-per-day triggers stay quiet.
    /// Explicitly installing a journal clears a latched daily storage fault.
    pub fn with_daily_journal(mut self, journal: daily::Journal) -> Self {
        self.daily = Some(journal);
        self.daily_faulted = false;
        self
    }

    /// The local time is known: at `now_us` on the engine's clock it is
    /// `unix_ms`, `utc_offset_minutes` east of UTC. Told again as often as
    /// wanted, so a wall clock set late (by NTP) is followed. Until then, a
    /// skill with quiet hours never starts itself. This is a trusted clock
    /// injection for embedded callers/replays; live hosts use
    /// [`Engine::clock_in_with_trust`] with their clock's current evidence.
    pub fn clock(&mut self, utc_offset_minutes: i32, now_us: u64, unix_ms: u64) {
        self.clock = Some((utc_offset_minutes, now_us, unix_ms));
        self.daily_clock_trusted = true;
    }

    /// [`Engine::clock`] in `local`, with its offset at `unix_ms` (#1384): a
    /// zone's changes with summer time, so quiet hours stay at the same clock
    /// hours across one, which a fixed offset can't do.
    pub fn clock_in(&mut self, local: &pai_local_time::LocalTime, now_us: u64, unix_ms: u64) {
        self.clock(local.offset_minutes_at(unix_ms), now_us, unix_ms);
    }

    /// Whether a resting skill's run was noticed, from what the bus says,
    /// within its while (#1685): a face turned to the lamp (`facing`), the
    /// largest face moved ([`NOTICED_MOVE`] of the picture across or down,
    /// or [`NOTICED_SIZE`] of its height nearer or farther: leaning in,
    /// sitting back, turning to it), or anything heard (`voice/heard`, its
    /// words never kept). Nobody in the newest faces of its while counts
    /// too: they got up.
    fn notice(&mut self, topic: &str, value: &Value, now_us: u64) {
        let open = |nudge: &Nudge| !nudge.judged && now_us <= nudge.at_us + nudge.within_us;
        if topic == Speech::TOPICS[0] {
            if value["text"]
                .as_str()
                .is_some_and(|text| !text.trim().is_empty())
            {
                for nudge in self.nudges.values_mut().filter(|nudge| open(nudge)) {
                    nudge.noticed = true;
                }
            }
            return;
        }
        // The eyes' own word on the person at the desk (#1678), when they
        // say it: standing up and leaving is noticing; so is any change of
        // what they are doing from what it was as the run began (looking up
        // from the page, leaning in or back), and away is gone.
        if topic == StoodUp::TOPIC {
            for nudge in self.nudges.values_mut().filter(|nudge| open(nudge)) {
                nudge.noticed = true;
            }
            return;
        }
        if topic == RoomActivity::TOPIC {
            let Ok(activity) = serde_json::from_value::<RoomActivity>(value.clone()) else {
                return;
            };
            for nudge in self.nudges.values_mut().filter(|nudge| open(nudge)) {
                if activity.state == Activity::Away {
                    nudge.gone = true;
                } else if nudge.activity.is_some_and(|was| was != activity.state) {
                    nudge.noticed = true;
                }
            }
            return;
        }
        if topic != Faces::TOPIC {
            return;
        }
        let Ok(faces) = serde_json::from_value::<Faces>(value.clone()) else {
            return;
        };
        let facing = faces.faces.iter().any(|face| face.facing == Some(true));
        let now = largest_face(value);
        for nudge in self.nudges.values_mut().filter(|nudge| open(nudge)) {
            nudge.gone = faces.faces.is_empty();
            let moved = match (nudge.face, now) {
                (Some(was), Some(now)) => {
                    (now[0] - was[0]).abs() >= NOTICED_MOVE
                        || (now[1] - was[1]).abs() >= NOTICED_MOVE
                        || (now[2] - was[2]).abs() >= NOTICED_SIZE * was[2]
                }
                _ => false,
            };
            if facing || moved {
                nudge.noticed = true;
            }
        }
    }

    /// Each resting skill's run whose while is over: noticed, or nobody in
    /// view as it ended (they got up), and the count of runs unnoticed in a
    /// row begins again; else it grows, and at its skill's `after_ignored`
    /// the skill rests until the next morning ([`MORNING`], local).
    fn judge_nudges(&mut self, now_us: u64) {
        let clock = self.clock;
        for nudge in self.nudges.values_mut() {
            if nudge.judged || now_us <= nudge.at_us + nudge.within_us {
                continue;
            }
            nudge.judged = true;
            if nudge.noticed || nudge.gone {
                nudge.ignored = 0;
                continue;
            }
            nudge.ignored += 1;
            if nudge.ignored >= nudge.after {
                nudge.ignored = 0;
                nudge.resting_until_us = next_morning_us(clock, now_us);
            }
        }
    }

    /// A run asked of the Policy was made at `now_us`, its answer `say_now`
    /// and its trigger still holding: with `[rest]`, whether it is noticed
    /// is watched for from now (#1685). Without the Policy asked, a run is
    /// watched for as it is started.
    pub fn made(&mut self, skill: &str, now_us: u64) {
        if let Some(skill) = self.skills.iter().find(|known| known.name == skill) {
            if skill.rest.is_some()
                && let Some(spent) = self.unwritten.get_mut(&skill.name)
            {
                spent.nudge = Some(self.nudges.get(&skill.name).copied());
            }
            nudged(&mut self.nudges, seen!(self, skill), skill, now_us);
            if skill.reads_a_service() {
                read_made(&mut self.reads, self.clock, &skill.name, now_us);
            }
        }
    }

    /// `skill`'s run is done (the program's `done`): a read's next chance
    /// waits only for its local day ([`Engine::reads`]).
    pub fn done(&mut self, skill: &str) {
        if let Some(read) = self.reads.get_mut(skill) {
            read.under_way = false;
        }
    }

    /// `skill`'s last run said nothing (its say never begun: expired,
    /// refused or not reached): with `[budget] give_back_unsaid` named by
    /// any member of its group, that run's place in the group's hour, and
    /// its gap, are given back, so a nudge the person never heard does not
    /// hold back the next (#5207, Fourteen's finding on #5208). The day's
    /// `most_a_day` and `[rest]` count it as before. The group's name when
    /// given back.
    ///
    /// A skill in no `[budget]` group with a `[stop] group` (#7401, the
    /// seen reactions) gives back all its start spent, as an unsent write
    /// does ([`Engine::unwritten`], #6543): its trigger's `cooldown` (the
    /// per-kind rest counts from a line heard), and a run never heard is no
    /// longer the one that came last for its `[stop]`, so a "stop that"
    /// stops the remark they heard. A trigger held a `for` (the wellbeing
    /// nudges' sitting, Sit back's lean) or held on a value with no rearm
    /// (Posture's region, the Reviewer-lead's HOLD on #8377) keeps its
    /// chance too: the line comes at the trigger's next message while it
    /// holds, not only after it leaves (the Reviewer-lead's P2 on #8868); a
    /// trigger on a rise or with a rearm (the seen reactions) has had it,
    /// as before. None is said.
    pub fn unsaid(&mut self, skill: &str, now_us: u64) -> Option<String> {
        self.give_back_apart_day(skill);
        let known = self.skills.iter().find(|known| known.name == skill)?;
        let Some((group, _)) = known.budget.as_ref() else {
            stop_group(known)?;
            let held = self
                .unwritten
                .get(skill)
                .and_then(|spent| known.triggers.get(spent.index))
                .is_some_and(|trigger| {
                    trigger.for_us > 0 || (trigger.when == When::Present && !trigger.rearm)
                });
            // Only the member's counted nudge, the start its group's
            // `apart` mark holds, frees its own hour when never heard:
            // never a `follows` word (Sit back's thanks; Thirteen's P2-1
            // on #9062).
            let own_nudge = known.apart.as_ref().is_some_and(|(group, _)| {
                let at = self.unwritten.get(skill).map(|spent| spent.at_us);
                self.apart_ran
                    .get(group)
                    .is_some_and(|(last, ran)| last == skill && Some(*ran) == at)
            });
            // A line never heard keeps its group's `apart` mark (Twelve's
            // HOLD on #8868, rule 8): another member still waits its minute
            // after this try, so unheard nudges due together retry a minute
            // apart, never in a burst; the mark never holds the retry of
            // the member that set it, which waits only [`UNHEARD_RETRY_US`].
            if self.give_back(skill, !held) {
                eprintln!("pai-skills: {skill}'s line was never heard: its cooldown is given back");
                if held {
                    self.unheard_until
                        .insert(skill.to_owned(), now_us + UNHEARD_RETRY_US);
                }
                if own_nudge {
                    self.unheard_own.insert(skill.to_owned());
                }
            } else if let Some(ran) = self.unsaid_from.remove(skill)
                && self.group_ran.get(skill) == Some(&ran)
            {
                self.group_ran.remove(skill);
            }
            return None;
        };
        let group = group.clone();
        let gives_back = self.skills.iter().any(|other| {
            other.budget_gives_back
                && other
                    .budget
                    .as_ref()
                    .is_some_and(|(named, _)| *named == group)
        });
        if !gives_back {
            return None;
        }
        // Only while the run that spent the hour is the skill's latest.
        let ran = self.unsaid_from.remove(skill)?;
        if now_us.saturating_sub(ran) >= HOUR_US {
            return None;
        }
        let began = self.group_runs.get_mut(&group)?;
        let at = began.iter().position(|at| *at == ran)?;
        began.remove(at);
        if self.group_ran.get(skill) == Some(&ran) {
            self.group_ran.remove(skill);
        }
        Some(group)
    }

    /// `skill`'s last run said nothing while the privacy slide was closed or
    /// the lamp muted (the program's reading, as the seen reactions'
    /// `drops_kept` is told it): a member of an `apart` group (#9053, the 14
    /// wellbeing lines) lets this time pass, as if it was heard. Its start
    /// stands: its trigger's chance is spent and its `cooldown` counts from
    /// this try, nothing is given back and there is no
    /// [`UNHEARD_RETRY_US`] retry, so it comes next at its own timer, never
    /// once the slide opens (our person, 30 Nov: "if it pass because of
    /// privacy slide or anything, let it pass"; "we dont need to ask user to
    /// stand up, after the privacy slide"). Its group's `apart` mark stays,
    /// as for any line never heard. A run never heard is no longer the one
    /// that came last for its `[stop]`. Whether it was let pass: a skill in
    /// no `apart` group is not, and its unheard line is told
    /// [`Engine::unsaid`] or [`Engine::unwritten`] as before.
    pub fn let_pass(&mut self, skill: &str) -> bool {
        if !self
            .skills
            .iter()
            .any(|known| known.name == skill && known.apart.is_some())
        {
            return false;
        }
        self.give_back_apart_day(skill);
        self.unwritten.remove(skill);
        self.unheard_until.remove(skill);
        self.unheard_own.remove(skill);
        if let Some(ran) = self.unsaid_from.remove(skill)
            && self.group_ran.get(skill) == Some(&ran)
        {
            self.group_ran.remove(skill);
        }
        true
    }

    /// `skill`'s latest line, never heard (unsaid, let pass or unwritten),
    /// gives its place in its `apart` group's day back (#9053): the day's
    /// most counts lines a person may have heard, so a line retried after
    /// 30 s, or one behind the privacy slide, is counted once at most.
    /// Only while that day lasts; once a skill's.
    fn give_back_apart_day(&mut self, skill: &str) {
        let Some((group, at)) = self.apart_day_from.remove(skill) else {
            return;
        };
        let day = day_of(self.clock, at);
        if let Some((on, count)) = self.group_day.get_mut(&apart_day_key(&group))
            && *on == day
        {
            *count = count.saturating_sub(1);
        }
    }

    /// `skill`'s run was its write, told "not sent: waiting for the
    /// owner's yes" ([`service_write::waiting`]), or its note that may end
    /// unsaid was let go by the voice, never begun ([`ended_unsaid`],
    /// #6543): it did nothing, so what
    /// its start spent is given back (lamp-9adf, 12 Nov: an unapproved mail
    /// held an approved skill of its group back for the hour). Its place in
    /// its group's hour and its gap, its cooldown, its day's count for
    /// `most_a_day` and its `[rest]` watch are as before it started. Only
    /// this time its trigger holds has had its chance: it comes again the
    /// next time it holds, never at the trigger's next message. Whether
    /// anything was given back.
    pub fn unwritten(&mut self, skill: &str) -> bool {
        self.give_back(skill, true)
    }

    /// [`Engine::unwritten`], with this time's chance `spent` or kept: kept,
    /// the trigger may run again at its next message while it holds
    /// ([`Engine::unsaid`]).
    fn give_back(&mut self, skill: &str, spend: bool) -> bool {
        self.give_back_apart_day(skill);
        let Some(spent) = self.unwritten.remove(skill) else {
            return false;
        };
        if let Some(watch) = self.watches.get_mut(&(skill.to_owned(), spent.index))
            && watch.ran_us == Some(spent.at_us)
        {
            watch.ran_us = spent.ran_us;
            if spent.disarmed {
                watch.disarmed = false;
            }
            if watch.since_us == spent.since_us {
                watch.spent = spend;
                watch.unwritten = spend;
            }
        }
        match spent.day {
            Some(day) => self.day_runs.insert(skill.to_owned(), day),
            None => self.day_runs.remove(skill),
        };
        if let Some(group) = &spent.group
            && let Some(began) = self.group_runs.get_mut(group)
            && let Some(at) = began.iter().position(|at| *at == spent.at_us)
        {
            began.remove(at);
        }
        if let Some(group) = &spent.group
            && let Some((on, count)) = self.group_day.get_mut(group)
            && *on == day_of(self.clock, spent.at_us)
        {
            *count = count.saturating_sub(1);
        }
        if self.group_ran.get(skill) == Some(&spent.at_us) {
            match spent.group_ran {
                Some(at) => self.group_ran.insert(skill.to_owned(), at),
                None => self.group_ran.remove(skill),
            };
        }
        if self.unsaid_from.get(skill) == Some(&spent.at_us) {
            self.unsaid_from.remove(skill);
        }
        match spent.nudge {
            Some(Some(nudge)) => {
                self.nudges.insert(skill.to_owned(), nudge);
            }
            Some(None) => {
                self.nudges.remove(skill);
            }
            None => {}
        }
        true
    }

    /// `skill`'s run ended having done its part (a write sent, a note
    /// spoken): its start stands, and what [`Engine::unwritten`] would give
    /// back is forgotten, so a later run that ends unsaid without a start of
    /// its own (a queued `each` item) gives back nothing of this one.
    pub fn kept(&mut self, skill: &str) {
        self.unwritten.remove(skill);
        self.apart_day_from.remove(skill);
    }

    /// Whether a skill reads the privacy slide through a `drops_kept`
    /// `[[while]]` ([`Engine::privacy`]).
    pub fn reads_privacy(&self) -> bool {
        self.skills.iter().any(|skill| {
            skill
                .conditions
                .iter()
                .any(|condition| condition.drops_kept)
        })
    }

    /// The privacy slide, as the program read it from the bus's newest
    /// `voice/privacy` (the watches' own reading, `physical_muted`), told
    /// on a change only (#7668): pai-skills does not subscribe to the
    /// voice's 10 ms lease. Said to the skills as `voice/privacy` with
    /// `permitted` (open) or not (closed), a value that lasts until the
    /// next; closing drops every chance a `drops_kept` skill keeps.
    pub fn privacy(&mut self, closed: bool, now_us: u64) -> Vec<Run> {
        if !self.reads_privacy() || self.privacy_told == Some(closed) {
            return Vec::new();
        }
        self.privacy_told = Some(closed);
        let told = json!({ "permitted": !closed }).to_string();
        self.observe(PRIVACY_TOPIC, now_us, told.as_bytes(), None)
    }

    /// Until when `skill` rests after runs nobody noticed, if it does.
    pub fn resting_until(&self, skill: &str, now_us: u64) -> Option<u64> {
        self.nudges
            .get(skill)
            .map(|nudge| nudge.resting_until_us)
            .filter(|until| now_us < *until)
    }

    /// Sample the live clock without letting an unsynchronized date start
    /// daily/windowed work or approve a pending scheduled run. Losing trust
    /// immediately invalidates the previous scheduled sample, while ordinary
    /// quiet-hour checks keep using the raw clock.
    pub fn clock_in_with_trust(
        &mut self,
        local: &pai_local_time::LocalTime,
        now_us: u64,
        unix_ms: u64,
        trusted: bool,
    ) {
        self.clock_in(local, now_us, unix_ms);
        self.daily_clock_trusted = trusted;
    }

    /// Hosts need not query kernel time for ordinary skills or disabled
    /// routine definitions. This only describes the currently enabled set.
    pub fn needs_daily_clock(&self) -> bool {
        self.skills.iter().any(|skill| {
            skill.is_routine()
                || skill.triggers.iter().any(|trigger| {
                    trigger.topic == LOCAL_CLOCK_TOPIC
                        || trigger.during.is_some()
                        || trigger.once_per_day
                })
        })
    }

    /// Time passes with no message: a run held until its trigger ends ends
    /// when the trigger topic's newest value has expired (its header's
    /// `expires_ms`) or, naming no lifespan, when the topic has said nothing
    /// for [`SILENT_ENDS_US`]. Its spell is over with it.
    pub fn tick(&mut self, now_us: u64) -> Vec<Run> {
        self.judge_nudges(now_us);
        self.note_lowered(now_us);
        self.invalidate_changes(now_us);
        let mut runs = Vec::new();
        let moment = self.local_moment(now_us);
        for skill in &self.skills {
            for (index, trigger) in skill.triggers.iter().enumerate() {
                let Some(watch) = self.watches.get_mut(&(skill.name.clone(), index)) else {
                    continue;
                };
                let Some((_, at_us, lifespan_us)) = seen!(self, skill).get(&trigger.topic) else {
                    continue;
                };
                // Messages that do not know its field, passed over, are no
                // more than silence (#6592): counted from the first of them.
                let silent_us = now_us.saturating_sub(watch.unknown_us.unwrap_or(*at_us));
                let silent = silent_us >= lifespan_us.unwrap_or(SILENT_ENDS_US);
                let outside = out_of_window(trigger, moment.as_ref());
                if watch.open && (silent || outside.is_some()) {
                    if trigger.once_per_day
                        && let Some(since) = watch.since_us
                    {
                        let why = outside.unwrap_or_else(|| {
                            format!(
                                "went silent: nothing new on {} for {} s",
                                trigger.topic,
                                silent_us / 1_000_000
                            )
                        });
                        let held_us = watch.last_held_us.unwrap_or(now_us).saturating_sub(since);
                        runs.push(watch_reset(skill, trigger, held_us, why));
                    }
                    watch.open = false;
                    watch.since_us = None;
                    runs.push(Run {
                        held: None,
                        generation: None,
                        skill: skill.name.clone(),
                        events: Vec::new(),
                        calls: vec![Call::Ends],
                        ask: None,
                        queue: false,
                        from: None,
                    });
                }
            }
        }
        runs
    }

    /// A wall-clock sample drives clock triggers even in a silent room.
    /// There is no synthetic event when no skill uses the local clock.
    pub fn clock_tick(&mut self, now_us: u64) -> Vec<Run> {
        if !self.skills.iter().any(|skill| {
            skill
                .triggers
                .iter()
                .any(|trigger| trigger.topic == LOCAL_CLOCK_TOPIC)
        }) {
            return Vec::new();
        }
        let value = match self.local_moment(now_us) {
            Some(moment) => json!({"known": true, "day": moment.day, "minute": moment.minute}),
            None => json!({"known": false}),
        };
        self.observe(
            LOCAL_CLOCK_TOPIC,
            now_us,
            &serde_json::to_vec(&value).unwrap(),
            Some(500),
        )
    }

    /// Minutes since local midnight at `now_us`, if the local time is known.
    /// A `[history]` skill's calls, its note to the model followed by the
    /// lamp's record of who was at it over its `within` (#1685): each time
    /// of day when the local time is known, and how long ago.
    fn told_history(&self, skill: &Skill, calls: Vec<Call>, now_us: u64) -> Vec<Call> {
        let Some(history) = &skill.history else {
            return calls;
        };
        let record = self.visits.told(
            now_us,
            history.within_us,
            visits::when(now_us, |at_us| self.local_minute(at_us), &history.words),
            &history.words,
        );
        calls
            .into_iter()
            .map(|call| match call {
                Call::Say(note) => Call::Say(format!("{note}\n\n{record}")),
                other => other,
            })
            .collect()
    }

    /// A `knowledge` skill's calls (#5790): its note followed by the section
    /// the call's choice names (or its default), and whether each skill
    /// that section names is on this lamp now: installed and enabled, and
    /// not turned off or snoozed. One installed disabled is not among
    /// the engine's skills, so it is told as not on this lamp.
    fn told_knowledge(
        &self,
        skill: &Skill,
        calls: Vec<Call>,
        args: &Value,
        now_us: u64,
    ) -> Vec<Call> {
        let (Some(knowledge), Some(choice)) = (&skill.knowledge, &skill.choice) else {
            return calls;
        };
        let topic = args[&choice.name]
            .as_str()
            .or(choice.default.as_deref())
            .unwrap_or_default();
        let Some(section) = knowledge.section(topic) else {
            return calls;
        };
        let here = |name: &str| match self.skills.iter().find(|other| other.name == name) {
            None => knowledge::Here::Missing,
            Some(_) if self.stopped(name, now_us) => knowledge::Here::Off,
            Some(_) => knowledge::Here::On,
        };
        calls
            .into_iter()
            .map(|call| match call {
                Call::Say(note) => Call::Say(knowledge::told(&note, section, here)),
                other => other,
            })
            .collect()
    }

    fn local_minute(&self, now_us: u64) -> Option<u16> {
        self.clock.map(|clock| minute_at(clock, now_us))
    }

    /// New scheduled behavior needs a recent, plausible local clock.
    /// Existing quiet-hours semantics remain unchanged.
    fn local_moment(&self, now_us: u64) -> Option<daily::Moment> {
        trusted_moment(self.clock, self.daily_clock_trusted, now_us).map(|(moment, _)| moment)
    }

    /// The skills loaded again. A timed condition keeps when it began to
    /// hold only if it is the same condition as before. A run held until its
    /// trigger ends ends now, as at a normal end, if its skill is gone, no
    /// longer holds anything until its trigger ends, or no longer has that
    /// trigger (the same place in the skill on the same topic): nothing else
    /// would ever end it (the reviewer on #1066). Those ends are returned.
    /// Pending scheduled runs cannot be approved against new definitions.
    /// Their daily claims remain consumed; ordinary runs still revalidate.
    pub fn replace(&mut self, skills: Vec<Skill>) -> Vec<Run> {
        self.generation = Arc::new(());
        tell_the_journal(&skills);
        let old = std::mem::replace(
            &mut self.skills,
            skills.into_iter().filter(|skill| skill.enabled).collect(),
        );
        // A read's skill changed (its permissions mended, say) may try
        // again today: the program's once a day still says whether it
        // reads. A run under way stays so until it is done.
        for (name, read) in &mut self.reads {
            let before = old.iter().find(|skill| &skill.name == name);
            if before != self.skills.iter().find(|skill| &skill.name == name) {
                read.day = None;
            }
        }
        let mut ends = Vec::new();
        for ((name, index), watch) in &mut self.watches {
            if !watch.open {
                continue;
            }
            let topic = |skills: &[Skill]| {
                skills
                    .iter()
                    .find(|skill| &skill.name == name)
                    .filter(|skill| skill.holds_until_ends())
                    .and_then(|skill| skill.triggers.get(*index))
                    .map(|trigger| trigger.topic.clone())
            };
            let kept = topic(&self.skills);
            if kept.is_some() && kept == topic(&old) {
                continue;
            }
            watch.open = false;
            watch.since_us = None;
            ends.push(Run {
                held: None,
                generation: None,
                skill: name.clone(),
                events: Vec::new(),
                calls: vec![Call::Ends],
                ask: None,
                queue: false,
                from: None,
            });
        }
        ends.sort_by(|a, b| a.skill.cmp(&b.skill));
        // A list's items begin again from the topic's value kept here: what
        // is there at the reload is not news, and the next message, which is
        // the next change (`tasks/status` is published when it changes, and
        // its subscriber is kept through a reload), is compared with it (the
        // reviewer on #1042). With no value kept yet, the topic is new to the
        // program, and its first message, the bus's kept value, only says
        // what is there, as at the start.
        // A rise begins again too (#1684): an edit may have changed its
        // field or its while, and readings kept for another are not its.
        for ((name, index), watch) in &mut self.watches {
            watch.items = None;
            watch.readings = Readings::default();
            let unchanged = old
                .iter()
                .find(|skill| &skill.name == name)
                .zip(self.skills.iter().find(|skill| &skill.name == name))
                .is_some_and(|(before, after)| {
                    before.triggers.get(*index) == after.triggers.get(*index)
                        && before.conditions == after.conditions
                });
            if !unchanged {
                watch.changes = Changes::default();
            }
        }
        for skill in &self.skills {
            for (index, trigger) in skill.triggers.iter().enumerate() {
                if let (Some((list, key)), Some((value, _, _))) =
                    (&trigger.each, seen!(self, skill).get(&trigger.topic))
                {
                    self.watches
                        .entry((skill.name.clone(), index))
                        .or_default()
                        .items = Some(items_of(trigger, list, key, value));
                }
            }
        }
        let new = &self.skills;
        let condition = |skills: &[Skill], name: &str, index: usize| {
            skills
                .iter()
                .find(|skill| skill.name == name)
                .and_then(|skill| skill.conditions.get(index).cloned())
        };
        self.holding.retain(|(name, index), _| {
            let before = condition(&old, name, *index);
            before.is_some() && before == condition(new, name, *index)
        });
        // A lowered `[[while]]` the edit kept is not said again (#6543).
        self.lowered.retain(|(name, index), _| {
            let before = condition(&old, name, *index);
            before.is_some() && before == condition(new, name, *index)
        });
        self.restore_holds();
        ends
    }

    pub fn skills(&self) -> &[Skill] {
        &self.skills
    }

    /// Why `skill` may not see the camera's picture at this call, beyond
    /// its `[permissions]`, or nothing. A core skill comes with the lamp;
    /// any other sees it only while the owner's yes is kept for it in
    /// [`CAMERA_FILE`], beside the off file ([`Engine::keep_off_in`]), read
    /// now: a yes taken back holds from the next call, nothing restarted.
    /// With no state folder no yes is kept, so none is given.
    pub fn picture_refused(&self, skill: &str) -> Option<String> {
        if self
            .skills
            .iter()
            .any(|loaded| loaded.name == skill && loaded.kind == SkillKind::Core)
        {
            return None;
        }
        let not_yet = || "the owner hasn't said yes to its camera".to_owned();
        let Some(file) = self
            .off_file
            .as_ref()
            .map(|off| off.with_file_name(CAMERA_FILE))
        else {
            return Some(not_yet());
        };
        match read_names(&file) {
            Ok(yes) if yes.contains(skill) => None,
            Ok(_) => Some(not_yet()),
            Err(error) => Some(format!("{}: {error}", file.display())),
        }
    }

    /// The skill whose tool `name` is and what the model is told of a call
    /// while its run is under way, if such a call is refused: a run with no
    /// pose to hold again, no stand to ask again and no look to take again
    /// has nothing to do again (a dance plays on). Refused before [`Engine::tool`], it is no run:
    /// `[again]`'s while does not begin again from it.
    pub fn refused_under_way(&self, name: &str) -> Option<(&str, &str)> {
        self.skills
            .iter()
            .find(|skill| skill.tool.as_deref() == Some(name))
            .filter(|skill| {
                !skill.steps.iter().any(|(_, step)| {
                    matches!(
                        step,
                        Step::Call(Call::Mood { .. } | Call::Look | Call::Stand(_))
                    )
                })
            })
            .map(|skill| (skill.name.as_str(), skill.still.as_str()))
    }

    /// Every topic a trigger or a condition names, the faces a look at a
    /// face reads, and what was heard if a skill has `[again]`, once each
    /// ([`Skill::listens`]), and only those its `[permissions]` lists.
    pub fn topics(&self) -> Vec<String> {
        let mut topics: Vec<String> = self
            .skills
            .iter()
            .flat_map(|skill| {
                skill
                    .listens()
                    .into_iter()
                    .filter(|(topic, _)| skill.permissions.refuses_reading(topic).is_none())
                    // What only begins a carried clock again is heard only
                    // with the switch on (reviewer-two on #3092): off, the
                    // engine reads nothing it did not before.
                    .filter(|(_, why)| self.rest_through_sounds || *why != BROKEN_BY_READ)
                    // The privacy slide is told by the program (#7668).
                    .filter(|(_, why)| *why != PRIVACY_TOLD)
                    .map(|(topic, _)| topic)
            })
            .collect();
        // What judges a `[rest]` is the program's own reading, as the voice's
        // state for a step after the say is: never the skill's (#1685).
        if self.skills.iter().any(|skill| skill.rest.is_some()) {
            topics.extend([
                Faces::TOPIC.to_owned(),
                Speech::TOPICS[0].to_owned(),
                RoomActivity::TOPIC.to_owned(),
                StoodUp::TOPIC.to_owned(),
            ]);
        }
        // A search reads what was heard before its call, to know which
        // turn asked for it (#2179): the program's own reading too. So does
        // a light show, which stops on the same words (#5744): without it,
        // the asking turn is not known and its own late words stop it.
        if self.skills.iter().any(|skill| {
            skill.search.is_some()
                || skill
                    .steps
                    .iter()
                    .any(|(_, step)| matches!(step, Step::Call(Call::Show { .. })))
        }) {
            topics.push(Speech::TOPICS[0].to_owned());
        }
        topics.sort();
        topics.dedup();
        topics
    }

    /// The newest value of `topic`, if it still lasts at `now_us`.
    fn fresh<'a>(
        latest: &'a HashMap<String, (Value, u64, Option<u64>)>,
        topic: &str,
        now_us: u64,
    ) -> Option<&'a Value> {
        latest
            .get(topic)
            .filter(|(_, at_us, lasting_us)| {
                lasting_us.is_none_or(|lasting| now_us < at_us + lasting)
            })
            .map(|(value, _, _)| value)
    }

    /// The `above` a holding `sooner` of `condition` lowers its own to, the
    /// lowest of those holding (#6543), with the one that gives it; none
    /// while none holds.
    fn lowered<'a>(
        latest: &HashMap<String, (Value, u64, Option<u64>)>,
        condition: &'a Condition,
        now_us: u64,
    ) -> Option<&'a WhileSooner> {
        condition
            .sooner
            .iter()
            .filter(|one| {
                Self::fresh(latest, &one.topic, now_us).is_some_and(|value| one.test.holds(value))
            })
            .min_by(|a, b| a.above.total_cmp(&b.above))
    }

    /// The condition holds on its topic's newest value that still lasts, and
    /// has since `since_us` for its `for`. A `sooner` holding lowers its
    /// `above` (#6543); it has no `for`, so no clock is asked then.
    fn condition_holds(
        latest: &HashMap<String, (Value, u64, Option<u64>)>,
        condition: &Condition,
        since_us: Option<&u64>,
        now_us: u64,
    ) -> bool {
        // A topic that has said nothing yet: held only when asked to be.
        if condition.unknown_holds && !latest.contains_key(&condition.topic) {
            return true;
        }
        // One that has run out, too, when asked to (#6543).
        if condition.stale_holds && Self::fresh(latest, &condition.topic, now_us).is_none() {
            return true;
        }
        if let Some(lowered) = Self::lowered(latest, condition, now_us) {
            return Self::fresh(latest, &condition.topic, now_us)
                .is_some_and(|value| condition.holds_on(value, Some(lowered.above)));
        }
        Self::fresh(latest, &condition.topic, now_us)
            .is_some_and(|value| condition.test.holds(value))
            && since_us.is_some_and(|since| now_us - since >= condition.for_us)
    }

    /// Every `[[while]]` condition of `skill` holds, as `condition_holds`.
    fn conditions_hold(
        latest: &HashMap<String, (Value, u64, Option<u64>)>,
        holding: &HashMap<(String, usize), u64>,
        skill: &Skill,
        now_us: u64,
    ) -> bool {
        if skill.is_routine() && !Self::routine_voice_fresh(latest, now_us) {
            return false;
        }
        skill
            .conditions
            .iter()
            .enumerate()
            .all(|(index, condition)| {
                Self::condition_holds(
                    latest,
                    condition,
                    holding.get(&(skill.name.clone(), index)),
                    now_us,
                )
            })
    }

    /// Which `[[while]]` condition of `skill` does not hold, for the journal:
    /// its topic, field and the last value it said (`voice/state state was
    /// listening`). Only a number, a yes or no, or a one-word value is shown,
    /// never a person's words: anything else is named by its kind (#2861).
    fn held_back(
        latest: &HashMap<String, (Value, u64, Option<u64>)>,
        holding: &HashMap<(String, usize), u64>,
        skill: &Skill,
        now_us: u64,
    ) -> String {
        fn shown(value: &Value) -> String {
            match value {
                Value::Null => "nothing".into(),
                Value::Bool(_) | Value::Number(_) => value.to_string(),
                Value::String(word)
                    if !word.is_empty()
                        && word.len() <= 32
                        && word
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') =>
                {
                    word.clone()
                }
                Value::String(_) => "a text".into(),
                Value::Array(items) => format!("a list of {}", items.len()),
                Value::Object(_) => "an object".into(),
            }
        }
        // `(held by mood/state felt.kind was low)` would say what the lamp
        // felt to a `skills/events` client (#1671).
        if skill.reads_what_stays_on_the_lamp() {
            return "a condition".into();
        }
        if skill.is_routine() && !Self::routine_voice_fresh(latest, now_us) {
            return format!("{} not resting just now", VoiceState::TOPIC);
        }
        let held = skill
            .conditions
            .iter()
            .enumerate()
            .find(|(index, condition)| {
                !Self::condition_holds(
                    latest,
                    condition,
                    holding.get(&(skill.name.clone(), *index)),
                    now_us,
                )
            });
        let Some((index, condition)) = held else {
            return "a condition".into();
        };
        let topic = &condition.topic;
        let (field, value) = match &condition.test {
            Test::Faces(_) | Test::NoFaces | Test::FacesAtMost(_) => ("faces", None),
            Test::Equals(field, _)
            | Test::NotEquals(field, _)
            | Test::Above(field, _)
            | Test::Below(field, _)
            | Test::Number(field) => (field.as_str(), Some(field)),
        };
        let Some((last, _, _)) = latest.get(topic) else {
            return format!("{topic} {field}: nothing said yet");
        };
        let was = match value {
            Some(path) => shown(at(last, path)),
            None => format!("{} faces", last["faces"].as_array().map_or(0, Vec::len)),
        };
        if Self::fresh(latest, topic, now_us).is_none() {
            return format!("{topic} {field} was {was}, and that ran out");
        }
        match holding.get(&(skill.name.clone(), index)) {
            Some(since) if condition.test.holds(last) => format!(
                "{topic} {field} was {was} for {} s of its {} s",
                now_us.saturating_sub(*since) / 1_000_000,
                condition.for_us / 1_000_000
            ),
            _ => format!("{topic} {field} was {was}"),
        }
    }

    fn routine_voice_fresh(
        latest: &HashMap<String, (Value, u64, Option<u64>)>,
        now_us: u64,
    ) -> bool {
        latest.get(VoiceState::TOPIC).is_some_and(|(value, at, _)| {
            *at <= now_us
                && now_us - *at < ROUTINE_VOICE_FRESH_US
                && serde_json::from_value::<VoiceState>(value.clone())
                    .is_ok_and(|voice| voice.state == Voice::Resting)
        })
    }

    /// The first `[[while]]` condition of `skill` that does not hold, for
    /// the journal: `voice/state state resting for 5 s`.
    fn unmet(
        latest: &HashMap<String, (Value, u64, Option<u64>)>,
        holding: &HashMap<(String, usize), u64>,
        skill: &Skill,
        now_us: u64,
    ) -> String {
        if skill.is_routine() && !Self::routine_voice_fresh(latest, now_us) {
            return format!("{} state resting, said within 3 s", VoiceState::TOPIC);
        }
        skill
            .conditions
            .iter()
            .enumerate()
            .find(|(index, condition)| {
                !Self::condition_holds(
                    latest,
                    condition,
                    holding.get(&(skill.name.clone(), *index)),
                    now_us,
                )
            })
            .map_or_else(String::new, |(_, condition)| {
                // A lowered `above` is the one it wants now (#6543).
                let shows = match (&condition.test, Self::lowered(latest, condition, now_us)) {
                    (Test::Above(field, _), Some(lowered)) => {
                        Test::Above(field.clone(), lowered.above).shows()
                    }
                    (test, _) => test.shows(),
                };
                let mut wanted = format!("{} {}", condition.topic, shows);
                if condition.for_us > 0 {
                    wanted += &format!(" for {} s", condition.for_us / 1_000_000);
                }
                wanted
            })
    }

    /// A run asked of the Policy, when its answer comes: its calls made
    /// again at `now_us` (a look at where the face is now), if one of its
    /// triggers still holds on its topic's newest value that lasts and its
    /// conditions hold. `None`: the trigger is gone (nobody there any more).
    /// With the run's trigger known, only that one, and with `each` only its
    /// item, still in the list and holding; its steps and those for all.
    /// A skill that holds until its trigger ends also needs that trigger's
    /// end still to come: once a reload or the trigger's own end has closed
    /// its watch, nothing would ever give back what it held.
    pub fn still(&self, run: &Run, now_us: u64) -> Option<Vec<Call>> {
        let skill = self.skills.iter().find(|skill| skill.name == run.skill)?;
        let trigger = run
            .from
            .as_ref()
            .and_then(|(index, _)| skill.triggers.get(*index));
        if run.generation.as_ref().map_or_else(
            || skill.scheduled_run(trigger),
            |generation| !Arc::ptr_eq(&self.generation, generation),
        ) {
            return None;
        }
        if skill.holds_until_ends()
            && !run.from.as_ref().is_some_and(|(index, _)| {
                self.watches
                    .get(&(skill.name.clone(), *index))
                    .is_some_and(|watch| watch.open)
            })
        {
            return None;
        }
        // A rise holds as it did at its newest reading, the one the answer
        // is to: nothing newer came to compare.
        let rose = |index: usize, trigger: &Trigger| {
            trigger.rise.is_none()
                || self
                    .watches
                    .get(&(skill.name.clone(), index))
                    .is_some_and(|watch| watch.readings.risen)
        };
        let holds = |index: usize, trigger: &Trigger, item: Option<&String>| {
            if trigger.once_per_day && self.daily_faulted {
                return false;
            }
            if out_of_window(trigger, self.local_moment(now_us).as_ref()).is_some() {
                return false;
            }
            rose(index, trigger)
                && Self::fresh(seen!(self, skill), &trigger.topic, now_us).is_some_and(|value| {
                    match (&trigger.each, item) {
                        (Some((list, key)), Some(name)) => at(value, list)
                            .as_array()
                            .into_iter()
                            .flatten()
                            .any(|item| {
                                item_name(at(item, key)).as_ref() == Some(name)
                                    && trigger.test.holds(item)
                            }),
                        _ => trigger.test.holds(value) && chooses(skill, value),
                    }
                })
        };
        let trigger = match &run.from {
            Some((index, item)) => {
                let trigger = skill.triggers.get(*index)?;
                holds(*index, trigger, item.as_ref()).then_some(Some(trigger))?
            }
            None => skill
                .triggers
                .iter()
                .enumerate()
                .any(|(index, trigger)| holds(index, trigger, None))
                .then_some(None)?,
        };
        let run_item = run.from.as_ref().and_then(|(_, item)| item.as_deref());
        Self::conditions_hold(seen!(self, skill), &self.holding, skill, now_us).then(|| {
            calls_with(
                seen!(self, skill),
                &self.picked,
                skill,
                trigger,
                now_us,
                &Value::Null,
                run_item,
                self.desk_time.then_some(self.clock),
            )
        })
    }

    /// Remember lost eligibility even between trigger-topic publications:
    /// a brief talk, or an expired while value renewed before the next due
    /// message, must not disappear into an unchanged selected tuple.
    fn invalidate_changes(&mut self, now_us: u64) {
        for skill in &self.skills {
            if !skill
                .triggers
                .iter()
                .any(|trigger| trigger.when == When::Changes)
            {
                continue;
            }
            let conditions =
                Self::conditions_hold(seen!(self, skill), &self.holding, skill, now_us);
            for (index, trigger) in skill.triggers.iter().enumerate() {
                if trigger.when == When::Changes
                    && (!conditions
                        || Self::fresh(seen!(self, skill), &trigger.topic, now_us).is_none_or(
                            |value| {
                                Changes::selected_inputs_valid(skill, trigger, value)
                                    && !(trigger.test.holds(value) && chooses(skill, value))
                            },
                        ))
                    && let Some(watch) = self.watches.get_mut(&(skill.name.clone(), index))
                {
                    watch.changes.eligible = false;
                }
            }
        }
    }

    /// A message on `topic`, at `now_us`. A payload that is not JSON is
    /// passed over.
    pub fn observe(
        &mut self,
        topic: &str,
        now_us: u64,
        payload: &[u8],
        expires_ms: Option<u64>,
    ) -> Vec<Run> {
        self.observe_said(topic, now_us, now_us, payload, expires_ms)
    }

    /// As [`Engine::observe`], the message said at `said_us` (its header's
    /// `at_us`): `room/presence`'s gaps are measured on the eyes' own times,
    /// so a slow read never ends a held someone.
    pub fn observe_said(
        &mut self,
        topic: &str,
        now_us: u64,
        said_us: u64,
        payload: &[u8],
        expires_ms: Option<u64>,
    ) -> Vec<Run> {
        // `room/presence`'s someone held 20 s, as every skill read it before
        // the eyes could see the room empty (`pai_msgs::HeldPresence`).
        let held = self.presence_held.payload(topic, payload, said_us);
        let payload = held.as_deref().unwrap_or(payload);
        let Ok(value) = serde_json::from_slice::<Value>(payload) else {
            return Vec::new();
        };
        // Check expiry before replacing the previous value with a fresh one.
        self.invalidate_changes(now_us);
        // Whether a run of a resting skill was noticed (#1685), then each
        // whose while is over judged.
        self.notice(topic, &value, now_us);
        self.judge_nudges(now_us);
        // Who was at the lamp, for a `[history]` (#1685): times only.
        if topic == RoomPresence::TOPIC
            && let Ok(presence) = serde_json::from_value::<RoomPresence>(value.clone())
            && presence.check().is_ok()
        {
            self.visits
                .seen(presence.someone, presence.nobody_s, presence.by, now_us);
        }
        // A talk with the lamp (#9053): listening or thinking opens it, a
        // reply said in it keeps it open, and resting ends it. The lamp's
        // own line alone (speaking from resting) is no talk.
        if topic == VoiceState::TOPIC
            && let Some(state) = value["state"].as_str()
        {
            match state {
                "listening" | "thinking" => {
                    self.talk_open = true;
                    self.talked_us = Some(now_us);
                }
                "speaking" if self.talk_open => self.talked_us = Some(now_us),
                "resting" if self.talk_open => {
                    self.talk_open = false;
                    self.talked_us = Some(now_us);
                }
                _ => {}
            }
        }
        // Words still coming count too: the model may call before the end.
        if topic == Speech::TOPICS[0]
            && let Some(text) = value["text"].as_str()
        {
            self.heard
                .piece(text, value["finished"].as_bool().unwrap_or(true), now_us);
        }
        let lifespan_us = expires_ms
            .or((topic == Faces::TOPIC).then_some(FACE_LIFESPAN_MS))
            .map(|ms| ms * 1_000);
        // A timed condition held only while its topic's value lasted: after a
        // value that expired, it begins again.
        let before = Self::fresh(&self.latest, topic, now_us).cloned();
        let lasted = before.is_some();
        let routine_voice_lasted = Self::routine_voice_fresh(&self.latest, now_us);
        // The voice's last value said within the routine's 3 s, whatever it
        // was: a carried clock never bridges a gap in what the voice said
        // (reviewer-two's second P2 on #3092), since `voice/state` has a
        // period and no lifespan.
        let voice_recent = self
            .latest
            .get(VoiceState::TOPIC)
            .is_some_and(|(_, at, _)| *at <= now_us && now_us - *at < ROUTINE_VOICE_FRESH_US);
        self.latest
            .insert(topic.to_owned(), (value.clone(), now_us, lifespan_us));
        let more = topic == SEEN_MORE_TOPIC;
        if more {
            // A skill that names it without the owner's seen_more yes
            // receives nothing from it, said once a skill (#6543).
            for skill in &self.skills {
                if !hears_more_with(&self.seen_more, self.desk_noticing, skill)
                    && skill.permissions.topics.iter().any(|named| named == topic)
                    && self.seen_more_said.insert(skill.name.clone())
                {
                    eprintln!(
                        "pai-skills: skill:{}: {topic} not given to it: the owner hasn't said yes to its seen_more",
                        skill.name
                    );
                }
            }
        } else {
            self.latest_without_more
                .insert(topic.to_owned(), (value.clone(), now_us, lifespan_us));
        }
        let mut dropping: Vec<String> = Vec::new();
        for skill in &self.skills {
            if more && !hears_more_with(&self.seen_more, self.desk_noticing, skill) {
                continue;
            }
            for (index, condition) in skill.conditions.iter().enumerate() {
                if condition.topic != topic {
                    continue;
                }
                let key = (skill.name.clone(), index);
                // A spell it is carried through (#1672) does not hold now,
                // but its clock goes on from where it was, while the last
                // value lasted; and the value after it goes on with it,
                // though a routine's quiet gate wanted the voice resting
                // before. For a routine's voice, only while the voice's
                // last value is within its 3 s: after a gap, it begins again.
                let recent = !skill.is_routine() || topic != VoiceState::TOPIC || voice_recent;
                let carried =
                    self.rest_through_sounds && lasted && recent && condition.carries(&value);
                let after_carried = self.rest_through_sounds
                    && recent
                    && before
                        .as_ref()
                        .is_some_and(|before| condition.carries(before));
                let lasted = lasted
                    && (!skill.is_routine()
                        || topic != VoiceState::TOPIC
                        || routine_voice_lasted
                        || after_carried);
                if condition.test.holds(&value) && lasted {
                    self.holding.entry(key).or_insert(now_us);
                } else if condition.test.holds(&value) {
                    self.holding.insert(key, now_us);
                } else if !carried {
                    self.holding.remove(&key);
                }
                if condition.drops_kept && !condition.test.holds(&value) {
                    dropping.push(skill.name.clone());
                }
            }
        }
        // A `drops_kept` condition said not to hold (#6543, the privacy
        // slide closed): every chance its skill keeps is dropped, and a
        // rise forgets what it read, so nothing seen before it is said.
        let mut kept_dropped = Vec::new();
        for name in dropping {
            let Some(skill) = self.skills.iter().find(|skill| skill.name == name) else {
                continue;
            };
            for (index, trigger) in skill.triggers.iter().enumerate() {
                let Some(watch) = self.watches.get_mut(&(name.clone(), index)) else {
                    continue;
                };
                let kept = watch.waiting_us.take().is_some() && !watch.spent;
                watch.readings = Readings::default();
                if kept {
                    watch.spent = true;
                    kept_dropped.push(Run {
                        held: None,
                        generation: None,
                        skill: name.clone(),
                        events: vec![event(
                            &name,
                            SkillStage::Answered,
                            format!(
                                "{} chance dropped: {topic} said its while does not hold; a kept chance is never said after it",
                                said_name(skill, trigger)
                            ),
                            Some(false),
                        )],
                        calls: Vec::new(),
                        ask: None,
                        queue: false,
                        from: None,
                    });
                }
            }
        }
        self.note_lowered(now_us);
        // Words heard or a new push: the clocks carried through a sound
        // begin again at the next value that holds.
        if self.rest_through_sounds && breaks(topic, &value, before.as_ref()) {
            for skill in &self.skills {
                for (index, condition) in skill.conditions.iter().enumerate() {
                    if condition.broken_by.iter().any(|by| by == topic) {
                        self.holding.remove(&(skill.name.clone(), index));
                    }
                }
            }
        }
        self.invalidate_changes(now_us);
        // A Stop or mute press starts no skill run (#8651): a person who
        // presses to quiet the lamp gets quiet, every time. A pet still does.
        let quiet_press = topic == pai_msgs::ControlGesture::TOPIC
            && matches!(value["intent"].as_str(), Some("stop" | "software_mute"));
        if quiet_press
            && self
                .skills
                .iter()
                .any(|skill| skill.triggers.iter().any(|trigger| trigger.topic == topic))
        {
            eprintln!("pai-skills: a Stop press starts no skill run (#8651)");
        }
        let mut runs = kept_dropped;
        let mut stood_in_for: Vec<String> = Vec::new();
        let minute = self.local_minute(now_us);
        let moment = self.local_moment(now_us);
        // What a run held until its trigger stops holding is given back
        // when it does.
        let ends = |watch: &mut Watch, skill: &Skill, runs: &mut Vec<Run>| {
            if std::mem::take(&mut watch.open) {
                runs.push(Run {
                    held: None,
                    generation: None,
                    skill: skill.name.clone(),
                    events: Vec::new(),
                    calls: vec![Call::Ends],
                    ask: None,
                    queue: false,
                    from: None,
                });
            }
        };
        for skill in &self.skills {
            // The runs of a list's items, from all the skill's triggers, go
            // out in the items' order: task 9 done and task 10 failed in one
            // message are 9's run, then 10's (the reviewer on #1042).
            let mut item_runs: Vec<(String, Run)> = Vec::new();
            // A daily trigger that just ran in place of a later one
            // (`instead_of`, #5207): that one's cooldown begins now, before
            // it is judged at this message.
            let mut instead: Option<&String> = None;
            for (index, trigger) in skill.triggers.iter().enumerate() {
                // A `lively` trigger's cooldown and rearm at the energy
                // level (#6893); every other trigger's, and level 1, as written.
                let (rearm, cooldown_us) = if trigger.lively {
                    (
                        pai_body::energy::lively_rearm(trigger.rearm, self.energy),
                        pai_body::energy::lively_cooldown_us(trigger.cooldown_us, self.energy),
                    )
                } else {
                    (trigger.rearm, trigger.cooldown_us)
                };
                let rearm_line = trigger.rearm_line.as_ref().filter(|_| rearm);
                if let Some(other) = instead.take()
                    && let Some(at) = skill
                        .triggers
                        .iter()
                        .position(|named| named.name.as_ref() == Some(other))
                {
                    self.watches
                        .entry((skill.name.clone(), at))
                        .or_default()
                        .ran_us = Some(now_us);
                }
                if trigger.topic != topic
                    || quiet_press
                    || (more && !hears_more_with(&self.seen_more, self.desk_noticing, skill))
                {
                    continue;
                }
                if trigger.when == When::Changes
                    && !Changes::selected_inputs_valid(skill, trigger, &value)
                {
                    continue;
                }
                let yielding = trigger
                    .yields_to
                    .as_ref()
                    .map_or(Yield::No, |to| self.yield_state(to, now_us));
                let stood_in = self.stood_in_by(&skill.name, now_us).map(str::to_owned);
                // A word after another trigger's run (#3504): it holds only
                // within `within` of that run, and only once for it.
                let followed = trigger.follows.as_ref().is_none_or(|(other, within_us)| {
                    let ran = |at: usize| {
                        self.watches
                            .get(&(skill.name.clone(), at))
                            .and_then(|watch| watch.ran_us)
                    };
                    let theirs = skill
                        .triggers
                        .iter()
                        .position(|named| named.name.as_ref() == Some(other))
                        .and_then(ran);
                    theirs.is_some_and(|at| {
                        now_us.saturating_sub(at) <= *within_us
                            && ran(index).is_none_or(|mine| mine < at)
                    })
                });
                let watch = self.watches.entry((skill.name.clone(), index)).or_default();
                if let Some(why) = out_of_window(trigger, moment.as_ref()) {
                    if trigger.once_per_day
                        && let Some(since) = watch.since_us
                    {
                        let held_us = watch.last_held_us.unwrap_or(now_us).saturating_sub(since);
                        runs.push(watch_reset(skill, trigger, held_us, why));
                    }
                    ends(watch, skill, &mut runs);
                    // Time outside the window cannot count toward a duration
                    // or leave an old presence edge waiting for tomorrow.
                    *watch = Watch::default();
                    continue;
                }
                if let Some((list, key)) = &trigger.each {
                    // Each item on its own: one that holds where, in the
                    // trigger's last message, it did not, or was not in the
                    // list. The first message since the program started
                    // only says what is there: what was there then is not
                    // news. After a reload the value kept then is the last.
                    let onboarding = skill.permissions.grants("onboarding")
                        && skill.steps.iter().any(|(_, step)| {
                            matches!(step, Step::Call(Call::SayFrom(Source::Onboarding, _)))
                        });
                    // Only this source may deliver its initial snapshot: the
                    // runner checks the token and owns bounded retry/restart.
                    // Malformed or oversized lists never produce an ask.
                    let valid = !onboarding
                        || serde_json::from_value::<pai_msgs::OnboardingPending>(value.clone())
                            .is_ok_and(|pending| pending.check().is_ok());
                    if !valid {
                        // Invalid input cannot rearm an already-consumed token.
                        continue;
                    }
                    let items = items_of(trigger, list, key, &value);
                    let came: Vec<String> = match &watch.items {
                        None if onboarding => items
                            .iter()
                            .filter(|(_, holds)| **holds)
                            .map(|(name, _)| name.clone())
                            .collect(),
                        None => Vec::new(),
                        Some(before) => items
                            .iter()
                            .filter(|(name, holds)| **holds && before.get(*name) != Some(&true))
                            .map(|(name, _)| name.clone())
                            .collect(),
                    };
                    watch.items = Some(items);
                    for name in came {
                        if !Self::conditions_hold(seen!(self, skill), &self.holding, skill, now_us)
                        {
                            let unmet =
                                Self::unmet(seen!(self, skill), &self.holding, skill, now_us);
                            dropped(
                                &mut self.dropped,
                                watch,
                                &skill.name,
                                "while",
                                now_us,
                                || format!("an item came, but its while did not hold: {unmet}"),
                            );
                            continue;
                        }
                        let held = format!("{key} {name} of {list} on {topic} came to hold");
                        let run = decide(
                            skill,
                            skill
                                .scheduled_run(Some(trigger))
                                .then_some(&self.generation),
                            held,
                            (self.skip_ask, self.ask_policy),
                            question(skill),
                            || {
                                calls_with(
                                    seen!(self, skill),
                                    &self.picked,
                                    skill,
                                    Some(trigger),
                                    now_us,
                                    &Value::Null,
                                    Some(&name),
                                    self.desk_time.then_some(self.clock),
                                )
                            },
                        );
                        item_runs.push((
                            name.clone(),
                            Run {
                                queue: true,
                                from: Some((index, Some(name))),
                                ..run
                            },
                        ));
                    }
                    continue;
                }
                let started = *watch.started_us.get_or_insert(now_us);
                // A level the message does not know (`co2_ppm: null` while
                // the air sensor does not know it, #6592) is passed over, as
                // a rise's reading is: it neither ends the spell nor counts
                // toward its `for` or the rearm line. Taken as not holding,
                // a minute of them ends the spell past its gap and begins
                // its 10 minutes again in silence (lamp-52e6, #6592).
                if trigger.when != When::Changes && trigger.test.unknown_in(&value) {
                    watch.unknown_us.get_or_insert(now_us);
                    continue;
                }
                // A rise compares the field's readings: a message without
                // one (the sensor not knowing it yet) is passed over, as if
                // it never came, and breaks nothing (#1684).
                let mut rose = true;
                // A rise kept for its `wait` until a message past it: still
                // not risen there, as before, but its drop is said (below).
                let mut kept_past_wait = false;
                // A rise of this message itself, not one kept (`still`).
                let mut rising = false;
                if let Some(rise) = &trigger.rise {
                    let Some(reading) = at(&value, &rise.field)
                        .as_f64()
                        .filter(|got| got.is_finite())
                    else {
                        watch.unknown_us.get_or_insert(now_us);
                        continue;
                    };
                    rose = watch.readings.rose(reading, now_us, rise);
                    rising = rose;
                    // A rise kept waiting for its `[[while]]` (the lamp
                    // talking, #7401) is still that rise until it is taken
                    // or its `wait` runs out: a count that rose mid-turn
                    // reacts once the turn ends, though the readings since
                    // no longer rise. Only with a `wait`.
                    let kept = !rose && trigger.wait_us > 0 && !watch.spent;
                    let waited = watch.waiting_us.map(|since| now_us.saturating_sub(since));
                    kept_past_wait = kept
                        && (trigger.when == When::Appears || rearm)
                        && watch.wait_dropped != watch.waiting_us
                        && waited.is_some_and(|waited| waited >= trigger.wait_us);
                    rose = rose || (kept && waited.is_some_and(|waited| waited < trigger.wait_us));
                }
                watch.unknown_us = None;
                if let Some(line) = rearm_line {
                    match &line.test {
                        Some(test) if !test.holds(&value) => watch.past_line_us = None,
                        Some(_) => {
                            if now_us - *watch.past_line_us.get_or_insert(now_us) >= line.for_us {
                                watch.disarmed = false;
                            }
                        }
                        // `still` (#7668): the last rise was long enough
                        // ago, then this one begins the still while again.
                        None => {
                            if watch
                                .past_line_us
                                .is_some_and(|rose| now_us - rose >= line.for_us)
                            {
                                watch.disarmed = false;
                            }
                            if rising {
                                watch.past_line_us = Some(now_us);
                            }
                        }
                    }
                }
                let holds = trigger.test.holds(&value) && followed;
                // A hold taken back from before a restart is confirmed by
                // its topic's next message, or dropped (`holds`).
                let restored = std::mem::take(&mut watch.restored);
                if !(rose && holds && chooses(skill, &value)) {
                    // A rise kept for its `wait` with its while still not
                    // holding when the wait runs out says its `chance
                    // dropped` line once, as any chance let go past its
                    // `wait` does, and changes nothing else: the rise is
                    // not taken, so a new rise is free as before.
                    if kept_past_wait
                        && holds
                        && chooses(skill, &value)
                        && !Self::conditions_hold(seen!(self, skill), &self.holding, skill, now_us)
                    {
                        watch.wait_dropped = watch.waiting_us;
                        let held_by = (!trigger.once_per_day).then(|| {
                            Self::held_back(seen!(self, skill), &self.holding, skill, now_us)
                        });
                        runs.push(wait_dropped_run(skill, trigger, held_by));
                    }
                    if restored
                        || watch
                            .last_held_us
                            .is_none_or(|held| now_us - held >= trigger.gap_us)
                    {
                        if trigger.once_per_day
                            && let Some(since) = watch.since_us
                        {
                            let what = match (&trigger.rise, holds) {
                                (Some(rise), _) if !rose => {
                                    format!("{} no longer rising", rise.field)
                                }
                                (_, false) => trigger.test.lapsed(),
                                _ => "not a choice the skill takes".into(),
                            };
                            let held_us =
                                watch.last_held_us.unwrap_or(now_us).saturating_sub(since);
                            runs.push(watch_reset(
                                skill,
                                trigger,
                                held_us,
                                format!("stopped holding: {topic} {what}"),
                            ));
                        }
                        watch.since_us = None;
                        ends(watch, skill, &mut runs);
                    }
                    continue;
                }
                let tolerated = lifespan_us.unwrap_or(u64::MAX).max(trigger.gap_us);
                if watch.since_us.is_none()
                    || watch
                        .last_held_us
                        .is_some_and(|held| now_us - held >= tolerated)
                {
                    // Held again only after a silence past what it tolerates:
                    // what it held is lost, and said so for a daily one.
                    if trigger.once_per_day
                        && let (Some(since), Some(held)) = (watch.since_us, watch.last_held_us)
                    {
                        runs.push(watch_reset(
                            skill,
                            trigger,
                            held.saturating_sub(since),
                            format!(
                                "went silent: nothing held it on {topic} for {} s, past its {} s",
                                (now_us - held) / 1_000_000,
                                tolerated / 1_000_000
                            ),
                        ));
                    }
                    ends(watch, skill, &mut runs);
                    watch.since_us = Some(now_us);
                    watch.away_us = now_us - watch.visited_us.unwrap_or(started);
                    watch.spent = false;
                    watch.unwritten = false;
                    watch.waiting_us = None;
                    watch.yielded_us = None;
                    watch.stood_in_us = None;
                }
                watch.last_held_us = Some(now_us);
                let held_us = now_us - watch.since_us.unwrap_or(now_us);
                // Brought forward while a sooner's field is past its line:
                // of those holding, the shortest `for` (#6543).
                let for_us = trigger
                    .sooner
                    .iter()
                    .filter(|sooner| {
                        Self::fresh(seen!(self, skill), &sooner.topic, now_us)
                            .is_some_and(|value| sooner.test.holds(value))
                    })
                    .map(|sooner| sooner.for_us)
                    .min()
                    .unwrap_or(trigger.for_us);
                if held_us < for_us {
                    continue;
                }
                watch.visited_us = Some(now_us);
                // Once each time it holds: a chance held back now waits for
                // the next time.
                let once = trigger.when == When::Appears || rearm;
                if (once || watch.unwritten) && watch.spent {
                    continue;
                }
                // A level that keeps no rearm takes the chance though an
                // earlier level disarmed it.
                if watch.disarmed
                    && let Some(line) = rearm_line
                {
                    dropped(
                        &mut self.dropped,
                        watch,
                        &skill.name,
                        "rearm",
                        now_us,
                        || match &line.test {
                            Some(test) => format!(
                                "not rearmed: {} for {} s first",
                                test.shows(),
                                line.for_us / 1_000_000
                            ),
                            None => format!(
                                "not rearmed: no rise for {} s first",
                                line.for_us / 1_000_000
                            ),
                        },
                    );
                    continue;
                }
                watch.spent = once;
                if let Some(line) = rearm_line {
                    watch.disarmed = true;
                    if line.test.is_some() {
                        watch.past_line_us = None;
                    }
                }
                if trigger.when == When::Appears && watch.away_us < trigger.absent_for_us {
                    let (away, absent) = (watch.away_us, trigger.absent_for_us);
                    dropped(
                        &mut self.dropped,
                        watch,
                        &skill.name,
                        "away",
                        now_us,
                        || {
                            format!(
                                "away {} s, under its {} s",
                                away / 1_000_000,
                                absent / 1_000_000
                            )
                        },
                    );
                    continue;
                }
                if let Some(ran) = watch.ran_us.filter(|ran| now_us - ran < cooldown_us) {
                    let rest = cooldown_us - (now_us - ran);
                    dropped(
                        &mut self.dropped,
                        watch,
                        &skill.name,
                        "cooldown",
                        now_us,
                        || format!("in its cooldown, {} left", left(rest)),
                    );
                    continue;
                }
                // A read of a linked service (#5288) comes due once a local
                // day and waits up to an hour for its gate: until then, and
                // till midnight after, a chance is dropped as a cooldown's
                // is, before it is said triggered or asked of the Policy.
                if let Some(why) = read_spent(&self.reads, self.clock, &skill.name, now_us) {
                    dropped(
                        &mut self.dropped,
                        watch,
                        &skill.name,
                        "read",
                        now_us,
                        || why.into(),
                    );
                    continue;
                }
                if skill
                    .quiet
                    .is_some_and(|quiet| minute.is_none_or(|minute| within(minute, quiet)))
                {
                    // In the quiet hours the chance is kept, as `wait` keeps
                    // one through a talk: taken at the trigger's first message
                    // after they end, while it still holds; the trigger
                    // stopping (past its `gap`) spends it. A `wait` for a
                    // condition begins when they end. An `appears` chance is
                    // spent: someone who came at 22:30 is not greeted at
                    // 08:00.
                    if trigger.when != When::Appears {
                        watch.spent = false;
                        watch.disarmed = false;
                        watch.waiting_us = None;
                    }
                    dropped(
                        &mut self.dropped,
                        watch,
                        &skill.name,
                        "quiet",
                        now_us,
                        || "quiet hours".into(),
                    );
                    continue;
                }
                // Snoozed or turned off by a person (#1685): the chance is
                // spent, so nothing waits to come when it ends.
                if self.off.contains(&skill.name) {
                    dropped(&mut self.dropped, watch, &skill.name, "off", now_us, || {
                        "off".into()
                    });
                    continue;
                }
                if let Some(until) = self
                    .snoozed
                    .get(&skill.name)
                    .filter(|until| now_us < **until)
                {
                    let rest = until - now_us;
                    // A `[stop.done]`'s rest keeps the chance, as the quiet
                    // hours do, so it comes once the rest ends while the
                    // trigger still holds (the reviewer's P2 on #7753: under
                    // `rearm = "leaves"` a spent one was the whole sitting's).
                    if self.done_until.get(&skill.name) == Some(until) {
                        if trigger.when != When::Appears {
                            watch.spent = false;
                            watch.disarmed = false;
                            watch.waiting_us = None;
                        }
                        dropped(
                            &mut self.dropped,
                            watch,
                            &skill.name,
                            "snooze",
                            now_us,
                            || format!("resting after they did it, {} left", left(rest)),
                        );
                        continue;
                    }
                    dropped(
                        &mut self.dropped,
                        watch,
                        &skill.name,
                        "snooze",
                        now_us,
                        || format!("snoozed, {} left", left(rest)),
                    );
                    continue;
                }
                // The nudges' limits (#1685). Past the day's most, or resting
                // after runs nobody noticed, the chance is spent. Outside its
                // active hours, or with its group's hour spent or another
                // of the group waiting longer for it, the chance is kept as
                // in the quiet hours: taken at the trigger's first message
                // once they allow it, while it still holds.
                let day = day_of(self.clock, now_us);
                // A word after a run is that run's, not a nudge of its own
                // (#3504): the day's most, the rest and the group's hour
                // count and hold back the nudges only. A trigger no step
                // names makes nothing, so it is no nudge either; the word
                // that follows it is then the nudge (Quiet focus: the
                // silent 45 minutes take none of the wellbeing group's hour,
                // the word when they look up does).
                let silent = |name: Option<&String>| {
                    !skill.steps.iter().any(|(on, _)| match on {
                        Some(Only::Trigger(on)) => Some(on) == name,
                        None | Some(Only::Choice(_)) => true,
                    })
                };
                let nudge = match &trigger.follows {
                    None => !silent(trigger.name.as_ref()),
                    Some((other, _)) => silent(Some(other)),
                };
                // Its group's limits count the nudges, and with `[budget]
                // follows_count = true` named by a member a `follows` word
                // too (#6543): the day's most and the rest count as before.
                let counted = nudge
                    || (trigger.follows.is_some()
                        && skill
                            .budget
                            .as_ref()
                            .is_some_and(|(group, _)| group_follows_count(&self.skills, group)));
                if let Some(most) = skill.most_a_day.filter(|most| {
                    nudge
                        && self
                            .day_runs
                            .get(&skill.name)
                            .is_some_and(|(on, count)| *on == day && count >= most)
                }) {
                    dropped(
                        &mut self.dropped,
                        watch,
                        &skill.name,
                        "most",
                        now_us,
                        || format!("its {most} a day already run"),
                    );
                    continue;
                }
                // Past its group's day (#6543): spent, as the skill's own
                // day's most is.
                if let Some((group, most)) = skill
                    .budget
                    .as_ref()
                    .filter(|_| counted)
                    .and_then(|(group, _)| Some((group, group_per_day(&self.skills, group)?)))
                    .filter(|(group, most)| {
                        self.group_day
                            .get(*group)
                            .is_some_and(|(on, count)| *on == day && count >= most)
                    })
                {
                    dropped(
                        &mut self.dropped,
                        watch,
                        &skill.name,
                        "budget-day",
                        now_us,
                        || format!("its {group} group's {most} a day already run"),
                    );
                    continue;
                }
                // Past its `apart` group's day (#9053, the owner: at most 6
                // wellbeing lines a day), spent as a `[budget]` group's is.
                if let Some((group, most)) = skill
                    .apart
                    .as_ref()
                    .filter(|_| counted && nudge && skill.budget.is_none())
                    .and_then(|(group, _)| Some((group, apart_per_day_of(&self.skills, group)?)))
                    .filter(|(group, most)| {
                        self.group_day
                            .get(&apart_day_key(group))
                            .is_some_and(|(on, count)| *on == day && count >= most)
                    })
                {
                    dropped(
                        &mut self.dropped,
                        watch,
                        &skill.name,
                        "apart-day",
                        now_us,
                        || format!("its {group} group's {most} a day already run"),
                    );
                    continue;
                }
                if let Some(resting) = self
                    .nudges
                    .get(&skill.name)
                    .filter(|resting| nudge && now_us < resting.resting_until_us)
                {
                    let rest = resting.resting_until_us - now_us;
                    dropped(
                        &mut self.dropped,
                        watch,
                        &skill.name,
                        "resting",
                        now_us,
                        || format!("resting after runs nobody noticed, {} left", left(rest)),
                    );
                    continue;
                }
                // After a night the lamp rested, the other skill's daily
                // greeting comes first (the first builder's ruling on
                // #1672): the chance is kept, as the quiet hours keep one,
                // while that trigger holds unbroken since this one first
                // waited, until it is judged. Its greeting given to this
                // face is this run's, done. Otherwise this chance is taken
                // as before, and claims that trigger's day (`claims`).
                let mut claims = None;
                if let Some((other, name)) = &trigger.yields_to {
                    let greeted = matches!(yielding, Yield::Fired(at_us)
                        if watch.since_us.is_some_and(|since| since <= at_us));
                    let waits = match yielding {
                        Yield::Pending { since_us, .. } => {
                            watch.yielded_us.is_none_or(|first| since_us <= first)
                        }
                        _ => false,
                    };
                    claims = match yielding {
                        Yield::Open(day) => Some((other, name, day)),
                        Yield::Pending { day, .. } if !waits => Some((other, name, day)),
                        _ => None,
                    };
                    let why = if waits {
                        watch.spent = false;
                        watch.waiting_us = None;
                        let first = watch.yielded_us.is_none();
                        watch.yielded_us.get_or_insert(now_us);
                        first.then(|| format!("waits: the {name} greeting comes first"))
                    } else {
                        greeted.then(|| {
                            format!("done: {other}'s {name} greeting was this face's hello")
                        })
                    };
                    if let Some(why) = why {
                        runs.push(Run {
                            held: None,
                            generation: None,
                            skill: skill.name.clone(),
                            events: vec![event(
                                &skill.name,
                                SkillStage::Answered,
                                why,
                                Some(false),
                            )],
                            calls: Vec::new(),
                            ask: None,
                            queue: false,
                            from: None,
                        });
                    }
                    if greeted || waits {
                        continue;
                    }
                }
                // Another skill's word stands in for this nudge (#5620,
                // Quiet focus for Rest your eyes): while it is still to
                // come, the chance is kept, as the quiet hours keep one,
                // said once; when it runs, this cooldown begins with it.
                // Only once this skill's `[[while]]` holds (#5704's P3): a
                // chance its own conditions hold back would not have spoken
                // anyway, so it goes on as without the key.
                if let Some(by) = stood_in
                    && Self::conditions_hold(seen!(self, skill), &self.holding, skill, now_us)
                {
                    if trigger.when != When::Appears {
                        watch.spent = false;
                        watch.disarmed = false;
                        watch.waiting_us = None;
                    }
                    if watch.stood_in_us.is_none() {
                        watch.stood_in_us = Some(now_us);
                        runs.push(Run {
                            held: None,
                            generation: None,
                            skill: skill.name.clone(),
                            events: vec![event(
                                &skill.name,
                                SkillStage::Answered,
                                format!("waits: {by}'s word comes first"),
                                Some(false),
                            )],
                            calls: Vec::new(),
                            ask: None,
                            queue: false,
                            from: None,
                        });
                    }
                    continue;
                }
                let outside = skill
                    .active
                    .is_some_and(|active| minute.is_none_or(|minute| !within(minute, active)));
                let hour_spent =
                    skill
                        .budget
                        .as_ref()
                        .filter(|_| counted)
                        .is_some_and(|(group, _)| {
                            let limit = self
                                .skills
                                .iter()
                                .filter_map(|other| other.budget.as_ref())
                                .filter(|(named, _)| named == group)
                                .map(|(_, per_hour)| *per_hour)
                                .min()
                                .unwrap_or(u32::MAX);
                            self.group_runs.get(group).is_some_and(|began| {
                                began
                                    .iter()
                                    .filter(|at| now_us.saturating_sub(**at) < HOUR_US)
                                    .count() as u64
                                    >= u64::from(limit)
                            })
                        });
                // Within the group's gap of its last run, by the largest
                // gap any member names (#5207: never two nudges close
                // together): held back as a spent hour is.
                let gap_left = skill
                    .budget
                    .as_ref()
                    .filter(|_| counted)
                    .and_then(|(group, _)| {
                        let gap_us = self
                            .skills
                            .iter()
                            .filter(|other| {
                                other
                                    .budget
                                    .as_ref()
                                    .is_some_and(|(named, _)| named == group)
                            })
                            .map(|other| other.budget_gap_us)
                            .max()
                            .unwrap_or(0);
                        let last = self.group_runs.get(group)?.back()?;
                        let since = now_us.saturating_sub(*last);
                        (since < gap_us).then(|| gap_us - since)
                    });
                // Within its `[stop] group`'s `apart` of another member's
                // start (the owner, 27 Nov): held back as a group's gap is,
                // with no count. Only a member naming its own `apart` is
                // held (a member of the group without one, as Posture,
                // is no nudge and never waits a minute).
                // By `[apart]` too (#9053), from outside the `[stop] group`.
                let apart_group = skill
                    .apart
                    .as_ref()
                    .filter(|_| counted)
                    .map(|(group, _)| group.clone());
                // A member's own mark holds it too (#9053, the owner's 17:55
                // call on #9053: at most one wellbeing line an hour, shared
                // by all of them, the same skill included; Seventh's P2 on
                // #9062), save when its own line was never heard: its retry
                // waits only [`UNHEARD_RETRY_US`].
                let apart_left = apart_group.as_deref().and_then(|group| {
                    let apart_us = apart_of(&self.skills, group);
                    let (last, at) = self.apart_ran.get(group)?;
                    let since = now_us.saturating_sub(*at);
                    let own_retry = *last == skill.name && self.unheard_own.contains(&skill.name);
                    (!own_retry && since < apart_us).then(|| apart_us - since)
                });
                // A line never heard, its chance kept: no sooner than
                // [`UNHEARD_RETRY_US`] after the try.
                let retry_left = self
                    .unheard_until
                    .get(&skill.name)
                    .and_then(|until| (now_us < *until).then(|| until - now_us));
                let gap_left = gap_left.or(apart_left).or(retry_left);
                // A member of an `apart` group never starts itself while
                // the person talks with the lamp, nor within
                // [`AFTER_TALK_US`] after (#9053, our person: 1 minute), so
                // a line kept, or never heard and tried again, waits the
                // whole talk, never its pauses.
                let talk_left = apart_group.as_ref().and_then(|_| {
                    if self.talk_open {
                        return Some(AFTER_TALK_US);
                    }
                    let since = now_us.saturating_sub(self.talked_us?);
                    (since < AFTER_TALK_US).then(|| AFTER_TALK_US - since)
                });
                let hour_spent = hour_spent || gap_left.is_some();
                // First come, first served: with the hour free, a member
                // that has waited for it longer, and still waits, goes first,
                // so the first of the group in folder order never takes
                // every hour (#1685's wellbeing skills).
                let behind = skill
                    .budget
                    .as_ref()
                    .filter(|_| counted)
                    .is_some_and(|(group, _)| {
                        self.budget_waits.get(group).is_some_and(|waits| {
                            let mine = waits.get(&skill.name).map_or(now_us, |(first, _)| *first);
                            waits.iter().any(|(name, (first, last))| {
                                *name != skill.name
                                    && now_us.saturating_sub(*last) < BUDGET_WAIT_LIVE_US
                                    && *first < mine
                            })
                        })
                    });
                // The same, first come first served, among the members held
                // by an `apart` (Twelve's HOLD on #8868): the member whose
                // own mark does not hold it, retrying a line never heard,
                // still waits behind another member held for the minute.
                let apart_behind = apart_group.as_deref().is_some_and(|group| {
                    self.apart_waits.get(group).is_some_and(|waits| {
                        let mine = waits.get(&skill.name).map_or(now_us, |(first, _)| *first);
                        waits.iter().any(|(name, (first, last))| {
                            *name != skill.name
                                && now_us.saturating_sub(*last) < BUDGET_WAIT_LIVE_US
                                && *first < mine
                        })
                    })
                });
                if (apart_left.is_some() || apart_behind)
                    && !outside
                    && let Some(group) = &apart_group
                {
                    let wait = self
                        .apart_waits
                        .entry(group.clone())
                        .or_default()
                        .entry(skill.name.clone())
                        .or_insert((now_us, now_us));
                    wait.1 = now_us;
                }
                let behind = behind || apart_behind;
                if (hour_spent || behind)
                    && !outside
                    && let Some((group, _)) = &skill.budget
                {
                    let wait = self
                        .budget_waits
                        .entry(group.clone())
                        .or_default()
                        .entry(skill.name.clone())
                        .or_insert((now_us, now_us));
                    wait.1 = now_us;
                }
                if outside || hour_spent || behind || talk_left.is_some() {
                    if trigger.when != When::Appears {
                        watch.spent = false;
                        watch.disarmed = false;
                        // Held only for the talk (#9053), its chance waits
                        // as one a `[[while]]` holds back for the talk: a
                        // rise is kept for its `wait`, counted from now.
                        if outside || hour_spent || behind {
                            watch.waiting_us = None;
                        } else {
                            watch.waiting_us.get_or_insert(now_us);
                        }
                    }
                    let group = skill
                        .budget
                        .as_ref()
                        .map(|(group, _)| group.as_str())
                        .or_else(|| skill.apart.as_ref().map(|(group, _)| group.as_str()))
                        .or_else(|| stop_group(skill))
                        .unwrap_or("");
                    // Each budget reason is its own gate, so a different
                    // one within 60 s is still said.
                    let (gate, why) = if outside {
                        ("active", "outside its active hours".to_owned())
                    } else if let Some(rest) = gap_left {
                        (
                            "budget-gap",
                            format!("its {group} group ran lately, {} left", left(rest)),
                        )
                    } else if hour_spent {
                        ("budget-hour", format!("its {group} group's hour is spent"))
                    } else if behind {
                        ("budget-first", format!("another {group} skill waits first"))
                    } else {
                        (
                            "after-talk",
                            format!(
                                "they talked with the lamp lately, {} left",
                                left(talk_left.unwrap_or(0))
                            ),
                        )
                    };
                    dropped(&mut self.dropped, watch, &skill.name, gate, now_us, || why);
                    continue;
                }
                if !Self::conditions_hold(seen!(self, skill), &self.holding, skill, now_us) {
                    // Held back by a condition (someone talking): with a
                    // `wait`, the chance is kept while the trigger holds,
                    // and taken at its next message once they hold.
                    // A chance kept is not yet had: the rearm line waits too.
                    let waited = now_us - *watch.waiting_us.get_or_insert(now_us);
                    // Held back by a `drops_kept` condition (#6543, the
                    // privacy slide closed): never kept.
                    let dropping = skill.conditions.iter().enumerate().any(|(at, condition)| {
                        condition.drops_kept
                            && !Self::condition_holds(
                                seen!(self, skill),
                                condition,
                                self.holding.get(&(skill.name.clone(), at)),
                                now_us,
                            )
                    });
                    if waited < trigger.wait_us && !dropping {
                        watch.spent = false;
                        watch.disarmed = false;
                        // A chance kept waiting says so, once a hold: a
                        // matured spell waiting out a talk left no line for
                        // up to its whole `wait` (#6592).
                        let (latest, holding) = (seen!(self, skill), &self.holding);
                        dropped(
                            &mut self.dropped,
                            watch,
                            &skill.name,
                            "wait",
                            now_us,
                            || {
                                format!(
                                    "its while did not hold: kept up to {} s for it (held by {})",
                                    trigger.wait_us / 1_000_000,
                                    Self::held_back(latest, holding, skill, now_us)
                                )
                            },
                        );
                    } else if once && (trigger.once_per_day || trigger.wait_us > 0) {
                        if trigger.once_per_day
                            && let (Some(name), Some(day)) = (
                                &trigger.name,
                                moment.as_ref().and_then(|moment| {
                                    trigger
                                        .during
                                        .as_ref()?
                                        .occurrence_day(moment.day, moment.minute)
                                }),
                            )
                        {
                            self.judged
                                .insert((skill.name.clone(), name.clone()), (day, None));
                        }
                        // A chance let go says so, once: on lamp-06c1
                        // bedtime matured 2 s before the voice had rested
                        // its 30 s, and nothing said why it never came
                        // (#1672). Welcome back's arrivals after a say that
                        // expired were let go in silence, so any trigger's
                        // drop says it too, with the condition that held it
                        // (#2861); a daily one's line is as it was. Without a
                        // `wait` a chance held back is spent, as before.
                        // A word let go past its wait missed its window: its
                        // group is not held again until it runs (#5620).
                        if trigger.stands_in_for_group {
                            self.word_windows.insert(skill.name.clone(), 2);
                        }
                        let held_by = (!trigger.once_per_day).then(|| {
                            Self::held_back(seen!(self, skill), &self.holding, skill, now_us)
                        });
                        runs.push(wait_dropped_run(skill, trigger, held_by));
                    }
                    // Without a `wait`, a chance a condition holds back is
                    // spent here and says so (#2602). One let go past a
                    // `wait` is said by the `chance dropped` line above,
                    // which #3007 gives every trigger with a `wait`, not
                    // here: it must not be said twice.
                    if trigger.wait_us == 0 && !(once && trigger.once_per_day) {
                        let unmet = Self::unmet(seen!(self, skill), &self.holding, skill, now_us);
                        dropped(
                            &mut self.dropped,
                            watch,
                            &skill.name,
                            "while",
                            now_us,
                            || format!("its while did not hold: {unmet}"),
                        );
                    }
                    continue;
                }
                watch.waiting_us = None;
                if trigger.when == When::Changes
                    && (Self::fresh(seen!(self, skill), topic, now_us).is_none()
                        || !watch.changes.observe(&trigger.changes, &value))
                {
                    continue;
                }
                let acts = self.skip_ask
                    || self.ask_policy
                    || skill.kind == SkillKind::Addon
                    || skill.permissions.grants("sleep");
                // Spoken to since the window opened today (the first
                // builder's ruling on bedtime-morning): no greeting, and a
                // daily trigger's day is spent, said once.
                let spoken = trigger.unless_heard
                    && trigger
                        .during
                        .as_ref()
                        .and_then(|window| {
                            opened_us_ago(self.clock, self.daily_clock_trusted, window, now_us)
                        })
                        .is_some_and(|opened_us| {
                            self.heard
                                .at_us
                                .is_some_and(|at| now_us.saturating_sub(at) < opened_us)
                        });
                if spoken && !(trigger.once_per_day && acts) {
                    let opens = trigger
                        .during
                        .as_ref()
                        .map_or_else(String::new, daily::Window::opens);
                    dropped(
                        &mut self.dropped,
                        watch,
                        &skill.name,
                        "spoken",
                        now_us,
                        || format!("spoken to since {opens}"),
                    );
                    continue;
                }
                if trigger.once_per_day && acts {
                    if self.daily_faulted {
                        dropped(
                            &mut self.dropped,
                            watch,
                            &skill.name,
                            "daily",
                            now_us,
                            || "its daily journal is faulted".into(),
                        );
                        continue;
                    }
                    let day = moment.as_ref().and_then(|moment| {
                        trigger
                            .during
                            .as_ref()?
                            .occurrence_day(moment.day, moment.minute)
                    });
                    let claim = match (&mut self.daily, day, trigger.name.as_deref()) {
                        (Some(journal), Some(day), Some(name)) => {
                            journal.claim(&skill.name, name, day)
                        }
                        _ => Err(std::io::Error::other(
                            "daily trigger needs a writable journal and a known local clock",
                        )),
                    };
                    // What a `yields_to` reads: judged today, and when it
                    // took its chance.
                    if let (Ok(true), Some(day), Some(name)) = (&claim, day, &trigger.name) {
                        self.judged.insert(
                            (skill.name.clone(), name.clone()),
                            (day, (!spoken).then_some(now_us)),
                        );
                    }
                    match claim {
                        Ok(true) if spoken => {
                            runs.push(Run {
                                held: None,
                                generation: None,
                                skill: skill.name.clone(),
                                events: vec![event(
                                    &skill.name,
                                    SkillStage::Answered,
                                    format!(
                                        "{} chance let go: spoken to since {}",
                                        said_name(skill, trigger),
                                        trigger
                                            .during
                                            .as_ref()
                                            .map_or_else(String::new, daily::Window::opens)
                                    ),
                                    Some(false),
                                )],
                                calls: Vec::new(),
                                ask: None,
                                queue: false,
                                from: None,
                            });
                            continue;
                        }
                        Ok(true) => {}
                        Ok(false) => {
                            dropped(
                                &mut self.dropped,
                                watch,
                                &skill.name,
                                "daily",
                                now_us,
                                || "its day already claimed".into(),
                            );
                            continue;
                        }
                        Err(error) => {
                            self.daily_faulted = true;
                            runs.push(Run {
                                held: None,
                                generation: Some(self.generation.clone()),
                                skill: skill.name.clone(),
                                events: vec![event(
                                    &skill.name,
                                    SkillStage::Answered,
                                    format!("daily chance withheld: {error}"),
                                    Some(false),
                                )],
                                calls: Vec::new(),
                                ask: None,
                                queue: false,
                                from: Some((index, None)),
                            });
                            continue;
                        }
                    }
                }
                // This hello is the morning's moment (the first builder on
                // #2757): the trigger it yields to has that day claimed, as
                // its own greeting would, so a later face is not given it.
                if acts && let Some((other, name, day)) = claims {
                    let claimed = match &mut self.daily {
                        Some(journal) => journal.claim(other, name, day),
                        None => Err(std::io::Error::other("no daily journal")),
                    };
                    let why = match claimed {
                        Ok(true) => {
                            self.judged
                                .insert((other.clone(), name.clone()), (day, None));
                            Some(format!(
                                "{name} chance let go: {} already greeted this morning",
                                skill.name
                            ))
                        }
                        Ok(false) => None,
                        Err(error) => {
                            self.daily_faulted = true;
                            Some(format!("daily chance withheld: {error}"))
                        }
                    };
                    if let Some(why) = why {
                        runs.push(Run {
                            held: None,
                            generation: None,
                            skill: other.clone(),
                            events: vec![event(other, SkillStage::Answered, why, Some(false))],
                            calls: Vec::new(),
                            ask: None,
                            queue: false,
                            from: None,
                        });
                    }
                }
                let held = match trigger.when {
                    When::Appears => format!(
                        "it appeared on {topic} after {} s without",
                        watch.away_us / 1_000_000
                    ),
                    When::Present => format!("{topic} has held for {} s", held_us / 1_000_000),
                    When::Changes => format!("{topic} selected values changed or became eligible"),
                };
                let mut question = question(skill);
                if question["act"] == "hello" {
                    question["away_min"] = json!(watch.away_us / 60_000_000);
                    question["there_s"] = json!(held_us / 1_000_000);
                }
                if acts {
                    // A write's start, as it was before: given back if the
                    // write waits for the owner's yes (#6066), or if a note
                    // that may end unsaid does (#6543), or if a `[stop]
                    // group`'s line is never heard (#6543: the seen
                    // reactions' rest counts from a line heard).
                    if skill.writes_a_service()
                        || skill.may_end_unsaid()
                        || stop_group(skill).is_some()
                    {
                        self.unwritten.insert(
                            skill.name.clone(),
                            Spent {
                                at_us: now_us,
                                index,
                                since_us: watch.since_us,
                                ran_us: watch.ran_us,
                                day: self.day_runs.get(&skill.name).copied(),
                                group_ran: self.group_ran.get(&skill.name).copied(),
                                group: skill
                                    .budget
                                    .as_ref()
                                    .filter(|_| counted)
                                    .map(|(group, _)| group.clone()),
                                nudge: None,
                                disarmed: rearm_line.is_some(),
                            },
                        );
                    }
                    watch.ran_us = Some(now_us);
                    watch.said.clear();
                    instead = trigger.instead_of.as_ref();
                    // Its own run is its own: no word's hand-over after it.
                    watch.stood_in_us = None;
                    if trigger.stands_in_for_group {
                        stood_in_for.push(skill.name.clone());
                        self.word_windows.remove(&skill.name);
                    } else if trigger.name.as_ref().is_some_and(|name| {
                        skill.triggers.iter().any(|word| {
                            word.stands_in_for_group
                                && word
                                    .follows
                                    .as_ref()
                                    .is_some_and(|(other, _)| other == name)
                        })
                    }) {
                        // A window for the word opens; a second since it
                        // last ran means the first closed without it.
                        let windows = self.word_windows.entry(skill.name.clone()).or_insert(0);
                        *windows = windows.saturating_add(1).min(2);
                    }
                    // Counted as the cooldown is: when the run is started,
                    // or asked of the Policy (#1685).
                    if nudge && skill.most_a_day.is_some() {
                        let count = self.day_runs.entry(skill.name.clone()).or_insert((day, 0));
                        if count.0 != day {
                            *count = (day, 0);
                        }
                        count.1 += 1;
                    }
                    if !nudge {
                        // A word after a nudge: its say is not the nudge's.
                        self.unsaid_from.remove(&skill.name);
                        self.apart_day_from.remove(&skill.name);
                    }
                    if let Some((group, _)) = skill.budget.as_ref().filter(|_| counted) {
                        if group_per_day(&self.skills, group).is_some() {
                            let count = self.group_day.entry(group.clone()).or_insert((day, 0));
                            if count.0 != day {
                                *count = (day, 0);
                            }
                            count.1 += 1;
                        }
                        let began = self.group_runs.entry(group.clone()).or_default();
                        began.retain(|at| now_us.saturating_sub(*at) < HOUR_US);
                        began.push_back(now_us);
                        self.group_ran.insert(skill.name.clone(), now_us);
                        self.unsaid_from.insert(skill.name.clone(), now_us);
                        if let Some(waits) = self.budget_waits.get_mut(group) {
                            waits.remove(&skill.name);
                            waits.retain(|_, (_, last)| {
                                now_us.saturating_sub(*last) < BUDGET_WAIT_LIVE_US
                            });
                        }
                    } else if nudge && stop_group(skill).is_some() {
                        // A `[stop] group`'s function (#7401) still stops
                        // the one that came last, and a run never heard is
                        // not that one ([`Engine::unsaid`]).
                        self.group_ran.insert(skill.name.clone(), now_us);
                        self.unsaid_from.insert(skill.name.clone(), now_us);
                    }
                    // Its `apart` group's mark, by `[stop] apart` or by
                    // `[apart]` (#9053).
                    if nudge
                        && counted
                        && skill.budget.is_none()
                        && let Some((group, _)) = &skill.apart
                    {
                        self.apart_ran
                            .insert(group.clone(), (skill.name.clone(), now_us));
                        // A new line: held by this mark, unless never heard.
                        self.unheard_own.remove(&skill.name);
                        if apart_per_day_of(&self.skills, group).is_some() {
                            let count = self
                                .group_day
                                .entry(apart_day_key(group))
                                .or_insert((day, 0));
                            if count.0 != day {
                                *count = (day, 0);
                            }
                            count.1 += 1;
                            self.apart_day_from
                                .insert(skill.name.clone(), (group.clone(), now_us));
                        }
                        if let Some(waits) = self.apart_waits.get_mut(group) {
                            waits.remove(&skill.name);
                            waits.retain(|_, (_, last)| {
                                now_us.saturating_sub(*last) < BUDGET_WAIT_LIVE_US
                            });
                        }
                    }
                    // Asked of the Policy, a run is watched for once it is
                    // made ([`Engine::made`]): a no shows nothing to ignore.
                    if nudge && !(self.ask_policy || asks_anyway(skill, self.skip_ask)) {
                        if let Some(spent) = self.unwritten.get_mut(&skill.name) {
                            spent.nudge = Some(self.nudges.get(&skill.name).copied());
                        }
                        nudged(&mut self.nudges, seen!(self, skill), skill, now_us);
                    }
                    // Its end is told even if the Policy says no: with no
                    // run holding anything, the program lets it pass.
                    watch.open = skill.holds_until_ends();
                }
                let run = decide(
                    skill,
                    skill
                        .scheduled_run(Some(trigger))
                        .then_some(&self.generation),
                    held,
                    (self.skip_ask, self.ask_policy),
                    question,
                    || {
                        calls_with(
                            seen!(self, skill),
                            &self.picked,
                            skill,
                            Some(trigger),
                            now_us,
                            &Value::Null,
                            None,
                            self.desk_time.then_some(self.clock),
                        )
                    },
                );
                // Made now, its ask skipped: a read is under way from here.
                // Asked of the Policy, from its yes ([`Engine::made`]).
                if run.ask.is_none() && !run.calls.is_empty() && skill.reads_a_service() {
                    read_made(&mut self.reads, self.clock, &skill.name, now_us);
                }
                runs.push(Run {
                    from: Some((index, None)),
                    ..run
                });
            }
            item_runs.sort_by(|(a, _), (b, _)| item_order(a).cmp(&item_order(b)));
            runs.extend(item_runs.into_iter().map(|(_, run)| run));
        }
        // A word that stood in for its group's waiting nudges (#5620): each
        // nudge's chance was this word's, so its cooldown begins now.
        for by in stood_in_for {
            let Some(word) = self.skills.iter().find(|skill| skill.name == by) else {
                continue;
            };
            let held: Vec<(String, usize)> = self
                .skills
                .iter()
                .filter(|held| stands_in_holds(word, held))
                .map(|held| (held.name.clone(), held.triggers.len()))
                .collect();
            for (other, triggers) in held {
                let mut waited = false;
                for index in 0..triggers {
                    if let Some(watch) = self.watches.get_mut(&(other.clone(), index))
                        && watch.stood_in_us.take().is_some()
                    {
                        watch.ran_us = Some(now_us);
                        waited = true;
                    }
                }
                if waited {
                    runs.push(Run {
                        held: None,
                        generation: None,
                        skill: other.clone(),
                        events: vec![event(
                            &other,
                            SkillStage::Answered,
                            format!("done: {by}'s word stood in for it"),
                            Some(false),
                        )],
                        calls: Vec::new(),
                        ask: None,
                        queue: false,
                        from: None,
                    });
                }
            }
        }
        runs
    }

    /// When `skill`'s tool last ran ([`Engine::tool`], `[again]`'s clock),
    /// if it did.
    pub fn tool_ran_at(&self, skill: &str) -> Option<u64> {
        self.tool_ran.get(skill).copied()
    }

    /// `skill`'s tool's run taken back, its last run's time as it was
    /// (`before`): a call refused after [`Engine::tool`] marked it run
    /// (#8475's named-ask gate, the first builder's P3 on #8550), so an
    /// `[again]` skill's next named ask is not told its again line.
    pub fn tool_not_run(&mut self, skill: &str, before: Option<u64>) {
        match before {
            Some(at) => {
                self.tool_ran.insert(skill.to_owned(), at);
            }
            None => {
                self.tool_ran.remove(skill);
            }
        }
    }

    /// The model called `name` with `args`: the first skill whose tool it is
    /// runs its steps. A person asked, so the Policy is not asked.
    /// The arguments must be the tool's (`Null`: none given), and its
    /// `[[while]]` conditions must hold as for a trigger: on a value that
    /// still lasts, for their `for`. `Err` says why not, in words the lamp
    /// can say, or, for arguments that are not the tool's, which are.
    /// `[again]` refuses it within its `within` of the tool's last run, from
    /// when that run began, with none of its entries among the whole words
    /// of the newest thing heard (its pieces joined, as the voice joins
    /// them) if it began after that run began; the model reads its `told`.
    /// The run is taken as made: [`Engine::tool_ran`] is marked.
    pub fn tool(&mut self, name: &str, args: &Value, now_us: u64) -> Result<Run, String> {
        let run = self.tool_with_requested_audio(name, args, now_us, false)?;
        self.tool_ran(&run.skill, now_us);
        Ok(run)
    }

    /// The runtime's explicit opt-in; the private spoken context is still
    /// required by the offer authority before the result can leave Skills.
    /// Nothing is marked: once the run really starts (past the program's
    /// own refusals, such as a body that is down), [`Engine::tool_ran`].
    pub fn tool_with_requested_audio(
        &mut self,
        name: &str,
        args: &Value,
        now_us: u64,
        permitted: bool,
    ) -> Result<Run, String> {
        // A search's `found` is the program's to answer, never a run: here
        // (the skill folders' recorded tests) it is refused, so it is never
        // taken as a look at the desk (#2262).
        if self
            .skills
            .iter()
            .any(|skill| skill.tool.as_deref() == Some(name) && skill.search_found(args).is_some())
        {
            return Err(FOUND_BEFORE_A_LOOK.into());
        }
        let sharing: Vec<String> = self
            .skills
            .iter()
            .filter(|skill| skill.stop.as_ref().is_some_and(|stop| stop.tool == name))
            .map(|skill| skill.name.clone())
            .collect();
        if !sharing.is_empty() {
            return self.stop(&sharing, name, args, now_us);
        }
        let skill = self
            .skills
            .iter()
            .find(|skill| skill.tool.as_deref() == Some(name))
            .ok_or("No skill of mine does that just now.")?;
        // An installable skill (made, added from a file, from the Store)
        // turned off by a person, by voice or in the app (#7562's row on
        // lamp-9adf, 18 Nov: btc price, turned off by voice, ran its task
        // when the model called its function): its function runs nothing
        // until it is turned back on, as the running program has the `off`
        // file (read again within 2 s). A skill the lamp ships keeps its
        // function, as before; a `[stop]` function, above, still turns one
        // back on.
        if skill.kind == SkillKind::Installable && self.off.contains(&skill.name) {
            return Err(TOOL_TURNED_OFF.into());
        }
        // A tool's run is not the nudge an unsaid say gives back (#5207).
        self.unsaid_from.remove(&skill.name);
        if skill.requested_audio().is_some() && !permitted {
            return Err("Requested audio is disabled or has no spoken context.".into());
        }
        arguments(skill, args)?;
        if !Self::conditions_hold(seen!(self, skill), &self.holding, skill, now_us) {
            return Err("I can't do that just now.".into());
        }
        let ran = self.tool_ran.get(&skill.name).copied();
        if let (Some(again), Some(ran)) = (&skill.again, ran)
            && now_us.saturating_sub(ran) < again.within_us
        {
            let asked = self.heard.began_us.is_some_and(|began_us| began_us > ran) && {
                let heard = words(&self.heard.text);
                again.if_heard.iter().any(|entry| {
                    heard
                        .windows(entry.len())
                        .any(|run| run == entry.as_slice())
                })
            };
            if !asked {
                return Err(again.told.clone());
            }
        }
        Ok(Run {
            held: None,
            generation: skill.scheduled_run(None).then(|| self.generation.clone()),
            skill: skill.name.clone(),
            events: vec![event(
                &skill.name,
                SkillStage::Triggered,
                format!("the model called {name} with {args}"),
                None,
            )],
            calls: self.told_knowledge(
                skill,
                self.told_history(
                    skill,
                    calls_with(
                        seen!(self, skill),
                        &self.picked,
                        skill,
                        None,
                        now_us,
                        args,
                        None,
                        self.desk_time.then_some(self.clock),
                    ),
                    now_us,
                ),
                args,
                now_us,
            ),
            ask: None,
            queue: false,
            from: None,
        })
    }

    /// The skill `name` run once now, as its owner asked by voice
    /// (`pai_voice::made_run`; lamp-9adf, 15 Nov at 15:49 and 15:52: "Run
    /// my unread mail skill now, please." was read back, since a made skill
    /// has a trigger and no tool, and nothing ran): its steps as its one
    /// trigger would make them (all its steps but another trigger's), with
    /// none of a trigger's own: a person asked, so, as for a tool, the
    /// Policy is not asked and its `[[while]]`, quiet hours, cooldown, day's
    /// most and group's hour are neither asked nor spent. What its steps do
    /// is held to every bound a trigger's run is, where it is made (a
    /// task's runs a day, one at a time, its owner's yes; a read's once a
    /// day and its room; a write's yes). Off or snoozed, not loaded, or a
    /// step held until its trigger ends (which never comes here) is `Err`,
    /// in words the lamp can say. Nothing is marked: once the run is made,
    /// [`Engine::ran_now`].
    pub fn run_now(&mut self, name: &str, now_us: u64) -> Result<Run, String> {
        let skill = self
            .skills
            .iter()
            .find(|skill| skill.name == name)
            .ok_or("it isn't on the lamp now")?;
        if self.stopped(name, now_us) {
            return Err("it is turned off or snoozed".into());
        }
        let trigger = match skill.triggers.as_slice() {
            [one] => Some(one),
            _ => None,
        };
        let calls = calls_with(
            seen!(self, skill),
            &self.picked,
            skill,
            trigger,
            now_us,
            &Value::Null,
            None,
            self.desk_time.then_some(self.clock),
        );
        if calls.is_empty() {
            return Err("it has nothing to do but at its own moment".into());
        }
        if calls.iter().any(Call::held_until_ends) {
            return Err("it lasts only while its moment holds, so it runs only then".into());
        }
        // Its own words answer the person who asked: said after a second
        // of quiet, as a due reminder's ([`MOST_SAY_PRIORITY`]), never the
        // say service's 15 s after a turn at the normal priority (lamp-9adf,
        // 16 Nov 15:36: "Lamp, moon time." had its skill's line 20 s after
        // the call). Only with `PAI_MADE_SKILL_ASKS` on: off, its steps
        // keep their own priority, as before.
        let raised = pai_voice::made_skill::asks_on();
        let calls = calls
            .into_iter()
            .map(|call| match call {
                Call::Words(mut words) if raised => {
                    words.priority = words.priority.max(MOST_SAY_PRIORITY);
                    Call::Words(words)
                }
                call => call,
            })
            .collect();
        let run = Run {
            held: None,
            generation: skill.scheduled_run(None).then(|| self.generation.clone()),
            skill: skill.name.clone(),
            events: vec![event(
                &skill.name,
                SkillStage::Triggered,
                "its owner asked by voice to run it now".into(),
                None,
            )],
            calls,
            ask: None,
            queue: false,
            from: None,
        };
        Ok(run)
    }

    /// The tool run of skill `name` started at `now_us`: its `[again]`
    /// while counts from here. A call refused after the engine let it
    /// through (the body is down, no measured gaze) is no run, so a dance
    /// refused while the body was down is not "just danced" (#8640's row
    /// on lamp 16345).
    pub fn tool_ran(&mut self, name: &str, now_us: u64) {
        self.tool_ran.insert(name.to_owned(), now_us);
    }

    /// [`Engine::run_now`]'s run of `name` made at `now_us`: a read is
    /// under way from here, as a trigger's is once made.
    pub fn ran_now(&mut self, name: &str, now_us: u64) {
        if self
            .skills
            .iter()
            .any(|skill| skill.name == name && skill.reads_a_service())
        {
            read_made(&mut self.reads, self.clock, name, now_us);
        }
    }
}

/// What was heard of the newest thing said, joined from its pieces on
/// `voice/heard` as `crates/voice/src/thread.rs` joins them.
#[derive(Debug, Default)]
struct Heard {
    text: String,
    /// When its first piece came: the utterance counts for `[again]` only
    /// if it began after the last run began, so the ask's own words (and a
    /// noise joined to them) never unlock the next call.
    began_us: Option<u64>,
    /// When its newest piece came.
    at_us: Option<u64>,
    /// Its newest piece was the last: the next begins another.
    finished: bool,
}

impl Heard {
    /// A piece: added to what was heard, which begins again after a piece
    /// that finished it, or after one that waited more than 20 s for more.
    fn piece(&mut self, text: &str, finished: bool, now_us: u64) {
        let stale = self
            .at_us
            .is_some_and(|at| now_us.saturating_sub(at) > HEARD_WITHIN_US);
        if self.finished || stale || self.began_us.is_none() {
            self.text.clear();
            self.finished = false;
            self.began_us = Some(now_us);
        }
        add_heard(&mut self.text, text, HEARD_BYTES);
        self.at_us = Some(now_us);
        self.finished = finished;
    }
}

/// One tool call's admission, shared by the socket that waits for it and
/// the loop that runs it: whichever comes first, the run committed or the
/// caller told it timed out, wins, and the other then cannot happen.
#[derive(Clone, Default)]
pub struct Admission(std::sync::Arc<std::sync::atomic::AtomicU8>);

impl Admission {
    const PENDING: u8 = 0;
    const COMMITTED: u8 = 1;
    const CANCELLED: u8 = 2;

    fn settle(&self, to: u8) -> bool {
        use std::sync::atomic::Ordering;
        self.0
            .compare_exchange(Self::PENDING, to, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// The loop is about to answer and run it: false if the caller gave up.
    pub fn commit(&self) -> bool {
        self.settle(Self::COMMITTED)
    }

    /// The caller gives up: false if the loop committed first, whose answer
    /// is then on its way.
    pub fn cancel(&self) -> bool {
        self.settle(Self::CANCELLED)
    }
}

/// What the Policy is asked of a skill the lamp starts itself: its act, a
/// hello, news of work, a reminder the person set, or anything else.
fn question(skill: &Skill) -> Value {
    let act = match skill.policy.as_str() {
        "hello" | "news" | "reminder" => skill.policy.as_str(),
        _ => "unprompted",
    };
    json!({ "skill": skill.name, "act": act })
}

/// Whether a skill is asked of the Policy with `PAI_SKILLS_ASK=skip`: one
/// whose `[ask]` is the Policy's `hello` (Welcome back), so that its hard
/// rules, among them one hello an hour to the same person, hold on every
/// lamp (the first builder, 30 Oct, on the launch testers' findings). Every
/// other skill acts at once under skip, as before.
pub fn asks_anyway(skill: &Skill, skip_ask: bool) -> bool {
    skip_ask && skill.policy == HELLO
}

/// The Policy's question asked even with `PAI_SKILLS_ASK=skip`
/// ([`asks_anyway`]).
pub const HELLO: &str = "hello";

/// A trigger held: with `(skip_ask, ask_policy)`, the Policy is asked
/// `question` and the calls wait for its answer, or the ask is skipped and
/// they are made, or neither, and nothing is done. The calls are made only
/// when the run may go ahead.
fn decide(
    skill: &Skill,
    generation: Option<&Arc<()>>,
    held: String,
    (skip_ask, ask_policy): (bool, bool),
    question: Value,
    made: impl FnOnce() -> Vec<Call>,
) -> Run {
    // An add-on asks nobody here: what it proposes goes to its judge, which
    // keeps or drops each proposal (`docs/addons.md`). Nor does the night's
    // sleep (#940): it is the creature's own, as the built-in one was.
    let unasked = match (skill.kind, skill.permissions.grants("sleep")) {
        (SkillKind::Addon, _) => Some("an add-on: its proposals go to the judge on addon/proposal"),
        (_, true) => Some("the lamp's own sleep: asked of nobody"),
        _ => None,
    };
    if let Some(why) = unasked {
        let events = vec![
            event(&skill.name, SkillStage::Triggered, held, None),
            event(&skill.name, SkillStage::Answered, why.into(), Some(true)),
        ];
        return Run {
            held: None,
            generation: generation.cloned(),
            skill: skill.name.clone(),
            events,
            calls: made(),
            ask: None,
            queue: false,
            from: None,
        };
    }
    let mut events = vec![
        event(&skill.name, SkillStage::Triggered, held, None),
        event(
            &skill.name,
            SkillStage::Asked,
            format!("policy {}", skill.policy),
            None,
        ),
    ];
    let run = |events, calls, ask| Run {
        held: None,
        generation: generation.cloned(),
        skill: skill.name.clone(),
        events,
        calls,
        ask,
        queue: false,
        from: None,
    };
    if ask_policy || asks_anyway(skill, skip_ask) {
        return run(events, made(), Some(question));
    }
    if !skip_ask {
        events.push(event(
            &skill.name,
            SkillStage::Answered,
            "PAI_SKILLS_ASK is not set: nothing the lamp starts itself is done \
             (PAI_SKILLS_ASK=policy asks the Policy's gate, skip acts without asking)"
                .into(),
            Some(false),
        ));
        return run(events, Vec::new(), None);
    }
    events.push(event(
        &skill.name,
        SkillStage::Answered,
        "the ask is skipped (PAI_SKILLS_ASK=skip): PAI_SKILLS_ASK=policy asks the Policy's gate"
            .into(),
        Some(true),
    ));
    run(events, made(), None)
}

/// Whether `args` are what the skill's tool takes: its choice, one of its
/// values, and its flag, true or false, each optional; nothing else.
fn arguments(skill: &Skill, args: &Value) -> Result<(), String> {
    let given = match args {
        Value::Null => return Ok(()),
        Value::Object(given) => given,
        _ => return Err("the arguments are an object".into()),
    };
    for (key, value) in given {
        match (&skill.choice, &skill.flag) {
            (Some(choice), _) if *key == choice.name => {
                if !value
                    .as_str()
                    .is_some_and(|value| choice.one_of.iter().any(|one| one == value))
                {
                    return Err(format!("{key} is one of {:?}", choice.one_of));
                }
            }
            (_, Some(flag)) if *key == flag.name => {
                if !value.is_boolean() {
                    return Err(format!("{key} is true or false"));
                }
            }
            _ => return Err(format!("{key} is not an argument of this tool")),
        }
    }
    Ok(())
}

/// Whether a trigger's message chooses something, for a skill whose
/// `[choice]` is read from it (`field`, #1669 (e)): only a value in
/// `one_of` lets it hold, so a message that chooses nothing neither runs
/// the skill, nor asks the Policy, nor starts its cooldown (the reviewer on
/// #2012: a departure from the middle used up Watch you leave's ten
/// minutes). Every other skill's trigger is as its test says.
fn chooses(skill: &Skill, value: &Value) -> bool {
    skill
        .choice
        .as_ref()
        .and_then(|choice| Some((choice.field.as_deref()?, choice)))
        .is_none_or(|(field, choice)| {
            value[field]
                .as_str()
                .is_some_and(|chosen| choice.one_of.iter().any(|one| one == chosen))
        })
}

/// One of `count`, picked from the time: the same time picks the same, so a
/// replay is the same each time.
fn pick(now_us: u64, count: usize) -> usize {
    ((now_us.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) % count as u64) as usize
}

/// One of `count` lines, picked from the time as [`pick`] does, but never
/// `last`, the one picked before: with two or more, one of the others.
fn next_line(now_us: u64, count: usize, last: Option<usize>) -> usize {
    match last {
        Some(last) if count > 1 && last < count => (last + 1 + pick(now_us, count - 1)) % count,
        _ => pick(now_us, count),
    }
}

/// [`calls_with`] with the sitting off: a note's [`SITTING_SLOT`] dropped.
#[cfg(test)]
fn calls(
    latest: &HashMap<String, (Value, u64, Option<u64>)>,
    picked: &std::sync::Mutex<HashMap<String, usize>>,
    skill: &Skill,
    trigger: Option<&Trigger>,
    now_us: u64,
    args: &Value,
    item: Option<&str>,
) -> Vec<Call> {
    calls_with(latest, picked, skill, trigger, now_us, args, item, None)
}

/// A skill's steps as calls now. The face to look at: the largest in the
/// newest list of faces that still lasts. With none, the other steps go on.
/// Only the steps for every trigger and those for `trigger`. A list of
/// lines gives one of them, never the one the skill picked last
/// ([`next_line`]). A note's [`SITTING_SLOT`] is filled from `sitting`, the
/// engine's local clock when [`DESK_TIME_ENVIRONMENT`] is on (`Some(None)`:
/// on, the clock not known), and dropped when it is off (`None`) or the
/// sitting is not known ([`sitting_now`], #7694).
#[allow(clippy::too_many_arguments)]
fn calls_with(
    latest: &HashMap<String, (Value, u64, Option<u64>)>,
    picked: &std::sync::Mutex<HashMap<String, usize>>,
    skill: &Skill,
    trigger: Option<&Trigger>,
    now_us: u64,
    args: &Value,
    item: Option<&str>,
    sitting: Option<Option<(i32, u64, u64)>>,
) -> Vec<Call> {
    let fired = trigger.and_then(|trigger| trigger.name.as_ref());
    let face = Engine::fresh(latest, Faces::TOPIC, now_us).and_then(|faces| {
        serde_json::from_value::<Faces>(faces.clone())
            .ok()?
            .faces
            .into_iter()
            .max_by(|a, b| (a.ymax - a.ymin).total_cmp(&(b.ymax - b.ymin)))
            .map(|face| {
                (
                    face.xmin + face.xmax - 1.0,
                    face.ymin + face.ymax - 1.0,
                    face.ymax - face.ymin,
                )
            })
    });
    let chosen = skill
        .choice
        .as_ref()
        .and_then(|choice| match (&choice.field, trigger) {
            // The trigger's own message, as it fired (#1669 (e)).
            (Some(field), Some(trigger)) => latest
                .get(&trigger.topic)
                .and_then(|(value, _, _)| value[field.as_str()].as_str()),
            (Some(_), None) => None,
            (None, _) => args[&choice.name].as_str().or(choice.default.as_deref()),
        });
    let twice = skill
        .flag
        .as_ref()
        .is_some_and(|flag| args[&flag.name] == true);
    // A note's number, from the trigger's own message as it fired (#6543);
    // a run with no trigger, or no number there, says the note without it.
    let reading = trigger.and_then(|trigger| latest.get(&trigger.topic).map(|(value, _, _)| value));
    let counted = |words: &Words| match &words.count {
        Some(count) => Words {
            words: count.said(reading),
            count: None,
            ..words.clone()
        },
        None => words.clone(),
    };
    skill
        .steps
        .iter()
        .filter(|(on, _)| match on {
            None => true,
            Some(Only::Trigger(on)) => Some(on) == fired,
            Some(Only::Choice(values)) => {
                chosen.is_some_and(|chosen| values.iter().any(|value| value == chosen))
            }
        })
        .flat_map(|(_, step)| match step {
            Step::Call(Call::Gaze { .. }) => face
                .map(|face| Call::Gaze { face: Some(face) })
                .into_iter()
                .collect(),
            // An item's run names its task to the voice, by a numeric key,
            // and only on a `from = "tasks"` ask: the voice refuses `task`
            // on any other (#1237).
            Step::Call(Call::SayFrom(source, _)) => {
                let task = matches!(*source, Source::Tasks | Source::Onboarding)
                    .then(|| item.and_then(|name| name.parse().ok()))
                    .flatten();
                vec![Call::SayFrom(*source, task)]
            }
            Step::Call(Call::Words(words)) => vec![Call::Words(counted(words))],
            Step::Call(Call::Say(note)) => vec![Call::Say(sitting_told(
                note,
                sitting.and_then(|clock| sitting_now(latest, skill, clock, now_us)),
            ))],
            Step::Call(other) => vec![other.clone()],
            Step::Lines(lines) => {
                let mut picked = picked
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let line = next_line(now_us, lines.len(), picked.get(&skill.name).copied());
                picked.insert(skill.name.clone(), line);
                vec![Call::Words(counted(&lines[line]))]
            }
            Step::Gesture { by, again } => {
                let names: Vec<&String> =
                    match by.iter().find(|(value, _)| Some(value.as_str()) == chosen) {
                        Some((_, names)) => names.iter().collect(),
                        None => by.iter().flat_map(|(_, names)| names).collect(),
                    };
                let name = names[pick(now_us, names.len())].clone();
                vec![Call::Gesture(name); if *again && twice { 2 } else { 1 }]
            }
        })
        .collect()
}

/// The local minute of the day at `at_us`, by the engine's clock (its UTC
/// offset in minutes, and a monotonic time with its wall time, ms).
fn minute_at((offset, clock_us, unix_ms): (i32, u64, u64), at_us: u64) -> u16 {
    let ms = i128::from(unix_ms) + (i128::from(at_us) - i128::from(clock_us)) / 1_000;
    let minutes = ms.div_euclid(60_000) + i128::from(offset);
    minutes.rem_euclid(1_440) as u16
}

/// The current sitting as a note says it ([`SITTING_SLOT`], #7694): the
/// whole minutes of `room/activity`'s `sitting_s` and, with the local clock
/// known, when it began. Only for a core skill (one the lamp ships, never a
/// made, Store or pushed one) that may read `room/activity`, and
/// only from its newest value that still lasts with a sitting under way;
/// otherwise none. Context for a follow-up, said only if they ask: "(Measured:
/// at the desk 47 minutes, since 14:12. Tell it only if asked, rounded.)".
fn sitting_now(
    latest: &HashMap<String, (Value, u64, Option<u64>)>,
    skill: &Skill,
    clock: Option<(i32, u64, u64)>,
    now_us: u64,
) -> Option<String> {
    if skill.kind != SkillKind::Core
        || !skill
            .permissions
            .topics
            .iter()
            .any(|topic| topic == RoomActivity::TOPIC)
    {
        return None;
    }
    let sitting_s = Engine::fresh(latest, RoomActivity::TOPIC, now_us)
        .and_then(|value| serde_json::from_value::<RoomActivity>(value.clone()).ok())
        .map(|activity| activity.sitting_s)
        .filter(|sitting_s| *sitting_s > 0)?;
    let began = clock
        .map(|clock| {
            let minute = minute_at(
                clock,
                now_us.saturating_sub(u64::from(sitting_s) * 1_000_000),
            );
            format!(", since {}:{:02}", minute / 60, minute % 60)
        })
        .unwrap_or_default();
    // Short, and first in the note: the voice's thread keeps a written
    // note's first 300 bytes (`pai_voice::thread`, `PERSON_BYTES`).
    Some(format!(
        "(Measured: at the desk {} minutes{began}. Tell it only if asked, rounded.)",
        sitting_s / 60
    ))
}

/// `note` with its [`SITTING_SLOT`] filled with `told`, or, with none,
/// dropped: one space where it stood between words, none at an end, so a
/// note whose slot is dropped is the note as it was before the slot.
fn sitting_told(note: &str, told: Option<String>) -> String {
    let Some((before, after)) = note.split_once(SITTING_SLOT) else {
        return note.to_owned();
    };
    [
        before.trim_end(),
        told.as_deref().unwrap_or_default(),
        after.trim_start(),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" ")
}

/// The tools file the voice reads beside the actions part's `tools.json`:
/// each skill's tool, described with the skill's description. Skills from
/// [`load_all`] have a name each ([`load_each`]); in any other list a name an
/// earlier skill took is left out, as [`Engine::tool`] runs the first.
///
/// Beside `tools`, `body` names the tools whose skill asks for the body
/// (`[permissions] body`), when any does: a text from the Autonomous app
/// never runs one, since a lamp that moves for a text nobody in the room sent
/// looks wrong (#1673, the first builder, 19 Oct). A key of the file's own,
/// not of each tool, which the voice's function declarations refuse.
/// `core` names the tools of core skills ([`SkillKind::Core`]), when any:
/// at a session's bound of functions the voice never cuts one of them, and
/// cuts others first (the owner's rule, on #2614). A core skill's `[stop]`
/// function is named too (the wellbeing skills' `wellbeing_nudges`, shared
/// with an installable skill or not), and `stay_plugged_in` with a core
/// unplug skill, so `use_skill`'s lines keep every core skill's function
/// whole past their bound (`pai_voice::use_skill::section`).
/// `searches` gives, by tool, a search's note and walk, when any says them
/// (`[search]`'s `note`, `walk` and `looked`, and its choice's `default`):
/// the second voice route's note and walk read them (docs/second-voice.md).
/// The lists include enabled skills only, even when given the inventory.
/// Each is in the tools' names' order, whatever order `skills` is in, so
/// the voice's cut past its bound, the last first, is by name.
pub fn tools_file(skills: &[Skill]) -> Value {
    tools_file_with_requested_audio(skills, requested_audio::from_environment())
}

/// [`tools_file`] with requested audio said by the caller, for
/// deterministic tests. Package validation uses the loader and does not
/// grant execution or advertisement.
/// Body and core metadata follow the same enabled/media filters and first
/// emitted name as the tools; an omitted definition cannot add a body grant
/// or core priority.
/// Guard mode's `keep_watch` is described by [`watch::WORDS_V2_DESCRIPTION`]
/// and [`watch::WORDS_V2_TURN`] (#2827). `"when"` maps each tool that has
/// one to it (#6218): a skill's tool to its `SKILL.md`'s, a `[stop]`
/// function to the `[stop]` `when` of the skill it was taken from (the
/// first in order, as its `about`), and `stay_plugged_in` to
/// [`unplug::STAY_WHEN`]; no tool with one, and there is no `"when"`.
pub fn tools_file_with_requested_audio(skills: &[Skill], enabled: bool) -> Value {
    let mut whens = serde_json::Map::new();
    let mut asks = serde_json::Map::new();
    let mut made_asks = serde_json::Map::new();
    let mut tools: Vec<Value> = Vec::new();
    let mut moving: Vec<&str> = Vec::new();
    let mut core: Vec<&str> = Vec::new();
    let mut searches = serde_json::Map::new();
    for skill in skills.iter().filter(|skill| skill.enabled) {
        if skill.requested_audio().is_some() && !enabled {
            continue;
        }
        if let Some(name) = &skill.tool
            && !tools.iter().any(|tool| tool["name"] == *name)
        {
            if skill.permissions.body {
                moving.push(name);
            }
            if skill.kind == SkillKind::Core {
                core.push(name);
            }
            if let Some(search) = &skill.search
                && let Some(note) = &search.note
            {
                let default = skill
                    .choice
                    .as_ref()
                    .and_then(|choice| choice.default.clone());
                searches.insert(
                    name.clone(),
                    json!({"note": note, "walk": search.walk, "looked": search.looked, "default": default}),
                );
            }
            let reworded = skill.name == watch::GUARD;
            let description = if reworded {
                watch::WORDS_V2_DESCRIPTION
            } else {
                skill.description.as_str()
            };
            let mut tool = json!({"name": name, "description": description});
            let mut properties = serde_json::Map::new();
            if let Some(choice) = &skill.choice {
                let about = if reworded {
                    watch::WORDS_V2_TURN
                } else {
                    choice.about.as_str()
                };
                properties.insert(
                    choice.name.clone(),
                    json!({"type": "string", "enum": choice.one_of, "description": about}),
                );
            }
            if let Some(flag) = &skill.flag {
                properties.insert(
                    flag.name.clone(),
                    json!({"type": "boolean", "description": flag.about}),
                );
            }
            if !properties.is_empty() {
                tool["parameters"] = json!({"type": "object", "properties": properties});
            }
            if let Some(when) = &skill.when {
                whens.insert(name.clone(), json!(when));
            }
            // Never one that holds another skill's name, its function's or
            // its own, core and with a choice included ("dance for me"
            // beside the lamp's `dance`): the voice drops it too
            // (`pai_voice::skill_named`, Thirteen's P2 on #6842).
            let kept: Vec<&String> = skill
                .asks
                .iter()
                .filter(|ask| {
                    !skills
                        .iter()
                        .filter(|other| other.name != skill.name)
                        .any(|other| {
                            std::iter::once(&other.name)
                                .chain(&other.tool)
                                .any(|theirs| pai_voice::skill_named::ask_holds_name(ask, theirs))
                        })
                })
                .collect();
            if !kept.is_empty() {
                asks.insert(name.clone(), json!(kept));
            }
            tools.push(tool);
        }
        // A skill made on the lamp started by its own words
        // (`PAI_MADE_SKILL_ASKS`, [`started_by_words`]): its asks by its
        // name, which the voice matches a heard line against and runs it
        // now by (`pai_voice::skill_named::MADE`). Never one that holds
        // another skill's name, as above. One made here with no asks (a
        // trigger alone) is listed by its name with none, so its name said
        // runs it all the same (the owner, 19 Nov: "a skill must be called
        // by its exact name").
        if skill.tool.is_none()
            && skill.kind == SkillKind::Installable
            && skill.pushed_by.is_none()
            && skill.asks.is_empty()
            && skill.made_here
            && pai_voice::made_skill::asks_on()
        {
            made_asks.insert(skill.name.clone(), json!([]));
        }
        if skill.tool.is_none()
            && !skill.asks.is_empty()
            && skill.kind == SkillKind::Installable
            && skill.pushed_by.is_none()
        {
            let kept: Vec<&String> = skill
                .asks
                .iter()
                .filter(|ask| {
                    !skills
                        .iter()
                        .filter(|other| other.name != skill.name)
                        .any(|other| {
                            std::iter::once(&other.name)
                                .chain(&other.tool)
                                .any(|theirs| pai_voice::skill_named::ask_holds_name(ask, theirs))
                        })
                })
                .collect();
            if !kept.is_empty() {
                made_asks.insert(skill.name.clone(), json!(kept));
            }
        }
        // One function a skill to snooze it or turn it off (#1685): counted
        // as any skill's against a session's 32, and reached through
        // `use_skill` with `PAI_USE_SKILL=on`.
        if let Some(stop) = &skill.stop
            && !tools.iter().any(|tool| tool["name"] == *stop.tool)
        {
            // The ways every `[stop]` has, then each `[stop.done]` of the
            // skills sharing it, in folder order, with what it means.
            let mut ways: Vec<&str> = STOP_WAYS.to_vec();
            let mut about = "snooze: none until tomorrow morning; off: none until they ask for them again; on: as before again".to_owned();
            for done in skills
                .iter()
                .filter_map(|other| other.stop.as_ref())
                .filter(|theirs| theirs.tool == stop.tool)
                .filter_map(|theirs| theirs.done.as_ref())
            {
                if !ways.contains(&done.how.as_str()) {
                    ways.push(&done.how);
                    about.push_str(&format!("; {}: {}", done.how, done.about));
                }
            }
            let mut properties = serde_json::Map::new();
            properties.insert(
                STOP_CHOICE.into(),
                json!({
                    "type": "string",
                    "enum": ways,
                    "description": about
                }),
            );
            // Shared by a group's skills: one function, and a yes-or-no for
            // all of them (#1685).
            let mut kinded = false;
            let shared = skills
                .iter()
                .filter(|other| {
                    other
                        .stop
                        .as_ref()
                        .is_some_and(|theirs| theirs.tool == stop.tool)
                })
                .count()
                > 1;
            if shared {
                properties.insert(
                    STOP_ALL.into(),
                    json!({
                        "type": "boolean",
                        "description": "true for every one of them: 'the nudges', plural or in general, with no kind named; left out only for one, 'that one' or 'this nudge', the one that came last"
                    }),
                );
                // A kind to name one of them by (#6543), only when one of
                // them declares a `[stop] kind`: each enabled one's kind, or
                // its name, sorted, so the list is the same whatever order
                // the skills come in and a skill installed off adds none.
                let sharing: Vec<&Skill> = skills
                    .iter()
                    .filter(|other| other.enabled)
                    .filter(|other| {
                        other
                            .stop
                            .as_ref()
                            .is_some_and(|theirs| theirs.tool == stop.tool)
                    })
                    .collect();
                if sharing
                    .iter()
                    .any(|other| other.stop.as_ref().is_some_and(|s| s.kind.is_some()))
                {
                    let mut kinds: Vec<&str> = Vec::new();
                    for other in &sharing {
                        let word = other
                            .stop
                            .as_ref()
                            .and_then(|s| s.kind.as_deref())
                            .unwrap_or(&other.name);
                        if !kinds.contains(&word) {
                            kinds.push(word);
                        }
                    }
                    kinds.sort_unstable();
                    kinded = true;
                    properties.insert(
                        STOP_KIND.into(),
                        json!({
                            "type": "string",
                            "enum": kinds,
                            "description": "whenever they name a kind, singular or plural ('stop the water nudge': water), that kind, and only the ones of it; all is then not read; left out only when they named none"
                        }),
                    );
                }
            }
            // A core skill's: one of an enabled core skill sharing it (Meal
            // check, installable, shares the core wellbeing skills').
            if skills.iter().any(|other| {
                other.enabled
                    && other.kind == SkillKind::Core
                    && other
                        .stop
                        .as_ref()
                        .is_some_and(|theirs| theirs.tool == stop.tool)
            }) {
                core.push(&stop.tool);
            }
            if let Some(when) = &stop.when {
                whens.insert(stop.tool.clone(), json!(when));
            }
            // With a kind offered, the `about` leads the model to it
            // ([`STOP_KIND_LEAD`]); with none, as before, byte for byte.
            let about = if kinded {
                format!("{} {STOP_KIND_LEAD}", stop.about.trim_end())
            } else {
                stop.about.clone()
            };
            tools.push(json!({
                "name": stop.tool,
                "description": about,
                "parameters": {"type": "object", "properties": properties}
            }));
        }
    }
    // "Never mind" is declared whenever the unplug skill is loaded, so a Live
    // session that asked for the unplug already has it; with no latch in
    // force the call is refused (`unplug::may_stay`). It moves the body.
    if skills.iter().any(Skill::prepares_unplug)
        && !tools.iter().any(|tool| tool["name"] == unplug::STAY_TOOL)
    {
        tools.push(unplug::stay_tool());
        whens.insert(unplug::STAY_TOOL.into(), json!(unplug::STAY_WHEN));
        moving.push(unplug::STAY_TOOL);
        if skills
            .iter()
            .any(|skill| skill.prepares_unplug() && skill.kind == SkillKind::Core)
        {
            core.push(unplug::STAY_TOOL);
        }
    }
    // In the tools' names' order, whatever order the skills came in: the
    // product's install and the program's load gave one file two orders
    // (#4135). Which skill a name went to is settled above, by `skills`.
    tools.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    moving.sort_unstable();
    core.sort_unstable();
    let mut file = json!({ "tools": tools });
    if !moving.is_empty() {
        file["body"] = json!(moving);
    }
    if !core.is_empty() {
        file["core"] = json!(core);
    }
    if !searches.is_empty() {
        file["searches"] = Value::Object(searches);
    }
    if !whens.is_empty() {
        // By name, as the tools are.
        file["when"] = json!(whens.into_iter().collect::<BTreeMap<_, _>>());
    }
    // Each tool's ask phrases (#6772), by name: none given, and the file
    // is as before, byte for byte.
    if !asks.is_empty() {
        file["asks"] = json!(asks.into_iter().collect::<BTreeMap<_, _>>());
    }
    // Each made skill's own words (`PAI_MADE_SKILL_ASKS`), by its name:
    // none, and the file is as before, byte for byte.
    if !made_asks.is_empty() {
        file[pai_voice::tools::MADE_ASKS] =
            json!(made_asks.into_iter().collect::<BTreeMap<_, _>>());
    }
    file
}

/// What the model is told when its call ran these calls. With a look, to
/// say only that it will look, and `"look": true`, by which the voice takes
/// its full look itself, whatever the model says (#941): the still comes in
/// the model's next turn. With a say, the note, for its answer.
pub fn told(calls: &[Call]) -> Value {
    if calls.contains(&Call::PrepareUnplug) {
        return json!({
            "ready": false,
            "next": "Say only that you are preparing to fold and they must wait. Do not say it is safe to unplug yet. The skill will speak again only after checking the body."
        });
    }
    let note = calls.iter().find_map(|call| match call {
        Call::Say(note) => Some(note.as_str()),
        _ => None,
    });
    const LOOK: &str = "Say only \"Let me take a look.\" now, in those words.";
    let next = match (calls.contains(&Call::Look), note) {
        (true, Some(note)) => format!("{LOOK} When the picture comes: {note}"),
        (true, None) => format!("{LOOK} The picture comes after it."),
        (false, Some(note)) => note.to_owned(),
        (false, None) => "Done.".to_owned(),
    };
    if calls.contains(&Call::Look) {
        json!({ "next": next, "look": true })
    } else {
        json!({ "next": next })
    }
}

/// One message of a recording made by `pai-bus record`.
pub struct Recorded {
    pub header: Header,
    pub payload: Vec<u8>,
}

#[derive(Deserialize)]
struct Line {
    header: Option<Header>,
    payload_b64: Option<String>,
}

/// Whether a file or folder is hidden: its name begins with a dot. A folder
/// copied from a Mac carries `._NAME` AppleDouble files beside each file,
/// binary and named like it (lamp-4ace, 2026-10-16); they are not the
/// skill's.
pub fn hidden(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with('.'))
}

/// Every message in the `.jsonl` files of `dir`, in the order of their
/// `at_us`. Declaration lines and hidden files are passed over.
pub fn read_recordings(dir: &Path) -> Result<Vec<Recorded>, String> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|error| format!("{}: {error}", dir.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            !hidden(path)
                && path
                    .extension()
                    .is_some_and(|extension| extension == "jsonl")
        })
        .collect();
    files.sort();
    let mut messages = Vec::new();
    for file in files {
        let text =
            fs::read_to_string(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        for (number, line) in text.lines().enumerate() {
            let wrong = |why: &str| format!("{} line {}: {why}", file.display(), number + 1);
            let line: Line =
                serde_json::from_str(line).map_err(|error| wrong(&error.to_string()))?;
            let (Some(header), Some(payload)) = (line.header, line.payload_b64) else {
                continue;
            };
            let payload = unbase64(&payload).ok_or_else(|| wrong("payload_b64 is not base64"))?;
            messages.push(Recorded { header, payload });
        }
    }
    messages.sort_by_key(|message| message.header.at_us);
    Ok(messages)
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Padded base64, as `pai-bus record` writes it (its own copy is private to
/// its program).
fn unbase64(text: &str) -> Option<Vec<u8>> {
    let text = text.as_bytes();
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    for (index, chunk) in text.chunks(4).enumerate() {
        let padding = chunk.iter().rev().take_while(|&&byte| byte == b'=').count();
        if padding > 2 || (padding > 0 && (index + 1) * 4 != text.len()) {
            return None;
        }
        let mut group = 0u32;
        for &byte in &chunk[..4 - padding] {
            group = group << 6 | ALPHABET.iter().position(|&letter| letter == byte)? as u32;
        }
        group <<= 6 * padding;
        bytes.extend_from_slice(&group.to_be_bytes()[1..4 - padding]);
    }
    Some(bytes)
}

/// A call made in a replay: when, from the recording's first message.
#[derive(Debug)]
pub struct Made {
    pub at_us: u64,
    pub call: Call,
}

/// A call of a skill's tool in a case, as the model makes it: `at` from
/// the recording's first message, with the arguments the model gives.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolCall {
    pub name: String,
    pub at: String,
    /// The tool's arguments, its `[choice]` and its `[flag]`; none without.
    #[serde(default)]
    pub args: toml::Table,
}

/// The calls the skill in `dir` makes for one recording, with the ask skipped.
pub fn replay(dir: &Path, recording: &Path) -> Result<Vec<Made>, String> {
    replay_with(dir, recording, &[], None)
}

/// The day a case's `clock` is on: midnight UTC, 1 January 2026.
const REPLAY_DAY_MS: u64 = 1_767_225_600_000;

/// The same, with the model calling the skill's tool at the times of
/// `tools`: each after the messages recorded at or before it. A call is
/// made as the program would make it, its arguments and its conditions
/// checked on what has been replayed; one refused makes nothing. Each call
/// is a fresh run: what the program does with a call while the last run is
/// still under way (#1036, #1051) is not replayed. The marker that the
/// calls after it wait for the say is not a call made. With `clock`
/// (`"23:00"`), the case's first message is at that local time; without
/// it, the time of day is not known.
pub fn replay_with(
    dir: &Path,
    recording: &Path,
    tools: &[ToolCall],
    clock: Option<&str>,
) -> Result<Vec<Made>, String> {
    replay_skill(load_with(dir, false)?, recording, tools, clock, 1)
}

/// [`replay_with`] of a skill already loaded: a case with `present = true`
/// replays the skill with its `[present]` values.
/// A case is what the skill does when on, so one shipped `enabled = false`
/// (Comfort break off until its switch, #5207) is replayed on.
fn replay_skill(
    mut skill: Skill,
    recording: &Path,
    tools: &[ToolCall],
    clock: Option<&str>,
    energy: u8,
) -> Result<Vec<Made>, String> {
    skill.enabled = true;
    // A name the skill's tool is not, nor its `[stop]` function's, would
    // make nothing and pass as a quiet case: it is refused.
    let stop = skill.stop.as_ref().map(|stop| stop.tool.clone());
    if let Some(tool) = tools.iter().find(|tool| {
        skill.tool.as_deref() != Some(tool.name.as_str())
            && stop.as_deref() != Some(tool.name.as_str())
    }) {
        return Err(format!(
            "call_tool {:?}: this skill's tool is {:?}, its [stop] function {:?}",
            tool.name,
            skill.tool.as_deref().unwrap_or("none"),
            stop.as_deref().unwrap_or("none")
        ));
    }
    // A recorded case shows what the skill does when on, so it is replayed
    // with the owner's seen_more yes too (#6543), as with `enabled` above.
    // Only the replay assumes it: on a lamp, `humans/doing_more` still
    // reaches the skill only with the live grant kept in `SEEN_MORE_FILE`
    // (#7529, [`Engine::reread_seen_more`]).
    let name = skill.name.clone();
    let mut engine = Engine::new(vec![skill], true);
    engine.seen_more.insert(name);
    engine.set_energy(energy);
    let messages = read_recordings(recording)?;
    let first_us = messages.first().map_or(0, |message| message.header.at_us);
    // On a real date (1 January 2026, UTC), since a trigger's `during`
    // needs a wall clock that was set; quiet hours and `[active]` read only
    // the minute of the day, and `most_a_day` only where a day turns.
    let clock_ms = clock
        .map(|clock| minute_of_day(clock).map(|minute| REPLAY_DAY_MS + u64::from(minute) * 60_000))
        .transpose()?;
    if let Some(clock_ms) = clock_ms {
        engine.clock(0, first_us, clock_ms);
    }
    let mut calls: Vec<(u64, &str, Value)> = tools
        .iter()
        .map(|tool| {
            let args = if tool.args.is_empty() {
                Value::Null
            } else {
                serde_json::to_value(&tool.args).map_err(|error| error.to_string())?
            };
            Ok((duration_us(&tool.at)?, tool.name.as_str(), args))
        })
        .collect::<Result<_, String>>()?;
    calls.sort_by_key(|(at, _, _)| *at);
    let mut calls = calls.into_iter().peekable();
    let mut made = Vec::new();
    let keep = |made: &mut Vec<Made>, calls: Vec<Call>, at_us: u64| {
        made.extend(
            calls
                .into_iter()
                .filter(|call| *call != Call::AfterSay)
                .map(|call| Made { at_us, call }),
        );
    };
    let mut call_tools = |engine: &mut Engine, made: &mut Vec<Made>, until_us: Option<u64>| {
        while let Some((at, name, args)) =
            calls.next_if(|(at, _, _)| until_us.is_none_or(|until| *at < until))
        {
            // A `[stop]` call makes nothing: its words are the model's
            // answer (#1685).
            if let Ok(run) = engine.tool(name, &args, first_us + at)
                && stop.as_deref() != Some(name)
            {
                keep(made, run.calls, at);
            }
        }
    };
    for message in messages {
        let at_us = message.header.at_us;
        // The clock told again at every message, as a live host tells it
        // (`clock_in_with_trust`), so a trigger's `during` window, which
        // needs a local time told within 2 minutes, is replayed over hours.
        if let Some(clock_ms) = clock_ms {
            engine.clock(0, at_us, clock_ms + (at_us - first_us) / 1_000);
        }
        call_tools(&mut engine, &mut made, Some(at_us - first_us));
        // Time passes as the messages come: a held run whose trigger topic
        // went silent ends at the first message of any topic after.
        for run in engine.tick(at_us) {
            keep(&mut made, run.calls, at_us - first_us);
        }
        for run in engine.observe(
            &message.header.topic,
            at_us,
            &message.payload,
            message.header.expires_ms,
        ) {
            keep(&mut made, run.calls, at_us - first_us);
        }
    }
    call_tools(&mut engine, &mut made, None);
    Ok(made)
}

/// In a watch's case, the eyes' known file from `at` on: the name of the
/// known person at the lamp, or with no `name`, nobody known there.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnownAt {
    pub at: String,
    pub name: Option<String>,
}

/// What a watch skill does in one case ([`watch`]): its recordings, the
/// model's calls of its tool and the known faces, each in the order of its
/// time (at one time, the messages first, then what the eyes know, then the
/// call), the eyes' known file looked at after each, as the program looks at
/// it as it goes. Its mark is `light`, the mark given back `ends`, a text
/// `text`, a turn of the head `body.gaze` and its words aloud `say`. With
/// `clock`, the case's first message is at that local time. Arrivals by
/// sound are taken, as the program takes them.
pub fn replay_watch(
    dir: &Path,
    recording: &Path,
    tools: &[ToolCall],
    clock: Option<&str>,
    known: &[KnownAt],
) -> Result<Vec<Made>, String> {
    let skill = load(dir)?;
    if skill.watch.is_none() {
        return Err("[[known]] is a watch's: this skill has no [watch]".into());
    }
    let mut watches = watch::Watches::default();
    watches.sounds = true;
    watches.replace(std::slice::from_ref(&skill));
    let messages = read_recordings(recording)?;
    let first_us = messages.first().map_or(0, |message| message.header.at_us);
    let start = clock.map(minute_of_day).transpose()?;
    let minute =
        |at_us: u64| start.map(|start| ((u64::from(start) + at_us / 60_000_000) % 1_440) as u16);
    // Each event at its time from the first message, in the order above.
    enum Event<'a> {
        Message(&'a Recorded),
        Known(Option<&'a str>),
        Call(&'a ToolCall),
    }
    let mut events: Vec<(u64, u8, Event)> = Vec::new();
    for message in &messages {
        events.push((message.header.at_us - first_us, 0, Event::Message(message)));
    }
    for entry in known {
        events.push((
            duration_us(&entry.at)?,
            1,
            Event::Known(entry.name.as_deref()),
        ));
    }
    for tool in tools {
        if skill.tool.as_deref() != Some(tool.name.as_str()) {
            return Err(format!(
                "call_tool {:?}: this skill's tool is {:?}",
                tool.name,
                skill.tool.as_deref().unwrap_or("none")
            ));
        }
        events.push((duration_us(&tool.at)?, 2, Event::Call(tool)));
    }
    events.sort_by_key(|(at, rank, _)| (*at, *rank));
    let mut made = Vec::new();
    let keep = |made: &mut Vec<Made>, outs: Vec<watch::Out>, at_us: u64| {
        for out in outs {
            let call = match out {
                watch::Out::Mark(call) => call,
                watch::Out::Unmark => Call::Ends,
                watch::Out::Text(text) => Call::Text(text),
                watch::Out::Gaze(call) => call,
                watch::Out::Say(words) => Call::Words(words),
                watch::Out::Said(_) => continue,
            };
            made.push(Made { at_us, call });
        }
    };
    let mut known_now: Option<&str> = None;
    for (at, _, event) in events {
        let outs = match event {
            // What the ring says of the mark, as the program takes it.
            Event::Message(message) => match ring_said(message) {
                Some((source, shown, by)) => match source.strip_prefix("skill:") {
                    Some(name) if name == skill.name => watches
                        .ring_said(name, shown, by.as_deref(), at)
                        .into_iter()
                        .map(|(_, out)| out)
                        .collect(),
                    _ => Vec::new(),
                },
                None => watches
                    .observe(&message.header.topic, &message.payload, at, minute(at))
                    .into_iter()
                    .map(|(_, out)| out)
                    .collect(),
            },
            Event::Known(name) => {
                known_now = name;
                Vec::new()
            }
            Event::Call(tool) => {
                let args = if tool.args.is_empty() {
                    Value::Null
                } else {
                    serde_json::to_value(&tool.args).map_err(|error| error.to_string())?
                };
                match watches.tool(&tool.name, &args, at, known_now, true) {
                    Some(Ok((_, _, outs))) => outs,
                    _ => Vec::new(),
                }
            }
        };
        keep(&mut made, outs, at);
        let looked = watches.known(known_now, at, minute(at));
        keep(
            &mut made,
            looked.into_iter().map(|(_, out)| out).collect(),
            at,
        );
    }
    Ok(made)
}

/// What a recorded message of the ring says of a request's light: its
/// claim's source, whether it is shown (`light/reached`) or not
/// (`light/outranked`), and by what.
fn ring_said(message: &Recorded) -> Option<(String, bool, Option<String>)> {
    match message.header.topic.as_str() {
        pai_msgs::LightReached::TOPIC => {
            let reached: pai_msgs::LightReached = serde_json::from_slice(&message.payload).ok()?;
            Some((reached.source, true, None))
        }
        pai_msgs::LightOutranked::TOPIC => {
            let outranked: pai_msgs::LightOutranked =
                serde_json::from_slice(&message.payload).ok()?;
            Some((outranked.source, false, Some(outranked.by)))
        }
        _ => None,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectFile {
    /// The local time of the case's first message (`"10:00"`).
    clock: Option<String>,
    #[serde(default)]
    none: bool,
    #[serde(default)]
    expect: Vec<ExpectedCall>,
    /// The model calling the skill's tool, for a skill a person starts.
    #[serde(default)]
    call_tool: Vec<ToolCall>,
    /// A watch's: the face the eyes know at the lamp, as time goes.
    #[serde(default)]
    known: Vec<KnownAt>,
    /// The skill with its `[present]` values, as the lamp loads it (#5207).
    #[serde(default)]
    present: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedCall {
    at: Option<String>,
    within: Option<String>,
    call: String,
    #[serde(default)]
    args: toml::Table,
}

/// Whether `made` is what one `[[expect]]` says: its name, every argument
/// it names, and, with `at`, when within `within`.
fn matches(expected: &ExpectedCall, made: &Made) -> Result<bool, String> {
    let (name, args) = made.call.named();
    if name != expected.call {
        return Ok(false);
    }
    for (key, wanted) in &expected.args {
        let wanted = serde_json::to_value(wanted).map_err(|error| error.to_string())?;
        let got = &args[key];
        let same = |wanted: &Value| match (got.as_f64(), wanted.as_f64()) {
            (Some(got), Some(wanted)) => got == wanted,
            _ => got == wanted,
        };
        // A list: any one of its values.
        let any = match &wanted {
            Value::Array(values) => values.iter().any(same),
            one => same(one),
        };
        if !any {
            return Ok(false);
        }
    }
    if let Some(at) = &expected.at {
        let at = duration_us(at)?;
        let within = expected.within.as_deref().map_or(Ok(0), duration_us)?;
        if made.at_us.abs_diff(at) > within {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Each case in the skill's `tests/`: a folder of recordings and
/// `expect.toml`, which lists every call the case may make, in order, or
/// says `none = true`. How many passed and how many have no recording yet,
/// or the first that did not pass.
pub fn run_tests(dir: &Path) -> Result<(usize, usize), String> {
    run_tests_at(dir, 1)
}

/// The calls a skill's recorded test case `case` makes, in order, as
/// [`run_tests`] replays it at energy level 1: a skill's own run, its moves
/// and its light as written, for a test of what the program makes of them.
pub fn replayed_calls(dir: &Path, case: &str) -> Result<Vec<Call>, String> {
    let case = dir.join("tests").join(case);
    let expect: ExpectFile = toml::from_str(
        &fs::read_to_string(case.join("expect.toml"))
            .map_err(|error| format!("expect.toml: {error}"))?,
    )
    .map_err(|error| format!("expect.toml: {error}"))?;
    let skill = load_with(dir, expect.present)?;
    let made = replay_skill(skill, &case, &expect.call_tool, expect.clock.as_deref(), 1)?;
    Ok(made.into_iter().map(|made| made.call).collect())
}

/// [`run_tests`] with the character's energy level set (#6893): a `lively`
/// trigger's cooldown and rearm follow it. A watch is replayed as ever.
pub fn run_tests_at(dir: &Path, energy: u8) -> Result<(usize, usize), String> {
    let watches = load_with(dir, false)?.watch.is_some();
    let mut cases: Vec<PathBuf> = fs::read_dir(dir.join("tests"))
        .map_err(|error| format!("tests/: {error}"))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && !hidden(path))
        .collect();
    cases.sort();
    let (mut passed, mut unrecorded) = (0, 0);
    for case in &cases {
        let wrong = |why: String| format!("{}: {why}", case.display());
        let expect: ExpectFile = toml::from_str(
            &fs::read_to_string(case.join("expect.toml"))
                .map_err(|error| wrong(format!("expect.toml: {error}")))?,
        )
        .map_err(|error| wrong(format!("expect.toml: {error}")))?;
        if expect.none != expect.expect.is_empty() {
            return Err(wrong(
                "expect.toml says none = true or lists [[expect]], one of them".into(),
            ));
        }
        // A case of a tool's call alone needs no recording.
        if read_recordings(case)?.is_empty() && expect.call_tool.is_empty() {
            unrecorded += 1;
            continue;
        }
        let made = if watches {
            replay_watch(
                dir,
                case,
                &expect.call_tool,
                expect.clock.as_deref(),
                &expect.known,
            )?
        } else if !expect.known.is_empty() {
            return Err(wrong(
                "[[known]] is a watch's: this skill has no [watch]".into(),
            ));
        } else {
            let skill = load_with(dir, expect.present)?;
            replay_skill(
                skill,
                case,
                &expect.call_tool,
                expect.clock.as_deref(),
                energy,
            )?
        };
        let names: Vec<_> = made
            .iter()
            .map(|made| (made.at_us, made.call.named()))
            .collect();
        if made.len() != expect.expect.len() {
            return Err(wrong(format!(
                "made {} calls, {} expected: {names:?}",
                made.len(),
                expect.expect.len()
            )));
        }
        for (index, (expected, made)) in expect.expect.iter().zip(&made).enumerate() {
            if !matches(expected, made).map_err(wrong)? {
                return Err(wrong(format!(
                    "call {} is not {:?} {:?}: {names:?}",
                    index + 1,
                    expected.call,
                    expected.args
                )));
            }
        }
        passed += 1;
    }
    Ok((passed, unrecorded))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A names file is read as a regular file within its bound: no file is
    /// none, and a link, a FIFO (at once) and one over the bound are each an
    /// error, with no name read.
    #[test]
    fn names_are_read_only_from_a_regular_file_within_its_bound() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(OFF_FILE);
        assert!(read_names(&file).unwrap().is_empty());
        assert!(
            read_names(&dir.path().join("gone").join(OFF_FILE))
                .unwrap()
                .is_empty()
        );
        fs::write(
            &file,
            "weather
not a name!
",
        )
        .unwrap();
        assert_eq!(
            read_names(&file).unwrap(),
            BTreeSet::from(["weather".to_owned()])
        );
        fs::remove_file(&file).unwrap();
        let elsewhere = dir.path().join("elsewhere");
        fs::write(
            &elsewhere, "weather
",
        )
        .unwrap();
        std::os::unix::fs::symlink(&elsewhere, &file).unwrap();
        assert!(read_names(&file).is_err());
        fs::remove_file(&file).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&file)
                .status()
                .unwrap()
                .success()
        );
        let began = std::time::Instant::now();
        assert!(read_names(&file).is_err());
        assert!(began.elapsed() < std::time::Duration::from_secs(1));
        fs::remove_file(&file).unwrap();
        fs::write(
            &file,
            "a
"
            .repeat(NAMES_MOST as usize),
        )
        .unwrap();
        assert!(read_names(&file).is_err());
    }

    #[test]
    fn a_models_call_of_a_task_runs_only_when_the_owner_named_it() {
        assert_eq!(task_call_refused(true, true, false), Some(NOT_NAMED));
        assert_eq!(task_call_refused(true, true, true), None);
        assert_eq!(task_call_refused(true, false, false), None);
        assert_eq!(task_call_refused(false, true, false), None);
        assert!(task_call_asked_aloud(true, true, true));
        // #10046: the owner's newest make runs, never as asked aloud; a
        // named ask wins.
        assert_eq!(Named::of(false, None), Named::Not);
        assert_eq!(Named::of(true, Some("pear-made")), Named::Aloud);
        let just_made = Named::of(false, Some("pear-made")).for_skill("pear-made");
        assert_eq!(just_made, Named::JustMade("pear-made".into()));
        // A word for another skill is none.
        assert_eq!(
            Named::of(false, Some("pear-made")).for_skill("pear-probe"),
            Named::Not
        );
        assert_eq!(Named::Aloud.for_skill("pear-probe"), Named::Aloud);
        assert_eq!(task_call_refused(true, true, just_made.runs()), None);
        assert!(!task_call_asked_aloud(true, true, just_made.aloud()));
        assert!(!Named::Not.runs() && Named::Aloud.runs() && Named::Aloud.aloud());
        for (voice, task, spoken_ask) in [
            (false, true, true),
            (true, false, true),
            (true, true, false),
        ] {
            assert!(!task_call_asked_aloud(voice, task, spoken_ask));
        }
        assert!(NOT_NAMED.contains("didn't name this skill"));
        assert!(NOT_NAMED.contains("ask them to say the skill's name"));
    }

    #[test]
    fn a_line_never_comes_twice_in_a_row_and_every_line_still_comes() {
        let mut seen = [0u32; 7];
        let mut last = None;
        for at in 0..2_000u64 {
            let line = next_line(at * 1_234_567, 7, last);
            assert!(line < 7);
            assert_ne!(Some(line), last, "the same line twice in a row at {at}");
            seen[line] += 1;
            last = Some(line);
        }
        assert!(seen.iter().all(|&count| count > 100), "{seen:?}");
        // One line has no other to pick; a first pick is the time's.
        assert_eq!(next_line(5, 1, Some(0)), 0);
        assert_eq!(next_line(5, 7, None), pick(5, 7));
    }

    #[test]
    fn a_change_trigger_requires_bounded_paths_and_compatible_options() {
        let read = |options: &str| {
            toml::from_str::<TriggerFile>(&format!(
                "topic = \"schedule/due\"\nfield = \"pending\"\nabove = 0.5\n{options}"
            ))
            .map_err(|error| error.to_string())
            .and_then(trigger)
        };
        let selected = "when = \"changes\"\nchanges = [\"pending\", \"oldest.id\"]\n";
        let valid = read(selected).unwrap();
        assert_eq!(valid.when, When::Changes);
        assert_eq!(valid.changes, ["pending", "oldest.id"]);
        let most = serde_json::to_string(
            &(0..MOST_CHANGE_FIELDS)
                .map(|i| format!("p{i}"))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        assert!(read(&format!("when = \"changes\"\nchanges = {most}\n")).is_ok());
        for fields in [
            "[]".to_owned(),
            "[\"\"]".to_owned(),
            "[\"oldest..id\"]".to_owned(),
            "[\"line\\nfeed\"]".to_owned(),
            "[\"pending\", \"pending\"]".to_owned(),
            format!("[\"{}\"]", "p".repeat(MOST_CHANGE_PATH_BYTES + 1)),
            serde_json::to_string(
                &(0..=MOST_CHANGE_FIELDS)
                    .map(|i| format!("p{i}"))
                    .collect::<Vec<_>>(),
            )
            .unwrap(),
        ] {
            assert!(
                read(&format!("when = \"changes\"\nchanges = {fields}\n")).is_err(),
                "{fields}"
            );
        }
        assert!(read("when = \"changes\"\n").is_err());
        for mode in ["appears", "present"] {
            assert!(read(&format!("when = \"{mode}\"\nchanges = [\"pending\"]\n")).is_err());
            let unchanged = read(&format!("when = \"{mode}\"\n")).unwrap();
            assert!(unchanged.changes.is_empty());
        }
        for extra in [
            "each = \"items\"\nkey = \"id\"",
            "key = \"id\"",
            "near = 0.14",
            "present = true",
            "absent_for = \"0s\"",
            "for = \"0s\"",
            "gap = \"0s\"",
            "rearm = \"ends\"",
            "cooldown = \"0s\"",
            "wait = \"0s\"",
            "rise = { by = 1, within = \"1s\" }",
            "during = { from = \"08:00\", to = \"09:00\" }",
            "once_per_day = true",
            "unless_heard = true",
            "yields_to = { skill = \"hello\", trigger = \"morning\" }",
        ] {
            assert!(read(&format!("{selected}{extra}\n")).is_err(), "{extra}");
        }
        // A face trigger without a field must not silently become a change
        // trigger whose test differs from the scalar selection it names.
        let faces: TriggerFile =
            toml::from_str(&format!("topic = \"humans/faces/tracked\"\n{selected}")).unwrap();
        assert!(trigger(faces).is_err());
    }

    #[test]
    fn a_change_trigger_requires_a_scalar_comparison() {
        let read = |field: &str, wanted: &str, selected: &str, mode: &str| {
            let selection = if mode == "changes" {
                format!("changes = [\"{selected}\"]\n")
            } else {
                String::new()
            };
            let file: TriggerFile = toml::from_str(&format!(
                "topic = \"air/indoor\"\nfield = {field:?}\nequals = {wanted}\nwhen = {mode:?}\n{selection}"
            ))
            .unwrap();
            trigger(file)
        };
        // Scalar predicates retain exact selections and independent fields.
        for (field, wanted, selected) in [
            ("count", "1", "count"),
            ("ready", "true", "count"),
            ("state", "\"ready\"", "count"),
            ("object.ready", "true", "object.count"),
        ] {
            read(field, wanted, selected, "changes").unwrap();
        }
        // Existing modes retain compound comparisons.
        for mode in ["present", "appears"] {
            read("object", "{ count = 1 }", "object.count", mode).unwrap();
            read("values", "[1]", "count", mode).unwrap();
        }
        for (field, wanted, selected) in [
            ("object", "{ count = 1 }", "object.count"),
            ("values", "[1]", "count"),
        ] {
            let error = read(field, wanted, selected, "changes")
                .expect_err("Changes must not accept a compound comparison");
            assert!(error.contains("needs a scalar comparison"), "{error}");
        }
    }

    /// #1669: a trigger's field may step into an object with a dot, as
    /// `ears/classes` keeps its scores (`scores.music`); a plain name is
    /// read as before, and a step that is not there is null, never a match.
    #[test]
    fn a_dotted_field_reads_inside_an_object() {
        let classes = json!({"status": "scored", "scores": {"music": 0.8, "laughter": 0.1}});
        assert!(Test::Above("scores.music".into(), 0.5).holds(&classes));
        assert!(!Test::Above("scores.laughter".into(), 0.5).holds(&classes));
        assert!(Test::Equals("status".into(), json!("scored")).holds(&classes));
        assert!(!Test::Number("scores.speech".into()).holds(&classes));
        assert!(!Test::Above("status.music".into(), 0.0).holds(&classes));
        let unavailable = json!({"status": "unavailable", "reason": "privacy"});
        assert!(!Test::Above("scores.music".into(), 0.0).holds(&unavailable));
    }

    /// #940: with the switch, a gesture or a move says who asks; without
    /// it, the datagram is as before.
    /// #1684 (a): a rise compares with the lowest reading of its while
    /// before the newest, never with the newest itself, and forgets what
    /// is older than the while.
    #[test]
    fn a_rise_is_over_the_lowest_reading_of_its_while_before() {
        let rise = Rise {
            field: "pm2_5".into(),
            by: 100.0,
            within_us: 180_000_000,
        };
        let mut readings = Readings::default();
        let s = |seconds: u64| seconds * 1_000_000;
        assert!(!readings.rose(500.0, s(0), &rise), "nothing before it");
        assert!(!readings.rose(90.0, s(5), &rise));
        assert!(!readings.rose(150.0, s(10), &rise));
        assert!(readings.rose(190.0, s(15), &rise), "100 over 90");
        assert!(readings.risen);
        assert!(
            readings.rose(400.0, s(185), &rise),
            "90 at 5 s is still in it"
        );
        assert!(
            !readings.rose(240.0, s(190), &rise),
            "now the lowest is 150"
        );
        assert!(!readings.risen);
        assert!(readings.kept.len() <= 3, "{:?}", readings.kept);
        // A climb every second keeps every reading, at most an hour's.
        let mut climbing = Readings::default();
        let long = Rise {
            within_us: 3_600_000_000,
            ..rise
        };
        for at in 0..5_000 {
            climbing.rose(at as f64, s(at), &long);
        }
        assert_eq!(climbing.kept.len(), MOST_RISE_READINGS);
    }

    #[test]
    fn a_body_ask_says_who_asks_only_with_the_switch() {
        let parse = |text: String| serde_json::from_str::<Value>(&text).unwrap();
        assert_eq!(
            body_ask(json!({ "gesture": "nod" }), None),
            r#"{"gesture":"nod"}"#
        );
        assert_eq!(
            parse(body_ask(json!({ "gesture": "nod" }), Some("dance"))),
            json!({"gesture": "nod", "source": "skill:dance", "priority": "skill"})
        );
        let clip = json!({"name": "wave", "step_ms": 40, "frames": []});
        assert_eq!(
            body_ask(json!({ "move": clip }), None),
            json!({ "move": clip }).to_string()
        );
        assert_eq!(
            parse(body_ask(json!({ "move": clip }), Some("dance"))),
            json!({"move": clip, "source": "skill:dance", "priority": "skill"})
        );
    }

    /// #6543, B3: a note's one `{field}` is filled from the reading that
    /// fired its run, as a whole number; with no number there it is said
    /// without it. Read leniently: any other brace, and a field not every
    /// trigger running the note tests as a number, is said as written, so a
    /// skill already on a lamp still loads; a new one is refused it.
    #[test]
    fn a_note_says_one_number_from_the_reading_that_fired_it() {
        let dir = tempfile::tempdir().unwrap();
        let load_raw = |name: &str, rest: &str| {
            let skill = dir.path().join(name);
            std::fs::create_dir_all(&skill).unwrap();
            std::fs::write(
                skill.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: A test.\n---\n"),
            )
            .unwrap();
            std::fs::write(
                skill.join("skill.toml"),
                format!(
                    "[permissions]\ntopics = [\"air/state\"]\nspeak = true\n\
                     [ask]\npolicy = \"moment\"\n{rest}"
                ),
            )
            .unwrap();
            load(&skill)
        };
        let load_with = |name: &str, trigger: &str, say: &str| {
            load_raw(
                name,
                &format!("[trigger]\ntopic = \"air/state\"\n{trigger}\n[[do]]\nsay = {say}\n"),
            )
        };
        let above = "field = \"pm2_5\"\nabove = 1";
        // Kept across runs, so a list's next run says another line.
        let picked = std::sync::Mutex::new(HashMap::new());
        let said_by = |skill: &Skill, trigger: Option<&Trigger>, reading: Option<Value>| {
            let latest: HashMap<String, (Value, u64, Option<u64>)> = reading
                .into_iter()
                .map(|value| ("air/state".to_owned(), (value, 0, None)))
                .collect();
            let ran = calls(&latest, &picked, skill, trigger, 0, &json!({}), None);
            let [Call::Words(words)] = ran.as_slice() else {
                panic!("{ran:?}")
            };
            assert_eq!(words.count, None);
            words.words.clone()
        };
        let said =
            |skill: &Skill, reading: Option<Value>| said_by(skill, skill.triggers.first(), reading);
        let skill = load_with(
            "fill",
            above,
            r#"{ note = "Say {pm2_5} drinks this sitting, kindly." }"#,
        )
        .unwrap();
        assert_eq!(skill.made_refuses(), None);
        // Filled, a fraction rounded down, from the reading as it fired.
        assert_eq!(
            said(&skill, Some(json!({"pm2_5": 3}))),
            "Say 3 drinks this sitting, kindly."
        );
        assert_eq!(
            said(&skill, Some(json!({"pm2_5": 2.7}))),
            "Say 2 drinks this sitting, kindly."
        );
        assert_eq!(
            said(&skill, Some(json!({"pm2_5": 1_000_000}))),
            "Say 1000000 drinks this sitting, kindly."
        );
        // Missing, null, a word, a bool, negative, huge or not finite: said
        // without the number, never with the slot, "None" or "-3".
        for reading in [
            None,
            Some(json!({})),
            Some(json!({"pm2_5": null})),
            Some(json!({"pm2_5": "three"})),
            Some(json!({"pm2_5": true})),
            Some(json!({"pm2_5": -3})),
            Some(json!({"pm2_5": -0.5})),
            Some(json!({"pm2_5": 1_000_001})),
            Some(json!({"pm2_5": 1e300})),
            Some(json!({"pm2_5": u64::MAX})),
        ] {
            assert_eq!(
                said(&skill, reading.clone()),
                "Say drinks this sitting, kindly.",
                "{reading:?}"
            );
        }
        // A tool's run has no reading: the note without its number.
        let latest = HashMap::from([("air/state".to_owned(), (json!({"pm2_5": 3}), 0, None))]);
        assert_eq!(
            calls(&latest, &picked, &skill, None, 0, &json!({}), None),
            [Call::Words(Words {
                words: "Say drinks this sitting, kindly.".into(),
                exact: false,
                priority: SAY_PRIORITY,
                expires_ms: SAY_EXPIRES_MS,
                question: false,
                may_end_unsaid: false,
                count: None,
            })]
        );
        // A slot at an end leaves no stray space; a list's lines each fill.
        let lines = load_with(
            "lines",
            "field = \"pm2_5\"\nrise = { by = 1, within = \"1m\" }",
            r#"{ note = ["{pm2_5} drinks so far.", "Drinks so far: {pm2_5}"] }"#,
        )
        .unwrap();
        let mut both = BTreeSet::new();
        for _ in 0..2 {
            both.insert(said(&lines, Some(json!({"pm2_5": 4}))));
        }
        assert_eq!(
            both,
            BTreeSet::from(["4 drinks so far.".to_owned(), "Drinks so far: 4".to_owned()])
        );
        let without = said(&lines, Some(json!({})));
        assert!(
            ["drinks so far.", "Drinks so far:"].contains(&without.as_str()),
            "{without}"
        );
        // No slot: the note as written, and the say as before.
        let plain = load_with("plain", above, r#"{ note = "Have some water." }"#).unwrap();
        assert_eq!(said(&plain, Some(json!({"pm2_5": 3}))), "Have some water.");
        assert_eq!(plain.made_refuses(), None);
        // Every trigger that can run the note gives the field: a step any
        // trigger runs, with one testing another field, is said as written;
        // a step only the testing trigger runs, or both testing it, fills.
        let two = |name: &str, other: &str, on: &str| {
            load_raw(
                name,
                &format!(
                    "[[trigger]]\nname = \"a\"\ntopic = \"air/state\"\nfield = \"pm2_5\"\nabove = 1\n\
                     [[trigger]]\nname = \"b\"\ntopic = \"air/state\"\n{other}\n\
                     [[do]]\n{on}say = {{ note = \"It is {{pm2_5}} now.\" }}\n"
                ),
            )
            .unwrap()
        };
        let reading = json!({"pm2_5": 7, "co2": 900});
        let mixed = two("mixed", "field = \"co2\"\nabove = 800", "");
        for trigger in &mixed.triggers {
            assert_eq!(
                said_by(&mixed, Some(trigger), Some(reading.clone())),
                "It is {pm2_5} now."
            );
        }
        assert_eq!(mixed.made_refuses(), Some(NOTE_BRACES));
        let only = two("only", "field = \"co2\"\nabove = 800", "on = \"a\"\n");
        assert_eq!(
            said_by(&only, only.triggers.first(), Some(reading.clone())),
            "It is 7 now."
        );
        assert_eq!(only.made_refuses(), None);
        let both = two("both", "field = \"pm2_5\"\nbelow = 100", "");
        for trigger in &both.triggers {
            assert_eq!(
                said_by(&both, Some(trigger), Some(reading.clone())),
                "It is 7 now."
            );
        }
        // Said as written, braces and all, as before slots: a skill already
        // on a lamp loads; a new one is refused at make, pack or install.
        for (trigger, say, written, why) in [
            // A word field: a trigger tests it by equals, never as a number.
            (
                "field = \"label\"\nequals = \"smoke\"",
                r#"{ note = "It is {label}." }"#,
                "It is {label}.",
                NOTE_BRACES,
            ),
            // A field no trigger tests.
            (
                above,
                r#"{ note = "It is {label}." }"#,
                "It is {label}.",
                NOTE_BRACES,
            ),
            // An `each` trigger's field is an item's, not the reading's.
            (
                "each = \"items\"\nkey = \"id\"\nfield = \"pm2_5\"\nabove = 1",
                r#"{ note = "It is {pm2_5}." }"#,
                "It is {pm2_5}.",
                NOTE_BRACES,
            ),
            (
                above,
                r#"{ text = "It is {pm2_5}." }"#,
                "It is {pm2_5}.",
                COUNT_IN_A_TABLE,
            ),
            (
                above,
                r#"{ note = "{pm2_5} and {pm2_5}" }"#,
                "{pm2_5} and {pm2_5}",
                NOTE_BRACES,
            ),
            (
                above,
                r#"{ note = "Take {a short break}." }"#,
                "Take {a short break}.",
                NOTE_BRACES,
            ),
            (
                above,
                r#"{ note = "It is {pm2_5." }"#,
                "It is {pm2_5.",
                NOTE_BRACES,
            ),
            (
                above,
                r#"{ note = "It is } here." }"#,
                "It is } here.",
                NOTE_BRACES,
            ),
            (
                above,
                r#"{ note = "A {{brace}} stays." }"#,
                "A {{brace}} stays.",
                NOTE_BRACES,
            ),
            (above, r#"{ note = "{pm2_5}" }"#, "{pm2_5}", NOTE_BRACES),
        ] {
            let Ok(skill) = load_with("written", trigger, say) else {
                // An `each` with a number test may itself not load: then no
                // slot could ever be filled from it either.
                assert!(trigger.starts_with("each"), "{say}");
                continue;
            };
            assert_eq!(said(&skill, Some(json!({"pm2_5": 3}))), written, "{say}");
            assert_eq!(skill.made_refuses(), Some(why), "{say}");
        }
        // A plain say keeps its braces as words, and a new one is told a
        // slot fills in a note only.
        let say = load_with("say", above, r#""It is {pm2_5}.""#).unwrap();
        let ran = calls(
            &HashMap::new(),
            &picked,
            &say,
            say.triggers.first(),
            0,
            &json!({}),
            None,
        );
        assert_eq!(ran, [Call::Say("It is {pm2_5}.".into())]);
        assert_eq!(say.made_refuses(), Some(COUNT_IN_A_TABLE));
        // Exact words with braces that name no field are said as written,
        // and made: no slot is meant there.
        let exact = load_with("exact", above, r#"{ text = "A {{brace}} and }" }"#).unwrap();
        assert_eq!(said(&exact, None), "A {{brace}} and }");
        assert_eq!(exact.made_refuses(), None);
    }

    /// #7694: with `PAI_DESK_TIME=on`, Sip of water's, Stretch break's and
    /// Rest your eyes' notes say the current sitting from `room/activity`'s
    /// `sitting_s` (its minutes, and when it began by the local clock), so
    /// the voice's follow-up knows it; off, stale, away or not permitted,
    /// the note is said as it was before the slot.
    #[test]
    fn a_wellbeing_note_says_the_sitting_only_with_the_switch() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills");
        let picked = std::sync::Mutex::new(HashMap::new());
        // Jay sat down at 10:00 local (the clock's 0 µs) and has been at
        // the desk 47 minutes and 5 seconds when the nudge runs.
        let clock: (i32, u64, u64) = (0, 0, REPLAY_DAY_MS + 600 * 60_000);
        let now_us: u64 = 2_825 * 1_000_000;
        let activity = |sitting_s: u32, state: &str, at_us: u64| {
            HashMap::from([(
                RoomActivity::TOPIC.to_owned(),
                (
                    json!({"state": state, "for_s": 0, "sitting_s": sitting_s, "baseline": true}),
                    at_us,
                    Some(RoomActivity::LASTS.as_micros() as u64),
                ),
            )])
        };
        let note = |skill: &Skill,
                    latest: &HashMap<String, (Value, u64, Option<u64>)>,
                    sitting: Option<Option<(i32, u64, u64)>>| {
            calls_with(
                latest,
                &picked,
                skill,
                skill.triggers.first(),
                now_us,
                &Value::Null,
                None,
                sitting,
            )
            .into_iter()
            .find_map(|call| match call {
                Call::Say(note) => Some(note),
                _ => None,
            })
            .expect("a say")
        };
        let fresh = activity(2_825, "at_desk", now_us - 500_000);
        for name in ["sip-of-water", "stretch-break", "rest-your-eyes"] {
            let skill = load(&root.join(name)).unwrap();
            let Some(Step::Call(Call::Say(written))) = skill
                .steps
                .iter()
                .map(|(_, step)| step)
                .find(|step| matches!(step, Step::Call(Call::Say(_))))
            else {
                panic!("{name}: a plain say");
            };
            assert!(written.starts_with(SITTING_SLOT), "{name}: {written}");
            let before = written[SITTING_SLOT.len()..].trim_start().to_owned();
            // Optional copies never receive the private sitting measurement.
            assert_eq!(skill.kind, SkillKind::Installable);
            assert_eq!(note(&skill, &fresh, Some(Some(clock))), before);
            let skill = Skill {
                kind: SkillKind::Core,
                ..skill
            };
            // On, the clock known: the minutes and when it began, first.
            let said = note(&skill, &fresh, Some(Some(clock)));
            assert_eq!(
                said,
                format!(
                    "(Measured: at the desk 47 minutes, since 10:00. Tell it only if asked, rounded.) {before}"
                ),
                "{name}"
            );
            // The voice's thread keeps a written note's first 300 bytes.
            assert!(said.find("rounded.)").unwrap() < 300, "{name}");
            // On, the clock not known: the minutes alone.
            let said = note(&skill, &fresh, Some(None));
            assert!(
                said.starts_with("(Measured: at the desk 47 minutes. "),
                "{name}: {said}"
            );
            // Off: the note as it was before the slot.
            assert_eq!(note(&skill, &fresh, None), before, "{name}");
            // On, but nothing to say: stale, away, or no topic said.
            for latest in [
                activity(2_825, "at_desk", now_us - 4_000_000),
                activity(0, "away", now_us - 500_000),
                HashMap::new(),
            ] {
                assert_eq!(note(&skill, &latest, Some(Some(clock))), before, "{name}");
            }
        }
        // Only a core skill that may read room/activity is told it: one
        // not given the topic, or one made, from the Store or pushed, never.
        let sip = load(&root.join("sip-of-water")).unwrap();
        let before = note(&sip, &fresh, None);
        let mut not_given = sip.clone();
        not_given.kind = SkillKind::Core;
        not_given
            .permissions
            .topics
            .retain(|topic| topic != RoomActivity::TOPIC);
        assert_eq!(note(&not_given, &fresh, Some(Some(clock))), before);
        let not_core = Skill {
            kind: SkillKind::Installable,
            ..sip
        };
        assert_eq!(note(&not_core, &fresh, Some(Some(clock))), before);
    }

    /// #939, (c): `say = { from = ... }` is a say of what the voice keeps,
    /// by where, at that kind's priority.
    #[test]
    fn a_say_from_names_where_the_voice_keeps_the_words() {
        let dir = tempfile::tempdir().unwrap();
        for (from, source, priority) in [
            ("schedule", Source::Schedule, 8),
            ("tasks", Source::Tasks, 5),
        ] {
            let skill = dir.path().join(from);
            std::fs::create_dir_all(&skill).unwrap();
            std::fs::write(
                skill.join("SKILL.md"),
                format!("---\nname: {from}\ndescription: A test.\n---\n"),
            )
            .unwrap();
            std::fs::write(
                skill.join("skill.toml"),
                format!(
                    // A say of either kind reads its words' topic.
                    "[permissions]\ntopics = [\"schedule/due\", \"tasks/status\"]\nspeak = true\n\
                     [trigger]\ntopic = \"schedule/due\"\nfield = \"pending\"\nabove = 0.5\n\
                     [ask]\npolicy = \"moment\"\n[[do]]\nsay = {{ from = \"{from}\" }}\n"
                ),
            )
            .unwrap();
            let loaded = load(&skill).unwrap();
            assert_eq!(
                loaded.steps,
                [(None, Step::Call(Call::SayFrom(source, None)))]
            );
            let (_, Step::Call(call)) = &loaded.steps[0] else {
                panic!("{:?}", loaded.steps)
            };
            assert_eq!(call.named(), ("say", json!({ "from": from })));
            assert_eq!((source.name(), source.priority()), (from, priority));
        }
    }

    /// Build 10300's round on lamp-9adf (5 Nov) refused to switch: a skill
    /// made there by voice before #5373 read Drive with `query = "order by
    /// modifiedTime desc"`, which the new pai-skills refused at load. On
    /// the lamp it loads, its read with no query, the latest; made, packed
    /// or installed anew it is refused as before.
    /// lamp-9adf, 15 Nov at 15:49: a made skill with a trigger and no tool,
    /// run now as its owner asked: its trigger's steps, the Policy not
    /// asked, nothing of its trigger spent; turned off, or not loaded, it
    /// is refused in words the lamp can say.
    #[test]
    fn a_made_skill_runs_now_as_its_trigger_would_and_not_when_off() {
        let dir = tempfile::tempdir().unwrap();
        let name = "unread-mail";
        let folder = dir.path().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: Reads my unread mail.\nmade: here\n---\n"),
        )
        .unwrap();
        std::fs::write(
            folder.join("skill.toml"),
            "version = \"1.0.0\"\n[trigger]\ntopic = \"voice/state\"\nfield = \"state\"\n\
             equals = \"resting\"\ncooldown = \"1h\"\n[ask]\npolicy = \"nudge\"\n[permissions]\n\
             topics = [\"voice/state\"]\nspeak = true\nservices = { gmail = \"read\" }\n\
             [[do]]\nread = { service = \"gmail\", what = \"recent\", count = 3 }\n",
        )
        .unwrap();
        let skill = load(&folder).unwrap();
        let mut engine = Engine::new(vec![skill], false);
        let run = engine.run_now(name, 1_000_000).unwrap();
        assert_eq!(run.skill, name);
        assert!(run.ask.is_none());
        assert!(
            matches!(run.calls.as_slice(), [Call::ServiceRead(_)]),
            "{:?}",
            run.calls
        );
        assert_eq!(run.events[0].stage, SkillStage::Triggered);
        // Nothing of its trigger is spent: no cooldown begins.
        assert!(engine.watches.values().all(|watch| watch.ran_us.is_none()));
        // Its read is under way only once made.
        assert!(!engine.reads.contains_key(name));
        engine.ran_now(name, 1_000_000);
        assert!(engine.reads[name].under_way);
        assert_eq!(
            engine.run_now("evening-dim", 1_000_000).unwrap_err(),
            "it isn't on the lamp now"
        );
        let state = tempfile::tempdir().unwrap();
        std::fs::write(state.path().join(OFF_FILE), format!("{name}\n")).unwrap();
        engine.keep_off_in(state.path()).unwrap();
        assert_eq!(
            engine.run_now(name, 2_000_000).unwrap_err(),
            "it is turned off or snoozed"
        );
    }

    #[test]
    fn a_skill_on_the_lamp_whose_read_asks_an_order_loads_and_a_new_one_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let skills = dir.path().join("skills");
        let name = "read-latest-google-drive-files";
        let folder = skills.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: Reads my latest Drive files.\n---\n"),
        )
        .unwrap();
        std::fs::write(
            folder.join("skill.toml"),
            "version = \"1.0.0\"\n[trigger]\ntopic = \"voice/state\"\nfield = \"state\"\n\
             equals = \"resting\"\n[ask]\npolicy = \"nudge\"\n[permissions]\n\
             topics = [\"voice/state\"]\nspeak = true\nservices = { google_drive = \"read\" }\n\
             [[do]]\nread = { service = \"google_drive\", what = \"files\", \
             query = \"order by modifiedTime desc\", count = 3 }\n",
        )
        .unwrap();
        let skill = load(&folder).unwrap();
        let [(_, Step::Call(Call::ServiceRead(read)))] = skill.steps.as_slice() else {
            panic!("{:?}", skill.steps);
        };
        assert!(read.order_read_as_none);
        assert_eq!(
            read.args(None).unwrap(),
            json!({ "service": "google_drive", "what": "files", "count": 3 })
        );
        assert_eq!(skill.made_refuses(), Some(service_read::QUERY_NOT_AN_ORDER));
        // The lamp's folder as lamp-update's round lists it: it loads.
        let (loaded, errors) = load_all(&skills);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(loaded.len(), 1);
        let listed = package::list(&skills).unwrap();
        assert!(
            listed.contains(name) && !listed.contains("not loaded"),
            "{listed}"
        );
        // Made or installed anew, refused as #5373 has it.
        let out = dir.path().join("out");
        let why = package::pack(&folder, &out).unwrap_err();
        assert_eq!(
            why,
            format!("not packed: {}", service_read::QUERY_NOT_AN_ORDER)
        );
        let other = dir.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        let why = package::install(&other, None, &folder).unwrap_err();
        assert!(why.contains(service_read::QUERY_NOT_AN_ORDER), "{why}");
        assert!(!other.join(name).exists());
    }

    /// A skill of `name` whose `needs` are `needs`, loaded as pai-skills
    /// loads it.
    fn needing(dir: &std::path::Path, name: &str, needs: &str) -> Skill {
        let folder = write_skill(
            dir,
            name,
            &format!(
                "needs = {needs}\ntool = \"{}\"\n[permissions]\nspeak = true\n[[do]]\nsay = \"Say hello.\"\n",
                name.replace('-', "_")
            ),
        );
        load(&folder).unwrap()
    }

    /// `robot/health` with pai-air's own line for no sensor fitted
    /// (`crates/air/src/watch.rs`'s `NOT_FITTED`) and a body that is well.
    fn health_without_air() -> pai_msgs::Health {
        let item = |name: &str, message: &str| pai_msgs::HealthItem {
            name: name.into(),
            level: pai_msgs::Level::Ok,
            message: message.into(),
            age_ms: 0,
        };
        pai_msgs::Health {
            level: pai_msgs::Level::Ok,
            message: String::new(),
            items: vec![
                item("air", "not fitted: no air sensor has answered since start"),
                item("body", ""),
            ],
            missing: Vec::new(),
            quiet_ms: 0,
        }
    }

    #[test]
    fn declared_parts_select_the_exact_bundled_skills_and_list_the_reason() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills");
        let (all, errors) = load_all_with(&root, None);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(all.len(), 50);
        let dir = tempfile::tempdir().unwrap();
        for part in ["voice", "ears", "light", "controls"] {
            fs::write(dir.path().join(part), "").unwrap();
        }
        let partial = Parts::read(dir.path(), None);
        let mut skills = all.clone();
        let journal = partial.keep_by_needs(&mut skills);
        let listed = package::list_with_parts(&root, &partial).unwrap();
        let names: BTreeSet<_> = skills.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            BTreeSet::from([
                "bedtime-morning",
                "faq",
                "head-pat",
                "light-show",
                "onboarding"
            ])
        );
        assert_eq!(journal.len(), all.len() - names.len());
        let absent = ["body", "eyes", "air", "expression"];
        for skill in &all {
            let row = listed
                .lines()
                .find(|line| line.split_whitespace().next() == Some(&skill.name))
                .unwrap();
            let unmet = skill.needs.iter().find(|p| absent.contains(&p.as_str()));
            assert_eq!(
                names.contains(skill.name.as_str()),
                unmet.is_none(),
                "{row}"
            );
            if let Some(part) = unmet {
                assert!(row.ends_with(&format!("not loaded: needs {part}")), "{row}");
            } else {
                assert!(!row.contains("not loaded"), "{row}");
            }
        }
        for part in absent {
            fs::write(dir.path().join(part), "").unwrap();
        }
        let full = Parts::read(dir.path(), None);
        assert_ne!(partial, full);
        let mut skills = all;
        assert!(full.keep_by_needs(&mut skills).is_empty());
        assert_eq!(skills.len(), 50);
        let bus = pai_bus::Bus::new(dir.path().join("bus")).unwrap();
        assert_eq!(Parts::on_bus(dir.path(), Some(&bus)), full);
        let mut health = bus
            .publisher_declared(
                pai_msgs::Health::TOPIC,
                &pai_msgs::Health::declaration(),
                "health",
            )
            .unwrap();
        health.publish_json(1, &health_without_air()).unwrap();
        fs::remove_file(dir.path().join("voice")).unwrap();
        let no_sensor = Parts::on_bus(dir.path(), Some(&bus));
        assert_eq!(
            no_sensor.missing(&["air".into(), "voice".into()]),
            Some("air")
        );
        assert_eq!(no_sensor.missing(&["air".into()]), Some("air"));
    }

    #[test]
    fn declared_parts_distinguish_an_empty_folder_from_a_legacy_lamp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("parts");
        let need = ["controls".to_owned()];
        let legacy = Parts::read(&path, None);
        assert_eq!(legacy.missing(&need), None);
        fs::create_dir(&path).unwrap();
        let empty = Parts::read(&path, None);
        assert_ne!(legacy, empty);
        assert_eq!(empty.missing(&[]), None);
        assert_eq!(empty.missing(&need), Some("controls"));
        fs::write(path.join("controls"), "").unwrap();
        let controls = Parts::read(&path, None);
        assert_eq!(controls.missing(&need), None);
        assert_eq!(
            controls.missing(&["controls".into(), "eyes".into()]),
            Some("eyes")
        );
        fs::remove_file(path.join("controls")).unwrap();
        assert_eq!(Parts::read(&path, None), empty);
        fs::create_dir(path.join("body")).unwrap();
        fs::write(dir.path().join("voice"), "").unwrap();
        std::os::unix::fs::symlink("../voice", path.join("voice")).unwrap();
        let invalid = Parts::read(&path, None);
        assert_eq!(invalid, empty);
        assert_eq!(invalid.missing(&["../voice".into()]), Some("../voice"));
    }

    #[test]
    fn skill_refusals_never_hide_an_unknown_need_behind_missing_air() {
        let dir = tempfile::tempdir().unwrap();
        needing(dir.path(), "air-first", r#"["air", "typo"]"#);
        needing(dir.path(), "air-last", r#"["typo", "air"]"#);
        needing(dir.path(), "air-only", r#"["air"]"#);
        let markers = tempfile::tempdir().unwrap();
        let parts = Parts::read(markers.path(), None);
        let listed = package::refusals_with_parts(dir.path(), &parts).unwrap();
        let reasons: serde_json::Value = serde_json::from_str(&listed).unwrap();
        for name in ["air-first", "air-last"] {
            assert_eq!(
                reasons[name],
                serde_json::json!({"other":"unknown part typo"})
            );
        }
        assert_eq!(
            reasons["air-only"],
            serde_json::json!({"missing_part":"air"})
        );
    }

    #[test]
    fn skill_refusals_distinguish_missing_air_from_invalid_skills() {
        let dir = tempfile::tempdir().unwrap();
        needing(dir.path(), "dusty", r#"["air"]"#);
        write_skill(dir.path(), "broken", "needs = [\"air\"]\nnot valid toml");
        let parts = Parts::read(&dir.path().join("parts"), Some(&health_without_air()));
        let listed = package::refusals_with_parts(dir.path(), &parts).unwrap();
        let reasons: serde_json::Value = serde_json::from_str(&listed).unwrap();
        assert_eq!(reasons["dusty"]["missing_part"], "air");
        assert!(reasons["broken"]["other"].is_string(), "{listed}");
    }

    /// #9668: with `PAI_SKILL_NEEDS` on, a skill that needs a part the
    /// lamp's health says is not fitted is not loaded, and the journal is
    /// told why; its folder stays as it is.
    #[test]
    fn a_skill_needing_a_part_the_lamp_lacks_is_not_loaded_and_told() {
        let dir = tempfile::tempdir().unwrap();
        let mut skills = vec![needing(dir.path(), "dusty", "[\"air\", \"voice\"]")];
        let told = Parts::read(&dir.path().join("parts"), Some(&health_without_air()))
            .keep_by_needs(&mut skills);
        assert!(skills.is_empty());
        assert_eq!(
            told,
            ["skill dusty not loaded: needs air, which this lamp lacks"]
        );
        assert!(dir.path().join("dusty/skill.toml").exists());
    }

    /// #9668: a skill whose every need is a part the lamp has loads, and
    /// nothing is said of it.
    #[test]
    fn a_skill_needing_a_part_the_lamp_has_loads() {
        let dir = tempfile::tempdir().unwrap();
        let mut skills = vec![needing(dir.path(), "wave", "[\"body\", \"voice\"]")];
        let told = Parts::read(&dir.path().join("parts"), Some(&health_without_air()))
            .keep_by_needs(&mut skills);
        assert_eq!(skills.len(), 1);
        assert!(told.is_empty(), "{told:?}");
    }

    /// #9668: a need that names no part this build knows never holds a
    /// skill back, even one spelled as a part the lamp lacks would be;
    /// the journal is told.
    #[test]
    fn an_unknown_need_loads_and_is_told() {
        let dir = tempfile::tempdir().unwrap();
        let mut skills = vec![needing(dir.path(), "sniff", "[\"aire\"]")];
        let mut health = health_without_air();
        health.items[0].name = "aire".into();
        let told = Parts::read(&dir.path().join("parts"), Some(&health)).keep_by_needs(&mut skills);
        assert_eq!(skills.len(), 1);
        assert_eq!(
            told,
            ["skill sniff needs \"aire\", not a part this build knows: loaded"]
        );
    }

    /// #9668: with the switch off every skill loads and nothing is said;
    /// on with no health to read, every skill loads and that is said.
    #[test]
    fn with_the_needs_switch_off_every_skill_loads() {
        let dir = tempfile::tempdir().unwrap();
        let all = vec![
            needing(dir.path(), "dusty", "[\"air\"]"),
            needing(dir.path(), "sniff", "[\"aire\"]"),
        ];
        let mut skills = all.clone();
        let told = Parts::read(&dir.path().join("parts"), None).keep_by_needs(&mut skills);
        assert_eq!(skills.len(), 2);
        assert!(
            told.iter().any(|line| line.contains("every skill loads")),
            "{told:?}"
        );
    }

    /// A skill folder `name` in `dir` with `toml` as its skill.toml.
    fn write_skill(dir: &std::path::Path, name: &str, toml: &str) -> std::path::PathBuf {
        let folder = dir.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: Mails my boss when I arrive.\n---\n"),
        )
        .unwrap();
        std::fs::write(folder.join("skill.toml"), toml).unwrap();
        folder
    }

    const ARRIVAL_WRITE: &str = "version = \"1.0.0\"\n[trigger]\ntopic = \"room/presence\"\n\
        field = \"present\"\nequals = true\n[ask]\npolicy = \"nudge\"\n[permissions]\n\
        topics = [\"room/presence\"]\nservices = { gmail = \"write\" }\n[[do]]\n\
        write = { service = \"gmail\", action = \"send_mail\", to = [\"boss@work.test\"], \
        subject = \"In\", text = \"I'm at my desk.\" }\n";

    /// A skill folder `name` in `dir` made on this lamp (`made: here`), with
    /// `toml` as its skill.toml.
    fn made_here(dir: &std::path::Path, name: &str, toml: &str) -> std::path::PathBuf {
        let folder = write_skill(dir, name, toml);
        std::fs::write(
            folder.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: Made here.\nmade: here\n---\n"),
        )
        .unwrap();
        folder
    }

    /// The Reviewer-lead's P3 on #8180: a `made: here` folder is Made
    /// (`source_of`, the no-yes mint's) only once put on with an install
    /// record not from the Store, as [`made_by_ask`] holds it: one put on
    /// by hand from a folder (`pai-skills install <folder>`, no record) is
    /// other, and one whose record is the Store's is the Store's.
    #[test]
    fn source_of_made_needs_its_install_record() {
        use pai_voice::made_skill::SkillSource;
        // `asks` is a trigger only with PAI_MADE_SKILL_ASKS (on in the
        // product); without it the folder doesn't load and every source
        // below would be Other for the wrong reason.
        pai_voice::made_skill::set_asks_here(Some(true));
        let dir = tempfile::tempdir().unwrap();
        let folder = made_here(
            dir.path(),
            "moon-glow",
            "kind = \"installable\"\nversion = \"1.0.0\"\nasks = [\"moon glow\"]\n\
             [permissions]\nlight = true\n[[do]]\nlight = { colour = \"blue\" }\n",
        );
        assert!(made_on_the_lamp(
            &folder,
            SkillKind::Installable,
            &std::fs::read_to_string(folder.join("SKILL.md")).unwrap()
        ));
        assert_eq!(source_of(&folder), SkillSource::Other);
        let mut installed = package::Installed {
            sha256: "ab".repeat(32),
            manifest: package::Manifest {
                format: 1,
                name: "moon-glow".into(),
                version: "1.0.0".into(),
                files: Vec::new(),
            },
            from_store: false,
        };
        let record = |installed: &package::Installed| {
            std::fs::write(
                folder.join(package::INSTALLED_FROM),
                serde_json::to_vec(installed).unwrap(),
            )
            .unwrap();
        };
        record(&installed);
        assert_eq!(source_of(&folder), SkillSource::Made);
        installed.from_store = true;
        record(&installed);
        assert_eq!(source_of(&folder), SkillSource::Store);
    }

    /// lamp-9adf, 16 Nov 15:36: "Lamp, moon time." ran a made skill whose
    /// own line came 20 s after the call, at the normal priority, which
    /// waits out the say service's 15 s quiet after a turn. Run now, its
    /// say asks [`MOST_SAY_PRIORITY`], said after a second of quiet as a
    /// due reminder's; one that already asks more keeps it, and its other
    /// steps are as they were.
    #[test]
    fn a_made_skill_run_now_says_its_words_at_a_due_reminders_priority() {
        let dir = tempfile::tempdir().unwrap();
        pai_voice::made_skill::set_asks_here(Some(true));
        let moon = made_here(
            dir.path(),
            "moon-time",
            "asks = [\"moon time\"]\nversion = \"1.0.0\"\n[permissions]\nspeak = true\n\
             light = true\n[[do]]\nlight = { colour = \"blue\" }\n\
             [[do]]\nsay = { text = \"The moon is up.\" }\n",
        );
        let skill = load(&moon).unwrap();
        let mut engine = Engine::new(vec![skill], false);
        let run = engine.run_now("moon-time", 1_000_000).unwrap();
        let said: Vec<&Words> = run
            .calls
            .iter()
            .filter_map(|call| match call {
                Call::Words(words) => Some(words),
                _ => None,
            })
            .collect();
        assert_eq!(said.len(), 1, "{:?}", run.calls);
        assert_eq!(said[0].words, "The moon is up.");
        assert!(said[0].exact);
        assert_eq!(said[0].priority, MOST_SAY_PRIORITY);
        assert!(
            run.calls
                .iter()
                .any(|call| matches!(call, Call::Light { .. })),
            "{:?}",
            run.calls
        );
        // sim-2's P2 on #7249: off, a run now keeps its step's own priority,
        // as before.
        let plain = made_here(
            dir.path(),
            "moon-glow",
            "version = \"1.0.0\"\n[trigger]\ntopic = \"voice/state\"\nfield = \"state\"\n\
             equals = \"resting\"\ncooldown = \"1h\"\n[ask]\npolicy = \"nudge\"\n\
             [permissions]\ntopics = [\"voice/state\"]\nspeak = true\n\
             [[do]]\nsay = { text = \"The moon is up.\" }\n",
        );
        pai_voice::made_skill::set_asks_here(Some(false));
        let mut engine = Engine::new(vec![load(&plain).unwrap()], false);
        let run = engine.run_now("moon-glow", 1_000_000).unwrap();
        assert!(
            matches!(run.calls.as_slice(), [Call::Words(words)] if words.priority == SAY_PRIORITY),
            "{:?}",
            run.calls
        );
        pai_voice::made_skill::set_asks_here(None);
    }

    /// A made skill started by its own words alone (`PAI_MADE_SKILL_ASKS`):
    /// "when I say send my test note, email me ...".
    const SAID_WRITE: &str = "asks = [\"send my test note\"]\nversion = \"1.0.0\"\n\
        [permissions]\nservices = { gmail = \"write\" }\n[[do]]\n\
        write = { service = \"gmail\", action = \"send_mail\", to = [\"me@example.com\"], \
        subject = \"Test note\", text = \"This is my test note.\" }\n";

    /// The owner, 16 Nov ("Every task must be doable; no 'couldn't' here"):
    /// with `PAI_MADE_SKILL_ASKS` on a skill with `asks`, no tool and no
    /// trigger loads, a write as its one step; its asks are in the tools file
    /// under `made_asks` by its name, which the voice matches heard words
    /// against; and the run now its words ask (`pai_voice::made_run`) makes
    /// its write as a trigger's run would, the owner's yes, the day's bounds
    /// and the agent's hand-over held where it is sent. A light step alone
    /// the same. Off, such a skill is refused as before and the tools file
    /// has no `made_asks`.
    #[test]
    fn a_skill_started_by_its_own_words_loads_and_runs_now_only_with_its_switch() {
        let dir = tempfile::tempdir().unwrap();
        service_write::set_on_here(Some(true));
        let folder = made_here(dir.path(), "test-note", SAID_WRITE);
        let light = made_here(
            dir.path(),
            "desk-glow",
            "asks = [\"desk glow on\"]\nversion = \"1.0.0\"\n[permissions]\nlight = true\n\
             [[do]]\nlight = { colour = \"warm\" }\n",
        );
        pai_voice::made_skill::set_asks_here(Some(false));
        let off = load(&folder).unwrap_err();
        assert!(off.contains("needs a trigger or a tool"), "{off}");
        assert!(load(&light).is_err());
        pai_voice::made_skill::set_asks_here(Some(true));
        let skill = load(&folder).unwrap();
        assert!(skill.triggers.is_empty() && skill.tool.is_none());
        assert_eq!(skill.asks, ["send my test note"]);
        let glow = load(&light).unwrap();
        let file = tools_file(&[skill.clone(), glow.clone()]);
        assert_eq!(
            file[pai_voice::tools::MADE_ASKS],
            json!({"desk-glow": ["desk glow on"], "test-note": ["send my test note"]})
        );
        assert!(file["tools"].as_array().unwrap().is_empty(), "{file}");
        let mut engine = Engine::new(vec![skill, glow], false);
        let run = engine.run_now("test-note", 1_000_000).unwrap();
        assert!(
            matches!(run.calls.as_slice(), [Call::ServiceWrite(_)]),
            "{:?}",
            run.calls
        );
        assert!(run.ask.is_none(), "the Policy is not asked: they asked");
        let run = engine.run_now("desk-glow", 1_000_000).unwrap();
        assert!(!run.calls.is_empty());
        // A task for the lamp's agent, started by words: handed over as a
        // trigger's would be, its grants and its token held there.
        let task = made_here(
            dir.path(),
            "mail-photo",
            "asks = [\"take my desk photo\"]\nkind = \"installable\"\nversion = \"1.0.0\"\n\
             grants = [\"camera\"]\n[[do]]\n\
             task = { task = \"take a photo\", run = \"scripts/main.py\" }\n",
        );
        std::fs::create_dir_all(task.join("scripts")).unwrap();
        std::fs::write(task.join("scripts/main.py"), "print('photo')\n").unwrap();
        let mut engine = Engine::new(vec![load(&task).unwrap()], false);
        let run = engine.run_now("mail-photo", 1_000_000).unwrap();
        assert!(
            matches!(run.calls.as_slice(), [Call::Task(_)]),
            "{:?}",
            run.calls
        );
        // A tool's asks are as before; a write beside a tool still refused.
        let tooled = made_here(
            dir.path(),
            "tooled",
            &format!("tool = \"tooled\"\n{SAID_WRITE}"),
        );
        assert!(
            load(&tooled)
                .unwrap_err()
                .contains("write is its skill's only step")
        );
        // sim-2's P2 on #7249: with the switch on, a skill not made on
        // this lamp with asks and no tool is refused as before, so its
        // words never reach a run now that can't run it: one from the
        // Store, one pushed from a computer, one added from a file, one
        // whose card doesn't say it was made here.
        let store = made_here(dir.path(), "store-note", SAID_WRITE);
        let installed = package::Installed {
            sha256: "ab".repeat(32),
            manifest: package::Manifest {
                format: 1,
                name: "store-note".into(),
                version: "1.0.0".into(),
                files: Vec::new(),
            },
            from_store: true,
        };
        std::fs::write(
            store.join(package::INSTALLED_FROM),
            serde_json::to_vec(&installed).unwrap(),
        )
        .unwrap();
        let pushed = made_here(dir.path(), "pushed-note", SAID_WRITE);
        std::fs::write(pushed.join(PUSHED_FROM), "{}").unwrap();
        let added = made_here(dir.path(), "added-note", SAID_WRITE);
        std::fs::write(
            added.join("SKILL.md"),
            "---\nname: added-note\ndescription: x\nmade: here\nadded: file\n---\n",
        )
        .unwrap();
        let plain = write_skill(dir.path(), "plain-note", SAID_WRITE);
        for folder in [&store, &pushed, &added, &plain] {
            let why = load(folder).unwrap_err();
            assert!(
                why.contains("needs a trigger or a tool"),
                "{folder:?}: {why}"
            );
        }
        // The same made skill once put on, its record not the Store's: on.
        let mut ours = installed.clone();
        ours.from_store = false;
        ours.manifest.name = "test-note".into();
        std::fs::write(
            folder.join(package::INSTALLED_FROM),
            serde_json::to_vec(&ours).unwrap(),
        )
        .unwrap();
        assert!(load(&folder).is_ok());
        // Off, the tools file is as before.
        pai_voice::made_skill::set_asks_here(Some(false));
        assert!(tools_file(&[]).get(pai_voice::tools::MADE_ASKS).is_none());
        pai_voice::made_skill::set_asks_here(None);
        service_write::set_on_here(None);
    }

    /// The owner, 19 Nov ("a skill must be called by its exact name", and
    /// tech-news "has no phrase to call it by"): with `PAI_MADE_SKILL_ASKS`
    /// on, a skill made on the lamp with a trigger and no asks is listed in
    /// the tools file's `made_asks` by its name with none, so the voice
    /// runs it when its name is said; turned off in its file, not made
    /// here, or with the switch off, it is not listed.
    #[test]
    fn a_made_skill_with_no_asks_is_listed_by_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let toml = "version = \"1.0.0\"\n[permissions]\ntopics = [\"air/state\"]\nspeak = true\n\
                    [ask]\npolicy = \"moment\"\n[trigger]\ntopic = \"air/state\"\n\
                    field = \"pm2_5\"\nabove = 1\n[[do]]\nsay = { text = \"News.\" }\n";
        let made = made_here(dir.path(), "tech-news", toml);
        let plain = write_skill(dir.path(), "plain-news", toml);
        let off = made_here(dir.path(), "off-news", &format!("enabled = false\n{toml}"));
        pai_voice::made_skill::set_asks_here(Some(true));
        let skills = [
            load(&made).unwrap(),
            load(&plain).unwrap(),
            load(&off).unwrap(),
        ];
        assert!(skills[0].made_here && !skills[1].made_here);
        assert_eq!(
            tools_file(&skills)[pai_voice::tools::MADE_ASKS],
            json!({"tech-news": []})
        );
        pai_voice::made_skill::set_asks_here(Some(false));
        let skills = [load(&made).unwrap()];
        assert!(
            tools_file(&skills)
                .get(pai_voice::tools::MADE_ASKS)
                .is_none()
        );
        pai_voice::made_skill::set_asks_here(None);
    }

    /// #8022 case 1 (lamp-52e6, 14951, 20 Nov 07:25): "make me a skill that,
    /// when I say apple file, has an agent write three apple facts into a
    /// file for me" was made and kept as `apple-file`, a task for the
    /// lamp's agent with code of its own and the person's words as its
    /// asks, and pai-skills loaded it; "Hey Lamp, apple file." 14 s later
    /// and again 58 s after that ran nothing in code, with no line that the
    /// heard words named a skill. As pai-skills writes its tools file for
    /// such a skill, the voice's matcher (`pai_voice::skill_named::Heard`)
    /// reads the skill's words and its exact name, and both run it now
    /// (`make_skill` with `run`).
    #[test]
    fn a_made_agent_task_is_heard_by_its_words_and_its_name() {
        let dir = tempfile::tempdir().unwrap();
        pai_voice::made_skill::set_asks_here(Some(true));
        let apple = made_here(
            dir.path(),
            "apple-file",
            "asks = [\"apple file\"]\nkind = \"installable\"\nversion = \"1.0.0\"\n\
             grants = [\"notes\"]\n[[do]]\n\
             task = { task = \"Keep three facts about apples and read them back\", \
             run = \"scripts/main.py\" }\n",
        );
        std::fs::create_dir_all(apple.join("scripts")).unwrap();
        std::fs::write(
            apple.join("scripts/main.py"),
            "await lamp.notes.set('apples', 'three facts')\n",
        )
        .unwrap();
        let skill = load(&apple).unwrap();
        let file = tools_file(&[skill]);
        assert_eq!(
            file[pai_voice::tools::MADE_ASKS],
            json!({"apple-file": ["apple file"]}),
            "{file}"
        );
        let tools = tempfile::tempdir().unwrap();
        std::fs::write(
            tools.path().join(pai_voice::tools::CATALOG_FILE),
            file.to_string(),
        )
        .unwrap();
        let heard = pai_voice::skill_named::Heard::new(pai_voice::tools::Settings {
            skills: Some(tools.path().to_path_buf()),
            use_skill: true,
            ..Default::default()
        });
        let run = Some((
            pai_voice::made_skill::MAKE.to_owned(),
            json!({ pai_voice::made_run::RUN: "apple-file" }),
        ));
        for line in ["Hey Lamp, apple file.", "Lamp, apple file.", "apple file"] {
            assert_eq!(heard.heard(line), run, "{line}");
        }
        pai_voice::made_skill::set_asks_here(None);
    }

    /// An uploaded `SKILL.md`'s trigger phrases (`PAI_MADE_SKILL_ASKS`)
    /// are its tool's asks as pai-skills loads it, in its tools file beside
    /// its tool, as a Store skill's are, so `PAI_SKILL_NAMED` calls it.
    #[test]
    fn an_uploaded_files_trigger_phrases_load_as_its_tools_asks() {
        pai_voice::upload_agent::set_on_here(Some(true));
        pai_voice::made_skill::set_asks_here(Some(true));
        let card = "---\nname: focus-mode\ndescription: Starts a focus session.\n---\n\n\
                    ## Trigger phrases\n- \"Start focus mode\"\n\nDim the light.\n";
        let (files, _) = pai_voice::upload_agent::files(card).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("focus-mode");
        std::fs::create_dir_all(folder.join("scripts")).unwrap();
        std::fs::write(folder.join("skill.toml"), &files.toml).unwrap();
        std::fs::write(folder.join("SKILL.md"), &files.card).unwrap();
        std::fs::write(folder.join(&files.scripts[0].0), &files.scripts[0].1).unwrap();
        let skill = load(&folder).unwrap();
        assert_eq!(skill.asks, ["start focus mode"]);
        let file = tools_file(&[skill]);
        assert_eq!(file["asks"], json!({"focus_mode": ["start focus mode"]}));
        pai_voice::made_skill::set_asks_here(None);
        pai_voice::upload_agent::set_on_here(None);
    }

    /// #6066: a write step loads only with `PAI_SKILL_WRITES` on and its
    /// service listed as a write, every field fixed and checked as it loads,
    /// alone in its skill; its content is what pai-services hashes.
    #[test]
    fn a_write_step_loads_only_with_its_switch_and_permission() {
        let dir = tempfile::tempdir().unwrap();
        let folder = write_skill(dir.path(), "arrive-mail", ARRIVAL_WRITE);
        service_write::set_on_here(Some(false));
        let off = load(&folder).unwrap_err();
        assert!(off.contains("PAI_SKILL_WRITES"), "{off}");
        service_write::set_on_here(Some(true));
        let skill = load(&folder).unwrap();
        let [(_, Step::Call(Call::ServiceWrite(write)))] = skill.steps.as_slice() else {
            panic!("{:?}", skill.steps);
        };
        assert_eq!(
            write.content(),
            &json!({"service":"gmail","action":"send_mail","to":["boss@work.test"],"subject":"In","text":"I'm at my desk."})
        );
        assert_eq!(
            skill
                .permissions
                .refuses(&Call::ServiceWrite(write.clone())),
            None
        );
        let refused = |name: &str, toml: String, why: &str| {
            let folder = write_skill(dir.path(), name, &toml);
            let refused = load(&folder).unwrap_err();
            assert!(refused.contains(why), "{name}: {refused}");
        };
        // Its permission a read, or none.
        refused(
            "as-read",
            ARRIVAL_WRITE.replace("gmail = \"write\"", "gmail = \"read\""),
            "needs services = { gmail = \"write\" }",
        );
        refused(
            "no-permission",
            ARRIVAL_WRITE.replace("services = { gmail = \"write\" }\n", ""),
            "needs services = { gmail = \"write\" }",
        );
        // A service no skill writes to.
        refused(
            "drive-write",
            ARRIVAL_WRITE.replace(
                "gmail = \"write\"",
                "gmail = \"write\", google_drive = \"write\"",
            ),
            "a skill can't write to google_drive",
        );
        // A field filled at run time, a field it doesn't take, a bad one.
        refused(
            "filled",
            ARRIVAL_WRITE.replace("text = \"I'm at my desk.\"", "text = { from = \"voice\" }"),
            "skill.toml",
        );
        refused(
            "send-id",
            ARRIVAL_WRITE.replace(" }\n", ", send_id = \"x\" }\n"),
            "unknown field",
        );
        refused(
            "bad-address",
            ARRIVAL_WRITE.replace("boss@work.test", "my boss"),
            "not an email address",
        );
        // Not alone: with another step, or started by a tool.
        refused(
            "with-light",
            format!("{ARRIVAL_WRITE}[[do]]\nlight = \"warm\"\n"),
            "write is its skill's only step",
        );
        service_write::set_on_here(Some(false));
        // Its permission listed with the switch off.
        assert!(
            Permissions {
                services: [("gmail".to_owned(), "write".to_owned())].into(),
                ..Permissions::default()
            }
            .check()
            .unwrap_err()
            .contains("PAI_SKILL_WRITES")
        );
        service_write::set_on_here(None);
    }

    /// Lamp 9adf, 12 Nov: a made skill whose only step is a write still
    /// waiting for the owner's yes did nothing, so it spends nothing. Its
    /// group's hour, its cooldown, its day's count and its `[rest]` count
    /// are given back: it comes again the next time its trigger holds, and
    /// an approved skill of its group is not held back by it. Asked of the
    /// Policy or not.
    #[test]
    fn a_write_waiting_for_the_owners_yes_spends_nothing() {
        let dir = tempfile::tempdir().unwrap();
        service_write::set_on_here(Some(true));
        let waiting = ARRIVAL_WRITE
            .replace(
                "version = \"1.0.0\"\n",
                "version = \"1.0.0\"\nmost_a_day = 1\n",
            )
            .replace("equals = true\n", "equals = true\ncooldown = \"1h\"\n")
            + "[budget]\ngroup = \"wellbeing\"\nper_hour = 1\n\
               [rest]\nafter_ignored = 1\nwithin = \"10s\"\n";
        let waiting = load(&write_skill(dir.path(), "back-at-desk-email", &waiting)).unwrap();
        let approved = load(&write_skill(
            dir.path(),
            "back-to-desk-hello",
            "version = \"1.0.0\"\n[trigger]\ntopic = \"room/presence\"\nfield = \"someone\"\n\
             equals = true\n[ask]\npolicy = \"nudge\"\n[permissions]\nspeak = true\n\
             topics = [\"room/presence\"]\n[budget]\ngroup = \"wellbeing\"\nper_hour = 1\n\
             [[do]]\nsay = { text = \"Welcome back.\" }\n",
        ))
        .unwrap();
        service_write::set_on_here(None);
        for policy in [false, true] {
            let mut engine = Engine::new(vec![waiting.clone(), approved.clone()], !policy);
            if policy {
                engine = engine.asking_the_policy();
            }
            let ran = |engine: &mut Engine, second: u64, presence: &str| -> Vec<String> {
                let now = second * 1_000_000;
                let runs = engine.observe("room/presence", now, presence.as_bytes(), None);
                let mut ran = Vec::new();
                for run in runs
                    .into_iter()
                    .filter(|run| !run.calls.is_empty() || run.ask.is_some())
                {
                    // Asked of the Policy, its yes makes it.
                    if run.ask.is_some() {
                        engine.made(&run.skill, now);
                    }
                    // The write came back "not sent: waiting for the
                    // owner's yes".
                    if run.skill == "back-at-desk-email" {
                        assert!(engine.unwritten(&run.skill), "policy {policy}");
                    }
                    ran.push(run.skill);
                }
                ran
            };
            let here = r#"{"present":true,"someone":false}"#;
            assert_eq!(ran(&mut engine, 0, here), ["back-at-desk-email"]);
            // Its trigger still holding: not again until it holds again.
            assert!(ran(&mut engine, 5, here).is_empty(), "policy {policy}");
            // Past its [rest]'s while, nobody noticed: not counted.
            ran(&mut engine, 20, r#"{"present":false,"someone":false}"#);
            assert_eq!(engine.resting_until("back-at-desk-email", 20_000_000), None);
            // Back: its cooldown, its day's one and the hour are its own.
            assert_eq!(
                ran(&mut engine, 40, here),
                ["back-at-desk-email"],
                "policy {policy}"
            );
            // The approved skill of its group runs.
            assert_eq!(
                ran(&mut engine, 60, r#"{"present":true,"someone":true}"#),
                ["back-to-desk-hello"],
                "policy {policy}"
            );
        }
    }

    /// #6543: a note that may end unsaid, let go by the voice as its moment
    /// passed, spends nothing: its cooldown, its group's hour and gap, its
    /// day's count and its `[rest]` count are given back, and it comes again
    /// the next time its trigger holds. A note without it keeps what it
    /// spent, as before; only an opted-in note tells the voice so.
    #[test]
    fn a_note_ended_unsaid_gives_its_run_back() {
        let dir = tempfile::tempdir().unwrap();
        let note = |may: &str| {
            format!(
                "version = \"1.0.0\"\nmost_a_day = 1\n\
                 [permissions]\ntopics = [\"room/presence\"]\nspeak = true\n\
                 [trigger]\ntopic = \"room/presence\"\nfield = \"present\"\nequals = true\n\
                 cooldown = \"1h\"\n[ask]\npolicy = \"nudge\"\n\
                 [budget]\ngroup = \"wellbeing\"\nper_hour = 1\ngap = \"15m\"\n\
                 [rest]\nafter_ignored = 1\nwithin = \"10s\"\n\
                 [[do]]\nsay = {{ note = \"Ask if they want a sip of water.\"{may} }}\n"
            )
        };
        let may = load(&write_skill(
            dir.path(),
            "sip",
            &note(", may_end_unsaid = true"),
        ))
        .unwrap();
        let plain = load(&write_skill(dir.path(), "sip-plain", &note(""))).unwrap();
        let ask = |skill: &Skill| {
            skill.steps.iter().find_map(|(_, step)| match step {
                Step::Call(Call::Words(words)) => Some(words.ask()),
                _ => None,
            })
        };
        assert_eq!(ask(&may).unwrap()["may_end_unsaid"], true);
        assert!(ask(&plain).unwrap().get("may_end_unsaid").is_none());
        for (skill, gives_back) in [(may, true), (plain, false)] {
            let mut engine = Engine::new(vec![skill.clone()], true);
            let ran = |engine: &mut Engine, second: u64, present: bool| -> Vec<String> {
                let now = second * 1_000_000;
                let message = format!(r#"{{"present":{present}}}"#);
                engine
                    .observe("room/presence", now, message.as_bytes(), None)
                    .into_iter()
                    .filter(|run| !run.calls.is_empty() || run.ask.is_some())
                    .map(|run| run.skill)
                    .collect()
            };
            assert_eq!(ran(&mut engine, 0, true), std::slice::from_ref(&skill.name));
            // The voice let its note go: "say: unsaid (someone started
            // talking)".
            assert!(ended_unsaid("say: unsaid (someone started talking)"));
            assert_eq!(engine.unwritten(&skill.name), gives_back, "{}", skill.name);
            // Given back once: a second unsaid end has nothing to give.
            assert!(!engine.unwritten(&skill.name), "{}", skill.name);
            // Not again while its trigger still holds.
            assert!(ran(&mut engine, 5, true).is_empty(), "{}", skill.name);
            ran(&mut engine, 20, false);
            assert_eq!(
                engine.resting_until(&skill.name, 20_000_000).is_none(),
                gives_back,
                "{}",
                skill.name
            );
            // Back: its cooldown, gap, hour and day's one are its own again.
            assert_eq!(
                ran(&mut engine, 40, true).len(),
                usize::from(gives_back),
                "{}",
                skill.name
            );
        }
        assert!(!ended_unsaid("say: spoken"));
        assert!(!ended_unsaid("say: expired"));
        assert!(ended_unsaid(
            "light: warm; say: unsaid (the person turned away)"
        ));
    }

    /// #6543: an opted-in note that was spoken keeps its start: a later
    /// unsaid end with no start of its own gives back nothing of it.
    #[test]
    fn a_spoken_note_keeps_its_start() {
        let dir = tempfile::tempdir().unwrap();
        let skill = load(&write_skill(
            dir.path(),
            "sip",
            "version = \"1.0.0\"\nmost_a_day = 1\n\
             [permissions]\ntopics = [\"room/presence\"]\nspeak = true\n\
             [trigger]\ntopic = \"room/presence\"\nfield = \"present\"\nequals = true\n\
             cooldown = \"1h\"\n[ask]\npolicy = \"nudge\"\n\
             [[do]]\nsay = { note = \"Ask if they want a sip of water.\", may_end_unsaid = true }\n",
        ))
        .unwrap();
        let mut engine = Engine::new(vec![skill], true);
        let ran = engine
            .observe("room/presence", 0, br#"{"present":true}"#, None)
            .into_iter()
            .filter(|run| !run.calls.is_empty() || run.ask.is_some())
            .count();
        assert_eq!(ran, 1);
        engine.kept("sip");
        assert!(!engine.unwritten("sip"));
    }

    /// #8651, the first builder's ruling: a Stop or mute press starts no
    /// skill run, even of a `controls/gesture` skill that speaks; a person
    /// who presses to quiet the lamp gets quiet. A pet still runs it.
    #[test]
    fn a_stop_press_starts_no_skill_run_and_a_pet_does() {
        use pai_msgs::{ControlGesture, ControlIntent};
        let dir = tempfile::tempdir().unwrap();
        let folder = write_skill(
            dir.path(),
            "press",
            "version = \"1.0.0\"\n\
             [permissions]\ntopics = [\"controls/gesture\"]\nspeak = true\n\
             [trigger]\ntopic = \"controls/gesture\"\nfield = \"enabled\"\nequals = true\n\
             [ask]\npolicy = \"nudge\"\n\
             [[do]]\nsay = { text = \"Hello there.\" }\n",
        );
        let ran = |intent: ControlIntent, gesture: &str, source: &str| {
            let mut engine = Engine::new(vec![load(&folder).unwrap()], true);
            let message = serde_json::json!({
                "source": source,
                "gesture": gesture,
                "intent": intent,
                "enabled": true,
            });
            engine
                .observe(
                    ControlGesture::TOPIC,
                    1_000_000,
                    message.to_string().as_bytes(),
                    None,
                )
                .into_iter()
                .filter(|run| !run.calls.is_empty() || run.ask.is_some())
                .count()
        };
        assert_eq!(ran(ControlIntent::Stop, "tap", "button"), 0);
        assert_eq!(ran(ControlIntent::Stop, "tap", "base"), 0);
        assert_eq!(ran(ControlIntent::SoftwareMute, "long_press", "button"), 0);
        assert_eq!(ran(ControlIntent::Pet, "pet", "headpad"), 1);
    }

    const PHOTO_BOOTH: &str = "version = \"1.0.0\"\ngrants = [\"camera\", \"light\"]\n\
        tool = \"photo_booth\"\n[permissions]\nlight = true\nspeak = true\n\
        [[do]]\nlight = { colour = \"warm\" }\n[[do]]\nsay = \"Say cheese.\"\n\
        [[do]]\ntask = { task = \"Take a photo and send it to my phone\", run = \"scripts/main.py\" }\n";

    /// A skill folder with a script, `toml` its skill.toml.
    fn task_skill(dir: &Path, name: &str, toml: &str) -> PathBuf {
        let folder = write_skill(dir, name, toml);
        std::fs::create_dir_all(folder.join(task::SCRIPTS)).unwrap();
        std::fs::write(folder.join("scripts/main.py"), "print('cheese')\n").unwrap();
        folder
    }

    /// The `.package.json` a Store install writes into `folder`.
    fn from_store(folder: &Path, name: &str, store: bool) {
        let installed = package::Installed {
            sha256: "ab".repeat(32),
            manifest: package::Manifest {
                format: package::FORMAT,
                name: name.into(),
                version: "1.0.0".into(),
                files: Vec::new(),
            },
            from_store: store,
        };
        std::fs::write(
            folder.join(package::INSTALLED_FROM),
            serde_json::to_vec(&installed).unwrap(),
        )
        .unwrap();
    }

    /// A made skill as the lamp wrote it before `PAI_MADE_SKILL_LOOSE`:
    /// the nudges' group and day, its rest, an hour's cooldown.
    const MADE_LIGHT_OFF: &str = "version = \"1.0.0\"\nmost_a_day = 3\n\
        [permissions]\ntopics = [\"room/presence\"]\nlight = true\n\
        [trigger]\ntopic = \"room/presence\"\nfield = \"present\"\nequals = false\n\
        cooldown = \"1h\"\n[ask]\npolicy = \"nudge\"\n[[do]]\nlight = { colour = \"warm\" }\n\
        [quiet]\nfrom = \"22:00\"\nto = \"08:00\"\n\
        [budget]\ngroup = \"wellbeing\"\nper_hour = 1\n[rest]\nafter_ignored = 2\n";

    /// A skill folder under `root` named `name`, its card's last lines
    /// `marks`, its `skill.toml` `toml`, put on from a package (`store`, the
    /// Store's) or from a folder (`None`).
    fn marked_skill(
        root: &Path,
        name: &str,
        marks: &str,
        toml: &str,
        store: Option<bool>,
    ) -> PathBuf {
        let folder = write_skill(root, name, toml);
        std::fs::write(
            folder.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: Lights off when I leave.\n{marks}---\n"),
        )
        .unwrap();
        if let Some(store) = store {
            from_store(&folder, name, store);
        }
        folder
    }

    /// The owner's 9adf round, 12 Nov 15:06: loosened, a skill made here
    /// before the switch sheds the lamp's default `[budget]` group and
    /// `most_a_day` as it loads, its file untouched and its rest, quiet and
    /// cooldown kept; a value the person asked for, and every core, Store,
    /// file-added, folder-put or pushed skill, keeps them; off, nothing is
    /// shed.
    #[test]
    fn loosened_a_made_skill_sheds_the_lamps_old_limits_as_it_loads() {
        let dir = tempfile::tempdir().unwrap();
        let (root, dev) = (dir.path().join("skills"), dir.path().join("dev"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&dev).unwrap();
        let made = marked_skill(
            &root,
            "light-off",
            "made: here\nmade_by: voice\n",
            MADE_LIGHT_OFF,
            Some(false),
        );
        // Made before the maker was written on the card: still made here.
        marked_skill(
            &root,
            "glow-off",
            "made: here\n",
            MADE_LIGHT_OFF,
            Some(false),
        );
        let asked = MADE_LIGHT_OFF
            .replace("most_a_day = 3", "most_a_day = 5")
            .replace("per_hour = 1", "per_hour = 2");
        marked_skill(
            &root,
            "asked",
            "made: here\nmade_by: app\n",
            &asked,
            Some(false),
        );
        let gap = MADE_LIGHT_OFF.replace("per_hour = 1\n", "per_hour = 1\ngap = \"30m\"\n");
        marked_skill(&root, "gapped", "made: here\n", &gap, Some(false));
        marked_skill(&root, "store", "made: here\n", MADE_LIGHT_OFF, Some(true));
        marked_skill(
            &root,
            "from-file",
            "made: here\nadded: file\n",
            MADE_LIGHT_OFF,
            Some(false),
        );
        marked_skill(&root, "by-hand", "made: here\n", MADE_LIGHT_OFF, None);
        // Made with the switch on, its request asking for limits ("not too
        // often"): the lamp's defaults, the person's ask, kept.
        marked_skill(
            &root,
            "limits-asked",
            &format!(
                "made: here\nmade_by: voice\n{}\n",
                pai_voice::made_skill::LIMITS_ASKED
            ),
            MADE_LIGHT_OFF,
            Some(false),
        );
        marked_skill(&root, "plain", "", MADE_LIGHT_OFF, Some(false));
        marked_skill(
            &root,
            "core-nudge",
            "made: here\n",
            &format!("kind = \"core\"\n{MADE_LIGHT_OFF}"),
            Some(false),
        );
        marked_skill(&dev, "pushed", "made: here\n", MADE_LIGHT_OFF, None);
        let written = std::fs::read(made.join("skill.toml")).unwrap();
        let none = BTreeSet::new();
        let loaded = |on: bool| {
            pai_voice::made_skill::set_loose_here(Some(on));
            let loaded = load_each_with(
                &root,
                Some(Pushed {
                    dir: &dev,
                    picture_yes: &none,
                }),
            );
            pai_voice::made_skill::set_loose_here(None);
            loaded
                .into_iter()
                .map(|(folder, skill)| {
                    let name = folder.file_name().unwrap().to_string_lossy().into_owned();
                    (name, skill)
                })
                .collect::<BTreeMap<_, _>>()
        };
        let on = loaded(true);
        let skill = |name: &str| {
            on[name]
                .clone()
                .unwrap_or_else(|why| panic!("{name}: {why}"))
        };
        for name in ["light-off", "glow-off"] {
            let shed = skill(name);
            assert_eq!(shed.budget, None, "{name}");
            assert_eq!(shed.most_a_day, None, "{name}");
            assert_eq!(
                shed.manners_shed,
                [
                    "[budget] group \"wellbeing\" per_hour = 1",
                    "most_a_day = 3"
                ]
            );
            // Kept: its rest, its quiet hours and its trigger's cooldown.
            assert_eq!(shed.rest.map(|rest| rest.after_ignored), Some(2));
            assert_eq!(shed.quiet, Some((22 * 60, 8 * 60)));
            assert_eq!(shed.triggers[0].cooldown_us, 3_600_000_000);
        }
        assert_eq!(std::fs::read(made.join("skill.toml")).unwrap(), written);
        // The person's own values, each kept.
        let asked = skill("asked");
        assert_eq!(asked.budget, Some(("wellbeing".into(), 2)));
        assert_eq!(asked.most_a_day, Some(5));
        assert!(asked.manners_shed.is_empty());
        // A gap is no default: the group kept, the day shed.
        let gapped = skill("gapped");
        assert_eq!(gapped.budget, Some(("wellbeing".into(), 1)));
        assert_eq!(gapped.most_a_day, None);
        assert_eq!(gapped.manners_shed, ["most_a_day = 3"]);
        for name in [
            "store",
            "from-file",
            "by-hand",
            "plain",
            "core-nudge",
            "limits-asked",
        ] {
            let kept = skill(name);
            assert_eq!(kept.budget, Some(("wellbeing".into(), 1)), "{name}");
            assert_eq!(kept.most_a_day, Some(3), "{name}");
            assert!(kept.manners_shed.is_empty(), "{name}");
        }
        // A pushed skill never joins a lamp skill's group, so it is refused
        // as before: it is never seen as made here.
        assert!(on["pushed"].is_err());
        // Off, every skill keeps what it was written with.
        let off = loaded(false);
        for (name, skill) in &off {
            if let Ok(skill) = skill {
                assert!(skill.manners_shed.is_empty(), "{name}");
                assert!(skill.most_a_day.is_some(), "{name}");
            }
        }
        let made_off = off["light-off"].clone().unwrap();
        assert_eq!(made_off.budget, Some(("wellbeing".into(), 1)));
        assert_eq!(made_off.most_a_day, Some(3));
        // The said values are the lamp's own defaults.
        assert_eq!(pai_voice::made_skill::MANNERS_GROUP, "wellbeing");
        assert_eq!(pai_voice::made_skill::MANNERS_PER_HOUR, 1);
        assert_eq!(pai_voice::made_skill::MANNERS_MOST_A_DAY, 3);
    }

    /// #7104 (P3): a `do.task` loads with its skill's own `[quiet]`, as a
    /// `do.read` does, for what its agent found to be held to it.
    #[test]
    fn a_task_step_loads_with_its_skills_own_quiet() {
        let dir = tempfile::tempdir().unwrap();
        let folder = task_skill(
            dir.path(),
            "evening-mail",
            "version = \"1.0.0\"\n[trigger]\ntopic = \"voice/state\"\nfield = \"state\"\n\
             equals = \"resting\"\n[ask]\npolicy = \"nudge\"\n[quiet]\nfrom = \"22:00\"\n\
             to = \"08:00\"\n[permissions]\ntopics = [\"voice/state\"]\n\
             [[do]]\ntask = { task = \"Sum up today's mail\", run = \"scripts/main.py\" }\n",
        );
        let skill = load(&folder).unwrap();
        assert_eq!(skill.quiet, Some((22 * 60, 8 * 60)));
        assert_eq!(skill.task_step().unwrap().quiet, skill.quiet);
        let folder = task_skill(dir.path(), "photo-booth", PHOTO_BOOTH);
        assert_eq!(load(&folder).unwrap().task_step().unwrap().quiet, None);
    }

    /// #7874: `pai-skills pack` holds a made skill's `do.task` words to the
    /// voice's rule (`pai_voice::made_skill::task_words_plain`): 120
    /// characters pack, 121 do not, counted in characters, not bytes, and a
    /// format character (U+200B) is refused.
    #[test]
    fn pack_refuses_a_task_whose_words_are_longer_than_the_voice_reads_back() {
        assert_eq!(pai_voice::made_skill::MOST_TASK_CHARS, 120);
        assert!(TASK_WORDS_NOT_PLAIN.contains(&format!(
            "at most {} characters",
            pai_voice::made_skill::MOST_TASK_CHARS
        )));
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        let with_words = |name: &str, words: &str| {
            task_skill(
                &dir.path().join(name),
                "photo-booth",
                &PHOTO_BOOTH.replace("Take a photo and send it to my phone", words),
            )
        };
        // 120 characters, each two bytes: 240 bytes, still one sentence.
        let most = "é".repeat(pai_voice::made_skill::MOST_TASK_CHARS);
        let folder = with_words("most", &most);
        assert_eq!(load(&folder).unwrap().made_refuses(), None);
        package::pack(&folder, &out).unwrap();
        let over = format!("{most}é");
        let folder = with_words("over", &over);
        assert_eq!(
            load(&folder).unwrap().made_refuses(),
            Some(TASK_WORDS_NOT_PLAIN)
        );
        assert_eq!(
            package::pack(&folder, &out).unwrap_err(),
            format!("not packed: {TASK_WORDS_NOT_PLAIN}")
        );
        // 119 characters and a space each end: 121 as the voice counts
        // them, so refused by both, never trimmed to 119 here.
        let spaced = format!(
            " {} ",
            "é".repeat(pai_voice::made_skill::MOST_TASK_CHARS - 1)
        );
        assert!(!pai_voice::made_skill::task_words_plain(&spaced));
        let folder = with_words("spaced", &spaced);
        assert_eq!(
            package::pack(&folder, &out).unwrap_err(),
            format!("not packed: {TASK_WORDS_NOT_PLAIN}")
        );
        let hidden = with_words("hidden", "Take a\u{200B} photo");
        assert_eq!(
            package::pack(&hidden, &out).unwrap_err(),
            format!("not packed: {TASK_WORDS_NOT_PLAIN}")
        );
    }

    /// #8610 (the first builder's 16:17): `pai-skills pack`, the agent's
    /// own check mid-make, refuses a skill a trigger starts whose code would
    /// speak on its own, by the voice's own rule at its keep
    /// (`pai_voice::made_skill::told_only`), and names the told answer's
    /// form; the same skill told-only packs. `volume` is not speaking (El's
    /// P2.2 on #8651): a trigger's skill granted it alone packs too.
    #[test]
    fn pack_refuses_a_trigger_skill_that_would_speak_and_packs_a_told_only_one() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        let timed = |name: &str, grants: &str| {
            task_skill(
                &dir.path().join(name),
                "evening-news",
                &format!(
                    "version = \"1.0.0\"\ngrants = {grants}\n[trigger]\n\
                     topic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n\
                     [ask]\npolicy = \"nudge\"\n[permissions]\ntopics = [\"voice/state\"]\n\
                     [[do]]\ntask = {{ task = \"Sum up today's news\", run = \"scripts/main.py\" }}\n"
                ),
            )
        };
        for grants in [
            r#"["speak"]"#,
            r#"["light", "speak"]"#,
            r#"["volume", "speak"]"#,
        ] {
            let folder = timed("speaks", grants);
            load(&folder).unwrap();
            let refused = package::pack(&folder, &out).unwrap_err();
            assert!(package::refused_told_only(&refused), "{grants}: {refused}");
            assert_eq!(
                refused,
                format!(
                    "{}{}: {}",
                    package::TOLD_ONLY_REFUSED,
                    pai_voice::made_skill::SPEAKS_ON_ITS_OWN,
                    pai_voice::made_skill::TOLD_ONLY_SHAPE
                ),
                "{grants}"
            );
        }
        for grants in ["[]", r#"["light"]"#, r#"["volume"]"#] {
            let folder = timed("told", grants);
            package::pack(&folder, &out).unwrap_or_else(|why| panic!("{grants}: {why}"));
        }
        // A fixed say with a number (#8651) is told its own repair, not the
        // told answer's form.
        let counted = task_skill(
            &dir.path().join("counted"),
            "year-count",
            "version = \"1.0.0\"\n[trigger]\n\
             topic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n\
             [ask]\npolicy = \"nudge\"\n[permissions]\ntopics = [\"voice/state\"]\nspeak = true\n\
             [[do]]\nsay = \"Ninety nine days left in the year.\"\n",
        );
        let refused = package::pack(&counted, &out).unwrap_err();
        assert_eq!(
            refused,
            format!(
                "{}{}: {}",
                package::TOLD_ONLY_REFUSED,
                pai_voice::made_skill::SPEAKS_ON_ITS_OWN,
                pai_voice::made_skill::CHANGING_SAY_REPAIR
            )
        );
        // The same skill started by a tool alone may still speak.
        let speaks =
            PHOTO_BOOTH.replace(r#"["camera", "light"]"#, r#"["camera", "light", "speak"]"#);
        assert_ne!(speaks, PHOTO_BOOTH);
        let tool = task_skill(&dir.path().join("tool"), "photo-booth", &speaks);
        package::pack(&tool, &out).unwrap();
    }

    const MORNING_MAIL: &str = "version = \"1.0.0\"\ngrants = [\"gmail-read\", \"gmail-write\"]\n\
        tool = \"morning_mail\"\n[permissions]\ntopics = [\"clock/local\"]\n\
        [[do]]\ntask = { task = \"Sum up this morning's mail and send it to me\", run = \"scripts/main.py\" }\n";

    /// PAI_AGENT_SERVICES (#6432's grants): a connector skill's `do.task`
    /// loads with its `<code>-read` / `<code>-write` grants only with the
    /// switch on; an unknown service or kind is refused, and with the switch
    /// off it is refused as before.
    #[test]
    fn a_connector_skills_task_loads_with_its_service_grants_only_on() {
        let dir = tempfile::tempdir().unwrap();
        let folder = task_skill(dir.path(), "morning-mail", MORNING_MAIL);
        task::set_agent_services_here(Some(false));
        assert!(
            load(&folder)
                .unwrap_err()
                .contains("\"gmail-read\" is not a grant")
        );
        task::set_agent_services_here(Some(true));
        let skill = load(&folder).unwrap();
        assert_eq!(skill.grants, ["gmail-read", "gmail-write"]);
        assert!(skill.task_step().is_some());
        for (name, grant) in [
            ("unknown-service", "\"myspace-read\""),
            ("second-code", "\"gmail-app-read\""),
            ("unknown-kind", "\"gmail-delete\""),
            ("bare-code", "\"gmail\""),
        ] {
            let folder = task_skill(
                dir.path(),
                name,
                &MORNING_MAIL.replace("\"gmail-write\"", grant),
            );
            let refused = load(&folder).unwrap_err();
            assert!(refused.contains("is not a grant"), "{name}: {refused}");
        }
        task::set_agent_services_here(None);
    }

    /// #8158: a `run = "scripts/main.py"` step loads as a task run with no
    /// agent: held as a `do.task` is (one a skill, its grants beside it,
    /// alone in its table, a plain file in its own `scripts/`), a Python
    /// file, its words the fixed [`task::RUN_WORDS`] (never refused as a
    /// made skill's task words), and handed over as `skill_run`.
    #[test]
    fn a_run_step_loads_as_a_task_with_no_agent() {
        const BRIEF: &str = "version = \"1.0.0\"\ngrants = [\"speak\"]\n\
            tool = \"daily_brief\"\n[permissions]\nspeak = true\n\
            [[do]]\nrun = \"scripts/main.py\"\n";
        let dir = tempfile::tempdir().unwrap();
        let folder = task_skill(dir.path(), "daily-brief", BRIEF);
        let skill = load(&folder).unwrap();
        assert_eq!(skill.grants, ["speak"]);
        let step = skill.task_step().unwrap();
        assert!(step.direct);
        assert_eq!(step.run, "scripts/main.py");
        assert_eq!(step.task, task::RUN_WORDS);
        assert_eq!(skill.made_refuses(), None);
        let line: Value = serde_json::from_str(
            &task::HandOver {
                skill: "daily-brief",
                step,
                folder: &folder,
                sha256: &"a".repeat(64),
                grants: &skill.grants,
            }
            .line(),
        )
        .unwrap();
        assert_eq!(line["op"], "skill_run");
        assert_eq!(line["run"], "scripts/main.py");
        // A `do.task` is handed over as before.
        let booth = load(&task_skill(dir.path(), "photo-booth", PHOTO_BOOTH)).unwrap();
        assert!(!booth.task_step().unwrap().direct);
        let refused = |name: &str, toml: String, why: &str| {
            let folder = task_skill(dir.path(), name, &toml);
            let refused = load(&folder).unwrap_err();
            assert!(refused.contains(why), "{name}: {refused}");
        };
        refused(
            "run-not-alone",
            BRIEF.replace("[[do]]\nrun", "[[do]]\nsay = \"Hi.\"\nrun"),
            "do.run is alone in its [[do]] table",
        );
        refused(
            "run-and-task",
            format!("{BRIEF}[[do]]\ntask = {{ task = \"again\", run = \"scripts/main.py\" }}\n"),
            "one do.task step",
        );
        refused(
            "run-out-of-scripts",
            BRIEF.replace("scripts/main.py", "../main.py"),
            "do.run",
        );
        refused(
            "run-missing",
            BRIEF.replace("scripts/main.py", "scripts/other.py"),
            "do.run",
        );
        let shell = task_skill(
            dir.path(),
            "run-shell",
            &BRIEF.replace("main.py", "main.sh"),
        );
        std::fs::write(shell.join("scripts/main.sh"), "echo hi\n").unwrap();
        let refused = load(&shell).unwrap_err();
        assert!(refused.contains("is a Python file"), "{refused}");
        let grants_alone = task_skill(
            dir.path(),
            "run-grants-alone",
            &BRIEF.replace(
                "[[do]]\nrun = \"scripts/main.py\"\n",
                "[[do]]\nsay = \"Hi.\"\n",
            ),
        );
        assert!(load(&grants_alone).unwrap_err().contains("only beside one"));
    }

    /// #6305: a `do.task` loads with its grants beside the skill's other
    /// steps, which stay steps of their own; its grants and its step are
    /// checked as it loads.
    #[test]
    fn a_task_step_and_its_grants_load_checked() {
        let dir = tempfile::tempdir().unwrap();
        let folder = task_skill(dir.path(), "photo-booth", PHOTO_BOOTH);
        let skill = load(&folder).unwrap();
        assert_eq!(skill.grants, ["camera", "light"]);
        let step = skill.task_step().unwrap();
        assert_eq!(step.run, "scripts/main.py");
        assert_eq!(skill.steps.len(), 3, "the light and the cue run beside it");
        assert_eq!(
            skill
                .permissions
                .refuses(&Call::Task(Box::new(step.clone()))),
            None
        );
        let refused = |name: &str, toml: String, why: &str| {
            let folder = task_skill(dir.path(), name, &toml);
            let refused = load(&folder).unwrap_err();
            assert!(refused.contains(why), "{name}: {refused}");
        };
        refused(
            "unknown-grant",
            PHOTO_BOOTH.replace("\"light\"]", "\"root\"]"),
            "is not a grant",
        );
        refused(
            "skills-grant",
            PHOTO_BOOTH.replace("\"light\"]", "\"skills\"]"),
            "never a script's",
        );
        refused(
            "grants-alone",
            "version = \"1.0.0\"\ngrants = [\"light\"]\ntool = \"x_y\"\n[permissions]\nlight = true\n[[do]]\nlight = { colour = \"warm\" }\n".into(),
            "only beside one",
        );
        refused(
            "two-tasks",
            format!(
                "{PHOTO_BOOTH}[[do]]\ntask = {{ task = \"again\", run = \"scripts/main.py\" }}\n"
            ),
            "one do.task step",
        );
        // A skill's keys' names (`PAI_SKILL_SECRETS`): beside its task,
        // plain names, once each, never the run's own.
        let named = task_skill(
            dir.path(),
            "keys-named",
            &PHOTO_BOOTH.replace(
                "tool = ",
                "secrets = [\"GEMINI_API_KEY\", \"TELEGRAM_BOT_TOKEN\"]\ntool = ",
            ),
        );
        assert!(load(&named).is_ok());
        for (name, secrets) in [
            ("keys-reserved", "[\"PAI_CONTROL_TOKEN\"]"),
            ("keys-twice", "[\"GOOD_KEY\", \"GOOD_KEY\"]"),
            ("keys-lower", "[\"good_key\"]"),
        ] {
            refused(
                name,
                PHOTO_BOOTH.replace("tool = ", &format!("secrets = {secrets}\ntool = ")),
                "secrets: at most 16",
            );
        }
        refused(
            "keys-alone",
            "version = \"1.0.0\"\nsecrets = [\"GOOD_KEY\"]\ntool = \"x_y\"\n[permissions]\nlight = true\n[[do]]\nlight = { colour = \"warm\" }\n".into(),
            "secrets: what a do.task's run needs, only beside one",
        );
        refused(
            "not-alone",
            PHOTO_BOOTH.replace(
                "[[do]]\ntask =",
                "[[do]]\nlight = { colour = \"warm\" }\ntask =",
            ),
            "alone in its [[do]] table",
        );
        refused(
            "out-of-scripts",
            PHOTO_BOOTH.replace("scripts/main.py", "skill.toml"),
            "inside the skill's own scripts/",
        );
        refused(
            "unknown-key",
            PHOTO_BOOTH.replace("run = ", "net = true, run = "),
            "unknown field",
        );
        refused(
            "core-task",
            format!("kind = \"core\"\n{PHOTO_BOOTH}"),
            "only an installable skill",
        );
    }

    /// #6305: only a skill from the Store, or pushed by the owner's own
    /// computer, loads with a `do.task`; one put on by hand, marked as not
    /// from the Store, or made here does not, and says why.
    #[test]
    fn a_task_loads_only_from_the_store_or_the_owners_computer() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("skills");
        let dev = dir.path().join("dev");
        std::fs::create_dir_all(&dev).unwrap();
        let store = task_skill(&root, "photo-booth", PHOTO_BOOTH);
        from_store(&store, "photo-booth", true);
        task_skill(
            &root,
            "by-hand",
            &PHOTO_BOOTH.replace("photo_booth", "by_hand"),
        );
        let not_store = task_skill(
            &root,
            "not-store",
            &PHOTO_BOOTH.replace("photo_booth", "not_store"),
        );
        from_store(&not_store, "not-store", false);
        let made = task_skill(
            &root,
            "made-here",
            &PHOTO_BOOTH.replace("photo_booth", "made_here"),
        );
        from_store(&made, "made-here", true);
        std::fs::write(
            made.join("SKILL.md"),
            "---\nname: made-here\ndescription: x\nmade: here\n---\n",
        )
        .unwrap();
        task_skill(
            &dev,
            "pushed-booth",
            &PHOTO_BOOTH.replace("photo_booth", "pushed_booth"),
        );
        let none = BTreeSet::new();
        let loaded = load_each_with(
            &root,
            Some(Pushed {
                dir: &dev,
                picture_yes: &none,
            }),
        );
        let result = |name: &str| {
            loaded
                .iter()
                .find(|(folder, _)| folder.ends_with(name))
                .map(|(_, result)| result.clone())
                .unwrap()
        };
        assert!(result("photo-booth").is_ok());
        let pushed = result("pushed-booth").unwrap();
        assert!(pushed.pushed_by.is_some() && pushed.task_step().is_some());
        for (name, why) in [
            ("by-hand", "Skills Store or pushed"),
            ("not-store", "Skills Store or pushed"),
            ("made-here", "made or added on the lamp"),
        ] {
            let refused = result(name).unwrap_err();
            assert!(refused.contains(why), "{name}: {refused}");
        }
    }

    /// A pushed skill whose name is on the lamp under `root` as a folder, a
    /// file or a link is not loaded, so it is never handed over: pai-control
    /// would hash `root/<name>` at the mint (SubDarren's P2/P3 on #6608).
    #[test]
    fn a_pushed_skill_never_loads_while_its_name_is_under_the_lamps_skills() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("skills");
        let dev = dir.path().join("dev");
        std::fs::create_dir_all(&root).unwrap();
        task_skill(
            &dev,
            "pushed-booth",
            &PHOTO_BOOTH.replace("photo_booth", "pushed_booth"),
        );
        let none = BTreeSet::new();
        let pushed = || {
            load_each_with(
                &root,
                Some(Pushed {
                    dir: &dev,
                    picture_yes: &none,
                }),
            )
            .into_iter()
            .find(|(folder, _)| folder.starts_with(&dev))
            .map(|(_, result)| result)
            .unwrap()
        };
        assert!(pushed().unwrap().pushed_by.is_some());
        let own = root.join("pushed-booth");
        for what in ["a folder", "a file", "a link"] {
            match what {
                "a folder" => std::fs::create_dir(&own).unwrap(),
                "a file" => std::fs::write(&own, "x").unwrap(),
                _ => std::os::unix::fs::symlink(dir.path().join("nowhere"), &own).unwrap(),
            }
            let refused = pushed().unwrap_err();
            assert!(refused.contains("already on the lamp"), "{what}: {refused}");
            assert_eq!(
                task::folder_of(&root, Some(&dev), "pushed-booth", true),
                None,
                "{what}"
            );
            if std::fs::symlink_metadata(&own).unwrap().is_dir() {
                std::fs::remove_dir(&own).unwrap();
            } else {
                std::fs::remove_file(&own).unwrap();
            }
        }
        assert_eq!(
            task::folder_of(&root, Some(&dev), "pushed-booth", true),
            Some(dev.join("pushed-booth"))
        );
    }

    /// #6715: a pushed skill's task is said to come from "your computer"
    /// and its name when its pushed-from file names one, and from "your
    /// computer" alone when none does, never "your computer a computer":
    /// a read-back that says it as a person would ("from your computer,
    /// and") then holds every say-back word, and the first yes is taken.
    #[test]
    fn a_pushed_task_with_no_computer_named_comes_from_your_computer_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("skills");
        let dev = dir.path().join("dev");
        std::fs::create_dir_all(&root).unwrap();
        let folder = task_skill(&dev, "pushed-booth", PHOTO_BOOTH);
        let from =
            || package::task_asks(&root, Some(&dev), "pushed-booth").unwrap()["from"].clone();
        assert_eq!(from(), "your computer");
        std::fs::write(folder.join(PUSHED_FROM), r#"{"computer":"desk-mac"}"#).unwrap();
        assert_eq!(from(), "your computer desk-mac");
        // A pushed-from file naming nobody is as none.
        std::fs::write(folder.join(PUSHED_FROM), r#"{"computer":"  "}"#).unwrap();
        assert_eq!(from(), "your computer");
        // The skill list still says who pushed it, "a computer" for none.
        assert_eq!(pushed_by(&folder), "a computer");
    }

    /// #7234 (`PAI_MAKE_NO_CANNOT`): a task for the lamp's agent the person
    /// asked the voice for, kept in an agent skill's form, is said to come
    /// from what they asked the lamp for, never from a file; one added from
    /// a file still is.
    #[test]
    fn a_task_asked_for_by_voice_comes_from_what_was_asked_never_a_file() {
        pai_voice::upload_agent::set_on_here(Some(true));
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("skills");
        let words = "when I say take a desk photo, take one and tell me what is on it";
        let files = pai_voice::make_no_cannot::asked_files(
            "desk-photo",
            &["take a desk photo".to_owned()],
            &["camera".to_owned(), "speak".to_owned()],
            words,
        );
        let folder = root.join("desk-photo");
        std::fs::create_dir_all(folder.join("scripts")).unwrap();
        std::fs::write(folder.join("skill.toml"), &files.toml).unwrap();
        std::fs::write(folder.join(&files.scripts[0].0), &files.scripts[0].1).unwrap();
        let card = |marks: &str| {
            files
                .card
                .replacen("\n---\n", &format!("\n{marks}\n---\n"), 1)
        };
        std::fs::write(
            folder.join("SKILL.md"),
            card("made: here\nmade_by: voice\nadded: file\nagent: file\nagent: asked"),
        )
        .unwrap();
        from_store(&folder, "desk-photo", false);
        let asks = package::task_asks(&root, None, "desk-photo").unwrap();
        assert_eq!(asks["from"], pai_voice::make_no_cannot::FROM, "{asks}");
        assert_eq!(asks["task"], words);
        assert_eq!(asks["grants"], json!(["camera", "speak"]));
        std::fs::write(
            folder.join("SKILL.md"),
            card("made: here\nmade_by: app\nadded: file\nagent: file"),
        )
        .unwrap();
        let asks = package::task_asks(&root, None, "desk-photo").unwrap();
        assert_eq!(asks["from"], pai_voice::upload_agent::FROM, "{asks}");
        pai_voice::upload_agent::set_on_here(None);
    }

    /// #6305: the manage helper reads a skill's task back for the voice,
    /// and keeps no yes: whether the owner agreed is pai-control's, so a
    /// `task_yes` is no request here, the voice's included, and its answer
    /// never says `approved`.
    #[test]
    fn the_helper_reads_a_task_back_and_keeps_no_yes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("skills");
        let state = dir.path().join("state");
        std::fs::create_dir_all(&state).unwrap();
        let folder = task_skill(&root, "photo-booth", PHOTO_BOOTH);
        from_store(&folder, "photo-booth", true);
        let asks = package::task_asks(&root, None, "photo-booth").unwrap();
        assert_eq!(asks["from"], "the Skills Store");
        assert_eq!(asks["grants"], json!(["camera", "light"]));
        assert!(asks.get("approved").is_none(), "{asks}");
        assert_eq!(asks["task"], "Take a photo and send it to my phone");
        // The function the model calls to run it (#8415): the voice calls it
        // at the yes for a run asked aloud.
        assert_eq!(asks["tool"], "photo_booth");
        assert_eq!(
            package::task_asks(&root, None, "no-such").unwrap(),
            json!({"task": null})
        );
        let sha256 = asks["sha256"].as_str().unwrap().to_owned();
        let wait = std::time::Duration::from_secs(2);
        let line = json!({"task_yes": {"name": "photo-booth", "sha256": sha256,
            "grants": ["camera", "light"]}})
        .to_string();
        let made = dir.path().join("made");
        let (push, dev) = (dir.path().join("push"), dir.path().join("dev"));
        let key = dir.path().join("key");
        let pushes = |asker| package::Pushes {
            kit: None,
            dev: &dev,
            push: &push,
            asker,
            key_file: &key,
        };
        for asker in [
            package::Asker::Voice,
            package::Asker::App,
            package::Asker::Any,
        ] {
            let mut out = Vec::new();
            assert!(
                !package::asked(
                    &root,
                    &made,
                    &state,
                    wait,
                    None,
                    Some(pushes(asker)),
                    line.as_bytes(),
                    &mut out,
                )
                .unwrap()
            );
            let said = String::from_utf8_lossy(&out);
            assert!(said.contains("refused"), "{said}");
        }
        // Nothing of a yes in pai-skills' state.
        assert!(!state.join("task-yes.json").exists());
        // A changed script reads back with its new SHA-256.
        std::fs::write(folder.join("scripts/main.py"), "print('changed')\n").unwrap();
        let again = package::task_asks(&root, None, "photo-booth").unwrap();
        assert_ne!(again["sha256"], sha256.as_str());
        // A remove goes on with pai-control not reached.
        package::remove(&root, Some(&state), "photo-booth").unwrap();
        assert!(!folder.exists());
    }

    /// A voice for [`say_held`]'s tests on a driven clock: muted until
    /// `free_ms`, then each ask tells its task's news, once.
    struct HeldVoice {
        now: std::cell::Cell<u64>,
        free_ms: u64,
        told: std::cell::RefCell<Vec<u64>>,
        asked: std::cell::Cell<u32>,
        lines: std::cell::RefCell<Vec<String>>,
    }

    impl HeldVoice {
        fn new(free_ms: u64) -> Self {
            Self {
                now: std::cell::Cell::new(1_000),
                free_ms,
                told: Default::default(),
                asked: Default::default(),
                lines: Default::default(),
            }
        }

        /// `task`'s news asked as task-news's run asks it, `refused` while
        /// the lamp is not free.
        fn news(&self, task: u64, refused: &str) -> String {
            say_held(
                Some(task),
                || {
                    self.asked.set(self.asked.get() + 1);
                    if self.now.get() < self.free_ms {
                        return format!("say: refused ({refused})");
                    }
                    let mut told = self.told.borrow_mut();
                    if told.contains(&task) {
                        return "say: expired".into();
                    }
                    told.push(task);
                    "say: spoken".into()
                },
                || None,
                || self.now.get(),
                |wait| self.now.set(self.now.get() + wait.as_millis() as u64),
                |line| self.lines.borrow_mut().push(line),
            )
        }
    }

    /// News asked while the lamp is muted, or while it listens, is held, not
    /// told; once the lamp is free it is told, exactly once, and nothing is
    /// asked after it (lamp-c0a4, 16 Nov 15:35). One line when held, one
    /// when told, with no words of the news.
    #[test]
    fn news_refused_while_muted_or_listening_is_held_then_told_once() {
        for refused in ["the lamp is muted", "the lamp is listening"] {
            let voice = HeldVoice::new(1_000 + 3 * NEWS_HELD_RETRY_MS);
            assert_eq!(voice.news(62, refused), "say: spoken");
            assert_eq!(*voice.told.borrow(), [62], "told exactly once");
            assert_eq!(voice.asked.get(), 4, "nothing asked after it was told");
            assert_eq!(voice.now.get(), voice.free_ms);
            assert_eq!(
                *voice.lines.borrow(),
                [
                    format!(
                        "news held (task 62): say: refused ({refused}); asked again each 2 s, at most 300 s"
                    ),
                    "news asked again after 6 s held (task 62, 4 asks): say: spoken".to_owned(),
                ]
            );
        }
        // Any other refusal is not held: asked once, its outcome as it was.
        let voice = HeldVoice::new(u64::MAX);
        assert_eq!(
            voice.news(62, "the lamp is paused"),
            "say: refused (the lamp is paused)"
        );
        assert_eq!((voice.asked.get(), voice.now.get()), (1, 1_000));
        assert!(voice.lines.borrow().is_empty());
    }

    /// Two pieces of news held while the lamp is muted are told in order,
    /// each once, as the skill's runs queue one behind the other.
    #[test]
    fn two_held_news_items_are_told_in_order() {
        let voice = HeldVoice::new(1_000 + 5 * NEWS_HELD_RETRY_MS);
        assert_eq!(voice.news(62, "the lamp is muted"), "say: spoken");
        assert_eq!(voice.news(63, "the lamp is muted"), "say: spoken");
        assert_eq!(*voice.told.borrow(), [62, 63]);
        assert_eq!(
            voice.lines.borrow().len(),
            2,
            "62 held and told; 63 told at once"
        );
    }

    /// News the lamp stays muted for past [`NEWS_HELD_MOST_MS`] is dropped,
    /// never told, and one line says so, as does its run's Done line.
    #[test]
    fn news_held_past_its_bound_is_dropped_with_its_line() {
        let voice = HeldVoice::new(u64::MAX);
        let outcome = voice.news(62, "the lamp is muted");
        assert_eq!(voice.now.get(), 1_000 + NEWS_HELD_MOST_MS);
        assert_eq!(
            u64::from(voice.asked.get()),
            NEWS_HELD_MOST_MS / NEWS_HELD_RETRY_MS + 1
        );
        assert!(voice.told.borrow().is_empty());
        assert_eq!(
            outcome,
            "say: refused (the lamp is muted); dropped: held 300 s (151 asks) for the lamp to be free, past its 300 s bound"
        );
        assert_eq!(
            voice.lines.borrow().last().map(String::as_str),
            Some(
                "news dropped: held 300 s (151 asks) for the lamp to be free, past its 300 s bound (task 62)"
            )
        );
        assert_eq!(voice.lines.borrow().len(), 2);
    }

    /// With the lamp private, news refused is not held: asked once, its
    /// outcome as before, no line; it waits for the next reply. Private
    /// while held, it is let go to that, with its line.
    #[test]
    fn news_refused_with_privacy_on_waits_for_the_next_reply_as_before() {
        let mut asked = 0;
        let outcome = say_held(
            Some(62),
            || {
                asked += 1;
                "say: refused (the lamp is muted)".to_owned()
            },
            || Some("the privacy switch is closed"),
            || 0,
            |_| panic!("held"),
            |line| panic!("a line: {line}"),
        );
        assert_eq!(
            (outcome.as_str(), asked),
            ("say: refused (the lamp is muted)", 1)
        );
        let looks = std::cell::Cell::new(0);
        let mut lines = Vec::new();
        let outcome = say_held(
            Some(62),
            || "say: refused (the lamp is muted)".to_owned(),
            || {
                looks.set(looks.get() + 1);
                (looks.get() > 1).then_some("the privacy switch is closed")
            },
            || 0,
            |_| {},
            |line| lines.push(line),
        );
        assert_eq!(outcome, "say: refused (the lamp is muted)");
        assert_eq!(lines.len(), 2);
        assert!(
            lines[1].starts_with(
                "news let go after 0 s held (task 62, 1 asks): the privacy switch is closed"
            ),
            "{lines:?}"
        );
    }

    /// Who was here's spells read `room/presence` held 20 s
    /// (`pai_msgs::HeldPresence`): a 6 s turn away, the room seen empty for
    /// 2 s of it, ends no spell, so the record says one visit, not two; gone
    /// for 20 s ends it, back at the last evidence (#11135's review).
    #[test]
    fn a_turn_away_ends_no_spell_of_who_was_here() {
        const S: u64 = 1_000_000;
        let mut engine = Engine::new(Vec::new(), true);
        let say = |engine: &mut Engine, second: u64, someone: bool, nobody_s: u64| {
            let message = format!(
                r#"{{"someone":{someone},"someone_now":{someone},"nobody_s":{nobody_s},"by":"face"}}"#
            );
            let message = if someone {
                message
            } else {
                message.replace(r#","by":"face""#, "")
            };
            engine.observe("room/presence", second * S, message.as_bytes(), None);
        };
        let spells = |engine: &Engine, now_us: u64| {
            let words = visits::Words::built_in();
            engine
                .visits
                .told(now_us, 3_600 * S, visits::ago(now_us, &words), &words)
                .lines()
                .filter(|line| line.starts_with("- someone"))
                .count()
        };
        // At the desk, said each second; turned away from 10 s, the room
        // seen empty at 15 and 16 s; back at 17 s.
        for second in 0..=14 {
            say(&mut engine, second, true, 0);
        }
        say(&mut engine, 15, false, 5);
        say(&mut engine, 16, false, 6);
        for second in 17..=20 {
            say(&mut engine, second, true, 0);
        }
        assert_eq!(spells(&engine, 20 * S), 1);
        // Gone for good from 21 s: nobody for 20 s at 40 s ends the one
        // spell, and the next arrival is a second.
        for second in 21..=40 {
            say(&mut engine, second, false, second - 20);
        }
        say(&mut engine, 41, true, 0);
        assert_eq!(spells(&engine, 41 * S), 2);
    }
}
