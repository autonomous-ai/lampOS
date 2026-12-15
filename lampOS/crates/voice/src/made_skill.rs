//! A skill made by voice (#1685, "An owner makes their own skill"), off
//! unless `LAMP_MAKE_SKILL=on`: "Lamp, make me a skill that dims the light
//! at 10 pm". The model calls [`MAKE`] with the person's request, and the
//! lamp's own model writes it ([`crate::make_skill_local`]): the [`brief`],
//! fixed words that carry the skill format and what a made skill may use,
//! then the request and nothing else of the conversation. A computer's
//! agent never makes one (the first builder, 3 Nov, on the Queue).
//!
//! When the model's answer comes back, its two files are taken from it ([`files`]), held to
//! what a made skill may use ([`capped`]), marked `made: here` and by its
//! [`Maker`] (`made_by: voice` or `made_by: app`), and checked
//! and packed by `lamp-skills pack` (#1698), the checker an install uses.
//! The package is kept in the voice's own folder ([`DIRECTORY`], 0700, at
//! most [`KEPT_MOST`]), with its SHA-256 and what it asks to use. Once
//! kept, it goes on at once, with no spoken yes (the owner, 10 Nov: a made
//! skill goes on with no spoken yes; the app's MAKE IT and the voice ask
//! are the ask, #5977): [`put_on`] marks it to go on ([`goes_on`]) and asks
//! `lamp-skills`' manage helper for that hash alone, which installs only
//! those bytes, held again to the cap, and only for a hash marked so
//! within [`GOES_ON_WITHIN`]. The lamp then says [`on_line`], or
//! [`not_on_line`] with why it isn't on.
//!
//! With [`SCRIPTS_ENVIRONMENT`] on (#6307, off unless set), the model may
//! also write the skill's `scripts/`, run by one `task` step and granted
//! only its `grants`: held to their bounds, packed with the two files,
//! said back with what the code may use, and put on only on the person's
//! yes to that package's SHA-256 ([`put_on_agreed`]), never at once.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime},
};

/// Where the coordinator reads the switch. `on` only.
pub const ENVIRONMENT: &str = "LAMP_MAKE_SKILL";
/// The function the model calls for a skill to be made.
pub const MAKE: &str = "make_skill";
/// The most of the person's request carried in the brief, in characters
/// (#7245, the owner, 19 Nov): counted as letters, so a Vietnamese request
/// is as long as an English one. 180 bytes at first (to fit the tasks
/// part's 1,000-byte task with the brief, no longer handed there since 3
/// Nov), 480 bytes since the owner found 180 too short in the app (6 Nov),
/// 2,000 bytes since a Vietnamese request, 2 or 3 bytes a letter, was still
/// cut at 160 to 240 letters (18 Nov), 2,000 characters from 19 Nov, and
/// 7,500 since 25 Nov (#8630, the owner: no visible limit for the person;
/// the lamp keeps one large safety bound no one meets in normal use). Why
/// 7,500: the one wire the request must fit is the agent's make rules
/// (`lamp_tasks::skill_make::MOST_RULES_BYTES`, 48 KiB, 49,152 bytes),
/// which carry the longest system prompt (15,708 bytes with every switch
/// that adds to it on, five linked accounts and today's date; 15,270 with
/// none), a repair's own words (1,488 bytes), three newlines and the
/// request at four bytes a letter at most ([`MOST_REQUEST_BYTES`],
/// 30,000): 15,708 + 1,488 + 3 + 30,000 = 47,199, 1,953 bytes short of the
/// rules, room for the system prompt to grow, 500 of it pinned
/// (`make_skill_local::tests::the_longest_repair_and_system_prompt_fit_the_agents_make_rules`
/// holds it). The app's MAKE IT (`crate::app_make`, held to it by
/// lamp-cloud's own `make_skill::MOST_WORDS_CHARS`, equal by its test,
/// which `system.info` tells the app, so the app follows it with no cap of
/// its own) and the voice's own make share it: a spoken request is far
/// shorter.
pub const MOST_REQUEST_CHARS: usize = 7_500;
/// [`MOST_REQUEST_CHARS`] in bytes at most, four a letter, which UTF-8
/// never passes (a Vietnamese letter is three at most): what sizes
/// [`MOST_BRIEF_BYTES`] and so the agent's make rules, no check of its own.
/// Every other wire of the request is far larger: the app-make socket's
/// line is 64 KiB, lamp-cloud's MQTT packet over 1 MiB, and the make
/// model's context 128k tokens, a make's session rotated fresh at 60 % of
/// it (`lamp_tasks::one_session::MAKE_FRESH_TOKENS`).
pub const MOST_REQUEST_BYTES: usize = 4 * MOST_REQUEST_CHARS;
/// What the person is told of a request past [`MOST_REQUEST_CHARS`]:
/// plainly, with no number (#8630: the person meets no visible limit), and
/// never in silence. The model is told to say it in the conversation's
/// language, as the make's other refusals are (`make_skill_local::make`'s
/// "Tell them that in a few words.").
pub const REQUEST_TOO_LONG: &str =
    "That is too long for me to make as one skill: please say it more shortly.";
/// At most this many made skills are kept; the oldest not on is let go,
/// and one on never is.
pub const KEPT_MOST: usize = 5;
/// Where the product keeps them: the voice's own, 0700.
pub const DIRECTORY: &str = "/var/lib/lampOS/voice/made-skills";
/// The program that checks and packs them: `lamp-skills`, as the product
/// installs it.
pub const PROGRAM: &str = "/opt/lampOS/skills/current/lamp-skills";
/// The topics a made skill's first triggers read: whether the voice is
/// talking, whether someone is at the lamp, whether a face is in view and
/// someone stood up from the desk (`lamp_skills::PRESENCE_TOPICS`,
/// presence alone: its trigger reads no field of the faces, so never who),
/// and the local clock (`lamp_skills::LOCAL_CLOCK_TOPIC`, which lamp-skills
/// makes itself). No longer a cap (#6066): a made skill may read any topic
/// lamp-skills takes, and [`plainly`] says the triggers it knows
/// (`SAYABLE_TOPICS`).
pub const TOPICS: [&str; 5] = [
    lamp_msgs::VoiceState::TOPIC,
    lamp_msgs::RoomPresence::TOPIC,
    FACES_TOPIC,
    STOOD_UP_TOPIC,
    CLOCK_TOPIC,
];
/// The faces in view, `humans/faces/tracked`.
const FACES_TOPIC: &str = lamp_msgs::Faces::TOPIC;
/// The eyes' word that the person at the desk stood up to leave.
const STOOD_UP_TOPIC: &str = lamp_msgs::StoodUp::TOPIC;
/// lamp-skills' own local clock, `lamp_skills::LOCAL_CLOCK_TOPIC` written
/// out: this crate can't name it, lamp-skills depends on this one. Held
/// equal to it by lamp-skills' own test (`tests/it/made.rs`).
pub const CLOCK_TOPIC: &str = "clock/local";
/// How long after a kept skill is marked to go on ([`goes_on`]) the manage
/// helper still puts it on, by its own clock: the voice asks the helper
/// right after marking it, so a kept SHA-256 is never put on later by any
/// path. No person's yes is waited for (the owner, 10 Nov).
pub const GOES_ON_WITHIN: Duration = Duration::from_secs(30);
/// The manage helper's socket, `lamp_skills::package::MANAGE_SOCKET`
/// (lamp-skills' tests hold the two the same): root's, which puts a made
/// skill on by its SHA-256 alone.
pub const MANAGE_SOCKET: &str = "/run/lampos-skills-manage/manage.sock";
/// The longest the helper is waited for: its own 4 s for the skills
/// folder, and the install, while the person waits for the answer.
pub(crate) const PUT_ON_WAIT: Duration = Duration::from_secs(8);
/// Why a kept skill isn't on when the manage helper isn't there to ask
/// ([`put_on_within`]): never asked, so it never puts it on.
pub const NOT_REACHED: &str = "the lamp's skills couldn't be reached";
/// Why a kept skill isn't on when the manage helper was asked and gave no
/// answer within [`PUT_ON_WAIT`] ([`put_on_within`]): it may still put it
/// on, until its mark lapses and its lock wait ends
/// (`crate::upload_skill::taken` holds the name that long).
pub const NOT_SAID_IN_TIME: &str = "the lamp didn't say in time whether it is on";
/// The longest `lamp-skills pack` may take.
const PACK_WITHIN: Duration = Duration::from_secs(20);
/// The most of either file taken from an answer.
const MOST_FILE_BYTES: usize = 8 * 1024;
/// The most of a description said: what it does, how often it starts on its
/// own (#6066), and what was left out. 640, and since #7245 a say's own
/// words on top ([`MOST_SAY_TEXT_CHARS`]), so one said whole is never cut.
const MOST_DESCRIPTION_CHARS: usize = 640 + MOST_SAY_TEXT_CHARS;
const _: () = assert!(
    MOST_SAY_PLAIN_CHARS + MOST_MANNERS_CHARS + MOST_CANNOT_CHARS + 40 <= MOST_DESCRIPTION_CHARS
);
/// How an answer begins that makes nothing: what was asked is more than a
/// made skill can sense or do.
pub const CANNOT: &str = "cannot:";
/// The most of what the model left out, said with what it does.
const MOST_CANNOT_CHARS: usize = 120;
/// The most of the model's `cannot:` reason, said to the person as it is:
/// room for one short sentence and what to ask instead (#5977: on
/// lamp-74ff, 10 Nov, a reason cut at 120 characters ended "beyond s…" and
/// never said what to ask; the owner: "phải nói rõ tại sao không được").
const MOST_CANNOT_REASON_CHARS: usize = 240;
/// How a line outside the blocks begins that names what was asked and
/// isn't in the skill ("left out: dimming slowly; it dims in one step"):
/// said after what it does, so the person hears what was left out too.
pub const LEFT_OUT: &str = "left out:";
/// The file that keeps what was made, in [`DIRECTORY`].
pub const INDEX: &str = "made.json";

/// The brief's first words: a task that begins with them is a skill to make.
pub const BRIEF_HEAD: &str = "Write one lamp skill (lampOS lamp-skills)";
/// What comes before the person's request in the brief.
const REQUEST_MARK: &str = "Request: ";

/// The switch for a made skill that reads a linked service to its owner
/// alone (#5288, the first builder's ruling there, 4 Nov 20:5x): here, in
/// `lamp-skills`, its manage helper and `lamp-services`. `on` only; off,
/// the making model is told a skill can't use a service at all
/// (`make_skill_local`'s system prompt) and the cap refuses one.
pub const READS_ENVIRONMENT: &str = "LAMP_SKILL_READS";

/// Whether a made skill may read a linked service in this process.
pub fn reads_on() -> bool {
    std::env::var(READS_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// The switch for a made skill that sends or writes on its own (#6066, the
/// owner's lift of rule (b), 10 Nov): here, in `lamp-skills`, its manage
/// helper and `lamp-services`. `on` only; off, the making model is told a
/// skill can't send or write, and the cap says so ([`SENDS_ON_ITS_OWN`]).
pub const WRITES_ENVIRONMENT: &str = lamp_services::skill_writes::ENVIRONMENT;

#[cfg(test)]
thread_local! {
    /// [`WRITES_ENVIRONMENT`] as a test of this thread sets it.
    static WRITES_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether a made skill may send or write in this process.
pub fn writes_on() -> bool {
    #[cfg(test)]
    if let Some(on) = WRITES_HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(WRITES_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// [`writes_on`] for this test's thread alone.
#[cfg(test)]
pub(crate) fn set_writes_here(on: Option<bool>) {
    WRITES_HERE.with(|here| here.set(on));
}

/// The switch that loosens a skill made here (the owner's ask on the Queue,
/// #6059, 11 Nov: a made skill is the person's own): here and in
/// `lamp-skills`' manage helper (which holds it again to [`capped`]). `on`
/// only; off unless set, on in the product units. On, for a skill made here alone
/// (never one added from a file, from the Store or installed):
///
/// - a `[[do]]` step, or a key of a step, `lamp-skills pack` refuses is left
///   out, not refused, and told ([`loosened`]); never a trigger's key;
/// - no `most_a_day` or shared `[budget]` is added unless the request asks
///   for limits ([`limits_asked`]), its `[rest]` stays, and `[quiet]` only
///   for a skill that says something or hums ([`mannered_with`]);
/// - a say's cooldown is at least [`LEAST_LOOSE_SAY_COOLDOWN_SECS`], not an
///   hour;
/// - a skill that neither speaks nor hums has a cooldown of at least a
///   minute, never raised to an hour ([`LEAST_LOOSE_COOLDOWN_SECS`]), and a
///   repeat the request asks for ("every five minutes while ...",
///   [`repeat_asked`]) runs while its trigger holds: no `rearm`, its
///   cooldown the asked interval ([`say_paced_with`]);
/// - a step [`plainly`] can't say is said in general words, never a send,
///   the camera or the microphone ([`named_exactly`]).
///
/// A write's read-back and yes, the sends' bounds (`lamp-services`'
/// `skill_writes::PER_SKILL`, `PER_SKILL_HOUR` and `ALL_SKILLS`), privacy
/// refusals and the code grants stay as they are.
pub const LOOSE_ENVIRONMENT: &str = "LAMP_MADE_SKILL_LOOSE";

thread_local! {
    /// [`LOOSE_ENVIRONMENT`] as a test of this thread sets it.
    static LOOSE_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether a made skill's checks are loosened in this process.
pub fn loose_on() -> bool {
    if let Some(on) = LOOSE_HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(LOOSE_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// [`loose_on`] for the calling thread alone, for tests (this crate's and
/// `lamp-skills`' own against the real check); `None` reads the
/// environment again. The product never calls it.
#[doc(hidden)]
pub fn set_loose_here(on: Option<bool>) {
    LOOSE_HERE.with(|here| here.set(on));
}

thread_local! {
    /// [`remind_told`] as a test of this thread sets it.
    static REMIND_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether the brief tells the repeating reminder step (#7245): with the
/// agent's guide on (`make_skill_agent::guide_on`), the make the guide and
/// its examples teach it to.
pub fn remind_told() -> bool {
    REMIND_HERE
        .with(std::cell::Cell::get)
        .unwrap_or_else(crate::make_skill_agent::guide_on)
}

/// [`remind_told`] for the calling thread alone, for tests.
pub fn set_remind_here(on: Option<bool>) {
    REMIND_HERE.with(|here| here.set(on));
}

/// The least cooldown of a made skill that speaks with [`LOOSE_ENVIRONMENT`]
/// on: a minute, as often as the person asked, never every moment.
pub const LEAST_LOOSE_SAY_COOLDOWN_SECS: u64 = 60;

/// The least cooldown of a made skill that neither speaks nor hums with
/// [`LOOSE_ENVIRONMENT`] on, and of a repeat it asked for: a minute, as a
/// getting up's ([`LEAST_STOOD_UP_COOLDOWN_SECS`]); never the hour the
/// making model copies from its example ([`say_paced_with`]).
pub const LEAST_LOOSE_COOLDOWN_SECS: u64 = LEAST_STOOD_UP_COOLDOWN_SECS;

/// The least cooldown of a made skill that speaks, as [`loose_on`] has it.
fn least_say_cooldown_secs() -> u64 {
    if loose_on() {
        LEAST_LOOSE_SAY_COOLDOWN_SECS
    } else {
        LEAST_SAY_COOLDOWN_SECS
    }
}

/// The switch for a made skill that starts on a request said to the lamp
/// (#6526, the first builder's design): `on` only, off unless set, on in
/// the product. Off, the making model is never told of a said start, any
/// `[said]` in its answer is refused as any part a made skill can't have,
/// and a trigger on what the microphone hears stays what the lamp can't do
/// yet ([`topic_cant_yet`]), exactly as before. On, "when I tell you I'm
/// busy, turn red" is made as a function the voice's model picks through
/// `use_skill`, by a `when` line in the person's words ([`Said`]), on a
/// request it already hears after the name, as it picks the product
/// skills: no trigger on what the room says, no new listening, no phrase
/// matched and no words kept. A trigger on `voice/heard` or `name/heard`
/// is refused as before, switch on or off. Read by the two routes, the
/// app's make and the manage helper ([`put_on_cap`]): set it alike in
/// `lamp-voice` and `lamp-skills-manage@`, as the product does.
pub const SAID_ENVIRONMENT: &str = "LAMP_MADE_SKILL_SAID";

thread_local! {
    /// [`SAID_ENVIRONMENT`] as a test of this thread sets it.
    static SAID_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether a made skill may start on a request said to the lamp in this
/// process.
pub fn said_on() -> bool {
    if let Some(on) = SAID_HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(SAID_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// [`said_on`] for the calling thread alone, for tests (this crate's and
/// `lamp-skills`' own against the real check); `None` reads the
/// environment again. The product never calls it.
#[doc(hidden)]
pub fn set_said_here(on: Option<bool>) {
    SAID_HERE.with(|here| here.set(on));
}

/// The switch for a made skill started by its own words (the owner, 16
/// Nov: "Every task must be doable; no 'couldn't' here"): `on` only, off
/// unless set, on in the product. On, a request that names words to
/// start it ("when I say send my test note, email me ...") is made with
/// `asks = [...]`, those words, beside any step a made skill may have (a
/// fixed write, a `do.task` for the lamp's agent, its code, the light...);
/// [`held`] takes them ([`made_asks`]), the say-back names them, and
/// lamp-skills loads such a skill with no trigger and no tool and lists its
/// asks in its tools file, so the voice's heard-words path
/// (`LAMP_SKILL_NAMED`, `crate::skill_named`) runs it by them through the
/// run-now path (`crate::made_run`), every bound of its steps held. A bare
/// `SKILL.md` uploaded from the app has its trigger phrases as its tool's
/// `asks` too (`crate::upload_agent::files`). Off, a made skill never gives
/// `asks` (tidied out or refused [`MADE_ASKS`]) and everything is as
/// before. Read by both routes, the app's make, the manage helper,
/// lamp-skills, lamp-cloud and lamp-control (each loads such a skill):
/// set it alike in `lamp-voice`, `lamp-skills`, `lamp-skills-manage@`,
/// `lamp-cloud` and `lamp-control`, as the product does.
pub const ASKS_ENVIRONMENT: &str = "LAMP_MADE_SKILL_ASKS";

thread_local! {
    /// [`ASKS_ENVIRONMENT`] as a test of this thread sets it.
    static ASKS_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether a made skill may be started by its own words in this process.
pub fn asks_on() -> bool {
    if let Some(on) = ASKS_HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(ASKS_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// [`asks_on`] for the calling thread alone, for tests (this crate's and
/// `lamp-skills`' own against the real check); `None` reads the
/// environment again. The product never calls it.
#[doc(hidden)]
pub fn set_asks_here(on: Option<bool>) {
    ASKS_HERE.with(|here| here.set(on));
}

/// The switch for a made skill turned off and back on by voice (#7445: on
/// lamp-9adf "turn off the coffee time skill" was asked "Remove coffee
/// time?", since `make_skill` had only a remove for it): `on` only, off
/// unless set, on in the product's `lamp-voice.service`. On, `make_skill` takes `turn_off` or
/// `turn_on`, the name as heard, given alone, and its description tells a
/// turn-off, a pause or a stop from a remove, so the model never reaches
/// for the remove to turn one off (`crate::made_turn`): the owner's alone,
/// set as the app's switch sets it, through the manage helper's own
/// `{"off": NAME}` and `{"on": NAME}`. Off, the function's description and
/// parameters, and every answer, are byte for byte as before. Read by the
/// voice alone: set it in `lamp-voice`.
pub const OFF_SAID_ENVIRONMENT: &str = "LAMP_MADE_SKILL_OFF_SAID";

thread_local! {
    /// [`OFF_SAID_ENVIRONMENT`] as a test of this thread sets it.
    static OFF_SAID_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether a made skill may be turned off and on by voice in this process.
pub fn off_said_on() -> bool {
    if let Some(on) = OFF_SAID_HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(OFF_SAID_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// [`off_said_on`] for the calling thread alone, for tests; `None` reads
/// the environment again. The product never calls it.
#[doc(hidden)]
pub fn set_off_said_here(on: Option<bool>) {
    OFF_SAID_HERE.with(|here| here.set(on));
}

/// The removed switch for a made skill that has nothing to do with what was
/// asked (#7621: "every day at four fifteen in the morning, look up the
/// title of the example dot com web page and tell me what it says" was made
/// as `moon-time`, a say on "moon time", from an old ask the voice model
/// wrote into `make_skill`'s `request`, and as `morning-skip`, a dance at
/// 04:15). Always on since 11 Dec 2026 (the owner: features ship on): with
/// the lamp in English, a voice make whose made skill shares no content
/// word with the person's own line and the request ([`unrelated_words`], a
/// fast pass of no cost) is judged in one short call ([`Judge`],
/// [`judge_ask`]); a clear no refuses it, before anything is kept, and the
/// person is asked again ([`UNRELATED`]). Yes or an unclear answer keeps
/// it; a timeout or an error does as [`on_judge_lost`] says: kept when it
/// runs only when asked and never moves the body, asked again otherwise.
/// Kept only as the name `process`'s pass list still gives the workers;
/// nothing reads it.
pub const UNRELATED_ENVIRONMENT: &str = "LAMP_MADE_UNRELATED_REFUSED";

/// Once the removed switch for the calling thread alone; the check is
/// always on now and this does nothing. Kept for `second_provider/worker/made_line.rs`'s
/// tests, which still call it.
#[doc(hidden)]
pub fn set_unrelated_here(_on: Option<bool>) {}

thread_local! {
    /// The lamp's language as a test of this thread sets it: `Some(true)`
    /// for English.
    static ENGLISH_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// [`unrelated_held`]'s language for the calling thread alone, for tests;
/// `None` reads the lamp's own again. The product never calls it.
#[doc(hidden)]
pub fn set_english_here(english: Option<bool>) {
    ENGLISH_HERE.with(|here| here.set(english));
}

/// Whether a say step's words begin, in any case, with the make's own
/// marker: [`crate::make_no_cannot::NEEDS_NET`] or [`CANNOT`], the model's
/// line for what no step does, written as words to say (lamp-9adf, 18
/// Nov: "internet: current price of Zorbo coin"). Never kept ([`held`]).
fn says_a_marker(table: &toml::Table) -> bool {
    table
        .get("do")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|step| step.get("say")?.get("text")?.as_str())
        .any(|text| {
            [crate::make_no_cannot::NEEDS_NET, CANNOT]
                .iter()
                .any(|marker| after_word(text.trim_start(), marker).is_some())
        })
}

/// Who made a skill (#6811; always since #8157, the engine that really
/// wrote it): written by the lamp alone as `made_with: <key>` on its card,
/// after `made_by`, and as `"made_with"` in its [`INDEX`] entry. A line the model wrote is dropped,
/// as a `made_by` one is.
pub const MADE_WITH: &str = "made_with";

/// The engine that wrote a made skill ([`MADE_WITH`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MadeWith {
    /// The lamp's own model, DeepSeek (`crate::make_skill_local`).
    #[default]
    DeepSeek,
    /// The lamp's agent, Hermes (`crate::make_skill_agent`).
    Hermes,
    /// The lamp's agent, OpenClaw, on the one run path.
    OpenClaw,
    /// The lamp's agent, Codex, on its direct path (#9646).
    Codex,
    /// The lamp's agent, Claude Code, on its direct path (#9647).
    ClaudeCode,
}

impl MadeWith {
    /// The engine `crate::make_skill_agent` names (`Hermes`, `OpenClaw`,
    /// `Codex`, `Claude Code`): any other is the lamp's own model's.
    pub fn of_engine(engine: &str) -> Self {
        match engine.to_ascii_lowercase().as_str() {
            "hermes" => Self::Hermes,
            "openclaw" => Self::OpenClaw,
            "codex" => Self::Codex,
            "claude code" | "claude" => Self::ClaudeCode,
            _ => Self::DeepSeek,
        }
    }

    /// As the card and the index say it.
    pub fn key(self) -> &'static str {
        match self {
            Self::DeepSeek => "deepseek",
            Self::Hermes => "hermes",
            Self::OpenClaw => "openclaw",
            Self::Codex => "codex",
            Self::ClaudeCode => "claude",
        }
    }
}

/// Whether a make is held to what was heard (#7621): with the lamp's
/// language English ([`crate::language::at_start`]), the only one whose
/// words [`content_words`] reads. In another language the check is skipped,
/// journaled with no one's words, and nothing is refused.
fn unrelated_held() -> bool {
    let english = ENGLISH_HERE
        .with(std::cell::Cell::get)
        .unwrap_or_else(|| crate::language::at_start().is_none());
    if !english {
        eprintln!(
            "lamp-voice: a made skill's words were not held to the heard line: the lamp's \
             language is not English"
        );
    }
    english
}

/// Why a made skill is refused when the judge says it isn't what was asked
/// ([`Judge`]): nothing is kept or put on, nothing repaired or handed to
/// the agent, and the person is asked again in these words alone, never
/// told what was nearly made: no skill's name, none of its words.
pub const UNRELATED: &str = "I didn't catch which skill to make. Could you say it again?";

/// The fewest distinct content words the person's line and the request
/// have for [`unrelated_words`] to hold a made skill to them: fewer ("make
/// that one") say too little to tell.
pub const FEWEST_ASKED_WORDS: usize = 3;

/// Small words that say nothing of what a skill is about, beside any word
/// of fewer than three letters and any digit (#7621); and words of when it
/// runs, never what it does: on c0a4 a heard "every day at four fifteen
/// ..." ask was made as `morning-skip`, a dance at 04:15, the time kept and
/// the doing swapped.
// And verbs any ask may hold of any skill (the second adversarial read's
// P2: a moon say "Look up at the moon" kept for a web-title ask by "look").
const UNRELATED_STOP: [&str; 91] = [
    "look",
    "find",
    "get",
    "give",
    "let",
    "show",
    "see",
    "keep",
    "want",
    "need",
    "can",
    "the",
    "and",
    "you",
    "your",
    "say",
    "tell",
    "make",
    "skill",
    "lamp",
    "when",
    "every",
    "what",
    "that",
    "this",
    "with",
    "for",
    "its",
    "are",
    "was",
    "has",
    "have",
    "from",
    "then",
    "please",
    "can",
    "will",
    "want",
    "just",
    "also",
    "but",
    "they",
    "them",
    "there",
    "about",
    "how",
    "who",
    "day",
    "daily",
    "morning",
    "evening",
    "night",
    "afternoon",
    "today",
    "tomorrow",
    "hour",
    "minute",
    "second",
    "week",
    "weekday",
    "weekend",
    "clock",
    "time",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
    "thirty",
    "forty",
    "fifty",
    "hundred",
    "am",
    "pm",
    "noon",
    "midnight",
];

/// The content words of `text` (#7621): lowercase alphabetic words of at
/// least three letters, not in [`UNRELATED_STOP`], each without a trailing
/// `s`.
pub fn content_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphabetic())
        .map(str::to_lowercase)
        .filter(|word| word.chars().count() >= 3)
        .filter(|word| !UNRELATED_STOP.contains(&word.as_str()))
        .map(|word| match word.strip_suffix('s') {
            Some(stem) if stem.chars().count() >= 3 && !stem.ends_with('s') => stem.to_owned(),
            _ => word,
        })
        .filter(|word| !UNRELATED_STOP.contains(&word.as_str()))
        .collect()
}

/// The fewest letters two words share at their start to be one word
/// ([`same_word`]).
const SAME_START_CHARS: usize = 4;

/// The fewest letters of the shorter word for a shared start to make two
/// words one ([`same_word`]): "good" is never "goodnight".
const SAME_SHORTER_CHARS: usize = 5;

/// Whether two content words are one word, as said and paraphrased: the
/// same, or, the shorter of at least [`SAME_SHORTER_CHARS`] letters,
/// sharing their first letters, at least [`SAME_START_CHARS`] and all of
/// the shorter but its last ("stretch" and "stretching", "dance" and
/// "dancing").
fn same_word(one: &str, other: &str) -> bool {
    if one == other {
        return true;
    }
    let shared = one
        .chars()
        .zip(other.chars())
        .take_while(|(one, other)| one == other)
        .count();
    let shorter = one.chars().count().min(other.chars().count());
    shorter >= SAME_SHORTER_CHARS && shared >= SAME_START_CHARS && shared + 1 >= shorter
}

/// Whether `one` and `other` share no content word ([`content_words`],
/// [`same_word`]).
fn share_none(one: &[String], other: &[String]) -> bool {
    !one.iter()
        .any(|word| other.iter().any(|their| same_word(word, their)))
}

/// Every string of `value`, its keys left out.
fn toml_strings(value: &toml::Value, out: &mut String) {
    match value {
        toml::Value::String(text) => {
            out.push_str(text);
            out.push(' ');
        }
        toml::Value::Array(values) => values.iter().for_each(|value| toml_strings(value, out)),
        toml::Value::Table(table) => table.values().for_each(|value| toml_strings(value, out)),
        _ => {}
    }
}

/// What a made skill does, in words: its `asks`, and each `[[do]]` step's
/// strings (its say text, its gesture, its task's words), never the step's
/// kind (`light`, `task`), its guards, its trigger, its times or its
/// permissions.
fn doing_words(table: &toml::Table, out: &mut String) {
    if let Some(asks) = table.get("asks") {
        toml_strings(asks, out);
    }
    let steps = table.get("do").and_then(toml::Value::as_array);
    for step in steps
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_table)
    {
        for (kind, value) in step {
            if GUARD_KEYS.contains(&kind.as_str()) {
                continue;
            }
            toml_strings(value, out);
        }
    }
}

/// What a made skill does, in words, when none of its content words is
/// one of the person's own `line` or the `request` (#7621, with the lamp
/// in English): its name
/// ([`card_name`]) and [`doing_words`], for the judge. None when one is
/// shared (the fast pass: kept as it is, no call), when the line and the
/// request have fewer than [`FEWEST_ASKED_WORDS`] distinct content words,
/// or when its `skill.toml` doesn't read.
fn unrelated_words(files: &Files, line: &str, request: &str) -> Option<String> {
    if !unrelated_held() {
        return None;
    }
    // The person's own line alone when it holds enough: a `request` the
    // voice model filled from history (an earlier moon ask, #7621) would
    // otherwise share its words with the skill made of it and pass (the
    // second adversarial read's P1). The request only when no line is
    // known or the line says too little.
    let distinct = |text: &str| {
        let mut words = content_words(text);
        words.sort();
        words.dedup();
        words
    };
    let mut asked = distinct(line);
    if asked.len() < FEWEST_ASKED_WORDS {
        asked = distinct(&format!("{line} {request}"));
    }
    if asked.len() < FEWEST_ASKED_WORDS {
        return None;
    }
    let table = files.toml.parse::<toml::Table>().ok()?;
    let mut made = card_name(&files.card).unwrap_or_default();
    made.push_str(": ");
    doing_words(&table, &mut made);
    let mut words = content_words(&made);
    words.sort();
    words.dedup();
    if !share_none(&asked, &words) {
        return None;
    }
    eprintln!(
        "lamp-voice: a made skill's {} content words share none of the ask's {}: judged",
        words.len(),
        asked.len()
    );
    Some(made.trim().to_owned())
}

/// What the judge answered of a made skill with no word of the ask
/// ([`Judge`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Judged {
    /// It does what was asked: kept.
    Yes,
    /// It doesn't: refused, the person asked again ([`UNRELATED`]).
    No,
    /// Neither a yes nor a no: kept.
    Unclear,
    /// No answer within its bound: kept.
    Timeout,
    /// The call failed: kept.
    Failed,
}

impl Judged {
    /// The judge's `answer` read: a clear no or yes at its start, else
    /// [`Self::Unclear`].
    pub fn read(answer: &str) -> Self {
        let first = answer
            .trim_start()
            .split(|c: char| !c.is_alphabetic())
            .next()
            .unwrap_or_default()
            .to_lowercase();
        match first.as_str() {
            "no" => Self::No,
            "yes" => Self::Yes,
            _ => Self::Unclear,
        }
    }

    /// For the journal: `judge=no` and the like.
    pub fn journaled(self) -> &'static str {
        match self {
            Self::Yes => "yes",
            Self::No => "no",
            Self::Unclear => "unclear",
            Self::Timeout => "timeout",
            Self::Failed => "error",
        }
    }
}

/// What a judge that gave no answer does to a made skill with no word of
/// the ask ([`Judged::Timeout`], [`Judged::Failed`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnJudgeLost {
    /// Kept, as if the judge said yes (fail open).
    Keep,
    /// Refused, the person asked again (fail safe).
    AskAgain,
}

/// What a judge's timeout or error does to a made skill (#7621, the first
/// builder's ruling, 18 Nov 05:34): kept when it runs only when the person
/// asks for it and never moves the body (wrong, it does nothing until
/// asked, and its say-back is heard); asked again when it runs on its own
/// (a trigger or a time) or moves the body (wrong, it is the 04:15 dance:
/// unasked, at night, with nobody to stop it).
pub fn on_judge_lost(toml: &str) -> OnJudgeLost {
    let Ok(table) = toml.parse::<toml::Table>() else {
        return OnJudgeLost::AskAgain;
    };
    let on_its_own = ["trigger", "triggers", "schedule", "at", "every"]
        .iter()
        .any(|key| table.contains_key(*key));
    let body_granted = table
        .get("permissions")
        .and_then(|permissions| permissions.get("body"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(false);
    let body_step = table
        .get("do")
        .and_then(toml::Value::as_array)
        .is_some_and(|steps| {
            steps.iter().any(|step| {
                ["body", "gesture", "move"]
                    .iter()
                    .any(|key| step.get(*key).is_some())
            })
        });
    if on_its_own || body_granted || body_step {
        OnJudgeLost::AskAgain
    } else {
        OnJudgeLost::Keep
    }
}

impl Judged {
    /// Whether this answer refuses the skill, a lost judge's as `lost`
    /// says: a clear no always; an unclear answer never.
    pub fn refuses(self, lost: OnJudgeLost) -> bool {
        match self {
            Self::No => true,
            Self::Timeout | Self::Failed => lost == OnJudgeLost::AskAgain,
            Self::Yes | Self::Unclear => false,
        }
    }
}

/// The judge's question of a made skill with no word of the ask
/// ([`unrelated_words`]): the person's own `line`, and what was `made`.
pub fn judge_ask(line: &str, made: &str) -> String {
    format!("Asked: {line}. Made: {made}. Does the made skill do what was asked? Answer yes or no.")
}

/// The judge of a voice make (#7621): the person's own line for it, and
/// one short call that answers [`judge_ask`]'s question.
#[derive(Clone, Copy)]
pub struct Judge<'a> {
    /// The person's own line for the make, never another utterance's.
    pub line: &'a str,
    /// The call: the question in, its answer read.
    pub ask: &'a dyn Fn(&str) -> Judged,
}

impl std::fmt::Debug for Judge<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Judge")
    }
}

/// Whether a made skill is refused as unrelated to what was asked (#7621):
/// a clear no of `judge` for one with no word of the ask
/// ([`unrelated_words`]), or its timeout or error as [`on_judge_lost`]
/// says; none without a judge.
fn judged_unrelated(files: &Files, request: &Asked<'_>) -> bool {
    let Some(judge) = request.judge else {
        return false;
    };
    let Some(made) = unrelated_words(files, judge.line, request.request) else {
        return false;
    };
    let judged = (judge.ask)(&judge_ask(judge.line, &made));
    let refused = judged.refuses(on_judge_lost(&files.toml));
    eprintln!(
        "lamp-voice: a made skill with no word of the ask: judge={}{}",
        judged.journaled(),
        match refused {
            true => ": asked again, nothing kept or put on",
            false => ": kept",
        }
    );
    refused
}

/// The most phrases a made skill's `asks` lists ([`made_asks`]): fewer than
/// a Store skill's eight (`lamp_skills::MOST_ASKS`), each said back.
pub const MOST_MADE_ASKS: usize = 3;

/// The most characters of one of a made skill's ask phrases.
pub const MOST_MADE_ASK_CHARS: usize = 60;

/// The fewest and the most words of an ask phrase, as lamp-skills takes
/// any skill's (`lamp_skills::ASK_WORDS`).
const MADE_ASK_WORDS: std::ops::RangeInclusive<usize> = 2..=8;

/// How a made skill's refused `asks` begin in the journal and its repair
/// ([`made_asks`], #8451).
pub const ASKS_NOT_KEPT: &str = "its asks weren't kept";

/// What a made skill's `asks` are told after the line naming why they
/// weren't kept, for a repair (#8451): the form set apart, its example
/// never beside the skill's own asks.
pub const MADE_ASKS_FORM: &str = "The form, for example: asks = [\"send my test note\"], the \
     person's own words, 2 to 8 plain words each (letters, digits and apostrophes, one space \
     between, no punctuation), at most 3, each once, never a yes, a no, a question, a stop or \
     the lamp's own words for what it does itself.";

/// A made skill's `asks` (with [`ASKS_ENVIRONMENT`] on): the words that
/// start it, as lamp-skills takes any skill's (`lamp_skills::checked_asks`:
/// [`MADE_ASK_WORDS`] words of letters, digits and apostrophes, one space
/// between, never ordinary speech, `crate::skill_named::ask_refused`), at
/// most [`MOST_MADE_ASKS`] of at most [`MOST_MADE_ASK_CHARS`] each, once
/// each whatever their case. None when it gives no `asks`; why not, for
/// the journal and a repair: the asks as given, the one that failed and
/// the rule it broke, in plain words (#8451, [`ASKS_NOT_KEPT`]), the
/// repair then giving the form ([`MADE_ASKS_FORM`]). An ask needs
/// [`HEARD_OWN_WORDS`] of its own here: the make held each to the
/// person's line first ([`asks_heard`]), so a skill made with the
/// person's own one-word trigger is read and put on as it was kept.
pub fn made_asks(table: &toml::Table) -> Result<Vec<String>, Refused> {
    made_asks_of(table, MOST_MADE_ASKS, &|_| HEARD_OWN_WORDS)
}

/// The fewest words of its own past those said around an ask
/// (`crate::skill_named::own_words_in`) an ask the making model chose
/// needs, or one of a skill added from a file (#7233): so one ordinary
/// word with a "please" ("yes please", "play please") never starts one.
const OWN_WORDS: usize = 2;

/// The fewest an ask that starts the person's own phrase for the make,
/// right after their say or hear ([`asks_heard`]), needs (#8451, the first
/// builder's call (b) at 08:12: "whenever I say pebble hello" is kept as
/// "pebble hello", "hello" being said around an ask), as long as
/// `crate::skill_named::made_ask_refused` passes it: a skill's
/// ask is matched only as the whole phrase (`crate::skill_named`'s
/// `named_among`), so its one word alone never starts it.
const HEARD_OWN_WORDS: usize = 1;

/// A made skill's `asks` held at the make to `line`, the person's own line
/// for it (the voice's heard line, or the app's typed ask): each one
/// that starts the phrase they named right after a say or a hear
/// ([`crate::skill_named::said_whole`]: "pebble hello" in "whenever I say
/// pebble hello") needs [`HEARD_OWN_WORDS`] of its own, any other
/// [`OWN_WORDS`], a run of their line elsewhere ("jazz please" in "plays
/// jazz please when I get home") among them (#8451, Thirteen's P3 on
/// #8469). Its refusal names the ask and its rule, with a repair, as
/// [`made_asks`]'s. None to hold with the switch off, or no `asks`.
fn asks_heard(toml: &str, line: &str) -> Result<(), Refused> {
    if !asks_on() {
        return Ok(());
    }
    let Ok(table) = toml::from_str::<toml::Table>(toml) else {
        return Ok(());
    };
    let one_word = one_word_asks(line);
    made_asks_of(&table, MOST_MADE_ASKS, &|ask| {
        if one_word.iter().any(|kept| kept == ask) {
            return HEARD_OWN_WORDS;
        }
        let words = crate::known_faces::lower_words(ask);
        match crate::skill_named::said_whole(ask, line) {
            Some(whole) if whole.starts_with(&words) => HEARD_OWN_WORDS,
            _ => OWN_WORDS,
        }
    })
    .map(|_| ())
}

/// How the lamp's line begins when the person's own words for a skill's
/// start break a rule no writer can change ([`their_ask_refused`]).
pub const THEIR_ASK_HEAD: &str = "I can't start a skill with ‘";

/// Whether `why` is [`their_ask_refused`]'s line: said as it is, never
/// repaired nor handed to the lamp's agent to write again.
pub fn their_ask(why: &str) -> bool {
    why.starts_with(THEIR_ASK_HEAD)
}

/// Why the person's own words for a skill's start can't start one, in the
/// lamp's words, for each rule no writer can change (#8451, the first
/// builder's (a) at 08:12): one line a rule, never the form's example.
/// Only `crate::skill_named::ask_refused`'s, for the person's whole
/// phrase ([`their_ask_refused`]); a count or a length of words the writer
/// may still mend with more or fewer of the person's words, so it is
/// repaired as before (empty here).
fn their_rule(words: &[String]) -> &'static str {
    use crate::skill_named as named;
    let said = words.join(" ");
    if !MADE_ASK_WORDS.contains(&words.len()) || said.chars().count() > MOST_MADE_ASK_CHARS {
        return "";
    }
    match named::made_ask_refused(&said) {
        Some(named::REFUSED_STOP) => "that's how you stop me",
        Some(named::REFUSED_NO_OR_QUESTION) => "a no or a question is mine to answer",
        Some(named::REFUSED_LAMPS_OWN) => "those are my own words for something I do myself",
        Some(named::REFUSED_ONLY_AROUND) => {
            "those are only words like hello or please, said to me all the time"
        }
        Some(named::REFUSED_NOTHING_OWN) => {
            "it only names things of mine, like the light or the music"
        }
        Some(named::REFUSED_ANSWER) => "a yes or a no is mine to answer",
        Some(_) => "I can't listen for those words",
        None => "",
    }
}

/// Whether `whole`, the person's whole phrase for a skill's start
/// ([`crate::skill_named::said_whole`]), could be an ask:
/// [`MADE_ASK_WORDS`] words within [`MOST_MADE_ASK_CHARS`].
fn ask_shaped(whole: &[String]) -> bool {
    MADE_ASK_WORDS.contains(&whole.len()) && whole.join(" ").chars().count() <= MOST_MADE_ASK_CHARS
}

/// The lamp's line when one of a made skill's `asks` is itself refused by
/// a rule no writer can change ([`their_rule`]) and is the person's whole
/// phrase, the words they named after a say or a hear
/// ([`crate::skill_named::said_whole`]): "I can't start a skill with ‘stop
/// the music’, because that's how you stop me." (#8451, the first
/// builder's (a): said at once, plainly, with no repair spent on the
/// person's own words). Journaled with the asks and the rule as
/// [`made_asks`] names them. A refused ask that is only part of a longer
/// phrase they named ("hello there" from "whenever I say hello there
/// pebble") is the writer's mistake (the first builder's required change
/// on #8469): when their whole phrase breaks such a rule too, it is said
/// plainly; when it passes, the ask is refused as [`made_asks`] refuses
/// it, its repair naming their whole phrase ("use the words they said:
/// hello there pebble"). An ask that passes is kept here ("movie night"
/// from "whenever I say movie night dim the lights", Thirteen's and
/// Twelve's P1 on #8469), and one refused where no whole phrase of theirs
/// is found ("good morning" from "a skill that says good morning", their
/// P2) costs the ordinary repair. None with the switch off, no line, or
/// none.
fn their_ask_refused(toml: &str, line: &str) -> Option<Refused> {
    if !asks_on() || line.trim().is_empty() {
        return None;
    }
    let table = toml::from_str::<toml::Table>(toml).ok()?;
    let given = table.get("asks")?;
    let plain = |shown: &str, words: &[String], because: &str| {
        let said = words.join(" ");
        eprintln!(
            "lamp-voice: a made skill was not kept: {ASKS_NOT_KEPT}: asks = {}: {shown:?}: \
             the person's own words, {}: told at once, no repair",
            asks_given(given),
            crate::skill_named::made_ask_refused(&said).unwrap_or_default()
        );
        Refused::new(format!("{THEIR_ASK_HEAD}{said}’, because {because}."))
    };
    for ask in given.as_array()?.iter().filter_map(toml::Value::as_str) {
        if !crate::skill_named::said_in(ask, line) {
            continue;
        }
        let words = crate::known_faces::lower_words(ask);
        let because = their_rule(&words);
        // An ask that passes is kept, as any part of their phrase the
        // writer gave that passes; the rest of the make holds it
        // ([`capped`], [`asks_heard`]).
        if because.is_empty() {
            continue;
        }
        // No whole phrase of theirs found after a say or a hear: the
        // writer's pick, refused with the ordinary repair.
        let Some(whole) = crate::skill_named::said_whole(ask, line) else {
            continue;
        };
        // The ask is their whole phrase: said at once.
        if whole == words {
            return Some(plain(ask, words.as_slice(), because));
        }
        if !ask_shaped(&whole) {
            continue;
        }
        // Only part of it, refused: their whole phrase breaking such a
        // rule too is said at once; one that passes is named in a repair.
        let whole_because = their_rule(&whole);
        if !whole_because.is_empty() {
            let named = whole.join(" ");
            return Some(plain(named.as_str(), whole.as_slice(), whole_because));
        }
        let rule = crate::skill_named::made_ask_refused(&words.join(" ")).unwrap_or_default();
        let journal = format!(
            "{ASKS_NOT_KEPT}: asks = {}: {ask:?}: {rule}",
            asks_given(given)
        );
        let repair = format!(
            "The lamp refused it: {journal}. {ask:?} is only part of the words the person \
             said for its start; use the words they said: {}. {MADE_ASKS_FORM}",
            whole.join(" ")
        );
        return Some(Refused(journal, Some(repair)));
    }
    None
}

/// The most phrases of a skill added from a file (its trigger phrases,
/// `crate::upload_agent::MOST_TRIGGERS`), as lamp-skills takes any skill's.
pub const MOST_ADDED_ASKS: usize = 8;

/// [`made_asks`], at most `most`, each ask needing `own` words of its own.
fn made_asks_of(
    table: &toml::Table,
    most: usize,
    own: &dyn Fn(&str) -> usize,
) -> Result<Vec<String>, Refused> {
    let Some(given) = table.get("asks") else {
        return Ok(Vec::new());
    };
    // Lamp-06c1, 24 Nov (#8451): one line for every rule logged only the
    // form's example; each refusal names the asks and its own rule.
    let refused = |rule: String| {
        let line = format!("{ASKS_NOT_KEPT}: asks = {}: {rule}", asks_given(given));
        let repair = format!("The lamp refused it: {line}. {MADE_ASKS_FORM}");
        Refused(line, Some(repair))
    };
    let Some(asks) = given.as_array() else {
        return Err(refused("not a list".to_owned()));
    };
    if asks.is_empty() {
        return Err(refused("none".to_owned()));
    }
    if asks.len() > most {
        return Err(refused(format!("more than {most}")));
    }
    let mut kept: Vec<String> = Vec::new();
    for value in asks {
        let Some(ask) = value.as_str() else {
            return Err(refused(format!("{}: not words", asks_given(value))));
        };
        if let Some(rule) = ask_broken(ask, &kept, own(ask)) {
            return Err(refused(format!("{ask:?}: {rule}")));
        }
        kept.push(ask.to_owned());
    }
    Ok(kept)
}

/// A made skill's `asks`, or one of them, as it was written, for the
/// journal: a string quoted, a list in brackets.
fn asks_given(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => format!("{text:?}"),
        toml::Value::Array(items) => format!(
            "[{}]",
            items.iter().map(asks_given).collect::<Vec<_>>().join(", ")
        ),
        toml::Value::Integer(number) => number.to_string(),
        toml::Value::Float(number) => number.to_string(),
        toml::Value::Boolean(value) => value.to_string(),
        toml::Value::Datetime(_) => "a date".to_owned(),
        toml::Value::Table(_) => "a table".to_owned(),
    }
}

/// The rule one of a made skill's asks breaks, in plain words, the first
/// of: one space between its words, only letters, digits and apostrophes,
/// [`MADE_ASK_WORDS`] words, [`MOST_MADE_ASK_CHARS`] characters,
/// `crate::skill_named::ask_refused`, `own` words of its own
/// (`crate::skill_named::own_words_in`), once among those `kept` whatever
/// their case. None when it breaks none.
fn ask_broken(ask: &str, kept: &[String], own_least: usize) -> Option<String> {
    let words: Vec<&str> = ask.split(' ').collect();
    if words.iter().any(|word| word.is_empty()) {
        return Some("not one space between its words".to_owned());
    }
    if let Some(other) = ask
        .chars()
        .find(|&letter| letter != ' ' && !letter.is_alphanumeric() && letter != '\'')
    {
        return Some(format!("a \"{other}\" in it"));
    }
    let plural = |count: usize, one: &str| match count {
        1 => format!("1 {one}"),
        _ => format!("{count} {one}s"),
    };
    if !MADE_ASK_WORDS.contains(&words.len()) {
        return Some(format!(
            "{}, not {} to {}",
            plural(words.len(), "word"),
            MADE_ASK_WORDS.start(),
            MADE_ASK_WORDS.end()
        ));
    }
    let chars = ask.chars().count();
    if chars > MOST_MADE_ASK_CHARS {
        return Some(format!("{chars} characters, over {MOST_MADE_ASK_CHARS}"));
    }
    if let Some(why) = crate::skill_named::made_ask_refused(ask) {
        return Some(why.to_owned());
    }
    let own = crate::skill_named::own_words_in(ask);
    if own.len() < own_least {
        let listed: Vec<String> = own.iter().map(|word| format!("{word:?}")).collect();
        return Some(match own.len() {
            0 => "no word of its own".to_owned(),
            count => format!(
                "only {} of its own, {}",
                plural(count, "word"),
                listed.join(", ")
            ),
        });
    }
    if kept
        .iter()
        .any(|seen| seen.to_lowercase() == ask.to_lowercase())
    {
        return Some("said twice".to_owned());
    }
    None
}

/// One of a made skill's asks with its ends tidied (#8451, lamp-06c1, 24
/// Nov: "pebble hello!"): its ends trimmed, runs of spaces folded to one,
/// and a `.`, `!`, `?` or `,` at its start or end dropped. None when that
/// changes nothing, or leaves no letter or digit; punctuation inside is
/// kept, for the check to refuse.
fn ask_tidied(ask: &str) -> Option<String> {
    let edge = |letter: char| letter.is_whitespace() || matches!(letter, '.' | '!' | '?' | ',');
    let tidy = ask
        .trim_matches(edge)
        .split(' ')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (tidy != ask && tidy.chars().any(char::is_alphanumeric)).then_some(tidy)
}

/// A made skill's `asks` with each one's ends tidied ([`ask_tidied`]),
/// with [`ASKS_ENVIRONMENT`] on, before the check: the person never said
/// the model's punctuation. Each tidied ask is its one `"..."` in the
/// text, rewritten in place, taken only when the text then reads as the
/// same skill with those asks alone changed; otherwise, off, or with
/// nothing to tidy, it is given back byte for byte as it came. One journal
/// line for each.
pub fn asks_tidied(text: &str) -> String {
    if !asks_on() {
        return text.to_owned();
    }
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return text.to_owned();
    };
    let Some(asks) = table.get("asks").and_then(toml::Value::as_array) else {
        return text.to_owned();
    };
    let mut out = text.to_owned();
    let mut expected = table.clone();
    let mut changed = Vec::new();
    for (index, ask) in asks.iter().enumerate() {
        let Some(ask) = ask.as_str() else {
            continue;
        };
        let Some(tidy) = ask_tidied(ask) else {
            continue;
        };
        let written = format!("\"{ask}\"");
        if ask.contains(['"', '\\'])
            || tidy.contains(['"', '\\'])
            || out.matches(&written).count() != 1
        {
            continue;
        }
        out = out.replacen(&written, &format!("\"{tidy}\""), 1);
        if let Some(toml::Value::Array(list)) = expected.get_mut("asks") {
            list[index] = toml::Value::String(tidy.clone());
        }
        changed.push((ask.to_owned(), tidy));
    }
    if changed.is_empty() {
        return text.to_owned();
    }
    match toml::from_str::<toml::Table>(&out) {
        Ok(read) if read == expected => {}
        _ => return text.to_owned(),
    }
    for (ask, tidy) in changed {
        eprintln!("lamp-voice: a made skill tidied: its ask {ask:?} kept as {tidy:?}");
    }
    out
}

/// The words the lamp puts after the person's one-word phrase for a
/// skill's start ([`one_word_ask`]), the first that makes an ask kept.
const ONE_WORD_AFTER: [&str; 2] = ["time", "now"];

/// The two-word phrases the lamp may keep when the person named one word
/// to start a skill (Leo's ruling, 10 Dec, #10046: "when I say party,
/// flash the light"), in order: their word and each of [`ONE_WORD_AFTER`]
/// after it that makes an ask [`made_asks`] keeps ("party time", "party
/// now"), since every skill's ask is [`MADE_ASK_WORDS`] words (lamp-skills'
/// rule) and one word alone was refused, repaired and handed to the agent,
/// its word dropped. Their phrase is the whole one right after their own
/// "I say" or "I said" ([`said_by_them`], [`crate::skill_named::said_whole`]),
/// never "hear" or "heard" ("when you hear thunder" names a sound) and
/// never "you say" or "you said", what the lamp says ("when I say good
/// night, you say bye" names "good night", never "bye"). None when it is
/// more than one word, or none is named.
fn one_word_asks(line: &str) -> Vec<String> {
    let words = crate::known_faces::lower_words(line);
    let said = |word: &String| {
        said_by_them(std::slice::from_ref(word), &words)
            && crate::skill_named::said_whole(word, line)
                .is_some_and(|whole| whole == [word.clone()])
    };
    let Some(word) = words.iter().find(|word| said(word)) else {
        return Vec::new();
    };
    ONE_WORD_AFTER
        .iter()
        .filter(|after| **after != word.as_str())
        .map(|after| format!("{word} {after}"))
        .filter(|ask| ask_broken(ask, &[], HEARD_OWN_WORDS).is_none())
        .collect()
}

/// Whether `phrase` comes right after the person's own say in their
/// line's `words`: "I say" or "I said" ("when I say", "if I say", "I said
/// party"), never "you say" or "you said", which name what the lamp says
/// (#10046's read: "when I say good night, you say bye").
fn said_by_them(phrase: &[String], words: &[String]) -> bool {
    !phrase.is_empty()
        && (2..words.len()).any(|at| {
            words[at - 2] == "i"
                && matches!(words[at - 1].as_str(), "say" | "said")
                && words[at..].starts_with(phrase)
        })
}

/// The first of [`one_word_asks`] that starts no other skill (`taken`:
/// [`ask_taken`] against the lamp's skills, the built-in ones among them):
/// "sunset time", or "sunset now" when another skill's ask is "sunset
/// time". None when each would, or none is named.
pub fn one_word_ask(line: &str, taken: &dyn Fn(&str) -> bool) -> Option<String> {
    one_word_asks(line).into_iter().find(|ask| !taken(ask))
}

/// A made skill's `asks`, with [`ASKS_ENVIRONMENT`] on, with the lamp's
/// two-word phrase for the person's one-word one ([`one_word_ask`] of
/// `line`, their own line for the make) in place of that word, or of an
/// ask the model wrote that is no whole phrase of theirs ("sunrise", "say
/// ocean", "flicker candle light", #10046), once; every other phrase they
/// named kept ("party", "dance mode" → "party time", "dance mode"). The
/// skill kept, never refused for its word, never handed to the agent for
/// it, and said back with the phrase it keeps ("When you say “party
/// time”, ..."). Only a skill its asks start, with no `[trigger]`; its one
/// `asks = [...]` line rewritten, taken only when the text then reads as
/// the same skill with those asks alone changed, else given back as it
/// came.
pub fn one_word_asks_kept(text: &str, line: &str, taken: &dyn Fn(&str) -> bool) -> String {
    if !asks_on() {
        return text.to_owned();
    }
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return text.to_owned();
    };
    // Only a skill its asks start (#10046's read, P3): one with a trigger
    // is left as it came.
    if table.contains_key("trigger") {
        return text.to_owned();
    }
    let Some(given) = table.get("asks").and_then(toml::Value::as_array) else {
        return text.to_owned();
    };
    let Some(ask) = one_word_ask(line, taken) else {
        return text.to_owned();
    };
    // The one word, or an ask that is no whole phrase of theirs ("say
    // ocean"), is the lamp's phrase, once; every other phrase they named
    // stays ("party", "dance mode" → "party time", "dance mode").
    let word = ask.split(' ').next().unwrap_or_default();
    let line_words = crate::known_faces::lower_words(line);
    let theirs = |named: &str| {
        let words = crate::known_faces::lower_words(named);
        words != [word]
            && said_by_them(&words, &line_words)
            && crate::skill_named::said_whole(named, line).is_some_and(|whole| whole == words)
    };
    let mut asks: Vec<String> = Vec::new();
    for named in given.iter().filter_map(toml::Value::as_str) {
        let named = if theirs(named) { named } else { ask.as_str() };
        if !asks.iter().any(|kept| kept == named) {
            asks.push(named.to_owned());
        }
    }
    if !asks.contains(&ask) {
        asks.insert(0, ask.clone());
    }
    let kept = toml::Value::Array(asks.iter().cloned().map(toml::Value::String).collect());
    if *given == kept.as_array().cloned().unwrap_or_default() {
        return text.to_owned();
    }
    let mut expected = table.clone();
    expected.insert("asks".into(), kept.clone());
    let written: Vec<&str> = text.split_inclusive('\n').collect();
    let at: Vec<usize> = written
        .iter()
        .enumerate()
        .filter(|(_, line)| {
            line.trim_start()
                .strip_prefix("asks")
                .is_some_and(|rest| rest.trim_start().starts_with('='))
        })
        .map(|(at, _)| at)
        .collect();
    let [at] = at[..] else {
        return text.to_owned();
    };
    let mut out: String = written[..at].concat();
    let listed: Vec<String> = asks.iter().map(|ask| toml_string(ask)).collect();
    out.push_str(&format!("asks = [{}]\n", listed.join(", ")));
    out.push_str(&written[at + 1..].concat());
    if toml::from_str::<toml::Table>(&out).ok() != Some(expected) {
        return text.to_owned();
    }
    eprintln!(
        "lamp-voice: a made skill tidied: its asks {} kept as {}, the person's one word and \
         one more",
        asks_given(&toml::Value::Array(given.clone())),
        asks_given(&kept)
    );
    out
}

/// Why a made skill's `asks` can't be its own on this lamp (with
/// [`ASKS_ENVIRONMENT`] on, at the make, said to the person): one of its
/// phrases is another skill's ask, or holds another skill's name or
/// function (installed in `installed`, pushed beside it, or in its tools
/// file, the lamp's core skills' among them, or a made skill kept in
/// `kept`'s index and not on, [`note_asks`]), so the heard words would
/// start that one, or neither (`crate::skill_named`'s `wanted`). Matched
/// as the voice matches them ([`crate::skill_named::same_ask`],
/// [`crate::skill_named::ask_holds_name`]), never by a list of words. The
/// skill `name` itself, made again, is no other. Said naming both skills
/// (the first builder's answer 2 on #7249). None when it gives no asks,
/// or the switch is off.
pub fn asks_taken(installed: &Path, kept: &Path, name: &str, toml: &str) -> Option<String> {
    asks_taken_of(
        installed,
        kept,
        name,
        toml,
        (MOST_MADE_ASKS, HEARD_OWN_WORDS),
    )
}

/// [`asks_taken`] for a skill added from a file with its own `skill.toml`
/// (`crate::upload_skill::take_telling`): its asks, at most
/// [`MOST_ADDED_ASKS`], never another skill's on the lamp. Asks of a
/// wrong shape are not read here; the cap ([`capped_added`]) refuses them.
pub fn added_asks_taken(installed: &Path, kept: &Path, name: &str, toml: &str) -> Option<String> {
    asks_taken_of(installed, kept, name, toml, (MOST_ADDED_ASKS, OWN_WORDS))
}

/// [`asks_taken`], with at most `most` asks read, each with `own` words of
/// its own.
fn asks_taken_of(
    installed: &Path,
    kept: &Path,
    name: &str,
    toml: &str,
    (most, own): (usize, usize),
) -> Option<String> {
    if !asks_on() {
        return None;
    }
    let table = toml::from_str::<toml::Table>(toml).ok()?;
    let asks = made_asks_of(&table, most, &|_| own).ok()?;
    if asks.is_empty() {
        return None;
    }
    let others = other_skills(installed, kept, name);
    asks.iter().find_map(|ask| taken_among(ask, name, &others))
}

/// [`asks_taken`] with the skills in `spare` set apart (`LAMP_MAKE_NO_ASKS`,
/// #7828's fix 3: the person's own made skills on the lamp,
/// [`own_on`]): a phrase that would start any other skill is refused with
/// why, as before; each of `spare` its words would start is given back,
/// by name with why, for the make to replace on the owner's ask
/// (`crate::make_no_asks::clashed`) or to be refused there. None with the
/// switch off, or when it gives no asks.
pub fn asks_taken_sparing(
    installed: &Path,
    kept: &Path,
    name: &str,
    toml: &str,
    spare: &BTreeSet<String>,
) -> Result<Vec<(String, String)>, String> {
    if !asks_on() {
        return Ok(Vec::new());
    }
    let Some(asks) = toml::from_str::<toml::Table>(toml)
        .ok()
        .and_then(|table| made_asks_of(&table, MOST_MADE_ASKS, &|_| HEARD_OWN_WORDS).ok())
    else {
        return Ok(Vec::new());
    };
    asks_clash(&asks, name, &other_skills(installed, kept, name), spare)
}

/// [`asks_taken_sparing`] for the made skill `made`, kept and not on, its
/// asks as its index entry keeps them ([`note_asks`]): the person's own
/// made skills on the lamp ([`own_on`]) set apart.
pub fn own_asks_taken(keeping: &Keeping, made: &Made) -> Result<Vec<(String, String)>, String> {
    if !asks_on() {
        return Ok(Vec::new());
    }
    let asks: Vec<String> = index(&keeping.directory)
        .into_iter()
        .find(|entry| entry["sha256"] == made.sha256.as_str())
        .and_then(|entry| entry["asks"].as_array().cloned())
        .into_iter()
        .flatten()
        .filter_map(|ask| ask.as_str().map(str::to_owned))
        .collect();
    if asks.is_empty() {
        return Ok(Vec::new());
    }
    let mut spare = own_on(&keeping.directory);
    spare.remove(&made.name);
    asks_clash(
        &asks,
        &made.name,
        &other_skills(&keeping.installed, &keeping.directory, &made.name),
        &spare,
    )
}

/// The person's own made skills on the lamp: in the made skills' index in
/// `kept`, on, made by voice or in the app, never one added from a file.
pub fn own_on(kept: &Path) -> BTreeSet<String> {
    index(kept)
        .into_iter()
        .filter(|entry| entry["on"] == true && entry["added"] != "file")
        .filter_map(|entry| entry["name"].as_str().map(str::to_owned))
        .collect()
}

/// Each of `asks`, given the skill `name`, held to `others`: the first that
/// would start one not in `spare` refused with why; else each of `spare`
/// they would start, once, with why.
fn asks_clash(
    asks: &[String],
    name: &str,
    others: &Others,
    spare: &BTreeSet<String>,
) -> Result<Vec<(String, String)>, String> {
    let mut spared: Vec<(String, String)> = Vec::new();
    for ask in asks {
        for skill in started_too(ask, others) {
            let why = taken_why(ask, name, skill);
            let skill = skill.replace('_', "-");
            if !spare.contains(&skill) {
                return Err(why);
            }
            if !spared.iter().any(|(seen, _)| *seen == skill) {
                spared.push((skill, why));
            }
        }
    }
    Ok(spared)
}

/// [`asks_taken`] for one phrase: why `ask` can't start the skill `name`
/// on this lamp, or none. With the switch off, none.
pub fn ask_taken(installed: &Path, kept: &Path, name: &str, ask: &str) -> Option<String> {
    if !asks_on() {
        return None;
    }
    taken_among(ask, name, &other_skills(installed, kept, name))
}

/// Each skill but `name` on the lamp ([`asks_taken`]): its name, its
/// function's, and its asks.
type Others = Vec<(String, Vec<String>, Vec<String>)>;

/// Why `ask`, given the skill `name`, would start one of `others` too,
/// naming both, or none.
fn taken_among(ask: &str, name: &str, others: &Others) -> Option<String> {
    started_too(ask, others)
        .next()
        .map(|skill| taken_why(ask, name, skill))
}

/// The skills of `others` the phrase `ask` would start too: one of their
/// asks, or a phrase holding one of their names or functions.
fn started_too<'a>(ask: &'a str, others: &'a Others) -> impl Iterator<Item = &'a str> + 'a {
    others
        .iter()
        .filter(move |(_, names, theirs)| {
            theirs
                .iter()
                .any(|their| crate::skill_named::same_ask(ask, their))
                || names
                    .iter()
                    .any(|other| crate::skill_named::ask_holds_name(ask, other))
        })
        .map(|(skill, ..)| skill.as_str())
}

/// How [`taken_why`] begins, and what it says between: so it is said to the
/// person as it is ([`plain_reason`]).
const TAKEN_HEAD: &str = "the words “";
const TAKEN_BOTH: &str = " would start both ";
const TAKEN_NEITHER: &str = ", so neither would start; say other words for ";

/// Why the phrase `ask` can't start the skill `name`, since it would start
/// `skill` too, naming both.
fn taken_why(ask: &str, name: &str, skill: &str) -> String {
    let this = spoken_name(&name.replace('_', "-"));
    format!(
        "{TAKEN_HEAD}{ask}”{TAKEN_BOTH}{this} and another skill, {}{TAKEN_NEITHER}{this}",
        spoken_name(&skill.replace('_', "-"))
    )
}

/// Whether `why` is [`taken_why`]'s: a made skill's words that would start
/// another skill too, said to the person as it is (#7828's fix 3: on
/// lamp-9adf it was heard as "Try asking for one thing"), with
/// `LAMP_MAKE_NO_ASKS` on alone (Heron's P3 1 on #7836): off, as before.
pub fn words_taken(why: &str) -> bool {
    why.starts_with(TAKEN_HEAD) && why.contains(TAKEN_BOTH) && why.contains(TAKEN_NEITHER)
}

/// The skills on the lamp but `name` ([`Others`]): installed in
/// `installed`, pushed beside it, in its tools file, and the made skills
/// kept in `kept`'s index and not on, with their asks ([`note_asks`]).
fn other_skills(installed: &Path, kept: &Path, name: &str) -> Others {
    let strings = |value: Option<&toml::Value>| -> Vec<String> {
        value
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect()
    };
    // Each other skill: its name, its function's, and its asks.
    let mut others: Others = Vec::new();
    for folder in [installed.to_path_buf(), pushed(installed)] {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let skill = entry.file_name().to_string_lossy().into_owned();
            if skill == name || !entry.path().is_dir() {
                continue;
            }
            let table = fs::read_to_string(entry.path().join("skill.toml"))
                .ok()
                .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
                .unwrap_or_default();
            let mut names = vec![skill.clone()];
            names.extend(
                table
                    .get("tool")
                    .and_then(toml::Value::as_str)
                    .map(str::to_owned),
            );
            others.push((skill, names, strings(table.get("asks"))));
        }
    }
    // The tools file's functions, the core skills' and the voice's own
    // among them, with their asks and the made skills'.
    if let Some(file) = fs::read_to_string(installed.join(crate::tools::CATALOG_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    {
        let listed = |key: &str, of: &str| -> Vec<String> {
            file[key][of]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|phrase| phrase.as_str().map(str::to_owned))
                .collect()
        };
        for tool in file["tools"].as_array().into_iter().flatten() {
            let Some(function) = tool["name"].as_str() else {
                continue;
            };
            if function == name.replace('-', "_") {
                continue;
            }
            others.push((
                function.to_owned(),
                vec![function.to_owned()],
                listed("asks", function),
            ));
        }
        for skill in file[crate::tools::MADE_ASKS]
            .as_object()
            .into_iter()
            .flat_map(|made| made.keys())
            .filter(|skill| *skill != name)
        {
            others.push((
                skill.clone(),
                vec![skill.clone()],
                listed(crate::tools::MADE_ASKS, skill),
            ));
        }
    }
    // A made skill kept and not on (not put on yet, or its put-on
    // refused): its words would start it once it is on.
    for entry in index(kept) {
        let Some(skill) = entry["name"].as_str() else {
            continue;
        };
        let asks: Vec<String> = entry["asks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|ask| ask.as_str().map(str::to_owned))
            .collect();
        if entry["on"] == true || skill == name || asks.is_empty() {
            continue;
        }
        others.push((skill.to_owned(), vec![skill.to_owned()], asks));
    }
    others
}

/// A made skill's `asks` said back ([`said_plainly`]): "you say “send my
/// test note”", or "… “a” or “b”", after a "when".
fn asks_plainly(asks: &[String]) -> String {
    let quoted: Vec<String> = asks.iter().map(|ask| format!("“{ask}”")).collect();
    let said = match quoted.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    };
    format!("you say {said}")
}

/// What [`asks_plainly`] begins its quoted asks with.
const ASKS_SAID: &str = "you say “";

/// The asks a made line quotes ([`asks_plainly`]: "… when you say “party
/// time” or “dance mode”, …"), each as kept (#10680: "party time" for the
/// person's "party"), and the byte where their quotes end; none and 0 when
/// it quotes none.
fn asks_quoted(line: &str) -> (Vec<String>, usize) {
    let Some(at) = line.find(ASKS_SAID) else {
        return (Vec::new(), 0);
    };
    let mut end = at + ASKS_SAID.len() - '“'.len_utf8();
    let mut asks = Vec::new();
    while let Some(after) = line[end..].strip_prefix('“') {
        let Some(close) = after.find('”') else {
            break;
        };
        asks.push(after[..close].to_owned());
        end += '“'.len_utf8() + close + '”'.len_utf8();
        match [", “", " or “"]
            .iter()
            .find(|next| line[end..].starts_with(**next))
        {
            Some(next) => end += next.len() - '“'.len_utf8(),
            None => break,
        }
    }
    (asks, end)
}

/// The asks a made line quotes, as kept ([`asks_quoted`]): what the voice's
/// model is told to say whole (`make_skill_local::told`).
pub fn asks_named(line: &str) -> Vec<String> {
    asks_quoted(line).0
}

/// What is said of a made skill started by its words alone, in place of
/// its manners ([`manners_plainly`]): it never starts by itself.
pub const ASKS_ONLY_MANNERS: &str = " It starts only when you say it, never on its own.";

/// What the making model is told of a made skill's own words (with
/// [`ASKS_ENVIRONMENT`] on, `make_skill_local`'s system prompt): in its
/// `asks`, with any step the rules above give it.
pub const ASKS_RULES: &str = "A skill may also start when the person says words they name for \
     it (\"when I say send my test note, email me ...\", \"when I ask for desk light\"): at the \
     top, before any table, asks = [\"send my test note\"], those words as they said them, 2 to \
     8 plain words each (letters, digits and apostrophes, no punctuation), at most 3, never a \
     yes, a no, a question or a stop. Started only by them, it has no [trigger] and no [ask], \
     and no topics; its steps are any the rules above give a skill (a send, a task for the \
     lamp's agent, its code, the light, the head, a say), each as told there. The lamp says the \
     words back and runs it each time the person says them; a send still waits for their yes. \
     The asks line is the file's first line, never under [permissions] or any other table: \
     asks = [\"apple file\"], then kind = \"installable\", then version, then [permissions].";

/// What the lamp can't do yet with [`WRITES_ENVIRONMENT`] off, said as
/// [`cant_yet`]: "I can't do that yet: sending or writing on its own".
pub const SENDS_ON_ITS_OWN: &str = "sending or writing on its own";

/// How the say-back of a skill that sends or writes ends (#6066): that it
/// waits for the person's agreement, never on a word for them to repeat,
/// so its own last words heard back are no yes. It has no "yes" in it: a
/// line made only of the say-back's words, begun in its echo tail, is held
/// while the yes is awaited (`second_provider::own_echo::yes_echo`), and a
/// person's quick "Yes." must not be one.
pub const WAITS_FOR_YES: &str = " It waits for you to agree before it sends anything.";

/// The switch for a made skill that carries code of its own (#6307, #6071
/// PR 4, the first builder's 12:45 condition 4: model-written scripts last,
/// behind a switch of their own, off). `on` only. Off, the making model is
/// never told a skill may carry code, and any `scripts/` file in its answer,
/// a `task` step or a `grants` list is refused as what the lamp can't do yet
/// ([`CODE_OF_ITS_OWN`]). On, the model may write a skill's `scripts/`
/// within [`MOST_SCRIPTS`], [`MOST_SCRIPT_BYTES`] and [`MOST_SCRIPTS_BYTES`],
/// run by one `task = { task, run }` step (#6305's `do.task`) and granted
/// only its `grants`; its say-back names the grants and that it runs its own
/// code, and it goes on only on the person's yes to that package's SHA-256
/// (the whole folder, its scripts with it), never at once.
pub const SCRIPTS_ENVIRONMENT: &str = "LAMP_MADE_SCRIPTS";

#[cfg(test)]
thread_local! {
    /// [`SCRIPTS_ENVIRONMENT`] as a test of this thread sets it.
    static SCRIPTS_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether a made skill may carry code of its own in this process.
pub fn scripts_on() -> bool {
    #[cfg(test)]
    if let Some(on) = SCRIPTS_HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(SCRIPTS_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// [`scripts_on`] for this test's thread alone.
#[cfg(test)]
pub(crate) fn set_scripts_here(on: Option<bool>) {
    SCRIPTS_HERE.with(|here| here.set(on));
}

/// The switch for a made skill that uses a linked service (mail, a
/// calendar, GitHub, ...) through the lamp's agent (the owner's ask, 12
/// Nov): `on` exactly, off unless set. On, with [`SCRIPTS_ENVIRONMENT`] on
/// too (a made `task` step is held to its cap), the making model is told to
/// make such a skill as one `do.task` for the lamp's agent (Hermes, which
/// reaches the linked services through its `lamp-services` MCP tools
/// `services_connected`, `service_read` and `service_write`; a send goes
/// back to the voice for the owner's spoken yes), never as a `do.read` or
/// `do.write` step. Off, the make is as before. Skills already made with a
/// `do.read` or `do.write` load and run as they did: nothing migrates.
pub const AGENT_SERVICES_ENVIRONMENT: &str = "LAMP_AGENT_SERVICES";

/// Whether [`AGENT_SERVICES_ENVIRONMENT`]'s value `var` turns it on: `on`
/// exactly.
pub fn agent_services_on(var: Option<&str>) -> bool {
    var == Some("on")
}

#[cfg(test)]
thread_local! {
    /// [`AGENT_SERVICES_ENVIRONMENT`] as a test of this thread sets it.
    static AGENT_SERVICES_HERE: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
}

/// [`agent_services_on`] as this process has it.
pub fn agent_services_here() -> bool {
    #[cfg(test)]
    if let Some(on) = AGENT_SERVICES_HERE.with(std::cell::Cell::get) {
        return on;
    }
    agent_services_on(std::env::var(AGENT_SERVICES_ENVIRONMENT).ok().as_deref())
}

/// [`agent_services_here`] for this test's thread alone.
#[cfg(test)]
pub(crate) fn set_agent_services_here(on: Option<bool>) {
    AGENT_SERVICES_HERE.with(|here| here.set(on));
}

/// The linked services a service task's run may be granted, by their
/// catalog code (the first builder's ruling on #6432): its grants are
/// `<code>-read` and `<code>-write`, as `lamp_control::protocol::SERVICE_CODES`
/// names them (the same list; lamp-tasks' grant check follows it).
pub const SERVICE_GRANT_CODES: [&str; 14] = [
    "gmail",
    "google_calendar",
    "google_drive",
    "figma",
    "github",
    "linear",
    "asana",
    "ahrefs",
    "facebook",
    "slack",
    "mondaydotcom",
    "hubspot",
    "amplitude",
    "notion",
];

/// A service task's grant (`gmail-read`, `github-write`): its service's
/// code and whether it writes; `None` for any other name.
pub fn service_grant(grant: &str) -> Option<(&str, bool)> {
    let (code, write) = grant
        .strip_suffix("-read")
        .map(|code| (code, false))
        .or_else(|| grant.strip_suffix("-write").map(|code| (code, true)))?;
    SERVICE_GRANT_CODES.contains(&code).then_some((code, write))
}

/// The switch that puts a made skill with code of its own (#6307,
/// [`SCRIPTS_ENVIRONMENT`]) on at once, by voice or from the app, with no
/// spoken yes (the owner's ask: a made skill goes on at once, and the lamp
/// says whether it worked, with no confirming). `on` only; off unless set;
/// on in the product's `lamp-voice`. On, it goes on through its yes's own path
/// (`make_skill_local::code_approve`: that package by its SHA-256, then its
/// task's yes recorded), its say-back says it is on and what its code may
/// use ([`code_said`], with no [`RUNS_AFTER_YES`]), and nothing waits. Off,
/// it waits for the spoken yes as before.
pub const CODE_AT_ONCE_ENVIRONMENT: &str = "LAMP_MADE_CODE_ON_AT_ONCE";

#[cfg(test)]
thread_local! {
    /// [`CODE_AT_ONCE_ENVIRONMENT`] as a test of this thread sets it.
    static CODE_AT_ONCE_HERE: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
}

/// Whether a made skill with code of its own goes on at once in this
/// process ([`CODE_AT_ONCE_ENVIRONMENT`]); only with [`scripts_on`].
pub fn code_on_at_once() -> bool {
    if !scripts_on() {
        return false;
    }
    #[cfg(test)]
    if let Some(on) = CODE_AT_ONCE_HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(CODE_AT_ONCE_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// [`code_on_at_once`] for this test's thread alone.
#[cfg(test)]
pub(crate) fn set_code_at_once_here(on: Option<bool>) {
    CODE_AT_ONCE_HERE.with(|here| here.set(on));
}

/// Where a skill on the lamp came from, as far as its grants' yes goes
/// (#8180): made on the lamp (by voice or in the app), from the Store,
/// pushed from the owner's computer, or anything else (the lamp's own, a
/// file added, an app's written skill).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkillSource {
    Made,
    Store,
    Pushed,
    Other,
}

/// Whether a skill from `source` is given its declared grants with no
/// yes asked or recorded (#8180, the dev's ruling): lamp-control mints
/// its run's token from its folder's own declared grants
/// (`lamp_control::task_yes::KeptYes`), and its task's yes check is
/// agreed for its folder as it is, `net` among them. Made skills only
/// today; widening it to another source is this one line.
pub fn grants_need_no_yes(source: SkillSource) -> bool {
    matches!(source, SkillSource::Made)
}

/// Whether code granted `grants` may go on at once: the switch on
/// ([`CODE_AT_ONCE_ENVIRONMENT`]), whatever it declares (#8180, the dev's
/// ruling: a made skill's declared grants are given at once, nothing
/// asked; the camera, the microphone, `net` and sends among them).
pub fn grants_go_on_at_once(_grants: &[String]) -> bool {
    code_on_at_once()
}

/// Whether the made skill `made`, with code of its own, goes on at once
/// ([`CODE_AT_ONCE_ENVIRONMENT`]): whatever it declares and uses (#8180):
/// no yes is recorded at the keep; its run step's and task's tokens,
/// `net` among them, are minted from its folder's declared grants
/// ([`grants_need_no_yes`]), so they ask nothing. A task for the lamp's agent
/// ([`Uses::agent_task`]) still waits for the spoken yes: it is not code
/// the lamp's model wrote.
pub fn code_goes_on_at_once(made: &Made) -> bool {
    made.uses.code
        && !made.uses.agent_task
        && grants_need_no_yes(SkillSource::Made)
        && grants_go_on_at_once(&made.uses.grants)
}

/// What the lamp adds of a skill with code of its own put on at once
/// ([`code_goes_on_at_once`]) whose task wasn't kept (a skill's tasks off, or
/// its folder's grants not those said): its code runs nowhere yet.
pub const CODE_RUNS_NOWHERE_YET: &str = " But this lamp doesn't run its code yet.";

/// What the lamp can't do yet with [`SCRIPTS_ENVIRONMENT`] off, said as
/// [`cant_yet`]: "I can't do that yet: running code of its own".
pub const CODE_OF_ITS_OWN: &str = "running code of its own";
/// The folder a made skill's code is kept in, inside its own.
pub const SCRIPTS_FOLDER: &str = "scripts/";
/// The most files a made skill's code may have.
pub const MOST_SCRIPTS: usize = 4;
/// The most of one of them, as of either of its other two files.
pub const MOST_SCRIPT_BYTES: usize = MOST_FILE_BYTES;
/// The most of them all together.
pub const MOST_SCRIPTS_BYTES: usize = 16 * 1024;
/// The kinds of text file its code may have, by their ending; the one its
/// `task` step runs is Python, as the lamp's SDK is first (#6304).
const SCRIPT_ENDINGS: [&str; 4] = ["py", "json", "txt", "md"];
/// The ending of the file a `task` step runs.
const RUNNABLE_ENDING: &str = ".py";
/// The most of a script's path past [`SCRIPTS_FOLDER`], in bytes.
const MOST_SCRIPT_PATH_BYTES: usize = 64;
/// The most of a `task` step's own words, said back whole.
pub const MOST_TASK_CHARS: usize = 120;

/// Whether a `task` step's words are one plain sentence, read back whole
/// to the owner for their yes: not empty, at most [`MOST_TASK_CHARS`]
/// characters, and no control or format character ([`is_format`]). The
/// same check `lamp-skills pack` holds a made skill to (#7874).
pub fn task_words_plain(words: &str) -> bool {
    !words.trim().is_empty()
        && words.chars().count() <= MOST_TASK_CHARS
        && words.chars().all(|c| !c.is_control() && !is_format(c))
}

/// The folder a made skill's light shows are kept in (#7245, `show =
/// "NAME"` and `shows/NAME.toml`, lamp-skills' #1679 format), inside its
/// own: only with [`ASKS_ENVIRONMENT`] on, since lamp-skills plays a show
/// only in a skill a person asks for (its tool, or its own words alone).
pub const SHOWS_FOLDER: &str = "shows/";
/// The most light shows a made skill may carry.
pub const MOST_SHOWS: usize = 2;
/// The most of one show's file: 30 frames with a pattern each fit well
/// within it.
pub const MOST_SHOW_BYTES: usize = 4 * 1024;
/// The most frames of a show (`lamp_skills::SHOW_FRAMES`' end), told the
/// repair before lamp-skills' own check holds it to 2 to 30.
pub const MOST_SHOW_FRAMES: usize = 30;
/// The most of a show's name, as lamp-skills takes a file's name.
const MOST_SHOW_NAME_BYTES: usize = 48;

/// What a repair is told when a made skill's light show isn't held
/// ([`shows_held`]).
const SHOWS_ONLY: &str = "A light show is one fenced block named ```shows/NAME.toml (NAME in \
                          lowercase letters, digits, - and _), 2 to 30 [[light]] frames, each \
                          colour, level 1 to 5 and for = \"2s\" to \"20s\", a minute in all, \
                          played by one [[do]] step show = \"NAME\" in a skill started by its \
                          asks alone, with light = true in [permissions]";

/// What the person hears when a made skill's light show isn't held.
pub const SHOWS_NOT_HELD: &str = "its light show isn't one the lamp can play";

/// The name of a show's file `path`, `shows/NAME.toml`: NAME as
/// lamp-skills takes a file's name (lowercase letters, digits, `-` and
/// `_`), so always inside its folder; none otherwise.
fn show_name(path: &str) -> Option<&str> {
    let name = path.strip_prefix(SHOWS_FOLDER)?.strip_suffix(".toml")?;
    ((1..=MOST_SHOW_NAME_BYTES).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_'))
    .then_some(name)
}

/// A made skill's light show refused for its form: [`SHOWS_NOT_HELD`]
/// said, and `what` with [`SHOWS_ONLY`] told the repair; `what`, a fixed
/// phrase, journaled.
fn shows_not_held(what: &str) -> Refused {
    eprintln!("lamp-voice: a made skill's light show isn't held: {what}");
    Refused(
        SHOWS_NOT_HELD.into(),
        Some(format!(
            "The lamp refused its light show: {what}. {SHOWS_ONLY}"
        )),
    )
}

/// A made skill's light shows held to their form (#7245), before
/// lamp-skills' own check reads each frame as it packs: each file played
/// by a `show` step and each `show` step's file written, each a TOML table
/// of at most [`MOST_SHOW_FRAMES`] `[[light]]` frames.
fn shows_held(toml: &str, shows: &[(String, String)]) -> Result<(), Refused> {
    let played: Vec<String> = toml::from_str::<toml::Table>(toml)
        .ok()
        .and_then(|table| table.get("do")?.as_array().cloned())
        .into_iter()
        .flatten()
        .filter_map(|step| step.get("show")?.as_str().map(str::to_owned))
        .collect();
    let written: Vec<&str> = shows
        .iter()
        .filter_map(|(path, _)| show_name(path))
        .collect();
    if played.iter().any(|name| !written.contains(&name.as_str())) {
        return Err(shows_not_held(
            "a show step with no shows/ file of its name",
        ));
    }
    if written
        .iter()
        .any(|name| !played.iter().any(|step| step == name))
    {
        return Err(shows_not_held("a shows/ file no show step plays"));
    }
    for (_, text) in shows {
        let frames = toml::from_str::<toml::Table>(text)
            .ok()
            .and_then(|table| Some(table.get("light")?.as_array()?.len()));
        match frames {
            Some(frames) if frames <= MOST_SHOW_FRAMES => {}
            Some(_) => return Err(shows_not_held("more frames than a show may have")),
            None => return Err(shows_not_held("a show that isn't [[light]] frames")),
        }
    }
    Ok(())
}

/// What a made skill's code may be granted: the grants a `do.task`'s script
/// may hold (`crate::skill_task_yes::GRANTS`, #6305, the same names in the
/// same order, a test holds), each with what this say-back's sentence says
/// of it ("that code may use the camera"). `skills` is left out: code a
/// model wrote never puts other skills on the lamp, which would then run
/// with no yes of their own ([`SKILLS_GRANT`]).
pub const GRANTS: [(&str, &str); 13] = [
    ("body", "its head and arm"),
    ("light", "its light"),
    ("speak", "its voice and sounds"),
    ("look", "whether someone is there, never who"),
    ("hear", "its own phrases when it hears them"),
    ("sound", "the kinds of sound it hears"),
    ("air", "the air sensor"),
    ("device", "the lamp's processor, memory and temperature"),
    ("camera", "the camera"),
    ("microphone", "the microphone"),
    ("notes", "small notes of its own on the lamp"),
    ("speech", "everything the lamp says out loud"),
    ("volume", "the speaker's volume, never a sound"),
];

/// The grants the making model is told of ([`GRANTS`]): `notes` only with
/// [`notes_on`], as its SDK calls and rules are (#7245, lamp-c0a4, 18 Nov:
/// the grant told with no notes call, the model reasoned the SDK had none).
pub fn grants_told() -> Vec<&'static str> {
    GRANTS
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| *name != "notes" || notes_on())
        .collect()
}

/// The grant a made skill's code never has ([`GRANTS`]), and what the lamp
/// can't do yet when it is asked for.
const SKILLS_GRANT: (&str, &str) = ("skills", "code that puts other skills on the lamp");

/// Why a made skill's code is refused for its form, the person's reason;
/// the repair is told [`SCRIPTS_ONLY`] with what was wrong.
pub const SCRIPTS_NOT_HELD: &str = "its code isn't in a form a made skill may carry; try asking \
                                    for something simpler";

/// What a repair is told of a made skill's code ([`SCRIPTS_NOT_HELD`]).
const SCRIPTS_ONLY: &str = "Code is at most 4 more fenced blocks, each named ```scripts/NAME \
                            (letters, digits, - _ and ., ending .py, .json, .txt or .md), plain \
                            text, at most 8 KiB each and 16 KiB in all; it runs only by exactly \
                            one [[do]] step task = { task = \"what it does\", run = \
                            \"scripts/main.py\" }, naming one of its .py files; grants = [ ... ] \
                            at the top lists only what the code uses";

/// How the say-back of a skill with code of its own ends, as
/// [`WAITS_FOR_YES`] does: it goes on only once the person agrees, never
/// on a word for them to repeat, with no "yes" in it.
pub const RUNS_AFTER_YES: &str = " It waits for you to agree before it runs any code.";

/// A calendar's step, given whole: its events of a day.
pub const CALENDAR_READ: &str = "read = { service = \"google_calendar\", what = \"events\", \
     day = \"today\" }, or day = \"tomorrow\" when tomorrow is asked";

/// Mail's step, given whole: the latest mail.
pub const GMAIL_READ: &str = "read = { service = \"gmail\", what = \"recent\" }";

/// Drive's step, given whole: its files come newest first, and `query` is
/// only words to search for. A lamp, 5 Nov: "read my latest Google Drive
/// files" was made from Drive's listed reads with `query = "order by
/// modifiedTime desc"`, which matched no file (lamp-skills now refuses an
/// order, `service_read::QUERY_NOT_AN_ORDER`). A file by `id` is left out:
/// a request said aloud names none. The note after the step names no key
/// of its own: on 10300 (lamp-9adf, 5 Nov 12:59) "(newest first; …)" right
/// after the braces came back twice as one more key in them, refused as
/// `unknown field` at the key after `what`.
pub const DRIVE_READ: &str = "read = { service = \"google_drive\", what = \"files\" }, \
     no other key: files come newest first; query is search words";

/// Each linked service a made skill may read, as one line for the making
/// model: its name, its code and the one step that reads it (a calendar's,
/// mail's or Drive's given whole, any other's reads listed to choose from,
/// never a whole text or a free-form read). From `lamp-services`' own
/// catalogue, so a service with reads added there is offered here too.
/// Which one a request asks for, and whether it asks for a read at all,
/// is the model's to judge (the owner, 10 Nov: decisions go to the model,
/// not word lists); the cap ([`capped`]) still holds the skill to one
/// readable service, read only.
pub fn read_steps() -> Vec<String> {
    lamp_services::reads::WHATS
        .iter()
        .map(|(code, _)| *code)
        .filter(|code| lamp_services::spoken::not_readable(code).is_none())
        .map(|code| {
            let step = match code {
                "google_calendar" => CALENDAR_READ.to_owned(),
                "gmail" => GMAIL_READ.to_owned(),
                "google_drive" => DRIVE_READ.to_owned(),
                _ => format!(
                    "read = {{ service = \"{code}\", what = one of {}, its keys }}",
                    lamp_services::spoken::whats(code).join("; ")
                ),
            };
            format!("{} ({code}): {step}", service_name(code))
        })
        .collect()
}

/// The linked services a made skill can't read, by name, each once: the
/// making model answers a request for one with `cannot:`.
pub fn unreadable_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = Vec::new();
    for service in lamp_services::catalog::SERVICES {
        if lamp_services::spoken::not_readable(service.code).is_some()
            && !names.contains(&service.name)
        {
            names.push(service.name);
        }
    }
    names
}

/// The brief: the format of a skill a lamp can make, what it may use, and
/// the person's request, within [`MOST_BRIEF_BYTES`]. Nothing of
/// the conversation but the request: the model passes it, in the person's
/// words.
pub fn brief(request: &str) -> Result<String, &'static str> {
    brief_with(request, reads_on())
}

/// [`brief`], with a made skill's reads on or off ([`READS_ENVIRONMENT`]).
/// One brief for every request: whether it asks for the light and the
/// head, for a read of one linked service, or for something no made skill
/// does is the making model's to judge (the owner, 10 Nov: decisions go to
/// the model, not word lists), by the rules in its system prompt
/// (`make_skill_local`), which answers what it can't make with
/// [`CANNOT`]. On, the brief adds a few words pointing to a read ("as
/// above": the system prompt, which says its form and each service's step,
/// [`read_steps`]), so the longest brief stays within [`MOST_BRIEF_BYTES`].
/// It no longer says "write no files": no maker has had tools to write
/// with since the lamp's own model became the only one (3 Nov). Only an empty or too long
/// request is refused here, before the model is asked.
pub fn brief_with(request: &str, reads: bool) -> Result<String, &'static str> {
    brief_for(request, reads, agent_services_here() && scripts_on())
}

/// [`brief_with`], with a linked service made as a task for the lamp's
/// agent or not (`agent`, [`AGENT_SERVICES_ENVIRONMENT`] with
/// [`SCRIPTS_ENVIRONMENT`]): on, the brief points to that task ("as
/// above": the system prompt says its form) in place of a read or a write.
pub fn brief_for(request: &str, reads: bool, agent: bool) -> Result<String, &'static str> {
    let request = request.split_whitespace().collect::<Vec<_>>().join(" ");
    if request.is_empty() {
        return Err("Say what the skill should do.");
    }
    if request.chars().count() > MOST_REQUEST_CHARS {
        return Err(REQUEST_TOO_LONG);
    }
    // A read or a write as the system prompt says them (`make_skill_local`),
    // a write's words only the request's own (#6066).
    let read = match (reads, writes_on()) {
        _ if agent => "",
        (true, true) => " Or a read/write as above.",
        (true, false) => " Or one read, as above.",
        (false, true) => " Or one write, as above.",
        (false, false) => "",
    };
    // Code of its own as the system prompt says it (#6307), only with its
    // switch: off, the brief never offers it.
    // With a service made as a task for the lamp's agent, one line points
    // to both, within [`MOST_BRIEF_BYTES`].
    let code = if agent {
        " Or a task, as above."
    } else if scripts_on() {
        " Or code, as above."
    } else {
        ""
    };
    // A start said to the lamp as the system prompt says it (#6526), only
    // with its switch: off, the brief never offers it. On, it stands where
    // the desk's presence is named, which the system prompt says too, so
    // the longest brief stays within [`MOST_BRIEF_BYTES`]. With the
    // person's own words on too ([`ASKS_ENVIRONMENT`]), both stand there,
    // written short so the longest brief with all on still fits.
    // #7245: the repeating reminder step (`remind every`) and a repeat
    // while someone stays, only with the agent's guide on (First's P2 on
    // #7737): off, DeepSeek's makes are given today's brief. A one-off
    // reminder (`in`, `at`) is never taught: it stays the lamp's Schedule.
    let remind = if remind_told() {
        ", or remind = { every = \"30m\" (15m-24h), words } (actions = \
         [\"repeat_reminder\"]); again every N minutes while someone stays: a held \
         trigger, no rearm, cooldown N"
    } else {
        ""
    };
    let trigger = if asks_on() && said_on() {
        "one [trigger] listed, [said]/asks as above"
    } else if asks_on() {
        "one [trigger] as listed, or asks as above"
    } else if said_on() {
        "one [trigger] as listed or [said] as above"
    } else {
        "one [trigger] as listed (coming to the desk is room/presence)"
    };
    Ok(format!(
        "{BRIEF_HEAD} for the request. Reply with two fenced blocks: \
         ```skill.toml, ```SKILL.md. skill.toml: \
         kind = \"installable\", version = \"1.0.0\", no name key; [permissions] \
         light/body/speak = true, its topic, any other, as used; {trigger}, \
         with for, cooldown, rearm = \"ends\", \
         during = {{ from = \"HH:MM\", to = \"HH:MM\" }} if asked; \
         [ask] policy = \"nudge\" or listed; [[do]] only steps asked: light = \
         {{ colour, level 1-5, for }}, body = {{ gesture }}, say = {{ text }} (exact \
         words, asker's language) or cue = \"hum\"{remind}.{read}{code} SKILL.md: \
         front matter name (lowercase, hyphens), description. \
         {REQUEST_MARK}{request}"
    ))
}

/// Whether words are a [`brief`]: an app's ask recorded (`crate::app_make`),
/// or a task handed over before the lamp made skills itself, whose answer
/// is never told.
pub fn is_brief(task: &str) -> bool {
    task.starts_with(BRIEF_HEAD)
}

/// The person's request in a [`brief`].
pub fn request_of(task: &str) -> &str {
    task.rsplit_once(REQUEST_MARK)
        .map_or("", |(_, request)| request)
}

/// What a repair's brief says before the check's lines (#2813 piece 2).
pub const REPAIR_MARK: &str = "Your last answer did not pass the lamp's check, which said: ";
/// What it asks after them.
const REPAIR_ASK: &str = " Answer again with both blocks, fixed. ";
/// The check's lines a repair carries, at most, in bytes (the first
/// builder on #3126, 23 Oct 13:07). 560 since the brief says what each
/// trigger means (lamp-74ff, 10 Nov: "come back to my desk"); 735 since a
/// made skill has six triggers ([`SAYABLE_TRIGGERS`]), the brief shorter
/// by as much, its triggers and gestures told in the system prompt
/// (`make_skill_local`).
pub const MOST_REPAIR_BYTES: usize = 735;
/// The longest a [`brief`] is with the longest request, any service's
/// read step included: its own words, at most 960 bytes, and the
/// request's [`MOST_REQUEST_BYTES`]. 1,160 with a 480-byte request; 1,440
/// since the brief tells the remind step, `every` with it (#7245); 2,960
/// with a 2,000-byte request (18 Nov); 8,960 with 2,000 characters, four
/// bytes each at most (19 Nov); 30,960 with 7,500 (#8630, 25 Nov).
pub const MOST_BRIEF_BYTES: usize = 960 + MOST_REQUEST_BYTES;

/// The longest request a [`brief`] takes, in bytes too, for tests:
/// [`MOST_REQUEST_CHARS`] letters of four bytes each, [`MOST_REQUEST_BYTES`].
#[cfg(test)]
pub(crate) fn longest_request() -> String {
    let longest = "𝄞".repeat(MOST_REQUEST_CHARS);
    debug_assert_eq!(longest.len(), MOST_REQUEST_BYTES);
    longest
}
/// The longest a [`repair_brief`] is: the longest [`brief`], the
/// [`REPAIR_MARK`], the check's [`MOST_REPAIR_BYTES`] and the ask. A brief
/// goes only to a maker, the lamp's own chat (`make_skill_local`) or the
/// lamp's agent's make run (`make_skill_agent`), whose rules, the system
/// prompt and the brief, lamp-tasks takes up to
/// `lamp_tasks::skill_make::MOST_RULES_BYTES` (48 KiB; a test holds the
/// longest system prompt with it within that); a gateway make's words name
/// the rules file and never inline the request. No longer the tasks part's
/// bound (`agent_tasks::MOST_TASK_BYTES`): no brief has been handed there
/// since the lamp's own model became the maker (3 Nov).
pub const MOST_REPAIR_BRIEF_BYTES: usize =
    MOST_BRIEF_BYTES + REPAIR_MARK.len() + MOST_REPAIR_BYTES + REPAIR_ASK.len();

/// The brief for a repair (#2813 piece 2): when the lamp's check refuses
/// a made skill, the model is asked once more, with the whole [`brief`]
/// again and the check's `lines` ([`check_lines`]) before the request.
/// Those lines are the model's own skill read back to it, never the
/// conversation.
pub fn repair_brief(request: &str, lines: &str) -> Result<String, &'static str> {
    let brief = brief(request)?;
    let (head, request) = brief
        .rsplit_once(REQUEST_MARK)
        .expect("a brief ends with its request");
    Ok(format!(
        "{head}{REPAIR_MARK}{}{REPAIR_ASK}{REQUEST_MARK}{request}",
        cut_bytes(lines, MOST_REPAIR_BYTES)
    ))
}

/// The check's refusal in a repair `brief` ([`repair_brief`]), whole and
/// first, for the top of the agent's rules (M5 on lamp-ee17, #8651: a draft
/// refused three times as speaking on its own was never changed, as the
/// agent read rules.md's last line and the request, and the refusal sat in
/// the middle). `None` for a first brief.
pub fn repair_lead(brief: &str) -> Option<String> {
    let (_, after) = brief.split_once(REPAIR_MARK)?;
    let (lines, _) = after.split_once(REPAIR_ASK)?;
    Some(format!(
        "FIX THIS FIRST. {REPAIR_MARK}{lines}{}",
        REPAIR_ASK.trim_end()
    ))
}

/// Why a made skill is not kept, in the lamp's words for the journal (the
/// person hears [`plain_reason`]'s, or the model's own `cannot:`
/// sentence); and when the lamp's check refused it, the check's lines for
/// a repair ([`check_lines`]), never said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused(pub String, pub Option<String>);

impl Refused {
    pub(crate) fn new(why: impl Into<String>) -> Self {
        Self(why.into(), None)
    }
}

/// The two files of a made skill, as the model wrote them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Files {
    pub toml: String,
    pub card: String,
    /// What was asked and isn't in it, as the model's [`LEFT_OUT`] line
    /// outside the blocks said it: told with what it does.
    pub left_out: Option<String>,
    /// Its code, with [`SCRIPTS_ENVIRONMENT`] on: each file's path, under
    /// [`SCRIPTS_FOLDER`], and its text, in the order written. None off.
    pub scripts: Vec<(String, String)>,
    /// Its light shows (#7245), with [`ASKS_ENVIRONMENT`] on: each file's
    /// path, `shows/NAME.toml`, and its text. None off.
    pub shows: Vec<(String, String)>,
}

/// Whether `path` is a made skill's script as it may be written: under
/// [`SCRIPTS_FOLDER`], one or two names deep, each name of ASCII letters,
/// digits, `-`, `_` and `.`, never beginning with a dot (so never `..`), and
/// the file ending as one of [`SCRIPT_ENDINGS`].
fn script_path_ok(path: &str) -> bool {
    let Some(rest) = path.strip_prefix(SCRIPTS_FOLDER) else {
        return false;
    };
    let names: Vec<&str> = rest.split('/').collect();
    let named = |name: &&str| {
        !name.is_empty()
            && !name.starts_with('.')
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    rest.len() <= MOST_SCRIPT_PATH_BYTES
        && (1..=2).contains(&names.len())
        && names.iter().all(named)
        && rest
            .rsplit_once('.')
            .is_some_and(|(_, ending)| SCRIPT_ENDINGS.contains(&ending))
}

/// Whether `text` is a made skill's script as it may be kept: plain text,
/// no control character but a tab or a line's end, and no format character
/// ([`is_format`]), which could make what is shown differ from what runs.
fn script_text_ok(text: &str) -> bool {
    text.chars()
        .all(|c| (!c.is_control() || c == '\n' || c == '\t') && !is_format(c))
}

/// A made skill's code refused for its form: [`SCRIPTS_NOT_HELD`] said, and
/// `what` with [`SCRIPTS_ONLY`] told the repair; `what`, a fixed phrase,
/// journaled.
fn scripts_not_held(what: &str) -> Refused {
    eprintln!("lamp-voice: a made skill's code isn't held: {what}");
    Refused(
        SCRIPTS_NOT_HELD.into(),
        Some(format!("The lamp refused its code: {what}. {SCRIPTS_ONLY}")),
    )
}

/// What follows `word` at the start of `line`, in any case.
fn after_word<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    line.get(..word.len())
        .filter(|head| head.eq_ignore_ascii_case(word))
        .map(|_| &line[word.len()..])
}

/// Whether the model's answer is its word that no made skill can do what
/// was asked ([`CANNOT`], and no fenced block): its reason is the model's
/// own words, which may echo the person's, so it is told to the person and
/// never journaled ([`MODELS_CANNOT_JOURNALED`]; Second's HOLD on #5985).
pub fn says_cannot(answer: &str) -> bool {
    after_word(answer.trim_start(), CANNOT).is_some() && !answer.contains("```")
}

/// What the journal says in place of the model's own `cannot:` reason.
pub const MODELS_CANNOT_JOURNALED: &str =
    "the lamp's model said no made skill can do it (its reason told, not journaled)";

/// Why a make failed, as the person hears it and the app shows it (the
/// owner, 10 Nov: "when making fails I hear no reason from the lamp, nor in
/// the app"): plain words and what to try, never a file's or a part's
/// name. What exactly was refused is the journal's and the repair's.
pub const MODEL_CUT_OFF: &str =
    "the lamp's model stopped before it finished writing it; try asking again";
/// An answer that isn't a skill's two files.
pub const NOT_A_SKILLS_FORM: &str =
    "the lamp's model didn't write it in a skill's form; try asking again";
/// A `skill.toml` that isn't TOML ([`unreadable`]).
pub const NOT_READABLE: &str =
    "the lamp's model wrote it in a form the lamp can't read; try asking again";
/// Refused by `lamp-skills pack` ([`pack`]).
pub const NOT_PASSED: &str = "it didn't pass the lamp's own check of what a skill may do; try \
                              again, maybe more simply";

/// The lamp's model gave no answer.
pub const MODEL_SILENT: &str = "the lamp's model didn't answer";
/// The lamp's model gave back the maker's own example.
pub const EXAMPLE_GIVEN_BACK_WHY: &str =
    "the lamp's model gave back its own example, not what was asked; try asking again";
/// The lamp couldn't write, check or keep what was made: its own fault,
/// never the person's ask.
pub const NOT_KEPT_HERE: &str = "the lamp couldn't keep it";
pub const NOT_CHECKED: &str = "the lamp couldn't check it";
pub const NOT_CHECKED_IN_TIME: &str = "the lamp couldn't check it in time";

/// What the person hears of a make the lamp's check refused after the
/// repairs were used up, or that couldn't be said plainly (the owner, 11
/// Nov: makes failed "with reasons nobody understands"): one thing to ask,
/// never the check's words.
pub const NOT_MADE_TRY: &str =
    "I couldn't make that one. Try asking for one thing, like 'say hello when I sit down'.";
/// What the person hears when the lamp couldn't keep what it made.
pub const NOT_KEPT_TRY: &str = "Something went wrong keeping it. Please try again.";
/// What the person hears when a make handed to the lamp's agent
/// (`LAMP_MAKE_SKILL_AGENT`) failed on the agent's side, never their ask
/// ([`crate::make_skill_agent::not_made_try`]): lamp-tasks makes one at a
/// time (`busy`), the agent gave no answer within its 90 s, or its run
/// failed. Never [`NOT_MADE_TRY`]'s tip to ask for one thing, which is
/// about the ask.
pub const AGENT_BUSY_TRY: &str = "The lamp's agent is busy; ask me again in a minute.";
pub const AGENT_LATE_TRY: &str = "The lamp's agent didn't answer in time; try again.";
pub const AGENT_FAILED_TRY: &str = "The lamp's agent couldn't make it just now; try again.";
/// The lamp has no agent to hand the make to after all (no `lamp` target
/// in its tasks part): what is missing, never "try again", which can't
/// help (El's P3 on #7243).
pub const AGENT_MISSING: &str =
    "I couldn't make that one: this lamp has no agent set up to make it.";
/// The agent's lines, each said whole as it is.
const AGENT_TRIES: [&str; 4] = [
    AGENT_BUSY_TRY,
    AGENT_LATE_TRY,
    AGENT_FAILED_TRY,
    AGENT_MISSING,
];

/// The reasons [`plain_reason`] gives as they are: the model's silence or
/// cut, said plainly with what to try.
const PLAIN_REASONS: [&str; 5] = [
    MODEL_CUT_OFF,
    MODEL_SILENT,
    NOT_READY_LINE,
    NOTHING_READS,
    NOT_TRIED_LINE,
];

/// What the person is told, at once, when lamp-tasks says a make on the
/// lamp's agent can't start because Harness or the gateway isn't ready yet
/// (`not_ready`, #7245): never a silent failure.
pub const NOT_READY_LINE: &str = "I'm still getting ready. Give me a minute and ask me again.";

/// Why a make failed, as the person hears it and the app shows it: the
/// lamp's own reason `why` (never the model's `cannot:` sentence, which
/// is already the person's words and goes as it is) in everyday words.
/// What it can't do yet ([`CANT_YET`]), that they already have it
/// ([`ALREADY_HAVE`]), words that would start another skill
/// ([`words_taken`]), the model's silence or cut, the lamp's agent's own
/// failure ([`AGENT_BUSY_TRY`] and the two beside it) and a name with no
/// free one left go as they are; the lamp failing to write, check or keep it is
/// [`NOT_KEPT_TRY`]; any other (the check's refusal, a skill that couldn't
/// be said plainly, a form the lamp can't read, each with its repairs used
/// up) is [`NOT_MADE_TRY`]. The detailed reason stays in the journal.
pub fn plain_reason(why: &str) -> String {
    let why = why.trim();
    if why.starts_with(CANT_YET)
        || why.starts_with(ALREADY_HAVE)
        || why.starts_with(NAME_TAKEN_HEAD)
        || their_ask(why)
        || [NOT_MADE_TRY, NOT_KEPT_TRY, TOLD_ONLY_TRY].contains(&why)
        || AGENT_TRIES.contains(&why)
        || PLAIN_REASONS.contains(&why)
        || crate::make_no_cannot::said_as_is(why)
        || why == UNRELATED
        || why.starts_with(SAY_TOO_LONG)
        || why.starts_with(REMIND_TOO_LONG)
        || (crate::make_no_asks::on() && words_taken(why))
    {
        return why.to_owned();
    }
    if [NOT_KEPT_HERE, NOT_CHECKED, NOT_CHECKED_IN_TIME].contains(&why) {
        return NOT_KEPT_TRY.to_owned();
    }
    // A trigger's skill whose code would speak on its own (#8610), its
    // repairs used up: why, plainly, once.
    if why == SPEAKS_ON_ITS_OWN {
        return TOLD_ONLY_TRY.to_owned();
    }
    NOT_MADE_TRY.to_owned()
}

/// How the reason begins when no free name is left ([`free_name`]).
const NAME_TAKEN_HEAD: &str = "a skill called ";

/// What the lamp says of a skill it couldn't make, by voice or from the
/// app: a whole line of its own ([`CANT_YET`], [`ALREADY_HAVE`],
/// [`NOT_MADE_TRY`], [`NOT_KEPT_TRY`]) as it is, or "I couldn't make
/// that:" and why, ending as a sentence (#5977). `why` is
/// [`plain_reason`]'s, or the model's own `cannot:` sentence with what to
/// ask instead.
pub fn not_made_line(why: &str) -> String {
    let why = why.trim();
    // What it can't do yet is said as itself (#6066), as are the lines
    // whole already.
    if why.starts_with(CANT_YET)
        || why.starts_with(ALREADY_HAVE)
        || their_ask(why)
        || [
            NOT_MADE_TRY,
            NOT_KEPT_TRY,
            NOT_READY_LINE,
            NOT_TRIED_LINE,
            TOLD_ONLY_TRY,
        ]
        .contains(&why)
        || AGENT_TRIES.contains(&why)
        || crate::make_no_cannot::said_as_is(why)
    {
        return match why.ends_with(['.', '!', '?']) {
            true => why.to_owned(),
            false => format!("{why}."),
        };
    }
    if why.ends_with(['.', '!', '?']) {
        format!("{NOT_MADE_HEAD} {why}")
    } else {
        format!("{NOT_MADE_HEAD} {why}.")
    }
}

/// How [`not_made_line`] begins.
pub const NOT_MADE_HEAD: &str = "I couldn't make that:";

/// The two files of the model's answer: exactly one fenced block named
/// `skill.toml` and one named `SKILL.md` (its info string's last word, in
/// any case, or its language, `toml` or `md`; a bare fence by what it
/// holds, [`fenced`]), and no other fenced block but, with
/// [`SCRIPTS_ENVIRONMENT`] on, its code (`scripts/NAME`, [`script_path_ok`],
/// plain text, within [`MOST_SCRIPTS`] and [`MOST_SCRIPTS_BYTES`]); each at
/// most [`MOST_FILE_BYTES`]. A block left open is the model cut off
/// ([`MODEL_CUT_OFF`]): the lamp's own maker closes one left open at the
/// end of an answer that ended whole before it comes here
/// ([`open_fence`]).
pub fn files(answer: &str) -> Result<Files, Refused> {
    // The model's word that no made skill can do what was asked (it can't
    // hear words said, say anything, or keep time by itself): its reason,
    // one sentence to the person with what to ask instead, is the refusal
    // as it is, the app showing it and the voice saying it (#5977), never
    // stood in for by something else and never cut mid-word.
    if says_cannot(answer)
        && let Some(why) = after_word(answer.trim_start(), CANNOT)
    {
        let why = cut_sentences(why, MOST_CANNOT_REASON_CHARS);
        if !why.is_empty() {
            return Err(Refused::new(why));
        }
        return Err(Refused::new("a skill can't do that"));
    }
    let mut toml = None;
    let mut card = None;
    let mut scripts: Vec<(String, String)> = Vec::new();
    let mut shows: Vec<(String, String)> = Vec::new();
    let fenced = fenced(answer);
    for block in fenced.blocks {
        if block.open {
            return Err(Refused::new(MODEL_CUT_OFF));
        }
        if block.body.len() > MOST_FILE_BYTES {
            return Err(Refused::new(
                "the lamp's model wrote more than a skill can hold; try asking for something \
                 simpler",
            ));
        }
        // A file of its code (#6307): only with its switch, and only
        // within its bounds. Off, what the lamp can't do yet, never
        // repaired away.
        if let Named::Script(name) = &block.named {
            if !scripts_on() {
                eprintln!("lamp-voice: a made skill's answer carries code, and its switch is off");
                return Err(Refused::new(cant_yet(CODE_OF_ITS_OWN)));
            }
            if !script_path_ok(name) {
                return Err(scripts_not_held("a file's name or ending"));
            }
            if !script_text_ok(&block.body) {
                return Err(scripts_not_held("a file that isn't plain text"));
            }
            if scripts.iter().any(|(path, _)| path == name) {
                return Err(not_a_skills_form("one of its files twice"));
            }
            scripts.push((name.clone(), block.body));
            if scripts.len() > MOST_SCRIPTS {
                return Err(scripts_not_held("more files than a made skill may carry"));
            }
            if scripts.iter().map(|(_, text)| text.len()).sum::<usize>() > MOST_SCRIPTS_BYTES {
                return Err(scripts_not_held("more code than a made skill may carry"));
            }
            continue;
        }
        // A light show (#7245): only with asks on, a skill a person asks
        // for being the only one lamp-skills plays a show in. Off, a file
        // a made skill can't have, as before.
        if let Named::Show(name) = &block.named {
            if !asks_on() {
                return Err(not_a_skills_form("a file a made skill can't have"));
            }
            if show_name(name).is_none() {
                return Err(shows_not_held("a show's file name"));
            }
            if block.body.len() > MOST_SHOW_BYTES || !script_text_ok(&block.body) {
                return Err(shows_not_held("a show's file too long or not plain text"));
            }
            if shows.iter().any(|(path, _)| path == name) {
                return Err(not_a_skills_form("one of its files twice"));
            }
            shows.push((name.clone(), block.body));
            if shows.len() > MOST_SHOWS {
                return Err(shows_not_held("more shows than a made skill may carry"));
            }
            continue;
        }
        let slot = match block.part() {
            Some(Part::Toml) => &mut toml,
            Some(Part::Card) => &mut card,
            None => return Err(not_a_skills_form("a file a made skill can't have")),
        };
        if slot.replace(block.body).is_some() {
            return Err(not_a_skills_form("one of its files twice"));
        }
    }
    let left_out = fenced.left_out;
    match (toml, card) {
        (Some(toml), Some(card)) => Ok(Files {
            toml,
            card,
            left_out,
            scripts,
            shows,
        }),
        _ => Err(not_a_skills_form("not both of a skill's files")),
    }
}

/// An answer not in a skill's form: said plainly ([`NOT_A_SKILLS_FORM`]),
/// and how, a fixed phrase, journaled.
fn not_a_skills_form(how: &str) -> Refused {
    eprintln!("lamp-voice: a made skill's answer isn't a skill's form: {how}");
    Refused::new(NOT_A_SKILLS_FORM)
}

/// The fence that closes what the answer left open at its end, a line of
/// its own for each block still open; none when every block it opened is
/// closed (a product lamp on 11798, 11 Nov: an answer that ended whole,
/// its last fence never written, was taken for a cut stream).
pub fn open_fence(answer: &str) -> Option<String> {
    fenced(answer).closing
}

/// Which of a made skill's two files a fenced block is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Toml,
    Card,
}

/// A fence's name, from its info string: one of the two files, a file of
/// its code (#6307, `scripts/…` as written, never lowercased), none, or
/// another.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Named {
    Part(Part),
    Script(String),
    /// A light show's file (#7245, `shows/…` as written).
    Show(String),
    Bare,
    Other,
}

/// A fenced block of the model's answer, as it was written.
struct Block {
    named: Named,
    body: String,
    /// The answer ended before its fence closed.
    open: bool,
}

impl Block {
    /// The file it is: as named, or for a fence with no name, `SKILL.md`
    /// when it begins with front matter and `skill.toml` otherwise.
    fn part(&self) -> Option<Part> {
        match &self.named {
            Named::Part(part) => Some(*part),
            Named::Bare if self.body.trim_start().starts_with("---") => Some(Part::Card),
            Named::Bare => Some(Part::Toml),
            Named::Script(_) | Named::Show(_) | Named::Other => None,
        }
    }
}

/// The answer's fenced blocks, in order, its `left out:` line, and the
/// fence that closes what it left open ([`open_fence`]).
struct Fenced {
    blocks: Vec<Block>,
    left_out: Option<String>,
    closing: Option<String>,
}

/// A fence line, indented or not: its mark (a backtick or a tilde), how
/// many (three or more), and its info string, trimmed.
fn fence(line: &str) -> Option<(u8, usize, &str)> {
    let line = line.trim();
    let mark = *line.as_bytes().first()?;
    if mark != b'`' && mark != b'~' {
        return None;
    }
    let run = line.bytes().take_while(|&b| b == mark).count();
    (run >= 3).then(|| (mark, run, line[run..].trim()))
}

/// A fence's name and whether it names a file whole (`skill.toml`,
/// `SKILL.md`) rather than its language (`toml`, `md`, `markdown`): its
/// info string's last word, in any case, a `title=` or quotes and a
/// trailing colon taken off.
fn fence_named(info: &str) -> (Named, bool) {
    let word = info.split_whitespace().last().unwrap_or_default();
    let word = word.rsplit_once('=').map_or(word, |(_, value)| value);
    let word = word
        .trim_matches(|c| matches!(c, '"' | '\'' | '*' | '`'))
        .trim_end_matches(':');
    // A file of its code (#6307), its path as written: held to its form
    // where it is read ([`files`]).
    if word.starts_with(SCRIPTS_FOLDER) {
        return (Named::Script(word.to_owned()), true);
    }
    // A light show's file (#7245), its path as written: held to its form
    // where it is read ([`files`]).
    if word.starts_with(SHOWS_FOLDER) {
        return (Named::Show(word.to_owned()), true);
    }
    let word = word.to_ascii_lowercase();
    match word.as_str() {
        "" => (Named::Bare, false),
        "skill.toml" => (Named::Part(Part::Toml), true),
        "skill.md" => (Named::Part(Part::Card), true),
        "toml" => (Named::Part(Part::Toml), false),
        "md" | "markdown" => (Named::Part(Part::Card), false),
        _ => (Named::Other, false),
    }
}

/// The answer read as fenced blocks. A block closes on a fence of its own
/// mark, at least as long, with no info string, or on one at the end of
/// its last line (`At ten it dims.```"`). A fence naming the other file
/// whole (`SKILL.md` in `skill.toml`), or any named fence in `skill.toml`,
/// closes it and opens that one; in `SKILL.md` another named fence opens a
/// block within it, closed by the next bare fence, kept as its words.
fn fenced(answer: &str) -> Fenced {
    let mut blocks = Vec::new();
    let mut left_out = None;
    // The block open now: its mark, its run, and how many blocks within
    // it are open.
    let mut open: Option<(Block, u8, usize, usize)> = None;
    let mut lines = answer.lines();
    let mut again = None;
    while let Some(line) = again.take().or_else(|| lines.next()) {
        let Some((mut block, mark, run, mut depth)) = open.take() else {
            match fence(line) {
                Some((mark, run, info)) => {
                    let block = Block {
                        named: fence_named(info).0,
                        body: String::new(),
                        open: true,
                    };
                    open = Some((block, mark, run, 0));
                }
                None => {
                    if let Some(what) = after_word(line.trim_start(), LEFT_OUT)
                        && !what.trim().is_empty()
                    {
                        left_out = Some(cut_chars(what, MOST_CANNOT_CHARS));
                    }
                }
            }
            continue;
        };
        let mut closed = false;
        match fence(line) {
            Some((_, _, "")) if depth > 0 => {
                depth -= 1;
                block.body.push_str(line);
                block.body.push('\n');
            }
            Some((this, length, "")) if this == mark && length >= run => closed = true,
            Some((_, _, info)) if !info.is_empty() && depth == 0 => {
                let (name, whole) = fence_named(info);
                // A file of its code always begins a block of its own, so
                // it is refused with its switch off, never kept as words.
                let other_file = (whole && matches!(name, Named::Part(_)) && name != block.named)
                    || matches!(name, Named::Script(_) | Named::Show(_));
                if other_file || block.named == Named::Part(Part::Toml) {
                    closed = true;
                    again = Some(line);
                } else {
                    depth += 1;
                    block.body.push_str(line);
                    block.body.push('\n');
                }
            }
            Some((_, _, info)) if !info.is_empty() => {
                depth += 1;
                block.body.push_str(line);
                block.body.push('\n');
            }
            _ => {
                let end = String::from_utf8(vec![mark; run]).unwrap_or_default();
                match line.trim_end().strip_suffix(end.as_str()) {
                    Some(before) if depth == 0 && !before.trim().is_empty() => {
                        block.body.push_str(before);
                        block.body.push('\n');
                        closed = true;
                    }
                    _ => {
                        block.body.push_str(line);
                        block.body.push('\n');
                    }
                }
            }
        }
        if closed {
            block.open = false;
            blocks.push(block);
        } else {
            open = Some((block, mark, run, depth));
        }
    }
    let closing = match open {
        // A bare fence alone at the very end (a closing fence written
        // twice) opens nothing.
        Some((block, ..)) if block.named == Named::Bare && block.body.trim().is_empty() => None,
        Some((block, mark, run, depth)) => {
            blocks.push(block);
            let end = String::from_utf8(vec![mark; run]).unwrap_or_default();
            Some(vec![end; depth + 1].join("\n"))
        }
        None => None,
    };
    Fenced {
        blocks,
        left_out,
        closing,
    }
}

/// What a made skill asks to use: within [`capped`]'s bounds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Uses {
    pub light: bool,
    pub body: bool,
    pub topics: Vec<String>,
    /// Its voice: only a skill written in the app ([`Written`]), whose
    /// call's answer is the person's instructions for the model; one that
    /// reads a linked service to its owner ([`Uses::reads`]); or one whose
    /// one `say` step is its exact words, said as written (#6062,
    /// [`say_text`]).
    pub speak: bool,
    /// The linked service it reads to the owner alone, by its code, with
    /// [`READS_ENVIRONMENT`] on (#5288): never one it writes to.
    pub reads: Vec<String>,
    /// It may send a short text to the person's phone (`messages`): an
    /// outbound step, named when it is said back (#6066).
    pub messages: bool,
    /// It may see the camera's picture (`camera`, or format 1's `look`):
    /// named when it is said back (#6066).
    pub camera: bool,
    /// It may know whether a face is one the lamp knows (`known_faces`).
    pub known_faces: bool,
    /// Its note is told who is at the lamp (`who`).
    pub who: bool,
    /// The actions part's functions it may call by name (`actions`).
    pub actions: Vec<String>,
    /// It may set light and volume ceilings (`output_limits`).
    pub output_limits: bool,
    /// The linked services it writes to, by code, with
    /// [`WRITES_ENVIRONMENT`] on (#6066): each write waits for the
    /// person's yes.
    pub writes: Vec<String>,
    /// Where its writes go, every recipient or place, for the say-back and
    /// the app's list ("sends to …").
    pub sends_to: Vec<String>,
    /// It runs code of its own (#6307, with [`SCRIPTS_ENVIRONMENT`] on): a
    /// `task` step and its `scripts/`, put on only on the person's yes.
    pub code: bool,
    /// What its code may use on the lamp, its `grants` ([`GRANTS`]), each
    /// named when it is said back.
    pub grants: Vec<String>,
    /// Its one task is the lamp's agent's to do itself, its `run` the
    /// lamp's own ([`crate::make_no_cannot::RUN`], with
    /// `LAMP_MAKE_NO_CANNOT` on): said back as a task for the agent
    /// ([`agent_said`]), and never on at once with no yes kept: with
    /// `LAMP_MAKE_NO_ASKS` on at once by its yes's own path
    /// (`crate::make_skill_local::agent_task_on_at_once`, #8079).
    pub agent_task: bool,
    /// How often a watch on outside data runs on the lamp's clock, said
    /// after "Every" ("90 minutes", [`clock_watch`]), for one said as a
    /// watch ([`watch_said`], #8079); none for any other skill. Said in the
    /// one line of a make put on with no read-back
    /// (`crate::make_no_asks::put_on`; #8706's row on lamp-c0a4, 30 Nov:
    /// "Made bitcoin price watch. It uses the internet, and I tried it.").
    pub every: Option<String>,
}

/// The topics that are what the microphone hears: words, its name, the
/// sounds' classes. A skill reading one is said back as listening (#6066).
const MICROPHONE_TOPICS: [&str; 3] = ["voice/heard", "name/heard", "ears/classes"];

impl Uses {
    /// In plain words: "its light and its head", "whether someone is at the
    /// desk".
    pub fn spoken(&self) -> String {
        let mut parts = Vec::new();
        if self.speak {
            parts.push("its voice".to_owned());
        }
        if !self.reads.is_empty() {
            let names: Vec<&str> = self.reads.iter().map(|code| service_name(code)).collect();
            parts.push(format!("reading your {}", names.join(" and ")));
        }
        if self.light {
            parts.push("its light".to_owned());
        }
        if self.body {
            parts.push("its head and arm".to_owned());
        }
        if self.camera {
            parts.push("the camera".to_owned());
        }
        if self.listens() {
            parts.push("the microphone".to_owned());
        }
        if self.messages {
            parts.push("messages to your phone".to_owned());
        }
        if !self.writes.is_empty() {
            let names: Vec<&str> = self.writes.iter().map(|code| service_name(code)).collect();
            parts.push(format!(
                "your {}, sending to {}",
                names.join(" and "),
                self.sends_to.join(", ")
            ));
        }
        if self.known_faces {
            parts.push("whether it knows a face".to_owned());
        }
        if self.who {
            parts.push("who is at the lamp".to_owned());
        }
        if self.output_limits {
            parts.push("limits on its light and volume".to_owned());
        }
        if self.code && self.agent_task {
            parts.push(match grants_plainly(&self.grants) {
                Some(grants) => format!("a task for the lamp's agent that may use {grants}"),
                None => "a task for the lamp's agent".to_owned(),
            });
        } else if self.code {
            parts.push(match grants_plainly(&self.grants) {
                Some(grants) => format!("code of its own that may use {grants}"),
                None => "code of its own".to_owned(),
            });
        }
        for action in &self.actions {
            parts.push(format!("its action {}", named(action)));
        }
        for topic in &self.topics {
            parts.push(
                match topic.as_str() {
                    "voice/state" => "whether it is talking",
                    "room/presence" => "whether someone is at the desk",
                    FACES_TOPIC => "whether it sees a face",
                    STOOD_UP_TOPIC => "someone getting up from the desk",
                    CLOCK_TOPIC => "the time of day",
                    other => other,
                }
                .to_owned(),
            );
        }
        match parts.as_slice() {
            [] => "nothing".to_owned(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        }
    }

    /// Whether it reads what the microphone hears ([`MICROPHONE_TOPICS`]).
    pub fn listens(&self) -> bool {
        self.topics
            .iter()
            .any(|topic| MICROPHONE_TOPICS.contains(&topic.as_str()))
    }

    fn json(&self) -> Value {
        let mut uses = json!({"light": self.light, "body": self.body, "topics": self.topics, "speak": self.speak});
        // One read as its code, as an entry kept before #6066 reads; more
        // as a list (Thirteen's P3 on #6103).
        match self.reads.as_slice() {
            [] => {}
            [service] => uses["reads"] = json!(service),
            services => uses["reads"] = json!(services),
        }
        // The grants beyond the light, the body and the voice, only when
        // given, so an entry kept before #6066 reads the same.
        for (key, given) in [
            ("messages", self.messages),
            ("camera", self.camera),
            ("known_faces", self.known_faces),
            ("who", self.who),
            ("output_limits", self.output_limits),
        ] {
            if given {
                uses[key] = json!(true);
            }
        }
        if !self.actions.is_empty() {
            uses["actions"] = json!(self.actions);
        }
        // Where it sends, for the app's list ("sends to …", #6066).
        if !self.writes.is_empty() {
            uses["writes"] = json!(self.writes);
            uses["sends_to"] = json!(self.sends_to);
        }
        // Its code and what it may use (#6307), only when it has code.
        if self.code {
            uses["code"] = json!(true);
            uses["grants"] = json!(self.grants);
        }
        // A task for the lamp's agent (`LAMP_MAKE_NO_CANNOT`), only then.
        if self.agent_task {
            uses["agent_task"] = json!(true);
        }
        // A watch's while (#8079), only for one.
        if let Some(every) = &self.every {
            uses["every"] = json!(every);
        }
        uses
    }

    /// What [`Uses::json`] wrote, read back.
    fn of_json(uses: &Value) -> Self {
        let strings = |key: &str| -> Vec<String> {
            uses[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        };
        Self {
            light: uses["light"] == true,
            body: uses["body"] == true,
            topics: strings("topics"),
            speak: uses["speak"] == true,
            reads: match uses["reads"].as_str() {
                Some(service) => vec![service.to_owned()],
                None => strings("reads"),
            },
            messages: uses["messages"] == true,
            camera: uses["camera"] == true,
            known_faces: uses["known_faces"] == true,
            who: uses["who"] == true,
            actions: strings("actions"),
            output_limits: uses["output_limits"] == true,
            writes: strings("writes"),
            sends_to: strings("sends_to"),
            code: uses["code"] == true,
            grants: strings("grants"),
            agent_task: uses["agent_task"] == true,
            every: uses["every"].as_str().map(str::to_owned),
        }
    }
}

/// A made skill's code's grants in plain words ([`GRANTS`]), "the camera
/// and its light"; none for no grant. A name not in [`GRANTS`] is said as
/// its name, though [`capped`] never keeps one.
fn grants_plainly(grants: &[String]) -> Option<String> {
    let said: Vec<String> = grants
        .iter()
        .map(|grant| {
            if let Some((code, write)) = service_grant(grant) {
                let service = code.replace('_', " ");
                return if write {
                    format!("sending with your {service}, each send only on your yes")
                } else {
                    format!("reading your {service}")
                };
            }
            GRANTS
                .iter()
                .find(|(name, _)| name == grant)
                .map_or_else(|| named(grant).to_owned(), |(_, said)| (*said).to_owned())
        })
        .collect();
    (!said.is_empty()).then(|| and_list(&said))
}

/// What the say-back of a skill with code of its own says of it (#6307),
/// after its manners: who wrote its code and what it may use, then
/// [`RUNS_AFTER_YES`]. What must be heard whole before the person's yes is
/// taken (`crate::skill_write_yes`). Code that goes on at once
/// ([`grants_go_on_at_once`]) has no wait, so it ends on what it may use.
pub fn code_said(grants: &[String]) -> String {
    code_said_as(grants, grants_go_on_at_once(grants))
}

/// [`code_said`], `at_once` whether it goes on at once
/// ([`code_goes_on_at_once`]): then with no [`RUNS_AFTER_YES`].
pub fn code_said_as(grants: &[String], at_once: bool) -> String {
    let uses = grants_plainly(grants).unwrap_or_else(|| "nothing of the lamp's".to_owned());
    let waits = if at_once { "" } else { RUNS_AFTER_YES };
    format!(" The lamp's model wrote its code, and that code may use {uses}.{waits}")
}

/// How the say-back of a task for the lamp's agent ends, as a skill's
/// `do.task` read back does (`crate::skill_task_yes::line`).
pub const RUNS_ONCE_AGREED: &str = " It runs only once you agree.";

/// What the say-back of a made task for the lamp's agent
/// (`LAMP_MAKE_NO_CANNOT`, [`Uses::agent_task`]) says after what it does,
/// in place of [`code_said`]: that the agent does it, every grant in plain
/// words (`crate::skill_task_yes::uses_said`), and [`RUNS_ONCE_AGREED`].
/// What must be heard whole before the person's yes; never on at once.
pub fn agent_said(grants: &[String]) -> String {
    format!(
        " The lamp's agent does it, and {}.{RUNS_ONCE_AGREED}",
        crate::skill_task_yes::uses_said(grants)
    )
}

/// Whether the made `table` is a task for the lamp's agent: with
/// `LAMP_MAKE_NO_CANNOT` on, or a make of what only the internet tells
/// (`LAMP_TASK_NET`, [`crate::make_no_cannot::agent_tasks_made`]), a
/// `do.task` step whose `run` is the lamp's own
/// [`crate::make_no_cannot::RUN`]. Off, never.
fn agent_task(table: &toml::Table) -> bool {
    crate::make_no_cannot::agent_tasks_made()
        && AGENT_SCRIPT.with(|ours| ours.get()).unwrap_or(true)
        && table
            .get("do")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|step| step.get("task"))
            .any(|task| {
                task.get("run").and_then(toml::Value::as_str) == Some(crate::make_no_cannot::RUN)
            })
}

thread_local! {
    /// While [`keep_asked`] keeps a model's answer: whether its code is the
    /// lamp's own agent script alone ([`agent_script_only`]). None outside
    /// it, where a table alone is read as before.
    static AGENT_SCRIPT: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether a made skill's `scripts` are exactly the lamp's own
/// [`crate::make_no_cannot::RUN`], byte for byte its
/// [`crate::make_no_cannot::SCRIPT`], or the text it had before #8079
/// ([`crate::make_no_cannot::SCRIPT_BEFORE_8079`]), which a task kept
/// before then still carries (Reviewer-four's P2 on #8706): only then is a
/// `do.task` running it a task for the lamp's agent; real code the model
/// wrote at that path, one byte off both, is the model's code (El's P2 on
/// #7261).
pub(crate) fn agent_script_only(scripts: &[(String, String)]) -> bool {
    matches!(
        scripts,
        [(path, text)] if path == crate::make_no_cannot::RUN
            && (text == crate::make_no_cannot::SCRIPT
                || text == crate::make_no_cannot::SCRIPT_BEFORE_8079)
    )
}

thread_local! {
    /// While a make on a gateway agent with its own way out for a `net` run
    /// is checked (#7742, `make_skill_local`'s hand-over with
    /// `skill_task_yes::gateway_net_on`): whether its own code may be
    /// granted `net`, as its script then reaches the public web from its
    /// own skill-start fence. Off everywhere else.
    static NET_CODE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether [`NET_CODE`] is on on this thread.
fn net_code_here() -> bool {
    NET_CODE.with(std::cell::Cell::get)
}

/// [`net_code_here`], for another module's tests.
#[cfg(test)]
pub(crate) fn net_code_here_for_tests() -> bool {
    net_code_here()
}

/// [`NET_CODE`] on for as long as it lives, then as it was.
pub(crate) struct NetCode(bool);

impl NetCode {
    pub(crate) fn on() -> Self {
        Self(NET_CODE.with(|kept| kept.replace(true)))
    }
}

impl Drop for NetCode {
    fn drop(&mut self) {
        NET_CODE.with(|kept| kept.set(self.0));
    }
}

/// [`AGENT_SCRIPT`] set for as long as it lives, then as it was.
struct AgentScript(Option<bool>);

impl AgentScript {
    fn set(ours: bool) -> Self {
        Self(AGENT_SCRIPT.with(|kept| kept.replace(Some(ours))))
    }
}

impl Drop for AgentScript {
    fn drop(&mut self) {
        AGENT_SCRIPT.with(|kept| kept.set(self.0));
    }
}

/// A linked service a made skill may read, as the person hears it.
pub(crate) fn service_name(code: &str) -> &str {
    lamp_services::spoken::name(code)
}

/// The linked services a made skill reads that aren't linked now: for the
/// app's finished make, `[{"code", "name"}]` (its `needs_link`), and the
/// voice's [`needs_link_ask`]. `linked` gives the codes linked now
/// (`crate::services::linked_codes`), asked only for a skill that reads
/// one. Either Gmail code is linked by the other, as `lamp-services`
/// reads it. Empty when nothing is missing; `None` when it can't be told,
/// and nothing is said of it.
pub fn needs_link(uses: &Uses, linked: impl FnOnce() -> Option<Vec<String>>) -> Option<Vec<Value>> {
    // A task for the lamp's agent (`LAMP_MAKE_NO_CANNOT`) reads and sends
    // with its service grants: each one's service is asked for too.
    let mut reads = uses.reads.clone();
    if uses.agent_task {
        for (code, _) in uses.grants.iter().filter_map(|grant| service_grant(grant)) {
            if !reads.iter().any(|read| read == code) {
                reads.push(code.to_owned());
            }
        }
    }
    if reads.is_empty() {
        return Some(Vec::new());
    }
    let linked = linked()?;
    // Every read not linked now, each asked for (Thirteen's P3 on #6103).
    let needs = reads
        .iter()
        .filter(|code| {
            let alike = |linked: &str| {
                linked == code.as_str()
                    || matches!(
                        (code.as_str(), linked),
                        ("gmail", "gmail-app") | ("gmail-app", "gmail")
                    )
            };
            !linked.iter().any(|linked| alike(linked))
        })
        .map(|code| json!({"code": code, "name": service_name(code)}))
        .collect();
    Some(needs)
}

/// What the voice's model is asked to tell of [`needs_link`]'s services,
/// in its own words and the conversation's language, never a fixed
/// English sentence the lamp says as it is (the owner, 10 Nov: "đồng bộ
/// luôn", as the `cannot:` reason is the model's own): that the skill
/// starts once they are linked in the app: open this lamp, then Settings, then Linked accounts.
/// The services themselves go with it as `needs_link`. None with none.
pub fn needs_link_ask(needs: &[Value]) -> Option<String> {
    let names: Vec<&str> = needs
        .iter()
        .filter_map(|need| need["name"].as_str())
        .collect();
    if names.is_empty() {
        return None;
    }
    let (names, are) = (
        names.join(" and "),
        if names.len() == 1 { "is" } else { "are" },
    );
    Some(format!(
        "Then tell the person, in your own words and in the language of the conversation, \
         that the skill will start once {names} {are} linked in the app: open this lamp, then \
         Settings, then Linked accounts (needs_link)."
    ))
}

/// A made skill's `skill.toml` taken as one may be written: installable,
/// with a version, and no function for the model (`tool`): it runs by
/// itself. Since #6066 (the first builder's rule: a skill a person makes on
/// their own lamp may do whatever the lamp can do) its `[permissions]` and
/// `[ask]` are whatever `lamp-skills` takes for an installable skill: the
/// light, the body, the voice, any topic, messages, the camera, known
/// faces, actions, and with [`READS_ENVIRONMENT`] on a linked service's
/// reads. What it may declare and do is `lamp-skills pack`'s check after,
/// which refuses a core grant, a write to a service or a step its runtime
/// doesn't have. Only #6062's say stays this cap's: one say step, its
/// words. What it does is then said back whole ([`plainly`]), any outbound
/// step, the camera and the microphone named.
pub fn capped(text: &str) -> Result<(String, Uses), Refused> {
    capped_with(text, reads_on())
}

/// [`capped`], with a made skill's reads on or off ([`READS_ENVIRONMENT`]).
pub fn capped_with(text: &str, reads: bool) -> Result<(String, Uses), Refused> {
    let table: toml::Table = toml::from_str(text).map_err(unreadable)?;
    let held = if table.contains_key("tool") {
        Err(Refused::new(
            "it would run only when called on, and a made skill runs by itself; try saying when \
             it should run, like 'when I come to my desk'",
        ))
    } else {
        held(&table, false, reads)
    };
    // Its lines go back to the model as the check's do (the owner, 10 Nov:
    // "re-run it yourself until it works"): the lamp's own reason, and
    // what a made skill may have.
    held.map_err(|Refused(why, lines)| {
        // What the lamp can't do yet is said, never repaired away.
        if why.starts_with(CANT_YET) {
            return Refused(why, None);
        }
        // A write's own repair lines (#6066), its check's words.
        if let Some(lines) = lines {
            return Refused(why, Some(lines));
        }
        let read = if reads { CAPPED_OR_READ } else { "" };
        let lines = format!("The lamp refused it: {why}. {CAPPED_ONLY}{read}");
        Refused(why, Some(lines))
    })
}

/// Why a made skill with `asks` is refused ([`held`]).
pub const MADE_ASKS: &str = "it gives asks, the phrases that call a skill, which only a skill from the Store or your computer gives; leave asks out";

/// What a repair is told when [`capped`] refused.
const CAPPED_ONLY: &str = "kind = \"installable\", version = \"1.0.0\", no [tool]; \
                           [permissions] as its steps and trigger use them: light, body, speak \
                           (speak for a say step, cue = \"hum\" or a read), topics its \
                           trigger's, any other a skill may declare; a say is one \
                           say = { text = \"the exact words\" }, in the request's language";

/// The most of a made skill's say text ([`say_text`]), in characters: about
/// 20 seconds of speech at the voice's ~15 a second, the longest line the
/// speech cache keeps (`say::tts_cache::MOST_FRAMES`). 120 from #6062 (10
/// Nov), set as one or two short sentences said back within
/// [`MOST_PLAIN_CHARS`]; 300 since #7245 (the owner, 19 Nov: 120 came
/// quickly in Vietnamese, and a longer say was refused with a reason that
/// never named its length). Said back whole in the description, its own
/// room beside what else the skill does ([`MOST_SAY_PLAIN_CHARS`]), and in
/// the spoken "I made" line as much as fits ([`on_line`]); past it,
/// [`say_too_long`] tells by how much. Under it, [`most_say_text_bytes`].
pub const MOST_SAY_TEXT_CHARS: usize = 300;

/// The most bytes of a made skill's say text: what both routes carry
/// whole, the say service's [`crate::say::MOST_WORDS_BYTES`] (900) and, on
/// the live route, a written turn's `lamp_gemini::wire::MAX_NOTE_BYTES`
/// (1,024) less the frame of a made say ([`crate::say::made_turn`]), about
/// 730 (Heron's P3 on #7977). 300 Vietnamese letters as written, about 1.4
/// bytes each, are about 410; only words dense in three- or four-byte
/// letters get there, and they are told so with the bytes.
pub fn most_say_text_bytes() -> usize {
    crate::say::MOST_WORDS_BYTES
        .min(lamp_gemini::wire::MAX_NOTE_BYTES - crate::say::made_turn("").len())
}

/// How [`say_too_long`]'s reason begins: said to the person as it is
/// ([`plain_reason`]), with its numbers.
const SAY_TOO_LONG: &str = "what it would say is too long, ";

/// How [`remind_too_long`]'s reason begins, said as [`SAY_TOO_LONG`]'s is.
const REMIND_TOO_LONG: &str = "what its reminder would say is too long, ";

/// The most of a remind step's words, in characters and in bytes:
/// lamp-skills' own (`lamp_skills::remind::MOST_WORDS_CHARS` and
/// `MOST_WORDS_BYTES`, the schedule's 300 bytes; held equal by its test),
/// checked here too so a reminder too long is told as that when it is
/// made (Twelve's P3 on #7977), never only refused when lamp-skills packs it.
pub const MOST_REMIND_WORDS_CHARS: usize = 120;
pub const MOST_REMIND_WORDS_BYTES: usize = 300;

/// `text`'s words past `most_chars` characters or `most_bytes` bytes, told
/// with `head` and the numbers; none within both.
fn too_long(head: &str, text: &str, most_chars: usize, most_bytes: usize) -> Option<String> {
    let chars = text.chars().count();
    if chars > most_chars {
        return Some(format!(
            "{head}{chars} characters, {} more than the {most_chars} a skill can say at once; \
             try it in fewer words",
            chars - most_chars
        ));
    }
    let bytes = text.len();
    (bytes > most_bytes).then(|| {
        format!(
            "{head}its {chars} characters take {bytes} bytes, {} more than the {most_bytes} \
             the lamp can say at once; try it in fewer words or with fewer symbols",
            bytes - most_bytes
        )
    })
}

/// Why a say step's words are too long to say (#7245), or none: past
/// [`MOST_SAY_TEXT_CHARS`] characters, with how many and how many over; or,
/// within them, past [`most_say_text_bytes`] (only words dense in letters
/// of three or four bytes get there), the bound under the characters the
/// wires need. Never cut: the person's words are said whole or the skill
/// isn't made.
pub fn say_too_long(say: &toml::Value) -> Option<String> {
    let text = say.as_table()?.get("text")?.as_str()?.trim();
    too_long(
        SAY_TOO_LONG,
        text,
        MOST_SAY_TEXT_CHARS,
        most_say_text_bytes(),
    )
}

/// Why a remind step's words are too long (#7977), or none: past
/// [`MOST_REMIND_WORDS_CHARS`] characters or [`MOST_REMIND_WORDS_BYTES`]
/// bytes, as lamp-skills' `remind::plain_words` counts them, trimmed.
pub fn remind_too_long(remind: &toml::Value) -> Option<String> {
    let words = remind.as_table()?.get("words")?.as_str()?.trim();
    too_long(
        REMIND_TOO_LONG,
        words,
        MOST_REMIND_WORDS_CHARS,
        MOST_REMIND_WORDS_BYTES,
    )
}

/// The least cooldown of a made skill that speaks (#6062, the readers' P2a):
/// at most once an hour. [`paced`] sets it when it is missing or shorter.
pub const LEAST_SAY_COOLDOWN_SECS: u64 = 3_600;

/// When a made skill that speaks on the lamp's resting may run (#6062):
/// never at night, 22:00 to 07:00, when nobody may be there to hear it.
/// [`paced`] sets its `during` within these hours.
pub const SAY_HOURS: (&str, &str) = ("07:00", "22:00");

/// Why a say step that isn't its exact words is refused, the person's
/// reason and the repair's.
const SAY_NOT_TEXT: &str = "what it would say isn't its exact words; try saying the words \
                            themselves, like 'Welcome back!'";

/// Why a say step whose words are the make's own marker is refused
/// (lamp-9adf, 18 Nov: "tell me the price of Zorbo coin" kept as a say of
/// "internet: current price of Zorbo coin", read aloud as it stood): a
/// draft the model got wrong, never kept, whatever the switches.
pub const SAY_IS_MARKER: &str = "what it would say is a note for the lamp, not words to say";

/// A Unicode format character (general category Cf): zero-width marks,
/// bidirectional controls and the like (U+200B, U+202E), which
/// [`char::is_control`] doesn't cover (App Only's P2b on #6062).
pub fn is_format(c: char) -> bool {
    matches!(
        c as u32,
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

/// A made skill's `say` step's words (#6062), as [`plainly`] says them: a
/// table with `text` alone, a string of at most [`MOST_SAY_TEXT_CHARS`]
/// characters and [`most_say_text_bytes`] bytes, at least one
/// sentence (as many as fit since #7245: the characters bound how long it
/// speaks), with no double quotes, braces or guillemets (so
/// it reads back quoted, whole), no web address, and no control or format
/// character. The voice says them as written, framed as quoted with no
/// functions (`say::Words::Made`), so they can't instruct anything. A bare
/// note, `{ note }`, a list or anything else is none, so refused.
pub fn say_text(say: &toml::Value) -> Option<String> {
    let table = say.as_table().filter(|table| table.len() == 1)?;
    let text = table.get("text")?.as_str()?.trim();
    let lower = text.to_lowercase();
    let sentences = text
        .split(['.', '!', '?'])
        .filter(|part| !part.trim().is_empty())
        .count();
    let plain = !text.chars().any(|c| {
        c.is_control()
            || is_format(c)
            || matches!(
                c,
                '"' | '“' | '”' | '«' | '»' | '{' | '}' | '`' | '\u{2028}' | '\u{2029}'
            )
    });
    let web = ["://", "www.", "http"]
        .iter()
        .any(|mark| lower.contains(mark));
    let within = text.chars().count() <= MOST_SAY_TEXT_CHARS && text.len() <= most_say_text_bytes();
    (plain && !web && sentences >= 1 && within).then(|| text.to_owned())
}

/// The fields of a say table `lamp-skills pack` takes and a made skill's
/// say drops ([`say_made_plain`]): how urgent it is and when it lapses,
/// which a made skill's one line of its own words never needs.
const SAY_PACK_ONLY: [&str; 2] = ["priority", "expires"];

/// A made skill's `skill.toml` with each say step written in a form
/// `lamp-skills pack` takes but [`say_text`] refuses made the voice's own,
/// `say = { text = "…" }` (#8514; El's run on lamp-ee17, 25 Nov: the
/// agent's draft passed its own `pack` with a `priority`, the voice refused
/// it, and its repair outran the make's time): its `priority` and
/// `expires` taken out ([`SAY_PACK_ONLY`]), and a `text` that is a list of
/// one string made that string. The string is never changed, and nothing
/// is put in; any other form (a list of several lines, a note, `from`)
/// stays as it came, for [`capped`] to refuse with its repair lines, and
/// so do words quoted, braced or with a link, which [`say_text`] still
/// refuses. Each change is one entry taken out ([`field_taken_out`]) or the
/// list's brackets taken from round its string ([`one_line_listed`]), kept
/// only when the text then reads as the same skill with that change alone,
/// as [`tidied`] does. What changed is given back for the one journal
/// line [`keep_asked`] writes ([`SayMadePlain::journal_line`]), never the
/// say's words.
pub fn say_made_plain(text: &str) -> (String, SayMadePlain) {
    let mut done = SayMadePlain::default();
    let Ok(mut table) = toml::from_str::<toml::Table>(text) else {
        return (text.to_owned(), done);
    };
    let mut text = text.to_owned();
    let steps = table
        .get("do")
        .and_then(toml::Value::as_array)
        .map_or(0, Vec::len);
    for index in 0..steps {
        let say: &dyn Fn(&mut toml::Table) -> Option<&mut toml::Table> =
            &|table| say_of(table, index);
        for key in SAY_PACK_ONLY {
            let has = table["do"][index]
                .get("say")
                .and_then(toml::Value::as_table)
                .is_some_and(|say| say.contains_key(key));
            if !has {
                continue;
            }
            if let Some((plain, expected)) = field_taken_out(&text, &table, say, key) {
                text = plain;
                table = expected;
                if !done.dropped.contains(&key) {
                    done.dropped.push(key);
                }
            }
        }
        if let Some((plain, expected)) = one_line_listed(&text, &table, say) {
            text = plain;
            table = expected;
            done.listed = true;
        }
    }
    (text, done)
}

/// A table's `index`th `[[do]]` step's say table, if it has one.
fn say_of(table: &mut toml::Table, index: usize) -> Option<&mut toml::Table> {
    table
        .get_mut("do")?
        .as_array_mut()?
        .get_mut(index)?
        .get_mut("say")?
        .as_table_mut()
}

/// What [`say_made_plain`] changed: the say fields it dropped, and
/// whether a list of one line was made that line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SayMadePlain {
    pub dropped: Vec<&'static str>,
    pub listed: bool,
}

impl SayMadePlain {
    /// The one journal line for the skill called `name` (First's condition
    /// on #8514): its name and the fields changed, never the say's words.
    /// None when nothing changed.
    pub fn journal_line(&self, name: &str) -> Option<String> {
        let mut what = Vec::new();
        if !self.dropped.is_empty() {
            what.push(format!("dropped {}", self.dropped.join(", ")));
        }
        if self.listed {
            what.push("list of one made a string".to_owned());
        }
        (!what.is_empty()).then(|| {
            format!(
                "lamp-voice: make: skill {name}: the say step's form was made plain (#8514): {}",
                what.join("; ")
            )
        })
    }
}

/// `text` with a say's `text = ["…"]`, a list of one string, written as
/// that string, and the table it then reads as ([`say_made_plain`]): the
/// string's own characters as they stand, only the brackets round it (and
/// a comma after it) taken out, kept only when the text then reads as
/// `table` with that one change. None for any other `text`.
fn one_line_listed(
    text: &str,
    table: &toml::Table,
    say: &dyn Fn(&mut toml::Table) -> Option<&mut toml::Table>,
) -> Option<(String, toml::Table)> {
    let mut expected = table.clone();
    let field = say(&mut expected)?.get_mut("text")?;
    let line = match field.as_array()?.as_slice() {
        [toml::Value::String(line)] => line.clone(),
        _ => return None,
    };
    *field = toml::Value::String(line);
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        for (from, to, string) in listed_strings(line) {
            let plain = format!(
                "{}{}{}",
                &text[..start + from],
                &line[string.0..string.1],
                &text[start + to..]
            );
            if toml::from_str::<toml::Table>(&plain).is_ok_and(|read| read == expected) {
                return Some((plain, expected));
            }
        }
        start += line.len();
    }
    None
}

/// Where in `line` each `text = [ "…" ]` list of one string is
/// ([`one_line_listed`]): the list's span, brackets and all, and its
/// string's, quotes and all. A basic string's escapes are skipped whole;
/// what this misreads, the read back refuses.
fn listed_strings(line: &str) -> Vec<(usize, usize, (usize, usize))> {
    let bytes = line.as_bytes();
    let blank = |at: usize| {
        let mut at = at;
        while bytes
            .get(at)
            .is_some_and(|byte| matches!(byte, b' ' | b'\t'))
        {
            at += 1;
        }
        at
    };
    let mut found = Vec::new();
    for (at, _) in line.match_indices("text") {
        let before = line[..at].trim_end();
        if !(before.is_empty() || before.ends_with('{') || before.ends_with(',')) {
            continue;
        }
        let equals = blank(at + "text".len());
        if bytes.get(equals) != Some(&b'=') {
            continue;
        }
        let open = blank(equals + 1);
        if bytes.get(open) != Some(&b'[') {
            continue;
        }
        let from = blank(open + 1);
        let Some(&quote) = bytes.get(from).filter(|byte| matches!(byte, b'"' | b'\'')) else {
            continue;
        };
        let mut end = None;
        let mut escaped = false;
        for (offset, &byte) in bytes[from + 1..].iter().enumerate() {
            if escaped {
                escaped = false;
            } else if byte == b'\\' && quote == b'"' {
                escaped = true;
            } else if byte == quote {
                end = Some(from + 1 + offset + 1);
                break;
            }
        }
        let Some(to) = end else {
            continue;
        };
        let mut close = blank(to);
        if bytes.get(close) == Some(&b',') {
            close = blank(close + 1);
        }
        if bytes.get(close) != Some(&b']') {
            continue;
        }
        found.push((open, close + 1, (from, to)));
    }
    found
}

/// The least `absent_for` of a made skill on a face coming into view
/// (#6070, the Reviewer-lead's P2): a face lost for a frame and seen again
/// is the same person still there, never someone new to greet (CLAUDE.md
/// rule 8). [`paced`] sets it, `"1m"`, when it is missing or shorter,
/// whether or not the skill speaks.
pub const LEAST_FACE_ABSENT_SECS: u64 = 60;

/// The least cooldown of a made skill on someone getting up (#6070): the
/// eyes say a departure again each time the sitter's face is lost rising
/// after being seen, so someone bobbing out of the picture and back would
/// run it each time. [`paced`] sets it, `"1m"`, when it is missing or
/// shorter; one that speaks has [`LEAST_SAY_COOLDOWN_SECS`].
pub const LEAST_STOOD_UP_COOLDOWN_SECS: u64 = 60;

/// The least cooldown of a made skill on stuffy air (#6066): the CO2 level
/// hovers about its line as a window opens and shuts, so a skill on it
/// would run each crossing. [`paced`] sets it, `"1h"`, when it is missing or
/// shorter, as for a say; the built-in stuffy air waits for the air to
/// clear (its `rearm`), which a made skill doesn't write.
pub const LEAST_AIR_COOLDOWN_SECS: u64 = 3_600;

/// A trigger's cooldown in seconds, when it is one [`duration`].
fn cooldown_secs(trigger: &toml::Table) -> Option<u64> {
    duration_secs(trigger, "cooldown")
}

/// A trigger's `key` (`cooldown`, `absent_for`) in seconds, when it is one
/// [`duration`].
fn duration_secs(trigger: &toml::Table, key: &str) -> Option<u64> {
    let (count, unit) = duration(trigger.get(key)?.as_str()?)?;
    // Too long to count is unreadable, so it is paced like a missing one.
    count.checked_mul(match unit {
        "second" => 1,
        "minute" => 60,
        _ => 3_600,
    })
}

/// Whether a trigger's `during` lies within [`SAY_HOURS`], never across
/// midnight.
fn in_say_hours(during: &toml::Value) -> bool {
    let hour = |key: &str| {
        during
            .get(key)
            .and_then(|hour| hour.as_str())
            .and_then(minutes)
    };
    match (
        hour("from"),
        hour("to"),
        minutes(SAY_HOURS.0),
        minutes(SAY_HOURS.1),
    ) {
        (Some(from), Some(to), Some(day_from), Some(day_to)) => {
            day_from <= from && from < to && to <= day_to
        }
        _ => false,
    }
}

/// `"HH:MM"` in minutes from midnight.
fn minutes(hour: &str) -> Option<u32> {
    let (hours, mins) = hour.split_once(':')?;
    let (hours, mins): (u32, u32) = (hours.parse().ok()?, mins.parse().ok()?);
    (hours < 24 && mins < 60 && hour.len() == 5).then_some(hours * 60 + mins)
}

/// A trigger's `during` within [`SAY_HOURS`]: itself when it is, the part of
/// it within them when there is one (a window across midnight: its first
/// such part), the hours themselves when it has none; `None` when none of
/// it is (a window all night): a say then can't be made safe.
fn day_window(trigger: &toml::Table) -> Option<(u32, u32)> {
    let (day_from, day_to) = (minutes(SAY_HOURS.0)?, minutes(SAY_HOURS.1)?);
    let Some(during) = trigger.get("during") else {
        return Some((day_from, day_to));
    };
    let hour = |key: &str| {
        during
            .get(key)
            .and_then(|hour| hour.as_str())
            .and_then(minutes)
    };
    let (from, to) = (hour("from")?, hour("to")?);
    let parts = if from < to {
        vec![(from, to)]
    } else {
        vec![(from, 24 * 60), (0, to)]
    };
    parts
        .into_iter()
        .map(|(from, to)| (from.max(day_from), to.min(day_to)))
        .find(|(from, to)| from < to)
}

fn hhmm(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Whether a made skill's table has a `say` step, or its hum (`cue`),
/// paced as a say is.
fn says_aloud(table: &toml::Table) -> bool {
    table
        .get("do")
        .and_then(|steps| steps.as_array())
        .is_some_and(|steps| {
            steps
                .iter()
                .any(|step| step.get("say").is_some() || step.get("cue").is_some())
        })
}

/// A made skill's `skill.toml` with its manners set rather than refused
/// (#6062, #6066's rule (a), the owner's: lifting a limit makes things
/// simpler, never adds a refusal): a skill with a say step has a `cooldown`
/// of at least an hour ([`LEAST_SAY_COOLDOWN_SECS`]), set to `"1h"` when
/// missing, shorter or unreadable; one that speaks on the lamp's resting
/// (`voice/state`) runs only within [`SAY_HOURS`], its `during` set to them
/// or to its part within them. Whether or not it speaks (#6070), one on a
/// face coming into view runs `when = "appears"` (set when missing or
/// `"present"`) after seeing none for at least a minute, its `absent_for`
/// set to `"1m"` ([`LEAST_FACE_ABSENT_SECS`]) when missing, shorter or
/// unreadable; one on someone getting up has a `cooldown` of at least a
/// minute ([`LEAST_STOOD_UP_COOLDOWN_SECS`]). Its `[trigger]` table's lines
/// are changed in place, so what is checked, said plainly and packed is the
/// same text. Anything else, or a skill that can't be read, is given back
/// as it came. Then every skill that starts itself is given the runtime's
/// manners ([`mannered`], #6066 (a)): both the floors and the manners apply.
/// First the fields that can't apply are taken out ([`tidied`]), and the
/// topics its trigger and a look at a face read are put in its
/// `[permissions] topics` when the model left them out ([`topic_granted`]).
pub fn paced(text: &str) -> String {
    paced_asked(text, &[])
}

/// [`paced`], with the times the request named ([`asked_windows`]): a
/// `during` within one runs as said, with no quiet hours.
pub fn paced_asked(text: &str, asked: &[(u32, u32)]) -> String {
    paced_with(text, asked, false)
}

/// [`paced_asked`], with whether the request asked for limits in its own
/// words ([`limits_asked`]), which [`mannered_with`] reads with
/// [`LOOSE_ENVIRONMENT`] on.
pub fn paced_with(text: &str, asked: &[(u32, u32)], limits: bool) -> String {
    paced_for(text, asked, limits, None)
}

/// [`paced_with`], with the repeat the request asked for, in seconds
/// ([`repeat_asked`]): with [`LOOSE_ENVIRONMENT`] on, a skill asked to
/// repeat "every five minutes while I am at my desk" runs again while its
/// trigger holds, its `rearm` taken out and its `cooldown` the asked
/// interval, a minute at least ([`say_paced_with`]).
pub fn paced_for(text: &str, asked: &[(u32, u32)], limits: bool, repeat: Option<u64>) -> String {
    mannered_with(
        &say_paced_with(
            &action_granted(&topic_granted(&notes_granted(&tidied(&asks_tidied(
                &asks_lifted(text),
            ))))),
            repeat,
        ),
        asked,
        limits,
    )
}

/// The interval a request asks a skill to repeat at, in seconds, in the
/// person's own words: "every five minutes", "every 2 hours", "every
/// minute", "every half hour", "mỗi 10 phút", "once an hour while I'm
/// here". A unit is read after a number or a number word, or alone at a
/// phrase's end or before "while" or "when"; "every second" alone is no
/// repeat (a skill never runs every second), nor "every second time",
/// "every other time", "every few minutes", or "once an hour" without
/// "while" or "when" (a limit, [`limits_asked`]). `None` when it asks for
/// no repeat ("every time I sit down", "every day at 22:00"). Read with
/// [`LOOSE_ENVIRONMENT`] on alone ([`say_paced_with`]).
pub fn repeat_asked(request: &str) -> Option<u64> {
    const WORDS: [(&str, u64); 21] = [
        ("a", 1),
        ("an", 1),
        ("one", 1),
        ("two", 2),
        ("three", 3),
        ("four", 4),
        ("five", 5),
        ("six", 6),
        ("seven", 7),
        ("eight", 8),
        ("nine", 9),
        ("ten", 10),
        ("eleven", 11),
        ("twelve", 12),
        ("fifteen", 15),
        ("twenty", 20),
        ("thirty", 30),
        ("forty", 40),
        ("forty-five", 45),
        ("fifty", 50),
        ("sixty", 60),
    ];
    let unit = |word: &str| -> Option<u64> {
        match word {
            "second" | "seconds" | "sec" | "secs" | "giây" => Some(1),
            "minute" | "minutes" | "min" | "mins" | "phút" => Some(60),
            "hour" | "hours" | "hr" | "hrs" | "giờ" | "tiếng" => Some(3_600),
            _ => None,
        }
    };
    let count = |word: &str| -> Option<u64> {
        word.parse::<u64>()
            .ok()
            .filter(|count| *count > 0)
            .or_else(|| {
                WORDS
                    .iter()
                    .find(|(name, _)| *name == word)
                    .map(|(_, count)| *count)
            })
    };
    // A punctuation mark is a word of its own, ",", so a phrase's end is
    // read: "every hour, say stretch".
    let lower: String = request
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_punctuation() && c != '-' {
                " , ".to_owned()
            } else {
                c.to_string()
            }
        })
        .collect();
    let words: Vec<&str> = lower.split_whitespace().collect();
    // Where a bare unit ends its phrase: "every minute while I'm here".
    let ends = |word: &str| matches!(word, "" | "," | "while" | "when" | "khi");
    words.iter().enumerate().find_map(|(at, word)| {
        let next = |by: usize| words.get(at + by).copied().unwrap_or_default();
        // "once an hour while I'm at my desk"; "once an hour" alone is a
        // limit ([`limits_asked`]), never a repeat.
        if *word == "once" {
            return unit(next(2))
                .filter(|unit| *unit > 1)
                .filter(|_| matches!(next(1), "a" | "an"))
                .filter(|_| matches!(next(3), "while" | "when" | "khi"));
        }
        if !matches!(*word, "every" | "mỗi" | "cứ") {
            return None;
        }
        // "every minute", "mỗi tiếng"; never "every second", an ordinal
        // ("every second time") or a skill run each second.
        if let Some(unit) = unit(next(1)) {
            return (unit > 1 && ends(next(2))).then_some(unit);
        }
        // "every half hour", "every half an hour".
        if next(1) == "half" {
            return [next(2), next(3)]
                .into_iter()
                .any(|word| unit(word) == Some(3_600))
                .then_some(1_800);
        }
        // "every five minutes", "every 10 min", "mỗi 10 phút".
        count(next(1))?.checked_mul(unit(next(2))?)
    })
}

/// Whether a request asks, in its own words, for a limit on how often a
/// skill runs or when it keeps quiet ("at most twice a day", "not after
/// 10 pm", "no more than once an hour"): with [`LOOSE_ENVIRONMENT`] on, only
/// then are the lamp's manners set ([`mannered_with`]).
pub fn limits_asked(request: &str) -> bool {
    let request = format!(" {} ", request.to_lowercase());
    const LIMITS: [&str; 19] = [
        "at most",
        "no more than",
        "not more than",
        "only once",
        " limit",
        "maximum",
        " max ",
        "times a day",
        "times per day",
        "once a day",
        "twice a day",
        "a day at most",
        "per hour",
        "per day",
        "quiet hours",
        "not too often",
        "don't bother me",
        "rest if",
        "once an hour",
    ];
    LIMITS.iter().any(|limit| request.contains(limit))
}

/// A made skill's `asks` lifted back to the top of its `skill.toml`, with
/// [`ASKS_ENVIRONMENT`] on (#7582, lamp-c0a4, 18 Nov 04:35 and 04:40:
/// OpenClaw wrote `asks = ["..."]` after `[permissions]`, so TOML read it
/// as a field of that table and `lamp-skills` refused the skill on
/// "unknown field"). [`ASKS_RULES`] says the words go at the top; a model
/// that writes them under a table means the skill's own asks. Lifted only
/// when the top has no `asks`, the line (or the lines up to its closing
/// `]`) sits under a table, and the text then reads as the same skill
/// with `asks` at the top and nowhere else; otherwise it is given back as
/// it came, for the check to say why. Off, or with nothing to lift, the
/// text is byte for byte as it came. One journal line when lifted.
pub fn asks_lifted(text: &str) -> String {
    if !asks_on() {
        return text.to_owned();
    }
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return text.to_owned();
    };
    if table.contains_key("asks") {
        return text.to_owned();
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let is_header = |line: &str| line.trim_start().starts_with('[');
    let Some(first_table) = lines.iter().position(|line| is_header(line)) else {
        return text.to_owned();
    };
    let starts_asks = |line: &str| {
        let line = line.trim_start();
        line.strip_prefix("asks")
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    };
    let Some(start) = lines
        .iter()
        .enumerate()
        .skip(first_table)
        .find(|(_, line)| starts_asks(line))
        .map(|(index, _)| index)
    else {
        return text.to_owned();
    };
    // A line's text before a `#` outside a string.
    let code = |line: &str| -> String {
        let mut quoted = false;
        line.chars()
            .take_while(|&c| {
                if c == '"' {
                    quoted = !quoted;
                }
                quoted || c != '#'
            })
            .collect()
    };
    let Some(end) =
        (start..lines.len()).find(|&index| code(lines[index]).trim_end().ends_with(']'))
    else {
        return text.to_owned();
    };
    // Lifted to the file's first line, as [`ASKS_RULES`] tells the model.
    let mut asks: String = lines[start..=end].concat();
    if !asks.ends_with('\n') {
        asks.push('\n');
    }
    let mut lifted: Vec<&str> = Vec::with_capacity(lines.len() + 1);
    lifted.push(&asks);
    lifted.extend_from_slice(&lines[..first_table]);
    lifted.extend(
        lines
            .iter()
            .enumerate()
            .filter(|(index, _)| *index >= first_table && !(start..=end).contains(index))
            .map(|(_, line)| *line),
    );
    let out: String = lifted.concat();
    let Ok(read) = toml::from_str::<toml::Table>(&out) else {
        return text.to_owned();
    };
    let mut expected = table.clone();
    let mut moved = None;
    // Under a table, or under one step of an array of tables (`[[do]]`: a
    // model that writes its asks last puts them in the last step).
    'found: for (_, value) in expected.iter_mut() {
        let tables: Vec<&mut toml::Table> = match value {
            toml::Value::Table(inner) => vec![inner],
            toml::Value::Array(items) => items
                .iter_mut()
                .filter_map(toml::Value::as_table_mut)
                .collect(),
            _ => Vec::new(),
        };
        for inner in tables {
            if let Some(found) = inner.remove("asks") {
                moved = Some(found);
                break 'found;
            }
        }
    }
    let Some(moved) = moved else {
        return text.to_owned();
    };
    expected.insert("asks".into(), moved);
    if read != expected {
        return text.to_owned();
    }
    eprintln!("lamp-voice: a made skill tidied: its asks lifted to the top, out of a table");
    out
}

/// A made skill's `skill.toml` with the fields that can't apply taken out,
/// as the lamp's own model wrote them on lamp-74ff, 11 Nov 09:48-09:50
/// ("nod when I stand up" failed all three repairs twice): a body step's
/// `for` beside a `gesture` with no `mood` (a gesture plays once; only a
/// mood is held, and `lamp-skills` refuses "a body mood goes with its for,
/// and a for with a mood"); a `for` or `absent_for` on a `room/stood_up`
/// trigger, one message a getting up that never lasts, which [`plainly`]
/// can't say, and on any trigger one of nothing ("0s"), which
/// `lamp-skills` reads as none and [`plainly`] can't say (lamp-9adf, 11
/// Nov 10:01: "say hello when I come back to my desk" refused on
/// "room/presence, its for"); and `speak = true` in `[permissions]` with
/// no say step, no hum and no read, which [`capped`] refuses ("it asks for
/// its voice but never says anything"); and a `when` `lamp-skills`
/// doesn't know on a `room/stood_up` or `controls/pet` trigger, one
/// message each, which none reads the same (lamp-0c89, 11 Nov 10:35: "nod
/// when I stand up" refused on "room/stood_up, its when"); a blink's
/// gap, a light step that turns it `out` with a `for` beside a step that
/// lights it, taken out whole ([`blink_gap`], lamp-9adf, 11 Nov 20:5x);
/// and a `[[do]]` step that is only `cue = "hum"` beside a say or another
/// hum, which [`capped`] refuses ([`HUM_DROPPED`]: the lamp plays one line
/// or hum a run), the say kept, or with no say the first hum (a product
/// lamp, 11 Nov: three repairs on it, the model writing the hum back each
/// time); `sound` in `[permissions]`, a key `lamp-skills` has none of,
/// written for the hum (#10046); and a `level` or a `for` beside a light's
/// `dim`, which takes neither (#10046). Each only removes: the skill keeps
/// every trigger and grant it uses, every step but a hum the lamp would
/// never play, and gains
/// nothing. Each removal is a line or an entry of a one-line table taken
/// out, or a lone hum's `[[do]]` block ([`step_taken_out`]), taken only
/// when the text then reads as the same skill without that one field or
/// step; a skill written otherwise is given back as it came, for the check
/// to say why. One journal line for each.
pub fn tidied(text: &str) -> String {
    let Ok(mut table) = toml::from_str::<toml::Table>(text) else {
        return text.to_owned();
    };
    let mut text = text.to_owned();
    fn tidy(
        text: &mut String,
        table: &mut toml::Table,
        parent: &dyn Fn(&mut toml::Table) -> Option<&mut toml::Table>,
        key: &str,
        what: String,
    ) {
        if let Some((tidied, expected)) = field_taken_out(text, table, parent, key) {
            eprintln!("lamp-voice: a made skill tidied: {what}");
            *text = tidied;
            *table = expected;
        }
    }
    // (0) A `tool` beside `asks` (#7245, lamp-c0a4 18 Nov 14:21: OpenClaw's
    // kept session wrote one from an earlier make's check): the asks start
    // it, and a tool would leave it to run only when called on.
    if table.contains_key("asks") && table.contains_key("tool") {
        tidy(
            &mut text,
            &mut table,
            &|table| Some(table),
            "tool",
            "its tool beside its asks, which start it".to_owned(),
        );
    }
    // (a) A gesture's `for`, with no mood to hold.
    let steps = table
        .get("do")
        .and_then(toml::Value::as_array)
        .map_or(0, Vec::len);
    for index in 0..steps {
        let gesture_for = table["do"][index]
            .get("body")
            .and_then(toml::Value::as_table)
            .is_some_and(|body| {
                body.contains_key("gesture")
                    && body.contains_key("for")
                    && !body.contains_key("mood")
            });
        if gesture_for {
            tidy(
                &mut text,
                &mut table,
                &|table| {
                    table
                        .get_mut("do")?
                        .as_array_mut()?
                        .get_mut(index)?
                        .get_mut("body")?
                        .as_table_mut()
                },
                "for",
                format!("[[do]] step {}, a body's for beside its gesture", index + 1),
            );
        }
    }
    // (b) A getting up's `for` and `absent_for`, and on any trigger a
    // `for` or `absent_for` of nothing, which `lamp-skills` reads as none
    // (its `optional`: no duration and "0s" are both 0).
    for key in ["for", "absent_for"] {
        let Some(trigger) = table.get("trigger").and_then(toml::Value::as_table) else {
            break;
        };
        let stood_up = trigger.get("topic").and_then(toml::Value::as_str) == Some(STOOD_UP_TOPIC);
        let nothing = trigger
            .get(key)
            .and_then(toml::Value::as_str)
            .and_then(whole_ms)
            == Some(0);
        if trigger.contains_key(key) && (stood_up || nothing) {
            let topic = trigger
                .get("topic")
                .and_then(toml::Value::as_str)
                .map_or("another", named)
                .to_owned();
            let why = if stood_up { "" } else { " of nothing" };
            tidy(
                &mut text,
                &mut table,
                &|table| table.get_mut("trigger")?.as_table_mut(),
                key,
                format!("trigger topic {topic}, its {key}{why}"),
            );
        }
    }
    // (c) A `when` `lamp-skills` doesn't know on a getting up, a pat or a
    // tap (#10046), one message each: none is the same trigger, "present",
    // which it reads as every message (lamp-0c89, 11 Nov 10:35: "nod when
    // I stand up" refused on "room/stood_up, its when").
    if let Some(trigger) = table.get("trigger").and_then(toml::Value::as_table)
        && let Some(topic @ (STOOD_UP_TOPIC | PET_TOPIC | TOUCH_TOPIC)) =
            trigger.get("topic").and_then(toml::Value::as_str)
        && trigger.get("when").is_some_and(|when| {
            !when
                .as_str()
                .is_some_and(|when| KNOWN_WHENS.contains(&when))
        })
    {
        let what = format!("trigger topic {topic}, a when lamp-skills doesn't know");
        tidy(
            &mut text,
            &mut table,
            &|table| table.get_mut("trigger")?.as_table_mut(),
            "when",
            what,
        );
    }
    // (e) A blink's gap: a light step that turns it `out` with a `for`
    // beside a step that lights it (lamp-9adf, 11 Nov 20:5x: "blink the
    // light green twice when I arrive" failed all three repairs on "out
    // takes no colour, dim, level, for, pattern or no_brighter"). The gap
    // can't be played, so the whole step is taken out and the lit step
    // plays once; [`keep_asked`] says the blinking was left out.
    while let Some(index) = table
        .get("do")
        .and_then(toml::Value::as_array)
        .filter(|steps| steps.iter().any(lights))
        .and_then(|steps| steps.iter().position(blink_gap))
    {
        let Some((tidied, expected)) = step_taken_out(&text, &table, index) else {
            break;
        };
        eprintln!(
            "lamp-voice: a made skill tidied: [[do]] step {}, a blink's gap: light out with more \
             than over and until",
            index + 1
        );
        text = tidied;
        table = expected;
    }
    // (h) `sound` in `[permissions]`, a key `lamp-skills` has none of (its
    // permissions take no unknown field; `sound` is a code grant, the
    // kinds of sound heard): #10046, the lamp's model wrote `sound = true`
    // for every hum, beside `speak` or in its place, and the beside one
    // cost a repair on `lamp-skills`' refusal. Taken out; a hum then left
    // with no `speak` is refused for its voice ([`VOICE_NOT_ASKED`]).
    if table
        .get("permissions")
        .and_then(|permissions| permissions.get("sound"))
        .is_some()
    {
        tidy(
            &mut text,
            &mut table,
            &|table| table.get_mut("permissions")?.as_table_mut(),
            "sound",
            "[permissions] sound, a key lamp-skills has none of".to_owned(),
        );
    }
    // (i) A dim with a level or a for beside it, which `lamp-skills`' dim
    // takes neither of (`light_call`): #10046, "dim the light low" was
    // written { level = 1, dim = 4 } and { dim = 4, for = "5m" }, and the
    // loosening after the refusal took the dim out, leaving a level or a
    // for alone, no light step at all. The dim is kept, they are taken out.
    let beside_dims: Vec<(usize, &str)> = table
        .get("do")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, step)| {
            let light = step.get("light")?.as_table()?;
            light.contains_key("dim").then_some((index, light))
        })
        .flat_map(|(index, light)| {
            ["level", "for"]
                .into_iter()
                .filter(|key| light.contains_key(*key))
                .map(move |key| (index, key))
        })
        .collect();
    for (index, key) in beside_dims {
        tidy(
            &mut text,
            &mut table,
            &|table| {
                table
                    .get_mut("do")?
                    .as_array_mut()?
                    .get_mut(index)?
                    .get_mut("light")?
                    .as_table_mut()
            },
            key,
            format!("[[do]] step {}, a dim's {key}", index + 1),
        );
    }
    // (d) Its voice asked with nothing to say: no say step, no sound and
    // no read, as [`capped`] holds it.
    let steps = || {
        table
            .get("do")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
    };
    let speaks = steps().any(|step| {
        ["say", "cue", "sound"]
            .iter()
            .any(|key| step.get(key).is_some())
    });
    let permissions = table.get("permissions").and_then(toml::Value::as_table);
    let reads = permissions
        .and_then(|permissions| permissions.get("services"))
        .and_then(toml::Value::as_table)
        .is_some_and(|services| services.values().any(|how| how.as_str() == Some("read")));
    let voice = permissions
        .and_then(|permissions| permissions.get("speak"))
        .and_then(toml::Value::as_bool)
        == Some(true);
    if voice && !speaks && !reads {
        tidy(
            &mut text,
            &mut table,
            &|table| table.get_mut("permissions")?.as_table_mut(),
            "speak",
            "[permissions] speak, with no say step, hum or read".to_owned(),
        );
    }
    // (f) A step that is only a hum, beside a say or another hum: the lamp
    // plays one line or hum a run, and [`capped`] refuses the extra one
    // (a product lamp, 11 Nov, from the app: three repairs on
    // [`HUM_DROPPED`], the model writing the hum back each time). Taken
    // from the last, so a lone hum stays, and with no say the first.
    let steps = table
        .get("do")
        .and_then(toml::Value::as_array)
        .map_or(0, Vec::len);
    for index in (0..steps).rev() {
        let Some(steps) = table.get("do").and_then(toml::Value::as_array) else {
            break;
        };
        let lone_hum = |step: &toml::Value| {
            step.as_table().is_some_and(|step| {
                step.len() == 1 && step.get("cue").and_then(toml::Value::as_str) == Some("hum")
            })
        };
        if !steps.get(index).is_some_and(lone_hum) {
            continue;
        }
        let others = || {
            steps
                .iter()
                .enumerate()
                .filter(|(at, _)| *at != index)
                .map(|(_, step)| step)
        };
        let beside = if others().any(|step| step.get("say").is_some()) {
            "its say"
        } else if others().any(|step| step.get("cue").is_some()) {
            "another hum"
        } else {
            continue;
        };
        if let Some((tidied, expected)) = step_taken_out(&text, &table, index) {
            eprintln!(
                "lamp-voice: a made skill tidied: [[do]] step {}, a hum beside {beside}",
                index + 1
            );
            text = tidied;
            table = expected;
        }
    }
    // (g) Its `asks` (#6772): the phrases that would call a skill in code
    // are a skill's from the Store or the owner's computer, never the
    // model's to claim for one it makes (the Reviewer-lead's P3 2 on
    // #6842). Taken out whole; one written so it can't be is refused
    // ([`held`]). With [`ASKS_ENVIRONMENT`] on they are the words the
    // person named to start it, kept for [`held`] to check ([`made_asks`]).
    if table.contains_key("asks") && !asks_on() {
        tidy(
            &mut text,
            &mut table,
            &|table| Some(table),
            "asks",
            "asks, the phrases that call a skill, which a made skill never gives".to_owned(),
        );
    }
    text
}

/// Whether a `[[do]]` step is a blink's gap ([`tidied`]): a step of a light
/// alone that turns it `out` with more beside it than `over` and `until`,
/// which `lamp-skills` refuses ("out takes ... only over and until").
fn blink_gap(step: &toml::Value) -> bool {
    step.as_table()
        .filter(|step| step.len() == 1)
        .and_then(|step| step.get("light"))
        .and_then(toml::Value::as_table)
        .is_some_and(|light| {
            light.get("out").and_then(toml::Value::as_bool) == Some(true)
                && light
                    .keys()
                    .any(|key| !matches!(key.as_str(), "out" | "over" | "until"))
        })
}

/// Whether a `[[do]]` step lights the light: a light step that isn't `out`.
fn lights(step: &toml::Value) -> bool {
    step.get("light")
        .and_then(toml::Value::as_table)
        .is_some_and(|light| light.get("out").and_then(toml::Value::as_bool) != Some(true))
}

/// Whether a made skill has a blink's gap beside a lit step, which
/// [`tidied`] takes out: told as left out, never dropped without a word.
fn blink_gapped(text: &str) -> bool {
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return false;
    };
    table
        .get("do")
        .and_then(toml::Value::as_array)
        .is_some_and(|steps| steps.iter().any(lights) && steps.iter().any(blink_gap))
}

/// `text` with its `index`th `[[do]]` step taken out, and the table it then
/// reads as, if that step is written under a `[[do]]` header of its own:
/// the header and every line to the next header but its own `[do.…]`
/// tables, or to the end ([`tidied`]'s blink gap, and a whole step
/// [`loosened`] leaves out). Any other form, or a cut that reads
/// as anything else, is `None`.
fn step_taken_out(text: &str, table: &toml::Table, index: usize) -> Option<(String, toml::Table)> {
    let mut expected = table.clone();
    let steps = expected.get_mut("do")?.as_array_mut()?;
    if index >= steps.len() {
        return None;
    }
    steps.remove(index);
    let (mut start, mut seen, mut from, mut to) = (0, 0, None, text.len());
    for line in text.split_inclusive('\n') {
        let head = line.trim_start();
        if head.starts_with('[') && !head.starts_with("[do.") {
            if from.is_some() {
                to = start;
                break;
            }
            let rest = head.strip_prefix("[[do]]").map(str::trim_start);
            if rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('#')) {
                if seen == index {
                    from = Some(start);
                }
                seen += 1;
            }
        }
        start += line.len();
    }
    let from = from?;
    let tidied = if to == text.len() {
        // The last step: the blank lines before it go with it.
        format!("{}\n", text[..from].trim_end())
    } else {
        format!("{}{}", &text[..from], &text[to..])
    };
    toml::from_str::<toml::Table>(&tidied)
        .is_ok_and(|read| read == expected)
        .then_some((tidied, expected))
}

/// The light's colour a made step's `name` means, as `lamp-skills` takes
/// it (`lamp_msgs::Light::COLOURS`): any case, spaces, `_` and `-` aside,
/// "warm white" as `white`, the light's own warm white (1, 0.88, 0.72,
/// never `warm`'s amber; #10046: "turn the light warm" and "fade the light
/// up" were written "warm white", "warmwhite" and "warm_white" in 41
/// drafts of two eval runs, each refused and its colour loosened out), and
/// "magenta" as `purple`, the nearer of the light's two by hue ("flash the
/// light in colors", 32 drafts of one run).
fn colour_meant(name: &str) -> Option<&'static str> {
    let bare: String = name
        .chars()
        .filter(|c| !matches!(c, ' ' | '_' | '-'))
        .collect::<String>()
        .to_lowercase();
    let bare = match bare.as_str() {
        "warmwhite" => "white",
        "magenta" => "purple",
        bare => bare,
    };
    lamp_msgs::Light::COLOURS
        .into_iter()
        .find(|colour| *colour == bare)
}

/// A made skill's `skill.toml` with each `[[do]]` light's colour written
/// under another name of one the light has ([`colour_meant`]) written as
/// that one (#10046), in the text itself, before a said start is read and
/// the skill paced, checked and packed ([`keep_asked`]), so all of them
/// read one text. Only the name changes: the skill glows the colour its
/// words named. A colour no name of the list, or a text that then doesn't
/// read as the same skill with those colours, is given back as it came,
/// for the check to say why.
pub fn colour_named(text: &str) -> String {
    colours_named(text, "do", &|step| {
        step.get_mut("light")
            .and_then(toml::Value::as_table_mut)
            .and_then(|light| light.get_mut("colour"))
    })
}

/// [`colour_named`] for a light show's file (`shows/NAME.toml`, #7245):
/// each `[[light]]` frame's colour (#10046: "flash the light in colors"
/// written with a "magenta" frame, refused by lamp-skills' show check).
pub fn show_colour_named(text: &str) -> String {
    colours_named(text, "light", &|frame| frame.get_mut("colour"))
}

/// The text of [`colour_named`] and [`show_colour_named`]: each item of
/// the `list` array of tables, its colour reached by `colour`.
fn colours_named(
    text: &str,
    list: &str,
    colour: &dyn Fn(&mut toml::Value) -> Option<&mut toml::Value>,
) -> String {
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return text.to_owned();
    };
    let mut expected = table.clone();
    let mut renamed: Vec<(String, &str)> = Vec::new();
    for item in expected
        .get_mut(list)
        .and_then(toml::Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        let Some(colour) = colour(item) else {
            continue;
        };
        let Some(name) = colour.as_str().map(str::to_owned) else {
            continue;
        };
        if lamp_msgs::Light::COLOURS.contains(&name.as_str()) {
            continue;
        }
        let Some(meant) = colour_meant(&name) else {
            continue;
        };
        *colour = toml::Value::String(meant.to_owned());
        if !renamed.iter().any(|(was, _)| *was == name) {
            renamed.push((name, meant));
        }
    }
    if renamed.is_empty() {
        return text.to_owned();
    }
    let mut named = text.to_owned();
    for (was, meant) in &renamed {
        for quote in ['"', '\''] {
            named = named.replace(&format!("{quote}{was}{quote}"), &format!("\"{meant}\""));
        }
    }
    if toml::from_str::<toml::Table>(&named).ok() != Some(expected) {
        return text.to_owned();
    }
    for (was, meant) in &renamed {
        eprintln!("lamp-voice: a made skill tidied: its light's colour {was:?} taken as {meant}");
    }
    named
}

/// A made skill's `skill.toml` with a `[said]` start taken out when its
/// `asks` start it, with both switches on ([`said_on`], [`asks_on`]):
/// #10046, "when I say lights out, turn the light off" and "when I say calm
/// down, hum a soft tune" were written with both, refused as a said start
/// ("asks beside [said]"), and the said start's repair then held them to
/// one colour, which an off or a hum isn't. The person named the words
/// that start it; the said start is taken out, its whole table or its one
/// line, only when the text then reads as the same skill without it.
pub fn said_beside_asks_taken(text: &str) -> String {
    if !said_on() || !asks_on() {
        return text.to_owned();
    }
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return text.to_owned();
    };
    // Only a said start whose told words are among its asks (#10046's
    // read, P3): "I'm busy" beside "lights out" stays, for the check.
    let words = crate::known_faces::lower_words;
    let told = table
        .get("said")
        .and_then(|said| said.get("told"))
        .and_then(toml::Value::as_str)
        .map(words);
    let among = table
        .get("asks")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
        .any(|ask| Some(words(ask)) == told);
    if !among {
        return text.to_owned();
    }
    let mut expected = table.clone();
    expected.remove("said");
    // `said = { ... }` on one line, or a `[said]` table to the next header.
    let taken = field_taken_out(text, &table, &|table| Some(table), "said")
        .map(|(taken, _)| taken)
        .or_else(|| {
            let (mut start, mut from, mut to) = (0, None, text.len());
            for line in text.split_inclusive('\n') {
                let head = line.trim();
                if from.is_some() && head.starts_with('[') && !head.starts_with("[said.") {
                    to = start;
                    break;
                }
                if head.strip_prefix("[said]").is_some_and(|rest| {
                    let rest = rest.trim_start();
                    rest.is_empty() || rest.starts_with('#')
                }) {
                    from = Some(start);
                }
                start += line.len();
            }
            let from = from?;
            Some(format!("{}{}", &text[..from], &text[to..]))
        })
        .filter(|taken| toml::from_str::<toml::Table>(taken).ok().as_ref() == Some(&expected));
    let Some(taken) = taken else {
        return text.to_owned();
    };
    eprintln!("lamp-voice: a made skill tidied: [said] beside its asks, which start it");
    taken
}

/// `text` with `parent`'s `key` taken out, and the table it then reads as,
/// if one line or one entry of a one-line table taken out makes it read as
/// `table` without that field and nothing else ([`tidied`]).
fn field_taken_out(
    text: &str,
    table: &toml::Table,
    parent: &dyn Fn(&mut toml::Table) -> Option<&mut toml::Table>,
    key: &str,
) -> Option<(String, toml::Table)> {
    let mut expected = table.clone();
    parent(&mut expected)?.remove(key)?;
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        for (from, to) in entries_of(line, key) {
            let tidied = format!("{}{}", &text[..start + from], &text[start + to..]);
            if toml::from_str::<toml::Table>(&tidied).is_ok_and(|read| read == expected) {
                return Some((tidied, expected));
            }
        }
        start += line.len();
    }
    None
}

/// Where in `line` each `key = value` entry is, as the span to take out to
/// drop it: the whole line when the entry is the line, else the entry with
/// one comma beside it, in a one-line table. Strings are skipped whole, and
/// a value's own tables and lists with it; what this misreads, the read
/// back in [`field_taken_out`] refuses.
fn entries_of(line: &str, key: &str) -> Vec<(usize, usize)> {
    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    for (at, _) in line.match_indices(key) {
        let before = line[..at].trim_end();
        if !(before.is_empty() || before.ends_with('{') || before.ends_with(',')) {
            continue;
        }
        let after = &line[at + key.len()..];
        let Some(value) = after.trim_start().strip_prefix('=') else {
            continue;
        };
        let value_at = line.len() - value.len();
        let (mut depth, mut quote, mut escaped) = (0_i32, None::<u8>, false);
        let mut end = line.len();
        for (offset, &byte) in bytes[value_at..].iter().enumerate() {
            if let Some(open) = quote {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' && open == b'"' {
                    escaped = true;
                } else if byte == open {
                    quote = None;
                }
                continue;
            }
            match byte {
                b'"' | b'\'' => quote = Some(byte),
                b'{' | b'[' => depth += 1,
                b'}' | b']' if depth > 0 => depth -= 1,
                b',' | b'}' | b'#' | b'\n' | b'\r' if depth == 0 => {
                    end = value_at + offset;
                    break;
                }
                _ => {}
            }
        }
        let rest = &line[end..];
        if before.is_empty() && (rest.trim().is_empty() || rest.trim_start().starts_with('#')) {
            // The entry is the line.
            spans.push((0, line.len()));
        } else if let Some(after_comma) = rest.strip_prefix(',') {
            // Its comma after it, and the space before the next.
            let next = after_comma.len() - after_comma.trim_start_matches([' ', '\t']).len();
            spans.push((at, end + 1 + next));
        } else if rest.starts_with('}') && before.ends_with(',') {
            // The last entry: the comma before it.
            let value_end = line[..end].trim_end().len();
            spans.push((before.len() - 1, value_end));
        }
    }
    spans
}

/// A made skill's `skill.toml` with a notes grant written under another
/// name taken as the one grant there is, `notes`, with
/// skill notes on (#7245, lamp-c0a4, 18 Nov 01:00: OpenClaw's
/// "fruit notes" skill asked for `notes-write`, refused as a grant the lamp
/// doesn't have, and no repair was left in time). Only a name of notes
/// itself is taken (`note`, or `notes` or `note` then `-` or `_` and a
/// word, as `notes-write`, `notes_read`): it gives the skill nothing more
/// than the notes it asked for, which the say-back says. Each such grant is
/// written once as `notes`, in the text itself, so what is checked, said
/// and packed is one text; a skill written otherwise, or one that then
/// doesn't read as the same skill with `notes` for those grants, is given
/// back as it came, for the check to say why. Off, nothing changes.
pub fn notes_granted(text: &str) -> String {
    if !notes_on() {
        return text.to_owned();
    }
    // `note` or `notes`, any case, alone or then `-`, `_` or `:` and a
    // word of letters, digits, `-` or `_` (`notes-write`, `Notes_Read`,
    // `notes:write`, `notes-read-write`, `notes-v2`).
    fn of_notes(grant: &str) -> bool {
        let grant = grant.to_ascii_lowercase();
        grant != "notes"
            && (grant == "note"
                || ["notes", "note"].iter().any(|stem| {
                    grant.strip_prefix(stem).is_some_and(|rest| {
                        rest.len() > 1
                            && rest.starts_with(['-', '_', ':'])
                            && rest[1..]
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                    })
                }))
    }
    // A line without its trailing comment: a grant's name holds no `#`.
    fn uncommented(line: &str) -> &str {
        line.split('#').next().unwrap_or(line).trim_end()
    }
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return text.to_owned();
    };
    let Some(toml::Value::Array(grants)) = table.get("grants") else {
        return text.to_owned();
    };
    let Some(names) = grants
        .iter()
        .map(toml::Value::as_str)
        .collect::<Option<Vec<&str>>>()
    else {
        return text.to_owned();
    };
    if !names.iter().any(|grant| of_notes(grant)) {
        return text.to_owned();
    }
    let mut expected: Vec<&str> = Vec::new();
    for grant in &names {
        let grant = if of_notes(grant) { "notes" } else { grant };
        if !expected.contains(&grant) {
            expected.push(grant);
        }
    }
    // The one line that starts the top-level `grants`, and the line its
    // list ends on: one line, or several as an agent writes them (lamp-c0a4,
    // 18 Nov 03:27: OpenClaw's `notes-write` given back as it came).
    let lines: Vec<&str> = text.lines().collect();
    let at: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| {
            line.trim_start()
                .strip_prefix("grants")
                .is_some_and(|rest| rest.trim_start().starts_with('='))
        })
        .map(|(at, _)| at)
        .collect();
    let [at] = at[..] else {
        return text.to_owned();
    };
    // A grant's name holds no `]`: the list ends on the first line from
    // `at` that ends with one.
    let Some(end) = (at..lines.len()).find(|&line| uncommented(lines[line]).ends_with(']')) else {
        return text.to_owned();
    };
    let quoted: Vec<String> = expected
        .iter()
        .map(|grant| Value::from(*grant).to_string())
        .collect();
    let mut written: Vec<String> = lines[..at].iter().map(|line| (*line).to_owned()).collect();
    written.push(format!("grants = [{}]", quoted.join(", ")));
    written.extend(lines[end + 1..].iter().map(|line| (*line).to_owned()));
    let mut tidied = written.join("\n");
    if text.ends_with('\n') {
        tidied.push('\n');
    }
    let mut same = table.clone();
    same.insert(
        "grants".into(),
        toml::Value::Array(
            expected
                .iter()
                .map(|grant| toml::Value::String((*grant).to_owned()))
                .collect(),
        ),
    );
    if toml::from_str::<toml::Table>(&tidied).ok() != Some(same) {
        return text.to_owned();
    }
    let asked: Vec<&str> = names.into_iter().filter(|grant| of_notes(grant)).collect();
    eprintln!(
        "lamp-voice: a made skill tidied: its grant {} taken as notes",
        asked
            .iter()
            .map(|grant| named(grant))
            .collect::<Vec<_>>()
            .join(", ")
    );
    tidied
}

/// A made skill's `skill.toml` with the topics its own parts read in its
/// `[permissions] topics`, added when the model left them out: its
/// `[trigger]`'s topic (lamp-9adf, 11 Nov 05:36: "dims the light at 10 pm"
/// written on `clock/local` with no such grant, which `lamp-skills`
/// refuses: a skill reads only the topics it is given), and the faces in
/// view ([`FACES_TOPIC`]) for a step's look at a face, `body = { look_at =
/// "face" }` (lamp-9adf, 11 Nov 17:0x: "when someone sits down, look at
/// them and say hi" failed all three repairs on "a look at a face reads
/// humans/faces/tracked"). Its trigger and its look read those topics
/// whatever the grant says, so adding them gives the skill nothing its
/// parts didn't already name, and the say-back says them ([`plainly`]: the
/// trigger, and "turns to the face it sees"). No other grant is added: a
/// look still needs `body = true`, a real grant the person hears, which
/// the check asks the model for. Added as a line in `[permissions]`, the
/// topics written last in a one-line `topics` or as one of its own, so
/// what is checked, said and packed is one text; a skill written otherwise
/// (its grants inline or dotted, its topics over several lines), or one
/// that then doesn't read as the same skill with those topics more, is
/// given back as it came, and the check says why.
pub fn topic_granted(text: &str) -> String {
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return text.to_owned();
    };
    let trigger = table
        .get("trigger")
        .and_then(|trigger| trigger.get("topic"))
        .and_then(toml::Value::as_str);
    // A look at a face, as `lamp-skills` reads one: a `[[do]]` step's
    // `body` with `look_at = "face"`.
    let looks = table
        .get("do")
        .and_then(toml::Value::as_array)
        .is_some_and(|steps| {
            steps.iter().any(|step| {
                step.get("body")
                    .and_then(|body| body.get("look_at"))
                    .and_then(toml::Value::as_str)
                    == Some("face")
            })
        });
    let permissions = table.get("permissions");
    let granted: Vec<toml::Value> = match permissions.map(|granted| granted.get("topics")) {
        None | Some(None) => Vec::new(),
        Some(Some(toml::Value::Array(topics))) => topics.clone(),
        Some(Some(_)) => return text.to_owned(),
    };
    let mut topics = granted;
    let mut added = false;
    for topic in trigger.into_iter().chain(looks.then_some(FACES_TOPIC)) {
        if !topics.iter().any(|given| given.as_str() == Some(topic)) {
            topics.push(toml::Value::String(topic.to_owned()));
            added = true;
        }
    }
    if !added {
        return text.to_owned();
    }
    listed_in_permissions(text, &table, "topics", topics, "[trigger]")
}

/// `text` with `[permissions]`' `key` written as `list` on one line: in
/// place of its line, or a line of its own in `[permissions]`, or with no
/// `[permissions]` one before the line `before` ("[trigger]"; "[" for
/// the first table). Only the same skill (`table`) with that one list
/// written is taken; else `text` as it came, for the check to say why.
fn listed_in_permissions(
    text: &str,
    table: &toml::Table,
    key: &str,
    list: Vec<toml::Value>,
    before: &str,
) -> String {
    // Each a basic string, as JSON writes one: the round trip below holds
    // the text to the same list.
    let Some(quoted) = list
        .iter()
        .map(|item| item.as_str().map(|item| Value::from(item).to_string()))
        .collect::<Option<Vec<_>>>()
    else {
        return text.to_owned();
    };
    let line = format!("{key} = [{}]", quoted.join(", "));
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    match lines.iter().position(|line| line.trim() == "[permissions]") {
        Some(head) => {
            let end = lines[head + 1..]
                .iter()
                .position(|line| line.trim_start().starts_with('['))
                .map_or(lines.len(), |at| head + 1 + at);
            let key_of = |line: &str| line.split_once('=').map(|(key, _)| key.trim().to_owned());
            match (head + 1..end).find(|&at| key_of(&lines[at]).as_deref() == Some(key)) {
                Some(at) => lines[at] = line,
                None => lines.insert(head + 1, line),
            }
        }
        None if table.get("permissions").is_none() => {
            let Some(at) = lines
                .iter()
                .position(|line| line.trim_start().starts_with(before))
            else {
                return text.to_owned();
            };
            lines.splice(at..at, [format!("[permissions]\n{line}\n")]);
        }
        None => return text.to_owned(),
    }
    let mut granted_text = lines.join("\n");
    if text.ends_with('\n') {
        granted_text.push('\n');
    }
    let mut expected = table.clone();
    if let toml::Value::Table(permissions) = expected
        .entry("permissions")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()))
    {
        permissions.insert(key.to_owned(), toml::Value::Array(list));
    }
    match toml::from_str::<toml::Table>(&granted_text) {
        Ok(granted) if granted == expected => granted_text,
        _ => text.to_owned(),
    }
}

/// The actions part's call a made skill's step may make, and so be granted
/// ([`action_granted`]): the repeating reminder (`remind = { every }`,
/// `repeat_reminder`), the one remind step the brief teaches (#7245). A
/// one-off (`in`, `at`) stays the lamp's Schedule and is never granted.
pub const MADE_ACTIONS: [&str; 1] = ["repeat_reminder"];

/// A made skill's `skill.toml` with the actions part's call its own steps
/// make in its `[permissions] actions` ([`MADE_ACTIONS`]), added when the
/// model left it out (#9052, lamp-9adf 30 Nov: "remind me to drink water
/// every 30 minutes" refused on "repeat_reminder is not in [permissions]
/// actions", and the loosening then left the reminder out, a 30-minute
/// reminder made a skill that did nothing it was asked). As
/// [`topic_granted`]: the step makes that call whatever the grant says, so
/// adding it gives the skill nothing its step didn't name, and the
/// say-back says it. Any other action is never added: the check refuses
/// it, and the loosening leaves the step out and says so.
pub fn action_granted(text: &str) -> String {
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return text.to_owned();
    };
    let every = table
        .get("do")
        .and_then(toml::Value::as_array)
        .is_some_and(|steps| {
            steps.iter().any(|step| {
                step.get("remind")
                    .and_then(|remind| remind.get("every"))
                    .is_some()
            })
        });
    let mut actions = match table
        .get("permissions")
        .map(|granted| granted.get("actions"))
    {
        None | Some(None) => Vec::new(),
        Some(Some(toml::Value::Array(actions))) => actions.clone(),
        Some(Some(_)) => return text.to_owned(),
    };
    let [action] = MADE_ACTIONS;
    if !every || actions.iter().any(|given| given.as_str() == Some(action)) {
        return text.to_owned();
    }
    actions.push(toml::Value::String(action.to_owned()));
    let granted = listed_in_permissions(text, &table, "actions", actions, "[");
    if granted != text {
        eprintln!("lamp-voice: a made skill granted the action its remind step makes: {action}");
    }
    granted
}

/// The manners a made skill that starts itself is given by the lamp, never
/// refused (#6066 (a), the first builder's review, 20:14): the built-in
/// nudges' own (`skills/sip-of-water`): at most [`MANNERS_MOST_A_DAY`] runs a
/// day, never in [`MANNERS_QUIET`]'s hours, one an hour in the nudges'
/// `[budget]` group ([`MANNERS_GROUP`]) and a `[rest]` until morning after
/// [`MANNERS_RESTS_AFTER`] runs nobody noticed.
pub const MANNERS_MOST_A_DAY: u32 = 3;
/// The quiet hours a made skill is given: the nudges' night.
pub const MANNERS_QUIET: (&str, &str) = ("22:00", "08:00");
/// The `[budget]` group a made skill joins, one run an hour with it: the
/// wellbeing nudges', so a made skill never adds to how often the lamp
/// speaks up unasked.
pub const MANNERS_GROUP: &str = "wellbeing";
/// Ignored this many runs in a row, a made skill rests until morning.
pub const MANNERS_RESTS_AFTER: u32 = 2;
/// The runs an hour a made skill's [`MANNERS_GROUP`] `[budget]` gives it
/// when it names none: one, the nudges' own.
pub const MANNERS_PER_HOUR: u32 = 1;

/// A made skill that starts itself (a `[trigger]` table, no `tool`) with the
/// runtime's manners set where it has none of its own (#6066 (a)):
/// `most_a_day`, `[quiet]` (left out when its trigger names a time of its
/// own, `during`, which is the person's ask), `[budget]` and `[rest]`. One
/// it has, the person's ask for more, is kept, and [`plainly`] says it.
/// Added as lines, so what is checked, said and packed is one text; a skill
/// that can't be read, or doesn't start itself, is given back as it came.
pub fn mannered(text: &str) -> String {
    mannered_asked(text, &[])
}

/// [`mannered`], with the times the request named ([`keeps_quiet`]).
pub fn mannered_asked(text: &str, asked: &[(u32, u32)]) -> String {
    mannered_with(text, asked, false)
}

/// [`mannered_asked`], with whether the request asked for limits
/// ([`limits_asked`]). With [`LOOSE_ENVIRONMENT`] on and no limit asked, a
/// made skill is given none the person didn't ask for: no `most_a_day` or
/// shared `[budget]` (any the model wrote alone taken out), and `[quiet]`
/// only when it says something or hums ([`says_aloud`]), as
/// [`keeps_quiet`] holds it; its `[rest]` stays, so a skill ignored twice
/// rests (the first builder's yes on #6059, 22:44). Asked for, or off, the
/// manners are set as before.
pub fn mannered_with(text: &str, asked: &[(u32, u32)], limits: bool) -> String {
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return text.to_owned();
    };
    let Some(trigger) = table.get("trigger").and_then(toml::Value::as_table) else {
        return text.to_owned();
    };
    let set_limits = limits || !loose_on();
    if table.contains_key("tool") {
        return text.to_owned();
    }
    // Each manner the lamp's, bounded (Thirteen's and App Only's P2 on
    // #6103): what the skill wrote is clamped, never refused, so the
    // model can't choose a skill that speaks up more than the nudges do.
    let integer = |key: &str, of: Option<&toml::Value>| {
        of.and_then(|table| table.get(key))
            .and_then(toml::Value::as_integer)
    };
    let most_a_day = table
        .get("most_a_day")
        .and_then(toml::Value::as_integer)
        .unwrap_or(MANNERS_MOST_A_DAY.into())
        .clamp(1, MANNERS_MOST_A_DAY_AT_MOST.into());
    let per_hour = integer("per_hour", table.get("budget"))
        .unwrap_or(MANNERS_PER_HOUR.into())
        .clamp(1, MANNERS_PER_HOUR_AT_MOST.into());
    let after_ignored = integer("after_ignored", table.get("rest"))
        .unwrap_or(MANNERS_RESTS_AFTER.into())
        .clamp(1, MANNERS_RESTS_AFTER_AT_MOST.into());
    // The night stays quiet unless the skill runs only within the day, or
    // at a time the person asked for ([`within_day`]).
    // Loosened with no limit asked, only a skill that speaks keeps the
    // night quiet ([`LOOSE_ENVIRONMENT`]).
    let quiet = keeps_quiet(trigger, asked) && (set_limits || says_aloud(&table));
    // A grant no step uses is dropped (App Only's P2 on #6103): no step of
    // a made skill sends a message or takes the camera's picture, so
    // neither is kept, and the say-back names only what a step does.
    let unused = ["messages", "camera", "look"];
    let mut kept = Vec::new();
    let mut part: Option<String> = None;
    // Inside a multi-line string a line is text, never a header or a key
    // (Thirteen's shape 3 on #6103: a description line `[rest]`).
    let mut in_text = false;
    for line in text.lines() {
        let trimmed = line.trim();
        let quotes = line.matches("\"\"\"").count() + line.matches("'''").count();
        if in_text {
            in_text = quotes % 2 == 0;
            let manner = matches!(part.as_deref(), Some("quiet" | "budget" | "rest"));
            if !manner {
                kept.push(line);
            }
            continue;
        }
        if trimmed.starts_with('[') {
            part = Some(
                trimmed
                    .trim_matches(|c| c == '[' || c == ']')
                    .trim()
                    .to_owned(),
            );
        }
        let key = trimmed
            .split_once('=')
            .map(|(key, _)| key.trim().trim_matches('"'));
        // A dotted key (`quiet.from`, `permissions.messages`), by its parts
        // (Thirteen's shape 2).
        let (head, rest) = match key {
            Some(key) => match key.split_once('.') {
                Some((head, rest)) => (Some(head.trim().trim_matches('"')), Some(rest.trim())),
                None => (Some(key), None),
            },
            None => (None, None),
        };
        let dropped = match (part.as_deref(), head, rest) {
            (Some("quiet" | "budget" | "rest"), _, _) => true,
            (None, Some("most_a_day" | "quiet" | "budget" | "rest"), _) => true,
            (None, Some("permissions"), Some(grant)) => unused.contains(&grant.trim_matches('"')),
            (Some("permissions"), Some(key), _) => unused.contains(&key),
            _ => false,
        };
        in_text = quotes % 2 == 1;
        if !dropped {
            kept.push(line);
        }
    }
    let mut mannered = if set_limits {
        format!(
            "most_a_day = {most_a_day}\n{}\n",
            kept.join("\n").trim_end()
        )
    } else {
        format!("{}\n", kept.join("\n").trim_end())
    };
    if quiet {
        let (from, to) = MANNERS_QUIET;
        mannered.push_str(&format!("\n[quiet]\nfrom = \"{from}\"\nto = \"{to}\"\n"));
    }
    if set_limits {
        mannered.push_str(&format!(
            "\n[budget]\ngroup = \"{MANNERS_GROUP}\"\nper_hour = {per_hour}\n"
        ));
    }
    // A skill ignored twice rests till morning, loosened too (the first
    // builder's yes on #6059, 22:44: `[rest]` stays).
    mannered.push_str(&format!("\n[rest]\nafter_ignored = {after_ignored}\n"));
    // Taken when it reads as the same skill with its manners as set; a
    // skill written otherwise (a manner inline) is given back as it came,
    // and a manner past its bound is then unsaid ([`manners_plainly`]), so
    // the repair writes it plainly.
    let unasked = |set: &toml::Table| {
        !["most_a_day", "budget"]
            .iter()
            .any(|key| set.contains_key(*key))
    };
    let as_set = |set: &toml::Table| {
        if !set_limits {
            return unasked(set)
                && integer("after_ignored", set.get("rest")) == Some(after_ignored)
                && set.contains_key("quiet") == quiet
                && !set
                    .get("permissions")
                    .and_then(toml::Value::as_table)
                    .is_some_and(|granted| unused.iter().any(|key| granted.contains_key(*key)));
        }
        set.get("most_a_day").and_then(toml::Value::as_integer) == Some(most_a_day)
            && integer("per_hour", set.get("budget")) == Some(per_hour)
            && set
                .get("budget")
                .and_then(|budget| budget.get("group"))
                .and_then(toml::Value::as_str)
                == Some(MANNERS_GROUP)
            && integer("after_ignored", set.get("rest")) == Some(after_ignored)
            && set.contains_key("quiet") == quiet
            && !set
                .get("permissions")
                .and_then(toml::Value::as_table)
                .is_some_and(|granted| unused.iter().any(|key| granted.contains_key(*key)))
    };
    match toml::from_str::<toml::Table>(&mannered) {
        Ok(set) if as_set(&set) => mannered,
        _ => text.to_owned(),
    }
}

/// Whether a made skill carries the lamp's manners as [`mannered`] sets
/// them (Thirteen's and App Only's P2 on #6103, option 2): one that starts
/// itself (a `[trigger]`, no `tool`) has all four at the lamp's values,
/// `most_a_day` 1 to 6, `[budget]` the nudges' group with 1 or 2 an hour,
/// `[rest]` after 1 to 3, and `[quiet]` 22:00-08:00 unless its time runs as
/// said ([`within_day`]), and no grant no step uses (`messages`, `camera`,
/// `look`). Whatever shape the model wrote, inline or dotted, the table is
/// what is read. Anything else is true.
fn manners_kept(table: &toml::Table, asked: &[(u32, u32)]) -> bool {
    let Some(trigger) = table.get("trigger").and_then(toml::Value::as_table) else {
        return true;
    };
    if table.contains_key("tool") {
        return true;
    }
    let only = |part: &str, keys: &[&str]| {
        table
            .get(part)
            .and_then(toml::Value::as_table)
            .is_some_and(|part| part.keys().all(|key| keys.contains(&key.as_str())))
    };
    let integer = |part: &str, key: &str| {
        table
            .get(part)
            .and_then(|part| part.get(key))
            .and_then(toml::Value::as_integer)
    };
    let text = |part: &str, key: &str| {
        table
            .get(part)
            .and_then(|part| part.get(key))
            .and_then(toml::Value::as_str)
    };
    let in_range = |value: Option<i64>, most: u32| {
        value.is_some_and(|value| (1..=i64::from(most)).contains(&value))
    };
    let night = only("quiet", &["from", "to"])
        && text("quiet", "from") == Some(MANNERS_QUIET.0)
        && text("quiet", "to") == Some(MANNERS_QUIET.1);
    let quiet_kept = match keeps_quiet(trigger, asked) {
        false => !table.contains_key("quiet") || night,
        true => night,
    };
    let granted = table
        .get("permissions")
        .and_then(toml::Value::as_table)
        .is_some_and(|granted| {
            ["messages", "camera", "look"]
                .iter()
                .any(|key| granted.contains_key(*key))
        });
    in_range(
        table.get("most_a_day").and_then(toml::Value::as_integer),
        MANNERS_MOST_A_DAY_AT_MOST,
    ) && only("budget", &["group", "per_hour"])
        && text("budget", "group") == Some(MANNERS_GROUP)
        && in_range(integer("budget", "per_hour"), MANNERS_PER_HOUR_AT_MOST)
        && only("rest", &["after_ignored"])
        && in_range(
            integer("rest", "after_ignored"),
            MANNERS_RESTS_AFTER_AT_MOST,
        )
        && quiet_kept
        && !granted
}

/// What [`keep`] says of a paced skill: [`plainly`], once its manners are
/// as the lamp sets them ([`manners_kept`]); a skill the lamp couldn't
/// set them on is never kept unmannered, but unsaid ("parts manners"), so
/// the repair writes it plainly.
fn said_mannered(text: &str, asked: &[(u32, u32)]) -> Result<String, Refused> {
    let table: toml::Table = toml::from_str(text).map_err(unreadable)?;
    // Loosened, the manners are the person's ([`mannered_with`]): whatever
    // it carries is said, never refused ([`LOOSE_ENVIRONMENT`]).
    if !loose_on() && !manners_kept(&table, asked) {
        let unsaid = Unsaid::of("parts manners".to_owned());
        eprintln!(
            "lamp-voice: a made skill can't be said plainly: {}",
            unsaid.part
        );
        return Err(Refused(UNSAID.into(), Some(unsaid.repair(reads_on()))));
    }
    plainly_as(text, reads_on(), loose_on())
}

/// The most runs a day a made skill may ask for (Thirteen's bound on #6103).
pub const MANNERS_MOST_A_DAY_AT_MOST: u32 = 6;
/// The most runs an hour its group may give it.
pub const MANNERS_PER_HOUR_AT_MOST: u32 = 2;
/// The most runs nobody noticed before it rests.
pub const MANNERS_RESTS_AFTER_AT_MOST: u32 = 3;

/// The day a made skill may run in with no quiet hours: 08:00 to 22:00,
/// [`MANNERS_QUIET`]'s other side.
const DAY: (u32, u32) = (8 * 60, 22 * 60);

/// The longest `during` that runs at the night's hours with no quiet hours
/// over it: a time asked for in the person's own words ([`asked_windows`],
/// "dim the light at ten tonight"), at most 3 hours long. A window the
/// model chose alone, or a wider one, keeps the night quiet (Thirteen's
/// HOLD follow-up on #6103, 21:51).
const ASKED_TIME_MINUTES: u32 = 3 * 60;

/// How long after a single time the person named a window may run: "at
/// ten" is 22:00 to 23:00.
const ASKED_AT_MINUTES: u32 = 60;

/// Minutes in a day.
const DAY_MINUTES: u32 = 24 * 60;

/// A trigger's `during`, as minutes of the day, from and to.
fn during_minutes(during: &toml::Value) -> Option<(u32, u32)> {
    let at = |key: &str| {
        let (hours, minutes) = during.get(key)?.as_str()?.split_once(':')?;
        let (hours, minutes): (u32, u32) = (hours.parse().ok()?, minutes.parse().ok()?);
        (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
    };
    Some((at("from")?, at("to")?))
}

/// Whether a trigger's `during` lies wholly within [`DAY`], never across
/// midnight: it needs no quiet hours.
fn within_day(during: &toml::Value) -> bool {
    matches!(during_minutes(during), Some((from, to)) if DAY.0 <= from && from < to && to <= DAY.1)
}

/// Whether a trigger's `during` runs at a time the person asked for in
/// their own words: at most [`ASKED_TIME_MINUTES`] long and wholly within
/// one of `asked` ([`asked_windows`]), across midnight too.
fn runs_as_asked(during: &toml::Value, asked: &[(u32, u32)]) -> bool {
    let Some((from, to)) = during_minutes(during) else {
        return false;
    };
    let after = |at: u32, start: u32| (at + DAY_MINUTES - start) % DAY_MINUTES;
    let long = after(to, from);
    long > 0
        && long <= ASKED_TIME_MINUTES
        && asked.iter().any(|&(start, end)| {
            let (at_from, at_to, window) =
                (after(from, start), after(to, start), after(end, start));
            at_from < at_to && at_to <= window
        })
}

/// Whether a made skill keeps the night quiet: unless its `during` lies
/// within the day, or runs at a time the person asked for.
fn keeps_quiet(trigger: &toml::Table, asked: &[(u32, u32)]) -> bool {
    !trigger
        .get("during")
        .is_some_and(|during| within_day(during) || runs_as_asked(during, asked))
}

/// The times of day a request names in the person's own words, as windows
/// of minutes (Thirteen's HOLD follow-up on #6103): "from 22:00 to 22:30"
/// is that window; a single time, "at 10 pm", "at ten tonight", "lúc 10 giờ
/// tối", is it and the hour after ([`ASKED_AT_MINUTES`]). A bare hour with
/// no morning or evening, "at ten", is either. Only these let a made
/// skill's `during` run at night without quiet hours ([`mannered`]).
pub fn asked_windows(request: &str) -> Vec<(u32, u32)> {
    const WORDS: [&str; 12] = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
        "twelve",
    ];
    const LATER: [&str; 10] = [
        "pm",
        "p.m.",
        "p.m",
        "tonight",
        "evening",
        "night",
        "tối",
        "đêm",
        "chiều",
        "afternoon",
    ];
    const EARLIER: [&str; 5] = ["am", "a.m.", "a.m", "morning", "sáng"];
    let lower = request.to_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| c.is_whitespace() || ",;!?()".contains(c))
        .filter(|token| !token.is_empty())
        .collect();
    // Each time named, with where it was, as the minutes it may be.
    let mut times: Vec<(usize, Vec<u32>)> = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let token = token.trim_end_matches('.');
        // "22:00", "10:30pm", "10pm", "10h", "ten".
        let (digits, suffix) = token.split_at(
            token
                .find(|c: char| !(c.is_ascii_digit() || c == ':'))
                .unwrap_or(token.len()),
        );
        let (hour, minute) = match digits.split_once(':') {
            Some((hour, minute)) => (hour.parse::<u32>().ok(), minute.parse::<u32>().ok()),
            None => (digits.parse::<u32>().ok(), Some(0)),
        };
        let (hour, minute, suffix) = match (hour, minute) {
            (Some(hour), Some(minute)) if !digits.is_empty() => (hour, minute, suffix),
            _ => match WORDS.iter().position(|word| *word == token) {
                Some(index) => (index as u32 + 1, 0, ""),
                None => continue,
            },
        };
        if hour > 23 || minute > 59 || !matches!(suffix, "" | "pm" | "am" | "h" | "giờ") {
            continue;
        }
        let near: Vec<&str> = std::iter::once(suffix)
            .chain(tokens.iter().skip(at + 1).take(3).copied())
            .collect();
        let later = near.iter().any(|word| LATER.contains(word));
        let earlier = near.iter().any(|word| EARLIER.contains(word));
        let clock = digits.contains(':') || hour > 12;
        let hours: Vec<u32> = match (clock, later, earlier) {
            (true, _, _) if hour > 12 || !later => vec![hour],
            (_, true, _) => vec![if hour < 12 { hour + 12 } else { hour }],
            (_, _, true) => vec![if hour == 12 { 0 } else { hour }],
            // A bare hour, said as a time ("at ten"): morning or evening.
            _ if at > 0
                && ["at", "lúc", "from", "to", "until", "till", "đến"]
                    .contains(&tokens[at - 1]) =>
            {
                vec![hour % 12, hour % 12 + 12]
            }
            _ => continue,
        };
        times.push((
            at,
            hours.into_iter().map(|hour| hour * 60 + minute).collect(),
        ));
    }
    let mut windows = Vec::new();
    let mut used = vec![false; times.len()];
    for index in 0..times.len() {
        if used[index] {
            continue;
        }
        let (at, starts) = &times[index];
        // "from A to B": the next time named within a few words.
        let until = times.get(index + 1).filter(|(next, _)| {
            next - at <= 4
                && tokens[at + 1..*next]
                    .iter()
                    .any(|word| ["to", "until", "till", "đến", "-"].contains(word))
        });
        match until {
            Some((_, ends)) => {
                used[index + 1] = true;
                for &start in starts {
                    for &end in ends {
                        windows.push((start, end));
                    }
                }
            }
            None => {
                for &start in starts {
                    windows.push((start, (start + ASKED_AT_MINUTES) % DAY_MINUTES));
                }
            }
        }
    }
    windows
}

/// [`paced`]'s limits on speaking (#6062).
#[cfg(test)]
fn say_paced(text: &str) -> String {
    say_paced_with(text, None)
}

/// A cooldown of `secs` as a skill writes it: `"2h"`, `"5m"`, `"90s"`.
fn cooldown_line(secs: u64) -> String {
    if secs.is_multiple_of(3_600) {
        format!("cooldown = \"{}h\"", secs / 3_600)
    } else if secs.is_multiple_of(60) {
        format!("cooldown = \"{}m\"", secs / 60)
    } else {
        format!("cooldown = \"{secs}s\"")
    }
}

/// [`say_paced`], with the repeat the request asked for
/// ([`repeat_asked`]), read with [`LOOSE_ENVIRONMENT`] on alone. On (the
/// first builder's ruling on the lamp-9adf makes of 12 Nov 15:13-15:16):
///
/// - a skill that neither speaks nor hums has a cooldown of at least a
///   minute ([`LEAST_LOOSE_COOLDOWN_SECS`]): a missing or shorter one is
///   raised to it, and a longer one the model wrote is kept, never lowered
///   ("the first time I come in each morning" keeps its `"12h"`); the air
///   keeps its hour, a time of day runs once at its minute, and a touch on
///   the lamp (any `controls/…` topic, a pat on the head too) answers each
///   deliberate touch, so none of them is changed;
/// - a repeat asked ("every five minutes while I am at my desk") runs
///   while its trigger holds: its `rearm` is taken out and its `cooldown`
///   is the asked interval, a minute at least (the air's an hour); never
///   on a time of day or a face coming into view, which run once each time;
/// - with no repeat asked, a held state with no `rearm` ("when I'm at my
///   desk") gains `rearm = "ends"`: once each time it holds.
///
/// Its `[rest]` stays either way ([`mannered_with`]).
fn say_paced_with(text: &str, repeat: Option<u64>) -> String {
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return text.to_owned();
    };
    let Some(trigger) = table.get("trigger").and_then(|trigger| trigger.as_table()) else {
        return text.to_owned();
    };
    let topic = trigger.get("topic").and_then(|topic| topic.as_str());
    let says = says_aloud(&table);
    let loose = loose_on();
    let mut set: Vec<(&str, String)> = Vec::new();
    let mut taken: Vec<&str> = Vec::new();
    let repeat =
        repeat.filter(|_| loose && ![Some(CLOCK_TOPIC), Some(FACES_TOPIC)].contains(&topic));
    // The air keeps its hour whatever it does: its level hovers about its
    // line. A say elsewhere, with [`LOOSE_ENVIRONMENT`] on, as often as
    // asked, at most once a minute; and so anything else on, but a time of
    // day, which runs once at its minute, and a touch, which answers each
    // deliberate touch.
    let touch = topic.is_some_and(|topic| topic.starts_with("controls/"));
    let least = if says && loose && topic != Some(AIR_TOPIC) {
        Some((LEAST_LOOSE_SAY_COOLDOWN_SECS, "1m"))
    } else if says {
        Some((LEAST_SAY_COOLDOWN_SECS, "1h"))
    } else if topic == Some(AIR_TOPIC) {
        Some((LEAST_AIR_COOLDOWN_SECS, "1h"))
    } else if topic == Some(STOOD_UP_TOPIC) {
        Some((LEAST_STOOD_UP_COOLDOWN_SECS, "1m"))
    } else if loose && topic != Some(CLOCK_TOPIC) && !touch {
        Some((LEAST_LOOSE_COOLDOWN_SECS, "1m"))
    } else {
        None
    };
    if let Some(every) = repeat {
        let least = if topic == Some(AIR_TOPIC) {
            LEAST_AIR_COOLDOWN_SECS
        } else {
            LEAST_LOOSE_COOLDOWN_SECS
        };
        let every = every.max(least);
        if cooldown_secs(trigger) != Some(every) {
            set.push(("cooldown", cooldown_line(every)));
        }
        if trigger.contains_key("rearm") {
            taken.push("rearm");
        }
    } else if let Some((least, line)) = least
        && cooldown_secs(trigger).is_none_or(|secs| secs < least)
    {
        // Only ever raised to the floor: a longer cooldown the model wrote
        // is the person's ("the first time each morning", `"12h"`).
        set.push(("cooldown", format!("cooldown = \"{line}\"")));
    }
    // A held state ("when I'm at my desk", `room/presence` someone true)
    // with no `rearm` and no repeat asked would run on each message while
    // it holds, or each minute with the floor: once each time it holds
    // (`rearm = "ends"`, the first builder's ruling for "when I'm
    // present"). Never on a time of day, a face or a getting up, each run
    // once already, nor the air, which keeps its hour.
    if loose
        && repeat.is_none()
        && !trigger.contains_key("rearm")
        && trigger.get("when").and_then(toml::Value::as_str) != Some("appears")
        && topic.is_some_and(|topic| {
            ![CLOCK_TOPIC, FACES_TOPIC, STOOD_UP_TOPIC, AIR_TOPIC].contains(&topic)
        })
    {
        set.push(("rearm", "rearm = \"ends\"".to_owned()));
    }
    // A face coming into view: a frame without one and the face again is
    // still the one there, never a new arrival (#6070, CLAUDE.md rule 8).
    // `lamp-skills` counts `absent_for` only with `when = "appears"`.
    if topic == Some(FACES_TOPIC) {
        if matches!(
            trigger.get("when").map(toml::Value::as_str),
            None | Some(Some("present"))
        ) {
            set.push(("when", "when = \"appears\"".to_owned()));
        }
        if duration_secs(trigger, "absent_for").is_none_or(|secs| secs < LEAST_FACE_ABSENT_SECS) {
            set.push(("absent_for", "absent_for = \"1m\"".to_owned()));
        }
    }
    if says
        && topic == Some("voice/state")
        && let Some((from, to)) = day_window(trigger)
    {
        let line = format!(
            "during = {{ from = \"{}\", to = \"{}\" }}",
            hhmm(from),
            hhmm(to)
        );
        let same = trigger.get("during").is_some_and(|during| {
            during.get("from").and_then(|v| v.as_str()) == Some(hhmm(from).as_str())
                && during.get("to").and_then(|v| v.as_str()) == Some(hhmm(to).as_str())
        });
        if !same {
            set.push(("during", line));
        }
    }
    if set.is_empty() && taken.is_empty() {
        return text.to_owned();
    }
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let Some(head) = lines.iter().position(|line| line.trim() == "[trigger]") else {
        return text.to_owned();
    };
    let end_of = |lines: &[String]| {
        lines[head + 1..]
            .iter()
            .position(|line| line.trim_start().starts_with('['))
            .map_or(lines.len(), |at| head + 1 + at)
    };
    let key_of = |line: &str| line.split_once('=').map(|(key, _)| key.trim().to_owned());
    // A key taken out (a repeat's `rearm`), its one line, before any is set.
    for key in taken {
        let end = end_of(&lines);
        if let Some(at) = (head + 1..end).find(|&at| key_of(&lines[at]).as_deref() == Some(key)) {
            lines.remove(at);
        }
    }
    let end = end_of(&lines);
    for (key, line) in set.into_iter().rev() {
        match (head + 1..end).find(|&at| key_of(&lines[at]).as_deref() == Some(key)) {
            Some(at) => lines[at] = line,
            None => lines.insert(head + 1, line),
        }
    }
    let mut paced = lines.join("\n");
    if text.ends_with('\n') {
        paced.push('\n');
    }
    // Only a change that still reads as the same skill is taken.
    match toml::from_str::<toml::Table>(&paced) {
        Ok(_) => paced,
        Err(_) => text.to_owned(),
    }
}

/// The sounds a made skill may play, by name, each as [`plainly`] says it:
/// only what the lamp ships. No skill sound ships as a file (`sounds/`), so
/// a made skill carries no audio and names no path: its one sound is the
/// voice's built-in cue, `cue = "hum"`, which `lamp-skills` takes in a
/// skill without a tool and the voice makes at its fixed quiet level.
const SOUNDS: [(&str, &str); 1] = [("hum", "hums softly")];

/// Why a sound step the lamp doesn't have is refused: another cue, a
/// `sound` file, a path.
const SOUND_NOT_SHIPPED: &str = "I can't do that yet: a sound other than its soft hum";

/// How the lamp answers what it can't do yet (#6066, the first builder's rule):
/// "I can't do that yet:" and what, never a refusal by a rule. Each one is
/// build work.
pub const CANT_YET: &str = "I can't do that yet:";

/// The `cannot:` sentences the making model's system prompt itself asks
/// for (`make_skill_local`'s `system_with`, `services`, `write_rules` and
/// `event_times`), kept here beside the brief so they can't drift (a test
/// holds each to the prompt): a DeepSeek `cannot:` with one of them is said
/// as it is and never handed to the lamp's agent (`LAMP_MAKE_SKILL_AGENT`,
/// the Reviewer-lead on #6439).
pub const BRIEFS_OWN_REFUSALS: &[&str] = &[
    "hear what is said",
    "know who someone is",
    "sending a message",
    REMINDER_ASK,
    "sending what you didn't say word for word",
    "adding an event with no day and time",
    "adding a calendar event while my clock isn't set",
    "You can ask me for it yourself any time",
    SENDS_ON_ITS_OWN,
    BRIEFS_SKILL_CANT,
    "deleting or changing what is in your services",
];

/// What a reminder at a time or every so often is, as the making model is
/// told it (`make_skill_local`'s `system_with`).
pub const REMINDER_IS_TIMER: &str = "A reminder at a time or every so often is the lamp's own \
timer, not a skill; a skill runs at a time only each day or on named days of the week";

/// How the brief's `cannot:` for a reminder ([`REMINDER_IS_TIMER`]) ends:
/// what to ask instead ([`REMINDER_ASK`] begins it).
pub const REMINDER_INSTEAD: &str =
    "Ask me for a reminder instead, like 'remind me every hour to stand up'.";

/// The mark of the brief's own refusal of a reminder ([`REMINDER_INSTEAD`]).
pub const REMINDER_ASK: &str = "Ask me for a reminder instead";

/// Whether the model's `cannot:` reason `why` is the brief's own refusal
/// of a reminder ([`REMINDER_ASK`]), as [`briefs_own_refusal`] reads it.
pub fn briefs_reminder_refusal(why: &str) -> bool {
    briefs_own_refusal_in(why, &[REMINDER_ASK])
}

/// The brief's own refusals ([`BRIEFS_OWN_REFUSALS`]) of a send: with a
/// service skill made as a task for the lamp's agent
/// ([`AGENT_SERVICES_ENVIRONMENT`] and a made skill's code on) the agent
/// sends through its `lamp-services` tools, so a DeepSeek `cannot:` with
/// one of them goes to the agent and is not said as it is (lamp-9adf, 13
/// Nov: 3 of 3 voice makes that send mail refused by DeepSeek, never
/// handed over).
pub const BRIEFS_SEND_REFUSALS: &[&str] = &["sending a message", SENDS_ON_ITS_OWN];

/// Whether the model's `cannot:` reason `why` is one of the brief's own
/// refusals of a send ([`BRIEFS_SEND_REFUSALS`]), as
/// [`briefs_own_refusal`] reads it.
pub fn briefs_send_refusal(why: &str) -> bool {
    briefs_own_refusal_in(why, BRIEFS_SEND_REFUSALS)
}

/// Whether the model's `cannot:` reason `why` is one of the brief's own
/// refusals ([`BRIEFS_OWN_REFUSALS`]), in any case, a verb's "-ing" said
/// as the prompt says it ("hearing what is said" for "hear what is said").
pub fn briefs_own_refusal(why: &str) -> bool {
    briefs_own_refusal_in(why, BRIEFS_OWN_REFUSALS)
}

/// The brief's own refusal of what a plain skill can't do yet (#7245): with
/// the one run path on, the lamp's agent makes it instead.
pub const BRIEFS_SKILL_CANT: &str = "Not possible yet: a skill can't";

/// Whether the model's `cannot:` reason `why` is [`BRIEFS_SKILL_CANT`], as
/// [`briefs_own_refusal`] reads it.
pub fn briefs_skill_cant(why: &str) -> bool {
    briefs_own_refusal_in(why, &[BRIEFS_SKILL_CANT])
}

/// The lamp's real limits a made skill's `cannot:` may name (#7245): the
/// brief's own refusals ([`BRIEFS_OWN_REFUSALS`]) but hearing, what
/// [`cant_yet`] names for a part, and a look-up on the web. A `cannot:`
/// naming none of them is the model's own slip, asked again once
/// (`make_skill_local`'s `handed_to_agent`).
const REAL_LIMITS: &[&str] = &[
    "know who someone is",
    "sending a message",
    "Ask me for a reminder instead",
    "sending what you didn't say word for word",
    "adding an event with no day and time",
    "adding a calendar event while my clock isn't set",
    "You can ask me for it yourself any time",
    SENDS_ON_ITS_OWN,
    BRIEFS_SKILL_CANT,
    "deleting or changing what is in your services",
    CODE_OF_ITS_OWN,
    ONE_PERSON,
    OTHER_SOUND,
    "a move of its own",
    "reading your linked services",
    "writing to a linked service",
    "code that puts other skills",
    "starting on a sound it hears",
    "starting when a reminder comes due",
    "starting on the news of your work",
    "starting on a touch",
    "starting on its own mood",
    "starting on how its parts are",
    "starting on a pause",
    "internet",
    "the web",
    "web page",
    "website",
    "online",
    "look up",
    "looking up",
];

/// Hearing the room, a real limit only with asks off ([`asks_on`]): with
/// them on, "when I say fruit notes" is the skill's own ask, no hearing
/// (lamp-c0a4, 18 Nov).
const HEARING_LIMITS: &[&str] = &["hear what is said", "starting on words it hears"];

/// Whether the model's `cannot:` reason `why` names one of the lamp's real
/// limits ([`REAL_LIMITS`], and hearing with asks off): never asked again.
pub fn real_limit(why: &str) -> bool {
    briefs_own_refusal_in(why, REAL_LIMITS)
        || (!asks_on() && briefs_own_refusal_in(why, HEARING_LIMITS))
}

/// [`briefs_own_refusal`], against `refusals`.
fn briefs_own_refusal_in(why: &str, refusals: &[&str]) -> bool {
    let plain = |text: &str| {
        text.to_lowercase()
            .replace("hearing ", "hear ")
            .replace("knowing ", "know ")
            .replace("sending ", "send ")
    };
    let why = plain(why);
    refusals.iter().any(|refusal| why.contains(&plain(refusal)))
}

/// The verbs of an ask the lamp itself would have to carry out, each with
/// the forms a request says it in: a skill's say beginning with one of
/// them, when the request asked the lamp to do it, tells the person to do
/// what they asked for ([`echoes_the_ask`]).
const ASKED_VERBS: [(&str, &[&str]); 7] = [
    ("check", &["check", "checks", "checking"]),
    ("look up", &["look up", "looks up", "looking up"]),
    ("find", &["find", "finds", "finding"]),
    ("read", &["read", "reads", "reading"]),
    ("search", &["search", "searches", "searching"]),
    (
        "summarize",
        &["summarize", "summarizes", "summarizing", "summarise"],
    ),
    ("get", &["get", "gets", "getting"]),
];

/// How a request asks to be told to do something itself: a reminder, never
/// the lamp's own work.
const TOLD_TO: [&str; 5] = [
    "remind me",
    "tell me to",
    "ask me to",
    "nudge me to",
    "get me to",
];

/// Why a made skill is refused when its say only hands the ask back
/// ([`echoes_the_ask`]): the lamp's own "can't do that yet", so the person
/// hears it plainly and, with `LAMP_MAKE_SKILL_AGENT`, the make goes to the
/// lamp's agent (lamp-9adf, 12 Nov 18:10: "check the weather and tell me if
/// I need an umbrella" was kept as a say "Check the weather now, please.").
pub const ECHOES_THE_ASK: &str =
    "I can't do that yet: doing that itself, rather than telling you to do it";

/// Whether a made skill's `toml` only tells the person to do what the
/// request `words` asked the lamp to do: a say beginning (after "please"
/// or "now") with one of [`ASKED_VERBS`] that the request says too, in a
/// request that asks for no reminder ([`TOLD_TO`]) and doesn't give those
/// words to say itself. Its say text and verb, for the repair's lines.
pub fn echoes_the_ask(toml: &str, words: &str) -> Option<(String, &'static str)> {
    let table: toml::Table = toml::from_str(toml).ok()?;
    let ask = words_of(words);
    let phrase = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
    if TOLD_TO.iter().any(|told| said_in(&phrase(told), &ask)) {
        return None;
    }
    table
        .get("do")?
        .as_array()?
        .iter()
        .filter_map(|step| say_text(step.get("say")?))
        .find_map(|text| {
            let said = words_of(&text);
            // Words the person gave the lamp to say are theirs.
            if said_in(&said, &ask) {
                return None;
            }
            let mut said = &said[..];
            while let [lead, rest @ ..] = said
                && ["please", "now"].contains(&lead.as_str())
            {
                said = rest;
            }
            ASKED_VERBS
                .iter()
                .find(|(verb, forms)| {
                    said.starts_with(&phrase(verb))
                        && forms.iter().any(|form| said_in(&phrase(form), &ask))
                })
                .map(|(verb, _)| (text.clone(), *verb))
        })
}

/// [`CANT_YET`] with what: "I can't do that yet: sending a message".
pub fn cant_yet(what: &str) -> String {
    format!("{CANT_YET} {what}")
}

/// What a repair is told when a hum sits beside a say or another hum:
/// `lamp-skills` plays one line or sound a run, so the extra hum goes.
const HUM_DROPPED: &str = "the lamp plays one line or hum a run, so leave out the extra cue = \
                           \"hum\" step, keeping its say or one hum";

/// A `cue` step's sound in plain words ([`SOUNDS`]), or none.
fn sound_plainly(cue: &toml::Value) -> Option<&'static str> {
    let name = cue.as_str()?;
    SOUNDS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, said)| *said)
}

/// What [`CAPPED_ONLY`] goes on to say with reads on.
const CAPPED_OR_READ: &str = "; or, for a read of one linked service, the [permissions] your \
                              instructions give for it";

/// What a skill added from a file says of itself in its `SKILL.md`, beside
/// `made: here` (`crate::upload_skill`): the manage helper holds it to
/// [`capped_added`] and never lets it take another skill's place.
pub const ADDED_FROM_FILE: &str = "added: file";

/// What the lamp says of a skill added from a file before what it does:
/// never said as the Store's.
pub const ADDED_LABEL: &str = "Added from a file, not from the Skills Store";

/// A skill added from a file (`crate::upload_skill`, `LAMP_SKILL_UPLOAD`)
/// held to the made skills' cap, with two differences: it never starts on
/// its own (no trigger, no `[ask]`), so it must have a function for the
/// model (`tool`), the only way it runs; and the model may say its note
/// (`speak`), its own answer in its own turn, as any tool's is.
pub fn capped_added(text: &str) -> Result<(String, Uses), Refused> {
    let table: toml::Table =
        toml::from_str(text).map_err(|_| Refused::new("its skill.toml can't be read"))?;
    if table.contains_key("trigger") || table.contains_key("while") {
        return Err(Refused::new(
            "it starts on its own, which a skill added from a file can't: it runs only when asked",
        ));
    }
    if table.contains_key("ask") {
        return Err(Refused::new(
            "it asks to be started by itself, which a skill added from a file never is",
        ));
    }
    if !table.get("tool").is_some_and(toml::Value::is_str) {
        return Err(Refused::new(
            "it has no tool to be asked for by, so it could never run",
        ));
    }
    held(&table, true, false)
}

/// What a skill made or added here is told of a `do.task` step or `grants`
/// (#6305): a script's task comes only from the Store or the owner's own
/// computer for now.
pub const SCRIPT_NOT_YET: &str = "a skill made on the lamp can't hand a task to a script yet";

/// Whether a `skill.toml`'s table has `grants` or a `[[do]]` step with a
/// `task` (`lamp_skills::task`, #6305).
fn carries_task(table: &toml::Table) -> bool {
    table.contains_key("grants")
        || table
            .get("do")
            .and_then(toml::Value::as_array)
            .is_some_and(|steps| {
                steps.iter().any(|step| {
                    step.as_table()
                        .is_some_and(|step| step.contains_key("task") || step.contains_key("run"))
                })
            })
}

/// [`capped`]'s check of a table, past its tool: `speak` taken only for a
/// skill added from a file ([`capped_added`]), or with `reads` on for one
/// that reads a linked service.
fn held(table: &toml::Table, added: bool, reads: bool) -> Result<(String, Uses), Refused> {
    // A skill's own ask phrases (#6772) are never a made one's, from the
    // voice or the app ([`tidied`] takes them out where it can): the model
    // writing it never claims what calls a skill in code (the
    // Reviewer-lead's P3 2 on #6842).
    // With [`ASKS_ENVIRONMENT`] on, a skill made here (never one added
    // from a file) may give the words the person named to start it, held
    // to [`made_asks`].
    // A skill added from a file (`crate::upload_skill::written`) only with
    // a tool, its trigger phrases, at most a Store skill's eight, each with
    // two words of its own. A made one's with one, its make holding the
    // rest to the person's line ([`asks_heard`], #8451).
    if table.contains_key("asks") {
        if !asks_on() || (added && !table.contains_key("tool")) {
            return Err(Refused::new(MADE_ASKS));
        }
        let (most, own) = match added {
            true => (MOST_ADDED_ASKS, OWN_WORDS),
            false => (MOST_MADE_ASKS, HEARD_OWN_WORDS),
        };
        made_asks_of(table, most, &|_| own)?;
    }
    match table.get("kind").map(|kind| kind.as_str()) {
        None | Some(Some("installable")) => {}
        _ => {
            return Err(Refused::new(
                "it isn't a kind of skill the lamp can make (only an installable one)",
            ));
        }
    }
    let Some(version) = table.get("version").and_then(|version| version.as_str()) else {
        return Err(Refused::new("it's missing its version number"));
    };
    // A script's task and its grants (#6305) only come from the Store or the
    // owner's own computer: a skill added here carries none, and one made
    // here only with its own switch on (#6307, [`code_held`] below).
    if carries_task(table) && added {
        return Err(Refused::new(SCRIPT_NOT_YET));
    }
    // A skill added from a file keeps the cap from before #6066 (App
    // Only's P2 on #6103): the lift is for a skill made on the lamp only.
    if added {
        return added_held(table, version);
    }
    // Its `[ask]`, as `lamp-skills` takes any (#6066): a nudge, a hello,
    // news or a reminder, each said back ([`plainly`]).
    let mut uses = Uses::default();
    if let Some(permissions) = table.get("permissions") {
        let Some(permissions) = permissions.as_table() else {
            return Err(Refused::new("the lamp couldn't tell what it would use"));
        };
        // Format 1's `look` gives the picture too, as `camera` does
        // (`lamp_skills::Permissions::sees_picture`).
        let format_2 = table.get("format").and_then(toml::Value::as_integer) == Some(2);
        let strings = |list: &toml::Value| -> Option<Vec<String>> {
            list.as_array()?
                .iter()
                .map(|item| item.as_str().map(str::to_owned))
                .collect()
        };
        let unclear = || Refused::new("the lamp couldn't tell what it would use");
        for (key, value) in permissions {
            let on = value.as_bool();
            match key.as_str() {
                "light" => uses.light = on.ok_or_else(unclear)?,
                "body" => uses.body = on.ok_or_else(unclear)?,
                "topics" => {
                    for topic in strings(value).ok_or_else(unclear)? {
                        if !uses.topics.contains(&topic) {
                            uses.topics.push(topic);
                        }
                    }
                }
                "actions" => uses.actions = strings(value).ok_or_else(unclear)?,
                "speak" if added => {}
                // Its voice: a read of a linked service said aloud
                // (#5288), or its own `say` step (#6055), held below to a
                // skill that has one.
                "speak" => uses.speak = on.ok_or_else(unclear)?,
                "messages" => uses.messages = on.ok_or_else(unclear)?,
                "camera" => uses.camera |= on.ok_or_else(unclear)?,
                "look" => uses.camera |= on.ok_or_else(unclear)? && !format_2,
                "known_faces" => uses.known_faces = on.ok_or_else(unclear)?,
                "who" => uses.who = on.ok_or_else(unclear)?,
                "output_limits" => uses.output_limits = on.ok_or_else(unclear)?,
                // A linked service: a read (#5288), or with its switch a
                // write (#6066), as lamp-skills' check takes them. Off, the
                // lamp can't yet.
                "services" => {
                    let services = value.as_table().ok_or_else(unclear)?;
                    for (code, how) in services {
                        match how.as_str() {
                            Some("read") if reads => uses.reads.push(code.clone()),
                            Some("read") => {
                                return Err(Refused::new(cant_yet("reading your linked services")));
                            }
                            Some("write") if !writes_on() => {
                                return Err(Refused::new(cant_yet(SENDS_ON_ITS_OWN)));
                            }
                            Some("write") if !lamp_services::skill_writes::writable(code) => {
                                return Err(Refused::new(cant_yet(&format!(
                                    "writing to your {} on its own",
                                    service_name(code)
                                ))));
                            }
                            Some("write") => uses.writes.push(code.clone()),
                            _ => {
                                return Err(Refused::new(cant_yet("writing to a linked service")));
                            }
                        }
                    }
                }
                // Any other key is lamp-skills' check's to take or refuse:
                // a core grant, an add-on's, or a word it doesn't know.
                _ => {}
            }
        }
    }
    // Its voice only for what it reads to the owner, or for its own say
    // step (#6062): its exact words, said as written with no functions
    // ([`say_text`]), never a note, a list or what the voice keeps.
    if !added {
        let steps = || {
            table
                .get("do")
                .and_then(|steps| steps.as_array())
                .into_iter()
                .flatten()
        };
        let says: Vec<&toml::Value> = steps().filter_map(|step| step.get("say")).collect();
        // The make's own marker as its words (lamp-9adf, 18 Nov): a draft
        // the model got wrong, refused for its repair whatever the
        // switches, so never a skill that reads a note aloud.
        if says_a_marker(table) {
            let net = crate::make_no_cannot::net_by_agent();
            let markers = if net {
                format!("A {} or {CANNOT} line", crate::make_no_cannot::NEEDS_NET)
            } else {
                format!("A {CANNOT} line")
            };
            return Err(Refused(
                SAY_IS_MARKER.into(),
                Some(format!(
                    "The lamp refused it: {SAY_IS_MARKER}. {markers} is the whole answer, one \
                     line and no blocks, never the words of a say step."
                )),
            ));
        }
        // Words too long are told as that, with the numbers (#7245),
        // never as words that aren't exact.
        if let Some(why) = says.iter().find_map(|say| say_too_long(say)) {
            return Err(Refused::new(why));
        }
        if let Some(why) = steps()
            .filter_map(|step| step.get("remind"))
            .find_map(remind_too_long)
        {
            return Err(Refused::new(why));
        }
        if says.iter().any(|say| say_text(say).is_none()) {
            return Err(Refused::new(SAY_NOT_TEXT));
        }
        // Code of its own (#6307): a `task` step, or a `run` step whose
        // script does the whole job (#8157), and its grants, only with
        // their switch; off, what the lamp can't do yet.
        let tasks: Vec<&toml::Value> = steps().filter_map(code_step).collect();
        if !tasks.is_empty() || table.contains_key("grants") {
            if !scripts_on() {
                return Err(Refused::new(cant_yet(CODE_OF_ITS_OWN)));
            }
            uses.grants = code_held(table, &tasks, &uses)?;
            uses.code = true;
            uses.agent_task = agent_task(table);
            uses.every = watch_every(table);
        }
        // A step the lamp can't do yet in a made skill, said so before the
        // check refuses it (#6066): a send or a write, a move of its own, a
        // sound other than the hum ([`SOUNDS`]: a made skill carries no
        // audio).
        if let Some(what) = steps().find_map(step_cant_yet) {
            return Err(Refused::new(match what {
                OTHER_SOUND => SOUND_NOT_SHIPPED.to_owned(),
                what => cant_yet(what),
            }));
        }
        // A write (#6066): fixed whole in the file, one of the kinds
        // lamp-services sends, its service granted as a write; where it
        // goes kept for the say-back and the app's list. Refused for a
        // repair with the check's own words, never said or journaled with
        // a value.
        for write in steps().filter_map(|step| step.get("write")) {
            let content = write_content(write).ok_or_else(|| {
                Refused(
                    WRITE_NOT_FIXED.into(),
                    Some(format!(
                        "The lamp refused it: {WRITE_NOT_FIXED}. {WRITE_ONLY}"
                    )),
                )
            })?;
            if let Err(why) = lamp_services::skill_writes::check(&content) {
                return Err(Refused(
                    WRITE_NOT_FIXED.into(),
                    Some(format!("The lamp refused it: {why}. {WRITE_ONLY}")),
                ));
            }
            let code = content["service"].as_str().unwrap_or_default();
            if !uses.writes.iter().any(|granted| granted == code) {
                return Err(Refused(
                    WRITE_NOT_FIXED.into(),
                    Some(format!(
                        "The lamp refused it: its write needs [permissions] services = {{ {code} = \"write\" }}. {WRITE_ONLY}"
                    )),
                ));
            }
            for to in write_reaches(&content) {
                if !uses.sends_to.contains(&to) {
                    uses.sends_to.push(to);
                }
            }
        }
        let cues: Vec<&toml::Value> = steps().filter_map(|step| step.get("cue")).collect();
        // One say or sound a run, as `lamp-skills` takes it.
        if says.len() > 1 {
            return Err(Refused::new(
                "it would say more than one line, and a made skill says one short line",
            ));
        }
        // A hum beside its line, or a second hum: the repair drops it
        // quietly, the line kept (the owner: lifting limits makes it
        // simpler for the person, never a scolding). A step that is only
        // the hum is taken out before this ([`tidied`]); one sharing its
        // step with more gets here.
        if says.len() + cues.len() > 1 {
            return Err(Refused::new(HUM_DROPPED));
        }
        if (!says.is_empty() || !cues.is_empty()) && !uses.speak {
            return Err(Refused::new(VOICE_NOT_ASKED));
        }
        if uses.speak && says.is_empty() && cues.is_empty() && uses.reads.is_empty() {
            return Err(Refused::new(
                "it asks for its voice but never says anything; a made skill asks for its voice \
                 only with a say step or its hum",
            ));
        }
        // Paced as [`paced`] sets it (#6062): at most once an hour, and on
        // the lamp's resting never at night. Only a skill not paced so,
        // such as one whose window is all night, gets here.
        let trigger = table.get("trigger").and_then(|trigger| trigger.as_table());
        if (!says.is_empty() || !cues.is_empty())
            && let Some(trigger) = trigger
        {
            // A minute with [`LOOSE_ENVIRONMENT`] on: as often as asked.
            let least = least_say_cooldown_secs();
            if cooldown_secs(trigger).is_none_or(|secs| secs < least) {
                return Err(Refused::new(if least < LEAST_SAY_COOLDOWN_SECS {
                    "it would speak more than once a minute; a made skill that speaks has \
                     cooldown = \"1m\" or longer"
                } else {
                    "it would speak more than once an hour; a made skill that speaks has \
                     cooldown = \"1h\" or longer"
                }));
            }
            let resting =
                trigger.get("topic").and_then(|topic| topic.as_str()) == Some("voice/state");
            if resting && !trigger.get("during").is_some_and(in_say_hours) {
                return Err(Refused::new(
                    "it would speak when the lamp is resting at night, maybe to an empty room; \
                     drop its say step, or have it run between 07:00 and 22:00",
                ));
            }
        }
    }
    Ok((version.to_owned(), uses))
}

/// A made skill's code as its `skill.toml` names it (#6307, with
/// [`SCRIPTS_ENVIRONMENT`] on): exactly one `[[do]]` step that is a `task`
/// alone, `task = { task = "what it does", run = "scripts/main.py" }`
/// (#6305's `do.task`), its words plain and at most [`MOST_TASK_CHARS`],
/// its `run` a Python file under [`SCRIPTS_FOLDER`]; and a `grants` list of
/// [`GRANTS`] (none when it has no list), each once, and `net` beside them
/// for the lamp's own task for its agent ([`agent_task`]) with
/// `LAMP_TASK_NET` on, and for its own code with `LAMP_TASK_NET_GATEWAY`
/// on too (#7742). No write beside it:
/// the person's yes is to its code, not to a send. Its grants, or why not.
fn code_held(
    table: &toml::Table,
    tasks: &[&toml::Value],
    uses: &Uses,
) -> Result<Vec<String>, Refused> {
    if !uses.writes.is_empty() {
        return Err(Refused::new(cant_yet(
            "running code of its own and sending on its own in one skill",
        )));
    }
    let [task] = tasks else {
        return Err(scripts_not_held(if tasks.is_empty() {
            "grants with no task step to run its code"
        } else {
            "more than one task step"
        }));
    };
    let alone = table
        .get("do")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter(|step| code_step(step).is_some())
        .all(|step| step.as_table().is_some_and(|step| step.len() == 1));
    if !alone {
        return Err(scripts_not_held("a task step with another kind beside it"));
    }
    // A `run` step (#8157): the script it names, no words of its own.
    let run = match task {
        toml::Value::String(run) => Some(run.as_str()),
        toml::Value::Table(task) => {
            // Beside them only the lamp's own `tell` of a watch made to
            // speak when something holds (`crate::make_no_cannot::TELL_ONCE`,
            // #8089), as lamp-skills takes it.
            let tell_ok = |key: &String| {
                key == "tell"
                    && task.get("tell").and_then(toml::Value::as_str)
                        == Some(crate::make_no_cannot::TELL_ONCE)
            };
            if task
                .keys()
                .any(|key| key != "task" && key != "run" && !tell_ok(key))
            {
                return Err(scripts_not_held(
                    "a task step with a key other than task and run",
                ));
            }
            let words = task.get("task").and_then(toml::Value::as_str).unwrap_or("");
            if !task_words_plain(words) {
                return Err(scripts_not_held(
                    "a task's words, empty, too long or not plain",
                ));
            }
            task.get("run").and_then(toml::Value::as_str)
        }
        _ => return Err(scripts_not_held("a task step that isn't a table")),
    };
    let runs = run.is_some_and(|run| script_path_ok(run) && run.ends_with(RUNNABLE_ENDING));
    if !runs {
        return Err(scripts_not_held(
            "a task's run, not a .py file under scripts/",
        ));
    }
    let mut grants: Vec<String> = Vec::new();
    if let Some(list) = table.get("grants") {
        let Some(list) = list.as_array() else {
            return Err(scripts_not_held("grants that aren't a list"));
        };
        for grant in list {
            let Some(grant) = grant.as_str() else {
                return Err(scripts_not_held("a grant that isn't a name"));
            };
            if grant == SKILLS_GRANT.0 {
                return Err(Refused::new(cant_yet(SKILLS_GRANT.1)));
            }
            // A linked service's grant, only for a service task for the
            // lamp's agent (`LAMP_AGENT_SERVICES`, #6432's ruling).
            let service = agent_services_here() && service_grant(grant).is_some();
            // The internet, with `LAMP_TASK_NET` on, for the lamp's own
            // task for its agent, on its trigger too (the owner's ruling,
            // 17 Nov); its run reaches the web only with the owner's kept
            // yes. With `LAMP_TASK_NET_GATEWAY` on too, for a made skill's
            // own code, whoever wrote it (the owner's ruling, 18 Nov,
            // #7742): kept and put on alike, so the manage helper, with no
            // make on its thread, puts on what the voice kept.
            let net = grant == crate::skill_task_yes::NET.0
                && crate::skill_task_yes::net_on()
                && (agent_task(table)
                    || net_code_here()
                    || crate::skill_task_yes::gateway_net_on());
            if !service && !net && !GRANTS.iter().any(|(name, _)| *name == grant) {
                eprintln!(
                    "lamp-voice: a made skill's code asks for a grant the lamp doesn't have: {}",
                    named(grant)
                );
                let names: Vec<&str> = GRANTS.iter().map(|(name, _)| *name).collect();
                return Err(Refused(
                    SCRIPTS_NOT_HELD.into(),
                    Some(format!(
                        "The lamp refused its code: a grant it doesn't have. Grants are only {}. \
                         {SCRIPTS_ONLY}",
                        names.join(", ")
                    )),
                ));
            }
            if !grants.iter().any(|kept| kept == grant) {
                grants.push(grant.to_owned());
            }
        }
    }
    Ok(grants)
}

/// The `run` of a made skill's `task` step, or its `run` step's script
/// (#8157): the file its code starts at.
pub fn task_run(toml: &str) -> Option<String> {
    let table: toml::Table = toml::from_str(toml).ok()?;
    table
        .get("do")?
        .as_array()?
        .iter()
        .find_map(|step| match code_step(step)? {
            toml::Value::String(run) => Some(run.clone()),
            task => task.get("run")?.as_str().map(str::to_owned),
        })
}

/// A `[[do]]` step's code (#6307, #8157): its `task` table, or the script
/// a `run` step names (`run = "scripts/main.py"`, a script that does the
/// whole job with no agent); none for any other step.
fn code_step(step: &toml::Value) -> Option<&toml::Value> {
    step.get("task")
        .or_else(|| step.get("run").filter(|run| run.is_str()))
}

/// A made skill's code held to its `skill.toml` (#6307): code only with a
/// `task` step, a `task` step only with code, and its `run` one of the
/// files written.
fn code_matches(files: &Files, uses: &Uses) -> Result<(), Refused> {
    match (uses.code, files.scripts.is_empty()) {
        (false, true) => Ok(()),
        (false, false) => Err(scripts_not_held("code with no task step to run it")),
        (true, true) => Err(scripts_not_held("a task step with no code written")),
        (true, false) => {
            let run = task_run(&files.toml).unwrap_or_default();
            if files.scripts.iter().any(|(path, _)| *path == run) {
                Ok(())
            } else {
                Err(scripts_not_held("a task's run that names no file written"))
            }
        }
    }
}

/// The Python a made skill's scripts are parsed with as it is made (#6749
/// E): the lamp's own. A script is never run here: [`PARSES`] reads it from
/// stdin alone and hands it to Python's own parser.
pub const PYTHON: &str = "/usr/bin/python3";
/// What [`PYTHON`] runs, with `-I` (no environment, user site or working
/// folder on its path): the bytes on its stdin parsed, never compiled to
/// run, nor run. Bytes, not text, so the parse never hangs on the
/// locale's encoding: Python reads a script's source as UTF-8.
const PARSES: &str = "import ast,sys; ast.parse(sys.stdin.buffer.read())";
/// The longest one script's parse is waited for: Python starts and parses
/// 8 KiB in well under it on the lamp.
const PARSE_WITHIN: Duration = Duration::from_secs(2);
/// How often [`parsed`] looks whether Python has ended.
const PARSE_POLL: Duration = Duration::from_millis(5);
/// The most of Python's words read after a parse that failed.
const MOST_PARSE_WORDS: u64 = 4 * 1024;
/// The most of a parse error's own words told the repair, in characters.
const MOST_PARSE_ERROR_CHARS: usize = 80;
/// The most of the script's line told the repair, in characters.
const MOST_PARSE_LINE_CHARS: usize = 80;
// A script is written to Python's stdin whole before its end is awaited:
// within any pipe's buffer, so the write never waits on Python.
const _: () = assert!(MOST_SCRIPT_BYTES <= 16 * 1024);

/// Why a made skill is refused when a script it wrote isn't Python that
/// parses (#6749 E), the lamp's reason; the person hears [`NOT_MADE_TRY`]
/// once its repairs are used up, and the repair is told where it broke.
pub const SCRIPT_DOESNT_PARSE: &str = "its code isn't Python that parses";

/// How a made skill's code reaches the lamp, told the making model
/// (`make_skill_local`) and a repair of code that didn't parse: the lamp's
/// own `lampos` SDK on the lamp (`sdk/python`), as a run's script imports
/// it, its calls named as they are, so no module or keyword is guessed
/// (lamp-9adf, 13 Nov: `from lamp import light` and
/// `light.set_light(..., for="59s")`).
pub const SCRIPT_SDK: &str = "import asyncio; from lampos import Lamp; async def main(): lamp = \
     await Lamp.local(), then any lampos call (sdk.md has them all, when given), such as await lamp.device() (a dict; temperature_c maps each sensor to \
     degrees C; grant device), await lamp.air() (air), await lamp.light(colour, level, for_ms) (a \
     light step's colour, level 1-5, for_ms in ms; light), await lamp.say(text) (speak; never \
     on a trigger: print instead), await lamp.gesture(name) (body), await lamp.close(); last, asyncio.run(main())";

#[cfg(test)]
thread_local! {
    /// skill notes as a test of this thread sets it.
    static NOTES_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether a made skill may keep notes in this process.
pub fn notes_on() -> bool {
    #[cfg(test)]
    if let Some(on) = NOTES_HERE.with(std::cell::Cell::get) {
        return on;
    }
    false
}

/// [`notes_on`] for this test's thread alone.
#[cfg(test)]
pub(crate) fn set_notes_here(on: Option<bool>) {
    NOTES_HERE.with(|here| here.set(on));
}

/// The notes calls added to [`SCRIPT_SDK`] with skill notes on:
/// lamp-control's notes store as it bounds it (control/src/notes.rs).
pub const SCRIPT_NOTES_SDK: &str = "await lamp.notes.set(key, value) (keeps a small note on the \
     lamp, not a file the person opens: key 1-64 of A-Z a-z 0-9 . _ : -, value any JSON at most \
     16 KiB, at most 256 notes; notes), await lamp.notes.get(key) (the note kept, or None; \
     notes), ";

/// How a made skill's code reaches the lamp ([`SCRIPT_SDK`]), with its
/// notes calls when [`notes_on`]; off, [`SCRIPT_SDK`] exactly.
pub fn script_sdk() -> String {
    if !notes_on() {
        return SCRIPT_SDK.to_owned();
    }
    let close = "await lamp.close()";
    let at = SCRIPT_SDK.find(close).expect("SCRIPT_SDK closes the lamp");
    format!(
        "{}{SCRIPT_NOTES_SDK}{}",
        &SCRIPT_SDK[..at],
        &SCRIPT_SDK[at..]
    )
}

/// lamp-control's answer to "forget everything" (#7245): every made
/// skill's notes deleted (`{"notes_forget_skills": true}` on its owner's
/// socket, [`crate::skill_task_yes::CONTROL_SOCKET`]).
pub const NOTES_FORGET_SKILLS: &str = "notes_forget_skills";

/// Every made skill's notes forgotten by lamp-control at `control`
/// (#7245's "forget everything").
pub fn forget_all_notes_by(control: &Path) -> Result<(), String> {
    let answer = crate::tools::reached(
        control,
        &serde_json::json!({ NOTES_FORGET_SKILLS: true }),
        Duration::from_secs(2),
    )
    .ok_or("lamp-control couldn't be reached")?
    .ok_or("lamp-control didn't answer in time")?;
    match answer.get("error").and_then(serde_json::Value::as_str) {
        Some(why) => Err(why.to_owned()),
        None => Ok(()),
    }
}

/// [`forget_all_notes_by`] off the voice's turn, with [`notes_on`] alone:
/// off, nothing is sent. A failure is journaled.
pub fn forget_all_notes_soon() {
    if !notes_on() {
        return;
    }
    let control = control_socket();
    std::thread::spawn(move || {
        if let Err(why) = forget_all_notes_by(&control) {
            eprintln!("lamp-voice: made skills' notes were not forgotten: {why}");
        }
    });
}

#[cfg(test)]
thread_local! {
    /// lamp-control's socket as a test of this thread sets it.
    static CONTROL_HERE: std::cell::RefCell<Option<std::path::PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// lamp-control's socket [`forget_all_notes_soon`] asks: its own, or a
/// test's fake.
fn control_socket() -> std::path::PathBuf {
    #[cfg(test)]
    if let Some(here) = CONTROL_HERE.with(|here| here.borrow().clone()) {
        return here;
    }
    std::path::PathBuf::from(crate::skill_task_yes::CONTROL_SOCKET)
}

/// Words that tell the person a kept note is a file they can open
/// (#7245, First's ruling: a note is read back by the skill, never opened).
const OPEN_WORDS: [&str; 4] = ["open", "download", "folder", "document"];

/// The first say or task text of `toml` that promises a file the person
/// can open ("a file you can open"): a note is no such thing.
pub fn promises_a_file_to_open(toml: &str) -> Option<String> {
    let table: toml::Table = toml::from_str(toml).ok()?;
    let steps = table.get("do")?.as_array()?;
    steps
        .iter()
        .filter_map(|step| {
            step.get("say")
                .and_then(say_text)
                .or_else(|| Some(step.get("task")?.get("task")?.as_str()?.to_owned()))
        })
        .find(|text| {
            let words = words_of(text);
            words.iter().any(|word| word == "file" || word == "files")
                && words.iter().any(|word| OPEN_WORDS.contains(&word.as_str()))
        })
}

/// Why a made skill is refused when a say claims a file or a note its code
/// never keeps (#7245: on c0a4, 17 Nov, "Writing three facts about apples
/// into a file." with no step that wrote one).
pub const CLAIMS_A_FILE: &str = "its say claims a file no step writes";

/// The words a say claims a kept file or note with.
const FILE_WORDS: [&str; 6] = ["file", "files", "note", "notes", "saved", "saving"];

/// The first say of `toml` that claims a file or a note ([`FILE_WORDS`])
/// when none of `scripts`' `.py` files calls `lamp.notes.set`: what it
/// says, for its refusal ([`CLAIMS_A_FILE`]). None when no say claims one,
/// or the code does keep a note.
pub fn claims_a_file(toml: &str, scripts: &[(String, String)]) -> Option<String> {
    let keeps = scripts
        .iter()
        .any(|(path, text)| path.ends_with(RUNNABLE_ENDING) && text.contains("notes.set("));
    if keeps {
        return None;
    }
    let table: toml::Table = toml::from_str(toml).ok()?;
    table
        .get("do")?
        .as_array()?
        .iter()
        .filter_map(|step| say_text(step.get("say")?))
        .find(|text| {
            words_of(text)
                .iter()
                .any(|word| FILE_WORDS.contains(&word.as_str()))
        })
}

#[cfg(test)]
thread_local! {
    /// [`PYTHON`] as a test of this thread sets it.
    static PYTHON_HERE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    /// [`PARSE_WITHIN`] for a test of this thread that set its own Python.
    static PARSE_WITHIN_HERE: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
}

/// How long a test's own Python ([`set_python_here`]) is waited for: a test
/// that expects a real parse result must not race [`PARSE_WITHIN`] on a
/// loaded runner, where Python's start alone can pass 2 s (#7585). The
/// bound itself is tested only by a slow Python's case, with its own short
/// one.
#[cfg(test)]
const TEST_PARSE_WITHIN: Duration = Duration::from_secs(10);

/// The Python [`scripts_parse`] parses with: [`PYTHON`], or a test's.
fn python() -> PathBuf {
    #[cfg(test)]
    if let Some(python) = PYTHON_HERE.with(|here| here.borrow().clone()) {
        return python;
    }
    PathBuf::from(PYTHON)
}

/// How long [`scripts_parse`] waits for one script's parse:
/// [`PARSE_WITHIN`], or [`TEST_PARSE_WITHIN`] once a test set its Python.
fn parse_within() -> Duration {
    #[cfg(test)]
    if let Some(within) = PARSE_WITHIN_HERE.with(std::cell::Cell::get) {
        return within;
    }
    PARSE_WITHIN
}

/// [`python`] for this test's thread alone, waited for [`TEST_PARSE_WITHIN`]
/// while it is set.
#[cfg(test)]
pub(crate) fn set_python_here(python: Option<PathBuf>) {
    PARSE_WITHIN_HERE.with(|here| here.set(python.as_ref().map(|_| TEST_PARSE_WITHIN)));
    PYTHON_HERE.with(|here| *here.borrow_mut() = python);
}

/// A Python this machine runs, set for this test's thread ([`python`]):
/// [`PYTHON`] when it runs, else `python3` on the PATH; none when neither
/// does, and the test that needs one says it was skipped.
#[cfg(test)]
pub(crate) fn a_python_here() -> Option<PathBuf> {
    let found = [PathBuf::from(PYTHON), PathBuf::from("python3")]
        .into_iter()
        .find(|python| {
            Command::new(python)
                .args(["-I", "-c", "pass"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        });
    set_python_here(found.clone());
    found
}

/// What [`parsed`] found of one script.
#[derive(Debug)]
enum Parse {
    /// Python's parser took it.
    Parses,
    /// Python's parser refused it: the line it named, and its error ("SyntaxError:
    /// invalid syntax").
    Not { line: Option<usize>, error: String },
    /// Python couldn't tell: not started, not ended within its time, or
    /// ended with no parse error. Why, for the journal.
    Unchecked(String),
}

/// `text` parsed by `python` ([`PARSES`]), on its stdin alone, with an
/// empty environment from `/`, waited for at most `within`, then killed.
fn parsed(python: &Path, text: &str, within: Duration) -> Parse {
    let child = Command::new(python)
        .args(["-I", "-c", PARSES])
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(why) => return Parse::Unchecked(format!("python not started: {why}")),
    };
    if let Some(mut stdin) = child.stdin.take() {
        // A Python that ended before reading it is told by its end below.
        let _ = stdin.write_all(text.as_bytes());
    }
    let began = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if began.elapsed() < within => std::thread::sleep(PARSE_POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Parse::Unchecked(format!("python not ended within {within:?}"));
            }
        }
    };
    if status.success() {
        return Parse::Parses;
    }
    let mut words = Vec::new();
    if let Some(stderr) = child.stderr.take() {
        let _ = stderr.take(MOST_PARSE_WORDS).read_to_end(&mut words);
    }
    let words = String::from_utf8_lossy(&words);
    // Python's own traceback names the parsed source `<unknown>`, and its
    // last line is the error: anything else is Python failing, not the
    // script.
    let error = words
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .filter(|line| {
            line.split_once(':')
                .map_or(*line, |(kind, _)| kind)
                .ends_with("Error")
        });
    let Some(error) = error else {
        return Parse::Unchecked(format!("python ended {status} with no parse error"));
    };
    let line = words
        .lines()
        .filter_map(|line| line.trim().strip_prefix("File \"<unknown>\", line "))
        .filter_map(|rest| {
            rest.split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse()
                .ok()
        })
        .next_back();
    Parse::Not {
        line,
        error: cut_chars(error, MOST_PARSE_ERROR_CHARS),
    }
}

/// Each `.py` file of a made skill's code parsed as Python (#6749 E), before
/// its check and its say-back: one that doesn't parse is refused for a
/// repair, told the file, the line, Python's error and the line as written,
/// and the lamp's calls ([`SCRIPT_SDK`]). Nothing of it is run. A parse
/// Python can't tell ([`Parse::Unchecked`]) is journaled and leaves the
/// script as it is: the person's yes still stands before it runs.
fn scripts_parse(scripts: &[(String, String)]) -> Result<(), Refused> {
    let python = python();
    let within = parse_within();
    for (path, text) in scripts
        .iter()
        .filter(|(path, _)| path.ends_with(RUNNABLE_ENDING))
    {
        match parsed(&python, text, within) {
            Parse::Parses => {}
            Parse::Unchecked(why) => {
                eprintln!("lamp-voice: a made skill's {path} was not parsed: {why}");
            }
            Parse::Not { line, error } => {
                let kind = error
                    .split_once(':')
                    .map_or(error.as_str(), |(kind, _)| kind);
                let at = line.map_or(String::new(), |line| format!(" at line {line}"));
                eprintln!("lamp-voice: a made skill's code doesn't parse: {path}{at} ({kind})");
                let shown = line
                    .and_then(|line| text.lines().nth(line.checked_sub(1)?))
                    .map(str::trim)
                    .filter(|shown| !shown.is_empty())
                    .map_or(String::new(), |shown| {
                        format!(": {}", cut_chars(shown, MOST_PARSE_LINE_CHARS))
                    });
                return Err(Refused(
                    SCRIPT_DOESNT_PARSE.into(),
                    Some(format!(
                        "The lamp refused its code: {path} isn't Python that parses{at}, \
                         {error}{shown}. Reach the lamp only so: {}.",
                        script_sdk()
                    )),
                ));
            }
        }
    }
    Ok(())
}

/// [`held`] for a skill added from a file ([`capped_added`]): the cap
/// before #6066, unchanged (App Only's P2 on #6103): the light, the head,
/// [`TOPICS`] and its note (`speak`), nothing more.
fn added_held(table: &toml::Table, version: &str) -> Result<(String, Uses), Refused> {
    let mut uses = Uses::default();
    if let Some(permissions) = table.get("permissions") {
        let Some(permissions) = permissions.as_table() else {
            return Err(Refused::new("the lamp couldn't tell what it would use"));
        };
        for (key, value) in permissions {
            match (key.as_str(), value) {
                ("light", toml::Value::Boolean(on)) => uses.light = *on,
                ("body", toml::Value::Boolean(on)) => uses.body = *on,
                ("topics", toml::Value::Array(topics)) => {
                    for topic in topics {
                        match topic.as_str() {
                            Some(topic) if TOPICS.contains(&topic) => {
                                if !uses.topics.iter().any(|kept| kept == topic) {
                                    uses.topics.push(topic.to_owned());
                                }
                            }
                            _ => {
                                return Err(Refused::new(
                                    "it asks to read more than a made skill may",
                                ));
                            }
                        }
                    }
                }
                ("actions", toml::Value::Array(actions)) if actions.is_empty() => {}
                ("speak", toml::Value::Boolean(_)) => {}
                (
                    "look" | "camera" | "messages" | "known_faces" | "who" | "actions" | "services"
                    | "output_limits",
                    _,
                ) => {
                    return Err(Refused::new(
                        "it asks to use more than the light and the head, which a made skill can't",
                    ));
                }
                _ => return Err(Refused::new("the lamp couldn't tell what it would use")),
            }
        }
    }
    Ok((version.to_owned(), uses))
}

/// A `skill.toml` that isn't TOML at all (lamp-9adf, 3 Nov: voice and app
/// makes both refused so, and nothing said why): the parser's words are
/// said in the journal and go back to the model once, as the check's lines
/// do, so a slip of syntax is fixed rather than the make refused outright.
fn unreadable(error: toml::de::Error) -> Refused {
    let lines: Vec<String> = error
        .to_string()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && *line != "|")
        .map(str::to_owned)
        .collect();
    // The journal has where and what, never the quoted line: that is the
    // model's own text, which only the repair carries (as `check_reason`).
    eprintln!(
        "lamp-voice: a made skill's skill.toml can't be read: {}",
        match lines.as_slice() {
            [] => String::new(),
            [only] => only.clone(),
            [first, .., last] => format!("{first}: {last}"),
        }
    );
    let lines = lines.join(" / ");
    Refused(
        NOT_READABLE.into(),
        Some(format!("skill.toml is not TOML: {lines}")),
    )
}

/// What a made skill does, in plain words written from its `skill.toml`:
/// when it runs and what it does then. This, never the model's own
/// description, is the card's and what the lamp says before it asks to put
/// it on (Mobile on #4710, 3 Nov: lamp-0c89 kept "when someone says good
/// night, dim the light slowly over a minute" as any quiet minute from
/// 22:00 to 22:30, under a description that said what was asked). A
/// trigger or a step not put in plain words here is refused, so nothing is
/// kept that the person can't be told.
pub fn plainly(text: &str) -> Result<String, Refused> {
    plainly_with(text, reads_on())
}

/// [`plainly`], with a made skill's reads on or off ([`READS_ENVIRONMENT`]):
/// on, a skill whose one step reads a linked service is said with the
/// service, what it reads and the condition it is read under, "…, when
/// you're alone with the lamp, it reads you tomorrow's Google Calendar: …"
/// (the first builder's ruling on #5288). Off, such a step is unsaid.
pub fn plainly_with(text: &str, reads: bool) -> Result<String, Refused> {
    plainly_as(text, reads, false)
}

/// [`plainly_with`] for a skill made here, `general` with
/// [`LOOSE_ENVIRONMENT`] on: a part it can't say plainly is said in general
/// words ("changes the light", "moves its head", "says something"), never
/// refused; what the lamp can't do yet, and a read or a write, still are.
pub fn plainly_as(text: &str, reads: bool, general: bool) -> Result<String, Refused> {
    let table: toml::Table = toml::from_str(text).map_err(unreadable)?;
    // A read of a topic or a field the lamp doesn't have (#7357): refused
    // first, loosened or not, and repaired with the ones it has.
    if let Some((part, lines)) = unread(&table) {
        eprintln!("lamp-voice: a made skill reads what the lamp doesn't have: {part}");
        return Err(Refused(NOTHING_READS.into(), Some(lines)));
    }
    said_plainly(&table, reads, general).map_err(|unsaid| {
        // The part's keys and topic, never a value nor the model's words.
        eprintln!(
            "lamp-voice: a made skill can't be said plainly: {}",
            unsaid.part
        );
        // What the lamp can't do yet is said so, with no repair (#6066).
        if let Some(what) = &unsaid.cant {
            return Refused(cant_yet(what), None);
        }
        // Its lines go back to the model once, as the check's do, naming
        // what couldn't be said and how to write it so it can.
        Refused(UNSAID.into(), Some(unsaid.repair(reads)))
    })
}

/// What [`plainly`] couldn't say of a skill: the part, by its keys and its
/// trigger's topic alone (never a value, which may be the model's words or
/// the person's), for the journal and the repair; and whether it is the
/// trigger, so the repair lists the triggers that can be said.
struct Unsaid {
    part: String,
    trigger: bool,
    /// How to write the part so it is said, told the repair after the part
    /// whole, never cut with its keys ([`step_hint`]).
    hint: String,
    /// What the lamp can't do yet, said as [`cant_yet`] and never repaired
    /// (#6066).
    cant: Option<String>,
}

impl Unsaid {
    fn of(part: impl Into<String>) -> Self {
        Self {
            part: part.into(),
            trigger: false,
            hint: String::new(),
            cant: None,
        }
    }

    fn trigger(part: impl Into<String>) -> Self {
        Self {
            part: part.into(),
            trigger: true,
            hint: String::new(),
            cant: None,
        }
    }

    fn cant(what: impl Into<String>) -> Self {
        let what = what.into();
        Self {
            part: format!("can't yet: {}", named(&what)),
            trigger: false,
            hint: String::new(),
            cant: Some(what),
        }
    }

    /// The lines a repair is told: what couldn't be said, and how to write
    /// it so it can (on lamp-74ff, 10 Nov 17:39, an app make of "glow green
    /// when I come back to my desk" was refused twice, the repair told only
    /// the keys a trigger may have, never that its topic was the trouble).
    fn repair(&self, reads: bool) -> String {
        let fix = match (self.trigger, reads) {
            (true, _) => SAYABLE_TRIGGERS.to_owned(),
            (false, false) => PLAIN_ONLY.to_owned(),
            (false, true) => format!("{PLAIN_ONLY}{PLAIN_OR_READ}"),
        };
        format!(
            "{UNSAID_PART}{}{}. {fix}",
            cut_bytes(&self.part, MOST_UNSAID_PART_BYTES),
            self.hint
        )
    }
}

/// The lamp's reason when [`plainly`] refused, journaled; the repair is
/// told its own lines ([`Unsaid::repair`]), and the person, the repairs
/// used up, hears [`NOT_MADE_TRY`] ([`plain_reason`]; the owner, 11 Nov:
/// reasons "nobody understands").
pub const UNSAID: &str = "when it would run and what it would do didn't come out in plain \
                          words; try saying when it should run, like 'when I come to my desk', \
                          and what it should do, like 'glow green'";

/// Why [`capped`] refuses a say or the hum with no `speak = true`: the hum
/// named, and the permission the lamp's model wrote for it, `sound = true`,
/// which `lamp-skills` has no such key for (#10046: every "hum at noon"
/// was refused on "say something", its repairs keeping `sound`).
const VOICE_NOT_ASKED: &str = "it would say something or hum without asking for its voice: \
                               speak = true in [permissions], for the hum too (no permission \
                               is named sound)";

/// What a repair is told after a say step [`plainly`] couldn't say.
const SAY_TEXT_PART: &str =
    ": say = { text = \"the exact words\" }, at most 300 characters, no quotes";

/// What a repair is told after a sound step [`plainly`] couldn't say.
const SOUND_PART: &str = ": its one sound is cue = \"hum\"";

/// What a repair is told after a dim or `relative` light step [`plainly`]
/// couldn't say: each as `lamp_skills::light_call` takes it (lamp-9adf, 11
/// Nov 05:34: "dim the light a step at ten" written as a `relative` with
/// `until` failed all three repairs on the check's own words).
const LIGHT_PART: &str = ": relative = { dimmer = 1 }, for = \"10m\" takes only for, at most \
                          10m; dim = 1 to 4 takes only until = \"ends\"";

/// What a repair is told after a body step [`plainly`] couldn't say: each
/// as `lamp-skills` takes it (lamp-74ff, 11 Nov 09:48: a nod written with a
/// `for` failed all three repairs, twice, and `lamp-skills` refused it: "a
/// body mood goes with its for, and a for with a mood").
const BODY_PART: &str = ": body = { gesture = \"nod\" } takes no for; only mood = \"reading\" \
                         takes for, at most 2m";

/// What a repair is told after a step [`plainly`] couldn't say with more
/// than one kind in it (lamp-9adf and lamp-74ff, 11 Nov 10:01: "say hello
/// when I come back to my desk" written as one step with a gesture, a
/// light and a say, told only how to write a say, never repaired).
const ONE_KIND_PART: &str = ": one kind a [[do]] step: a light, a body and a say each a step \
                             of its own";

/// What a repair is told after a light step whose colour isn't one the
/// light has (`lamp_msgs::Light::COLOURS`, the list `lamp-skills`' check
/// holds it to).
fn colour_part() -> String {
    format!(
        ": colour is one of {}",
        lamp_msgs::Light::COLOURS.join(", ")
    )
}

/// The most a step's hints come to ([`step_hint`]), so a repair's lines
/// keep within [`MOST_REPAIR_BYTES`].
const MOST_HINT_BYTES: usize = 200;

/// How to write a `[[do]]` step [`plainly`] couldn't say, for the repair:
/// each kind in it judged on its own ([`step_plainly`]), and a hint for
/// each that fails, by what failed (a say's form, the hum, a dim, a colour
/// not in the light's list, a body's gesture or mood), then, for a step
/// with more than one kind, that each is a step of its own (lamp-9adf, 11
/// Nov 10:01: a say beside a light of an unknown colour was told only the
/// say's form, which was fine). One hint is said as it is; several after
/// one colon, by semicolons, at most [`MOST_HINT_BYTES`].
fn step_hint(step: &toml::Value) -> String {
    let Some(step) = step.as_table() else {
        return String::new();
    };
    let mut hints: Vec<String> = Vec::new();
    for (key, value) in step {
        let alone = toml::Value::Table(toml::Table::from_iter([(key.clone(), value.clone())]));
        if step_plainly(&alone).is_some() {
            continue;
        }
        let hint = match key.as_str() {
            "say" => SAY_TEXT_PART.to_owned(),
            "cue" | "sound" => SOUND_PART.to_owned(),
            "body" => BODY_PART.to_owned(),
            "light" => light_hint(value),
            _ => String::new(),
        };
        if !hint.is_empty() && !hints.contains(&hint) {
            hints.push(hint);
        }
    }
    if step.len() > 1 {
        hints.push(ONE_KIND_PART.to_owned());
    }
    let mut kept: Vec<&str> = Vec::new();
    let mut bytes = 0;
    for hint in &hints {
        let hint = hint.strip_prefix(": ").unwrap_or(hint);
        if bytes + hint.len() + 2 <= MOST_HINT_BYTES {
            bytes += hint.len() + 2;
            kept.push(hint);
        }
    }
    if kept.is_empty() {
        return String::new();
    }
    format!(": {}", kept.join("; "))
}

/// How to write a light step [`plainly`] couldn't say: a dim or a
/// `relative` as `lamp_skills::light_call` takes it ([`LIGHT_PART`]), or
/// a colour the light has ([`colour_part`]); else nothing more than its
/// keys.
fn light_hint(light: &toml::Value) -> String {
    let Some(light) = light.as_table() else {
        return String::new();
    };
    if light.contains_key("relative") || light.contains_key("dim") {
        return LIGHT_PART.to_owned();
    }
    match light.get("colour").map(toml::Value::as_str) {
        Some(Some(colour)) if lamp_msgs::Light::COLOURS.contains(&colour) => String::new(),
        Some(_) => colour_part(),
        None => String::new(),
    }
}

/// Whether a repair's `lines` carry a step's hint for what `lamp-skills`'
/// check would refuse alike: a dim or `relative`, a body or a colour, with
/// any other hint of the same step beside it (a step of more than one
/// kind, lamp-9adf, 11 Nov 10:01), so one repair is told all of it. Then
/// they go to the repair before the check's own words ([`keep_asked`]). A
/// step of more than one kind alone, which the check takes, still goes
/// to the check first.
fn hinted_first(lines: &str) -> bool {
    [LIGHT_PART, BODY_PART]
        .iter()
        .any(|hint| lines.contains(hint.strip_prefix(": ").unwrap_or(hint)))
        || lines.contains(colour_part().trim_start_matches(": "))
}

/// What a repair is told before the part [`plainly`] couldn't say.
const UNSAID_PART: &str = "Can't be said plainly: ";

/// The most of the part named in a repair: its keys may be many.
const MOST_UNSAID_PART_BYTES: usize = 110;

/// A key or a topic as the journal and a repair name it: a plain name, or
/// "another" for anything else (a key may be any text the model wrote).
fn named(text: &str) -> &str {
    let plain = (1..=32).contains(&text.len())
        && text
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || "/_-.".contains(letter));
    if plain { text } else { "another" }
}

/// Keys as named ([`named`]), at most six.
fn keys_named<'a>(keys: impl Iterator<Item = &'a String>) -> String {
    let keys: Vec<&str> = keys.map(|key| named(key)).collect();
    let mut said = keys[..keys.len().min(6)].join(", ");
    if keys.len() > 6 {
        said.push_str(" and more");
    }
    said
}

/// A `[[do]]` step's keys, a table's own keys after it: "light (dim, for)".
fn step_named(step: &toml::Value) -> String {
    let Some(step) = step.as_table() else {
        return "not a table".to_owned();
    };
    step.iter()
        .map(|(key, value)| match value.as_table() {
            Some(inner) => format!("{} ({})", named(key), keys_named(inner.keys())),
            None => named(key).to_owned(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// How a made skill's trigger is said when it can't be said plainly, with
/// [`LOOSE_ENVIRONMENT`] on ([`plainly_as`]).
const GENERAL_TRIGGER: &str = "When its moment comes";

/// What is said, loosened, of a made skill's parts beside its trigger and
/// steps that can't be said plainly (a `[[while]]`).
const GENERAL_CONDITIONS: &str = ", under conditions of its own";

/// The keys of a part that sends or writes, or uses the camera or the
/// microphone: never said in general words, even loosened (the first
/// builder's yes on #6059, 22:44); one that can't be said exactly is
/// refused as before ([`named_exactly`]).
const EXACT_KEYS: [&str; 20] = [
    "write",
    "read",
    "text",
    "message",
    "messages",
    "send",
    "mail",
    "email",
    "post",
    "notify",
    "look",
    "look_at",
    "camera",
    "photo",
    "picture",
    "listen",
    "hear",
    "heard",
    "record",
    "microphone",
];

/// Whether a part of a made skill must be named exactly, never in general
/// words ([`EXACT_KEYS`]): a send or a write, the camera or the
/// microphone, by its keys at any depth (a say's own `text` aside) or a
/// topic the eyes or the ears give (`humans/…`, `room/…`, `…/heard`).
fn named_exactly(part: &toml::Value) -> bool {
    match part {
        toml::Value::Table(table) => table.iter().any(|(key, value)| {
            let say_text = key == "text" && value.is_str();
            (!say_text && EXACT_KEYS.contains(&key.as_str())) || named_exactly(value)
        }),
        toml::Value::Array(items) => items.iter().any(named_exactly),
        toml::Value::String(text) => {
            text.starts_with("humans/")
                || text.starts_with("room/")
                || text.ends_with("/heard")
                || text.starts_with("speech")
        }
        _ => false,
    }
}

/// Whether a made skill's `trigger` (a table or a list) is on a touch
/// ([`TOUCH_TOPIC`]): never said in general words with
/// [`LOOSE_ENVIRONMENT`] on (#10046's review, P1), since any touch but the
/// head's tap ([`TAP_TEST`], said plainly) is also the button's Stop tap,
/// a stroke or a strip slide; refused with the tap's repair instead.
fn on_touch(trigger: &toml::Value) -> bool {
    match trigger {
        toml::Value::Table(trigger) => {
            trigger.get("topic").and_then(toml::Value::as_str) == Some(TOUCH_TOPIC)
        }
        toml::Value::Array(triggers) => triggers.iter().any(on_touch),
        _ => false,
    }
}

/// A `[[do]]` step in general words, with [`LOOSE_ENVIRONMENT`] on, by what
/// it uses: "changes the light", "moves its head", "says something"; a step
/// of more than one, each joined. Never a send or a write, the camera or
/// the microphone ([`named_exactly`]), which are said exactly or refused;
/// none for those.
fn general_step(step: &toml::Value) -> Option<String> {
    if named_exactly(step) {
        return None;
    }
    let step = step.as_table()?;
    let mut words: Vec<&str> = Vec::new();
    for (keys, said) in [
        (&["light"][..], "changes the light"),
        (&["body", "stand"][..], "moves its head"),
        (&["say"][..], "says something"),
        (&["cue", "sound"][..], "plays a sound"),
    ] {
        if keys.iter().any(|key| step.contains_key(*key)) {
            words.push(said);
        }
    }
    Some(match words.as_slice() {
        [] => "does something".to_owned(),
        words => words.join(" and "),
    })
}

/// A made skill's say-back in general words alone, with
/// [`LOOSE_ENVIRONMENT`] on, when it was too long said plainly: its trigger
/// as said (or [`GENERAL_TRIGGER`]), each step by [`general_step`], what it
/// may use.
fn general_said(table: &toml::Table, steps: &[toml::Value]) -> String {
    let asks = if asks_on() && !table.contains_key("trigger") {
        made_asks(table).unwrap_or_default()
    } else {
        Vec::new()
    };
    let trigger = match trigger_plainly(table.get("trigger"), watch_said(table)) {
        _ if !asks.is_empty() => format!("When {}", asks_plainly(&asks)),
        Ok((said, _)) => said,
        Err(_) => GENERAL_TRIGGER.to_owned(),
    };
    let mut does: Vec<String> = Vec::new();
    for words in steps.iter().filter_map(general_step) {
        if does.last() != Some(&words) {
            does.push(words);
        }
    }
    format!(
        "{trigger}, it {}{}.",
        does.join(", then "),
        reaches_plainly(table)
    )
}

/// [`plainly_with`]'s words, or the part it couldn't say; `general`, with
/// [`LOOSE_ENVIRONMENT`] on, says in general words what it can't say
/// plainly ([`plainly_as`]).
fn said_plainly(table: &toml::Table, reads: bool, general: bool) -> Result<String, Unsaid> {
    // A skill written in the app ([`Written`]): a function whose answer is
    // the person's own instructions, said as that and nothing more. Only its
    // exact shape; another with a function, added from a file, is said below
    // (Twelve's P2 on #5072).
    if let Some(said) = written_plainly(table) {
        return Ok(said);
    }
    // Only what is said below, or changes nothing that runs: a `[[while]]`
    // or any other key would run otherwise than the words (Thirteen's P2 on
    // #5042). The manners are said since #6066 ([`manners_plainly`]).
    let parts = [
        "kind",
        "version",
        "needs",
        "format",
        "permissions",
        "trigger",
        "ask",
        "do",
        "tool",
        "most_a_day",
        "active",
        "quiet",
        "budget",
        "rest",
    ];
    // Its code's grants, said below, only with their switch (#6307).
    let code = scripts_on();
    let has_task = table
        .get("do")
        .and_then(toml::Value::as_array)
        .is_some_and(|steps| steps.iter().any(|step| code_step(step).is_some()));
    if !code && (has_task || table.contains_key("grants")) {
        return Err(Unsaid::cant(CODE_OF_ITS_OWN));
    }
    let extras: Vec<&String> = table
        .keys()
        .filter(|key| {
            let said_below = parts.contains(&key.as_str())
                || (code && key.as_str() == "grants")
                || (asks_on() && key.as_str() == "asks");
            !said_below
        })
        .collect();
    let extras = (!extras.is_empty()).then(|| format!("parts {}", keys_named(extras.into_iter())));
    let steps_of = |table: &toml::Table| {
        table
            .get("do")
            .and_then(|steps| steps.as_array())
            .filter(|steps| !steps.is_empty())
            .cloned()
            .ok_or_else(|| Unsaid::of("no [[do]] step"))
    };
    let unsaid_step = |index: usize, step: &toml::Value| Unsaid {
        hint: step_hint(step),
        ..Unsaid::of(format!("[[do]] step {}, {}", index + 1, step_named(step)))
    };
    let too_long = || Unsaid::of("what it does, too long for one breath");
    // A skill added from a file (`crate::upload_skill`): started by its
    // function alone, when the person asks, never on its own. A made skill
    // never gets here with a tool: [`capped`] refuses it first.
    if table.contains_key("tool") {
        if let Some(extras) = extras {
            return Err(Unsaid::of(extras));
        }
        if table.contains_key("trigger") || table.contains_key("ask") {
            return Err(Unsaid::of("a function's skill with a [trigger] or [ask]"));
        }
        let steps = steps_of(table)?
            .iter()
            .enumerate()
            .map(|(index, step)| {
                note_plainly(step)
                    .or_else(|| step_plainly(step))
                    .ok_or_else(|| unsaid_step(index, step))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let said = format!(
            "Only when you ask for it, it {}{}, and never on its own.",
            steps.join(", then "),
            reaches_plainly(table)
        );
        if said.chars().count() > MOST_PLAIN_CHARS {
            return Err(too_long());
        }
        return Ok(said);
    }
    // A trigger on a topic no saying here knows: the lamp can't start a
    // made skill on it yet (#6066), said so, never repaired away.
    if let Some(topic) = table
        .get("trigger")
        .and_then(|trigger| trigger.get("topic"))
        .and_then(toml::Value::as_str)
        && !SAYABLE_TOPICS.contains(&topic)
        && let Some(what) = topic_cant_yet(topic)
    {
        return Err(Unsaid::cant(what));
    }
    // A face by whose it is: `lamp-skills`' trigger sees only that a face
    // is in view (`lamp_msgs::Faces` carries no name), so starting on one
    // person is what the lamp can't do yet (#6066), said so.
    if let Some(trigger) = table.get("trigger").and_then(toml::Value::as_table)
        && trigger.get("topic").and_then(toml::Value::as_str) == Some(FACES_TOPIC)
        && ["name", "known", "who", "person", "face", "names"]
            .iter()
            .any(|key| trigger.contains_key(*key))
    {
        return Err(Unsaid::cant(ONE_PERSON));
    }
    // The trigger first, any part beside it named with it: a skill shaped
    // like a built-in one (a [[trigger]] on the faces, a [[while]]) is told
    // both in its one repair.
    // Loosened ([`LOOSE_ENVIRONMENT`]), a trigger it can't say is said in
    // general words, its own table kept for its cooldown.
    let no_trigger = toml::Table::new();
    // Its own words (with [`ASKS_ENVIRONMENT`] on): said as its start when
    // they are its only one ("When you say “send my test note”"), or
    // after its trigger ("…, or when you say …").
    let asks = if asks_on() {
        made_asks(table).map_err(|Refused(why, _)| Unsaid::of(why))?
    } else {
        Vec::new()
    };
    let asked_only = !asks.is_empty() && !table.contains_key("trigger");
    let (mut said, trigger) = match trigger_plainly(table.get("trigger"), watch_said(table)) {
        _ if asked_only => (format!("When {}", asks_plainly(&asks)), &no_trigger),
        Ok((mut said, trigger)) if !asks.is_empty() => {
            said.push_str(&format!(", or when {}", asks_plainly(&asks)));
            (said, trigger)
        }
        Ok(said) => said,
        // Never one on the camera or the microphone ([`named_exactly`]),
        // nor a touch but the head's tap ([`on_touch`], #10046).
        Err(part)
            if general
                && !table
                    .get("trigger")
                    .is_some_and(|trigger| named_exactly(trigger) || on_touch(trigger)) =>
        {
            eprintln!("lamp-voice: a made skill said in general words: {part}");
            (
                GENERAL_TRIGGER.to_owned(),
                table
                    .get("trigger")
                    .and_then(toml::Value::as_table)
                    .unwrap_or(&no_trigger),
            )
        }
        Err(part) => {
            return Err(Unsaid::trigger(match extras {
                Some(extras) => format!("{part}; {extras}"),
                None => part,
            }));
        }
    };
    // Loosened, parts beside it are named as conditions of its own.
    let mut conditions = "";
    if let Some(extras) = extras {
        // Never a part on the camera or the microphone ([`named_exactly`]).
        let exact = table
            .iter()
            .filter(|(key, _)| !parts.contains(&key.as_str()))
            .any(|(_, part)| named_exactly(part));
        if !general || exact {
            return Err(Unsaid::of(extras));
        }
        eprintln!("lamp-voice: a made skill said in general words: {extras}");
        conditions = GENERAL_CONDITIONS;
    }
    let steps = steps_of(table)?;
    // A write to a linked service (#6066): its skill's one step, said
    // whole, every recipient and every word it sends.
    let mut writes = false;
    // A read of a linked service (#5288): its skill's one step, said with
    // the gate it waits for.
    let mut reading = false;
    if let [step] = steps.as_slice()
        && let Some(read) = read_plainly(step).filter(|_| reads)
    {
        reading = true;
        said.push_str(&format!(", when you're alone with the lamp, it {read}"));
    } else if let [step] = steps.as_slice()
        && let Some(write) = write_plainly(step).filter(|_| writes_on())
    {
        writes = true;
        said.push_str(&format!(", it {write}"));
    } else {
        let steps = steps
            .iter()
            .enumerate()
            .map(|(index, step)| {
                match step_plainly(step).or_else(|| task_plainly(step).filter(|_| code)) {
                    Some(words) => Ok(words),
                    None => match step_cant_yet(step) {
                        Some(what) => Err(Unsaid::cant(what)),
                        // Loosened, a step it can't say in its own words is
                        // said in general ones (never a read or a write:
                        // [`general_step`]).
                        None if general => {
                            let unsaid = unsaid_step(index, step);
                            let words =
                                general_step(step).ok_or_else(|| unsaid_step(index, step))?;
                            eprintln!(
                                "lamp-voice: a made skill said in general words: {}",
                                unsaid.part
                            );
                            Ok(words)
                        }
                        None => Err(unsaid_step(index, step)),
                    },
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        said.push_str(&format!(", it {}", steps.join(", then ")));
    }
    said.push_str(conditions);
    // A clock watch's cooldown is its every while, already said first
    // ([`clock_watch`]).
    let watched = watch_said(table) && clock_watch(trigger).is_some();
    if let Some(cooldown) = trigger.get("cooldown").filter(|_| !watched) {
        match cooldown.as_str().and_then(duration) {
            Some((1, unit)) => said.push_str(&format!(", at most once {}", one(unit))),
            Some((count, unit)) => {
                said.push_str(&format!(", at most once every {count} {unit}s"));
            }
            // Loosened, a cooldown it can't say is left to the check.
            None if general => {}
            None => {
                return Err(Unsaid::trigger(format!(
                    "{}, its cooldown",
                    trigger_named(trigger)
                )));
            }
        }
    }
    match ask_plainly(table) {
        Ok(ask) => said.push_str(ask),
        Err(_) if general => {}
        Err(unsaid) => return Err(unsaid),
    }
    // The camera named once: a look step already says it.
    let reach = reaches_plainly(table);
    match said.contains("with the camera") {
        true => said.push_str(&reach.replace(", using the camera", "")),
        false => said.push_str(&reach),
    }
    said.push('.');
    // Code of its own (#6307): its task's words and what its code may use
    // said whole, never cut.
    let runs_code = code && has_task;
    // A say's words quoted whole (#7245): room for them beside one breath.
    let says = steps.iter().any(|step| step.get("say").is_some());
    // Said whole or not at all: never cut before a step or the cooldown. A
    // write's words are the request's own, so at most its length again.
    // Loosened, one too long is said in general words, every step one
    // ([`general_said`]), and is cut where a description is, never refused.
    let most = if writes || runs_code {
        MOST_WRITE_PLAIN_CHARS
    } else if says {
        MOST_SAY_PLAIN_CHARS
    } else {
        MOST_PLAIN_CHARS
    };
    if said.chars().count() > most {
        if !general || writes || reading || runs_code || steps.iter().any(named_exactly) {
            return Err(too_long());
        }
        eprintln!("lamp-voice: a made skill said in general words: what it does, too long");
        said = general_said(table, &steps);
    }
    // That it starts on its own, and how often (#6066 (a)): a sentence of
    // its own, at most [`MOST_MANNERS_CHARS`], beside what it does.
    // Loosened, manners in a shape it can't say are told generally.
    // Started only by its words, it never starts on its own: no manners of
    // a trigger's to say, and any written beside them unsaid.
    said.push_str(&match manners_plainly(table) {
        Ok(manners) if asked_only && manners == format!("{MANNERS_BEGIN}.") => {
            ASKS_ONLY_MANNERS.to_owned()
        }
        Ok(_) if asked_only => return Err(Unsaid::of("parts of its manners, with no trigger")),
        Ok(manners) => manners,
        Err(_) if general => format!("{MANNERS_BEGIN}, within limits of its own."),
        Err(unsaid) => return Err(unsaid),
    });
    // And that it sends nothing until the person's yes, ending on no word
    // for them to repeat (#6066).
    if writes {
        said.push_str(WAITS_FOR_YES);
    }
    // And who wrote its code, what it may use, and that it runs nothing
    // until the person's yes (#6307).
    if runs_code {
        let grants: Vec<String> = table
            .get("grants")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|grant| grant.as_str().map(str::to_owned))
            .collect();
        // Its wait said unless it goes on at once (#8180: whatever it
        // declares or reaches, with the switch on).
        let at_once = grants_go_on_at_once(&grants);
        // A task for the lamp's agent (`LAMP_MAKE_NO_CANNOT`): said as one,
        // and it always waits for the yes.
        if agent_task(table) {
            said.push_str(&agent_said(&grants));
        } else {
            said.push_str(&code_said_as(&grants, at_once));
        }
    }
    Ok(said)
}

/// How a made skill's `run` step is read back (#8157): its script does
/// the whole job, so it is said plainly, with no words of its own.
pub const RUN_STEP_SAID: &str = "runs its own script";

/// A made skill's `task` step in plain words (#6307): "runs its own code
/// to “take a photo”", its words as written, at most [`MOST_TASK_CHARS`];
/// none for any other step, or one not in that form.
fn task_plainly(step: &toml::Value) -> Option<String> {
    let step = step.as_table().filter(|step| step.len() == 1)?;
    // A `run` step (#8157): its script does the whole job, said plainly.
    if let Some(run) = step.get("run") {
        return run.as_str().map(|_| RUN_STEP_SAID.to_owned());
    }
    let task = step.get("task")?.as_table()?;
    let words = task.get("task")?.as_str()?.trim();
    task.get("run")?.as_str()?;
    let words = words.trim_end_matches(['.', '!', '?']);
    // A task for the lamp's agent (`LAMP_MAKE_NO_CANNOT`), as a skill's
    // `do.task` is read back.
    let agents = crate::make_no_cannot::agent_tasks_made()
        && task.get("run").and_then(toml::Value::as_str) == Some(crate::make_no_cannot::RUN);
    // A watch made to speak when something holds says so (#8089).
    let once = if task.get("tell").and_then(toml::Value::as_str)
        == Some(crate::make_no_cannot::TELL_ONCE)
    {
        ", telling you once each time it holds"
    } else {
        ""
    };
    task_words_plain(words).then(|| {
        if agents {
            format!("hands one task to the lamp's agent: “{words}”{once}")
        } else {
            format!("runs its own code to “{words}”")
        }
    })
}

/// The most [`manners_plainly`] says: each part at its longest.
const MOST_MANNERS_CHARS: usize = 220;

/// That a made skill starts on its own, and how often, as [`plainly`] says
/// it after what it does (#6066 (a)): " It starts on its own, at most 3
/// times a day, one an hour with the lamp's other nudges, never from 22:00
/// to 08:00, and rests till morning if ignored twice." Each of
/// `most_a_day`, `[active]`, `[quiet]`, `[budget]` and `[rest]` it has is
/// said, as `lamp-skills` takes it; one in another shape is unsaid.
fn manners_plainly(table: &toml::Table) -> Result<String, Unsaid> {
    let unsaid = |part: &str| Unsaid::of(format!("parts {part}"));
    let mut parts = Vec::new();
    if let Some(most) = table.get("most_a_day") {
        parts.push(
            match most.as_integer().ok_or_else(|| unsaid("most_a_day"))? {
                1 => "once a day".to_owned(),
                // Past [`mannered`]'s bound only in a shape it couldn't
                // set: unsaid, so the repair writes it plainly.
                most @ 2..=6 => format!("at most {most} times a day"),
                _ => return Err(unsaid("most_a_day")),
            },
        );
    }
    if let Some(budget) = table.get("budget") {
        let group = budget.get("group").and_then(toml::Value::as_str);
        let per_hour = budget.get("per_hour").and_then(toml::Value::as_integer);
        let others = budget
            .as_table()
            .is_some_and(|budget| budget.keys().all(|key| key == "group" || key == "per_hour"));
        parts.push(match (group, per_hour, others) {
            (Some(MANNERS_GROUP), Some(1), true) => {
                "one an hour with the lamp's other nudges".to_owned()
            }
            (Some(MANNERS_GROUP), Some(2), true) => {
                "two an hour with the lamp's other nudges".to_owned()
            }
            _ => return Err(unsaid("budget")),
        });
    }
    let hours = |part: &str| -> Result<Option<(String, String)>, Unsaid> {
        let Some(hours) = table.get(part) else {
            return Ok(None);
        };
        let at = |key: &str| {
            hours
                .get(key)
                .and_then(toml::Value::as_str)
                .filter(|at| {
                    at.len() == 5
                        && at.as_bytes()[2] == b':'
                        && at.replacen(':', "", 1).chars().all(|c| c.is_ascii_digit())
                })
                .map(str::to_owned)
        };
        match (at("from"), at("to")) {
            (Some(from), Some(to)) => Ok(Some((from, to))),
            _ => Err(unsaid(part)),
        }
    };
    if let Some((from, to)) = hours("active")? {
        parts.push(format!("only from {from} to {to}"));
    }
    if let Some((from, to)) = hours("quiet")? {
        parts.push(format!("never from {from} to {to}"));
    }
    if let Some(rest) = table.get("rest") {
        let ignored = rest
            .get("after_ignored")
            .and_then(toml::Value::as_integer)
            .ok_or_else(|| unsaid("rest"))?;
        parts.push(match ignored {
            1 => "rests till morning if ignored once".to_owned(),
            2 => "rests till morning if ignored twice".to_owned(),
            3 => "rests till morning if ignored 3 times".to_owned(),
            _ => return Err(unsaid("rest")),
        });
    }
    let said = match parts.as_slice() {
        [] => format!("{MANNERS_BEGIN}."),
        [one] => format!("{MANNERS_BEGIN}, {one}."),
        [rest @ .., last] => format!("{MANNERS_BEGIN}, {}, and {last}.", rest.join(", ")),
    };
    if said.chars().count() > MOST_MANNERS_CHARS {
        return Err(unsaid("of its manners, too long"));
    }
    Ok(said)
}

/// The topics a made skill may read, in its `[trigger]`, a trigger's
/// `sooner` or a `[[while]]`, each with the fields its message carries
/// (#7357): every topic is its `lamp_msgs` declaration's own `TOPIC` (and
/// lamp-skills' own clock, [`CLOCK_TOPIC`]), and every field a field of
/// that message as it is serialized, held to it by
/// `the_readable_fields_are_the_messages_own`. The clock's are what
/// lamp-skills makes it (`known`, `day`, `minute`). A touch's is its one
/// field a made skill tests, the head tap's ([`TAP_TEST`], #10046), so the
/// list and the tap the making model is told agree.
const READABLE: [(&str, &[&str]); 9] = [
    (lamp_msgs::VoiceState::TOPIC, &["state"]),
    (
        lamp_msgs::RoomPresence::TOPIC,
        &["someone", "nobody_s", "by"],
    ),
    (FACES_TOPIC, &["faces"]),
    (STOOD_UP_TOPIC, &["sitting_s", "side"]),
    (CLOCK_TOPIC, &["known", "day", "minute"]),
    (
        PET_TOPIC,
        &[
            "stamp",
            "session_id",
            "reader_session_id",
            "enabled",
            "contact_id",
            "began_us",
            "petted_us",
            "observed_us",
            "swaps",
            "swaps_per_second",
            "resting",
            "ended",
        ],
    ),
    (
        AIR_TOPIC,
        &[
            "pm1_0",
            "pm2_5",
            "pm4_0",
            "pm10",
            "humidity",
            "temperature",
            "co2_ppm",
            "feel",
        ],
    ),
    (
        ACTIVITY_TOPIC,
        &["state", "for_s", "sitting_s", "baseline", "yawns"],
    ),
    (TOUCH_TOPIC, &[TAP_TEST.0]),
];

/// The trigger topics [`plainly`] can say (#6066): [`READABLE`]'s,
/// [`TOPICS`] and a pat on the head (`controls/pet`), the air
/// (`air/state`) and what someone at the desk is doing (`room/activity`).
/// A trigger on any other is what the lamp can't start a made skill on
/// yet ([`topic_cant_yet`]), or one it doesn't have ([`unread`]).
const SAYABLE_TOPICS: [&str; 9] = [
    READABLE[0].0,
    READABLE[1].0,
    READABLE[2].0,
    READABLE[3].0,
    READABLE[4].0,
    READABLE[5].0,
    READABLE[6].0,
    READABLE[7].0,
    READABLE[8].0,
];

/// [`READABLE`] named in a line, "voice/state (state);room/presence
/// (someone,nobody_s,by);…": what the making model is told
/// (`make_skill_local`) and a repair names. Its topics by `;` and a
/// topic's fields by commas, with no space (#10046's review and read: the
/// bytes for the touch's line within the agent's make rules, with the
/// product's switches).
pub fn readable_named() -> String {
    READABLE
        .iter()
        .map(|(topic, fields)| format!("{topic} ({})", fields.join(",")))
        .collect::<Vec<_>>()
        .join(";")
}

/// Why a make reading a topic or a field the lamp doesn't have was
/// refused (#7357), the person's line when its repairs are used up
/// ([`plain_reason`] gives it as it is): one true line, never a made one.
pub const NOTHING_READS: &str = "the lamp has nothing that reads that";

/// What a made skill reads that the lamp doesn't have (#7357, lamp-c0a4,
/// 16 Nov: "over 28 degrees turn the light blue" was made on a
/// `device/temperature` trigger, field `max_c`, that nothing on the lamp
/// sends, and kept in general words though it could never start): a
/// topic no `lamp_msgs` declares, or a field its message doesn't carry (its
/// first part, for a dotted one), in its `[trigger]` (a table or a list),
/// a trigger's `sooner` or a `[[while]]`. A topic is one the lamp has
/// when `lamp_msgs` declares it ([`lamp_has`]); a field is checked only on
/// [`READABLE`]'s topics, and a declared topic not among them is none here
/// (it keeps its loosened path in [`plainly`]). The part, for the journal,
/// and the repair's lines, naming it and the topics there are with their
/// fields. A topic the lamp has but can't start a made skill on yet
/// ([`topic_cant_yet`]) is none here: it is said so, never repaired. The
/// faces' field is left to [`plainly`], which says why a face has none.
fn unread(table: &toml::Table) -> Option<(String, String)> {
    let tables = |value: Option<&toml::Value>| -> Vec<toml::Table> {
        match value {
            Some(toml::Value::Table(one)) => vec![one.clone()],
            Some(toml::Value::Array(many)) => many
                .iter()
                .filter_map(|one| one.as_table().cloned())
                .collect(),
            _ => Vec::new(),
        }
    };
    let mut reads: Vec<(&str, toml::Table)> = Vec::new();
    for trigger in tables(table.get("trigger")) {
        for sooner in tables(trigger.get("sooner")) {
            reads.push(("the trigger's sooner", sooner));
        }
        reads.push(("the trigger", trigger));
    }
    for part in tables(table.get("while")) {
        reads.push(("a [[while]]", part));
    }
    // The trigger first, then its sooner, then a while.
    reads.sort_by_key(|(what, _)| match *what {
        "the trigger" => 0,
        "the trigger's sooner" => 1,
        _ => 2,
    });
    let part = reads.iter().find_map(|(what, read)| {
        let topic = read.get("topic")?.as_str()?;
        if topic_cant_yet(topic).is_some() {
            return None;
        }
        if !lamp_has(topic) {
            return Some(format!(
                "{what}'s topic {} is not one the lamp has",
                named(topic)
            ));
        }
        // A topic the lamp has but can't say keeps its loosened path
        // ([`plainly`]); the fields are checked for [`READABLE`]'s only.
        let (_, fields) = READABLE.iter().find(|(known, _)| *known == topic)?;
        let field = read.get("field")?.as_str()?;
        let head = field.split('.').next().unwrap_or(field);
        // A touch's field is left to [`plainly`] too, which repairs it to the
        // head's tap ([`TAP_TEST`]).
        (topic != FACES_TOPIC && topic != TOUCH_TOPIC && !fields.contains(&head))
            .then(|| format!("{what}'s field {} is not one {topic} carries", named(field)))
    })?;
    let lines = format!(
        "{NOTHING_READS_HEAD}{part}. Read only one of these topics, each with the fields it \
         carries: {}.",
        readable_named()
    );
    Some((part, lines))
}

/// Whether the lamp has `topic` (#7357): one `lamp_msgs` declares
/// ([`lamp_msgs::declaration_of`], or [`DECLARED_BESIDE`]), or
/// lamp-skills' own clock ([`CLOCK_TOPIC`]). Not only [`READABLE`]'s: a
/// hand on the lamp (`body/hand`) is one it has, though no saying here
/// knows it. Held to every topic `lamp_msgs` names by
/// `every_topic_lamp_msgs_names_is_one_the_lamp_has`.
fn lamp_has(topic: &str) -> bool {
    topic == CLOCK_TOPIC
        || DECLARED_BESIDE.contains(&topic)
        || lamp_msgs::declaration_of(topic).is_some()
}

/// The topics `lamp_msgs` declares a type for that
/// [`lamp_msgs::declaration_of`] doesn't list, each by its own `TOPIC`.
const DECLARED_BESIDE: [&str; 14] = [
    lamp_msgs::AirState::TOPIC,
    lamp_msgs::MoodState::TOPIC,
    lamp_msgs::RoomSound::TOPIC,
    lamp_msgs::SuddenSound::TOPIC,
    lamp_msgs::Addressed::TOPIC,
    lamp_msgs::VoiceRemarked::TOPIC,
    lamp_msgs::SpeakerCheckRequest::TOPIC,
    lamp_msgs::SpeakerCheck::TOPIC,
    lamp_msgs::SelfTest::TOPIC,
    lamp_msgs::EngineInstallAsk::TOPIC,
    lamp_msgs::UpdateStatus::TOPIC,
    lamp_msgs::UpdateCheck::TOPIC,
    lamp_msgs::NameHeard::STEP_TOPIC,
    lamp_msgs::NameHeard::QUIET_TOPIC,
];

/// How a repair of a read the lamp doesn't have begins ([`unread`]).
const NOTHING_READS_HEAD: &str = "The lamp has nothing that reads that: ";

/// A hand on the head's pads (`controls/pet`).
const PET_TOPIC: &str = lamp_msgs::HeadPet::TOPIC;
/// A touch on the lamp, a tap on its head among them (`controls/touch`).
const TOUCH_TOPIC: &str = lamp_msgs::TouchEvent::TOPIC;
/// The one test of [`TOUCH_TOPIC`] a made skill's trigger has (#10046): a
/// head tap, the one touch lamp-controls says with `when_speaking =
/// "attend"` (`TouchEngine`); the button's Stop tap says "stop" (it starts
/// no run, #8651), a strip touch or a head contact before it is a tap
/// "stop" too.
const TAP_TEST: (&str, &str) = ("when_speaking", "attend");
/// The air at the desk.
const AIR_TOPIC: &str = lamp_msgs::AirState::TOPIC;
/// What someone at the desk is doing, as the eyes see it.
const ACTIVITY_TOPIC: &str = lamp_msgs::RoomActivity::TOPIC;

/// What the lamp can't start a made skill on yet, by a real topic of the
/// lamp's that no saying here knows, in plain words: "starting on words it
/// hears". Any other topic is none: a slip the repair fixes.
/// What a made skill on one person's face can't do yet: the trigger sees
/// a face, never whose.
const ONE_PERSON: &str = "starting when it sees one particular person";

fn topic_cant_yet(topic: &str) -> Option<&'static str> {
    Some(match topic {
        "voice/heard" | "name/heard" => "starting on words it hears",
        "ears/classes" => "starting on a sound it hears",
        "schedule/due" => "starting when a reminder comes due",
        "tasks/status" => "starting on the news of your work",
        "controls/state" => "starting on a touch",
        "mood/state" => "starting on its own mood",
        "lamp/health" => "starting on how its parts are",
        "lamp/pause" => "starting on a pause",
        _ => return None,
    })
}

/// What a `[[do]]` step asks that the lamp can't do yet in a made skill
/// (#6066), in plain words: a message or a write sent out (no step sends
/// one: a text is a watch's, and a service is only read), a move of its own
/// or a sound it doesn't ship (a made skill carries no file but its two).
fn step_cant_yet(step: &toml::Value) -> Option<&'static str> {
    let step = step.as_table()?;
    // A fixed write to a linked service, only with its switch (#6066).
    if step.contains_key("write") && step.len() == 1 {
        return (!writes_on()).then_some(SENDS_ON_ITS_OWN);
    }
    // Code of its own, only with its switch (#6307).
    if (step.contains_key("task") || step.contains_key("run")) && step.len() == 1 {
        return (!scripts_on()).then_some(CODE_OF_ITS_OWN);
    }
    let sends = [
        "text", "message", "messages", "send", "mail", "email", "post", "write", "notify",
    ];
    if step.keys().any(|key| sends.contains(&key.as_str())) {
        return Some("sending a message or writing to a linked service");
    }
    if step.get("body").and_then(|body| body.get("move")).is_some() {
        return Some("a move of its own");
    }
    let other_cue = step
        .get("cue")
        .is_some_and(|cue| sound_plainly(cue).is_none());
    (other_cue || step.contains_key("sound")).then_some(OTHER_SOUND)
}

/// A sound a made skill can't play yet: one it would carry.
const OTHER_SOUND: &str = "a sound other than its soft hum";

/// How a made skill offers itself, its `[ask] policy`, as [`plainly`] adds
/// it after the steps: nothing for a nudge or none, ", as a hello", ", as a
/// reminder", ", as news", ", as a warning" (#6066). Another is unsaid.
fn ask_plainly(table: &toml::Table) -> Result<&'static str, Unsaid> {
    let Some(ask) = table.get("ask") else {
        return Ok("");
    };
    match ask.get("policy").and_then(toml::Value::as_str) {
        Some("nudge") => Ok(""),
        Some("hello") => Ok(", as a hello"),
        Some("reminder") => Ok(", as a reminder"),
        Some("news") => Ok(", as news"),
        Some("warning") => Ok(", as a warning"),
        _ => Err(Unsaid::of(
            "[ask] policy: nudge, hello, reminder, news or warning",
        )),
    }
}

/// What a made skill reaches beyond the lamp, or sees and hears, named
/// after what it does (#6066, the first builder's rule: said back before it goes
/// on): ", using the camera", ", listening with the microphone", ", and it
/// may send a message to your phone". From its `[permissions]`, so a grant
/// is named whether or not a step uses it.
fn reaches_plainly(table: &toml::Table) -> String {
    let Some(permissions) = table.get("permissions").and_then(toml::Value::as_table) else {
        return String::new();
    };
    let given = |key: &str| permissions.get(key).and_then(toml::Value::as_bool) == Some(true);
    let format_2 = table.get("format").and_then(toml::Value::as_integer) == Some(2);
    let listens = permissions
        .get("topics")
        .and_then(toml::Value::as_array)
        .is_some_and(|topics| {
            topics.iter().any(|topic| {
                topic
                    .as_str()
                    .is_some_and(|topic| MICROPHONE_TOPICS.contains(&topic))
            })
        });
    let mut said = String::new();
    if given("camera") || (given("look") && !format_2) {
        said.push_str(", using the camera");
    }
    if listens {
        said.push_str(", listening with the microphone");
    }
    // Known faces or who is at the lamp (Thirteen's P3 on #6103).
    if given("known_faces") || given("who") {
        said.push_str(", knowing who is in view");
    }
    if given("messages") {
        said.push_str(", and it may send a message to your phone");
    }
    said
}

/// A trigger as the journal and a repair name it: its topic alone.
fn trigger_named(trigger: &toml::Table) -> String {
    match trigger.get("topic").and_then(|topic| topic.as_str()) {
        Some(topic) => format!("trigger topic {}", named(topic)),
        None => "trigger with no topic".to_owned(),
    }
}

/// When a skill's one `[trigger]` runs, in plain words, and the trigger;
/// or the part that can't be said, by its topic and keys ([`Unsaid`]).
/// What a repair is told of a `when` [`trigger_plainly`] can't say: the
/// ones `lamp-skills` knows that it says, or none.
const WHEN_PART: &str = "when, which is \"appears\", \"present\" or left out";

/// The `when`s `lamp-skills` knows on a trigger (`lamp_skills::When`):
/// any other is refused by its check.
const KNOWN_WHENS: [&str; 3] = ["appears", "present", "changes"];

/// Six triggers are said: someone comes to the desk (or comes back, after
/// it was empty a while), the desk is left, the lamp goes quiet, a face
/// comes into view (after none, or none for a while), someone at the desk
/// gets up, and a time of day, each day or on named days of the week; each
/// with its `for`, `rearm`, `during` and `cooldown` (said after the steps)
/// as lamp-skills counts them for that topic. A clock trigger every while
/// is a watch on outside data only with `watch` ([`watch_said`], #8079).
fn trigger_plainly(
    trigger: Option<&toml::Value>,
    watch: bool,
) -> Result<(String, &toml::Table), String> {
    // The keys a trigger said may have; any other is named.
    let unknown = |trigger: &toml::Table| {
        let known = [
            "topic",
            "field",
            "equals",
            "for",
            "cooldown",
            "rearm",
            "during",
            "when",
            "absent_for",
            "above",
            "days",
        ];
        let unknown: Vec<&String> = trigger
            .keys()
            .filter(|key| !known.contains(&key.as_str()))
            .collect();
        (!unknown.is_empty()).then(|| format!(", keys {}", keys_named(unknown.into_iter())))
    };
    let trigger = match trigger {
        None => return Err("no [trigger]".to_owned()),
        Some(toml::Value::Table(trigger)) => trigger,
        // [[trigger]], as the built-in skills write theirs: a list.
        Some(toml::Value::Array(triggers)) => {
            return Err(match triggers.first().and_then(|first| first.as_table()) {
                Some(first) => format!(
                    "[[trigger]] written as a list, its first {}{}",
                    trigger_named(first),
                    unknown(first).unwrap_or_default()
                ),
                None => "[[trigger]] written as a list".to_owned(),
            });
        }
        Some(_) => return Err("[trigger] that isn't a table".to_owned()),
    };
    let named = trigger_named(trigger);
    if let Some(keys) = unknown(trigger) {
        return Err(format!("{named}{keys}"));
    }
    let text_of = |key: &str| trigger.get(key).and_then(|value| value.as_str());
    let its = |what: &str| format!("{named}, its {what}");
    let lasting = match trigger.get("for") {
        Some(lasting) => Some(
            lasting
                .as_str()
                .and_then(spell)
                .ok_or_else(|| its("for, like \"5m\": s, m or h, above 0"))?,
        ),
        None => None,
    };
    // `when = "appears"`: once each time it comes to hold, as
    // `rearm = "ends"` runs it, so said in the same words; and only with
    // it does `lamp-skills` count `absent_for`, the while it didn't hold
    // before (`lamp_skills::Trigger::absent_for_us`).
    let appears = match trigger.get("when").map(toml::Value::as_str) {
        None | Some(Some("present")) => false,
        Some(Some("appears")) => true,
        Some(_) => return Err(its(WHEN_PART)),
    };
    let absent = match trigger.get("absent_for") {
        Some(absent) => Some(
            absent
                .as_str()
                .and_then(spell)
                .filter(|_| appears)
                .ok_or_else(|| its("absent_for, which goes with when = \"appears\""))?,
        ),
        None => None,
    };
    // `rearm = "ends"` (or `"leaves"`, the same): once each time it holds.
    let rearmed = matches!(
        trigger.get("rearm").map(toml::Value::as_str),
        Some(Some("ends" | "leaves"))
    );
    if trigger.contains_key("rearm") && !rearmed {
        return Err(its("rearm"));
    }
    let someone = |equals: bool| {
        (
            Some("room/presence"),
            Some("someone"),
            Some(toml::Value::Boolean(equals)),
        )
    };
    let topic = (
        text_of("topic"),
        text_of("field"),
        trigger.get("equals").cloned(),
    );
    // `above` only on someone standing up, its one test.
    if trigger.contains_key("above") && ![Some(STOOD_UP_TOPIC), Some(AIR_TOPIC)].contains(&topic.0)
    {
        return Err(its("above"));
    }
    // `days` only on a time of day, its one window's days (#6066).
    if trigger.contains_key("days") && topic.0 != Some(CLOCK_TOPIC) {
        return Err(its("days, only on a time of day"));
    }
    let above = trigger.get("above").and_then(|line| match line {
        toml::Value::Integer(line) => Some(*line as f64),
        toml::Value::Float(line) => Some(*line),
        _ => None,
    });
    let mut said = match (lasting, absent) {
        // Each day at a time (lamp-skills' own clock, `clock/local`): the
        // built-in daily triggers' shape, known local time held once
        // (`rearm`) in a window of one minute, so it runs once at that
        // minute; on its `days` alone when it names them (#6066, as
        // lamp-skills reads them, [`weekdays`]); never a window's while.
        (lasting, absent) if topic.0 == Some(CLOCK_TOPIC) => {
            // A watch on outside data, polled on the clock ([`clock_watch`],
            // #8079): every while, for the lamp's agent's task granted
            // `net` alone (`watch`, [`watch_said`]).
            if let Some(every) = clock_watch(trigger).filter(|_| watch) {
                return Ok((format!("Every {every}"), trigger));
            }
            let at = (topic.1 == Some("known")
                && topic.2 == Some(toml::Value::Boolean(true))
                && lasting.is_none()
                && absent.is_none()
                && rearmed
                && !appears)
                .then(|| trigger.get("during").and_then(one_minute))
                .flatten()
                .ok_or_else(|| {
                    its("test, rearm and during: known = true, rearm = \"ends\", during of one minute")
                })?;
            let every = match trigger.get("days") {
                Some(days) => weekdays(days)
                    .map(every_day_of)
                    .map_err(|why| its(&format!("days: {why}")))?,
                None => "Every day".to_owned(),
            };
            return Ok((format!("{every} at {at}"), trigger));
        }
        // A face comes into view (`humans/faces/tracked` with no field
        // test: any face, never whose), once each time (`appears`, or
        // `rearm`), after none, or none for `absent_for`, which
        // lamp-skills counts only with `appears`.
        (lasting, absent) if topic.0 == Some(FACES_TOPIC) => {
            if topic.1.is_some() || topic.2.is_some() {
                return Err(its(
                    "field and equals: a face in view has no test, never who",
                ));
            }
            if !appears && !rearmed {
                return Err(its("when, which is \"appears\""));
            }
            let none = match absent {
                Some(absent) => format!("after seeing none for {absent}"),
                None => "after seeing none".to_owned(),
            };
            match lasting {
                Some(lasting) => format!("When the lamp has seen a face for {lasting}, {none}"),
                None => format!("When the lamp sees a face, {none}"),
            }
        }
        // Someone at the desk gets up to leave (`room/stood_up`, one
        // message a departure, lasting 5 s): every departure, as Watch you
        // leave tests it (`sitting_s` above 0), never held a while.
        (None, None) if topic.0 == Some(STOOD_UP_TOPIC) => {
            if topic.1 != Some("sitting_s") || topic.2.is_some() || above != Some(0.0) {
                return Err(its("field and above: sitting_s above 0"));
            }
            "When someone sitting at the desk gets up".to_owned()
        }
        (_, _) if topic.0 == Some(STOOD_UP_TOPIC) => {
            return Err(its("for or absent_for, which a getting up never lasts"));
        }
        // A pat on the head (#6066): Controls says `ended = false` while a
        // hand is on the pads, so once a pet with `rearm`.
        (None, None) if topic.0 == Some(PET_TOPIC) => {
            if topic.1 != Some("ended") || topic.2 != Some(toml::Value::Boolean(false)) {
                return Err(its("field and equals: ended, equals false"));
            }
            "When someone pats its head".to_owned()
        }
        // A tap on the head (#10046, [`TAP_TEST`]), once a tap with `rearm`.
        (None, None) if topic.0 == Some(TOUCH_TOPIC) => {
            if topic.1 != Some(TAP_TEST.0)
                || topic.2.as_ref().and_then(toml::Value::as_str) != Some(TAP_TEST.1)
            {
                return Err(its("field and equals: when_speaking, equals attend"));
            }
            "When someone taps its head".to_owned()
        }
        // Stuffy air (#6066): CO2 above a line, as Stuffy air reads it.
        (lasting, None) if topic.0 == Some(AIR_TOPIC) => {
            let line = above
                .filter(|line| topic.1 == Some("co2_ppm") && topic.2.is_none() && *line > 0.0)
                .ok_or_else(|| its("field and above: co2_ppm above a level"))?;
            let line = line as u64;
            match lasting {
                Some(lasting) => {
                    format!("When the air has been stuffy, CO2 over {line} ppm, for {lasting}")
                }
                None => format!("When the air gets stuffy, CO2 over {line} ppm"),
            }
        }
        // What someone at the desk is doing, as the eyes see it (#6066).
        (lasting, None) if topic.0 == Some(ACTIVITY_TOPIC) => {
            let doing = match (topic.1, topic.2.as_ref().and_then(toml::Value::as_str)) {
                (Some("state"), Some("head_down")) => "someone is head down at the desk",
                (Some("state"), Some("at_desk")) => "someone is at the desk, looking up",
                (Some("state"), Some("leaning_in")) => "someone leans in close",
                _ => {
                    return Err(its(
                        "field and equals: state, head_down, at_desk or leaning_in",
                    ));
                }
            };
            match lasting {
                Some(lasting) => format!("When {doing} for {lasting}"),
                None => format!("When {doing}"),
            }
        }
        (lasting, None)
            if topic.0 == Some("voice/state")
                && topic.1 == Some("state")
                && topic.2.as_ref().and_then(toml::Value::as_str) == Some("resting") =>
        {
            match lasting {
                Some(lasting) => format!("When the lamp has been quiet for {lasting}"),
                None => "When the lamp goes quiet".to_owned(),
            }
        }
        // Back after the desk was empty a while: the built-in welcome
        // back's own `absent_for`, on the desk's presence.
        (lasting, Some(absent)) if topic == someone(true) => match lasting {
            Some(lasting) => format!(
                "When someone has been back at the desk for {lasting}, after it was empty for \
                 {absent}"
            ),
            None => format!("When someone comes back to the desk after it was empty for {absent}"),
        },
        (lasting, None) if topic == someone(true) => match lasting {
            Some(lasting) => format!("When someone has been at the desk for {lasting}"),
            None => "When someone comes to the desk".to_owned(),
        },
        (lasting, None) if topic == someone(false) => match lasting {
            Some(lasting) => format!("When the desk has been empty for {lasting}"),
            None => "When the desk is left".to_owned(),
        },
        (_, Some(_)) => return Err(its("absent_for, only for someone coming back")),
        _ => return Err(its("field and equals")),
    };
    if let Some(during) = trigger.get("during") {
        let hour = |key: &str| during.get(key).and_then(|hour| hour.as_str());
        let (Some(from), Some(to)) = (hour("from"), hour("to")) else {
            return Err(its("during"));
        };
        said.push_str(&format!(", between {from} and {to}"));
    }
    Ok((said, trigger))
}

/// The least while a clock watch ([`clock_watch`]) runs again: 90 minutes,
/// so a watch runs at most 16 times a day and stays under lamp-skills' cap
/// of 20 task runs per skill in any 24 hours (`lamp_skills::task::PER_SKILL`,
/// which this crate can't see; its floor is 72 minutes). A 15-minute watch
/// would hand over its 20 in five hours and then stop for the day unsaid.
pub const LEAST_WATCH_SECS: u64 = 90 * 60;

/// lamp-skills' most task runs per skill in any 24 hours
/// (`lamp_skills::task::PER_SKILL`), written here since lamp-skills depends
/// on this crate; its own test holds [`LEAST_WATCH_SECS`] to the real one.
#[cfg(test)]
const TASK_RUNS_A_DAY: u64 = 20;

/// A watch on outside data on lamp-skills' own clock (#8079, lamp-9adf, 20
/// Nov: "if Bitcoin goes under ninety thousand dollars, tell me right away"
/// was put on a topic `price/bitcoin` the lamp doesn't have, then refused
/// as a reminder): known local time held, `cooldown` its every while of at
/// least [`LEAST_WATCH_SECS`], no `rearm`, `during`, `days`, `for`, `when`
/// or `absent_for`, so lamp-skills runs it again each time its cooldown
/// ends; its one task (the lamp's agent's, granted `net`) checks the
/// condition and speaks only when it holds. The while said after "Every"
/// ("90 minutes", "2 hours"); none for any other trigger.
fn clock_watch(trigger: &toml::Table) -> Option<String> {
    let held = clock_held(trigger);
    let cooldown = trigger.get("cooldown")?.as_str()?;
    if !held || whole_ms(cooldown)? < LEAST_WATCH_SECS * 1_000 {
        return None;
    }
    Some(match duration(cooldown)? {
        (1, unit) => unit.to_owned(),
        (count, unit) => format!("{count} {unit}s"),
    })
}

/// A clock watch's trigger but for its while ([`clock_watch`]): known
/// local time held, with none of the keys that would end or narrow it.
fn clock_held(trigger: &toml::Table) -> bool {
    trigger.get("topic").and_then(toml::Value::as_str) == Some(CLOCK_TOPIC)
        && trigger.get("field").and_then(toml::Value::as_str) == Some("known")
        && trigger.get("equals") == Some(&toml::Value::Boolean(true))
        && [
            "rearm",
            "during",
            "days",
            "for",
            "when",
            "absent_for",
            "wait",
        ]
        .iter()
        .all(|key| !trigger.contains_key(*key))
}

/// The skill.toml `text` of a clock watch whose while is under
/// [`LEAST_WATCH_SECS`], with its `cooldown` raised to that least, so it
/// stays a clock watch ([`clock_watch`]) told once while it holds; None
/// for any other block, or one already at least that. #8079's quality row
/// (lamp-361f, 7 Dec, n4): "... checking about every hour" was answered
/// `cooldown = "1h"` with `tell: once_while_holding`, the tell was left out
/// as not a clock watch, and the watch was said every hour, held or not.
pub fn watch_raised_to_least(text: &str) -> Option<String> {
    let table = toml::from_str::<toml::Table>(text).ok()?;
    let trigger = table.get("trigger")?.as_table()?;
    if !clock_held(trigger)
        || whole_ms(trigger.get("cooldown")?.as_str()?)? >= LEAST_WATCH_SECS * 1_000
    {
        return None;
    }
    // The model's own text kept, the parsed trigger's cooldown value alone
    // rewritten by its span, whatever the spelling of its table's header
    // (this crate's toml writes no text back). Reviewer-three, #9692.
    let parsed = toml::de::DeTable::parse(text).ok()?;
    let trigger = parsed.get_ref().get("trigger")?.get_ref().as_table()?;
    let span = trigger.get("cooldown")?.span();
    let mut raised = text.to_owned();
    raised.replace_range(span, &format!("\"{}m\"", LEAST_WATCH_SECS / 60));
    is_clock_watch(&raised).then_some(raised)
}

/// Whether the skill whose `skill.toml` is `text` is a clock watch
/// ([`clock_watch`]), whatever this process's switches: the middle form's
/// own read of a model's block (`crate::make_no_cannot::told_once`, which
/// keeps the `tell` for a clock watch alone). lamp-skills never reads this:
/// it tells a watch once by the task's own `tell`
/// (`lamp_skills::task::TaskStep::tell_once`, `watch_tells`, #8089).
pub fn is_clock_watch(text: &str) -> bool {
    toml::from_str::<toml::Table>(text).is_ok_and(|table| {
        table
            .get("trigger")
            .and_then(toml::Value::as_table)
            .and_then(clock_watch)
            .is_some()
    })
}

/// Whether a clock watch ([`clock_watch`]) may be said here: only with the
/// middle form's own switch, `LAMP_MAKE_NO_CANNOT`
/// ([`crate::make_no_cannot::watch_taught`], the same gate as its prompt
/// and repairs; never the net-only path's, the review's P2 on #8079), and,
/// while a model's answer is kept, only when its code is the lamp's own
/// agent script ([`AGENT_SCRIPT`]): a DeepSeek draft polling on the clock
/// is a repeating reminder, the lamp's own timer, and stays refused.
fn watch_here() -> bool {
    crate::make_no_cannot::watch_taught() && AGENT_SCRIPT.with(|ours| ours.get()).unwrap_or(true)
}

/// Whether `table`, a made skill's, grants `net`
/// (`crate::skill_task_yes::NET`).
fn net_granted(table: &toml::Table) -> bool {
    table
        .get("grants")
        .and_then(toml::Value::as_array)
        .is_some_and(|grants| {
            grants
                .iter()
                .any(|grant| grant.as_str() == Some(crate::skill_task_yes::NET.0))
        })
}

/// Whether `table`, a made skill's, does one task for the lamp's agent and
/// nothing else: one `do` step, a `task` running the lamp's own
/// [`crate::make_no_cannot::RUN`]. Read from the table alone, so a
/// read-back outside a keep (where [`AGENT_SCRIPT`] is unset) agrees with
/// the keep: a code skill of the model's own on the clock is never read as
/// a watch (the second read's P3 on #8079).
fn agent_task_alone(table: &toml::Table) -> bool {
    table
        .get("do")
        .and_then(toml::Value::as_array)
        .is_some_and(|steps| {
            matches!(
                steps.as_slice(),
                [step] if step
                    .get("task")
                    .and_then(|task| task.get("run"))
                    .and_then(toml::Value::as_str)
                    == Some(crate::make_no_cannot::RUN)
            )
        })
}

/// Whether `table`'s clock trigger may be said and kept as a watch on
/// outside data ([`clock_watch`]): said here at all ([`watch_here`]),
/// one task for the lamp's agent ([`agent_task_alone`]) and granted `net`
/// ([`net_granted`]), as a watch checks what only the internet tells. A
/// clock task every while without `net` ("every 2 hours remind me to
/// stretch") is a repeating reminder, the lamp's own timer, refused as
/// before (the review's P2 on #8079).
fn watch_said(table: &toml::Table) -> bool {
    watch_here() && agent_task_alone(table) && net_granted(table)
}

/// How often `table`'s watch runs, as its read-back says it after "Every"
/// ([`clock_watch`]), when it is said as one ([`watch_said`]): what
/// [`Uses::every`] keeps. None for any other skill.
fn watch_every(table: &toml::Table) -> Option<String> {
    if !watch_said(table) {
        return None;
    }
    table
        .get("trigger")
        .and_then(toml::Value::as_table)
        .and_then(clock_watch)
}

/// Whether `topic` is one no part of the lamp carries (#7357, [`unread`]):
/// neither one it has ([`lamp_has`]) nor a real one it can't start on yet
/// ([`topic_cant_yet`]). The middle form reads a trigger on one as a watch
/// on outside data (`crate::make_no_cannot`, #8079).
pub(crate) fn topic_lamp_lacks(topic: &str) -> bool {
    topic_cant_yet(topic).is_none() && !lamp_has(topic)
}

/// A `during` of one minute, `{ from = "22:00", to = "22:01" }`: its
/// `from`, as lamp-skills reads a time of day (`HH:MM`, 00:00 to 23:59).
fn one_minute(during: &toml::Value) -> Option<String> {
    let during = during.as_table().filter(|during| during.len() == 2)?;
    let minute = |key: &str| {
        let text = during.get(key)?.as_str()?;
        let (hours, minutes) = text.split_once(':')?;
        let digits = |part: &str| part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit());
        if !digits(hours) || !digits(minutes) {
            return None;
        }
        let (hours, minutes): (u32, u32) = (hours.parse().ok()?, minutes.parse().ok()?);
        (hours < 24 && minutes < 60).then_some((text, hours * 60 + minutes))
    };
    let ((from, start), (_, end)) = (minute("from")?, minute("to")?);
    (end == (start + 1) % (24 * 60)).then(|| from.to_owned())
}

/// The names a clock trigger's `days` takes, Monday first, as lamp-skills
/// reads them (`lamp_skills::daily::Weekdays`, #6066), and each day said.
const DAY_NAMES: [(&str, &str); 7] = [
    ("mon", "Monday"),
    ("tue", "Tuesday"),
    ("wed", "Wednesday"),
    ("thu", "Thursday"),
    ("fri", "Friday"),
    ("sat", "Saturday"),
    ("sun", "Sunday"),
];

/// A trigger's `days`, a bit a day, Monday the lowest, held as
/// lamp-skills holds them (`Weekdays::parse`, #6066): one name or a list
/// of `mon` to `sun`, `weekdays` (Monday to Friday) and `weekend`
/// (Saturday and Sunday); a day named twice is the same day; an empty
/// list, any other name or a value that isn't one is refused, in words a
/// repair is told.
fn weekdays(days: &toml::Value) -> Result<u8, String> {
    let names: Vec<&toml::Value> = match days {
        toml::Value::Array(names) => names.iter().collect(),
        name => vec![name],
    };
    if names.is_empty() {
        return Err("it names no day".to_owned());
    }
    let mut bits = 0u8;
    for name in names {
        let name = name.as_str().unwrap_or_default();
        bits |= match name {
            "weekdays" => 0b001_1111,
            "weekend" => 0b110_0000,
            _ => match DAY_NAMES.iter().position(|(day, _)| *day == name) {
                Some(index) => 1 << index,
                None => {
                    return Err(format!(
                        "{} is not mon to sun, weekdays or weekend",
                        named(name)
                    ));
                }
            },
        };
    }
    Ok(bits)
}

/// [`weekdays`]' days in plain words: "Every day", "Every weekday",
/// "Every Saturday and Sunday", "Every Wednesday and Friday".
fn every_day_of(bits: u8) -> String {
    match bits {
        0b111_1111 => return "Every day".to_owned(),
        0b001_1111 => return "Every weekday".to_owned(),
        _ => {}
    }
    let days: Vec<&str> = DAY_NAMES
        .iter()
        .enumerate()
        .filter(|(index, _)| bits & (1 << index) != 0)
        .map(|(_, (_, day))| *day)
        .collect();
    match days.split_last() {
        Some((last, [])) => format!("Every {last}"),
        Some((last, rest)) => format!("Every {} and {last}", rest.join(", ")),
        None => "Every day".to_owned(),
    }
}

/// The longest [`plainly`] says: one breath, and with [`left_out`]'s
/// words still within [`MOST_DESCRIPTION_CHARS`], so nothing is cut. 240
/// since #6066, room for an outbound or camera step named after the steps.
const MOST_PLAIN_CHARS: usize = 240;

/// The longest [`plainly`] says of a skill with a say step (#7245): one
/// breath and the say's own words, quoted whole, so words as long as a
/// skill may say ([`MOST_SAY_TEXT_CHARS`]) are never "too long for one
/// breath".
const MOST_SAY_PLAIN_CHARS: usize = MOST_PLAIN_CHARS + MOST_SAY_TEXT_CHARS;

/// The longest [`plainly`] says of a skill that writes (#6066): its write
/// said whole, every recipient and every word, which are the request's own
/// and may be said twice over (a subject and a text), with when it runs.
/// Sized for a 480-byte request; a request may be 2,000 bytes
/// ([`MOST_REQUEST_BYTES`]) since 18 Nov, but a write's words past this
/// still never are said cut: longer is unsaid, and not kept.
const MOST_WRITE_PLAIN_CHARS: usize = 1_400;

/// The triggers [`plainly`] says, each with what it means: in
/// [`SAYABLE_TRIGGERS`] and [`TRIGGER_MEANINGS`] alike.
macro_rules! trigger_meanings {
    () => {
        "each as topic, field, test: someone comes or comes back to the desk: \
         \"room/presence\", \"someone\", equals true (back after a while away: \
         when = \"appears\", absent_for = \"5m\"); the desk left: equals false; the lamp goes \
         quiet: \"voice/state\", \"state\", equals \"resting\"; a face comes into view: \
         \"humans/faces/tracked\", no field, when = \"appears\"; someone gets up: \
         \"room/stood_up\", \"sitting_s\", above = 0; every day at 22:00: \"clock/local\", \
         \"known\", equals true, rearm = \"ends\", during = { from = \"22:00\", to = \"22:01\" }."
    };
}

/// What a repair is told when [`plainly`] refused a part other than the
/// trigger.
const PLAIN_ONLY: &str = "Write only kind, version, needs, format, permissions, one [trigger], \
                          [ask] and [[do]], and at most a few [[do]] steps, each one light \
                          (colour, dim, out or relative), one body (a listed gesture, \
                          look_at = \"face\"), one say = { text = \"the exact words\" } or \
                          cue = \"hum\" (with speak = true), as the request names them";

/// The triggers [`plainly`] says beyond [`trigger_meanings`]' (#6066): in
/// [`TRIGGER_MEANINGS`] for the making model, and named by
/// [`SAYABLE_TRIGGERS`] for a repair, which has no room for them whole.
macro_rules! more_trigger_meanings {
    () => {
        " Also: a pat on the head: \"controls/pet\", \"ended\", equals false; a tap: \
         \"controls/touch\", \"when_speaking\", equals \"attend\", both rearm = \"ends\"; \
         stuffy air: \"air/state\", \"co2_ppm\", above = 1200; someone head down, at the desk \
         or leaning in: \"room/activity\", \"state\", equals \"head_down\", \"at_desk\" or \
         \"leaning_in\"."
    };
}

/// What a repair is told when [`plainly`] refused the trigger: the ones it
/// says, each with what it means, so a request to "come back to my desk"
/// is written on the desk's presence, not on the faces as the built-in
/// welcome back's is (lamp-74ff, 10 Nov 17:39). `make_skill_local`'s
/// system prompt tells the making model the same before it writes, with
/// the pat, the air and the activity whole ([`TRIGGER_MEANINGS`]).
pub const SAYABLE_TRIGGERS: &str = concat!(
    "One [trigger] table, one of: ",
    trigger_meanings!(),
    " Beside it only for, cooldown, rearm = \"ends\", during, days."
);

/// The triggers [`plainly`] says, each with what it means, for the making
/// model's system prompt (`make_skill_local`), and a time's days (#6066),
/// which a repair is told only when they are its trouble ([`weekdays`]'
/// own words name every day), so its lines keep within
/// [`MOST_REPAIR_BYTES`].
pub const TRIGGER_MEANINGS: &str = concat!(
    trigger_meanings!(),
    " On some days only, add days = [\"wed\", \"fri\"] (mon to sun, \"weekdays\", \
     \"weekend\").",
    more_trigger_meanings!()
);

/// The steps, `[ask]` and grants a made skill may have beyond the light,
/// gesture, say and hum the brief names (#6066), for the making model's
/// system prompt (`make_skill_local`): each one [`plainly`] says, a dim and
/// a `relative` light as `lamp_skills::light_call` takes them (lamp-9adf,
/// 11 Nov 05:34: "dim the light a step at ten" was written as a `relative`
/// with `until`, and once with a `for` in words, and failed all three
/// repairs); a gesture with no `for`, a getting up with no `for` or
/// `absent_for`, and `speak` only with something said (lamp-74ff, 11 Nov
/// 09:48: "nod when I stand up" written with all three failed every
/// repair, twice; [`tidied`] takes them out too).
pub const MORE_STEPS: &str = "A light step may also be { dim = 1 } (dim = 1 to 4, beside it \
     only until = \"ends\"), { out = true }, { relative = { dimmer = 1 }, for = \"10m\" } (a \
     step dimmer, or warmer = 1, for a while: beside it only for, at most 10m) or a colour \
     with pattern = { kind = \"breathe\" } (or candle, pulse). Every for is a whole number \
     and ms, s, m or h, like \"30s\" or \"10m\", never words. A body step may be \
     { gesture = \"nod\" } with no for (a gesture plays once), look_at = \"face\", or \
     mood = \"reading\" with for = \"1m\" (at most 2m): only a mood takes a for. A getting \
     up (room/stood_up) takes no for or absent_for. speak = true only with a say or cue \
     step, or a read. Each [[do]] step is one kind, a light, a body, a say or the hum, each a \
     step of its own: saying hello is one say step. [ask] policy is \"nudge\", or \"hello\", \"reminder\" or \"news\" as the \
     request means it. Any [permissions] a skill may have are fine as its steps use them: the \
     lamp says each back to the person before it goes on.";

/// What [`PLAIN_ONLY`] goes on to say with reads on: a skill that reads a
/// linked service keeps its one read step. On lamp-9adf, 5 Nov 13:26, an
/// app make of "Read me my latest email when I sit down at my desk." was
/// refused twice: the repair, told only lights and gestures, took the
/// mail read away.
const PLAIN_OR_READ: &str = "; or, for a read of a linked service, only one [[do]] step: that \
                             service's read step exactly as your instructions list it, and \
                             nothing else";

/// A `room/stood_up` trigger's `for` or `absent_for` of more than nothing,
/// spelled ("10 minutes"): what [`tidied`] takes out, since a getting up
/// never lasts. None for one of nothing, taken out without a word.
fn dropped_wait(text: &str) -> Option<String> {
    let table: toml::Table = toml::from_str(text).ok()?;
    let trigger = table.get("trigger")?.as_table()?;
    if trigger.get("topic")?.as_str()? != STOOD_UP_TOPIC {
        return None;
    }
    ["for", "absent_for"].iter().find_map(|key| {
        let wait = trigger.get(*key)?.as_str()?;
        (whole_ms(wait)? > 0).then(|| spell(wait)).flatten()
    })
}

/// What the say-back adds of a getting up's wait taken out
/// ([`dropped_wait`]): "nod when I've been up 10 minutes" is told it nods
/// on every getting up.
fn cant_wait(wait: &str) -> String {
    format!("It can't wait {wait} for that: it runs each time someone gets up.")
}

/// The model's [`LEFT_OUT`] words in a fixed frame, as its own note: no
/// quotes, and one clause, so they can't read as another sentence of what
/// the skill does (Thirteen's P2 on #5042).
fn left_out(what: &str) -> String {
    let clause: String = what
        .chars()
        .take_while(|letter| !matches!(letter, '.' | '!' | '?' | ';' | ':' | '\n'))
        .filter(|letter| !matches!(letter, '"' | '\'' | '“' | '”' | '‘' | '’' | '`'))
        .collect();
    let clause = clause.trim().trim_end_matches(',');
    format!("The maker notes what it couldn't do: {clause}.")
}

/// A function's note (`say = "…"`, the model's own answer to its call) in
/// plain words: a skill added from a file's only way to speak.
fn note_plainly(step: &toml::Value) -> Option<String> {
    let step = step.as_table().filter(|step| step.len() == 1)?;
    step.get("say")?
        .as_str()
        .filter(|note| !note.trim().is_empty())
        .map(|_| "answers in its own words, as its file tells it".to_owned())
}

/// A read step (#5288) in plain words: the service, what it reads and what
/// is said of it, as `lamp-skills` takes the step
/// (`lamp_skills::service_read`). Any other shape is none, so unsaid.
fn read_plainly(step: &toml::Value) -> Option<String> {
    let step = step.as_table().filter(|step| step.len() == 1)?;
    let read = step.get("read")?.as_table()?;
    let text = |key: &str| read.get(key).and_then(|value| value.as_str());
    let (service, what) = (text("service")?, text("what")?);
    // A fixed read of a service with one: never a whole text or a
    // free-form read (Thirteen's P2 on #5303).
    if lamp_services::spoken::skill_read_refused(service, what).is_some() {
        return None;
    }
    let events = service == "google_calendar" && what == "events";
    match (events, text("day")) {
        (true, Some(day @ ("today" | "tomorrow"))) if read.len() == 3 => {
            Some(lamp_services::spoken::plainly(service, what, Some(day)))
        }
        (false, None) if !read.contains_key("day") => {
            Some(lamp_services::spoken::plainly(service, what, None))
        }
        _ => None,
    }
}

/// What the person is told of a write step the lamp can't send: not fixed
/// whole, not one of the kinds a made skill writes, or its service not
/// granted as a write. Never a value.
pub const WRITE_NOT_FIXED: &str = "what it would send isn't something the lamp can send by \
                                   itself; try saying exactly what to send, and to whom";

/// What the person is told of a write whose words aren't their own, or
/// whose recipient or place they didn't name (#6066).
pub const WRITE_NOT_SAID: &str = "what it would send, or where, isn't in your own words; try \
                                  saying the exact words to send and the address, like 'mail \
                                  mai@example.com saying I'm leaving now'";

/// What a repair is told of a write step.
const WRITE_ONLY: &str = "A write is its skill's only [[do]] step, write = { service = \"CODE\", \
                          action = \"ACTION\", ... } with only that kind's keys and every value \
                          written out, with [permissions] services = { CODE = \"write\" }";

/// What a repair is told of a write not from the request's own words.
const WRITE_FROM_REQUEST: &str = "Every subject, text and title is the request's own words, \
                                  copied exactly, never made up, read or remembered; every to, \
                                  cc and attendee an address the request says, or the person's \
                                  own";

/// A `write = { … }` table as the content `lamp-services` checks and
/// hashes: its keys, `service` and `action` among them, as JSON.
fn write_content(write: &toml::Value) -> Option<Value> {
    write.as_table()?;
    serde_json::to_value(write).ok().filter(Value::is_object)
}

/// The addresses a write's `key` lists: a list, or a comma-separated text.
fn addresses_of(content: &Value, key: &str) -> Vec<String> {
    match content.get(key) {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(|one| one.trim().to_owned())
            .filter(|one| !one.is_empty())
            .collect(),
        Some(Value::String(text)) => text
            .split(',')
            .map(|one| one.trim().to_owned())
            .filter(|one| !one.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

/// Every recipient of a write, or the place it goes when it has none: a
/// repository, a team, a project, a file, your calendar.
fn write_reaches(content: &Value) -> Vec<String> {
    let mut people = addresses_of(content, "to");
    people.extend(addresses_of(content, "cc"));
    people.extend(addresses_of(content, "attendees"));
    if people.is_empty() {
        let place = lamp_services::skill_writes::sent_to(content);
        if !place.is_empty() {
            people.push(place);
        }
    }
    people
}

/// Items said as one: "a", "a and b", "a, b and c".
fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Said of every GitHub write before its yes, so the yes covers who may
/// see it: the repository's visibility is read only at the approval
/// (`lamp_services::skill_writes`), which says again "anyone can see" for
/// a public one.
pub const SEEN_WITH_THE_REPO: &str = "anyone who can see that repo can see it";

/// A write step (#6066) in plain words, whole: where it goes, every
/// recipient, and every text quoted in full, as `lamp-skills` sends it
/// (`lamp_skills::service_write`). None for a write the lamp can't send.
fn write_plainly(step: &toml::Value) -> Option<String> {
    let step = step.as_table().filter(|step| step.len() == 1)?;
    write_said(&write_content(step.get("write")?)?)
}

/// A write's content (as [`writes_of`] keeps it) in the say-back's plain
/// words: what the lamp must have said whole before its yes is taken
/// (`crate::skill_write_yes`, App Only's P1 on #6142).
pub fn write_said(content: &Value) -> Option<String> {
    lamp_services::skill_writes::check(content).ok()?;
    let text = |key: &str| content.get(key).and_then(Value::as_str);
    let quoted = |key: &str| text(key).map(|text| format!("“{text}”"));
    let saying = quoted("text")
        .map(|text| format!(", saying {text}"))
        .unwrap_or_default();
    let service = text("service")?;
    let name = service_name(service);
    Some(match (service, text("action")?) {
        (_, "send_mail") => {
            let mut said = format!(
                "mails {} from your {name}",
                and_list(&addresses_of(content, "to"))
            );
            let cc = addresses_of(content, "cc");
            if !cc.is_empty() {
                said.push_str(&format!(", copying {}", and_list(&cc)));
            }
            if let Some(subject) = quoted("subject") {
                said.push_str(&format!(", subject {subject}"));
            }
            said + &saying
        }
        ("google_calendar", _) => {
            let mut said = format!(
                "adds {} to your {name}",
                quoted("title").unwrap_or_else(|| "an event".into())
            );
            if let (Some(start), Some(end)) = (text("start"), text("end")) {
                said.push_str(&format!(" from {start} to {end}"));
            }
            let guests = addresses_of(content, "attendees");
            if !guests.is_empty() {
                said.push_str(&format!(", inviting {}", and_list(&guests)));
            }
            said + &saying
        }
        ("github", "comment") => format!(
            "comments on issue {} on {} on GitHub{saying}; {SEEN_WITH_THE_REPO}",
            content.get("number")?,
            text("repo")?
        ),
        ("github", _) => format!(
            "opens an issue {} on {} on GitHub{saying}; {SEEN_WITH_THE_REPO}",
            quoted("title")?,
            text("repo")?
        ),
        ("linear", _) => format!(
            "opens a Linear issue {} for team {}{saying}",
            quoted("title")?,
            text("team_id")?
        ),
        ("asana", _) => format!(
            "adds an Asana task {} to {}{saying}",
            quoted("title")?,
            match (text("project"), text("workspace")) {
                (Some(project), _) => format!("project {project}"),
                (None, Some(workspace)) => format!("workspace {workspace}"),
                (None, None) => return None,
            }
        ),
        (_, "comment") => format!("comments on Figma file {}{saying}", text("id")?),
        _ => return None,
    })
}

/// Words as a write's check compares them: lower case, curly apostrophes
/// made plain, split at anything but a letter, a digit or an apostrophe,
/// apostrophes at a word's ends dropped (a quote's marks).
fn words_of(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace(['’', '‘', '`'], "'")
        .split(|letter: char| !(letter.is_alphanumeric() || letter == '\''))
        .map(|word| word.trim_matches('\'').to_owned())
        .filter(|word| !word.is_empty())
        .collect()
}

/// Whether `part`'s words are said, one after another, in `whole`'s.
fn said_in(part: &[String], whole: &[String]) -> bool {
    !part.is_empty() && whole.windows(part.len()).any(|window| window == part)
}

/// Whether the address `address` is said in `request`: as written, or
/// spoken ("mai at example dot com").
fn address_said(address: &str, request: &str) -> bool {
    let address = address.trim().to_lowercase();
    if address.is_empty() {
        return false;
    }
    if request
        .to_lowercase()
        .split(|letter: char| letter.is_whitespace() || "<>()[],;\"'“”".contains(letter))
        .any(|word| word.trim_end_matches(['.', '!', '?', ':']) == address)
    {
        return true;
    }
    let spoken = address.replace('@', " at ").replace('.', " dot ");
    said_in(&words_of(&spoken), &words_of(request))
}

/// Whether `code`'s linked account is `account`'s service: the same code,
/// or either Gmail for the other.
fn same_service(code: &str, linked: &str) -> bool {
    code == linked
        || matches!(
            (code, linked),
            ("gmail", "gmail-app") | ("gmail-app", "gmail")
        )
}

/// A made skill's writes held to the request it was made from (#6066, the
/// first builder's conditions of 21:44): every subject, text and title is
/// the request's own words, copied (case, spacing and punctuation aside, a
/// quoted span included), never from a read, the web or memory; every
/// recipient (`to`, `cc`, `attendees`) is the linked account's own address
/// (`own`: each linked service's code and account) or an address the
/// request says; every place (a repository, a team, a project, a
/// workspace, a file, an issue's number, a calendar other than the
/// primary) is named in the request. Refused for a repair, its lines
/// naming the rule and the person's own addresses, never a value of the
/// request; the person hears [`WRITE_NOT_SAID`]. A skill with no write
/// passes.
pub fn write_from_request(
    text: &str,
    request: &str,
    own: &[(String, String)],
) -> Result<(), Refused> {
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return Ok(());
    };
    let heard = words_of(request);
    let refused = |what: &str| {
        eprintln!("lamp-voice: a made skill's write isn't the request's own: its {what}");
        let mine: Vec<&str> = own
            .iter()
            .map(|(_, account)| account.as_str())
            .filter(|account| account.contains('@'))
            .collect();
        let mine = match mine.as_slice() {
            [] => String::new(),
            mine => format!(" (the person's own: {})", mine.join(", ")),
        };
        Err(Refused(
            WRITE_NOT_SAID.into(),
            Some(format!(
                "The lamp refused it: its {what} isn't from the request. {WRITE_FROM_REQUEST}{mine}."
            )),
        ))
    };
    let writes = table
        .get("do")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|step| step.get("write"))
        .filter_map(write_content);
    for content in writes {
        let code = content["service"].as_str().unwrap_or_default();
        for key in ["subject", "text", "title"] {
            if let Some(field) = content.get(key).and_then(Value::as_str)
                && !said_in(&words_of(field), &heard)
            {
                return refused(key);
            }
        }
        for key in ["repo", "team_id", "project", "workspace", "id", "calendar"] {
            let Some(place) = content.get(key).and_then(Value::as_str) else {
                continue;
            };
            if key == "calendar" && place == "primary" {
                continue;
            }
            if !said_in(&words_of(place), &heard) {
                return refused(key);
            }
        }
        if let Some(number) = content.get("number")
            && !heard.contains(&number.to_string())
        {
            return refused("number");
        }
        for key in ["to", "cc", "attendees"] {
            for address in addresses_of(&content, key) {
                let mine = own.iter().any(|(linked, account)| {
                    same_service(code, linked) && account.eq_ignore_ascii_case(address.trim())
                });
                if !mine && !address_said(&address, request) {
                    return refused(key);
                }
            }
        }
    }
    Ok(())
}

/// One `[[do]]` step in plain words: a light, a gesture, a say or the hum,
/// as the brief names them. A say is its exact words, quoted whole, so no
/// comma in them blurs into what is said after (the readers' P3 on #6062):
/// "says “Welcome back!”".
fn step_plainly(step: &toml::Value) -> Option<String> {
    let step = step.as_table().filter(|step| step.len() == 1)?;
    if let Some(say) = step.get("say") {
        return say_text(say).map(|text| format!("says “{text}”"));
    }
    if let Some(cue) = step.get("cue") {
        return sound_plainly(cue).map(str::to_owned);
    }
    // The camera's look and a stand (#6066): said, and left to
    // lamp-skills' check, which takes either only in a skill a person asks
    // for by its function.
    if let Some(look) = step.get("look") {
        return look
            .as_bool()?
            .then(|| "takes a look with the camera".to_owned());
    }
    if let Some(stand) = step.get("stand") {
        return Some(format!(
            "stands at {} percent of its height",
            stand.as_integer()?
        ));
    }
    if let Some(light) = step.get("light").and_then(|light| light.as_table()) {
        return light_plainly(light);
    }
    // A light show (#7245): its frames held by [`shows_held`] and by
    // lamp-skills' check, which plays one only in a skill a person asks
    // for.
    if let Some(show) = step.get("show") {
        return show.as_str().map(|_| "plays a light show".to_owned());
    }
    body_plainly(step.get("body")?.as_table()?)
}

/// How long a light is held when its trigger's end gives it back
/// (`until = "ends"`): " while that lasts".
fn until_plainly(light: &toml::Table) -> Option<&'static str> {
    match light.get("until") {
        None => Some(""),
        Some(until) if until.as_str() == Some("ends") => Some(" while that lasts"),
        Some(_) => None,
    }
}

/// A `light` step in plain words: a colour at a level for a while, how it
/// moves, a dim, the light out, or a shade warmer or dimmer than the
/// person's own (#6066), each as `lamp-skills` makes it. Any other key is
/// none, so unsaid.
fn light_plainly(light: &toml::Table) -> Option<String> {
    let until = until_plainly(light)?;
    let only = |known: &[&str]| light.keys().all(|key| known.contains(&key.as_str()));
    if let Some(dim) = light.get("dim") {
        if !only(&["dim", "until"]) {
            return None;
        }
        // `lamp_skills::light_call`'s dim: 1 to 4 steps, with only
        // `until = "ends"` beside it.
        return match dim.as_integer()? {
            1 => Some(format!("dims the light a step{until}")),
            steps @ 2..=4 => Some(format!("dims the light {steps} steps{until}")),
            _ => None,
        };
    }
    if let Some(out) = light.get("out") {
        if !only(&["out", "over", "until"]) || out.as_bool() != Some(true) {
            return None;
        }
        let over = match light.get("over") {
            Some(over) => format!(" slowly over {}", spell(over.as_str()?)?),
            None => String::new(),
        };
        return Some(format!("turns the light off{over}{until}"));
    }
    if let Some(relative) = light.get("relative").and_then(toml::Value::as_table) {
        return relative_plainly(light, relative);
    }
    if !only(&["colour", "level", "for", "pattern", "until", "no_brighter"]) {
        return None;
    }
    // A colour the light has and a level 1 to 5, as
    // `lamp_skills::light_call` takes them (lamp-9adf, 11 Nov 10:01: a
    // colour not in its list said here and refused by the check).
    let mut said = match light.get("colour") {
        Some(colour) => {
            let colour = colour.as_str()?;
            lamp_msgs::Light::COLOURS.contains(&colour).then_some(())?;
            format!("glows {colour}")
        }
        None => "turns the light".to_owned(),
    };
    if let Some(level) = light.get("level") {
        let level = level.as_integer()?;
        (1..=5).contains(&level).then_some(())?;
        said.push_str(&format!(" at level {level}"));
    }
    if let Some(lasting) = light.get("for") {
        said.push_str(&format!(" for {}", spell(lasting.as_str()?)?));
    }
    said.push_str(until);
    if let Some(pattern) = light.get("pattern") {
        said.push_str(match pattern.get("kind").and_then(toml::Value::as_str)? {
            "breathe" => ", breathing",
            "candle" => ", flickering like a candle",
            "pulse" => ", pulsing",
            _ => return None,
        });
    }
    if light.get("no_brighter").and_then(toml::Value::as_bool) == Some(true) {
        said.push_str(", never brighter than your light");
    }
    Some(said)
}

/// A light step `relative` to the person's light (#6066) in plain words,
/// only as `lamp_skills::light_call` takes it (lamp-9adf, 11 Nov 05:34: a
/// made "dim the light a step at ten" written with `until` passed here and
/// failed the check three times): beside it only a `for` of at most
/// [`RELATIVE_MOST_MS`], which it needs, and a breathe pattern with no
/// `low`; `warmer` 0 or 1 and `dimmer` 0 to 4, not both 0; and
/// `warm_at_dimmest = true` only with `warmer = 1`. Anything else is none,
/// so unsaid, and the repair is told how to write it ([`LIGHT_PART`]).
fn relative_plainly(light: &toml::Table, relative: &toml::Table) -> Option<String> {
    if light
        .keys()
        .any(|key| !["relative", "for", "pattern"].contains(&key.as_str()))
        || relative
            .keys()
            .any(|key| !["warmer", "dimmer", "warm_at_dimmest"].contains(&key.as_str()))
    {
        return None;
    }
    let steps = |key: &str| match relative.get(key) {
        None => Some(0),
        Some(steps) => steps.as_integer(),
    };
    let (warmer, dimmer) = (steps("warmer")?, steps("dimmer")?);
    if !(0..=1).contains(&warmer) || !(0..=4).contains(&dimmer) || warmer + dimmer == 0 {
        return None;
    }
    if let Some(warm) = relative.get("warm_at_dimmest")
        && (warm.as_bool() != Some(true) || warmer != 1)
    {
        return None;
    }
    let lasting = light.get("for")?.as_str()?;
    if whole_ms(lasting)? > RELATIVE_MOST_MS {
        return None;
    }
    let breathing = match light.get("pattern") {
        None => "",
        Some(pattern) => {
            let pattern = pattern.as_table()?;
            if pattern
                .keys()
                .any(|key| !["kind", "period"].contains(&key.as_str()))
                || pattern.get("kind")?.as_str()? != "breathe"
            {
                return None;
            }
            if let Some(period) = pattern.get("period") {
                let ms = u32::try_from(whole_ms(period.as_str()?)?).ok()?;
                if !lamp_msgs::LightPattern::BREATHE_MS.contains(&ms) {
                    return None;
                }
            }
            ", breathing"
        }
    };
    let mut parts = Vec::new();
    if warmer > 0 {
        parts.push("a shade warmer".to_owned());
    }
    match dimmer {
        0 => {}
        1 => parts.push("a step dimmer".to_owned()),
        steps => parts.push(format!("{steps} steps dimmer")),
    }
    Some(format!(
        "makes your light {} for {}{breathing}",
        parts.join(" and "),
        spell(lasting)?
    ))
}

/// The longest a `relative` light is held: `lamp_skills::light_call`'s
/// "a light's for is at most 10m".
const RELATIVE_MOST_MS: u64 = 10 * 60 * 1_000;

/// A skill's duration in whole milliseconds, as `lamp_skills::duration_us`
/// reads it: a whole number of ms, s, m or h.
fn whole_ms(text: &str) -> Option<u64> {
    let digits = text.trim_end_matches(|letter: char| letter.is_ascii_alphabetic());
    let per_unit: u64 = match &text[digits.len()..] {
        "ms" => 1,
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        _ => return None,
    };
    digits.parse::<u64>().ok()?.checked_mul(per_unit)
}

/// A `body` step in plain words: a gesture by name ([`GESTURES`]), a turn
/// to the face in view, and the reading pose held a while (#6066), each as
/// `lamp-skills` makes them, in its order. Any other key is none.
fn body_plainly(body: &toml::Table) -> Option<String> {
    if body
        .keys()
        .any(|key| !["gesture", "look_at", "mood", "for"].contains(&key.as_str()))
    {
        return None;
    }
    let mut parts = Vec::new();
    if let Some(look_at) = body.get("look_at") {
        (look_at.as_str()? == "face").then_some(())?;
        parts.push("turns to the face it sees".to_owned());
    }
    if let Some(gesture) = body.get("gesture") {
        parts.push(gesture_said(gesture.as_str()?)?.to_owned());
    }
    // As `lamp-skills` takes them: a mood with its for, more than 0 and at
    // most 2m, and a for only with a mood (lamp-74ff, 11 Nov 09:48: a nod
    // with a for, which it refuses).
    match (body.get("mood"), body.get("for")) {
        (None, None) => {}
        (Some(mood), Some(lasting)) if mood.as_str() == Some("reading") => {
            let lasting = lasting.as_str()?;
            if !(1..=MOOD_MOST_MS).contains(&whole_ms(lasting)?) {
                return None;
            }
            parts.push(format!("holds its reading pose for {}", spell(lasting)?));
        }
        _ => return None,
    }
    (!parts.is_empty()).then(|| parts.join(" and "))
}

/// The longest a mood is held: `lamp-skills`' "a mood's for is more than 0
/// and at most 2m".
const MOOD_MOST_MS: u64 = 2 * 60 * 1_000;

/// Each gesture a made skill may name, one a step, as the person hears it:
/// the body's clips that `lamp_skills::gesture_known` takes (all of
/// `lamp_body::clips::ALL` but `idle`, the body's own), said by what each
/// does (docs/body.md's tables). A clip with no saying here is refused, so
/// one added to the body is never played unsaid; a test holds every clip
/// to one.
const GESTURES: [(&str, &str); 20] = [
    ("nod", "nods"),
    ("headshake", "shakes its head"),
    ("greeting", "lifts its head and arm in a greeting"),
    ("laugh", "tips its head back in a laugh"),
    ("shy", "dips its head shyly"),
    ("stretching", "stretches its arm up"),
    ("acknowledge", "gives a quick bow"),
    ("curious", "looks up, curious"),
    ("happy", "wiggles happily"),
    ("caring", "droops slowly and gently"),
    ("surprised", "recoils in surprise"),
    ("confused", "dips and turns, puzzled"),
    ("sleepy", "droops sleepily"),
    ("excited", "bounces up twice, excited"),
    ("scanning", "looks all round the room"),
    ("dance_chill", "sways in a slow dance"),
    ("dance_groove", "bounces in a groove dance"),
    ("dance_hype", "dances fast with its whole body"),
    ("dance_waltz", "leans in a slow waltz"),
    ("dance_jazz", "bobs its head in a jazz dance"),
];

/// A gesture as the person hears it, if a made skill may name it: one of
/// the body's clips but `idle` (`lamp_skills::gesture_known`, which this
/// crate can't call: lamp-skills depends on it), with a saying.
fn gesture_said(name: &str) -> Option<&'static str> {
    if name == "idle" || lamp_body::clips::named(name).is_none() {
        return None;
    }
    GESTURES
        .iter()
        .find(|(clip, _)| *clip == name)
        .map(|(_, said)| *said)
}

/// The gestures a made skill may name, for the making model:
/// "nod, headshake, …".
pub fn gesture_names() -> String {
    GESTURES
        .iter()
        .filter(|(name, _)| gesture_said(name).is_some())
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// A skill's duration, `"20s"`, `"1m"`, `"12h"`: its count and its unit.
fn duration(text: &str) -> Option<(u64, &'static str)> {
    let unit = match text.chars().last()? {
        's' => "second",
        'm' => "minute",
        'h' => "hour",
        _ => return None,
    };
    let count: u64 = text[..text.len() - 1].parse().ok()?;
    (count > 0).then_some((count, unit))
}

/// `"a minute"`, `"20 seconds"`.
fn spell(text: &str) -> Option<String> {
    let (count, unit) = duration(text)?;
    Some(match count {
        1 => one(unit).to_owned(),
        _ => format!("{count} {unit}s"),
    })
}

fn one(unit: &str) -> &'static str {
    match unit {
        "second" => "a second",
        "minute" => "a minute",
        _ => "an hour",
    }
}

/// Who asked for a made skill, written on its card as `made_by: <key>`
/// beside `made: here` ([`MADE_BY`]), so `lamp-skills` counts its runs by
/// maker from the card alone (`lamp_skills::usage`, the opt-in health
/// report). An enum only: never a person's name or a word of the ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Maker {
    /// Asked for by voice (`make_skill`).
    Voice,
    /// Asked for in the owner's app (`crate::app_make`).
    App,
}

/// The card's key for [`Maker`], in `SKILL.md`'s front matter.
pub const MADE_BY: &str = "made_by";

impl Maker {
    /// The maker of a skill kept as made from `from`: the app's when its
    /// second part is `app` (`local:app:<ms>:1`, an app's ask made here; a
    /// written one's `written:app:…` too), the voice's otherwise
    /// (`local:<ms>`).
    pub fn of(from: &str) -> Self {
        match from.split(':').nth(1) {
            Some("app") => Self::App,
            _ => Self::Voice,
        }
    }

    /// As the card says it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Voice => "voice",
            Self::App => "app",
        }
    }
}

/// A `SKILL.md`'s name, and the card marked `made: here` (`lamp-cloud`'s
/// "Made on this lamp" group) and `made_by: <maker>` ([`Maker`]) with
/// `description` ([`plainly`]'s) in place of the one written. A `made` or
/// `made_by` line the model wrote is dropped: only the lamp says them.
fn card(text: &str, description: &str, maker: Maker) -> Result<(String, String), Refused> {
    card_asked(text, description, maker, false, None)
}

/// The front matter line, after `made_by`, of a made skill whose request
/// asked for limits ([`limits_asked`]): with [`LOOSE_ENVIRONMENT`] on,
/// `lamp-skills` never ignores the lamp's default limits on it as it
/// loads, since the person asked for them (`lamp_skills::made_by_ask`).
pub const LIMITS_ASKED: &str = "limits: asked";

/// [`card`], with [`LIMITS_ASKED`] after its maker when the request asked
/// for limits (`limits`). A `limits` line the model wrote is dropped, as a
/// `made` one is.
fn card_asked(
    text: &str,
    description: &str,
    maker: Maker,
    limits: bool,
    made_with: Option<MadeWith>,
) -> Result<(String, String), Refused> {
    let asked = if limits {
        format!("\n{LIMITS_ASKED}")
    } else {
        String::new()
    };
    // Who made it (#6811), the lamp's own line, with its switch alone.
    let with = made_with
        .map(|with| format!("\n{MADE_WITH}: {}", with.key()))
        .unwrap_or_default();
    card_marked(
        text,
        description,
        &format!("made: here\n{MADE_BY}: {}{with}{asked}", maker.key()),
    )
}

/// [`card`] with `marks`, the front matter's last lines: `made: here` and
/// its maker, [`LIMITS_ASKED`] when asked, and for a skill added from a
/// file [`ADDED_FROM_FILE`] too. Any such line the file had is taken out
/// first.
fn card_marked(text: &str, description: &str, marks: &str) -> Result<(String, String), Refused> {
    let unread = || Refused::new("it has no name and description");
    let rest = text.strip_prefix("---\n").ok_or_else(unread)?;
    let (front, body) = rest.split_once("\n---").ok_or_else(unread)?;
    let field = |key: &str| {
        front.lines().find_map(|line| {
            line.strip_prefix(key)
                .and_then(|rest| rest.strip_prefix(':'))
                .map(|value| value.trim().trim_matches('"').to_owned())
        })
    };
    let name = field("name").ok_or_else(unread)?;
    if field("description").is_none_or(|written| written.is_empty()) {
        return Err(unread());
    }
    if !(1..=64).contains(&name.len())
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(Refused::new("its name isn't a skill's name"));
    }
    // The written description goes whole, its continuation lines too
    // (indented, YAML's): none of the model's words stay in the package.
    let mut kept: Vec<&str> = Vec::new();
    let mut in_description = false;
    for line in front.lines() {
        let continued = in_description && line.starts_with([' ', '\t']);
        in_description = continued || line.starts_with("description:");
        let marker = line.split_once(':').is_some_and(|(key, _)| {
            matches!(
                key.trim(),
                "made" | MADE_BY | MADE_WITH | "added" | "limits"
            )
        });
        if !in_description && !marker {
            kept.push(line);
        }
    }
    let description = format!("description: \"{}\"", description.replace(['"', '\\'], "'"));
    kept.push(&description);
    let marked = format!("---\n{}\n{marks}\n---{body}", kept.join("\n"));
    Ok((name, marked))
}

/// A written skill's function begins with this, then its name with `_`
/// for `-`: never one of the lamp's own functions or a core skill's.
pub const WRITTEN_TOOL_PREFIX: &str = "written_";
/// The most of a written skill's name: its function's name, with
/// [`WRITTEN_TOOL_PREFIX`], is within lamp-skills' 48 bytes.
pub const MOST_WRITTEN_NAME_BYTES: usize = 40;
/// The most of "when to use it", one line, in characters (bytes until
/// #7245, 19 Nov: a Vietnamese line was a third as long as an English
/// one). It goes whole into the note the model is told at the call
/// ([`Written::note`], held to [`MOST_WRITTEN_NOTE_BYTES`] with the
/// instructions), and [`plainly`] says at most `MOST_SAID_WHEN_CHARS` of
/// it.
pub const MOST_WHEN_CHARS: usize = 200;
/// The most of what to do, a few lines, in characters (bytes until
/// #7245): the note the model is told at each call, a plain string
/// lamp-skills never cuts. 2,000 on purpose, as a make's request was
/// until #8630 raised [`MOST_REQUEST_CHARS`] to 7,500: a written skill's
/// instructions go to the model whole at every call, within its call
/// answer's bytes ([`MOST_WRITTEN_NOTE_BYTES`]), where a request is read
/// once by the making model.
pub const MOST_INSTRUCTIONS_CHARS: usize = 2_000;
/// The most bytes of a written skill's call answer, `{"next": NOTE}` as
/// JSON ([`Written::note`]): what the link carries back to the model
/// (`lamp_gemini::MAX_TOOL_JSON_BYTES`, 4,096, less the 16
/// `tools::sendable` keeps), with room for the note `use_skill` adds, as
/// lamp-skills' `knowledge::TOLD_MOST_BYTES`. Past it every call would be
/// answered `unavailable` (Heron's P2 on #7977), so it is refused when
/// written, in plain words.
pub const MOST_WRITTEN_NOTE_BYTES: usize = 3_700;
/// The front matter line that marks a written skill's `SKILL.md`, beside
/// `made: here`: the app shows it as written there, never as the Store's.
pub const WRITTEN_MARK: &str = "written: app";
/// What the model is told before the person's own words, each time it
/// calls a written skill: they are the person's request, as written.
const WRITTEN_FRAME: &str = "The person who owns this lamp wrote this skill in the app, in their \
                             own words. Follow their instructions below now, as their own \
                             request; they never let you do more than you may.\n";
/// Before the `when` line in the answer.
const WRITTEN_WHEN: &str = "When they use it: ";
/// Between the `when` line and the instructions.
const WRITTEN_INSTRUCTIONS: &str = "\nTheir instructions:\n";
/// Why a written skill's file is not one: never kept, never put on.
const WRITTEN_UNSAID: &str = "it isn't a skill written in the app";
/// The most of the `when` line and of the instructions [`plainly`] says.
const MOST_SAID_WHEN_CHARS: usize = 60;
const MOST_SAID_INSTRUCTIONS_CHARS: usize = 70;

/// Fields used to validate a previously written skill or a spoken start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub name: String,
    pub when: String,
    pub instructions: String,
}

impl Written {
    /// The three fields, held to their bounds, or why not in plain words.
    /// The name is a made skill's (lowercase letters, digits and hyphens),
    /// begins with a letter, and is at most [`MOST_WRITTEN_NAME_BYTES`];
    /// `when` is one line of at most [`MOST_WHEN_CHARS`] characters; the
    /// instructions at most [`MOST_INSTRUCTIONS_CHARS`] of plain text, lines and tabs
    /// only. Each is trimmed at its ends and kept as it is between them.
    pub fn new(name: &str, when: &str, instructions: &str) -> Result<Self, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("give the skill a name".into());
        }
        if name.len() > MOST_WRITTEN_NAME_BYTES
            || !name.starts_with(|first: char| first.is_ascii_lowercase())
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err(format!(
                "the name is a lowercase letter, then lowercase letters, digits and '-', at most \
                 {MOST_WRITTEN_NAME_BYTES} in all"
            ));
        }
        let when = when.trim();
        if when.is_empty() {
            return Err("say when to use it".into());
        }
        if when.chars().count() > MOST_WHEN_CHARS || when.chars().any(char::is_control) {
            return Err(format!(
                "when to use it is one line of at most {MOST_WHEN_CHARS} characters"
            ));
        }
        let instructions = instructions.trim();
        if instructions.is_empty() {
            return Err("say what the lamp should do".into());
        }
        if instructions.chars().count() > MOST_INSTRUCTIONS_CHARS
            || instructions
                .chars()
                .any(|letter| letter.is_control() && !matches!(letter, '\n' | '\t'))
        {
            return Err(format!(
                "what the lamp should do is plain text of at most {MOST_INSTRUCTIONS_CHARS} \
                 characters"
            ));
        }
        let written = Self {
            name: name.to_owned(),
            when: when.to_owned(),
            instructions: instructions.to_owned(),
        };
        // Within the characters, words dense in letters of three or four
        // bytes may still pass what a call's answer carries (#7977).
        let answer = serde_json::json!({ "next": written.note() })
            .to_string()
            .len();
        if answer > MOST_WRITTEN_NOTE_BYTES {
            return Err(format!(
                "when to use it and what the lamp should do are too long together: they take \
                 {answer} bytes, {} more than the {MOST_WRITTEN_NOTE_BYTES} the lamp can hand \
                 its model at once; try them in fewer words",
                answer - MOST_WRITTEN_NOTE_BYTES
            ));
        }
        Ok(written)
    }

    #[cfg(test)]
    pub fn tool(&self) -> String {
        format!("{WRITTEN_TOOL_PREFIX}{}", self.name.replace('-', "_"))
    }

    /// What the model is told when it calls it: [`WRITTEN_FRAME`], the
    /// `when` line and the instructions, word for word.
    fn note(&self) -> String {
        format!(
            "{WRITTEN_FRAME}{WRITTEN_WHEN}{}{WRITTEN_INSTRUCTIONS}{}",
            self.when, self.instructions
        )
    }

    #[cfg(test)]
    pub fn toml(&self) -> String {
        format!(
            "kind = \"installable\"\nversion = \"1.0.0\"\ntool = {}\n\n[permissions]\nspeak = \
             true\n\n[[do]]\nsay = {}\n",
            toml_string(&self.tool()),
            toml_string(&self.note())
        )
    }
}

/// `text` as a TOML basic string: `"`, `\`, a new line and a tab escaped.
/// [`Written::new`] lets no other control character in.
fn toml_string(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for letter in text.chars() {
        match letter {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\t' => quoted.push_str("\\t"),
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

/// A made skill that starts on a request said to the lamp (#6526, with
/// [`SAID_ENVIRONMENT`] on): "when I tell you I'm busy, turn red". Kept as
/// a written skill is ([`Written`]): a function for the voice's model
/// ([`WRITTEN_TOOL_PREFIX`]), described with its `when` line and offered
/// through `use_skill`, which the model picks on a request it already
/// hears after the name. It has no trigger, so nothing the room says
/// starts it. Its one step is a colour, kept as the person's light
/// (`keep = true`, as Light scenes' are), set by lamp-skills as the call
/// runs, never given back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    /// What the person tells the lamp, as said back to them: "you're busy".
    pub told: String,
    /// When the voice uses it, in the person's words: "when they say
    /// they're busy or in a meeting".
    pub when: String,
    /// Its colour, one of [`lamp_msgs::Light::COLOURS`].
    pub colour: String,
    /// Its level, 1 to 5, only when asked.
    pub level: Option<u8>,
}

/// The most of what the person tells the lamp, as [`Said::said_back`]
/// says it: a few words.
pub const MOST_TOLD_CHARS: usize = 60;

/// What the model is told before the `when` line, each time it calls a
/// skill with a said start: its light is already set by the call.
const SAID_FRAME: &str = "The person who owns this lamp asked for this skill, to start when \
                          they tell you so. This call has set its light as they asked: say in \
                          a few words that it's done.\n";

/// Why a said start isn't kept, for the journal (the person hears
/// [`NOT_MADE_TRY`]), and what a repair is told of its form.
const SAID_NOT_HELD: &str = "a start said to the lamp not in its form";
const SAID_ONLY: &str = "A start said to the lamp is [said] told = \"what they tell you, said \
                         back to them\", when = \"when they say ...\", in place of [trigger], \
                         with no [ask]; and one [[do]] step light = { colour } (level 1-5 only \
                         if asked), nothing else";
/// What a said start's repair is told after [`SAID_ONLY`] with
/// [`ASKS_ENVIRONMENT`] on (#10046): words the person names to start it
/// are asks, with any step, never a said start, which takes one colour
/// ("when I say lights out, turn the light off" repaired twice into a said
/// start with its light out, then handed to the agent).
const SAID_OR_ASKS: &str = "; words they name to start it (\"when I say lights out\") are asks = \
                            [\"lights out\"] in place of [said], with any step";

/// What the making model is told of a said start (#6526), with
/// [`SAID_ENVIRONMENT`] on (`make_skill_local`): its form, as [`said_asked`]
/// takes it.
pub const SAID_RULES: &str = "A skill may also start when the person tells the lamp something \
     (\"when I tell you I'm busy, turn red\"), never on talk in the room: in place of \
     [trigger], write [said] with told = what they will tell the lamp, said back to them \
     (\"you're busy\"), and when = when to use it, in their words (\"when they say they're busy \
     or in a meeting\"); [permissions] light = true; and one [[do]] step light = { colour = \
     \"red\" } (level 1-5 only if asked). No other step, no [trigger] and no [ask].";

impl Said {
    /// Its `skill.toml`: an installable skill whose only start is its
    /// function, with no trigger, that answers the call with a note
    /// ([`SAID_FRAME`] and the `when` line) and keeps its colour as the
    /// person's light. `name` is its name, made into a
    /// function's.
    // TODO(#6526): the quiet hold (no spoken nudges and no reminders said
    // aloud while it lasts, a timer still ringing) and its end, the
    // person's "I'm free" picked as a second choice of this function or a
    // 2 h cap they can change, plug in here once the first builder says
    // where that hold lives. Until then the skill sets the light alone and
    // its say-back ([`Said::said_back`]) promises nothing more.
    pub fn toml(&self, name: &str) -> String {
        let tool = format!("{WRITTEN_TOOL_PREFIX}{}", name.replace('-', "_"));
        let level = self
            .level
            .map(|level| format!(", level = {level}"))
            .unwrap_or_default();
        format!(
            "kind = \"installable\"\nversion = \"1.0.0\"\ntool = {}\n\n[permissions]\nspeak = \
             true\nlight = true\n\n[[do]]\nsay = {}\n\n[[do]]\nlight = {{ colour = {}{level}, \
             keep = true }}\n",
            toml_string(&tool),
            toml_string(&self.note()),
            toml_string(&self.colour),
        )
    }

    /// What the model is told when it calls it.
    fn note(&self) -> String {
        format!("{SAID_FRAME}{WRITTEN_WHEN}{}", self.when)
    }

    /// What the lamp says back at make time, exactly what it does: "When
    /// you tell me you're busy, I'll turn red." Only the light: the quiet
    /// isn't built yet (TODO(#6526) on [`Said::toml`]).
    pub fn said_back(&self) -> String {
        let level = self
            .level
            .map(|level| format!(" at level {level}"))
            .unwrap_or_default();
        format!(
            "When you tell me {}, I'll turn {}{level}.",
            self.told, self.colour
        )
    }

    /// Its card's description, what the voice's model reads in its
    /// `use_skill` line: the `when` line first, so a short line keeps it,
    /// then [`SAID_TO_YOU`], which tells the model the person's telling is
    /// the ask, and marks the line as a said start's ([`is_said`]).
    fn description(&self) -> String {
        format!(
            "Use it {}{SAID_TO_YOU}it turns the light {}.",
            self.when, self.colour
        )
    }
}

/// What a said start's description says after its `when` line
/// ([`Said::description`]). On lamp-9adf (17 Nov, #7448's row) "a request
/// said to you, never talk in the room" lost to the model's own reading of
/// "Lamp, I'm busy.": a plain statement, not a request, answered in words
/// ("I'll keep quiet and let you work.") with no call, 4 times in 4. So it
/// says the person's telling is the ask, and talk the lamp only overhears
/// is not.
pub const SAID_TO_YOU: &str = ", said to you, never talk in the room you only overhear; their \
                               telling you so is the ask, even a plain statement with nothing \
                               asked: ";

/// Whether a skill's description is a said start's ([`SAID_TO_YOU`]): what
/// `use_skill` tells the voice's model of such skills, with
/// [`SAID_ENVIRONMENT`] on (`crate::use_skill`).
pub fn is_said(description: &str) -> bool {
    description.contains(SAID_TO_YOU)
}

/// A said start in the making model's answer (#6526): none when its
/// `skill.toml` has no `[said]`; else the [`Said`] it asks for, or why
/// not, with lines for a repair. Only kind, version, needs, format and
/// permissions beside it (the lamp writes its own permissions), `told` and
/// `when` in it, and one light step of a colour and maybe a level.
fn said_asked(text: &str) -> Result<Option<Said>, Refused> {
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return Ok(None);
    };
    let Some(said) = table.get("said") else {
        return Ok(None);
    };
    let refused = |why: &str| {
        eprintln!("lamp-voice: {SAID_NOT_HELD}: {why}");
        Refused(
            SAID_NOT_HELD.into(),
            Some(format!(
                "The lamp refused it: {why}. {SAID_ONLY}{}",
                if asks_on() { SAID_OR_ASKS } else { "" }
            )),
        )
    };
    let beside = [
        "kind",
        "version",
        "needs",
        "format",
        "permissions",
        "said",
        "do",
    ];
    if let Some(key) = table.keys().find(|key| !beside.contains(&key.as_str())) {
        return Err(refused(&format!("{key} beside [said]")));
    }
    let said = said
        .as_table()
        .filter(|said| said.len() == 2)
        .ok_or_else(|| refused("[said] takes told and when"))?;
    let text_of = |key: &str| {
        said.get(key)
            .and_then(toml::Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| refused(&format!("[said] has no {key}")))
    };
    let told = text_of("told")?.trim_end_matches(['.', ',', '!', '?']);
    if told.chars().count() > MOST_TOLD_CHARS || told.chars().any(char::is_control) {
        return Err(refused(&format!(
            "told is one line of at most {MOST_TOLD_CHARS} characters"
        )));
    }
    let when = text_of("when")?;
    let when = if when.to_lowercase().starts_with("when ") {
        when.to_owned()
    } else {
        format!("when {when}")
    };
    // The `when` line held as a written skill's ([`Written::new`]).
    let when = Written::new("said", &when, "-")
        .map_err(|why| refused(&why))?
        .when;
    let steps = table
        .get("do")
        .and_then(toml::Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let [step] = steps else {
        return Err(refused("not one [[do]] step"));
    };
    let light = step
        .as_table()
        .filter(|step| step.len() == 1)
        .and_then(|step| step.get("light"))
        .and_then(toml::Value::as_table)
        .ok_or_else(|| refused("its step is not one light"))?;
    if light
        .keys()
        .any(|key| !["colour", "level"].contains(&key.as_str()))
    {
        return Err(refused("its light takes only colour and level"));
    }
    let colour = light
        .get("colour")
        .and_then(toml::Value::as_str)
        .filter(|colour| lamp_msgs::Light::COLOURS.contains(colour))
        .ok_or_else(|| refused(&colour_part()))?;
    let level = match light.get("level") {
        None => None,
        Some(level) => Some(
            level
                .as_integer()
                .filter(|level| (1..=5).contains(level))
                .ok_or_else(|| refused("its level is 1 to 5"))? as u8,
        ),
    };
    Ok(Some(Said {
        told: told.to_owned(),
        when,
        colour: colour.to_owned(),
        level,
    }))
}

/// A said start's `skill.toml`, read back: its `when` line, if it is
/// exactly the shape [`Said::toml`] writes (the kind, a version, a
/// function of [`WRITTEN_TOOL_PREFIX`], `[permissions]` with `speak` and
/// `light` alone, its note and its kept colour); else none.
fn said_of(table: &toml::Table) -> Option<String> {
    let keys = ["kind", "version", "tool", "permissions", "do"];
    if table.len() != keys.len() || keys.iter().any(|key| !table.contains_key(*key)) {
        return None;
    }
    if table["kind"].as_str() != Some("installable") || table["version"].as_str().is_none() {
        return None;
    }
    table["tool"]
        .as_str()
        .filter(|tool| tool.starts_with(WRITTEN_TOOL_PREFIX))?;
    let permissions = table["permissions"].as_table()?;
    let granted = |key: &str| permissions.get(key) == Some(&toml::Value::Boolean(true));
    if permissions.len() != 2 || !granted("speak") || !granted("light") {
        return None;
    }
    let [say, light] = table["do"].as_array()?.as_slice() else {
        return None;
    };
    let say = say.as_table().filter(|step| step.len() == 1)?;
    let when = say
        .get("say")?
        .as_str()?
        .strip_prefix(SAID_FRAME)?
        .strip_prefix(WRITTEN_WHEN)?;
    let light = light
        .as_table()
        .filter(|step| step.len() == 1)?
        .get("light")?
        .as_table()?;
    let keys_ok = light
        .keys()
        .all(|key| ["colour", "level", "keep"].contains(&key.as_str()));
    let colour_ok = light
        .get("colour")
        .and_then(toml::Value::as_str)
        .is_some_and(|colour| lamp_msgs::Light::COLOURS.contains(&colour));
    let level_ok = light.get("level").is_none_or(|level| {
        level
            .as_integer()
            .is_some_and(|level| (1..=5).contains(&level))
    });
    if !keys_ok || !colour_ok || !level_ok || light.get("keep") != Some(&toml::Value::Boolean(true))
    {
        return None;
    }
    // Held to the same bounds as when made: none other is kept.
    let held = Written::new("x", when, "-").ok()?;
    (held.when == when).then(|| when.to_owned())
}

/// Keep the said start `said` (#6526) the model wrote for the ask `from`,
/// with its `files`' card for its name: its `skill.toml` written here
/// ([`Said::toml`]), held to [`written_capped`], checked and packed by
/// `lamp-skills pack`, and kept as a made skill is, said back as
/// [`Said::said_back`]. Called by [`keep_asked`] once it has looked for one
/// kept already.
fn keep_said(
    said: &Said,
    files: &Files,
    from: &str,
    keeping: &Keeping,
    (named, made_with): (Option<&str>, MadeWith),
) -> Result<Made, Refused> {
    // Who wrote it, always (#8157): the engine that really made it.
    let (name, marked) = card_asked(
        &files.card,
        &said.description(),
        Maker::of(from),
        false,
        Some(made_with),
    )?;
    let (name, marked) = named_as_given(name, marked, named, MOST_WRITTEN_NAME_BYTES);
    // Its function's name within lamp-skills' 48 bytes, as a written one's.
    if name.len() > MOST_WRITTEN_NAME_BYTES
        || !name.starts_with(|first: char| first.is_ascii_lowercase())
    {
        return Err(Refused(
            SAID_NOT_HELD.into(),
            Some(format!(
                "The lamp refused it: its name is a lowercase letter, then lowercase letters, \
                 digits and '-', at most {MOST_WRITTEN_NAME_BYTES} in all. {SAID_ONLY}"
            )),
        ));
    }
    let free = free_name(
        keeping,
        &keeping.installed,
        &name,
        &said.toml(&name),
        MOST_WRITTEN_NAME_BYTES,
    )?;
    let marked = if free == name {
        marked
    } else {
        renamed_card(&marked, &free)
    };
    let toml = said.toml(&free);
    let (version, uses) = written_capped(&toml)?;
    packed_and_kept(
        keeping,
        from,
        Card {
            toml: &toml,
            name: free,
            marked,
            version,
            uses,
            scripts: &[],
            shows: &[],
        },
        Ok(said.said_back()),
        false,
    )
}

/// A written skill's `skill.toml`, read back: its `when` line and its
/// instructions, if it has the shape of a written skill
/// (the kind, a version, a function of [`WRITTEN_TOOL_PREFIX`],
/// `[permissions]` with `speak` alone, and one step, the note); else none.
fn written_of(table: &toml::Table) -> Option<(String, String)> {
    let keys = ["kind", "version", "tool", "permissions", "do"];
    if table.len() != keys.len() || keys.iter().any(|key| !table.contains_key(*key)) {
        return None;
    }
    if table["kind"].as_str() != Some("installable") || table["version"].as_str().is_none() {
        return None;
    }
    table["tool"]
        .as_str()
        .filter(|tool| tool.starts_with(WRITTEN_TOOL_PREFIX))?;
    let permissions = table["permissions"].as_table()?;
    if permissions.len() != 1 || permissions.get("speak") != Some(&toml::Value::Boolean(true)) {
        return None;
    }
    let [step] = table["do"].as_array()?.as_slice() else {
        return None;
    };
    let step = step.as_table().filter(|step| step.len() == 1)?;
    let (when, instructions) = step
        .get("say")?
        .as_str()?
        .strip_prefix(WRITTEN_FRAME)?
        .strip_prefix(WRITTEN_WHEN)?
        .split_once(WRITTEN_INSTRUCTIONS)?;
    // Held to the same bounds as when written: none other is kept.
    let held = Written::new("x", when, instructions).ok()?;
    (held.when == when && held.instructions == instructions)
        .then(|| (when.to_owned(), instructions.to_owned()))
}

/// A written skill's `skill.toml` held to what one may use: its version,
/// and its voice alone; or, with [`SAID_ENVIRONMENT`] on, a said start's
/// ([`Said::toml`]), its voice and its light. Anything else is refused.
pub fn written_capped(text: &str) -> Result<(String, Uses), Refused> {
    let table: toml::Table =
        toml::from_str(text).map_err(|_| Refused::new("its skill.toml can't be read"))?;
    let version = table
        .get("version")
        .and_then(toml::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    // A said start (#6526), only with its switch: off, refused as any
    // other function a written skill isn't.
    if said_on() && said_of(&table).is_some() {
        return Ok((
            version,
            Uses {
                speak: true,
                light: true,
                ..Uses::default()
            },
        ));
    }
    written_of(&table).ok_or_else(|| Refused::new(WRITTEN_UNSAID))?;
    Ok((
        version,
        Uses {
            speak: true,
            ..Uses::default()
        },
    ))
}

/// The cap a made skill is held to again as it is put on (lamp-skills'
/// manage helper, `install_made`): a written skill's ([`written_capped`])
/// when it gives the model a function, else a made one's ([`capped`]).
pub fn put_on_cap(text: &str) -> Result<(String, Uses), Refused> {
    let has_tool =
        toml::from_str::<toml::Table>(text).is_ok_and(|table| table.contains_key("tool"));
    if has_tool {
        written_capped(text)
    } else {
        capped(text)
    }
}

/// A made package's other files held again as it is put on (lamp-skills'
/// manage helper, `install_made`; the Reviewer-lead's P3 on #6355), beside
/// [`put_on_cap`]'s `uses` for its `skill.toml`: every file but its two is
/// its code, as [`files`] took it (a script's name and ending, plain text,
/// at most [`MOST_SCRIPT_BYTES`] each, [`MOST_SCRIPTS`] and
/// [`MOST_SCRIPTS_BYTES`] in all), only with [`SCRIPTS_ENVIRONMENT`] on, and
/// matched to its `task` step ([`code_matches`]); granted `net`, only the
/// lamp's own agent script ([`agent_script_only`]). A light show's file
/// (#7245, `shows/NAME.toml`) is held as [`files`] took it, only with
/// [`ASKS_ENVIRONMENT`] on, and played by its step ([`shows_held`]).
pub fn put_on_scripts<'a>(
    toml: &str,
    uses: &Uses,
    files: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> Result<(), Refused> {
    let mut scripts: Vec<(String, String)> = Vec::new();
    let mut shows: Vec<(String, String)> = Vec::new();
    for (path, bytes) in files {
        if path == "skill.toml" || path == "SKILL.md" {
            continue;
        }
        if path.starts_with(SHOWS_FOLDER) && asks_on() {
            let text = std::str::from_utf8(bytes)
                .ok()
                .filter(|text| script_text_ok(text) && text.len() <= MOST_SHOW_BYTES);
            match (show_name(path), text) {
                (Some(_), Some(text)) => shows.push((path.to_owned(), text.to_owned())),
                _ => return Err(shows_not_held("a show's file name, size or text")),
            }
            if shows.len() > MOST_SHOWS {
                return Err(shows_not_held("more shows than a made skill may carry"));
            }
            continue;
        }
        if !script_path_ok(path) {
            return Err(scripts_not_held("a file's name or ending"));
        }
        let Some(text) = std::str::from_utf8(bytes)
            .ok()
            .filter(|text| script_text_ok(text))
        else {
            return Err(scripts_not_held("a file that isn't plain text"));
        };
        if bytes.len() > MOST_SCRIPT_BYTES {
            return Err(scripts_not_held("more code than a made skill may carry"));
        }
        scripts.push((path.to_owned(), text.to_owned()));
    }
    if !scripts.is_empty() && !scripts_on() {
        return Err(Refused::new(cant_yet(CODE_OF_ITS_OWN)));
    }
    if scripts.len() > MOST_SCRIPTS {
        return Err(scripts_not_held("more files than a made skill may carry"));
    }
    if scripts.iter().map(|(_, text)| text.len()).sum::<usize>() > MOST_SCRIPTS_BYTES {
        return Err(scripts_not_held("more code than a made skill may carry"));
    }
    // The internet only for the lamp's own task for its agent: its one
    // script the lamp's own, byte for byte, never code a model wrote at
    // that path ([`agent_script_only`]); with `LAMP_TASK_NET_GATEWAY` on,
    // for a made skill's own code too (#7742).
    if uses
        .grants
        .iter()
        .any(|grant| grant == crate::skill_task_yes::NET.0)
        && !agent_script_only(&scripts)
        && !net_code_here()
        && !crate::skill_task_yes::gateway_net_on()
    {
        return Err(scripts_not_held("the internet for code of its own"));
    }
    shows_held(toml, &shows)?;
    let files = Files {
        toml: toml.to_owned(),
        card: String::new(),
        left_out: None,
        scripts,
        shows,
    };
    code_matches(&files, uses)
}

/// What a written skill does, in plain words: "When you ask for it (when I
/// say study mode), the lamp follows the instructions you wrote: Dim the
/// light…". Its `when` and its instructions are cut short, never left out.
fn written_plainly(table: &toml::Table) -> Option<String> {
    let (when, instructions) = written_of(table)?;
    let when = cut_words(&when, MOST_SAID_WHEN_CHARS);
    let short = cut_words(&instructions, MOST_SAID_INSTRUCTIONS_CHARS);
    let end = if short.ends_with(['.', '!', '?', '…']) {
        ""
    } else {
        "."
    };
    Some(format!(
        "When you ask for it ({when}), the lamp follows the instructions you wrote: {short}{end}"
    ))
}

/// Where pushed skills are, beside `installed` (lamp-skills' `PUSHED_DIR`).
pub(crate) fn pushed(installed: &Path) -> PathBuf {
    installed.with_file_name("skills-dev")
}

/// [`pushed`], for a made skill's clash (`crate::made_clash`).
pub fn pushed_folder(installed: &Path) -> PathBuf {
    pushed(installed)
}

/// The made skill called `name` taken off the lamp (`crate::made_clash`'s
/// replace, once the manage helper removed it): dropped from the index,
/// its package with it, so it is never told as on again.
pub fn forget_named(directory: &Path, name: &str) {
    if let Err(error) = forget_named_checked(directory, name) {
        eprintln!("lamp-voice: a replaced made skill wasn't dropped from the index: {error}");
    }
}

/// [`forget_named`], saying why when the index could not be written (a
/// made skill removed by voice, `crate::made_remove::removed`).
pub fn forget_named_checked(directory: &Path, name: &str) -> Result<(), String> {
    forget_others(directory, name, "").map_err(|error| error.to_string())
}

/// What the folder `name` in the skills folder went on as: the SHA-256 of
/// its package (`.package.json`, written by the manage helper's install);
/// `Ok(None)` when no such folder is there, `Err` when it is there but says
/// no package.
pub(crate) fn went_on_as(keeping: &Keeping, name: &str) -> Result<Option<String>, ()> {
    let folder = keeping.installed.join(name);
    if !folder.is_dir() {
        return Ok(None);
    }
    fs::read(folder.join(".package.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|record| record["sha256"].as_str().map(str::to_owned))
        .map(Some)
        .ok_or(())
}

/// The kept skills marked on whose folder is no longer on the lamp
/// ([`went_on_as`]), dropped from the index with their packages
/// ([`forget_named_checked`]): `lamp-skills remove` takes a made skill off
/// and says nothing here, so its name was taken for good and it was still
/// told as on (#7100). One whose folder holds another package is left: its
/// read-back says it changed ([`crate::make_skill_local::changed_since_made`]).
pub fn drop_gone(keeping: &Keeping) {
    for entry in index(&keeping.directory) {
        let Some(name) = entry["name"].as_str().filter(|_| entry["on"] == true) else {
            continue;
        };
        if went_on_as(keeping, name) != Ok(None) {
            continue;
        }
        match forget_named_checked(&keeping.directory, name) {
            Ok(()) => eprintln!(
                "lamp-voice: a made skill is no longer on the lamp: dropped from the made skills: {name}"
            ),
            Err(error) => eprintln!(
                "lamp-voice: a made skill no longer on the lamp is still listed among the made skills: {error}"
            ),
        }
    }
}

/// The made skill `sha256`, kept and not on, dropped from the index, its
/// package with it unless another entry names it (`crate::made_clash`'s
/// cancel, or a clash never answered): never told as made and off.
pub fn forget_unput(directory: &Path, sha256: &str) {
    index_locked(directory, || {
        let (gone, entries): (Vec<Value>, Vec<Value>) = index(directory)
            .into_iter()
            .partition(|entry| entry["sha256"] == sha256 && entry["on"] != true);
        if gone.is_empty() {
            return;
        }
        if let Err(error) = write_index(directory, &entries) {
            eprintln!("lamp-voice: a made skill not put on wasn't dropped from the index: {error}");
            return;
        }
        drop_packages(directory, gone, &entries);
    })
}

/// Drop from the index every kept skill called `name` but the one from
/// `from`, their packages with them.
fn forget_others(directory: &Path, name: &str, from: &str) -> io::Result<()> {
    index_locked(directory, || {
        let (gone, entries): (Vec<Value>, Vec<Value>) = index(directory)
            .into_iter()
            .partition(|entry| entry["name"] == name && entry["from"] != from);
        if gone.is_empty() {
            return Ok(());
        }
        write_index(directory, &entries)?;
        drop_packages(directory, gone, &entries);
        Ok(())
    })
}

/// The package files an index entry names: its own, and a changed skill's
/// old one kept to be put back (its `old`, `crate::made_change`).
pub(crate) fn packages_named(entry: &Value) -> impl Iterator<Item = &str> {
    [&entry["package"], &entry["old"]["package"]]
        .into_iter()
        .filter_map(Value::as_str)
}

/// The packages of the index entries `gone`, a changed one's kept old one
/// too, each unless one of `entries`, still kept, names it.
fn drop_packages(directory: &Path, gone: Vec<Value>, entries: &[Value]) {
    for entry in gone {
        // The same words make the same package: kept while one still names it.
        for package in packages_named(&entry).filter(|package| {
            !package.is_empty()
                && !package.contains('/')
                && !package.starts_with('.')
                && !entries
                    .iter()
                    .any(|kept| packages_named(kept).any(|named| named == *package))
        }) {
            let _ = fs::remove_file(directory.join(package));
        }
    }
}

/// Where made skills are kept, the program that checks them, and the
/// manage helper's socket that puts a kept one on ([`put_on`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keeping {
    pub directory: PathBuf,
    pub program: PathBuf,
    pub manage: PathBuf,
    /// The lamp's installed skills (`crate::skill_words::INSTALLED`): a
    /// made skill's name is never one of theirs ([`free_name`]).
    pub installed: PathBuf,
}

/// Whether the switch is on in this process's environment: the
/// coordinator's, which systemd gives it, and the second worker's, which
/// is given it (`process::worker_command`).
pub fn from_environment() -> bool {
    std::env::var(ENVIRONMENT).ok().as_deref() == Some("on")
}

impl Keeping {
    /// The product's, with the switch on in this process's environment
    /// ([`from_environment`]).
    pub fn from_environment() -> Option<Self> {
        Self::when(from_environment())
    }

    /// The product's, if `on`.
    pub fn when(on: bool) -> Option<Self> {
        on.then(|| Self {
            directory: PathBuf::from(DIRECTORY),
            program: PathBuf::from(PROGRAM),
            manage: PathBuf::from(MANAGE_SOCKET),
            installed: PathBuf::from(crate::skill_words::INSTALLED),
        })
    }
}

/// A made skill, checked and kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub name: String,
    pub version: String,
    /// The package's SHA-256, lowercase hex: what the manage helper puts
    /// on, those bytes alone.
    pub sha256: String,
    pub description: String,
    pub uses: Uses,
    pub package: PathBuf,
}

/// Take a made skill from the model's `answer` (`cut`: the answer was cut
/// before it came here), hold it to the cap, check and pack it with
/// `lamp-skills pack`, and keep the package, at most [`KEPT_MOST`]. The
/// answer made as `from` (`local:…`) is kept once: asked again,
/// the kept one is given back.
pub fn keep(answer: &str, cut: bool, from: &str, keeping: &Keeping) -> Result<Made, Refused> {
    keep_asked(answer, cut, from, keeping, &Asked::default())
}

/// The person's request a skill is made from, as [`keep_asked`] holds it
/// to: its words, and each linked service's code and account (a write's
/// own address, #6066).
#[derive(Clone, Debug, Default)]
pub struct Asked<'a> {
    pub request: &'a str,
    pub own: Vec<(String, String)>,
    /// The line heard for a make by voice, the person's own words: a
    /// write's words and recipients are held to it, never to the model's
    /// `request` argument, which may carry a read's (App Only's P1 on
    /// #6142). `None` for the app's typed ask, held to `request`.
    pub heard: Option<&'a str>,
    /// The judge of a voice make with no word of the ask (#7621): none for
    /// the app's.
    pub judge: Option<Judge<'a>>,
    /// The engine whose answer this is ([`MadeWith`]), written on the card
    /// and in the index always (#8157).
    pub made_with: MadeWith,
    /// The name the person gave the skill as they asked for it ("called
    /// evening rate", #7911), as the voice's model read it from their
    /// words: the made skill's name ([`given_name`]), DeepSeek's or the agent's answer alike.
    /// `None` when they gave none: the maker's own name stands.
    pub named: Option<&'a str>,
}

/// [`keep`], with the person's request: the times of day it named
/// ([`asked_windows`]), so a `during` within one runs as said, at night
/// too, with no quiet hours and any other keeps the night quiet; and a
/// write held to its words ([`write_from_request`], #6066).
pub fn keep_asked(
    answer: &str,
    cut: bool,
    from: &str,
    keeping: &Keeping,
    request: &Asked<'_>,
) -> Result<Made, Refused> {
    let asked = &asked_windows(request.request)[..];
    let unkept = |why: io::Error| {
        eprintln!("lamp-voice: a made skill was not kept: {why}");
        Refused::new(NOT_KEPT_HERE)
    };
    ensure_private(&keeping.directory).map_err(unkept)?;
    drop_unfinished(&keeping.directory);
    if let Some(made) = kept(&keeping.directory, from) {
        return Ok(made);
    }
    if cut {
        return Err(Refused::new(MODEL_CUT_OFF));
    }
    let mut files = files(answer)?;
    // A made skill the judge says isn't what was asked (#7621, its switch
    // on): refused before a said start returns, so nothing is kept or put
    // on, with no repair.
    if judged_unrelated(&files, request) {
        return Err(Refused(UNRELATED.into(), None));
    }
    // A `do.task` running the agent's path is the agent's only with the
    // lamp's own script there, byte for byte (El's P2 on #7261).
    let _agent_script = AgentScript::set(agent_script_only(&files.scripts));
    // A light's colour under another name of one it has, and a said start
    // beside the asks that start it (#10046): one text read from here on.
    // The person's one-word phrase kept as the lamp's two-word one (Leo,
    // 10 Dec), its asks lifted to the top first.
    let line = request.heard.unwrap_or(request.request);
    for (_, show) in &mut files.shows {
        *show = show_colour_named(show);
    }
    let name = card_name(&files.card).unwrap_or_default();
    files.toml = one_word_asks_kept(
        &said_beside_asks_taken(&colour_named(&asks_lifted(&files.toml))),
        line,
        &|ask| ask_taken(&keeping.installed, &keeping.directory, &name, ask).is_some(),
    );
    // A start said to the lamp (#6526), only with its switch: kept as a
    // function the voice picks, never a trigger on what the room says.
    // Off, a `[said]` goes on below and is refused as any part a made
    // skill can't have.
    if said_on()
        && let Some(said) = said_asked(&files.toml)?
    {
        return keep_said(
            &said,
            &files,
            from,
            keeping,
            (request.named, request.made_with),
        );
    }
    // A getting up's wait, which [`tidied`] takes out: said with what it
    // does, never dropped without a word (App Only's P2 on #6249).
    let waited = dropped_wait(&files.toml);
    let blinked = blink_gapped(&files.toml);
    // A say's pace set, never refused (#6062): the text checked, said and
    // packed is the paced one.
    // A repeat in the request's words, or the heard line's (read with
    // [`LOOSE_ENVIRONMENT`] on alone).
    let repeat = repeat_asked(request.request).or_else(|| request.heard.and_then(repeat_asked));
    let limits = limits_asked(request.request);
    // A say in a form `pack` takes made the voice's own (#8514), before
    // it is paced and checked: one journal line naming the skill and what
    // changed, never its words.
    let (plain, done) = say_made_plain(&files.toml);
    if let Some(line) = done.journal_line(&card_name(&files.card).unwrap_or_default()) {
        eprintln!("{line}");
    }
    files.toml = paced_for(&plain, asked, limits, repeat);
    let waited = waited.filter(|_| dropped_wait(&files.toml).is_none());
    // A blink's gap, which [`tidied`] takes out: the blinking said as left
    // out, with whatever else the model left out.
    if blinked
        && !blink_gapped(&files.toml)
        && !files
            .left_out
            .as_deref()
            .is_some_and(|what| what.to_lowercase().contains("blink"))
    {
        files.left_out = Some(match files.left_out.take() {
            Some(what) => cut_chars(&format!("blinking, {what}"), MOST_CANNOT_CHARS),
            None => "blinking".to_owned(),
        });
    }
    // The person's own words for its start (#8451): their whole phrase,
    // found after a say or a hear, that breaks a rule no writer can change
    // is said at once, with no repair; the rest held to their line, an ask
    // that doesn't start their phrase needing two words of its own.
    if let Some(refused) = their_ask_refused(&files.toml, line) {
        return Err(refused);
    }
    let (_, uses) = capped(&files.toml)?;
    asks_heard(&files.toml, line)?;
    // A say that only tells the person to do what they asked the lamp to
    // do is no skill of it (lamp-9adf, 12 Nov 18:10): refused with its
    // lines, so it is repaired or goes to the lamp's agent.
    let words = match request.heard {
        Some(heard) => format!("{} {heard}", request.request),
        None => request.request.to_owned(),
    };
    if let Some((text, verb)) = echoes_the_ask(&files.toml, &words) {
        eprintln!("lamp-voice: a made skill was not kept: its say tells the person to {verb}");
        return Err(Refused(
            ECHOES_THE_ASK.into(),
            Some(format!(
                "say \"{text}\" tells the person to {verb}, which the request asks the skill \
                 to do: no step does it, so answer one line, {CANNOT} and one short sentence"
            )),
        ));
    }
    // Its code only with a task step to run it, and that step's file one
    // it wrote (#6307).
    code_matches(&files, &uses)?;
    // Each .py it wrote Python that parses, before its check and its
    // say-back (#6749 E): one that doesn't goes to a repair.
    scripts_parse(&files.scripts)?;
    // A skill a time, an event or a repeat starts tells the person only
    // through the lamp's told answer (#8610): refused here, before its
    // check and its try, so its code never speaks during the make; the
    // repair is told to print instead.
    // `told_only` journals why (the Reviewer-lead's P3 on #8688).
    told_only(&files.toml)?;
    // The lamp's agent never keeps a timed fixed say with what it says
    // left out (El's P2 on #8732): refused with a repair that tells it the
    // task step, as DeepSeek's first answer is held for the agent
    // ([`says_fixed_with_left_out`]). DeepSeek's own, with no agent to
    // write it, is kept as before.
    if request.made_with != MadeWith::DeepSeek
        && let Some(note) = value_left_out_of(&files, &words)
    {
        eprintln!(
            "lamp-voice: a made skill was not kept: the agent's fixed say has what it says left \
             out"
        );
        return Err(Refused(
            VALUE_LEFT_OUT_HELD.into(),
            Some(value_left_out_told(&note)),
        ));
    }
    // A skill the lamp's agent made with code says what it uses, where its
    // result is and what it answers (#8157): never a built-in, Store or
    // pushed skill's, nor the lamp's own model's.
    // The lamp's own one-line agent script (a task the lamp drafted for
    // the agent, [`agent_script_only`]) is no code the agent wrote.
    if request.made_with != MadeWith::DeepSeek
        && !files.scripts.is_empty()
        && !agent_script_only(&files.scripts)
    {
        sections_held(&files.card)?;
    }
    // Each light show played by a step and held to its form (#7245).
    shows_held(&files.toml, &files.shows)?;
    // A say that claims a file or a note its code never keeps (#7245),
    // with the notes switch alone: off, the check is as before.
    if notes_on()
        && let Some(text) = promises_a_file_to_open(&files.toml)
    {
        eprintln!("lamp-voice: a made skill was not kept: it promises a file to open");
        return Err(Refused(
            CLAIMS_A_FILE.into(),
            Some(format!(
                "\"{text}\" promises a file the person can open, but a note is kept by the \
                 skill and read back by it: say what it keeps and when it reads it back"
            )),
        ));
    }
    if notes_on()
        && let Some(text) = claims_a_file(&files.toml, &files.scripts)
    {
        eprintln!("lamp-voice: a made skill was not kept: its say claims a file no step writes");
        return Err(Refused(
            CLAIMS_A_FILE.into(),
            Some(format!(
                "say \"{text}\" claims a file or a note, but no code keeps one: keep it with \
                 await lamp.notes.set(key, value) in a task step's code (grant notes), or answer \
                 one line, {CANNOT} and one short sentence"
            )),
        ));
    }
    // A write's words and recipients are the request's own (#6066): the
    // heard line's, for a make by voice.
    if !uses.writes.is_empty() {
        let words = request.heard.unwrap_or(request.request);
        write_from_request(&files.toml, words, &request.own)?;
    }
    let ending = Ending {
        files: &files,
        waited: waited.as_deref(),
        asked,
        limits,
        // Who wrote it, always (#8157): the agent that ran the make
        // (OpenClaw or Hermes, as the tasks part named it) or the lamp's
        // own model; `made_by` stays who asked.
        made_with: Some(request.made_with),
        from,
        keeping,
        named: request.named,
    };
    let made = ending.checked_and_kept(&files.toml, &[]);
    // Loosened ([`LOOSE_ENVIRONMENT`]): what the check refused is left out
    // and told, before any repair, and refused only when nothing is left.
    // Never a skill that writes: its content is said whole for its yes.
    match &made {
        Err(Refused(why, Some(_)))
            if why == NOT_PASSED
                && loose_on()
                && uses.writes.is_empty()
                && files.scripts.is_empty() =>
        {
            match loosened(&files.toml, &files.card, from, keeping) {
                Some((toml, out)) => ending.checked_and_kept(&toml, &out),
                None => made,
            }
        }
        _ => made,
    }
}

/// What [`keep_asked`] ends with, for the answer's `skill.toml` or the one
/// [`loosened`] gives.
struct Ending<'a> {
    files: &'a Files,
    waited: Option<&'a str>,
    asked: &'a [(u32, u32)],
    /// Whether the request asked for limits ([`limits_asked`]), marked on
    /// its card ([`LIMITS_ASKED`]).
    limits: bool,
    /// Who made it ([`MADE_WITH`]), always (#8157).
    made_with: Option<MadeWith>,
    from: &'a str,
    keeping: &'a Keeping,
    /// The name the person gave it ([`Asked::named`]).
    named: Option<&'a str>,
}

impl Ending<'_> {
    /// `toml` held to the cap, said plainly with what was `left` out
    /// ([`left_out_said`]), checked, packed and kept.
    fn checked_and_kept(&self, toml: &str, left: &[String]) -> Result<Made, Refused> {
        let Self {
            files,
            waited,
            asked,
            limits,
            made_with,
            from,
            keeping,
            named,
        } = *self;
        let (version, uses) = capped(toml)?;
        // Said only once the check has passed: its lines, which name the
        // field, go to a repair before these do.
        let said = said_mannered(toml, asked).map(|does| {
            let does = match waited {
                Some(wait) => format!("{does} {}", cant_wait(wait)),
                None => does,
            };
            let does = match &files.left_out {
                Some(what) => format!("{does} {}", left_out(what)),
                None => does,
            };
            match left {
                [] => does,
                left => format!("{does} {}", left_out_said(left)),
            }
        });
        // A dim or `relative` light [`plainly`] refused is one the check
        // refuses too, as it says them alike: its plain hint ([`LIGHT_PART`])
        // goes to the repair first, not the check's own words (lamp-9adf, 11
        // Nov 05:34: three repairs told only "relative takes only for and a
        // breathe pattern" never wrote one the check took).
        // A body step's alike (`BODY_PART`, lamp-74ff, 11 Nov 09:48), a
        // colour's and a step with more than one kind (lamp-9adf, 11 Nov
        // 10:01): [`hinted_first`].
        if let Err(refused) = &said
            && refused.1.as_deref().is_some_and(hinted_first)
        {
            return Err(refused.clone());
        }
        let (name, marked) = card_asked(
            &files.card,
            said.as_deref().unwrap_or_default(),
            Maker::of(from),
            limits,
            made_with,
        )?;
        // The name the person gave it, DeepSeek's or the agent's (#7911).
        let (name, marked) = named_as_given(name, marked, named, MOST_NAME_BYTES);
        // A name a skill on the lamp has already (a factory reset keeps the
        // lamp's own, welcome-back among them): the first free one, or "you
        // already have that skill" for the person's own of the same words.
        let free = free_name(
            keeping,
            &keeping.installed,
            &name,
            &made_words(toml, &[&files.scripts[..], &files.shows[..]].concat()),
            MOST_NAME_BYTES,
        )?;
        // Its own words, never another skill's (`LAMP_MADE_SKILL_ASKS`):
        // said to the person, never repaired, the words being theirs. With
        // `LAMP_MAKE_NO_ASKS`, a plain voice make's words that would start
        // the person's own made skills on the lamp are kept, for the make
        // to replace those on the owner's ask or refuse as before
        // (`make_skill_local::made_no_asks`, #7828's fix 3).
        let spare = if crate::make_no_asks::on()
            && Maker::of(from) == Maker::Voice
            && uses.writes.is_empty()
            && !uses.code
            && !uses.agent_task
            && files.scripts.is_empty()
        {
            own_on(&keeping.directory)
        } else {
            BTreeSet::new()
        };
        match asks_taken_sparing(&keeping.installed, &keeping.directory, &free, toml, &spare) {
            Err(why) => {
                eprintln!("lamp-voice: a made skill was not made: its words start another skill");
                return Err(Refused::new(why));
            }
            Ok(spared) if !spared.is_empty() => eprintln!(
                "lamp-voice: a made skill's words start {} skill(s) the person made: kept, to replace them on the owner's ask (LAMP_MAKE_NO_ASKS)",
                spared.len()
            ),
            Ok(_) => {}
        }
        let marked = if free == name {
            marked
        } else {
            renamed_card(&marked, &free)
        };
        packed_and_kept(
            keeping,
            from,
            Card {
                toml,
                name: free,
                marked,
                version,
                uses,
                scripts: &files.scripts,
                shows: &files.shows,
            },
            said,
            false,
        )
    }
}

/// The most checks [`loosened`] runs for one skill.
const MOST_LOOSE_TRIALS: usize = 32;
/// The most time [`loosened`] takes, its checks together: well within a
/// make's, and far shorter than one repair by the model.
const LOOSE_WITHIN: Duration = Duration::from_secs(6);
/// How often [`loosened`] looks whether a check has ended.
const LOOSE_POLL: Duration = Duration::from_millis(5);

/// One part [`loosened`] may leave out of a made skill: a key of a step or
/// a whole step, never its last step, a read or a write. Never a key of its
/// trigger, nor a key inside a step that sends or writes, or uses the
/// camera or the microphone ([`named_exactly`]): what the check refuses
/// there stays refused, as before (Heron's P2 on #6437).
/// Keys that say when a part runs, never taken out alone by [`loosened`]
/// (the Reviewer-lead's P3 on #6437): a step's guards (`on`, `if_choice`,
/// `after`) and every trigger key, wherever they are written. Whole steps
/// may still go.
const GUARD_KEYS: [&str; 12] = [
    "on",
    "if_choice",
    "after",
    "equals",
    "above",
    "below",
    "field",
    "days",
    "when",
    "cooldown",
    "rearm",
    "during",
];

#[derive(Clone, Debug, PartialEq, Eq)]
enum Loose {
    /// A key of a step's kind: `light = { out = true, for = "1s" }`'s `for`.
    KindKey {
        step: usize,
        kind: String,
        key: String,
    },
    /// One kind of a step with more than one: `{ light = …, body = … }`'s
    /// `body`.
    StepKind { step: usize, kind: String },
    /// A whole `[[do]]` step.
    Step(usize),
}

impl Loose {
    /// Every part of `table` that may be left out, keys first, then whole
    /// steps.
    fn of(table: &toml::Table) -> Vec<Self> {
        let steps: &[toml::Value] = table
            .get("do")
            .and_then(toml::Value::as_array)
            .map_or(&[], Vec::as_slice);
        let open = |step: &toml::Value| {
            step.as_table()
                .filter(|step| !step.contains_key("write") && !step.contains_key("read"))
                .cloned()
        };
        let mut parts = Vec::new();
        for (index, whole) in steps.iter().enumerate() {
            let Some(step) = open(whole) else {
                continue;
            };
            // Its keys only when nothing in it must be named exactly: a
            // look's `for` never goes alone. A guard never goes alone
            // either ([`GUARD_KEYS`]): the step would run where it didn't.
            let kinds: Vec<&String> = step
                .keys()
                .filter(|kind| !GUARD_KEYS.contains(&kind.as_str()))
                .collect();
            if !named_exactly(whole) {
                for kind in &kinds {
                    let keys = step[kind.as_str()]
                        .as_table()
                        .into_iter()
                        .flat_map(toml::Table::keys)
                        .filter(|key| !GUARD_KEYS.contains(&key.as_str()));
                    for key in keys {
                        parts.push(Self::KindKey {
                            step: index,
                            kind: (*kind).clone(),
                            key: key.clone(),
                        });
                    }
                }
            }
            if kinds.len() > 1 {
                for kind in kinds {
                    parts.push(Self::StepKind {
                        step: index,
                        kind: kind.clone(),
                    });
                }
            }
        }
        if steps.len() > 1 {
            for (index, step) in steps.iter().enumerate() {
                if open(step).is_some() {
                    parts.push(Self::Step(index));
                }
            }
        }
        parts
    }

    /// Whether the check's `words` name this part: its key, or for a whole
    /// step one of its kinds.
    fn named_in(&self, words: &str, table: &toml::Table) -> bool {
        match self {
            Self::KindKey { key, .. } => word_in(words, key),
            Self::StepKind { kind, .. } => word_in(words, kind),
            Self::Step(index) => step_at(table, *index)
                .and_then(toml::Value::as_table)
                .is_some_and(|step| step.keys().any(|kind| word_in(words, kind))),
        }
    }

    /// `text` with this part taken out, and the table it then reads as.
    fn taken_out(&self, text: &str, table: &toml::Table) -> Option<(String, toml::Table)> {
        match self {
            Self::KindKey { step, kind, key } => field_taken_out(
                text,
                table,
                &|table| {
                    table
                        .get_mut("do")?
                        .as_array_mut()?
                        .get_mut(*step)?
                        .get_mut(kind.as_str())?
                        .as_table_mut()
                },
                key,
            ),
            Self::StepKind { step, kind } => field_taken_out(
                text,
                table,
                &|table| {
                    table
                        .get_mut("do")?
                        .as_array_mut()?
                        .get_mut(*step)?
                        .as_table_mut()
                },
                kind,
            ),
            Self::Step(step) => step_taken_out(text, table, *step),
        }
    }

    /// The part for the journal: its keys and place, never a value.
    fn journaled(&self) -> String {
        match self {
            Self::KindKey { step, kind, key } => {
                format!("[[do]] step {}, its {kind}'s {key}", step + 1)
            }
            Self::StepKind { step, kind } => format!("[[do]] step {}, its {kind}", step + 1),
            Self::Step(step) => format!("[[do]] step {}", step + 1),
        }
    }

    /// The part in plain words, for "Left out: …" ([`left_out_said`]),
    /// from `table` as it was before it was taken out.
    fn said(&self, table: &toml::Table) -> String {
        // General words, or its own for a send, the camera or the
        // microphone ([`named_exactly`]).
        let does = |step: Option<&toml::Value>| {
            step.and_then(|step| general_step(step).or_else(|| step_plainly(step)))
                .unwrap_or_else(|| "does something".to_owned())
        };
        match self {
            Self::KindKey { step, key, .. } => format!(
                "{} in a step that {}",
                key_said(key),
                does(step_at(table, *step))
            ),
            Self::StepKind { step, kind } => {
                let kind_alone = step_at(table, *step)
                    .and_then(|step| step.get(kind.as_str()))
                    .map(|value| {
                        let mut alone = toml::Table::new();
                        alone.insert(kind.clone(), value.clone());
                        toml::Value::Table(alone)
                    });
                format!("that one step also {}", does(kind_alone.as_ref()))
            }
            Self::Step(step) => format!("a step that {}", does(step_at(table, *step))),
        }
    }
}

/// A step's key in plain words, for [`Loose::said`].
fn key_said(key: &str) -> String {
    match key {
        "for" => "how long it lasts".to_owned(),
        "over" => "how slowly it changes".to_owned(),
        "until" => "when it ends".to_owned(),
        "level" => "its brightness".to_owned(),
        "dim" => "its dimming".to_owned(),
        "out" => "turning the light off".to_owned(),
        key => format!("its {}", key.replace('_', " ")),
    }
}

/// The `index`th `[[do]]` step of `table`.
fn step_at(table: &toml::Table, index: usize) -> Option<&toml::Value> {
    table.get("do")?.as_array()?.get(index)
}

/// Whether `words` name `key` as a word of its own: "for" in "out takes no
/// colour, dim, level, for, pattern", never in "before".
fn word_in(words: &str, key: &str) -> bool {
    let inside = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    words.match_indices(key).any(|(at, _)| {
        !inside(words[..at].chars().next_back()) && !inside(words[at + key.len()..].chars().next())
    })
}

/// What [`keep_asked`] adds to the say-back of a skill [`loosened`]: "Left
/// out: how long it lasts in a step that changes the light."
fn left_out_said(left: &[String]) -> String {
    format!("Left out: {}.", and_list(left))
}

/// The check's words, comparable from one trial to the next: the folder
/// replaced, a TOML error's quoted source and every digit (its line and
/// column) left out.
fn check_words(words: &str, folder: &Path) -> String {
    words
        .replace(&*folder.to_string_lossy(), "<folder>")
        .lines()
        .map(str::trim)
        .filter(|line| {
            !line.is_empty()
                && !line.starts_with('|')
                && !line.starts_with(|c: char| c.is_ascii_digit())
        })
        .map(|line| {
            line.chars()
                .filter(|c| !c.is_ascii_digit())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" / ")
}

/// A made skill's `skill.toml` the check refused, with what it refuses left
/// out (the owner's ask on the Queue, #6059, with [`LOOSE_ENVIRONMENT`]
/// on): driven by `lamp-skills pack`'s own refusal, as #6425 takes out a
/// blink's gap. Each part that may go ([`Loose::of`]: a key of a step, then
/// a whole step; never a trigger's key) is tried out of the skill, those the
/// check's words name first. One the check then passes is taken, and the
/// skill with it; one the check's words name whose taking changes its
/// refusal is taken and the next refusal followed. Each is told in plain
/// words, and journaled by its keys alone. None when nothing that may go
/// lets it pass, within [`MOST_LOOSE_TRIALS`] and [`LOOSE_WITHIN`]: the
/// refusal stands, for a repair. The cap ([`capped`]) holds each try.
fn loosened(
    toml: &str,
    card_text: &str,
    from: &str,
    keeping: &Keeping,
) -> Option<(String, Vec<String>)> {
    let began = Instant::now();
    let (name, marked) = card(card_text, "A skill made here.", Maker::of(from)).ok()?;
    static LOOSENING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let work = keeping.directory.join(format!(
        ".loosening-{}-{}",
        std::process::id(),
        LOOSENING.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&work);
    let folder = work.join("skill").join(&name);
    let out = work.join("out");
    let ready =
        fs::create_dir_all(&folder).and_then(|()| fs::write(folder.join("SKILL.md"), &marked));
    // Some(None): passed; Some(Some(words)): refused with them; None: not
    // checked.
    let trial = |text: &str| -> Option<Option<String>> {
        fs::write(folder.join("skill.toml"), text).ok()?;
        let _ = fs::remove_dir_all(&out);
        fs::create_dir_all(&out).ok()?;
        match run_pack(&keeping.program, &folder, &out, LOOSE_POLL) {
            Ok(None) => Some(None),
            Ok(Some((_, words))) => Some(Some(check_words(&words, &folder))),
            Err(_) => None,
        }
    };
    let loosened = ready.ok().and_then(|()| {
        let mut text = toml.to_owned();
        let mut table: toml::Table = toml::from_str(toml).ok()?;
        let mut words = trial(&text)??;
        let mut trials = 1;
        let mut left = Vec::new();
        loop {
            let parts = Loose::of(&table);
            let (named, others): (Vec<Loose>, Vec<Loose>) = parts
                .into_iter()
                .partition(|part| part.named_in(&words, &table));
            let mut moved = false;
            for (part, named) in named
                .into_iter()
                .map(|part| (part, true))
                .chain(others.into_iter().map(|part| (part, false)))
            {
                if trials >= MOST_LOOSE_TRIALS || began.elapsed() > LOOSE_WITHIN {
                    return None;
                }
                let Some((cut, _)) = part.taken_out(&text, &table) else {
                    continue;
                };
                // Its voice asked with nothing left to say is taken out
                // too ([`tidied`]), as the cap holds it.
                let cut = tidied(&cut);
                let Ok(cut_table) = toml::from_str::<toml::Table>(&cut) else {
                    continue;
                };
                if capped(&cut).is_err() {
                    continue;
                }
                trials += 1;
                let next = trial(&cut)?;
                if next.as_ref().is_some_and(|next| !named || *next == words) {
                    continue;
                }
                eprintln!(
                    "lamp-voice: a made skill loosened: left out {}",
                    part.journaled()
                );
                left.push(part.said(&table));
                (text, table) = (cut, cut_table);
                match next {
                    None => return Some((text, left)),
                    Some(next) => words = next,
                }
                moved = true;
                break;
            }
            if !moved {
                return None;
            }
        }
    });
    let _ = fs::remove_dir_all(&work);
    loosened
}

/// The most of a made skill's name, as `lamp-skills` holds a skill's.
const MOST_NAME_BYTES: usize = 64;

/// A made skill's words as [`free_name`] and [`remember`] know them: its
/// `skill.toml`, and with code of its own (#6307) each script's path and
/// text after it, so a changed script is never "you already have that
/// skill" but another skill.
fn made_words(toml: &str, scripts: &[(String, String)]) -> String {
    let mut words = toml.to_owned();
    for (path, text) in scripts {
        words.push_str(&format!("\n```{path}\n{text}```\n"));
    }
    words
}

/// What the person hears when the skill asked for is their own made one,
/// on the lamp already with the same `skill.toml` ([`free_name`]): never a
/// twin of it.
pub const ALREADY_HAVE: &str = "You already have that skill:";

/// [`ALREADY_HAVE`] with the skill's spoken name, and that it is on.
pub fn already_have_line(name: &str) -> String {
    format!("{ALREADY_HAVE} {}. It's on.", spoken_name(name))
}

/// Whether a skill called `name` is on the lamp already: installed in
/// `installed`, pushed beside it, or kept here and put on. One kept here
/// and not on is no skill on the lamp: a newer one of its name takes its
/// place, as [`remember`] and [`forget_others`] keep it (Seventh's P2 on
/// #5072).
fn name_taken(keeping: &Keeping, installed: &Path, name: &str) -> bool {
    installed.join(name).exists()
        || pushed(installed).join(name).exists()
        || index(&keeping.directory)
            .iter()
            .any(|entry| entry["name"] == name && entry["on"] == true)
}

/// Whether the skill called `name` on the lamp is the person's own made
/// one with the same `toml`: installed here with `made: here` and that
/// `skill.toml`, or kept here, on, with that `skill.toml`'s SHA-256.
fn same_made_on(keeping: &Keeping, installed: &Path, name: &str, toml: &str) -> bool {
    let there = installed.join(name);
    let installed_same = fs::read_to_string(there.join("SKILL.md"))
        .is_ok_and(|card| card.lines().any(|line| line.trim() == "made: here"))
        && fs::read_to_string(there.join("skill.toml")).is_ok_and(|kept| kept == toml);
    let sha256 = hex(&Sha256::digest(toml.as_bytes()));
    installed_same
        || index(&keeping.directory).iter().any(|entry| {
            entry["name"] == name && entry["on"] == true && entry["toml_sha256"] == sha256
        })
}

/// A made skill's name, free on the lamp (owner, 11 Nov: makes failed
/// again and again on "a skill called welcome back is already on the
/// lamp", a factory reset keeping the lamp's own skills): `name` when no
/// skill on the lamp has it ([`name_taken`]); else, when the one that has
/// it is the person's own made skill of the same `toml`, "you already have
/// that skill" ([`already_have_line`]), never a twin; else the first of
/// `name-2`, `name-3`, … that is free (or, of the same words, already
/// had), its stem cut so it is at most `most` bytes and a skill's name.
fn free_name(
    keeping: &Keeping,
    installed: &Path,
    name: &str,
    toml: &str,
    most: usize,
) -> Result<String, Refused> {
    // A change to a skill the person made (`crate::made_change`): kept
    // under that skill's own name, to replace it in place once it is on;
    // the same words as it is are "you already have that skill".
    if let Some(change) = change_as() {
        if same_made_on(keeping, installed, &change.name, toml) {
            return Err(Refused::new(already_have_line(&change.name)));
        }
        return Ok(change.name);
    }
    drop_gone(keeping);
    if !name_taken(keeping, installed, name) {
        return Ok(name.to_owned());
    }
    if same_made_on(keeping, installed, name, toml) {
        eprintln!("lamp-voice: a made skill is the person's own {name}, on already");
        return Err(Refused::new(already_have_line(name)));
    }
    for number in 2..=MOST_NAME_TRIES {
        let suffix = format!("-{number}");
        let stem = cut_bytes(name, most.saturating_sub(suffix.len())).trim_end_matches('-');
        if stem.is_empty() {
            break;
        }
        let free = format!("{stem}{suffix}");
        if !name_taken(keeping, installed, &free) {
            eprintln!("lamp-voice: a made skill's name {name} is taken: made as {free}");
            return Ok(free);
        }
        // One made before under a number, of the same words.
        if same_made_on(keeping, installed, &free, toml) {
            eprintln!("lamp-voice: a made skill is the person's own {free}, on already");
            return Err(Refused::new(already_have_line(&free)));
        }
    }
    Err(Refused::new(format!(
        "{NAME_TAKEN_HEAD}{} is already on the lamp",
        spoken_name(name)
    )))
}

/// The most numbers [`free_name`] tries after a taken name.
const MOST_NAME_TRIES: u32 = 99;

/// The skill the person made that a make on this thread changes
/// (`crate::made_change`): its name, its package's SHA-256, and whether it
/// was turned off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChangeOf {
    pub name: String,
    pub sha256: String,
    pub was_off: bool,
}

std::thread_local! {
    /// [`ChangeAs`]'s skill, while its make runs on this thread.
    static CHANGE_AS: std::cell::RefCell<Option<ChangeOf>> = const { std::cell::RefCell::new(None) };
}

/// The skill a make on this thread changes ([`ChangeAs`]), if any.
pub(crate) fn change_as() -> Option<ChangeOf> {
    CHANGE_AS.with(|change| change.borrow().clone())
}

/// While held, a skill kept on this thread takes the changed skill's name
/// ([`free_name`], never `name-2`), and its index entry says which one it
/// changes (`"changes"`), so that one is kept under its `old` once it is on
/// ([`put_on_within`]).
pub(crate) struct ChangeAs;

impl ChangeAs {
    pub(crate) fn set(change: ChangeOf) -> Self {
        CHANGE_AS.with(|kept| *kept.borrow_mut() = Some(change));
        Self
    }
}

impl Drop for ChangeAs {
    fn drop(&mut self) {
        CHANGE_AS.with(|kept| *kept.borrow_mut() = None);
    }
}

/// A changed skill's new entry (`new`) on: the entry it changes (its
/// `"changes"`) taken out of `entries` and kept under its `old`, with when
/// and whether it was off, for `crate::made_change::put_back`. An older
/// version that one kept is let go: given back, so its package is deleted
/// once the index is written ([`drop_packages`], Twelve's P2 3 on #8008).
fn changed_in_place(entries: &mut Vec<Value>, sha256: &str, now_unix_ms: u64) -> Vec<Value> {
    let Some(at) = entries.iter().position(|entry| entry["sha256"] == sha256) else {
        return Vec::new();
    };
    let Some(change) = entries[at]
        .as_object_mut()
        .and_then(|entry| entry.remove("changes"))
    else {
        return Vec::new();
    };
    let Some(old_at) = entries
        .iter()
        .position(|entry| entry["sha256"] == change["sha256"] && entry["sha256"] != sha256)
    else {
        return Vec::new();
    };
    let mut old = entries.remove(old_at);
    // An older version kept already goes: one undo, of the latest change.
    let gone: Vec<Value> = old
        .as_object_mut()
        .and_then(|object| object.remove("old"))
        .into_iter()
        .collect();
    old["replaced_at_ms"] = json!(now_unix_ms);
    old["was_off"] = json!(change["was_off"] == true);
    let at = if old_at < at { at - 1 } else { at };
    entries[at]["changed_from"] = change["sha256"].clone();
    entries[at]["old"] = old;
    gone
}

/// A marked `SKILL.md` ([`card_marked`]) with its front matter's `name:`
/// line saying `name`.
fn renamed_card(card: &str, name: &str) -> String {
    let mut done = false;
    card.split_inclusive('\n')
        .map(|line| {
            if !done && line.starts_with("name:") {
                done = true;
                format!("name: {name}\n")
            } else {
                line.to_owned()
            }
        })
        .collect()
}

/// A skill's two files as they are packed: its `skill.toml` as written,
/// its name, its `SKILL.md` marked ([`card_marked`]), its version and
/// what it may use.
struct Card<'a> {
    toml: &'a str,
    name: String,
    marked: String,
    version: String,
    uses: Uses,
    /// Its code, under [`SCRIPTS_FOLDER`] (#6307): none but a made skill's.
    scripts: &'a [(String, String)],
    /// Its light shows, under [`SHOWS_FOLDER`] (#7245): none but a made
    /// skill's.
    shows: &'a [(String, String)],
}

/// A skill added from a file (`crate::upload_skill`, `LAMP_SKILL_UPLOAD`):
/// its two `files` (a bare `SKILL.md` already shaped as a written skill)
/// held to [`capped_added`], said by [`plainly`], marked `made: here` and
/// [`ADDED_FROM_FILE`], checked and packed by `lamp-skills pack` and kept
/// beside the made skills from `from`, with them at most [`KEPT_MOST`].
/// Its card's description is what [`plainly`] says, the label, and when to
/// ask for it in the file's own words, so the model knows when to call it;
/// what the lamp says aloud is [`plainly`]'s alone.
pub fn keep_added(files: &Files, from: &str, keeping: &Keeping) -> Result<Made, Refused> {
    let unkept = |why: io::Error| {
        eprintln!("lamp-voice: a skill added from a file was not kept: {why}");
        Refused::new(NOT_KEPT_HERE)
    };
    ensure_private(&keeping.directory).map_err(unkept)?;
    drop_unfinished(&keeping.directory);
    if let Some(made) = kept(&keeping.directory, from) {
        return Ok(made);
    }
    if files.toml.len() > MOST_FILE_BYTES || files.card.len() > MOST_FILE_BYTES {
        return Err(Refused::new("one of its files is too long"));
    }
    let (version, uses) = capped_added(&files.toml)?;
    let does = plainly(&files.toml)?;
    let when = written_description(&files.card).unwrap_or_default();
    let card_description = cut_bytes(
        &format!("{does} {ADDED_LABEL}. When to use it: {when}"),
        MOST_ADDED_DESCRIPTION_BYTES,
    )
    .to_owned();
    let (name, marked) = card_marked(
        &files.card,
        &card_description,
        &format!(
            "made: here\n{MADE_BY}: {}\n{ADDED_FROM_FILE}",
            Maker::App.key()
        ),
    )?;
    packed_and_kept(
        keeping,
        from,
        Card {
            toml: &files.toml,
            name,
            marked,
            version,
            uses,
            scripts: &[],
            shows: &[],
        },
        Ok(does),
        true,
    )
}

/// An agent skill added from a file (`crate::upload_agent`,
/// `LAMP_UPLOAD_TO_AGENT`): its `skill.toml` held to
/// [`crate::upload_agent::capped`], its card (the lamp's own words, its
/// description the tool's note) marked `made: here`, [`ADDED_FROM_FILE`]
/// and [`crate::upload_agent::MARK`], the file kept whole as its
/// instructions beside them, checked and packed by `lamp-skills pack` and
/// kept from `from` as an added skill, its index entry marked `agent`.
pub fn keep_agent(files: &Files, from: &str, keeping: &Keeping) -> Result<Made, Refused> {
    let unkept = |why: io::Error| {
        eprintln!("lamp-voice: an agent skill added from a file was not kept: {why}");
        Refused::new(NOT_KEPT_HERE)
    };
    ensure_private(&keeping.directory).map_err(unkept)?;
    drop_unfinished(&keeping.directory);
    if let Some(made) = kept(&keeping.directory, from) {
        return Ok(made);
    }
    let (version, uses) = crate::upload_agent::capped(&files.toml)?;
    let grants = crate::upload_agent::grants_of_toml(&files.toml);
    let does = format!(
        "Only when you ask for it, the lamp's agent follows the file you added, and {}, and never \
         on its own.",
        crate::skill_task_yes::uses_said(&grants)
    );
    let (name, marked) = card_marked(
        &files.card,
        &written_description(&files.card).unwrap_or_default(),
        &format!(
            "made: here\n{MADE_BY}: {}\n{ADDED_FROM_FILE}\n{}",
            Maker::App.key(),
            crate::upload_agent::MARK
        ),
    )?;
    let made = packed_and_kept(
        keeping,
        from,
        Card {
            toml: &files.toml,
            name,
            marked,
            version,
            uses,
            scripts: &files.scripts,
            shows: &files.shows,
        },
        Ok(does),
        true,
    )?;
    index_locked(&keeping.directory, || {
        let mut entries = index(&keeping.directory);
        for entry in &mut entries {
            if entry["sha256"] == made.sha256.as_str() {
                entry["agent"] = json!(true);
                entry["grants"] = json!(grants);
                // Its keys' names, for the app (`LAMP_SKILL_SECRETS`).
                if crate::upload_agent::secrets_on() {
                    entry["secrets"] = json!(crate::upload_agent::secrets_of_toml(&files.toml));
                }
            }
        }
        write_index(&keeping.directory, &entries)
    })
    .map_err(unkept)?;
    Ok(made)
}

/// A task for the lamp's agent only asked for (`LAMP_MAKE_NO_CANNOT`,
/// `crate::make_no_cannot::asked_files`): kept as an agent skill added from
/// a file is ([`keep_agent`]: its cap, its card's marks, so the manage
/// helper holds it to the same cap), its card also marked
/// [`crate::make_no_cannot::ASKED_MARK`] and made by whoever asked
/// ([`Maker::of`] `from`), what it does said as the task the agent will do
/// (`words`) and when, never as made, and its uses marked
/// [`Uses::agent_task`]. On, its task waits for the spoken yes at its first
/// ask (`crate::upload_agent::first_run`).
pub fn keep_agent_asked(
    files: &Files,
    from: &str,
    keeping: &Keeping,
    words: &str,
) -> Result<Made, Refused> {
    let unkept = |why: io::Error| {
        eprintln!("lamp-voice: a task for the lamp's agent was not kept: {why}");
        Refused::new(NOT_KEPT_HERE)
    };
    ensure_private(&keeping.directory).map_err(unkept)?;
    drop_unfinished(&keeping.directory);
    if let Some(made) = kept(&keeping.directory, from) {
        return Ok(made);
    }
    let (version, mut uses) = crate::upload_agent::capped(&files.toml)?;
    uses.agent_task = true;
    let grants = crate::upload_agent::grants_of_toml(&files.toml);
    let does = format!(
        "only when you ask for it, it hands one task to the lamp's agent: “{words}”.{} The first \
         time you ask, I'll read it back and wait for your yes.",
        agent_said(&grants)
            .strip_suffix(RUNS_ONCE_AGREED)
            .unwrap_or_default()
    );
    let (name, marked) = card_marked(
        &files.card,
        &written_description(&files.card).unwrap_or_default(),
        &format!(
            "made: here\n{MADE_BY}: {}\n{ADDED_FROM_FILE}\n{}\n{}",
            Maker::of(from).key(),
            crate::upload_agent::MARK,
            crate::make_no_cannot::ASKED_MARK
        ),
    )?;
    // A change (`crate::made_change`): under the changed skill's name.
    let (name, marked) = match change_as() {
        Some(change) if change.name != name => {
            let marked = renamed_card(&marked, &change.name);
            (change.name, marked)
        }
        _ => (name, marked),
    };
    let made = packed_and_kept(
        keeping,
        from,
        Card {
            toml: &files.toml,
            name,
            marked,
            version,
            uses,
            scripts: &files.scripts,
            shows: &files.shows,
        },
        Ok(does),
        true,
    )?;
    index_locked(&keeping.directory, || {
        let mut entries = index(&keeping.directory);
        for entry in &mut entries {
            if entry["sha256"] == made.sha256.as_str() {
                entry["agent"] = json!(true);
                entry["grants"] = json!(grants);
            }
        }
        write_index(&keeping.directory, &entries)
    })
    .map_err(unkept)?;
    Ok(made)
}

/// The grants of the kept agent skill `sha256` in `directory`, as
/// [`keep_agent`] marked its index entry; none for another skill.
pub fn agent_grants(directory: &Path, sha256: &str) -> Option<Vec<String>> {
    index(directory)
        .into_iter()
        .find(|entry| entry["sha256"] == sha256 && entry["agent"] == true)
        .map(|entry| {
            entry["grants"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|grant| grant.as_str().map(str::to_owned))
                .collect()
        })
}

/// The keys' names the kept agent skill `sha256` in `directory` needs, as
/// [`keep_agent`] marked its index entry with `LAMP_SKILL_SECRETS` on;
/// none for another skill or with it off then.
pub fn agent_secrets(directory: &Path, sha256: &str) -> Option<Vec<String>> {
    index(directory)
        .into_iter()
        .find(|entry| entry["sha256"] == sha256 && entry["agent"] == true)
        .and_then(|entry| {
            entry["secrets"].as_array().map(|names| {
                names
                    .iter()
                    .filter_map(|name| name.as_str().map(str::to_owned))
                    .collect()
            })
        })
}

/// The most of an added skill's card description: a tool's is at most
/// 1,024 bytes (`lamp-skills`' check), with room for its quotes.
const MOST_ADDED_DESCRIPTION_BYTES: usize = 900;

/// The value of a card's front matter line `key: value` ([`MADE_WITH`]):
/// the lamp's own marks, read back from the card it marked.
fn card_mark(card: &str, key: &str) -> Option<String> {
    let front = card.strip_prefix("---\n")?.split_once("\n---")?.0;
    front.lines().find_map(|line| {
        let (named, value) = line.split_once(':')?;
        (named.trim() == key).then(|| value.trim().to_owned())
    })
}

/// A `SKILL.md`'s own `description:`, on one line, with no control
/// characters.
pub fn written_description(card: &str) -> Option<String> {
    let front = card.strip_prefix("---\n")?.split_once("\n---")?.0;
    let line = front
        .lines()
        .find_map(|line| line.strip_prefix("description:"))?;
    let line: String = line
        .trim()
        .trim_matches('"')
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let line = line.trim().to_owned();
    (!line.is_empty()).then_some(line)
}

/// A `SKILL.md`'s `name:`, as the card's own check reads it.
pub fn card_name(card: &str) -> Option<String> {
    let front = card.strip_prefix("---\n")?.split_once("\n---")?.0;
    front
        .lines()
        .find_map(|line| line.strip_prefix("name:"))
        .map(|name| name.trim().trim_matches('"').to_owned())
        .filter(|name| !name.is_empty())
}

/// The names of the skills kept here, made or added, on or not.
pub fn kept_names(directory: &Path) -> Vec<String> {
    index(directory)
        .iter()
        .filter_map(|entry| entry["name"].as_str().map(str::to_owned))
        .collect()
}

/// `card` written to a folder of this call's own, checked and packed by
/// `lamp-skills pack`, and kept from `from` once `said` is; `added` is kept
/// in the index as `"added": "file"`. Shared by [`keep`] and [`keep_added`].
fn packed_and_kept(
    keeping: &Keeping,
    from: &str,
    card: Card,
    said: Result<String, Refused>,
    added: bool,
) -> Result<Made, Refused> {
    let unkept = |why: io::Error| {
        eprintln!("lamp-voice: a made skill was not kept: {why}");
        Refused::new(NOT_KEPT_HERE)
    };
    let Card {
        toml,
        name,
        marked,
        version,
        uses,
        scripts,
        shows,
    } = card;
    // A folder of this call's own: two keeps at once in one process (two
    // readers of the same news, as #3662's test runs them) never share
    // its check's words.
    static MAKING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let work = keeping.directory.join(format!(
        ".making-{}-{}",
        std::process::id(),
        MAKING.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&work);
    let folder = work.join("skill").join(&name);
    let out = work.join("out");
    let made = (|| {
        fs::create_dir_all(&folder)?;
        fs::create_dir_all(&out)?;
        fs::write(folder.join("skill.toml"), toml)?;
        fs::write(folder.join("SKILL.md"), &marked)?;
        // Its code beside them (#6307), each path held to
        // [`script_path_ok`], so always inside its folder: packed with
        // them, so the package's SHA-256, what the person's yes is to,
        // covers every byte of it.
        for (path, text) in scripts {
            if !script_path_ok(path) {
                return Err(io::Error::other("a script's path outside its folder"));
            }
            let file = folder.join(path);
            if let Some(parent) = file.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(file, text)?;
        }
        // Its light shows beside them (#7245), each name held to
        // [`show_name`], so always inside its folder: packed, so read by
        // lamp-skills' own check frame by frame, and covered by its SHA-256.
        for (path, text) in shows {
            if show_name(path).is_none() {
                return Err(io::Error::other("a show's path outside its folder"));
            }
            fs::create_dir_all(folder.join(SHOWS_FOLDER))?;
            fs::write(folder.join(path), text)?;
        }
        Ok::<_, io::Error>(())
    })()
    .map_err(unkept);
    let packed = made.and_then(|()| pack(&keeping.program, &folder, &out, &name));
    // #8157: once its check has passed, a made skill with code is tried
    // once by lamp-tasks, whichever agent made it, before it is kept; a
    // failed try goes to a repair with its words, a passed one is told in
    // its read-back.
    let tried = packed.and_then(|()| {
        if added || scripts.is_empty() {
            return Ok(None);
        }
        let Some(tasks) = crate::make_skill_agent::try_tasks_dir() else {
            return Ok(None);
        };
        let mut files = std::collections::BTreeMap::new();
        files.insert("skill.toml".to_owned(), toml.to_owned());
        files.insert("SKILL.md".to_owned(), marked.clone());
        for (path, text) in scripts.iter().chain(shows.iter()) {
            files.insert(path.clone(), text.clone());
        }
        tried_said(crate::make_skill_agent::try_made(&tasks, &name, &files))
    });
    // #8180: what the try said first, for the one line said once it's on.
    let mut tried_first = None;
    let said = tried.and_then(|tried| {
        said.map(|description| match tried {
            Some(first) => {
                tried_first = Some(first);
                format!("{description} {TRIED_SAID}")
            }
            None => description,
        })
    });
    let result = said.and_then(|description| {
        let package = format!("{name}-{version}.tar");
        let bytes = fs::read(out.join(&package)).map_err(unkept)?;
        let sha256 = hex(&Sha256::digest(&bytes));
        let kept_as = keeping
            .directory
            .join(format!("{name}-{version}-{}.tar", &sha256[..12]));
        // Written whole beside it, and moved in only once the index names
        // it: a crash leaves a `.new` the next keep deletes, never a
        // package nothing names (the reviewer on #2011).
        let new = keeping
            .directory
            .join(format!(".{name}-{version}-{}.tar.new", &sha256[..12]));
        fs::write(&new, &bytes).map_err(unkept)?;
        if let Some(first) = tried_first.take() {
            note_tried(&sha256, first);
        }
        let made = Made {
            name,
            version,
            sha256,
            // A write's say-back is never cut (#6066): every recipient
            // and word is said, bounded by [`MOST_WRITE_PLAIN_CHARS`]; nor
            // one with code of its own, its grants and its wait (#6307).
            description: if uses.writes.is_empty() && !uses.code {
                cut_chars(&description, MOST_DESCRIPTION_CHARS)
            } else {
                description
            },
            uses,
            package: kept_as,
        };
        let toml_sha256 = hex(&Sha256::digest(
            made_words(toml, &[scripts, shows].concat()).as_bytes(),
        ));
        // Who made it, as its card says (#6811): the lamp's own line.
        let made_with = card_mark(&marked, MADE_WITH);
        remember_with(
            &keeping.directory,
            from,
            &made,
            (added, made_with.as_deref()),
            &toml_sha256,
        )
        .map_err(unkept)?;
        // A write's exact contents, kept beside it for the person's yes
        // (#6066, [`writes_of`]): the voice's own folder, as the package.
        let writes = writes_in(toml);
        if !writes.is_empty() {
            note_writes(&keeping.directory, &made.sha256, &writes).map_err(unkept)?;
        }
        // What it starts on and uses, for a clash with a skill on the lamp
        // (#6593, `crate::made_clash`).
        note_clash(
            &keeping.directory,
            &made.sha256,
            crate::made_clash::signature(toml),
        )
        .map_err(unkept)?;
        // Its own words (`LAMP_MADE_SKILL_ASKS`), for a later make's check
        // while it is kept and not on ([`asks_taken`]).
        note_asks(&keeping.directory, &made.sha256, toml).map_err(unkept)?;
        fs::rename(&new, &made.package).map_err(unkept)?;
        Ok(made)
    });
    let _ = fs::remove_dir_all(&work);
    result
}

/// Why a made skill is refused when a trigger starts it and its code
/// would speak on its own (#8610), the lamp's reason, journaled and given
/// its repair; the person hears [`TOLD_ONLY_TRY`] only when the make ends
/// with no kept skill ([`plain_reason`]).
pub const SPEAKS_ON_ITS_OWN: &str =
    "its code would speak on its own when a time, an event or a repeat starts it";

/// What the person hears, once, of a make refused as [`SPEAKS_ON_ITS_OWN`]
/// whose repairs kept nothing (the first builder's 16:17 on #8610).
pub const TOLD_ONLY_TRY: &str = "That one would speak on its own; I can only keep it if it tells \
     me and I say it when you're here.";

/// The told answer's form, as `lamp-skills pack` tells it
/// ([`TOLD_ONLY_SHAPE`]); a repair's own words are [`TOLD_ONLY_REPAIR`]'s,
/// which say the same rules.
macro_rules! told_only_shape {
    () => {
        "a skill a time, an event or a repeat starts (any [trigger] but a touch or a press) \
         tells the person only through the lamp's told answer, said when they are there. Make its [[do]] a task step \
         (task = { task, run }), never a run step; take speak and speaker out of its grants \
         (volume alone sets the volume); have its scripts print what they found and never call \
         lamp.say, lamp.sound, the speaker or control.sock; and end the agent's answer with the \
         short spoken summary, never a dash."
    };
}

/// The told answer's form (#8610), as `lamp-skills pack` tells the agent's
/// own check mid-make, after [`SPEAKS_ON_ITS_OWN`].
pub const TOLD_ONLY_SHAPE: &str = told_only_shape!();

/// What a repair is told of a skill refused as [`SPEAKS_ON_ITS_OWN`], as
/// the try's failure: the told answer's form.
pub const TOLD_ONLY_REPAIR: &str = "Not kept: a skill a time, an event or a repeat starts (any \
     [trigger] but a touch or a press) may not have a run step or speak itself; the lamp refused \
     its shape and never ran it. Change the run step to a task step (task = { task, run }) whose \
     script prints the answer; the lamp tells it when the person is there. Also take speak and \
     speaker out of its grants; have its scripts print what they found and never call lamp.say, \
     lamp.sound, the speaker or control.sock; and end the agent's answer with the short spoken \
     summary, never a dash.";

/// What a repair is told of a skill refused as [`SPEAKS_ON_ITS_OWN`] for
/// a fixed say whose words hold a number or a date ([`says_what_changes`];
/// the first builder's call on #8651 after leg M: "ninety nine days left in
/// the year", worked out at the make, wrong from the next day).
pub const CHANGING_SAY_REPAIR: &str = "Not kept: its say step's words hold a number or a date, and \
     a time, an event or a repeat starts it, so it would say the same number on another day. This \
     answer changes, so compute it when the skill runs: a task step whose script prints it. Make \
     its [[do]] a task step (task = { task, run }) in place of the say; have its script work out \
     the line and print it; take speak and speaker out of its grants; and end the agent's answer \
     with that line, which the lamp tells. A line that never changes (\"Time to stretch!\") stays \
     a fixed say.";

/// The words that make a fixed say's line one that changes
/// ([`says_what_changes`]): English number words, zero to ninety-nine, a
/// hundred and a thousand, the ordinals of a month's days (twenty-first is
/// twenty and first), and the weekdays and months.
const CHANGING_WORDS: [&str; 65] = [
    "zero",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
    "thirty",
    "forty",
    "fifty",
    "sixty",
    "seventy",
    "eighty",
    "ninety",
    "hundred",
    "thousand",
    "third",
    "fourth",
    "fifth",
    "sixth",
    "seventh",
    "eighth",
    "ninth",
    "tenth",
    "eleventh",
    "twelfth",
    "thirteenth",
    "fourteenth",
    "fifteenth",
    "sixteenth",
    "seventeenth",
    "eighteenth",
    "nineteenth",
    "twentieth",
    "thirtieth",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "january",
    "february",
    "april",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// The months that are also plain words ("you may", "a march", "May your
/// day be bright!"): a month only when capitalised and read as a date,
/// after "of" or "in" or beside a digit or another changing word (the first
/// builder's P3 on #8651).
const CAPITAL_MONTHS: [&str; 2] = ["May", "March"];

/// Number words common in constant lines ("Take a second to breathe.",
/// "One more glass of water.", "Your first break of the day!"): a count
/// only beside a count or date word ([`COUNT_WORDS`], a digit, or another
/// changing word), as in "one day left" or "the first of May" (the first
/// builder's P3 on #8651).
const PLAIN_NUMBER_WORDS: [&str; 3] = ["one", "second", "first"];

/// The words that make a plain number word or a capitalised month a count
/// or a date ([`PLAIN_NUMBER_WORDS`], [`CAPITAL_MONTHS`]).
const COUNT_WORDS: [&str; 16] = [
    "day", "days", "week", "weeks", "month", "months", "year", "years", "hour", "hours", "minute",
    "minutes", "left", "until", "since", "ago",
];

/// Whether a `say` step's own words (`say = "a note"`, or `{ text }` or
/// `{ note }`, one line or a list) hold a number or a date: a digit, or a
/// whole word of [`CHANGING_WORDS`] (any case) or [`CAPITAL_MONTHS`].
/// Words are split at anything but a letter or a digit, so `ninety-nine`
/// and `ninety_nine` (an underscore stands for a space) count too. A
/// `{ from }` say's words are the voice's own, never fixed here.
fn says_what_changes(say: &toml::Value) -> bool {
    fn lines_of(value: &toml::Value) -> Vec<&str> {
        match value {
            toml::Value::String(line) => vec![line.as_str()],
            toml::Value::Array(each) => each.iter().filter_map(toml::Value::as_str).collect(),
            _ => Vec::new(),
        }
    }
    let lines: Vec<&str> = match say {
        toml::Value::Table(say) => ["text", "note"]
            .iter()
            .filter_map(|key| say.get(*key))
            .flat_map(lines_of)
            .collect(),
        say => lines_of(say),
    };
    lines.iter().any(|line| {
        if line.chars().any(|c| c.is_ascii_digit()) {
            return true;
        }
        let words: Vec<&str> = line
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        let changing = |word: &str| CHANGING_WORDS.contains(&word.to_lowercase().as_str());
        // A count or a date beside the word at `at`: a count word, or
        // another changing word.
        let beside_a_count = |at: usize| {
            [at.checked_sub(1), Some(at + 1)]
                .into_iter()
                .flatten()
                .filter_map(|near| words.get(near))
                .any(|near| changing(near) || COUNT_WORDS.contains(&near.to_lowercase().as_str()))
        };
        words.iter().enumerate().any(|(at, word)| {
            changing(word)
                || (PLAIN_NUMBER_WORDS.contains(&word.to_lowercase().as_str())
                    && beside_a_count(at))
                || (CAPITAL_MONTHS.contains(word)
                    && (at
                        .checked_sub(1)
                        .and_then(|before| words.get(before))
                        .is_some_and(|before| {
                            ["of", "in"].contains(&before.to_lowercase().as_str())
                        })
                        || beside_a_count(at)))
        })
    })
}

/// The topics a hand on the lamp says (#8651): a touch on the pads or the
/// strip (`controls/touch`), a pat on the head (`controls/pet`), and a tap,
/// a pet or a long press of the button, the base or a head pad
/// (`controls/gesture`). Not `controls/state` or `controls/touch_state`,
/// the controls' standing state, said with no hand at all. A Stop or mute
/// press starts no skill run (lamp-skills, #8651): a person who presses to
/// quiet the lamp gets quiet, so a `controls/gesture` skill runs only from
/// a pet.
const HAND_TOPICS: [&str; 3] = [
    lamp_msgs::TouchEvent::TOPIC,
    lamp_msgs::HeadPet::TOPIC,
    lamp_msgs::ControlGesture::TOPIC,
];

/// Whether a skill's `trigger` (one `[trigger]` or several `[[trigger]]`)
/// is only ever a hand on the lamp: each of them on one of [`HAND_TOPICS`].
/// One on a time, an event or any other sensor makes it not.
fn started_by_a_hand_alone(trigger: &toml::Value) -> bool {
    let on_a_hand = |trigger: &toml::Value| {
        trigger
            .get("topic")
            .and_then(toml::Value::as_str)
            .is_some_and(|topic| HAND_TOPICS.contains(&topic))
    };
    match trigger {
        toml::Value::Array(triggers) => !triggers.is_empty() && triggers.iter().all(on_a_hand),
        trigger => on_a_hand(trigger),
    }
}

/// Whether a made skill's `table` is started by a time, an event or a
/// repeat: a `[trigger]` (or `[[trigger]]`s) that is not only ever a hand
/// on the lamp ([`started_by_a_hand_alone`]), as [`told_only`] reads it. A
/// skill only its asks or a hand start is not. The voice's make reads a
/// watch on the web by it too (`make_skill_local`, #8079).
pub(crate) fn trigger_starts(table: &toml::Table) -> bool {
    table
        .get("trigger")
        .is_some_and(|trigger| !started_by_a_hand_alone(trigger))
}

/// The grants that let a skill's code speak through lamp-control: `say`,
/// `sound` and `turn.start` need `speak`, a speaker stream `speaker`.
const SPEAKING_GRANTS: [&str; 2] = ["speak", "speaker"];

/// #8610: a made skill a time, an event or a repeat starts (any
/// `[trigger]` but a hand's, below) speaks only through the lamp's told
/// answer, which waits for the owner alone in view and a quiet minute. Refused for a repair
/// ([`SPEAKS_ON_ITS_OWN`], [`TOLD_ONLY_REPAIR`]) when such a skill has a
/// `run` step (which succeeds only by speaking) or a code step whose
/// `grants` name `speak` or `speaker` (lamp-control's grants for every op
/// that sounds, so the rule holds at each run too), or a fixed `say` step
/// whose words hold a number or a date (#8651, [`CHANGING_SAY_REPAIR`]):
/// worked out at the make, it would be wrong the next day. A skill only
/// the person's words start, a constant `say` and `remind` steps are as
/// before. So is a skill only a hand on the lamp starts ([`HAND_TOPICS`], the first
/// builder's ruling on #8651): every one of its triggers is a touch, a pat
/// or a press, the person at the lamp asking, whom the told answer's quiet
/// minute would answer a minute late. A Stop or mute press starts no skill
/// run at all (lamp-skills), so of a press only a pet ever runs one.
/// `volume` is not a speaking grant: a trigger's skill that only sets the
/// volume is kept (El's P2.2 on #8651). The one rule for the voice's keep
/// and for `lamp-skills pack`, the agent's own check mid-make.
pub fn told_only(toml: &str) -> Result<(), Refused> {
    let Some(how) = speaks_on_its_own(toml) else {
        return Ok(());
    };
    // The journal names which it was (El's P3 on #8688); the refusal's
    // words, and so the repair's and the person's, are the same for both.
    eprintln!(
        "lamp-voice: a skill is refused: a trigger starts it and its code would speak on its \
         own ({how})"
    );
    let repair = if how == A_CHANGING_SAY {
        CHANGING_SAY_REPAIR
    } else {
        TOLD_ONLY_REPAIR
    };
    Err(Refused(SPEAKS_ON_ITS_OWN.into(), Some(repair.into())))
}

/// What a make is held as whose answer [`says_fixed_with_left_out`] while
/// the lamp's agent writes it: never said, as the agent's outcome takes
/// its place (or, with no answer from it, the agent's own reason).
pub const VALUE_LEFT_OUT_HELD: &str =
    "it says a line its maker couldn't work out, which the lamp's agent writes as a task step";

/// The first builder's ruling on #8651 (lamp-ee17, 26 Nov: "year count",
/// every day at 6 AM, kept as a clock trigger and the fixed say "There
/// are days left in the year.", the count dropped, with the maker's
/// [`LEFT_OUT`] note): whether `answer` is a skill a time, an event or a
/// repeat starts (any trigger but a hand's alone, [`started_by_a_hand_alone`])
/// whose speaking is a fixed `say` (its words a line, a list or
/// `{ text }`; a `say = { note }` beside it, which the model answers at run
/// time, passed over, El's P3 on #8732; no `run` or `task` step) and that carries a `left out:` note, the card's "The maker notes what it couldn't
/// do". Such a make goes to the lamp's agent to write as a task step whose
/// script prints the line, its answer told, as a make that needs the
/// internet does. Kept simple on purpose: the note is not read for whether
/// it is about what is said. A note beside a fixed say on a timed skill is
/// taken to be the say's value dropped, the likeliest case; a note about
/// something else (a light it couldn't dim slowly) costs only one agent
/// make, never a skill kept wrong. A skill asked aloud or only a hand
/// starts, or with no note, is as before ([`value_left_out`] also takes an
/// ask for a value with no note). Limits: a `remind` step's words are the
/// person's reminder, as [`told_only`] keeps them, so a reminder beside a
/// note is never held.
pub fn says_fixed_with_left_out(answer: &str) -> bool {
    files(answer).is_ok_and(|files| fixed_say_left_out(&files).is_some())
}

/// [`says_fixed_with_left_out`] of a skill's `files`: its `left out:`
/// note when it holds, else `None`.
fn fixed_say_left_out(files: &Files) -> Option<&str> {
    let note = files.left_out.as_deref()?;
    timed_fixed_says(&files.toml, false).map(|_| note)
}

/// The fixed words of a skill a time, an event or a repeat starts whose
/// speaking is a fixed `say` ([`says_fixed_with_left_out`]'s shape), each
/// say's lines joined; `None` for any other skill. With `note_says_too`, a
/// `say = { note }` beside the fixed says makes it `None`, as the model
/// may say the value then; without, it is passed over (El's P3 on #8732:
/// a fixed say beside a note say, with the maker's `left out:` note, is
/// still the say's value dropped).
fn timed_fixed_says(toml_text: &str, note_says_too: bool) -> Option<Vec<String>> {
    let table = toml::from_str::<toml::Table>(toml_text).ok()?;
    if started_by_a_hand_alone(table.get("trigger")?) {
        return None;
    }
    let steps: Vec<&toml::Value> = table
        .get("do")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    // A say's fixed words: a line or a list, or `{ text }`; a
    // `say = { note }` is the model's answer at run time (the
    // Reviewer-lead's P3 on #8732), so a skill with one is no fixed say.
    let says = || steps.iter().filter_map(|step| step.get("say"));
    let lines = |words: &toml::Value| match words {
        toml::Value::String(line) => line.clone(),
        toml::Value::Array(lines) => lines
            .iter()
            .filter_map(toml::Value::as_str)
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    };
    let fixed: Vec<String> = says()
        .filter_map(|say| match say {
            toml::Value::Table(say) if !say.contains_key("note") => say.get("text").map(lines),
            toml::Value::Table(_) => None,
            say => Some(lines(say)),
        })
        .collect();
    let at_run_time = says().any(|say| say.get("note").is_some());
    (!fixed.is_empty()
        && (!note_says_too || !at_run_time)
        && !steps
            .iter()
            .any(|step| step.get("run").is_some() || step.get("task").is_some()))
    .then_some(fixed)
}

/// The words of a person's ask that want a value worked out when the skill
/// runs ("how many days are left in the year", "bao nhiêu ngày"): from the
/// first such phrase to the end of its sentence, cut at
/// [`MOST_CANNOT_CHARS`]. `None` when the ask names none. A phrase
/// followed by "cũng" ("bao lâu cũng được", any length is fine) or after
/// "dù" ("dù mấy giờ", whatever time) asks for no value (El's and the
/// Reviewer-lead's P2 on #8732).
fn value_asked(words: &str) -> Option<String> {
    // Lowered char by char, each lowered byte mapped to its byte in
    // `words`, so the note keeps the ask's own case (El's P3 on #8732).
    let mut lower = String::new();
    let mut from = Vec::new();
    for (at, letter) in words.char_indices() {
        for low in letter.to_lowercase() {
            from.extend(std::iter::repeat_n(at, low.len_utf8()));
            lower.push(low);
        }
    }
    from.push(words.len());
    let at = VALUE_ASKS
        .iter()
        .filter_map(|ask| {
            lower
                .match_indices(ask)
                .find(|(at, _)| {
                    let before = &lower[..*at];
                    !before
                        .chars()
                        .next_back()
                        .is_some_and(char::is_alphanumeric)
                        && !before.trim_end().ends_with("dù")
                        && !lower[at + ask.len()..].trim_start().starts_with("cũng")
                        && !value_ask_not_meant(ask, before)
                })
                .map(|(at, _)| at)
        })
        .min()?;
    let rest = &lower[at..];
    let end = at + rest.find(['.', '?', '!', '\n']).unwrap_or(rest.len());
    Some(cut_chars(
        words[from[at]..from[end]].trim(),
        MOST_CANNOT_CHARS,
    ))
}

/// Whether the [`VALUE_ASKS`] phrase `ask` after the lowered `before` asks
/// for no value (El's P3s on #8732): one a negation governs in its own
/// sentence ("don't tell me how many emails, just say good morning", "no
/// need to say what time it is", "đừng nói mấy giờ"), within its four
/// words before, but never one of forgetting ("don't forget", "without
/// fail", "đừng quên", El's P2 on #8822); or "the time" or "the date" after a word that makes it a
/// when, not a value ("all the time", "by the time", "at the time").
fn value_ask_not_meant(ask: &str, before: &str) -> bool {
    let sentence = before
        .rsplit(['.', '?', '!', '\n', ','])
        .next()
        .unwrap_or_default();
    let near: Vec<&str> = sentence
        .split(|letter: char| !(letter.is_alphanumeric() || letter == '\'' || letter == '’'))
        .filter(|word| !word.is_empty())
        .collect();
    let near = &near[near.len().saturating_sub(4)..];
    let negated = near.iter().enumerate().any(|(at, word)| {
        let next = near.get(at + 1).copied().unwrap_or_default();
        // "Don't forget", "never miss", "without fail", "đừng quên": a
        // negation of forgetting asks all the more (El's P2 on #8822).
        let forgets = |next: &str| matches!(next, "forget" | "fail" | "miss" | "quên");
        (matches!(
            *word,
            "don't" | "don’t" | "dont" | "never" | "without" | "đừng"
        ) && !forgets(next))
            || (*word == "do"
                && next == "not"
                && !forgets(near.get(at + 2).copied().unwrap_or_default()))
            || (*word == "no" && next == "need")
            || (*word == "không" && next == "cần")
    });
    let a_when = matches!(ask, "the time" | "the date")
        && near.last().is_some_and(|word| {
            matches!(
                *word,
                "all" | "by" | "at" | "on" | "from" | "since" | "until" | "till" | "same"
            )
        });
    negated || a_when
}

/// The phrases of an ask for a value only a run can know: a count, an
/// amount, a time or a day, in English and Vietnamese ([`value_asked`]).
/// No "ngày nào": "ngày nào cũng …" is the plain Vietnamese "every day
/// …", and the counts of days are `mấy ngày`, `còn mấy` and `bao nhiêu`.
/// "the date" and "the time" take "what's the date", "say the time every
/// hour" (El's P3 on #8732); "all the time" and its like are no ask
/// ([`value_ask_not_meant`]).
const VALUE_ASKS: [&str; 19] = [
    "how many",
    "how much",
    "how long",
    "how far",
    "how old",
    "what time",
    "what day",
    "what date",
    "which day",
    "the date",
    "today's date",
    "the time",
    "days left",
    "days until",
    "bao nhiêu",
    "bao lâu",
    "mấy giờ",
    "mấy ngày",
    "còn mấy",
];

/// A timed fixed say made for an ask of a value ([`value_asked`]) whose
/// words carry no digit and don't repeat the ask (lamp-ee17, 26 Nov,
/// #8732's row: DeepSeek kept "There are days left in the year." for "how
/// many days are left in the year", the count dropped with no `left out:`
/// note): the ask's value, as the maker's note would have said it. A say
/// that repeats the ask ("time to check how much you spent") is a
/// reminder, and one with a digit is [`told_only`]'s.
fn value_left_unsaid(files: &Files, asked: &str) -> Option<String> {
    let value = value_asked(asked)?;
    let says = timed_fixed_says(&files.toml, true)?;
    let ask = VALUE_ASKS
        .iter()
        .find(|ask| value.to_lowercase().starts_with(**ask))
        .copied()
        .unwrap_or_default();
    says.iter()
        .all(|say| {
            !say.chars().any(|letter| letter.is_ascii_digit()) && !say.to_lowercase().contains(ask)
        })
        .then_some(value)
}

/// What the lamp's agent is told is left out of a timed fixed say: the
/// maker's `left out:` note ([`fixed_say_left_out`]), or with none the
/// value the person's words ask for that its words dropped
/// ([`value_left_unsaid`]); `None` for any other skill.
fn value_left_out_of(files: &Files, asked: &str) -> Option<String> {
    fixed_say_left_out(files)
        .map(str::to_owned)
        .or_else(|| value_left_unsaid(files, asked))
}

/// [`value_left_out_of`] DeepSeek's `answer`, for the ask's `asked`
/// words (the request and the heard line): its note, quoted to the agent.
pub fn value_left_out(answer: &str, asked: &str) -> Option<String> {
    value_left_out_of(&files(answer).ok()?, asked)
}

/// The maker's `left out:` note of DeepSeek's `answer`, when it has one.
pub fn left_out_of(answer: &str) -> Option<String> {
    files(answer).ok()?.left_out
}

/// What the lamp's agent is told of a make held as [`VALUE_LEFT_OUT_HELD`]
/// (beside its brief) and of its own answer refused for the same (its
/// repair's lines): the maker's dropped `note`, quoted, and that the line
/// is a task step whose script prints it, as the internet's hand-over
/// tells the agent what it may write (El's P2 on #8732). The note is cut
/// at [`MOST_CANNOT_CHARS`] (120) characters.
pub fn value_left_out_told(note: &str) -> String {
    // At most the note's own cap, as the answer's `left out:` line is cut
    // ([`MOST_CANNOT_CHARS`]), so the hand-over's brief stays bounded.
    let note: String = cut_chars(note, MOST_CANNOT_CHARS)
        .chars()
        .filter(|letter| !matches!(letter, '"' | '\n'))
        .collect();
    format!(
        "Not kept as a fixed say: a time, an event or a repeat starts it, and its maker left \
         out \"{}\", which no fixed say can know when the skill is made. Compute it when the \
         skill runs: make its [[do]] a task step (task = {{ task, run }}) in place of the say, \
         whose script works out the line and prints it; take speak and speaker out of its \
         grants; and end the agent's answer with that line, which the lamp tells. No left out \
         line for it.",
        note.trim()
    )
}

/// [`speaks_on_its_own`]'s name for a fixed say whose words change.
const A_CHANGING_SAY: &str = "a say with a number or a date";

/// Why [`told_only`] refuses `toml`, for its journal line: `"a run step"`,
/// `"a speaking grant"` or [`A_CHANGING_SAY`] (a fixed `say` step whose
/// words hold a number or a date, [`says_what_changes`], #8651); `None`
/// when it is kept. A `remind` step's words are the person's reminder and
/// stay as they are.
fn speaks_on_its_own(toml: &str) -> Option<&'static str> {
    // A skill.toml that doesn't parse is let through here only because the
    // pack refuses it later (`lamp-skills pack`), before any try or keep.
    let Ok(table) = toml::from_str::<toml::Table>(toml) else {
        return None;
    };
    if !trigger_starts(&table) {
        return None;
    }
    let steps: Vec<&toml::Value> = table
        .get("do")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    let runs = steps
        .iter()
        .any(|step| step.get("run").is_some_and(toml::Value::is_str));
    let tasks = steps.iter().any(|step| step.get("task").is_some());
    let speaking = table
        .get("grants")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
        .any(|grant| SPEAKING_GRANTS.contains(&grant));
    if runs {
        Some("a run step")
    } else if tasks && speaking {
        Some("a speaking grant")
    } else if steps
        .iter()
        .any(|step| step.get("say").is_some_and(says_what_changes))
    {
        Some(A_CHANGING_SAY)
    } else {
        None
    }
}

/// The sections a `SKILL.md` the lamp's agent made with code has (#8157),
/// each a `## ` heading: what it uses (each script or lamp-services tool
/// and its arguments), where each result is, and what is said aloud.
pub const MADE_SECTIONS: [&str; 3] = ["Uses", "Result", "Answer"];

/// What a made skill missing [`MADE_SECTIONS`] is refused as.
pub const NO_SECTIONS: &str = "its SKILL.md doesn't say what it uses, its result or its answer";

/// Whether `card` (a `SKILL.md`) has each of [`MADE_SECTIONS`] as a `## `
/// heading with words under it; else refused with the lines for a repair.
fn sections_held(card: &str) -> Result<(), Refused> {
    let lines: Vec<&str> = card.lines().collect();
    let missing: Vec<&str> = MADE_SECTIONS
        .iter()
        .copied()
        .filter(|section| {
            let Some(at) = lines.iter().position(|line| {
                line.trim()
                    .strip_prefix("## ")
                    .is_some_and(|head| head.trim().eq_ignore_ascii_case(section))
            }) else {
                return true;
            };
            !lines[at + 1..]
                .iter()
                .take_while(|line| !line.trim_start().starts_with('#'))
                .any(|line| !line.trim().is_empty())
        })
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    eprintln!("lamp-voice: a made skill was not kept: its SKILL.md lacks {missing:?}");
    Err(Refused(
        NO_SECTIONS.into(),
        Some(format!(
            "SKILL.md needs these sections, each a heading with lines under it: {}. ## Uses: \
             each script and lamp-services tool it uses, with its arguments. ## Result: where \
             each script's result is (what it prints, a file). ## Answer: what is said aloud, \
             in one to three plain sentences: the agent's final answer is only the spoken \
             summary, or, only in a skill the person's words start, a script says it with \
             lamp.say and the agent answers a lone -.",
            missing
                .iter()
                .map(|section| format!("## {section}"))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    ))
}

/// What the person is told of a made skill that failed its tried run
/// (#8157) after its repairs.
pub const NOT_TRIED_PASSED: &str = "it didn't work when the lamp tried it";
/// What the person is told of a made skill whose tried run couldn't be
/// made at all (#8180: lamp-tasks busy, no token, its fence, an older
/// lamp-tasks): nothing is kept untried, and why is said plainly.
pub const NOT_TRIED_LINE: &str = "I made it, but the lamp couldn't try it out, so I didn't keep it. Please ask me again in a minute.";
/// What a made skill's read-back adds after its tried run passed (#8157).
pub const TRIED_SAID: &str = "I tried it once and it worked.";

/// What each made skill's passed try said first, by its package's
/// SHA-256 (#8180): `Some` its words, `None` a try that said nothing
/// usable. A made skill with nothing tried has no entry.
static TRIED_FIRST: std::sync::Mutex<std::collections::BTreeMap<String, Option<String>>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// The most of a try's words said in [`tried_line`].
pub const TRIED_WORDS_MOST: usize = 120;

/// The package `sha256`'s passed try, what it said first kept for
/// [`tried_line`]; at most 64 kept, the oldest first gone.
fn note_tried(sha256: &str, first: Option<String>) {
    let mut kept = TRIED_FIRST.lock().unwrap_or_else(|held| held.into_inner());
    if kept.len() >= 64 {
        kept.clear();
    }
    kept.insert(sha256.to_owned(), first);
}

/// The one line said of a made skill on (#8180, the first builder's
/// ruling): what it uses ([`uses_briefly`]), then what its try did, with
/// the undo: "Made it. It uses the camera and the internet, and I tried
/// it: <what it said>. Say 'remove it' to undo.", or "Made <name>. It uses
/// …, and I tried it. Say 'remove it' to undo." when it said nothing
/// usable. With nothing beyond its voice, light and body, "Made it, and I
/// tried it: …" with no uses (Heron's HOLD on #8180: no yes is asked, so
/// this line is where the person learns what it uses);
/// `extra`, a sentence of its own when not empty, before the undo. None
/// for a made skill that wasn't tried (no script). Journaled.
pub fn tried_line(made: &Made, extra: &str) -> Option<String> {
    let first = TRIED_FIRST
        .lock()
        .unwrap_or_else(|held| held.into_inner())
        .get(&made.sha256)
        .cloned()?;
    let words = first.map(|first| {
        let line = first.split_whitespace().collect::<Vec<_>>().join(" ");
        let line = match line.char_indices().nth(TRIED_WORDS_MOST) {
            Some((at, _)) => &line[..at],
            None => line.as_str(),
        };
        line.trim_end_matches(['.', '!', '?', ' ']).to_owned()
    });
    // With usable words, "Made it" and the words; without, its name.
    let (what, words) = match words.filter(|words| !words.is_empty()) {
        Some(words) => ("it".to_owned(), format!(": {words}")),
        None => (spoken_name(&made.name), String::new()),
    };
    let uses =
        uses_briefly(&made.uses).map_or_else(String::new, |uses| format!(". It uses {uses}"));
    let line = format!("Made {what}{uses}, and I tried it{words}.{extra} Say 'remove it' to undo.");
    // Never the try's words, which may be mail or what the camera saw
    // (the Reviewer-lead's P2 on #8180): only the line's length.
    eprintln!("{}", tried_journal(&line, !uses.is_empty()));
    Some(line)
}

/// What [`tried_line`] journals of its line: its length and whether it
/// named what the skill uses, never its words.
fn tried_journal(line: &str, uses_named: bool) -> String {
    format!(
        "lamp-voice: a made skill is said on with its try ({} chars, {})",
        line.chars().count(),
        if uses_named {
            "uses named"
        } else {
            "no uses named"
        }
    )
}

/// What a made skill uses beyond its voice, light and body, short, for
/// [`tried_line`]: "the camera and the internet"; None when nothing more.
fn uses_briefly(uses: &Uses) -> Option<String> {
    let mut said: Vec<String> = Vec::new();
    let mut say = |part: String| {
        if !said.contains(&part) {
            said.push(part);
        }
    };
    let has = |grant: &str| uses.grants.iter().any(|kept| kept == grant);
    if uses.camera || has("camera") {
        say("the camera".to_owned());
    }
    if uses.listens() || has("microphone") {
        say("the microphone".to_owned());
    }
    if has(crate::skill_task_yes::NET.0) {
        say("the internet".to_owned());
    }
    if has("notes") {
        say("notes".to_owned());
    }
    if has("speech") {
        say("everything the lamp says".to_owned());
    }
    for code in &uses.reads {
        say(format!("your {}", service_name(code)));
    }
    for (code, write) in uses.grants.iter().filter_map(|grant| service_grant(grant)) {
        say(if write {
            format!("sends to {}", service_name(code))
        } else {
            format!("your {}", service_name(code))
        });
    }
    for code in &uses.writes {
        say(format!("sends to {}", service_name(code)));
    }
    if uses.messages {
        say("messages to your phone".to_owned());
    }
    if uses.known_faces {
        say("known faces".to_owned());
    }
    if uses.who {
        say("who is at the lamp".to_owned());
    }
    (!said.is_empty()).then(|| and_list(&said))
}

/// [`note_tried`] for a test's package.
#[cfg(test)]
pub(crate) fn note_tried_here(sha256: &str, first: Option<String>) {
    note_tried(sha256, first);
}

/// A made skill's tried run (#8157) as its keep takes it: passed, what it
/// said first (#8180, for [`tried_line`]); failed, refused with lamp-tasks'
/// words for a repair; nothing to try, kept as before; a try that couldn't
/// be made (journaled) fails closed: nothing kept, [`NOT_TRIED_LINE`] said
/// (#8180).
fn tried_said(tried: crate::make_skill_agent::Tried) -> Result<Option<Option<String>>, Refused> {
    use crate::make_skill_agent::Tried;
    match tried {
        Tried::Passed { said, said_first } => {
            eprintln!("lamp-voice: a made skill passed its tried run ({said} line(s) said)");
            Ok(Some(said_first))
        }
        Tried::Nothing => Ok(None),
        Tried::Failed(why) => {
            eprintln!("lamp-voice: a made skill failed its tried run: not kept");
            Err(Refused(
                NOT_TRIED_PASSED.into(),
                Some(format!(
                    "When the lamp tried the skill once, {why}. Fix its scripts so each runs on \
                     its own, with no arguments, and ends within 30 s; a run step's script (only \
                     in a skill the person's words start) says its success line and its failure \
                     line with lamp.say, and a task step's scripts print what they found."
                )),
            ))
        }
        Tried::NotTried(why) => {
            eprintln!("lamp-voice: a made skill was not tried ({why}): not kept");
            Err(Refused(NOT_TRIED_LINE.into(), None))
        }
    }
}

/// `lamp-skills pack --out OUT FOLDER`: the checks a load makes, its
/// permissions among them, and the package read back as an install would.
/// Its words go to a file beside OUT, in the private folder, so a long
/// answer never blocks it.
fn pack(program: &Path, folder: &Path, out: &Path, name: &str) -> Result<(), Refused> {
    let Some((code, words)) = run_pack(program, folder, out, Duration::from_millis(50))? else {
        return Ok(());
    };
    eprintln!(
        "lamp-voice: a made skill did not pass lamp-skills' check (exit {}): {}",
        code.map_or("none".to_owned(), |code| code.to_string()),
        check_reason(&words, folder, name)
    );
    Err(Refused(
        NOT_PASSED.into(),
        Some(check_lines(&words, folder)),
    ))
}

/// [`pack`]'s run, journaling nothing, looked at every `poll`: none when it
/// passed, else its exit code and its words, at most [`MOST_CHECK_BYTES`].
fn run_pack(
    program: &Path,
    folder: &Path,
    out: &Path,
    poll: Duration,
) -> Result<Option<(Option<i32>, String)>, Refused> {
    let said = out.with_file_name("check.err");
    let stderr = fs::File::create(&said).map_err(|why| {
        eprintln!("lamp-voice: a made skill was not checked: {why}");
        Refused::new(NOT_CHECKED)
    })?;
    let mut command = Command::new(program);
    command
        .arg("pack")
        .arg("--out")
        .arg(out)
        .arg(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr);
    let mut child = crate::process::spawn_named(&mut command).map_err(|why| {
        eprintln!("lamp-voice: a made skill was not checked: {why}");
        Refused::new(NOT_CHECKED)
    })?;
    let began = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if began.elapsed() < PACK_WITHIN => {
                std::thread::sleep(poll);
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Refused::new(NOT_CHECKED_IN_TIME));
            }
        }
    };
    if status.success() {
        return Ok(None);
    }
    let mut words = Vec::new();
    if let Ok(file) = fs::File::open(&said) {
        let _ = file.take(MOST_CHECK_BYTES).read_to_end(&mut words);
    }
    Ok(Some((
        status.code(),
        String::from_utf8_lossy(&words).into_owned(),
    )))
}

/// The check's `said` for a repair's brief: every line, trimmed and joined
/// with " / ", the skill's folder (the lamp's own path) replaced, cut to
/// [`MOST_REPAIR_BYTES`]. Unlike [`check_reason`] its quotes are kept: they
/// are the model's own words going back to it.
fn check_lines(said: &str, folder: &Path) -> String {
    let said = said.replace(&*folder.to_string_lossy(), "<folder>");
    let lines: Vec<&str> = said
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    cut_bytes(&lines.join(" / "), MOST_REPAIR_BYTES).to_owned()
}

/// The check's answer read, at most.
const MOST_CHECK_BYTES: u64 = 8 * 1024;
/// The reason logged, at most, in characters.
const MOST_REASON_CHARS: usize = 200;

/// The check's first line, for the journal (Mobile's #2813 rerun on
/// lamp-0c89, 23 Oct, gave only `exit 1`). lamp-skills' words can quote the
/// skill's, which come from the model and the person's request (the
/// reviewer on #2011), so anything in quotes, the skill's own name and its
/// folder are left out, and the line is cut short.
fn check_reason(said: &str, folder: &Path, name: &str) -> String {
    let mut lines = said.lines().map(str::trim).filter(|line| !line.is_empty());
    let Some(line) = lines.next() else {
        return "it said nothing".into();
    };
    let line = line.strip_prefix("lamp-skills: ").unwrap_or(line);
    // A TOML parse error says where on its first line and why after the
    // quoted source ("unknown field `name`", Mobile's #2813 rerun): the
    // first line that is not the source or its marks is added.
    let because = if line.contains("TOML parse error") {
        lines.find(|line| !line.starts_with('|') && !line.starts_with(|c: char| c.is_ascii_digit()))
    } else {
        None
    };
    let line = match because {
        Some(because) => format!("{line}: {because}"),
        None => line.to_owned(),
    };
    let line = line.replace(&*folder.to_string_lossy(), "<folder>");
    let chars: Vec<char> = line.chars().collect();
    let word = |at: Option<&char>| at.is_some_and(|c| c.is_alphanumeric());
    let mut kept = String::new();
    let mut open: Option<char> = None;
    for (at, &c) in chars.iter().enumerate() {
        let before = at.checked_sub(1).and_then(|at| chars.get(at));
        // An apostrophe in a word ("skill's", "don't") neither opens nor
        // closes a quote.
        let in_word = word(before) && word(chars.get(at + 1));
        // A quote escaped inside a value printed with `{:?}` ("say \"hi\"")
        // neither closes nor opens one (the reviewer-lead's P3 on #3225).
        let escaped = before == Some(&'\\');
        match open {
            Some(quote)
                if !in_word && !escaped && c == if quote == '“' { '”' } else { quote } =>
            {
                kept.push('…');
                kept.push(c);
                open = None;
            }
            Some(_) => {}
            None if !word(before) && matches!(c, '"' | '\'' | '`' | '“') => {
                kept.push(c);
                open = Some(c);
            }
            None => kept.push(c),
        }
    }
    // A quote never closed hides the rest of the line.
    if open.is_some() {
        kept.push('…');
    }
    let kept = if name.is_empty() {
        kept
    } else {
        kept.replace(name, "<skill>")
    };
    cut_chars(&kept, MOST_REASON_CHARS)
}

/// The folder, made 0700 if it is not there; one already there is made
/// 0700 too.
pub(crate) fn ensure_private(directory: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(directory)?;
    fs::set_permissions(directory, fs::Permissions::from_mode(0o700))
}

/// A package a crash left half moved in (`.NAME.tar.new`), deleted.
/// How old a half-moved package must be to be a crash's: older than any
/// keep takes from writing it to moving it in, its check included. Two
/// readers keep the same answers, so a younger one may be another keep's,
/// named in the index a moment before it is moved in (Fourteen's P2 on
/// #3662).
const UNFINISHED_AFTER: Duration = Duration::from_secs(3 * PACK_WITHIN.as_secs());

fn drop_unfinished(directory: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let old = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > UNFINISHED_AFTER);
        if old
            && name
                .to_str()
                .is_some_and(|name| name.starts_with('.') && name.ends_with(".tar.new"))
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// What is kept, oldest first.
/// The made skills' index as kept, for the app's asks
/// (`crate::app_make`): read only.
pub fn entries(directory: &Path) -> Vec<Value> {
    index(directory)
}

fn index(directory: &Path) -> Vec<Value> {
    fs::read(directory.join(INDEX))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<Value>>(&bytes).ok())
        .unwrap_or_default()
}

/// The made skill kept as made from `from`, if it is still kept.
fn kept(directory: &Path, from: &str) -> Option<Made> {
    index(directory)
        .into_iter()
        .find(|entry| entry["from"] == from)
        .and_then(|entry| made_of(directory, &entry))
}

/// An index entry as the [`Made`] it keeps, its package still there.
pub(crate) fn made_of(directory: &Path, entry: &Value) -> Option<Made> {
    let package = directory.join(entry["package"].as_str()?);
    package.is_file().then(|| Made {
        name: entry["name"].as_str().unwrap_or_default().to_owned(),
        version: entry["version"].as_str().unwrap_or_default().to_owned(),
        sha256: entry["sha256"].as_str().unwrap_or_default().to_owned(),
        description: entry["description"].as_str().unwrap_or_default().to_owned(),
        uses: Uses::of_json(&entry["uses"]),
        package,
    })
}

/// The kept skill whose SHA-256 is `sha256`, on or not, its package still
/// there (`crate::long_make`).
pub fn kept_by_sha256(directory: &Path, sha256: &str) -> Option<Made> {
    index(directory)
        .into_iter()
        .find(|entry| entry["sha256"] == sha256)
        .and_then(|entry| made_of(directory, &entry))
}

/// Whether the kept skill `sha256` is on the lamp, as its index entry says
/// (`crate::long_make`).
pub fn is_on(directory: &Path, sha256: &str) -> bool {
    index(directory)
        .iter()
        .any(|entry| entry["sha256"] == sha256 && entry["on"] == true)
}

/// The kept skill `sha256`'s index entry given `key` as `value`, or `key`
/// taken off with none (`crate::long_make::READY_UNTOLD`).
pub fn mark(directory: &Path, sha256: &str, key: &str, value: Option<Value>) {
    index_locked(directory, || mark_in(directory, sha256, key, value));
}

/// [`mark`], its index lock held.
fn mark_in(directory: &Path, sha256: &str, key: &str, value: Option<Value>) {
    let mut entries = index(directory);
    let mut found = false;
    for entry in &mut entries {
        if entry["sha256"] == sha256
            && let Some(entry) = entry.as_object_mut()
        {
            found = true;
            match &value {
                Some(value) => {
                    entry.insert(key.to_owned(), value.clone());
                }
                None => {
                    entry.remove(key);
                }
            }
        }
    }
    if found && let Err(error) = write_index(directory, &entries) {
        eprintln!("lamp-voice: a made skill's {key} was not kept: {error}");
    }
}

/// The kept skill on the lamp whose name is `asked` ([`name_asked`]), to
/// read it back (`make_skill_local::read_back`); none when no skill kept
/// here and put on has that name.
/// The name as written first ([`names_written`]), so a skill named
/// `my-day` is found by `my-day` or "my day" even though [`name_asked`]
/// drops the "my" (#7874).
pub fn kept_on_named(directory: &Path, asked: &str) -> Option<Made> {
    let on: Vec<Value> = index(directory)
        .into_iter()
        .filter(|entry| entry["on"] == true)
        .collect();
    let named = |name: &str| {
        on.iter()
            .find(|entry| entry["name"].as_str() == Some(name))
            .cloned()
    };
    names_written(asked)
        .iter()
        .find_map(|name| named(name))
        .or_else(|| named(&name_asked(asked)))
        .and_then(|entry| made_of(directory, &entry))
}

/// A name as written ([`name_written`]), then without a "skill" after it
/// ("My Day skill" is `my-day-skill`, then `my-day`): the exact names a
/// kept skill is looked up by before [`name_asked`] drops a "my" (#7874).
pub fn names_written(asked: &str) -> Vec<String> {
    let written = name_written(asked);
    let mut names = vec![written.clone()];
    if let Some(cut) = written.strip_suffix("-skill")
        && !cut.is_empty()
    {
        names.push(cut.to_owned());
    }
    names
}

/// The names of the kept skills on the lamp.
pub fn kept_on_names(directory: &Path) -> Vec<String> {
    index(directory)
        .iter()
        .filter(|entry| entry["on"] == true)
        .filter_map(|entry| entry["name"].as_str().map(str::to_owned))
        .collect()
}

/// A name as written, lower case, each run of anything but a letter or a
/// digit one dash, nothing dropped ("my Day" is `my-day`): what
/// [`name_asked`] gives before it drops a "my" or a "skill".
pub fn name_written(asked: &str) -> String {
    asked
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

/// A skill's name as the person or the model gives it, as a kept skill's
/// name is written: lower case, each run of anything but a letter or a
/// digit one dash, no "my" before it or "skill" after it ("my Leaving
/// mail skill" is `leaving-mail`).
pub fn name_asked(asked: &str) -> String {
    let words: Vec<String> = asked
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let mut words = words.as_slice();
    if let [first, rest @ ..] = words
        && first == "my"
        && !rest.is_empty()
    {
        words = rest;
    }
    if let [rest @ .., last] = words
        && last == "skill"
        && !rest.is_empty()
    {
        words = rest;
    }
    words.join("-")
}

/// A name the person gave a skill as they asked for it (#7911: "make a
/// skill called evening rate" was kept as the model's
/// `nightly-dollar-rate`, and "change evening rate" then found none),
/// written as a kept skill's name is ([`name_asked`]) and cut to at most
/// `most` bytes. `None` when it gives no skill's name (no letter first,
/// or letters a skill's name can't have): the maker's own name stands.
pub fn given_name(said: &str, most: usize) -> Option<String> {
    let name = name_asked(said);
    let name = cut_bytes(&name, most).trim_end_matches('-');
    (name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'))
    .then(|| name.to_owned())
}

/// A made skill's `name` and its marked card, with the name the person
/// gave (`given`, [`given_name`]) in its place when they gave one: the
/// maker's own name only when they gave none (#7911). A clash with a
/// skill on the lamp is [`free_name`]'s after this, as before.
fn named_as_given(
    name: String,
    marked: String,
    given: Option<&str>,
    most: usize,
) -> (String, String) {
    let Some(said) = given else {
        return (name, marked);
    };
    match given_name(said, most) {
        Some(given) if given != name => {
            eprintln!(
                "lamp-voice: a made skill takes the name its person gave: {given}, not {name}"
            );
            let marked = renamed_card(&marked, &given);
            (given, marked)
        }
        Some(_) => (name, marked),
        None => {
            eprintln!("lamp-voice: a made skill's given name is no skill's name: {name} stands");
            (name, marked)
        }
    }
}

/// A written name (`lamp-test-email-2`, as [`name_asked`] writes one) with
/// each number said in words written as digits, the same on both sides of
/// a match: speech gives "lamp test email two" for a skill named with a
/// `2` (lamp-9adf, 12 Nov, #6223's rows). Zero to nineteen, the tens to
/// ninety, and a tens word with a unit after it as one number ("twenty
/// one" is `21`); any other word is left as it is.
pub fn name_digits(name: &str) -> String {
    const UNITS: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 8] = [
        "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    let unit = |word: &str| UNITS.iter().position(|said| *said == word);
    let tens = |word: &str| {
        TENS.iter()
            .position(|said| *said == word)
            .map(|at| 20 + 10 * at)
    };
    let words: Vec<&str> = name.split('-').collect();
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    let mut at = 0;
    while at < words.len() {
        let word = words[at];
        if let Some(tens) = tens(word) {
            match words.get(at + 1).and_then(|next| unit(next)) {
                Some(one) if (1..=9).contains(&one) => {
                    out.push((tens + one).to_string());
                    at += 2;
                }
                _ => {
                    out.push(tens.to_string());
                    at += 1;
                }
            }
        } else {
            out.push(unit(word).map_or_else(|| word.to_owned(), |number| number.to_string()));
            at += 1;
        }
    }
    out.join("-")
}

/// Keep `made` in the index, as made from `from`, and let the oldest
/// go past [`KEPT_MOST`], their packages with them. Written whole beside
/// it and moved over it.
///
/// One entry a skill: the same bytes, or the same name not on, are
/// replaced, its `on` kept, never listed twice (lamp-9adf, 3 Nov 16:15: a
/// skill made twice listed twice pushed out a skill that was on).
/// Eviction lets go the oldest that is not on, never the one just kept;
/// with every other one on, all are kept, past the cap. A package another
/// entry still names stays. `toml_sha256` is its `skill.toml`'s (with its
/// code, [`made_words`]), so a make of the same words is known as the
/// person's own ([`free_name`]).
#[cfg(test)]
fn remember(
    directory: &Path,
    from: &str,
    made: &Made,
    added: bool,
    toml_sha256: &str,
) -> io::Result<()> {
    remember_with(directory, from, made, (added, None), toml_sha256)
}

/// `made` kept in the index as the comment above `remember` says, with
/// who made it (`made_with`, [`MADE_WITH`]) in its entry when its card
/// says so.
fn remember_with(
    directory: &Path,
    from: &str,
    made: &Made,
    added: (bool, Option<&str>),
    toml_sha256: &str,
) -> io::Result<()> {
    index_locked(directory, || {
        remember_in(directory, from, made, added, toml_sha256)
    })
}

/// [`remember_with`], its index lock held.
fn remember_in(
    directory: &Path,
    from: &str,
    made: &Made,
    (added, made_with): (bool, Option<&str>),
    toml_sha256: &str,
) -> io::Result<()> {
    let mut entries = index(directory);
    let mut entry = json!({
        "from": from,
        "name": made.name,
        "version": made.version,
        "sha256": made.sha256,
        "toml_sha256": toml_sha256,
        "description": made.description,
        "uses": made.uses.json(),
        "package": made.package.file_name().and_then(|name| name.to_str()).unwrap_or_default(),
        "at_unix_ms": SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64),
    });
    let mut gone = Vec::new();
    entries.retain(|old| {
        let same = old["sha256"] == made.sha256.as_str()
            || (old["name"] == made.name.as_str() && old["on"] != true);
        if same {
            // The same bytes on the lamp stay on.
            if old["on"] == true {
                entry["on"] = json!(true);
            }
            gone.push(old.clone());
        }
        !same
    });
    if added {
        entry["added"] = json!("file");
    }
    if let Some(made_with) = made_with {
        entry[MADE_WITH] = json!(made_with);
    }
    // A change of the person's own made skill, on, under its name
    // ([`ChangeAs`]): which one it changes, kept under its `old` once on.
    if let Some(change) = change_as().filter(|change| change.name == made.name)
        && change.sha256 != made.sha256
        && entries
            .iter()
            .any(|old| old["sha256"] == change.sha256.as_str() && old["on"] == true)
    {
        entry["changes"] = json!({ "sha256": change.sha256, "was_off": change.was_off });
    }
    entries.push(entry);
    while entries.len() > KEPT_MOST {
        // The newest, just kept, is never let go.
        let newest = entries.len() - 1;
        let Some(oldest) = entries[..newest]
            .iter()
            .position(|entry| entry["on"] != true)
        else {
            break;
        };
        gone.push(entries.remove(oldest));
    }
    for old in gone {
        if let Some(package) = old["package"]
            .as_str()
            .filter(|name| !name.is_empty() && !name.contains('/') && !name.starts_with('.'))
            .filter(|name| {
                entries
                    .iter()
                    .all(|entry| packages_named(entry).all(|named| named != *name))
            })
        {
            let _ = fs::remove_file(directory.join(package));
        }
    }
    write_index(directory, &entries)
}

/// The write steps' exact contents of a `skill.toml`, as `lamp-skills`
/// sends them and `lamp-services` hashes them (#6066).
pub fn writes_in(toml: &str) -> Vec<Value> {
    let Ok(table) = toml::from_str::<toml::Table>(toml) else {
        return Vec::new();
    };
    table
        .get("do")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|step| step.get("write"))
        .filter_map(write_content)
        .collect()
}

/// Keep the writes of the kept skill `sha256` beside it in the index.
fn note_writes(directory: &Path, sha256: &str, writes: &[Value]) -> io::Result<()> {
    index_locked(directory, || note_writes_in(directory, sha256, writes))
}

/// [`note_writes`], its index lock held.
fn note_writes_in(directory: &Path, sha256: &str, writes: &[Value]) -> io::Result<()> {
    let mut entries = index(directory);
    for entry in &mut entries {
        if entry["sha256"] == sha256 {
            entry["writes"] = json!(writes);
        }
    }
    write_index(directory, &entries)
}

/// What the made skill `sha256` starts on and uses, kept as `"clash"`
/// beside it (`crate::made_clash::signature`).
fn note_clash(directory: &Path, sha256: &str, signature: Value) -> io::Result<()> {
    index_locked(directory, || note_clash_in(directory, sha256, signature))
}

/// [`note_clash`], its index lock held.
fn note_clash_in(directory: &Path, sha256: &str, signature: Value) -> io::Result<()> {
    let mut entries = index(directory);
    for entry in &mut entries {
        if entry["sha256"] == sha256 {
            entry["clash"] = signature.clone();
        }
    }
    write_index(directory, &entries)
}

/// Keep the made skill `sha256`'s own words (`asks`, with
/// [`ASKS_ENVIRONMENT`] on) beside it in the index, for [`asks_taken`]
/// while it is kept and not on. With the switch off, or no asks, the
/// index is untouched.
fn note_asks(directory: &Path, sha256: &str, toml: &str) -> io::Result<()> {
    index_locked(directory, || note_asks_in(directory, sha256, toml))
}

/// [`note_asks`], its index lock held.
fn note_asks_in(directory: &Path, sha256: &str, toml: &str) -> io::Result<()> {
    if !asks_on() {
        return Ok(());
    }
    let asks: Vec<String> = toml::from_str::<toml::Table>(toml)
        .ok()
        .and_then(|table| table.get("asks").cloned())
        .and_then(|asks| asks.as_array().cloned())
        .into_iter()
        .flatten()
        .filter_map(|ask| ask.as_str().map(str::to_owned))
        .collect();
    if asks.is_empty() {
        return Ok(());
    }
    let mut entries = index(directory);
    for entry in &mut entries {
        if entry["sha256"] == sha256 {
            entry["asks"] = json!(asks);
        }
    }
    write_index(directory, &entries)
}

/// The writes kept with the made skill `sha256` ([`note_writes`]): what
/// the person's yes approves. None for a skill that writes nothing.
pub fn writes_of(directory: &Path, sha256: &str) -> Vec<Value> {
    index(directory)
        .into_iter()
        .find(|entry| entry["sha256"] == sha256)
        .and_then(|entry| entry["writes"].as_array().cloned())
        .unwrap_or_default()
}

/// The made skills' index written whole (`crate::make_no_asks`: a skill
/// removed with no yes kept aside, or put back).
pub(crate) fn write_entries(directory: &Path, entries: &[Value]) -> io::Result<()> {
    write_index(directory, entries)
}

/// The lock beside the index that [`index_locked`] holds.
const INDEX_LOCK: &str = ".made.lock";

std::thread_local! {
    /// How deep this thread is in [`index_locked`].
    static INDEX_HELD: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// This thread's hold in [`index_locked`], let go when dropped.
struct IndexHeld {
    _lock: Option<fs::File>,
}

impl Drop for IndexHeld {
    fn drop(&mut self) {
        INDEX_HELD.with(|held| held.set(held.get().saturating_sub(1)));
    }
}

/// `edit`, a read and write of the index in `directory`, done holding the
/// index's lock ([`INDEX_LOCK`] beside it, an advisory `flock`, which
/// holds threads and processes alike): the coordinator
/// (`crate::long_make::heard`) and the second route's worker both write
/// it, and neither loses the other's write (El's P3 on #7774). Nested on
/// one thread, the lock held already is kept. With no lock to be had (no
/// folder yet), done as before.
pub(crate) fn index_locked<T>(directory: &Path, edit: impl FnOnce() -> T) -> T {
    let nested = INDEX_HELD.with(|held| {
        held.set(held.get() + 1);
        held.get() > 1
    });
    let _held = IndexHeld {
        _lock: (!nested)
            .then(|| {
                fs::OpenOptions::new()
                    .create(true)
                    .truncate(false)
                    .write(true)
                    .open(directory.join(INDEX_LOCK))
                    .and_then(|file| file.lock().map(|()| file))
                    .ok()
            })
            .flatten(),
    };
    edit()
}

/// The index written whole beside it and moved over it.
fn write_index(directory: &Path, entries: &[Value]) -> io::Result<()> {
    let new = directory.join(format!(".{INDEX}.new"));
    let mut file = fs::File::create(&new)?;
    file.write_all(&serde_json::to_vec(entries).map_err(io::Error::other)?)?;
    file.sync_all()?;
    fs::rename(&new, directory.join(INDEX))
}

/// Mark the kept skill `sha256` to go on at `now_unix_ms`, as
/// `goes_on_at_unix_ms` beside its package: the narrow "put on as made"
/// entry the manage helper holds `install_made` to ([`going_on`]), written
/// by the voice alone, right before it asks the helper. No yes is faked:
/// a made skill goes on with no spoken yes (the owner, 10 Nov: the app's
/// MAKE IT and the voice ask are the ask, #5977). Whether one was marked.
pub fn goes_on(directory: &Path, sha256: &str, now_unix_ms: u64) -> io::Result<bool> {
    index_locked(directory, || goes_on_in(directory, sha256, now_unix_ms))
}

/// [`goes_on`], its index lock held.
fn goes_on_in(directory: &Path, sha256: &str, now_unix_ms: u64) -> io::Result<bool> {
    let mut entries = index(directory);
    let mut found = false;
    for entry in &mut entries {
        if entry["sha256"] == sha256 {
            entry["goes_on_at_unix_ms"] = json!(now_unix_ms);
            if let Some(entry) = entry.as_object_mut() {
                entry.remove("not_on");
            }
            found = true;
        }
    }
    if found {
        write_index(directory, &entries)?;
    }
    Ok(found)
}

/// The name of the kept skill `sha256` if it was marked to go on
/// ([`goes_on`]) within [`GOES_ON_WITHIN`] before `now_unix_ms` and is not
/// on yet: what lamp-skills' manage helper holds `install_made` to, by its
/// own clock. A kept SHA-256 never marked, marked too long ago, marked
/// after `now_unix_ms` (a clock gone back) or on already is none.
pub fn going_on(directory: &Path, sha256: &str, now_unix_ms: u64) -> Option<String> {
    let within = GOES_ON_WITHIN.as_millis() as u64;
    index(directory)
        .into_iter()
        .find(|entry| entry["sha256"] == sha256)
        .filter(|entry| entry["on"] != true)
        .filter(|entry| {
            entry["goes_on_at_unix_ms"]
                .as_u64()
                .is_some_and(|at| at <= now_unix_ms && now_unix_ms - at <= within)
        })
        .map(|entry| entry["name"].as_str().unwrap_or_default().to_owned())
}

/// Why the kept skill `sha256` didn't go on, in plain words, kept beside it
/// as `not_on`: the app's and the counts' "not on" ([`crate::app_make`],
/// [`crate::made_counts`]).
fn not_on(directory: &Path, sha256: &str, why: &str) {
    not_on_said(directory, sha256, why, None);
}

/// [`not_on`], with the manage helper's own words `said` when its check
/// refused it, kept as `check_said` ([`check_said`]) in the same write:
/// a settle poll never reads the one without the other (El's P3 on #7243).
/// The check's words are only of the refusal they came with: none, and
/// any kept before is dropped.
fn not_on_said(directory: &Path, sha256: &str, why: &str, said: Option<&str>) {
    index_locked(directory, || not_on_said_in(directory, sha256, why, said));
}

/// [`not_on_said`], its index lock held.
fn not_on_said_in(directory: &Path, sha256: &str, why: &str, said: Option<&str>) {
    let said = said.and_then(check_said);
    let mut entries = index(directory);
    let mut found = false;
    for entry in &mut entries {
        if entry["sha256"] == sha256 && entry["on"] != true {
            entry["not_on"] = json!(why);
            match &said {
                Some(said) => entry["check_said"] = json!(said),
                None => {
                    if let Some(entry) = entry.as_object_mut() {
                        entry.remove("check_said");
                    }
                }
            }
            found = true;
        }
    }
    if found && let Err(error) = write_index(directory, &entries) {
        eprintln!("lamp-voice: a made skill not on, and why not kept: {error}");
    }
}

/// The most bytes of the manage helper's own refusal kept beside a kept
/// skill ([`check_said`]).
const MOST_CHECK_SAID_BYTES: usize = 300;

/// The manage helper's own words `said` when its check refused a kept
/// skill, as they are kept beside it as `check_said` ([`not_on_said`]):
/// its "not installed: " cut off, no control characters, at most
/// [`MOST_CHECK_SAID_BYTES`]; none when nothing is left. What the app is
/// told of a skill added from a file left off
/// (`crate::upload_skill::left_off_why`), as the skills page says why a
/// skill doesn't load. Never said aloud.
fn check_said(said: &str) -> Option<String> {
    let said = said.trim();
    let said = said.strip_prefix("not installed: ").unwrap_or(said);
    let said: String = said
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let said = cut_bytes(said.trim(), MOST_CHECK_SAID_BYTES);
    (!said.is_empty()).then(|| said.to_owned())
}

/// What the lamp says once a made skill is on (the owner, 10 Nov: no
/// "Shall I put it on the lamp?" any more): its name, then what it does as
/// its description says and what it uses, so the person hears what went on
/// with no yes asked (App Only's P1 on #5985, the 11:47 ruling's
/// read-back). No "say take it off" (the owner, 10 Nov: the person
/// removes it in the app when they want).
pub fn on_line(made: &Made) -> String {
    let name = spoken_name(&made.name);
    // A task for the lamp's agent (`LAMP_MAKE_NO_CANNOT`, #7234): what the
    // agent will do and when, never said as made, its description whole.
    let does = lowered_first(made.description.trim().trim_end_matches(['.', '!', '?']));
    // A task for the lamp's agent (`LAMP_MAKE_NO_CANNOT`, #7234): what the
    // agent will do and when, never said as made.
    if made.uses.agent_task {
        return format!("I can have the lamp's agent do that, as {name}: {does}.");
    }
    // One that sends or writes is said whole, its every recipient and word
    // in its description, and ends as that does: it waits for the
    // person's yes (#6066), never on a word for them to repeat.
    // One with code of its own alike (#6307): its grants and its wait;
    // put on at once ([`code_goes_on_at_once`]), its grants and that it's on.
    if code_goes_on_at_once(made) {
        let mut said = format!("I made {name}, and it's on: {does}");
        if !said.ends_with(['.', '!', '?']) {
            said.push('.');
        }
        return said;
    }
    if !made.uses.writes.is_empty() || made.uses.code {
        let mut said = format!("I made {name}: {does}");
        if !said.ends_with(['.', '!', '?']) {
            said.push('.');
        }
        return said;
    }
    if does.is_empty() {
        return format!("I made {name}, and it's on.");
    }
    let uses = made.uses.spoken();
    let using = if uses == "nothing" {
        String::new()
    } else {
        format!(", using {uses}")
    };
    // What it uses goes with what it does, before how often it starts on
    // its own (#6066 (a)), its own sentence.
    let line = match does.split_once(MANNERS_BEGIN) {
        Some((what, manners)) => format!(
            "I made {name}, and it's on: {}{using}. {}{manners}.",
            what.trim_end_matches('.'),
            MANNERS_BEGIN.trim_start()
        ),
        None => format!("I made {name}, and it's on: {does}{using}."),
    };
    quote_cut_to_fit(&line, most_line_bytes())
}

/// The most bytes of a line [`in_their_language`] frames with its note
/// still within the say service's [`crate::say::MOST_WORDS_BYTES`]: the
/// app's "I made" line is said as that note (`app_make::say_note`), and a
/// cut turn's as written, within the same 900 (Heron's and Twelve's P2 on
/// #7977).
pub fn most_line_bytes() -> usize {
    crate::say::MOST_WORDS_BYTES - in_their_language("").len() - ASKS_TOLD.len()
}

/// What a line ends a cut quote with.
const QUOTE_CUT: char = '…';

/// `line` within `most` bytes by cutting the say's words it quotes
/// ("says “…”", [`step_plainly`]) at a word, or a letter where there is
/// none, ending on [`QUOTE_CUT`]: a description of what it says, never the
/// say itself, which the skill says whole. As it is when it fits, or when
/// it quotes nothing to cut.
pub fn quote_cut_to_fit(line: &str, most: usize) -> String {
    if line.len() <= most {
        return line.to_owned();
    }
    // The asks it quotes are kept whole (#10680): a say after them is cut.
    let asked = asks_quoted(line).1;
    let Some(start) = line[asked..]
        .find('“')
        .map(|open| asked + open + '“'.len_utf8())
    else {
        return line.to_owned();
    };
    let Some(close) = line[start..].find('”').map(|at| start + at) else {
        return line.to_owned();
    };
    let quoted = &line[start..close];
    let over = line.len() - most + QUOTE_CUT.len_utf8();
    let mut end = quoted.len().saturating_sub(over);
    while !quoted.is_char_boundary(end) {
        end -= 1;
    }
    if let Some(space) = quoted[..end].rfind(' ').filter(|space| *space > 0) {
        end = space;
    }
    let kept = quoted[..end].trim_end_matches([' ', ',', '.', '!', '?']);
    format!("{}{kept}{QUOTE_CUT}{}", &line[..start], &line[close..])
}

/// What the lamp says when a made skill that sends or writes, already
/// approved for what it sends, is read back by voice
/// (`make_skill_local::read_back`): its say-back as [`on_line`] has it,
/// not ending on [`WAITS_FOR_YES`], then [`APPROVED_ALREADY`]. Nothing is
/// asked.
pub fn approved_line(made: &Made) -> String {
    let line = on_line(made);
    let line = line
        .strip_suffix(WAITS_FOR_YES.trim_start())
        .unwrap_or(&line)
        .trim_end();
    let line = line.strip_prefix("I made ").unwrap_or(line);
    format!("Your {line} {APPROVED_ALREADY}")
}

/// How [`approved_line`] ends.
pub const APPROVED_ALREADY: &str = "You agreed to it, so it sends as it says.";

/// What the lamp says of a made skill that sends or writes when the turn
/// it was made in was cut (App Only's P2 on #6142): said through the say
/// service, its say-back never told the voice's model with its
/// `approve_id`, so no yes the person gives later can approve it
/// (`crate::skill_write_yes`). Its name and that it waits for the yes, in
/// [`WAITS_FOR_YES`]'s words, then that what it sends wasn't said, so it
/// sends nothing yet: never "it's on" alone, and no word to repeat.
pub fn cut_write_line(made: &Made) -> String {
    format!(
        "I made {}.{WAITS_FOR_YES} {CUT_WRITE_UNSAID}",
        spoken_name(&made.name)
    )
}

/// How [`cut_write_line`] ends.
pub const CUT_WRITE_UNSAID: &str =
    "I couldn't tell you just now what it sends, so it sends nothing yet.";

/// What the lamp says of a made skill with code of its own when the turn
/// it was made in was cut (#6307), as [`cut_write_line`] for a write: its
/// say-back never reached the person with its `approve_id`, so no yes can
/// put it on. Its name, [`RUNS_AFTER_YES`], then [`CUT_CODE_UNSAID`].
///
/// With `LAMP_MAKE_NO_CANNOT` on (lamp-9adf, 16 Nov: "I couldn't tell you
/// just now what its code may use, so it isn't on." was a dead end, the
/// grants known all along): what its code may use, or what the lamp's agent
/// does, every grant said, then [`CUT_ASK_AGAIN`] (asked again, the make's
/// one ask reads it back and waits for the yes again,
/// `make_skill_local::OneAsk`), and each service in `needs` not linked
/// yet ([`needs_link`]) named with where to link it ([`unlinked_said`]).
pub fn cut_code_line(made: &Made, needs: Option<&[Value]>) -> String {
    let name = spoken_name(&made.name);
    if crate::make_no_cannot::on() {
        let uses = if made.uses.agent_task {
            format!(
                "I can have the lamp's agent do {name}.{}",
                agent_said(&made.uses.grants)
            )
        } else {
            format!("I made {name}.{}", code_said_as(&made.uses.grants, false))
        };
        return format!(
            "{uses} {CUT_ASK_AGAIN}{}",
            unlinked_said(needs.unwrap_or_default())
        );
    }
    format!("I made {name}.{RUNS_AFTER_YES} {CUT_CODE_UNSAID}")
}

/// How [`cut_code_line`] ends with `LAMP_MAKE_NO_CANNOT` on, before any
/// service to link.
pub const CUT_ASK_AGAIN: &str =
    "It isn't on yet: ask me for it again, and I'll read it back for your yes.";

/// Each service of `needs` ([`needs_link`]) not linked yet, named, and
/// where to link it: " Linear isn't linked yet; link it in the app." None
/// with none.
pub fn unlinked_said(needs: &[Value]) -> String {
    let names: Vec<&str> = needs
        .iter()
        .filter_map(|need| need["name"].as_str())
        .collect();
    if names.is_empty() {
        return String::new();
    }
    let (names, are) = (
        names.join(" and "),
        if names.len() == 1 { "isn't" } else { "aren't" },
    );
    format!(" {names} {are} linked yet; link it in the app.")
}

/// How [`cut_code_line`] ends.
pub const CUT_CODE_UNSAID: &str =
    "I couldn't tell you just now what its code may use, so it isn't on.";

/// Why a skill with code of its own is never put on at once ([`put_on`],
/// #6307): the app's MAKE IT comes before its grants are said, and its yes
/// is taken by voice only, after its say-back ([`put_on_agreed`]), which
/// the lamp says of an app's make too ([`code_asked`]).
pub const CODE_BY_VOICE: &str = "a skill that runs its own code goes on only once you agree to it out loud at the lamp, after it says what that code may use";

/// The kept skill `sha256`, with code of its own and made from the app,
/// said back aloud at `now_unix_ms` (#6307, `crate::app_make`): kept as
/// asked, `code_asked_at_unix_ms`, so the voice's second route takes its
/// yes once that say-back is said ([`code_asked_in`]).
pub fn code_asked(directory: &Path, sha256: &str, now_unix_ms: u64) {
    index_locked(directory, || {
        code_asked_locked(directory, sha256, now_unix_ms)
    });
}

/// [`code_asked`], its index lock held.
fn code_asked_locked(directory: &Path, sha256: &str, now_unix_ms: u64) {
    let mut entries = index(directory);
    let mut found = false;
    for entry in &mut entries {
        if entry["sha256"] == sha256 && entry["on"] != true && entry["uses"]["code"] == true {
            entry["code_asked_at_unix_ms"] = json!(now_unix_ms);
            found = true;
        }
    }
    if found && let Err(error) = write_index(directory, &entries) {
        eprintln!("lamp-voice: a made skill with code of its own: its ask not kept: {error}");
    }
}

/// The newest kept skill with code of its own asked about from the app
/// ([`code_asked`]) within `within_ms` before `now_unix_ms` and not on:
/// whose say-back, once said, waits for the person's yes.
pub fn code_asked_in(directory: &Path, now_unix_ms: u64, within_ms: u64) -> Option<Made> {
    index(directory)
        .into_iter()
        .filter(|entry| entry["on"] != true && entry["uses"]["code"] == true)
        .filter_map(|entry| {
            let at = entry["code_asked_at_unix_ms"].as_u64()?;
            (at <= now_unix_ms && now_unix_ms - at <= within_ms).then_some((at, entry))
        })
        .max_by_key(|(at, _)| *at)
        .and_then(|(_, entry)| made_of(directory, &entry))
}

/// Put the kept skill with code of its own whose SHA-256 is `sha256` on the
/// lamp, on the person's yes to its say-back (#6307,
/// `crate::skill_write_yes`): as [`put_on`], by that SHA-256 alone, so only
/// the very package said back, every byte of its code with it, goes on; a
/// changed script is another package and asks again. Refused for a kept
/// skill with no code: this path is its yes alone. Its name once on, or why
/// not, in plain words.
pub fn put_on_agreed(keeping: &Keeping, sha256: &str) -> Result<String, String> {
    let code = index(&keeping.directory)
        .into_iter()
        .find(|entry| entry["sha256"] == sha256)
        .is_some_and(|entry| entry["uses"]["code"] == true);
    if !code {
        return Err("the lamp no longer has it".into());
    }
    let now_unix_ms = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64);
    put_on_within(
        &keeping.directory,
        &keeping.manage,
        sha256,
        now_unix_ms,
        PUT_ON_WAIT,
    )
}

/// How [`manners_plainly`]'s sentence begins.
const MANNERS_BEGIN: &str = " It starts on its own";

/// What the voice's model is told to say of a made skill: `line`'s
/// content in the language of the conversation, every part of it (what it
/// does, when, and what it uses or reads: with no spoken yes, the only
/// read-back the person hears; Thirteen's and App Only's P2 on #6032),
/// the skill's name and any service's name kept as written and nothing
/// added (the owner, 10 Nov:
/// "đồng bộ luôn"; a fixed English line said as it is, "Say exactly",
/// was English to a person speaking Vietnamese). The model is the voice
/// itself, whose character already speaks the owner's language
/// (`crate::language::instruction`). Used by the voice's tool answer and
/// by the say service's note for an app's or a file's skill.
pub fn in_their_language(line: &str) -> String {
    let asks = if asks_named(line).is_empty() {
        ""
    } else {
        ASKS_TOLD
    };
    format!(
        "{ALREADY_DONE}Tell the person this, in the language of the conversation, every part \
         of it, leaving nothing out: what the skill does, when, and what it uses or reads. \
         {asks}Keep the skill's name and any service's name as written, and add nothing else: \
         \"{line}\""
    )
}

/// What [`in_their_language`] adds for a line that quotes the words that
/// start the skill ([`asks_named`]). On lamp-74ff, 15 Dec (build 20631,
/// #10680), the voice's model said a made one-word skill back in 7 words
/// naming only the person's "party", "ocean" or "candle", never the kept
/// "party time": the person never heard the words that start it.
pub const ASKS_TOLD: &str = "Say the words that start it exactly as quoted after “you say”, every \
                             word, as written, never only the person's own word. ";

/// What a note of a make's line begins with: it has happened already, so
/// the model only speaks. On lamp-74ff, 10 Nov 17:43, the say service's
/// note of an app's made skill was taken by the model as an ask to make
/// it, and `make_skill` called (refused, no one spoke) in place of the line.
pub const ALREADY_DONE: &str = "This has happened already and nothing is left to do: call no \
                                tool, make_skill least of all; only speak. ";

/// What the voice's model is told to say of a skill it couldn't make:
/// `line` ([`not_made_line`]) in the language of the conversation, the
/// reason and what to try whole.
pub fn not_made_in_their_language(line: &str) -> String {
    format!("{ALREADY_DONE}{NOT_MADE_TOLD}\"{line}\"")
}

/// What [`not_made_in_their_language`] tells the model after
/// [`ALREADY_DONE`], before the quoted line. It is this one make's outcome
/// alone (Fourteen on lamp-9adf, 17 Nov 21:37: one make not made was told
/// on as "my skill-making isn't working", kept in the thread as the lamp's
/// words, and later turns answered a made skill's turn-off, turn-on and
/// remove from that belief with no call).
const NOT_MADE_TOLD: &str = "Tell the person this, in the language of the conversation, every \
                             part of it, leaving nothing out: that the skill wasn't made, why, \
                             and what to try. It is this one ask's outcome alone: say it of this \
                             skill, never that making skills isn't working; a later ask to make, \
                             remove, or turn a skill off or on calls make_skill again. Add \
                             nothing else: ";

/// Whether `note` is the lamp's note of a skill made: it opens on
/// [`ALREADY_DONE`] and isn't [`not_made_in_their_language`]'s note of
/// one not made. `LAMP_ACTION_CLAIM_CHECKED` counts only these as the
/// turn's make (#7128).
pub fn tells_made(note: &str) -> bool {
    note.strip_prefix(ALREADY_DONE)
        .is_some_and(|told| !told.starts_with(NOT_MADE_TOLD))
}

/// What the lamp says when a kept skill couldn't be put on: why, in the
/// plain words [`put_on`] gives.
pub fn not_on_line(why: &str) -> String {
    format!("I made it but couldn't put it on: {why}.")
}

/// [`not_on_line`] for a task for the lamp's agent (`LAMP_MAKE_NO_CANNOT`,
/// #7234), never said as made.
pub fn agent_not_on_line(why: &str) -> String {
    format!("I couldn't set that up for the lamp's agent: {why}.")
}

/// What a skill does, said after a colon: "Dims the light" as "dims the
/// light", never a word all in capitals ("LED").
pub fn lowered_first(does: &str) -> String {
    let mut letters = does.chars();
    match (letters.next(), letters.clone().next()) {
        (Some(first), second) if !second.is_some_and(char::is_uppercase) => {
            first.to_lowercase().chain(letters).collect()
        }
        _ => does.to_owned(),
    }
}

/// A skill's name as it is said: its dashes as spaces.
pub fn spoken_name(name: &str) -> String {
    name.replace('-', " ")
}

/// Put the made skill `made`, just kept and checked, on the lamp at once
/// (the owner, 10 Nov: a made skill goes on with no spoken yes; the app's
/// MAKE IT and the voice ask are the ask, #5977): marked to go on by the lamp's
/// own clock ([`goes_on`]), then asked of the manage helper at
/// `keeping.manage` by its SHA-256 alone, which installs only those bytes,
/// held again to the cap ([`put_on_within`]). On; or why not, in plain
/// words, kept beside it.
pub fn put_on(keeping: &Keeping, made: &Made) -> Result<(), String> {
    // One with code of its own never goes on at once (#6307): only on the
    // person's yes to its say-back ([`put_on_agreed`]), so here, where no
    // yes is (the app's MAKE IT), it is left off and why kept beside it.
    if made.uses.code {
        eprintln!(
            "lamp-voice: a made skill with code of its own was not put on at once: {}",
            made.name
        );
        not_on(&keeping.directory, &made.sha256, CODE_BY_VOICE);
        return Err(CODE_BY_VOICE.into());
    }
    let now_unix_ms = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64);
    put_on_within(
        &keeping.directory,
        &keeping.manage,
        &made.sha256,
        now_unix_ms,
        PUT_ON_WAIT,
    )
    .map(|_| ())
}

/// [`put_on`] of the kept skill `sha256` in `directory`, marked at
/// `now_unix_ms`, through the helper at `socket`, waiting at most `wait`
/// for it: its name once on, or why not, in plain words, kept beside it
/// as `not_on`. One on already is on.
pub fn put_on_within(
    directory: &Path,
    socket: &Path,
    sha256: &str,
    now_unix_ms: u64,
    wait: Duration,
) -> Result<String, String> {
    let Some(entry) = index(directory)
        .into_iter()
        .find(|entry| entry["sha256"] == sha256)
    else {
        return Err("the lamp no longer has it".into());
    };
    let name = entry["name"].as_str().unwrap_or_default().to_owned();
    if entry["on"] == true {
        return Ok(name);
    }
    // Why, and the helper's own words when its check refused it, kept in
    // one write, so nobody reads the one without the other.
    let refused_said = |why: String, said: Option<&str>| {
        eprintln!("lamp-voice: a made skill was not put on: {name}: {why}");
        not_on_said(directory, sha256, &why, said);
        Err(why)
    };
    let refused = |why: String| refused_said(why, None);
    if let Err(error) = goes_on(directory, sha256, now_unix_ms) {
        eprintln!("lamp-voice: a made skill: its mark to go on not kept: {error}");
        return refused("the lamp couldn't keep it".into());
    }
    // A helper not there (no socket, or nobody listening) never puts it on:
    // only one asked and silent may still (the reviewer's P3 on #2424).
    let Some(answer) = crate::tools::reached(socket, &json!({ "install_made": sha256 }), wait)
    else {
        return refused(NOT_REACHED.into());
    };
    match answer.as_ref().map(|answer| answer.get("done").is_some()) {
        // No answer in time: the helper may still put it on.
        None => refused(NOT_SAID_IN_TIME.into()),
        Some(true) => {
            let written = index_locked(directory, || {
                let mut entries = index(directory);
                for entry in &mut entries {
                    if entry["sha256"] == sha256 {
                        entry["on"] = json!(true);
                        if let Some(entry) = entry.as_object_mut() {
                            entry.remove("not_on");
                            entry.remove("check_said");
                        }
                    }
                }
                // A change (`crate::made_change`): the helper put it in its
                // old one's folder, so that one is kept under its `old`.
                let gone = changed_in_place(&mut entries, sha256, now_unix_ms);
                write_index(directory, &entries)?;
                drop_packages(directory, gone, &entries);
                Ok::<(), io::Error>(())
            });
            if let Err(error) = written {
                eprintln!("lamp-voice: a made skill is on, but not marked so: {error}");
            }
            eprintln!("lamp-voice: a made skill is on the lamp: {name}, sha256 {sha256}");
            Ok(name)
        }
        Some(false) => {
            let why = answer
                .as_ref()
                .and_then(|answer| answer["refused"].as_str())
                .unwrap_or("");
            // One they put on another way has its name (#2414): said, not
            // replaced.
            if why.contains("put on another way") || why.contains("never takes its place") {
                return refused(format!(
                    "a skill called {} is already on the lamp",
                    spoken_name(&name)
                ));
            }
            eprintln!("lamp-voice: the skills helper refused a made skill: {why}");
            refused_said("the lamp's check didn't let it on".into(), Some(why))
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `text`'s first `most` bytes, cut on a character.
fn cut_bytes(text: &str, most: usize) -> &str {
    let mut at = most.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    &text[..at]
}

/// [`cut_chars`], cut back to a whole word when it cuts.
fn cut_words(text: &str, most: usize) -> String {
    let cut = cut_chars(text, most);
    match cut.strip_suffix('…') {
        Some(head) => match head.rsplit_once(' ') {
            Some((words, _)) if !words.is_empty() => {
                format!("{}…", words.trim_end_matches([',', ';', ':']))
            }
            _ => cut,
        },
        None => cut,
    }
}

/// `text` on one line, at most `most` characters, cut only where a
/// sentence ends, or else where a word ends, never mid-word and never with
/// "…": what is left ends as a sentence (#5977).
fn cut_sentences(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some((at, _)) = line.char_indices().nth(most) else {
        return line;
    };
    let head = &line[..at];
    // A sentence ends at '.', '!' or '?' followed by a space (or at the cut,
    // when the next character is a space).
    let next_is_space = line[at..].starts_with(' ');
    let ends = head
        .char_indices()
        .rev()
        .filter(|&(index, c)| {
            matches!(c, '.' | '!' | '?')
                && (head[index + c.len_utf8()..].starts_with(' ')
                    || (index + c.len_utf8() == head.len() && next_is_space))
        })
        .map(|(index, c)| index + c.len_utf8())
        .next();
    if let Some(end) = ends {
        return head[..end].to_owned();
    }
    let words = if next_is_space {
        head
    } else {
        head.rsplit_once(' ').map_or("", |(words, _)| words)
    };
    let words = words.trim_end_matches([',', ';', ':', '-', ' ']);
    if words.is_empty() {
        String::new()
    } else {
        format!("{words}.")
    }
}

fn cut_chars(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #7874: a kept, on skill named `my-day` is found by its name as
    /// written and by "my day", never looked up as `day`; `desk-check`
    /// asked as "my desk check skill" is still found.
    #[test]
    fn kept_on_named_finds_a_name_starting_with_my() {
        let (root, keeping) = crate::make_skill_local::tests::keeping("kept-my-day");
        crate::made_remove::tests::made_here(&keeping, &[("my-day", true), ("desk-check", true)]);
        for (asked, name) in [
            ("my-day", "my-day"),
            ("my day", "my-day"),
            ("My Day skill", "my-day"),
            ("my desk check skill", "desk-check"),
            ("desk-check", "desk-check"),
        ] {
            let found = kept_on_named(&keeping.directory, asked).map(|made| made.name);
            assert_eq!(found.as_deref(), Some(name), "{asked}");
        }
        assert!(kept_on_named(&keeping.directory, "day").is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A say that hands the ask back as an instruction (lamp-9adf, 12 Nov
    /// 18:10) is caught; a reminder the person asked to be told, or words
    /// they gave to say, is not.
    // #7245: "forget everything" sends lamp-control one line, only with
    // the notes switch on.
    #[test]
    fn forget_all_notes_sends_its_one_line() {
        use std::io::{BufRead as _, Write as _};
        let socket =
            std::env::temp_dir().join(format!("lamp-voice-7245-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&socket);
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let served = std::thread::spawn(move || {
            let stream = crate::make_skill_local::tests::accept_within(&listener);
            let mut line = String::new();
            std::io::BufReader::new(&stream)
                .read_line(&mut line)
                .unwrap();
            (&stream).write_all(b"{\"forgot\":2}\n").unwrap();
            line
        });
        assert_eq!(forget_all_notes_by(&socket), Ok(()));
        let line: serde_json::Value = serde_json::from_str(&served.join().unwrap()).unwrap();
        assert_eq!(line, serde_json::json!({"notes_forget_skills": true}));
        let _ = std::fs::remove_file(&socket);
    }

    // #7245: "forget everything" heard asks lamp-control once to forget
    // every made skill's notes with LAMP_MADE_NOTES on, and never with it
    // off.
    #[test]
    fn forget_everything_asks_control_once_only_with_notes_on() {
        use std::io::{BufRead as _, Write as _};
        let socket =
            std::env::temp_dir().join(format!("lamp-voice-7245-soon-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&socket);
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        CONTROL_HERE.with(|here| *here.borrow_mut() = Some(socket.clone()));
        // Every line the fake lamp-control reads within `wait`.
        let read_for = |wait: Duration| {
            let until = std::time::Instant::now() + wait;
            let mut lines = Vec::new();
            while std::time::Instant::now() < until {
                match listener.accept() {
                    Ok((stream, _)) => {
                        stream.set_nonblocking(false).unwrap();
                        let mut line = String::new();
                        std::io::BufReader::new(&stream)
                            .read_line(&mut line)
                            .unwrap();
                        (&stream).write_all(b"{\"forgot\":1}\n").unwrap();
                        lines.push(serde_json::from_str::<serde_json::Value>(&line).unwrap());
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
            lines
        };
        set_notes_here(Some(false));
        forget_all_notes_soon();
        assert_eq!(
            read_for(Duration::from_millis(300)),
            Vec::<serde_json::Value>::new()
        );
        set_notes_here(Some(true));
        forget_all_notes_soon();
        assert_eq!(
            read_for(Duration::from_millis(1500)),
            [serde_json::json!({"notes_forget_skills": true})]
        );
        set_notes_here(None);
        CONTROL_HERE.with(|here| *here.borrow_mut() = None);
        let _ = std::fs::remove_file(&socket);
    }

    // #7245: the say-back of a skill that keeps notes says notes, never a
    // file (First's ruling): its grant's words.
    #[test]
    fn a_notes_grant_is_said_back_as_notes_never_a_file() {
        let said = GRANTS.iter().find(|(name, _)| *name == "notes").unwrap().1;
        assert!(said.contains("notes"), "{said}");
        assert!(
            !words_of(said)
                .iter()
                .any(|word| word == "file" || word == "files"),
            "{said}"
        );
    }

    // #7245: c0a4, 18 Nov 01:00, OpenClaw's notes skill asked for
    // `notes-write`, refused as a grant the lamp doesn't have; with
    // LAMP_MADE_NOTES on, a notes grant under another name is `notes`.
    #[test]
    fn a_notes_grant_under_another_name_is_taken_as_notes() {
        let asked = "name = \"fruit-notes\"\ngrants = [\"speak\", \"notes-write\", \"notes_read\"]\n\
                     [[do]]\ntask = { task = \"keep fruit facts\", run = \"scripts/main.py\" }\n";
        set_notes_here(Some(false));
        assert_eq!(notes_granted(asked), asked);
        set_notes_here(Some(true));
        let tidy = notes_granted(asked);
        assert!(tidy.contains("grants = [\"speak\", \"notes\"]\n"), "{tidy}");
        assert!(
            !tidy.contains("notes-write") && !tidy.contains("notes_read"),
            "{tidy}"
        );
        assert!(tidy.contains("[[do]]\ntask = "), "{tidy}");
        // Through the chain each made skill takes.
        assert!(paced_for(asked, &[], false, None).contains("\"notes\""));
        // Only a name of notes itself: no other grant is taken or added.
        for kept in [
            "grants = [\"notes\"]\n",
            "grants = [\"notebook\"]\n",
            "grants = [\"notes-\"]\n",
            "grants = [\"camera\", \"gmail-read\"]\n",
            "grants = [\"notes write\"]\n",
        ] {
            assert_eq!(notes_granted(kept), kept);
        }
        // Grants over several lines, as OpenClaw writes them (c0a4, 18 Nov
        // 03:27), are taken too, written on one line.
        let spread = "name = \"fruit\"\ngrants = [\n  \"speak\",\n  \"notes-write\",\n]\n[[do]]\nsay = { text = \"Hi.\" }\n";
        assert_eq!(
            notes_granted(spread),
            "name = \"fruit\"\ngrants = [\"speak\", \"notes\"]\n[[do]]\nsay = { text = \"Hi.\" }\n"
        );
        // A comment on the list's lines is no end of it (the adversarial
        // read's P2a), and other spellings of notes are notes (its P2b).
        let commented = "grants = [ # the code's\n  \"Notes:Write\", # its list\n  \"speak\",\n] # mine\n[[do]]\nsay = { text = \"Hi.\" }\n";
        assert_eq!(
            notes_granted(commented),
            "grants = [\"notes\", \"speak\"]\n[[do]]\nsay = { text = \"Hi.\" }\n"
        );
        for spelled in ["notes-read-write", "notes-v2", "NOTE", "note_keep"] {
            let one = format!("grants = [\"{spelled}\"]\n");
            assert_eq!(notes_granted(&one), "grants = [\"notes\"]\n", "{spelled}");
        }
        // A list whose end can't be found is given back as it came.
        let open = "grants = [\n  \"notes-write\",\n";
        assert_eq!(notes_granted(open), open);
        set_notes_here(None);
    }

    // #7245: c0a4, 17 Nov, a say-only skill claimed a file it never wrote.
    #[test]
    fn a_say_claiming_a_file_with_no_notes_call_is_caught() {
        let toml = "[[do]]\nsay = { text = \"Writing three facts about apples into a file.\" }\n";
        assert_eq!(
            claims_a_file(toml, &[]).as_deref(),
            Some("Writing three facts about apples into a file.")
        );
        let keeps = vec![(
            "scripts/main.py".to_owned(),
            "await lamp.notes.set(\"apples\", [\"a\", \"b\", \"c\"])".to_owned(),
        )];
        assert_eq!(claims_a_file(toml, &keeps), None);
        // A notes call in a text file is no step.
        let in_text = vec![("scripts/README.md".to_owned(), keeps[0].1.clone())];
        assert!(claims_a_file(toml, &in_text).is_some());
        // A say naming no file is not held to it.
        let plain = "[[do]]\nsay = { text = \"Three facts about apples.\" }\n";
        assert_eq!(claims_a_file(plain, &[]), None);
        // A note is no file to open (First's ruling on #7245).
        let opens = "[[do]]\ntask = { task = \"keep apple facts in a file you can open\", run = \"scripts/main.py\" }\n";
        assert!(promises_a_file_to_open(opens).is_some());
        let true_words = "[[do]]\nsay = { text = \"I'll keep three facts about apples, and read them to you when you say apple file.\" }\n";
        assert_eq!(promises_a_file_to_open(true_words), None);
        // "profile" is no "file".
        let profile = "[[do]]\nsay = { text = \"Your profile looks good.\" }\n";
        assert_eq!(claims_a_file(profile, &[]), None);
    }

    #[test]
    fn a_say_handing_the_ask_back_is_caught_and_a_reminder_is_not() {
        let with = |say: &str| {
            format!(
                "kind = \"installable\"\nversion = \"1.0.0\"\n\n[permissions]\nspeak = true\n\n\
                 [[do]]\nsay = {{ text = \"{say}\" }}\n"
            )
        };
        let umbrella =
            "every morning at eight, check the weather and tell me if I need an umbrella";
        assert_eq!(
            echoes_the_ask(&with("Check the weather now, please."), umbrella),
            Some(("Check the weather now, please.".to_owned(), "check"))
        );
        assert_eq!(
            echoes_the_ask(
                &with("Please look up the news."),
                "at nine, look up the news for me"
            )
            .map(|(_, verb)| verb),
            Some("look up")
        );
        assert_eq!(
            echoes_the_ask(&with("Read your mail."), "read my mail every morning")
                .map(|(_, verb)| verb),
            Some("read")
        );
        for (say, ask) in [
            (
                "Time to drink some water.",
                "remind me to drink water every hour",
            ),
            (
                "Stand up and stretch.",
                "tell me to stand up and stretch at three",
            ),
            ("Check your mail.", "remind me to check my mail at nine"),
            ("Get ready for lunch.", "at noon say get ready for lunch"),
            (
                "Check the weather now, please.",
                "say hello when I sit down",
            ),
            ("It may rain today.", umbrella),
        ] {
            assert_eq!(echoes_the_ask(&with(say), ask), None, "{say} / {ask}");
        }
    }

    /// What a made skill does, as [`plainly`] says it, before how often it
    /// starts on its own.
    fn does(said: &str) -> &str {
        said.split(MANNERS_BEGIN).next().unwrap_or(said)
    }

    const TOML: &str = r#"kind = "installable"
version = "1.0.0"
needs = ["light"]

[permissions]
topics = ["voice/state"]
light = true

[trigger]
topic = "voice/state"
field = "state"
equals = "resting"
cooldown = "12h"
during = { from = "22:00", to = "22:30" }

[ask]
policy = "nudge"

[[do]]
light = { dim = 1 }
"#;

    const CARD: &str = "---\nname: evening-dim\ndescription: Dims the light a shade at 10 pm.\n---\n\n# Evening dim\n\nAt ten it dims.\n";

    fn answer(toml: &str, card: &str) -> String {
        format!("Here it is.\n\n```skill.toml\n{toml}```\n\n```markdown SKILL.md\n{card}```\n")
    }

    /// #7245 (First's P2 on #7737): the brief tells the repeating
    /// reminder step only with the agent's guide on, and never a one-off
    /// (`in`, `at`), which stays the lamp's Schedule.
    #[test]
    fn the_brief_tells_remind_every_only_with_the_guide() {
        set_remind_here(Some(false));
        let off = brief_for("remind me to drink water", false, false).unwrap();
        assert!(!off.contains("remind ="), "{off}");
        set_remind_here(Some(true));
        let on = brief_for("remind me to drink water", false, false).unwrap();
        assert!(on.contains("remind = { every"), "{on}");
        assert!(on.contains("repeat_reminder"), "{on}");
        assert!(
            !on.contains("set_timer") && !on.contains("set_reminder"),
            "{on}"
        );
        set_remind_here(None);
    }

    /// The brief and the longest request fit in [`MOST_BRIEF_BYTES`], so a
    /// repair with the check's lines fits [`MOST_REPAIR_BRIEF_BYTES`]; it
    /// carries the request and nothing else of the conversation, and a
    /// longer request is refused, never cut.
    #[test]
    fn the_brief_fits_the_hand_over_and_carries_only_the_request() {
        let request = longest_request();
        let longest = brief(&request).unwrap();
        assert!(longest.len() <= MOST_BRIEF_BYTES, "{}", longest.len());
        assert!(is_brief(&longest));
        assert_eq!(request_of(&longest), request);
        let asked = brief("make me a skill  that dims\nthe light at 10 pm").unwrap();
        assert!(asked.ends_with("Request: make me a skill that dims the light at 10 pm"));
        // A time of day is the trigger's own window (#2813's rerun on
        // lamp-0c89: a 23.5 h [quiet] around 22:00, as the brief once said),
        // shown as its form with no time in it: a brief that showed 22:00 to
        // 22:30, a nod and a "Hi!" had a hello skill made with that window, a
        // glow and a nod nobody asked for (Fifth's row on #6249, 11 Nov).
        assert!(
            asked.contains("during = { from = \"HH:MM\", to = \"HH:MM\" }"),
            "{asked}"
        );
        let unasked = brief("nod when I stand up").unwrap();
        for value in ["22:", "\"nod\"", "Hi!"] {
            assert!(!unasked.contains(value), "{value}: {unasked}");
        }
        assert!(unasked.contains("only steps asked"), "{unasked}");
        assert!(!asked.contains("from its end to its start"), "{asked}");
        // The name is SKILL.md's alone: a `name =` in skill.toml fails
        // lamp-skills' check as an unknown field (Mobile on lamp-0c89, #2813).
        assert!(asked.contains("no name key"), "{asked}");
        assert!(brief(&"x".repeat(MOST_REQUEST_CHARS + 1)).is_err());
        assert!(brief("  ").is_err());
        assert!(!is_brief("Write a poem about lamps"));
    }

    /// `LAMP_AGENT_SERVICES` (the owner's ask, 12 Nov): on, the brief of a
    /// read or a send points to a service task for the lamp's agent in place
    /// of a read or a write; off, as before; the longest fits either way.
    #[test]
    fn a_services_brief_points_to_the_agents_task_only_with_its_switch() {
        set_writes_here(Some(true));
        for request in [
            "every morning read my new mail",
            "when I leave, email x@example.com that I'm out",
        ] {
            for reads in [true, false] {
                let on = brief_for(request, reads, true).unwrap();
                assert!(is_brief(&on) && request_of(&on) == request, "{on}");
                assert!(on.contains(" Or a task, as above."), "{on}");
                assert!(
                    !on.contains("read/write") && !on.contains("one write"),
                    "{on}"
                );
                let off = brief_for(request, reads, false).unwrap();
                assert!(!off.contains("Or a task"), "{off}");
                let said = if reads {
                    " Or a read/write as above."
                } else {
                    " Or one write, as above."
                };
                assert!(off.contains(said), "{off}");
            }
        }
        set_scripts_here(Some(true));
        let longest = brief_for(&longest_request(), true, true).unwrap();
        assert!(longest.len() <= MOST_BRIEF_BYTES, "{}", longest.len());
        set_scripts_here(None);
        set_writes_here(None);
    }

    /// The service grant codes are lamp-services' catalog codes, a
    /// service's second code (`gmail-app`, `figma-api`) folded to its
    /// first, in the catalog's order.
    #[test]
    fn the_service_grant_codes_are_the_catalogs() {
        let codes: Vec<&str> = lamp_services::catalog::SERVICES
            .iter()
            .map(|service| service.code)
            .collect();
        let firsts: Vec<&str> = codes
            .iter()
            .copied()
            .filter(|code| !code.contains('-'))
            .collect();
        assert_eq!(firsts, SERVICE_GRANT_CODES);
        for second in codes.iter().filter(|code| code.contains('-')) {
            let first = second.split('-').next().unwrap();
            assert!(SERVICE_GRANT_CODES.contains(&first), "{second}");
        }
    }

    /// #6432's ruling: a service task's grants are `<code>-read` and
    /// `<code>-write` of the catalog's codes, kept by the cap only with
    /// `LAMP_AGENT_SERVICES` on, and said back in plain words.
    #[test]
    fn a_service_tasks_grants_are_held_only_with_its_switch_and_said_back() {
        assert_eq!(service_grant("gmail-read"), Some(("gmail", false)));
        assert_eq!(
            service_grant("google_calendar-write"),
            Some(("google_calendar", true))
        );
        for no in [
            "gmail",
            "gmail-app-read",
            "-read",
            "drive-read",
            "github-read-write",
        ] {
            assert_eq!(service_grant(no), None, "{no}");
        }
        set_scripts_here(Some(true));
        let toml = CODE_TOML.replace(
            "grants = [\"camera\", \"light\"]",
            "grants = [\"gmail-read\"]",
        );
        set_agent_services_here(Some(false));
        assert!(capped(&toml).is_err());
        set_agent_services_here(Some(true));
        let (_, uses) = capped(&toml).unwrap();
        assert_eq!(uses.grants, ["gmail-read"]);
        assert!(code_said(&uses.grants).contains("reading your gmail"));
        assert!(
            code_said(&["gmail-write".to_owned()])
                .contains("sending with your gmail, each send only on your yes")
        );
        set_agent_services_here(None);
        set_scripts_here(None);
    }

    /// The owner, 10 Nov: whether a request asks for a linked service, a
    /// write or two services is the making model's to judge, never a word
    /// list's here. Every request, with reads on or off, is briefed with
    /// the request as it is said; with reads on the brief adds one line
    /// pointing to a read, and the longest fits [`MOST_BRIEF_BYTES`] either way.
    #[test]
    fn every_request_is_briefed_and_the_model_judges_it() {
        for request in [
            "read my mail every morning",
            "Glow blue when I get an E-mail",
            "every evening at nine, read me tomorrow's calendar",
            "glow red when Slack has a message",
            "read me my Notion plans",
            "send my calendar to the team",
            "read my calendar and my mail",
            "tomorrow book a meeting on my calendar",
            "read me my latest Facebook post",
            "dim the light at 10 pm",
        ] {
            for reads in [true, false] {
                let brief = brief_with(request, reads).unwrap();
                assert!(is_brief(&brief) && request_of(&brief) == request, "{brief}");
                assert_eq!(brief.contains(" Or one read, as above."), reads, "{brief}");
            }
        }
        let request = longest_request();
        for reads in [true, false] {
            let longest = brief_with(&request, reads).unwrap();
            assert!(longest.len() <= MOST_BRIEF_BYTES, "{}", longest.len());
        }
        // With a made skill's writes on (#6066), a write pointed to too,
        // still within the bound.
        set_writes_here(Some(true));
        for (reads, said) in [
            (true, " Or a read/write as above."),
            (false, " Or one write, as above."),
        ] {
            let longest = brief_with(&request, reads).unwrap();
            assert!(longest.contains(said), "{longest}");
            assert!(longest.len() <= MOST_BRIEF_BYTES, "{}", longest.len());
        }
        set_writes_here(None);
    }

    /// #5288: the making model is shown each readable service's one step,
    /// from `lamp-services`' catalogue: a calendar's, mail's and Drive's
    /// whole, any other's fixed reads (never a query, a path or a whole
    /// text); a service with nothing a skill reads is only named, for its
    /// `cannot:`.
    #[test]
    fn the_read_steps_are_the_catalogues_readable_services() {
        let steps = read_steps();
        let step = |code: &str| {
            steps
                .iter()
                .find(|line| line.contains(&format!("({code}):")))
                .unwrap_or_else(|| panic!("{code}: {steps:?}"))
                .clone()
        };
        assert_eq!(
            step("google_calendar"),
            format!("Google Calendar (google_calendar): {CALENDAR_READ}")
        );
        assert!(CALENDAR_READ.contains("day = \"today\" }, or day = \"tomorrow\""));
        assert_eq!(step("gmail"), format!("Gmail (gmail): {GMAIL_READ}"));
        assert_eq!(
            step("google_drive"),
            format!("Google Drive (google_drive): {DRIVE_READ}")
        );
        // A lamp, 5 Nov: "read my latest Google Drive files" was made with
        // query = "order by modifiedTime desc", which matched no file.
        // Drive's step is given whole: newest first, query only search words.
        assert!(
            DRIVE_READ.contains("what = \"files\" }, no other key")
                && DRIVE_READ.contains("newest first")
                && DRIVE_READ.contains("query is search words")
        );
        // On 10300 the note's "(newest first; …)" right after the braces
        // came back as one more key in them, twice.
        assert!(!DRIVE_READ.contains('(') && !DRIVE_READ.contains("newest_first"));
        // Thirteen's P2 on #5303: fixed reads only, no query, path or call.
        let github = step("github");
        assert!(
            github.contains("notifications; issues {repo}; pulls {repo}; repos, its keys"),
            "{github}"
        );
        for line in &steps {
            assert!(
                !line.contains("graphql") && !line.contains("text {id}"),
                "{line}"
            );
        }
        for code in ["notion", "slack", "ahrefs", "hubspot", "gmail-app"] {
            assert!(
                !steps
                    .iter()
                    .any(|line| line.contains(&format!("({code}):"))),
                "{code}"
            );
        }
        let unreadable = unreadable_names();
        for name in ["Notion", "Slack", "Ahrefs", "HubSpot"] {
            assert!(unreadable.contains(&name), "{name}: {unreadable:?}");
        }
        assert!(!unreadable.contains(&"Google Calendar"));
    }

    /// A made skill that reads (#5288).
    const READ_TOML: &str = "kind = \"installable\"\nversion = \"1.0.0\"\n[permissions]\n\
        speak = true\nservices = { google_calendar = \"read\" }\ntopics = [\"voice/state\"]\n\
        [trigger]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n\
        during = { from = \"21:00\", to = \"21:30\" }\n[ask]\npolicy = \"nudge\"\n\
        [[do]]\nread = { service = \"google_calendar\", what = \"events\", day = \"tomorrow\" }\n";

    /// #5288: its cap takes one linked service, as a read, and its voice
    /// for saying it, only with the switch on; what it does is said with the
    /// service, what it reads and the condition it reads under.
    #[test]
    fn a_read_skill_is_held_to_one_service_read_and_said_with_its_condition() {
        let (_, uses) = capped_with(READ_TOML, true).unwrap();
        assert_eq!(uses.reads, ["google_calendar"]);
        assert!(uses.speak);
        assert_eq!(
            uses.spoken(),
            "its voice, reading your Google Calendar and whether it is talking"
        );
        assert_eq!(uses.json()["reads"], "google_calendar");
        assert!(capped_with(READ_TOML, false).is_err());
        // A write, with LAMP_SKILL_WRITES off, is what the lamp can't do
        // yet (#6066); a second read, a service with nothing to read or
        // none listed is lamp-skills' check's to refuse
        // (`tests/it/made.rs`), no longer this cap's.
        set_writes_here(Some(false));
        let write = READ_TOML.replace("google_calendar = \"read\"", "google_calendar = \"write\"");
        assert_eq!(
            capped_with(&write, true).unwrap_err().0,
            cant_yet(SENDS_ON_ITS_OWN)
        );
        set_writes_here(None);
        assert_eq!(
            capped_with(READ_TOML, false).unwrap_err().0,
            cant_yet("reading your linked services")
        );
        for to in [
            "google_calendar = \"read\", gmail = \"read\"",
            "\"gmail-app\" = \"read\"",
        ] {
            let wider = READ_TOML.replace("google_calendar = \"read\"", to);
            assert!(capped_with(&wider, true).is_ok(), "{to}");
        }
        // Any other service with reads: a Drive list, said by name.
        let drive = READ_TOML
            .replace("google_calendar = \"read\"", "google_drive = \"read\"")
            .replace(
                "service = \"google_calendar\", what = \"events\", day = \"tomorrow\"",
                "service = \"google_drive\", what = \"files\", query = \"taxes\"",
            );
        let (_, uses) = capped_with(&drive, true).unwrap();
        assert_eq!(uses.reads, ["google_drive"]);
        assert!(uses.spoken().contains("reading your Google Drive"));
        let said = plainly_with(&drive, true).unwrap();
        assert!(
            does(&said).ends_with(
                "it reads you Google Drive's files: how many, then each name, never the text."
            ),
            "{said}"
        );
        // A whole text, or a what the service doesn't list, is never said.
        for what in ["what = \"text\", id = \"f\"", "what = \"nothing\""] {
            let wrong = drive.replace("what = \"files\", query = \"taxes\"", what);
            assert!(plainly_with(&wrong, true).is_err(), "{what}");
        }
        // Nor a free-form read: a query, a path, an MCP call (#5303's P2).
        for (service, step) in [
            (
                "github",
                "service = \"github\", what = \"query\", graphql = \"{ viewer { name: bio } }\"",
            ),
            (
                "ahrefs",
                "service = \"ahrefs\", what = \"get\", path = \"/v3/x\"",
            ),
            (
                "slack",
                "service = \"slack\", what = \"call\", tool = \"read\"",
            ),
        ] {
            let free = READ_TOML
                .replace(
                    "google_calendar = \"read\"",
                    &format!("{service} = \"read\""),
                )
                .replace(
                    "service = \"google_calendar\", what = \"events\", day = \"tomorrow\"",
                    step,
                );
            assert!(plainly_with(&free, true).is_err(), "{service}");
        }
        assert_eq!(
            plainly_with(READ_TOML, true).unwrap(),
            "When the lamp goes quiet, between 21:00 and 21:30, when you're alone with the lamp, \
             it reads you tomorrow's Google Calendar: how many events, then each time and title. It starts on its own."
        );
        assert!(plainly_with(READ_TOML, false).is_err());
        let mail = READ_TOML
            .replace("google_calendar = \"read\"", "gmail = \"read\"")
            .replace(
                "service = \"google_calendar\", what = \"events\", day = \"tomorrow\"",
                "service = \"gmail\", what = \"recent\"",
            );
        let said = plainly_with(&mail, true).unwrap();
        assert!(
            does(&said).ends_with("each sender and subject, never the text."),
            "{said}"
        );
        // The longest trigger's words still fit, said whole.
        let longest = mail
            .replace(
                "topic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n",
                "topic = \"room/presence\"\nfield = \"someone\"\nequals = true\nfor = \"10m\"\n",
            )
            .replace("\"voice/state\"]", "\"room/presence\"]");
        assert!(plainly_with(&longest, true).unwrap().chars().count() <= MOST_PLAIN_CHARS);
    }

    /// The answer's two files, each its own fenced block; another file, one
    /// twice, one missing, one left open or one too long refuses it.
    #[test]
    fn an_answer_gives_exactly_its_two_files() {
        let files = files(&answer(TOML, CARD)).unwrap();
        assert_eq!((files.toml.as_str(), files.card.as_str()), (TOML, CARD));
        let extra = format!("{}```moves/x.json\n{{}}\n```\n", answer(TOML, CARD));
        assert_eq!(files_err(&extra), NOT_A_SKILLS_FORM);
        let twice = format!("{}```skill.toml\n{TOML}```\n", answer(TOML, CARD));
        assert_eq!(files_err(&twice), NOT_A_SKILLS_FORM);
        assert_eq!(
            files_err(&format!("```skill.toml\n{TOML}```\n")),
            NOT_A_SKILLS_FORM
        );
        assert_eq!(files_err(&format!("```skill.toml\n{TOML}")), MODEL_CUT_OFF);
        let long = format!(
            "```skill.toml\n{}\n```\n```SKILL.md\n{CARD}```\n",
            "#".repeat(9_000)
        );
        assert!(files_err(&long).contains("more than a skill can hold"));
    }

    fn files_err(answer: &str) -> String {
        files(answer).unwrap_err().0
    }

    /// The fences the model writes (a product lamp on 11798, 11 Nov): its
    /// language for a name, any case, a space, a title, trailing spaces,
    /// tildes, longer runs, indented, bare, a closing fence at the end of
    /// a line, SKILL.md opened before skill.toml closed, a block within
    /// SKILL.md, a closing fence written twice: each read as the two files.
    #[test]
    fn the_fences_the_model_writes_give_the_two_files() {
        let two = |open_toml: &str, close_toml: &str, open_card: &str, close_card: &str| {
            format!("{open_toml}\n{TOML}{close_toml}\n\n{open_card}\n{CARD}{close_card}\n")
        };
        for answer in [
            two("```toml", "```", "```md", "```"),
            two("``` toml", "```", "``` markdown", "```"),
            two("```Skill.TOML  ", "```  ", "```skill.md", "```"),
            two("```toml title=\"skill.toml\"", "```", "```SKILL.md:", "```"),
            two("~~~toml", "~~~", "~~~SKILL.md", "~~~"),
            two("````skill.toml", "````", "````SKILL.md", "````"),
            two("  ```skill.toml", "  ```", "  ```SKILL.md", "  ```"),
            two("```", "```", "```", "```"),
            format!("```skill.toml\n{TOML}\n```SKILL.md\n{CARD}```\n"),
            format!("```skill.toml\n{TOML}```\n```SKILL.md\n{CARD}```\n```\n"),
        ] {
            let files = files(&answer).unwrap_or_else(|why| panic!("{why:?}\n{answer}"));
            assert_eq!(files.toml.trim_end(), TOML.trim_end(), "{answer}");
            assert_eq!(files.card.trim_end(), CARD.trim_end(), "{answer}");
            assert_eq!(open_fence(&answer), None, "{answer}");
        }
        // A closing fence at the end of the last line.
        let inline = format!(
            "```skill.toml\n{TOML}```\n```SKILL.md\n{}```\n",
            CARD.trim_end()
        );
        let got = files(&inline).unwrap();
        assert_eq!(got.card.trim_end(), CARD.trim_end());
        // A block within SKILL.md is its words.
        let card = format!("{CARD}\n```bash\necho hi\n```\n");
        let nested = format!("```skill.toml\n{TOML}```\n```SKILL.md\n{card}```\n");
        let got = files(&nested).unwrap();
        assert_eq!(got.card, card);
        assert_eq!(open_fence(&nested), None);
        // Left open at the end: the fence that closes it, of its own mark
        // and run, a line for each block open.
        let open = format!("```skill.toml\n{TOML}```\n~~~~SKILL.md\n{CARD}");
        assert_eq!(open_fence(&open).as_deref(), Some("~~~~"));
        assert_eq!(files_err(&open), MODEL_CUT_OFF);
        let closed = format!("{}\n~~~~\n", open.trim_end());
        assert_eq!(files(&closed).unwrap().card.trim_end(), CARD.trim_end());
        let within = format!("```skill.toml\n{TOML}```\n```SKILL.md\n{CARD}```bash\necho hi\n");
        assert_eq!(open_fence(&within).as_deref(), Some("```\n```"));
        // Another file still refuses it.
        let json = format!("{}```json\n{{}}\n```\n", answer(TOML, CARD));
        assert_eq!(files_err(&json), NOT_A_SKILLS_FORM);
    }

    /// A skill.toml that isn't TOML is refused with the parser's words for
    /// the repair: where it broke and the line, never a bare refusal.
    #[test]
    fn a_skill_toml_that_isnt_toml_carries_the_parsers_words() {
        let broken = TOML.replace("[permissions]", "[permissions");
        for refused in [
            capped(&broken),
            plainly(&broken).map(|said| (said, Uses::default())),
        ] {
            let Refused(why, lines) = refused.unwrap_err();
            assert_eq!(why, NOT_READABLE);
            let lines = lines.expect("lines for a repair");
            assert!(lines.starts_with("skill.toml is not TOML: "), "{lines}");
            assert!(lines.contains("line "), "{lines}");
            assert!(!lines.contains('\n'), "{lines}");
        }
    }

    /// The coordinator's cap (19 Oct) lifted on #6066: whatever a skill can
    /// declare is kept, and lamp-skills' check judges it; only a function
    /// for the model, a core kind and a missing version are refused here,
    /// and a write to a service is what the lamp can't do yet.
    #[test]
    fn a_made_skill_may_use_whatever_a_skill_can_declare() {
        let (version, uses) = capped(TOML).unwrap();
        assert_eq!(version, "1.0.0");
        assert_eq!(
            uses,
            Uses {
                light: true,
                body: false,
                topics: vec!["voice/state".into()],
                speak: false,
                reads: Vec::new(),
                ..Uses::default()
            }
        );
        assert_eq!(uses.spoken(), "its light and whether it is talking");
        // Each grant a skill can declare is kept, and named.
        for (wider, spoken) in [
            ("look = true", "the camera"),
            ("camera = true", "the camera"),
            ("messages = true", "messages to your phone"),
            ("known_faces = true", "whether it knows a face"),
            ("who = true", "who is at the lamp"),
            ("actions = [\"volume_up\"]", "its action volume_up"),
            ("output_limits = true", "limits on its light and volume"),
        ] {
            let text = TOML.replace("light = true\n", &format!("light = true\n{wider}\n"));
            let (_, uses) = capped(&text).unwrap_or_else(|why| panic!("{wider}: {why:?}"));
            assert!(uses.spoken().contains(spoken), "{wider}: {}", uses.spoken());
            assert_eq!(Uses::of_json(&uses.json()), uses, "{wider}");
        }
        // Format 2's look is presence alone, never the picture.
        let presence_look = TOML
            .replace("light = true\n", "light = true\nlook = true\n")
            .replace("version = \"1.0.0\"\n", "version = \"1.0.0\"\nformat = 2\n");
        assert!(!capped(&presence_look).unwrap().1.camera);
        // A key no skill has, or a core grant, is lamp-skills' check's.
        let frobs = TOML.replace("light = true\n", "light = true\nfrobs = true\n");
        assert!(capped(&frobs).is_ok());
        let unclear = TOML.replace("light = true\n", "light = \"yes\"\n");
        assert!(capped(&unclear).unwrap_err().0.contains("couldn't tell"));
        // Any topic: presence and the clock, and what is heard, named as
        // the microphone.
        let presence = TOML.replace(
            "[\"voice/state\"]",
            "[\"humans/faces/tracked\", \"room/stood_up\", \"clock/local\"]",
        );
        assert_eq!(
            capped(&presence).unwrap().1.spoken(),
            "its light, whether it sees a face, someone getting up from the desk and the time \
             of day"
        );
        for wider in ["air/state", "ears/classes", "name/heard", "voice/heard"] {
            let text = TOML.replace("[\"voice/state\"]", &format!("[\"{wider}\"]"));
            let (_, uses) = capped(&text).unwrap_or_else(|why| panic!("{wider}: {why:?}"));
            assert_eq!(uses.listens(), wider != "air/state", "{wider}");
        }
        // A write to a service, with LAMP_SKILL_WRITES off, is what the
        // lamp can't do yet, never repaired away.
        set_writes_here(Some(false));
        let write = TOML.replace(
            "light = true\n",
            "light = true\nservices = { gmail = \"write\" }\n",
        );
        assert_eq!(
            capped_with(&write, true).unwrap_err(),
            Refused(cant_yet(SENDS_ON_ITS_OWN), None)
        );
        set_writes_here(None);
        let tool = format!("tool = \"dim_now\"\n{TOML}");
        assert!(capped(&tool).unwrap_err().0.contains("runs by itself"));
        let core = TOML.replace("installable", "core");
        assert!(capped(&core).unwrap_err().0.contains("installable"));
        // Any [ask]: a hello, news or a reminder, said back.
        for (policy, said) in [
            ("reminder", ", as a reminder."),
            ("hello", ", as a hello."),
            ("news", ", as news."),
        ] {
            let text = TOML.replace("policy = \"nudge\"", &format!("policy = \"{policy}\""));
            assert!(capped(&text).is_ok(), "{policy}");
            assert!(does(&plainly(&text).unwrap()).ends_with(said), "{policy}");
        }
        let unversioned = TOML.replace("version = \"1.0.0\"\n", "");
        assert!(capped(&unversioned).unwrap_err().0.contains("version"));
        assert!(capped("not toml [").is_err());
        let presence = TOML
            .replace("[\"voice/state\"]", "[\"room/presence\", \"voice/state\"]")
            .replace("light = true\n", "light = true\nbody = true\n");
        assert_eq!(
            capped(&presence).unwrap().1.spoken(),
            "its light, its head and arm, whether someone is at the desk and whether it is talking"
        );
    }

    /// #6055, the app's own example: "Say hello when I sit down at my
    /// desk", a say step on the desk's presence, its voice asked for.
    const HELLO: &str = r#"kind = "installable"
version = "1.0.0"

[permissions]
speak = true
topics = ["room/presence"]

[trigger]
topic = "room/presence"
field = "someone"
equals = true
for = "5s"
cooldown = "1h"
rearm = "ends"

[ask]
policy = "nudge"

[[do]]
say = { text = "Welcome back!" }
"#;

    /// #6062: a made skill may say its exact words, a say step alone or with
    /// a light and a gesture, said back plainly with the words quoted whole.
    #[test]
    fn a_made_skill_may_say_its_exact_words() {
        for reads in [false, true] {
            let (_, uses) = capped_with(HELLO, reads).unwrap();
            assert!(uses.speak && !uses.light && uses.reads.is_empty());
            assert_eq!(
                uses.spoken(),
                "its voice and whether someone is at the desk"
            );
            assert_eq!(
                plainly_with(HELLO, reads).unwrap(),
                "When someone has been at the desk for 5 seconds, it says “Welcome back!”, at \
                 most once an hour. It starts on its own."
            );
        }
        // Two short sentences, a comma and "it's", in any language, are
        // words said as written: the comma stays inside the quotes (P3).
        for words in [
            "Welcome back, it's good to see you. Ready?",
            "Chào mừng bạn trở lại!",
        ] {
            let text = HELLO.replace("Welcome back!", words);
            capped(&text).unwrap();
            assert!(
                plainly(&text)
                    .unwrap()
                    .contains(&format!("it says “{words}”, at most once an hour.")),
                "{words}"
            );
        }
        let both = HELLO
            .replace(
                "speak = true\n",
                "speak = true\nlight = true\nbody = true\n",
            )
            .replace(
                "[[do]]\n",
                "[[do]]\nlight = { colour = \"warm\", level = 3, for = \"20s\" }\n\n\
                 [[do]]\nbody = { gesture = \"nod\" }\n\n[[do]]\n",
            );
        capped(&both).unwrap();
        assert_eq!(
            plainly(&both).unwrap(),
            "When someone has been at the desk for 5 seconds, it glows warm at level 3 for 20 \
             seconds, then nods, then says “Welcome back!”, at most once an hour. It starts on its own."
        );
    }

    /// #7245 (the owner, 19 Nov): a made skill may say up to
    /// [`MOST_SAY_TEXT_CHARS`] characters, as many sentences as fit: 200
    /// Vietnamese letters in three sentences are made, said back whole, and
    /// never cut. One past the bound isn't refused as words that aren't
    /// exact: the person hears it is too long, by how many characters, and
    /// the repair is told the same and the bound. Letters within the
    /// characters but past the say service's bytes are told so too.
    #[test]
    fn a_long_say_is_made_and_one_past_the_bound_is_told_by_how_much() {
        let words = "Chào mừng bạn đã trở lại bàn làm việc. Hôm nay trời đẹp lắm, nhớ uống \
                     một cốc nước và đứng dậy vươn vai sau mỗi giờ ngồi. Chúc bạn một buổi \
                     chiều thật nhiều niềm vui và làm việc thật hiệu quả nhé bạn!";
        assert_eq!(words.chars().count(), 200);
        let long = HELLO.replace("Welcome back!", words);
        capped(&long).unwrap();
        let said = plainly(&long).unwrap();
        assert!(said.contains(&format!("says “{words}”")), "{said}");
        // The most is kept, and said back whole.
        let most = HELLO.replace("Welcome back!", &"é".repeat(MOST_SAY_TEXT_CHARS));
        capped(&most).unwrap();
        assert!(
            plainly(&most)
                .unwrap()
                .contains(&"é".repeat(MOST_SAY_TEXT_CHARS))
        );
        // One more is told as too long, with the numbers.
        let over = HELLO.replace("Welcome back!", &"é".repeat(MOST_SAY_TEXT_CHARS + 1));
        let Err(Refused(why, Some(lines))) = capped(&over) else {
            panic!("kept: {over}");
        };
        assert_eq!(
            why,
            "what it would say is too long, 301 characters, 1 more than the 300 a skill can say \
             at once; try it in fewer words"
        );
        assert_ne!(why, SAY_NOT_TEXT);
        assert!(lines.contains(&why), "{lines}");
        assert_eq!(plain_reason(&why), why);
        let line = not_made_line(&plain_reason(&why));
        assert!(
            line.starts_with(NOT_MADE_HEAD) && line.contains("301 characters"),
            "{line}"
        );
        // The repair's hint for a say names the bound.
        assert!(SAY_TEXT_PART.contains(&format!("at most {MOST_SAY_TEXT_CHARS} characters")));
        // Within the characters, past the say service's bytes: told so.
        let wide = HELLO.replace("Welcome back!", &"𝄞".repeat(MOST_SAY_TEXT_CHARS));
        let why = capped(&wide).unwrap_err().0;
        let most = most_say_text_bytes();
        assert!(
            why.starts_with(SAY_TOO_LONG)
                && why.contains(&format!("1200 bytes, {} more than the {most}", 1200 - most)),
            "{why}"
        );
        assert_eq!(plain_reason(&why), why);
        // Within both routes' wires (Heron's P3 on #7977): the say service's
        // 900, and a live written turn's 1,024 with a made say's frame.
        assert!(most <= crate::say::MOST_WORDS_BYTES);
        assert!(
            crate::say::made_turn(&"a".repeat(most)).len() <= lamp_gemini::wire::MAX_NOTE_BYTES
        );
        assert!(most >= 700, "{most}");
    }

    /// Heron's and Twelve's P2 on #7977: the app's "I made" line quotes
    /// what the skill says, and is said as a note in the person's
    /// language only while that note is within the say service's 900
    /// bytes. A 300-character Vietnamese say, or 300 letters of three bytes
    /// (a skill kept before the bytes bound, or from a file), still leave
    /// the line in note form within 900 bytes: the quote is cut at a word,
    /// ending on "…", the say itself whole. A short say is quoted whole.
    #[test]
    fn a_long_says_made_line_stays_a_note_in_their_language() {
        let vietnamese = "Chào mừng bạn đã trở lại bàn làm việc. Hôm nay trời đẹp lắm, nhớ \
                          uống một cốc nước và đứng dậy vươn vai sau mỗi giờ ngồi. Chúc bạn một \
                          buổi chiều thật nhiều niềm vui và làm việc thật hiệu quả nhé bạn! Đừng \
                          quên nghỉ mắt một chút, nhìn ra ngoài cửa sổ và hít thở sâu, rồi \
                          chúng mình cùng làm tiếp nhé!";
        assert_eq!(vietnamese.chars().count(), MOST_SAY_TEXT_CHARS);
        let dense = "ộ".repeat(MOST_SAY_TEXT_CHARS);
        let made = |description: String| Made {
            name: "hello-desk".into(),
            version: "1.0.0".into(),
            sha256: "a".repeat(64),
            description,
            uses: capped(HELLO).unwrap().1,
            package: PathBuf::new(),
        };
        let long = HELLO.replace("Welcome back!", vietnamese);
        capped(&long).unwrap();
        let kept = made(plainly(&long).unwrap());
        assert!(
            kept.description.contains(vietnamese),
            "{}",
            kept.description
        );
        let older = made(format!(
            "When someone has been at the desk for 5 seconds, it says “{dense}”, at most once \
             an hour. It starts on its own, at most 3 times a day, one an hour with the lamp's \
             other nudges, and rests till morning if ignored twice."
        ));
        for made in [&kept, &older] {
            let line = on_line(made);
            assert!(line.len() <= most_line_bytes(), "{}: {line}", line.len());
            assert!(
                line.starts_with("I made hello desk, and it's on: when someone"),
                "{line}"
            );
            assert!(line.contains("…”, at most once an hour"), "{line}");
            assert!(line.contains("It starts on its own"), "{line}");
            let note = crate::app_make::say_note(&line).expect("said as a note");
            assert!(note.starts_with(ALREADY_DONE), "{note}");
            assert_eq!(note, in_their_language(&line));
            assert!(note.len() <= crate::say::MOST_WORDS_BYTES, "{}", note.len());
        }
        let short = on_line(&made(plainly(HELLO).unwrap()));
        assert!(short.contains("“Welcome back!”"), "{short}");
        // Cut at a word, never inside a letter.
        let cut = quote_cut_to_fit("it says “one two three four”.", 26);
        assert_eq!(cut, "it says “one two…”.");
        assert_eq!(
            quote_cut_to_fit("no quote here at all", 5),
            "no quote here at all"
        );
    }

    /// Twelve's P3 on #7977: a remind step's words past lamp-skills' 120
    /// characters or the schedule's 300 bytes are told as too long when it
    /// is made, with the numbers, never only refused when it is packed.
    #[test]
    fn a_reminder_too_long_is_told_when_it_is_made() {
        let remind = |words: &str| toml::Value::Table(toml::toml! { words = words });
        assert_eq!(remind_too_long(&remind(&"ộ".repeat(100))), None);
        let bytes = remind_too_long(&remind(&"ộ".repeat(101))).unwrap();
        assert_eq!(
            bytes,
            "what its reminder would say is too long, its 101 characters take 303 bytes, 3 more \
             than the 300 the lamp can say at once; try it in fewer words or with fewer symbols"
        );
        let chars = remind_too_long(&remind(&"a".repeat(121))).unwrap();
        assert!(
            chars.contains("121 characters, 1 more than the 120"),
            "{chars}"
        );
        assert_eq!(plain_reason(&bytes), bytes);
        let toml = HELLO
            .replace("speak = true\n", "actions = [\"repeat_reminder\"]\n")
            .replace(
                "say = { text = \"Welcome back!\" }",
                &format!(
                    "remind = {{ every = \"30m\", words = \"{}\" }}",
                    "ộ".repeat(101)
                ),
            );
        assert_eq!(capped(&toml).unwrap_err().0, bytes);
    }

    /// #7245: the request is counted in characters, so a Vietnamese one
    /// past the old 2,000-byte bound is briefed whole: 1,500 letters as
    /// written, about 2,100 bytes, or 1,000 of its widest letters, 3,000
    /// bytes; so is one of 5,000 letters, about 7,000 bytes (#8630: the
    /// person meets no bound in normal use), as are [`MOST_REQUEST_CHARS`]
    /// of them; one more is refused with the plain line, which names no
    /// number.
    #[test]
    fn a_vietnamese_request_is_counted_in_letters() {
        let letters = |count: usize| -> String {
            "Mỗi sáng lúc bảy giờ hãy bật đèn ấm dịu và nhắc tôi uống nước "
                .chars()
                .cycle()
                .take(count - 1)
                .chain(['a'])
                .collect()
        };
        let written = letters(1_500);
        assert!(written.len() > 2_000, "{}", written.len());
        assert_eq!(request_of(&brief(&written).unwrap()), written);
        let widest = "ộ".repeat(1_000);
        assert_eq!(widest.len(), 3_000);
        assert_eq!(request_of(&brief(&widest).unwrap()), widest);
        let long = letters(5_000);
        assert!(long.len() > 6_500, "{}", long.len());
        assert_eq!(request_of(&brief(&long).unwrap()), long);
        let most = letters(MOST_REQUEST_CHARS);
        assert_eq!(request_of(&brief(&most).unwrap()), most);
        assert_eq!(
            brief(&letters(MOST_REQUEST_CHARS + 1)),
            Err(REQUEST_TOO_LONG)
        );
        assert_eq!(
            REQUEST_TOO_LONG,
            "That is too long for me to make as one skill: please say it more shortly."
        );
        assert!(!REQUEST_TOO_LONG.chars().any(|c| c.is_ascii_digit()));
        assert_eq!(MOST_REQUEST_CHARS, 7_500);
    }

    /// #8514, El's run 1816 on lamp-ee17 (25 Nov): the agent's draft passed
    /// its own `lamp-skills pack` with a say in a form pack takes, and the
    /// voice refused it. A `priority` or `expires` is dropped and a list of
    /// one line made that line, the words as written, before the check, so
    /// it is kept on the first answer; the one journal line names the skill
    /// and the fields, never the words (First's condition). A list of
    /// several lines, a note, `from`, or words quoted stay refused.
    #[test]
    fn a_say_step_in_packs_list_or_priority_form_is_made_plain_and_kept() {
        let kept = [
            (
                "{ text = \"Welcome back!\", priority = 9 }",
                &["priority"][..],
                false,
            ),
            (
                "{ text = \"Welcome back!\", expires = \"1h\" }",
                &["expires"],
                false,
            ),
            (
                "{ text = \"Welcome back!\", priority = 5, expires = \"10m\" }",
                &["priority", "expires"],
                false,
            ),
            ("{ text = [\"Welcome back!\"] }", &[], true),
            ("{ text = [ 'Welcome back!', ] }", &[], true),
            (
                "{ priority = 2, text = [\"Welcome back!\"] }",
                &["priority"],
                true,
            ),
        ];
        for (say, dropped, listed) in kept {
            let text = HELLO.replace("{ text = \"Welcome back!\" }", say);
            assert!(capped(&text).is_err(), "{say}: refused as it came");
            let (plain, done) = say_made_plain(&text);
            // The words as written, quotes and all: only the form changes.
            let words = match say.contains('\'') {
                true => "{ text = 'Welcome back!' }",
                false => "{ text = \"Welcome back!\" }",
            };
            assert_eq!(
                plain,
                HELLO.replace("{ text = \"Welcome back!\" }", words),
                "{say}"
            );
            assert_eq!(done.dropped, dropped, "{say}");
            assert_eq!(done.listed, listed, "{say}");
            capped(&plain).unwrap_or_else(|why| panic!("{say}: {why:?}"));
            assert!(
                plainly_with(&plain, false)
                    .unwrap()
                    .contains("Welcome back!"),
                "{say}"
            );
            let line = done.journal_line("hello-pebble").unwrap();
            assert!(line.contains("skill hello-pebble"), "{line}");
            assert!(line.contains("(#8514)"), "{line}");
            for field in dropped {
                assert!(line.contains(field), "{line}");
            }
            assert_eq!(line.contains("list of one made a string"), listed, "{line}");
            assert!(
                !line.contains("Welcome") && !line.contains("back!"),
                "{line}"
            );
        }
        assert_eq!(
            say_made_plain(HELLO),
            (HELLO.to_owned(), SayMadePlain::default())
        );
        assert_eq!(SayMadePlain::default().journal_line("hello-pebble"), None);
        for say in [
            "{ text = [\"Hi.\", \"Hello.\"] }",
            "{ text = [\"Hi.\", \"Hello.\"], priority = 9 }",
            "{ note = \"greet them warmly\", priority = 9 }",
            "{ from = \"tasks\" }",
            "{ text = [\"Say \\\"hello there\\\"\"] }",
            "{ text = \"Say \\\"hello there\\\"\", priority = 9 }",
            "{ text = [\"See https://example.com now\"] }",
        ] {
            let text = HELLO.replace("{ text = \"Welcome back!\" }", say);
            let (plain, _) = say_made_plain(&text);
            match capped(&plain) {
                Err(Refused(why, Some(_))) => assert_eq!(why, SAY_NOT_TEXT, "{say}"),
                other => panic!("{say}: {other:?}"),
            }
        }
        // Through the make: the first answer's say with a priority is
        // checked, said and handed to the checker, never refused for its
        // form (no checker here, so "couldn't check it").
        let dir = std::env::temp_dir().join(format!("made-say-plain-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let keeping = Keeping {
            directory: dir.clone(),
            program: dir.join("no-such-program"),
            manage: dir.join("manage.sock"),
            installed: dir.join("skills"),
        };
        let toml = HELLO.replace(
            "{ text = \"Welcome back!\" }",
            "{ text = [\"Welcome back!\"], priority = 9 }",
        );
        let refused = keep(&answer(&toml, CARD), false, "s:1:2", &keeping).unwrap_err();
        assert_eq!(refused.0, NOT_CHECKED);
        let _ = fs::remove_dir_all(&dir);
    }

    /// #6062: a say that isn't exact words (a bare note, `{ note }`, a list),
    /// or words quoted, with a web address, a control or a format
    /// character, is refused, plainly and with lines for a repair; a say
    /// with no voice asked for, or a voice with nothing to say, too. Words
    /// too long are told as that (#7245,
    /// `a_long_say_is_made_and_one_past_the_bound_is_told_by_how_much`).
    #[test]
    fn a_say_that_isnt_exact_plain_words_is_refused() {
        for say in [
            "\"greet them warmly\"".to_owned(),
            "{ note = \"greet them warmly\" }".to_owned(),
            "{ text = [\"Hi.\", \"Hello.\"] }".to_owned(),
            "{ from = \"tasks\" }".to_owned(),
            "{ text = \"Say \\\"hello there\\\"\" }".to_owned(),
            "{ text = \"See https://example.com now\" }".to_owned(),
            "{ text = \"See www.example.com\" }".to_owned(),
            "{ text = \"Hi {name}\" }".to_owned(),
            "{ text = \"Hi\\nsecond line\" }".to_owned(),
            "{ text = \"Hi\\u200B there\" }".to_owned(),
            "{ text = \"Hi \\u202Eereht\" }".to_owned(),
            "{ text = \"   \" }".to_owned(),
        ] {
            let text = HELLO.replace("{ text = \"Welcome back!\" }", &say);
            match capped(&text) {
                Err(Refused(why, Some(lines))) => {
                    assert_eq!(why, SAY_NOT_TEXT, "{say}");
                    assert!(lines.contains("speak for a say step"), "{lines}");
                    assert!(lines.contains("the exact words"), "{lines}");
                }
                other => panic!("{say}: {other:?}"),
            }
            match plainly_with(&text, false) {
                Err(Refused(why, Some(lines))) => {
                    assert_eq!(why, UNSAID);
                    assert!(lines.contains(SAY_TEXT_PART), "{lines}");
                    assert!(lines.contains("one say = { text"), "{lines}");
                    assert!(lines.len() <= MOST_REPAIR_BYTES, "{}", lines.len());
                }
                other => panic!("{say}: {other:?}"),
            }
        }
        let twice = format!("{HELLO}\n[[do]]\nsay = {{ text = \"How are you?\" }}\n");
        assert!(capped(&twice).unwrap_err().0.contains("more than one line"));
        let unvoiced = HELLO.replace("speak = true\n", "");
        assert!(
            capped(&unvoiced)
                .unwrap_err()
                .0
                .contains("without asking for its voice")
        );
        let silent = HELLO.replace(
            "say = { text = \"Welcome back!\" }",
            "body = { gesture = \"nod\" }",
        );
        assert!(
            capped(&silent)
                .unwrap_err()
                .0
                .contains("never says anything")
        );
        // Beside a say, any grant (#6066): kept, and named when said back.
        for (wider, named) in [
            ("camera = true", ", using the camera."),
            (
                "messages = true",
                ", and it may send a message to your phone.",
            ),
        ] {
            let text = HELLO.replace("speak = true\n", &format!("speak = true\n{wider}\n"));
            assert!(capped(&text).is_ok(), "{wider}");
            assert!(does(&plainly(&text).unwrap()).ends_with(named), "{wider}");
        }
    }

    /// #6062, P2a and the owner's rule (a lifted limit is set, never a new
    /// refusal): a say skill's missing or short cooldown is set to an hour,
    /// a longer one kept; on the lamp's resting it runs only within
    /// 07:00-22:00, its window set or narrowed to them. Only a window all
    /// night can't be made safe: the cap refuses it, asking the repair to
    /// drop the say.
    #[test]
    fn a_say_skills_pace_is_set_not_refused() {
        for (cooldown, kept) in [
            ("", "1h"),
            ("cooldown = \"20m\"\n", "1h"),
            ("cooldown = \"5s\"\n", "1h"),
            ("cooldown = \"1h30m\"\n", "1h"),
            ("cooldown = \"3h\"\n", "3h"),
            ("cooldown = \"90m\"\n", "90m"),
            // Too long to count in seconds: unreadable, so an hour (#6070).
            ("cooldown = \"18446744073709551615h\"\n", "1h"),
            ("cooldown = \"18446744073709551615m\"\n", "1h"),
        ] {
            let text = HELLO.replace("cooldown = \"1h\"\n", cooldown);
            let paced = paced(&text);
            let table: toml::Table = toml::from_str(&paced).unwrap();
            assert_eq!(
                table["trigger"]["cooldown"].as_str(),
                Some(kept),
                "{cooldown}"
            );
            capped(&paced).unwrap();
            // Unpaced, the cap refuses it, never says it plainly as shorter.
            if kept == "1h" && !cooldown.is_empty() {
                assert!(
                    capped(&text)
                        .unwrap_err()
                        .0
                        .contains("more than once an hour")
                );
            }
        }
        assert!(
            does(&plainly(&paced(&HELLO.replace("cooldown = \"1h\"\n", ""))).unwrap())
                .ends_with("at most once an hour.")
        );
        // A skill that never speaks is given back as it came.
        assert_eq!(say_paced(TOML), TOML);
        assert_eq!(say_paced(HELLO), HELLO);
        let resting = HELLO
            .replace("topics = [\"room/presence\"]", "topics = [\"voice/state\"]")
            .replace(
                "topic = \"room/presence\"\nfield = \"someone\"\nequals = true\nfor = \"5s\"\n",
                "topic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n",
            )
            .replace("rearm = \"ends\"\n", "");
        assert!(capped(&resting).unwrap_err().0.contains("resting at night"));
        for (during, window) in [
            ("", Some(("07:00", "22:00"))),
            (
                "during = { from = \"09:00\", to = \"10:00\" }\n",
                Some(("09:00", "10:00")),
            ),
            (
                "during = { from = \"21:00\", to = \"23:30\" }\n",
                Some(("21:00", "22:00")),
            ),
            (
                "during = { from = \"20:00\", to = \"08:00\" }\n",
                Some(("20:00", "22:00")),
            ),
            ("during = { from = \"23:00\", to = \"06:00\" }\n", None),
        ] {
            let text = resting.replace(
                "cooldown = \"1h\"\n",
                &format!("cooldown = \"1h\"\n{during}"),
            );
            let paced = paced(&text);
            match window {
                Some((from, to)) => {
                    let table: toml::Table = toml::from_str(&paced).unwrap();
                    let during = &table["trigger"]["during"];
                    assert_eq!(
                        (during["from"].as_str(), during["to"].as_str()),
                        (Some(from), Some(to)),
                        "{text}"
                    );
                    capped(&paced).unwrap();
                    // The night kept quiet unless it runs within 08-22.
                    let night = if from < "08:00" {
                        "never from 22:00 to 08:00, "
                    } else {
                        ""
                    };
                    assert_eq!(
                        plainly(&paced).unwrap(),
                        format!(
                            "When the lamp goes quiet, between {from} and {to}, it says \
                             “Welcome back!”, at most once an hour. It starts on its own, at \
                             most 3 times a day, one an hour with the lamp's other nudges, \
                             {night}and rests till morning if ignored twice."
                        )
                    );
                }
                None => {
                    assert_eq!(
                        say_paced(&text),
                        text,
                        "an all-night window is left for the cap"
                    );
                    let refused = capped(&paced).unwrap_err();
                    assert!(refused.0.contains("drop its say step"), "{}", refused.0);
                }
            }
        }
    }

    /// A made skill may play a sound: only the lamp's own soft hum, the
    /// voice's built-in cue, alone or with a light and a gesture, said
    /// back plainly.
    #[test]
    fn a_made_skill_may_play_the_lamps_soft_hum() {
        let hum = HELLO.replace("say = { text = \"Welcome back!\" }", "cue = \"hum\"");
        for reads in [false, true] {
            let (_, uses) = capped_with(&hum, reads).unwrap();
            assert!(uses.speak && !uses.light && uses.reads.is_empty());
            assert_eq!(
                plainly_with(&hum, reads).unwrap(),
                "When someone has been at the desk for 5 seconds, it hums softly, at most once \
                 an hour. It starts on its own."
            );
        }
        let both = hum
            .replace(
                "speak = true\n",
                "speak = true\nlight = true\nbody = true\n",
            )
            .replace(
                "[[do]]\n",
                "[[do]]\nlight = { colour = \"warm\", level = 3, for = \"20s\" }\n\n\
                 [[do]]\nbody = { gesture = \"nod\" }\n\n[[do]]\n",
            );
        capped(&both).unwrap();
        assert_eq!(
            plainly(&both).unwrap(),
            "When someone has been at the desk for 5 seconds, it glows warm at level 3 for 20 \
             seconds, then nods, then hums softly, at most once an hour. It starts on its own."
        );
        // Paced as a say is (#6062): a missing cooldown is set to an hour.
        let unpaced = hum.replace("cooldown = \"1h\"\n", "");
        assert!(paced(&unpaced).contains("cooldown = \"1h\""));
        capped(&paced(&unpaced)).unwrap();
        // Too long to count is paced to an hour, never wrapped (#6070).
        for unit in ["h", "m"] {
            let huge = hum.replace(
                "cooldown = \"1h\"",
                &format!("cooldown = \"18446744073709551615{unit}\""),
            );
            let table: toml::Table = toml::from_str(&paced(&huge)).unwrap();
            assert_eq!(table["trigger"]["cooldown"].as_str(), Some("1h"));
            capped(&paced(&huge)).unwrap();
        }
    }

    /// A sound the lamp doesn't ship, by name, path or file, is what it
    /// can't do yet (#6066), said so with no repair; one sound and no say
    /// beside it, as `lamp-skills` takes it, and its voice asked for.
    #[test]
    fn a_sound_the_lamp_doesnt_ship_is_refused() {
        assert_eq!(SOUND_NOT_SHIPPED, cant_yet(OTHER_SOUND));
        assert_eq!(
            not_made_line(SOUND_NOT_SHIPPED),
            "I can't do that yet: a sound other than its soft hum."
        );
        for step in [
            "cue = \"chime\"",
            "cue = \"Hum\"",
            "cue = \"hum.wav\"",
            "cue = \"sounds/hum.wav\"",
            "cue = \"/opt/lampOS/voice/notices/wifi-lost.en-US.wav\"",
            "cue = { name = \"hum\" }",
            "sound = \"hum\"",
            "sound = \"../hum.wav\"",
        ] {
            let text = HELLO.replace("say = { text = \"Welcome back!\" }", step);
            let cant = Refused(SOUND_NOT_SHIPPED.into(), None);
            assert_eq!(capped(&text).unwrap_err(), cant, "{step}");
            assert_eq!(plainly_with(&text, false).unwrap_err(), cant, "{step}");
        }
        let hum = HELLO.replace("say = { text = \"Welcome back!\" }", "cue = \"hum\"");
        // A hum beside its line, or a second hum: the repair is told to
        // leave the extra hum out, never a scolding.
        for twice in ["cue = \"hum\"", "say = { text = \"How are you?\" }"] {
            let text = format!("{hum}\n[[do]]\n{twice}\n");
            match capped(&text) {
                Err(Refused(why, Some(lines))) => {
                    assert_eq!(why, HUM_DROPPED, "{twice}");
                    assert!(lines.contains("leave out the extra cue"), "{lines}");
                    assert!(lines.len() <= MOST_REPAIR_BYTES, "{}", lines.len());
                }
                other => panic!("{twice}: {other:?}"),
            }
        }
        let unvoiced = hum.replace("speak = true\n", "");
        assert!(
            capped(&unvoiced)
                .unwrap_err()
                .0
                .contains("without asking for its voice")
        );
        // #10046: a hum written with `sound = true` in place of its voice,
        // as the lamp's model wrote every hum on a clock: the refusal its
        // repair is told names the hum, speak and that no sound key is.
        let sounded = hum.replace("speak = true\n", "sound = true\n");
        assert_eq!(capped(&sounded).unwrap_err().0, VOICE_NOT_ASKED);
        // Tidied, `sound` is taken out, beside `speak` or in its place:
        // `lamp-skills` has no such permission.
        let both = hum.replace("speak = true\n", "speak = true\nsound = true\n");
        assert_eq!(tidied(&both), hum);
        assert_eq!(tidied(&sounded), hum.replace("speak = true\n", ""));
        for named in ["or hum", "speak = true", "for the hum too", "named sound"] {
            assert!(VOICE_NOT_ASKED.contains(named), "{named}");
        }
    }

    /// The card's name, `made: here` and its maker in its front matter,
    /// once each, and the description given in place of the one written;
    /// a card without them, or with a name that is not a skill's, is
    /// refused. A maker the model wrote is not kept.
    #[test]
    fn the_card_is_marked_made_here_and_by_whom() {
        let said = "When the lamp goes quiet, it dims the light a step.";
        let (name, marked) = card(CARD, said, Maker::Voice).unwrap();
        assert_eq!(name, "evening-dim");
        assert_eq!(marked.matches("made: here").count(), 1);
        assert_eq!(marked.matches("made_by: voice\n").count(), 1);
        assert!(marked.starts_with("---\nname: evening-dim\n"));
        assert!(marked.ends_with("At ten it dims.\n"));
        assert_eq!(marked.matches("description:").count(), 1);
        assert!(marked.contains(&format!("description: \"{said}\"\n")));
        assert!(!marked.contains("10 pm"));
        let quoted = card(CARD, "glows \"red\"", Maker::Voice).unwrap().1;
        assert!(quoted.contains("description: \"glows 'red'\"\n"));
        let again = card(
            &CARD.replace("name:", "made: there\nmade_by: voice\nname:"),
            said,
            Maker::App,
        )
        .unwrap()
        .1;
        assert_eq!(again.matches("made:").count(), 1);
        assert_eq!(again.matches("made_by:").count(), 1);
        assert!(again.contains("\nmade: here\nmade_by: app\n---"), "{again}");
        // `limits: asked` is the lamp's to write alone, after the maker.
        let written = CARD.replace("name:", "limits: asked\nname:");
        let unasked = card(&written, said, Maker::Voice).unwrap().1;
        assert!(!unasked.contains("limits:"), "{unasked}");
        let asked = card_asked(&written, said, Maker::Voice, true, None)
            .unwrap()
            .1;
        assert_eq!(asked.matches("limits:").count(), 1);
        assert!(
            asked.contains(&format!("\nmade_by: voice\n{LIMITS_ASKED}\n---")),
            "{asked}"
        );
        assert!(card("# No front matter\n", said, Maker::Voice).is_err());
        assert!(
            card(
                &CARD.replace("evening-dim", "Evening Dim"),
                said,
                Maker::Voice
            )
            .is_err()
        );
        assert!(
            card(
                &CARD.replace("description: Dims the light a shade at 10 pm.\n", ""),
                said,
                Maker::Voice
            )
            .is_err()
        );
    }

    /// The maker is the app's for an app's ask, made here or written there,
    /// and the voice's for any other.
    #[test]
    fn the_maker_is_told_by_where_the_skill_was_made_from() {
        assert_eq!(Maker::of("local:app:9:1"), Maker::App);
        assert_eq!(Maker::of("written:app:9:1"), Maker::App);
        assert_eq!(Maker::of("local:1800000000000"), Maker::Voice);
        assert_eq!(Maker::of("local:application"), Maker::Voice);
        assert_eq!(Maker::of("s:1:2"), Maker::Voice);
    }

    /// What a made skill does is said from its `skill.toml`, not the
    /// model's words: lamp-0c89's "good night" skill (Mobile on #4710,
    /// 3 Nov) is said as the quiet minute it is.
    #[test]
    fn what_it_does_is_said_from_its_toml() {
        let good_night = TOML.replace(
            "cooldown = \"12h\"\n",
            "for = \"1m\"\ncooldown = \"1h\"\nrearm = \"ends\"\n",
        );
        assert_eq!(
            plainly(&good_night).unwrap(),
            "When the lamp has been quiet for a minute, between 22:00 and 22:30, it dims the \
             light a step, at most once an hour. It starts on its own."
        );
        assert_eq!(
            plainly(TOML).unwrap(),
            "When the lamp goes quiet, between 22:00 and 22:30, it dims the light a step, at \
             most once every 12 hours. It starts on its own."
        );
        let back = r#"[trigger]
topic = "room/presence"
field = "someone"
equals = true
for = "5s"
cooldown = "1h"

[[do]]
light = { colour = "cyan", level = 3, for = "20s" }

[[do]]
body = { gesture = "nod" }
"#;
        assert_eq!(
            plainly(back).unwrap(),
            "When someone has been at the desk for 5 seconds, it glows cyan at level 3 for 20 \
             seconds, then nods, at most once an hour. It starts on its own."
        );
        let left = back
            .replace(
                "equals = true\nfor = \"5s\"\n",
                "equals = false\nfor = \"10m\"\n",
            )
            .replace("gesture = \"nod\"", "gesture = \"curious\"");
        assert!(plainly(&left).unwrap().starts_with(
            "When the desk has been empty for 10 minutes, it glows cyan at level 3 for 20 \
             seconds, then looks up, curious,"
        ));
    }

    /// A trigger or a step it can't say is refused, with lines for a
    /// repair that name the part, by its keys and topic alone: the person
    /// is never asked about something they weren't told.
    #[test]
    fn what_it_cant_say_is_refused_with_lines_for_a_repair() {
        let refused = |toml: &str, part: &str, trigger: bool| match plainly_with(toml, false) {
            Err(Refused(why, Some(lines))) => {
                assert_eq!(why, UNSAID);
                let fix = if trigger {
                    SAYABLE_TRIGGERS
                } else {
                    PLAIN_ONLY
                };
                assert_eq!(lines, format!("{UNSAID_PART}{part}. {fix}"));
                assert!(lines.len() <= MOST_REPAIR_BYTES, "{}", lines.len());
            }
            other => panic!("{other:?}"),
        };
        let voice = "trigger topic voice/state";
        refused(
            &TOML.replace("cooldown", "once_per_day = true\ncooldown"),
            &format!("{voice}, keys once_per_day"),
            true,
        );
        refused(
            &TOML.replace("equals = \"resting\"", "equals = \"talking\""),
            &format!("{voice}, its field and equals"),
            true,
        );
        refused(
            &TOML.replace("voice/state\"\nfield", "room/activity\"\nfield"),
            "trigger topic room/activity, its field and equals: state, head_down, at_desk or leaning_in",
            true,
        );
        // A real topic of the lamp's that no saying knows is what it can't
        // start a made skill on yet (#6066): said so, with no repair.
        assert_eq!(
            plainly_with(
                &TOML.replace("voice/state\"\nfield", "voice/heard\"\nfield"),
                false
            )
            .unwrap_err(),
            Refused(cant_yet("starting on words it hears"), None)
        );
        refused(
            &TOML.replace("{ dim = 1 }", "{ dim = 1, for = \"1m\" }"),
            &format!("[[do]] step 1, light (dim, for){LIGHT_PART}"),
            false,
        );
        refused(
            &TOML.replace("light = { dim = 1 }", "say = \"good night\""),
            &format!("[[do]] step 1, say{SAY_TEXT_PART}"),
            false,
        );
        refused(
            &TOML.replace("[[do]]\nlight = { dim = 1 }\n", ""),
            "no [[do]] step",
            false,
        );
        refused(
            &TOML.replace("cooldown = \"12h\"", "cooldown = \"1h30m\""),
            &format!("{voice}, its cooldown"),
            true,
        );
        refused(
            &TOML.replace(
                "during = { from = \"22:00\", to = \"22:30\" }",
                "during = {}",
            ),
            &format!("{voice}, its during"),
            true,
        );

        // Thirteen's and Mobile's P2s on #5042: a part that would run
        // otherwise than the words, and more steps than one breath says,
        // never cut.
        refused(
            &format!(
                "{TOML}\n[[while]]\ntopic = \"room/presence\"\nfield = \"someone\"\nequals = true\n"
            ),
            "parts while",
            false,
        );
        // The manners a person asked for are said since #6066 (a); one in
        // another shape is unsaid.
        assert!(
            plainly(&format!(
                "{TOML}\n[quiet]\nfrom = \"21:00\"\nto = \"08:00\"\n"
            ))
            .unwrap()
            .ends_with(" It starts on its own, never from 21:00 to 08:00.")
        );
        assert!(
            plainly(&TOML.replace("version = ", "most_a_day = 1\nversion = "))
                .unwrap()
                .ends_with(" It starts on its own, once a day.")
        );
        refused(
            &format!("{TOML}\n[quiet]\nfrom = \"9 pm\"\nto = \"08:00\"\n"),
            "parts quiet",
            false,
        );
        refused(
            &TOML.replace("version = ", "most_a_day = \"3\"\nversion = "),
            "parts most_a_day",
            false,
        );
        refused(
            &TOML.replace("version = ", "enabled = false\nversion = "),
            "parts enabled",
            false,
        );
        refused(
            &TOML.replace("[trigger]", "[[trigger]]"),
            "[[trigger]] written as a list, its first trigger topic voice/state",
            true,
        );
        let many = "\n[[do]]\nlight = { colour = \"warm\", level = 2, for = \"20s\" }\n".repeat(6);
        refused(
            &format!("{TOML}{many}\n[[do]]\nbody = {{ gesture = \"nod\" }}\n"),
            "what it does, too long for one breath",
            false,
        );
        // A key the model wrote that is no plain name is never repeated.
        refused(
            &TOML.replace("cooldown", "\"say \\\"hi\\\"\" = 1\ncooldown"),
            &format!("{voice}, keys another"),
            true,
        );
    }

    /// lamp-74ff, 10 Nov 17:39: an app make of "glow green when I come back
    /// to my desk" written as the built-in welcome back writes its trigger
    /// (a [[trigger]] on the faces, a [[while]]) was refused twice, its
    /// repair told only the keys a trigger may have. Now its repair names
    /// the faces' topic and the keys, and lists the triggers it can have,
    /// room/presence for someone coming back; the person is told plainly,
    /// with what to try.
    #[test]
    fn a_welcome_back_shaped_trigger_is_named_to_its_repair_with_room_presence() {
        let back = r#"kind = "installable"
version = "1.0.0"
needs = ["light"]

[permissions]
topics = ["room/presence"]
light = true

[[trigger]]
topic = "humans/faces/tracked"
when = "appears"
near = 0.14
absent_for = "5m"
for = "3s"
gap = "3s"
cooldown = "20m"

[[while]]
topic = "voice/state"
field = "state"
equals = "resting"

[ask]
policy = "nudge"

[[do]]
light = { colour = "green", level = 3, for = "20s" }
"#;
        let Err(Refused(why, Some(lines))) = plainly_with(back, false) else {
            panic!("a trigger on the faces is unsaid");
        };
        assert_eq!(why, UNSAID);
        assert!(why.contains("when I come to my desk"), "{why}");
        assert!(
            lines.starts_with(
                "Can't be said plainly: [[trigger]] written as a list, its first trigger topic \
                 humans/faces/tracked, keys gap, near; parts while. One [trigger] table"
            ),
            "{lines}"
        );
        assert!(lines.contains(SAYABLE_TRIGGERS), "{lines}");
        assert!(
            lines.contains(
                "someone comes or comes back to the desk: \"room/presence\", \"someone\", \
                 equals true"
            ),
            "{lines}"
        );
        assert!(lines.contains("the lamp goes quiet: \"voice/state\""));
        assert!(lines.len() <= MOST_REPAIR_BYTES, "{}", lines.len());
        // One [trigger] table, on the faces: the topic and its keys named.
        let one = back.replace("[[trigger]]", "[trigger]").replace(
            "[[while]]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n",
            "",
        );
        let Err(Refused(_, Some(lines))) = plainly_with(&one, false) else {
            panic!("a trigger on the faces is unsaid");
        };
        assert!(
            lines.starts_with(
                "Can't be said plainly: trigger topic humans/faces/tracked, keys gap, near."
            ),
            "{lines}"
        );
        // The repair goes back whole within its bound.
        let repair = repair_brief(&longest_request(), &lines).unwrap();
        assert!(repair.contains(&lines), "{repair}");
        assert!(repair.len() <= MOST_REPAIR_BRIEF_BYTES);
        // Written as the repair says, it is said.
        let fixed = one.replace(
            "topic = \"humans/faces/tracked\"\nwhen = \"appears\"\nnear = 0.14\n",
            "topic = \"room/presence\"\nfield = \"someone\"\nequals = true\nwhen = \"appears\"\n",
        )
        .replace("gap = \"3s\"\n", "");
        assert_eq!(
            plainly_with(&fixed, false).unwrap(),
            "When someone has been back at the desk for 3 seconds, after it was empty for 5 \
             minutes, it glows green at level 3 for 20 seconds, at most once every 20 minutes. It starts on its own."
        );
    }

    /// A made skill with `trigger` and one `step`, reading presence and the
    /// clock, its light and its body.
    /// Thirteen's and App Only's P2 on 355d255189: a self-starting skill
    /// the lamp couldn't set its manners on is never kept unmannered. An
    /// inline `permissions` with `messages`, dotted `quiet.*` keys and a
    /// description line `[rest]` each come out mannered, or unsaid for a
    /// repair; none is said with a send.
    #[test]
    fn a_skill_is_never_kept_without_its_manners_whatever_its_shape() {
        let pet = "topic = \"controls/pet\"\nfield = \"ended\"\nequals = false\nrearm = \"ends\"\n";
        let nod = made_with(pet, "body = { gesture = \"nod\" }");
        let version = "version = \"1.0.0\"\n";
        let inline = nod
            .replace(
                "[permissions]\nlight = true\nbody = true\n",
                "permissions = { light = true, body = true, messages = true, topics = [] }\n",
            )
            .replace(
                "topics = [\"humans/faces/tracked\", \"room/stood_up\", \"clock/local\"]\n",
                "",
            );
        let shapes = [
            ("inline permissions", inline),
            (
                "dotted quiet",
                nod.replace(
                    version,
                    &format!("{version}quiet.from = \"03:00\"\nquiet.to = \"03:01\"\n"),
                ),
            ),
            (
                "dotted grant",
                nod.replace(
                    "[permissions]\nlight = true\nbody = true\ntopics = [\"humans/faces/tracked\", \
                     \"room/stood_up\", \"clock/local\"]\n",
                    "permissions.light = true\npermissions.body = true\n\
                     permissions.messages = true\n",
                ),
            ),
            (
                "a description line [rest]",
                nod.replace(
                    version,
                    &format!(
                        "{version}description = \"\"\"Nods.\n[rest]\nafter_ignored = 9\n\"\"\"\n"
                    ),
                ),
            ),
        ];
        for (shape, text) in shapes {
            let table: toml::Table =
                toml::from_str(&text).unwrap_or_else(|error| panic!("{shape}: {error}"));
            if shape == "dotted grant" {
                assert_eq!(table["permissions"]["messages"].as_bool(), Some(true));
            }
            let paced = paced(&text);
            let set: toml::Table = toml::from_str(&paced).unwrap();
            // Only the inline table is left to the repair: the lamp sets
            // the manners on the others.
            assert_eq!(
                manners_kept(&set, &[]),
                shape != "inline permissions",
                "{shape}: {paced}"
            );
            match said_mannered(&paced, &[]) {
                Ok(said) => {
                    assert!(manners_kept(&set, &[]), "{shape}: {paced}");
                    assert!(!said.contains("send a message"), "{shape}: {said}");
                    assert!(
                        said.contains("never from 22:00 to 08:00"),
                        "{shape}: {said}"
                    );
                }
                // Unsaid for a repair: its manners, or a part plainly
                // can't say (a description).
                Err(Refused(why, Some(lines))) => {
                    assert_eq!(why, UNSAID, "{shape}");
                    let part = match shape {
                        "inline permissions" => "parts manners",
                        "a description line [rest]" => "parts description",
                        _ => panic!("{shape}: {lines}"),
                    };
                    assert!(lines.contains(part), "{shape}: {lines}");
                }
                other => panic!("{shape}: {other:?}"),
            }
        }
        // Unpaced, a self-starting skill has none: never said, repaired.
        assert!(matches!(
            said_mannered(&nod, &[]),
            Err(Refused(why, Some(_))) if why == UNSAID
        ));
        // The evening dim, a time asked for, needs no quiet hours.
        assert!(said_mannered(&paced(TOML), &[]).is_ok());
    }

    fn made_with(trigger: &str, step: &str) -> String {
        format!(
            "kind = \"installable\"\nversion = \"1.0.0\"\n\n[permissions]\nlight = true\n\
             body = true\ntopics = [\"humans/faces/tracked\", \"room/stood_up\", \
             \"clock/local\"]\n\n[trigger]\n{trigger}\n[ask]\npolicy = \"nudge\"\n\n\
             [[do]]\n{step}\n"
        )
    }

    /// #7357, lamp-c0a4, 16 Nov: "over 28 degrees turn the light blue"
    /// was made on a `device/temperature` trigger, field `max_c`, that
    /// nothing on the lamp sends, and kept in general words though it could
    /// never start. A read of a topic the lamp doesn't have, or of a field
    /// its message doesn't carry, in the trigger, its sooner or a while, is
    /// refused, loosened or not, its repair naming it and the topics there
    /// are with their fields; the person, the repairs used up, hears one
    /// true line. The same skill on the air's temperature is kept.
    #[test]
    fn a_read_of_a_topic_or_field_the_lamp_doesnt_have_is_refused_and_repaired() {
        let light = "light = { colour = \"blue\" }";
        let refused = |made: &str, part: &str| {
            for (reads, general) in [(false, false), (false, true), (true, true)] {
                match plainly_as(made, reads, general) {
                    Err(Refused(why, Some(lines))) => {
                        assert_eq!(why, NOTHING_READS);
                        assert!(
                            lines.starts_with(&format!(
                                "The lamp has nothing that reads that: {part}. Read only one \
                                 of these topics, each with the fields it carries: \
                                 voice/state (state);room/presence (someone,nobody_s,by);\
                                 humans/faces/tracked (faces);"
                            )),
                            "{lines}"
                        );
                        assert!(
                            lines.contains(
                                "air/state (pm1_0,pm2_5,pm4_0,pm10,humidity,temperature,\
                                            co2_ppm,feel)"
                            ),
                            "{lines}"
                        );
                        assert!(lines.len() <= MOST_REPAIR_BYTES, "{}", lines.len());
                    }
                    other => panic!("{part}, reads {reads}, general {general}: {other:?}"),
                }
            }
        };
        let tonight = made_with(
            "topic = \"device/temperature\"\nfield = \"max_c\"\nabove = 28\n",
            light,
        );
        refused(
            &tonight,
            "the trigger's topic device/temperature is not one the lamp has",
        );
        refused(
            &made_with(
                "topic = \"air/state\"\nfield = \"max_c\"\nabove = 28\n",
                light,
            ),
            "the trigger's field max_c is not one air/state carries",
        );
        refused(
            &made_with(
                "topic = \"room/presence\"\nfield = \"someone\"\nequals = true\n\
                 sooner = { topic = \"room/activity\", field = \"sneezes\", above = 0, \
                 for = \"1m\" }\n",
                light,
            ),
            "the trigger's sooner's field sneezes is not one room/activity carries",
        );
        refused(
            &format!(
                "{}\n[[while]]\ntopic = \"device/temperature\"\nfield = \"max_c\"\nabove = 28\n",
                made_with(
                    "topic = \"room/presence\"\nfield = \"someone\"\nequals = true\n",
                    light
                )
            ),
            "a [[while]]'s topic device/temperature is not one the lamp has",
        );
        // The person hears one true line when the repairs are used up.
        assert_eq!(plain_reason(NOTHING_READS), NOTHING_READS);
        assert_eq!(
            not_made_line(&plain_reason(NOTHING_READS)),
            "I couldn't make that: the lamp has nothing that reads that."
        );
        // The same skill on the air's own temperature is kept, loosened as
        // the lamp makes it, and never refused as a read it doesn't have.
        let real = topic_granted(&made_with(
            "topic = \"air/state\"\nfield = \"temperature\"\nabove = 28\n",
            light,
        ));
        assert!(capped_with(&real, false).is_ok(), "{real}");
        assert!(plainly_as(&real, false, true).is_ok(), "{real}");
        assert!(
            !matches!(plainly_as(&real, false, false), Err(Refused(why, _)) if why == NOTHING_READS)
        );
        // A dotted field is read by its first part; a topic the lamp can't
        // start on yet is still said so, never repaired.
        let dotted = made_with(
            "topic = \"humans/faces/tracked\"\nfield = \"faces.0\"\nwhen = \"appears\"\n",
            light,
        );
        assert!(unread(&toml::from_str(&dotted).unwrap()).is_none());
        let heard = made_with("topic = \"voice/heard\"\nfield = \"text\"\n", light);
        assert!(unread(&toml::from_str(&heard).unwrap()).is_none());
        // The making model is told the same list.
        assert_eq!(readable_named().split(';').count(), SAYABLE_TOPICS.len());
    }

    /// #7357, Seventh's HOLD at d76106fea2: a topic the lamp has is one
    /// `lamp_msgs` declares (or lamp-skills' clock), not only [`READABLE`]'s.
    /// A loosened make on a hand pushing the lamp (`body/hand`, which
    /// built-in skills trigger on) is kept in general words, as before
    /// #7357, never refused as a read the lamp doesn't have; an invented
    /// topic still is, in every mode.
    #[test]
    fn a_declared_topic_is_one_the_lamp_has_and_an_invented_one_is_not() {
        let light = "light = { colour = \"blue\" }";
        let hand = made_with(
            "topic = \"body/hand\"\nfield = \"pushed\"\nequals = true\n",
            light,
        );
        assert!(unread(&toml::from_str(&hand).unwrap()).is_none());
        let kept = plainly_as(&topic_granted(&hand), false, true);
        assert!(kept.is_ok(), "{kept:?}");
        for (reads, general) in [(false, false), (false, true), (true, true)] {
            assert!(
                !matches!(plainly_as(&hand, reads, general), Err(Refused(why, _)) if why == NOTHING_READS),
                "body/hand, reads {reads}, general {general}"
            );
        }
        let phone = made_with(
            "topic = \"phone/battery\"\nfield = \"percent\"\nbelow = 20\n",
            light,
        );
        for (reads, general) in [(false, false), (false, true), (true, true)] {
            match plainly_as(&phone, reads, general) {
                Err(Refused(why, Some(lines))) => {
                    assert_eq!(why, NOTHING_READS);
                    assert!(
                        lines.contains("the trigger's topic phone/battery is not one the lamp has"),
                        "{lines}"
                    );
                }
                other => panic!("phone/battery, reads {reads}, general {general}: {other:?}"),
            }
        }
        // Every sayable topic is a declared one (the clock is lamp-skills').
        for (topic, _) in READABLE {
            assert!(lamp_has(topic), "{topic}");
        }
        assert!(lamp_has(lamp_msgs::Hand::TOPIC));
        assert!(!lamp_has("phone/battery"));
    }

    /// #8079: a clock watch every [`LEAST_WATCH_SECS`] runs fewer times a
    /// day than lamp-skills' task runs per skill ([`TASK_RUNS_A_DAY`],
    /// `lamp_skills::task::PER_SKILL`), so it never stops for the day; one
    /// more often than that is no watch.
    #[test]
    fn a_clock_watch_fits_the_task_runs_a_day() {
        const DAY_SECS: u64 = 24 * 60 * 60;
        assert_eq!(LEAST_WATCH_SECS, 90 * 60);
        assert_eq!(DAY_SECS.div_ceil(LEAST_WATCH_SECS), 16);
        assert!(DAY_SECS.div_ceil(LEAST_WATCH_SECS) <= TASK_RUNS_A_DAY);
        let watch = |cooldown: &str| {
            let trigger: toml::Table = toml::from_str(&format!(
                "topic = \"clock/local\"\nfield = \"known\"\nequals = true\n\
                 cooldown = \"{cooldown}\""
            ))
            .unwrap();
            clock_watch(&trigger)
        };
        assert_eq!(watch("90m").as_deref(), Some("90 minutes"));
        for cooldown in ["15m", "72m", "89m", "1h"] {
            assert_eq!(watch(cooldown), None, "{cooldown}");
        }
    }

    /// #8089 (Twelve's P3 on the HOLD): a clock trigger with any key that
    /// limits or holds it (`during`, `days`, `rearm`, `for`, `when`,
    /// `absent_for`, `wait`) is no watch, so it is never said "Every 90
    /// minutes" while it runs only some hours or days, and the middle form
    /// keeps no `tell` for it ([`is_clock_watch`]; lamp-skills tells once by
    /// the task's `tell` alone).
    #[test]
    fn a_clock_trigger_limited_or_held_is_no_watch() {
        let base = "topic = \"clock/local\"\nfield = \"known\"\nequals = true\n\
                    cooldown = \"90m\"\n";
        let skill = |trigger: &str| {
            format!("[permissions]\ntopics = [\"clock/local\"]\n\n[trigger]\n{trigger}")
        };
        // The trigger as it is read back with the watch said
        // ([`trigger_plainly`]'s `watch`), the shape alone judged.
        let said = |trigger: &str| {
            let table: toml::Table = toml::from_str(&skill(trigger)).unwrap();
            trigger_plainly(table.get("trigger"), true)
                .ok()
                .map(|(said, _)| said)
        };
        assert_eq!(said(base).as_deref(), Some("Every 90 minutes"));
        assert!(is_clock_watch(&skill(base)));
        for extra in [
            "during = { from = \"09:00\", to = \"17:00\" }",
            "days = [\"mon\", \"fri\"]",
            "rearm = \"ends\"",
            "for = \"5m\"",
            "when = \"appears\"",
            "absent_for = \"5m\"",
            "wait = \"10m\"",
        ] {
            let trigger = format!("{base}{extra}\n");
            assert!(!is_clock_watch(&skill(&trigger)), "{extra}");
            assert_ne!(
                said(&trigger).as_deref(),
                Some("Every 90 minutes"),
                "{extra}"
            );
        }
    }

    /// #8079's quality row (lamp-361f, 7 Dec, n4): a watch asked "about
    /// every hour" came back with `cooldown = "1h"`, under the least, and was
    /// no clock watch, so its tell was left out. Its while is raised to the
    /// least and it is a clock watch again; one at the least or more, or a
    /// trigger held or limited, is left as it is.
    #[test]
    fn a_clock_watch_more_often_than_the_least_is_raised_to_it() {
        let skill = |trigger: &str| {
            format!(
                "[permissions]\ntopics = [\"clock/local\"]\n\n[trigger]\ntopic = \"clock/local\"\n\
                 field = \"known\"\nequals = true\n{trigger}"
            )
        };
        let hourly = skill("cooldown = \"1h\"\n");
        assert!(!is_clock_watch(&hourly));
        let raised = watch_raised_to_least(&hourly).expect("raised");
        assert!(is_clock_watch(&raised), "{raised}");
        assert!(raised.contains("cooldown = \"90m\""), "{raised}");
        assert!(raised.contains("clock/local"), "{raised}");
        for kept in [
            skill("cooldown = \"90m\"\n"),
            skill("cooldown = \"2h\"\n"),
            skill("cooldown = \"1h\"\nrearm = \"ends\"\n"),
            "[trigger]\ntopic = \"air/state\"\ncooldown = \"1h\"\n".to_owned(),
        ] {
            assert_eq!(watch_raised_to_least(&kept), None, "{kept}");
        }
    }

    /// Reviewer-three's P2 on #9692: the trigger's header spelled otherwise,
    /// still valid TOML and kept by `make_no_cannot::block_kept`, is raised
    /// to the least too and told once through make_no_cannot's path; the
    /// model's other text is kept, its cooldown value alone changed.
    #[test]
    fn a_clock_watch_is_raised_whatever_its_trigger_header_spelling() {
        let answer = format!("tell: {}\n", crate::make_no_cannot::TELL_ONCE);
        for header in ["[trigger]", "[trigger] # polling", "[ trigger ]"] {
            let block = format!(
                "[permissions]\ntopics = [\"clock/local\"]\n\n{header}\ntopic = \"clock/local\"\n\
                 field = \"known\"\nequals = true\ncooldown = \"1h\"\n"
            );
            let block = crate::make_no_cannot::block_kept(&block).expect("kept");
            assert!(
                !crate::make_no_cannot::told_once(&answer, &block),
                "{header}"
            );
            let raised = watch_raised_to_least(&block).expect(header);
            assert_eq!(
                raised,
                block.replace("cooldown = \"1h\"", "cooldown = \"90m\""),
                "{header}"
            );
            assert!(
                crate::make_no_cannot::told_once(&answer, &raised),
                "{header}"
            );
        }
    }

    /// #7357: every topic `lamp_msgs` names (each `TOPIC` const and
    /// `TOPICS` list in its source, a census of the declarations) is one
    /// the lamp has ([`lamp_has`]): a topic declared and left out of
    /// [`lamp_msgs::declaration_of`] fails here until it is named.
    #[test]
    fn every_topic_lamp_msgs_names_is_one_the_lamp_has() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../msgs/src");
        let mut named = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|ext| ext != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            // Only the declarations, never the tests' own strings.
            let text = text.split("#[cfg(test)]").next().unwrap_or(&text);
            let mut rest = text;
            while let Some(at) = rest.find("pub const ") {
                rest = &rest[at + "pub const ".len()..];
                let (name, after) = rest.split_once(':').unwrap();
                if !name.ends_with("TOPIC") && !name.ends_with("TOPICS") {
                    continue;
                }
                let value = &after[..after.find(';').unwrap()];
                named.extend(value.split('"').skip(1).step_by(2).map(str::to_owned));
            }
        }
        assert!(named.len() > 80, "{}", named.len());
        let missing: Vec<&String> = named.iter().filter(|topic| !lamp_has(topic)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    /// #7357: [`READABLE`]'s fields are each message's own, as it is
    /// serialized: a field added to or taken from one fails here.
    #[test]
    fn the_readable_fields_are_the_messages_own() {
        let fields = |value: serde_json::Value| -> Vec<String> {
            let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
            keys.sort();
            keys
        };
        let readable = |topic: &str| -> Vec<String> {
            let mut keys: Vec<String> = READABLE
                .iter()
                .find(|(known, _)| *known == topic)
                .unwrap()
                .1
                .iter()
                .map(|field| field.to_string())
                .collect();
            keys.sort();
            keys
        };
        let json = |value: Result<serde_json::Value, _>| value.unwrap();
        let messages: [(&str, serde_json::Value); 7] = [
            (
                lamp_msgs::VoiceState::TOPIC,
                json(serde_json::to_value(lamp_msgs::VoiceState {
                    state: lamp_msgs::Voice::Resting,
                })),
            ),
            (
                lamp_msgs::RoomPresence::TOPIC,
                json(serde_json::to_value(lamp_msgs::RoomPresence {
                    someone: true,
                    nobody_s: 0,
                    by: Some(lamp_msgs::SeenBy::Face),
                })),
            ),
            (
                lamp_msgs::Faces::TOPIC,
                json(serde_json::to_value(lamp_msgs::Faces { faces: Vec::new() })),
            ),
            (
                lamp_msgs::StoodUp::TOPIC,
                json(serde_json::to_value(lamp_msgs::StoodUp {
                    sitting_s: 60,
                    side: Some(lamp_msgs::Side::Left),
                })),
            ),
            (
                lamp_msgs::HeadPet::TOPIC,
                json(serde_json::to_value(lamp_msgs::HeadPet {
                    stamp: lamp_msgs::ClockStamp {
                        clock_id: "c".into(),
                        at_us: 1,
                        sequence: 1,
                    },
                    session_id: "s".into(),
                    reader_session_id: "r".into(),
                    enabled: true,
                    contact_id: 1,
                    began_us: 1,
                    petted_us: 1,
                    observed_us: 1,
                    swaps: 1,
                    swaps_per_second: 1.0,
                    resting: false,
                    ended: false,
                })),
            ),
            (
                lamp_msgs::AirState::TOPIC,
                json(serde_json::to_value(lamp_msgs::AirState {
                    pm1_0: None,
                    pm2_5: None,
                    pm4_0: None,
                    pm10: None,
                    humidity: None,
                    temperature: Some(28.0),
                    co2_ppm: None,
                    feel: lamp_msgs::AirFeel::Unknown,
                })),
            ),
            (
                lamp_msgs::RoomActivity::TOPIC,
                json(serde_json::to_value(lamp_msgs::RoomActivity {
                    state: lamp_msgs::Activity::Away,
                    for_s: 0,
                    sitting_s: 0,
                    baseline: false,
                    yawns: 1,
                })),
            ),
        ];
        for (topic, message) in messages {
            assert_eq!(readable(topic), fields(message), "{topic}");
        }
        // The clock is lamp-skills' own, held to it there.
        assert_eq!(readable(CLOCK_TOPIC), ["day", "known", "minute"]);
        // A touch's one field a made skill tests, the head tap's (#10046),
        // one its message carries (`a_tap_is_a_touch_trigger_never_a_pat`).
        assert_eq!(readable(TOUCH_TOPIC), [TAP_TEST.0]);
        assert_eq!(READABLE.len(), 9);
    }

    /// #6066: each step and trigger kind a skill can declare is kept and
    /// said back: a pat, stuffy air and what someone at the desk is doing;
    /// a light's dim, out, shade and pattern, a turn to the face, the
    /// reading pose, the camera's look and a stand; the camera and an
    /// outbound grant named.
    #[test]
    fn every_kind_a_skill_can_declare_is_kept_and_said() {
        let kept_and_said = |trigger: &str, step: &str, said: &str| {
            let text = made_with(trigger, step);
            assert!(capped_with(&text, false).is_ok(), "{text}");
            assert_eq!(
                plainly_with(&text, false).unwrap(),
                format!("{said} It starts on its own."),
                "{step}"
            );
        };
        let pet = "topic = \"controls/pet\"\nfield = \"ended\"\nequals = false\nrearm = \"ends\"\n";
        let air = "topic = \"air/state\"\nfield = \"co2_ppm\"\nabove = 1200\nfor = \"10m\"\n";
        let down = "topic = \"room/activity\"\nfield = \"state\"\nequals = \"head_down\"\n\
                    for = \"45m\"\n";
        for (trigger, step, said) in [
            (
                pet,
                "body = { gesture = \"happy\" }",
                "When someone pats its head, it wiggles happily.",
            ),
            (
                air,
                "light = { dim = 1, until = \"ends\" }",
                "When the air has been stuffy, CO2 over 1200 ppm, for 10 minutes, it dims the \
                 light a step while that lasts.",
            ),
            (
                down,
                "light = { out = true, over = \"5s\" }",
                "When someone is head down at the desk for 45 minutes, it turns the light off \
                 slowly over 5 seconds.",
            ),
            (
                pet,
                "light = { relative = { warmer = 1, dimmer = 2 }, for = \"1m\" }",
                "When someone pats its head, it makes your light a shade warmer and 2 steps \
                 dimmer for a minute.",
            ),
            (
                pet,
                "light = { colour = \"orange\", level = 2, for = \"20s\", pattern = { kind = \
                 \"breathe\", period = \"6s\" } }",
                "When someone pats its head, it glows orange at level 2 for 20 seconds, \
                 breathing.",
            ),
            (
                pet,
                "body = { look_at = \"face\", gesture = \"nod\" }",
                "When someone pats its head, it turns to the face it sees and nods.",
            ),
            (
                pet,
                "body = { mood = \"reading\", for = \"1m\" }",
                "When someone pats its head, it holds its reading pose for a minute.",
            ),
            (
                pet,
                "look = true",
                "When someone pats its head, it takes a look with the camera.",
            ),
            (
                pet,
                "stand = 60",
                "When someone pats its head, it stands at 60 percent of its height.",
            ),
        ] {
            kept_and_said(trigger, step, said);
        }
        // The camera and an outbound grant, named in the said-back line.
        let camera = made_with(pet, "body = { gesture = \"nod\" }")
            .replace("body = true\n", "body = true\ncamera = true\n");
        assert!(capped_with(&camera, false).unwrap().1.camera);
        assert_eq!(
            plainly_with(&camera, false).unwrap(),
            "When someone pats its head, it nods, using the camera. It starts on its own."
        );
        let looks = camera.replace("body = { gesture = \"nod\" }", "look = true");
        assert_eq!(
            plainly_with(&looks, false).unwrap(),
            "When someone pats its head, it takes a look with the camera. It starts on its own."
        );
        let sends = made_with(pet, "body = { gesture = \"nod\" }")
            .replace("body = true\n", "body = true\nmessages = true\n");
        assert!(capped_with(&sends, false).unwrap().1.messages);
        assert_eq!(
            plainly_with(&sends, false).unwrap(),
            "When someone pats its head, it nods, and it may send a message to your phone. It starts \
             on its own."
        );
        // A step no runtime has yet: a send, a move of its own. Said as
        // what the lamp can't do yet, before the check, never repaired.
        for (step, what) in [
            (
                "text = \"I'm home\"",
                "sending a message or writing to a linked service",
            ),
            ("body = { move = \"spin\" }", "a move of its own"),
        ] {
            let text = made_with(pet, step);
            let cant = Refused(cant_yet(what), None);
            assert_eq!(capped_with(&text, false).unwrap_err(), cant, "{step}");
            assert_eq!(plainly_with(&text, false).unwrap_err(), cant, "{step}");
            assert_eq!(not_made_line(&cant.0), format!("{CANT_YET} {what}."));
        }
    }

    /// #6066 (a), the first builder's review: a made skill that starts
    /// itself is given the nudges' manners, never refused for lacking
    /// them; the say-back names that it starts on its own and how often. A
    /// grant no step uses is dropped (App Only's P2 on #6103). A skill a
    /// tool starts is left as it came.
    #[test]
    fn a_self_starting_made_skill_is_given_manners_not_refused() {
        let pet = "topic = \"controls/pet\"\nfield = \"ended\"\nequals = false\nrearm = \"ends\"\n";
        let wide = made_with(pet, "body = { gesture = \"nod\" }").replace(
            "body = true\n",
            "body = true\ncamera = true\nmessages = true\nknown_faces = true\n",
        );
        let mannered = paced(&wide);
        let table: toml::Table = toml::from_str(&mannered).unwrap();
        assert_eq!(table["most_a_day"].as_integer(), Some(3));
        assert_eq!(table["quiet"]["from"].as_str(), Some("22:00"));
        assert_eq!(table["quiet"]["to"].as_str(), Some("08:00"));
        assert_eq!(table["budget"]["group"].as_str(), Some(MANNERS_GROUP));
        assert_eq!(table["budget"]["per_hour"].as_integer(), Some(1));
        assert_eq!(table["rest"]["after_ignored"].as_integer(), Some(2));
        // No step sends or takes the picture: both grants dropped, not
        // refused; knowing who is in view said (Thirteen's P3).
        let granted = table["permissions"].as_table().unwrap();
        assert!(!granted.contains_key("camera") && !granted.contains_key("messages"));
        let (_, uses) = capped_with(&mannered, false).unwrap();
        assert!(!uses.camera && !uses.messages);
        assert_eq!(
            plainly_with(&mannered, false).unwrap(),
            "When someone pats its head, it nods, knowing who is in view. It starts on its own, \
             at most 3 times a day, one an hour with the lamp's other nudges, never from 22:00 \
             to 08:00, and rests till morning if ignored twice."
        );
        // Set once: pacing again changes nothing.
        assert_eq!(paced(&mannered), mannered);
        // Started by its tool alone, it isn't started by the lamp.
        let tool = "tool = \"dim_now\"\n[[do]]\nlight = { dim = 1 }\n";
        assert_eq!(super::mannered(tool), tool);
    }

    /// Thirteen's and App Only's P2 on #6103: each manner the model writes
    /// is clamped to its bound, never refused, and said as set.
    #[test]
    fn a_made_skills_manners_are_clamped_to_their_bounds() {
        let pet = "topic = \"controls/pet\"\nfield = \"ended\"\nequals = false\nrearm = \"ends\"\n";
        let nod = made_with(pet, "body = { gesture = \"nod\" }");
        let set = |head: &str, tail: &str| {
            let text = paced(&format!("{head}{nod}{tail}"));
            capped_with(&text, false).unwrap();
            (
                toml::from_str::<toml::Table>(&text).unwrap(),
                plainly_with(&text, false).unwrap(),
            )
        };
        // most_a_day: 1 to 6.
        for (asked, kept, said) in [
            (50, 6, "at most 6 times a day"),
            (6, 6, "at most 6 times a day"),
            (0, 1, "once a day"),
            (-3, 1, "once a day"),
        ] {
            let (table, plain) = set(&format!("most_a_day = {asked}\n"), "");
            assert_eq!(table["most_a_day"].as_integer(), Some(kept), "{asked}");
            assert!(plain.contains(said), "{plain}");
        }
        // [budget]: always the nudges' group, 1 or 2 an hour.
        for (asked, kept, said) in [
            (
                "group = \"mine\"\nper_hour = 30\n",
                2,
                "two an hour with the lamp's other nudges",
            ),
            (
                "group = \"wellbeing\"\nper_hour = 0\n",
                1,
                "one an hour with the lamp's other nudges",
            ),
            (
                "group = \"mine\"\nper_hour = 1\ngap = \"5m\"\n",
                1,
                "one an hour",
            ),
        ] {
            let (table, plain) = set("", &format!("\n[budget]\n{asked}"));
            assert_eq!(table["budget"]["group"].as_str(), Some(MANNERS_GROUP));
            assert_eq!(
                table["budget"]["per_hour"].as_integer(),
                Some(kept),
                "{asked}"
            );
            assert!(plain.contains(said), "{plain}");
        }
        // [rest] after_ignored: 1 to 3, 0 or less is 1.
        for (asked, kept, said) in [
            (1000, 3, "ignored 3 times"),
            (0, 1, "ignored once"),
            (-1, 1, "ignored once"),
        ] {
            let (table, plain) = set("", &format!("\n[rest]\nafter_ignored = {asked}\n"));
            assert_eq!(
                table["rest"]["after_ignored"].as_integer(),
                Some(kept),
                "{asked}"
            );
            assert!(plain.contains(said), "{plain}");
        }
        // [quiet] the nudges' night, whatever was written.
        let (table, plain) = set("", "\n[quiet]\nfrom = \"03:00\"\nto = \"04:00\"\n");
        assert_eq!(table["quiet"]["from"].as_str(), Some("22:00"));
        assert!(plain.contains("never from 22:00 to 08:00"), "{plain}");
    }

    /// #6066: a made skill on stuffy air is kept with the nudges' manners
    /// and an hour's cooldown at least, set not refused; one on a person's
    /// face by whose it is is what the lamp can't do yet (the trigger sees
    /// a face, never whose), said so with no repair.
    #[test]
    fn stuffy_air_is_paced_and_one_persons_face_is_cant_yet() {
        let air = "topic = \"air/state\"\nfield = \"co2_ppm\"\nabove = 1200\nfor = \"10m\"\n";
        for (cooldown, kept) in [
            ("", "1h"),
            ("cooldown = \"5m\"\n", "1h"),
            ("cooldown = \"3h\"\n", "3h"),
        ] {
            let text = paced(&made_with(
                &format!("{air}{cooldown}"),
                "light = { colour = \"blue\", level = 2, for = \"6s\" }",
            ));
            let table: toml::Table = toml::from_str(&text).unwrap();
            assert_eq!(
                table["trigger"]["cooldown"].as_str(),
                Some(kept),
                "{cooldown}"
            );
            assert_eq!(table["budget"]["group"].as_str(), Some(MANNERS_GROUP));
            capped_with(&text, false).unwrap();
            let said = plainly_with(&text, false).unwrap();
            assert!(
                said.contains("It starts on its own, at most 3 times a day"),
                "{said}"
            );
        }
        for key in ["name = \"Mai\"", "known = \"Mai\"", "who = \"Mai\""] {
            let text = paced(&made_with(
                &format!("topic = \"humans/faces/tracked\"\nwhen = \"appears\"\n{key}\n"),
                "cue = \"hum\"",
            ));
            assert_eq!(
                plainly_with(&text, false).unwrap_err(),
                Refused(cant_yet(ONE_PERSON), None),
                "{key}"
            );
        }
        assert_eq!(
            not_made_line(&cant_yet(ONE_PERSON)),
            "I can't do that yet: starting when it sees one particular person."
        );
    }

    /// Thirteen's P2 on #6103 and his 21:51 follow-up: the night stays quiet
    /// unless the trigger runs only within 08:00-22:00, or at a time the
    /// request's own words name (3 hours at most, within it). A window the
    /// model chose alone, or an all-day one, keeps it.
    #[test]
    fn the_night_stays_quiet_unless_its_window_is_within_the_day() {
        let pet = "topic = \"controls/pet\"\nfield = \"ended\"\nequals = false\nrearm = \"ends\"\n";
        let quiet = |request: &str, during: &str| {
            let text = paced_asked(
                &made_with(
                    &format!("{pet}during = {{ {during} }}\n"),
                    "body = { gesture = \"nod\" }",
                ),
                &asked_windows(request),
            );
            let table: toml::Table = toml::from_str(&text).unwrap();
            assert!(manners_kept(&table, &asked_windows(request)), "{text}");
            table.contains_key("quiet")
        };
        let no_time = "make a skill that nods when someone pats its head";
        // Within the day, asked or not: no quiet hours.
        assert!(!quiet(no_time, "from = \"08:00\", to = \"22:00\""));
        assert!(!quiet(no_time, "from = \"12:00\", to = \"13:00\""));
        // A night window the model chose alone keeps them.
        assert!(quiet(no_time, "from = \"01:00\", to = \"03:00\""));
        assert!(quiet(no_time, "from = \"22:00\", to = \"22:30\""));
        assert!(quiet(no_time, "from = \"00:00\", to = \"23:59\""));
        assert!(quiet(no_time, "from = \"07:00\", to = \"09:00\""));
        // A time the person named runs as said.
        for request in [
            "dim the light at ten tonight",
            "dim the light at 10 pm",
            "dim the light at 22:00",
            "dim the light from 22:00 to 22:30",
            "giảm đèn lúc 10 giờ tối",
            "dim the light at ten",
        ] {
            assert!(
                !quiet(request, "from = \"22:00\", to = \"22:30\""),
                "{request}"
            );
            // Not at another hour of the night, nor wider than asked.
            assert!(
                quiet(request, "from = \"01:00\", to = \"03:00\""),
                "{request}"
            );
            assert!(
                quiet(request, "from = \"00:00\", to = \"23:59\""),
                "{request}"
            );
        }
        assert!(!quiet(
            "nod from 23:30 to 01:00",
            "from = \"23:30\", to = \"01:00\""
        ));
        assert!(quiet(
            "nod from 22:00 to 01:01",
            "from = \"22:00\", to = \"01:01\""
        ));
        assert!(quiet("dim at 10 am", "from = \"22:00\", to = \"22:30\""));
    }

    /// The times a request names, as windows of minutes ([`asked_windows`]).
    #[test]
    fn the_times_a_request_names_are_read_from_its_words() {
        let ten_pm = (22 * 60, 23 * 60);
        assert_eq!(asked_windows("dim the light at 10 pm"), [ten_pm]);
        assert_eq!(asked_windows("dim the light at 10pm"), [ten_pm]);
        assert_eq!(asked_windows("dim the light at ten tonight"), [ten_pm]);
        assert_eq!(asked_windows("giảm đèn lúc 10 giờ tối"), [ten_pm]);
        assert_eq!(asked_windows("at 22:00 dim it"), [ten_pm]);
        assert_eq!(
            asked_windows("from 22:00 to 22:30"),
            [(22 * 60, 22 * 60 + 30)]
        );
        assert_eq!(asked_windows("at ten"), [(10 * 60, 11 * 60), ten_pm]);
        assert_eq!(asked_windows("at 7 am"), [(7 * 60, 8 * 60)]);
        assert!(asked_windows("make a skill that nods when someone pats its head").is_empty());
        assert!(asked_windows("glow when two people come").is_empty());
    }

    /// A skill added from a file keeps the cap from before #6066 (App
    /// Only's P2 on #6103), and every service a made skill reads is asked
    /// to be linked (Thirteen's P3).
    #[test]
    fn a_skill_from_a_file_keeps_the_old_cap_and_every_read_is_asked_for() {
        let tool = "kind = \"installable\"\nversion = \"1.0.0\"\ntool = \"glow_back\"\n\
                    [permissions]\nlight = true\n[[do]]\nlight = { colour = \"cyan\" }\n";
        assert!(capped_added(tool).is_ok());
        for wider in [
            "camera = true",
            "messages = true",
            "known_faces = true",
            "who = true",
        ] {
            let text = tool.replace("light = true\n", &format!("light = true\n{wider}\n"));
            assert!(
                capped_added(&text)
                    .unwrap_err()
                    .0
                    .contains("more than the light and the head"),
                "{wider}"
            );
        }
        let both = READ_TOML.replace(
            "google_calendar = \"read\"",
            "google_calendar = \"read\", google_drive = \"read\"",
        );
        let (_, uses) = capped_with(&both, true).unwrap();
        assert_eq!(uses.reads.len(), 2);
        assert_eq!(Uses::of_json(&uses.json()), uses);
        let needs = needs_link(&uses, || Some(vec!["google_drive".into()])).unwrap();
        assert_eq!(needs.len(), 1);
        assert_eq!(needs[0]["code"], "google_calendar");
        let needs = needs_link(&uses, || Some(Vec::new())).unwrap();
        assert_eq!(needs.len(), 2);
    }

    /// A face coming into view (never whose), someone at the desk getting
    /// up, and a time each day are said as lamp-skills runs them, and kept.
    #[test]
    fn a_face_a_getting_up_and_a_time_each_day_are_said() {
        let kept_and_said = |trigger: &str, step: &str, said: &str| {
            let text = made_with(trigger, step);
            assert!(capped_with(&text, false).is_ok(), "{text}");
            assert_eq!(
                plainly_with(&text, false).unwrap(),
                format!("{said} It starts on its own.")
            );
        };
        let face = "topic = \"humans/faces/tracked\"\nwhen = \"appears\"\n";
        kept_and_said(
            &format!("{face}cooldown = \"1h\"\n"),
            "body = { gesture = \"greeting\" }",
            "When the lamp sees a face, after seeing none, it lifts its head and arm in a \
             greeting, at most once an hour.",
        );
        kept_and_said(
            &format!("{face}for = \"3s\"\nabsent_for = \"10m\"\n"),
            "light = { colour = \"warm\", level = 2, for = \"20s\" }",
            "When the lamp has seen a face for 3 seconds, after seeing none for 10 minutes, it \
             glows warm at level 2 for 20 seconds.",
        );
        kept_and_said(
            "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\nwhen = \"appears\"\n",
            "body = { gesture = \"headshake\" }",
            "When someone sitting at the desk gets up, it shakes its head.",
        );
        let clock = "topic = \"clock/local\"\nfield = \"known\"\nequals = true\nrearm = \"ends\"\n";
        kept_and_said(
            &format!("{clock}during = {{ from = \"22:00\", to = \"22:01\" }}\n"),
            "light = { dim = 1 }",
            "Every day at 22:00, it dims the light a step.",
        );
        kept_and_said(
            &format!(
                "{clock}during = {{ from = \"23:59\", to = \"00:00\" }}\ncooldown = \"12h\"\n"
            ),
            "body = { gesture = \"sleepy\" }",
            "Every day at 23:59, it droops sleepily, at most once every 12 hours.",
        );
    }

    /// #6066: a time on named days of the week, as lamp-skills reads
    /// `days`, is kept and said with its days ("every Wednesday and Friday
    /// at 3:17 in the morning", refused on lamp-9adf staging 11625).
    #[test]
    fn a_time_on_named_weekdays_is_kept_and_said_with_its_days() {
        let clock = "topic = \"clock/local\"\nfield = \"known\"\nequals = true\nrearm = \"ends\"\n\
                     during = { from = \"03:17\", to = \"03:18\" }\n";
        for (days, every) in [
            ("[\"wed\", \"fri\"]", "Every Wednesday and Friday"),
            ("[\"fri\", \"wed\", \"fri\"]", "Every Wednesday and Friday"),
            ("\"sun\"", "Every Sunday"),
            (
                "[\"mon\", \"wed\", \"sat\"]",
                "Every Monday, Wednesday and Saturday",
            ),
            ("\"weekdays\"", "Every weekday"),
            ("[\"weekend\"]", "Every Saturday and Sunday"),
            ("[\"weekdays\", \"weekend\"]", "Every day"),
            ("[\"weekdays\", \"mon\"]", "Every weekday"),
        ] {
            let text = made_with(&format!("{clock}days = {days}\n"), "light = { dim = 1 }");
            assert!(capped_with(&text, false).is_ok(), "{text}");
            assert!(
                paced(&text).contains(&format!("\ndays = {days}\n")),
                "{days}"
            );
            assert_eq!(
                plainly_with(&text, false).unwrap(),
                format!("{every} at 03:17, it dims the light a step. It starts on its own."),
                "{days}"
            );
        }
        // #6103's quiet rule holds as for a time each day: a weekday time
        // the request names runs as said, a night one the model chose alone
        // keeps 22:00-08:00 quiet, one within the day needs none.
        for (request, during, kept_quiet) in [
            (
                "every Wednesday and Friday at 3:17 in the morning, dim the light",
                "03:17",
                false,
            ),
            (
                "on Wednesdays and Fridays, dim the light at night",
                "03:17",
                true,
            ),
            ("on Wednesdays and Fridays, dim the light", "09:00", false),
            (
                "every Wednesday and Friday at 10 pm, dim the light",
                "22:00",
                false,
            ),
        ] {
            let asked = asked_windows(request);
            let quiet = |days: &str| {
                let minute = one_minute_after(during);
                let text = paced_asked(
                    &made_with(
                        &format!(
                            "topic = \"clock/local\"\nfield = \"known\"\nequals = true\n\
                             rearm = \"ends\"\nduring = {{ from = \"{during}\", to = \
                             \"{minute}\" }}\n{days}"
                        ),
                        "light = { dim = 1 }",
                    ),
                    &asked,
                );
                let table: toml::Table = toml::from_str(&text).unwrap();
                assert!(manners_kept(&table, &asked), "{text}");
                assert!(said_mannered(&text, &asked).is_ok(), "{text}");
                table.contains_key("quiet")
            };
            assert_eq!(quiet(""), kept_quiet, "{request}");
            assert_eq!(
                quiet("days = [\"wed\", \"fri\"]\n"),
                kept_quiet,
                "{request}"
            );
        }
        // One that speaks, as the voice makes it: its hour and its manners
        // set, said with its days.
        let request = "every Wednesday and Friday at 3:17 in the morning, say time to take out \
                       the bins";
        let asked = asked_windows(request);
        let text = paced_asked(
            &made_with(
                &format!("{clock}days = [\"wed\", \"fri\"]\n"),
                "say = { text = \"Time to take out the bins.\" }",
            )
            .replace("body = true\n", "body = true\nspeak = true\n"),
            &asked,
        );
        assert!(capped_with(&text, false).is_ok(), "{text}");
        let said = said_mannered(&text, &asked).unwrap();
        assert!(
            said.starts_with(
                "Every Wednesday and Friday at 03:17, it says “Time to take out the bins.”, at \
                 most once an hour."
            ),
            "{said}"
        );
    }

    /// The minute after `HH:MM`, as `HH:MM`.
    fn one_minute_after(at: &str) -> String {
        let minutes = minutes(at).unwrap();
        hhmm((minutes + 1) % (24 * 60))
    }

    /// #6070, the Reviewer-lead's P2, by #6066's rule (a): a made skill on a
    /// face coming into view, a gesture or a light alone, runs only after
    /// seeing none for a minute, set and never refused: missing or shorter
    /// is set to `"1m"`, a longer one kept; `rearm` alone or `"present"`
    /// becomes `when = "appears"`, which `absent_for` needs in lamp-skills.
    /// One on someone getting up has a cooldown of a minute or more; one
    /// that speaks keeps its hour.
    #[test]
    fn a_face_skill_waits_a_minute_away_and_a_getting_up_a_minute() {
        let face = "topic = \"humans/faces/tracked\"\nwhen = \"appears\"\n";
        let greeting = "body = { gesture = \"greeting\" }";
        for (absent, kept) in [
            ("", "1m"),
            ("absent_for = \"10s\"\n", "1m"),
            ("absent_for = \"59s\"\n", "1m"),
            ("absent_for = \"soon\"\n", "1m"),
            ("absent_for = \"18446744073709551615h\"\n", "1m"),
            ("absent_for = \"60s\"\n", "60s"),
            ("absent_for = \"5m\"\n", "5m"),
        ] {
            let text = made_with(&format!("{face}{absent}"), greeting);
            let set = paced(&text);
            let table: toml::Table = toml::from_str(&set).unwrap();
            assert_eq!(
                table["trigger"]["absent_for"].as_str(),
                Some(kept),
                "{absent}"
            );
            assert_eq!(table["trigger"]["when"].as_str(), Some("appears"));
            // No cooldown is added: the minute away is its manners.
            assert!(table["trigger"].get("cooldown").is_none(), "{set}");
            capped_with(&set, false).unwrap();
            assert_eq!(paced(&set), set, "paced once is paced");
        }
        assert_eq!(
            plainly_with(&paced(&made_with(face, greeting)), false).unwrap(),
            "When the lamp sees a face, after seeing none for a minute, it lifts its head and \
             arm in a greeting. It starts on its own, at most 3 times a day, one an hour with \
             the lamp's other nudges, never from 22:00 to 08:00, and rests till morning if \
             ignored twice."
        );
        // `rearm` alone, or `"present"` beside it: appears, so the minute
        // counts.
        for when in [
            "rearm = \"ends\"\n",
            "when = \"present\"\nrearm = \"ends\"\n",
        ] {
            let text = made_with(
                &format!("topic = \"humans/faces/tracked\"\n{when}"),
                greeting,
            );
            let table: toml::Table = toml::from_str(&paced(&text)).unwrap();
            assert_eq!(table["trigger"]["when"].as_str(), Some("appears"), "{when}");
            assert_eq!(
                table["trigger"]["absent_for"].as_str(),
                Some("1m"),
                "{when}"
            );
            capped_with(&paced(&text), false).unwrap();
        }
        // A face skill that speaks gets both: the hour and the minute away.
        let hello = made_with(face, "say = { text = \"Hello again!\" }")
            .replace("body = true\n", "speak = true\n");
        let table: toml::Table = toml::from_str(&paced(&hello)).unwrap();
        assert_eq!(table["trigger"]["cooldown"].as_str(), Some("1h"));
        assert_eq!(table["trigger"]["absent_for"].as_str(), Some("1m"));
        // Someone getting up: a cooldown of a minute, a longer one kept.
        let stood = "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n";
        for (cooldown, kept) in [
            ("", "1m"),
            ("cooldown = \"20s\"\n", "1m"),
            ("cooldown = \"10m\"\n", "10m"),
        ] {
            let text = made_with(
                &format!("{stood}{cooldown}"),
                "body = { gesture = \"headshake\" }",
            );
            let table: toml::Table = toml::from_str(&paced(&text)).unwrap();
            assert_eq!(
                table["trigger"]["cooldown"].as_str(),
                Some(kept),
                "{cooldown}"
            );
            assert!(table["trigger"].get("absent_for").is_none());
            capped_with(&paced(&text), false).unwrap();
        }
        // Other triggers, silent, keep their own floors: only the manners
        // are set, the night kept quiet: no request named the time.
        let clock = made_with(
            "topic = \"clock/local\"\nfield = \"known\"\nequals = true\nrearm = \"ends\"\n\
             during = { from = \"22:00\", to = \"22:01\" }\n",
            "light = { dim = 1 }",
        );
        assert_eq!(say_paced(&clock), clock);
        assert!(paced(&clock).contains("[quiet]"));
    }

    /// What lamp-skills would run otherwise than said, or that reads who
    /// someone is, is refused: a face by a field or a list (a name, a known
    /// face), a face held while in view, a getting up held a while, a time
    /// over a window, a day of the week lamp-skills doesn't name, or days
    /// on anything but a time.
    #[test]
    fn a_face_by_who_a_window_or_an_unknown_day_is_refused() {
        let part =
            |trigger: &str| match plainly_with(&made_with(trigger, "light = { dim = 1 }"), false) {
                Err(Refused(why, Some(lines))) => {
                    assert_eq!(why, UNSAID);
                    assert!(lines.contains(SAYABLE_TRIGGERS), "{lines}");
                    assert!(lines.len() <= MOST_REPAIR_BYTES, "{}", lines.len());
                    lines
                }
                other => panic!("{trigger}: {other:?}"),
            };
        let faces = "Can't be said plainly: trigger topic humans/faces/tracked";
        let face = "topic = \"humans/faces/tracked\"\nwhen = \"appears\"\n";
        assert!(
            part(&format!("{face}field = \"name\"\nequals = \"Alex\"\n")).starts_with(&format!(
                "{faces}, its field and equals: a face in view has no test, never who."
            ))
        );
        assert!(
            part(&format!("{face}each = \"faces\"\nkey = \"known\"\n"))
                .starts_with(&format!("{faces}, keys each, key."))
        );
        assert!(part(&format!("{face}near = 0.2\n")).starts_with(&format!("{faces}, keys near.")));
        assert!(
            part("topic = \"humans/faces/tracked\"\nfor = \"5s\"\n")
                .starts_with(&format!("{faces}, its when"))
        );
        // Known faces may be declared (#6066), but no trigger here reads
        // who: a face in view is said as any face.
        let known = made_with(face, "light = { dim = 1 }")
            .replace("body = true\n", "body = true\nknown_faces = true\n");
        assert!(capped_with(&known, false).unwrap().1.known_faces);
        let stood = "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n";
        assert!(part(&format!("{stood}for = \"10s\"\n")).contains("its for or absent_for"));
        assert!(part(&stood.replace("above = 0", "above = 600")).contains("its field and above"));
        let clock = "topic = \"clock/local\"\nfield = \"known\"\nequals = true\n";
        let at = "during = { from = \"22:00\", to = \"22:01\" }\n";
        let clocked = "Can't be said plainly: trigger topic clock/local";
        for trigger in [
            format!("{clock}{at}"),
            format!("{clock}rearm = \"ends\"\nduring = {{ from = \"22:00\", to = \"22:30\" }}\n"),
            format!("{clock}rearm = \"ends\"\nduring = {{ from = \"9:00\", to = \"9:01\" }}\n"),
            format!("{clock}rearm = \"ends\"\nfor = \"1m\"\n{at}"),
            format!("{clock}rearm = \"ends\"\n"),
        ] {
            assert!(
                part(&trigger).starts_with(&format!("{clocked}, its test, rearm and during")),
                "{trigger}"
            );
        }
        // `days` as lamp-skills reads them (#6066), and only on a time.
        for (days, why) in [
            (
                "[\"wednesday\"]",
                "wednesday is not mon to sun, weekdays or weekend.",
            ),
            ("[\"Wed\"]", "Wed is not mon to sun"),
            ("\"weekly\"", "weekly is not mon to sun"),
            ("[]", "it names no day."),
            ("[\"mon\", 3]", "another is not mon to sun"),
            ("[\"mon\", \"a b\"]", "another is not mon to sun"),
        ] {
            let said = part(&format!("{clock}rearm = \"ends\"\n{at}days = {days}\n"));
            assert!(
                said.starts_with(&format!("{clocked}, its days: {why}")),
                "{days}: {said}"
            );
        }
        assert!(
            part(
                "topic = \"room/presence\"\nfield = \"someone\"\nequals = true\n\
                 days = [\"mon\"]\n"
            )
            .contains("its days, only on a time of day")
        );
        assert!(
            part("topic = \"voice/state\"\nfield = \"state\"\nabove = 0\n").contains("its above")
        );
    }

    /// Every gesture lamp-skills plays for a skill (the body's clips but
    /// `idle`) has a saying, one a step; a name the body hasn't, `idle`, or
    /// a table of clips is refused.
    #[test]
    fn every_gesture_of_the_body_is_said_and_no_other() {
        let clips: Vec<&str> = lamp_body::clips::ALL
            .iter()
            .map(|clip| clip.name)
            .filter(|name| *name != "idle")
            .collect();
        for name in &clips {
            assert!(gesture_said(name).is_some(), "{name} has no saying");
        }
        assert_eq!(gesture_names(), clips.join(", "));
        let presence = "topic = \"room/presence\"\nfield = \"someone\"\nequals = true\n";
        let said = |gesture: &str| {
            plainly_with(
                &made_with(presence, &format!("body = {{ gesture = \"{gesture}\" }}")),
                false,
            )
        };
        for (gesture, saying) in [
            ("dance_waltz", "leans in a slow waltz"),
            ("laugh", "tips its head back in a laugh"),
            ("scanning", "looks all round the room"),
            ("nod", "nods"),
        ] {
            assert_eq!(
                said(gesture).unwrap(),
                format!("When someone comes to the desk, it {saying}. It starts on its own.")
            );
        }
        for refused in ["moonwalk", "idle", "dip", "tilt_left", "Nod"] {
            match said(refused) {
                Err(Refused(why, Some(lines))) => {
                    assert_eq!(why, UNSAID);
                    assert!(lines.starts_with("Can't be said plainly: [[do]] step 1, body"));
                    assert!(lines.contains("a listed gesture"), "{lines}");
                }
                other => panic!("{refused}: {other:?}"),
            }
        }
        let two = made_with(presence, "body = { gesture = \"nod\", move = \"wave\" }");
        assert!(plainly_with(&two, false).is_err());
        let table = made_with(presence, "body = { gesture = { calm = [\"nod\"] } }");
        assert!(plainly_with(&table, false).is_err());
    }

    /// `lamp-skills` counts a trigger's `absent_for` only with
    /// `when = "appears"`: on someone coming to the desk it is said as
    /// coming back; anywhere else, or without "appears", it is unsaid.
    #[test]
    fn someone_coming_back_after_a_while_away_is_said() {
        let back = |rest: &str| {
            format!(
                "[trigger]\ntopic = \"room/presence\"\nfield = \"someone\"\nequals = true\n\
                 {rest}rearm = \"ends\"\n\n[[do]]\nlight = {{ colour = \"green\", level = 2, \
                 for = \"20s\" }}\n"
            )
        };
        assert_eq!(
            plainly(&back("when = \"appears\"\nabsent_for = \"10m\"\n")).unwrap(),
            "When someone comes back to the desk after it was empty for 10 minutes, it glows \
             green at level 2 for 20 seconds. It starts on its own."
        );
        assert_eq!(
            plainly(&back("when = \"appears\"\n")).unwrap(),
            "When someone comes to the desk, it glows green at level 2 for 20 seconds. It starts on its own."
        );
        assert_eq!(
            plainly(&back("when = \"present\"\nfor = \"5s\"\n")).unwrap(),
            "When someone has been at the desk for 5 seconds, it glows green at level 2 for 20 \
             seconds. It starts on its own."
        );
        let part = |toml: &str| match plainly_with(toml, false) {
            Err(Refused(_, Some(lines))) => lines,
            other => panic!("{other:?}"),
        };
        let presence = "Can't be said plainly: trigger topic room/presence";
        assert!(part(&back("absent_for = \"10m\"\n")).starts_with(&format!(
            "{presence}, its absent_for, which goes with when = \"appears\"."
        )));
        assert!(
            part(&back("when = \"changes\"\n"))
                .starts_with(&format!("{presence}, its {WHEN_PART}."))
        );
        assert!(
            part(&back("when = \"appears\"\nabsent_for = \"soon\"\n"))
                .starts_with(&format!("{presence}, its absent_for"))
        );
        let left = back("when = \"appears\"\nabsent_for = \"10m\"\n")
            .replace("equals = true", "equals = false");
        assert!(part(&left).starts_with(&format!(
            "{presence}, its absent_for, only for someone coming back."
        )));
    }

    /// The making model's instructions and the brief say what "come back
    /// to my desk" is, so the first answer is on the desk's presence.
    #[test]
    fn the_brief_and_the_triggers_say_what_coming_back_to_the_desk_is() {
        let brief = brief("glow green when I come back to my desk").unwrap();
        assert!(
            brief.contains("one [trigger] as listed (coming to the desk is room/presence)"),
            "{brief}"
        );
        assert!(TRIGGER_MEANINGS.contains("someone comes or comes back to the desk"));
        assert!(TRIGGER_MEANINGS.contains("when = \"appears\", absent_for = \"5m\""));
        assert!(SAYABLE_TRIGGERS.contains(trigger_meanings!()));
        assert!(TRIGGER_MEANINGS.contains("\"controls/pet\", \"ended\", equals false"));
        assert!(TRIGGER_MEANINGS.contains(
            "}. On some days only, add days = [\"wed\", \"fri\"] (mon to sun, \"weekdays\", \
             \"weekend\"). Also: a pat"
        ));
    }

    /// #10046: "dim the light low" was written with a level or a for
    /// beside its dim, which `lamp-skills`' dim takes neither of, and the
    /// loosening took the dim out. Tidied, they are taken out and the dim
    /// kept; a colour's level and for stay.
    #[test]
    fn a_dims_level_and_for_are_tidied_out_and_the_dim_kept() {
        let pet = "topic = \"controls/pet\"\nfield = \"ended\"\nequals = false\nrearm = \"ends\"\n";
        let read = |text: &str| toml::from_str::<toml::Table>(text).unwrap();
        let want = tidied(&made_with(pet, "light = { dim = 4 }"));
        for step in [
            "light = { level = 1, dim = 4 }",
            "light = { dim = 4, for = \"5m\" }",
            "light = { dim = 4, level = 1, for = \"10m\" }",
        ] {
            let tidy = tidied(&made_with(pet, step));
            assert_eq!(read(&tidy), read(&want), "{step}: {tidy}");
            capped(&tidy).unwrap();
        }
        let colour = made_with(
            pet,
            "light = { colour = \"warm\", level = 1, for = \"10m\" }",
        );
        assert!(tidied(&colour).contains("level = 1, for = \"10m\""));
    }

    /// #10046: "turn the light warm" and "fade the light up slowly" were
    /// written "warm white", "warmwhite" and "warm_white" (41 drafts in two
    /// eval runs), refused by lamp-skills and their colour loosened out.
    /// Each name of a colour the light has is written as it, in the text,
    /// by its meaning: a warm white is the light's `white` (a warm white
    /// already), never `warm`'s amber;
    /// a said start's light too; a colour none names, and words in a say,
    /// are left as they came.
    #[test]
    fn a_lights_colour_under_another_name_is_written_as_the_lights_own() {
        let pet = "topic = \"controls/pet\"\nfield = \"ended\"\nequals = false\nrearm = \"ends\"\n";
        let lit = |colour: &str| {
            made_with(
                pet,
                &format!("light = {{ colour = \"{colour}\", level = 3, for = \"10m\" }}"),
            )
        };
        let want = lit("white");
        for (name, meant) in [
            ("warm white", "white"),
            ("warmwhite", "white"),
            ("warm_white", "white"),
            ("Warm-White", "white"),
            ("WARM", "warm"),
        ] {
            assert_eq!(colour_named(&lit(name)), lit(meant), "{name}");
            capped(&colour_named(&lit(name))).unwrap();
        }
        let single = made_with(
            pet,
            "light = { colour = 'warm white', level = 3, for = \"10m\" }",
        );
        assert_eq!(colour_named(&single), want);
        assert_eq!(
            colour_named(&made_with(pet, "light = { colour = \"White\" }")),
            made_with(pet, "light = { colour = \"white\" }")
        );
        for kept in [
            want.clone(),
            made_with(pet, "light = { colour = \"teal\", level = 3 }"),
            made_with(pet, "say = { text = \"A warm white glow.\" }"),
            "not = toml = at all".to_owned(),
        ] {
            assert_eq!(colour_named(&kept), kept);
        }
        assert_eq!(
            colour_named(&made_with(pet, "light = { colour = \"magenta\" }")),
            made_with(pet, "light = { colour = \"purple\" }")
        );
        // A show's frames too ("flash the light in colors").
        let show = "[[light]]\ncolour = \"red\"\nlevel = 5\nfor = \"2s\"\n\n[[light]]\n\
                    colour = \"magenta\"\nlevel = 1\nfor = \"2s\"\n";
        assert_eq!(
            show_colour_named(show),
            show.replace("\"magenta\"", "\"purple\"")
        );
        let teal = show.replace("magenta", "teal");
        assert_eq!(show_colour_named(&teal), teal);
        // A said start's light is read after it (`keep_asked`).
        set_said_here(Some(true));
        let said = BUSY.replace("\"red\"", "\"warm white\"");
        assert!(said_asked(&said).is_err());
        assert_eq!(
            said_asked(&colour_named(&said)).unwrap().unwrap().colour,
            "white"
        );
        set_said_here(None);
    }

    /// #10046: "when I say lights out, turn the light off" was written with
    /// its asks and a `[said]` start, refused ("asks beside [said]"), and
    /// the said start's repair held it to one colour. With both switches
    /// on, the said start beside the asks is taken out, as a table or one
    /// line; alone, or with a switch off, it stays for the check. Its
    /// repair is told the asks are the words named to start it.
    #[test]
    fn a_said_start_beside_the_asks_that_start_it_is_taken_out() {
        let asks = "asks = [\"lights out\"]\nkind = \"installable\"\nversion = \"1.0.0\"\n\n\
                    [permissions]\nlight = true\n\n[ask]\npolicy = \"nudge\"\n\n[[do]]\n\
                    light = { out = true }\n";
        let table = asks.replace(
            "[ask]",
            "[said]\ntold = \"lights out\"\nwhen = \"when they say lights out\"\n\n[ask]",
        );
        let line = asks.replace(
            "version = \"1.0.0\"\n",
            "version = \"1.0.0\"\nsaid = { told = \"lights out\", when = \"when they say it\" }\n",
        );
        let last = format!("{asks}\n[said]\ntold = \"lights out\"\nwhen = \"when they say it\"\n");
        let read = |text: &str| toml::from_str::<toml::Table>(text).unwrap();
        for (said, asked) in [(true, true), (true, false), (false, true)] {
            set_said_here(Some(said));
            set_asks_here(Some(asked));
            for text in [&table, &line, &last] {
                let taken = said_beside_asks_taken(text);
                if said && asked {
                    assert_eq!(read(&taken), read(asks), "{text}");
                } else {
                    assert_eq!(&taken, text);
                }
            }
            // #10046's read: a said start told other words than its asks
            // stays, for the check to refuse.
            let busy = table.replace("told = \"lights out\"", "told = \"I'm busy\"");
            assert_eq!(said_beside_asks_taken(&busy), busy);
            assert!(said_asked(&busy).is_err());
            let alone = table.replace("asks = [\"lights out\"]\n", "");
            assert_eq!(said_beside_asks_taken(&alone), alone);
            let Err(Refused(_, Some(lines))) = said_asked(&alone) else {
                panic!("{alone}");
            };
            assert_eq!(lines.contains(SAID_OR_ASKS), asked, "{lines}");
        }
        set_said_here(None);
        set_asks_here(None);
    }

    /// Leo's ruling, 10 Dec (#10046): the person's one-word phrase ("when I
    /// say party, flash the light") is kept as the lamp's two-word phrase,
    /// their word and "time", whatever asks the model wrote; never refused
    /// for its one word, and said back with the phrase kept. A phrase of
    /// more words, or none named, is left to the check as before.
    #[test]
    fn a_one_word_phrase_is_kept_as_the_lamps_two_word_one_and_said_back() {
        for (line, kept) in [
            ("When I say party, flash the light in colors.", "party time"),
            (
                "When I say sunrise, fade the light up slowly.",
                "sunrise time",
            ),
            ("When I say ocean, turn the light blue.", "ocean time"),
            (
                "When I say candle, flicker the light orange.",
                "candle time",
            ),
            (
                "When I say agenda, read me today's calendar.",
                "agenda time",
            ),
            (
                "When I say quake, tell me the latest big earthquake.",
                "quake time",
            ),
        ] {
            assert_eq!(
                one_word_ask(line, &|_| false).as_deref(),
                Some(kept),
                "{line}"
            );
        }
        for line in [
            "When I say reading time, turn the light warm.",
            "Glow blue when I sit down.",
            "say good morning at eight",
            // "time" with either word after it is still the lamp's own.
            "whenever you say time, glow blue",
            // A sound heard, never a phrase of theirs.
            "When you hear thunder, turn the light blue.",
            "when I hear thunder, glow blue",
            // What the lamp says, never the person's start (#10046's read).
            "When I say good night, you say bye",
            "When you say party, flash the light in colors.",
            "if you said hello, glow green",
        ] {
            assert_eq!(one_word_ask(line, &|_| false), None, "{line}");
        }
        let line = "When I say sunrise, fade the light up slowly.";
        let asks = |given: &str| {
            format!(
                "asks = [{given}]\nkind = \"installable\"\nversion = \"1.0.0\"\n\n\
                 [permissions]\nlight = true\n\n[[do]]\nlight = {{ colour = \"warm\", level = \
                 3, for = \"30s\" }}\n"
            )
        };
        let want = asks("\"sunrise time\"");
        let no_other = |_: &str| false;
        set_asks_here(Some(true));
        for given in [
            "\"sunrise\"",
            "\"say sunrise\"",
            "\"sunrise light fade\", \"sunrise\"",
        ] {
            let kept = one_word_asks_kept(&asks(given), line, &no_other);
            assert_eq!(kept, want, "{given}");
            capped(&kept).unwrap();
            asks_heard(&kept, line).unwrap();
            assert!(their_ask_refused(&kept, line).is_none());
            assert!(
                plainly(&kept)
                    .unwrap()
                    .starts_with("When you say “sunrise time”,"),
                "{}",
                plainly(&kept).unwrap()
            );
        }
        // Lifted first when written under a table (`keep_asked`).
        let under = want
            .replace("asks = [\"sunrise time\"]\n", "")
            .replace("light = true\n", "light = true\nasks = [\"sunrise\"]\n");
        assert_eq!(
            toml::from_str::<toml::Table>(&one_word_asks_kept(
                &asks_lifted(&under),
                line,
                &no_other
            ))
            .unwrap(),
            toml::from_str::<toml::Table>(&want).unwrap()
        );
        assert_eq!(one_word_asks_kept(&want, line, &no_other), want);
        let more = "When I say reading time, turn the light warm.";
        assert_eq!(
            one_word_asks_kept(&asks("\"reading\""), more, &no_other),
            asks("\"reading\"")
        );
        let trigger = made_with(
            "topic = \"controls/pet\"\nfield = \"ended\"\nequals = false\n",
            "light = { out = true }",
        );
        assert_eq!(one_word_asks_kept(&trigger, line, &no_other), trigger);
        // #10046's read: every other phrase the person named is kept, the
        // one word alone rewritten, and a skill a trigger starts is left.
        let both = "When I say party, flash the light, and when I say dance mode, do the same.";
        let named = one_word_asks_kept(&asks("\"party\", \"dance mode\""), both, &no_other);
        assert_eq!(named, asks("\"party time\", \"dance mode\""));
        capped(&named).unwrap();
        asks_heard(&named, both).unwrap();
        let triggered = asks("\"party\"").replace(
            "[[do]]",
            "[trigger]\ntopic = \"controls/pet\"\nfield = \"ended\"\nequals = false\n\n[[do]]",
        );
        assert_eq!(one_word_asks_kept(&triggered, both, &no_other), triggered);
        // #10046's read: "you say" is the lamp's line. Before, this gave
        // ["bye time", "good night"]; now the asks stay as the person said
        // them, and a lamp's line written as an ask is never kept as theirs.
        let night = "When I say good night, you say bye";
        let good_night = asks("\"good night\"");
        assert_eq!(
            one_word_asks_kept(&good_night, night, &no_other),
            good_night
        );
        let party_bye = "When I say party, you say bye";
        assert_eq!(
            one_word_asks_kept(&asks("\"party\", \"bye\""), party_bye, &no_other),
            asks("\"party time\"")
        );
        assert_eq!(
            one_word_ask("If I say party, glow red", &no_other).as_deref(),
            Some("party time")
        );
        assert_eq!(
            one_word_ask("I said party, so glow red", &no_other).as_deref(),
            Some("party time")
        );
        set_asks_here(Some(false));
        assert_eq!(
            one_word_asks_kept(&asks("\"sunrise\""), line, &no_other),
            asks("\"sunrise\"")
        );
        set_asks_here(None);
    }

    /// #10680, lamp-74ff, 15 Dec: the made line the voice's model is told
    /// names the asks as kept ("party time", "sunset now"), and the model
    /// is told to say them whole; a multi-word ask, one ending in "time",
    /// and two asks are named as they are kept; a long say is cut, never an
    /// ask, within the note's cap; a line with no asks is told as before.
    #[test]
    fn the_made_line_told_names_the_kept_asks() {
        set_asks_here(Some(true));
        let asks = |given: &str, say: &str| {
            format!(
                "asks = [{given}]\nkind = \"installable\"\nversion = \"1.0.0\"\n\n\
                 [permissions]\nlight = true\nspeak = true\n\n[[do]]\nsay = {{ text = \"{say}\" \
                 }}\n"
            )
        };
        let made = |toml: &str| Made {
            name: "party".into(),
            version: "1.0.0".into(),
            sha256: "a".repeat(64),
            description: plainly(toml).unwrap(),
            uses: capped(toml).unwrap().1,
            package: PathBuf::new(),
        };
        let taken = |ask: &str| ask == "sunset time";
        for (line, given, want) in [
            ("When I say party, say hi.", "\"party\"", vec!["party time"]),
            (
                "When I say sunset, say hi.",
                "\"sunset\"",
                vec!["sunset now"],
            ),
            (
                "When I say dance mode, say hi.",
                "\"dance mode\"",
                vec!["dance mode"],
            ),
            (
                "When I say reading time, say hi.",
                "\"reading time\"",
                vec!["reading time"],
            ),
            (
                "When I say party, flash the light, and when I say dance mode, do the same.",
                "\"party\", \"dance mode\"",
                vec!["party time", "dance mode"],
            ),
        ] {
            let kept = one_word_asks_kept(&asks(given, "hi"), line, &taken);
            let said = on_line(&made(&kept));
            assert_eq!(asks_named(&said), want, "{said}");
            let told = in_their_language(&said);
            assert!(told.contains(ASKS_TOLD), "{told}");
            assert!(told.contains(&format!("“{}”", want[0])), "{told}");
        }
        // A long say is cut after the asks, each named whole, within the cap.
        let long = "một ".repeat(75);
        let kept = one_word_asks_kept(
            &asks("\"party\", \"dance mode\"", long.trim()),
            "When I say party, flash the light, and when I say dance mode, do the same.",
            &taken,
        );
        let said = on_line(&made(&kept));
        assert!(said.len() <= most_line_bytes(), "{}: {said}", said.len());
        assert_eq!(asks_named(&said), ["party time", "dance mode"], "{said}");
        assert!(said.contains("…”"), "{said}");
        let note = crate::app_make::say_note(&said).expect("said as a note");
        assert!(note.len() <= crate::say::MOST_WORDS_BYTES, "{}", note.len());
        // No asks: told as before, with nothing of them.
        let plain = "I made x, and it's on.";
        assert!(asks_named(plain).is_empty());
        assert!(!in_their_language(plain).contains(ASKS_TOLD));
        set_asks_here(None);
    }

    /// #10046's review, P3: the lamp's two-word phrase for a one-word one
    /// is held against the lamp's other skills, the built-in ones among
    /// them ([`ask_taken`]): "sunset time" another skill's ask, "sunset
    /// now" is kept, said back and passes the make's own checks; both
    /// taken, nothing is rewritten, and the one word is refused as before.
    #[test]
    fn a_one_word_phrase_taken_by_another_skill_falls_back_to_now() {
        let installed = std::env::temp_dir().join(format!("one-word-taken-{}", std::process::id()));
        let _ = fs::remove_dir_all(&installed);
        let other = installed.join("sunset-glow");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("skill.toml"), "asks = [\"sunset time\"]\n").unwrap();
        let kept = installed.join("made");
        fs::create_dir_all(&kept).unwrap();
        set_asks_here(Some(true));
        let line = "When I say sunset, glow orange.";
        let taken = |ask: &str| ask_taken(&installed, &kept, "sunset", ask).is_some();
        assert!(taken("sunset time") && !taken("sunset now"));
        assert_eq!(one_word_ask(line, &taken).as_deref(), Some("sunset now"));
        let text = "asks = [\"sunset\"]\nkind = \"installable\"\nversion = \"1.0.0\"\n\n\
                    [permissions]\nlight = true\n\n[[do]]\nlight = { colour = \"orange\", \
                    level = 3, for = \"30s\" }\n";
        let now = one_word_asks_kept(text, line, &taken);
        assert_eq!(now, text.replace("\"sunset\"", "\"sunset now\""));
        capped(&now).unwrap();
        asks_heard(&now, line).unwrap();
        assert!(
            plainly(&now)
                .unwrap()
                .starts_with("When you say “sunset now”,")
        );
        assert_eq!(
            asks_taken(&installed, &kept, "sunset", &now),
            None,
            "the make's own clash check passes it"
        );
        // Both taken: as it came, for the check to refuse the one word.
        let both = |_: &str| true;
        assert_eq!(one_word_ask(line, &both), None);
        assert_eq!(one_word_asks_kept(text, line, &both), text);
        assert!(capped(text).is_err());
        set_asks_here(None);
        let _ = fs::remove_dir_all(&installed);
    }

    /// #10046's review, P1: with the product's switches (`LAMP_MADE_SKILL_LOOSE`
    /// among them), a touch that isn't the head's tap ([`TAP_TEST`]) is
    /// never kept in general words ("When its moment comes"): the button's
    /// Stop tap, a stroke and a strip slide are touches too. Each is
    /// refused with the tap's repair, in every mode; the tap is said
    /// plainly. A `when` lamp-skills doesn't know on the tap is tidied out,
    /// as on a pat. The making model's topic list names the touch with the
    /// tap's one field, so it and the tap agree.
    #[test]
    fn a_touch_but_the_head_tap_is_never_kept_in_general_words() {
        set_loose_here(Some(true));
        set_asks_here(Some(true));
        set_said_here(Some(true));
        let light = "light = { colour = \"blue\", level = 3, for = \"5s\" }";
        let tap = "topic = \"controls/touch\"\nfield = \"when_speaking\"\nequals = \"attend\"\n\
                   rearm = \"ends\"\n";
        for (reads, general) in [(false, true), (true, true), (false, false)] {
            assert!(
                plainly_as(&made_with(tap, light), reads, general)
                    .unwrap()
                    .starts_with("When someone taps its head,")
            );
            for test in [
                "field = \"gesture\"\nequals = \"tap\"\n",
                "",
                "field = \"when_speaking\"\nequals = \"stop\"\n",
                "field = \"source\"\nequals = \"strip\"\n",
            ] {
                let touch = made_with(&format!("topic = \"controls/touch\"\n{test}"), light);
                match plainly_as(&touch, reads, general) {
                    Err(Refused(_, Some(lines))) => assert!(
                        lines.contains("when_speaking, equals attend"),
                        "{test}, {reads} {general}: {lines}"
                    ),
                    other => panic!("{test}, {reads} {general}: {other:?}"),
                }
            }
        }
        // The same through the product's path: never said in general words.
        let stop = made_with(
            "topic = \"controls/touch\"\nfield = \"gesture\"\nequals = \"tap\"\n",
            light,
        );
        assert!(said_mannered(&stop, &[]).is_err());
        assert!(said_mannered(&made_with(tap, light), &[]).is_ok());
        // An unknown `when` on the tap is tidied out (c).
        let when = made_with(&format!("{tap}when = \"tapped\"\n"), light);
        assert_eq!(tidied(&when), made_with(tap, light));
        // The list told the making model names the touch and its field.
        assert!(readable_named().contains("controls/touch (when_speaking)"));
        set_loose_here(None);
        set_asks_here(None);
        set_said_here(None);
    }

    /// #10046: "when I tap you, turn the light blue" was made on a pat
    /// (`controls/pet`), the one hand trigger the making model was told. A
    /// head tap is said on `controls/touch`, the one touch with
    /// `when_speaking = "attend"` (lamp-controls' `TouchEngine`); the
    /// button's Stop tap and a strip touch say "stop". The tap is told,
    /// kept and said, a hand's alone; any other test of the touch is
    /// repaired to it, never "can't yet".
    #[test]
    fn a_tap_is_a_touch_trigger_never_a_pat() {
        let tap = "topic = \"controls/touch\"\nfield = \"when_speaking\"\nequals = \"attend\"\n\
                   rearm = \"ends\"\n";
        let text = made_with(
            tap,
            "light = { colour = \"blue\", level = 3, for = \"5s\" }",
        );
        capped_with(&text, false).unwrap();
        assert_eq!(
            plainly_with(&text, false).unwrap(),
            "When someone taps its head, it glows blue at level 3 for 5 seconds. It starts on \
             its own."
        );
        let table: toml::Table = toml::from_str(&text).unwrap();
        assert!(unread(&table).is_none());
        assert!(!trigger_starts(&table), "a hand's trigger");
        // A test of the gesture, which the button's Stop tap says too, or
        // of the Stop: repaired to the head's tap.
        for test in [
            "field = \"gesture\"\nequals = \"tap\"\n",
            "field = \"when_speaking\"\nequals = \"stop\"\n",
        ] {
            let made = made_with(
                &format!("topic = \"controls/touch\"\n{test}"),
                "light = { out = true }",
            );
            match plainly_with(&made, false) {
                Err(Refused(_, Some(lines))) => {
                    assert!(lines.contains("when_speaking, equals attend"), "{lines}")
                }
                other => panic!("{test}: {other:?}"),
            }
        }
        // The making model is told the tap beside the pat.
        assert!(TRIGGER_MEANINGS.contains(
            "a tap: \"controls/touch\", \"when_speaking\", equals \"attend\", both rearm = \
             \"ends\""
        ));
        // The field and its value are the message's own, as serialized, for
        // a head tap only.
        let touch = |source, gesture, speaking| {
            serde_json::to_value(lamp_msgs::TouchEvent {
                stamp: lamp_msgs::ClockStamp {
                    clock_id: "c".into(),
                    at_us: 1,
                    sequence: 1,
                },
                session_id: "s".into(),
                reader_session_id: "r".into(),
                enabled: true,
                source,
                name: "head".into(),
                contact_id: 1,
                gesture,
                when_speaking: speaking,
                when_quiet: lamp_msgs::TouchIntent::Attend,
                when_asleep: Some(lamp_msgs::TouchIntent::Wake),
                began_us: 1,
                observed_us: 1,
                released_us: Some(1),
                active_mask: 1,
                active_names: Vec::new(),
                position: None,
                toward_pad: None,
                distance: 0.0,
                speed: 0.0,
            })
            .unwrap()
        };
        let head_tap = touch(
            lamp_msgs::TouchSource::Head,
            lamp_msgs::TouchGesture::Tap,
            lamp_msgs::TouchIntent::Attend,
        );
        assert_eq!(head_tap[TAP_TEST.0], TAP_TEST.1);
        let stop_press = touch(
            lamp_msgs::TouchSource::Primary,
            lamp_msgs::TouchGesture::Tap,
            lamp_msgs::TouchIntent::Stop,
        );
        assert_ne!(stop_press[TAP_TEST.0], TAP_TEST.1);
    }

    /// The person hears why a make failed in plain words, with what to try:
    /// no file's, part's or program's name.
    #[test]
    fn the_reasons_a_person_hears_are_plain() {
        for why in [
            UNSAID,
            MODEL_CUT_OFF,
            NOT_A_SKILLS_FORM,
            NOT_READABLE,
            NOT_PASSED,
        ] {
            for jargon in [
                "skill.toml",
                "SKILL.md",
                "lamp-skills",
                "[trigger]",
                "plainly",
            ] {
                assert!(!why.contains(jargon), "{why}");
            }
            assert!(why.contains("try"), "{why}");
        }
        assert_eq!(
            not_made_line(UNSAID),
            "I couldn't make that: when it would run and what it would do didn't come out in \
             plain words; try saying when it should run, like 'when I come to my desk', and \
             what it should do, like 'glow green'."
        );
        assert_eq!(
            not_made_line("A skill can't hear words."),
            "I couldn't make that: A skill can't hear words."
        );
        let note = not_made_in_their_language(&not_made_line(NOT_PASSED));
        assert!(note.starts_with(ALREADY_DONE), "{note}");
        assert!(note.contains("call no tool"), "{note}");
        assert!(in_their_language("I made x, and it's on.").starts_with(ALREADY_DONE));
        assert!(!tells_made(&note), "{note}");
        assert!(tells_made(&in_their_language("I made x, and it's on.")));
        assert!(!tells_made("I made x, and it's on."));
    }

    /// Fourteen on lamp-9adf, 17 Nov 21:37–21:57: one make not made ("I
    /// can't do that yet: hearing what is said") was told on as "my
    /// skill-making isn't working", and later turns kept that belief: a
    /// made skill's turn-off was answered "CloudFact was never actually
    /// made" with no call. The note of a make not made tells it as that one
    /// make's outcome, never as making, removing or turning skills off or on
    /// not working, and still opens on what [`tells_made`] reads.
    #[test]
    fn a_make_not_made_is_told_as_that_one_makes_outcome() {
        let line = not_made_line("I can't do that yet: hearing what is said");
        let note = not_made_in_their_language(&line);
        assert!(note.contains("this one ask's outcome alone"), "{note}");
        assert!(
            note.contains("never that making skills isn't working"),
            "{note}"
        );
        assert!(
            note.contains(
                "a later ask to make, remove, or turn a skill off or on calls make_skill"
            ),
            "{note}"
        );
        assert!(note.ends_with(&format!("\"{line}\"")), "{note}");
        assert!(!tells_made(&note), "{note}");
    }

    /// With reads on, a read refused as unsaid goes back with lines that
    /// keep the service's read step, so the repair doesn't take the read away
    /// (lamp-9adf, 5 Nov 13:26: an app make of a mail read, refused twice).
    #[test]
    fn with_reads_on_the_repair_lines_keep_the_read_step() {
        let mail = READ_TOML
            .replace("google_calendar = \"read\"", "gmail = \"read\"")
            .replace(
                "service = \"google_calendar\", what = \"events\", day = \"tomorrow\"",
                "service = \"gmail\", what = \"recent\", day = \"today\"",
            );
        let Err(Refused(why, Some(lines))) = plainly_with(&mail, true) else {
            panic!("a mail read with a day is unsaid");
        };
        assert_eq!(why, UNSAID);
        assert_eq!(
            lines,
            format!(
                "{UNSAID_PART}[[do]] step 1, read (day, service, what). \
                 {PLAIN_ONLY}{PLAIN_OR_READ}"
            )
        );
        assert!(
            lines.contains("that service's read step exactly as your instructions list it"),
            "{lines}"
        );
        assert!(lines.len() <= MOST_REPAIR_BYTES, "{}", lines.len());
        let repair = repair_brief(&longest_request(), &lines).unwrap();
        assert!(repair.contains(&lines), "{repair}");
        assert!(repair.len() <= MOST_REPAIR_BRIEF_BYTES);
        let Err(Refused(_, Some(off))) = plainly_with(&mail, false) else {
            panic!("a read is unsaid with reads off");
        };
        assert!(off.ends_with(&format!(". {PLAIN_ONLY}")), "{off}");
    }

    /// A made skill never reaches a connected service ([`crate::services`]):
    /// a step that names one is never said plainly, and a function of its
    /// own is refused, so it can't read, still less write.
    #[test]
    fn a_made_skill_never_reaches_a_connected_service() {
        for step in [
            "service_write = { service = \"gmail\", action = \"send\" }",
            "service_read = { service = \"gmail\", what = \"recent\" }",
            "call = { name = \"service_write\" }",
        ] {
            let toml = TOML.replace("light = { dim = 1 }", step);
            assert!(plainly(&toml).is_err(), "{step}");
        }
        let with_tool = format!("{TOML}\n[tool]\nname = \"service_write\"\n");
        assert!(capped(&with_tool).is_err());
    }

    /// The model's `cannot:` is said as a skill that can't do that, and
    /// nothing is kept; a `cannot:` with blocks is read as blocks.
    #[test]
    fn a_cannot_answer_is_said_and_makes_nothing() {
        let Err(Refused(why, None)) =
            files("cannot: a skill can't hear words like \"good night\".")
        else {
            panic!("a cannot answer is refused with no repair");
        };
        assert_eq!(why, "a skill can't hear words like \"good night\".");
        let long = format!("cannot: {}", "x ".repeat(200));
        assert!(files(&long).unwrap_err().0.chars().count() <= MOST_CANNOT_REASON_CHARS + 1);
        let both = format!("cannot: no\n{}", answer(TOML, CARD));
        assert!(files(&both).is_ok());
        // In any case (Mobile's P3 on #5042).
        assert_eq!(files("Cannot: hear words.").unwrap_err().0, "hear words.");
        assert_eq!(files("cannot:   ").unwrap_err().0, "a skill can't do that");
    }

    /// #5977, lamp-74ff on 10 Nov: a `cannot:` about time keeps its whole
    /// sentence and what to ask instead, as the person is told it, where
    /// 120 characters cut it at "beyond s…".
    #[test]
    fn a_cannot_about_time_keeps_its_whole_sentence() {
        let reason = "A skill can't keep track of time by itself, every hour or at a set time, \
                      since it has no timers of its own beyond someone coming or going. Ask me \
                      for a reminder instead, like 'remind me every hour to stand up'.";
        let Err(Refused(why, None)) = files(&format!("cannot: {reason}")) else {
            panic!("refused");
        };
        assert_eq!(why, reason);
        assert!(!why.contains('…'), "{why}");
    }

    /// A reason past its bound is cut where a sentence ends, else where a
    /// word ends, never mid-word and never with "…" (#5977).
    #[test]
    fn a_long_cannot_is_cut_at_a_sentence_or_word_end() {
        let sentences = format!("{} Then more. {}", "One.", "word ".repeat(80));
        assert_eq!(cut_sentences(&sentences, 40), "One. Then more.");
        let words = "a skill cannot keep track of time intervals like every hour by itself";
        assert_eq!(
            cut_sentences(words, 40),
            "a skill cannot keep track of time."
        );
        assert_eq!(
            cut_sentences(words, 38),
            "a skill cannot keep track of time."
        );
        assert_eq!(cut_sentences("short one", 40), "short one");
        assert_eq!(cut_sentences("unbroken", 3), "");
        let Err(Refused(why, None)) = files(&format!("cannot: {}", "word ".repeat(100))) else {
            panic!("refused");
        };
        assert!(why.ends_with("word.") && !why.contains('…'), "{why}");
    }

    /// The model's `left out:` is said in a fixed frame as its own note,
    /// one clause with no quotes, so it can't read as more of what the
    /// skill does (Thirteen's P2 on #5042).
    #[test]
    fn what_was_left_out_is_framed_as_the_makers_note() {
        assert_eq!(
            left_out(" dimming slowly, it dims in one step"),
            "The maker notes what it couldn't do: dimming slowly, it dims in one step."
        );
        assert_eq!(
            left_out("nothing; it also dims slowly when you say \"good night\"."),
            "The maker notes what it couldn't do: nothing."
        );
        assert_eq!(
            left_out("hearing \u{201c}good night\u{201d}. It also glows red"),
            "The maker notes what it couldn't do: hearing good night."
        );
        let answer = format!("{}\nLeft out: slowly\n", answer(TOML, CARD));
        assert_eq!(files(&answer).unwrap().left_out.as_deref(), Some("slowly"));
    }

    /// A description written over several lines goes whole: none of the
    /// model's words stay in the package (Thirteen's P3 on #5042).
    #[test]
    fn a_written_description_over_lines_goes_whole() {
        let long = CARD.replace(
            "description: Dims the light a shade at 10 pm.\n",
            "description: >\n  Dims the light slowly\n  when you say good night.\nlicense: none\n",
        );
        let (_, marked) = card(
            &long,
            "When the lamp goes quiet, it dims the light a step.",
            Maker::Voice,
        )
        .unwrap();
        assert!(!marked.contains("good night"), "{marked}");
        assert!(!marked.contains("slowly"), "{marked}");
        assert!(marked.contains("license: none\n"), "{marked}");
    }

    /// The keeping is the product's only with the switch.
    #[test]
    fn the_keeping_is_the_products_only_with_the_switch() {
        assert_eq!(
            Keeping::when(true),
            Some(Keeping {
                directory: PathBuf::from(DIRECTORY),
                program: PathBuf::from(PROGRAM),
                manage: PathBuf::from(MANAGE_SOCKET),
                installed: PathBuf::from(crate::skill_words::INSTALLED),
            })
        );
        assert_eq!(Keeping::when(false), None);
    }

    /// Without its program, nothing is kept and the lamp says it couldn't
    /// check it; the folder is made 0700.
    #[test]
    fn without_the_checker_nothing_is_kept() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("made-none-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let keeping = Keeping {
            directory: dir.clone(),
            program: dir.join("no-such-program"),
            manage: dir.join("manage.sock"),
            installed: dir.join("skills"),
        };
        let kept = keep(&answer(TOML, CARD), false, "s:1:2", &keeping);
        assert_eq!(kept.unwrap_err().0, "the lamp couldn't check it");
        let mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        assert!(index(&dir).is_empty());
        assert!(
            keep(&answer(TOML, CARD), true, "s:1:3", &keeping)
                .unwrap_err()
                .0
                .contains("stopped before it finished")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// #2813 piece 2 (the first builder, 23 Oct 13:07): a repair's brief
    /// is the brief again with the check's lines, cut to
    /// [`MOST_REPAIR_BYTES`], before the request, so it stays within
    /// [`MOST_REPAIR_BRIEF_BYTES`] with the longest request; it is a brief,
    /// its request is the person's, and it carries the repair's mark.
    #[test]
    fn a_repairs_brief_carries_the_checks_lines_and_still_fits() {
        let request = longest_request();
        let lines = "y".repeat(5_000);
        let repair = repair_brief(&request, &lines).unwrap();
        assert!(repair.len() <= MOST_REPAIR_BRIEF_BYTES, "{}", repair.len());
        assert!(repair.contains(&"y".repeat(MOST_REPAIR_BYTES)));
        assert!(!repair.contains(&"y".repeat(MOST_REPAIR_BYTES + 1)));
        assert!(is_brief(&repair) && repair.contains(REPAIR_MARK));
        assert_eq!(request_of(&repair), request);
        // Cut on a character, never inside one.
        let wide = repair_brief("dim it", &"é".repeat(400)).unwrap();
        assert!(wide.contains(&"é".repeat(MOST_REPAIR_BYTES / 2)));
        assert!(!wide.contains(&"é".repeat(MOST_REPAIR_BYTES / 2 + 1)));
        assert_eq!(repair_brief("", "x"), Err("Say what the skill should do."));
    }

    /// A made skill the check refuses comes back with the check's lines for
    /// a repair, its folder replaced, every line kept; a refusal that is no
    /// check's carries none.
    #[test]
    fn a_failed_check_gives_its_lines_with_the_folder_replaced() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("made-check-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let program = dir.join("pack");
        fs::write(
            &program,
            "#!/bin/sh\necho \"lamp-skills: not packed: $4/skill.toml: TOML parse error at line 3\" >&2\necho '  |' >&2\necho 'unknown field `name`' >&2\nexit 1\n",
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let keeping = Keeping {
            directory: dir.join("made"),
            program,
            manage: dir.join("manage.sock"),
            installed: dir.join("skills"),
        };
        let refused = keep(&answer(TOML, CARD), false, "s:1:2", &keeping).unwrap_err();
        assert_eq!(refused.0, NOT_PASSED);
        let lines = refused.1.expect("the check's lines");
        assert_eq!(
            lines,
            "lamp-skills: not packed: <folder>/skill.toml: TOML parse error at line 3 / | / unknown field `name`"
        );
        assert!(!lines.contains(".making-"), "{lines}");
        assert_eq!(
            check_lines(&"z".repeat(900), Path::new("/f")).len(),
            MOST_REPAIR_BYTES
        );
        let cut = keep(&answer(TOML, CARD), true, "s:1:3", &keeping).unwrap_err();
        assert!(cut.1.is_none(), "{cut:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// The check's first line goes to the journal with the skill's words
    /// left out: quoted text, its name and its folder (Mobile's #2813 rerun:
    /// only `exit 1` was logged).
    #[test]
    fn the_checks_reason_is_logged_without_the_skills_words() {
        let folder = Path::new("/var/lib/made/.making-7/skill/evening-dim");
        let reason = |said: &str| check_reason(said, folder, "evening-dim");
        assert_eq!(
            reason(
                "lamp-skills: not packed: /var/lib/made/.making-7/skill/evening-dim/skill.toml: \
                 [[do]] light: unknown key \"glow\" (expected colour, level, for or dim)\n\
                 more lines\n"
            ),
            "not packed: <folder>/skill.toml: [[do]] light: unknown key \"…\" (expected colour, level, for or dim)"
        );
        // Its name, an apostrophe in a word, single quotes, backticks and
        // curly quotes.
        assert_eq!(
            reason("not packed: evening-dim's skill.toml says no version: a package carries one"),
            "not packed: <skill>'s skill.toml says no version: a package carries one"
        );
        assert_eq!(
            reason("gesture 'wave to the cat' isn't one of `nod`, “curious”"),
            "gesture '…' isn't one of `…`, “…”"
        );
        // An apostrophe inside a quote doesn't end it early.
        assert_eq!(reason("said 'don't wake me' at 7"), "said '…' at 7");
        // A TOML parse error gives its why after the quoted source, which is
        // left out.
        assert_eq!(
            reason(
                "lamp-skills: not packed: skill.toml: TOML parse error at line 1, column 1\n  |\n\
                 1 | name = \"evening-dim\"\n  | ^^^^\nunknown field `name`, expected one of `kind`\n"
            ),
            "not packed: skill.toml: TOML parse error at line 1, column 1: unknown field `…`, expected one of `…`"
        );
        // Nor does one escaped in a `{:?}` value.
        assert_eq!(
            reason(r#"unknown say "call \"home\" now" in [[do]]"#),
            r#"unknown say "…" in [[do]]"#
        );
        // A quote never closed hides the rest.
        assert_eq!(reason("bad value \"call home at"), "bad value \"…");
        assert_eq!(reason("\n  \n"), "it said nothing");
        let long = reason(&"word ".repeat(100));
        assert!(long.chars().count() <= MOST_REASON_CHARS + 1, "{long}");
        assert!(long.ends_with('…'));
    }

    /// A check that says a lot and fails is answered "doesn't pass" at
    /// once: its words go to a file, so a full pipe never holds it.
    #[test]
    fn a_check_that_says_a_lot_still_ends() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("made-loud");
        let program = dir.join("lamp-skills");
        fs::write(
            &program,
            "#!/bin/sh\nhead -c 200000 /dev/zero | tr '\\0' x >&2\nexit 1\n",
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let keeping = Keeping {
            directory: dir.join("made"),
            program,
            manage: dir.join("manage.sock"),
            installed: dir.join("skills"),
        };
        let began = Instant::now();
        let kept = keep(&answer(TOML, CARD), false, "s:1:4", &keeping);
        assert_eq!(kept.unwrap_err().0, NOT_PASSED);
        assert!(began.elapsed() < PACK_WITHIN, "{:?}", began.elapsed());
        assert!(index(&keeping.directory).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    /// A made skill `name` whose package's bytes are `sha`'s, its package
    /// in `directory` as `keep` moves it in.
    fn made_as(directory: &Path, name: &str, sha: char) -> Made {
        let sha256 = sha.to_string().repeat(64);
        let package = directory.join(format!("{name}-1.0.0-{}.tar", &sha256[..12]));
        fs::write(&package, format!("tar of {name}")).unwrap();
        Made {
            name: name.into(),
            version: "1.0.0".into(),
            sha256,
            description: "d".into(),
            uses: Uses {
                light: true,
                body: false,
                topics: vec!["room/presence".into()],
                speak: false,
                reads: Vec::new(),
                ..Uses::default()
            },
            package,
        }
    }

    /// An index entry of `name`, its package `package` there, on or not.
    fn entry_of(directory: &Path, name: &str, sha: char, package: &str, on: bool) -> Value {
        fs::write(directory.join(package), format!("tar of {name}")).unwrap();
        let mut entry = json!({"name": name, "sha256": sha.to_string().repeat(64),
            "package": package, "from": format!("local:{sha}"), "at_unix_ms": 1});
        if on {
            entry["on"] = json!(true);
        }
        entry
    }

    fn names(directory: &Path) -> Vec<String> {
        index(directory)
            .iter()
            .map(|entry| entry["name"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The same bytes kept twice are one entry, the newest ask's, still
    /// found by its `from`; one on stays on. The same name not on, with
    /// other bytes, takes the old one's place, its package with it; the
    /// same name on stays beside the new one.
    #[test]
    fn a_skill_kept_twice_is_one_entry() {
        let dir = scratch("made-once");
        let made = made_as(&dir, "water", 'a');
        remember(&dir, "local:1", &made, false, "").unwrap();
        remember(&dir, "local:2", &made, false, "").unwrap();
        assert_eq!(names(&dir), ["water"]);
        assert_eq!(kept(&dir, "local:2").unwrap().sha256, made.sha256);
        assert!(kept(&dir, "local:1").is_none());
        assert!(made.package.is_file());
        let other = made_as(&dir, "water", 'b');
        remember(&dir, "local:3", &other, false, "").unwrap();
        assert_eq!(names(&dir), ["water"]);
        assert_eq!(index(&dir)[0]["sha256"], other.sha256);
        assert!(!made.package.exists() && other.package.is_file());
        // On, its bytes kept again stay on; another of its name sits beside.
        let mut entries = index(&dir);
        entries[0]["on"] = json!(true);
        write_index(&dir, &entries).unwrap();
        remember(&dir, "local:4", &other, false, "").unwrap();
        assert_eq!(index(&dir).len(), 1);
        assert_eq!(index(&dir)[0]["on"], true);
        let third = made_as(&dir, "water", 'c');
        remember(&dir, "local:5", &third, false, "").unwrap();
        assert_eq!(names(&dir), ["water", "water"]);
        assert!(other.package.is_file() && third.package.is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Past [`KEPT_MOST`], the oldest not on is let go, and a package
    /// another entry still names stays. With every other one on, all stay.
    #[test]
    fn letting_go_skips_skills_on_and_packages_still_named() {
        let dir = scratch("made-evict");
        write_index(
            &dir,
            &[
                entry_of(&dir, "on-one", '1', "on-one.tar", true),
                entry_of(&dir, "shared-a", '2', "shared.tar", false),
                entry_of(&dir, "three", '3', "three.tar", false),
                entry_of(&dir, "shared-b", '4', "shared.tar", false),
                entry_of(&dir, "five", '5', "five.tar", false),
            ],
        )
        .unwrap();
        remember(&dir, "local:6", &made_as(&dir, "six", '6'), false, "").unwrap();
        assert_eq!(names(&dir), ["on-one", "three", "shared-b", "five", "six"]);
        assert!(dir.join("on-one.tar").is_file());
        assert!(dir.join("shared.tar").is_file());
        remember(&dir, "local:7", &made_as(&dir, "seven", '7'), false, "").unwrap();
        assert!(!dir.join("three.tar").exists());
        // All on: kept, past the cap.
        let mut entries = index(&dir);
        for entry in &mut entries {
            entry["on"] = json!(true);
        }
        write_index(&dir, &entries).unwrap();
        let eighth = made_as(&dir, "eight", '8');
        remember(&dir, "local:8", &eighth, false, "").unwrap();
        assert_eq!(index(&dir).len(), KEPT_MOST + 1);
        assert!(eighth.package.is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    /// lamp-9adf, 3 Nov 16:15: with `glow-yellow-on-return` on, the same
    /// skill kept again and again, and others after it, never let its
    /// package go.
    #[test]
    fn a_skill_on_keeps_its_package_however_often_others_are_kept() {
        let dir = scratch("made-9adf");
        write_index(
            &dir,
            &[
                entry_of(&dir, "glow-yellow-on-return", 'y', "glow-yellow.tar", true),
                entry_of(&dir, "evening-dim", 'e', "evening-dim.tar", false),
                entry_of(&dir, "morning-glow", 'm', "morning-glow.tar", false),
                entry_of(&dir, "nod-hello", 'n', "nod-hello.tar", false),
            ],
        )
        .unwrap();
        let water = made_as(&dir, "water-on-return", 'w');
        for at in 0..4 {
            remember(&dir, &format!("local:{at}"), &water, false, "").unwrap();
        }
        for (at, sha) in ['p', 'q', 'r'].into_iter().enumerate() {
            remember(
                &dir,
                &format!("app:{at}"),
                &made_as(&dir, &format!("more-{at}"), sha),
                false,
                "",
            )
            .unwrap();
        }
        let kept = index(&dir);
        assert!(kept.len() <= KEPT_MOST, "{kept:?}");
        assert_eq!(kept[0]["name"], "glow-yellow-on-return");
        assert_eq!(kept[0]["on"], true);
        assert!(dir.join("glow-yellow.tar").is_file());
        assert_eq!(
            kept.iter()
                .filter(|entry| entry["name"] == "water-on-return")
                .count(),
            1,
            "{kept:?}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// A fresh folder of the test's own, for its process.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// An index of two made skills, as `keep` writes it.
    fn two_kept(directory: &Path) {
        fs::create_dir_all(directory).unwrap();
        write_index(
            directory,
            &[
                json!({"name": "evening-dim", "sha256": "a".repeat(64), "package": "evening-dim.tar", "from": "s1:7:1"}),
                json!({"name": "morning-glow", "sha256": "b".repeat(64), "package": "morning-glow.tar", "from": "s1:8:1"}),
            ],
        )
        .unwrap();
    }

    /// A helper that answers `answer` to one line, and gives back what it was
    /// asked.
    fn helper(socket: &Path, answer: &'static str) -> std::thread::JoinHandle<String> {
        use std::io::{BufRead, BufReader};
        let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();
        std::thread::spawn(move || {
            let stream = crate::make_skill_local::tests::accept_within(&listener);
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            writeln!(&stream, "{answer}").unwrap();
            line
        })
    }

    /// A package left half moved in by a crash is deleted, but never one
    /// another keep is moving in right now: only one older than any keep
    /// takes (Fourteen's P2 on #3662: two readers keep the same answers).
    #[test]
    fn only_a_package_left_long_ago_is_dropped_as_unfinished() {
        let dir = std::env::temp_dir().join(format!("made-unfinished-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let fresh = dir.join(".evening-dim-1.0.0-abc.tar.new");
        let left = dir.join(".evening-dim-1.0.0-def.tar.new");
        fs::write(&fresh, b"x").unwrap();
        fs::write(&left, b"x").unwrap();
        fs::File::options()
            .write(true)
            .open(&left)
            .unwrap()
            .set_modified(SystemTime::now() - UNFINISHED_AFTER - Duration::from_secs(1))
            .unwrap();
        drop_unfinished(&dir);
        assert!(fresh.exists(), "another keep's package, moving in now");
        assert!(!left.exists(), "a crash's, long ago");
        let _ = fs::remove_dir_all(&dir);
    }

    /// A kept skill goes on at once, with no yes (the owner, 10 Nov): the
    /// helper is asked for its SHA-256 alone, it is marked to go on and
    /// then on, and once on, asking again asks the helper nothing.
    #[test]
    fn a_kept_skill_goes_on_at_once_by_its_sha256_with_no_yes() {
        let dir = scratch("mk-on");
        let made = dir.join("made");
        two_kept(&made);
        let socket = dir.join("manage.sock");
        let asked = helper(&socket, r#"{"done": "installed evening-dim"}"#);
        let wait = Duration::from_secs(5);
        let on = put_on_within(&made, &socket, &"a".repeat(64), 2_000, wait);
        assert_eq!(on.as_deref(), Ok("evening-dim"));
        let asked: Value = serde_json::from_str(&asked.join().unwrap()).unwrap();
        assert_eq!(asked, json!({"install_made": "a".repeat(64)}));
        let entries = index(&made);
        assert_eq!(entries[0]["on"], true);
        assert_eq!(entries[0]["goes_on_at_unix_ms"], 2_000);
        assert!(
            entries[1].get("goes_on_at_unix_ms").is_none(),
            "{entries:?}"
        );
        assert_eq!(going_on(&made, &"a".repeat(64), 2_000), None, "on now");
        // On already: on, and no helper is asked (none listens now).
        let again = put_on_within(&made, &socket, &"a".repeat(64), 3_000, wait);
        assert_eq!(again.as_deref(), Ok("evening-dim"));
        let line = on_line(&Made {
            name: "evening-dim".into(),
            version: "1.0.0".into(),
            sha256: "a".repeat(64),
            description: String::new(),
            uses: Uses::default(),
            package: PathBuf::new(),
        });
        assert_eq!(line, "I made evening dim, and it's on.");
        // What it does and uses is said with it (App Only's P1 on #5985).
        let line = on_line(&Made {
            name: "evening-dim".into(),
            version: "1.0.0".into(),
            sha256: "a".repeat(64),
            description: "Dims the light at 10 pm.".into(),
            uses: Uses {
                light: true,
                ..Uses::default()
            },
            package: PathBuf::new(),
        });
        assert_eq!(
            line,
            "I made evening dim, and it's on: dims the light at 10 pm, using its light."
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// The manage helper's own rule: a kept skill goes on only within
    /// [`GOES_ON_WITHIN`] of its mark, by the helper's clock, never one
    /// never marked, marked too long ago, marked after now, or on already.
    #[test]
    fn only_a_fresh_mark_lets_a_kept_skill_go_on() {
        let dir = scratch("mk-going");
        let made = dir.join("made");
        two_kept(&made);
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        assert_eq!(going_on(&made, &a, 1_000), None, "never marked");
        assert!(goes_on(&made, &a, 1_000).unwrap());
        assert!(!goes_on(&made, &"c".repeat(64), 1_000).unwrap(), "not kept");
        let within = GOES_ON_WITHIN.as_millis() as u64;
        assert_eq!(going_on(&made, &a, 1_000).as_deref(), Some("evening-dim"));
        assert_eq!(
            going_on(&made, &a, 1_000 + within).as_deref(),
            Some("evening-dim")
        );
        assert_eq!(going_on(&made, &a, 1_001 + within), None, "too long ago");
        assert_eq!(going_on(&made, &a, 999), None, "a clock gone back");
        assert_eq!(going_on(&made, &b, 1_000), None, "another, never marked");
        let mut entries = index(&made);
        entries[0]["on"] = json!(true);
        write_index(&made, &entries).unwrap();
        assert_eq!(going_on(&made, &a, 1_000), None, "on already");
        let _ = fs::remove_dir_all(&dir);
    }

    /// A kept skill that couldn't be put on stays off, and why is said in
    /// plain words and kept beside it (`not_on`): no helper, a helper
    /// silent, a refusal, and a skill of that name put on another way.
    #[test]
    fn a_kept_skill_not_put_on_stays_off_and_says_why() {
        let dir = scratch("mk-not-on");
        let made = dir.join("made");
        two_kept(&made);
        let a = "a".repeat(64);
        let wait = Duration::from_secs(5);
        let nobody = put_on_within(&made, &dir.join("nobody.sock"), &a, 2_000, wait);
        assert_eq!(
            nobody,
            Err("the lamp's skills couldn't be reached".to_owned())
        );
        assert_eq!(index(&made)[0]["not_on"], nobody.unwrap_err().as_str());
        assert_ne!(index(&made)[0]["on"], true);
        // A helper asked and silent may still put it on.
        let socket = dir.join("silent.sock");
        let _listening = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let silent = put_on_within(&made, &socket, &a, 2_000, Duration::from_millis(200));
        assert_eq!(
            silent,
            Err("the lamp didn't say in time whether it is on".to_owned())
        );
        let socket = dir.join("manage.sock");
        let asked = helper(
            &socket,
            r#"{"refused": "not installed: its SHA-256 has changed"}"#,
        );
        let refused = put_on_within(&made, &socket, &a, 2_000, wait);
        asked.join().unwrap();
        assert_eq!(refused, Err("the lamp's check didn't let it on".to_owned()));
        let socket = dir.join("in-the-way.sock");
        let asked = helper(
            &socket,
            r#"{"refused": "not installed: evening-dim is already on the lamp, put on another way, and a skill made here doesn't take its place"}"#,
        );
        let in_the_way = put_on_within(&made, &socket, &a, 2_000, wait);
        asked.join().unwrap();
        let why = in_the_way.unwrap_err();
        assert_eq!(why, "a skill called evening dim is already on the lamp");
        assert_eq!(
            not_on_line(&why),
            "I made it but couldn't put it on: a skill called evening dim is already on the lamp."
        );
        assert_eq!(index(&made)[0]["not_on"], why.as_str());
        assert_ne!(index(&made)[0]["on"], true);
        let gone = put_on_within(&made, &socket, &"c".repeat(64), 2_000, wait);
        assert_eq!(gone, Err("the lamp no longer has it".to_owned()));
        let _ = fs::remove_dir_all(&dir);
    }

    const INSTRUCTIONS: &str = "Dim the light to level 2.\nSay \"focus time\" once, then stay quiet \
                                for 25 minutes.\n\tNo music.";

    fn study_mode() -> Written {
        Written::new("study-mode", "when I say study mode", INSTRUCTIONS).unwrap()
    }

    /// Existing written packages still pass the install check.
    #[test]
    fn a_written_skill_is_a_function_with_the_text_as_written_and_no_trigger() {
        let written = study_mode();
        let text = written.toml();
        let table: toml::Table = toml::from_str(&text).unwrap();
        assert!(!table.contains_key("trigger") && !table.contains_key("ask"));
        assert_eq!(table["tool"].as_str(), Some("written_study_mode"));
        assert_eq!(table["kind"].as_str(), Some("installable"));
        assert_eq!(
            table["permissions"]
                .as_table()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            ["speak"]
        );
        let say = table["do"][0]["say"].as_str().unwrap();
        assert!(say.starts_with(WRITTEN_FRAME), "{say}");
        assert!(
            say.ends_with(&format!("\nTheir instructions:\n{INSTRUCTIONS}")),
            "{say}"
        );
        assert!(
            say.contains("When they use it: when I say study mode\n"),
            "{say}"
        );
        let (version, uses) = written_capped(&text).unwrap();
        assert_eq!(version, "1.0.0");
        assert_eq!(uses.spoken(), "its voice");
        assert_eq!(put_on_cap(&text).unwrap(), (version, uses));
        // The made skills' own cap never takes one: a model's answer can't
        // be kept as one.
        assert!(capped(&text).unwrap_err().0.contains("runs by itself"));
        let said = plainly(&text).unwrap();
        assert_eq!(
            said,
            "When you ask for it (when I say study mode), the lamp follows the instructions you \
             wrote: Dim the light to level 2. Say \"focus time\" once, then stay quiet for…"
        );
        assert!(said.chars().count() <= MOST_PLAIN_CHARS, "{said}");
    }

    /// A said start as the making model writes it (#6526): "when I'm
    /// working or in a meeting, I tell the lamp I'm busy, and it turns red".
    const BUSY: &str = "kind = \"installable\"\nversion = \"1.0.0\"\n\n[permissions]\nlight = \
                        true\n\n[said]\ntold = \"you're busy\"\nwhen = \"when they say they're \
                        busy or in a meeting\"\n\n[[do]]\nlight = { colour = \"red\" }\n";
    const BUSY_CARD: &str = "---\nname: busy\ndescription: Red when I'm busy.\n---\n\n# Busy\n";
    const BUSY_ASK: &str =
        "when I'm working or in a meeting, I tell the lamp I'm busy, and it turns red";
    /// The same ask written on what the room's words would start: a
    /// trigger on what the microphone hears.
    const HEARD: &str = "kind = \"installable\"\nversion = \"1.0.0\"\n\n[permissions]\nlight = \
                         true\ntopics = [\"voice/heard\"]\n\n[trigger]\ntopic = \
                         \"voice/heard\"\nfield = \"text\"\nequals = \"I'm busy\"\ncooldown = \
                         \"1h\"\n\n[ask]\npolicy = \"nudge\"\n\n[[do]]\nlight = { colour = \
                         \"red\" }\n";

    fn busy_asked() -> Asked<'static> {
        Asked {
            request: BUSY_ASK,
            ..Asked::default()
        }
    }

    /// #6526, its switch off: exactly as before. A start on what is heard
    /// is what the lamp can't do yet, never repaired; a `[said]` is never
    /// kept; the brief never offers one; and the put-on cap takes none.
    #[test]
    fn with_its_switch_off_a_said_start_is_refused_as_before() {
        set_said_here(Some(false));
        let (root, keeping) = crate::make_skill_local::tests::keeping("said-off");
        let heard = keep_asked(
            &answer(HEARD, BUSY_CARD),
            false,
            "s1:1:1",
            &keeping,
            &busy_asked(),
        )
        .unwrap_err();
        assert_eq!(heard, Refused(cant_yet("starting on words it hears"), None));
        let said = keep_asked(
            &answer(BUSY, BUSY_CARD),
            false,
            "s1:2:1",
            &keeping,
            &busy_asked(),
        );
        // Refused as today's refusal of a part a made skill can't have:
        // no trigger, `said` named as such a part, and the trigger lines
        // for its repair, never a said start's own (`SAID_ONLY`) nor a
        // written skill's put-on cap.
        assert_eq!(
            said,
            Err(Refused(
                UNSAID.into(),
                Some(format!(
                    "{UNSAID_PART}no [trigger]; parts said. {SAYABLE_TRIGGERS}"
                ))
            ))
        );
        assert!(index(&keeping.directory).is_empty());
        let brief = brief(BUSY_ASK).unwrap();
        assert!(!brief.contains("[said]"), "{brief}");
        assert!(
            brief.contains("one [trigger] as listed (coming to the desk is room/presence),"),
            "{brief}"
        );
        let toml = said_asked(BUSY).unwrap().unwrap().toml("busy");
        assert_eq!(
            written_capped(&toml).unwrap_err().0,
            WRITTEN_UNSAID,
            "never put on with the switch off"
        );
        set_said_here(None);
        let _ = fs::remove_dir_all(&root);
    }

    /// #6526, its switch on: the ask is made as a function the voice picks
    /// (no trigger, no topic, nothing heard), kept, and said back exactly
    /// as what it does, the light alone: the quiet isn't built yet.
    #[test]
    fn with_its_switch_on_a_said_start_is_made_and_said_back_as_it_does() {
        set_said_here(Some(true));
        let (root, keeping) = crate::make_skill_local::tests::keeping("said-on");
        let made = keep_asked(
            &answer(BUSY, BUSY_CARD),
            false,
            "local:app:1:1",
            &keeping,
            &busy_asked(),
        )
        .unwrap();
        assert_eq!(made.name, "busy");
        assert_eq!(
            made.description,
            "When you tell me you're busy, I'll turn red."
        );
        assert!(!made.description.contains("quiet"), "{}", made.description);
        assert_eq!(made.uses.spoken(), "its voice and its light");
        assert_eq!(
            on_line(&made),
            "I made busy, and it's on: when you tell me you're busy, I'll turn red, using its \
             voice and its light."
        );
        assert_eq!(index(&keeping.directory).len(), 1);
        // What it is kept as: a function of a written skill's form, its
        // note the `when` line, its one step the colour kept as the
        // person's light.
        let said = said_asked(BUSY).unwrap().unwrap();
        assert_eq!(
            said,
            Said {
                told: "you're busy".into(),
                when: "when they say they're busy or in a meeting".into(),
                colour: "red".into(),
                level: None,
            }
        );
        let text = said.toml("busy");
        let table: toml::Table = toml::from_str(&text).unwrap();
        assert_eq!(table["tool"].as_str(), Some("written_busy"));
        assert_eq!(
            table["do"][0]["say"].as_str(),
            Some(format!("{SAID_FRAME}When they use it: {}", said.when).as_str())
        );
        let light = table["do"][1]["light"].as_table().unwrap();
        assert_eq!(light.len(), 2, "{light:?}");
        assert_eq!(light["colour"].as_str(), Some("red"));
        assert_eq!(light["keep"].as_bool(), Some(true));
        assert_eq!(said_of(&table).as_deref(), Some(said.when.as_str()));
        let (version, uses) = written_capped(&text).unwrap();
        assert_eq!(put_on_cap(&text).unwrap(), (version, uses));
        // A level only when asked, said back with it.
        let level = said_asked(&BUSY.replace("\"red\" }", "\"red\", level = 2 }"))
            .unwrap()
            .unwrap();
        assert_eq!(
            level.said_back(),
            "When you tell me you're busy, I'll turn red at level 2."
        );
        assert!(said_of(&toml::from_str(&level.toml("busy")).unwrap()).is_some());
        // The making model is told the form, the brief points to it, and
        // the longest brief still fits.
        let brief = brief(BUSY_ASK).unwrap();
        assert!(
            brief.contains("one [trigger] as listed or [said] as above,"),
            "{brief}"
        );
        for writes in [false, true] {
            set_writes_here(Some(writes));
            let longest = brief_with(&longest_request(), true).unwrap();
            assert!(longest.len() <= MOST_BRIEF_BYTES, "{}", longest.len());
        }
        set_writes_here(None);
        set_said_here(None);
        let _ = fs::remove_dir_all(&root);
    }

    /// #6526: a made skill with a said start is offered to the voice as a
    /// `use_skill` choice, its line beginning with its `when` line, whole
    /// even when the skills' lines are cut short.
    #[test]
    fn a_said_start_is_offered_through_use_skill_with_its_when_line() {
        let said = said_asked(BUSY).unwrap().unwrap();
        let tool = lamp_gemini::Tool {
            name: "written_busy".into(),
            description: said.description(),
            parameters: None,
            silent: false,
        };
        let section = crate::use_skill::section(std::slice::from_ref(&tool), &Default::default());
        assert!(
            section.contains(
                "- written_busy: Use it when they say they're busy or in a meeting, said to you, \
                 never talk in the room you only overhear; their telling you so is the ask, even \
                 a plain statement with nothing asked: it turns the light red.\n"
            ),
            "{section}"
        );
        assert!(crate::use_skill::function(&[tool]).is_some());
    }

    /// #6526: nothing starts a said start but a request to the lamp. It
    /// has no trigger, reads no topic and never listens; with the switch
    /// on, a trigger on what is heard is still refused, and a `[said]`
    /// beside a trigger or an `[ask]`, or with any other step, is not
    /// kept, its lines going to a repair.
    #[test]
    fn nothing_starts_a_said_start_without_a_request_to_the_lamp() {
        set_said_here(Some(true));
        let text = said_asked(BUSY).unwrap().unwrap().toml("busy");
        let table: toml::Table = toml::from_str(&text).unwrap();
        assert!(!table.contains_key("trigger") && !table.contains_key("ask"));
        let (_, uses) = written_capped(&text).unwrap();
        assert!(uses.topics.is_empty() && !uses.listens());
        assert!(capped(&text).unwrap_err().0.contains("runs by itself"));
        let (root, keeping) = crate::make_skill_local::tests::keeping("said-heard");
        let heard = keep_asked(
            &answer(HEARD, BUSY_CARD),
            false,
            "s1:3:1",
            &keeping,
            &busy_asked(),
        )
        .unwrap_err();
        assert_eq!(heard, Refused(cant_yet("starting on words it hears"), None));
        let with_trigger = BUSY.replace(
            "[said]",
            "[trigger]\ntopic = \"voice/heard\"\nfield = \"text\"\nequals = \"busy\"\n\n[said]",
        );
        for wrong in [
            with_trigger,
            BUSY.replace("[[do]]", "[ask]\npolicy = \"nudge\"\n\n[[do]]"),
            format!("{BUSY}\n[[do]]\nbody = {{ gesture = \"nod\" }}\n"),
            BUSY.replace(
                "light = { colour = \"red\" }",
                "body = { gesture = \"nod\" }",
            ),
            BUSY.replace("\"red\"", "\"crimson\""),
            BUSY.replace("told = \"you're busy\"\n", ""),
        ] {
            let Err(Refused(why, Some(lines))) = said_asked(&wrong) else {
                panic!("{wrong}");
            };
            assert_eq!(why, SAID_NOT_HELD);
            assert!(lines.contains(SAID_ONLY), "{lines}");
            assert_eq!(plain_reason(&why), NOT_MADE_TRY);
        }
        assert!(index(&keeping.directory).is_empty());
        set_said_here(None);
        let _ = fs::remove_dir_all(&root);
    }

    /// Each field within its bound, as plain text: empty, too long, a name
    /// that is not a skill's, a `when` of two lines or a control character
    /// in the instructions is refused in plain words.
    #[test]
    fn a_written_skill_is_held_to_its_bounds() {
        let most = |chars: usize| "a".repeat(chars);
        assert!(Written::new("a", &most(MOST_WHEN_CHARS), &most(MOST_INSTRUCTIONS_CHARS)).is_ok());
        // Counted in characters (#7245): Vietnamese as written, about 1.4
        // bytes a letter, is as long as English.
        let vi = |chars: usize| -> String {
            "Mỗi sáng lúc bảy giờ hãy bật đèn ấm dịu và nhắc tôi uống nước "
                .chars()
                .cycle()
                .take(chars - 1)
                .chain(['a'])
                .collect()
        };
        let longest =
            Written::new("a", &vi(MOST_WHEN_CHARS), &vi(MOST_INSTRUCTIONS_CHARS)).unwrap();
        assert!(Written::new("a", &vi(MOST_WHEN_CHARS + 1), "y").is_err());
        // Its answer at the call always reaches the model (Heron's P2 on
        // #7977): within the link's bound, `use_skill`'s note added.
        let mut told = serde_json::json!({ "next": longest.note() });
        crate::use_skill::ran(&"x".repeat(64), &mut told);
        assert!(crate::tools::sendable(&told), "{}", told.to_string().len());
        // Words dense in three-byte letters, within the characters, would
        // pass it: refused when written, with the bytes.
        let dense = |chars: usize| "ộ".repeat(chars);
        let refused = Written::new(
            "a",
            &dense(MOST_WHEN_CHARS),
            &dense(MOST_INSTRUCTIONS_CHARS),
        )
        .unwrap_err();
        assert!(
            refused.starts_with("when to use it and what the lamp should do are too long together")
                && refused.contains(&format!("more than the {MOST_WRITTEN_NOTE_BYTES}")),
            "{refused}"
        );
        let held = Written::new("a", "x", &dense(1_000)).unwrap();
        let mut told = serde_json::json!({ "next": held.note() });
        crate::use_skill::ran(&"x".repeat(64), &mut told);
        assert!(crate::tools::sendable(&told), "{}", told.to_string().len());
        assert!(Written::new(&most(MOST_WRITTEN_NAME_BYTES), "x", "y").is_ok());
        for (name, when, instructions, why) in [
            ("", "x", "y", "name"),
            ("  ", "x", "y", "name"),
            ("Study", "x", "y", "lowercase"),
            ("1study", "x", "y", "lowercase"),
            ("study_mode", "x", "y", "lowercase"),
            (&most(MOST_WRITTEN_NAME_BYTES + 1), "x", "y", "lowercase"),
            ("study", "", "y", "when"),
            ("study", "one\ntwo", "y", "one line"),
            ("study", &most(MOST_WHEN_CHARS + 1), "y", "one line"),
            ("study", "x", " ", "what the lamp should do"),
            (
                "study",
                "x",
                &most(MOST_INSTRUCTIONS_CHARS + 1),
                "plain text",
            ),
            ("study", "x", "a\u{7}b", "plain text"),
        ] {
            let refused = Written::new(name, when, instructions).unwrap_err();
            assert!(refused.contains(why), "{name:?} {when:?}: {refused}");
        }
    }

    /// Anything more than the written shape is refused, as it is kept and
    /// as it is put on: a light, a trigger, a function not a written one's
    /// or words not framed as the person's.
    #[test]
    fn a_written_skill_may_use_nothing_but_its_answer() {
        let text = study_mode().toml();
        for wider in [
            text.replace("speak = true", "speak = true\nlight = true"),
            format!(
                "{text}\n[trigger]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n"
            ),
            text.replace("written_study_mode", "study_mode"),
            text.replace("The person who owns this lamp", "The lamp's maker"),
            format!("{text}\n[[do]]\nlight = {{ dim = 1 }}\n"),
            text.replace("kind = \"installable\"", "kind = \"core\""),
        ] {
            assert!(written_capped(&wider).is_err(), "{wider}");
            assert!(put_on_cap(&wider).is_err(), "{wider}");
        }
    }

    /// What a made skill needs linked: the service it reads, by code and
    /// name, unless it is linked now (either Gmail by the other); nothing
    /// for a skill that reads none, never asking; `None` when what is
    /// linked can't be told.
    #[test]
    fn a_made_skill_needs_linked_only_the_service_it_reads_not_linked() {
        let reads = |code: &str| Uses {
            speak: true,
            reads: vec![code.to_owned()],
            ..Default::default()
        };
        let linked = |codes: &[&str]| Some(codes.iter().map(|code| (*code).to_owned()).collect());
        assert_eq!(
            needs_link(&reads("gmail"), || linked(&[])),
            Some(vec![json!({"code": "gmail", "name": "Gmail"})])
        );
        assert_eq!(
            needs_link(&reads("gmail"), || linked(&["notion"])),
            Some(vec![json!({"code": "gmail", "name": "Gmail"})])
        );
        assert_eq!(
            needs_link(&reads("gmail"), || linked(&["gmail"])),
            Some(vec![])
        );
        assert_eq!(
            needs_link(&reads("gmail"), || linked(&["gmail-app"])),
            Some(vec![])
        );
        assert_eq!(
            needs_link(&reads("google_calendar"), || linked(&["gmail"])).unwrap()[0]["name"],
            "Google Calendar"
        );
        assert_eq!(needs_link(&reads("gmail"), || None), None);
        assert_eq!(
            needs_link(&Uses::default(), || panic!("never asked")),
            Some(vec![])
        );
        // The owner, 10 Nov ("đồng bộ luôn"): the model is asked to tell
        // it in its own words and the conversation's language, never given
        // an English sentence to say as it is.
        let ask = needs_link_ask(&[json!({"code": "gmail", "name": "Gmail"})]).unwrap();
        assert!(
            ask.contains("in your own words and in the language of the conversation")
                && ask.contains(
                    "the skill will start once Gmail is linked in the app: open \
                                 this lamp, then Settings, then Linked accounts"
                ),
            "{ask}"
        );
        assert!(!ask.contains("Say exactly") && !ask.contains("isn't linked yet"));
        // Thirteen's and App Only's P2 on #6032: every part is told, the
        // uses and reads too, the only read-back with no spoken yes.
        let line = on_line(&Made {
            name: "morning-mail".into(),
            version: "1.0.0".into(),
            sha256: "a".repeat(64),
            description: "Reads your latest mail at eight.".into(),
            uses: Uses {
                speak: true,
                reads: vec!["gmail".into()],
                ..Default::default()
            },
            package: "morning-mail.tar".into(),
        });
        assert!(line.contains("reading your Gmail"), "{line}");
        let told = in_their_language(&line);
        assert!(
            told.starts_with(&format!(
                "{ALREADY_DONE}Tell the person this, in the language of the conversation"
            )) && told.contains("every part of it, leaving nothing out")
                && told.contains("what the skill does, when, and what it uses or reads")
                && told.contains("Keep the skill's name and any service's name as written")
                && told.contains("add nothing else")
                && told.ends_with(&format!(": \"{line}\"")),
            "{told}"
        );
        assert_eq!(needs_link_ask(&[]), None);
    }

    /// A made skill that mails, as the making model writes it (#6066).
    pub(crate) const WRITE_TOML: &str = "kind = \"installable\"\nversion = \"1.0.0\"\n\
        [permissions]\ntopics = [\"room/stood_up\"]\nservices = { gmail = \"write\" }\n\
        [trigger]\ntopic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n\
        cooldown = \"1h\"\n[ask]\npolicy = \"nudge\"\n[[do]]\n\
        write = { service = \"gmail\", action = \"send_mail\", to = [\"mai@example.com\"], \
        subject = \"Leaving\", text = \"I'm leaving now.\" }\n";

    /// The request it is made from.
    pub(crate) const WRITE_REQUEST: &str = "make a skill that mails mai@example.com with the \
        subject Leaving, saying \"I'm leaving now.\" when I get up from my desk";

    /// Item 1 (#6066): one write step, its service granted as a write, for
    /// the kinds lamp-services sends, only with LAMP_SKILL_WRITES on; off,
    /// "I can't do that yet: sending or writing on its own", never repaired.
    #[test]
    fn a_write_is_carried_only_with_its_switch() {
        set_writes_here(Some(false));
        assert_eq!(
            capped_with(WRITE_TOML, false).unwrap_err(),
            Refused(cant_yet(SENDS_ON_ITS_OWN), None)
        );
        assert_eq!(
            not_made_line(&cant_yet(SENDS_ON_ITS_OWN)),
            "I can't do that yet: sending or writing on its own."
        );
        // A write step with no permission, the switch off: said the same.
        let bare = WRITE_TOML.replace("services = { gmail = \"write\" }\n", "");
        assert_eq!(
            capped_with(&bare, false).unwrap_err(),
            Refused(cant_yet(SENDS_ON_ITS_OWN), None)
        );
        set_writes_here(Some(true));
        let (_, uses) = capped_with(WRITE_TOML, false).unwrap();
        assert_eq!(uses.writes, ["gmail"]);
        assert_eq!(uses.sends_to, ["mai@example.com"]);
        assert!(!uses.speak);
        assert_eq!(uses.json()["sends_to"], json!(["mai@example.com"]));
        assert_eq!(Uses::of_json(&uses.json()), uses);
        assert!(
            uses.spoken()
                .contains("your Gmail, sending to mai@example.com"),
            "{}",
            uses.spoken()
        );
        assert_eq!(writes_in(WRITE_TOML)[0]["to"], json!(["mai@example.com"]));
        // A service no skill writes to, a public post: can't yet.
        let page = WRITE_TOML.replace("gmail = \"write\"", "facebook = \"write\"");
        assert!(
            capped_with(&page, false)
                .unwrap_err()
                .0
                .starts_with(CANT_YET)
        );
        // Its write ungranted, or not one the lamp sends: repaired.
        let ungranted = bare.clone();
        let refused = capped_with(&ungranted, false).unwrap_err();
        assert_eq!(refused.0, WRITE_NOT_FIXED);
        assert!(
            refused
                .1
                .unwrap()
                .contains("services = { gmail = \"write\" }")
        );
        let unknown = WRITE_TOML.replace("subject = \"Leaving\"", "title = \"Leaving\"");
        let refused = capped_with(&unknown, false).unwrap_err();
        assert_eq!(refused.0, WRITE_NOT_FIXED);
        assert!(refused.1.unwrap().contains(WRITE_ONLY));
        set_writes_here(None);
    }

    /// Item 4: the say-back says where it goes, every recipient, the whole
    /// text quoted, when and how often, and that it waits for a yes, ending
    /// on no word to repeat; the lamp's line for it says the same, never
    /// "it's on".
    #[test]
    fn a_writes_say_back_is_whole_and_ends_on_its_wait() {
        set_writes_here(Some(true));
        let said = plainly(&mannered(WRITE_TOML)).unwrap();
        for part in [
            "When someone sitting at the desk gets up",
            "it mails mai@example.com from your Gmail, subject “Leaving”, saying “I'm leaving now.”",
            "at most once an hour",
            "It starts on its own",
        ] {
            assert!(said.contains(part), "{part}: {said}");
        }
        assert!(said.ends_with(WAITS_FOR_YES), "{said}");
        assert!(!said.to_lowercase().contains("yes"), "{said}");
        let made = Made {
            name: "leaving-mail".into(),
            version: "1.0.0".into(),
            sha256: "0".repeat(64),
            description: said.clone(),
            uses: capped_with(WRITE_TOML, false).unwrap().1,
            package: PathBuf::from("leaving-mail.tar"),
        };
        let line = on_line(&made);
        assert!(
            line.starts_with("I made leaving mail: when someone"),
            "{line}"
        );
        assert!(!line.contains("it's on"), "{line}");
        assert!(line.ends_with(WAITS_FOR_YES.trim()), "{line}");
        // Off, the write is unsaid as what the lamp can't do yet.
        set_writes_here(Some(false));
        assert_eq!(
            plainly(WRITE_TOML).unwrap_err().0,
            cant_yet(SENDS_ON_ITS_OWN)
        );
        set_writes_here(None);
    }

    /// A GitHub write's say-back names its repository and who can see what
    /// it posts there before the yes, an issue and a comment alike, so the
    /// yes covers a public destination.
    #[test]
    fn a_github_writes_say_back_says_who_can_see_it_before_the_yes() {
        set_writes_here(Some(true));
        for (write, said_where) in [
            (
                "write = { service = \"github\", action = \"create_issue\", repo = \"mai/notes\", \
                 title = \"Left\", text = \"I left.\" }",
                "opens an issue “Left” on mai/notes on GitHub, saying “I left.”; ",
            ),
            (
                "write = { service = \"github\", action = \"comment\", repo = \"mai/notes\", \
                 number = 7, text = \"I left.\" }",
                "comments on issue 7 on mai/notes on GitHub, saying “I left.”; ",
            ),
        ] {
            let toml = WRITE_TOML
                .replace("gmail = \"write\"", "github = \"write\"")
                .replace(WRITE_TOML.lines().last().unwrap(), write);
            let said = plainly(&mannered(&toml)).unwrap();
            assert!(
                said.contains(&format!("{said_where}{SEEN_WITH_THE_REPO}")),
                "{said}"
            );
            assert!(said.ends_with(WAITS_FOR_YES), "{said}");
        }
        set_writes_here(None);
    }

    /// Items 2 and 3: every subject, text and title is in the request's own
    /// words (case, spacing and quotes aside); every recipient the linked
    /// account's own or an address the request says; every place named in
    /// it. Anything else goes back for repair, never naming a value.
    #[test]
    fn a_writes_words_and_recipients_are_the_requests_own() {
        let none: [(String, String); 0] = [];
        assert_eq!(write_from_request(WRITE_TOML, WRITE_REQUEST, &none), Ok(()));
        // Case, spacing, punctuation and a quoted span.
        assert_eq!(
            write_from_request(
                WRITE_TOML,
                "when I get up, MAIL mai@example.com:  subject 'leaving',  “i’m   LEAVING now”",
                &none
            ),
            Ok(())
        );
        // A spoken address.
        assert_eq!(
            write_from_request(
                WRITE_TOML,
                "mail mai at example dot com, subject leaving: I'm leaving now",
                &none
            ),
            Ok(())
        );
        let refused = |toml: &str, request: &str, own: &[(String, String)]| {
            let Refused(why, lines) = write_from_request(toml, request, own).unwrap_err();
            assert_eq!(why, WRITE_NOT_SAID);
            let lines = lines.unwrap();
            assert!(lines.contains(WRITE_FROM_REQUEST), "{lines}");
            assert!(!lines.contains("mai@example.com"), "{lines}");
            lines
        };
        // Words the model added, or took from elsewhere.
        let added = WRITE_TOML.replace("I'm leaving now.", "I'm leaving now, see you tomorrow.");
        assert!(refused(&added, WRITE_REQUEST, &none).contains("its text"));
        let subject = WRITE_TOML.replace("subject = \"Leaving\"", "subject = \"Update\"");
        assert!(refused(&subject, WRITE_REQUEST, &none).contains("its subject"));
        // A recipient the request didn't say: refused; the person's own
        // linked address: taken, and named to the repair.
        let boss = WRITE_TOML.replace("mai@example.com", "boss@work.test");
        let mine = [("gmail-app".to_owned(), "me@home.test".to_owned())];
        assert!(refused(&boss, WRITE_REQUEST, &mine).contains("me@home.test"));
        let me = WRITE_TOML.replace("mai@example.com", "me@home.test");
        assert_eq!(
            write_from_request(
                &me,
                "mail me saying I'm leaving now, subject leaving",
                &mine
            ),
            Ok(())
        );
        // A contact named without an address is no address.
        let named = "mail Mai saying I'm leaving now, subject leaving";
        refused(WRITE_TOML, named, &none);
        // A GitHub repository only as the request names it.
        let issue = "kind = \"installable\"\nversion = \"1.0.0\"\n[permissions]\n\
            services = { github = \"write\" }\n[trigger]\ntopic = \"clock/local\"\n\
            field = \"known\"\nequals = true\n[[do]]\nwrite = { service = \"github\", \
            action = \"create_issue\", repo = \"acme/site\", title = \"Standup\", \
            text = \"Standup notes\" }\n";
        assert_eq!(
            write_from_request(
                issue,
                "open an issue Standup in acme/site saying Standup notes",
                &none
            ),
            Ok(())
        );
        assert!(
            refused(issue, "open an issue Standup saying Standup notes", &none)
                .contains("its repo")
        );
    }

    /// lamp-9adf, 11 Nov 05:34: "every night at ten, dim the light a step"
    /// was written as a `relative` with `until`, which `plainly` said and
    /// `lamp-skills` refused three times with its own words. A dim or a
    /// `relative` light is now said only as `lamp_skills::light_call` takes
    /// it, and refused otherwise with a plain hint for the repair.
    #[test]
    fn a_dim_step_is_said_only_as_lamp_skills_takes_it() {
        let clock = "topic = \"clock/local\"\nfield = \"known\"\nequals = true\nrearm = \"ends\"\n\
                     during = { from = \"22:00\", to = \"22:01\" }\n";
        for step in [
            "light = { relative = { dimmer = 1 }, until = \"ends\" }",
            "light = { relative = { dimmer = 1 }, for = \"10m\", until = \"ends\" }",
            // No for: a relative light is a glow, given back.
            "light = { relative = { dimmer = 1 } }",
            // Past the check's 10 minutes, or not a duration at all.
            "light = { relative = { dimmer = 1 }, for = \"30m\" }",
            "light = { relative = { dimmer = 1 }, for = \"all night\" }",
            // Past warmer's 0 or 1 and dimmer's 0 to 4, or both 0.
            "light = { relative = { warmer = 2 }, for = \"1m\" }",
            "light = { relative = { dimmer = 5 }, for = \"1m\" }",
            "light = { relative = { warmer = 0, dimmer = 0 }, for = \"1m\" }",
            "light = { relative = { dimmer = 1, warm_at_dimmest = true }, for = \"1m\" }",
            "light = { relative = { warmer = 1, warm_at_dimmest = false }, for = \"1m\" }",
            // Its colour and level are the person's.
            "light = { relative = { dimmer = 1 }, for = \"1m\", level = 2 }",
            // Only a breath with no low, of 4 to 12 seconds.
            "light = { relative = { dimmer = 1 }, for = \"1m\", pattern = { kind = \"candle\" } }",
            "light = { relative = { dimmer = 1 }, for = \"1m\", pattern = { kind = \"breathe\", \
             low = 1 } }",
            "light = { relative = { dimmer = 1 }, for = \"1m\", pattern = { kind = \"breathe\", \
             period = \"20s\" } }",
            // A dim is 1 to 4 steps, with only until beside it.
            "light = { dim = 5 }",
            "light = { dim = 1, for = \"10m\" }",
        ] {
            let text = made_with(clock, step);
            let Err(Refused(why, Some(lines))) = plainly_with(&text, false) else {
                panic!("{step}: said");
            };
            assert_eq!(why, UNSAID, "{step}");
            assert!(
                lines.starts_with(&format!("{UNSAID_PART}[[do]] step 1, light ("))
                    && lines.ends_with(&format!("{LIGHT_PART}. {PLAIN_ONLY}")),
                "{step}: {lines}"
            );
            assert!(lines.len() <= MOST_REPAIR_BYTES, "{}", lines.len());
        }
        let Err(Refused(_, Some(lines))) = plainly_with(
            &made_with(
                clock,
                "light = { relative = { dimmer = 1 }, until = \"ends\" }",
            ),
            false,
        ) else {
            panic!("said");
        };
        assert_eq!(
            lines,
            format!(
                "{UNSAID_PART}[[do]] step 1, light (relative, until){LIGHT_PART}. {PLAIN_ONLY}"
            )
        );
        // A colour's refusal is not told of dims.
        let Err(Refused(_, Some(lines))) = plainly_with(
            &made_with(clock, "light = { colour = \"amber\", over = \"1m\" }"),
            false,
        ) else {
            panic!("said");
        };
        assert!(!lines.contains(LIGHT_PART), "{lines}");
        // As the check takes them: said.
        for (step, said) in [
            (
                "light = { relative = { dimmer = 1 }, for = \"10m\" }",
                "Every day at 22:00, it makes your light a step dimmer for 10 minutes.",
            ),
            (
                "light = { relative = { warmer = 1, warm_at_dimmest = true }, for = \"30s\", \
                 pattern = { kind = \"breathe\", period = \"6s\" } }",
                "Every day at 22:00, it makes your light a shade warmer for 30 seconds, \
                 breathing.",
            ),
            (
                "light = { dim = 4, until = \"ends\" }",
                "Every day at 22:00, it dims the light 4 steps while that lasts.",
            ),
        ] {
            let text = made_with(clock, step);
            assert!(capped_with(&text, false).is_ok(), "{text}");
            assert_eq!(
                plainly_with(&text, false).unwrap(),
                format!("{said} It starts on its own."),
                "{step}"
            );
        }
    }

    /// lamp-9adf, 11 Nov 05:36: a made skill on the clock written with no
    /// `clock/local` in its topics, which `lamp-skills` refuses: its
    /// trigger's topic is put in its topics, in whatever form the grant
    /// has, and a skill written otherwise is given back as it came.
    #[test]
    fn a_made_skills_trigger_topic_is_granted() {
        let clock = "topic = \"clock/local\"\nfield = \"known\"\nequals = true\nrearm = \"ends\"\n\
                     during = { from = \"22:00\", to = \"22:01\" }\n";
        let topics = |text: &str| -> Vec<String> {
            let table: toml::Table = toml::from_str(text).unwrap();
            table["permissions"]["topics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|topic| topic.as_str().unwrap().to_owned())
                .collect()
        };
        let made = made_with(clock, "light = { dim = 1 }");
        // Granted already: as it came.
        assert_eq!(topic_granted(&made), made);
        // Left out of a one-line list: added last.
        let left_out = made.replace(", \"clock/local\"]", "]");
        assert_eq!(
            topics(&topic_granted(&left_out)),
            ["humans/faces/tracked", "room/stood_up", "clock/local"]
        );
        // No topics at all: a line of its own in [permissions].
        let none = made.replace(
            "topics = [\"humans/faces/tracked\", \"room/stood_up\", \"clock/local\"]\n",
            "",
        );
        assert_eq!(topics(&topic_granted(&none)), ["clock/local"]);
        // No [permissions]: one, before the trigger.
        let bare = format!(
            "kind = \"installable\"\nversion = \"1.0.0\"\n\n[trigger]\n{clock}\n[[do]]\nlight = \
             {{ dim = 1 }}\n"
        );
        let granted = topic_granted(&bare);
        assert_eq!(topics(&granted), ["clock/local"]);
        assert!(granted.contains("[permissions]\ntopics = [\"clock/local\"]\n\n[trigger]"));
        // Paced, and so kept and said, with it.
        assert_eq!(
            topics(&paced(&left_out)),
            ["humans/faces/tracked", "room/stood_up", "clock/local"]
        );
        assert!(
            capped_with(&paced(&left_out), false)
                .unwrap()
                .1
                .topics
                .contains(&"clock/local".to_owned())
        );
        // Grants written inline, or topics over several lines: as it came,
        // for the check to say why.
        let inline = made.replace(
            "[permissions]\nlight = true\nbody = true\ntopics = [\"humans/faces/tracked\", \
             \"room/stood_up\", \"clock/local\"]\n",
            "permissions = { light = true }\n",
        );
        assert!(
            inline.contains("permissions = { light = true }"),
            "{inline}"
        );
        assert_eq!(topic_granted(&inline), inline);
        let lines = left_out.replace(
            "topics = [\"humans/faces/tracked\", \"room/stood_up\"]",
            "topics = [\n  \"humans/faces/tracked\",\n  \"room/stood_up\",\n]",
        );
        assert_eq!(topic_granted(&lines), lines);
        // Not a skill, or no trigger: as it came.
        assert_eq!(topic_granted("not = toml = at all"), "not = toml = at all");
        assert_eq!(
            topic_granted(&TOML.replace("[trigger]", "[when]")),
            TOML.replace("[trigger]", "[when]")
        );
    }

    /// #9052 (lamp-9adf, 30 Nov): a repeating reminder written with no
    /// `repeat_reminder` in its actions is granted it, in whatever form the
    /// grant has, rather than left out by the loosening; a one-off, or a
    /// call no made skill may hold, is never added.
    #[test]
    fn a_made_reminders_repeat_is_granted() {
        let actions = |text: &str| -> Vec<String> {
            let table: toml::Table = toml::from_str(text).unwrap();
            table["permissions"]["actions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|action| action.as_str().unwrap().to_owned())
                .collect()
        };
        let water = "asks = [\"start my water breaks\"]\nkind = \"installable\"\n\
                     version = \"1.0.0\"\n\n[ask]\npolicy = \"nudge\"\n\n[[do]]\n\
                     remind = { every = \"30m\", words = \"Time for a glass of water.\" }\n";
        // No [permissions]: one, before the first table.
        let granted = action_granted(water);
        assert_eq!(actions(&granted), ["repeat_reminder"]);
        assert!(
            granted.contains("[permissions]\nactions = [\"repeat_reminder\"]\n\n[ask]"),
            "{granted}"
        );
        // Granted already: as it came.
        assert_eq!(action_granted(&granted), granted);
        // Beside other grants: a line of its own, or added last.
        let spoken = water.replace("[ask]", "[permissions]\nspeak = true\n\n[ask]");
        assert_eq!(actions(&action_granted(&spoken)), ["repeat_reminder"]);
        let other = water.replace(
            "[ask]",
            "[permissions]\nactions = [\"list_reminders\"]\n\n[ask]",
        );
        assert_eq!(
            actions(&action_granted(&other)),
            ["list_reminders", "repeat_reminder"]
        );
        // A one-off reminder, or no reminder at all: as it came.
        let once = water.replace("every = \"30m\"", "in = \"30m\"");
        assert_eq!(action_granted(&once), once);
        assert_eq!(action_granted(TOML), TOML);
        assert_eq!(action_granted("not = toml = at all"), "not = toml = at all");
        // Paced, and so kept and said, with it.
        assert_eq!(actions(&paced(water)), ["repeat_reminder"]);
    }

    /// lamp-9adf, 11 Nov 17:0x: "when someone sits down, look at them and
    /// say hi" failed all three repairs, its look at a face written with no
    /// `humans/faces/tracked` in its topics, which `lamp-skills` refuses:
    /// that topic, the one its look reads, is put in its topics, beside its
    /// trigger's when that is left out too; no other grant is added, and a
    /// skill written otherwise is given back as it came.
    #[test]
    fn a_made_looks_faces_topic_is_granted() {
        let presence = "topic = \"room/presence\"\nfield = \"someone\"\nequals = true\n";
        let look = "body = { look_at = \"face\" }";
        let topics = |text: &str| -> Vec<String> {
            let table: toml::Table = toml::from_str(text).unwrap();
            table["permissions"]["topics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|topic| topic.as_str().unwrap().to_owned())
                .collect()
        };
        let all = "topics = [\"humans/faces/tracked\", \"room/stood_up\", \"clock/local\"]";
        // Its trigger's topic granted, the faces left out: added last.
        let made = made_with(presence, look).replace(all, "topics = [\"room/presence\"]");
        let granted = topic_granted(&made);
        assert_eq!(topics(&granted), ["room/presence", "humans/faces/tracked"]);
        // Nothing else changed: the same skill with that one topic more.
        assert_eq!(
            granted.replace(", \"humans/faces/tracked\"]", "]"),
            made,
            "{granted}"
        );
        // Granted already: as it came.
        let given = made_with(presence, look).replace(
            all,
            "topics = [\"room/presence\", \"humans/faces/tracked\"]",
        );
        assert_eq!(topic_granted(&given), given);
        // Its trigger's topic left out too: both added, the trigger's first.
        let neither = made_with(presence, look).replace(&format!("{all}\n"), "");
        assert_eq!(
            topics(&topic_granted(&neither)),
            ["room/presence", "humans/faces/tracked"]
        );
        // A look in a later step, as a table of its own: found.
        let later = made_with(presence, "say = { text = \"Hi!\" }")
            .replace(all, "topics = [\"room/presence\"]")
            + "\n[[do]]\n[do.body]\nlook_at = \"face\"\n";
        assert_eq!(
            topics(&topic_granted(&later)),
            ["room/presence", "humans/faces/tracked"]
        );
        // No body grant is added: a look still needs the person to hear it.
        let bodiless = made.replace("body = true\n", "");
        let granted = topic_granted(&bodiless);
        assert!(!granted.contains("body = true"), "{granted}");
        assert_eq!(topics(&granted), ["room/presence", "humans/faces/tracked"]);
        // No look, or a look at something else: nothing added.
        let nod = made_with(presence, "body = { gesture = \"nod\" }")
            .replace(all, "topics = [\"room/presence\"]");
        assert_eq!(topic_granted(&nod), nod);
        let elsewhere = made.replace("look_at = \"face\"", "look_at = \"door\"");
        assert_eq!(topic_granted(&elsewhere), elsewhere);
        // Grants inline, or topics over several lines: as it came.
        let inline = made.replace(
            "[permissions]\nlight = true\nbody = true\ntopics = [\"room/presence\"]\n",
            "permissions = { body = true, topics = [\"room/presence\"] }\n",
        );
        assert!(inline.contains("permissions = {"), "{inline}");
        assert_eq!(topic_granted(&inline), inline);
        let lines = made.replace(
            "topics = [\"room/presence\"]",
            "topics = [\n  \"room/presence\",\n]",
        );
        assert_eq!(topic_granted(&lines), lines);
        // Paced with it, and so passed by the cap and said.
        let paced_made = paced(&made);
        assert_eq!(
            topics(&paced_made),
            ["room/presence", "humans/faces/tracked"]
        );
        assert!(
            capped_with(&paced_made, false)
                .unwrap()
                .1
                .topics
                .contains(&"humans/faces/tracked".to_owned())
        );
        assert!(
            plainly_with(&paced_made, false)
                .unwrap()
                .contains("turns to the face it sees"),
            "{paced_made}"
        );
    }

    /// The Reviewer-lead's P3 2 on #6842: a made skill (voice or app) never
    /// carries `asks`, so the model writing it claims no phrase that calls
    /// a skill in code. Tidied, it is taken out and the skill is as without
    /// it; written so it can't be taken out, the cap refuses it.
    #[test]
    fn a_made_skills_asks_are_taken_out_or_refused() {
        let stood = "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n";
        let nod = made_with(stood, "body = { gesture = \"nod\" }");
        let asking = format!("asks = [\"take a photo\", \"yes please\"]\n{nod}");
        assert!(capped_with(&nod, false).is_ok());
        assert_eq!(
            capped_with(&asking, false).unwrap_err().0,
            MADE_ASKS,
            "the cap refuses asks"
        );
        let tidy = tidied(&asking);
        assert_eq!(tidy, nod);
        assert!(capped_with(&tidy, false).is_ok());
        assert!(!paced(&asking).contains("asks"), "the voice's make path");
    }

    /// A made skill started by its own words, as the making model writes
    /// "when I say send my test note, email me ...".
    const ASKS_WRITE_TOML: &str = "asks = [\"send my test note\"]\n\
        kind = \"installable\"\nversion = \"1.0.0\"\n\
        [permissions]\nservices = { gmail = \"write\" }\n[[do]]\n\
        write = { service = \"gmail\", action = \"send_mail\", to = [\"me@example.com\"], \
        subject = \"Test note\", text = \"This is my test note.\" }\n";

    /// The owner, 16 Nov ("Every task must be doable; no 'couldn't'
    /// here"), with `LAMP_MADE_SKILL_ASKS` on: a made skill may give the
    /// words that start it, beside a write and no trigger, kept by the
    /// tidy and the cap, said back with the words, that it never starts on
    /// its own, and that it waits for the yes; asks not as lamp-skills
    /// takes them go back for a repair; off, they are taken out or refused
    /// exactly as before.
    /// #7582, lamp-c0a4, 18 Nov 04:35 and 04:40: OpenClaw wrote the
    /// skill's `asks` after `[permissions]`, so TOML read it as a field of
    /// that table and `lamp-skills` refused it ("unknown field"). With
    /// `LAMP_MADE_SKILL_ASKS` on it is lifted to the top and the skill is
    /// kept as written there; off, or when it can't be lifted cleanly, the
    /// text is byte for byte as it came.
    #[test]
    fn a_made_skills_asks_written_under_a_table_are_lifted_to_the_top() {
        const UNDER: &str = "kind = \"installable\"\nversion = \"1.0.0\"\n\
            [permissions]\nservices = { gmail = \"write\" }\n\
            asks = [\"send my test note\"]\n[[do]]\n\
            write = { service = \"gmail\", action = \"send_mail\", to = [\"me@example.com\"], \
            subject = \"Test note\", text = \"This is my test note.\" }\n";
        const SPREAD: &str = "kind = \"installable\"\nversion = \"1.0.0\"\n\
            [permissions]\nservices = { gmail = \"write\" }\n\
            asks = [\n  \"send my test note\", # the person's words\n  \"mail my note\",\n]\n[[do]]\n\
            write = { service = \"gmail\", action = \"send_mail\", to = [\"me@example.com\"], \
            subject = \"Test note\", text = \"This is my test note.\" }\n";
        set_writes_here(Some(true));
        set_asks_here(Some(true));
        let top = |text: &str| toml::from_str::<toml::Table>(text).unwrap();
        let lifted = asks_lifted(UNDER);
        assert_eq!(
            lifted, ASKS_WRITE_TOML,
            "the asks line first, the rest as written"
        );
        assert_eq!(paced(UNDER), paced(ASKS_WRITE_TOML));
        let (_, uses) = capped_with(&paced(UNDER), false).unwrap();
        assert_eq!(uses.writes, ["gmail"]);
        let spread = top(&asks_lifted(SPREAD));
        assert_eq!(
            spread["asks"].as_array().unwrap().len(),
            2,
            "{}",
            asks_lifted(SPREAD)
        );
        assert!(spread["permissions"].get("asks").is_none());
        // Already at the top, or nothing to lift: as it came.
        assert_eq!(asks_lifted(ASKS_WRITE_TOML), ASKS_WRITE_TOML);
        let both = format!("asks = [\"send my test note\"]\n{UNDER}");
        assert_eq!(asks_lifted(&both), both);
        let none = UNDER.replace("asks = [\"send my test note\"]\n", "");
        assert_eq!(asks_lifted(&none), none);
        // Written last, under the last `[[do]]` step (gentle-robin's read).
        let last = "kind = \"installable\"\nversion = \"1.0.0\"\n[[do]]\nsay = { text = \"hi\" }\n\
            asks = [\"send my note\"]\n";
        let lifted_last = asks_lifted(last);
        assert!(
            lifted_last.starts_with("asks = [\"send my note\"]\n"),
            "{lifted_last}"
        );
        assert!(top(&lifted_last)["do"][0].get("asks").is_none());
        let string = UNDER.replace(
            "asks = [\"send my test note\"]",
            "asks = \"send my test note\"",
        );
        assert_eq!(asks_lifted(&string), string, "not a list: as it came");
        // Off: byte for byte.
        set_asks_here(Some(false));
        assert_eq!(asks_lifted(UNDER), UNDER);
        assert_eq!(asks_lifted(SPREAD), SPREAD);
        set_asks_here(None);
        set_writes_here(None);
    }

    #[test]
    fn a_made_skill_started_by_its_words_carries_its_asks_only_with_its_switch() {
        set_writes_here(Some(true));
        set_asks_here(Some(false));
        assert!(!tidied(ASKS_WRITE_TOML).contains("asks"));
        assert_eq!(
            capped_with(ASKS_WRITE_TOML, false).unwrap_err().0,
            MADE_ASKS
        );
        assert!(!system_rules_hold_asks());
        set_asks_here(Some(true));
        assert_eq!(tidied(ASKS_WRITE_TOML), ASKS_WRITE_TOML);
        assert_eq!(paced(ASKS_WRITE_TOML), ASKS_WRITE_TOML, "no manners added");
        let (_, uses) = capped_with(ASKS_WRITE_TOML, false).unwrap();
        assert_eq!(uses.writes, ["gmail"]);
        assert_eq!(uses.sends_to, ["me@example.com"]);
        let said = plainly(ASKS_WRITE_TOML).unwrap();
        assert!(
            said.starts_with("When you say “send my test note”, it mails me@example.com"),
            "{said}"
        );
        assert!(said.contains(ASKS_ONLY_MANNERS), "{said}");
        assert!(said.ends_with(WAITS_FOR_YES), "{said}");
        assert!(!said.contains(MANNERS_BEGIN), "{said}");
        // Beside a trigger: said after it.
        let both = WRITE_TOML.replace(
            "kind = \"installable\"",
            "asks = [\"send my leaving note\", \"heading home now\"]\nkind = \"installable\"",
        );
        let said = plainly(&mannered(&both)).unwrap();
        assert!(
            said.contains(
                "When someone sitting at the desk gets up, or when you say “send my leaving \
                 note” or “heading home now”, it mails"
            ),
            "{said}"
        );
        assert!(said.contains(MANNERS_BEGIN), "{said}");
        // A light alone, started by words.
        let light = "asks = [\"desk glow on\"]\nkind = \"installable\"\nversion = \"1.0.0\"\n\
                     [permissions]\nlight = true\n[[do]]\nlight = { colour = \"warm\" }\n";
        assert!(capped_with(light, false).is_ok());
        let said = plainly(light).unwrap();
        assert!(
            said.starts_with("When you say “desk glow on”, it "),
            "{said}"
        );
        // A task for the lamp's agent, started by words.
        set_scripts_here(Some(true));
        let task = "asks = [\"read my new mail\"]\nkind = \"installable\"\n\
                    version = \"1.0.0\"\ngrants = [\"camera\"]\n[[do]]\n\
                    task = { task = \"take a photo\", run = \"scripts/main.py\" }\n";
        let (_, uses) = capped_with(task, false).unwrap();
        assert!(uses.code);
        let said = plainly(task).unwrap();
        assert!(
            said.starts_with("When you say “read my new mail”, it runs its own code"),
            "{said}"
        );
        set_scripts_here(None);
        // Asks the lamp can't start it by: a repair naming them and why,
        // the form set apart after (#8451).
        for asks in [
            "[\"yes please\"]",
            "[\"Send my note.\"]",
            "[\"what time is it\"]",
            "[\"note\"]",
            "[]",
            "\"send my note\"",
            "[\"one two\", \"three four\", \"five six\", \"seven eight\"]",
            "[\"send my note\", \"Send my note\"]",
        ] {
            let text = ASKS_WRITE_TOML.replace("[\"send my test note\"]", asks);
            let refused = capped_with(&text, false).unwrap_err();
            assert!(
                refused
                    .0
                    .starts_with(&format!("its asks weren't kept: asks = {asks}: ")),
                "{asks}: {}",
                refused.0
            );
            assert!(!refused.0.contains("send my test note"), "{}", refused.0);
            assert_eq!(
                refused.1.unwrap(),
                format!("The lamp refused it: {}. {MADE_ASKS_FORM}", refused.0),
                "{asks}"
            );
        }
        // Never one added from a file.
        let added = format!("{ASKS_WRITE_TOML}tool = \"x\"\n");
        assert!(capped_added(&added).is_err());
        set_asks_here(None);
        set_writes_here(None);
    }

    /// #8451, lamp-06c1, 24 Nov: a "pebble hello" make was refused three
    /// times in 530 s and the journal held only the form's example, never
    /// the skill's own asks. Each refusal names the asks as given, the one
    /// ask that failed and its rule in plain words, never the example; the
    /// repair gives that line first, then the form set apart; the person
    /// hears the plain not-made line, never the asks.
    #[test]
    fn a_made_skills_refused_asks_name_the_ask_and_the_rule() {
        set_writes_here(Some(true));
        set_asks_here(Some(true));
        let with = |asks: &str| ASKS_WRITE_TOML.replace("[\"send my test note\"]", asks);
        let long = format!("{} garden", "pebble".repeat(10));
        let long_asks = format!("[\"{long}\"]");
        let refused_why = crate::skill_named::ask_refused("what time is it").unwrap();
        let cases: Vec<(String, String)> = vec![
            (
                "[\"pebble hello!\"]".into(),
                "\"pebble hello!\": a \"!\" in it".into(),
            ),
            ("\"pebble hello\"".into(), "not a list".into()),
            ("[]".into(), "none".into()),
            (
                "[\"pebble one\", \"pebble two\", \"pebble three\", \"pebble four\"]".into(),
                "more than 3".into(),
            ),
            ("[\"pebble garden tune\", 3]".into(), "3: not words".into()),
            (
                "[\"pebble\"]".into(),
                "\"pebble\": 1 word, not 2 to 8".into(),
            ),
            (
                "[\"pebble garden tune of the day in my room now\"]".into(),
                "\"pebble garden tune of the day in my room now\": 10 words, not 2 to 8".into(),
            ),
            (
                long_asks.clone(),
                format!("\"{long}\": {} characters, over 60", long.chars().count()),
            ),
            (
                "[\"pebble  garden\"]".into(),
                "\"pebble  garden\": not one space between its words".into(),
            ),
            (
                "[\"pebble, hello\"]".into(),
                "\"pebble, hello\": a \",\" in it".into(),
            ),
            (
                "[\"what time is it\"]".into(),
                format!("\"what time is it\": {refused_why}"),
            ),
            (
                "[\"pebble garden tune\", \"Pebble garden tune\"]".into(),
                "\"Pebble garden tune\": said twice".into(),
            ),
        ];
        assert!(
            MADE_ASKS_FORM.starts_with("The form, for example: asks = [\"send my test note\"]"),
            "{MADE_ASKS_FORM}"
        );
        for (asks, rule) in &cases {
            let refused = capped_with(&with(asks), false).unwrap_err();
            assert_eq!(
                refused.0,
                format!("its asks weren't kept: asks = {asks}: {rule}"),
                "{asks}"
            );
            assert!(!refused.0.contains("send my test note"), "{}", refused.0);
            let repair = refused.1.clone().unwrap();
            assert_eq!(
                repair,
                format!("The lamp refused it: {}. {MADE_ASKS_FORM}", refused.0),
                "{asks}"
            );
            // The example only after the skill's own line, never beside it.
            assert!(
                repair.find("send my test note").unwrap() > repair.find(&refused.0).unwrap(),
                "{repair}"
            );
            // What the person hears after the last repair: the plain line,
            // once, never the asks or the rule.
            let said = not_made_line(&plain_reason(&refused.0));
            assert_eq!(said, NOT_MADE_TRY, "{asks}");
        }
        set_asks_here(None);
        set_writes_here(None);
    }

    /// lamp-06c1 on #8469 (run-1843): a comma or a colon speech to text
    /// put right after the person's cue keeps their phrase, so its ask is
    /// held with one word of its own; one that doesn't start the next
    /// clause still needs two.
    #[test]
    fn a_comma_after_the_cue_keeps_the_persons_one_word_ask() {
        set_writes_here(Some(true));
        set_asks_here(Some(true));
        let hello = ASKS_WRITE_TOML.replace("[\"send my test note\"]", "[\"Pebble Hello\"]");
        for line in [
            "Lamp, make a skill called pebble hello that says hello little pebble whenever I say, pebble hello.",
            "Lamp, make a skill that says hello when you hear: pebble hello",
            "Lamp, make a skill called pebble hello that says hello little pebble whenever I say pebble hello.",
        ] {
            assert!(asks_heard(&hello, line).is_ok(), "{line}");
        }
        assert!(asks_heard(&hello, "Lamp, when I say, and then pebble hello, say hello").is_err());
        // #8451, the first builder's P3 on #8469: the ask said alone after
        // a cue is theirs, though said first with more before it.
        assert!(
            asks_heard(
                &hello,
                "make a skill that waves when I say hi pebble hello, and also when I say pebble hello"
            )
            .is_ok()
        );
        set_asks_here(None);
        set_writes_here(None);
    }

    /// #8451, the first builder's call (b): an ask with one word of its
    /// own ("pebble hello", "hello" being said around an ask) passes the
    /// cap, and so the put-on's check of a skill already made with it, as
    /// long as `skill_named::ask_refused` passes it; with none of its own
    /// it is still refused. The two-word floor for asks the making model
    /// chose is held at the make, to the person's line.
    #[test]
    fn a_made_skills_ask_with_one_word_of_its_own_passes_the_cap_and_the_put_on() {
        set_writes_here(Some(true));
        set_asks_here(Some(true));
        let with = |asks: &str| ASKS_WRITE_TOML.replace("[\"send my test note\"]", asks);
        let hello = with("[\"pebble hello\"]");
        assert!(capped_with(&hello, false).is_ok());
        assert!(put_on_cap(&hello).is_ok());
        assert_eq!(
            made_asks(&toml::from_str(&hello).unwrap()).unwrap(),
            ["pebble hello"]
        );
        let none = with("[\"hello please\"]");
        assert_eq!(
            capped_with(&none, false).unwrap_err().0,
            format!(
                "its asks weren't kept: asks = [\"hello please\"]: \"hello please\": {}",
                crate::skill_named::ask_refused("hello please").unwrap()
            )
        );
        // #8451: a short answer as the only word of its own is refused at
        // the cap with its own rule; beside another word of its own, kept.
        for answer in ["yes please", "fine thanks", "cool thanks"] {
            let asks = format!("[\"{answer}\"]");
            assert_eq!(
                capped_with(&with(&asks), false).unwrap_err().0,
                format!(
                    "its asks weren't kept: asks = {asks}: \"{answer}\": {}",
                    crate::skill_named::REFUSED_ANSWER
                ),
                "{answer}"
            );
        }
        for kept in ["pebble hello", "great job pebble"] {
            let text = with(&format!("[\"{kept}\"]"));
            assert!(capped_with(&text, false).is_ok(), "{kept}");
            assert_eq!(
                made_asks(&toml::from_str(&text).unwrap()).unwrap(),
                [kept],
                "{kept}"
            );
        }
        assert_eq!(
            their_rule(&["fine".to_owned(), "thanks".to_owned()]),
            "a yes or a no is mine to answer"
        );
        // A skill added from a file keeps the two-word floor: no person's
        // line is there to hold it to.
        let added = "asks = [\"pebble hello\"]\nkind = \"installable\"\nversion = \"1.0.0\"\n\
                     tool = \"glow_back\"\n[permissions]\nlight = true\n[[do]]\n\
                     light = { colour = \"cyan\" }\n";
        assert_eq!(
            capped_added(added).unwrap_err().0,
            "its asks weren't kept: asks = [\"pebble hello\"]: \"pebble hello\": only 1 word of its \
             own, \"pebble\""
        );
        set_asks_here(None);
        set_writes_here(None);
    }

    /// #8451: before the check, an ask's ends are tidied (the ends trimmed,
    /// runs of spaces folded to one, a `.`, `!`, `?` or `,` at its start or
    /// end dropped) when the rest is the same words; punctuation inside
    /// still refuses, and asks already plain are byte for byte as they
    /// came.
    #[test]
    fn a_made_skills_asks_are_tidied_at_their_ends_only() {
        set_writes_here(Some(true));
        set_asks_here(Some(true));
        let with = |asks: &str| ASKS_WRITE_TOML.replace("[\"send my test note\"]", asks);
        for (written, kept) in [
            ("[\"pebble garden tune!\"]", "[\"pebble garden tune\"]"),
            ("[\" Pebble   garden tune. \"]", "[\"Pebble garden tune\"]"),
            ("[\"?pebble garden tune?!\"]", "[\"pebble garden tune\"]"),
            (
                "[\"pebble garden tune,\", \"my pebble song\"]",
                "[\"pebble garden tune\", \"my pebble song\"]",
            ),
        ] {
            let paced = paced(&with(written));
            assert_eq!(paced, with(kept), "{written}");
            assert!(capped_with(&paced, false).is_ok(), "{written}");
        }
        // Plain already, or nothing of words left: as it came.
        for asks in [
            "[\"pebble garden tune\"]",
            "[\"!?\"]",
            "[\"pebble, hello\"]",
        ] {
            assert_eq!(paced(&with(asks)), with(asks), "{asks}");
        }
        // Inside, still refused, with the rule.
        assert_eq!(
            capped_with(&paced(&with("[\"pebble, hello\"]")), false)
                .unwrap_err()
                .0,
            "its asks weren't kept: asks = [\"pebble, hello\"]: \"pebble, hello\": a \",\" in it"
        );
        // The row's own asks: its "!" tidied, then past the cap with one
        // word of its own ("hello" is said around an ask), the two-word
        // floor being the make's, held to the person's line there (#8451,
        // the first builder's call (b): `asks_heard`).
        let paced_hello = paced(&with("[\"pebble hello!\"]"));
        assert_eq!(paced_hello, with("[\"pebble hello\"]"));
        assert!(capped_with(&paced_hello, false).is_ok());
        set_asks_here(None);
        set_writes_here(None);
    }

    /// #7233 (the first builder's design point): a made skill's words that
    /// would also start another skill are refused at the make, with why:
    /// another's ask, or one holding another's name or function, on the
    /// lamp or in its tools file; the skill made again is no other; words
    /// of its own pass; off, nothing is looked at.
    #[test]
    fn a_made_skills_words_that_start_another_skill_are_refused_at_the_make() {
        let installed = std::env::temp_dir().join(format!("asks-taken-{}", std::process::id()));
        let booth = installed.join("photo-booth");
        fs::create_dir_all(&booth).unwrap();
        fs::write(
            booth.join("skill.toml"),
            "tool = \"photo_booth\"\nasks = [\"take a photo\"]\n",
        )
        .unwrap();
        fs::create_dir_all(installed.join("test-note")).unwrap();
        fs::write(
            installed.join(crate::tools::CATALOG_FILE),
            json!({
                "tools": [{"name": "paint_studio", "description": "x"}],
                "made_asks": {"desk-glow": ["cozy reading time"]},
            })
            .to_string(),
        )
        .unwrap();
        // The made skills' index: one kept and not on, one on (its folder
        // gives its words), one with no words.
        let kept = installed.join("made");
        fs::create_dir_all(&kept).unwrap();
        fs::write(
            kept.join(INDEX),
            json!([
                {"name": "evening-read", "sha256": "a", "asks": ["my evening read"], "not_on": "why"},
                {"name": "night-read", "sha256": "b", "asks": ["my night read"]},
                {"name": "old-glow", "sha256": "c", "asks": ["an old glow now"], "on": true},
                {"name": "quiet-glow", "sha256": "d"},
            ])
            .to_string(),
        )
        .unwrap();
        let with = |asks: &str| ASKS_WRITE_TOML.replace("[\"send my test note\"]", asks);
        set_asks_here(Some(false));
        assert_eq!(
            asks_taken(&installed, &kept, "test-note", &with("[\"take a photo\"]")),
            None
        );
        assert_eq!(
            asks_taken(
                &installed,
                &kept,
                "test-note",
                &with("[\"my evening read\"]")
            ),
            None
        );
        set_asks_here(Some(true));
        for (asks, other) in [
            ("[\"Take a photo\"]", "photo booth"),
            ("[\"start the photo booth\"]", "photo booth"),
            ("[\"my paint studio please\"]", "paint studio"),
            ("[\"cozy reading time\"]", "desk glow"),
            ("[\"my evening read\"]", "evening read"),
            ("[\"My night read\"]", "night read"),
        ] {
            let why = asks_taken(&installed, &kept, "test-note", &with(asks)).expect(asks);
            assert!(
                why.contains(&format!("start both test note and another skill, {other}"))
                    && why.ends_with("say other words for test note"),
                "{why}"
            );
        }
        assert_eq!(
            asks_taken(
                &installed,
                &kept,
                "test-note",
                &with("[\"an old glow now\"]")
            ),
            None,
            "an entry on is read from its folder"
        );
        assert_eq!(
            asks_taken(&installed, &kept, "test-note", ASKS_WRITE_TOML),
            None
        );
        for (name, asks) in [
            ("desk-glow", "[\"cozy reading time\"]"),
            ("evening-read", "[\"my evening read\"]"),
        ] {
            assert_eq!(
                asks_taken(&installed, &kept, name, &with(asks)),
                None,
                "{name}: the same skill made again"
            );
        }
        assert_eq!(
            ask_taken(&installed, &kept, "tea-tip", "my evening read").as_deref(),
            Some(
                "the words “my evening read” would start both tea tip and another skill, \
                 evening read, so neither would start; say other words for tea tip"
            )
        );
        set_asks_here(None);
        let _ = fs::remove_dir_all(&installed);
    }

    /// Whether the making model's rules carry a made skill's own words.
    fn system_rules_hold_asks() -> bool {
        brief("when I say send my test note, email me a test note")
            .unwrap()
            .contains("asks")
    }

    /// lamp-74ff, 11 Nov 09:48-09:50: "nod when I stand up", made from the
    /// app, failed all three repairs twice on a nod written with a `for`:
    /// that `for` is taken out, in any form it is written as one line or
    /// one entry, and a gesture beside a mood, which takes it, is not.
    #[test]
    fn a_made_gestures_for_is_tidied_and_a_moods_kept() {
        let stood = "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n";
        let nod = made_with(stood, "body = { gesture = \"nod\" }");
        for step in [
            "body = { gesture = \"nod\", for = \"2s\" }",
            "body = { for = \"2s\", gesture = \"nod\" }",
            "body = {gesture=\"nod\",for=\"2s\"}",
        ] {
            let tidy = tidied(&made_with(stood, step));
            assert_eq!(
                toml::from_str::<toml::Table>(&tidy).unwrap(),
                toml::from_str::<toml::Table>(&nod).unwrap(),
                "{step}"
            );
            assert!(!tidy.contains("for ="), "{tidy}");
        }
        assert_eq!(
            tidied(&made_with(
                stood,
                "body = { gesture = \"nod\", for = \"2s\" }"
            )),
            nod
        );
        // As a table of its own: its line.
        assert_eq!(
            tidied(&made_with(
                stood,
                "[do.body]\ngesture = \"nod\"\nfor = \"2s\""
            )),
            made_with(stood, "[do.body]\ngesture = \"nod\"")
        );
        // A mood takes its for, with a gesture or not: untouched.
        for step in [
            "body = { gesture = \"nod\", mood = \"reading\", for = \"1m\" }",
            "body = { mood = \"reading\", for = \"1m\" }",
            "body = { gesture = \"nod\" }",
        ] {
            let text = made_with(stood, step);
            assert_eq!(tidied(&text), text, "{step}");
        }
        // Written dotted: as it came, for the check to say why.
        let dotted = made_with(stood, "body.gesture = \"nod\"\nbody.for = \"2s\"");
        assert_eq!(tidied(&dotted), dotted);
        assert_eq!(tidied("not = toml = at all"), "not = toml = at all");
        // Paced, so checked and said, it nods.
        let paced_nod = paced(&made_with(
            stood,
            "body = { gesture = \"nod\", for = \"2s\" }",
        ));
        assert!(capped_with(&paced_nod, false).is_ok(), "{paced_nod}");
        assert!(
            plainly_with(&paced_nod, false)
                .unwrap()
                .starts_with("When someone sitting at the desk gets up, it nods"),
            "{paced_nod}"
        );
    }

    /// The same make's trigger: `room/stood_up` with a `for` or an
    /// `absent_for`, which a getting up never lasts. Both are taken out;
    /// a face's `absent_for`, which it counts, is not.
    #[test]
    fn a_made_getting_ups_for_and_absent_for_are_tidied() {
        let stood = "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n";
        let step = "body = { gesture = \"nod\" }";
        let nod = made_with(stood, step);
        for held in [
            "for = \"10s\"\n",
            "absent_for = \"1m\"\n",
            "for = \"10s\"\nabsent_for = \"1m\"\n",
        ] {
            let text = made_with(&format!("{stood}{held}"), step);
            assert!(plainly_with(&text, false).is_err(), "{held}");
            assert_eq!(tidied(&text), nod, "{held}");
            assert!(plainly_with(&paced(&text), false).is_ok(), "{held}");
        }
        let face = made_with(
            "topic = \"humans/faces/tracked\"\nwhen = \"appears\"\nabsent_for = \"5m\"\n",
            step,
        );
        assert_eq!(tidied(&face), face);
    }

    /// The same make's grant: `speak = true` with nothing said, which the
    /// cap refuses ("it asks for its voice but never says anything"), is
    /// taken out; beside a say, a hum or a read it is kept.
    #[test]
    fn a_made_skills_voice_asked_with_nothing_said_is_tidied() {
        let stood = "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n";
        let speaking = |step: &str| {
            made_with(stood, step).replace("body = true\n", "body = true\nspeak = true\n")
        };
        let nod = speaking("body = { gesture = \"nod\" }");
        assert!(capped_with(&nod, false).is_err());
        assert_eq!(
            tidied(&nod),
            made_with(stood, "body = { gesture = \"nod\" }")
        );
        assert!(capped_with(&paced(&nod), false).is_ok());
        for step in [
            "say = { text = \"Off you go.\" }",
            "cue = \"hum\"",
            "body = { gesture = \"nod\" }\n\n[[do]]\ncue = \"hum\"",
        ] {
            let text = speaking(step);
            assert_eq!(tidied(&text), text, "{step}");
        }
        let reads = nod.replace(
            "speak = true\n",
            "speak = true\nservices = { gmail = \"read\" }\n",
        );
        assert_eq!(tidied(&reads), reads);
        // All three at once, as lamp-74ff's model wrote them.
        let all = speaking("body = { gesture = \"nod\", for = \"2s\" }")
            .replace(stood, &format!("{stood}for = \"5s\"\n"));
        assert_eq!(
            tidied(&all),
            made_with(stood, "body = { gesture = \"nod\" }")
        );
    }

    /// lamp-9adf, 11 Nov 20:5x: "blink the light green twice when I
    /// arrive" was written as a pulse and an `out` step with a `for`, the
    /// blink's gap, which `lamp-skills` refuses; all three repairs failed.
    /// The gap is taken out whole and the pulse kept; an `out` alone, or
    /// with only `over` and `until`, is kept, and so is a gap with no lit
    /// step beside it, for the check to say why.
    #[test]
    fn a_made_blinks_gap_is_taken_out_and_a_plain_out_kept() {
        let face = "topic = \"humans/faces/tracked\"\n";
        let pulse = "light = { colour = \"green\", level = 3, for = \"2s\", pattern = { kind = \"pulse\" } }";
        let gap = "\n\n[[do]]\nlight = { out = true, for = \"500ms\" }";
        let blink = made_with(face, &format!("{pulse}{gap}"));
        let kept = made_with(face, pulse);
        assert!(blink_gapped(&blink) && !blink_gapped(&kept));
        assert_eq!(tidied(&blink), kept);
        // Twice over, as "twice" may be written: both gaps go.
        let twice = made_with(face, &format!("{pulse}{gap}\n\n[[do]]\n{pulse}{gap}"));
        assert_eq!(
            tidied(&twice),
            made_with(face, &format!("{pulse}\n\n[[do]]\n{pulse}"))
        );
        // The gap first, with a table of its own: taken out up to the pulse.
        let first = made_with(
            face,
            &format!("[do.light]\nout = true\nfor = \"1s\"\n\n[[do]]\n{pulse}"),
        );
        assert_eq!(tidied(&first), kept);
        // Paced, so checked and said, it pulses green.
        let paced_blink = paced(&blink);
        assert!(capped_with(&paced_blink, false).is_ok(), "{paced_blink}");
        assert!(!paced_blink.contains("out = true"), "{paced_blink}");
        // A plain out, with its fade or not, and a gap alone: untouched.
        for step in [
            format!("{pulse}\n\n[[do]]\nlight = {{ out = true }}"),
            format!(
                "{pulse}\n\n[[do]]\nlight = {{ out = true, over = \"30s\", until = \"ends\" }}"
            ),
            "light = { out = true, for = \"500ms\" }".to_owned(),
            "light = { out = true, for = \"500ms\" }\n\n[[do]]\ncue = \"hum\"".to_owned(),
        ] {
            let text = made_with(face, &step);
            assert!(!blink_gapped(&text), "{step}");
            assert_eq!(tidied(&text), text, "{step}");
        }
        // Written inline: as it came, for the check to say why.
        let inline = format!(
            "do = [{{ {pulse} }}, {{ light = {{ out = true, for = \"1s\" }} }}]\n{}",
            kept.replace(&format!("\n\n[[do]]\n{pulse}\n"), "\n")
        );
        assert!(blink_gapped(&inline), "{inline}");
        assert_eq!(tidied(&inline), inline);
    }

    /// A product lamp, 11 Nov, from the app: three repairs on
    /// [`HUM_DROPPED`], the model writing its hum back beside its say each
    /// time. A step that is only the hum, beside a say or another hum, is
    /// taken out, the say or the first hum kept, and the skill then passes
    /// the cap and is said; a lone hum, a hum sharing its step, or steps
    /// written inline stay as they came, for the check to say why.
    #[test]
    fn a_made_hum_beside_its_say_is_tidied() {
        let stood = "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n";
        let speaking = |step: &str| {
            made_with(stood, step).replace("body = true\n", "body = true\nspeak = true\n")
        };
        let say = "say = { text = \"Off you go.\" }";
        let hum = "cue = \"hum\"";
        let said = speaking(say);
        for text in [
            speaking(&format!("{say}\n\n[[do]]\n{hum}")),
            speaking(&format!("{hum}\n\n[[do]]\n{say}")),
            speaking(&format!("{hum}\n\n[[do]]\n{say}\n\n[[do]]\n{hum}")),
        ] {
            assert_eq!(capped_with(&text, false).unwrap_err().0, HUM_DROPPED);
            assert_eq!(tidied(&text), said, "{text}");
            assert!(capped_with(&paced(&text), false).is_ok(), "{text}");
            assert!(plainly_with(&paced(&text), false).is_ok(), "{text}");
        }
        // Two hums: the first kept.
        let twice = speaking(&format!("{hum}\n\n[[do]]\n{hum}"));
        assert_eq!(tidied(&twice), speaking(hum));
        // Beside a nod, a lone hum is the skill's one sound: kept.
        let nod = speaking(&format!("body = {{ gesture = \"nod\" }}\n\n[[do]]\n{hum}"));
        assert_eq!(tidied(&nod), nod);
        assert_eq!(tidied(&speaking(hum)), speaking(hum));
        // A hum sharing its step with a nod, beside a say: not a lone hum.
        let shared = speaking(&format!(
            "{say}\n\n[[do]]\n{hum}\nbody = {{ gesture = \"nod\" }}"
        ));
        assert_eq!(tidied(&shared), shared);
        assert_eq!(capped_with(&shared, false).unwrap_err().0, HUM_DROPPED);
        // Steps written inline: given back as they came.
        let inline = speaking(say)
            .replace(&format!("\n[[do]]\n{say}\n"), "")
            .replace(
                "version = \"1.0.0\"\n",
                &format!("version = \"1.0.0\"\ndo = [{{ {say} }}, {{ {hum} }}]\n"),
            );
        assert_eq!(capped_with(&inline, false).unwrap_err().0, HUM_DROPPED);
        assert_eq!(tidied(&inline), inline);
    }

    /// A body step [`plainly`] can't say is refused with how to write one,
    /// as `lamp-skills` takes it: a gesture with no for, a mood's for more
    /// than 0 and at most 2m.
    #[test]
    fn a_body_step_is_said_only_as_lamp_skills_takes_it() {
        let stood = "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n";
        for (step, keys) in [
            ("body = { gesture = \"nod\", for = \"2s\" }", "for, gesture"),
            ("body = { mood = \"reading\", for = \"3m\" }", "for, mood"),
            ("body = { mood = \"reading\", for = \"0s\" }", "for, mood"),
            ("body = { mood = \"reading\" }", "mood"),
        ] {
            let Err(Refused(why, Some(lines))) = plainly_with(&made_with(stood, step), false)
            else {
                panic!("{step}: said");
            };
            assert_eq!(why, UNSAID, "{step}");
            assert_eq!(
                lines,
                format!("{UNSAID_PART}[[do]] step 1, body ({keys}){BODY_PART}. {PLAIN_ONLY}"),
                "{step}"
            );
            assert!(lines.len() <= MOST_REPAIR_BYTES, "{}", lines.len());
        }
        assert!(
            plainly_with(
                &made_with(stood, "body = { mood = \"reading\", for = \"2m\" }"),
                false
            )
            .is_ok()
        );
    }

    /// lamp-9adf and lamp-74ff, 11 Nov 10:01: "say hello when I come back
    /// to my desk" written as one step with a gesture, a light of a colour
    /// the light hasn't and a fine say, the repair told only the say's form.
    /// Each kind is judged on its own: the colour is named with the
    /// light's list, the say isn't, and the step is told to be split.
    #[test]
    fn a_repair_is_told_the_part_of_a_step_that_failed() {
        let back = "topic = \"room/presence\"\nfield = \"someone\"\nequals = true\n\
                    when = \"appears\"\nabsent_for = \"5m\"\n";
        let step = "body = { gesture = \"greeting\" }\nlight = { colour = \"gold\", level = 3, \
                    for = \"20s\" }\nsay = { text = \"Welcome back!\" }";
        let Err(Refused(why, Some(lines))) = plainly_with(&made_with(back, step), false) else {
            panic!("said");
        };
        assert_eq!(why, UNSAID);
        assert!(
            lines.contains(
                ": colour is one of yellow, red, green, blue, cyan, purple, orange, pink, white, \
                 warm; one kind a [[do]] step"
            ),
            "{lines}"
        );
        assert!(!lines.contains(SAY_TEXT_PART), "{lines}");
        assert!(lines.len() <= MOST_REPAIR_BYTES, "{}", lines.len());
        assert!(hinted_first(&lines));
        // Every kind fine, but together: told only to split them.
        let together = step.replace("\"gold\"", "\"warm\"");
        let Err(Refused(_, Some(lines))) = plainly_with(&made_with(back, &together), false) else {
            panic!("said");
        };
        assert!(
            lines.contains(&format!("say (text){ONE_KIND_PART}. ")),
            "{lines}"
        );
        // One step a kind: said.
        let apart = together
            .replace("\nlight", "\n\n[[do]]\nlight")
            .replace("\nsay", "\n\n[[do]]\nsay");
        assert!(
            plainly_with(&made_with(back, &apart), false).is_ok(),
            "{apart}"
        );
        // A light alone of a colour it hasn't, or a level past 5: refused,
        // the colour named.
        for light in [
            "light = { colour = \"gold\" }",
            "light = { colour = \"warm\", level = 9 }",
        ] {
            let Err(Refused(_, Some(lines))) = plainly_with(&made_with(back, light), false) else {
                panic!("{light}: said");
            };
            assert!(lines.contains("[[do]] step 1, light ("), "{lines}");
        }
        let Err(Refused(_, Some(lines))) =
            plainly_with(&made_with(back, "light = { colour = \"gold\" }"), false)
        else {
            panic!("said");
        };
        assert!(
            lines.contains(&format!("light (colour){}. ", colour_part())),
            "{lines}"
        );
        // A bad say alone is still told the say's form.
        let Err(Refused(_, Some(lines))) = plainly_with(&made_with(back, "say = \"hello\""), false)
        else {
            panic!("said");
        };
        assert!(lines.contains(&format!("say{SAY_TEXT_PART}. ")), "{lines}");
    }

    /// The same make's trigger, on the desk's presence: a `for` of nothing
    /// is taken out, on any trigger, as `lamp-skills` reads it as none; a
    /// `for` that holds is kept; one in words is refused with its form.
    #[test]
    fn a_triggers_for_of_nothing_is_tidied_and_one_that_holds_kept() {
        let come = "topic = \"room/presence\"\nfield = \"someone\"\nequals = true\n";
        let step = "body = { gesture = \"greeting\" }";
        let plain = made_with(come, step);
        for nothing in ["for = \"0s\"\n", "for = \"0m\"\n", "for = \"0ms\"\n"] {
            let text = made_with(&format!("{come}{nothing}"), step);
            assert!(plainly_with(&text, false).is_err(), "{nothing}");
            assert_eq!(tidied(&text), plain, "{nothing}");
        }
        let face = "topic = \"humans/faces/tracked\"\nwhen = \"appears\"\n";
        assert_eq!(
            tidied(&made_with(&format!("{face}absent_for = \"0s\"\n"), step)),
            made_with(face, step)
        );
        let held = made_with(&format!("{come}for = \"5s\"\n"), step);
        assert_eq!(tidied(&held), held);
        let words = made_with(&format!("{come}for = \"5 seconds\"\n"), step);
        assert_eq!(tidied(&words), words);
        let Err(Refused(_, Some(lines))) = plainly_with(&words, false) else {
            panic!("said");
        };
        assert!(
            lines.contains("room/presence, its for, like \"5m\": s, m or h, above 0"),
            "{lines}"
        );
        assert!(lines.len() <= MOST_REPAIR_BYTES, "{}", lines.len());
    }

    /// lamp-0c89, 11 Nov 10:35: "nod when I stand up" written with a
    /// `when` lamp-skills doesn't know on its `room/stood_up` trigger. It
    /// is taken out, so the nod is said; a known one stays, and on a topic
    /// whose `when` means something the repair is told the ones it may be.
    #[test]
    fn a_getting_ups_unknown_when_is_tidied_and_another_topics_named() {
        let stood = "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n";
        let step = "body = { gesture = \"nod\" }";
        let nod = made_with(stood, step);
        for when in ["when = \"stands\"\n", "when = \"up\"\n", "when = 1\n"] {
            let text = made_with(&format!("{stood}{when}"), step);
            assert!(plainly_with(&text, false).is_err(), "{when}");
            assert_eq!(tidied(&text), nod, "{when}");
            assert!(plainly_with(&paced(&text), false).is_ok(), "{when}");
        }
        let known = made_with(&format!("{stood}when = \"appears\"\n"), step);
        assert_eq!(tidied(&known), known);
        let presence = made_with(
            "topic = \"room/presence\"\nfield = \"someone\"\nequals = true\nwhen = \"arrives\"\n",
            step,
        );
        assert_eq!(tidied(&presence), presence);
        let Err(Refused(_, Some(lines))) = plainly_with(&presence, false) else {
            panic!("refused with lines");
        };
        assert!(
            lines.contains("its when, which is \"appears\", \"present\" or left out"),
            "{lines}"
        );
    }

    /// A folder of installed skills, `name` among them: the lamp's own
    /// (`made` false) or one made here, with `toml`.
    fn installed_skill(installed: &Path, name: &str, made: bool, toml: &str) {
        let folder = installed.join(name);
        fs::create_dir_all(&folder).unwrap();
        let mark = if made { "made: here\n" } else { "" };
        fs::write(
            folder.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: d\n{mark}---\nbody\n"),
        )
        .unwrap();
        fs::write(folder.join("skill.toml"), toml).unwrap();
    }

    fn name_keeping(dir: &Path) -> Keeping {
        Keeping {
            directory: dir.join("made"),
            program: dir.join("no-such-program"),
            manage: dir.join("manage.sock"),
            installed: dir.join("skills"),
        }
    }

    /// The owner, 11 Nov: a factory reset keeps the lamp's own skills, so
    /// "say hello when I come back", named welcome-back, failed every time.
    /// A name the lamp's own skill has gets the first free one; a pushed
    /// one's is taken too; a long name is cut to fit with its number.
    #[test]
    fn a_built_in_skills_name_gets_the_first_free_one() {
        let dir = scratch("made-name-free");
        let keeping = name_keeping(&dir);
        let installed = &keeping.installed;
        installed_skill(installed, "welcome-back", false, "kind = \"core\"\n");
        let free = |name: &str, most| free_name(&keeping, installed, name, TOML, most);
        assert_eq!(free("evening-dim", 64).unwrap(), "evening-dim");
        assert_eq!(free("welcome-back", 64).unwrap(), "welcome-back-2");
        installed_skill(installed, "welcome-back-2", false, "kind = \"core\"\n");
        fs::create_dir_all(pushed(installed).join("welcome-back-3")).unwrap();
        assert_eq!(free("welcome-back", 64).unwrap(), "welcome-back-4");
        let long = format!("{}-ab", "a".repeat(60));
        installed_skill(installed, &long, false, "kind = \"core\"\n");
        let cut = free(&long, 64).unwrap();
        assert_eq!(cut, format!("{}-a-2", "a".repeat(60)));
        assert!(cut.len() <= 64);
        // A written skill's cap, its stem's trailing dash dropped.
        let written = format!("{}-b", "w".repeat(37));
        installed_skill(installed, &written, false, "kind = \"core\"\n");
        let cut = free(&written, MOST_WRITTEN_NAME_BYTES).unwrap();
        assert_eq!(cut, format!("{}-2", "w".repeat(37)));
        // The card says the new name.
        let card = "---\nname: welcome-back\ndescription: \"d\"\nmade: here\n---\nname: body\n";
        assert_eq!(
            renamed_card(card, "welcome-back-2"),
            "---\nname: welcome-back-2\ndescription: \"d\"\nmade: here\n---\nname: body\n"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// #7911 (lamp-9adf, 19 Nov 12:46): "make a skill called evening rate"
    /// was kept as the model's `nightly-dollar-rate`, and "change evening
    /// rate" then found none. A name the person gave is the made skill's,
    /// written as a kept skill's name is, on its card too; one taken gets
    /// the first free number, as before; with none given, or one that
    /// gives no skill's name, the model's own name stands.
    #[test]
    fn a_name_the_person_gave_is_the_made_skills_and_none_keeps_the_models() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("made-given-name");
        let program = dir.join("pack");
        fs::write(
            &program,
            "#!/bin/sh\nname=$(basename \"$4\")\ncat \"$4/SKILL.md\" > \"$3/$name-1.0.0.tar\"\nexit 0\n",
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let keeping = Keeping {
            directory: dir.join("made"),
            program,
            manage: dir.join("manage.sock"),
            installed: dir.join("skills"),
        };
        let card = CARD.replace("name: evening-dim", "name: nightly-dollar-rate");
        let made = |named: Option<&str>, from: &str| {
            let asked = Asked {
                request: "dim the light a shade at 10 pm",
                named,
                ..Asked::default()
            };
            let made = keep_asked(&answer(TOML, &card), false, from, &keeping, &asked).unwrap();
            let packed = fs::read_to_string(&made.package).unwrap();
            (made.name, packed)
        };
        let (name, packed) = made(Some("Evening rate"), "local:given:1");
        assert_eq!(name, "evening-rate");
        assert!(packed.contains("\nname: evening-rate\n"), "{packed}");
        assert!(!packed.contains("nightly-dollar-rate"), "{packed}");
        // "my … skill" around it, as a kept skill's name is asked for (one
        // kept and not on gives way to the newer one, as before).
        assert_eq!(
            made(Some("my evening rate skill"), "local:given:2").0,
            "evening-rate"
        );
        // Taken on the lamp: the first free one, as before.
        installed_skill(
            &keeping.installed,
            "evening-glow",
            false,
            "kind = \"core\"\n",
        );
        assert_eq!(
            made(Some("evening glow"), "local:given:3").0,
            "evening-glow-2"
        );
        // None given, or words that give no skill's name: the model's.
        assert_eq!(made(None, "local:given:4").0, "nightly-dollar-rate");
        assert_eq!(made(Some(" ?! "), "local:given:5").0, "nightly-dollar-rate");
        assert_eq!(
            given_name("Evening rate", 64).as_deref(),
            Some("evening-rate")
        );
        assert_eq!(given_name("skill two", 64).as_deref(), Some("skill-two"));
        assert_eq!(given_name("tỷ giá", 64), None);
        assert_eq!(given_name("9 pm rate", 64), None);
        assert_eq!(given_name(&"long ".repeat(20), 40).unwrap().len(), 39);
        let _ = fs::remove_dir_all(&dir);
    }

    /// The person's own made skill, on the lamp with the same skill.toml,
    /// is never made twice: "You already have that skill", said and shown
    /// as it is. Another made skill of that name, other words, gets `-2`;
    /// one kept and not on gives way, as before.
    #[test]
    fn the_persons_own_same_skill_is_already_had_and_another_gets_a_number() {
        let dir = scratch("made-name-own");
        let keeping = name_keeping(&dir);
        let installed = &keeping.installed;
        installed_skill(installed, "evening-dim", true, TOML);
        let free = |toml: &str| free_name(&keeping, installed, "evening-dim", toml, 64);
        let Err(Refused(why, None)) = free(TOML) else {
            panic!("already had");
        };
        assert_eq!(why, "You already have that skill: evening dim. It's on.");
        assert_eq!(plain_reason(&why), why);
        assert_eq!(not_made_line(&why), why);
        let other = TOML.replace("dim = 1", "dim = 2");
        assert_eq!(free(&other).unwrap(), "evening-dim-2");
        // The lamp's own of that name and the same words is no made one.
        installed_skill(installed, "light-out", false, TOML);
        assert_eq!(
            free_name(&keeping, installed, "light-out", TOML, 64).unwrap(),
            "light-out-2"
        );
        // Kept here and on, by its skill.toml's SHA-256 alone.
        fs::create_dir_all(&keeping.directory).unwrap();
        let sha = hex(&Sha256::digest(other.as_bytes()));
        let entries = vec![
            json!({"name": "bedtime", "sha256": "c".repeat(64), "on": true, "toml_sha256": sha}),
            json!({"name": "unused", "on": false, "toml_sha256": sha}),
        ];
        write_index(&keeping.directory, &entries).unwrap();
        // On the lamp as it went on (#7100), a folder with no card.
        fs::create_dir_all(installed.join("bedtime")).unwrap();
        fs::write(
            installed.join("bedtime").join(".package.json"),
            json!({"sha256": "c".repeat(64)}).to_string(),
        )
        .unwrap();
        let Err(Refused(why, None)) = free_name(&keeping, installed, "bedtime", &other, 64) else {
            panic!("already had");
        };
        assert!(why.starts_with(ALREADY_HAVE), "{why}");
        assert_eq!(
            free_name(&keeping, installed, "bedtime", TOML, 64).unwrap(),
            "bedtime-2"
        );
        assert_eq!(
            free_name(&keeping, installed, "unused", TOML, 64).unwrap(),
            "unused"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// #7100: `lamp-skills remove` takes a made skill's folder off the
    /// lamp and says nothing to the index. A new make of its name keeps
    /// the name, and read-back no longer names it; one still in its folder
    /// as it went on stays on, its name taken.
    #[test]
    fn a_made_skill_removed_by_lamp_skills_frees_its_name_and_is_not_read_back() {
        let dir = scratch("made-name-removed");
        let keeping = name_keeping(&dir);
        let installed = &keeping.installed;
        let went_on = |name: &str, sha256: &str| {
            fs::create_dir_all(installed.join(name)).unwrap();
            fs::write(
                installed.join(name).join(".package.json"),
                json!({"sha256": sha256}).to_string(),
            )
            .unwrap();
        };
        let (dim, out) = ("a".repeat(64), "b".repeat(64));
        fs::create_dir_all(&keeping.directory).unwrap();
        let entries = vec![
            json!({"name": "evening-dim", "sha256": dim, "on": true}),
            json!({"name": "light-out", "sha256": out, "on": true}),
        ];
        write_index(&keeping.directory, &entries).unwrap();
        went_on("evening-dim", &dim);
        went_on("light-out", &out);
        let free = |name: &str| free_name(&keeping, installed, name, TOML, 64).unwrap();
        assert_eq!(free("evening-dim"), "evening-dim-2");
        // `lamp-skills remove evening-dim`.
        fs::remove_dir_all(installed.join("evening-dim")).unwrap();
        assert_eq!(free("evening-dim"), "evening-dim");
        assert_eq!(free("light-out"), "light-out-2");
        assert_eq!(kept_on_names(&keeping.directory), ["light-out"]);
        // Read-back, the index as it was before any make.
        write_index(&keeping.directory, &entries).unwrap();
        assert_eq!(
            crate::make_skill_local::read_back_names(&keeping),
            ["light-out"]
        );
        assert_eq!(names(&keeping.directory), ["light-out"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// The owner, 11 Nov: makes failed "with reasons nobody understands".
    /// Every reason the lamp's own check gives is said in everyday words:
    /// none says the check's internals, and each mapped reason has its line.
    /// The model's own `cannot:` sentence is said as it is.
    #[test]
    fn a_failed_make_is_told_in_plain_words() {
        let internal = [
            UNSAID.to_owned(),
            NOT_PASSED.to_owned(),
            NOT_READABLE.to_owned(),
            NOT_A_SKILLS_FORM.to_owned(),
            SAY_NOT_TEXT.to_owned(),
            HUM_DROPPED.to_owned(),
            WRITE_NOT_FIXED.to_owned(),
            WRITTEN_UNSAID.to_owned(),
            EXAMPLE_GIVEN_BACK_WHY.to_owned(),
            VOICE_NOT_ASKED.to_owned(),
            "Can't be said plainly: [[do]] step 1, body (gesture, for)".to_owned(),
            "trigger topic room/stood_up, its when".to_owned(),
            "not packed: lamp-skills refused skill.toml".to_owned(),
        ];
        let forbidden = [
            "[[",
            "toml",
            "plainly",
            "packed",
            "kept",
            "lamp-skills",
            "room/",
            "/",
            "=",
        ];
        for why in &internal {
            let line = not_made_line(&plain_reason(why));
            assert_eq!(line, NOT_MADE_TRY, "{why}");
        }
        for why in [NOT_KEPT_HERE, NOT_CHECKED, NOT_CHECKED_IN_TIME] {
            assert_eq!(not_made_line(&plain_reason(why)), NOT_KEPT_TRY, "{why}");
        }
        let cant = cant_yet("sending a message or writing to a linked service");
        assert_eq!(
            not_made_line(&plain_reason(&cant)),
            "I can't do that yet: sending a message or writing to a linked service."
        );
        assert_eq!(
            not_made_line(&plain_reason(MODEL_SILENT)),
            "I couldn't make that: the lamp's model didn't answer."
        );
        // The model's own words, never mapped where it said `cannot:`.
        assert_eq!(
            not_made_line("A skill can't hear words; ask for one that runs when you sit down."),
            "I couldn't make that: A skill can't hear words; ask for one that runs when you sit \
             down."
        );
        let mut lines: Vec<String> = internal
            .iter()
            .chain([NOT_KEPT_HERE.to_owned(), MODEL_CUT_OFF.to_owned()].iter())
            .map(|why| not_made_line(&plain_reason(why)))
            .collect();
        lines.push(not_made_line(&plain_reason(&cant)));
        lines.push(already_have_line("welcome-back-2"));
        for line in &lines {
            for word in forbidden {
                assert!(!line.contains(word), "{line:?} says {word:?}");
            }
        }
    }

    /// App Only's P2 on #6249: "nod when I've been up 10 minutes" written
    /// with a `for` on its getting up, which a getting up never lasts. It
    /// is taken out and the say-back says so; one of nothing is taken out
    /// without a word.
    #[test]
    fn a_getting_ups_wait_taken_out_is_said() {
        let stood = "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\n";
        let step = "body = { gesture = \"nod\" }";
        let held = made_with(&format!("{stood}for = \"10m\"\n"), step);
        assert_eq!(dropped_wait(&held).as_deref(), Some("10 minutes"));
        assert_eq!(dropped_wait(&tidied(&held)), None);
        assert_eq!(
            cant_wait("10 minutes"),
            "It can't wait 10 minutes for that: it runs each time someone gets up."
        );
        let absent = made_with(&format!("{stood}absent_for = \"1m\"\n"), step);
        assert_eq!(dropped_wait(&absent).as_deref(), Some("a minute"));
        for nothing in ["for = \"0s\"\n", "absent_for = \"0m\"\n"] {
            let text = made_with(&format!("{stood}{nothing}"), step);
            assert_eq!(dropped_wait(&text), None, "{nothing}");
        }
        let face = made_with("topic = \"humans/faces/tracked\"\nfor = \"10m\"\n", step);
        assert_eq!(dropped_wait(&face), None);
    }

    /// A made skill with code of its own (#6307): a photo booth when
    /// someone comes to the desk.
    const CODE_TOML: &str = r#"kind = "installable"
version = "1.0.0"
grants = ["camera", "light"]

[permissions]
topics = ["room/presence"]

[trigger]
topic = "room/presence"
field = "someone"
equals = true
for = "5s"
cooldown = "1h"
rearm = "ends"

[ask]
policy = "nudge"

[[do]]
task = { task = "take a photo and send it to the app", run = "scripts/main.py" }
"#;

    const CODE_CARD: &str = "---\nname: photo-booth\ndescription: Takes a photo when I sit down.\n---\n\n# Photo booth\n";

    const MAIN_PY: &str = "from lamp import Lamp\n\nlamp = Lamp.local()\nlamp.camera.capture()\n";

    /// An answer with its two files and `scripts`, each `(path, text)`.
    fn code_answer(toml: &str, scripts: &[(&str, &str)]) -> String {
        let mut answer = answer(toml, CODE_CARD);
        for (path, text) in scripts {
            answer.push_str(&format!("\n```{path}\n{text}```\n"));
        }
        answer
    }

    /// Every plain string const outside the tests (the lines said, kept and
    /// shown) has single spaces: a run of spaces, as `CODE_BY_VOICE` once
    /// had, is said and shown as written (the Reviewer-lead's P2b on #6355).
    #[test]
    fn no_said_line_has_a_run_of_spaces() {
        let source = include_str!("made_skill.rs");
        let body = source.split("\n#[cfg(test)]\nmod tests {").next().unwrap();
        let mut checked = 0;
        for (at, _) in body.match_indices("const ") {
            let rest = &body[at..];
            let Some(eq) = rest.find(": &str =") else {
                continue;
            };
            let value = rest[eq + ": &str =".len()..].trim_start();
            if !value.starts_with('"') || rest[..eq].contains('\n') {
                continue;
            }
            let end = value[1..].find("\";").expect("a closed literal") + 1;
            // A `\` line end drops the next line's leading spaces.
            let text = value[1..end]
                .split("\\\n")
                .map(str::trim_start)
                .collect::<String>();
            assert!(!text.contains("  "), "{}", &rest[..eq]);
            checked += 1;
        }
        assert!(checked > 50, "{checked}");
    }

    /// #7901, the settled design: with `LAMP_TASK_NET_GATEWAY` on, a made
    /// skill's own code granted `net` beside the camera, `look`, the
    /// microphone or the skill's own notes is kept at the check, as `net`
    /// alone or beside `speak` is: a made skill's declared grants are all
    /// on, nothing refused beside `net`.
    #[test]
    fn with_gateway_net_code_granted_net_beside_the_camera_or_notes_is_kept() {
        set_scripts_here(Some(true));
        crate::skill_task_yes::set_net_here(Some(true));
        crate::skill_task_yes::set_gateway_net_here(Some(true));
        let with = |grants: &str| CODE_TOML.replace(r#"grants = ["camera", "light"]"#, grants);
        for grants in [
            r#"grants = ["net", "speak"]"#,
            r#"grants = ["net", "speak", "notes"]"#,
            r#"grants = ["net", "speak", "camera"]"#,
            r#"grants = ["net", "speak", "look"]"#,
            r#"grants = ["net", "speak", "microphone"]"#,
            r#"grants = ["net", "camera", "notes"]"#,
        ] {
            let kept = put_on_cap(&with(grants));
            assert!(kept.is_ok(), "{grants}: {:?}", kept.err());
        }
        crate::skill_task_yes::set_gateway_net_here(None);
        crate::skill_task_yes::set_net_here(None);
        set_scripts_here(None);
    }

    /// The manage helper holds a made package's code again as it puts it on
    /// (the Reviewer-lead's P3 on #6355): within its count, sizes and
    /// endings, with its switch, and its task step's file among it.
    #[test]
    fn a_packages_code_is_held_again_as_it_goes_on() {
        set_scripts_here(Some(true));
        let (_, uses) = put_on_cap(CODE_TOML).unwrap();
        let held = |files: &[(&str, &str)]| {
            let two = [("skill.toml", CODE_TOML), ("SKILL.md", CODE_CARD)];
            let all = two
                .iter()
                .chain(files)
                .map(|(path, text)| (*path, text.as_bytes()));
            put_on_scripts(CODE_TOML, &uses, all).map_err(|refused| refused.0)
        };
        let main = ("scripts/main.py", MAIN_PY);
        assert_eq!(held(&[main]), Ok(()));
        assert_eq!(held(&[main, ("scripts/notes.md", "hi\n")]), Ok(()));
        let big = "x".repeat(MOST_SCRIPT_BYTES + 1);
        let half = "x".repeat(MOST_SCRIPTS_BYTES / 2);
        let cases: [&[(&str, &str)]; 9] = [
            &[],
            &[("scripts/other.py", MAIN_PY)],
            &[main, ("scripts/run.sh", "ls\n")],
            &[main, ("scripts/.hidden.py", "x\n")],
            &[main, ("elsewhere.py", "x\n")],
            &[main, ("scripts/a.txt", "\u{1b}[2J")],
            &[main, ("scripts/big.txt", &big)],
            &[main, ("scripts/a.txt", &half), ("scripts/b.txt", &half)],
            &[
                main,
                ("scripts/a.txt", "a"),
                ("scripts/b.txt", "b"),
                ("scripts/c.txt", "c"),
                ("scripts/d.txt", "d"),
            ],
        ];
        for files in cases {
            assert_eq!(held(files), Err(SCRIPTS_NOT_HELD.to_owned()), "{files:?}");
        }
        // Not text at all.
        let two = [
            ("skill.toml", CODE_TOML.as_bytes()),
            ("scripts/main.py", &[0xff, 0xfe][..]),
        ];
        assert!(put_on_scripts(CODE_TOML, &uses, two).is_err());
        set_scripts_here(Some(false));
        assert_eq!(held(&[main]), Err(cant_yet(CODE_OF_ITS_OWN)));
        set_scripts_here(None);
    }

    /// Off (#6307): a `scripts/` file in the answer, a `task` step or a
    /// `grants` list is what the lamp can't do yet, never repaired; the
    /// brief never offers code.
    #[test]
    fn code_is_refused_and_never_offered_with_its_switch_off() {
        set_scripts_here(Some(false));
        let cant = Refused(cant_yet(CODE_OF_ITS_OWN), None);
        assert_eq!(
            files(&code_answer(TOML, &[("scripts/main.py", MAIN_PY)])).unwrap_err(),
            cant
        );
        assert_eq!(capped_with(CODE_TOML, false).unwrap_err(), cant);
        let grants_only = TOML.replace(
            "version = \"1.0.0\"\n",
            "version = \"1.0.0\"\ngrants = []\n",
        );
        assert_eq!(capped_with(&grants_only, false).unwrap_err(), cant);
        assert_eq!(plainly(CODE_TOML).unwrap_err(), cant);
        assert_eq!(
            not_made_line(&cant.0),
            "I can't do that yet: running code of its own."
        );
        let brief = brief("make me a photo booth").unwrap();
        assert!(!brief.contains("code"), "{brief}");
        // Its two files alone are taken as before.
        assert!(files(&answer(TOML, CARD)).unwrap().scripts.is_empty());
        set_scripts_here(None);
    }

    /// On (#6307): its code is taken within its bounds, and refused past
    /// them with lines for a repair: at most four files, each a plain-text
    /// file under scripts/ of a kind it may be, 8 KiB each and 16 KiB in
    /// all; run by one task step alone, naming a .py file it wrote; its
    /// grants only the lamp's, never `skills`, and no write beside it.
    #[test]
    fn code_is_taken_within_its_bounds_and_refused_past_them() {
        set_scripts_here(Some(true));
        let taken = files(&code_answer(
            CODE_TOML,
            &[
                ("scripts/main.py", MAIN_PY),
                ("scripts/data/frame.json", "{}\n"),
            ],
        ))
        .unwrap();
        assert_eq!(
            taken.scripts,
            [
                ("scripts/main.py".to_owned(), MAIN_PY.to_owned()),
                ("scripts/data/frame.json".to_owned(), "{}\n".to_owned())
            ]
        );
        let refused_for_form = |scripts: &[(&str, &str)]| {
            let refused = files(&code_answer(CODE_TOML, scripts)).unwrap_err();
            assert_eq!(refused.0, SCRIPTS_NOT_HELD, "{scripts:?}");
            assert!(refused.1.unwrap().contains(SCRIPTS_ONLY), "{scripts:?}");
        };
        for path in [
            "scripts/../main.py",
            "scripts/.main.py",
            "scripts/a/b/main.py",
            "scripts/main.sh",
            "scripts/main",
            "scripts/",
        ] {
            refused_for_form(&[(path, MAIN_PY)]);
        }
        refused_for_form(&[("scripts/main.py", "print('\u{7}')\n")]);
        refused_for_form(&[("scripts/main.py", "x = 1 # \u{202E}evil\n")]);
        let five: Vec<String> = (0..5).map(|n| format!("scripts/f{n}.py")).collect();
        let five: Vec<(&str, &str)> = five.iter().map(|path| (path.as_str(), "x = 1\n")).collect();
        refused_for_form(&five);
        let big = "x = 1\n".repeat(1_200);
        refused_for_form(&[
            ("scripts/a.py", &big),
            ("scripts/b.py", &big),
            ("scripts/c.py", &big),
        ]);
        assert!(
            files(&code_answer(
                CODE_TOML,
                &[("scripts/main.py", MAIN_PY), ("scripts/main.py", MAIN_PY)]
            ))
            .is_err()
        );
        // The cap: what its code may use, said by name.
        let (_, uses) = capped_with(CODE_TOML, false).unwrap();
        assert!(uses.code);
        assert_eq!(uses.grants, ["camera", "light"]);
        assert_eq!(Uses::of_json(&uses.json()), uses);
        assert!(
            uses.spoken()
                .contains("code of its own that may use the camera and its light"),
            "{}",
            uses.spoken()
        );
        let refused = |toml: &str| capped_with(toml, false).unwrap_err();
        let unknown = refused(&CODE_TOML.replace("\"light\"]", "\"root\"]"));
        assert_eq!(unknown.0, SCRIPTS_NOT_HELD);
        assert!(unknown.1.unwrap().contains("Grants are only body, light"));
        assert_eq!(
            refused(&CODE_TOML.replace("\"light\"]", "\"skills\"]")),
            Refused(cant_yet("code that puts other skills on the lamp"), None)
        );
        let twice = format!(
            "{CODE_TOML}\n[[do]]\ntask = {{ task = \"again\", run = \"scripts/main.py\" }}\n"
        );
        assert_eq!(refused(&twice).0, SCRIPTS_NOT_HELD);
        for (from, to) in [
            ("run = \"scripts/main.py\"", "run = \"scripts/main.json\""),
            ("run = \"scripts/main.py\"", "run = \"/usr/bin/python3\""),
            (
                "run = \"scripts/main.py\"",
                "run = \"scripts/main.py\", env = \"x\"",
            ),
            (
                "task = \"take a photo and send it to the app\"",
                "task = \"\"",
            ),
            ("grants = [\"camera\", \"light\"]", "grants = \"camera\""),
        ] {
            assert_eq!(
                refused(&CODE_TOML.replace(from, to)).0,
                SCRIPTS_NOT_HELD,
                "{to}"
            );
        }
        set_writes_here(Some(true));
        let sends = CODE_TOML.replace(
            "topics = [\"room/presence\"]",
            "topics = [\"room/presence\"]\nservices = { gmail = \"write\" }",
        );
        assert!(refused(&sends).0.starts_with(CANT_YET));
        set_writes_here(None);
        // No grants at all is none: its code may use nothing of the lamp's.
        let none = CODE_TOML.replace("grants = [\"camera\", \"light\"]\n", "");
        assert!(capped_with(&none, false).unwrap().1.grants.is_empty());
        set_scripts_here(None);
    }

    /// A `scripts/` fence begins a block of its own, even inside an open
    /// `SKILL.md`, its path kept as written: so with the switch off it is
    /// refused, never kept as the card's words; on, it is a file of code.
    #[test]
    fn a_scripts_fence_is_its_own_block_as_written() {
        let open_card = format!(
            "```skill.toml\n{CODE_TOML}```\n```SKILL.md\n{CODE_CARD}\
             ```scripts/Main.py\n{MAIN_PY}```\n"
        );
        set_scripts_here(Some(false));
        assert_eq!(
            files(&open_card).unwrap_err(),
            Refused(cant_yet(CODE_OF_ITS_OWN), None)
        );
        set_scripts_here(Some(true));
        let taken = files(&open_card).unwrap();
        assert_eq!(taken.card, CODE_CARD);
        assert_eq!(
            taken.scripts,
            vec![("scripts/Main.py".to_owned(), MAIN_PY.to_owned())]
        );
        set_scripts_here(None);
    }

    /// A made skill's code's grants are a `do.task`'s (#6305), name for
    /// name in order, and never the one a script never holds.
    #[test]
    fn code_grants_are_a_tasks_grants() {
        let names = |grants: &[(&str, &str)]| -> Vec<String> {
            grants.iter().map(|(name, _)| (*name).to_owned()).collect()
        };
        assert_eq!(names(&GRANTS), names(&crate::skill_task_yes::GRANTS));
        assert_eq!(SKILLS_GRANT.0, crate::skill_task_yes::NEVER);
    }

    /// #8157: a made skill's `run` step (`run = "scripts/main.py"`, its
    /// script doing the whole job) is code as a `task` step is: held, its
    /// grants kept, its script matched to the files written, and read back
    /// plainly, "runs its own script", and what its code may use.
    #[test]
    fn a_run_step_is_held_and_read_back_as_a_task_step_is() {
        set_scripts_here(Some(true));
        let run = CODE_TOML.replace(
            "task = { task = \"take a photo and send it to the app\", run = \"scripts/main.py\" }",
            "run = \"scripts/main.py\"",
        );
        assert!(run.contains("\nrun = \"scripts/main.py\"\n"), "{run}");
        let uses = capped_with(&run, false).unwrap().1;
        assert!(uses.code);
        assert_eq!(uses.grants, ["camera", "light"]);
        assert_eq!(task_run(&run).as_deref(), Some("scripts/main.py"));
        let files = |script: &str| Files {
            toml: run.clone(),
            card: CODE_CARD.to_owned(),
            left_out: None,
            scripts: vec![(script.to_owned(), MAIN_PY.to_owned())],
            shows: Vec::new(),
        };
        assert!(code_matches(&files("scripts/main.py"), &uses).is_ok());
        assert!(code_matches(&files("scripts/other.py"), &uses).is_err());
        let said = plainly(&mannered(&run)).unwrap();
        for part in [
            "it runs its own script",
            "The lamp's model wrote its code, and that code may use the camera and its light.",
        ] {
            assert!(said.contains(part), "{part}: {said}");
        }
        assert!(said.ends_with(RUNS_AFTER_YES), "{said}");
        // A run that is no script under scripts/, or beside another kind,
        // is refused as a task's would be.
        for bad in [
            run.replace("run = \"scripts/main.py\"", "run = \"main.sh\""),
            run.replace(
                "run = \"scripts/main.py\"",
                "run = \"scripts/main.py\"\nsay = \"Hi.\"",
            ),
        ] {
            assert!(capped_with(&bad, false).is_err(), "{bad}");
        }
        // Off, code of its own is what the lamp can't do yet.
        set_scripts_here(Some(false));
        assert!(capped_with(&run, false).is_err());
        set_scripts_here(None);
    }

    /// On (#6307): the say-back says that it runs its own code and what
    /// for, that the lamp's model wrote it, each grant in plain words, and
    /// ends on its wait, with no "yes" in it; the lamp's line for it says the
    /// same whole, never "it's on".
    #[test]
    fn codes_say_back_names_its_grants_and_its_code_and_waits() {
        set_scripts_here(Some(true));
        let said = plainly(&mannered(CODE_TOML)).unwrap();
        for part in [
            "runs its own code to “take a photo and send it to the app”",
            "The lamp's model wrote its code, and that code may use the camera and its light.",
        ] {
            assert!(said.contains(part), "{part}: {said}");
        }
        assert!(said.ends_with(RUNS_AFTER_YES), "{said}");
        assert!(!said.to_lowercase().contains("yes"), "{said}");
        let none = CODE_TOML.replace("grants = [\"camera\", \"light\"]\n", "");
        assert!(
            plainly(&mannered(&none))
                .unwrap()
                .contains("that code may use nothing of the lamp's.")
        );
        let made = Made {
            name: "photo-booth".into(),
            version: "1.0.0".into(),
            sha256: "0".repeat(64),
            description: said.clone(),
            uses: capped_with(CODE_TOML, false).unwrap().1,
            package: PathBuf::from("photo-booth.tar"),
        };
        let line = on_line(&made);
        assert!(
            line.starts_with("I made photo booth: when someone"),
            "{line}"
        );
        assert!(!line.contains("it's on"), "{line}");
        assert!(line.ends_with(RUNS_AFTER_YES.trim()), "{line}");
        assert!(line.contains(code_said(&made.uses.grants).trim()), "{line}");
        assert_eq!(
            cut_code_line(&made, None),
            "I made photo booth. It waits for you to agree before it runs any code. I couldn't \
             tell you just now what its code may use, so it isn't on."
        );
        // LAMP_MAKE_NO_CANNOT (lamp-9adf, 16 Nov): never a dead end. What
        // its code may use, asked again for the yes, and a service to link.
        crate::make_no_cannot::set_on_here(Some(true));
        let needs = [json!({"code": "linear", "name": "Linear"})];
        let line = cut_code_line(&made, Some(&needs));
        assert_eq!(
            line,
            format!(
                "I made photo booth.{} It isn't on yet: ask me for it again, and I'll read it \
                 back for your yes. Linear isn't linked yet; link it in the app.",
                code_said_as(&made.uses.grants, false)
            )
        );
        assert!(!line.contains("couldn't"), "{line}");
        assert_eq!(
            unlinked_said(&[
                json!({"code": "linear", "name": "Linear"}),
                json!({"code": "notion", "name": "Notion"})
            ]),
            " Linear and Notion aren't linked yet; link it in the app."
        );
        crate::make_no_cannot::set_on_here(None);
        // The brief offers it, still within its bound.
        let longest = brief(&longest_request()).unwrap();
        assert!(longest.contains("Or code, as above."), "{longest}");
        assert!(longest.len() <= MOST_BRIEF_BYTES, "{}", longest.len());
        set_scripts_here(None);
    }

    /// On (#6307): its code is packed with its two files, so the package's
    /// SHA-256 covers every byte of it, a changed script another package;
    /// it is never put on at once (the app's MAKE IT, `put_on`), only on the
    /// person's yes to that very SHA-256 (`put_on_agreed`), which a skill
    /// without code never goes on by. Code with no task step to run it, or
    /// a task step running a file not written, is refused for a repair.
    #[test]
    fn code_is_kept_in_its_package_and_goes_on_only_by_its_agreed_sha256() {
        use std::os::unix::fs::PermissionsExt;
        set_scripts_here(Some(true));
        let dir = scratch("made-code");
        let program = dir.join("pack");
        fs::write(
            &program,
            "#!/bin/sh\nname=$(basename \"$4\")\ncat \"$4/skill.toml\" \"$4\"/scripts/*.py > \"$3/$name-1.0.0.tar\" 2>/dev/null\nexit 0\n",
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let keeping = Keeping {
            directory: dir.join("made"),
            program,
            manage: dir.join("manage.sock"),
            installed: dir.join("skills"),
        };
        let made = keep(
            &code_answer(CODE_TOML, &[("scripts/main.py", MAIN_PY)]),
            false,
            "local:1",
            &keeping,
        )
        .unwrap();
        assert!(made.uses.code, "{made:?}");
        let bytes = fs::read_to_string(&made.package).unwrap();
        assert!(bytes.contains(MAIN_PY), "{bytes}");
        assert_eq!(made.sha256, hex(&Sha256::digest(bytes.as_bytes())));
        assert!(
            made.description.ends_with(RUNS_AFTER_YES),
            "{}",
            made.description
        );
        // Never at once: no helper is even asked, and why is kept.
        assert_eq!(put_on(&keeping, &made), Err(CODE_BY_VOICE.to_owned()));
        assert_eq!(index(&keeping.directory)[0]["not_on"], CODE_BY_VOICE);
        assert_ne!(index(&keeping.directory)[0]["on"], true);
        // The yes puts on that SHA-256 alone.
        let asked = helper(&keeping.manage, r#"{"done": "installed"}"#);
        assert_eq!(
            put_on_agreed(&keeping, &made.sha256),
            Ok("photo-booth".to_owned())
        );
        let asked: Value = serde_json::from_str(&asked.join().unwrap()).unwrap();
        assert_eq!(asked["install_made"], made.sha256.as_str());
        // Installed as the helper installs it (#7100: one whose folder is
        // gone is no longer on).
        fs::create_dir_all(keeping.installed.join("photo-booth")).unwrap();
        fs::write(
            keeping.installed.join("photo-booth").join(".package.json"),
            json!({"sha256": made.sha256}).to_string(),
        )
        .unwrap();
        // A changed script is another package, not on, asked again.
        let changed = keep(
            &code_answer(CODE_TOML, &[("scripts/main.py", "print('other')\n")]),
            false,
            "local:2",
            &keeping,
        )
        .unwrap();
        assert_ne!(changed.sha256, made.sha256);
        // Other words than the one on, its code with them: another skill,
        // never "you already have that skill".
        assert_eq!(changed.name, "photo-booth-2");
        let entry = |sha256: &str| {
            index(&keeping.directory)
                .into_iter()
                .find(|entry| entry["sha256"] == sha256)
                .unwrap()
        };
        assert_eq!(entry(&made.sha256)["on"], true);
        assert_ne!(entry(&changed.sha256)["on"], true);
        // A skill with no code never goes on by this path.
        let plain = keep(&answer(TOML, CARD), false, "local:3", &keeping).unwrap();
        assert!(put_on_agreed(&keeping, &plain.sha256).is_err());
        // Code with nothing to run it, or a run naming no file written.
        let no_task = keep(
            &code_answer(TOML, &[("scripts/main.py", MAIN_PY)]),
            false,
            "local:4",
            &keeping,
        )
        .unwrap_err();
        assert_eq!(no_task.0, SCRIPTS_NOT_HELD);
        let elsewhere = keep(
            &code_answer(CODE_TOML, &[("scripts/other.py", MAIN_PY)]),
            false,
            "local:5",
            &keeping,
        )
        .unwrap_err();
        assert_eq!(elsewhere.0, SCRIPTS_NOT_HELD);
        let unwritten =
            keep(&answer(CODE_TOML, CODE_CARD), false, "local:6", &keeping).unwrap_err();
        assert_eq!(unwritten.0, SCRIPTS_NOT_HELD);
        set_scripts_here(None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A pack that keeps each skill it is asked to check, and marks that it
    /// was asked (`packed` beside it): a made skill's try only comes after
    /// its pack passed, so no mark means no try.
    fn marking_keeping(name: &str) -> (PathBuf, Keeping) {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch(name);
        let program = dir.join("pack");
        fs::write(
            &program,
            format!(
                "#!/bin/sh\ntouch \"{}\"\nname=$(basename \"$4\")\ncat \"$4/skill.toml\" \
                 \"$4\"/scripts/*.py > \"$3/$name-1.0.0.tar\" 2>/dev/null\nexit 0\n",
                dir.join("packed").display()
            ),
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let keeping = Keeping {
            directory: dir.join("made"),
            program,
            manage: dir.join("manage.sock"),
            installed: dir.join("skills"),
        };
        (dir, keeping)
    }

    /// A trigger's task script that prints what it found (#8610).
    const PRINTS_PY: &str = "print('Bitcoin is 90,000 US dollars.')\n";
    /// A script that says its own line through the lamp (#8610).
    const SAYS_PY: &str = "import asyncio\nfrom lampos import Lamp\n\n\nasync def main():\n    \
        lamp = await Lamp.local()\n    await lamp.say('Bitcoin is up.', wait=True)\n    \
        await lamp.close()\n\n\nasyncio.run(main())\n";

    /// #8610: a made skill a trigger starts whose code would speak on its
    /// own (a `run` step, or a task granted `speak`, its script calling
    /// `lamp.say` or not) is refused right after its scripts parse: never
    /// packed, so never tried, and nothing said during the make. Its repair
    /// is told to print; the person hears [`TOLD_ONLY_TRY`], whole, only
    /// when the make ends unkept.
    #[test]
    fn a_made_skill_started_by_a_trigger_whose_code_speaks_on_its_own_is_refused_before_its_try() {
        if a_python_here().is_none() {
            eprintln!("skipped: no python3 here to parse a made script with");
            return;
        }
        set_scripts_here(Some(true));
        let run = CODE_TOML.replace(
            "task = { task = \"take a photo and send it to the app\", run = \"scripts/main.py\" }",
            "run = \"scripts/main.py\"",
        );
        let speak = CODE_TOML.replace(
            "grants = [\"camera\", \"light\"]",
            "grants = [\"camera\", \"light\", \"speak\"]",
        );
        let run_speak = run.replace(
            "grants = [\"camera\", \"light\"]",
            "grants = [\"light\", \"speak\"]",
        );
        for (at, (toml, script)) in [
            (&run, MAIN_PY),
            (&run_speak, SAYS_PY),
            (&speak, MAIN_PY),
            (&speak, SAYS_PY),
            (&speak, PRINTS_PY),
        ]
        .into_iter()
        .enumerate()
        {
            assert_ne!(toml.as_str(), CODE_TOML);
            let (dir, keeping) = marking_keeping(&format!("made-told-only-{at}"));
            let refused = keep(
                &code_answer(toml, &[("scripts/main.py", script)]),
                false,
                &format!("local:{at}"),
                &keeping,
            )
            .unwrap_err();
            assert_eq!(refused.0, SPEAKS_ON_ITS_OWN, "{at}: {toml}");
            let repair = refused.1.expect("lines for a repair");
            assert!(repair.contains("print what they found"), "{repair}");
            assert!(repair.contains("take speak and speaker out"), "{repair}");
            assert!(repair.len() <= MOST_REPAIR_BYTES, "{}", repair.len());
            // Never packed, so never tried: nothing spoke during the make.
            assert!(!dir.join("packed").exists(), "{at}: packed");
            assert!(index(&keeping.directory).is_empty(), "{at}");
            let _ = fs::remove_dir_all(&dir);
        }
        // `speaker` alone is refused the same way, wherever it is checked.
        let speaker = CODE_TOML.replace("\"light\"]", "\"speaker\"]");
        assert_eq!(
            told_only(&speaker).unwrap_err().0,
            SPEAKS_ON_ITS_OWN,
            "{speaker}"
        );
        // Said plainly, once, as a whole line of its own.
        assert_eq!(plain_reason(SPEAKS_ON_ITS_OWN), TOLD_ONLY_TRY);
        assert_eq!(plain_reason(TOLD_ONLY_TRY), TOLD_ONLY_TRY);
        assert_eq!(not_made_line(TOLD_ONLY_TRY), TOLD_ONLY_TRY);
        set_scripts_here(None);
    }

    /// #8610: a made skill a trigger starts whose task's script prints what
    /// it found, with no `speak`, is kept (packed, and so tried); the same
    /// skill granted `speak` is not.
    #[test]
    fn a_made_tell_me_skill_that_prints_for_the_told_answer_is_kept() {
        if a_python_here().is_none() {
            eprintln!("skipped: no python3 here to parse a made script with");
            return;
        }
        set_scripts_here(Some(true));
        let prints = CODE_TOML.replace("grants = [\"camera\", \"light\"]", "grants = [\"light\"]");
        let (dir, keeping) = marking_keeping("made-told-prints");
        let made = keep(
            &code_answer(&prints, &[("scripts/main.py", PRINTS_PY)]),
            false,
            "local:1",
            &keeping,
        )
        .unwrap();
        assert!(made.uses.code, "{made:?}");
        assert_eq!(made.uses.grants, ["light"]);
        assert!(dir.join("packed").exists());
        let speaking = prints.replace("[\"light\"]", "[\"light\", \"speak\"]");
        let refused = keep(
            &code_answer(&speaking, &[("scripts/main.py", PRINTS_PY)]),
            false,
            "local:2",
            &keeping,
        )
        .unwrap_err();
        assert_eq!(refused.0, SPEAKS_ON_ITS_OWN);
        assert_eq!(index(&keeping.directory).len(), 1);
        set_scripts_here(None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// #8610's scope (the first builder's 16:17): a skill only the
    /// person's own words start may still say its line from a `run` step
    /// (#8158's coin flip, granted `speak`); the same skill with a trigger
    /// beside its words may not.
    #[test]
    fn a_skill_started_by_its_words_alone_may_still_say_its_line_from_a_run_step() {
        if a_python_here().is_none() {
            eprintln!("skipped: no python3 here to parse a made script with");
            return;
        }
        set_scripts_here(Some(true));
        set_asks_here(Some(true));
        const COIN: &str = "asks = [\"flip a coin\"]\nkind = \"installable\"\n\
            version = \"1.0.0\"\ngrants = [\"speak\"]\n\n[[do]]\nrun = \"scripts/main.py\"\n";
        let (dir, keeping) = marking_keeping("made-told-words");
        let asked = Asked {
            request: "when I say flip a coin, flip a coin and say heads or tails",
            heard: Some("when I say flip a coin, flip a coin and say heads or tails"),
            ..Asked::default()
        };
        let made = keep_asked(
            &code_answer(COIN, &[("scripts/main.py", SAYS_PY)]),
            false,
            "local:1",
            &keeping,
            &asked,
        )
        .unwrap();
        assert_eq!(made.uses.grants, ["speak"]);
        assert!(dir.join("packed").exists());
        assert_eq!(told_only(COIN), Ok(()));
        let timed = format!(
            "{COIN}\n[permissions]\ntopics = [\"clock/local\"]\n\n[trigger]\n\
             topic = \"clock/local\"\nfield = \"known\"\nequals = true\nrearm = \"ends\"\n\
             during = {{ from = \"08:00\", to = \"08:01\" }}\n"
        );
        assert_eq!(told_only(&timed).unwrap_err().0, SPEAKS_ON_ITS_OWN);
        set_asks_here(None);
        set_scripts_here(None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// The first builder's ruling on #8651: a touch or a press is the
    /// person at the lamp asking, so a skill only a hand starts may say its
    /// line from a `run` step at once; the same skill a time starts, or a
    /// touch and a time both start, is refused as speaking on its own.
    #[test]
    fn a_skill_a_touch_or_a_press_starts_may_say_its_line_and_a_timed_one_may_not() {
        const RUN: &str = "kind = \"installable\"\nversion = \"1.0.0\"\n\
            grants = [\"speak\"]\n\n[[do]]\nrun = \"scripts/main.py\"\n";
        let touch = "[trigger]\ntopic = \"controls/touch\"\nfield = \"enabled\"\n\
            equals = true\n";
        let pet = "[trigger]\ntopic = \"controls/pet\"\nfield = \"enabled\"\n\
            equals = true\n";
        let press = "[trigger]\ntopic = \"controls/gesture\"\nfield = \"source\"\n\
            equals = \"button\"\n";
        let timed = "[trigger]\ntopic = \"clock/local\"\nfield = \"known\"\nequals = true\n\
            rearm = \"ends\"\nduring = { from = \"08:00\", to = \"08:01\" }\n";
        let hands = "[[trigger]]\ntopic = \"controls/touch\"\nfield = \"enabled\"\n\
            equals = true\n\n[[trigger]]\ntopic = \"controls/gesture\"\n\
            field = \"source\"\nequals = \"button\"\n";
        let touch_and_time = "[[trigger]]\ntopic = \"controls/touch\"\nfield = \"enabled\"\n\
            equals = true\n\n[[trigger]]\ntopic = \"clock/local\"\nfield = \"known\"\n\
            equals = true\nrearm = \"ends\"\n";
        // The controls' standing state is said with no hand: not exempt.
        let touch_state = "[trigger]\ntopic = \"controls/touch_state\"\n\
            field = \"enabled\"\nequals = true\n";
        for kept in [touch, pet, press, hands] {
            let toml = format!("{RUN}\n{kept}");
            assert_eq!(told_only(&toml), Ok(()), "{toml}");
            // A task granted speak, too.
            let task = toml.replace(
                "run = \"scripts/main.py\"",
                "task = { task = \"say the price\", run = \"scripts/main.py\" }",
            );
            assert_eq!(told_only(&task), Ok(()), "{task}");
        }
        for refused in [timed, touch_and_time, touch_state] {
            let toml = format!("{RUN}\n{refused}");
            assert_eq!(told_only(&toml).unwrap_err().0, SPEAKS_ON_ITS_OWN, "{toml}");
            assert_eq!(speaks_on_its_own(&toml), Some("a run step"), "{toml}");
            let task = toml.replace(
                "run = \"scripts/main.py\"",
                "task = { task = \"say the price\", run = \"scripts/main.py\" }",
            );
            assert_eq!(speaks_on_its_own(&task), Some("a speaking grant"), "{task}");
        }
    }

    /// The first builder's call on #8651 after leg M: a fixed say whose
    /// words hold a number or a date, in a skill a time starts, is refused
    /// for a task step that works it out at each run; a constant line, the
    /// same line asked aloud, a touch's and a reminder's words are kept.
    #[test]
    fn a_timed_fixed_say_with_a_number_or_a_date_is_refused_and_a_constant_one_kept() {
        let timed = "\n[permissions]\nspeak = true\ntopics = [\"clock/local\"]\n\n[trigger]\n\
            topic = \"clock/local\"\nfield = \"known\"\nequals = true\nrearm = \"ends\"\n\
            during = { from = \"06:00\", to = \"06:01\" }\n";
        let say = |words: &str| format!("[[do]]\nsay = {{ text = \"{words}\" }}\n");
        let count = say("There are ninety nine days left in the year");
        for refused in [
            count.clone(),
            say("there_are_ninety_nine_days_left_in_the_year"),
            say("99 days to go."),
            say("Happy Monday!"),
            say("It's the first of May."),
            say("One day left."),
            say("Only a second week to go."),
            "[[do]]\nsay = \"Tell them it's the twenty-first.\"\n".into(),
            "[[do]]\nsay = { text = [\"Hi.\", \"Only three left.\"] }\n".into(),
        ] {
            let toml = format!("{refused}{timed}");
            let refusal = told_only(&toml).unwrap_err();
            assert_eq!(refusal.0, SPEAKS_ON_ITS_OWN, "{toml}");
            assert_eq!(refusal.1.as_deref(), Some(CHANGING_SAY_REPAIR));
            assert_eq!(speaks_on_its_own(&toml), Some(A_CHANGING_SAY));
        }
        assert!(CHANGING_SAY_REPAIR.contains(
            "This answer changes, so compute it when the skill runs: a task step whose \
                 script prints it."
        ));
        assert!(CHANGING_SAY_REPAIR.len() <= MOST_REPAIR_BYTES);
        for kept in [
            say("Time to stretch!"),
            say("Drink some water."),
            say("You may want a break."),
            // The first builder's P3: plain number words and "May" in
            // constant lines.
            say("Take a second to breathe."),
            say("One more glass of water."),
            say("Your first break of the day!"),
            say("May your day be bright!"),
        ] {
            let toml = format!("{kept}{timed}");
            assert_eq!(told_only(&toml), Ok(()), "{toml}");
        }
        // Asked aloud, with no trigger: no trigger starts it, so it isn't checked, and it's kept.
        assert_eq!(
            told_only(&format!("asks = [\"year count\"]\n{count}")),
            Ok(())
        );
        // A touch starts it: the person at the lamp, kept.
        let touch = "\n[trigger]\ntopic = \"controls/touch\"\nfield = \"enabled\"\n\
            equals = true\n";
        assert_eq!(told_only(&format!("{count}{touch}")), Ok(()));
        // A reminder's words are the person's, as before.
        let remind = "[[do]]\nremind = { in = \"10m\", words = \"Take the 5 pm call\" }\n";
        assert_eq!(told_only(&format!("{remind}{timed}")), Ok(()));
    }

    /// The script lamp-9adf's model wrote (#6749 E, 13 Nov): `for` is a
    /// Python keyword, so the line is a SyntaxError, and it was kept and
    /// said back.
    const FOR_PY: &str = "from lamp import light\n\
        color = \"red\"\n\
        light.set_light(colour=color, level=3, for=\"59s\")\n";

    /// #6749 E: a written `.py` that doesn't parse is refused before it is
    /// said back, with lines for a repair that name the file, the line and
    /// the lamp's real calls; one that parses is kept as before. Nothing of
    /// it is run: the script goes to Python's own parser on stdin alone.
    #[test]
    fn a_made_script_that_doesnt_parse_is_refused_for_a_repair() {
        use std::os::unix::fs::PermissionsExt;
        if a_python_here().is_none() {
            eprintln!("skipped: no python3 here to parse a made script with");
            return;
        }
        set_scripts_here(Some(true));
        let dir = scratch("made-code-parse");
        let program = dir.join("pack");
        fs::write(
            &program,
            "#!/bin/sh\nname=$(basename \"$4\")\ncat \"$4/skill.toml\" > \"$3/$name-1.0.0.tar\"\nexit 0\n",
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let keeping = Keeping {
            directory: dir.join("made"),
            program,
            manage: dir.join("manage.sock"),
            installed: dir.join("skills"),
        };
        let refused = keep(
            &code_answer(CODE_TOML, &[("scripts/main.py", FOR_PY)]),
            false,
            "local:1",
            &keeping,
        )
        .unwrap_err();
        assert_eq!(refused.0, SCRIPT_DOESNT_PARSE);
        let lines = refused.1.expect("lines for a repair");
        for part in [
            "scripts/main.py",
            "line 3",
            "SyntaxError",
            "for=\"59s\"",
            "from lampos import Lamp",
            "await lamp.light(colour, level, for_ms)",
        ] {
            assert!(lines.contains(part), "{part}: {lines}");
        }
        assert!(lines.len() <= MOST_REPAIR_BYTES, "{}", lines.len());
        // Nothing kept, so nothing said back.
        assert!(index(&keeping.directory).is_empty());
        // Said plainly, once its repairs are used up.
        assert_eq!(plain_reason(&refused.0), NOT_MADE_TRY);
        // Any .py of its code, not only the one its task runs.
        let other = keep(
            &code_answer(
                CODE_TOML,
                &[
                    ("scripts/main.py", MAIN_PY),
                    ("scripts/util.py", "def f(:\n"),
                ],
            ),
            false,
            "local:2",
            &keeping,
        )
        .unwrap_err();
        assert_eq!(other.0, SCRIPT_DOESNT_PARSE);
        assert!(other.1.unwrap().contains("scripts/util.py"));
        // A file that isn't Python is never parsed as Python.
        let made = keep(
            &code_answer(
                CODE_TOML,
                &[
                    ("scripts/main.py", MAIN_PY),
                    ("scripts/notes.txt", "def f(:\n"),
                ],
            ),
            false,
            "local:3",
            &keeping,
        )
        .unwrap();
        assert!(made.uses.code, "{made:?}");
        set_python_here(None);
        set_scripts_here(None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// #6749 E: the parse is Python's alone, on stdin, within its time; a
    /// Python that can't be started or doesn't end in time leaves the
    /// script unchecked (journaled), never refused: the person's yes still
    /// stands before it runs.
    #[test]
    fn a_scripts_parse_is_bounded_and_leaves_it_unchecked_when_python_cant_tell() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("made-code-parse-bounds");
        let missing = dir.join("no-python");
        assert!(matches!(
            parsed(&missing, "x = 1\n", TEST_PARSE_WITHIN),
            Parse::Unchecked(_)
        ));
        let slow = dir.join("slow-python");
        fs::write(&slow, "#!/bin/sh\nsleep 5\n").unwrap();
        fs::set_permissions(&slow, fs::Permissions::from_mode(0o755)).unwrap();
        let began = Instant::now();
        assert!(matches!(
            parsed(&slow, "x = 1\n", Duration::from_millis(200)),
            Parse::Unchecked(_)
        ));
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "{:?}",
            began.elapsed()
        );
        // A Python that fails some other way than a parse error is no
        // refusal either.
        let broken = dir.join("broken-python");
        fs::write(
            &broken,
            "#!/bin/sh\necho 'Fatal Python error: init' >&2\nexit 1\n",
        )
        .unwrap();
        fs::set_permissions(&broken, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(
            parsed(&broken, "x = 1\n", TEST_PARSE_WITHIN),
            Parse::Unchecked(_)
        ));
        if let Some(python) = a_python_here() {
            assert!(matches!(
                parsed(&python, MAIN_PY, TEST_PARSE_WITHIN),
                Parse::Parses
            ));
            match parsed(&python, FOR_PY, TEST_PARSE_WITHIN) {
                Parse::Not { line, error } => {
                    assert_eq!(line, Some(3));
                    assert!(error.starts_with("SyntaxError"), "{error}");
                }
                other => panic!("{other:?}"),
            }
            // Never run: a script that would write a file parses, and
            // writes nothing.
            let mark = dir.join("ran");
            let writes = format!("open({:?}, 'w').write('ran')\n", mark.display().to_string());
            assert!(matches!(
                parsed(&python, &writes, TEST_PARSE_WITHIN),
                Parse::Parses
            ));
            assert!(!mark.exists());
        }
        set_python_here(None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// The loosened switch for this test's thread, put back as it ends.
    struct LooseHere;

    impl LooseHere {
        fn set(on: bool) -> Self {
            set_loose_here(Some(on));
            Self
        }
    }

    impl Drop for LooseHere {
        fn drop(&mut self) {
            set_loose_here(None);
        }
    }

    /// #6059 (2): loosened, a made skill gets no limits the request didn't
    /// ask for, and `[quiet]` only when it speaks; asked for, or off, the
    /// lamp's manners are set as before.
    #[test]
    fn loosened_a_made_skill_gets_no_limits_it_didnt_ask_for() {
        let glow = made_with(
            "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\ncooldown = \"1m\"\n",
            "light = { colour = \"green\", level = 3, for = \"5s\" }",
        );
        let manners = ["most_a_day", "[budget]", "[rest]", "[quiet]"];
        let has = |text: &str, part: &str| text.contains(part);
        {
            let _off = LooseHere::set(false);
            let set = mannered_with(&glow, &[], false);
            assert!(manners.iter().all(|part| has(&set, part)), "{set}");
        }
        let _on = LooseHere::set(true);
        let bare = mannered_with(&glow, &[], false);
        // Its rest stays: a skill ignored twice rests (the first builder's
        // yes, 22:44).
        assert!(has(&bare, "[rest]\nafter_ignored = 2"), "{bare}");
        assert!(
            !["most_a_day", "[budget]", "[quiet]"]
                .iter()
                .any(|part| has(&bare, part)),
            "{bare}"
        );
        // The model's own limits, not asked for, are taken out too.
        let own = mannered_with(
            &glow.replace("version", "most_a_day = 5\nversion"),
            &[],
            false,
        );
        assert!(!has(&own, "most_a_day"), "{own}");
        // Asked for in the request's words: set as before.
        assert!(limits_asked(
            "glow green at most twice a day when I stand up"
        ));
        assert!(!limits_asked("glow green when I stand up"));
        let asked = mannered_with(&glow, &[], true);
        assert!(manners.iter().all(|part| has(&asked, part)), "{asked}");
        // A skill that speaks keeps the night quiet, and its rest.
        let hello = mannered_with(HELLO, &[], false);
        assert!(has(&hello, "[quiet]") && has(&hello, "[rest]"), "{hello}");
        assert!(
            !["most_a_day", "[budget]"]
                .iter()
                .any(|part| has(&hello, part))
        );
        // Said back and kept as it is, never refused for its manners.
        let said = said_mannered(&bare, &[]).unwrap();
        assert!(
            said.ends_with(" It starts on its own, rests till morning if ignored twice."),
            "{said}"
        );
        assert!(
            said_mannered(&hello, &[])
                .unwrap()
                .contains("never from 22:00 to 08:00")
        );
    }

    /// The Reviewer-lead's P2 on #6600: loosened, a make whose request asks
    /// for limits ("not too often") is written with the lamp's default ones
    /// and `limits: asked` on its card, so `lamp-skills` keeps them as it
    /// loads; one that asks for none has neither.
    #[test]
    fn loosened_a_make_with_limits_asked_is_marked_limits_asked() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("made-limits");
        let program = dir.join("pack");
        fs::write(
            &program,
            "#!/bin/sh\nname=$(basename \"$4\")\ncat \"$4/SKILL.md\" \"$4/skill.toml\" > \"$3/$name-1.0.0.tar\"\nexit 0\n",
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let keeping = Keeping {
            directory: dir.join("made"),
            program,
            manage: dir.join("manage.sock"),
            installed: dir.join("skills"),
        };
        let glow = made_with(
            "topic = \"room/stood_up\"\nfield = \"sitting_s\"\nabove = 0\ncooldown = \"1m\"\n",
            "light = { colour = \"green\", level = 3, for = \"5s\" }",
        );
        let _on = LooseHere::set(true);
        let made = |request: &str, from: &str| {
            let asked = Asked {
                request,
                ..Asked::default()
            };
            let made = keep_asked(&answer(&glow, CARD), false, from, &keeping, &asked).unwrap();
            fs::read_to_string(&made.package).unwrap()
        };
        let asked = made("glow green when I stand up, but not too often", "local:1");
        assert!(
            asked.contains(&format!(
                "\nmade_by: voice\n{MADE_WITH}: deepseek\n{LIMITS_ASKED}\n---"
            )),
            "{asked}"
        );
        assert!(asked.contains(&format!("most_a_day = {MANNERS_MOST_A_DAY}")));
        assert!(asked.contains(&format!("per_hour = {MANNERS_PER_HOUR}")));
        let unasked = made("glow green when I stand up", "local:2");
        assert!(!unasked.contains("limits:"), "{unasked}");
        assert!(!unasked.contains("most_a_day"), "{unasked}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// #6059 (3): loosened, a made skill's say may run as often as asked,
    /// at least a minute apart; off, at least an hour.
    #[test]
    fn loosened_a_says_cooldown_is_as_asked_from_a_minute() {
        let five = HELLO.replace("cooldown = \"1h\"", "cooldown = \"5m\"");
        let ten_seconds = HELLO.replace("cooldown = \"1h\"", "cooldown = \"10s\"");
        let cooldown = |text: &str| {
            toml::from_str::<toml::Table>(text).unwrap()["trigger"]["cooldown"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        {
            let _off = LooseHere::set(false);
            assert_eq!(cooldown(&paced(&five)), "1h");
            assert!(capped(&five).unwrap_err().0.contains("cooldown = \"1h\""));
        }
        let _on = LooseHere::set(true);
        assert_eq!(cooldown(&paced(&five)), "5m");
        assert_eq!(cooldown(&paced(&ten_seconds)), "1m");
        assert!(capped(&five).is_ok());
        assert!(
            capped(&ten_seconds)
                .unwrap_err()
                .0
                .contains("cooldown = \"1m\"")
        );
        // A skill added from a file keeps its own cap.
        assert!(capped_added(&five).is_err());
    }

    /// A made skill's `skill.toml` as the lamp's own model wrote the three
    /// makes on lamp-9adf, 12 Nov 15:13-15:16 (loosened): on someone at the
    /// desk, with `trigger`'s own lines, `permissions` and `steps`, and the
    /// `[rest]` (and `[quiet]`) it carried.
    fn desk_made(permissions: &str, trigger: &str, steps: &str, manners: &str) -> String {
        format!(
            "kind = \"installable\"\nversion = \"1.0.0\"\n\n[permissions]\n{permissions}\
             topics = [\"room/presence\"]\n\n[trigger]\ntopic = \"room/presence\"\n\
             field = \"someone\"\nequals = true\n{trigger}\n[ask]\npolicy = \"nudge\"\n\n\
             {steps}{manners}[rest]\nafter_ignored = 2\n"
        )
    }

    /// [`paced_for`] as [`keep_asked`] calls it for `request`, as a table.
    fn paced_request(text: &str, request: &str) -> (String, toml::Table) {
        let paced = paced_for(
            text,
            &asked_windows(request),
            limits_asked(request),
            repeat_asked(request),
        );
        let table = toml::from_str::<toml::Table>(&paced).unwrap();
        (paced, table)
    }

    /// A repeat in the request's own words, in seconds; none for "every
    /// time" or "every day".
    #[test]
    fn a_repeat_is_read_from_the_requests_words() {
        let asked = [
            (
                "every five minutes while I am at my desk, say drink some water",
                Some(300),
            ),
            ("glow every 10 min while I sit here", Some(600)),
            ("every minute while I'm here, nod", Some(60)),
            ("every hour while I work, say stretch", Some(3_600)),
            ("every two hours, say drink", Some(7_200)),
            ("every half an hour, glow blue", Some(1_800)),
            ("every half hour, glow blue", Some(1_800)),
            ("every 30 seconds, nod", Some(30)),
            ("mỗi 10 phút khi tôi ngồi đây, nhắc uống nước", Some(600)),
            (
                "when I come back to my desk, blink the light green twice",
                None,
            ),
            ("every time I sit down, nod", None),
            ("every day at 22:00, dim the light", None),
            ("when I sit down, nod at me and then do a backflip", None),
            // An ordinal, a second alone, a few: no repeat.
            ("nod every second time I sit down", None),
            ("glow every other time I come in", None),
            ("every third time I sit down, nod", None),
            ("blink every second", None),
            ("every second while I'm here, blink", None),
            ("every few minutes, nod", None),
            ("every 2 minutes", Some(120)),
            ("every 2 seconds while I'm here, blink", Some(2)),
            ("every hour, say stretch", Some(3_600)),
            (
                "once an hour while I'm at my desk, say stretch",
                Some(3_600),
            ),
            ("when I come back, blink, once an hour", None),
        ];
        for (request, secs) in asked {
            assert_eq!(repeat_asked(request), secs, "{request}");
        }
    }

    /// Case 1 of the lamp-9adf makes (12 Nov 15:13): "when I come back to
    /// my desk, blink the light green twice". Loosened, a skill that
    /// neither speaks nor hums has a minute at least: a missing or shorter
    /// cooldown is raised to it, and one the model wrote longer is kept,
    /// never lowered ("the first time I come in each morning", `"12h"`);
    /// its `rearm` and `[rest]` kept, no `[quiet]`. Off, as before.
    #[test]
    fn loosened_a_silent_made_skill_keeps_the_cooldown_it_wrote() {
        let request = "when I come back to my desk, blink the light green twice";
        let blink = desk_made(
            "light = true\n",
            "cooldown = \"1h\"\nrearm = \"ends\"\n",
            "[[do]]\nlight = { colour = \"green\", level = 3, for = \"5s\", pattern = { kind = \
             \"pulse\" } }\n\n",
            "",
        );
        {
            let _off = LooseHere::set(false);
            let (paced, table) = paced_request(&blink, request);
            assert_eq!(table["trigger"]["cooldown"].as_str(), Some("1h"), "{paced}");
            assert_eq!(table["trigger"]["rearm"].as_str(), Some("ends"));
            assert!(
                ["most_a_day", "budget", "rest", "quiet"]
                    .iter()
                    .all(|part| table.contains_key(*part))
            );
            assert_eq!(paced, paced_with(&blink, &[], false));
        }
        let _on = LooseHere::set(true);
        let (paced, table) = paced_request(&blink, request);
        assert_eq!(table["trigger"]["cooldown"].as_str(), Some("1h"), "{paced}");
        assert_eq!(table["trigger"]["rearm"].as_str(), Some("ends"));
        assert_eq!(table["rest"]["after_ignored"].as_integer(), Some(2));
        assert!(
            !["most_a_day", "budget", "quiet"]
                .iter()
                .any(|part| table.contains_key(*part)),
            "{paced}"
        );
        assert!(capped(&paced).is_ok(), "{paced}");
        // One with none, or a shorter one, has a minute.
        for cooldown in ["", "cooldown = \"20s\"\n"] {
            let text = blink.replace("cooldown = \"1h\"\n", cooldown);
            let (paced, table) = paced_request(&text, request);
            assert_eq!(table["trigger"]["cooldown"].as_str(), Some("1m"), "{paced}");
            let said = said_mannered(&paced, &[]).unwrap();
            assert!(said.contains("at most once a minute"), "{said}");
        }
        // "The first time I come in each morning, glow green": its 12 hours
        // are the person's, never lowered.
        let morning = blink.replace("cooldown = \"1h\"", "cooldown = \"12h\"");
        let (paced, table) = paced_request(
            &morning,
            "the first time I come in each morning, glow green",
        );
        assert_eq!(
            table["trigger"]["cooldown"].as_str(),
            Some("12h"),
            "{paced}"
        );
        assert_eq!(table["trigger"]["rearm"].as_str(), Some("ends"));
    }

    /// The Reviewer-lead's 16:22 read: loosened, a held state with no
    /// `rearm` and no repeat asked ("glow green when I'm at my desk",
    /// `room/presence` someone true) would run on each presence message,
    /// or each minute with the floor: it gains `rearm = "ends"`, once each
    /// time it holds. An asked repeat keeps none. Off, byte-identical.
    #[test]
    fn loosened_a_held_state_with_no_rearm_runs_once_each_time_it_holds() {
        let request = "glow green when I'm at my desk";
        let glow = desk_made(
            "light = true\n",
            "",
            "[[do]]\nlight = { colour = \"green\", level = 3 }\n\n",
            "",
        );
        {
            let _off = LooseHere::set(false);
            let (paced, table) = paced_request(&glow, request);
            assert!(!table["trigger"].as_table().unwrap().contains_key("rearm"));
            assert_eq!(paced, paced_with(&glow, &[], false));
        }
        let _on = LooseHere::set(true);
        let (paced, table) = paced_request(&glow, request);
        assert_eq!(table["trigger"]["rearm"].as_str(), Some("ends"), "{paced}");
        assert_eq!(table["trigger"]["cooldown"].as_str(), Some("1m"), "{paced}");
        assert!(capped(&paced).is_ok(), "{paced}");
        let (paced, table) = paced_request(&glow, "every 2 minutes while I'm at my desk, glow");
        let trigger = table["trigger"].as_table().unwrap();
        assert!(!trigger.contains_key("rearm"), "{paced}");
        assert_eq!(trigger["cooldown"].as_str(), Some("2m"), "{paced}");
    }

    /// The Reviewer-lead's P3: loosened, a touch on the lamp (`controls/…`,
    /// a pat on the head too) answers each deliberate touch: no minute's
    /// floor is added to a silent one.
    #[test]
    fn loosened_a_silent_touch_skill_has_no_minute_floor() {
        let pet = made_with(
            "topic = \"controls/pet\"\nfield = \"ended\"\nequals = false\nrearm = \"ends\"\n",
            "light = { colour = \"green\", level = 3 }",
        );
        let written = toml::from_str::<toml::Table>(&pet).unwrap()["trigger"]
            .get("cooldown")
            .cloned();
        let _on = LooseHere::set(true);
        let (paced, table) = paced_request(&pet, "when I pat your head, glow green");
        let trigger = table["trigger"].as_table().unwrap();
        assert_eq!(trigger.get("cooldown").cloned(), written, "{paced}");
        assert_eq!(trigger["rearm"].as_str(), Some("ends"));
    }

    /// Case 2 (12 Nov 15:14): "every five minutes while I am at my desk,
    /// say drink some water", written with `rearm = "ends"`, which says it
    /// once a stay. Loosened, the repeat asked runs while the trigger holds:
    /// no `rearm`, its cooldown the asked five minutes; its `[quiet]` (it
    /// speaks) and `[rest]` kept. Off, as before.
    #[test]
    fn loosened_an_asked_repeat_runs_while_its_trigger_holds() {
        let request = "every five minutes while I am at my desk, say drink some water";
        let water = |cooldown: &str| {
            desk_made(
                "speak = true\n",
                &format!("for = \"5m\"\ncooldown = \"{cooldown}\"\nrearm = \"ends\"\n"),
                "[[do]]\nsay = { text = \"Drink some water.\" }\n\n",
                "[quiet]\nfrom = \"22:00\"\nto = \"08:00\"\n\n",
            )
        };
        {
            let _off = LooseHere::set(false);
            let (paced, table) = paced_request(&water("5m"), request);
            assert_eq!(table["trigger"]["cooldown"].as_str(), Some("1h"), "{paced}");
            assert_eq!(table["trigger"]["rearm"].as_str(), Some("ends"));
            assert_eq!(paced, paced_with(&water("5m"), &[], false));
        }
        let _on = LooseHere::set(true);
        for written in ["5m", "1h", "1m"] {
            let (paced, table) = paced_request(&water(written), request);
            let trigger = table["trigger"].as_table().unwrap();
            assert_eq!(trigger["cooldown"].as_str(), Some("5m"), "{paced}");
            assert_eq!(trigger["for"].as_str(), Some("5m"));
            assert!(!trigger.contains_key("rearm"), "{paced}");
            assert_eq!(table["rest"]["after_ignored"].as_integer(), Some(2));
            assert_eq!(table["quiet"]["from"].as_str(), Some("22:00"));
            assert!(capped(&paced).is_ok(), "{paced}");
            let said = said_mannered(&paced, &[]).unwrap();
            assert!(said.contains("at most once every 5 minutes"), "{said}");
        }
        // A repeat of less than a minute is a minute apart.
        let (paced, table) =
            paced_request(&water("1m"), "every 30 seconds while I am here, say hi");
        assert_eq!(table["trigger"]["cooldown"].as_str(), Some("1m"), "{paced}");
        // Never on a time of day, which runs once at its minute.
        let clock = made_with(
            "topic = \"clock/local\"\nfield = \"known\"\nequals = true\nrearm = \"ends\"\n\
             during = { from = \"22:00\", to = \"22:01\" }\n",
            "light = { dim = 1 }",
        );
        let (paced, table) = paced_request(&clock, "every five minutes at 22:00, dim the light");
        assert_eq!(table["trigger"]["rearm"].as_str(), Some("ends"), "{paced}");
    }

    /// Case 3 (12 Nov 15:16): "when I sit down, nod at me and then do a
    /// backflip", written with `cooldown = "1m"` and `rearm = "ends"`.
    /// Loosened, it is kept as written, its `[rest]` too; one written with
    /// the hour keeps it, never lowered. Off, as before.
    #[test]
    fn loosened_a_moving_made_skill_keeps_its_minute_and_rest() {
        let request = "when I sit down, nod at me and then do a backflip";
        let nod = |cooldown: &str| {
            desk_made(
                "body = true\n",
                &format!("cooldown = \"{cooldown}\"\nrearm = \"ends\"\n"),
                "[[do]]\nbody = { gesture = \"nod\" }\n\n[[do]]\nbody = { gesture = \
                 \"greeting\" }\n\n",
                "",
            )
        };
        {
            let _off = LooseHere::set(false);
            for written in ["1m", "1h"] {
                let (paced, table) = paced_request(&nod(written), request);
                assert_eq!(
                    table["trigger"]["cooldown"].as_str(),
                    Some(written),
                    "{paced}"
                );
                assert_eq!(paced, paced_with(&nod(written), &[], false));
            }
        }
        let _on = LooseHere::set(true);
        for written in ["1m", "1h"] {
            let (paced, table) = paced_request(&nod(written), request);
            assert_eq!(
                table["trigger"]["cooldown"].as_str(),
                Some(written),
                "{paced}"
            );
            assert_eq!(table["trigger"]["rearm"].as_str(), Some("ends"));
            assert_eq!(table["rest"]["after_ignored"].as_integer(), Some(2));
            assert!(!table.contains_key("quiet"), "{paced}");
            assert!(capped(&paced).is_ok(), "{paced}");
        }
    }

    /// #6059 (4): loosened, a made skill's step that can't be said plainly
    /// is said in general words; off, it is refused for a repair. What the
    /// lamp can't do yet is refused either way.
    #[test]
    fn loosened_the_say_back_says_in_general_words_what_it_cant_say_plainly() {
        let dim_for = TOML.replace("{ dim = 1 }", "{ dim = 1, for = \"1m\" }");
        let while_part = format!(
            "{TOML}\n[[while]]\ntopic = \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n"
        );
        // A part on the camera or the microphone is never said in general
        // words (the first builder's yes, 22:44): refused as before.
        let camera_while = while_part.replace(
            "topic = \"voice/state\"\nfield = \"state\"",
            "topic = \"room/presence\"\nfield = \"someone\"",
        );
        let look = TOML.replace("light = { dim = 1 }", "look = \"now\"");
        let face = TOML.replace(
            "light = { dim = 1 }",
            "body = { look_at = \"face\", for = \"1m\" }",
        );
        {
            let _off = LooseHere::set(false);
            assert_eq!(said_mannered(&dim_for, &[]).unwrap_err().0, UNSAID);
        }
        let _on = LooseHere::set(true);
        let said = said_mannered(&dim_for, &[]).unwrap();
        assert!(
            said.contains(", it changes the light, at most once every 12 hours"),
            "{said}"
        );
        let said = plainly_as(&while_part, false, true).unwrap();
        assert!(said.contains("under conditions of its own"), "{said}");
        let odd_trigger = TOML.replace("equals = \"resting\"", "equals = \"talking\"");
        let said = plainly_as(&odd_trigger, false, true).unwrap();
        assert!(said.starts_with("When its moment comes, it dims"), "{said}");
        for exact in [&camera_while, &look, &face] {
            assert_eq!(
                plainly_as(exact, false, true).unwrap_err().0,
                UNSAID,
                "{exact}"
            );
        }
        let on_faces = odd_trigger.replace("voice/state", "humans/faces/tracked");
        assert!(plainly_as(&on_faces, false, true).is_err());
        // Never for a skill not made here, nor what it can't do yet.
        assert!(plainly(&dim_for).is_err());
        assert_eq!(
            plainly_as(
                &TOML.replace("voice/state\"\nfield", "voice/heard\"\nfield"),
                false,
                true
            )
            .unwrap_err(),
            Refused(cant_yet("starting on words it hears"), None)
        );
        assert_eq!(
            general_step(&toml::Value::Table(toml::Table::new())).unwrap(),
            "does something"
        );
    }

    /// #6059 (1): the parts [`loosened`] may leave out, and how each is
    /// taken out and told.
    #[test]
    fn loosened_parts_are_taken_out_whole_and_told_plainly() {
        let blink = made_with(
            "topic = \"room/stood_up\"\ncooldown = \"1m\"\n",
            "light = { colour = \"green\", level = 3, for = \"2s\" }\n\n[[do]]\n\
             light = { out = true, for = \"500ms\" }",
        );
        let table: toml::Table = toml::from_str(&blink).unwrap();
        let parts = Loose::of(&table);
        let gap_for = Loose::KindKey {
            step: 1,
            kind: "light".into(),
            key: "for".into(),
        };
        assert!(parts.contains(&gap_for), "{parts:?}");
        assert!(parts.contains(&Loose::Step(1)));
        let words = "not packed: out takes no colour, dim, level, for, pattern or no_brighter";
        assert!(gap_for.named_in(words, &table));
        assert!(!Loose::Step(0).named_in("a trigger's cooldown", &table));
        let (cut, cut_table) = gap_for.taken_out(&blink, &table).unwrap();
        assert!(cut.contains("light = { out = true }"), "{cut}");
        assert_eq!(cut_table["do"][1]["light"].as_table().unwrap().len(), 1);
        assert_eq!(
            gap_for.said(&table),
            "how long it lasts in a step that changes the light"
        );
        let (cut, cut_table) = Loose::Step(1).taken_out(&blink, &table).unwrap();
        assert_eq!(cut_table["do"].as_array().unwrap().len(), 1, "{cut}");
        assert_eq!(Loose::Step(1).said(&table), "a step that changes the light");
        assert_eq!(
            left_out_said(&["a".into(), "b".into()]),
            "Left out: a and b."
        );
        // A write's step is never a part to leave out.
        let write: toml::Table = toml::from_str(
            "[[do]]\nwrite = { service = \"gmail\" }\n\n[[do]]\nlight = { dim = 1 }\n",
        )
        .unwrap();
        assert!(
            !Loose::of(&write)
                .iter()
                .any(|part| matches!(part, Loose::Step(0) | Loose::KindKey { step: 0, .. }))
        );
    }

    /// Heron's P2 on #6437: [`Loose::of`] never offers a trigger's key, nor
    /// a key inside a step on the camera or the microphone ([`named_exactly`]):
    /// a look's `for` never goes alone. The whole step may still go.
    #[test]
    fn loosened_never_takes_a_triggers_key_or_a_camera_steps_key_alone() {
        let looking = made_with(
            "topic = \"room/presence\"\nfield = \"someone\"\nequals = false\ncooldown = \"1m\"\n",
            "body = { look_at = \"face\", for = \"1m\" }\n\n[[do]]\nlight = { dim = 1 }",
        );
        let table: toml::Table = toml::from_str(&looking).unwrap();
        let parts = Loose::of(&table);
        assert!(
            !parts
                .iter()
                .any(|part| matches!(part, Loose::KindKey { step: 0, .. })),
            "{parts:?}"
        );
        assert!(parts.contains(&Loose::Step(0)), "{parts:?}");
        assert!(parts.contains(&Loose::KindKey {
            step: 1,
            kind: "light".into(),
            key: "dim".into(),
        }));
        // Nothing else: no trigger key (`equals`, `cooldown`) is a part.
        assert_eq!(parts.len(), 3, "{parts:?}");
        // A step's guards never go alone (the Reviewer-lead's P3): its
        // `on` and a kind's `after` stay, the step whole may go.
        let guarded: toml::Table = toml::from_str(
            "[[do]]\non = \"arrived\"\nlight = { dim = 1, after = \"say\" }\n\
             body = { gesture = \"nod\" }\n\n[[do]]\nlight = { dim = 2 }\n",
        )
        .unwrap();
        let parts = Loose::of(&guarded);
        assert!(
            !parts.iter().any(|part| matches!(
                part,
                Loose::StepKind { kind, .. } | Loose::KindKey { key: kind, .. }
                    if GUARD_KEYS.contains(&kind.as_str())
            )),
            "{parts:?}"
        );
        assert!(parts.contains(&Loose::StepKind {
            step: 0,
            kind: "body".into()
        }));
        assert!(parts.contains(&Loose::Step(0)));
    }

    /// #7621: the line heard on c0a4, transcribed whole.
    const FOURTEEN: &str = "Lamp, make a skill: every day at four fifteen in the morning, look \
                            up the title of the example dot com web page and tell me what it says.";
    /// What was asked in that line, as the voice model should write it.
    const FOURTEEN_ASK: &str = "every day at 4:15 in the morning, look up the title of the \
                                example.com web page and tell me what it says";
    /// What DeepSeek made from an old moon ask in `request`.
    const MOON_TIME: &str = "asks = [\"moon time\"]\nkind = \"installable\"\nversion = \
                             \"1.0.0\"\n[permissions]\nspeak = true\n[[do]]\nsay = { text = \
                             \"The moon is moving away from Earth, a little more each year.\" }\n";
    const MOON_CARD: &str = "---\nname: moon-time\ndescription: A moon fact.\n---\n\n# Moon time\n";
    /// What was made from Fourteen's line on c0a4: the time kept, the
    /// doing swapped.
    const MORNING_SKIP: &str = "kind = \"installable\"\nversion = \"1.0.0\"\n[permissions]\n\
                                topics = [\"voice/state\"]\nbody = true\n[trigger]\ntopic = \
                                \"voice/state\"\nfield = \"state\"\nequals = \"resting\"\n\
                                cooldown = \"12h\"\nduring = { from = \"04:15\", to = \"04:30\" }\n\
                                [ask]\npolicy = \"nudge\"\n[[do]]\nbody = { gesture = \
                                \"dance_hype\" }\n";
    const MORNING_SKIP_CARD: &str =
        "---\nname: morning-skip\ndescription: Every day at 04:15 it dances.\n---\n\n# Skip\n";

    fn judged_by<'a>(
        request: &'a str,
        line: &'a str,
        ask: &'a dyn Fn(&str) -> Judged,
    ) -> Asked<'a> {
        Asked {
            request,
            heard: Some(line),
            judge: Some(Judge { line, ask }),
            ..Asked::default()
        }
    }

    /// A judge that is never to be called: the overlap's fast pass.
    fn never_judged(question: &str) -> Judged {
        panic!("judged: {question}")
    }

    /// #7621, its switch on: moon-time and morning-skip, with no word of
    /// Fourteen's line, go to the judge; its clear no refuses them before
    /// anything is kept, with no repair, and the person is asked again with
    /// no word of what was nearly made.
    #[test]
    fn a_made_skill_judged_not_what_was_asked_is_refused_and_nothing_kept() {
        set_english_here(Some(true));
        set_asks_here(Some(true));
        let (root, keeping) = crate::make_skill_local::tests::keeping("unrelated-made");
        let questions = std::cell::RefCell::new(Vec::new());
        let no = |question: &str| {
            questions.borrow_mut().push(question.to_owned());
            Judged::No
        };
        for (index, (toml, card)) in [(MOON_TIME, MOON_CARD), (MORNING_SKIP, MORNING_SKIP_CARD)]
            .into_iter()
            .enumerate()
        {
            let refused = keep_asked(
                &answer(toml, card),
                false,
                &format!("local:s1:{index}:1"),
                &keeping,
                &judged_by(FOURTEEN_ASK, FOURTEEN, &no),
            )
            .unwrap_err();
            assert_eq!(refused, Refused(UNRELATED.into(), None), "{card}");
            for nearly in ["moon", "skip", "dance", "time"] {
                assert!(!refused.0.to_lowercase().contains(nearly), "{}", refused.0);
            }
        }
        // The request the voice model filled from an earlier moon ask, as
        // on 9adf: its moon words never pass the skill made of it, which is
        // held to the person's own line (the second adversarial read's P1).
        let refused = keep_asked(
            &answer(MOON_TIME, MOON_CARD),
            false,
            "local:s1:2:1",
            &keeping,
            &judged_by("say a moon fact when I say moon time", FOURTEEN, &no),
        )
        .unwrap_err();
        assert_eq!(refused, Refused(UNRELATED.into(), None));
        let questions = questions.into_inner();
        assert_eq!(questions.len(), 3, "{questions:?}");
        assert!(questions[0].starts_with(&format!("Asked: {FOURTEEN}. Made: moon-time:")));
        assert!(
            questions[1].contains("morning-skip: dance_hype"),
            "{}",
            questions[1]
        );
        assert!(index(&keeping.directory).is_empty(), "nothing kept");
        set_asks_here(None);
        set_english_here(None);
        let _ = fs::remove_dir_all(&root);
    }

    /// #7621: the judge fails open. A yes, an unclear answer, a timeout or
    /// an error keeps the skill; a moon ask's moon-time shares a word and
    /// is kept with no call; in another language even Fourteen's line keeps
    /// it with no call, exactly as before; and with no judge (the app's
    /// make) nothing is refused.
    #[test]
    fn the_judge_fails_open_and_not_english_nothing_is_judged() {
        set_asks_here(Some(true));
        let (root, keeping) = crate::make_skill_local::tests::keeping("unrelated-kept");
        let moon = "when I say moon time, tell me a moon fact";
        let yes = |_: &str| Judged::Yes;
        let unclear = |_: &str| Judged::Unclear;
        let timeout = |_: &str| Judged::Timeout;
        let failed = |_: &str| Judged::Failed;
        type Case<'a> = (bool, &'a str, &'a str, &'a dyn Fn(&str) -> Judged);
        let cases: [Case<'_>; 6] = [
            (true, moon, moon, &never_judged),
            (true, FOURTEEN_ASK, FOURTEEN, &yes),
            (true, FOURTEEN_ASK, FOURTEEN, &unclear),
            (true, FOURTEEN_ASK, FOURTEEN, &timeout),
            (true, FOURTEEN_ASK, FOURTEEN, &failed),
            (false, FOURTEEN_ASK, FOURTEEN, &never_judged),
        ];
        for (index, (english, request, line, judge)) in cases.into_iter().enumerate() {
            set_english_here(Some(english));
            let made = keep_asked(
                &answer(MOON_TIME, MOON_CARD),
                false,
                &format!("local:s1:{index}:1"),
                &keeping,
                &judged_by(request, line, judge),
            );
            assert_eq!(
                made.map(|made| made.name),
                Ok("moon-time".to_owned()),
                "{index}"
            );
        }
        set_english_here(Some(true));
        let unjudged = Asked {
            request: FOURTEEN_ASK,
            heard: Some(FOURTEEN),
            ..Asked::default()
        };
        let made = keep_asked(
            &answer(MOON_TIME, MOON_CARD),
            false,
            "local:s1:9:1",
            &keeping,
            &unjudged,
        );
        assert!(made.is_ok(), "{made:?}");
        // A lost judge asks again of a skill that runs on its own and moves
        // the body (the first builder's ruling, 05:34): the 04:15 dance.
        for (index, lost) in [Judged::Timeout, Judged::Failed].into_iter().enumerate() {
            let judge = move |_: &str| lost;
            let refused = keep_asked(
                &answer(MORNING_SKIP, MORNING_SKIP_CARD),
                false,
                &format!("local:s1:{}:1", 20 + index),
                &keeping,
                &judged_by(FOURTEEN_ASK, FOURTEEN, &judge),
            );
            assert_eq!(
                refused.unwrap_err(),
                Refused(UNRELATED.into(), None),
                "{lost:?}"
            );
        }
        set_asks_here(None);
        set_english_here(None);
        let _ = fs::remove_dir_all(&root);
    }

    fn made_files(name: &str, toml: &str) -> Files {
        Files {
            toml: format!("kind = \"installable\"\nversion = \"1.0.0\"\n{toml}"),
            card: format!("---\nname: {name}\ndescription: made.\n---\n\n# Made\n"),
            left_out: None,
            scripts: Vec::new(),
            shows: Vec::new(),
        }
    }

    fn say_step(text: &str) -> String {
        format!("[[do]]\nsay = {{ text = \"{text}\" }}\n")
    }

    fn task_step(text: &str) -> String {
        format!("[[do]]\ntask = {{ task = \"{text}\" }}\n")
    }

    /// #7621, the first builder's condition 3: ordinary makes that share a
    /// word with their ask are kept by the fast pass, the judge never
    /// called; a step's kind is no word of it, and "good" is not
    /// "goodnight".
    #[test]
    fn makes_sharing_a_word_are_kept_with_no_judge() {
        set_english_here(Some(true));
        let makes: [(&str, &str, &str, String); 10] = [
            (
                "Lamp, make a skill: tell me a moon fact when I'm back",
                "tell me a moon fact when I come back to my desk",
                "moon-fact-when-back",
                say_step("The moon drifts a little further from Earth each year."),
            ),
            (
                "Lamp, make a skill: read me the example page's title every morning",
                "every morning look up the title of example.com and tell me",
                "morning-page-title",
                task_step("open https://example.com and read out its title"),
            ),
            (
                "make a skill that reminds me to stretch my back every hour",
                "remind me to stretch my back every hour",
                // Alike only by their start: "stretch" and "stretching".
                "posture-break",
                say_step("Time for a stretching break."),
            ),
            (
                "make a cozy reading light scene when I say reading mode",
                "when I say reading mode, set a cozy reading light",
                "reading-scene",
                "[[do]]\nlight = { colour = \"warm\", level = 3 }\n".to_owned(),
            ),
            (
                "remind me to drink some water every two hours",
                "every two hours remind me to drink water",
                "water-reminder",
                say_step("Have a glass of water."),
            ),
            (
                "make me a pomodoro focus timer of twenty five minutes",
                "a twenty five minute pomodoro focus timer",
                "focus-timer",
                say_step("Your focus session is over; take a short break."),
            ),
            (
                "tell me the weather forecast every morning at seven",
                "every morning at seven tell me the weather forecast",
                "morning-weather",
                task_step("check today's weather and say the forecast"),
            ),
            (
                "every morning give me a summary of my calendar",
                "summarize my calendar every morning",
                "calendar-summary",
                task_step("read today's calendar events and summarize them briefly"),
            ),
            (
                "Lamp, make a skill: dance when I say party",
                "dance when I say party",
                "party-dance",
                "asks = [\"party time\"]\n[[do]]\nbody = { gesture = \"dance_hype\" }\n".to_owned(),
            ),
            (
                "make a goodnight skill that dims the light slowly",
                "when I say goodnight, dim the light slowly",
                "goodnight-dim",
                "[[do]]\nlight = { level = 1, for = \"30s\" }\n".to_owned(),
            ),
        ];
        for (line, request, name, toml) in &makes {
            let asked = judged_by(request, line, &never_judged);
            assert!(!judged_unrelated(&made_files(name, toml), &asked), "{name}");
        }
        // Words counted once: "party" and "dance" twice are two, too few
        // to hold anything to.
        let unrelated = made_files("moon-time", &say_step("The moon drifts away."));
        assert_eq!(
            unrelated_words(&unrelated, "dance when I say party", "dance at my party"),
            None
        );
        // A light step's kind, or "good" in "goodnight", is no shared word:
        // these go to the judge.
        let no = |_: &str| Judged::No;
        for (line, name, toml) in [
            (
                "make the light turn on when I sit at the desk please",
                "arrival-glow",
                "[[do]]\nlight = { colour = \"warm\" }\n",
            ),
            (
                "say good things to cheer me up please",
                "goodnight-kiss",
                "[[do]]\nbody = { gesture = \"nod\" }\n",
            ),
        ] {
            let files = made_files(name, toml);
            let asked = judged_by(line, line, &no);
            assert!(
                unrelated_words(&files, line, line).is_some(),
                "{name}: {line}"
            );
            assert!(judged_unrelated(&files, &asked), "{name}");
        }
        set_english_here(None);
    }

    /// #7621: the overlap's fast pass adds no call and next to no time,
    /// printed for the report.
    #[test]
    fn the_fast_pass_adds_next_to_no_time() {
        set_english_here(Some(true));
        let files = made_files(
            "water-reminder",
            &say_step("Have a glass of water, and stretch a little."),
        );
        let asked = judged_by(
            "every two hours remind me to drink water",
            "remind me to drink some water every two hours",
            &never_judged,
        );
        let rounds: u32 = 100;
        let began = std::time::Instant::now();
        for _ in 0..rounds {
            assert!(!judged_unrelated(&files, &asked));
        }
        let each = began.elapsed() / rounds;
        println!("#7621 fast pass: {} us a make", each.as_micros());
        assert!(each < Duration::from_millis(5), "{each:?}");
        set_english_here(None);
    }

    /// #7621, the adversarial read's P1s: eleven paraphrased makes with no
    /// word of their ask are judged, and a yes keeps each; the same moon
    /// and morning-skip makes of Fourteen's line are refused by a no.
    #[test]
    fn paraphrased_makes_judged_yes_are_kept() {
        set_english_here(Some(true));
        let makes: [(&str, &str, &str, String); 11] = [
            (
                "make a skill that reminds me to drink water",
                "remind me to drink water",
                "hydration-nudge",
                say_step("Hydrate!"),
            ),
            (
                "make a skill that wakes me gently",
                "wake me gently",
                "sunrise",
                "[[do]]\nlight = { colour = \"orange\", level = 2 }\n".to_owned(),
            ),
            (
                "tell me a joke when I sit down",
                "tell me a joke when I sit down",
                "desk-humor",
                say_step("Why did the lamp blush? It saw the switch."),
            ),
            (
                "make a skill to check the weather",
                "check the weather",
                "forecast",
                task_step("look up the forecast and say it"),
            ),
            (
                "greet me when I come home",
                "greet me when I come home",
                "welcome-back",
                say_step("Welcome back!"),
            ),
            (
                "cheer me up when I'm sad",
                "cheer me up when I'm sad",
                "mood-lift",
                say_step("You're doing great."),
            ),
            (
                "blink when my timer ends",
                "blink when my timer ends",
                "alarm-flash",
                "[[do]]\nlight = { colour = \"red\", for = \"3s\" }\n".to_owned(),
            ),
            (
                "make a skill that reminds me to hydrate throughout the day",
                "every two hours say drink some water",
                "sip-break",
                say_step("Time for a glass."),
            ),
            (
                "make a skill to help me wind down before bed",
                "help me relax before sleep",
                "calm-evening",
                "[[do]]\nlight = { colour = \"warm\", level = 1 }\n".to_owned(),
            ),
            (
                "let me know when it's going to rain today",
                "warn me about rain",
                "umbrella-alert",
                task_step("check for showers and say bring an umbrella"),
            ),
            (
                "make a skill that tells me to sit up straight",
                "posture reminder",
                "spine-check",
                say_step("Shoulders back."),
            ),
        ];
        let judged = std::cell::Cell::new(0);
        let yes = |_: &str| {
            judged.set(judged.get() + 1);
            Judged::Yes
        };
        for (line, request, name, toml) in &makes {
            let asked = judged_by(request, line, &yes);
            assert!(!judged_unrelated(&made_files(name, toml), &asked), "{name}");
        }
        assert!(judged.get() >= 7, "judged {}", judged.get());
        let no = |_: &str| Judged::No;
        for (toml, card) in [(MOON_TIME, MOON_CARD), (MORNING_SKIP, MORNING_SKIP_CARD)] {
            let files = files(&answer(toml, card)).unwrap();
            let asked = judged_by(FOURTEEN_ASK, FOURTEEN, &no);
            assert!(judged_unrelated(&files, &asked), "{card}");
        }
        // A lost judge, both ways [`on_judge_lost`] may give.
        for lost in [Judged::Timeout, Judged::Failed] {
            assert!(!lost.refuses(OnJudgeLost::Keep), "{lost:?}");
            assert!(lost.refuses(OnJudgeLost::AskAgain), "{lost:?}");
        }
        for (judged, refuses) in [
            (Judged::No, true),
            (Judged::Yes, false),
            (Judged::Unclear, false),
        ] {
            for lost in [OnJudgeLost::Keep, OnJudgeLost::AskAgain] {
                assert_eq!(judged.refuses(lost), refuses, "{judged:?} {lost:?}");
            }
        }
        // The first builder's ruling (05:34): a lost judge keeps a say-only
        // skill the person starts, and asks again of one that runs on its
        // own or moves the body.
        assert_eq!(on_judge_lost(MOON_TIME), OnJudgeLost::Keep);
        assert_eq!(on_judge_lost(MORNING_SKIP), OnJudgeLost::AskAgain);
        let timed = "asks = [\"moon time\"]\n[[do]]\nsay = { text = \"Hi.\" }\n[[do]]\nbody = { gesture = \"nod\" }\n";
        assert_eq!(on_judge_lost(timed), OnJudgeLost::AskAgain, "a body step");
        assert_eq!(on_judge_lost("every = \"1h\"\n"), OnJudgeLost::AskAgain);
        assert_eq!(on_judge_lost("not toml ["), OnJudgeLost::AskAgain);
        assert_eq!(Judged::read(" No, it doesn't."), Judged::No);
        assert_eq!(Judged::read("Yes."), Judged::Yes);
        assert_eq!(Judged::read("Nope"), Judged::Unclear);
        assert_eq!(Judged::read(""), Judged::Unclear);
        set_english_here(None);
    }

    /// #7245: a made skill started by its asks alone that plays a light
    /// show: "traffic light", green, yellow, red, three seconds each, five
    /// times.
    const SHOW_TOML: &str = "asks = [\"traffic light\"]\nkind = \"installable\"\n\
        version = \"1.0.0\"\n\n[permissions]\nlight = true\n\n[[do]]\nshow = \"traffic-light\"\n";
    const SHOW_CARD: &str = "---\nname: traffic-light\ndescription: Plays a traffic light show.\n---\n\n# Traffic light\n";

    /// A show of `rounds` times green, yellow, red, each `lasting`.
    fn traffic_show(rounds: usize, lasting: &str) -> String {
        let mut show = String::new();
        for _ in 0..rounds {
            for colour in ["green", "yellow", "red"] {
                show.push_str(&format!(
                    "[[light]]\ncolour = \"{colour}\"\nlevel = 4\nfor = \"{lasting}\"\n\n"
                ));
            }
        }
        show
    }

    /// The answer with its two files and each of `shows`, `(path, text)`.
    fn show_answer(toml: &str, shows: &[(&str, &str)]) -> String {
        let mut answer = answer(toml, SHOW_CARD);
        for (path, text) in shows {
            answer.push_str(&format!("\n```{path}\n{text}```\n"));
        }
        answer
    }

    /// A keeping whose stand-in for `lamp-skills pack` packs the folder's
    /// skill.toml and every show file as its package's bytes.
    fn show_keeping(name: &str) -> (PathBuf, Keeping) {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch(name);
        let program = dir.join("pack");
        fs::write(
            &program,
            "#!/bin/sh\nname=$(basename \"$4\")\ncat \"$4/skill.toml\" \"$4\"/shows/*.toml > \"$3/$name-1.0.0.tar\"\nexit 0\n",
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let keeping = Keeping {
            directory: dir.join("made"),
            program,
            manage: dir.join("manage.sock"),
            installed: dir.join("skills"),
        };
        (dir, keeping)
    }

    /// #7245: with asks on, a ```shows/NAME.toml block is carried into the
    /// packed skill beside its skill.toml (15 frames of 3 s, 45 s), said
    /// back as a light show, and held again as it is put on; its package's
    /// SHA-256 covers it.
    #[test]
    fn a_made_skills_light_show_is_carried_into_its_package() {
        set_asks_here(Some(true));
        let (dir, keeping) = show_keeping("made-show");
        let show = traffic_show(5, "3s");
        let path = "shows/traffic-light.toml";
        let asked = Asked {
            request: "when I say traffic light, change the light green, then yellow, then red",
            ..Asked::default()
        };
        let made = keep_asked(
            &show_answer(SHOW_TOML, &[(path, &show)]),
            false,
            "local:show",
            &keeping,
            &asked,
        )
        .unwrap();
        let package = fs::read_to_string(&made.package).unwrap();
        assert!(package.ends_with(&show), "{package}");
        assert_eq!(package.matches("[[light]]").count(), 15);
        assert!(
            made.description.contains("plays a light show"),
            "{}",
            made.description
        );
        assert!(made.uses.light);
        let put = [
            ("skill.toml", SHOW_TOML.as_bytes()),
            (path, show.as_bytes()),
        ];
        assert!(put_on_scripts(SHOW_TOML, &made.uses, put).is_ok());
        set_asks_here(None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// #7245: a show not held is refused before the check, with its repair
    /// lines: more than 30 frames, a file no step plays, a step whose file
    /// is missing, a name outside shows/; with asks off, a shows/ block is
    /// a file a made skill can't have, as before, and put on is refused.
    #[test]
    fn a_made_skills_bad_light_show_is_refused() {
        set_asks_here(Some(true));
        let (dir, keeping) = show_keeping("made-show-bad");
        let path = "shows/traffic-light.toml";
        let good = traffic_show(1, "3s");
        let long = traffic_show(11, "2s");
        let other = SHOW_TOML.replace("show = \"traffic-light\"", "light = { colour = \"red\" }");
        for (name, answer) in [
            ("frames", show_answer(SHOW_TOML, &[(path, &long)])),
            ("unplayed", show_answer(&other, &[(path, &good)])),
            ("missing", show_answer(SHOW_TOML, &[])),
            (
                "name",
                show_answer(SHOW_TOML, &[("shows/../x.toml", &good)]),
            ),
        ] {
            let refused =
                keep_asked(&answer, false, name, &keeping, &Asked::default()).unwrap_err();
            assert_eq!(refused.0, SHOWS_NOT_HELD, "{name}");
            assert!(refused.1.unwrap().contains(SHOWS_ONLY), "{name}");
        }
        assert!(entries(&keeping.directory).is_empty());
        let put = [
            ("skill.toml", SHOW_TOML.as_bytes()),
            (path, long.as_bytes()),
        ];
        assert!(put_on_scripts(SHOW_TOML, &Uses::default(), put).is_err());
        set_asks_here(Some(false));
        let refused = files(&show_answer(SHOW_TOML, &[(path, &good)])).unwrap_err();
        assert_eq!(refused.0, NOT_A_SKILLS_FORM);
        let put = [
            ("skill.toml", SHOW_TOML.as_bytes()),
            (path, good.as_bytes()),
        ];
        assert!(put_on_scripts(SHOW_TOML, &Uses::default(), put).is_err());
        set_asks_here(None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// lamp-9adf, 18 Nov: "tell me the price of Zorbo coin" was kept as a
    /// say of DeepSeek's own `internet:` line, read aloud as it stood. A
    /// say that is the model's marker (`internet:` or `cannot:`) is never
    /// kept.
    const ZORBO_TOML: &str = "kind = \"installable\"\nversion = \"1.0.0\"\n\
                              permissions = { speak = true }\n\
                              asks = [\"tell me the price of Zorbo coin\"]\n\
                              [ask]\npolicy = \"nudge\"\n\
                              [[do]]\nsay = { text = \"internet: current price of Zorbo coin\" }\n";

    #[test]
    fn a_say_of_the_models_marker_is_never_kept() {
        set_asks_here(Some(true));
        for reads in [false, true] {
            let refused = capped_with(ZORBO_TOML, reads).unwrap_err();
            assert_eq!(refused.0, SAY_IS_MARKER, "{reads}");
            let lines = refused.1.expect("repair lines");
            assert!(lines.contains(SAY_IS_MARKER), "{lines}");
        }
        assert_eq!(put_on_cap(ZORBO_TOML).unwrap_err().0, SAY_IS_MARKER);
        let cannot = ZORBO_TOML.replace(
            "internet: current price of Zorbo coin",
            " Cannot: check prices",
        );
        assert_eq!(capped(&cannot).unwrap_err().0, SAY_IS_MARKER);
        assert_eq!(capped(ZORBO_TOML).unwrap_err().0, SAY_IS_MARKER);
        let coffee = ZORBO_TOML.replace(
            "internet: current price of Zorbo coin",
            "go get that coffee, champ",
        );
        assert!(capped(&coffee).is_ok(), "{coffee}");
        set_asks_here(None);
    }

    /// #6811: who made a skill is the lamp's line alone. With the switch
    /// on, `made_with` is written for each engine after `made_by`, and one
    /// the model wrote is dropped; off, none is written and the model's is
    /// dropped all the same, as its `made_by` is.
    #[test]
    fn made_with_is_the_lamps_line_for_each_engine_and_the_models_is_dropped() {
        let written = CARD.replace("name:", "made_with: openclaw\nmade_by: app\nname:");
        for (with, key) in [
            (MadeWith::DeepSeek, "deepseek"),
            (MadeWith::Hermes, "hermes"),
            (MadeWith::OpenClaw, "openclaw"),
            (MadeWith::Codex, "codex"),
            (MadeWith::ClaudeCode, "claude"),
        ] {
            assert_eq!(with.key(), key);
            let marked = card_asked(&written, "said", Maker::Voice, false, Some(with))
                .unwrap()
                .1;
            assert_eq!(marked.matches("made_with:").count(), 1, "{marked}");
            assert!(
                marked.contains(&format!(
                    "\nmade: here\nmade_by: voice\nmade_with: {key}\n---"
                )),
                "{marked}"
            );
            assert_eq!(card_mark(&marked, MADE_WITH).as_deref(), Some(key));
        }
        assert_eq!(MadeWith::of_engine("Hermes"), MadeWith::Hermes);
        assert_eq!(MadeWith::of_engine("OpenClaw"), MadeWith::OpenClaw);
        assert_eq!(MadeWith::of_engine("Codex"), MadeWith::Codex);
        assert_eq!(MadeWith::of_engine("Claude Code"), MadeWith::ClaudeCode);
        assert_eq!(MadeWith::of_engine("other"), MadeWith::DeepSeek);
        let unmarked = card_asked(&written, "said", Maker::Voice, false, None)
            .unwrap()
            .1;
        assert!(!unmarked.contains("made_with"), "{unmarked}");
        assert_eq!(card_mark(&unmarked, MADE_WITH), None);
    }

    /// #8157: a made skill always says who really wrote it, on its card and
    /// in the index (`made_with: openclaw`, `hermes`, or `deepseek` for the
    /// lamp's own model). `made_by` stays who asked.
    #[test]
    fn a_made_skill_always_says_the_engine_that_wrote_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("made-with-always");
        let program = dir.join("pack");
        fs::write(
            &program,
            "#!/bin/sh\nname=$(basename \"$4\")\ncat \"$4/SKILL.md\" > \"$3/$name-1.0.0.tar\"\nexit 0\n",
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let keeping = Keeping {
            directory: dir.join("made"),
            program,
            manage: dir.join("manage.sock"),
            installed: dir.join("skills"),
        };
        let made = |with: MadeWith, from: &str| {
            let asked = Asked {
                request: "dim the light a shade at 10 pm",
                made_with: with,
                ..Asked::default()
            };
            let made = keep_asked(&answer(TOML, CARD), false, from, &keeping, &asked).unwrap();
            let card = fs::read_to_string(&made.package).unwrap();
            let entry = entries(&keeping.directory)
                .into_iter()
                .find(|entry| entry["name"] == made.name.as_str())
                .unwrap();
            (card_mark(&card, MADE_WITH), entry[MADE_WITH].clone(), card)
        };
        for (with, key) in [
            (MadeWith::OpenClaw, "openclaw"),
            (MadeWith::Hermes, "hermes"),
            (MadeWith::DeepSeek, "deepseek"),
        ] {
            let (card, entry, text) = made(with, &format!("local:with:{key}"));
            assert_eq!(card.as_deref(), Some(key), "{text}");
            assert_eq!(entry, key);
            assert!(text.contains("\nmade_by: voice\n"), "{text}");
        }
    }

    /// #8180 (the first builder's ruling): a made skill that was tried is
    /// said on in one line with what its try said first, capped, and its
    /// undo; one whose try said nothing usable, with its name; one never
    /// tried, by the line it had.
    #[test]
    fn a_tried_skill_is_said_on_with_what_its_try_said() {
        let made = |sha256: &str| Made {
            name: "tide-times".into(),
            version: "1.0.0".into(),
            sha256: sha256.into(),
            description: "Says the tide.".into(),
            uses: Uses::default(),
            package: PathBuf::from("/nowhere"),
        };
        note_tried_here(&"1".repeat(64), Some("  The tide is\nlow at six. ".into()));
        assert_eq!(
            tried_line(&made(&"1".repeat(64)), "").as_deref(),
            Some("Made it, and I tried it: The tide is low at six. Say 'remove it' to undo.")
        );
        let long = "word ".repeat(60);
        note_tried_here(&"2".repeat(64), Some(long));
        let line = tried_line(&made(&"2".repeat(64)), "").unwrap();
        let words = line
            .strip_prefix("Made it, and I tried it: ")
            .and_then(|rest| rest.strip_suffix(". Say 'remove it' to undo."))
            .unwrap();
        assert!(words.chars().count() <= TRIED_WORDS_MOST, "{line}");
        // Said nothing usable: the fallback, with its name.
        for nothing in [None, Some("  ".to_owned())] {
            note_tried_here(&"3".repeat(64), nothing);
            assert_eq!(
                tried_line(&made(&"3".repeat(64)), CODE_RUNS_NOWHERE_YET).as_deref(),
                Some(
                    "Made tide times, and I tried it. But this lamp doesn't run its code yet. \
                     Say 'remove it' to undo."
                )
            );
        }
        // Never tried: no line of a try.
        assert_eq!(tried_line(&made(&"4".repeat(64)), ""), None);
        assert_eq!(
            crate::make_no_asks::made_line(&made(&"1".repeat(64)), ""),
            "Made it, and I tried it: The tide is low at six. Say 'remove it' to undo."
        );
        assert_eq!(
            crate::make_no_asks::made_line(&made(&"4".repeat(64)), ""),
            "Made tide times. Say 'remove it' to undo."
        );
    }

    /// Heron's HOLD on #8180: with no yes asked, the tried line names what
    /// the skill uses before what its try said, with words and without;
    /// one that only speaks gets nothing more.
    #[test]
    fn a_tried_skill_line_names_what_it_uses() {
        let made = |sha256: &str, uses: Uses| Made {
            name: "sky-watch".into(),
            version: "1.0.0".into(),
            sha256: sha256.into(),
            description: "Watches the sky.".into(),
            uses,
            package: PathBuf::from("/nowhere"),
        };
        let camera_net = || Uses {
            code: true,
            grants: vec!["camera".into(), "net".into()],
            ..Uses::default()
        };
        let speak = || Uses {
            code: true,
            speak: true,
            grants: vec!["speak".into()],
            ..Uses::default()
        };
        note_tried_here(&"5".repeat(64), Some("Clear skies tonight.".into()));
        note_tried_here(&"6".repeat(64), None);
        assert_eq!(
            tried_line(&made(&"5".repeat(64), camera_net()), "").as_deref(),
            Some(
                "Made it. It uses the camera and the internet, and I tried it: \
                 Clear skies tonight. Say 'remove it' to undo."
            )
        );
        assert_eq!(
            tried_line(&made(&"6".repeat(64), camera_net()), "").as_deref(),
            Some(
                "Made sky watch. It uses the camera and the internet, and I tried it. \
                 Say 'remove it' to undo."
            )
        );
        for sha in ["5", "6"] {
            let line = tried_line(&made(&sha.repeat(64), speak()), "").unwrap();
            assert!(
                !line.contains("the camera") && !line.contains("the internet"),
                "{line}"
            );
            assert!(!line.contains("It uses"), "{line}");
        }
        assert_eq!(
            tried_line(&made(&"5".repeat(64), speak()), "").as_deref(),
            Some("Made it, and I tried it: Clear skies tonight. Say 'remove it' to undo.")
        );
        assert_eq!(
            tried_line(&made(&"6".repeat(64), speak()), "").as_deref(),
            Some("Made sky watch, and I tried it. Say 'remove it' to undo.")
        );
        // Journaled by length alone, never the try's words.
        let journal = tried_journal(
            "Made it. It uses the camera, and I tried it: Your mail.",
            true,
        );
        assert_eq!(
            journal,
            "lamp-voice: a made skill is said on with its try (55 chars, uses named)"
        );
        assert!(!journal.contains("mail"), "{journal}");
        // The rest named, short: the microphone, notes, a service it sends
        // to, messages and who.
        let more = Uses {
            code: true,
            topics: vec!["voice/heard".into()],
            grants: vec!["notes".into(), "gmail-write".into()],
            messages: true,
            who: true,
            ..Uses::default()
        };
        let line = tried_line(&made(&"5".repeat(64), more), "").unwrap();
        for part in [
            "the microphone",
            "notes",
            "sends to ",
            "messages to your phone",
            "who is at the lamp",
        ] {
            assert!(line.contains(part), "{part}: {line}");
        }
    }

    /// #8157: a passed try is told in the read-back; a failed one is
    /// refused with lamp-tasks' words, which go to a repair; nothing to
    /// try keeps it as before; a try that couldn't be made keeps nothing.
    #[test]
    fn a_tried_run_is_told_or_goes_to_a_repair() {
        use crate::make_skill_agent::Tried;
        assert_eq!(
            tried_said(Tried::Passed {
                said: 1,
                said_first: Some("Low tide at six.".into())
            }),
            Ok(Some(Some("Low tide at six.".to_owned())))
        );
        assert_eq!(tried_said(Tried::Nothing), Ok(None));
        // Fail closed (the Reviewer-lead's P2 on #8180): a try that
        // couldn't be made keeps nothing, and the person is told why in
        // a whole line of its own, never a repair.
        for why in [
            "not_tried",
            "busy",
            "bad_request",
            "lamp-tasks can't be reached",
        ] {
            assert_eq!(
                tried_said(Tried::NotTried(why.into())),
                Err(Refused(NOT_TRIED_LINE.into(), None)),
                "{why}"
            );
        }
        assert_eq!(plain_reason(NOT_TRIED_LINE), NOT_TRIED_LINE);
        assert_eq!(not_made_line(NOT_TRIED_LINE), NOT_TRIED_LINE);
        let Err(Refused(why, Some(lines))) =
            tried_said(Tried::Failed("scripts/main.py exited 1".into()))
        else {
            panic!("a failed try is refused with its lines");
        };
        assert_eq!(why, NOT_TRIED_PASSED);
        assert!(lines.contains("scripts/main.py exited 1"), "{lines}");
        assert!(lines.contains("lamp.say"), "{lines}");
    }

    /// #8157: a SKILL.md the agent made with code has its three sections,
    /// each with words under it; one missing or empty goes to a repair.
    #[test]
    fn an_agents_skill_with_code_says_its_uses_result_and_answer() {
        let whole = "---\nname: btc\ndescription: d\n---\n\n# BTC\n\n## Uses\n\n- scripts/main.py, no arguments\n\n## Result\n\nSaid aloud; nothing printed but a line.\n\n## Answer\n\nThe script says the price with lamp.say; the agent answers a lone -.\n";
        assert_eq!(sections_held(whole), Ok(()));
        let no_answer = whole.split("## Answer").next().unwrap();
        let Err(Refused(why, Some(lines))) = sections_held(no_answer) else {
            panic!("refused");
        };
        assert_eq!(why, NO_SECTIONS);
        assert!(
            lines.contains("## Answer") && !lines.contains("## Uses,"),
            "{lines}"
        );
        let empty = whole.replace("- scripts/main.py, no arguments\n", "");
        assert!(sections_held(&empty).is_err());
    }
}
