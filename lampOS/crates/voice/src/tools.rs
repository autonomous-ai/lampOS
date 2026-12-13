//! What the model may do other than speak.
//!
//! A Live session can be told of functions and asks for one by name
//! (`lamp-gemini`, `SessionConfig::tools`). The voice declares two kinds and
//! runs neither itself:
//!
//! - **`not_for_me`**, its own. A session has had only one thing to do with
//!   what it hears: answer it. On lamp-4ace on 2026-10-13, of 23 new
//!   sessions that heard two people talking to each other, 7 spoke words to
//!   them and 3 more made a sound, whether or not the session had been told
//!   how the room was. With this function the model has something else to
//!   do with speech that is not for it, and when it does it, whatever sound
//!   the service still sends for that request is dropped before the speaker.
//!   Off unless the service's environment says `on`: what it does to those
//!   counts, and what it costs an ordinary answer, has not been measured.
//! - **The executive's**, read from the file it keeps in its directory
//!   (`tools.json`) each time a session opens, so that they appear when the
//!   executive starts and go when its directory does. A call is sent to its
//!   socket (`call.sock`) and waited for no longer than [`ASK_DEADLINE`];
//!   with the executive gone, late or unreadable the model is told so in
//!   words it can say, and the voice goes on. The voice never waits on the
//!   executive for anything else.
//!
//! - **`the_time`**, its own too, answered here at once from the lamp's
//!   clock. A session is told the time when it opens and may run for hours:
//!   on lamp-4ace on 2026-10-14 one opened at 10:48 told someone at 11:17
//!   that it was "roughly around ten forty-five". Off unless the service's
//!   environment says `on` ([`CLOCK_ENVIRONMENT`]).
//!
//! Every call is answered, whatever becomes of it: the service generates
//! nothing more for a request until its calls are.

use lamp_gemini::{Tool, ToolCall};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[cfg(test)]
#[path = "tools/schedule_integration_tests.rs"]
mod schedule_integration_tests;

#[path = "tools/schedule_asked.rs"]
pub mod schedule_asked;

#[path = "tools/reminders_asked.rs"]
pub mod reminders_asked;

#[path = "tools/skill_asked.rs"]
pub mod skill_asked;

#[path = "tools/make_skill_asked.rs"]
pub mod make_skill_asked;

#[path = "tools/walk_runtime.rs"]
pub(crate) mod walk_runtime;

#[path = "tools/schedule_whose.rs"]
pub mod schedule_whose;

/// Where the coordinator reads whether the model may say a thing was not
/// for it. `on` only.
pub const ENVIRONMENT: &str = "LAMP_TOOLS";
/// The provider worker's flag for it.
pub const FLAG: &str = "--tools";
/// Where the coordinator reads the executive's directory: an absolute path.
pub const ACTIONS_ENVIRONMENT: &str = "LAMP_ACTIONS_DIR";
/// The provider worker's flag for it, followed by the path.
pub const ACTIONS_FLAG: &str = "--actions-dir";
/// Where the coordinator reads the skills' own folder, `lamp-skills
/// --tools-dir`: an absolute path.
pub const SKILLS_ENVIRONMENT: &str = "LAMP_SKILLS_DIR";
/// The provider worker's flag for it, followed by the path.
pub const SKILLS_FLAG: &str = "--skills-dir";

/// The function the model calls instead of speaking.
pub const NOT_FOR_ME: &str = "not_for_me";
/// The function the model calls to know the time now.
pub const THE_TIME: &str = "the_time";
/// Where the coordinator reads whether the model may ask the time. `on`
/// only.
pub const CLOCK_ENVIRONMENT: &str = "LAMP_CLOCK";
/// The provider worker's flag for it.
pub const CLOCK_FLAG: &str = "--clock";
/// Where the coordinator reads whether [`THE_TIME`] takes a place
/// (`LAMP_TIME_PLACES`, #1547): `on` only, and only with [`CLOCK_ENVIRONMENT`].
pub const PLACES_ENVIRONMENT: &str = "LAMP_TIME_PLACES";
/// The provider worker's flag for it, right after [`CLOCK_FLAG`].
pub const PLACES_FLAG: &str = "--time-places";
/// Only the exact value `on` permits the six Schedule tool names.
pub const SCHEDULE_TOOLS_ENVIRONMENT: &str = "LAMP_SCHEDULE_TOOLS";
pub const SCHEDULE_TOOLS_FLAG: &str = "--schedule-tools";
/// Independent permission for provider requests carrying a due reminder.
pub const SCHEDULE_SPEAK_ENVIRONMENT: &str = "LAMP_SCHEDULE_SPEAK";
pub const SCHEDULE_SPEAK_FLAG: &str = "--schedule-speak";
pub const SCHEDULE_NAMES: [&str; 6] = [
    "set_timer",
    "set_reminder",
    "repeat_reminder",
    "list_reminders",
    "cancel_reminder",
    "snooze_reminder",
];
/// The executive's list of functions, in its directory.
pub const CATALOG_FILE: &str = "tools.json";
/// The executive's socket, in its directory.
pub const CALL_SOCKET: &str = "call.sock";
/// The skills' folder in the executive's directory, where `lamp-skills
/// --tools-dir` kept its `tools.json` and `call.sock` before they had a
/// folder of their own ([`Settings::skills`]): systemd removed it with the
/// executive's at each of its restarts, and the skills, sandboxed, could
/// not make it again (lamp-4ace, 19 Oct 04:33). Still read and called,
/// after the skills' own, for one release, so a voice and skills from
/// different builds still meet ([`skills_folders`]).
pub const SKILLS_DIR: &str = "skills";
/// The longest a call waits for the executive, connecting included. A
/// person hears nothing while it waits.
pub const ASK_DEADLINE: Duration = Duration::from_millis(1_500);
/// The most the executive's list or one of its answers may be.
const MAX_CATALOG_BYTES: u64 = 65_536;
const MAX_ANSWER_BYTES: u64 = 8_192;

/// The last `remember` kept in a person's scope by the one-face rule
/// (`LAMP_PERSON_SCOPE_ONE_FACE`), one per worker and session (at most
/// [`ONE_FACE_KEPT_SESSIONS`]): its request and whose it is. A bare
/// "forget that" on that person's very next line, with no other memory
/// call before it on that line, is about that keep, so it is never run as
/// the room's `forget_last` ([`one_face_just_kept`]). Stock 10538 on
/// lamp-06c1 (6 Nov, S1 req 261/262, C88): the umbrella kept as Olivia's,
/// "forget that" run as the room's `forget_last`, which took the room's
/// Wi-Fi name instead. Nor is it run in their scope: forgetting needs the
/// mouth seen speaking (the memory owner, 16:49 on #5385: "tạm thời chưa
/// cho xóa nếu ko detect đc mở miệng"), so nothing is forgotten and the
/// lamp asks them to look at it ([`ONE_FACE_JUST_KEPT`]). With
/// `LAMP_MEMORY_REPLACES` the kept thing's id goes with it: with
/// `LAMP_ONE_FACE_FORGETS_ON_YES`, the second route holds that bare forget
/// as the forget of that id for their yes ([`one_face_kept_why`]). The
/// second route's calls run in its own worker's process, on the thread that
/// asks (`provider_worker::answered_scoped`), so the mark and its peek are
/// the same process's.
#[allow(clippy::type_complexity)]
static ONE_FACE_KEPT: std::sync::Mutex<
    Vec<(
        crate::memory_scope::RequestKey,
        String,
        Instant,
        Option<u64>,
    )>,
> = std::sync::Mutex::new(Vec::new());
const ONE_FACE_KEPT_SESSIONS: usize = 4;

/// What the model is told for a bare forget right after a one-face keep
/// ([`ONE_FACE_KEPT`]): nothing forgotten, theirs or the room's, as
/// forgetting needs the mouth seen speaking (the memory owner, 16:49 on
/// #5385).
const ONE_FACE_JUST_KEPT: &str = "Nothing was forgotten: I couldn't see who was asking. Tell them, in the language they spoke, \"I'll forget that when I can see you say it.\"";

/// What the model is told for any other bare forget on a one-face line:
/// nothing forgotten, never the room's last kept thing on a guess (Jarvis's
/// P2 2 on #5608: the room's Wi-Fi name), and it asks which.
const ONE_FACE_BARE_FORGET: &str = "Nothing was forgotten yet: I couldn't tell which thing \"that\" is. Ask them once which thing to forget, in a few words.";

/// What the model is told for a forget naming what or which on a one-face
/// line (#5627): nothing forgotten, theirs or the room's, as one known face
/// counts for saving and recall, never for forgetting, until the mouth is
/// seen (the memory owner, 16:49 on #5385). It asks them to say it again
/// where the lamp can see them.
const ONE_FACE_NAMED_FORGET: &str = "Nothing was forgotten: I couldn't see who was asking, and I only forget something when I can see the person say it. Tell them, in the language they spoke, \"I'll forget that when I can see you say it. Look at me and say it again.\"";

/// Whether `a` and `b` are requests of the same worker and session.
fn same_session(a: &crate::memory_scope::RequestKey, b: &crate::memory_scope::RequestKey) -> bool {
    a.worker == b.worker && a.session == b.session
}

/// Marks request `key`'s keep as `person`'s by the one-face rule
/// ([`ONE_FACE_KEPT`]), with the kept thing's `id` when the memory told
/// it, in place of its session's earlier one.
fn one_face_kept(key: crate::memory_scope::RequestKey, person: String, id: Option<u64>) {
    if let Ok(mut kept) = ONE_FACE_KEPT.lock() {
        kept.retain(|(at, ..)| !same_session(at, &key));
        if kept.len() == ONE_FACE_KEPT_SESSIONS {
            kept.remove(0);
        }
        kept.push((key, person, Instant::now(), id));
    }
}

/// [`one_face_kept`] for a test of the second route's bare-forget hold.
#[cfg(test)]
pub(crate) fn one_face_kept_for_test(
    key: crate::memory_scope::RequestKey,
    person: String,
    id: Option<u64>,
) {
    one_face_kept(key, person, id);
}

/// The kept id of the keep a bare forget in request `key` is about, on a
/// line `person`'s by the one-face rule: the same worker and session, a
/// request after it, the same person, within
/// [`crate::remember::HELD_FORGET_FOR`], with its id known. Not only the
/// request right after it (row 8654 L2, lamp-06c1: the model asked "forget
/// that" back in words, and the bare forget it called on their yes, the
/// keep's request + 2, was refused). The session's mark is its latest
/// one-face keep, and a forget by what or which ends it. Peeked, never
/// taken: the mark stays for the provider route's refusal.
#[cfg(test)]
pub(crate) fn one_face_just_kept_id(
    key: crate::memory_scope::RequestKey,
    person: &str,
) -> Option<u64> {
    one_face_kept_mark(key, person).map(|(_, id)| id)
}

/// [`one_face_just_kept_id`] with the request that kept it: `(request, id)`.
#[cfg(test)]
pub(crate) fn one_face_kept_mark(
    key: crate::memory_scope::RequestKey,
    person: &str,
) -> Option<(u64, u64)> {
    one_face_kept_why(key, person).ok()
}

/// [`one_face_kept_mark`], or why it gives nothing, in a journal's machine
/// words (row 8654 L2: the hold refused with no line saying which check):
/// `no_mark` (none this session), `other_person`, `not_later`, `too_old`
/// or `no_id`.
pub(crate) fn one_face_kept_why(
    key: crate::memory_scope::RequestKey,
    person: &str,
) -> Result<(u64, u64), &'static str> {
    let kept = ONE_FACE_KEPT.lock().map_err(|_| "no_mark")?;
    let Some((at, whose, when, id)) = kept.iter().find(|(at, ..)| same_session(at, &key)) else {
        return Err("no_mark");
    };
    if whose != person {
        Err("other_person")
    } else if at.request >= key.request {
        Err("not_later")
    } else if when.elapsed() > crate::remember::HELD_FORGET_FOR {
        Err("too_old")
    } else {
        (*id).map(|id| (at.request, id)).ok_or("no_id")
    }
}

/// Every [`ONE_FACE_KEPT`] mark let go, for a test of a keep the memory
/// route left unmarked (row 8654 L2).
#[cfg(test)]
pub(crate) fn one_face_kept_clear_for_test() {
    if let Ok(mut kept) = ONE_FACE_KEPT.lock() {
        kept.clear();
    }
}

/// Whether a bare forget in request `key`, on a line `person`'s by the
/// one-face rule, is the keep their previous line just made
/// ([`ONE_FACE_KEPT`]): the same worker and session, the request right
/// after it, within [`crate::remember::HELD_FORGET_FOR`]. Taken once.
fn one_face_just_kept(key: crate::memory_scope::RequestKey, person: &str) -> bool {
    let Ok(mut kept) = ONE_FACE_KEPT.lock() else {
        return false;
    };
    let Some(at) = kept.iter().position(|(at, ..)| same_session(at, &key)) else {
        return false;
    };
    let (at, whose, when, _) = kept.remove(at);
    at.request.checked_add(1) == Some(key.request)
        && whose == person
        && when.elapsed() <= crate::remember::HELD_FORGET_FOR
}

/// What the worker was told by its flags.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Settings {
    /// The model may call [`NOT_FOR_ME`].
    pub decline: bool,
    /// The executive's directory.
    pub exec: Option<PathBuf>,
    /// The skills' own folder (`lamp-skills --tools-dir`): their
    /// `tools.json` and `call.sock`, read and called as the executive's
    /// are, after it.
    pub skills: Option<PathBuf>,
    /// The memory's socket ([`crate::remember`]).
    pub memory: Option<PathBuf>,
    /// The model may call [`THE_TIME`].
    pub clock: bool,
    /// [`THE_TIME`] takes a place, and its answer says whose time it is
    /// (`--time-places`, #1547). Only with `clock`.
    pub places: bool,
    /// Work handed to an agent elsewhere ([`crate::agent_tasks`]).
    pub tasks: Option<crate::agent_tasks::Place>,
    /// A skill may be made by voice, by the lamp's own model
    /// (`LAMP_MAKE_SKILL=on`, [`crate::make_skill_local`]), with or without
    /// the tasks part.
    pub make_skill: bool,
    /// Schedule tools may be declared and routed to Actions.
    pub schedule_tools: bool,
    /// A typed due-reminder request may be considered by the provider.
    pub schedule_speak: bool,
    /// The eyes' request socket, for remembering faces
    /// ([`crate::known_faces`]).
    pub who: Option<PathBuf>,
    /// A name is kept only if the person said it, and a face keeps one
    /// name (`LAMP_NAMES=checked`, [`crate::known_faces::said_by_them`]).
    pub names_checked: bool,
    /// Save only the face seen speaking this exact request.
    pub remember_speaker: bool,
    /// The person at the lamp may say yes or no to being named in Who was
    /// here (`LAMP_WHO_WAS_HERE_NAMES=on`, [`crate::known_faces::TELL`]).
    pub who_visits: bool,
    /// A face added from a photo is asked about, and its person's yes or
    /// no told to the eyes (`LAMP_PHOTO_FACES=on`, [`crate::photo_faces`]).
    pub photo_faces: bool,
    /// The serving session's folder, for marking a bad moment
    /// ([`crate::marked`]).
    pub mark: Option<PathBuf>,
    /// The onboarding file, whose mailbox the model's reports go to
    /// ([`crate::onboarding`]).
    pub onboarding: Option<PathBuf>,
    /// The skills are reached through one function, `use_skill`
    /// ([`crate::use_skill`], `LAMP_USE_SKILL=on`), not one each.
    pub use_skill: bool,
    /// The person may stop health and crash reports by voice
    /// ([`crate::reports_stop`], `LAMP_REPORTS=on`, #1683).
    pub reports_stop: bool,
    /// The owner's desk and Hydrate bottles read by voice
    /// ([`crate::devices_tools`], `LAMP_DEVICES=on`, #7470).
    pub devices: bool,
    /// The conversation's watches ([`crate::watches`], `LAMP_WATCH=on`, #7761).
    pub watch: bool,
    /// Typed local recording offers for an explicitly spoken request.
    pub requested_audio: bool,
    /// The person may put the lamp to sleep by voice
    /// ([`crate::sleep_asked`], `LAMP_SLEEP_ASKED=on`, #3748).
    pub sleep_asked: bool,
    /// The owner may turn seen activity on by voice, and anyone off
    /// ([`crate::seen_yes`], `LAMP_SEEN_ACTIVITY=on`, #6543).
    pub seen_activity: bool,
    /// With it, posture too: the offer names it (`LAMP_SEEN_POSTURE=on`).
    pub seen_posture: bool,
    /// With it, the voice's own offer, `offer_desk_noticing`
    /// (`LAMP_SEEN_VOICE_OFFER=on`, off in the product).
    pub seen_voice_offer: bool,
    /// The person at the desk may ask how long they have sat there
    /// ([`crate::desk_time`], `LAMP_DESK_TIME=on`, #7694).
    pub desk_time: bool,
    /// The app's off button turns the lamp off (`LAMP_SHUTDOWN=on`,
    /// shutdown.md): only then is a model with no `prepare_to_unplug` told
    /// to say so ([`crate::without_a_tool`], #4595).
    pub shutdown_from_app: bool,
    /// What touching this lamp's head does, for the one line the model is
    /// told of it ([`crate::without_a_tool::Head`], #8635): set from the
    /// worker's `--head-touch` and `--head-sleep`, never by these flags.
    pub head: crate::without_a_tool::Head,
    /// `lamp-services`' tools folder (`LAMP_SERVICES=on`,
    /// [`crate::services`]): its three functions, read and called as the
    /// skills' folder is, held to the voice's own rules.
    pub services: Option<PathBuf>,
}

/// The provider worker's arguments for what the environment says.
pub fn arguments_from_environment() -> Vec<String> {
    let mut flags = arguments(
        std::env::var(ENVIRONMENT).ok().as_deref(),
        std::env::var(ACTIONS_ENVIRONMENT).ok().as_deref(),
        std::env::var(SKILLS_ENVIRONMENT).ok().as_deref(),
        std::env::var(crate::remember::ENVIRONMENT).ok().as_deref(),
        std::env::var(CLOCK_ENVIRONMENT).ok().as_deref(),
        std::env::var(PLACES_ENVIRONMENT).ok().as_deref(),
    );
    flags.extend(crate::agent_tasks::arguments_from_environment());
    flags.extend(schedule_arguments(
        std::env::var(SCHEDULE_TOOLS_ENVIRONMENT).ok().as_deref(),
        std::env::var(SCHEDULE_SPEAK_ENVIRONMENT).ok().as_deref(),
    ));
    if let Some(socket) = std::env::var(crate::known_faces::ENVIRONMENT)
        .ok()
        .filter(|path| Path::new(path).is_absolute())
    {
        flags.push(crate::known_faces::FLAG.to_owned());
        flags.push(socket);
        flags.extend(crate::known_faces::names_arguments(
            std::env::var(crate::known_faces::NAMES_ENVIRONMENT)
                .ok()
                .as_deref(),
        ));
        if crate::remember_speaker::switched_on(
            std::env::var(crate::remember_speaker::ENVIRONMENT)
                .ok()
                .as_deref(),
        ) {
            flags.push(crate::remember_speaker::FLAG.to_owned());
        }
        flags.extend(crate::known_faces::visits_arguments(
            std::env::var(crate::known_faces::VISITS_ENVIRONMENT)
                .ok()
                .as_deref(),
        ));
        if crate::photo_faces::on() {
            flags.push(crate::photo_faces::FLAG.to_owned());
        }
    }
    flags.extend(crate::marked::arguments_from_environment());
    if let Some(file) = crate::onboarding::switched_on(
        std::env::var(crate::onboarding::ENVIRONMENT)
            .ok()
            .as_deref(),
        std::env::var(crate::onboarding::FILE_ENVIRONMENT)
            .ok()
            .as_deref(),
    ) {
        flags.push(crate::onboarding::FLAG.to_owned());
        flags.push(file.display().to_string());
    }
    flags.extend(crate::use_skill::arguments(
        std::env::var(crate::use_skill::ENVIRONMENT).ok().as_deref(),
    ));
    flags.extend(crate::reports_stop::arguments(
        std::env::var(crate::reports_stop::ENVIRONMENT)
            .ok()
            .as_deref(),
    ));
    flags.extend(crate::devices_tools::arguments(
        std::env::var(crate::devices_tools::ENVIRONMENT)
            .ok()
            .as_deref(),
    ));
    flags.extend(crate::watches::arguments(
        std::env::var(crate::watches::ENVIRONMENT).ok().as_deref(),
    ));
    flags.extend(crate::requested_audio::arguments_from_environment());
    flags.extend(crate::sleep_asked::arguments(
        std::env::var(crate::sleep_asked::ENVIRONMENT)
            .ok()
            .as_deref(),
    ));
    flags.extend(crate::without_a_tool::arguments(
        std::env::var(lamp_msgs::SHUTDOWN_SWITCH).ok().as_deref(),
    ));
    flags.extend(crate::seen_yes::arguments_or(
        std::env::var(crate::seen_yes::ENVIRONMENT).ok().as_deref(),
        std::env::var(crate::seen_yes::POSTURE_ENVIRONMENT)
            .ok()
            .as_deref(),
        std::env::var(crate::seen_yes::OFFER_ENVIRONMENT)
            .ok()
            .as_deref(),
        lamp_msgs::consent::noticing_by_default(),
    ));
    flags.extend(crate::services::arguments(
        std::env::var(crate::services::ENVIRONMENT).ok().as_deref(),
    ));
    flags.extend(crate::desk_time::arguments(
        std::env::var(crate::desk_time::ENVIRONMENT).ok().as_deref(),
    ));
    flags
}

pub(crate) fn schedule_arguments(tools: Option<&str>, speak: Option<&str>) -> Vec<String> {
    let mut flags = Vec::new();
    if tools == Some("on") {
        flags.push(SCHEDULE_TOOLS_FLAG.to_owned());
    }
    // Schedule speech by the parent's own rule: `on`, or `skill`.
    if crate::reminders::speaks(speak) {
        flags.push(SCHEDULE_SPEAK_FLAG.to_owned());
    }
    flags
}

/// The six [`SCHEDULE_NAMES`], and `move_reminder` (#8840), which the
/// executive's catalog offers only with `LAMP_SCHEDULE_MOVE=on`.
pub fn is_schedule_tool(name: &str) -> bool {
    SCHEDULE_NAMES.contains(&name) || name == lamp_actions::schedule::MOVE
}

fn arguments(
    decline: Option<&str>,
    exec: Option<&str>,
    skills: Option<&str>,
    memory: Option<&str>,
    clock: Option<&str>,
    places: Option<&str>,
) -> Vec<String> {
    let mut arguments = Vec::new();
    if decline == Some("on") {
        arguments.push(FLAG.to_owned());
    }
    if let Some(directory) = exec.filter(|path| Path::new(path).is_absolute()) {
        arguments.push(ACTIONS_FLAG.to_owned());
        arguments.push(directory.to_owned());
    }
    if let Some(folder) = skills.filter(|path| Path::new(path).is_absolute()) {
        arguments.push(SKILLS_FLAG.to_owned());
        arguments.push(folder.to_owned());
    }
    if let Some(socket) = memory.filter(|path| Path::new(path).is_absolute()) {
        arguments.push(crate::remember::FLAG.to_owned());
        arguments.push(socket.to_owned());
    }
    if clock == Some("on") {
        arguments.push(CLOCK_FLAG.to_owned());
        if places == Some("on") {
            arguments.push(PLACES_FLAG.to_owned());
        }
    }
    arguments
}

/// Take a leading `--tools`, `--actions-dir PATH`, `--skills-dir PATH`,
/// `--memory-socket PATH` and `--clock` off a worker's flags.
pub fn take(flags: &[String]) -> std::io::Result<(Settings, &[String])> {
    let mut settings = Settings::default();
    let mut flags = flags;
    if let [flag, rest @ ..] = flags
        && flag == FLAG
    {
        settings.decline = true;
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == ACTIONS_FLAG
    {
        let [directory, rest @ ..] = rest else {
            return Err(std::io::Error::other("--actions-dir needs a path"));
        };
        if !Path::new(directory).is_absolute() {
            return Err(std::io::Error::other("--actions-dir must be absolute"));
        }
        settings.exec = Some(PathBuf::from(directory));
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == SKILLS_FLAG
    {
        let [folder, rest @ ..] = rest else {
            return Err(std::io::Error::other("--skills-dir needs a path"));
        };
        if !Path::new(folder).is_absolute() {
            return Err(std::io::Error::other("--skills-dir must be absolute"));
        }
        settings.skills = Some(PathBuf::from(folder));
        // The voice's skills folder, for the skills' records a schedule
        // answer carries (`skill_about::with_reminders_here`), whose route
        // has no settings.
        crate::skill_about::note_tools_dir(Path::new(folder));
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::remember::FLAG
    {
        let [socket, rest @ ..] = rest else {
            return Err(std::io::Error::other("--memory-socket needs a path"));
        };
        if !Path::new(socket).is_absolute() {
            return Err(std::io::Error::other("--memory-socket must be absolute"));
        }
        settings.memory = Some(PathBuf::from(socket));
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == CLOCK_FLAG
    {
        settings.clock = true;
        flags = rest;
        if let [flag, rest @ ..] = flags
            && flag == PLACES_FLAG
        {
            settings.places = true;
            flags = rest;
        }
    }
    let (tasks, mut flags) = crate::agent_tasks::take(flags)?;
    settings.tasks = tasks;
    settings.make_skill = crate::made_skill::from_environment();
    if let [flag, rest @ ..] = flags
        && flag == SCHEDULE_TOOLS_FLAG
    {
        settings.schedule_tools = true;
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == SCHEDULE_SPEAK_FLAG
    {
        settings.schedule_speak = true;
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::known_faces::FLAG
    {
        let [socket, rest @ ..] = rest else {
            return Err(std::io::Error::other("--who-socket needs a path"));
        };
        if !Path::new(socket).is_absolute() {
            return Err(std::io::Error::other("--who-socket must be absolute"));
        }
        settings.who = Some(PathBuf::from(socket));
        flags = rest;
        if let [flag, rest @ ..] = flags
            && flag == crate::known_faces::NAMES_FLAG
        {
            settings.names_checked = true;
            flags = rest;
        }
        if let [flag, rest @ ..] = flags
            && flag == crate::remember_speaker::FLAG
        {
            settings.remember_speaker = true;
            flags = rest;
        }
        if let [flag, rest @ ..] = flags
            && flag == crate::known_faces::VISITS_FLAG
        {
            settings.who_visits = true;
            flags = rest;
        }
        if let [flag, rest @ ..] = flags
            && flag == crate::photo_faces::FLAG
        {
            settings.photo_faces = true;
            flags = rest;
        }
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::marked::FLAG
    {
        let [folder, rest @ ..] = rest else {
            return Err(std::io::Error::other("--mark-weird needs a path"));
        };
        if !Path::new(folder).is_absolute() {
            return Err(std::io::Error::other("--mark-weird must be absolute"));
        }
        settings.mark = Some(PathBuf::from(folder));
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::onboarding::FLAG
    {
        let [file, rest @ ..] = rest else {
            return Err(std::io::Error::other("--onboarding-file needs a path"));
        };
        if !Path::new(file).is_absolute() {
            return Err(std::io::Error::other("--onboarding-file must be absolute"));
        }
        settings.onboarding = Some(PathBuf::from(file));
        // The walk's order, read as the worker starts (the Reviewer-lead's
        // P3 on #5521).
        crate::onboarding::installed_order();
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::use_skill::FLAG
    {
        settings.use_skill = true;
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::reports_stop::FLAG
    {
        settings.reports_stop = true;
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::devices_tools::FLAG
    {
        settings.devices = true;
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::watches::FLAG
    {
        settings.watch = true;
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::requested_audio::FLAG
    {
        settings.requested_audio = true;
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::sleep_asked::FLAG
    {
        settings.sleep_asked = true;
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::without_a_tool::SHUTDOWN_FLAG
    {
        settings.shutdown_from_app = true;
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::seen_yes::FLAG
    {
        settings.seen_activity = true;
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::seen_yes::POSTURE_FLAG
    {
        settings.seen_posture = true;
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::seen_yes::OFFER_FLAG
    {
        settings.seen_voice_offer = true;
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::services::FLAG
    {
        let [folder, rest @ ..] = rest else {
            return Err(std::io::Error::other("--services-dir needs a path"));
        };
        if !Path::new(folder).is_absolute() {
            return Err(std::io::Error::other("--services-dir must be absolute"));
        }
        settings.services = Some(PathBuf::from(folder));
        flags = rest;
    }
    if let [flag, rest @ ..] = flags
        && flag == crate::desk_time::FLAG
    {
        settings.desk_time = true;
        flags = rest;
    }
    Ok((settings, flags))
}

fn not_for_me() -> Tool {
    Tool {
        name: NOT_FOR_ME.into(),
        description: "Call this, and say nothing at all, when what you just heard was not said to you: \
                      people talking to each other, someone on a call or reading aloud, a television, \
                      a noise. It is how you stay out of a conversation that is not yours."
            .into(),
        parameters: None,
        // Declared as one nothing is said on account of. Declared as an
        // ordinary function, on lamp-4ace on 2026-10-13, its answer made
        // the model speak ("I'm sorry, I missed that. Could you please
        // repeat it?"), talk nonsense, or call it again eleven times.
        silent: true,
    }
}

fn the_time(places: bool) -> Tool {
    if places {
        return Tool {
            name: THE_TIME.into(),
            description: "Call this whenever you need the time or the date: when someone asks what time \
                          it is, what day it is, or how long until something. For the time somewhere \
                          else, such as \"what time is it in London\", give the place as its time \
                          zone; the time you know is only the time here. Then say it as it gives it \
                          \"said aloud\", with its hour, and for another place the place it names. \
                          Not for \"now\" or \
                          \"today\" in a question about something else, and never say the time unless \
                          you were asked for it."
                .into(),
            parameters: Some(json!({
                "type": "object",
                "properties": {
                    "place": {
                        "type": "string",
                        "description": "The time zone of the place asked about, as its IANA name: Europe/London, America/New_York, Asia/Tokyo. Leave it out for the time here."
                    }
                }
            })),
            silent: false,
        };
    }
    Tool {
        name: THE_TIME.into(),
        description:
            "Call this whenever you need the time or the date now: when someone asks what \
                      time it is, what day it is, or how long until something. The time you were \
                      told when you woke may be hours old; this one is exact. Then say it as it \
                      gives it \"said aloud\", with its hour. Not for \"now\" or \"today\" in a \
                      question about something else, such as how you are feeling right now, and \
                      never say the time unless you were asked for it."
                .into(),
        parameters: None,
        silent: false,
    }
}

/// What the model is told when it asks the time: the lamp's clock now, in
/// words, that it has not been set (`LAMP_KERNEL_CLOCK`), or that it could
/// not be read. With `places` (`LAMP_TIME_PLACES`, #1547) and a `place`
/// in the call's arguments, that place's time and the lamp's beside it, or
/// that the place is not known: never the lamp's own as the place's.
pub fn time_now_for(places: bool, args: &Value) -> Value {
    match args.get("place") {
        // A place given as anything but words is no place: never the lamp's
        // own time in its stead (Jarvis on #1575).
        Some(place) if places && !place.is_string() && !place.is_null() => {
            json!({ "error": crate::local_time::PLACE_UNKNOWN })
        }
        Some(Value::String(place)) if places && !place.trim().is_empty() => {
            match crate::local_time::now_in(place) {
                Ok(Some(now)) => json!({ "now": now }),
                Ok(None) => json!({"error": "My clock could not be read just now."}),
                Err(why) => json!({ "error": why }),
            }
        }
        // With the switch every answer says whose time it is, the lamp's
        // own too (the reviewer on #1589).
        _ if places => match crate::local_time::now_here_named() {
            Ok(Some(now)) => json!({ "now": now }),
            Ok(None) => json!({"error": "My clock could not be read just now."}),
            Err(unset) => json!({ "error": unset }),
        },
        _ => time_now(),
    }
}

/// [`time_now_for`] with no place: the lamp's own time.
pub fn time_now() -> Value {
    match crate::local_time::now_here() {
        Ok(Some(now)) => json!({ "now": now }),
        Ok(None) => json!({"error": "My clock could not be read just now."}),
        Err(unset) => json!({ "error": unset }),
    }
}

/// The functions a session opened now is told of: the voice's own if they
/// are switched on, then the executive's if its list is there and reads,
/// then the skills', each its own or, with `use_skill`, all through that one
/// ([`crate::use_skill`], #1668). A name the voice uses itself is left out
/// of the executive's.
///
/// Past [`lamp_gemini::MAX_TOOLS`] the bound cuts by [`fit`]: only the
/// skills' functions that are not a core skill's, the last first.
pub fn declared(settings: &Settings) -> Vec<Tool> {
    let (tools, cut, core) = uncut(settings);
    fit(tools, &cut, &core)
}

/// [`declared`]'s functions before the bound, the order it cuts them in,
/// and the core skills' functions, never cut (the owner's rule, on #2614):
/// the cut is `reports_state` with `LAMP_REPORTS=on` (reading reports'
/// state is rare; `reports_stop` stays), then the skills' functions that
/// are not a core skill's ([`core_skills`]), the last first. With
/// `LAMP_USE_SKILL=on`, `use_skill` carries every core skill, so it is a
/// core name (the first builder on #2644).
pub fn uncut(settings: &Settings) -> (Vec<Tool>, Vec<String>, BTreeSet<String>) {
    uncut_within(
        settings,
        lamp_gemini::MAX_TOOLS,
        lamp_gemini::MOST_DESCRIPTION_BYTES,
    )
}

/// [`uncut`] with the executive's functions taken up to `bound`, not
/// Live's: the second route's own ([`crate::second_provider::MAX_TOOLS`]);
/// and a description grown only within `described` bytes, the route's own
/// ([`crate::second_provider::MOST_DESCRIPTION_BYTES`], #8756).
/// Taken up to Live's 32 there, each function more of the voice's own
/// pushed one of the lamp's own actions out of every chat request, with
/// room to spare (25 Oct: `LAMP_MEMORY_FORGET_ALL`'s `forget_everything`
/// and `LAMP_REPORTS`' two left `snooze_reminder` out).
pub fn uncut_within(
    settings: &Settings,
    bound: usize,
    described: usize,
) -> (Vec<Tool>, Vec<String>, BTreeSet<String>) {
    let mut tools = core_tools_within(settings, bound, described);
    let skills = skills_after(settings, &tools);
    let mut core = core_skills(settings);
    let mut cut: Vec<String> = Vec::new();
    if settings.reports_stop {
        cut.push(crate::reports_stop::STATE_NAME.to_owned());
    }
    if settings.use_skill {
        tools.extend(crate::use_skill::function(&skills));
        core.insert(crate::use_skill::NAME.to_owned());
        return (tools, cut, core);
    }
    cut.extend(
        skills
            .iter()
            .rev()
            .filter(|tool| !core.contains(&tool.name))
            .map(|tool| tool.name.clone()),
    );
    tools.extend(skills);
    (tools, cut, core)
}

/// `tools` within [`lamp_gemini::MAX_TOOLS`], cut only by `cut`: each
/// named there left out in its order until the rest fit, and none other.
/// When nothing in `cut` is left and the rest are still past the bound,
/// the error is the list as it then is: the lamp's own and its core
/// skills' functions alone are over (the owner's rule, on #2614: at the
/// bound a core skill's function is never the one cut).
pub fn within_bound(tools: Vec<Tool>, cut: &[String]) -> Result<Vec<Tool>, Vec<Tool>> {
    within(tools, cut, lamp_gemini::MAX_TOOLS)
}

/// [`within_bound`] past `bound` functions, not Live's: the second route's
/// own ([`crate::second_provider::MAX_TOOLS`]).
pub fn within(mut tools: Vec<Tool>, cut: &[String], bound: usize) -> Result<Vec<Tool>, Vec<Tool>> {
    for name in cut {
        if tools.len() <= bound {
            break;
        }
        tools.retain(|tool| tool.name != *name);
    }
    if tools.len() <= bound {
        Ok(tools)
    } else {
        Err(tools)
    }
}

/// [`within_bound`]; when it fails, a session still opens: the last
/// functions that are not a core skill's (`core`) are left out until the
/// rest fit, and named on an error line, never silently. Whatever is cut
/// is said once, on a plain line naming each ([`said_cut`]).
pub fn fit(tools: Vec<Tool>, cut: &[String], core: &BTreeSet<String>) -> Vec<Tool> {
    fit_within(tools, cut, core, lamp_gemini::MAX_TOOLS)
}

/// [`fit`] past `bound` functions, not Live's: the second route's own
/// ([`crate::second_provider::MAX_TOOLS`]).
pub fn fit_within(
    tools: Vec<Tool>,
    cut: &[String],
    core: &BTreeSet<String>,
    bound: usize,
) -> Vec<Tool> {
    let before: Vec<String> = tools.iter().map(|tool| tool.name.clone()).collect();
    let kept = past_bound(tools, cut, core, bound);
    let left: Vec<String> = before
        .iter()
        .filter(|name| !kept.iter().any(|tool| tool.name == **name))
        .map(|name| said_name(name))
        .collect();
    if let Some(line) = said_cut(&left, bound) {
        eprintln!("{line}");
    }
    kept
}

/// The line naming the functions the bound cut, or `None` when nothing is
/// cut or this same cut was said last: the second route fits its
/// functions on each request, and the first builder on #2644 asked for
/// the cut said once, at start.
// ponytail: one process-wide last cut; a cut that changes and changes
// back is said again, which is then a start of its own.
fn said_cut(left: &[String], bound: usize) -> Option<String> {
    static LAST: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if left.is_empty() || *last == left {
        return None;
    }
    *last = left.to_vec();
    Some(format!(
        "lamp-voice: past the bound of {}, left out: {}",
        bound,
        left.join(", ")
    ))
}

fn past_bound(
    tools: Vec<Tool>,
    cut: &[String],
    core: &BTreeSet<String>,
    bound: usize,
) -> Vec<Tool> {
    within(tools, cut, bound).unwrap_or_else(|mut over| {
        let mut past = Vec::new();
        while over.len() > bound {
            let last = over
                .iter()
                .rposition(|tool| !core.contains(&tool.name))
                .unwrap_or(over.len() - 1);
            past.push(said_name(&over.remove(last).name));
        }
        eprintln!(
            "lamp-voice: error: the lamp's own and its core skills' functions alone are past the bound of {}; left out: {}",
            bound,
            past.join(", ")
        );
        over
    })
}

/// The skills' functions as their tools file says them, those a session
/// may be told: no name the voice or the executive already has, nor a
/// Schedule name. What `use_skill` reaches ([`crate::use_skill`]).
pub fn skill_tools(settings: &Settings) -> Vec<Tool> {
    skills_after(settings, &core_tools(settings))
}

/// Whether a call, by its name and arguments, starts a skill made to start
/// on what the person tells the lamp ([`crate::made_skill::is_said`],
/// #6526): a call of it, or of `use_skill` naming it. Never a question
/// about a skill ([`crate::skill_about`]), which runs none, and never with
/// `LAMP_MADE_SKILL_SAID` off. Reads the skills' catalogs.
pub fn starts_said(settings: &Settings, name: &str, args: &Value) -> bool {
    if !crate::made_skill::said_on() {
        return false;
    }
    let skill = if name == crate::use_skill::NAME {
        if crate::skill_about::on() && args.get(crate::skill_about::ABOUT).is_some() {
            return false;
        }
        args.get("skill").and_then(Value::as_str)
    } else {
        Some(name)
    };
    skill.is_some_and(|skill| {
        skill_tools(settings)
            .iter()
            .any(|tool| tool.name == skill && crate::made_skill::is_said(&tool.description))
    })
}

fn skills_after(settings: &Settings, told: &[Tool]) -> Vec<Tool> {
    // The skills' after the executive's: a name already told stays its, and
    // a name the skills' own folder gives is its ([`skills_folders`]).
    let mut skills: Vec<Tool> = Vec::new();
    for folder in skills_folders(settings) {
        for tool in catalog(&folder.join(CATALOG_FILE)) {
            if !voices_own(&tool.name)
                && !is_schedule_tool(&tool.name)
                && !told.iter().any(|earlier| earlier.name == tool.name)
                && !skills.iter().any(|earlier| earlier.name == tool.name)
            {
                skills.push(tool);
            }
        }
    }
    skills
}

/// The voice's own functions and the executive's.
pub(crate) fn core_tools(settings: &Settings) -> Vec<Tool> {
    core_tools_within(
        settings,
        lamp_gemini::MAX_TOOLS,
        lamp_gemini::MOST_DESCRIPTION_BYTES,
    )
}

/// [`core_tools`] with the executive's taken up to `bound` and a
/// description grown only within `described` bytes ([`uncut_within`]).
fn core_tools_within(settings: &Settings, bound: usize, described: usize) -> Vec<Tool> {
    let mut tools = Vec::new();
    if settings.decline {
        tools.push(not_for_me());
    }
    if settings.clock {
        tools.push(the_time(settings.places));
    }
    // Goals set by voice with the Policy (`LAMP_VOICE_GOALS`, #9152): off,
    // nothing more.
    if crate::policy_goals::on() {
        tools.push(crate::policy_goals::tool());
    }
    if settings.memory.is_some() {
        tools.extend(crate::remember::tools());
        // A record's source fetched (`LAMP_SERVICE_RECORDS_SOURCE`).
        if crate::service_records::source::on() {
            tools.push(crate::service_records::source::tool());
        }
    }
    if let Some(place) = &settings.tasks {
        tools.extend(crate::agent_tasks::tools(place));
        // An ask handed to the lamp's agent (`LAMP_HARD_ASKS_TO_AGENT`,
        // the second route's worker alone): off, nothing more.
        if crate::agent_asks::hard_on() {
            tools.push(crate::agent_asks::tool());
        }
    }
    // A skill made by the lamp's own model: its function is the voice's
    // own, with or without the tasks part. It goes on as soon as it is
    // kept, so there is no function to put it on (the owner, 10 Nov).
    if settings.make_skill {
        tools.push(crate::make_skill_local::tool());
        // A make is make_skill's, never a task's (#8022 case 2).
        crate::agent_tasks::tell_make(&mut tools, described);
        // A standing ask is make_skill's, never a remember nor a kept rule
        // (`LAMP_MAKE_STANDING_TOLD`, #10046).
        if crate::skill_recurring::standing_on() {
            crate::skill_recurring::tell(
                &mut tools,
                crate::remember::REMEMBER,
                crate::skill_recurring::REMEMBER_TOLD,
                described,
            );
            crate::skill_recurring::tell(
                &mut tools,
                crate::rules::KEEP_RULE,
                crate::skill_recurring::RULE_TOLD,
                described,
            );
        }
        // A change to a skill the person made, its own function beside it
        // (#8008, [`crate::made_change::FUNCTION`]).
        tools.push(crate::made_change::tool());
    }
    if settings.who.is_some() {
        tools.extend(crate::known_faces::tools_for(face_switches(settings)));
        // The model's decline of "What should I call you?" (#7876).
        if crate::onboarding::learn_later::worker_on(
            settings.names_checked,
            settings.remember_speaker,
        ) {
            tools.push(crate::onboarding::learn_later::tool());
        }
        // A face added from a photo, asked about at the lamp (#1968).
        if settings.photo_faces {
            tools.extend(crate::photo_faces::tools());
        }
    }
    if settings.mark.is_some() {
        tools.push(crate::marked::tool());
    }
    if settings.onboarding.is_some() {
        tools.extend(crate::onboarding::tools());
    }
    // A system function, never a skill (#1683): before the executive's and
    // the skills', so it is never the one cut past 32; a skill cut for it is
    // named on the setup line (#1706).
    if settings.reports_stop {
        tools.push(crate::reports_stop::tool());
        tools.push(crate::reports_stop::state_tool());
    }
    if settings.devices {
        tools.extend(crate::devices_tools::tools());
    }
    if settings.watch {
        tools.extend(crate::watches::tools());
    }
    if settings.sleep_asked {
        tools.push(crate::sleep_asked::tool());
    }
    if settings.seen_activity {
        // The offer only with the voice's own (`LAMP_SEEN_VOICE_OFFER`).
        tools.extend(
            crate::seen_yes::tools()
                .into_iter()
                .filter(|tool| settings.seen_voice_offer || tool.name != crate::seen_yes::OFFER),
        );
    }
    if settings.desk_time {
        tools.push(crate::desk_time::tool());
    }
    // The connected services' functions, before the executive's: never the
    // ones the executive or a skill names (`voices_own`).
    // A recurring thing for the lamp to do is a skill to make, told in the
    // reminders' and the read's own words (`LAMP_SKILL_RECURRING_TOLD`),
    // only while `make_skill` is declared.
    let recurring = settings.make_skill && crate::skill_recurring::on();
    if let Some(folder) = &settings.services {
        let read = recurring.then_some(crate::skill_recurring::READ_TOLD);
        tools.extend(crate::services::tools_told(folder, read));
    }
    if let Some(directory) = &settings.exec {
        let room = bound.saturating_sub(tools.len());
        tools.extend(
            catalog(&directory.join(CATALOG_FILE))
                .into_iter()
                .filter(|tool| {
                    !voices_own(&tool.name)
                        && (settings.schedule_tools || !is_schedule_tool(&tool.name))
                })
                .take(room),
        );
    }
    if recurring {
        crate::skill_recurring::tell_reminders(&mut tools, described);
    }
    tools
}

/// Where the skills' functions are read and called, in order: their own
/// folder ([`Settings::skills`]), then the old one in the executive's
/// directory ([`SKILLS_DIR`]), for one release, and only while their own
/// has no socket: after the update, until actions restarts, the old one
/// keeps the old lamp-skills' catalog and a socket nobody answers (the
/// reviewer on #1656). A name the first gives is its.
pub fn skills_folders(settings: &Settings) -> Vec<PathBuf> {
    let own_live = settings
        .skills
        .as_ref()
        .is_some_and(|own| own.join(CALL_SOCKET).exists());
    every_skills_folder(settings)
        .into_iter()
        .filter(|folder| !own_live || settings.skills.as_ref() == Some(folder))
        .collect()
}

/// Both of the skills' folders, their own first, whether or not each is
/// read now: what is looked at for a change, and what counts as a skills'
/// route.
pub fn every_skills_folder(settings: &Settings) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = settings.skills.iter().cloned().collect();
    if let Some(directory) = &settings.exec {
        let old = directory.join(SKILLS_DIR);
        if !folders.contains(&old) {
            folders.push(old);
        }
    }
    folders
}

/// Whether `route` asks the skills, in one of their folders
/// ([`every_skills_folder`]), not the executive.
pub fn is_skills(settings: &Settings, route: &Route) -> bool {
    matches!(route, Route::Executive(folder) if every_skills_folder(settings).contains(folder))
}

/// A name the voice routes itself, whether or not it is switched on.
pub(crate) fn voices_own(name: &str) -> bool {
    name == NOT_FOR_ME
        || name == THE_TIME
        || crate::remember::is_tool(name)
        || crate::agent_tasks::is_tool(name)
        // Only while it is offered (`LAMP_HARD_ASKS_TO_AGENT`): off, a
        // skill's tool of that name is the skill's.
        || (crate::agent_asks::is_tool(name) && crate::agent_asks::hard_on())
        || crate::known_faces::is_tool(name)
        || crate::photo_faces::is_tool(name)
        || crate::marked::is_tool(name)
        || crate::onboarding::is_tool(name)
        || name == crate::use_skill::NAME
        || crate::reports_stop::is_tool(name)
        || crate::reports_stop::is_state_tool(name)
        || crate::devices_tools::is_tool(name)
        || crate::watches::is_tool(name)
        || crate::sleep_asked::is_tool(name)
        || crate::seen_yes::is_tool(name)
        || crate::services::is_tool(name)
        || crate::desk_time::is_tool(name)
        // Only while it is offered (`LAMP_VOICE_GOALS`): off, a skill's
        // tool of that name is the skill's.
        || (crate::policy_goals::is_tool(name) && crate::policy_goals::on())
}

/// The skills' folder that runs `name`, when the executive does not.
fn skills_for(settings: &Settings, name: &str) -> Option<PathBuf> {
    let has = |path: PathBuf| catalog(&path).iter().any(|tool| tool.name == name);
    if let Some(directory) = &settings.exec
        && has(directory.join(CATALOG_FILE))
    {
        return None;
    }
    skills_folders(settings)
        .into_iter()
        .find(|folder| has(folder.join(CATALOG_FILE)))
}

/// The executive's list, or nothing: a missing file, one too large, one
/// that is not `{"tools":[...]}`, or one with a function the provider link
/// would refuse or a name twice. All or nothing, so that a session is
/// never opened with half of what the executive can do. A file there and
/// refused is said in the journal, with why (#799): no setting leaves the
/// lamp without the executive's functions and says nothing.
pub(crate) fn catalog(path: &Path) -> Vec<Tool> {
    read_catalog(path).unwrap_or_else(|why| {
        eprintln!("lamp-voice: the executive's functions are left out of the session: {why}");
        Vec::new()
    })
}

/// [`catalog`]'s list, empty with no file, or why a file there is refused:
/// names and sizes only, never a description's words.
fn read_catalog(path: &Path) -> Result<Vec<Tool>, String> {
    #[derive(serde::Deserialize)]
    struct Catalog {
        tools: Vec<Tool>,
    }
    let Ok(file) = std::fs::File::open(path) else {
        return Ok(Vec::new());
    };
    let mut text = String::new();
    file.take(MAX_CATALOG_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|error| format!("{} could not be read ({})", CATALOG_FILE, error.kind()))?;
    if text.len() as u64 > MAX_CATALOG_BYTES {
        return Err(format!("{CATALOG_FILE} is over {MAX_CATALOG_BYTES} bytes"));
    }
    let tools = serde_json::from_str::<Catalog>(&text)
        .map_err(|_| format!("{CATALOG_FILE} is not {{\"tools\":[...]}} of functions"))?
        .tools;
    // More functions than a session takes is no fault of the file: the
    // first that fit are told (`declared`), as before #1020 (Sixth on it).
    let (kept, left_out) = admitted_within(tools, usize::MAX, lamp_gemini::MOST_DESCRIPTION_BYTES);
    if left_out.is_empty() {
        Ok(kept)
    } else {
        Err(format!(
            "{CATALOG_FILE} has what the link would refuse: {}",
            left_out.join(", ")
        ))
    }
}

/// What to do with one call.
#[derive(Debug, Eq, PartialEq)]
pub enum Route {
    /// The model said the request was not for it: answer the call, and let
    /// none of the request's sound out.
    Decline,
    /// Ask the executive in this directory.
    Executive(PathBuf),
    /// A Schedule-only Actions exchange with bounded connect/read/write.
    Schedule(PathBuf),
    /// Ask the memory on this socket; with the eyes' socket and switches,
    /// a known person's "forget everything about me" forgets their face too
    /// ([`crate::remember::forget_everything_face`]); with the executive's
    /// directory when the schedule's tools are on, the reminders they set go
    /// too ([`schedule_whose::forget_reminders`], #4527's P2); with the
    /// tasks part's directory, the owner's "forget everything" removes the
    /// index of the sessions the lamp started too
    /// ([`crate::agent_tasks::forget_sessions_with_everything`], #6274).
    Memory(
        PathBuf,
        Option<(PathBuf, crate::known_faces::FaceSwitches)>,
        Option<PathBuf>,
        Option<PathBuf>,
    ),
    /// The time: answered here, at once.
    Clock,
    /// Work for an agent elsewhere, through the tasks part.
    Tasks(crate::agent_tasks::Place),
    /// A skill made, or put on, by the lamp's own model
    /// ([`crate::make_skill_local`]), with lamp-skills' folder when given
    /// (`--skills-dir`): a made skill run now asks it there
    /// ([`crate::made_run`]).
    MakeLocal(Option<PathBuf>),
    /// Remember or forget a face, or say yes or no to being named, through
    /// the eyes on this socket, as switched; with the onboarding file, if
    /// any, which a face saved tells (#3740).
    Faces(PathBuf, crate::known_faces::FaceSwitches, Option<PathBuf>),
    /// Mark the last minute of this session for review.
    Mark(PathBuf),
    /// A step of the first meeting reported, through this onboarding file.
    Onboarding(PathBuf),
    /// Health and crash reports stopped, through `lamp-cloud` on the bus;
    /// `true` when the line's answer is held, as `lamp-cloud` keeps it
    /// (#1880).
    ReportsStop(bool),
    /// Whether reports are sent, and who stopped them and when, read from
    /// `lamp-cloud`'s `reports/state`: answered here, at once.
    ReportsState,
    /// The owner's desk or bottle read through `lamp-cloud` on the bus
    /// ([`crate::devices_tools`]): waits for the cloud, so it runs off the
    /// turn like the other slow routes.
    Devices(crate::devices_tools::Read),
    /// The desk stopped ([`crate::devices_tools::run_stop`]): no yes, from anyone.
    DeskStop,
    /// A watch taken or ended ([`crate::watches::run`]): nothing is asked of
    /// the person, and it is quick.
    Watch,
    /// A skill named in a call of `use_skill` ([`crate::use_skill`]), with
    /// the settings that find it: made the skill's own call when it is run.
    UseSkill(Box<Settings>),
    /// The person asked the lamp to sleep ([`crate::sleep_asked`]):
    /// answered here, at once, with the line to say, or not now while
    /// onboarding is under way.
    Sleep,
    /// The owner's yes to seen activity kept, or any "stop looking" taking
    /// it back ([`crate::seen_yes`], #6543). True when the offer also names
    /// posture (`LAMP_SEEN_POSTURE`), then true when the voice's own offer is
    /// declared (`LAMP_SEEN_VOICE_OFFER`).
    SeenActivity(bool, bool),
    /// A connected service's function, through `lamp-services`' tools
    /// folder ([`crate::services`]): held to the voice's own rules, and
    /// waited for [`crate::services::DEADLINE`].
    Services(PathBuf),
    /// An ask handed to the lamp's agent ([`crate::agent_asks`],
    /// `LAMP_HARD_ASKS_TO_AGENT`): answered at once with the holding line,
    /// the agent's answer told when it comes.
    AgentAsk,
    /// How long the person at the desk has sat there ([`crate::desk_time`],
    /// #7694): answered here, at once, from the bus's latched value, and
    /// only for a line heard at the lamp.
    DeskTime,
    /// A goal set or cleared with the Policy ([`crate::policy_goals`],
    /// `LAMP_VOICE_GOALS`): answered at once by its socket, within
    /// [`crate::policy_goals::ASK_DEADLINE`].
    Goals,
    /// Nobody here runs that.
    Nobody,
}

/// The executive's calls for the Autonomous app alone,
/// `lamp_actions::APP_CALLS` (a test holds the two lists equal; the voice
/// does not link `lamp-actions`).
pub const APP_CALLS: [&str; 4] = ["volume_level", "volume_to", "volume_step", "volume_muted"];

/// Whether `name` is one of the light's or the volume's functions, the
/// executive's changes the model asks for: `lamp_actions::is_short`, which
/// a test holds this equal to (the voice does not link `lamp-actions`). A
/// call of one is kept with its arguments in a later turn's history
/// (`LAMP_HISTORY_KEEPS_CALLS`, `second_provider::kept_args`).
pub fn is_light_or_volume(name: &str) -> bool {
    name.starts_with("light_") || (name.starts_with("volume_") && !APP_CALLS.contains(&name))
}

/// The light's and the volume's functions that take no arguments, as the
/// executive's catalog declares them (`lamp_actions::catalog`, a test
/// holds the two equal): a call of one whose arguments are too long to
/// keep is kept bare (`second_provider::kept_args`).
pub const LIGHT_OR_VOLUME_BARE: [&str; 10] = [
    "volume_up",
    "volume_down",
    "volume_mute",
    "volume_unmute",
    "light_on",
    "light_off",
    "light_brighter",
    "light_dimmer",
    "light_warmer",
    "light_cooler",
];

/// The face functions' switches. The yes and no to being named need the
/// memory too: only with it is a line's scope a known person's (the face
/// cache), so without it every yes would be refused while still asked for.
fn face_switches(settings: &Settings) -> crate::known_faces::FaceSwitches {
    crate::known_faces::FaceSwitches {
        checked: settings.names_checked,
        remember_speaker: settings.remember_speaker,
        record: crate::known_faces::record_told_on(),
        visits: settings.who_visits && settings.memory.is_some(),
        at_setup: false,
        // A rename's yes judged by its guards (`LAMP_NAMES_RENAME_YES`,
        // #5485): only with names checked.
        rename_yes: settings.names_checked && crate::known_faces::rename_yes_on(),
        // A name the face paths lost on lamp-74ff kept (`LAMP_NAME_LEARN_FIX`,
        // #7331): only with names checked.
        name_learn_fix: settings.names_checked && crate::known_faces::name_learn_fix_on(),
        // A new face past setup kept with nothing asked (`LAMP_FACE_NO_ASK`,
        // the first builder 18:50): only with names checked.
        face_no_ask: settings.names_checked && crate::known_faces::face_no_ask_on(),
        // A new face's save past the face question on a known file kept
        // only for a face the eyes know (`LAMP_FACE_SAVE_KNOWN_ONLY`,
        // #7704): only with names checked.
        face_save_known_only: settings.names_checked
            && crate::known_faces::face_save_known_only_on(),
        // A question whether the lamp knows them is no ask to remember them
        // (`LAMP_FACE_QUESTION_NOT_ASK`, lamp-74ff 19 Nov).
        face_question: crate::known_faces::face_question_not_ask_on(),
    }
}

pub fn route(settings: &Settings, name: &str) -> Route {
    // The Autonomous app's two volume calls on the executive's socket
    // (`lamp-cloud`, #1396) are never the model's: one it names anyway is
    // run by nobody, so it never sets the volume (the reviewer on #1418).
    if APP_CALLS.contains(&name) {
        return Route::Nobody;
    }
    if settings.use_skill && name == crate::use_skill::NAME {
        return Route::UseSkill(Box::new(settings.clone()));
    }
    if is_schedule_tool(name) {
        return match (&settings.exec, settings.schedule_tools) {
            (Some(directory), true) => Route::Schedule(directory.clone()),
            _ => Route::Nobody,
        };
    }
    // A record's source (`LAMP_SERVICE_RECORDS_SOURCE`): the memory's
    // route, which keeps it out of the journal ([`keeps_out`]), with the
    // tasks part's directory; run by `service_records::source`.
    if crate::service_records::source::is_tool(name) {
        return match (&settings.memory, crate::service_records::source::on()) {
            (Some(socket), true) => Route::Memory(
                socket.clone(),
                None,
                None,
                settings.tasks.as_ref().map(|place| place.directory.clone()),
            ),
            _ => Route::Nobody,
        };
    }
    if let (Some(socket), true) = (&settings.memory, crate::remember::is_tool(name)) {
        return Route::Memory(
            socket.clone(),
            settings
                .who
                .clone()
                .map(|who| (who, face_switches(settings))),
            settings
                .schedule_tools
                .then(|| settings.exec.clone())
                .flatten(),
            settings.tasks.as_ref().map(|place| place.directory.clone()),
        );
    }
    if settings.make_skill
        && (name == crate::made_skill::MAKE || name == crate::made_change::FUNCTION)
    {
        return Route::MakeLocal(settings.skills.clone());
    }
    if crate::agent_tasks::is_tool(name) {
        return settings.tasks.clone().map_or(Route::Nobody, Route::Tasks);
    }
    if crate::known_faces::is_tool(name)
        || crate::photo_faces::is_tool(name)
        || name == crate::onboarding::learn_later::DECLINED
    {
        return settings.who.clone().map_or(Route::Nobody, |socket| {
            Route::Faces(socket, face_switches(settings), settings.onboarding.clone())
        });
    }
    if crate::marked::is_tool(name) {
        return settings.mark.clone().map_or(Route::Nobody, Route::Mark);
    }
    if crate::onboarding::is_tool(name) {
        return settings
            .onboarding
            .clone()
            .map_or(Route::Nobody, Route::Onboarding);
    }
    if crate::reports_stop::is_tool(name) {
        return if settings.reports_stop {
            Route::ReportsStop(false)
        } else {
            Route::Nobody
        };
    }
    if crate::services::is_tool(name) {
        return settings
            .services
            .clone()
            .map_or(Route::Nobody, Route::Services);
    }
    if crate::agent_asks::is_tool(name) {
        return if settings.tasks.is_some() && crate::agent_asks::hard_on() {
            Route::AgentAsk
        } else {
            Route::Nobody
        };
    }
    if crate::sleep_asked::is_tool(name) {
        return if settings.sleep_asked {
            Route::Sleep
        } else {
            Route::Nobody
        };
    }
    if crate::seen_yes::is_tool(name) {
        return if settings.seen_activity
            && (settings.seen_voice_offer || name != crate::seen_yes::OFFER)
        {
            Route::SeenActivity(settings.seen_posture, settings.seen_voice_offer)
        } else {
            Route::Nobody
        };
    }
    if crate::watches::is_tool(name) {
        return if settings.watch {
            Route::Watch
        } else {
            Route::Nobody
        };
    }
    if crate::devices_tools::is_stop_tool(name) {
        return if settings.devices {
            Route::DeskStop
        } else {
            Route::Nobody
        };
    }
    if crate::desk_time::is_tool(name) {
        return if settings.desk_time {
            Route::DeskTime
        } else {
            Route::Nobody
        };
    }
    // Only with its switch: off, the name is any skill's, routed below.
    if crate::policy_goals::is_tool(name) && crate::policy_goals::on() {
        return Route::Goals;
    }
    if let Some(read) = crate::devices_tools::read_of(name) {
        return if settings.devices {
            Route::Devices(read)
        } else {
            Route::Nobody
        };
    }
    if crate::reports_stop::is_state_tool(name) {
        return if settings.reports_stop {
            Route::ReportsState
        } else {
            Route::Nobody
        };
    }
    match (&settings.exec, name) {
        (_, NOT_FOR_ME) if settings.decline => Route::Decline,
        (_, THE_TIME) if settings.clock => Route::Clock,
        (exec, name)
            if name != NOT_FOR_ME
                && name != THE_TIME
                && !crate::remember::is_tool(name)
                && !crate::agent_tasks::is_tool(name) =>
        {
            match skills_for(settings, name) {
                Some(folder) => Route::Executive(folder),
                None => exec.clone().map_or(Route::Nobody, Route::Executive),
            }
        }
        _ => Route::Nobody,
    }
}

/// Whether a request with this call stays out of the memory's journal:
/// being asked to keep or forget something is not itself something to keep.
pub fn keeps_out(route: &Route, name: &str) -> bool {
    matches!(route, Route::Memory(..)) && name != crate::remember::RECALL
}

/// `LAMP_REFUSED_KEEP_KEEPS_EXCHANGE`: only the exact value `on`; off. On
/// the second route, a `remember` that kept nothing gives its line back to
/// the journal ([`keep_back_if_kept_nothing`]).
pub const REFUSED_KEEP_ENVIRONMENT: &str = "LAMP_REFUSED_KEEP_KEEPS_EXCHANGE";
static REFUSED_KEEP_ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

#[cfg(test)]
thread_local! {
    /// The switch for one test's own thread ([`set_refused_keep_for_test`]):
    /// the process switch is read once, and other tests read it off.
    static REFUSED_KEEP_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether `LAMP_REFUSED_KEEP_KEEPS_EXCHANGE` is on in this process, read once.
pub fn refused_keep_keeps_exchange() -> bool {
    #[cfg(test)]
    if REFUSED_KEEP_FOR_TEST.with(std::cell::Cell::get) {
        return true;
    }
    *REFUSED_KEEP_ON
        .get_or_init(|| std::env::var(REFUSED_KEEP_ENVIRONMENT).ok().as_deref() == Some("on"))
}

/// The switch on or off for the calling test's thread alone.
#[cfg(test)]
pub(crate) fn set_refused_keep_for_test(on: bool) {
    REFUSED_KEEP_FOR_TEST.with(|cell| cell.set(on));
}

/// Whether a `remember` answered `told` kept nothing and holds nothing: not
/// `remembered`, and no keep `held` for a yes. A forget or recall is never.
fn kept_nothing(name: &str, told: &Value) -> bool {
    name == crate::remember::REMEMBER && told["remembered"] != true && told.get("held").is_none()
}

/// With `LAMP_REFUSED_KEEP_KEEPS_EXCHANGE` (lamp-06c1, 17 Nov, build
/// 13894): a `remember` whose own [`keeps_out`] took request `request`'s
/// exchange out of the journal (`marked`) and that then kept nothing, told
/// so (`answered`: a refusal such as `keep_quietly::unheard`'s or
/// `remember::heard::yes_alone`'s, or the memory's own "not kept"), gives
/// the exchange back, as if `remember` had never been called. A line whose
/// quiet keep was refused was otherwise stored nowhere. Decided after the
/// call: a keep that kept, or is held for a yes, stays out, so nothing is
/// stored twice; an exchange kept out before the call (another keep or a
/// forget in the request, a gap's or a carried line's hold, a written
/// reminder) stays out; a held keep run on the person's yes
/// (`remember::heard::released`), a call with no answer (it may have kept)
/// and a scope no longer current change nothing. Only the mark goes: the
/// exchange keeps the scope and person it carries. Off, nothing changes.
fn keep_back_if_kept_nothing(
    call: &ToolCall,
    request: u64,
    marked: bool,
    (told, answered): (&Value, bool),
    lease: Option<&crate::memory_scope::ScopeLease>,
    context: Option<&lamp_msgs::RequestedAudioContext>,
) {
    if marked
        && answered
        && refused_keep_keeps_exchange()
        && kept_nothing(&call.name, told)
        && crate::remember::heard::released(lease).is_none()
        && spoken_scope_current(lease, request, context)
    {
        crate::remember::keep_back(request);
        eprintln!(
            "lamp-voice second: request {request}: a remember that kept nothing leaves its exchange in the journal (LAMP_REFUSED_KEEP_KEEPS_EXCHANGE)"
        );
    }
}

/// One call answered to the end, for a voice route that waits for each
/// call's answer before it goes on: the time from the lamp's clock, a
/// decline answered, a call nobody here runs told so, any other run by
/// [`run_call`]. Blocking: for a thread of its own. `not_for_me` itself is
/// the route's to act on before this.
pub fn answer(settings: &Settings, call: &ToolCall, request: u64, heard: bool) -> Value {
    answer_inner(settings, call, request, heard, None, None, false).told
}

/// A spoken request's immutable memory identity, never the current face.
pub fn answer_scoped(
    settings: &Settings,
    call: &ToolCall,
    request: u64,
    heard: bool,
    lease: &crate::memory_scope::ScopeLease,
) -> Value {
    answer_inner(settings, call, request, heard, None, Some(lease), false).told
}

/// [`answer`], or [`answer_scoped`] with a `lease`, for the second voice's
/// spoken turns: a `check_agent_task` answer keeps its news key
/// ([`crate::agent_tasks::NEWS_KEY`]), which the second route takes out of
/// what its model is told and puts on the turn as `NewsAnswered`, as the
/// Live worker does (#1390; the first builder's 20:15 on #1722).
pub fn answer_keeping_news(
    settings: &Settings,
    call: &ToolCall,
    request: u64,
    heard: bool,
    lease: Option<&crate::memory_scope::ScopeLease>,
) -> Value {
    answer_inner(settings, call, request, heard, None, lease, true).told
}

/// A local recording offer is private transport data, never model context.
pub(crate) struct ToolAnswer {
    pub told: Value,
    pub requested_audio: Option<lamp_msgs::RequestedAudioOffer>,
    /// The person asked the lamp to sleep, and the model was told the line
    /// to say first ([`crate::sleep_asked`]): the route tells the
    /// coordinator, which asks the sleep once that line has played.
    pub sleep: bool,
}

impl ToolAnswer {
    pub(crate) fn plain(told: Value) -> Self {
        Self {
            told,
            requested_audio: None,
            sleep: false,
        }
    }
}

/// Only a provider's accepted microphone turn supplies this context. The
/// legacy `answer` path, including Messages, cannot request a recording offer.
#[cfg(test)]
pub(crate) fn answer_spoken(
    settings: &Settings,
    call: &ToolCall,
    context: &lamp_msgs::RequestedAudioContext,
) -> ToolAnswer {
    answer_inner(
        settings,
        call,
        context.request,
        true,
        Some(context),
        None,
        false,
    )
}

/// The spoken audio capability and immutable memory lease belong to the same
/// admitted worker/session/request. Neither can replace the other's guards.
#[cfg(test)]
pub(crate) fn answer_spoken_scoped(
    settings: &Settings,
    call: &ToolCall,
    context: &lamp_msgs::RequestedAudioContext,
    lease: &crate::memory_scope::ScopeLease,
) -> ToolAnswer {
    answer_inner(
        settings,
        call,
        context.request,
        true,
        Some(context),
        Some(lease),
        false,
    )
}

/// The second route also carries private task news on its turn. Its Engine
/// removes that key before the model reads `told`; the audio offer is separate.
pub(crate) fn answer_spoken_scoped_keeping_news(
    settings: &Settings,
    call: &ToolCall,
    context: &lamp_msgs::RequestedAudioContext,
    lease: &crate::memory_scope::ScopeLease,
) -> ToolAnswer {
    answer_inner(
        settings,
        call,
        context.request,
        true,
        Some(context),
        Some(lease),
        true,
    )
}

fn answer_inner(
    settings: &Settings,
    call: &ToolCall,
    request: u64,
    heard: bool,
    context: Option<&lamp_msgs::RequestedAudioContext>,
    lease: Option<&crate::memory_scope::ScopeLease>,
    keep_news: bool,
) -> ToolAnswer {
    if !spoken_scope_current(lease, request, context) {
        return ToolAnswer::plain(unavailable());
    }
    let answer = match route(settings, &call.name) {
        Route::Clock => ToolAnswer::plain(time_now_for(settings.places, &call.args)),
        Route::ReportsState => ToolAnswer::plain(crate::reports_stop::state_now(
            &mut crate::reports_stop::Bus::of_the_lamp(),
        )),
        Route::Decline => ToolAnswer::plain(declined()),
        // Only for a line heard at the lamp: never volunteered (#7694).
        Route::DeskTime => ToolAnswer::plain(crate::desk_time::told_now(heard)),
        Route::Goals => ToolAnswer::plain(crate::policy_goals::answer(call)),
        Route::Sleep => {
            let onboarding = crate::sleep_asked::during_onboarding(request);
            ToolAnswer {
                sleep: !onboarding,
                ..ToolAnswer::plain(crate::sleep_asked::told(onboarding))
            }
        }
        Route::Nobody => ToolAnswer::plain(unavailable()),
        route => {
            let marked = keeps_out(&route, &call.name) && crate::remember::keep_out(request);
            let began = std::time::Instant::now();
            let (whom, mut answer, answered) =
                run_spoken_call_inner(settings, &route, call, request, heard, context, lease);
            keep_back_if_kept_nothing(
                call,
                request,
                marked,
                (&answer.told, answered),
                lease,
                context,
            );
            // Kept only for the second voice's spoken turn, which takes it
            // out before its model reads the answer; the key is never a
            // model's (#1390).
            if !keep_news && matches!(route, Route::Tasks(_)) {
                let _ = crate::agent_tasks::take_news_key(&mut answer.told);
            }
            // Worded as the Live route's line, which is read on the lamp. A
            // refusal the name checks gave here never reached the eyes, so
            // it is not said to be theirs (the Reviewer-lead's P3 on #5415),
            // nor an answer given here (`known_faces::answered_here`).
            let whom = if crate::known_faces::answered_here(&answer.told) {
                "the name checks here (the eyes not asked)"
            } else {
                whom
            };
            eprintln!(
                "lamp-voice second: request {request} asked for {}; {whom} {} in {} ms; the answer was sent",
                call.name,
                if answered {
                    "answered"
                } else {
                    "did not answer"
                },
                began.elapsed().as_millis()
            );
            answer
        }
    };
    if spoken_scope_current(lease, request, context) {
        answer
    } else {
        ToolAnswer::plain(unavailable())
    }
}

/// Who answered a `use_skill` call naming a made skill turned off, run now
/// by `make_skill`'s path ([`crate::made_run::use_skill_off_here`]), as the
/// journal says it.
pub const MADE_RUN_WHOM: &str = "the made skill's run";

/// What the model is told when a call about faces comes from anything but
/// the person at the lamp.
pub const FACES_IN_PERSON: &str =
    "Faces are kept and forgotten only when the person asks at the lamp, in person.";

/// [`answer`] for a typed conversation, a text from the Autonomous app
/// (#1673): nobody at the lamp is the one asking, so nothing is run as
/// theirs. The memory is the room's, never the person's in view, and a call
/// about faces is refused, as for every request not heard at the lamp (the
/// reviewer on #1713).
pub fn answer_typed(settings: &Settings, call: &ToolCall, request: u64) -> Value {
    let route = route(settings, &call.name);
    // A skill that moves the body is never run for a text: a lamp that
    // moves for a text nobody in the room sent looks wrong (#1673, the first
    // builder, 19 Oct). Light, volume and timers stay the owner's to ask for.
    let skill = match &route {
        Route::Executive(_) if is_skills(settings, &route) => Some(call.name.clone()),
        Route::UseSkill(_) => {
            let skills = skill_tools(settings);
            crate::use_skill::translate(call, crate::use_skill::offered(&skills))
                .ok()
                .map(|skill| skill.name)
        }
        _ => None,
    };
    if let Some(skill) = skill
        && moving_skills(settings).contains(&skill)
    {
        eprintln!(
            "lamp-voice second: text request {request} asked for {skill}, which moves the lamp: refused"
        );
        return json!({"error": MOVES_ONLY_AT_THE_LAMP});
    }
    match route {
        // A text is no heard owner's line: no record's source is fetched.
        Route::Memory(..) if crate::service_records::source::is_tool(&call.name) => {
            json!({"found": false, "reason": crate::service_records::source::NOT_YOURS})
        }
        Route::Memory(socket, ..) => {
            if crate::remember::is_forget(&call.name) {
                crate::remember_speaker::forget();
            }
            let began = std::time::Instant::now();
            // A text names no day the lamp heard: a `remember`'s `on` goes (#1693).
            let call = crate::remember::on::call_as_heard(call, None);
            let (told, answered) = crate::remember::run_for(&socket, &call, ASK_DEADLINE, None);
            eprintln!(
                "lamp-voice second: text request {request} asked for {}; the room's memory {} in {} ms; the answer was sent",
                call.name,
                if answered {
                    "answered"
                } else {
                    "did not answer"
                },
                began.elapsed().as_millis()
            );
            told
        }
        _ => answer(settings, call, request, false),
    }
}

/// What the model is told when a text asks for a skill that moves the lamp.
pub const MOVES_ONLY_AT_THE_LAMP: &str =
    "That one moves me, so I do it only when someone asks me at the lamp.";

/// The skills' tools whose skill asks for the body, as each skills folder's
/// tools file names them beside its tools (`body`, `lamp_skills::tools_file`):
/// what a text never runs ([`answer_typed`]). An older file names none.
pub fn moving_skills(settings: &Settings) -> BTreeSet<String> {
    named_beside(settings, "body")
}

/// The skills' tools of core skills, as each skills folder's tools file
/// names them beside its tools (`core`, `lamp_skills::tools_file`): never
/// the ones the bound cuts ([`uncut`]). An older file names none.
pub fn core_skills(settings: &Settings) -> BTreeSet<String> {
    named_beside(settings, "core")
}

/// A search's note and walk on the second route, as its skill's file says
/// them (`[search]`'s `note`, `walk` and `looked`, and its choice's
/// `default`) and its skills folder's tools file gives them beside its
/// tools (`searches`, `lamp_skills::tools_file`).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize)]
pub struct SearchWalk {
    /// What the model is told, once a search, of a look it left.
    pub note: String,
    /// The places the walk goes on to after the note, in order.
    #[serde(default)]
    pub walk: Vec<String>,
    /// By place, where a walked look's turn says it looked.
    #[serde(default)]
    pub looked: std::collections::BTreeMap<String, String>,
    /// The place a call naming none looks at.
    #[serde(default)]
    pub default: Option<String>,
}

/// The note and walk of the search `tool` starts, from the first skills
/// folder whose tools file gives them ([`SearchWalk`]): none from an older
/// file, or for a tool with no search.
pub fn search_walk(settings: &Settings, tool: &str) -> Option<SearchWalk> {
    tools_files(settings)
        .into_iter()
        .find_map(|file| serde_json::from_value(file["searches"][tool].clone()).ok())
}

/// The names each skills folder's tools file lists under `key` beside its
/// tools.
fn named_beside(settings: &Settings, key: &str) -> BTreeSet<String> {
    let mut named = BTreeSet::new();
    for file in tools_files(settings) {
        if let Some(names) = file[key].as_array() {
            named.extend(
                names
                    .iter()
                    .filter_map(|name| name.as_str().map(str::to_owned)),
            );
        }
    }
    named
}

/// `use_skill`'s note that this call already ran `skill`
/// ([`crate::use_skill::ran`]), but none for a skill whose tools file gives
/// it a search ([`search_walk`], as the second route's note and walk read
/// it): a search is several calls of its skill in one turn, each look's
/// answer telling the model to call again with the next place
/// (look-for-things' `[search]`, a reader's P2 on #5505).
///
/// A skill told by its `when` line ([`skill_whens`]) is given its whole
/// words with it ([`crate::use_skill::now`], #6218).
///
/// The FAQ's agent answer is told which agent and text model this lamp
/// uses now ([`crate::faq_now::add`], #8729).
fn told_ran(settings: &Settings, skills: &[Tool], call: &ToolCall, told: &mut Value) {
    let skill = call.name.as_str();
    crate::faq_now::add(skill, &call.args, told);
    if search_walk(settings, skill).is_none() {
        crate::use_skill::ran(skill, told);
    }
    if let Some(tool) = skills.iter().find(|tool| tool.name == skill)
        && skill_whens(settings).contains_key(skill)
    {
        crate::use_skill::now(tool, told);
    }
}

/// Each skill's `when` line, by its tool, from the first skills folder
/// whose tools file gives one (`when`, `lamp_skills::tools_file` with
/// `LAMP_USE_SKILL_SUMMARY=on` on lamp-skills, #6218): empty from an older
/// file, or with the switch off.
pub fn skill_whens(settings: &Settings) -> std::collections::BTreeMap<String, String> {
    let mut whens = std::collections::BTreeMap::new();
    for file in tools_files(settings) {
        if let Some(given) = file["when"].as_object() {
            for (tool, when) in given {
                if let Some(when) = when.as_str() {
                    whens.entry(tool.clone()).or_insert_with(|| when.to_owned());
                }
            }
        }
    }
    whens
}

/// Each skill's ask phrases, by its tool, from the first skills folder
/// whose tools file gives them (`asks`, `lamp_skills::tools_file`, from its
/// `skill.toml`'s `asks`, #6772): what [`crate::skill_named`] matches a
/// heard line against beside the tool's name. Empty from an older file.
pub fn skill_asks(settings: &Settings) -> std::collections::BTreeMap<String, Vec<String>> {
    catalog_asks(&tools_files(settings), "asks")
}

fn catalog_asks(files: &[Value], key: &str) -> std::collections::BTreeMap<String, Vec<String>> {
    let mut asks = std::collections::BTreeMap::new();
    for file in files {
        if let Some(given) = file[key].as_object() {
            for (tool, phrases) in given {
                let phrases: Vec<String> = phrases
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|phrase| phrase.as_str().map(str::to_owned))
                    .collect();
                asks.entry(tool.clone()).or_insert(phrases);
            }
        }
    }
    asks
}

/// The key of lamp-skills' tools file that gives each skill made on the
/// lamp started by its own words (`LAMP_MADE_SKILL_ASKS`): its phrases by
/// the skill's name, for a skill with `asks` and no tool
/// (`lamp_skills::tools_file`). Absent with none, as before.
pub const MADE_ASKS: &str = "made_asks";

/// Each made skill's own words, by its name, from the first skills folder
/// whose tools file gives them ([`MADE_ASKS`]): what
/// [`crate::skill_named`] matches a heard line against to run it now
/// (`crate::made_run`). Empty from an older file.
pub fn made_skill_asks(settings: &Settings) -> std::collections::BTreeMap<String, Vec<String>> {
    catalog_asks(&tools_files(settings), MADE_ASKS)
}

/// Only declared phrases from the live catalogs, never a skill's prompt, description or script.
/// Give each skill one phrase before taking another from it under the provider's term limit.
pub(crate) fn speech_asks(settings: &Settings) -> Vec<String> {
    let files = tools_files(settings);
    let mut by_skill: Vec<_> = catalog_asks(&files, "asks").into_values().collect();
    if crate::made_skill::asks_on() {
        by_skill.extend(catalog_asks(&files, MADE_ASKS).into_values());
    }
    let mut terms = Vec::new();
    for i in 0..by_skill.iter().map(Vec::len).max().unwrap_or(0) {
        for phrase in by_skill.iter().filter_map(|asks| asks.get(i)) {
            terms.push(phrase.to_lowercase());
        }
    }
    terms
}

/// Each skills folder's tools file that can be read, in order.
fn tools_files(settings: &Settings) -> Vec<Value> {
    let mut files = Vec::new();
    for folder in skills_folders(settings) {
        let Ok(file) = std::fs::File::open(folder.join(CATALOG_FILE)) else {
            continue;
        };
        let mut text = String::new();
        if file
            .take(MAX_CATALOG_BYTES + 1)
            .read_to_string(&mut text)
            .is_err()
            || text.len() as u64 > MAX_CATALOG_BYTES
        {
            continue;
        }
        if let Ok(file) = serde_json::from_str::<Value>(&text) {
            files.push(file);
        }
    }
    files
}

/// The context is forwarded only through a verified Skills socket. Translating
/// `use_skill` preserves the original call identity and its original deadline.
#[cfg(test)]
pub(crate) fn run_spoken_call(
    settings: &Settings,
    route: &Route,
    call: &ToolCall,
    request: u64,
    heard: bool,
    context: Option<&lamp_msgs::RequestedAudioContext>,
) -> (&'static str, ToolAnswer, bool) {
    run_spoken_call_inner(settings, route, call, request, heard, context, None)
}

pub(crate) fn run_spoken_call_scoped(
    settings: &Settings,
    route: &Route,
    call: &ToolCall,
    request: u64,
    heard: bool,
    context: Option<&lamp_msgs::RequestedAudioContext>,
    lease: &crate::memory_scope::ScopeLease,
) -> (&'static str, ToolAnswer, bool) {
    run_spoken_call_inner(settings, route, call, request, heard, context, Some(lease))
}

fn run_spoken_call_inner(
    settings: &Settings,
    route: &Route,
    call: &ToolCall,
    request: u64,
    heard: bool,
    context: Option<&lamp_msgs::RequestedAudioContext>,
    lease: Option<&crate::memory_scope::ScopeLease>,
) -> (&'static str, ToolAnswer, bool) {
    if !spoken_scope_current(lease, request, context) {
        return ("nobody", ToolAnswer::plain(unavailable()), false);
    }
    let context = context.filter(|context| {
        settings.requested_audio
            && heard
            && context.request == request
            && context.call_id == call.id
            && context.check().is_ok()
    });
    let result = if let Route::UseSkill(settings) = route
        && let Some(asked) = crate::skill_about::asked(call)
    {
        // A question about a skill on the lamp (`LAMP_SKILL_STATE_TOLD`,
        // #7335): told from the lamp's own records, no skill run.
        let told =
            crate::skill_about::told_here(asked, request, heard, lease, settings.skills.as_deref());
        (crate::skill_about::WHOM, ToolAnswer::plain(told), true)
    } else if let Route::UseSkill(settings) = route {
        let skills = skill_tools(settings);
        let translated = crate::use_skill::translate(call, crate::use_skill::offered(&skills));
        // "Stop looking at my desk" sent as the remarks' off (#8404).
        let stop = translated
            .as_ref()
            .ok()
            .and_then(|skill| desk_stop_as_heard(settings, skill, request, heard));
        match (translated, stop) {
            (_, Some(stop)) => {
                let (whom, (told, answered)) = run_call_with_scope(
                    &self::route(settings, &stop.name),
                    &stop,
                    request,
                    heard,
                    lease,
                );
                (whom, ToolAnswer::plain(told), answered)
            }
            (Ok(skill), None) => match self::route(settings, &skill.name) {
                found @ Route::Executive(_) if is_skills(settings, &found) => {
                    let (whom, mut answer, answered) = run_spoken_call_inner(
                        settings, &found, &skill, request, heard, context, lease,
                    );
                    if answered {
                        told_ran(settings, &skills, &skill, &mut answer.told);
                    }
                    (whom, answer, answered)
                }
                _ => ("nobody", ToolAnswer::plain(unavailable()), false),
            },
            // A made skill turned off, named by `use_skill`, which names
            // none (`LAMP_MADE_SKILL_OFF_SAID`, #7562): its run now.
            (Err(told), None) => match crate::made_run::use_skill_off_here(
                call,
                request,
                heard,
                lease,
                settings.skills.as_deref(),
            ) {
                Some(ran) => (MADE_RUN_WHOM, ToolAnswer::plain(ran), true),
                None => (crate::use_skill::NAME, ToolAnswer::plain(told), true),
            },
        }
    } else if let Route::Executive(directory) = route
        && is_skills(settings, route)
    {
        // An agent skill added from a file (`LAMP_UPLOAD_TO_AGENT`) whose
        // task's yes isn't kept: its first run asks it, and nothing runs.
        // One that needs a key not yet added in the app
        // (`LAMP_SKILL_SECRETS`): told so plainly, never asked by voice,
        // and nothing runs.
        if let Some(told) = crate::upload_agent::keys_missing(&call.name) {
            return ("the agent skill's keys", ToolAnswer::plain(told), true);
        }
        if let Some(told) = crate::upload_agent::first_run(&call.name, request, heard, lease) {
            return ("the agent skill's yes", ToolAnswer::plain(told), true);
        }
        let call = stop_as_heard(directory, call, request, heard);
        let ticket = walk_runtime::begin(&call, request, heard, lease);
        let (mut answer, answered) = ask_with_context(
            directory,
            &call,
            ASK_DEADLINE,
            context,
            Some((request, heard, lease)),
        );
        if spoken_scope_current(lease, request, context) {
            walk_runtime::finish(
                ticket,
                &call,
                (request, heard, lease),
                &mut answer.told,
                answered,
                || spoken_scope_current(lease, request, context),
            );
        }
        ("the executive", answer, answered)
    } else {
        let (whom, (mut told, answered)) = run_call_with_scope(route, call, request, heard, lease);
        face_gone_with_everything(settings, route, &told);
        // A similarly named field from another service is never authority and
        // must not leak its private path or ticket into the model's conversation.
        take_requested_audio(&mut told, None);
        (whom, ToolAnswer::plain(told), answered)
    };
    // This also fences the direct Skills reply and every use_skill return.
    // A revoked reply must lose the private offer as well as the model text.
    if spoken_scope_current(lease, request, context) {
        result
    } else {
        (result.0, ToolAnswer::plain(unavailable()), false)
    }
}

/// A person's "forget everything" that forgot their face too
/// ([`crate::remember::forget_everything_face`], its answer's `face`)
/// tells the onboarding walk, as `forget_my_face` does, so a face saved
/// before "who you are" was asked no longer ends it (Reviewer-two's P3 on
/// #4243).
fn face_gone_with_everything(settings: &Settings, route: &Route, told: &Value) {
    if matches!(route, Route::Memory(..))
        && told["face"] == "forgotten too"
        && let Some(file) = &settings.onboarding
    {
        crate::known_faces::owner_forgotten();
        crate::onboarding::face_forgotten(file);
    }
}

/// What the model is told when a call could not be run: words it can say.
pub fn unavailable() -> Value {
    json!({"error": "That part of me is not running right now, so I could not do it."})
}

/// What the model is told when it declines.
pub fn declined() -> Value {
    json!({"ok": true})
}

/// Run one call on the part its route names, waiting at most
/// [`ASK_DEADLINE`] where the part takes a deadline ([`crate::agent_tasks::DEADLINE`]
/// for the tasks part). Blocking: for a thread
/// of its own. Shared by every voice route's worker, so that a call is run
/// the same way whichever model asked. Returns who answered, in the words
/// the log uses, with what to tell the model and whether that part answered.
/// `heard` is false for a request the lamp wrote itself.
pub fn run_call(
    route: &Route,
    call: &ToolCall,
    request: u64,
    heard: bool,
) -> (&'static str, (Value, bool)) {
    run_call_with_scope(route, call, request, heard, None)
}

/// The Engine's own confirmation cache follows a successful heard deletion.
/// This is separate from the persisted services enrollment. The runner already
/// checked authority; the original admitted identity survives face deletion.
pub(crate) fn forget_confirmation_voice(
    owner: &crate::same_voice::OwnerVoice,
    name: &str,
    face_person: Option<&str>,
    heard: bool,
    lease: Option<&crate::memory_scope::ScopeLease>,
    told: &Value,
) {
    if !heard || told.get("error").is_some() {
        return;
    }
    if name == crate::remember::FORGET_EVERYTHING {
        // An app's live context lines go too (`LAMP_APP_MEMORY`, #7415).
        crate::app_context::forget_with_everything(name, told);
        if let Some(lease) = lease
            && lease.everything_marked()
            && (told["forgotten"] == true || told["note"] == "I was keeping nothing of them.")
            && let Some(person) = lease.admitted_person()
        {
            owner.forget_person(person);
        }
    } else if name == crate::known_faces::FORGET
        && told["ok"] == true
        && let Some(person) = face_person
    {
        // On a room line the eyes only accept the requested name when its
        // normalized person matches the face actually seen saying that line.
        owner.forget_person(person);
    }
}

pub fn run_call_scoped(
    route: &Route,
    call: &ToolCall,
    request: u64,
    heard: bool,
    lease: &crate::memory_scope::ScopeLease,
) -> (&'static str, (Value, bool)) {
    run_call_with_scope(route, call, request, heard, Some(lease))
}

fn scope_current(lease: Option<&crate::memory_scope::ScopeLease>, request: u64) -> bool {
    lease.is_none_or(|lease| lease.key().request == request && lease.is_current())
}

fn spoken_scope_current(
    lease: Option<&crate::memory_scope::ScopeLease>,
    request: u64,
    context: Option<&lamp_msgs::RequestedAudioContext>,
) -> bool {
    scope_current(lease, request)
        && lease.zip(context).is_none_or(|(lease, context)| {
            let key = lease.key();
            key.request == context.request
                && key.session == context.provider_session
                && crate::process::boot_text(key.worker) == context.worker_boot
        })
}

/// The name a `remember_my_face` that saved a face keeps in that person's
/// own memory: only while the onboarding walk at `onboarding` has not yet
/// ended "who you are" ([`crate::onboarding::who_you_are_open`]); once it
/// has (done, skipped, failed, later), or with no walk, none, so a later
/// save by anyone keeps no "Their name is X." (the Reviewer-lead's P3 on
/// #4530). The name the eyes kept, else the one asked.
fn name_kept_with_face<'a>(
    call: &'a ToolCall,
    told: &'a Value,
    onboarding: Option<&Path>,
) -> Option<&'a str> {
    (call.name == crate::known_faces::REMEMBER
        && told["ok"] == true
        && onboarding.is_some_and(crate::onboarding::who_you_are_open))
    .then(|| {
        told["remembered"]
            .as_str()
            .or_else(|| call.args.get("name").and_then(Value::as_str))
    })
    .flatten()
    // As the eyes keep it: no Korean vocative ("민수야" is 민수).
    .map(|name| crate::language::without_vocative(name, crate::language::at_start()))
}

fn run_call_with_scope(
    route: &Route,
    call: &ToolCall,
    request: u64,
    heard: bool,
    lease: Option<&crate::memory_scope::ScopeLease>,
) -> (&'static str, (Value, bool)) {
    run_call_routed(route, call, request, heard, lease, false)
}

/// [`run_call_with_scope`], with `skills`: the route is a skills folder
/// ([`is_skills`]), so a call of the owner's newest make carries the
/// voice's word on it ([`just_made_for`], #10046); any other
/// executive's call (a light) reads nothing for it.
fn run_call_routed(
    route: &Route,
    call: &ToolCall,
    request: u64,
    heard: bool,
    lease: Option<&crate::memory_scope::ScopeLease>,
    skills: bool,
) -> (&'static str, (Value, bool)) {
    if !scope_current(lease, request) {
        return ("nobody", (unavailable(), false));
    }
    if let Route::Memory(socket, _, _, tasks) = route
        && crate::service_records::source::is_tool(&call.name)
    {
        return (
            "the record's source",
            crate::service_records::source::run(
                socket,
                tasks.as_deref(),
                &call.args,
                request,
                lease,
            ),
        );
    }
    // Once a linked service's read answered in this request, nothing else
    // in it runs but another read: a mail's or a page's words never become
    // a keep, a reminder, an action, a skill or a write. The one exception
    // is the send of the write already waiting, prepared and read back in
    // an earlier request, on a line that is a plain yes: the person's own
    // words agreed, and it goes exactly as prepared (lamp-29e7, 11 Nov: the
    // model checked the calendar on the person's "Yes." first).
    if crate::services::after_read(request)
        && !(matches!(route, Route::Services(_))
            && (crate::services::reads_only(&call.name)
                || crate::services::sends_waiting(
                    call,
                    request,
                    heard && crate::services::said_plain_yes(request),
                )))
    {
        return (
            "the services",
            (json!({ "error": crate::services::AFTER_READ }), true),
        );
    }
    let deadline = ASK_DEADLINE;
    let walk_ticket = matches!(route, Route::Executive(_) | Route::MakeLocal(_))
        .then(|| walk_runtime::begin(call, request, heard, lease))
        .flatten();
    let mut committed_make = None;
    let mut result = match route {
        Route::Memory(socket, faces, reminders, tasks) => {
            if crate::remember::is_forget(&call.name) {
                crate::remember_speaker::forget();
            }
            // Any memory call but a forget ends what a bare forget could
            // take as the one-face keep just made ([`ONE_FACE_KEPT`]): after
            // a recall on its line, "that" may be what it read (Thirteen's
            // P2 on #5022); a `remember` that keeps by one face sets it anew.
            if call.name != crate::remember::FORGET
                && let Ok(mut kept) = ONE_FACE_KEPT.lock()
            {
                kept.retain(|(at, ..)| lease.is_some_and(|lease| !same_session(at, &lease.key())));
            }
            // A `forget` whose heard line names what to forget is that
            // thing's, of the asker's own scope, never the last kept thing's
            // (#3113), on every switch.
            let said = (heard && call.name == crate::remember::FORGET)
                .then(|| {
                    crate::thread::THREAD
                        .lock()
                        .ok()?
                        .heard_for(request, std::time::Instant::now())
                })
                .flatten();
            // A forget by id the person agreed to after the lamp asked once
            // about it on a one-face line (#5627) runs exactly as held: never
            // read again from the yes's own words.
            let agreed = lease.is_some_and(|lease| {
                call.name == crate::remember::FORGET && lease.agreed_forget(&call.args)
            });
            // With `LAMP_ONE_FACE_FORGETS_ON_YES`, nor a forget their yes ran
            // as held, by its exact arguments (`ScopeLease::mark_held_yes`):
            // the yes line's own words never name it again (Thirteen's HOLD
            // on #8654, 1 Dec: a held `{"about": …}` was read as bare).
            let held_as_called = call.name == crate::remember::FORGET
                && crate::second_provider::one_face_forgets_on_yes()
                && lease.is_some_and(|lease| {
                    lease.held_yes_agreed(&call.name, &call.args) && !lease.sticky_held()
                });
            // A spoken forget whose line is no longer held (an earlier
            // forget in this request let the thread go) is never the
            // model's call unchecked: it asks which (C134).
            let unheard = heard
                && said.is_none()
                && !agreed
                && !held_as_called
                && !lease.is_some_and(|lease| lease.undoes_own_keep(&call.args));
            let named = if agreed || held_as_called {
                None
            } else {
                crate::remember::forget_unheard(call, unheard)
                    .or_else(|| crate::remember::named_forget(call, said.as_deref(), lease))
            };
            // The call as the model made it, before the line's words name
            // it: a held forget their yes ran is marked by these arguments
            // (`ScopeLease::mark_held_yes`).
            let as_called = call;
            let call = named.as_ref().unwrap_or(call);
            // With `LAMP_MEMORY_KEEP_HEARD`, a `remember` whose sentence has
            // words the line did not keeps that line instead (#2176).
            // With `LAMP_MEMORY_EVENTS`, a `remember`'s `on` is kept only
            // when the words heard in its line name a day (#1693).
            // A line that is only a yes, with no offer to keep before it,
            // keeps nothing; a yes to the lamp's offer is held against the
            // line the offer was about (#3504, N6).
            if let Some(told) = crate::remember::heard::yes_alone(call, request, heard, lease) {
                return ("the memory", (told, true));
            }
            // With `LAMP_KEEP_QUIETLY`, a `remember` the line did not ask
            // for, in a known person's own scope, is kept only when every key
            // word of its sentence was heard: a quiet keep is never said
            // back, so it is never the model's own words (#5053).
            if let Some(told) = crate::keep_quietly::unheard(call, request, heard, lease) {
                return ("the memory", (told, true));
            }
            // With `LAMP_APP_MEMORY`, a `remember` carrying an app's live
            // context line keeps nothing: "remember that" keeps the
            // person's own words, never the app's line (#7415).
            if let Some(told) = crate::app_context::keeps_a_line(call, crate::app_context::now_ms())
            {
                return ("the memory", (told, true));
            }
            // The words also give a day the model left out (#3987).
            let words = (heard && call.name == crate::remember::REMEMBER)
                .then(|| crate::remember::heard::words_for(request, lease))
                .flatten();
            let model = call;
            let dated = crate::remember::on::call_as_heard(call, words.as_deref());
            let call = dated.as_ref();
            let as_heard = crate::remember::heard::call_as_heard(call, request, heard, lease);
            let call = as_heard.as_ref().map_or(call, |(call, _)| call);
            // With `LAMP_MEMORY_REPLACES`, a `remember`'s journal line counts
            // its words against those heard in its line (#2510).
            let heard_words = (heard
                && model.name == crate::remember::REMEMBER
                && crate::remember::replaces_on())
            .then(|| crate::remember::heard::words_for(request, lease))
            .flatten();
            let heard_kept = crate::remember::heard::on().then_some(as_heard.is_some());
            let (told, answered) = crate::remember::noted::remember_noted(
                socket,
                model,
                heard_words.as_deref(),
                heard_kept,
                lease,
                || match lease {
                    // A keep or single-item forget admitted as the room's
                    // waits for the eyes' bounded late identity. A person
                    // named by the line's end plus 300 ms gets their own
                    // scope; otherwise the room's scope is used (#2807).
                    Some(lease)
                        if matches!(
                            model.name.as_str(),
                            crate::remember::REMEMBER | crate::remember::FORGET
                        ) =>
                    {
                        let started = std::time::Instant::now();
                        // A line A's only by the one-face rule, its reads
                        // the room's: its `remember` is A's, and its
                        // single-item forget searches A's and then the
                        // room's, never narrower than the keep
                        // (`LAMP_PERSON_SCOPE_ONE_FACE`, option 2 of
                        // reviewer-three's P1 on #4584; Fourteen's forget
                        // FAIL on lamp-9adf, build 9699).
                        let late = lease.keeper_within(crate::memory_scope::KEEPER_WAIT);
                        // With `LAMP_PERSON_SCOPE_ONE_FACE_READS`, a forget
                        // on a line someone's by the one-face rule never runs,
                        // the single-item one its keep reaches among them:
                        // nothing saw the mouth say it (the memory owner,
                        // 16:49 on #5385). Read after the late look, which
                        // may take the line by the rule as it ends.
                        // The one exception: the second route taking back
                        // this request's own new keep on its own doubt
                        // (`LAMP_MEMORY_DOUBT_UNDOES`, C37).
                        // Nor (#5627) the forget by id their yes agreed to,
                        // the lamp having asked them once about it.
                        // A line from a name the eyes hold (`LAMP_FACE_STICKY`,
                        // `ScopeLease::sticky_held`) takes no yes either.
                        // With `LAMP_ONE_FACE_FORGETS_ON_YES`, nor the forget
                        // their yes ran as held (the memory owner's call of
                        // 30 Nov on #8654: held as called on a line of
                        // theirs, its yes on this one; `mark_held_yes`).
                        let held_ran = crate::second_provider::one_face_forgets_on_yes()
                            && lease.held_yes_agreed(&as_called.name, &as_called.args)
                            && !lease.sticky_held();
                        if model.name == crate::remember::FORGET
                            && lease.forgets_need_mouth()
                            && !lease.undoes_own_keep(&call.args)
                            && (!lease.agreed_forget(&call.args) || lease.sticky_held())
                            && !held_ran
                        {
                            eprintln!(
                                "lamp-voice: request {request}: a forget on a line whose keep is the one known face's is not run: nothing saw the mouth say it (LAMP_PERSON_SCOPE_ONE_FACE_READS)"
                            );
                            return (
                                serde_json::json!({
                                    "forgotten": false,
                                    "note": crate::second_provider::ONE_FACE_FORGET,
                                }),
                                true,
                            );
                        }
                        // Nor a correction of a kept thing (`replaces`): it
                        // retires the old fact, as a forget would (the
                        // privacy read's P2 on #5592), on a line kept for
                        // the owner away too (`LAMP_OWNER_AWAY_KEEP`,
                        // Seventh's P2 on #9382). A plain keep runs.
                        // But the correction their yes agreed to by their face
                        // alone in view (`LAMP_ONE_FACE_FORGETS_ON_YES`).
                        // Re-run on the keep itself (`run_one_face_keep`):
                        // the owner's latch may come in the keep's wait below
                        // (Tests' P2 on #9382).
                        if crate::remember::correction_refused(lease, &model.name, &call.args) {
                            eprintln!(
                                "lamp-voice: request {request}: a correction on a line whose keep is the one known face's is not run: nothing saw the mouth say it (LAMP_PERSON_SCOPE_ONE_FACE_READS)"
                            );
                            return (
                                serde_json::json!({
                                    "kept": false,
                                    "note": crate::second_provider::ONE_FACE_FORGET,
                                }),
                                true,
                            );
                        }
                        // Only a forget naming what (`about`) or which
                        // (`source_id`) reaches their scope: a bare "forget
                        // that" is `forget_last`, and after the room's
                        // recall on this line it would take their last kept
                        // thing, so it stays the room's (Thirteen's P2 on
                        // #5022).
                        let named = |key: &str| call.args.get(key).is_some_and(|v| !v.is_null());
                        // Or the owner's, kept for them away from the eyes
                        // (`LAMP_OWNER_AWAY_KEEP`, #9374): handled as a
                        // one-face keep, its forget refused alike.
                        let reached = late
                            .is_none()
                            .then(|| lease.keeps_for(&model.name))
                            .flatten();
                        // Except the keep their previous line just made: a
                        // bare "forget that" on the very next line, nothing
                        // asked of the memory before it, is about that keep,
                        // so the room's `forget_last` would take another
                        // thing (C88, lamp-06c1, 6 Nov: the Wi-Fi name). It
                        // is not run in theirs either, as nothing saw the
                        // mouth say it (the memory owner, 16:49 on #5385):
                        // nothing is forgotten, and the lamp asks them to
                        // look at it.
                        let bare = model.name == crate::remember::FORGET
                            && !named("about")
                            && !named("source_id");
                        // A forget by what or which ends the mark too (Jarvis's
                        // P3 on #5608): a bare forget after it on the same
                        // line would be about something else.
                        if model.name == crate::remember::FORGET
                            && !bare
                            && let Ok(mut kept) = ONE_FACE_KEPT.lock()
                        {
                            kept.retain(|(at, ..)| !same_session(at, &lease.key()));
                        }
                        // Any bare forget on a one-face line runs nowhere: not
                        // in theirs, as nothing saw the mouth say it, and not
                        // as the room's `forget_last`, which takes another
                        // thing. Right after their plain new keep, the lamp
                        // says it will forget it when it sees them say it;
                        // otherwise it asks which.
                        if bare
                            && !held_ran
                            && let Some(person) = reached.as_deref()
                        {
                            let just = one_face_just_kept(lease.key(), person);
                            eprintln!(
                                "lamp-voice: request {request}: a bare forget on a one-face line is not run{}: nothing saw the mouth say it (LAMP_PERSON_SCOPE_ONE_FACE)",
                                if just { ", right after their keep" } else { "" }
                            );
                            // With `LAMP_ONE_FACE_FORGETS_ON_YES` their face
                            // alone in view is enough for a forget on their
                            // yes, so the mouth gate's "when I can see you say
                            // it" is no longer true there: it asks which, as
                            // any other bare forget does (row 8654 L2).
                            let note = if just
                                && !(crate::second_provider::one_face_forgets_on_yes()
                                    && lease.in_view_by_one_face())
                            {
                                ONE_FACE_JUST_KEPT
                            } else {
                                ONE_FACE_BARE_FORGET
                            };
                            return (json!({"forgotten": false, "note": note}), true);
                        }
                        let one_face = reached.filter(|_| {
                            model.name != crate::remember::FORGET
                                || named("about")
                                || named("source_id")
                        });
                        // The forget by id their yes agreed to, the lamp
                        // having asked them once about it (#5627): in their
                        // scope by that id alone, theirs by one face or by
                        // sight. A line narrowed since (another face or
                        // voice) is nobody's: nothing is forgotten, never
                        // the room's (Thirteen's P3 on #6673).
                        if model.name == crate::remember::FORGET && lease.agreed_forget(&call.args)
                        {
                            let theirs = one_face.clone().or_else(|| {
                                lease
                                    .scope()
                                    .and_then(|scope| scope.person().map(str::to_owned))
                            });
                            return match theirs {
                                Some(person) => {
                                    eprintln!(
                                        "lamp-voice: request {request}: the forget their yes agreed to runs in their scope by its id (LAMP_PERSON_SCOPE_ONE_FACE_READS)"
                                    );
                                    // By its id alone; the words it was
                                    // about then take their exchanges about
                                    // it, theirs only, as a forget about
                                    // does (C128, lamp-06c1 build 13523).
                                    let by_id = ToolCall {
                                        args: json!({"source_id": call.args["source_id"]}),
                                        ..call.clone()
                                    };
                                    // The words the lamp held when it
                                    // asked, from the heard line: all the
                                    // yes widens by, never the model's
                                    // `about` on the yes (the
                                    // Reviewer-lead's P2-a on #8300).
                                    let about = lease.agreed_about().map(Value::String);
                                    // The forget they agreed to first, so
                                    // no listing after it can leave it
                                    // without time (P2-c on #8300).
                                    let told = crate::remember::run_scoped_for(
                                        socket,
                                        &by_id,
                                        deadline.saturating_sub(started.elapsed()),
                                        lease,
                                        &person,
                                    );
                                    match about.as_ref() {
                                        Some(about) => {
                                            let told = crate::remember::agreed_forget_exchanges(
                                                socket,
                                                told,
                                                about,
                                                &person,
                                                deadline.saturating_sub(started.elapsed()),
                                                lease,
                                            );
                                            // And the observations naming
                                            // it that the ask matched beside
                                            // it (#8038).
                                            let told = crate::remember::agreed_forget_observations(
                                                socket,
                                                told,
                                                about,
                                                &person,
                                                deadline.saturating_sub(started.elapsed()),
                                                lease,
                                            );
                                            // One app's facts those words
                                            // name go with it (#8228), last:
                                            // up to 24 pages and a forget a
                                            // fact, so it only spends what
                                            // the exchanges and observations
                                            // left, and one it had no time
                                            // for says some may be left
                                            // (Sixth's P2 on #9026).
                                            crate::remember::agreed_forget_app_facts(
                                                socket,
                                                told,
                                                about,
                                                &person,
                                                deadline.saturating_sub(started.elapsed()),
                                                lease,
                                            )
                                        }
                                        None => told,
                                    }
                                }
                                None => {
                                    eprintln!(
                                        "lamp-voice: request {request}: the forget their yes agreed to is not run: the line is no longer theirs (LAMP_PERSON_SCOPE_ONE_FACE_READS)"
                                    );
                                    (
                                        json!({"forgotten": false, "note": crate::remember::AGREED_FORGET_NOT_NOW}),
                                        true,
                                    )
                                }
                            };
                        }
                        match (late, one_face) {
                            // A forget naming what or which on a line theirs
                            // only by the one-face rule runs nowhere, theirs
                            // or the room's: one known face counts for saving
                            // and recall, never for forgetting, until the
                            // mouth is seen (the memory owner, 16:49 on
                            // #5385). It deleted in their scope while the
                            // mouth was unseen, so someone off camera could
                            // remove their kept thing by naming it (#5627).
                            // The lamp asks them to say it where it can see
                            // them. A line the mouth was seen saying is
                            // theirs by scope and never reaches here.
                            // With `LAMP_ONE_FACE_FORGETS_ON_YES`, the forget
                            // their yes ran as held (`held_ran`, the memory
                            // owner's call of 30 Nov on #8654) runs in their
                            // scope, then the room's, as a one-face forget.
                            (None, Some(person))
                                if model.name == crate::remember::FORGET && held_ran =>
                            {
                                eprintln!(
                                    "lamp-voice: request {request}: the forget their yes ran as held runs as theirs (LAMP_ONE_FACE_FORGETS_ON_YES)"
                                );
                                crate::remember::run_one_face_forget(
                                    socket,
                                    call,
                                    deadline.saturating_sub(started.elapsed()),
                                    lease,
                                    &person,
                                )
                            }
                            (None, Some(_)) if model.name == crate::remember::FORGET => {
                                eprintln!(
                                    "lamp-voice: request {request}: a forget naming what or which on a one-face line is not run: nothing saw the mouth say it (LAMP_PERSON_SCOPE_ONE_FACE)"
                                );
                                // Nothing was forgotten: a "forget it" after
                                // it carries nothing (Jarvis's P3 on #5666).
                                crate::remember::drop_carry(Some(lease));
                                (
                                    json!({"forgotten": false, "note": ONE_FACE_NAMED_FORGET}),
                                    true,
                                )
                            }
                            (None, Some(person)) => {
                                let kept = crate::remember::run_one_face_keep(
                                    socket,
                                    call,
                                    deadline.saturating_sub(started.elapsed()),
                                    lease,
                                    &person,
                                );
                                // Only a plain new keep, so it is their newest
                                // kept thing: one the store had already
                                // (`existing`, told with a note) or a
                                // correction (`replaced`) is not, and their
                                // `forget_last` would take another, older one
                                // (Thirteen's P2 on #5608).
                                if kept.0["remembered"] == true
                                    && kept.0.get("note").is_none()
                                    && kept.0.get("replaced").is_none()
                                    && lease.keeps_for(crate::remember::REMEMBER).as_deref()
                                        == Some(person.as_str())
                                {
                                    one_face_kept(lease.key(), person, kept.0["id"].as_u64());
                                }
                                kept
                            }
                            (Some(person), _) => {
                                eprintln!(
                                    "lamp-voice: request {request}: a memory write in a line admitted as the room's goes to the known face the eyes named by its end ({} ms)",
                                    started.elapsed().as_millis()
                                );
                                crate::remember::run_scoped_for(
                                    socket,
                                    call,
                                    deadline.saturating_sub(started.elapsed()),
                                    lease,
                                    &person,
                                )
                            }
                            (None, None) => crate::remember::run_scoped(
                                socket,
                                call,
                                deadline.saturating_sub(started.elapsed()),
                                lease,
                            ),
                        }
                    }
                    Some(lease) => crate::remember::run_scoped(socket, call, deadline, lease),
                    None => crate::remember::run_of(socket, call, deadline, request),
                },
            );
            let told = crate::remember::heard::answered(
                told,
                model,
                as_heard.as_ref(),
                crate::remember::replaces_on(),
            );
            // "Forget everything about me" said at the lamp by the known
            // person whose line it is: their face, and the name it keeps,
            // go too, as "forget my face" empties their memory (#2850). Only
            // for a request the second route's guard marked as asking for
            // everything (#3564): Live and texts never mark one, so there
            // the face is kept.
            let (told, answered) = match (faces, lease) {
                (Some((who, switches)), Some(lease))
                    if heard && model.name == crate::remember::FORGET_EVERYTHING =>
                {
                    crate::remember::forget_everything_face((told, answered), who, *switches, lease)
                }
                _ => (told, answered),
            };
            // The owner's own: the place the app set goes too, on the same
            // mark (#4333), its switch on or not (#4356); never for another
            // person's line or the room's.
            let (told, answered) = match lease {
                Some(lease) if heard && model.name == crate::remember::FORGET_EVERYTHING => {
                    crate::owner_place::forget_with_everything((told, answered), lease)
                }
                _ => (told, answered),
            };
            // And the owner's voice print, on the same mark and rule, its
            // switch on or not (`crate::owner_voice`).
            let (told, answered) = match lease {
                Some(lease) if heard && model.name == crate::remember::FORGET_EVERYTHING => {
                    crate::owner_voice::forget_with_everything((told, answered), lease)
                }
                _ => (told, answered),
            };
            // And the setup's journal the image keeps on the eMMC (#5144),
            // which can hold what they said at setup, on the same mark and
            // rule (`crate::setup_journal`).
            let (told, answered) = match lease {
                Some(lease) if heard && model.name == crate::remember::FORGET_EVERYTHING => {
                    crate::setup_journal::forget_with_everything((told, answered), lease)
                }
                _ => (told, answered),
            };
            // And the made skills' undo keep (`LAMP_MAKE_NO_ASKS`): a removed
            // skill's package and the record of what was done, on the same
            // mark and rule (`crate::make_no_asks`).
            let (told, answered) = match lease {
                Some(lease) if heard && model.name == crate::remember::FORGET_EVERYTHING => {
                    crate::make_no_asks::forget_with_everything((told, answered), lease)
                }
                _ => (told, answered),
            };
            // And the skills made or turned in their conversation (#7660,
            // `crate::just_made`), on the same mark and rule.
            let (told, answered) = match lease {
                Some(lease) if heard && model.name == crate::remember::FORGET_EVERYTHING => {
                    crate::just_made::forget_with_everything((told, answered), lease)
                }
                _ => (told, answered),
            };
            // And the makes they asked for that still wait their turn
            // (`LAMP_MAKE_QUEUE`, #7679), on the same mark and rule.
            let (told, answered) = match lease {
                Some(lease) if heard && model.name == crate::remember::FORGET_EVERYTHING => {
                    crate::make_queue::forget_with_everything((told, answered), lease)
                }
                _ => (told, answered),
            };
            // And the name typed at setup, on the same mark and rule (#4461),
            // after the place, which finds the owner by that name.
            let (told, answered) = match lease {
                Some(lease) if heard && model.name == crate::remember::FORGET_EVERYTHING => {
                    crate::person::forget_with_everything((told, answered), lease)
                }
                _ => (told, answered),
            };
            // And the reminders they set, once their memory is emptied
            // (#4527's P2): never the room's, nor anyone else's.
            let (told, answered) = match (reminders, lease) {
                (Some(directory), Some(lease))
                    if heard && model.name == crate::remember::FORGET_EVERYTHING =>
                {
                    schedule_whose::forget_reminders((told, answered), directory, lease)
                }
                _ => (told, answered),
            };
            // And the index of the sessions the lamp started (#6274), on the
            // same mark and rule: the owner's alone.
            let (told, answered) = match (tasks, lease) {
                (Some(directory), Some(lease))
                    if heard && model.name == crate::remember::FORGET_EVERYTHING =>
                {
                    crate::agent_tasks::forget_sessions_with_everything(
                        (told, answered),
                        directory,
                        lease,
                    )
                }
                _ => (told, answered),
            };
            // "Forget everything" heard, and kept: every made skill's notes
            // go too (#7245), with their switch alone.
            if heard
                && model.name == crate::remember::FORGET_EVERYTHING
                && told.get("error").is_none()
            {
                crate::made_skill::forget_all_notes_soon();
            }
            // And every app's live context line (`LAMP_APP_MEMORY`, #7415),
            // or the one app's a "forget what <app> said" names.
            if heard {
                crate::app_context::forget_with_everything(&model.name, &told);
                crate::app_context::forget_about(&model.name, &model.args, &told);
            }
            ("the memory", (told, answered))
        }
        Route::Executive(directory) => {
            let (answer, answered) = ask_with_context(
                directory,
                &stop_as_heard(directory, call, request, heard),
                deadline,
                None,
                skills.then_some((request, heard, lease)),
            );
            ("the executive", (answer.told, answered))
        }
        // A session of theirs, named, only for the lamp's owner, heard, as
        // the services hold it (#6274); a look stops with the request.
        Route::Tasks(place) => (
            "the tasks part",
            crate::agent_tasks::run_asked(
                place,
                call,
                request,
                &crate::agent_tasks::Asker::of(heard, lease),
                crate::agent_tasks::DEADLINE,
            ),
        ),
        Route::MakeLocal(skills) => {
            // `change_skill` is run as `make_skill`'s call with `change`
            // (#8008, [`crate::made_change::as_make`]); the second route's
            // stream has already read it so.
            let as_make =
                crate::made_change::as_make(&call.name, &call.args).map(|args| ToolCall {
                    id: call.id.clone(),
                    name: crate::made_skill::MAKE.into(),
                    args,
                });
            let call = as_make.as_ref().unwrap_or(call);
            let mut told = walk_runtime::with_make(walk_ticket.as_ref(), || {
                crate::make_skill_local::answer(call, request, heard, lease, skills.as_deref())
            });
            committed_make =
                walk_runtime::committed_make(walk_ticket.as_ref(), request, heard, lease, &told);
            // A question about their skills that came to the made ones
            // (`LAMP_SKILL_STATE_TOLD`, #7335's row): the answer carries
            // every skill's line too. A make's is untouched; off, as before.
            crate::skill_about::with_made_here(
                call,
                &mut told,
                request,
                heard,
                lease,
                skills.as_deref(),
            );
            ("the lamp's own model", (told, true))
        }
        Route::Schedule(directory) => {
            // A length or time the line did not give is asked for, never
            // set as the model chose it (#8182, `LAMP_TIMER_ASKS_HOW_LONG`).
            if let Some(told) = crate::reminders::when_not_heard(&call.name, request, heard) {
                return ("the schedule through the executive", (told, false));
            }
            let caller = schedule_whose::caller(lease, &call.name);
            let (mut told, answered) = ask_schedule_for(directory, call, deadline, Some(&caller));
            // A reminder its known creator set, or cancelled, is their
            // linked record (`LAMP_SERVICE_RECORDS_REMINDERS`). Read from
            // the schedule's own answer, before any skill line is added.
            if answered {
                crate::service_records::reminder_rows::after_call(
                    &call.name,
                    &call.args,
                    Some(&schedule_whose::record_caller(lease, &call.name, &caller)),
                    &told,
                    crate::service_records::unix_ms(),
                );
            }
            // A reminder asked about may be one of the lamp's skills
            // (`LAMP_SKILL_STATE_TOLD`, #7335's row): `list_reminders`'
            // answer carries the skills' lines too. Off, as before.
            crate::skill_about::with_reminders_here(
                &call.name, &mut told, answered, request, heard, lease,
            );
            ("the schedule through the executive", (told, answered))
        }
        // A face is the person's at the lamp: only words they said there
        // may keep or forget one, never a request the lamp wrote or a text
        // from the app (the reviewer on #1713), as for marks.
        Route::Faces(..) if !heard => ("the eyes", (json!({"error": FACES_IN_PERSON}), false)),
        Route::Faces(socket, ..) if crate::photo_faces::is_tool(&call.name) => {
            ("the eyes", crate::photo_faces::run(socket, call))
        }
        // A yes to being named is taken only from the line's own admitted
        // scope, the named person's (#1997): none, revoked or narrowed to
        // the room is nobody's.
        Route::Faces(_, _, onboarding) if call.name == crate::onboarding::learn_later::DECLINED => {
            (
                "the walk",
                crate::onboarding::learn_later::declined(call, onboarding.as_deref()),
            )
        }
        Route::Faces(socket, switches, onboarding) => 'faces: {
            // A name given to "What should I call you?" (#7876): answered.
            if call.name == crate::known_faces::REMEMBER {
                crate::onboarding::learn_later::remembered(onboarding.as_deref());
            }
            // The owner's "I'm <the typed name>" from their own face kept
            // under another name links that face as the owner in place of a
            // rename (`LAMP_OWNER_LINK`, #7501); anything else goes on.
            if let Some(told) =
                crate::owner_link::taken(call, request, heard, lease, onboarding.as_deref())
            {
                break 'faces ("the owner link", told);
            }
            let person = lease
                .and_then(|lease| lease.scope())
                .and_then(|scope| scope.person());
            // "Forget my face": nothing heard or saved before it follows
            // anyone (`LAMP_MEMORY_FOLLOWS_FACE`), whatever its outcome.
            if call.name == crate::known_faces::FORGET {
                crate::follows_face::forgot();
                if switches.remember_speaker {
                    crate::remember_speaker::forget();
                }
            }
            // Who the eyes saw saying this line: a room's "forget my face"
            // forgets only a face seen saying it (El's P2 on #3018).
            let line = ((call.name == crate::known_faces::FORGET && person.is_none())
                || (call.name == crate::known_faces::REMEMBER && switches.remember_speaker))
                .then(|| crate::speaking_faces::line_seen(request))
                .flatten();
            // A rename of the setup owner's face moves the owner with it,
            // counted in flight before the eyes are asked so the owner's
            // refresh never drops them meanwhile (`OwnerRename`).
            let renaming = crate::known_faces::OwnerRename::begin(call, onboarding.as_deref());
            // The first save at setup, while the walk has not yet ended "who
            // you are": the name is said back for a yes, or spelled (#5140).
            // One read of the small local onboarding file, only for a save
            // with names checked.
            let switches = crate::known_faces::FaceSwitches {
                at_setup: switches.checked
                    && call.name == crate::known_faces::REMEMBER
                    && onboarding
                        .as_deref()
                        .is_some_and(crate::onboarding::who_you_are_open),
                ..*switches
            };
            // Whom the eyes replaced goes to the rename only, never to the
            // model (Reviewer-three's P1 on #5149).
            let forget_ticket = (call.name == crate::known_faces::FORGET)
                .then(|| {
                    onboarding
                        .as_deref()
                        .and_then(crate::onboarding::forget::Ticket::capture)
                })
                .flatten();
            let crate::known_faces::ScopedFaceAnswer {
                told,
                replaced,
                forgotten,
            } = crate::known_faces::run_scoped_effects(
                socket,
                call,
                switches,
                person,
                line.as_ref(),
                request,
                lease,
            );
            if let Some(renaming) = renaming {
                renaming.answered(&told.0, replaced.as_deref());
            }
            // "Forget my face" by the known person whose line it is: their
            // memory goes with it (`LAMP_MEMORY_FORGET_ALL`, #2850).
            let told = match lease {
                Some(lease) if call.name == crate::known_faces::FORGET && person.is_some() => {
                    crate::remember::forget_face_memory(told, lease, deadline)
                }
                _ => told,
            };
            // A face saved by this tool: the face cache goes cold at once
            // (#2807, `FaceCache::face_remembered`), without waiting for the
            // refresh to see the eyes' known file change.
            if call.name == crate::known_faces::REMEMBER
                && told.0["ok"] == true
                && let Some(lease) = lease
            {
                lease.face_remembered();
            }
            // A face saved while the walk leads "who you are" to its end:
            // the name it was saved under is kept in that person's own
            // memory, off this call's path (`remember::keep_name_with_face`,
            // the onboarding forgets report). Read before the mailbox below.
            if let Some(name) = name_kept_with_face(call, &told.0, onboarding.as_deref()) {
                crate::remember::keep_name_with_face(name);
            }
            // A setup save refused for the read-back, which the voice holds
            // for its yes: "who you are" stays open for it (the
            // Reviewer-lead's P1 on #5415), so that yes still saves at setup.
            if heard
                && switches.at_setup
                && crate::known_faces::refused_for_the_read_back(&told.0)
                && let Some(file) = onboarding.as_deref()
            {
                crate::onboarding::face_save_held(file);
            }
            // A face saved while the walk leads "who you are" ends that step
            // (#3740), through the mailbox `setup_step` writes; one saved
            // before it is asked ends it when it comes up, unless a face is
            // forgotten first (#3640).
            if call.name == crate::known_faces::REMEMBER
                && told.0["ok"] == true
                && let Some(file) = onboarding
            {
                // The name the eyes kept (Fourth on #4290), else the one asked.
                crate::onboarding::face_saved(
                    file,
                    told.0["remembered"]
                        .as_str()
                        .or_else(|| call.args.get("name").and_then(Value::as_str)),
                );
            }
            if call.name == crate::known_faces::FORGET
                && told.0["ok"] == true
                && let Some(file) = onboarding
            {
                if crate::onboarding::walk_v2::on() {
                    let current =
                        || crate::known_faces::required_forget_scope(lease, request, person);
                    if current() {
                        crate::known_faces::owner_forgotten();
                        if let (Some(ticket), Some(erased)) = (forget_ticket, forgotten) {
                            ticket.post(file, erased, current);
                        }
                    }
                } else {
                    crate::known_faces::owner_forgotten();
                    crate::onboarding::face_forgotten(file);
                }
            }
            // A face saved in a line of the room's: the caller's own lines
            // before it follow them (`LAMP_MEMORY_FOLLOWS_FACE`, #2176).
            if call.name == crate::known_faces::REMEMBER
                && person.is_none()
                && told.0["ok"] == true
                && let Some(name) = told.0["remembered"].as_str()
            {
                crate::remember::face_saved(request, &crate::known_faces::memory_person(name));
            }
            ("the eyes", told)
        }
        Route::Mark(session) => ("the marks", crate::marked::run(session, call, heard)),
        Route::Onboarding(file) => ("the onboarding", crate::onboarding::run(file, call)),
        Route::Devices(read) => (
            "the devices",
            // The kept list is copied out and back: the lock is never held
            // across the wait for the cloud.
            {
                let mut cache = crate::devices_tools::CACHE
                    .lock()
                    .map(|cache| cache.clone())
                    .unwrap_or_default();
                let told = crate::devices_tools::run(
                    &mut crate::devices_tools::Bus::of_the_lamp(),
                    &mut cache,
                    *read,
                    crate::devices_tools::ANSWER_WITHIN,
                );
                if let Ok(mut kept) = crate::devices_tools::CACHE.lock() {
                    *kept = cache;
                }
                told
            },
        ),
        Route::Watch => ("the watches", crate::watches::run(&call.name, &call.args)),
        Route::DeskStop => ("the devices", {
            let mut cache = crate::devices_tools::CACHE
                .lock()
                .map(|cache| cache.clone())
                .unwrap_or_default();
            let told = crate::devices_tools::run_stop(
                &mut crate::devices_tools::Bus::of_the_lamp(),
                &mut cache,
                crate::devices_tools::STOP_WITHIN,
            );
            if let Ok(mut kept) = crate::devices_tools::CACHE.lock() {
                *kept = cache;
            }
            told
        }),
        Route::ReportsStop(held) => (
            "the reports",
            crate::reports_stop::run(
                &mut crate::reports_stop::Bus::of_the_lamp(),
                heard,
                *held,
                crate::reports_stop::ANSWER_WITHIN,
            ),
        ),
        // A question about a skill on the lamp (`LAMP_SKILL_STATE_TOLD`,
        // #7335): told from the lamp's own records, no skill run.
        Route::UseSkill(settings) if crate::skill_about::asked(call).is_some() => (
            crate::skill_about::WHOM,
            (
                crate::skill_about::told_here(
                    crate::skill_about::asked(call).unwrap_or_default(),
                    request,
                    heard,
                    lease,
                    settings.skills.as_deref(),
                ),
                true,
            ),
        ),
        Route::UseSkill(settings) => {
            let skills = skill_tools(settings);
            let translated = crate::use_skill::translate(call, crate::use_skill::offered(&skills));
            // "Stop looking at my desk" sent as the remarks' off (#8404).
            let stop = translated
                .as_ref()
                .ok()
                .and_then(|skill| desk_stop_as_heard(settings, skill, request, heard));
            match (translated, stop) {
                (_, Some(stop)) => run_call_with_scope(
                    &crate::tools::route(settings, &stop.name),
                    &stop,
                    request,
                    heard,
                    lease,
                ),
                // Only ever a skills' socket, in either folder (the reviewer
                // on #1696, #1656).
                (Ok(skill), None) => match crate::tools::route(settings, &skill.name) {
                    found @ Route::Executive(_) if is_skills(settings, &found) => {
                        let (whom, (mut told, answered)) =
                            run_call_routed(&found, &skill, request, heard, lease, true);
                        if answered {
                            told_ran(settings, &skills, &skill, &mut told);
                        }
                        (whom, (told, answered))
                    }
                    _ => ("nobody", (unavailable(), false)),
                },
                // Refused by the voice itself, no skill asked: the journal
                // says so (the reviewer on #1706). A made skill turned off,
                // which `use_skill` names none of, is its run now
                // (`LAMP_MADE_SKILL_OFF_SAID`, #7562).
                (Err(told), None) => match crate::made_run::use_skill_off_here(
                    call,
                    request,
                    heard,
                    lease,
                    settings.skills.as_deref(),
                ) {
                    Some(ran) => (MADE_RUN_WHOM, (ran, true)),
                    None => (crate::use_skill::NAME, (told, true)),
                },
            }
        }
        Route::Services(folder) => (
            "the services",
            crate::services::run(folder, call, request, heard, lease),
        ),
        Route::AgentAsk => (
            "the lamp's agent",
            (crate::agent_asks::run(call, request, heard, lease), true),
        ),
        Route::SeenActivity(posture, _) => (
            "the seen activity yes",
            (crate::seen_yes::run(call, request, heard, *posture), true),
        ),
        Route::Decline
        | Route::Clock
        | Route::ReportsState
        | Route::Sleep
        | Route::DeskTime
        | Route::Goals
        | Route::Nobody => ("nobody", (unavailable(), false)),
    };
    // The native action's receipt was frozen while its request was current.
    // A later speech cut keeps completion, but never receives reply content.
    let committed = committed_make
        .is_some_and(|receipt| walk_runtime::finish_committed(receipt, &mut result.1.0));
    if scope_current(lease, request) {
        if !committed {
            walk_runtime::finish(
                walk_ticket,
                call,
                (request, heard, lease),
                &mut result.1.0,
                result.1.1,
                || scope_current(lease, request),
            );
        }
        result
    } else {
        (result.0, (unavailable(), false))
    }
}

/// Ask the executive to run one call and wait at most `deadline` for its
/// answer, connecting included. Blocking: for a thread of its own. Always
/// returns what to tell the model; the second value says whether the
/// executive answered.
///
/// One line out, `{"op":"call","name":...,"args":{...}}`, and one line
/// back: `{"ok":true,"result":{...}}`, whose result goes to the model as it
/// is, or `{"ok":false,"error":"..."}`, whose words do.
pub fn ask(directory: &Path, call: &ToolCall, deadline: Duration) -> (Value, bool) {
    let (answer, answered) = ask_with_context(directory, call, deadline, None, None);
    (answer.told, answered)
}

/// The desk noticing's stop ([`crate::seen_yes::STOP`]) for `skill`, a
/// translated `use_skill` call of the seen reactions' remarks snooze or off,
/// when the person's own line for `request` names the looking, not the
/// remarks ([`crate::seen_yes::stop_instead`], #8404); only with seen
/// activity on, where the stop is declared, and only for a line heard.
/// `None`: the call as the model made it.
fn desk_stop_as_heard(
    settings: &Settings,
    skill: &ToolCall,
    request: u64,
    heard: bool,
) -> Option<ToolCall> {
    if !settings.seen_activity || !heard || skill.name != crate::seen_yes::REMARKS {
        return None;
    }
    let words = crate::stop_scope::heard_words(request, heard);
    let stop = crate::seen_yes::stop_instead(skill, words.as_deref())?;
    eprintln!(
        "lamp-voice: {} for request {request}: the heard words stop the looking, so {} instead",
        skill.name, stop.name
    );
    Some(stop)
}

/// `call` as the person's own words for `request` scope it, when it is a
/// shared stop's snooze, off or on offering kinds in `directory`'s tools
/// file ([`crate::stop_scope`], #7473: the owner's call, the lamp reads the
/// words); otherwise as it is. Nothing is read for any other call.
fn stop_as_heard(directory: &Path, call: &ToolCall, request: u64, heard: bool) -> ToolCall {
    if !heard || !crate::stop_scope::may_be_stop(call) {
        return call.clone();
    }
    let words = crate::stop_scope::heard_words(request, heard);
    match crate::stop_scope::scoped(
        call,
        &catalog(&directory.join(CATALOG_FILE)),
        words.as_deref(),
    ) {
        Some((scoped, line)) => {
            eprintln!("lamp-voice: {} for request {request}: {line}", call.name);
            scoped
        }
        None => call.clone(),
    }
}

/// The key the voice adds to a call line to `lamp-skills` (#8475,
/// `LAMP_TASK_NO_YES`): `true` when the call is the owner's named ask
/// ([`spoken_ask`]). `lamp-skills` reads it from the voice's peer alone
/// (its cgroup), never from the call's `args`, which are the model's.
pub const SPOKEN_ASK: &str = "spoken_ask";

/// Whether `call` is the owner's named ask (#8475): the very call the
/// heard words named in full ([`crate::skill_named::CALL_ID`], in code),
/// and no other. A model's call is never one, even of a skill the owner
/// named a moment ago (the voice's record of spoken asks names a skill, not
/// a call): a later turn's call, a half match's, or one the model made from
/// text it was shown would otherwise send with no yes (Heron's P1 on #8550).
pub fn spoken_ask(call: &ToolCall) -> bool {
    call.id == crate::skill_named::CALL_ID
}

/// [`spoken_ask`] on the lamp, for a line to `lamp-skills`: with
/// `LAMP_TASK_NO_YES` on, whether `call` is the owner's named ask; off,
/// none, and the line is as before. A tool's call and a made skill's run
/// now (`make_skill`'s `run`, the `run` op, the first builder's P2 on
/// #8550) say it alike.
pub fn spoken_ask_here(call: &ToolCall) -> Option<bool> {
    lamp_services::task_no_yes::on().then(|| spoken_ask(call))
}

/// The key the voice adds, the make's name, to a call line to
/// `lamp-skills` for a model's run of the owner's newest make here, taken as named though the
/// heard words named it in no full call (#10046,
/// [`crate::just_made::run_named_here`]); its [`SPOKEN_ASK`] stays false.
/// lamp-skills runs it, but never hands it over as asked aloud, so each
/// of its sends keeps its own spoken yes. Read from the voice's peer
/// alone, never from the call's `args`, and only for a run of the skill it
/// names.
pub const JUST_MADE: &str = "just_made";

/// The owner's newest make here ([`JUST_MADE`]) when `call`, with the
/// voice's word `spoken_ask` on it, is a run of it, for the line's request,
/// whether it was heard and its memory scope (`asker`): `use_skill` or the
/// skill's own function, as a run now of it is. With no asker (a bare
/// [`ask`]), never.
fn just_made_for(
    call: &ToolCall,
    spoken_ask: Option<bool>,
    asker: Option<(u64, bool, Option<&crate::memory_scope::ScopeLease>)>,
) -> Option<String> {
    asker.and_then(|(request, heard, lease)| {
        crate::just_made::run_named_here(
            spoken_ask,
            crate::skill_named::function_of(&call.name, &call.args),
            true,
            request,
            heard,
            lease,
        )
    })
}

fn ask_with_context(
    directory: &Path,
    call: &ToolCall,
    deadline: Duration,
    context: Option<&lamp_msgs::RequestedAudioContext>,
    asker: Option<(u64, bool, Option<&crate::memory_scope::ScopeLease>)>,
) -> (ToolAnswer, bool) {
    let mut line = json!({"op":"call","name":call.name,"args":call.args});
    if let Some(context) = context {
        line["requested_audio_context"] = json!(context);
    }
    // With `LAMP_TASK_NO_YES` on (#8475): whether the owner named this
    // skill, for `lamp-skills`, which runs a model's call of a skill's
    // task only then and can't read the voice's record itself.
    let spoken_ask = spoken_ask_here(call);
    if let Some(spoken_ask) = spoken_ask {
        line[SPOKEN_ASK] = json!(spoken_ask);
    }
    if let Some(made) = just_made_for(call, spoken_ask, asker) {
        line[JUST_MADE] = json!(made);
    }
    let told = exchange(&directory.join(CALL_SOCKET), &line, deadline).and_then(|answer| {
        match answer.get("ok").and_then(Value::as_bool)? {
            true => Some(answer.get("result").cloned().unwrap_or_else(|| json!({}))),
            false => Some(json!({"error": answer.get("error").and_then(Value::as_str)?})),
        }
    });
    match told {
        // What the link would refuse to send is never offered to it: an
        // answer that is not sent leaves the service waiting on the call.
        Some(mut told) => {
            let requested_audio = take_requested_audio(&mut told, context);
            if sendable(&told) {
                (
                    ToolAnswer {
                        told,
                        requested_audio,
                        sleep: false,
                    },
                    true,
                )
            } else {
                (ToolAnswer::plain(unavailable()), false)
            }
        }
        None => (ToolAnswer::plain(unavailable()), false),
    }
}

fn take_requested_audio(
    told: &mut Value,
    context: Option<&lamp_msgs::RequestedAudioContext>,
) -> Option<lamp_msgs::RequestedAudioOffer> {
    let private = told.as_object_mut()?.remove("requested_audio")?;
    let expected = context?;
    let offer: lamp_msgs::RequestedAudioOffer = serde_json::from_value(private).ok()?;
    if offer.check().is_err() || &offer.context != expected {
        return None;
    }
    // An offer is not the coordinator's acceptance or an audible handoff.
    // Both voice routes receive the same truthful preparation boundary.
    let note = told["next"].as_str().unwrap_or_default();
    told["next"] = json!(format!(
        "{note} The recording has only been offered for preparation; playback has not started and may still be refused. Confirm only that you will try to play it. Do not say it is playing, has started, or is ready."
    ));
    Some(offer)
}

/// Only the new Schedule tools use this exchange. A lost or malformed reply
/// may follow a committed mutation; do not turn it into a claim of failure or
/// silently repeat the call under a new identity.
pub fn ask_schedule(directory: &Path, call: &ToolCall, deadline: Duration) -> (Value, bool) {
    ask_schedule_for(directory, call, deadline, None)
}

/// [`ask_schedule`] for a line's `caller` ([`schedule_whose::caller`]):
/// whose reminders it hears and changes, and whose one it sets is. With
/// none, the executive takes the call as nobody's.
pub fn ask_schedule_for(
    directory: &Path,
    call: &ToolCall,
    deadline: Duration,
    caller: Option<&Value>,
) -> (Value, bool) {
    if !is_schedule_tool(&call.name) {
        return (unavailable(), false);
    }
    // A ring the voice's ledger would refuse is never set, so no line says
    // it is (#5560's fallback).
    if let Some(told) = crate::reminders::cannot_ring(&call.name, |name| std::env::var_os(name)) {
        return (told, false);
    }
    let Some(until) = Instant::now().checked_add(deadline) else {
        return (unavailable(), false);
    };
    let mut line = json!({"op":"call","name":call.name,"args":call.args});
    if let Some(caller) = caller {
        line["caller"] = caller.clone();
    }
    match lamp_schedule::client::exchange(&directory.join(CALL_SOCKET), &line, until) {
        Ok(answer) => {
            let told = match answer.get("ok").and_then(Value::as_bool) {
                Some(true) => answer.get("result").cloned(),
                Some(false) => answer
                    .get("error")
                    .and_then(Value::as_str)
                    .map(|error| json!({"error":error})),
                None => None,
            };
            match told {
                Some(told) if sendable(&told) => (told, true),
                _ => (schedule_uncertain(), false),
            }
        }
        Err(error) if error.may_have_sent => (schedule_uncertain(), false),
        Err(_) => (unavailable(), false),
    }
}

fn schedule_uncertain() -> Value {
    json!({"error":"I could not confirm what happened to that reminder. It may have changed; please check the reminders before trying again."})
}

/// Whether the provider link will carry this to the model.
pub fn sendable(told: &Value) -> bool {
    told.to_string().len() + 16 <= lamp_gemini::MAX_TOOL_JSON_BYTES
}

/// One line of JSON to a local stream socket and one line back, inside
/// `deadline`, connecting included. `None` for a socket nobody answers on,
/// an answer that is late, cut off, too long or not JSON. Blocking: for a
/// thread of its own.
pub fn exchange(socket: &Path, line: &Value, deadline: Duration) -> Option<Value> {
    exchange_up_to(socket, line, deadline, MAX_ANSWER_BYTES)
}

/// [`exchange`] for a part whose answers can be longer than the executive's:
/// the tasks part's pages of tasks and an agent's answer (up to 16 KiB of it,
/// and 4 KiB of what it was asked). A page of eight tasks was 9,333 bytes on
/// lamp-4ace on 2026-10-15, and the 8 KiB bound made both the news and "how
/// is it going?" fail once the lamp had eight.
pub const MAX_TASKS_ANSWER_BYTES: u64 = 65_536;

pub fn exchange_up_to(socket: &Path, line: &Value, deadline: Duration, most: u64) -> Option<Value> {
    // A local socket connects at once or not at all: there is no wait to
    // bound here that the deadlines below do not bound.
    exchange_on(UnixStream::connect(socket).ok()?, line, deadline, most)
}

/// [`exchange`], told apart: `None` for a socket that can't be connected
/// to (none there, or nobody listening), `Some(None)` for one connected to
/// that gave no answer in time.
pub fn reached(socket: &Path, line: &Value, deadline: Duration) -> Option<Option<Value>> {
    let stream = UnixStream::connect(socket).ok()?;
    Some(exchange_on(stream, line, deadline, MAX_ANSWER_BYTES))
}

pub(crate) fn exchange_on(
    mut stream: UnixStream,
    line: &Value,
    deadline: Duration,
    most: u64,
) -> Option<Value> {
    let started = Instant::now();
    let left = || {
        deadline
            .checked_sub(started.elapsed())
            .filter(|left| !left.is_zero())
    };
    stream.set_write_timeout(Some(left()?)).ok()?;
    let mut out = serde_json::to_vec(line).ok()?;
    out.push(b'\n');
    stream.write_all(&out).ok()?;
    read_answer(&stream, most, left)
}

/// One line of JSON read back on `stream`, at most `most` bytes, inside
/// what `left` gives.
fn read_answer(
    stream: &UnixStream,
    most: u64,
    left: impl Fn() -> Option<Duration>,
) -> Option<Value> {
    let mut answer = Vec::new();
    let mut reader = BufReader::new(stream.try_clone().ok()?.take(most));
    loop {
        // The whole answer inside what is left, however it is cut up. On
        // macOS a socket whose peer has already answered and closed refuses a
        // timeout (EINVAL), though its answer waits to be read; its reads
        // can't block then, so it is read as it is (#1569). Linux takes it.
        if let Err(error) = stream.set_read_timeout(Some(left()?))
            && error.raw_os_error() != Some(rustix::io::Errno::INVAL.raw_os_error())
        {
            return None;
        }
        let read = reader.read_until(b'\n', &mut answer).ok()?;
        if answer.last() == Some(&b'\n') {
            break;
        }
        if read == 0 {
            return None;
        }
    }
    serde_json::from_slice(&answer).ok()
}

/// The functions of `tools` the service's link takes, in their order, and
/// each it would refuse, left out, by name and why: a description or
/// parameters it would not take (the length of the description given), a
/// name given twice, or past [`lamp_gemini::MAX_TOOLS`]. One refused
/// function used to leave a session with none at all (`thread::equipped`);
/// on lamp-4ace on 2026-10-16 one description 12 bytes too long would have
/// done that, and nothing said so (#799). Names and lengths only:
/// descriptions are the voice's own fixed words or the executive's.
pub fn admitted(tools: Vec<Tool>) -> (Vec<Tool>, Vec<String>) {
    admitted_within(
        tools,
        lamp_gemini::MAX_TOOLS,
        lamp_gemini::MOST_DESCRIPTION_BYTES,
    )
}

/// [`admitted`] with a description of at most `described` bytes, a route's
/// own bound and not Gemini Live's: the second route's
/// ([`crate::second_provider::MOST_DESCRIPTION_BYTES`], #8756), which the
/// product's chat requests are held to. No count past Live's: a route's
/// list is cut to its own count as it is made
/// (`second_provider::worker::chat_tools`).
pub fn admitted_described(tools: Vec<Tool>, described: usize) -> (Vec<Tool>, Vec<String>) {
    admitted_within(tools, usize::MAX, described)
}

/// [`admitted`], keeping at most `most`, each description within
/// `described` bytes.
fn admitted_within(tools: Vec<Tool>, most: usize, described: usize) -> (Vec<Tool>, Vec<String>) {
    let mut kept: Vec<Tool> = Vec::new();
    let mut left_out = Vec::new();
    for tool in tools {
        let name = said_name(&tool.name);
        if tool.validate_within(described).is_err() {
            left_out.push(format!("{name} ({})", fault(&tool, described)));
        } else if kept.iter().any(|earlier| earlier.name == tool.name) {
            left_out.push(format!("{name} (a name given twice)"));
        } else if kept.len() == most {
            left_out.push(format!("{name} (past {most})"));
        } else {
            kept.push(tool);
        }
    }
    (kept, left_out)
}

/// A function's name as the journal may show it: one line, at most 48
/// characters, whatever a file gave.
fn said_name(name: &str) -> String {
    name.chars().take(48).flat_map(char::escape_debug).collect()
}

/// What of `tool` the link would refuse, found by the link's own check
/// with each part in turn made plain, so that its rules are not written
/// twice.
fn fault(tool: &Tool, described: usize) -> String {
    let passes = |change: &dyn Fn(&mut Tool)| {
        let mut changed = tool.clone();
        change(&mut changed);
        changed.validate_within(described).is_ok()
    };
    if passes(&|tool| tool.description = "a".into()) {
        format!("{} bytes described", tool.description.len())
    } else if passes(&|tool| tool.name = "a".into()) {
        "a name the link does not take".into()
    } else if passes(&|tool| tool.parameters = None) {
        "parameters the link does not take".into()
    } else {
        "more than one part the link does not take".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unset, `LAMP_REFUSED_KEEP_KEEPS_EXCHANGE` is off; the product unit
    /// turns it on with the memory stack (#9390).
    #[test]
    fn refused_keep_keeps_exchange_unset_is_off() {
        assert!(
            std::env::var_os(REFUSED_KEEP_ENVIRONMENT).is_none(),
            "the test run sets LAMP_REFUSED_KEEP_KEEPS_EXCHANGE"
        );
        assert!(!refused_keep_keeps_exchange());
    }

    #[test]
    fn scoped_dispatch_rejects_wrong_request_and_revoked_scope_before_routing() {
        let owner = crate::memory_scope::RequestScope::new(
            crate::memory_scope::RequestKey {
                worker: lamp_turn_owner::BootId::new([6; 16]).unwrap(),
                session: 1,
                request: 1,
            },
            crate::memory_scope::ScopeSnapshot::room(),
        );
        let lease = owner.lease();
        let call = ToolCall {
            id: "scope".into(),
            name: crate::remember::RECALL.into(),
            args: json!({}),
        };
        let route = Route::Memory(PathBuf::from("/missing-memory.sock"), None, None, None);
        assert_eq!(
            run_call_scoped(&route, &call, 2, true, &lease),
            ("nobody", (unavailable(), false))
        );
        owner.revoke();
        assert_eq!(
            run_call_scoped(&route, &call, 1, true, &lease),
            ("nobody", (unavailable(), false))
        );
    }

    /// The reviewer on #1713: a face is kept or forgotten only on words
    /// heard at the lamp. An unheard request, a text from the app or one the
    /// lamp wrote, never reaches the eyes; a heard one does.
    #[test]
    fn a_face_is_kept_or_forgotten_only_on_words_heard_at_the_lamp() {
        let dir = std::env::temp_dir().join(format!("tools-faces-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("eyes.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        let route = Route::Faces(socket.clone(), Default::default(), None);
        for name in [crate::known_faces::REMEMBER, crate::known_faces::FORGET] {
            let call = ToolCall {
                id: String::new(),
                name: name.into(),
                args: json!({"name": "Sam"}),
            };
            let (whom, (told, answered)) = run_call(&route, &call, 1, false);
            assert_eq!(whom, "the eyes");
            assert_eq!(told["error"], FACES_IN_PERSON, "{name}");
            assert!(!answered);
            assert!(listener.accept().is_err(), "{name} reached the eyes");
        }
        // Heard, on a room's line: Sam's own face must have been seen saying
        // it (the first builder on #2602, El's P2 on #3018); then it goes to
        // the eyes (here nobody answers, which is told). Sam at the lamp with
        // no line seen, or another face seen saying it, is refused.
        let call = ToolCall {
            id: String::new(),
            name: crate::known_faces::FORGET.into(),
            args: json!({"name": "Sam"}),
        };
        let (_, (told, answered)) = run_call(&route, &call, 2, true);
        assert_eq!(told["error"], crate::known_faces::NOT_THEIRS);
        assert!(answered);
        let known = crate::known_faces::known_file_of(&socket);
        std::fs::write(&known, "Sam\n").unwrap();
        std::fs::write(crate::speaking_faces::known_face_of(&known), "f1\n").unwrap();
        let (_, (told, _)) = run_call(&route, &call, 2, true);
        assert_eq!(told["error"], crate::known_faces::NOT_THEIRS);
        // Request numbers of this test's own: the lines seen are the
        // process's.
        let request = 3_018_001;
        let seen = |request, speaker: &str| {
            crate::speaking_faces::saw_line(crate::speaking_faces::LineSeen {
                request,
                speakers: vec![speaker.to_owned()],
                known: crate::speaking_faces::known_with_face(&known),
                enrollment: None,
                by_voice: false,
            })
        };
        seen(request, "f2");
        let (_, (told, _)) = run_call(&route, &call, request, true);
        assert_eq!(told["error"], crate::known_faces::NOT_THEIRS);
        assert!(
            listener.accept().is_err(),
            "a forget not said by that face reached the eyes"
        );
        seen(request + 1, "f1");
        // Each call reads its own request's line, not the newest: the
        // first line is still another face's (El on #3038).
        let (_, (told, _)) = run_call(&route, &call, request, true);
        assert_eq!(told["error"], crate::known_faces::NOT_THEIRS);
        assert!(
            listener.accept().is_err(),
            "a call read a later request's line"
        );
        let asking = std::thread::spawn(move || run_call(&route, &call, request + 1, true));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let reached = loop {
            if let Ok((stream, _)) = listener.accept() {
                break Some(stream);
            }
            if std::time::Instant::now() > deadline {
                break None;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(reached.is_some(), "a heard forget never reached the eyes");
        drop(reached);
        let (_, (told, _)) = asking.join().unwrap();
        assert_ne!(told["error"], FACES_IN_PERSON);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A face the eyes saved tells the onboarding walk (#3740), through the
    /// mailbox `setup_step` writes, and so does one forgotten (#3640); a
    /// refused one tells it nothing.
    #[test]
    fn a_face_saved_tells_the_onboarding_walk() {
        let dir = std::env::temp_dir().join(format!("tools-face-saved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("eyes.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let answer = if line.contains("\"forget\"") {
                    if line.contains("Sam") {
                        "{\"forgot\":true}\n"
                    } else {
                        "{\"forgot\":false}\n"
                    }
                } else if line.contains("Sam") {
                    "{\"remembered\":\"Sam\"}\n"
                } else {
                    "{\"error\":\"busy\"}\n"
                };
                stream.write_all(answer.as_bytes()).unwrap();
            }
        });
        let file = dir.join("onboarding.json");
        let route = Route::Faces(socket.clone(), Default::default(), Some(file.clone()));
        let remember = |name: &str| ToolCall {
            id: String::new(),
            name: crate::known_faces::REMEMBER.into(),
            args: json!({"name": name}),
        };
        let mailbox =
            || std::fs::read_to_string(crate::onboarding::mailbox_of(&file)).unwrap_or_default();
        let (_, (told, _)) = run_call(&route, &remember("Alex"), 1, true);
        assert_ne!(told["ok"], true, "{told}");
        assert_eq!(mailbox(), "", "a refused save tells nothing");
        let (_, (told, _)) = run_call(&route, &remember("Sam"), 2, true);
        assert_eq!(told["ok"], true, "{told}");
        let lines: Vec<Value> = mailbox()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(
            lines,
            [
                json!({"step": "who_you_are", "outcome": "done", "by": "remember_my_face", "name": "Sam"})
            ]
        );
        // A face forgotten tells it too, from the person's own scope (a
        // forget is theirs only); one refused, or a name the eyes didn't
        // know, nothing.
        let forget = |route: &Route, name: &str, request: u64| {
            use crate::memory_scope::{RequestKey, RequestScope, ScopeSnapshot};
            let owner = RequestScope::new(
                RequestKey {
                    worker: lamp_turn_owner::BootId::new([7; 16]).unwrap(),
                    session: 1,
                    request,
                },
                ScopeSnapshot::of(name),
            );
            let call = ToolCall {
                id: String::new(),
                name: crate::known_faces::FORGET.into(),
                args: json!({"name": name}),
            };
            run_call_scoped(route, &call, request, true, &owner.lease())
                .1
                .0
        };
        let unscoped = ToolCall {
            id: String::new(),
            name: crate::known_faces::FORGET.into(),
            args: json!({"name": "Sam"}),
        };
        let (_, (told, _)) = run_call(&route, &unscoped, 3, true);
        assert_ne!(told["ok"], true, "{told}");
        let told = forget(&route, "Alex", 4);
        assert_ne!(told["ok"], true, "{told}");
        assert_eq!(mailbox().lines().count(), 1);
        let told = forget(&route, "Sam", 5);
        assert_eq!(told["ok"], true, "{told}");
        assert_eq!(
            mailbox()
                .lines()
                .nth(1)
                .map(serde_json::from_str::<Value>)
                .and_then(Result::ok),
            Some(json!({"face_forgotten": true}))
        );
        // With no onboarding file, a save writes nothing anywhere.
        let none = Route::Faces(socket.clone(), Default::default(), None);
        let _ = run_call(&none, &remember("Sam"), 6, true);
        let _ = forget(&none, "Sam", 7);
        assert_eq!(mailbox().lines().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A "forget everything" that forgot the face too tells the onboarding
    /// walk (Reviewer-two's P3 on #4243); its face kept, another part's
    /// answer, or no onboarding file tells it nothing.
    #[test]
    fn forget_everything_with_the_face_tells_the_onboarding_walk() {
        let dir = std::env::temp_dir().join(format!("tools-forget-all-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("onboarding.json");
        let settings = Settings {
            onboarding: Some(file.clone()),
            ..Settings::default()
        };
        let memory = Route::Memory(dir.join("memory.sock"), None, None, None);
        let mailbox =
            || std::fs::read_to_string(crate::onboarding::mailbox_of(&file)).unwrap_or_default();
        let kept = json!({"forgotten": true, "everything": false,
            "face": crate::remember::MEMORY_FACE_KEPT});
        face_gone_with_everything(&settings, &memory, &kept);
        face_gone_with_everything(&settings, &memory, &json!({"forgotten": true}));
        let gone = json!({"forgotten": true, "face": "forgotten too"});
        face_gone_with_everything(&settings, &Route::Clock, &gone);
        face_gone_with_everything(&Settings::default(), &memory, &gone);
        assert_eq!(mailbox(), "");
        face_gone_with_everything(&settings, &memory, &gone);
        assert_eq!(
            mailbox()
                .lines()
                .map(serde_json::from_str::<Value>)
                .collect::<Result<Vec<_>, _>>()
                .unwrap(),
            [json!({"face_forgotten": true})]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #1997 (Third's guard): a yes to being named reaches the eyes only
    /// from the named person's own admitted scope; the room's, another
    /// person's, one narrowed to the room (#2008) or none is refused with
    /// nothing sent. A no is sent from any scope. Neither is run unheard, nor
    /// with the switch off.
    #[test]
    fn a_yes_to_being_named_is_taken_only_from_the_named_persons_own_scope() {
        use crate::known_faces::{DONT_TELL, FaceSwitches, NOT_SURE_WHOSE_YES, TELL};
        use crate::memory_scope::{RequestKey, RequestScope, ScopeSnapshot};
        let dir = std::env::temp_dir().join(format!("tools-visits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("eyes.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let heard = sent.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let answer = if line.contains("visits_yes") {
                    "{\"visits\":\"yes\"}\n"
                } else {
                    "{\"visits\":\"no\"}\n"
                };
                heard.lock().unwrap().push(line.trim().to_owned());
                stream.write_all(answer.as_bytes()).unwrap();
            }
        });
        let on = FaceSwitches {
            checked: false,
            visits: true,
            remember_speaker: false,
            at_setup: false,
            record: false,
            rename_yes: false,
            name_learn_fix: false,
            face_no_ask: false,
            face_save_known_only: false,
            face_question: false,
        };
        let route = Route::Faces(socket.clone(), on, None);
        let call = |name: &str| ToolCall {
            id: String::new(),
            name: name.into(),
            args: json!({"name": "Sam"}),
        };
        let scoped = |route: &Route, name: &str, scope: ScopeSnapshot, narrowed: bool| -> Value {
            let owner = RequestScope::new(
                RequestKey {
                    worker: lamp_turn_owner::BootId::new([7; 16]).unwrap(),
                    session: 1,
                    request: 1,
                },
                scope,
            );
            let lease = owner.lease();
            if narrowed {
                lease.narrow_to_room();
            }
            run_call_scoped(route, &call(name), 1, true, &lease).1.0
        };
        let taken = std::mem::take::<Vec<String>>;
        // Sam's own scope: the yes reaches the eyes.
        let told = scoped(&route, TELL, ScopeSnapshot::of("Sam"), false);
        assert_eq!(told["ok"], true, "{told}");
        assert_eq!(
            taken(&mut sent.lock().unwrap()),
            [r#"{"visits_yes":"Sam"}"#]
        );
        // Anyone else's, or nobody's: refused, nothing sent.
        for (scope, narrowed) in [
            (ScopeSnapshot::room(), false),
            (ScopeSnapshot::of("Alex"), false),
            (ScopeSnapshot::of("Sam"), true),
        ] {
            let told = scoped(&route, TELL, scope.clone(), narrowed);
            assert_eq!(told["error"], NOT_SURE_WHOSE_YES, "{scope:?} {narrowed}");
        }
        assert_eq!(
            run_call(&route, &call(TELL), 1, true).1.0["error"],
            NOT_SURE_WHOSE_YES
        );
        assert!(sent.lock().unwrap().is_empty());
        // A no from the room's scope is sent.
        let told = scoped(&route, DONT_TELL, ScopeSnapshot::room(), false);
        assert_eq!(told["ok"], true, "{told}");
        assert_eq!(taken(&mut sent.lock().unwrap()), [r#"{"visits_no":"Sam"}"#]);
        // Unheard (a text, a line the lamp wrote), or with the switch off:
        // neither reaches the eyes.
        for name in [TELL, DONT_TELL] {
            let unheard = run_call(&route, &call(name), 1, false).1.0;
            assert_eq!(unheard["error"], FACES_IN_PERSON, "{name}");
            let off = Route::Faces(socket.clone(), FaceSwitches::default(), None);
            assert_eq!(
                scoped(&off, name, ScopeSnapshot::of("Sam"), false),
                unavailable()
            );
        }
        assert!(sent.lock().unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// #1997: the switch is the worker's `--who-visits`, after the names',
    /// and only then, with the memory (whose face cache gives a line its
    /// person), are the yes and the no offered and routed.
    #[test]
    fn the_yes_and_no_to_being_named_are_offered_only_with_the_switch() {
        let flags = |rest: &[&str]| {
            let mut flags = vec![
                crate::remember::FLAG,
                "/run/lampos-memory/memory.sock",
                crate::known_faces::FLAG,
                "/run/lampos-eyes/who.sock",
            ];
            flags.extend(rest);
            flags.into_iter().map(String::from).collect::<Vec<_>>()
        };
        let names = |settings: &Settings| {
            declared(settings)
                .into_iter()
                .map(|tool| tool.name)
                .collect::<Vec<_>>()
        };
        let visits = [crate::known_faces::TELL, crate::known_faces::DONT_TELL];
        let on = flags(&[
            crate::known_faces::NAMES_FLAG,
            crate::known_faces::VISITS_FLAG,
        ]);
        let (settings, rest) = take(&on).unwrap();
        assert!(settings.who_visits && settings.names_checked && rest.is_empty());
        for name in visits {
            assert!(names(&settings).iter().any(|told| told == name), "{name}");
            assert!(matches!(
                route(&settings, name),
                Route::Faces(_, switches, _) if switches.visits && switches.checked
            ));
        }
        // Without the memory, no line is a known person's: neither is offered,
        // and a call reaches the eyes as switched off.
        let forgetful = Settings {
            memory: None,
            ..settings.clone()
        };
        for name in visits {
            assert!(names(&forgetful).iter().all(|told| told != name), "{name}");
            assert!(matches!(
                route(&forgetful, name),
                Route::Faces(_, switches, _) if !switches.visits
            ));
        }
        let (settings, _) = take(&flags(&[])).unwrap();
        assert!(!settings.who_visits);
        for name in visits {
            assert!(names(&settings).iter().all(|told| told != name), "{name}");
        }
        assert_eq!(
            crate::known_faces::visits_arguments(Some("on")),
            [crate::known_faces::VISITS_FLAG]
        );
        assert!(crate::known_faces::visits_arguments(Some("yes")).is_empty());
        assert!(crate::known_faces::visits_arguments(None).is_empty());
    }

    /// #799: a function the link would refuse is left out and named; the
    /// rest are kept, and the link takes them.
    #[test]
    fn a_function_the_link_refuses_is_left_out_by_name_and_the_rest_are_kept() {
        let tool = |name: &str, bytes: usize| Tool {
            name: name.into(),
            description: "x".repeat(bytes),
            parameters: None,
            silent: false,
        };
        let link = || {
            lamp_gemini::SessionConfig::new(
                lamp_gemini::GOOGLE_ENDPOINT,
                lamp_gemini::Credential::api_key("test-only").unwrap(),
            )
            .unwrap()
        };
        let all = vec![
            tool("not_for_me", 9),
            tool("start_agent_task", 1_036),
            tool("confirm_agent_task", 1_024),
            tool("not_for_me", 9),
        ];
        assert!(
            link().tools(all.clone()).is_err(),
            "the whole list is refused"
        );
        let (kept, left_out) = admitted(all);
        let names: Vec<&str> = kept.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(names, ["not_for_me", "confirm_agent_task"]);
        assert_eq!(
            left_out,
            [
                "start_agent_task (1036 bytes described)",
                "not_for_me (a name given twice)"
            ]
        );
        assert!(link().tools(kept).is_ok());
        let many: Vec<Tool> = (0..=lamp_gemini::MAX_TOOLS)
            .map(|index| tool(&format!("f{index}"), 9))
            .collect();
        let (kept, left_out) = admitted(many);
        assert_eq!(
            (kept.len(), left_out),
            (32, vec!["f32 (past 32)".to_owned()])
        );
        assert_eq!(admitted(Vec::new()), (Vec::new(), Vec::new()));
        // What is at fault, by the link's own check; a name on one line.
        let mut odd = tool("light_on", 9);
        odd.parameters = Some(json!(["not", "an", "object"]));
        let mut both = tool("Bad\nName", 2_000);
        both.parameters = Some(json!([]));
        let (_, left_out) = admitted(vec![odd, tool("Bad\nName", 9), both]);
        assert_eq!(
            left_out,
            [
                "light_on (parameters the link does not take)",
                "Bad\\nName (a name the link does not take)",
                "Bad\\nName (more than one part the link does not take)"
            ]
        );
    }

    /// #799: with every switch of the voice's own on, none of its functions
    /// is one the link would refuse.
    #[test]
    fn with_every_switch_on_the_voices_own_functions_are_a_list_the_link_takes() {
        let settings = Settings {
            sleep_asked: false,
            seen_activity: false,
            seen_posture: false,
            seen_voice_offer: false,
            desk_time: true,
            shutdown_from_app: false,
            head: crate::without_a_tool::Head::None,
            services: None,
            decline: true,
            use_skill: false,
            requested_audio: true,
            exec: None,
            skills: None,
            memory: Some("/run/lampos-memory/memory.sock".into()),
            clock: true,
            places: true,
            tasks: Some(crate::agent_tasks::Place {
                directory: "/run/lampos-tasks".into(),
                target: crate::agent_tasks::DEFAULT_TARGET.into(),
                who: true,
                lead_in: true,
                asked: true,
                accounts: false,
                machine_names: false,
                needs: None,
                staff_note: false,
                named_only: false,
                correct: false,
                questions: false,
                now: false,
                one_yes: false,
                reply_named: false,
                harness_status: false,
                stop: false,
                sign_in: false,
                sign_in_app: false,
            }),
            make_skill: false,
            schedule_tools: true,
            schedule_speak: true,
            who: Some("/run/lampos-eyes/request.sock".into()),
            // The checked `remember_my_face`, with `replace` (#1057).
            names_checked: true,
            remember_speaker: true,
            who_visits: false,
            photo_faces: false,
            mark: Some("/var/lib/lampos-voice/session".into()),
            onboarding: Some("/var/lib/lampos-voice/onboarding.json".into()),
            reports_stop: true,
            devices: false,
            watch: false,
        };
        let tools = declared(&settings);
        let count = tools.len();
        let (kept, left_out) = admitted(tools);
        assert!(left_out.is_empty(), "{left_out:?}");
        assert_eq!(kept.len(), count);
    }
    use std::os::unix::net::UnixListener;

    /// #1604, the reviewer's P3: an answer whose sender has already closed
    /// is read. macOS refuses that socket a read timeout (EINVAL), though the
    /// answer is there (#1569). Half a line, then gone, is still nothing.
    #[test]
    fn an_answer_whose_sender_already_closed_is_read() {
        let deadline = Instant::now() + Duration::from_secs(1);
        let left = || {
            deadline
                .checked_duration_since(Instant::now())
                .filter(|left| !left.is_zero())
        };
        let (stream, mut sender) = UnixStream::pair().unwrap();
        sender.write_all(b"{\"ok\":true}\n").unwrap();
        drop(sender);
        assert_eq!(read_answer(&stream, 64, left), Some(json!({"ok": true})));
        let (stream, mut sender) = UnixStream::pair().unwrap();
        sender.write_all(b"{\"ok\"").unwrap();
        drop(sender);
        assert_eq!(read_answer(&stream, 64, left), None);
    }

    fn directory(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "lamp-tools-{name}-{}-{:x}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn schedule_directory(name: &str) -> PathBuf {
        // A count of its own beside the time: the two `scoped_audio` tests
        // both ask for "audio-scope", and on a Mac, whose wall clock reads
        // in whole microseconds, two that started together got one name and
        // the second `create_dir` failed `AlreadyExists` (#1569).
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let base = if Path::new("/private/tmp").is_dir() {
            PathBuf::from("/private/tmp")
        } else {
            std::env::temp_dir()
        };
        let path = base.join(format!(
            "lvs-{name}-{}-{}-{:x}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        path
    }

    #[test]
    fn schedule_flags_are_exact_independent_opt_ins_and_leave_old_arguments_unchanged() {
        let old = arguments(
            Some("on"),
            Some("/run/actions"),
            None,
            None,
            Some("on"),
            None,
        );
        for value in [
            None,
            Some("off"),
            Some("ON"),
            Some("true"),
            Some(" on"),
            Some(""),
        ] {
            let mut flags = old.clone();
            flags.extend(schedule_arguments(value, value));
            assert_eq!(flags, old);
            let (settings, rest) = take(&flags).unwrap();
            assert!(rest.is_empty());
            assert!(!settings.schedule_tools && !settings.schedule_speak);
        }
        for (tools, speak) in [(true, false), (false, true), (true, true)] {
            let mut flags = old.clone();
            flags.extend(schedule_arguments(
                tools.then_some("on"),
                speak.then_some("on"),
            ));
            flags.push("remainder".into());
            let (settings, rest) = take(&flags).unwrap();
            assert_eq!(
                (settings.schedule_tools, settings.schedule_speak),
                (tools, speak)
            );
            assert_eq!(rest, ["remainder"]);
            assert!(settings.decline && settings.clock);
            assert_eq!(settings.exec, Some("/run/actions".into()));
        }
    }

    /// The reviewer's P1 on #1038: `LAMP_SCHEDULE_SPEAK=skill` is Schedule
    /// speech on for the parent (`reminders::speaks`), so the provider
    /// worker gets its flag too. The flag came only for `on`, and under
    /// `skill` the worker refused every reminder, so none was said. Exactly
    /// `on` and `skill`, as the parent reads them.
    #[test]
    fn schedule_speech_by_skill_gives_the_worker_its_flag() {
        let old = arguments(
            Some("on"),
            Some("/run/actions"),
            None,
            None,
            Some("on"),
            None,
        );
        for (speak, on) in [
            (Some("on"), true),
            (Some("skill"), true),
            (Some("SKILL"), false),
            (Some("skills"), false),
            (Some(" skill"), false),
            (None, false),
        ] {
            let mut flags = old.clone();
            flags.extend(schedule_arguments(None, speak));
            let (settings, rest) = take(&flags).unwrap();
            assert!(rest.is_empty());
            assert_eq!(settings.schedule_speak, on, "{speak:?}");
            assert_eq!(crate::reminders::speaks(speak), on, "{speak:?}");
        }
    }

    /// lamp-52e6 on 30 Oct (8811, #3769): `LAMP_FACE_EXPRESSIONS_ASK`
    /// unset, the model was still told of face_expressions by `setup_step`
    /// and, after the hello, asked "Do you mind if I notice whether you're
    /// smiling or frowning". The worker's functions name no step at all
    /// (#5499): the walk's order is the runner's, not the model's.
    #[test]
    fn the_worker_tells_the_model_of_no_step() {
        let flags: Vec<String> = vec![
            crate::onboarding::FLAG.into(),
            "/var/lib/onboarding.json".into(),
        ];
        let (settings, rest) = take(&flags).unwrap();
        assert!(rest.is_empty(), "{rest:?}");
        let told = serde_json::to_string(
            &declared(&settings)
                .into_iter()
                .map(|tool| json!([tool.name, tool.description, tool.parameters]))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        assert!(told.contains(crate::onboarding::STEP), "{told}");
        for word in lamp_msgs::ONBOARDING_STEPS
            .into_iter()
            .chain(["face", "smil", "frown", "express"])
        {
            assert!(!told.contains(word), "{word}: {told}");
        }
    }

    #[test]
    fn without_the_onboarding_switch_nothing_changes() {
        let old: Vec<String> = arguments(Some("on"), None, None, None, Some("on"), None);
        let (off, rest) = take(&old).unwrap();
        assert!(rest.is_empty());
        assert_eq!(off.onboarding, None);
        let names = |settings: &Settings| {
            declared(settings)
                .into_iter()
                .map(|tool| tool.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&off), [NOT_FOR_ME, THE_TIME]);
        for name in [crate::onboarding::STEP, crate::onboarding::REDO] {
            assert_eq!(route(&off, name), Route::Nobody);
        }
        let mut flags = old.clone();
        flags.extend([
            crate::onboarding::FLAG.into(),
            "/var/lib/lampos-voice/onboarding.json".into(),
        ]);
        let (on, rest) = take(&flags).unwrap();
        assert!(rest.is_empty());
        let file = PathBuf::from("/var/lib/lampos-voice/onboarding.json");
        assert_eq!(on.onboarding, Some(file.clone()));
        assert_eq!(
            names(&on),
            [
                NOT_FOR_ME,
                THE_TIME,
                crate::onboarding::STEP,
                crate::onboarding::REDO
            ]
        );
        assert_eq!(route(&on, crate::onboarding::STEP), Route::Onboarding(file));
        flags.pop();
        flags.push("onboarding.json".into());
        assert!(take(&flags).is_err());
    }

    /// The light's and the volume's functions, whose calls a later turn's
    /// history keeps with their arguments (#5045(a)), are the executive's
    /// own (`lamp_actions::is_short`), and the bare ones its catalog's
    /// functions of them that take none.
    #[test]
    fn the_light_and_volume_functions_are_the_executives() {
        let catalog = lamp_actions::catalog(true, true);
        let names = catalog
            .iter()
            .map(|function| function.name)
            .chain(APP_CALLS)
            .chain(["remember", "set_reminder", "lights_out", "volumes", "light"]);
        for name in names {
            assert_eq!(
                is_light_or_volume(name),
                lamp_actions::is_short(name),
                "{name}"
            );
        }
        let bare: Vec<&str> = catalog
            .iter()
            .filter(|function| lamp_actions::is_short(function.name))
            .filter(|function| function.parameters.is_none())
            .map(|function| function.name)
            .collect();
        assert_eq!(bare, LIGHT_OR_VOLUME_BARE);
        assert!(
            catalog
                .iter()
                .any(|function| function.name == "light_colour" && function.parameters.is_some())
        );
    }

    /// The Schedule's functions, whose calls a later turn's history keeps
    /// with their arguments (lamp-52e6 at 9928, 4 Nov), are the executive's
    /// own, in its order (`lamp_actions::schedule::NAMES`).
    #[test]
    fn the_schedule_functions_are_the_executives() {
        assert_eq!(SCHEDULE_NAMES, lamp_actions::schedule::NAMES);
    }

    #[test]
    fn tasks_then_schedule_flags_keep_both_owners_and_their_declarations() {
        let dir = schedule_directory("tasks-schedule");
        let mut entries = vec![json!({"name":"light_on","description":"Old tool"})];
        entries.extend(
            [
                crate::agent_tasks::START,
                crate::agent_tasks::CONFIRM,
                crate::agent_tasks::CHECK,
            ]
            .into_iter()
            .chain(SCHEDULE_NAMES)
            .map(|name| json!({"name":name,"description":"Executive catalog entry"})),
        );
        std::fs::write(dir.join(CATALOG_FILE), json!({"tools":entries}).to_string()).unwrap();
        let mut flags = arguments(
            Some("on"),
            Some(dir.to_str().unwrap()),
            None,
            Some("/run/lampos-memory/memory.sock"),
            Some("on"),
            None,
        );
        flags.extend([
            crate::agent_tasks::FLAG.into(),
            "/run/lampos-tasks".into(),
            crate::agent_tasks::TARGET_FLAG.into(),
            "workstation".into(),
        ]);
        flags.extend(schedule_arguments(Some("on"), Some("on")));
        flags.extend([
            crate::known_faces::FLAG.into(),
            "/run/lampos-eyes/who.sock".into(),
        ]);
        flags.extend(["--session".into(), "7".into()]);
        let (settings, rest) = take(&flags).unwrap();
        let place = crate::agent_tasks::Place {
            directory: "/run/lampos-tasks".into(),
            target: "workstation".into(),
            who: false,
            lead_in: false,
            asked: false,
            accounts: false,
            machine_names: false,
            needs: None,
            staff_note: false,
            named_only: false,
            correct: false,
            questions: false,
            now: false,
            one_yes: false,
            reply_named: false,
            harness_status: false,
            stop: false,
            sign_in: false,
            sign_in_app: false,
        };
        assert_eq!(
            settings,
            Settings {
                sleep_asked: false,
                seen_activity: false,
                seen_posture: false,
                seen_voice_offer: false,
                desk_time: false,
                shutdown_from_app: false,
                head: crate::without_a_tool::Head::None,
                services: None,
                decline: true,
                use_skill: false,
                requested_audio: false,
                exec: Some(dir.clone()),
                skills: None,
                memory: Some("/run/lampos-memory/memory.sock".into()),
                clock: true,
                places: false,
                tasks: Some(place.clone()),
                make_skill: false,
                schedule_tools: true,
                schedule_speak: true,
                who: Some("/run/lampos-eyes/who.sock".into()),
                names_checked: false,
                remember_speaker: false,
                who_visits: false,
                photo_faces: false,
                mark: None,
                onboarding: None,
                reports_stop: false,
                devices: false,
                watch: false,
            }
        );
        assert_eq!(rest, ["--session", "7"]);
        let declared_names = |settings: &Settings| {
            declared(settings)
                .into_iter()
                .map(|tool| tool.name)
                .collect::<Vec<_>>()
        };
        let mut expected = vec![
            NOT_FOR_ME,
            THE_TIME,
            "remember",
            "recall",
            "forget",
            crate::agent_tasks::START,
            crate::agent_tasks::CONFIRM,
            crate::agent_tasks::CHECK,
            crate::known_faces::REMEMBER,
            crate::known_faces::FORGET,
            "light_on",
        ];
        expected.extend(SCHEDULE_NAMES);
        assert_eq!(declared_names(&settings), expected);
        for tool in crate::agent_tasks::tools(&place) {
            let declared = declared(&settings)
                .into_iter()
                .find(|entry| entry.name == tool.name)
                .unwrap();
            assert_eq!(declared.description, tool.description);
            assert_eq!(declared.parameters, tool.parameters);
            assert_eq!(route(&settings, &tool.name), Route::Tasks(place.clone()));
        }
        for name in SCHEDULE_NAMES {
            assert_eq!(route(&settings, name), Route::Schedule(dir.clone()));
        }
        assert_eq!(route(&settings, "light_on"), Route::Executive(dir.clone()));
        // The app's two volume calls are never the model's: run by nobody,
        // with the executive there (the reviewer on #1418). They are the
        // executive's own list, both ways (the reviewer on #1458).
        assert_eq!(lamp_actions::APP_CALLS.as_slice(), APP_CALLS.as_slice());
        for name in APP_CALLS {
            assert!(lamp_actions::is_app_call(name), "{name}");
        }
        for offered in lamp_actions::catalog(true, true) {
            assert!(!lamp_actions::is_app_call(offered.name), "{}", offered.name);
        }
        for name in APP_CALLS {
            assert_eq!(route(&settings, name), Route::Nobody, "{name}");
            assert!(declared(&settings).iter().all(|tool| tool.name != name));
        }
        assert_eq!(route(&settings, "volume_up"), Route::Executive(dir.clone()));
        let eyes = PathBuf::from("/run/lampos-eyes/who.sock");
        for name in [crate::known_faces::REMEMBER, crate::known_faces::FORGET] {
            assert_eq!(
                route(&settings, name),
                Route::Faces(eyes.clone(), Default::default(), None)
            );
            let blind = Settings {
                who: None,
                ..settings.clone()
            };
            assert_eq!(route(&blind, name), Route::Nobody);
            assert!(declared(&blind).iter().all(|tool| tool.name != name));
        }
        let schedule_off = Settings {
            schedule_tools: false,
            ..settings.clone()
        };
        assert_eq!(declared_names(&schedule_off), expected[..11]);
        for name in SCHEDULE_NAMES {
            assert_eq!(route(&schedule_off, name), Route::Nobody);
        }
        assert_eq!(
            route(&schedule_off, crate::agent_tasks::START),
            Route::Tasks(place)
        );
        let tasks_off = Settings {
            tasks: None,
            ..settings
        };
        assert!(
            declared_names(&tasks_off)
                .iter()
                .all(|name| !crate::agent_tasks::is_tool(name))
        );
        for name in [
            crate::agent_tasks::START,
            crate::agent_tasks::CONFIRM,
            crate::agent_tasks::CHECK,
        ] {
            assert_eq!(route(&tasks_off, name), Route::Nobody);
        }
        for name in SCHEDULE_NAMES {
            assert_eq!(route(&tasks_off, name), Route::Schedule(dir.clone()));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_stale_or_malicious_schedule_catalog_cannot_declare_or_route_when_off() {
        let dir = schedule_directory("schedule-catalog");
        let mut entries = vec![json!({"name":"light_on","description":"Old tool"})];
        entries.extend(
            SCHEDULE_NAMES
                .iter()
                .map(|name| json!({"name":name,"description":"Stale tool"})),
        );
        std::fs::write(dir.join(CATALOG_FILE), json!({"tools":entries}).to_string()).unwrap();
        let off = Settings {
            exec: Some(dir.clone()),
            ..Settings::default()
        };
        assert_eq!(
            declared(&off)
                .iter()
                .map(|tool| tool.name.as_str())
                .collect::<Vec<_>>(),
            ["light_on"]
        );
        for name in SCHEDULE_NAMES {
            assert_eq!(route(&off, name), Route::Nobody);
            assert_eq!(
                route(
                    &Settings {
                        schedule_speak: true,
                        ..off.clone()
                    },
                    name
                ),
                Route::Nobody
            );
        }
        assert_eq!(route(&off, "light_on"), Route::Executive(dir.clone()));
        let on = Settings {
            schedule_tools: true,
            ..off
        };
        assert_eq!(declared(&on).len(), 7);
        for name in SCHEDULE_NAMES {
            assert_eq!(route(&on, name), Route::Schedule(dir.clone()));
            assert_eq!(
                route(
                    &Settings {
                        exec: None,
                        ..on.clone()
                    },
                    name
                ),
                Route::Nobody
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn schedule_exchange_keeps_the_call_envelope_and_committed_result() {
        let dir = schedule_directory("schedule-answer");
        let served = executive(
            &dir,
            b"{\"ok\":true,\"result\":{\"id\":7,\"state\":\"scheduled\"}}\n",
            Duration::ZERO,
        );
        let request = ToolCall {
            id: "provider-call-1".into(),
            name: "set_timer".into(),
            args: json!({"text":"Tea","seconds":60}),
        };
        assert_eq!(
            ask_schedule(&dir, &request, ASK_DEADLINE),
            (json!({"id":7,"state":"scheduled"}), true)
        );
        assert_eq!(
            served.join().unwrap(),
            json!({"op":"call","name":"set_timer","args":{"text":"Tea","seconds":60}})
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// #7473, the owner's call: a shared stop offering kinds goes to the
    /// skills with the scope the person's own words set, over the model's
    /// `kind`; a line nobody spoke goes as the model made it.
    #[test]
    fn a_shared_stop_goes_with_the_scope_the_words_set() {
        let tools = json!({"tools":[{
            "name":"wellbeing_nudges",
            "description":"When someone asks you to stop a wellbeing nudge.",
            "parameters":{"type":"object","properties":{
                "all":{"type":"boolean"},
                "how":{"type":"string","enum":["snooze","off","on"]},
                "kind":{"type":"string","enum":["eyes","water"]}}}}]});
        let call = ToolCall {
            id: "provider-call-1".into(),
            name: "wellbeing_nudges".into(),
            args: json!({"how":"off","kind":"eyes"}),
        };
        for (heard, sent) in [
            (true, json!({"how":"off","kind":["water","eyes"]})),
            (false, json!({"how":"off","kind":"eyes"})),
        ] {
            let dir = schedule_directory("stop-scope");
            std::fs::write(dir.join(CATALOG_FILE), tools.to_string()).unwrap();
            let served = executive(&dir, b"{\"ok\":true,\"result\":{}}\n", Duration::ZERO);
            crate::stop_scope::set_heard_here(Some(Some("Stop the water and eye nudges.")));
            let (_, (_, answered)) =
                run_call_with_scope(&Route::Executive(dir.clone()), &call, 9, heard, None);
            crate::stop_scope::set_heard_here(None);
            assert!(answered);
            assert_eq!(served.join().unwrap()["args"], sent, "heard {heard}");
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    /// #8404, replayed from lamp-06c1's journal (23 Nov 17:30): the model
    /// sent `use_skill` with `seen_remarks` off for "stop noticing what I'm
    /// doing" and "stop looking at my desk". Translated, each is the desk
    /// noticing's stop, routed to the seen activity yes; "stop the remarks"
    /// and "don't comment on what I do" stay the remarks' off. With seen
    /// activity off, or a line not heard, the call is the model's.
    #[test]
    fn a_remarks_off_for_stop_looking_is_the_desk_noticings_stop() {
        let remarks = Tool {
            name: crate::seen_yes::REMARKS.into(),
            description: "Stop the lamp's remarks on what it sees them do.".into(),
            parameters: Some(json!({"type":"object","properties":{
                "all":{"type":"boolean"},
                "how":{"type":"string","enum":["snooze","off","on"]}}})),
            silent: false,
        };
        let sent = ToolCall {
            id: "live-8404".into(),
            name: crate::use_skill::NAME.into(),
            args: json!({"skill": crate::seen_yes::REMARKS, "how": "off"}),
        };
        let skill = crate::use_skill::translate(&sent, std::slice::from_ref(&remarks)).unwrap();
        assert_eq!(skill.name, crate::seen_yes::REMARKS);
        let (on, _) = take(&crate::seen_yes::arguments(Some("on"), Some("on"), None)).unwrap();
        let off = Settings::default();
        for (heard, desk) in [
            ("Stop noticing what I'm doing.", true),
            ("Stop looking at my desk.", true),
            ("Stop the remarks.", false),
            ("Don't comment on what I do.", false),
        ] {
            crate::stop_scope::set_heard_here(Some(Some(heard)));
            let stop = desk_stop_as_heard(&on, &skill, 8_404, true);
            let unheard = desk_stop_as_heard(&on, &skill, 8_404, false);
            let switched_off = desk_stop_as_heard(&off, &skill, 8_404, true);
            crate::stop_scope::set_heard_here(None);
            assert_eq!(
                stop.as_ref().map(|stop| stop.name.as_str()),
                desk.then_some(crate::seen_yes::STOP),
                "{heard}"
            );
            if let Some(stop) = stop {
                assert_eq!(
                    route(&on, &stop.name),
                    Route::SeenActivity(on.seen_posture, on.seen_voice_offer)
                );
            }
            assert_eq!(unheard, None, "{heard}");
            assert_eq!(switched_off, None, "{heard}");
        }
    }

    /// #8008: `change_skill` through its route is run as `make_skill`'s
    /// call with `change`, its answer the same.
    #[test]
    fn a_change_skill_call_runs_as_make_skills_change() {
        let route = Route::MakeLocal(None);
        let asked = ToolCall {
            id: "1".into(),
            name: crate::made_change::FUNCTION.into(),
            args: json!({"name": "rain check", "request": "at seven thirty"}),
        };
        let made = ToolCall {
            id: "1".into(),
            name: crate::made_skill::MAKE.into(),
            args: json!({crate::made_change::CHANGE: "rain check", "request": "at seven thirty"}),
        };
        let (whom, (changed, answered)) = run_call_with_scope(&route, &asked, 1, true, None);
        let (_, (as_made, _)) = run_call_with_scope(&route, &made, 2, true, None);
        assert_eq!(whom, "the lamp's own model");
        assert!(answered);
        assert_eq!(changed, as_made);
    }

    /// #7335's row: with `LAMP_SKILL_STATE_TOLD`, `make_skill`'s list of
    /// the skills made, run through its route, carries the skills' records
    /// too (here none can be read at the product's place, so the lamp says
    /// it can't check them); off, it is the list alone.
    #[test]
    fn a_made_skills_list_carries_the_skills_only_with_the_switch() {
        let call = ToolCall {
            id: "1".into(),
            name: crate::made_skill::MAKE.into(),
            args: json!({crate::made_list::LIST: true}),
        };
        let route = Route::MakeLocal(None);
        crate::skill_about::set_on_here(Some(false));
        let (_, (off, _)) = run_call_with_scope(&route, &call, 1, true, None);
        crate::skill_about::set_on_here(Some(true));
        let (whom, (on, answered)) = run_call_with_scope(&route, &call, 2, true, None);
        crate::skill_about::set_on_here(None);
        assert_eq!(whom, "the lamp's own model");
        assert!(answered);
        assert!(off.get(crate::skill_about::SKILLS_NOTE).is_none(), "{off}");
        assert!(on[crate::skill_about::SKILLS_NOTE].is_string(), "{on}");
        let mut without = on.clone();
        for key in [
            crate::skill_about::SKILLS_NOTE,
            crate::skill_about::SKILLS_ON_THE_LAMP,
            "made_here_not_named",
        ] {
            without.as_object_mut().unwrap().remove(key);
        }
        assert_eq!(without, off);
    }

    /// #7335's row: with `LAMP_SKILL_STATE_TOLD`, `list_reminders`' answer
    /// through the schedule carries the skills' records too, the schedule's
    /// own words kept; off, it is the schedule's answer, byte for byte.
    #[test]
    fn a_reminders_answer_carries_the_skills_only_with_the_switch() {
        let call = ToolCall {
            id: "1".into(),
            name: "list_reminders".into(),
            args: json!({}),
        };
        for on in [false, true] {
            let dir = schedule_directory(if on { "reminders-on" } else { "reminders-off" });
            let served = executive(
                &dir,
                b"{\"ok\":true,\"result\":{\"reminders\":[]}}\n",
                Duration::ZERO,
            );
            crate::skill_about::set_on_here(Some(on));
            let (whom, (told, answered)) =
                run_call_with_scope(&Route::Schedule(dir.clone()), &call, 1, true, None);
            crate::skill_about::set_on_here(None);
            assert_eq!(whom, "the schedule through the executive");
            assert!(answered);
            assert_eq!(served.join().unwrap()["name"], "list_reminders");
            assert_eq!(told["reminders"], json!([]), "{told}");
            if on {
                assert!(told[crate::skill_about::SKILLS_NOTE].is_string(), "{told}");
            } else {
                assert_eq!(told.to_string(), json!({"reminders": []}).to_string());
            }
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    /// #8182 (gate 1126): with `LAMP_TIMER_ASKS_HOW_LONG`, a timer or
    /// reminder whose heard line gave no length or time is never set from a
    /// length the model chose: the model is told to ask, briefly, and the
    /// schedule is never asked; the second route's at-once line never says
    /// it is set. A line that gives one sets what the call says. Off, a
    /// call goes as before.
    #[test]
    fn a_timer_whose_length_was_not_heard_asks_and_sets_nothing() {
        let set = |name: &str, args: Value| ToolCall {
            id: "1".into(),
            name: name.into(),
            args,
        };
        crate::reminders::set_asks_here(Some(true));
        for (heard, call, ask) in [
            (
                "Set a timer for please.",
                set("set_timer", json!({"text":"Timer","seconds":600})),
                "For how long?",
            ),
            (
                "Remind me tomorrow to call the bank.",
                set(
                    "set_reminder",
                    json!({"text":"Call the bank","time":"09:00"}),
                ),
                "What time?",
            ),
        ] {
            // No executive listens: a call that reached it would be told
            // the executive is unavailable, never this refusal.
            let dir = schedule_directory("how-long-refused");
            crate::stop_scope::set_heard_here(Some(Some(heard)));
            let (_, (told, answered)) =
                run_call_with_scope(&Route::Schedule(dir.clone()), &call, 1, true, None);
            crate::stop_scope::set_heard_here(None);
            let error = told["error"].as_str().unwrap_or_default();
            assert!(error.contains(ask), "{heard}: {told}");
            assert!(error.starts_with("Nothing was set"), "{told}");
            assert!(!answered);
            assert_eq!(
                crate::second_provider::timer_line(
                    &[crate::second_provider::net::ToolCall {
                        id: call.id.clone(),
                        name: call.name.clone(),
                        args: call.args.clone(),
                        extra: None,
                    }],
                    &[told],
                    false
                ),
                None
            );
            std::fs::remove_dir_all(dir).unwrap();
        }
        for (on, heard, seconds) in [
            (true, "Set a timer for one minute.", 60),
            (true, "Set a timer for ten minutes.", 600),
            (true, "Set a timer for 5 minutes.", 300),
            (true, "Remind me in an hour to stretch.", 3_600),
            (false, "Set a timer for please.", 600),
        ] {
            let dir = schedule_directory("how-long-set");
            let served = executive(
                &dir,
                b"{\"ok\":true,\"result\":{\"status\":\"committed\",\"clock\":\"04:00\"}}\n",
                Duration::ZERO,
            );
            crate::reminders::set_asks_here(Some(on));
            crate::stop_scope::set_heard_here(Some(Some(heard)));
            let call = set("set_timer", json!({"text":"Timer","seconds":seconds}));
            let (_, (told, answered)) =
                run_call_with_scope(&Route::Schedule(dir.clone()), &call, 1, true, None);
            crate::stop_scope::set_heard_here(None);
            assert!(answered, "{heard}: {told}");
            assert_eq!(told["status"], "committed");
            let asked = served.join().unwrap();
            assert_eq!(asked["name"], "set_timer");
            assert_eq!(asked["args"]["seconds"], seconds, "{heard}");
            std::fs::remove_dir_all(dir).unwrap();
        }
        crate::reminders::set_asks_here(None);
    }

    /// Sixth's HOLD on #8274: a reply to the lamp's own question ("What
    /// should I remind you about?" → "Take my pills.") is set from the line
    /// it answers, which gave the time; a reply whose asked line gave none
    /// is still refused, and so is a fresh ask with no length.
    #[test]
    fn a_reply_to_the_lamps_question_is_set_from_the_line_that_gave_the_time() {
        let set = |name: &str, args: Value| ToolCall {
            id: "1".into(),
            name: name.into(),
            args,
        };
        crate::reminders::set_asks_here(Some(true));
        let reminder = set(
            "set_reminder",
            json!({"text":"Take my pills","time":"19:00"}),
        );
        let timer = set("set_timer", json!({"text":"Pasta","seconds":600}));
        let label = "What should I remind you about?";
        let anything_else = "It rings at 4:09. Anything else?";
        let sum = "Ten. Anything else?";
        // The label questions below are the ones the catalog fixes with the
        // switch on (the Reviewer-lead's P2 on #8274), so the lamp asks them
        // in these words.
        let on = lamp_actions::schedule::asking_how_long(
            lamp_actions::schedule::catalog_with(false),
            true,
        );
        let said = |name: &str| on.iter().find(|f| f.name == name).unwrap().description;
        assert!(
            said("set_reminder").contains(label),
            "{}",
            said("set_reminder")
        );
        assert!(
            said("set_timer").contains("What's the timer for?"),
            "{}",
            said("set_timer")
        );
        for (heard, asked, call, sets) in [
            (
                "Take my pills.",
                Some(("Remind me at seven.", label)),
                &reminder,
                true,
            ),
            // A reply that names the schedule itself still lends, when the
            // lamp's question asked about the asked one (the Reviewer-lead's
            // P2 on #8274): "remind", and "lamp" too.
            (
                "Remind me to take my pills.",
                Some(("Remind me at seven.", label)),
                &reminder,
                true,
            ),
            (
                "Charge the lamp.",
                Some(("Remind me at seven.", label)),
                &reminder,
                true,
            ),
            (
                "Pasta.",
                Some(("Set a timer for ten minutes.", "What's the timer for?")),
                &timer,
                true,
            ),
            (
                "Ten minutes.",
                Some(("Set a timer.", "For how long?")),
                &timer,
                true,
            ),
            // A fresh ask carries its own length (Fifth's HOLD on #8274):
            // "It rings at 4:09. Anything else?" lends the old one nothing,
            // and only its last sentence is the question.
            (
                "Set another timer.",
                Some(("Set a timer for ten minutes.", anything_else)),
                &timer,
                false,
            ),
            (
                "Set another timer.",
                Some((
                    "Set a timer for ten minutes.",
                    "Your timer rings at 4:09. Anything else?",
                )),
                &timer,
                false,
            ),
            // A reply that is itself a fresh ask, naming a timer, reminder,
            // alarm or countdown, carries its own length even when the
            // question named the timer (Sixth's P3 on #8321).
            (
                "Set another timer.",
                Some(("Set a timer for ten minutes.", "Want another timer?")),
                &timer,
                false,
            ),
            (
                "Pasta.",
                Some(("Set a timer for ten minutes.", anything_else)),
                &timer,
                false,
            ),
            (
                "Set a timer for.",
                Some(("What's five plus five?", sum)),
                &timer,
                false,
            ),
            // An unrelated question's number lends nothing either.
            (
                "Pasta.",
                Some(("What's five plus five?", sum)),
                &timer,
                false,
            ),
            (
                "Take my pills.",
                Some(("Remind me tomorrow.", "What about?")),
                &reminder,
                false,
            ),
            ("Set a timer for please.", None, &timer, false),
        ] {
            let dir = schedule_directory("how-long-asked");
            let served = sets.then(|| {
                executive(
                    &dir,
                    b"{\"ok\":true,\"result\":{\"status\":\"committed\",\"clock\":\"19:00\"}}\n",
                    Duration::ZERO,
                )
            });
            crate::stop_scope::set_heard_here(Some(Some(heard)));
            crate::reminders::set_asked_here(Some(asked));
            let (_, (told, answered)) =
                run_call_with_scope(&Route::Schedule(dir.clone()), call, 1, true, None);
            crate::stop_scope::set_heard_here(None);
            crate::reminders::set_asked_here(None);
            if let Some(served) = served {
                assert!(answered, "{heard} after {asked:?}: {told}");
                assert_eq!(told["status"], "committed");
                assert_eq!(served.join().unwrap()["name"], call.name.as_str());
            } else {
                let error = told["error"].as_str().unwrap_or_default();
                assert!(error.starts_with("Nothing was set"), "{heard}: {told}");
                assert!(!answered);
            }
            std::fs::remove_dir_all(dir).unwrap();
        }
        crate::reminders::set_asks_here(None);
    }

    #[test]
    fn lost_or_unsendable_schedule_results_are_unknown_and_are_never_retried() {
        for (name, reply) in [
            ("lost", b"".as_slice()),
            ("malformed", b"{\"ok\":true}\n".as_slice()),
        ] {
            let dir = schedule_directory(name);
            let served = executive(&dir, reply, Duration::ZERO);
            let request = ToolCall {
                id: "1".into(),
                name: "cancel_reminder".into(),
                args: json!({"id":7}),
            };
            assert_eq!(
                ask_schedule(&dir, &request, ASK_DEADLINE),
                (schedule_uncertain(), false)
            );
            assert_eq!(served.join().unwrap()["name"], "cancel_reminder");
            std::fs::remove_dir_all(dir).unwrap();
        }
        let dir = schedule_directory("too-large");
        let listener = UnixListener::bind(dir.join(CALL_SOCKET)).unwrap();
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            let answer =
                json!({"ok":true,"result":{"text":"x".repeat(lamp_gemini::MAX_TOOL_JSON_BYTES)}});
            writeln!(stream, "{answer}").unwrap();
        });
        assert_eq!(
            ask_schedule(&dir, &call("list_reminders"), ASK_DEADLINE),
            (schedule_uncertain(), false)
        );
        served.join().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
    /// #8475, Heron's P1 on #8550: only the heard words' own call is the
    /// owner's named ask. A model's call is not, even of the very skill the
    /// voice's record names a minute ago, by its tool or through
    /// `use_skill`: its run goes unmarked, so lamp-services holds its send
    /// for a yes. Fails on the old `spoken_ask`, which also took any call
    /// of a skill the record named within five minutes.
    #[test]
    fn a_call_is_a_spoken_ask_only_when_it_is_the_heard_words_own() {
        let call = |id: &str, name: &str, args: Value| ToolCall {
            id: id.into(),
            name: name.into(),
            args,
        };
        assert!(spoken_ask(&call(
            crate::skill_named::CALL_ID,
            "photo_booth",
            json!({})
        )));
        let dir = schedule_directory("task-no-yes-spoken");
        let spoken = dir.join("spoken-asks.json");
        let now = 10 * crate::told_when_asked::WITHIN_MS;
        crate::told_when_asked::keep(&spoken, "photo-booth", now - 60_000).unwrap();
        assert!(crate::told_when_asked::asked_within(
            &spoken,
            "photo_booth",
            now
        ));
        assert!(!spoken_ask(&call("model-1", "photo_booth", json!({}))));
        assert!(!spoken_ask(&call(
            "model-2",
            crate::use_skill::NAME,
            json!({"skill": "photo_booth"})
        )));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// #8475: with `LAMP_TASK_NO_YES` on, every call line to the skills
    /// carries [`SPOKEN_ASK`], `true` for the heard words' own call; off,
    /// the line is as before, with no such key. Fails on the old
    /// `ask_with_context`, whose line was only `op`, `name` and `args`.
    #[test]
    fn a_skills_call_line_says_whether_it_was_named_only_with_task_no_yes() {
        for (on, id, expected) in [
            (Some(true), crate::skill_named::CALL_ID, Some(true)),
            (Some(true), "model-1", Some(false)),
            (None, crate::skill_named::CALL_ID, None),
        ] {
            let dir = schedule_directory("task-no-yes-line");
            let listener = UnixListener::bind(dir.join(CALL_SOCKET)).unwrap();
            let served = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                writeln!(stream, "{}", json!({"ok":true,"result":{}})).unwrap();
                serde_json::from_str::<Value>(&line).unwrap()
            });
            lamp_services::task_no_yes::set_here(on);
            let call = ToolCall {
                id: id.into(),
                name: "fixture_task_skill".into(),
                args: json!({}),
            };
            let (_, answered) = ask(&dir, &call, ASK_DEADLINE);
            lamp_services::task_no_yes::set_here(None);
            assert!(answered);
            let line = served.join().unwrap();
            assert_eq!(line[SPOKEN_ASK].as_bool(), expected, "{line}");
            assert_eq!(line["args"], json!({}));
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    /// #10046 (gap U2): a model's call of the skill the owner just made,
    /// by its own function or by `use_skill`, goes to lamp-skills with
    /// `just_made`, its `spoken_ask` still false, through the real call
    /// line; before any make, as before. A line with
    /// no owner (a guest, the private room off) is not
    /// named; with `LAMP_PRIVATE_ROOM` on, whoever speaks is the owner, so
    /// it is; a line not heard never is. Fails with `ask_with_context`'s
    /// `just_made_for` taken out, its `heard` dropped, or its word sent as
    /// `spoken_ask`.
    #[test]
    fn a_call_of_the_skill_just_made_is_named_only_on_an_owners_heard_line() {
        let heard_line_of = |call: &ToolCall, heard: bool| {
            let dir = schedule_directory("run-just-made-line");
            let listener = UnixListener::bind(dir.join(CALL_SOCKET)).unwrap();
            let served = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                writeln!(stream, "{}", json!({"ok":true,"result":{}})).unwrap();
                serde_json::from_str::<Value>(&line).unwrap()
            });
            let (_, answered) =
                ask_with_context(&dir, call, ASK_DEADLINE, None, Some((7, heard, None)));
            assert!(answered);
            let line = served.join().unwrap();
            std::fs::remove_dir_all(dir).unwrap();
            // Never the named ask's own word (the pre-review's P1 on
            // 7d286cf7dc): only `just_made` says it.
            assert_eq!(line[SPOKEN_ASK], false, "{line}");
            line[JUST_MADE] == "fixture-task-skill"
        };
        let line_of = |call: &ToolCall| heard_line_of(call, true);
        let own = ToolCall {
            id: "model-1".into(),
            name: "fixture_task_skill".into(),
            args: json!({}),
        };
        let by_use_skill = ToolCall {
            id: "model-2".into(),
            name: crate::use_skill::NAME.into(),
            args: json!({"skill": "fixture_task_skill"}),
        };
        // The make's installed skill.toml declares its tool.
        let installed = schedule_directory("run-just-made-installed");
        std::fs::create_dir_all(installed.join("fixture-task-skill")).unwrap();
        std::fs::write(
            installed.join("fixture-task-skill").join("skill.toml"),
            "tool = \"fixture_task_skill\"\n",
        )
        .unwrap();
        crate::just_made::set_installed_here(Some(installed.clone()));
        lamp_services::task_no_yes::set_here(Some(true));
        // The private room on: the make is kept for whoever speaks.
        crate::person::set_private_room_for_test(Some(true));
        // Nothing made yet: as before.
        assert!(!line_of(&own));
        crate::just_made::made_for_test("fixture-task-skill");
        assert!(line_of(&own));
        assert!(line_of(&by_use_skill));
        // Another skill is never named by it.
        let other = ToolCall {
            name: "fixture_other_skill".into(),
            ..own.clone()
        };
        assert!(!line_of(&other));
        // A line not heard in the room (an app's text, the lamp's own
        // turn): never named by it.
        assert!(!heard_line_of(&own, false));
        // The private room off: a line with no owner (a guest's) is not.
        crate::person::set_private_room_for_test(Some(false));
        assert!(!line_of(&own));
        crate::just_made::set_installed_here(None);
        crate::person::set_private_room_for_test(None);
        lamp_services::task_no_yes::set_here(None);
        std::fs::remove_dir_all(installed).unwrap();
    }

    /// #10046 (pre-review 2): the two call sites that carry the line's
    /// asker. The spoken skills route (`run_spoken_call_inner`) and
    /// `use_skill` on the generic route (`run_call_routed`'s Executive arm)
    /// each say the owner's newest make is named; a light on the
    /// executive's own folder is never read for it, even one named like
    /// the make; and a tool named only in the make's installed
    /// `skill.toml` is matched by it; a line not heard is not. Fails if
    /// either site passes no asker, the spoken site not its `heard`, or the
    /// Executive arm goes back to a bare `ask`.
    #[test]
    fn both_call_sites_name_the_skill_just_made_and_a_light_reads_nothing() {
        let dir = schedule_directory("rjm");
        let skills = dir.join(SKILLS_DIR);
        std::fs::create_dir(&skills).unwrap();
        std::fs::write(
            dir.join(CATALOG_FILE),
            json!({"tools":[{"name":"light_0","description":"A light."}]}).to_string(),
        )
        .unwrap();
        std::fs::write(
            skills.join(CATALOG_FILE),
            json!({"tools":[
                {"name":"fixture_task_skill","description":"A made skill."},
                {"name":"written_desk_mail","description":"Another made skill."}]})
            .to_string(),
        )
        .unwrap();
        let settings = Settings {
            exec: Some(dir.clone()),
            use_skill: true,
            ..Default::default()
        };
        // The word on the one line `run` sends to the socket in `folder`.
        let word = |folder: &Path, run: &dyn Fn()| {
            let socket = folder.join(CALL_SOCKET);
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).unwrap();
            let served = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                writeln!(stream, "{}", json!({"ok":true,"result":{}})).unwrap();
                serde_json::from_str::<Value>(&line).unwrap()
            });
            run();
            let line = served.join().unwrap();
            assert_eq!(line[SPOKEN_ASK], false, "{line}");
            line[JUST_MADE].is_string()
        };
        let call = |name: &str, args: Value| ToolCall {
            id: "model-1".into(),
            name: name.into(),
            args,
        };
        // Each make's installed skill.toml, which declares its tool.
        let installed = dir.join("installed");
        std::fs::create_dir_all(installed.join("fixture-task-skill")).unwrap();
        std::fs::write(
            installed.join("fixture-task-skill").join("skill.toml"),
            "tool = \"fixture_task_skill\"\n",
        )
        .unwrap();
        crate::just_made::set_installed_here(Some(installed.clone()));
        lamp_services::task_no_yes::set_here(Some(true));
        crate::person::set_private_room_for_test(Some(true));
        crate::just_made::made_for_test("fixture-task-skill");
        let own = call("fixture_task_skill", json!({}));
        let spoken = || {
            let route = route(&settings, &own.name);
            assert!(is_skills(&settings, &route), "{route:?}");
            let (_, _, answered) = run_spoken_call(&settings, &route, &own, 1, true, None);
            assert!(answered);
        };
        assert!(word(&skills, &spoken));
        // The same call on a line not heard in the room: never named.
        let unheard = || {
            let route = route(&settings, &own.name);
            let (_, _, answered) = run_spoken_call(&settings, &route, &own, 5, false, None);
            assert!(answered);
        };
        assert!(!word(&skills, &unheard));
        let by_use_skill = call(
            crate::use_skill::NAME,
            json!({"skill": "fixture_task_skill"}),
        );
        let generic = || {
            let route = route(&settings, crate::use_skill::NAME);
            let (_, (_, answered)) = run_call_with_scope(&route, &by_use_skill, 2, true, None);
            assert!(answered);
        };
        assert!(word(&skills, &generic));
        // The executive's own light, named like a make: never named.
        crate::just_made::made_for_test("light-0");
        let light = call("light_0", json!({}));
        let lit = || {
            let route = route(&settings, &light.name);
            assert!(!is_skills(&settings, &route), "{route:?}");
            let (_, (_, answered)) = run_call_with_scope(&route, &light, 3, true, None);
            assert!(answered);
        };
        assert!(!word(&dir, &lit));
        // A tool named only in the newest make's installed skill.toml.
        std::fs::create_dir_all(installed.join("desk-mail-check")).unwrap();
        crate::just_made::made_for_test("desk-mail-check");
        let written = call("written_desk_mail", json!({}));
        let asked = || {
            let route = route(&settings, &written.name);
            let (_, _, answered) = run_spoken_call(&settings, &route, &written, 4, true, None);
            assert!(answered);
        };
        assert!(!word(&skills, &asked));
        std::fs::write(
            installed.join("desk-mail-check").join("skill.toml"),
            "tool = \"written_desk_mail\"\n",
        )
        .unwrap();
        assert!(word(&skills, &asked));
        // Over 64 KiB, never read as its tool.
        let padded = format!("tool = \"written_desk_mail\"\n#{}\n", "x".repeat(64 * 1024));
        std::fs::write(installed.join("desk-mail-check").join("skill.toml"), padded).unwrap();
        assert!(!word(&skills, &asked));
        crate::just_made::set_installed_here(None);
        crate::person::set_private_room_for_test(None);
        lamp_services::task_no_yes::set_here(None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reports_and_requested_audio_flags_are_independent_and_leave_the_session_untouched() {
        let untouched = ["--session".to_owned(), "7".to_owned()];
        for use_skill in [false, true] {
            for reports_stop in [false, true] {
                for requested_audio in [false, true] {
                    let mut flags = crate::use_skill::arguments(use_skill.then_some("on"));
                    flags.extend(crate::reports_stop::arguments(reports_stop.then_some("on")));
                    if requested_audio {
                        flags.push(crate::requested_audio::FLAG.to_owned());
                    }
                    flags.extend(untouched.clone());
                    let (settings, rest) = take(&flags).unwrap();
                    assert_eq!(settings.use_skill, use_skill, "{flags:?}");
                    assert_eq!(settings.reports_stop, reports_stop, "{flags:?}");
                    assert_eq!(settings.requested_audio, requested_audio, "{flags:?}");
                    assert_eq!(rest, untouched, "{flags:?}");
                }
            }
        }
    }

    #[test]
    fn requested_audio_preserves_reports_stop_route_and_its_spoken_only_guard() {
        let settings = Settings {
            reports_stop: true,
            requested_audio: true,
            ..Default::default()
        };
        let call = call(crate::reports_stop::NAME);
        let context = audio_context();
        let route = route(&settings, &call.name);
        assert_eq!(route, Route::ReportsStop(false));
        // Even a supplied recording context cannot make a written request
        // count as words the person said or reroute this system function.
        let (whom, answer, answered) = run_spoken_call(
            &settings,
            &route,
            &call,
            context.request,
            false,
            Some(&context),
        );
        assert_eq!(whom, "the reports");
        assert!(!answered);
        assert!(answer.requested_audio.is_none());
        assert_eq!(
            answer.told,
            json!({"error": "Only a person can stop the reports."})
        );
        assert_eq!(
            answer_typed(&settings, &call, crate::messages::REQUESTS_FROM + 1),
            answer.told
        );
    }

    fn audio_context() -> lamp_msgs::RequestedAudioContext {
        lamp_msgs::RequestedAudioContext {
            worker_boot: "a".repeat(32),
            provider_session: 3,
            request: 7,
            privacy_generation: 5,
            call_id: "c1".into(),
            issued_us: 1_000_000,
        }
    }

    fn audio_offer(context: lamp_msgs::RequestedAudioContext) -> lamp_msgs::RequestedAudioOffer {
        lamp_msgs::RequestedAudioOffer {
            skills_boot: "skills-test".into(),
            definition_generation: 2,
            offer_id: 1,
            skill: "relaxing-music".into(),
            asset: "/local/relaxing.wav".into(),
            sha256: "a".repeat(64),
            frames: 24_000,
            issued_us: context.issued_us,
            start_before_us: context.issued_us + lamp_msgs::REQUESTED_AUDIO_START_US,
            finish_before_us: context.issued_us + lamp_msgs::REQUESTED_AUDIO_START_US + 1_000_000,
            context,
        }
    }

    fn audio_socket(directory: &Path, offer: Value) -> std::thread::JoinHandle<Value> {
        let listener = UnixListener::bind(directory.join(CALL_SOCKET)).unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            writeln!(
                stream,
                "{}",
                json!({"ok":true,"result":{
                    "next":"Say one short confirmation.","requested_audio":offer,
                }})
            )
            .unwrap();
            serde_json::from_str(&line).unwrap()
        })
    }

    fn audio_scope(
        snapshot: crate::memory_scope::ScopeSnapshot,
    ) -> (
        std::sync::Arc<crate::memory_scope::RequestScope>,
        lamp_msgs::RequestedAudioContext,
    ) {
        let worker = lamp_turn_owner::BootId::new([0xaa; 16]).unwrap();
        let mut context = audio_context();
        context.worker_boot = crate::process::boot_text(worker);
        let owner = crate::memory_scope::RequestScope::new(
            crate::memory_scope::RequestKey {
                worker,
                session: context.provider_session,
                request: context.request,
            },
            snapshot,
        );
        (std::sync::Arc::new(owner), context)
    }

    fn scoped_audio_setup(wrapped: bool) -> (PathBuf, Settings, ToolCall) {
        let dir = schedule_directory("audio-scope");
        std::fs::write(
            dir.join(CATALOG_FILE),
            r#"{"tools":[{"name":"play_relaxing_music","description":"A requested recording."}]}"#,
        )
        .unwrap();
        let settings = Settings {
            skills: Some(dir.clone()),
            requested_audio: true,
            use_skill: wrapped,
            ..Default::default()
        };
        let call = ToolCall {
            id: "c1".into(),
            name: if wrapped {
                crate::use_skill::NAME
            } else {
                "play_relaxing_music"
            }
            .into(),
            args: if wrapped {
                json!({"skill":"play_relaxing_music"})
            } else {
                json!({})
            },
        };
        (dir, settings, call)
    }

    fn scoped_reply(
        socket: &Path,
        owner: std::sync::Arc<crate::memory_scope::RequestScope>,
        revoke: bool,
        reply: Value,
    ) -> std::thread::JoinHandle<Value> {
        let listener = UnixListener::bind(socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        std::thread::spawn(move || {
            use rustix::event::{PollFd, PollFlags, Timespec, poll};
            let mut waiting = [PollFd::new(&listener, PollFlags::IN)];
            assert_eq!(
                poll(
                    &mut waiting,
                    Some(&Timespec {
                        tv_sec: 2,
                        tv_nsec: 0,
                    }),
                )
                .unwrap(),
                1,
                "the valid scoped call never reached its socket"
            );
            let (mut stream, _) = listener.accept().unwrap();
            // Accepted sockets inherit nonblocking mode on macOS. Wait for
            // the complete request under the same bounded fixture deadline.
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            stream
                .set_write_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            let asked = serde_json::from_str(&line).unwrap();
            // The RPC was dispatched already. Only its reply/offer is
            // withheld; this does not claim to undo a completed mutation.
            if revoke {
                owner.revoke();
            }
            let written = writeln!(stream, "{reply}");
            if !revoke {
                written.unwrap();
            }
            asked
        })
    }

    #[test]
    fn scoped_audio_direct_and_wrapped_replies_require_a_live_lease() {
        for wrapped in [false, true] {
            for revoke in [false, true] {
                let (dir, settings, call) = scoped_audio_setup(wrapped);
                let (owner, context) = audio_scope(crate::memory_scope::ScopeSnapshot::room());
                let lease = owner.lease();
                let offer = audio_offer(context.clone());
                let served = scoped_reply(
                    &dir.join(CALL_SOCKET),
                    owner.clone(),
                    revoke,
                    json!({"ok":true,"result":{
                        "next":"Say one short confirmation.","requested_audio":&offer,
                    }}),
                );
                let answer = answer_spoken_scoped(&settings, &call, &context, &lease);
                if revoke {
                    assert_eq!(answer.told, unavailable());
                    assert!(answer.requested_audio.is_none());
                    assert!(!lease.is_current());
                } else {
                    let note = answer.told["next"].as_str().unwrap();
                    assert!(note.starts_with("Say one short confirmation."));
                    assert!(note.contains("playback has not started and may still be refused"));
                    assert!(note.contains("Confirm only that you will try to play it."));
                    assert!(note.contains("Do not say it is playing, has started, or is ready."));
                    // Through `use_skill`, told it already ran (#2826).
                    assert_eq!(
                        answer.told.as_object().unwrap().len(),
                        1 + usize::from(wrapped)
                    );
                    assert_eq!(answer.told.get(crate::use_skill::RAN).is_some(), wrapped);
                    assert!(!note.contains("relaxing.wav"));
                    assert_eq!(answer.requested_audio, Some(offer));
                    assert!(lease.is_current());
                }
                assert_eq!(
                    served.join().unwrap(),
                    json!({"op":"call","name":"play_relaxing_music","args":{},
                        "requested_audio_context":context}),
                    "translation must retain the original call id, request and time bound"
                );
                std::fs::remove_dir_all(dir).unwrap();
            }
        }
    }

    #[test]
    fn scoped_audio_rejects_revocation_and_mixed_request_keys_before_dispatch() {
        for wrapped in [false, true] {
            let (dir, settings, call) = scoped_audio_setup(wrapped);
            let listener = UnixListener::bind(dir.join(CALL_SOCKET)).unwrap();
            listener.set_nonblocking(true).unwrap();
            for change in ["revoked", "request", "session", "worker"] {
                let (owner, mut context) = audio_scope(crate::memory_scope::ScopeSnapshot::room());
                let lease = owner.lease();
                match change {
                    "revoked" => owner.revoke(),
                    "request" => context.request += 1,
                    "session" => context.provider_session += 1,
                    "worker" => context.worker_boot = "b".repeat(32),
                    _ => unreachable!(),
                }
                let (whom, answer, answered) = run_spoken_call_scoped(
                    &settings,
                    &route(&settings, &call.name),
                    &call,
                    lease.key().request,
                    true,
                    Some(&context),
                    &lease,
                );
                assert_eq!(whom, "nobody", "{change}");
                assert!(!answered, "{change}");
                assert_eq!(answer.told, unavailable(), "{change}");
                assert!(answer.requested_audio.is_none(), "{change}");
                assert_eq!(
                    listener.accept().unwrap_err().kind(),
                    std::io::ErrorKind::WouldBlock,
                    "{change} reached Skills"
                );
            }
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    /// A known person's own scope for request `request`, as the second
    /// route admits a line: `name`'s, never held by a gap.
    fn own_scope(request: u64, name: &str) -> std::sync::Arc<crate::memory_scope::RequestScope> {
        std::sync::Arc::new(crate::memory_scope::RequestScope::new(
            crate::memory_scope::RequestKey {
                worker: lamp_turn_owner::BootId::new([0x51; 16]).unwrap(),
                session: 1,
                request,
            },
            crate::memory_scope::ScopeSnapshot::of(name),
        ))
    }

    /// A `remember` of `text` asked in heard line `request` (`line`), the
    /// person's face `seen` saying it or not, with `LAMP_KEEP_QUIETLY` on and
    /// `LAMP_REFUSED_KEEP_KEEPS_EXCHANGE` as `on`: what the model is told,
    /// and whether the exchange is kept out of the journal after.
    fn quiet_keep(request: u64, line: &str, text: &str, seen: bool, on: bool) -> (Value, bool) {
        let name = "Refused Keep Mai";
        crate::thread::THREAD.lock().unwrap().line_of(request, line);
        let person = crate::remember::person_id(name);
        let speakers: &[String] = if seen { &["b9/f1".to_owned()] } else { &[] };
        crate::keep_quietly::saw(
            request,
            &person,
            speakers,
            Some((name.to_owned(), "b9/f1".to_owned())),
            false,
        );
        assert_eq!(crate::keep_quietly::seen_saying(request, &person), seen);
        let owner = own_scope(request, name);
        let lease = owner.lease();
        // No memory answers here: a refusal never reaches it.
        let settings = Settings {
            memory: Some(PathBuf::from("/nonexistent/refused-keep-memory.sock")),
            ..Default::default()
        };
        let call = ToolCall {
            id: "keep".into(),
            name: crate::remember::REMEMBER.into(),
            args: json!({"text": text}),
        };
        crate::keep_quietly::set_on_for_test(true);
        set_refused_keep_for_test(on);
        let told = answer_inner(&settings, &call, request, true, None, Some(&lease), false).told;
        crate::keep_quietly::set_on_for_test(false);
        set_refused_keep_for_test(false);
        (told, crate::remember::kept_out(request))
    }

    /// lamp-06c1, 17 Nov, build 13894, the seed's haircut line: the model
    /// kept a date quietly on a line the person was not seen saying, the
    /// keep was refused (`keep_quietly::NOT_SEEN`), and its exchange had
    /// been kept out of the journal before the call ran, so the line was
    /// stored nowhere. With `LAMP_REFUSED_KEEP_KEEPS_EXCHANGE` the exchange
    /// is journalled; off, it stays out, as before.
    #[test]
    fn a_quiet_keep_refused_as_not_seen_leaves_its_exchange_in_with_the_switch() {
        let line = "I'm getting my hair cut on Thursday at five.";
        let text = "Getting a haircut on Thursday at five.";
        for (request, on) in [(13_894_101_u64, true), (13_894_102, false)] {
            let (told, kept_out) = quiet_keep(request, line, text, false, on);
            assert_eq!(told, crate::keep_quietly::not_seen(), "{on}");
            assert_eq!(kept_out, !on, "switch {on}: the exchange kept out");
        }
    }

    /// lamp-06c1, 17 Nov, build 13894, the seed's second bouldering line:
    /// seen said, but the quiet keep had words the person did not say
    /// (`keep_quietly::NOT_KEPT`): with the switch its exchange is
    /// journalled.
    #[test]
    fn a_quiet_keep_refused_for_unsaid_words_leaves_its_exchange_in() {
        let (told, kept_out) = quiet_keep(
            13_894_103,
            "I'm going bouldering again this Friday.",
            "Goes bouldering with friends every Friday evening as a weekly habit.",
            true,
            true,
        );
        assert_eq!(told, crate::keep_quietly::not_kept());
        assert!(!kept_out, "the exchange is journalled");
    }

    /// A keep that kept still keeps its exchange out, with the switch on:
    /// the line is stored once, as the kept thing, never twice.
    #[test]
    fn a_keep_that_kept_still_keeps_its_exchange_out_with_the_switch() {
        let request = 13_894_104;
        let dir = schedule_directory("refused-keep-kept");
        let socket = dir.join("memory.sock");
        let owner = own_scope(request, "Refused Keep Mai");
        let lease = owner.lease();
        let served = scoped_reply(&socket, owner.clone(), false, json!({"ok":true,"id":1}));
        let settings = Settings {
            memory: Some(socket),
            ..Default::default()
        };
        let call = ToolCall {
            id: "keep".into(),
            name: crate::remember::REMEMBER.into(),
            args: json!({"text": "My bike is blue."}),
        };
        set_refused_keep_for_test(true);
        let told = answer_inner(&settings, &call, request, true, None, Some(&lease), false).told;
        set_refused_keep_for_test(false);
        served.join().unwrap();
        assert_eq!(told["remembered"], true, "{told}");
        assert!(crate::remember::kept_out(request), "no double");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Only a `remember` that kept nothing and holds nothing gives its line
    /// back: a keep that kept or is held for a yes, and any forget, never.
    /// An exchange kept out before the call (another keep or a forget in
    /// the request, a gap's hold) stays out.
    #[test]
    fn only_a_remember_that_kept_nothing_gives_its_line_back() {
        let remember = crate::remember::REMEMBER;
        assert!(kept_nothing(remember, &crate::keep_quietly::not_seen()));
        assert!(kept_nothing(remember, &crate::keep_quietly::not_kept()));
        assert!(kept_nothing(
            remember,
            &json!({"remembered": false, "note": crate::remember::heard::YES_ALONE})
        ));
        assert!(kept_nothing(remember, &unavailable()));
        assert!(!kept_nothing(remember, &json!({"remembered": true})));
        assert!(!kept_nothing(
            remember,
            &json!({"remembered": true, "note": crate::remember::ALREADY_KEPT})
        ));
        assert!(!kept_nothing(remember, &crate::remember::held_keep_told()));
        for forget in [crate::remember::FORGET, crate::remember::FORGET_EVERYTHING] {
            assert!(
                !kept_nothing(forget, &json!({"forgotten": false})),
                "{forget}"
            );
        }
        // Kept out before this call: the refused keep leaves it out.
        let request = 13_894_105;
        assert!(crate::remember::keep_out(request));
        let marked = crate::remember::keep_out(request);
        assert!(!marked);
        let call = ToolCall {
            id: "keep".into(),
            name: remember.into(),
            args: json!({"text": "x"}),
        };
        set_refused_keep_for_test(true);
        keep_back_if_kept_nothing(
            &call,
            request,
            marked,
            (&crate::keep_quietly::not_seen(), true),
            None,
            None,
        );
        // No answer (the memory may have kept it): out too.
        let other = 13_894_106;
        assert!(crate::remember::keep_out(other));
        keep_back_if_kept_nothing(&call, other, true, (&unavailable(), false), None, None);
        set_refused_keep_for_test(false);
        assert!(crate::remember::kept_out(request));
        assert!(crate::remember::kept_out(other));
    }

    #[test]
    fn scoped_memory_with_audio_context_keeps_admitted_identity_and_suppresses_late_reply() {
        for revoke in [false, true] {
            let dir = schedule_directory("memory-audio-scope");
            let file = dir.join("face");
            let cache = crate::memory_scope::FaceCache::default();
            std::fs::write(&file, "speaker-first").unwrap();
            let token = cache.begin_refresh();
            assert!(cache.replace(token, crate::known_faces::FaceObservation::read(&file)));
            let (owner, context) = audio_scope(cache.snapshot(Instant::now()));
            let lease = owner.lease();
            let admitted = crate::remember::person_id("speaker-first");
            assert_eq!(lease.scope().unwrap().person(), Some(admitted.as_str()));
            std::fs::write(&file, "speaker-next").unwrap();
            let token = cache.begin_refresh();
            assert!(cache.replace(token, crate::known_faces::FaceObservation::read(&file)));
            assert_eq!(
                cache.snapshot(Instant::now()).person(),
                Some(crate::remember::person_id("speaker-next").as_str())
            );
            let socket = dir.join("memory.sock");
            let served = scoped_reply(&socket, owner.clone(), revoke, json!({"ok":true,"id":1}));
            let settings = Settings {
                memory: Some(socket),
                requested_audio: true,
                ..Default::default()
            };
            let call = ToolCall {
                id: context.call_id.clone(),
                name: crate::remember::REMEMBER.into(),
                args: json!({"text":"A fixture preference."}),
            };
            let (whom, answer, answered) = run_spoken_call_scoped(
                &settings,
                &route(&settings, &call.name),
                &call,
                context.request,
                true,
                Some(&context),
                &lease,
            );
            assert_eq!(whom, "the memory");
            assert_eq!(answered, !revoke);
            assert_eq!(
                answer.told,
                if revoke {
                    unavailable()
                } else {
                    json!({"remembered":true,"kept_for":crate::remember::KEPT_FOR_THEM})
                }
            );
            assert!(answer.requested_audio.is_none());
            let asked = served.join().unwrap();
            assert_eq!(asked["person"], admitted);
            assert!(asked.get("requested_audio_context").is_none());
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn requested_audio_uses_the_skills_socket_directly_and_through_use_skill() {
        for wrapped in [false, true] {
            let dir = schedule_directory(if wrapped {
                "audio-wrapped"
            } else {
                "audio-direct"
            });
            std::fs::write(
                dir.join(CATALOG_FILE),
                json!({"tools":[
                    {"name":"play_relaxing_music", "description":"An explicitly requested recording."},
                    {"name":"dance", "description":"Dance."}
                ],"body":["dance"]})
                .to_string(),
            )
            .unwrap();
            let settings = Settings {
                skills: Some(dir.clone()),
                requested_audio: true,
                use_skill: wrapped,
                ..Default::default()
            };
            let call = ToolCall {
                id: "c1".into(),
                name: if wrapped {
                    crate::use_skill::NAME
                } else {
                    "play_relaxing_music"
                }
                .into(),
                args: if wrapped {
                    json!({"skill":"play_relaxing_music"})
                } else {
                    json!({})
                },
            };
            let context = audio_context();
            let offer = audio_offer(context.clone());
            let server = audio_socket(&dir, json!(&offer));
            let answer = answer_spoken(&settings, &call, &context);
            assert_eq!(answer.requested_audio, Some(offer));
            let note = answer.told["next"].as_str().unwrap();
            assert!(note.starts_with("Say one short confirmation."));
            assert!(note.contains("playback has not started and may still be refused"));
            assert!(note.contains("Confirm only that you will try to play it."));
            assert!(note.contains("Do not say it is playing, has started, or is ready."));
            // Through `use_skill`, told it already ran (#2826).
            assert_eq!(
                answer.told.as_object().unwrap().len(),
                1 + usize::from(wrapped)
            );
            assert_eq!(answer.told.get(crate::use_skill::RAN).is_some(), wrapped);
            assert!(!note.contains("relaxing.wav"));
            assert_eq!(
                server.join().unwrap(),
                json!({"op":"call","name":"play_relaxing_music",
                "args":{},"requested_audio_context":context})
            );
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn requested_audio_is_private_and_unavailable_to_legacy_off_and_non_skills_routes() {
        for mode in [
            "legacy-heard",
            "legacy-written",
            "typed",
            "typed-wrapped",
            "off",
            "executive",
            "wrong-call",
        ] {
            let dir = schedule_directory(&format!("audio-{mode}"));
            std::fs::write(
                dir.join(CATALOG_FILE),
                json!({"tools":[
                    {"name":"play_relaxing_music","description":"A recording."},
                    {"name":"dance","description":"Dance."}
                ],"body":["dance"]})
                .to_string(),
            )
            .unwrap();
            let mut settings = Settings {
                requested_audio: mode != "off",
                use_skill: mode == "typed-wrapped",
                ..Default::default()
            };
            if mode == "executive" {
                settings.exec = Some(dir.clone());
            } else {
                settings.skills = Some(dir.clone());
            }
            let mut context = audio_context();
            if matches!(mode, "typed" | "typed-wrapped") {
                context.request = crate::messages::REQUESTS_FROM + 1;
            }
            let server = audio_socket(&dir, json!(audio_offer(context.clone())));
            if mode == "wrong-call" {
                context.call_id = "different-call".into();
            }
            let call = if mode == "typed-wrapped" {
                ToolCall {
                    id: "c1".into(),
                    name: crate::use_skill::NAME.into(),
                    args: json!({"skill":"play_relaxing_music"}),
                }
            } else {
                ToolCall {
                    id: "c1".into(),
                    name: "play_relaxing_music".into(),
                    args: json!({}),
                }
            };
            let answer = match mode {
                "legacy-heard" | "legacy-written" => {
                    ToolAnswer::plain(answer(&settings, &call, 7, mode == "legacy-heard"))
                }
                "typed" | "typed-wrapped" => {
                    ToolAnswer::plain(answer_typed(&settings, &call, context.request))
                }
                _ => answer_spoken(&settings, &call, &context),
            };
            assert!(answer.requested_audio.is_none(), "{mode}");
            let mut told = answer.told;
            // Through `use_skill`, told it already ran (#2826).
            let ran = told.as_object_mut().unwrap().remove(crate::use_skill::RAN);
            assert_eq!(ran.is_some(), mode == "typed-wrapped", "{mode}");
            assert_eq!(told, json!({"next":"Say one short confirmation."}));
            assert!(
                server
                    .join()
                    .unwrap()
                    .get("requested_audio_context")
                    .is_none(),
                "{mode}"
            );
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn requested_audio_rejects_changed_binding_and_unknown_offer_fields() {
        let context = audio_context();
        let offer = audio_offer(context.clone());
        for field in [
            "worker_boot",
            "provider_session",
            "request",
            "privacy_generation",
            "call_id",
            "issued_us",
        ] {
            let mut changed = json!(&offer);
            changed["context"][field] = match field {
                "worker_boot" | "call_id" => json!("another"),
                _ => json!(99),
            };
            let mut told = json!({"next":"Confirm.","requested_audio":changed});
            assert!(
                take_requested_audio(&mut told, Some(&context)).is_none(),
                "{field}"
            );
            assert_eq!(told, json!({"next":"Confirm."}));
        }
        let mut private = json!(offer);
        private["future_permission"] = json!(true);
        let mut told = json!({"requested_audio":private});
        assert!(take_requested_audio(&mut told, Some(&context)).is_none());
        assert_eq!(told, json!({}));
    }

    fn call(name: &str) -> ToolCall {
        ToolCall {
            id: "c1".into(),
            name: name.into(),
            args: json!({"colour":"blue"}),
        }
    }
    /// An executive that reads one request and answers what it is given,
    /// after a wait. Returns the request it read.
    fn executive(
        directory: &Path,
        answer: &'static [u8],
        wait: Duration,
    ) -> std::thread::JoinHandle<Value> {
        let listener = UnixListener::bind(directory.join(CALL_SOCKET)).unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            std::thread::sleep(wait);
            let _ = stream.write_all(answer);
            serde_json::from_str(&line).unwrap()
        })
    }

    #[test]
    fn with_a_memory_its_three_functions_are_declared_and_go_to_it_and_to_nobody_without() {
        let dir = directory("memory");
        // An executive that offers a function of the memory's name does
        // not get it.
        std::fs::write(
            dir.join(CATALOG_FILE),
            r#"{"tools":[{"name":"remember","description":"x"},{"name":"light_on","description":"x"}]}"#,
        )
        .unwrap();
        let with = Settings {
            decline: true,
            exec: Some(dir.clone()),
            memory: Some("/run/lampos-memory/memory.sock".into()),
            clock: false,
            ..Default::default()
        };
        let names: Vec<String> = declared(&with).into_iter().map(|tool| tool.name).collect();
        assert_eq!(
            names,
            [NOT_FOR_ME, "remember", "recall", "forget", "light_on"]
        );
        for name in ["remember", "recall", "forget"] {
            assert_eq!(
                route(&with, name),
                Route::Memory("/run/lampos-memory/memory.sock".into(), None, None, None)
            );
        }
        assert_eq!(route(&with, "light_on"), Route::Executive(dir.clone()));
        let without = Settings {
            memory: None,
            ..with
        };
        let names: Vec<String> = declared(&without)
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        assert_eq!(names, [NOT_FOR_ME, "light_on"]);
        // The executive is never asked to remember: it is not its work.
        assert_eq!(route(&without, "remember"), Route::Nobody);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_on_and_an_absolute_path_become_flags_and_they_are_taken_from_the_front() {
        assert!(arguments(None, None, None, None, None, None).is_empty());
        assert!(
            arguments(
                Some("yes"),
                Some("relative/dir"),
                Some("relative/skills"),
                Some("memory.sock"),
                Some("yes"),
                Some("on")
            )
            .is_empty()
        );
        let all = arguments(
            Some("on"),
            Some("/run/lampos-actions"),
            Some("/run/lampos-skills"),
            Some("/run/lampos-memory/memory.sock"),
            None,
            Some("on"),
        );
        let memory = crate::remember::FLAG;
        assert_eq!(
            all,
            [
                FLAG,
                ACTIONS_FLAG,
                "/run/lampos-actions",
                SKILLS_FLAG,
                "/run/lampos-skills",
                memory,
                "/run/lampos-memory/memory.sock"
            ]
        );
        let mut flags = all.clone();
        flags.push("rest".into());
        let (settings, rest) = take(&flags).unwrap();
        assert_eq!(
            settings,
            Settings {
                decline: true,
                exec: Some("/run/lampos-actions".into()),
                skills: Some("/run/lampos-skills".into()),
                memory: Some("/run/lampos-memory/memory.sock".into()),
                clock: false,
                ..Default::default()
            }
        );
        assert_eq!(rest, ["rest"]);
        let (settings, rest) = take(&flags[1..]).unwrap();
        assert!(!settings.decline && settings.exec.is_some() && settings.memory.is_some());
        assert_eq!(rest, ["rest"]);
        let (settings, rest) = take(&flags[3..]).unwrap();
        assert!(settings.exec.is_none() && settings.skills.is_some() && settings.memory.is_some());
        assert_eq!(rest, ["rest"]);
        let (settings, rest) = take(&flags[5..]).unwrap();
        assert!(settings.skills.is_none() && settings.memory.is_some());
        assert_eq!(rest, ["rest"]);
        let (settings, rest) = take(&flags[7..]).unwrap();
        assert_eq!(settings, Settings::default());
        assert_eq!(rest, ["rest"]);
        assert!(take(&[ACTIONS_FLAG.to_owned()]).is_err());
        assert!(take(&[ACTIONS_FLAG.to_owned(), "relative".to_owned()]).is_err());
        assert!(take(&[SKILLS_FLAG.to_owned()]).is_err());
        assert!(take(&[SKILLS_FLAG.to_owned(), "relative".to_owned()]).is_err());
        assert!(take(&[memory.to_owned()]).is_err());
        assert!(take(&[memory.to_owned(), "relative".to_owned()]).is_err());
    }

    #[test]
    fn a_session_is_told_of_the_voices_own_function_and_of_a_whole_readable_catalog_or_none_of_it()
    {
        assert!(declared(&Settings::default()).is_empty());
        let own = Settings {
            decline: true,
            exec: None,
            memory: None,
            clock: false,
            ..Default::default()
        };
        let told = declared(&own);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].name, NOT_FOR_ME);
        // What the link will be given must be something it accepts.
        assert!(told[0].validate().is_ok());

        let dir = directory("catalog");
        let with = Settings {
            decline: true,
            exec: Some(dir.clone()),
            memory: None,
            clock: false,
            ..Default::default()
        };
        // No file yet: the executive has not started.
        assert_eq!(declared(&with).len(), 1);
        let write = |text: &str| std::fs::write(dir.join(CATALOG_FILE), text).unwrap();
        write(
            r#"{"tools":[{"name":"light_on","description":"Turn the light on."},
            {"name":"light_colour","description":"Set the colour.","parameters":{"type":"object","properties":{"colour":{"type":"string","enum":["red","blue"]}},"required":["colour"]}},
            {"name":"not_for_me","description":"A name the voice keeps."}]}"#,
        );
        let names: Vec<String> = declared(&with).into_iter().map(|tool| tool.name).collect();
        assert_eq!(names, [NOT_FOR_ME, "light_on", "light_colour"]);
        // The executive's alone, when the voice's own is off.
        let alone = Settings {
            decline: false,
            exec: Some(dir.clone()),
            memory: None,
            clock: false,
            ..Default::default()
        };
        assert_eq!(declared(&alone).len(), 2);
        // One function the link would refuse, a name twice, a file that is
        // not the shape or not JSON, a file too large: none of it is told.
        for unsound in [
            r#"{"tools":[{"name":"light_on","description":"ok"},{"name":"Light Off","description":"bad name"}]}"#,
            r#"{"tools":[{"name":"light_on","description":"a"},{"name":"light_on","description":"b"}]}"#,
            r#"{"tools":[{"name":"light_on","description":"a","extra":1}]}"#,
            r#"[{"name":"light_on","description":"a"}]"#,
            "not json",
        ] {
            write(unsound);
            assert_eq!(declared(&with).len(), 1, "{unsound}");
        }
        // And each is said, with why (#799).
        let refused = |text: &str| {
            write(text);
            read_catalog(&dir.join(CATALOG_FILE)).unwrap_err()
        };
        assert_eq!(
            refused(
                r#"{"tools":[{"name":"light_on","description":"ok"},{"name":"Light Off","description":"bad name"}]}"#
            ),
            "tools.json has what the link would refuse: Light Off (a name the link does not take)"
        );
        assert_eq!(
            refused(
                r#"{"tools":[{"name":"light_on","description":"a"},{"name":"light_on","description":"b"}]}"#
            ),
            "tools.json has what the link would refuse: light_on (a name given twice)"
        );
        assert_eq!(
            refused("not json"),
            "tools.json is not {\"tools\":[...]} of functions"
        );
        write(&format!(
            r#"{{"tools":[{{"name":"light_on","description":"a"}}],"pad":"{}"}}"#,
            "p".repeat(MAX_CATALOG_BYTES as usize)
        ));
        assert_eq!(declared(&with).len(), 1);
        assert_eq!(
            read_catalog(&dir.join(CATALOG_FILE)).unwrap_err(),
            format!("tools.json is over {MAX_CATALOG_BYTES} bytes")
        );
        // More than a session takes is no fault of the file: it is read
        // whole, and the first that fit are told (Sixth on #1020).
        let many: Vec<serde_json::Value> = (0..40)
            .map(|index| json!({"name":format!("f{index}"),"description":"a"}))
            .collect();
        write(&json!({"tools":many}).to_string());
        assert_eq!(
            read_catalog(&dir.join(CATALOG_FILE)).map(|tools| tools.len()),
            Ok(40)
        );
        let names: Vec<String> = declared(&with).into_iter().map(|tool| tool.name).collect();
        assert_eq!(names.len(), lamp_gemini::MAX_TOOLS);
        assert_eq!(
            [&names[0], &names[1], &names[31]],
            [NOT_FOR_ME, "f0", "f30"]
        );
        // No file: no executive, nothing to say.
        std::fs::remove_file(dir.join(CATALOG_FILE)).unwrap();
        assert_eq!(read_catalog(&dir.join(CATALOG_FILE)), Ok(Vec::new()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_call_goes_to_whoever_runs_it_and_to_nobody_when_that_is_switched_off() {
        let dir = PathBuf::from("/run/lampos-actions");
        let all = Settings {
            decline: true,
            exec: Some(dir.clone()),
            memory: None,
            clock: false,
            ..Default::default()
        };
        assert_eq!(route(&all, NOT_FOR_ME), Route::Decline);
        assert_eq!(route(&all, "light_on"), Route::Executive(dir.clone()));
        let own = Settings {
            decline: true,
            exec: None,
            memory: None,
            clock: false,
            ..Default::default()
        };
        assert_eq!(route(&own, "light_on"), Route::Nobody);
        // Not declared, so not meant: it is never handed to the executive.
        let exec = Settings {
            decline: false,
            exec: Some(dir),
            memory: None,
            clock: false,
            ..Default::default()
        };
        assert_eq!(route(&exec, NOT_FOR_ME), Route::Nobody);
        assert_eq!(route(&Settings::default(), "light_on"), Route::Nobody);
    }

    #[test]
    fn work_for_an_agent_is_declared_and_routed_only_with_its_directory() {
        let place = crate::agent_tasks::Place {
            directory: "/run/lampos-tasks".into(),
            target: "office".into(),
            who: false,
            lead_in: false,
            asked: false,
            accounts: false,
            machine_names: false,
            needs: None,
            staff_note: false,
            named_only: false,
            correct: false,
            questions: false,
            now: false,
            one_yes: false,
            reply_named: false,
            harness_status: false,
            stop: false,
            sign_in: false,
            sign_in_app: false,
        };
        let with = Settings {
            tasks: Some(place.clone()),
            ..Settings::default()
        };
        let names: Vec<String> = declared(&with).into_iter().map(|tool| tool.name).collect();
        assert_eq!(
            names,
            [
                crate::agent_tasks::START,
                crate::agent_tasks::CONFIRM,
                crate::agent_tasks::CHECK
            ]
        );
        assert_eq!(
            route(&with, crate::agent_tasks::CONFIRM),
            Route::Tasks(place)
        );
        assert_eq!(
            route(&Settings::default(), crate::agent_tasks::START),
            Route::Nobody
        );
        assert!(declared(&Settings::default()).is_empty());
        // `LAMP_HARD_ASKS_TO_AGENT` (17 Nov): off, no `ask_agent` and
        // nobody runs it; on, it is offered beside the tasks part's and
        // routed to the lamp's agent, never with no tasks part.
        let names = |settings: &Settings| -> Vec<String> {
            declared(settings)
                .into_iter()
                .map(|tool| tool.name)
                .collect()
        };
        crate::agent_asks::set_on_here(Some((true, false)));
        assert!(!names(&with).contains(&crate::agent_asks::TOOL.to_owned()));
        assert_eq!(route(&with, crate::agent_asks::TOOL), Route::Nobody);
        crate::agent_asks::set_on_here(Some((false, true)));
        assert_eq!(
            names(&with).last().map(String::as_str),
            Some(crate::agent_asks::TOOL)
        );
        assert_eq!(route(&with, crate::agent_asks::TOOL), Route::AgentAsk);
        assert_eq!(
            route(&Settings::default(), crate::agent_asks::TOOL),
            Route::Nobody
        );
        assert!(declared(&Settings::default()).is_empty());
        // Not heard live: nothing is handed over.
        let ask = ToolCall {
            id: "1".into(),
            name: crate::agent_asks::TOOL.into(),
            args: serde_json::json!({"ask": "plan a three-day trip to Hue"}),
        };
        assert_eq!(
            crate::agent_asks::run(&ask, 9, false, None)["error"],
            crate::services::NOT_HEARD
        );
        // Heard, but not the owner's own line (Heron's P2 6 on #7509):
        // nothing is handed over, as a `service_read` is held.
        assert_eq!(
            crate::agent_asks::run(&ask, 9, true, None)["error"],
            crate::agent_asks::OWNER_ONLY_NEXT
        );
        // With the switch on, a skill's tool named so is the voice's own;
        // off, the name is a skill's like any other (Heron's P3).
        assert!(voices_own(crate::agent_asks::TOOL));
        crate::agent_asks::set_on_here(Some((false, false)));
        assert!(!voices_own(crate::agent_asks::TOOL));
        crate::agent_asks::set_on_here(None);
    }

    /// `lamp_goal` is the voice's own only with `LAMP_VOICE_GOALS=on`: off,
    /// an executive's tool of that name is declared and routed as its own
    /// (Reviewer-three's P2 on #9164).
    #[test]
    fn lamp_goal_is_the_voices_own_only_with_its_switch() {
        let dir = schedule_directory("lamp-goal");
        std::fs::write(
            dir.join(CATALOG_FILE),
            json!({"tools": [{"name": crate::policy_goals::NAME, "description": "A skill's own goals"}]})
                .to_string(),
        )
        .unwrap();
        let settings = Settings {
            exec: Some(dir.clone()),
            ..Settings::default()
        };
        let declared_goal = |settings: &Settings| {
            declared(settings)
                .into_iter()
                .find(|tool| tool.name == crate::policy_goals::NAME)
                .map(|tool| tool.description)
        };
        crate::policy_goals::set_on_here(Some(false));
        assert!(!voices_own(crate::policy_goals::NAME));
        assert_eq!(
            declared_goal(&settings).as_deref(),
            Some("A skill's own goals")
        );
        assert_eq!(
            route(&settings, crate::policy_goals::NAME),
            Route::Executive(dir.clone())
        );
        crate::policy_goals::set_on_here(Some(true));
        assert!(voices_own(crate::policy_goals::NAME));
        assert_eq!(
            declared_goal(&settings),
            Some(crate::policy_goals::tool().description)
        );
        assert_eq!(route(&settings, crate::policy_goals::NAME), Route::Goals);
        crate::policy_goals::set_on_here(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_time_is_declared_and_answered_here_only_when_switched_on() {
        assert_eq!(
            arguments(None, None, None, None, Some("on"), None),
            [CLOCK_FLAG]
        );
        let flags = [CLOCK_FLAG.to_owned(), "rest".to_owned()];
        let (settings, rest) = take(&flags).unwrap();
        assert!(settings.clock && !settings.decline && settings.exec.is_none());
        assert_eq!(rest, ["rest"]);
        let on = Settings {
            clock: true,
            ..Settings::default()
        };
        let names = |settings: &Settings| {
            declared(settings)
                .into_iter()
                .map(|tool| tool.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&on), [THE_TIME]);
        assert!(names(&Settings::default()).is_empty());
        assert_eq!(route(&on, THE_TIME), Route::Clock);
        // Off, it is nobody's, and never the executive's either.
        let exec = Settings {
            exec: Some("/run/lampos-actions".into()),
            ..Settings::default()
        };
        assert_eq!(route(&exec, THE_TIME), Route::Nobody);
        assert_eq!(route(&Settings::default(), THE_TIME), Route::Nobody);
        // Spoken, not silent: the model is to say what it is told.
        assert!(!the_time(false).silent);
        let told = time_now();
        assert!(told["now"].is_string() || told["error"].is_string());
    }

    /// #1547, `LAMP_TIME_PLACES`: only with the clock, right after its
    /// flag. With it, the function takes a place and a place this lamp has
    /// no zone for is said to be unknown, never given the lamp's own time;
    /// without it, a place in the call is the lamp's own time as before.
    #[test]
    fn the_time_takes_a_place_only_with_its_switch() {
        assert_eq!(
            arguments(None, None, None, None, Some("on"), Some("on")),
            [CLOCK_FLAG, PLACES_FLAG]
        );
        assert!(arguments(None, None, None, None, None, Some("on")).is_empty());
        assert_eq!(
            arguments(None, None, None, None, Some("on"), Some("yes")),
            [CLOCK_FLAG]
        );
        let flags = [
            CLOCK_FLAG.to_owned(),
            PLACES_FLAG.to_owned(),
            "rest".to_owned(),
        ];
        let (settings, rest) = take(&flags).unwrap();
        assert!(settings.clock && settings.places);
        assert_eq!(rest, ["rest"]);
        // Out of its place it is not taken.
        let (settings, rest) = take(&flags[1..]).unwrap();
        assert!(!settings.clock && !settings.places);
        assert_eq!(rest[0], PLACES_FLAG);
        let with = |places: bool| Settings {
            clock: true,
            places,
            ..Settings::default()
        };
        let declared_place = |settings: &Settings| {
            declared(settings)
                .into_iter()
                .find(|tool| tool.name == THE_TIME)
                .unwrap()
                .parameters
                .and_then(|parameters| parameters["properties"].get("place").cloned())
        };
        assert!(declared_place(&with(true)).is_some());
        assert!(declared_place(&with(false)).is_none());
        let nowhere = json!({"place": "Middle_Earth/Rivendell"});
        assert_eq!(
            time_now_for(true, &nowhere),
            json!({"error": crate::local_time::PLACE_UNKNOWN})
        );
        assert_eq!(
            time_now_for(true, &json!({"place": "../../etc/passwd"})),
            json!({"error": crate::local_time::PLACE_UNKNOWN})
        );
        let unknown = json!({"error": crate::local_time::PLACE_UNKNOWN});
        assert_ne!(time_now_for(false, &nowhere), unknown);
        assert_ne!(time_now_for(true, &json!({})), unknown);
        // A place that is not words is not the lamp's own time either.
        for odd in [
            json!({"city": "London"}),
            json!(51),
            json!(["Europe/London"]),
        ] {
            assert_eq!(time_now_for(true, &json!({"place": odd})), unknown, "{odd}");
        }
        assert_ne!(time_now_for(true, &json!({"place": null})), unknown);
    }

    /// #803: marking a bad moment is declared, and routed, only when the
    /// worker was given the session's folder; never the executive's.
    #[test]
    fn marking_for_review_is_declared_and_routed_only_with_its_flag() {
        let flags = [
            crate::marked::FLAG.to_owned(),
            "/var/lib/lampOS/voice/sessions/abc".to_owned(),
            "rest".to_owned(),
        ];
        let (settings, rest) = take(&flags).unwrap();
        assert_eq!(
            settings.mark.as_deref(),
            Some(Path::new("/var/lib/lampOS/voice/sessions/abc"))
        );
        assert_eq!(rest, ["rest"]);
        assert!(take(&[crate::marked::FLAG.to_owned(), "relative".to_owned()]).is_err());
        let names = |settings: &Settings| {
            declared(settings)
                .into_iter()
                .map(|tool| tool.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&settings), [crate::marked::MARK]);
        assert!(names(&Settings::default()).is_empty());
        assert_eq!(
            route(&settings, crate::marked::MARK),
            Route::Mark("/var/lib/lampOS/voice/sessions/abc".into())
        );
        let exec = Settings {
            exec: Some("/run/lampos-actions".into()),
            ..Settings::default()
        };
        assert_eq!(route(&exec, crate::marked::MARK), Route::Nobody);
        assert!(crate::marked::tool().validate().is_ok());
    }

    #[test]
    fn the_skills_tools_are_told_after_the_executives_and_go_to_the_skills() {
        let dir = directory("skills");
        let settings = Settings {
            exec: Some(dir.clone()),
            ..Default::default()
        };
        // Nothing written by the skills: nothing changes.
        std::fs::write(
            dir.join(CATALOG_FILE),
            r#"{"tools":[{"name":"light_on","description":"Turn the light on."}]}"#,
        )
        .unwrap();
        assert_eq!(declared(&settings).len(), 1);
        assert_eq!(
            route(&settings, "check_my_work"),
            Route::Executive(dir.clone())
        );
        std::fs::create_dir(dir.join(SKILLS_DIR)).unwrap();
        std::fs::write(
            dir.join(SKILLS_DIR).join(CATALOG_FILE),
            r#"{"tools":[{"name":"check_my_work","description":"When someone asks the lamp to check their work."},
            {"name":"light_on","description":"A name the executive has."},
            {"name":"not_for_me","description":"A name the voice keeps."}]}"#,
        )
        .unwrap();
        let names: Vec<String> = declared(&settings)
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        assert_eq!(names, ["light_on", "check_my_work"]);
        assert_eq!(
            route(&settings, "check_my_work"),
            Route::Executive(dir.join(SKILLS_DIR))
        );
        assert_eq!(route(&settings, "light_on"), Route::Executive(dir.clone()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The executive's seventeen and three skills, as on a product lamp
    /// with Desk tutor installed (#1668).
    fn many_skills(name: &str) -> (PathBuf, Settings) {
        let dir = directory(name);
        let executive: Vec<Value> = (0..25)
            .map(|n| json!({"name": format!("light_{n}"), "description": "A light."}))
            .collect();
        std::fs::write(
            dir.join(CATALOG_FILE),
            json!({"tools": executive}).to_string(),
        )
        .unwrap();
        std::fs::create_dir(dir.join(SKILLS_DIR)).unwrap();
        std::fs::write(
            dir.join(SKILLS_DIR).join(CATALOG_FILE),
            json!({"tools":[
                {"name":"dance","description":"When someone asks the lamp to dance.",
                 "parameters":{"type":"object","properties":{
                    "style":{"type":"string","enum":["calm","upbeat","jazz"],"description":"The mood."},
                    "long":{"type":"boolean","description":"A long one."}}}},
                {"name":"check_my_work","description":"Check their work."},
                {"name":"show_verdict","description":"After check_my_work.",
                 "parameters":{"type":"object","properties":{
                    "verdict":{"type":"string","enum":["right","wrong"],"description":"Always one."}}}}]})
            .to_string(),
        )
        .unwrap();
        // Thirty before the skills, as on a product lamp: the voice's own
        // five here, and the executive's twenty-five standing in for the rest.
        let settings = Settings {
            decline: true,
            exec: Some(dir.clone()),
            clock: true,
            memory: Some("/run/lampos-memory/memory.sock".into()),
            ..Default::default()
        };
        (dir, settings)
    }

    /// The first builder on #2644: past 32, `use_skill` is a core name and
    /// never the one cut, so `dance` stays reachable through it; with
    /// `LAMP_REPORTS=on` the cut takes `reports_state` before any of the
    /// lamp's own actions, and `reports_stop` stays.
    #[test]
    fn past_the_bound_use_skill_and_the_lamps_actions_stay() {
        let (dir, mut settings) = many_skills("never-cut");
        let skills = dir.join(SKILLS_DIR).join(CATALOG_FILE);
        let mut catalog: Value =
            serde_json::from_str(&std::fs::read_to_string(&skills).unwrap()).unwrap();
        catalog["core"] = json!(["dance"]);
        std::fs::write(&skills, catalog.to_string()).unwrap();
        let names =
            |tools: Vec<Tool>| -> Vec<String> { tools.into_iter().map(|tool| tool.name).collect() };
        // Two more of the lamp's own: 32 before `use_skill`.
        let lights: Vec<Value> = (0..27)
            .map(|n| json!({"name": format!("light_{n}"), "description": "A light."}))
            .collect();
        std::fs::write(dir.join(CATALOG_FILE), json!({"tools": lights}).to_string()).unwrap();
        settings.use_skill = true;
        let told = names(declared(&settings));
        assert_eq!(told.len(), lamp_gemini::MAX_TOOLS);
        assert!(
            told.iter().any(|name| name == crate::use_skill::NAME),
            "{told:?}"
        );
        assert!(!told.iter().any(|name| name == "light_26"), "{told:?}");
        assert_eq!(
            route(&settings, crate::use_skill::NAME),
            Route::UseSkill(Box::new(settings.clone()))
        );
        // Reports on: the voice's seven and twenty-five actions are 32, and
        // three skills more; the cut is `reports_state`, then the two that
        // are not core, and every action and `dance` stay.
        let lights: Vec<Value> = (0..25)
            .map(|n| json!({"name": format!("light_{n}"), "description": "A light."}))
            .collect();
        std::fs::write(dir.join(CATALOG_FILE), json!({"tools": lights}).to_string()).unwrap();
        settings.use_skill = false;
        settings.reports_stop = true;
        let told = names(declared(&settings));
        assert_eq!(told.len(), lamp_gemini::MAX_TOOLS);
        for kept in ["light_24", "dance", crate::reports_stop::NAME] {
            assert!(told.iter().any(|name| name == kept), "{kept}: {told:?}");
        }
        for cut in [
            crate::reports_stop::STATE_NAME,
            "check_my_work",
            "show_verdict",
        ] {
            assert!(!told.iter().any(|name| name == cut), "{cut}: {told:?}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A `use_skill` call with `about` is answered from the skills'
    /// records on both paths, the spoken route's and the generic one, and
    /// runs no skill: here, with no skills folder at the product's place,
    /// the lamp can't check, and never guesses; a turn nobody spoke is told
    /// nothing. Off, it is a `use_skill` call naming no skill, as before.
    #[test]
    fn a_question_about_a_skill_is_answered_through_use_skill() {
        let (dir, mut settings) = many_skills("skill-state-route");
        settings.use_skill = true;
        let call = ToolCall {
            id: "c1".into(),
            name: crate::use_skill::NAME.into(),
            args: json!({"about": "water reminder"}),
        };
        let route = route(&settings, &call.name);
        crate::skill_about::set_on_here(Some(true));
        let (whom, answer, answered) = run_spoken_call(&settings, &route, &call, 1, true, None);
        assert_eq!(whom, crate::skill_about::WHOM);
        assert!(answered);
        assert_eq!(
            answer.told,
            json!({"error": crate::skill_about::CANT_CHECK})
        );
        let (whom, (told, answered)) = run_call_with_scope(&route, &call, 2, true, None);
        assert_eq!(whom, crate::skill_about::WHOM);
        assert!(answered);
        assert_eq!(told, json!({"error": crate::skill_about::CANT_CHECK}));
        let (_, (told, _)) = run_call_with_scope(&route, &call, 3, false, None);
        assert_eq!(told, json!({"error": crate::skill_about::NOT_ASKED_ALOUD}));
        crate::skill_about::set_on_here(Some(false));
        let (whom, answer, _) = run_spoken_call(&settings, &route, &call, 4, true, None);
        crate::skill_about::set_on_here(None);
        assert_eq!(whom, crate::use_skill::NAME);
        assert!(
            answer.told["error"]
                .as_str()
                .is_some_and(|error| error.starts_with("There is no skill named that")),
            "{}",
            answer.told
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #10046: with `LAMP_MAKE_STANDING_TOLD` on and `make_skill` declared,
    /// `remember` is told a standing ask is `make_skill`'s and
    /// `make_skill` says so, on the second route's bound; with no make, or
    /// off, each is as before.
    #[test]
    fn a_standing_ask_is_told_make_skills_beside_remember_with_its_switch() {
        let settings = |make_skill: bool| Settings {
            memory: Some(PathBuf::from("/nonexistent")),
            make_skill,
            ..Settings::default()
        };
        let described = |make_skill: bool, name: &str| {
            uncut_within(
                &settings(make_skill),
                crate::second_provider::MAX_TOOLS,
                crate::second_provider::MOST_DESCRIPTION_BYTES,
            )
            .0
            .into_iter()
            .find(|tool| tool.name == name)
            .map(|tool| tool.description)
        };
        let remember = crate::remember::REMEMBER;
        let make = crate::made_skill::MAKE;
        let rule = crate::rules::KEEP_RULE;
        crate::rules::set_on_for_test(true);
        crate::skill_recurring::set_standing_here(Some(false));
        let (remember_off, make_off) = (described(true, remember), described(true, make));
        let rule_off = described(true, rule);
        crate::skill_recurring::set_standing_here(Some(true));
        let (remember_on, make_on) = (described(true, remember), described(true, make));
        let (rule_on, rule_unmade) = (described(true, rule), described(false, rule));
        let unmade = described(false, remember);
        crate::skill_recurring::set_standing_here(None);
        crate::rules::set_on_for_test(false);
        let rule_off = rule_off.unwrap();
        assert_eq!(
            rule_on.unwrap(),
            format!("{rule_off}{}", crate::skill_recurring::RULE_TOLD)
        );
        assert_eq!(rule_unmade.unwrap(), rule_off);
        let remember_off = remember_off.unwrap();
        assert_eq!(
            remember_on.unwrap(),
            format!("{remember_off}{}", crate::skill_recurring::REMEMBER_TOLD)
        );
        assert_eq!(unmade.unwrap(), remember_off);
        assert_eq!(
            make_on.unwrap(),
            format!(
                "{}{}",
                make_off.unwrap(),
                crate::skill_recurring::STANDING_TOLD
            )
        );
    }

    /// The first builder's condition on #7335: no new function. With
    /// `LAMP_SKILL_STATE_TOLD` a session's functions are the same by name
    /// and count, and its setup line is the same, as without it.
    #[test]
    fn a_question_about_a_skill_adds_no_function() {
        let (dir, mut settings) = many_skills("skill-state-told");
        settings.use_skill = true;
        settings.make_skill = true;
        let names_and_line = || {
            let tools = declared(&settings);
            let line = crate::session_tools::setup_line(&tools, &settings);
            let names: Vec<String> = tools.into_iter().map(|tool| tool.name).collect();
            (names, line)
        };
        crate::skill_about::set_on_here(Some(false));
        let off = names_and_line();
        crate::skill_about::set_on_here(Some(true));
        let on = names_and_line();
        crate::skill_about::set_on_here(None);
        assert!(
            off.0.iter().any(|name| name == crate::use_skill::NAME),
            "{off:?}"
        );
        assert_eq!(on, off);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #1668: past the 32, one skill was dropped without a word. With
    /// `use_skill` a session is given that one function for every skill,
    /// and none of the skills' own; its instruction lists them.
    #[test]
    fn with_use_skill_every_skill_is_reached_through_one_function() {
        let (dir, mut settings) = many_skills("use-skill");
        let core = core_tools(&settings).len();
        assert_eq!(core, 30);
        // Without it, Desk tutor's verdict is cut, silently but for the
        // setup line (the reviewer on #1696).
        let off = declared(&settings);
        assert_eq!(off.len(), 32);
        assert!(off.iter().any(|tool| tool.name == "check_my_work"));
        assert!(!off.iter().any(|tool| tool.name == "show_verdict"));
        let said = crate::session_tools::setup_line(&off, &settings);
        assert!(
            said.ends_with(
                "; skills not given: show_verdict (past 32: LAMP_USE_SKILL=on reaches them)"
            ),
            "{said}"
        );
        settings.use_skill = true;
        let on = declared(&settings);
        assert_eq!(on.len(), core + 1);
        let names: Vec<&str> = on.iter().map(|tool| tool.name.as_str()).collect();
        assert!(names.contains(&crate::use_skill::NAME), "{names:?}");
        assert!(!names.contains(&"dance") && !names.contains(&"check_my_work"));
        assert_eq!(
            skill_tools(&settings)
                .iter()
                .map(|tool| tool.name.as_str())
                .collect::<Vec<_>>(),
            ["dance", "check_my_work", "show_verdict"]
        );
        let said = crate::session_tools::setup_line(&on, &settings);
        assert!(said.ends_with("; 3 skills through use_skill"), "{said}");
        let (kept, left_out) = admitted(on);
        assert!(left_out.is_empty(), "{left_out:?}");
        assert_eq!(kept.len(), core + 1);
        assert_eq!(
            route(&settings, crate::use_skill::NAME),
            Route::UseSkill(Box::new(settings.clone()))
        );
        // Without the switch, use_skill is nobody's, and a catalog's
        // function of that name is never told: the name is the voice's,
        // switch or not (the reviewer on #1696).
        settings.use_skill = false;
        assert_eq!(
            route(&settings, crate::use_skill::NAME),
            Route::Executive(dir.clone())
        );
        let named: Vec<Value> = (0..25)
            .map(|n| json!({"name": format!("light_{n}"), "description": "A light."}))
            .chain([json!({"name": crate::use_skill::NAME, "description": "Not this."})])
            .collect();
        std::fs::write(dir.join(CATALOG_FILE), json!({"tools": named}).to_string()).unwrap();
        assert!(
            !declared(&settings)
                .iter()
                .any(|tool| tool.name == crate::use_skill::NAME)
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The reviewer on #1696: the worker's flag sets the switch, after the
    /// rest of the tools' flags, and leaves what follows.
    #[test]
    fn the_use_skill_flag_sets_the_switch() {
        let plain = ["rest".to_owned()];
        let (settings, rest) = take(&plain).unwrap();
        assert!(!settings.use_skill);
        assert_eq!(rest, ["rest"]);
        let mut flags = arguments(Some("on"), None, None, None, None, None);
        flags.extend(crate::use_skill::arguments(Some("on")));
        flags.push("rest".into());
        let (settings, rest) = take(&flags).unwrap();
        assert!(settings.decline && settings.use_skill);
        assert_eq!(rest, ["rest"]);
    }

    /// #1683: `reports_stop` is the voice's own, declared and routed only
    /// with its switch, taken after `use_skill`'s flag, and never a catalog's.
    #[test]
    fn stopping_reports_is_declared_and_routed_only_with_its_switch() {
        let plain = Settings::default();
        assert!(
            declared(&plain)
                .iter()
                .all(|tool| tool.name != crate::reports_stop::NAME
                    && tool.name != crate::reports_stop::STATE_NAME)
        );
        assert_eq!(route(&plain, crate::reports_stop::NAME), Route::Nobody);
        assert_eq!(
            route(&plain, crate::reports_stop::STATE_NAME),
            Route::Nobody
        );
        let mut flags = crate::use_skill::arguments(Some("on"));
        flags.extend(crate::reports_stop::arguments(Some("on")));
        flags.push("rest".into());
        let (on, rest) = take(&flags).unwrap();
        assert!(on.use_skill && on.reports_stop);
        assert_eq!(rest, ["rest"]);
        let names: Vec<String> = declared(&on).into_iter().map(|tool| tool.name).collect();
        assert!(
            names.contains(&crate::reports_stop::NAME.to_owned()),
            "{names:?}"
        );
        assert!(
            names.contains(&crate::reports_stop::STATE_NAME.to_owned()),
            "{names:?}"
        );
        assert_eq!(
            route(&on, crate::reports_stop::NAME),
            Route::ReportsStop(false)
        );
        assert_eq!(
            route(&on, crate::reports_stop::STATE_NAME),
            Route::ReportsState
        );
        assert!(voices_own(crate::reports_stop::NAME));
        assert!(voices_own(crate::reports_stop::STATE_NAME));
        // Off, the flag is never given.
        assert!(crate::reports_stop::arguments(None).is_empty());
    }

    /// 25 Oct: the second route's chat request takes the executive's
    /// functions up to its own bound, so with more of the voice's own (here
    /// reports' two and the faces') every one of the lamp's actions is still
    /// offered there; a Live session takes them up to its 32, as before.
    #[test]
    fn the_chat_route_keeps_every_action_past_lives_bound() {
        let (_dir, mut settings) = many_skills("chat-own-bound");
        settings.reports_stop = true;
        settings.who = Some("/run/lampos-eyes/who.sock".into());
        let names =
            |tools: Vec<Tool>| -> Vec<String> { tools.into_iter().map(|tool| tool.name).collect() };
        let live = names(core_tools(&settings));
        assert_eq!(live.len(), lamp_gemini::MAX_TOOLS, "{live:?}");
        assert!(!live.iter().any(|name| name == "light_24"), "{live:?}");
        let chat = names(crate::second_provider::worker::chat_tools(
            &settings,
            &[],
            false,
        ));
        assert!(
            (0..25).all(|n| chat.contains(&format!("light_{n}"))),
            "{chat:?}"
        );
        assert!(chat.len() <= crate::second_provider::MAX_TOOLS);
    }

    /// #2826: on lamp-9adf (stable 10441), with installable skills added,
    /// the chat route was past its 48 and left out `the_time`,
    /// `reports_state` and `fetch_page`. With `LAMP_USE_SKILL=on` the skills
    /// are one function however many are installed, so the chat request
    /// keeps every one of the lamp's own and the route's, under its bound,
    /// and `use_skill` still names every skill.
    #[test]
    fn with_use_skill_many_skills_leave_none_of_the_lamps_own_out() {
        let (dir, mut settings) = many_skills("use-skill-many");
        let skills = dir.join(SKILLS_DIR).join(CATALOG_FILE);
        let mut catalog: Value =
            serde_json::from_str(&std::fs::read_to_string(&skills).unwrap()).unwrap();
        let installed = catalog["tools"].as_array_mut().unwrap();
        installed.extend((0..40).map(
            |n| json!({"name": format!("installed_{n}"), "description": "An installed skill."}),
        ));
        let every_skill: Vec<String> = installed
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_owned())
            .collect();
        std::fs::write(&skills, catalog.to_string()).unwrap();
        settings.reports_stop = true;
        settings.places = true;
        let tool = |name: &str| Tool {
            name: name.into(),
            description: String::new(),
            parameters: None,
            silent: false,
        };
        let search = [
            tool(crate::second_provider::net::search::NAME),
            tool(crate::second_provider::net::search::FETCH),
        ];
        let names = |tools: &[Tool]| -> Vec<String> {
            tools.iter().map(|tool| tool.name.clone()).collect()
        };
        let own: Vec<String> = core_tools_within(
            &settings,
            crate::second_provider::MAX_TOOLS,
            crate::second_provider::MOST_DESCRIPTION_BYTES,
        )
        .iter()
        .map(|tool| tool.name.clone())
        .chain(search.iter().map(|tool| tool.name.clone()))
        .collect();
        for name in [
            THE_TIME,
            crate::reports_stop::NAME,
            crate::reports_stop::STATE_NAME,
            crate::second_provider::net::search::FETCH,
        ] {
            assert!(own.iter().any(|told| told == name), "{name}: {own:?}");
        }
        // Off: the skills' own functions put the request past 48, and the
        // cut takes the route's fetch, the time elsewhere and
        // `reports_state` first, as on lamp-9adf.
        let off = names(&crate::second_provider::worker::chat_tools(
            &settings, &search, true,
        ));
        assert_eq!(off.len(), crate::second_provider::MAX_TOOLS, "{off:?}");
        for cut in [
            crate::second_provider::net::search::FETCH,
            THE_TIME,
            crate::reports_stop::STATE_NAME,
        ] {
            assert!(!off.iter().any(|told| told == cut), "{cut}: {off:?}");
        }
        // On: one function for all 43 skills, and none of the lamp's own
        // nor the route's left out.
        settings.use_skill = true;
        let on = crate::second_provider::worker::chat_tools(&settings, &search, true);
        let told = names(&on);
        assert!(told.len() <= crate::second_provider::MAX_TOOLS, "{told:?}");
        assert_eq!(told.len(), own.len() + 2, "{told:?}");
        for name in own
            .iter()
            .map(String::as_str)
            .chain([crate::use_skill::NAME, crate::second_provider::LOOK_CALL])
        {
            assert!(told.iter().any(|told| told == name), "{name}: {told:?}");
        }
        assert!(
            told.iter().all(|name| !every_skill.contains(name)),
            "{told:?}"
        );
        let use_skill = on
            .iter()
            .find(|tool| tool.name == crate::use_skill::NAME)
            .unwrap();
        let reached: Vec<String> = every_skill
            .iter()
            .map(|skill| format!("{}:{skill}", crate::use_skill::NAME))
            .collect();
        assert_eq!(crate::use_skill::reached(use_skill), reached);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The reviewer's P3 on #1906: `LAMP_REPORTS=on` declares two more,
    /// `reports_stop` and `reports_state`, before the executive's and the
    /// skills'; past 32 the cut is `reports_state`, then the last skills'
    /// functions, and the setup line names the skills'.
    #[test]
    fn reports_add_two_functions_and_the_last_skills_are_cut_past_32() {
        let (dir, mut settings) = many_skills("reports-count");
        // Off: the voice's own five and the executive's twenty-five, and two
        // of the three skills' functions; show_verdict is past 32.
        assert_eq!(core_tools(&settings).len(), 30);
        let off: Vec<String> = declared(&settings)
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        assert_eq!(off.len(), 32);
        assert_eq!(&off[30..], ["dance", "check_my_work"]);
        // On: two more of the voice's own; the cut takes `reports_state`
        // first, then the last skill's that fitted (the first builder on
        // #2644); `reports_stop` and the executive's all stay.
        settings.reports_stop = true;
        assert_eq!(core_tools(&settings).len(), 32);
        let on = declared(&settings);
        assert_eq!(on.len(), 32);
        let names: Vec<&str> = on.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(names[5], crate::reports_stop::NAME);
        assert!(!names.contains(&crate::reports_stop::STATE_NAME));
        assert!((0..25).all(|n| names.contains(&format!("light_{n}").as_str())));
        let cut: Vec<&str> = off
            .iter()
            .map(String::as_str)
            .filter(|name| !names.contains(name))
            .collect();
        assert_eq!(cut, ["check_my_work"]);
        let said = crate::session_tools::setup_line(&on, &settings);
        assert!(
            said.ends_with(
                "; skills not given: check_my_work, show_verdict (past 32: LAMP_USE_SKILL=on reaches them)"
            ),
            "{said}"
        );
        let (kept, left_out) = admitted(on);
        assert!(left_out.is_empty(), "{left_out:?}");
        assert_eq!(kept.len(), 32);
        // With use_skill as well, it is the 33rd, and a core name: the cut
        // is `reports_state` again, and `use_skill` stays.
        settings.use_skill = true;
        let (kept, left_out) = admitted(declared(&settings));
        assert_eq!(kept.len(), 32);
        assert!(left_out.is_empty(), "{left_out:?}");
        assert!(kept.iter().any(|tool| tool.name == crate::use_skill::NAME));
        assert!(
            kept.iter()
                .all(|tool| tool.name != crate::reports_stop::STATE_NAME)
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// #1880 on the second route (`LAMP_VOICE_ROUTE=second`), whose runner
    /// is [`answer`]: `reports_state` is answered there at once, from the
    /// bus's state, as on the Live route, and only for its own call; off,
    /// it is nobody's. Asked by a text, it is answered the same.
    #[test]
    fn reports_state_is_answered_on_the_second_route_only_when_called() {
        let call = ToolCall {
            id: "c".into(),
            name: crate::reports_stop::STATE_NAME.into(),
            args: json!({}),
        };
        assert_eq!(answer(&Settings::default(), &call, 7, true), unavailable());
        let on = Settings {
            reports_stop: true,
            ..Default::default()
        };
        // Whatever the bus says now (a test of the Live worker may have put
        // its own state there): one of the state's answers, never "not
        // running" as a call nobody here runs is told.
        let told = answer(&on, &call, 7, true);
        assert_ne!(told, unavailable());
        assert!(
            told.get("say").is_some()
                || told
                    == json!({"error": "The part of me that sends reports is not running, so nothing is being sent now."}),
            "{told}"
        );
        let texted = answer_typed(&on, &call, crate::messages::REQUESTS_FROM + 1);
        assert_ne!(texted, unavailable());
    }

    /// #3748: `go_to_sleep` is declared and routed only with
    /// `LAMP_SLEEP_ASKED=on`, its flag is taken last, and it is answered at
    /// once with the line to say, or not now for a request begun while
    /// onboarding was under way, on either route.
    #[test]
    fn go_to_sleep_is_the_voices_own_and_says_its_line_or_not_now() {
        let untouched = ["--session".to_owned(), "7".to_owned()];
        let mut flags = crate::requested_audio::arguments_from_environment();
        flags.extend(crate::sleep_asked::arguments(Some("on")));
        flags.extend(untouched.clone());
        let (on, rest) = take(&flags).unwrap();
        assert!(on.sleep_asked);
        assert_eq!(rest, untouched);
        let (off, _) = take(&untouched).unwrap();
        assert!(!off.sleep_asked);
        let named = |settings: &Settings| {
            core_tools(settings)
                .iter()
                .any(|tool| tool.name == crate::sleep_asked::NAME)
        };
        assert!(named(&on) && !named(&off));
        assert!(voices_own(crate::sleep_asked::NAME));
        let call = call(crate::sleep_asked::NAME);
        assert_eq!(route(&on, &call.name), Route::Sleep);
        assert_eq!(route(&off, &call.name), Route::Nobody);
        assert_eq!(answer(&off, &call, 7, true), unavailable());
        // Asked: the line, and the route is told a sleep was asked.
        let asked = answer_inner(&on, &call, 70_001, true, None, None, true);
        assert_eq!(asked.told, crate::sleep_asked::told(false));
        assert!(asked.sleep);
        // Begun while onboarding was under way: not now, and no sleep.
        crate::sleep_asked::mark_onboarding(70_002);
        let walking = answer_inner(&on, &call, 70_002, true, None, None, true);
        assert_eq!(walking.told, crate::sleep_asked::told(true));
        assert!(!walking.sleep);
    }

    /// #6543: the seen activity functions are declared and routed only
    /// with `LAMP_SEEN_ACTIVITY=on`, their flags taken after the shutdown's,
    /// and a yes with no offer just before keeps nothing.
    #[test]
    fn the_seen_activity_yes_is_the_voices_own_and_only_the_owners() {
        let untouched = ["--session".to_owned(), "7".to_owned()];
        let mut flags = crate::without_a_tool::arguments(Some("on"));
        flags.extend(crate::seen_yes::arguments(
            Some("on"),
            Some("on"),
            Some("on"),
        ));
        flags.extend(untouched.clone());
        let (on, rest) = take(&flags).unwrap();
        assert!(on.seen_activity && on.seen_posture && on.seen_voice_offer && on.shutdown_from_app);
        assert_eq!(rest, untouched);
        let (off, _) = take(&untouched).unwrap();
        assert!(!off.seen_activity);
        for name in [
            crate::seen_yes::OFFER,
            crate::seen_yes::LOOK,
            crate::seen_yes::STOP,
        ] {
            let named =
                |settings: &Settings| core_tools(settings).iter().any(|tool| tool.name == name);
            assert!(named(&on) && !named(&off), "{name}");
            assert!(voices_own(name));
            assert_eq!(
                route(&on, name),
                Route::SeenActivity(on.seen_posture, on.seen_voice_offer)
            );
            assert_eq!(route(&off, name), Route::Nobody);
            assert_eq!(answer(&off, &call(name), 7, true), unavailable());
        }
        // A start typed, not spoken at the lamp: nothing is kept (the
        // spoken one is anyone's, `seen_yes`'s own tests, kept in a test
        // folder rather than the lamp's).
        let look = call(crate::seen_yes::LOOK);
        assert_eq!(
            answer_typed(&on, &look, crate::messages::REQUESTS_FROM + 1)["note"],
            crate::seen_yes::NOT_SPOKEN
        );
        // The offer names posture with its switch.
        let offer = call(crate::seen_yes::OFFER);
        assert_eq!(
            answer(&on, &offer, 70_102, false)["say"],
            crate::seen_yes::SEEN_DISCLOSURE_POSTURE
        );
    }

    /// The first builder on #7506: with `LAMP_SEEN_ACTIVITY=on` and the
    /// voice's own offer off (`LAMP_SEEN_VOICE_OFFER` unset, as in the
    /// product), no request is offered `offer_desk_noticing` and a call of
    /// it is nobody's, while the start (anyone's spoken ask, the owner's
    /// call on #7767) and "stop looking" are declared and routed as ever.
    #[test]
    fn with_the_voice_offer_off_no_request_is_offered_the_desk_offer() {
        let flags = crate::seen_yes::arguments(Some("on"), Some("on"), None);
        let (settings, rest) = take(&flags).unwrap();
        assert!(rest.is_empty());
        assert!(settings.seen_activity && !settings.seen_voice_offer);
        let told: Vec<String> = core_tools(&settings)
            .iter()
            .map(|tool| tool.name.clone())
            .collect();
        assert!(
            !told.iter().any(|name| name == crate::seen_yes::OFFER),
            "{told:?}"
        );
        assert_eq!(route(&settings, crate::seen_yes::OFFER), Route::Nobody);
        assert_eq!(
            answer(&settings, &call(crate::seen_yes::OFFER), 70_201, true),
            unavailable()
        );
        for name in [crate::seen_yes::LOOK, crate::seen_yes::STOP] {
            assert!(told.iter().any(|told| told == name), "{name}: {told:?}");
            assert_eq!(
                route(&settings, name),
                Route::SeenActivity(settings.seen_posture, false)
            );
        }
        // Heron on #7506: no refusal names a function the model was not
        // told (the start on a line nobody spoke, the offer's call).
        let look = answer(&settings, &call(crate::seen_yes::LOOK), 70_202, false);
        assert_eq!(look["note"], crate::seen_yes::NOT_SPOKEN);
        for (name, heard) in [
            (crate::seen_yes::OFFER, true),
            (crate::seen_yes::LOOK, false),
            (crate::seen_yes::STOP, true),
        ] {
            let refused = answer(&settings, &call(name), 70_203, heard);
            let said = refused.to_string();
            assert!(!said.contains(crate::seen_yes::OFFER), "{name}: {said}");
        }
    }

    /// The reviewer on #1706: the setup line's two notes with `use_skill`,
    /// the skills past its bound and its lines named alone or left out.
    #[test]
    fn the_setup_line_says_what_use_skill_cut() {
        let dir = directory("cut");
        std::fs::create_dir(dir.join(SKILLS_DIR)).unwrap();
        // Within the catalog's own 64 KB, and long enough that the lines fill.
        let long = "x".repeat(300);
        let skills: Vec<Value> = (0..120)
            .map(
                |n| json!({"name": format!("{n:0>48}").replacen('0', "a", 1), "description": long}),
            )
            .collect();
        std::fs::write(
            dir.join(SKILLS_DIR).join(CATALOG_FILE),
            json!({"tools": skills}).to_string(),
        )
        .unwrap();
        std::fs::write(
            dir.join(CATALOG_FILE),
            r#"{"tools":[{"name":"light_on","description":"Light."}]}"#,
        )
        .unwrap();
        let settings = Settings {
            exec: Some(dir.clone()),
            use_skill: true,
            ..Default::default()
        };
        let all = skill_tools(&settings);
        let offered = crate::use_skill::offered(&all).len();
        assert!(offered < 120);
        let said = crate::session_tools::setup_line(&declared(&settings), &settings);
        assert!(
            said.contains(&format!("; {offered} skills through use_skill")),
            "{said}"
        );
        assert!(said.contains(" (past use_skill's bound)"), "{said}");
        let cut = crate::use_skill::cut(crate::use_skill::offered(&all), &core_skills(&settings));
        assert!(!cut.named_alone.is_empty() && !cut.left_out.is_empty());
        assert!(
            said.ends_with(&format!(
                "; use_skill's lines: {} shortened, {} named alone, {} left out",
                cut.shortened.len(),
                cut.named_alone.len(),
                cut.left_out.len()
            )),
            "{said}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// #6218: a skill whose tools file gives it a `when` line
    /// (`LAMP_USE_SKILL_SUMMARY` on lamp-skills) is told that line in the
    /// instruction, its choice and yes-or-no still named, and its whole
    /// words come with its call's answer, after the note that it ran. A
    /// skill with none is told and answered as before; no `when` at all
    /// is the section as it was, byte for byte.
    #[test]
    fn a_skill_with_a_when_line_is_told_it_and_answered_with_its_words() {
        let (dir, mut settings) = many_skills("when");
        settings.use_skill = true;
        let skills = dir.join(SKILLS_DIR);
        let file = skills.join(CATALOG_FILE);
        let all = skill_tools(&settings);
        let offered = crate::use_skill::offered(&all);
        let before = crate::use_skill::section(offered, &core_skills(&settings));
        assert_eq!(
            crate::use_skill::section_told(
                offered,
                &core_skills(&settings),
                &skill_whens(&settings)
            ),
            before
        );
        let mut catalog: Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        catalog["when"] = json!({"dance": "When asked to dance; say one short line first."});
        std::fs::write(&file, catalog.to_string()).unwrap();
        let whens = skill_whens(&settings);
        let told = crate::use_skill::section_told(offered, &core_skills(&settings), &whens);
        assert!(
            told.contains("\n- dance: When asked to dance; say one short line first. Its choice is style, one of "),
            "{told}"
        );
        assert!(told.contains(". Its yes-or-no is long.\n"), "{told}");
        assert!(told.len() < before.len(), "{} {}", told.len(), before.len());
        assert!(
            crate::session_tools::told_after(&declared(&settings), &settings)
                .unwrap()
                .contains("- dance: When asked to dance;")
        );
        let served = executive(
            &skills,
            b"{\"ok\":true,\"result\":{\"next\":\"Dance.\"}}\n",
            Duration::ZERO,
        );
        let call = ToolCall {
            id: "c1".into(),
            name: crate::use_skill::NAME.into(),
            args: json!({"skill":"dance","choice":"jazz"}),
        };
        let dance = all.iter().find(|tool| tool.name == "dance").unwrap();
        let mut words = json!({});
        crate::use_skill::now(dance, &mut words);
        let words = words[crate::use_skill::NOW].as_str().unwrap().to_owned();
        assert!(
            words.starts_with("Now, as dance's own words say: dance: "),
            "{words}"
        );
        assert!(words.contains(dance.description.trim()), "{words}");
        assert_eq!(
            answer(&settings, &call, 7, true),
            json!({"next":"Dance.", crate::use_skill::RAN:
                "This call has already run dance. Do not call use_skill for dance again in this turn.",
                crate::use_skill::NOW: words})
        );
        served.join().unwrap();
        std::fs::remove_file(skills.join(CALL_SOCKET)).unwrap();
        // An error is left as it is.
        let mut refused = json!({"error":"I'm still doing that."});
        crate::use_skill::now(dance, &mut refused);
        assert_eq!(refused, json!({"error":"I'm still doing that."}));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A call of `use_skill` reaches the skill's own socket as the skill's
    /// own call, its choice and yes-or-no under the skill's own names, and
    /// the skill's answer goes to the model: on the cascade's path
    /// ([`answer`]) as on the Live worker's ([`run_call`]). One naming no
    /// skill is told so, and nobody is asked.
    #[test]
    fn a_use_skill_call_is_asked_of_its_skill_as_its_own() {
        let (dir, mut settings) = many_skills("u");
        settings.use_skill = true;
        let skills = dir.join(SKILLS_DIR);
        let served = executive(
            &skills,
            b"{\"ok\":true,\"result\":{\"next\":\"Dance.\"}}\n",
            Duration::ZERO,
        );
        let call = ToolCall {
            id: "c1".into(),
            name: crate::use_skill::NAME.into(),
            args: json!({"skill":"dance","choice":"jazz","flag":true}),
        };
        // Told the call already ran it (#2826).
        assert_eq!(
            answer(&settings, &call, 7, true),
            json!({"next":"Dance.", crate::use_skill::RAN:
                "This call has already run dance. Do not call use_skill for dance again in this turn."})
        );
        assert_eq!(
            served.join().unwrap(),
            json!({"op":"call","name":"dance","args":{"style":"jazz","long":true}})
        );
        std::fs::remove_file(skills.join(CALL_SOCKET)).unwrap();
        let served = executive(&skills, b"{\"ok\":true,\"result\":{}}\n", Duration::ZERO);
        let check = ToolCall {
            args: json!({"skill":"check_my_work"}),
            ..call.clone()
        };
        let (whom, (_, answered)) = run_call(&route(&settings, &check.name), &check, 7, true);
        assert_eq!(whom, "the executive");
        assert!(answered);
        assert_eq!(
            served.join().unwrap(),
            json!({"op":"call","name":"check_my_work","args":{}})
        );
        std::fs::remove_file(skills.join(CALL_SOCKET)).unwrap();
        // No skill of that name: told, and no socket is asked.
        let juggle = ToolCall {
            args: json!({"skill":"juggle"}),
            ..call
        };
        let told = answer(&settings, &juggle, 7, true);
        assert!(
            told["error"]
                .as_str()
                .unwrap()
                .starts_with("There is no skill named juggle."),
            "{told}"
        );
        // Told by the voice itself: the journal names use_skill, which
        // answered, not the skills (the reviewer on #1706).
        let (whom, (_, answered)) = run_call(&route(&settings, &juggle.name), &juggle, 7, true);
        assert_eq!((whom, answered), (crate::use_skill::NAME, true));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// #7448: a call starts a said start when it calls a skill whose card
    /// is a said start's ([`crate::made_skill::is_said`]), itself or through
    /// `use_skill`, with `LAMP_MADE_SKILL_SAID` on; never another skill, a
    /// question about one, or with the switch off.
    #[test]
    fn a_said_start_is_found_by_its_card_itself_or_through_use_skill() {
        let dir = schedule_directory("ssd");
        let said = format!(
            "Use it when they say they're busy{}it turns the light red.",
            crate::made_skill::SAID_TO_YOU
        );
        std::fs::write(
            dir.join(CATALOG_FILE),
            json!({"tools":[
                {"name":"written_busy_light","description":said},
                {"name":"dance","description":"Dance."}]})
            .to_string(),
        )
        .unwrap();
        let settings = Settings {
            skills: Some(dir.clone()),
            use_skill: true,
            ..Default::default()
        };
        let through = |skill: &str| json!({"skill": skill});
        crate::made_skill::set_said_here(Some(true));
        crate::skill_about::set_on_here(Some(true));
        assert!(starts_said(&settings, "written_busy_light", &json!({})));
        assert!(starts_said(
            &settings,
            crate::use_skill::NAME,
            &through("written_busy_light")
        ));
        assert!(!starts_said(&settings, "dance", &json!({})));
        assert!(!starts_said(
            &settings,
            crate::use_skill::NAME,
            &through("dance")
        ));
        assert!(!starts_said(
            &settings,
            crate::use_skill::NAME,
            &json!({"skill": "written_busy_light", crate::skill_about::ABOUT: "state"})
        ));
        assert!(!starts_said(&settings, crate::use_skill::NAME, &json!({})));
        crate::made_skill::set_said_here(Some(false));
        assert!(!starts_said(&settings, "written_busy_light", &json!({})));
        crate::made_skill::set_said_here(None);
        crate::skill_about::set_on_here(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A reader's P2 on #5505: a search skill (look-for-things' `[search]`,
    /// its tools file's `searches`) is several calls in one turn, each look
    /// told to call again with the next place, so its answer through
    /// `use_skill` carries no "already ran" note, and a second look in the
    /// same request runs: on the cascade's path ([`answer`]) as on the Live
    /// worker's ([`run_call`]). `dance`, with no search, is still told it
    /// ran; lamp-skills' refusal of a run under way is not.
    #[test]
    fn a_search_skill_through_use_skill_is_not_told_it_already_ran() {
        let dir = schedule_directory("ls");
        std::fs::write(
            dir.join(CATALOG_FILE),
            json!({"tools":[
                {"name":"look_for","description":"Look for a thing.",
                 "parameters":{"type":"object","properties":{
                    "place":{"type":"string","enum":["desk","left","right","far_left","far_right","found"],"description":"Where to look."}}}},
                {"name":"dance","description":"Dance."}],
              "searches":{"look_for":{"note":"Not found yet? Call look_for with the next place.",
                "walk":["left","right","far_left","far_right","desk"],
                "looked":{"desk":"at the desk","left":"to the left"},"default":"desk"}}})
            .to_string(),
        )
        .unwrap();
        let settings = Settings {
            skills: Some(dir.clone()),
            use_skill: true,
            ..Default::default()
        };
        let look = |place: &str| ToolCall {
            id: "c1".into(),
            name: crate::use_skill::NAME.into(),
            args: json!({"skill":"look_for","choice":place}),
        };
        let next: &'static [u8] = b"{\"ok\":true,\"result\":{\"look\":true,\"next\":\"If not, call look_for once more with the next place.\"}}\n";
        // The first look, at the desk: no note.
        let served = executive(&dir, next, Duration::ZERO);
        let told = answer(&settings, &look("desk"), 7, true);
        assert_eq!(
            told["next"],
            "If not, call look_for once more with the next place."
        );
        assert!(told.get(crate::use_skill::RAN).is_none(), "{told}");
        assert_eq!(
            served.join().unwrap(),
            json!({"op":"call","name":"look_for","args":{"place":"desk"}})
        );
        std::fs::remove_file(dir.join(CALL_SOCKET)).unwrap();
        // The second, to the left, in the same request: it runs, no note.
        let served = executive(&dir, next, Duration::ZERO);
        let left = look("left");
        let (whom, (told, answered)) = run_call(&route(&settings, &left.name), &left, 7, true);
        assert_eq!((whom, answered), ("the executive", true));
        assert!(told.get(crate::use_skill::RAN).is_none(), "{told}");
        assert_eq!(
            served.join().unwrap(),
            json!({"op":"call","name":"look_for","args":{"place":"left"}})
        );
        std::fs::remove_file(dir.join(CALL_SOCKET)).unwrap();
        // Dance has no search: still told it ran.
        let dance = ToolCall {
            args: json!({"skill":"dance"}),
            ..look("desk")
        };
        let served = executive(
            &dir,
            b"{\"ok\":true,\"result\":{\"next\":\"Dance.\"}}\n",
            Duration::ZERO,
        );
        assert_eq!(
            answer(&settings, &dance, 7, true),
            json!({"next":"Dance.", crate::use_skill::RAN:
                "This call has already run dance. Do not call use_skill for dance again in this turn."})
        );
        served.join().unwrap();
        std::fs::remove_file(dir.join(CALL_SOCKET)).unwrap();
        // lamp-skills' refusal while its run is under way, as its socket
        // writes it: no note on it.
        let served = executive(
            &dir,
            b"{\"ok\":false,\"error\":\"I'm still doing that.\"}\n",
            Duration::ZERO,
        );
        let (_, (told, answered)) = run_call(&route(&settings, &dance.name), &dance, 7, true);
        assert!(answered);
        assert_eq!(told, json!({"error": "I'm still doing that."}));
        served.join().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// #1668's cost on the host: a call through `use_skill` against the
    /// same call made itself, each answered by a stub skill on its socket,
    /// medians of 300. What it adds in the voice, not the model's turn.
    #[test]
    #[ignore = "host-only timing probe; run alone with --ignored --exact --nocapture"]
    fn use_skill_cost() {
        use std::io::{BufRead, Write};
        let (dir, mut settings) = many_skills("c");
        settings.use_skill = true;
        let listener = UnixListener::bind(dir.join(SKILLS_DIR).join(CALL_SOCKET)).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut line = String::new();
                std::io::BufReader::new(&stream)
                    .read_line(&mut line)
                    .unwrap();
                (&stream)
                    .write_all(b"{\"ok\":true,\"result\":{}}\n")
                    .unwrap();
            }
        });
        let median = |call: &ToolCall| {
            let mut took: Vec<Duration> = (0..300)
                .map(|_| {
                    let began = Instant::now();
                    let _ = answer(&settings, call, 1, true);
                    began.elapsed()
                })
                .collect();
            took.sort();
            took[150]
        };
        let itself = ToolCall {
            id: String::new(),
            name: "dance".into(),
            args: json!({"style":"jazz"}),
        };
        let through = ToolCall {
            id: String::new(),
            name: crate::use_skill::NAME.into(),
            args: json!({"skill":"dance","choice":"jazz"}),
        };
        let (a, b) = (median(&itself), median(&through));
        println!("use_skill_cost: itself {a:?}, through use_skill {b:?}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// #1673 (the first builder, 19 Oct): a text never runs a skill that asks
    /// for the body, by its own name or through `use_skill`, and its socket
    /// is never asked. A text runs one that doesn't, and a spoken call runs
    /// the moving one as before, with requested audio switched off or on.
    #[test]
    fn a_searchs_note_and_walk_are_read_from_the_tools_file() {
        let dir = directory("sw");
        let own = dir.join("own");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(
            own.join(CATALOG_FILE),
            r#"{"tools":[{"name":"look_for","description":"Look."}],
            "searches":{"look_for":{"note":"Look on.","walk":["left","desk"],
            "looked":{"left":"to the left","desk":"at the desk"},"default":"desk"}}}"#,
        )
        .unwrap();
        let settings = Settings {
            skills: Some(own),
            ..Default::default()
        };
        let walk = search_walk(&settings, "look_for").unwrap();
        assert_eq!(walk.note, "Look on.");
        assert_eq!(walk.walk, ["left", "desk"]);
        assert_eq!(walk.looked["left"], "to the left");
        assert_eq!(walk.default.as_deref(), Some("desk"));
        // A tool with no search, or an older file, gives none.
        assert_eq!(search_walk(&settings, "glow"), None);
        assert_eq!(search_walk(&Settings::default(), "look_for"), None);
    }

    #[test]
    fn a_text_never_runs_a_skill_that_moves_the_body() {
        for requested_audio in [false, true] {
            // Short names: a socket's whole path has to fit in 103 bytes.
            let dir = directory("mv");
            let own = dir.join("own");
            std::fs::create_dir_all(&own).unwrap();
            std::fs::write(
                own.join(CATALOG_FILE),
                r#"{"tools":[{"name":"dance","description":"Dance."},
            {"name":"glow","description":"Glow."}],"body":["dance"]}"#,
            )
            .unwrap();
            let mut settings = Settings {
                skills: Some(own.clone()),
                requested_audio,
                ..Default::default()
            };
            assert_eq!(
                moving_skills(&settings),
                std::collections::BTreeSet::from(["dance".to_owned()])
            );
            let named = |name: &str| ToolCall {
                id: "c".into(),
                name: name.into(),
                args: json!({}),
            };
            let text = crate::messages::REQUESTS_FROM + 1;
            let refused = json!({"error": MOVES_ONLY_AT_THE_LAMP});
            // The skills' socket answers one call: the first that reaches it.
            let served = executive(
                &own,
                b"{\"ok\":true,\"result\":{\"next\":\"Done.\"}}\n",
                Duration::ZERO,
            );
            assert_eq!(answer_typed(&settings, &named("dance"), text), refused);
            assert_eq!(
                answer_typed(&settings, &named("glow"), text),
                json!({"next":"Done."})
            );
            assert_eq!(served.join().unwrap()["name"], "glow");
            settings.use_skill = true;
            let through = ToolCall {
                id: "c".into(),
                name: crate::use_skill::NAME.into(),
                args: json!({"skill":"dance"}),
            };
            // Keep the same live peer for the wrapped refusal and subsequent
            // spoken call: only the latter may consume its one socket request.
            std::fs::remove_file(own.join(CALL_SOCKET)).unwrap();
            let served = executive(
                &own,
                b"{\"ok\":true,\"result\":{\"next\":\"Done.\"}}\n",
                Duration::ZERO,
            );
            assert_eq!(answer_typed(&settings, &through, text), refused);
            let mut context = audio_context();
            context.call_id = through.id.clone();
            // Told the call already ran it (#2826).
            let done = json!({"next":"Done.", crate::use_skill::RAN:
                "This call has already run dance. Do not call use_skill for dance again in this turn."});
            if requested_audio {
                let answer = answer_spoken(&settings, &through, &context);
                assert_eq!(answer.told, done);
                assert!(answer.requested_audio.is_none());
            } else {
                assert_eq!(answer(&settings, &through, 9, true), done);
            }
            let asked = served.join().unwrap();
            assert_eq!(asked["name"], "dance");
            assert_eq!(
                asked.get("requested_audio_context"),
                requested_audio.then(|| json!(&context)).as_ref()
            );
            // An older tools file names none.
            std::fs::write(
                own.join(CATALOG_FILE),
                r#"{"tools":[{"name":"dance","description":"Dance."}]}"#,
            )
            .unwrap();
            assert!(moving_skills(&settings).is_empty());
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    /// #1696 with #1656: a `use_skill` call to a skill in the skills' own
    /// folder reaches that folder's socket, as one in the old folder does.
    #[test]
    fn a_use_skill_call_reaches_a_skill_in_the_own_folder() {
        // Short names: a socket's whole path has to fit in 103 bytes.
        let dir = directory("uo");
        let own = dir.join("own");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(
            own.join(CATALOG_FILE),
            r#"{"tools":[{"name":"dance","description":"Dance."}]}"#,
        )
        .unwrap();
        let settings = Settings {
            skills: Some(own.clone()),
            use_skill: true,
            ..Default::default()
        };
        let served = executive(
            &own,
            b"{\"ok\":true,\"result\":{\"next\":\"Dance.\"}}\n",
            Duration::ZERO,
        );
        let call = ToolCall {
            id: "c1".into(),
            name: crate::use_skill::NAME.into(),
            args: json!({"skill":"dance"}),
        };
        assert_eq!(answer(&settings, &call, 7, true)["next"], "Dance.");
        assert_eq!(
            served.join().unwrap(),
            json!({"op":"call","name":"dance","args":{}})
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The skills' own folder (`--skills-dir`), outside the executive's,
    /// which systemd removes with it (lamp-4ace, 19 Oct 04:33): read and
    /// called after the executive's, before the old one inside it, which is
    /// still read for one release; a name the own folder gives is its.
    #[test]
    fn the_skills_own_folder_is_read_and_called_before_the_old_one() {
        // Short names: a socket's whole path has to fit in 103 bytes.
        let dir = directory("own");
        let own = dir.join("own");
        let exec = dir.join("actions");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::create_dir_all(exec.join(SKILLS_DIR)).unwrap();
        std::fs::write(
            exec.join(CATALOG_FILE),
            r#"{"tools":[{"name":"light_on","description":"Turn the light on."}]}"#,
        )
        .unwrap();
        std::fs::write(
            own.join(CATALOG_FILE),
            r#"{"tools":[{"name":"dance","description":"Dance."},
            {"name":"light_on","description":"A name the executive has."}]}"#,
        )
        .unwrap();
        std::fs::write(
            exec.join(SKILLS_DIR).join(CATALOG_FILE),
            r#"{"tools":[{"name":"dance","description":"An older skills' dance."},
            {"name":"check_my_work","description":"Only in the old folder."}]}"#,
        )
        .unwrap();
        let settings = Settings {
            exec: Some(exec.clone()),
            skills: Some(own.clone()),
            ..Default::default()
        };
        let told: Vec<(String, String)> = declared(&settings)
            .into_iter()
            .map(|tool| (tool.name, tool.description))
            .collect();
        assert_eq!(
            told,
            [
                ("light_on".into(), "Turn the light on.".into()),
                ("dance".into(), "Dance.".into()),
                ("check_my_work".into(), "Only in the old folder.".into()),
            ]
        );
        assert_eq!(route(&settings, "dance"), Route::Executive(own.clone()));
        assert_eq!(
            route(&settings, "check_my_work"),
            Route::Executive(exec.join(SKILLS_DIR))
        );
        assert_eq!(route(&settings, "light_on"), Route::Executive(exec.clone()));
        assert!(is_skills(&settings, &route(&settings, "dance")));
        assert!(is_skills(&settings, &route(&settings, "check_my_work")));
        assert!(!is_skills(&settings, &route(&settings, "light_on")));
        // Their own folder live (its socket there): the old one, with the
        // catalog an older lamp-skills left and its dead socket, is not read
        // (the reviewer on #1656); a call of a name only it gave goes to the
        // executive, which refuses it.
        let live = std::os::unix::net::UnixListener::bind(own.join(CALL_SOCKET)).unwrap();
        let names: Vec<String> = declared(&settings)
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        assert_eq!(names, ["light_on", "dance"]);
        assert_eq!(
            route(&settings, "check_my_work"),
            Route::Executive(exec.clone())
        );
        assert!(is_skills(
            &settings,
            &Route::Executive(exec.join(SKILLS_DIR))
        ));
        drop(live);
        // The skills alone, with no executive: read and called all the same.
        let alone = Settings {
            skills: Some(own.clone()),
            ..Default::default()
        };
        let names: Vec<String> = declared(&alone).into_iter().map(|tool| tool.name).collect();
        assert_eq!(names, ["dance", "light_on"]);
        assert_eq!(route(&alone, "dance"), Route::Executive(own.clone()));
        assert_eq!(route(&alone, "volume_up"), Route::Nobody);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_executive_is_asked_in_one_line_and_its_result_or_its_words_go_to_the_model() {
        let dir = directory("ask");
        let served = executive(
            &dir,
            b"{\"ok\":true,\"result\":{\"light\":\"blue\"}}\n",
            Duration::ZERO,
        );
        let (told, answered) = ask(&dir, &call("light_colour"), ASK_DEADLINE);
        assert_eq!(told, json!({"light":"blue"}));
        assert!(answered);
        assert_eq!(
            served.join().unwrap(),
            json!({"op":"call","name":"light_colour","args":{"colour":"blue"}})
        );
        std::fs::remove_file(dir.join(CALL_SOCKET)).unwrap();

        let served = executive(
            &dir,
            b"{\"ok\":false,\"error\":\"The light is already at its brightest.\"}\n",
            Duration::ZERO,
        );
        let (told, answered) = ask(&dir, &call("light_brighter"), ASK_DEADLINE);
        assert_eq!(
            told,
            json!({"error":"The light is already at its brightest."})
        );
        assert!(answered);
        served.join().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The executive gone, late, cut off or talking nonsense: the model is
    /// told in words it can say, inside the deadline, and nothing else
    /// happens to the voice.
    #[test]
    fn an_executive_that_is_gone_late_or_unreadable_costs_one_deadline_and_an_honest_answer() {
        let dir = directory("gone");
        // No socket at all.
        let started = Instant::now();
        assert_eq!(
            ask(&dir, &call("light_on"), ASK_DEADLINE),
            (unavailable(), false)
        );
        assert!(started.elapsed() < Duration::from_millis(500));
        // A socket file nobody listens on.
        drop(UnixListener::bind(dir.join(CALL_SOCKET)).unwrap());
        assert_eq!(
            ask(&dir, &call("light_on"), ASK_DEADLINE),
            (unavailable(), false)
        );
        std::fs::remove_file(dir.join(CALL_SOCKET)).unwrap();
        // One that answers after the deadline.
        let deadline = Duration::from_millis(200);
        let served = executive(
            &dir,
            b"{\"ok\":true,\"result\":{}}\n",
            Duration::from_millis(600),
        );
        let started = Instant::now();
        assert_eq!(
            ask(&dir, &call("light_on"), deadline),
            (unavailable(), false)
        );
        let waited = started.elapsed();
        assert!(
            waited >= deadline && waited < Duration::from_millis(500),
            "{waited:?}"
        );
        served.join().unwrap();
        std::fs::remove_file(dir.join(CALL_SOCKET)).unwrap();
        // An answer larger than a session will carry to the model.
        let large: &'static [u8] = Box::leak(
            format!(
                "{{\"ok\":true,\"result\":{{\"pad\":\"{}\"}}}}\n",
                "p".repeat(lamp_gemini::MAX_TOOL_JSON_BYTES)
            )
            .into_bytes()
            .into_boxed_slice(),
        );
        let served = executive(&dir, large, Duration::ZERO);
        assert_eq!(
            ask(&dir, &call("light_on"), ASK_DEADLINE),
            (unavailable(), false)
        );
        served.join().unwrap();
        std::fs::remove_file(dir.join(CALL_SOCKET)).unwrap();
        // One that hangs up without a whole line, and three that answer
        // something that is not an answer.
        for nonsense in [
            b"{\"ok\":true".as_slice(),
            b"hello\n".as_slice(),
            b"{\"result\":{}}\n".as_slice(),
            b"{\"ok\":false}\n".as_slice(),
        ] {
            let served = executive(&dir, nonsense, Duration::ZERO);
            assert_eq!(
                ask(&dir, &call("light_on"), ASK_DEADLINE),
                (unavailable(), false),
                "{}",
                String::from_utf8_lossy(nonsense)
            );
            served.join().unwrap();
            std::fs::remove_file(dir.join(CALL_SOCKET)).unwrap();
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// One `remember` answered through the memory's route for a line
    /// admitted as `admitted` with a late look at `cache`, `fill` run on the
    /// way: what the memory was asked.
    fn kept_by_late_look(
        name: &str,
        cache: std::sync::Arc<crate::memory_scope::FaceCache>,
        fill: impl FnOnce() + Send + 'static,
    ) -> Value {
        let socket =
            std::env::temp_dir().join(format!("keep-late-{name}-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket).unwrap();
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            stream.write_all(b"{\"ok\":true,\"id\":1}\n").unwrap();
            serde_json::from_str::<Value>(&line).unwrap()
        });
        let request = 2_807;
        let owner = crate::memory_scope::RequestScope::looking_later(
            crate::memory_scope::RequestKey {
                worker: lamp_turn_owner::BootId::new([0x28; 16]).unwrap(),
                session: 1,
                request,
            },
            cache.snapshot(std::time::Instant::now()),
            cache,
        );
        fill();
        // The line ends now: its keeper is the known face named by then
        // plus `KEEPER_WAIT`, as the second voice records it.
        let lease = owner.lease();
        lease.record_keeper(lease.face_at_end(std::time::Instant::now()));
        let settings = Settings {
            memory: Some(socket.clone()),
            ..Default::default()
        };
        let call = ToolCall {
            id: "k1".into(),
            name: crate::remember::REMEMBER.into(),
            args: json!({"text":"Her sister's wedding is this Saturday."}),
        };
        let told = answer_scoped(&settings, &call, request, false, &owner.lease());
        assert_eq!(told["remembered"], true, "{told}");
        let asked = served.join().unwrap();
        std::fs::remove_file(socket).unwrap();
        asked
    }

    /// #2807 on lamp-c0a4: right after a voice restart, a face just
    /// remembered said a dated event in the session's first line, which was
    /// admitted before the eyes named them, as the room's; its keep went to
    /// `everyone`. The keep now goes to the face the eyes name by the line's
    /// end, or within 300 ms past it, never the room.
    #[test]
    fn the_restarts_first_line_from_a_remembered_face_is_kept_as_theirs() {
        let ann = crate::remember::person_id("Ann");
        let face = |name: &str| {
            let path =
                std::env::temp_dir().join(format!("keep-late-face-{name}-{}", std::process::id()));
            std::fs::write(&path, "Ann").unwrap();
            let seen = crate::known_faces::FaceObservation::read(&path);
            std::fs::remove_file(path).unwrap();
            seen
        };
        // Named between the line's start and its end.
        let cache = std::sync::Arc::new(crate::memory_scope::FaceCache::default());
        let filled = cache.clone();
        let seen = face("before");
        let asked = kept_by_late_look("before", cache, move || {
            filled.replace(filled.begin_refresh(), seen);
        });
        assert_eq!(asked["person"], json!(ann), "{asked}");
        // Named only within the wait past the line's end.
        let cache = std::sync::Arc::new(crate::memory_scope::FaceCache::default());
        let filled = cache.clone();
        let seen = face("during");
        let asked = kept_by_late_look("during", cache, move || {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(80));
                filled.replace(filled.begin_refresh(), seen);
            });
        });
        assert_eq!(asked["person"], json!(ann), "{asked}");
    }

    /// `LAMP_PERSON_SCOPE_ONE_FACE` (option 2 of reviewer-three's P1 on
    /// #4584): on a line Ann's only by her face the one face in view, her
    /// `remember` is asked in her scope; a recall is asked in the room's,
    /// never hers. A forget is asked of no memory, hers or the room's
    /// (#5627; `a_named_forget_on_a_one_face_line_forgets_nothing`).
    #[test]
    fn a_one_face_lines_keep_is_theirs_and_its_recall_and_last_forget_the_rooms() {
        let ann = crate::remember::person_id("Ann");
        for (at, (name, args, reply, person)) in [
            (
                crate::remember::REMEMBER,
                json!({"text":"Flying to Tokyo next week."}),
                "{\"ok\":true,\"id\":1}\n",
                Some(ann.clone()),
            ),
            (
                crate::remember::RECALL,
                json!({"query":"doctor"}),
                "{\"ok\":true,\"items\":[]}\n",
                None,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let socket =
                std::env::temp_dir().join(format!("one-face-{at}-{}.sock", std::process::id()));
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).unwrap();
            let served = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                stream.write_all(reply.as_bytes()).unwrap();
                serde_json::from_str::<Value>(&line).unwrap()
            });
            let request = 4_584 + at as u64;
            let owner = crate::memory_scope::RequestScope::new(
                crate::memory_scope::RequestKey {
                    worker: lamp_turn_owner::BootId::new([0x45; 16]).unwrap(),
                    session: 1,
                    request,
                },
                crate::memory_scope::ScopeSnapshot::of("Ann"),
            );
            let lease = owner.lease();
            assert!(lease.take_by_one_face());
            let settings = Settings {
                memory: Some(socket.clone()),
                ..Default::default()
            };
            let call = ToolCall {
                id: "o1".into(),
                name: name.into(),
                args,
            };
            answer_scoped(&settings, &call, request, false, &lease);
            let asked = served.join().unwrap();
            std::fs::remove_file(socket).unwrap();
            assert_eq!(
                asked.get("person").and_then(Value::as_str),
                person.as_deref(),
                "{name}: {asked}"
            );
        }
    }

    /// Thirteen's P2 on #5022: a forget that would run as `forget_last` (a
    /// bare "forget that", or any forget on the legacy memory) takes the
    /// scope's last kept thing; after the room's recall on a one-face line
    /// that would be Ann's while the lamp meant the room's. On her one-face
    /// line no forget runs at all, bare or by which (#5608, #5627); with no
    /// known face taken, or the line narrowed after, it is the room's.
    #[test]
    fn a_one_face_last_forget_is_the_rooms_and_never_hers() {
        let forget_with =
            |at: u64, args: Value, replies: &'static [&'static str], take: bool, narrow: bool| {
                let socket = std::env::temp_dir()
                    .join(format!("one-face-forget-{at}-{}.sock", std::process::id()));
                let _ = std::fs::remove_file(&socket);
                let listener = UnixListener::bind(&socket).unwrap();
                let served = std::thread::spawn(move || {
                    replies
                        .iter()
                        .map(|reply| {
                            let (mut stream, _) = listener.accept().unwrap();
                            let mut line = String::new();
                            BufReader::new(stream.try_clone().unwrap())
                                .read_line(&mut line)
                                .unwrap();
                            stream.write_all(reply.as_bytes()).unwrap();
                            serde_json::from_str::<Value>(&line).unwrap()["person"]
                                .as_str()
                                .map(str::to_owned)
                        })
                        .collect::<Vec<_>>()
                });
                let request = 9_699 + at;
                let owner = crate::memory_scope::RequestScope::new(
                    crate::memory_scope::RequestKey {
                        worker: lamp_turn_owner::BootId::new([0x96; 16]).unwrap(),
                        session: 1,
                        request,
                    },
                    if take {
                        crate::memory_scope::ScopeSnapshot::of("Ann")
                    } else {
                        crate::memory_scope::ScopeSnapshot::room()
                    },
                );
                let lease = owner.lease();
                assert_eq!(lease.take_by_one_face(), take);
                if narrow {
                    lease.narrow_to_room();
                }
                let settings = Settings {
                    memory: Some(socket.clone()),
                    ..Default::default()
                };
                let call = ToolCall {
                    id: "f1".into(),
                    name: crate::remember::FORGET.into(),
                    args,
                };
                let told = answer_scoped(&settings, &call, request, false, &lease);
                let asked = served.join().unwrap();
                std::fs::remove_file(socket).unwrap();
                (asked, told)
            };
        const ONE: &str = "{\"ok\":true,\"removed\":1}\n";
        // A bare "forget that" on her one-face line is asked of no memory,
        // hers or the room's: nothing saw the mouth say it, and the room's
        // `forget_last` would take another thing (#5608). It asks which.
        let (asked, told) = forget_with(0, json!({}), &[], true, false);
        assert!(asked.is_empty(), "{told}");
        assert_eq!(told["forgotten"], json!(false), "{told}");
        assert_eq!(told["note"], json!(ONE_FACE_BARE_FORGET), "{told}");
        // By which on her one-face line: asked of no memory either. On the
        // legacy memory it ran as the room's `forget_last`, taking the
        // room's newest kept thing (#5627).
        let (asked, told) = forget_with(2, json!({"source_id": 3}), &[], true, false);
        assert!(asked.is_empty(), "{told}");
        assert_eq!(told["forgotten"], json!(false), "{told}");
        assert_eq!(told["note"], json!(ONE_FACE_NAMED_FORGET), "{told}");
        for (at, args, take, narrow) in [
            // No known face taken (a second face, or nobody known).
            (3, json!({"source_id": 3}), false, false),
            // Another voice narrowed it after.
            (4, json!({"source_id": 3}), true, true),
        ] {
            let (asked, told) = forget_with(at, args, &[ONE], take, narrow);
            assert_eq!(asked, [None], "{at}: {told}");
        }
    }

    /// Stock 10538 on lamp-06c1 (6 Nov, S1 req 261/262, C88): Olivia's face
    /// the one face in view, "remember that my umbrella is yellow" kept in
    /// her scope by the one-face rule, then her next line "forget that" ran
    /// as the room's `forget_last`: the umbrella stayed, and the room's
    /// newest kept thing (the Wi-Fi name) was removed instead. Forgetting
    /// needs the mouth seen speaking (the memory owner, 16:49 on #5385), so
    /// a bare forget on a one-face line is asked of no memory, hers or the
    /// room's: right after her plain new keep the lamp says it will forget
    /// it when it sees her say it, and otherwise it asks which (Jarvis's P2 2
    /// on #5608). A line admitted as the room's and named late is the same
    /// (Jarvis's P2 1), and a forget by what ends the mark (his P3).
    #[test]
    fn a_bare_forget_on_a_one_face_line_forgets_nothing() {
        let ann = crate::remember::person_id("Ann");
        let key = |at: u64, offset: u64| crate::memory_scope::RequestKey {
            worker: lamp_turn_owner::BootId::new([0x88; 16]).unwrap(),
            session: 1,
            request: 10_538_000 + at * 10 + offset,
        };
        // `kept`: the keep at offset 0 is run (the 06c1 case), or, to leave
        // the shared thread's few kept-for marks to the other tests, only
        // its mark is set as a one-face keep sets it. A step's `who` is the
        // one face its line was taken for; "late:" a line admitted as the
        // room's whose face was named late. An empty reply: that step must
        // never reach the memory. Gives whose scope each call that reached
        // the memory was asked in, and each forget's note.
        let run =
            |at: u64,
             kept: bool,
             steps: &[(u64, &'static str, Value, &'static str, &'static str)]| {
                let socket = std::env::temp_dir()
                    .join(format!("one-face-just-{at}-{}.sock", std::process::id()));
                let _ = std::fs::remove_file(&socket);
                let listener = UnixListener::bind(&socket).unwrap();
                let replies: Vec<&'static str> = steps
                    .iter()
                    .map(|step| step.3)
                    .filter(|reply| !reply.is_empty())
                    .collect();
                let served = std::thread::spawn(move || {
                    replies
                        .into_iter()
                        .map(|reply| {
                            let (mut stream, _) = listener.accept().unwrap();
                            let mut line = String::new();
                            BufReader::new(stream.try_clone().unwrap())
                                .read_line(&mut line)
                                .unwrap();
                            stream.write_all(reply.as_bytes()).unwrap();
                            serde_json::from_str::<Value>(&line).unwrap()
                        })
                        .collect::<Vec<_>>()
                });
                let settings = Settings {
                    memory: Some(socket.clone()),
                    ..Default::default()
                };
                if !kept {
                    one_face_kept(key(at, 0), ann.clone(), None);
                }
                let mut notes = Vec::new();
                for (offset, name, args, _, who) in steps {
                    let request = key(at, *offset);
                    let late = who.strip_prefix("late:");
                    let owner = crate::memory_scope::RequestScope::new(
                        request,
                        match late {
                            Some(_) => crate::memory_scope::ScopeSnapshot::room(),
                            None => crate::memory_scope::ScopeSnapshot::of(who),
                        },
                    );
                    let lease = owner.lease();
                    match late {
                        Some(late) => {
                            assert!(lease.keep_for_one_face(&crate::remember::person_id(late)))
                        }
                        None => assert!(lease.take_by_one_face()),
                    }
                    let call = ToolCall {
                        id: "j1".into(),
                        name: (*name).into(),
                        args: args.clone(),
                    };
                    let told = answer_scoped(&settings, &call, request.request, false, &lease);
                    if let Some(note) = told["note"]
                        .as_str()
                        .filter(|note| [ONE_FACE_JUST_KEPT, ONE_FACE_BARE_FORGET].contains(note))
                    {
                        assert_eq!(told["forgotten"], json!(false), "{told}");
                        notes.push(note.to_owned());
                    }
                }
                let asked = served.join().unwrap();
                std::fs::remove_file(socket).unwrap();
                let asked = asked
                    .iter()
                    .map(|asked| {
                        asked
                            .get("person")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                    })
                    .collect::<Vec<_>>();
                (asked, notes)
            };
        const KEPT: &str = "{\"ok\":true,\"id\":9}\n";
        const NONE: &str = "{\"ok\":true,\"items\":[]}\n";
        let keep = |reply| {
            (
                0,
                crate::remember::REMEMBER,
                json!({"text":"my umbrella is yellow"}),
                reply,
                "Ann",
            )
        };
        let bare = |offset, who| (offset, crate::remember::FORGET, json!({}), "", who);
        let just = || ONE_FACE_JUST_KEPT.to_owned();
        let which = || ONE_FACE_BARE_FORGET.to_owned();
        // The 06c1 case: keep, then "forget that" on the next line.
        assert_eq!(
            run(0, true, &[keep(KEPT), bare(1, "Ann")]),
            (vec![Some(ann.clone())], vec![just()]),
            "nothing forgotten, theirs or the room's"
        );
        // Taken once: a second bare forget asks which.
        assert_eq!(
            run(1, false, &[bare(1, "Ann"), bare(2, "Ann")]),
            (vec![], vec![just(), which()])
        );
        // A line between, another person, or a recall first: it asks which.
        assert_eq!(run(2, false, &[bare(2, "Ann")]), (vec![], vec![which()]));
        assert_eq!(run(3, false, &[bare(1, "Bob")]), (vec![], vec![which()]));
        assert_eq!(
            run(
                4,
                false,
                &[
                    (
                        1,
                        crate::remember::RECALL,
                        json!({"query":"wifi"}),
                        NONE,
                        "Ann"
                    ),
                    bare(1, "Ann"),
                ]
            ),
            (vec![None], vec![which()])
        );
        // A keep the store had (`existing`) or a correction (`replaced`) is
        // not marked (Thirteen's P2 on #5608): it asks which.
        for (at, reply) in [
            (5, "{\"ok\":true,\"id\":9,\"existing\":true}\n"),
            (6, "{\"ok\":true,\"id\":9,\"replaced\":3}\n"),
        ] {
            assert_eq!(
                run(at, true, &[keep(reply), bare(1, "Ann")]),
                (vec![Some(ann.clone())], vec![which()]),
                "{reply}"
            );
        }
        // An unrecognised voice, its line the room's and her face named late
        // (Jarvis's P2 1): "forget that" forgets nothing.
        assert_eq!(
            run(8, false, &[bare(1, "late:Ann")]),
            (vec![], vec![just()])
        );
        // A forget by what on the line ends the mark (Jarvis's P3). Last:
        // it is refused, with the mouth unseen (#5627), and carries nothing
        // (Jarvis's P3 on #5666), so a bare forget after it on the same line
        // is never that subject and never "the keep just made": it asks
        // which. Neither reaches the memory.
        assert_eq!(
            run(
                7,
                false,
                &[
                    (
                        1,
                        crate::remember::FORGET,
                        json!({"about":"umbrella"}),
                        "",
                        "Ann"
                    ),
                    (1, crate::remember::FORGET, json!({}), "", "Ann"),
                ]
            ),
            (vec![], vec![which()])
        );
        let marked = {
            let kept = ONE_FACE_KEPT.lock().unwrap();
            kept.iter().any(|(at, ..)| same_session(at, &key(7, 1)))
        };
        assert!(!marked, "the mark is gone");
    }

    /// #5627 (from Thirteen's read of #5608): a forget that names what
    /// (`about`) or which (`source_id`) on a line someone's only by the
    /// one-face rule, mouth unseen, is asked of no memory with only
    /// `LAMP_PERSON_SCOPE_ONE_FACE` on: one known face counts for saving
    /// and recall, never for forgetting, until the mouth is seen (the memory
    /// owner, 16:49 on #5385). The same for a room's line whose face was
    /// named late by the rule. A person's own line, the mouth seen, still
    /// forgets in their scope.
    /// #5627, Thirteen's P3 on #6673: the forget by id a one-face line's
    /// person agreed to runs in their scope, by that id alone. If the line
    /// is narrowed before it runs (another face or voice), nothing reaches
    /// the memory: it is kept, never forgotten in the room's scope.
    /// #8570 S1a: a one-face keep's mark keeps the kept id the memory told
    /// (`LAMP_MEMORY_REPLACES`), and the second route's peek at it
    /// ([`one_face_just_kept_id`]) takes nothing: the next request, the same
    /// session and person, finds it again, and so does the provider route's
    /// [`one_face_just_kept`]. A later request of theirs finds it too;
    /// another person, the keep's own request or no id finds none.
    #[test]
    fn one_face_kept_stores_the_kept_id_and_peeking_takes_nothing() {
        let ann = crate::remember::person_id("Ann");
        let key = |request: u64| crate::memory_scope::RequestKey {
            worker: lamp_turn_owner::BootId::new([0x89; 16]).unwrap(),
            session: 1,
            request,
        };
        one_face_kept(key(8_570_100), ann.clone(), Some(5));
        assert_eq!(one_face_just_kept_id(key(8_570_101), &ann), Some(5));
        assert_eq!(
            one_face_just_kept_id(key(8_570_101), &ann),
            Some(5),
            "peeked"
        );
        assert_eq!(
            one_face_just_kept_id(key(8_570_101), &crate::remember::person_id("Bo")),
            None
        );
        assert_eq!(
            one_face_just_kept_id(key(8_570_102), &ann),
            Some(5),
            "a later request of the same session and person (row 8654 L2)"
        );
        assert_eq!(one_face_just_kept_id(key(8_570_100), &ann), None, "itself");
        assert!(one_face_just_kept(key(8_570_101), &ann), "still marked");
        one_face_kept(key(8_570_100), ann.clone(), None);
        assert_eq!(one_face_just_kept_id(key(8_570_101), &ann), None, "no id");
        let _ = one_face_just_kept(key(8_570_101), &ann);
    }

    /// #8570 S1a, with `LAMP_ONE_FACE_FORGETS_ON_YES` on: the provider
    /// route has no hold, so a bare forget right after their one-face keep
    /// on a `LAMP_PERSON_SCOPE_ONE_FACE_READS` line is still refused there
    /// as before (`second_provider::ONE_FACE_FORGET`), asked of no memory;
    /// the kept id it is about stays for the second route, which holds it
    /// for their yes (`second_provider::hold_on_face_yes`).
    #[test]
    fn with_the_switch_a_bare_forget_after_their_keep_is_refused_here_and_its_kept_id_stays() {
        crate::second_provider::set_one_face_forgets_on_yes_for_test(Some(true));
        let ann = crate::remember::person_id("Ann");
        let key = |request: u64| crate::memory_scope::RequestKey {
            worker: lamp_turn_owner::BootId::new([0x8a; 16]).unwrap(),
            session: 1,
            request,
        };
        let socket = std::env::temp_dir().join(format!("s1ab-bare-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        one_face_kept(key(8_570_200), ann.clone(), Some(6));
        assert_eq!(
            one_face_just_kept_id(key(8_570_201), &ann),
            Some(6),
            "the second route's hold finds the kept id"
        );
        let owner = crate::memory_scope::RequestScope::new(
            key(8_570_201),
            crate::memory_scope::ScopeSnapshot::of("Ann"),
        );
        let lease = owner.lease();
        assert!(lease.read_by_one_face());
        let settings = Settings {
            memory: Some(socket.clone()),
            ..Default::default()
        };
        let call = ToolCall {
            id: "b8570".into(),
            name: crate::remember::FORGET.into(),
            args: json!({}),
        };
        let told = answer_scoped(&settings, &call, 8_570_201, false, &lease);
        assert_eq!(told["forgotten"], json!(false), "{told}");
        assert_eq!(
            told["note"],
            json!(crate::second_provider::ONE_FACE_FORGET),
            "{told}"
        );
        assert!(listener.accept().is_err(), "asked of no memory");
        assert_eq!(
            one_face_just_kept_id(key(8_570_202), &ann),
            Some(6),
            "the refusal here leaves the kept id for the second route's hold"
        );
        crate::second_provider::set_one_face_forgets_on_yes_for_test(None);
        std::fs::remove_file(socket).unwrap();
    }

    /// #8570 S1b, with `LAMP_ONE_FACE_FORGETS_ON_YES` on: on a line theirs
    /// by one face, a correction (`replaces`) their yes agreed to
    /// (`ScopeLease::mark_held_yes`, the second route's held run) reaches
    /// the memory in their scope; a plain one, or one of another id, is
    /// refused as before and asked of no memory. The switch off: refused.
    #[test]
    fn an_agreed_correction_runs_in_their_scope_and_a_plain_one_is_refused() {
        let nell = crate::remember::person_id("Nell");
        for (at, on, marked, agreed) in [
            (0u64, true, Some(3), true),
            (1, true, None, false),
            (2, true, Some(4), false),
            (3, false, Some(3), false),
        ] {
            crate::second_provider::set_one_face_forgets_on_yes_for_test(Some(on));
            let socket =
                std::env::temp_dir().join(format!("s1ab-fix-{at}-{}.sock", std::process::id()));
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).unwrap();
            listener.set_nonblocking(true).unwrap();
            let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let stop = done.clone();
            let served = std::thread::spawn(move || {
                let mut asked = vec![];
                while !stop.load(std::sync::atomic::Ordering::Acquire) {
                    let Ok((mut stream, _)) = listener.accept() else {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    };
                    stream.set_nonblocking(false).unwrap();
                    let mut line = String::new();
                    if BufReader::new(stream.try_clone().unwrap())
                        .read_line(&mut line)
                        .is_ok()
                    {
                        asked.extend(serde_json::from_str::<Value>(&line).ok());
                    }
                    let _ = stream.write_all(b"{\"ok\":true,\"id\":9}\n");
                }
                asked
            });
            let owner = crate::memory_scope::RequestScope::new(
                crate::memory_scope::RequestKey {
                    worker: lamp_turn_owner::BootId::new([0x8b; 16]).unwrap(),
                    session: 1,
                    request: 8_570_300 + at,
                },
                crate::memory_scope::ScopeSnapshot::of("Nell"),
            );
            let lease = owner.lease();
            assert!(lease.read_by_one_face());
            let args = json!({"text": "Gym is on Ninth Street.", "replaces": 3});
            if let Some(id) = marked {
                lease.mark_held_yes(
                    &crate::second_provider::one_face_forget_yes_for_test(),
                    crate::remember::REMEMBER,
                    &json!({"text": "Gym is on Ninth Street.", "replaces": id}),
                );
            }
            let settings = Settings {
                memory: Some(socket.clone()),
                ..Default::default()
            };
            let call = ToolCall {
                id: "c8570".into(),
                name: crate::remember::REMEMBER.into(),
                args,
            };
            let told = answer_scoped(&settings, &call, 8_570_300 + at, false, &lease);
            done.store(true, std::sync::atomic::Ordering::Release);
            let asked = served.join().unwrap();
            crate::second_provider::set_one_face_forgets_on_yes_for_test(None);
            std::fs::remove_file(&socket).unwrap();
            if agreed {
                assert_ne!(
                    told["note"],
                    json!(crate::second_provider::ONE_FACE_FORGET),
                    "{at}: runs: {told}"
                );
                assert!(
                    asked.iter().any(|ask| ask["person"] == json!(nell)),
                    "{at}: in their scope: {asked:?}"
                );
            } else {
                assert_eq!(
                    told["note"],
                    json!(crate::second_provider::ONE_FACE_FORGET),
                    "{at}: refused: {told}"
                );
                assert!(asked.is_empty(), "{at}: asked of no memory: {asked:?}");
            }
        }
    }

    /// The memory owner's call of 30 Nov on #8654 ("keep it simple, single
    /// user experience"), with `LAMP_ONE_FACE_FORGETS_ON_YES` on: a forget
    /// held on a line theirs by sight (the model's own call, bare or by
    /// what) whose yes comes on a line theirs by one face is marked by the
    /// held run (`ScopeLease::mark_held_yes`) and reaches the memory there;
    /// unmarked, or with the switch off, it is refused as before and asked
    /// of no memory.
    #[test]
    fn a_held_forget_their_yes_ran_reaches_the_memory_on_a_one_face_line() {
        for (at, on, marked, args) in [
            (0u64, true, true, json!({})),
            (1, true, true, json!({"about": "locker"})),
            (2, true, false, json!({})),
            (3, true, false, json!({"about": "locker"})),
            (4, false, true, json!({})),
            (5, false, true, json!({"about": "locker"})),
        ] {
            crate::second_provider::set_one_face_forgets_on_yes_for_test(Some(on));
            let socket =
                std::env::temp_dir().join(format!("simple-held-{at}-{}.sock", std::process::id()));
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).unwrap();
            listener.set_nonblocking(true).unwrap();
            let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let stop = done.clone();
            let served = std::thread::spawn(move || {
                let mut asked = vec![];
                while !stop.load(std::sync::atomic::Ordering::Acquire) {
                    let Ok((mut stream, _)) = listener.accept() else {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    };
                    stream.set_nonblocking(false).unwrap();
                    let mut line = String::new();
                    if BufReader::new(stream.try_clone().unwrap())
                        .read_line(&mut line)
                        .is_ok()
                    {
                        asked.extend(serde_json::from_str::<Value>(&line).ok());
                    }
                    let _ = stream.write_all(b"{\"ok\":true,\"removed\":1}\n");
                }
                asked
            });
            let owner = crate::memory_scope::RequestScope::new(
                crate::memory_scope::RequestKey {
                    worker: lamp_turn_owner::BootId::new([0x8c; 16]).unwrap(),
                    session: 1,
                    request: 8_654_300 + at,
                },
                crate::memory_scope::ScopeSnapshot::of("Nell"),
            );
            let lease = owner.lease();
            assert!(lease.read_by_one_face());
            if marked {
                lease.mark_held_yes(
                    &crate::second_provider::one_face_forget_yes_for_test(),
                    crate::remember::FORGET,
                    &args,
                );
            }
            let settings = Settings {
                memory: Some(socket.clone()),
                ..Default::default()
            };
            let call = ToolCall {
                id: "s8654".into(),
                name: crate::remember::FORGET.into(),
                args,
            };
            let told = answer_scoped(&settings, &call, 8_654_300 + at, false, &lease);
            done.store(true, std::sync::atomic::Ordering::Release);
            let asked = served.join().unwrap();
            crate::second_provider::set_one_face_forgets_on_yes_for_test(None);
            std::fs::remove_file(&socket).unwrap();
            if on && marked {
                // Past every one-face refusal; the legacy memory of this
                // test answers a named forget itself (`remember::legacy_named`),
                // so only the bare one reaches its socket.
                for refused in [
                    crate::second_provider::ONE_FACE_FORGET,
                    ONE_FACE_NAMED_FORGET,
                    ONE_FACE_BARE_FORGET,
                    ONE_FACE_JUST_KEPT,
                ] {
                    assert_ne!(told["note"], json!(refused), "{at}: runs: {told}");
                }
                if at == 0 {
                    assert!(!asked.is_empty(), "{at}: asked of the memory: {told}");
                }
            } else {
                assert_eq!(told["forgotten"], json!(false), "{at}: refused: {told}");
                assert!(asked.is_empty(), "{at}: asked of no memory: {asked:?}");
            }
        }
    }

    /// A memory socket at `socket` answering every ask "removed 1": the asks
    /// it is sent, once `done` is set and the thread joined.
    fn held_forget_memory(
        socket: &std::path::Path,
        done: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> std::thread::JoinHandle<Vec<Value>> {
        let _ = std::fs::remove_file(socket);
        let listener = UnixListener::bind(socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        std::thread::spawn(move || {
            let mut asked = vec![];
            while !done.load(std::sync::atomic::Ordering::Acquire) {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                let mut line = String::new();
                if BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut line)
                    .is_ok()
                {
                    asked.extend(serde_json::from_str::<Value>(&line).ok());
                }
                let _ = stream.write_all(b"{\"ok\":true,\"removed\":1}\n");
            }
            asked
        })
    }

    /// The memory socket of [`held_forget_on_yes`]'s `request`.
    fn held_forget_socket(request: u64) -> std::path::PathBuf {
        std::path::PathBuf::from(format!("/tmp/hfy-{request}-{}.sock", std::process::id()))
    }

    /// `forget` with `args` run on heard line `request` ("Yes.") by Nell's
    /// lease, her face alone in view, `LAMP_ONE_FACE_FORGETS_ON_YES` on and
    /// the held run's mark `held` (`ScopeLease::mark_held_yes`): what the
    /// model is told, and what the memory was asked.
    fn held_forget_on_yes(request: u64, held: Option<Value>, args: Value) -> (Value, Vec<Value>) {
        let _thread = crate::provider_worker::tests::one_thread();
        crate::second_provider::set_one_face_forgets_on_yes_for_test(Some(true));
        crate::thread::THREAD
            .lock()
            .unwrap()
            .line_of(request, "Yes.");
        // A short path: a Unix socket's has at most 104 bytes on macOS.
        let socket = held_forget_socket(request);
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let served = held_forget_memory(&socket, done.clone());
        let owner = crate::memory_scope::RequestScope::new(
            crate::memory_scope::RequestKey {
                worker: lamp_turn_owner::BootId::new([0x8d; 16]).unwrap(),
                session: 1,
                request,
            },
            crate::memory_scope::ScopeSnapshot::of("Nell"),
        );
        let lease = owner.lease();
        assert!(lease.read_by_one_face());
        if let Some(held) = held {
            lease.mark_held_yes(
                &crate::second_provider::one_face_forget_yes_for_test(),
                crate::remember::FORGET,
                &held,
            );
        }
        let settings = Settings {
            memory: Some(socket.clone()),
            ..Default::default()
        };
        let call = ToolCall {
            id: "y8654".into(),
            name: crate::remember::FORGET.into(),
            args,
        };
        let told = answer_scoped(&settings, &call, request, true, &lease);
        done.store(true, std::sync::atomic::Ordering::Release);
        let asked = served.join().unwrap();
        crate::second_provider::set_one_face_forgets_on_yes_for_test(None);
        let _ = std::fs::remove_file(&socket);
        (told, asked)
    }

    /// Thirteen's HOLD on #8654 (00:3x, 1 Dec; lamp-06c1, 30 Nov: "forget
    /// that I go to the gym" ran bare): a forget held as called by what it
    /// names (`{"about": …}`) runs on their heard "Yes." exactly as held,
    /// never read again from the yes's own words, so its `about` is kept
    /// and the memory is asked to forget that thing, not which.
    /// On the Days memory with `LAMP_MEMORY_FORGET_ABOUT`, as in the product,
    /// in a child process of its own (the Days client is once per process).
    #[test]
    fn a_held_named_forget_run_on_a_heard_yes_keeps_its_about() {
        const CHILD: &str = "LAMP_TEST_8654_HELD_NAMED_FORGET";
        const NAME: &str = "tools::tests::a_held_named_forget_run_on_a_heard_yes_keeps_its_about";
        if std::env::var(CHILD).is_err() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME, "--nocapture", "--test-threads=1"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            let said = format!(
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(output.status.success(), "{said}");
            assert!(said.contains("1 passed"), "the child ran it: {said}");
            return;
        }
        let request = 8_654_401;
        crate::remember::switch_forget_about(true);
        assert!(crate::remember::days_for_test(&held_forget_socket(request)));
        let args = json!({"about": "locker code"});
        let (told, asked) = held_forget_on_yes(request, Some(args.clone()), args);
        let said = format!("{told} {asked:?}");
        assert!(
            !said.contains(crate::remember::HEARD_BARE),
            "never read as bare from the yes: {said}"
        );
        assert!(
            !said.contains(crate::remember::ABOUT_DROPPED),
            "its about never dropped: {said}"
        );
        // The memory is asked by the `about`'s key words.
        assert!(
            asked.iter().any(|ask| {
                let ask = ask.to_string();
                ask.contains("forget") && ask.contains("\"locker\"") && ask.contains("\"code\"")
            }),
            "the memory is asked to forget the locker code: {said}"
        );
        assert_ne!(told["forgotten"], json!(false), "forgotten: {said}");
    }

    /// Thirteen's surviving mutant on #8654: the held run's mark is a
    /// forget's exact arguments. A forget held with one `about`, then a
    /// forget called on the yes with another, runs nothing and asks no
    /// memory.
    #[test]
    fn a_forget_held_with_other_arguments_runs_nothing_on_the_yes() {
        let (told, asked) = held_forget_on_yes(
            8_654_402,
            Some(json!({"about": "locker code"})),
            json!({"about": "bike lock"}),
        );
        assert_eq!(told["forgotten"], json!(false), "refused: {told}");
        assert!(asked.is_empty(), "asked of no memory: {asked:?}");
    }

    #[test]
    fn an_agreed_one_face_forget_runs_in_their_scope_or_not_at_all() {
        let nell = crate::remember::person_id("Nell");
        for (at, narrowed) in [(0u64, false), (1, true)] {
            let socket = std::env::temp_dir().join(format!(
                "one-face-agreed-forget-{at}-{}.sock",
                std::process::id()
            ));
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).unwrap();
            listener.set_nonblocking(narrowed).unwrap();
            let unasked = listener.try_clone().unwrap();
            let served = (!narrowed).then(|| {
                std::thread::spawn(move || {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut asked = String::new();
                    BufReader::new(stream.try_clone().unwrap())
                        .read_line(&mut asked)
                        .unwrap();
                    stream.write_all(b"{\"ok\":true,\"removed\":1}\n").unwrap();
                    serde_json::from_str::<Value>(&asked).unwrap()
                })
            });
            let owner = crate::memory_scope::RequestScope::new(
                crate::memory_scope::RequestKey {
                    worker: lamp_turn_owner::BootId::new([0x57; 16]).unwrap(),
                    session: 1,
                    request: 6_673_000 + at,
                },
                crate::memory_scope::ScopeSnapshot::of("Nell"),
            );
            let lease = owner.lease();
            assert!(lease.read_by_one_face());
            assert!(lease.forgets_need_mouth());
            let yes = crate::second_provider::one_face_forget_yes_for_test();
            lease.mark_forget_agreed(&yes, 3, None);
            if narrowed {
                lease.narrow_to_room();
            }
            let settings = Settings {
                memory: Some(socket.clone()),
                ..Default::default()
            };
            let call = ToolCall {
                id: "a6673".into(),
                name: crate::remember::FORGET.into(),
                args: json!({"source_id": 3}),
            };
            let told = answer_scoped(&settings, &call, 6_673_000 + at, false, &lease);
            if let Some(served) = served {
                let asked = served.join().unwrap();
                assert_eq!(asked["person"], json!(nell), "{told}");
            } else {
                assert!(
                    unasked.accept().is_err(),
                    "nothing reached the memory: {told}"
                );
                assert_eq!(told["forgotten"], json!(false), "{told}");
                assert!(
                    told["note"]
                        .as_str()
                        .is_some_and(|note| note.contains("still kept")),
                    "{told}"
                );
            }
            std::fs::remove_file(socket).unwrap();
        }
    }

    /// lamp-06c1, build 13523 (C128): the agreed one-face forget held with
    /// its `about` words runs the kept thing by its id, and then that
    /// person's exchanges about those words (`exchanges_forget`), as a
    /// forget about does: in their scope alone, never another's or the
    /// room's. A by-id forget the memory did not confirm takes no
    /// exchanges.
    #[test]
    fn an_agreed_one_face_forget_about_takes_their_exchanges_about_it() {
        let nell = crate::remember::person_id("Nell");
        for (at, confirmed) in [(0u64, true), (1, false)] {
            let socket = std::env::temp_dir().join(format!(
                "one-face-agreed-about-{at}-{}.sock",
                std::process::id()
            ));
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).unwrap();
            let by_id: &'static [u8] = if confirmed {
                b"{\"ok\":true,\"removed\":1}\n"
            } else {
                b"{\"ok\":false,\"error\":\"busy\"}\n"
            };
            // Each line the memory is asked, answered in turn; the next
            // waited for half a second at most.
            listener.set_nonblocking(true).unwrap();
            let served = std::thread::spawn(move || {
                let mut asked = vec![];
                for answer in [
                    by_id,
                    b"{\"ok\":true,\"removed\":2}\n".as_slice(),
                    // #8038: their observations, then their kept things
                    // alone, then the observation naming it forgotten.
                    b"{\"ok\":true,\"entries\":[{\"id\":5,\"at_unix_ms\":1,\"text\":\"Wants the lamp to forget the recheck party.\"},{\"id\":6,\"at_unix_ms\":1,\"text\":\"Likes green tea.\"},{\"id\":7,\"at_unix_ms\":1,\"text\":\"The recheck party is on Friday.\"}]}\n".as_slice(),
                    b"{\"ok\":true,\"entries\":[{\"id\":7,\"at_unix_ms\":1,\"text\":\"The recheck party is on Friday.\"}]}\n".as_slice(),
                    b"{\"ok\":true,\"removed\":1}\n".as_slice(),
                    // #8228: their app facts last (Sixth's P2 on #9026), for
                    // the app group the yes takes with it; none, and not in
                    // `asked`.
                    b"{\"ok\":true,\"entries\":[]}\n".as_slice(),
                ] {
                    let until = Instant::now() + Duration::from_millis(500);
                    let mut stream = loop {
                        match listener.accept() {
                            Ok((stream, _)) => break stream,
                            Err(_) if Instant::now() < until => {
                                std::thread::sleep(Duration::from_millis(5));
                            }
                            Err(_) => return asked,
                        }
                    };
                    stream.set_nonblocking(false).unwrap();
                    let mut line = String::new();
                    BufReader::new(stream.try_clone().unwrap())
                        .read_line(&mut line)
                        .unwrap();
                    stream.write_all(answer).unwrap();
                    let line = serde_json::from_str::<Value>(&line).unwrap();
                    if !(line["op"] == "kept" && line["app_facts"] == true) {
                        asked.push(line);
                    }
                }
                asked
            });
            let owner = crate::memory_scope::RequestScope::new(
                crate::memory_scope::RequestKey {
                    worker: lamp_turn_owner::BootId::new([0x58; 16]).unwrap(),
                    session: 1,
                    request: 6_674_000 + at,
                },
                crate::memory_scope::ScopeSnapshot::of("Nell"),
            );
            let lease = owner.lease();
            assert!(lease.read_by_one_face());
            let yes = crate::second_provider::one_face_forget_yes_for_test();
            lease.mark_forget_agreed(&yes, 3, Some("the recheck party"));
            let settings = Settings {
                memory: Some(socket.clone()),
                ..Default::default()
            };
            let call = ToolCall {
                id: "a13523".into(),
                name: crate::remember::FORGET.into(),
                args: json!({"source_id": 3, "about": "the recheck party"}),
            };
            assert!(lease.agreed_forget(&call.args), "agreed with its words");
            let told = answer_scoped(&settings, &call, 6_674_000 + at, false, &lease);
            let asked = served.join().unwrap();
            assert_eq!(asked[0]["person"], json!(nell), "{told}");
            assert!(asked[0].get("about").is_none(), "by its id: {asked:?}");
            if confirmed {
                assert_eq!(asked.len(), 5, "{asked:?} {told}");
                assert_eq!(asked[1]["op"], json!("exchanges_forget"), "{asked:?}");
                // #8038: only the observation naming it goes, by its id,
                // theirs; never a kept thing or another observation.
                assert_eq!(asked[2]["observations"], json!(true), "{asked:?}");
                assert_eq!(asked[3]["observations"], json!(false), "{asked:?}");
                assert_eq!(asked[4]["op"], json!("forget"), "{asked:?}");
                assert_eq!(asked[4]["id"], json!(5), "{asked:?}");
                assert_eq!(asked[4]["person"], json!(nell), "{asked:?}");
                assert_eq!(asked[1]["person"], json!(nell), "theirs only: {asked:?}");
                assert_eq!(
                    asked[1]["about"],
                    json!([["recheck", "party"]]),
                    "{asked:?}"
                );
                assert_eq!(told["exchanges"], json!(2), "{told}");
            } else {
                assert_eq!(asked.len(), 1, "no exchanges asked: {asked:?} {told}");
            }
            std::fs::remove_file(socket).unwrap();
        }
    }

    /// A memory for the agreed one-face forget's tests (#8300): each line
    /// answered by its op, in turn, until none comes for half a second; the
    /// app facts listing after `listing_after`, with two Gym Coach facts
    /// (8 and 9), and each forget by `forget`. The lines asked, in order.
    fn agreed_memory(
        socket: &std::path::Path,
        listing_after: Duration,
        forget: fn(&Value) -> Value,
    ) -> std::thread::JoinHandle<Vec<Value>> {
        agreed_memory_slow(socket, listing_after, Duration::ZERO, forget)
    }

    /// [`agreed_memory`], its `exchanges_forget` answered after
    /// `exchanges_after`.
    fn agreed_memory_slow(
        socket: &std::path::Path,
        listing_after: Duration,
        exchanges_after: Duration,
        forget: fn(&Value) -> Value,
    ) -> std::thread::JoinHandle<Vec<Value>> {
        agreed_memory_listing(socket, listing_after, exchanges_after, forget, |_| {
            json!({"ok": true, "entries": [
                {"id": 8, "at_unix_ms": 1, "source": "app:gym-coach",
                 "text": "Noted by the app Gym Coach, 22 Nov: \"lunges 2x8\""},
                {"id": 9, "at_unix_ms": 1, "source": "app:gym-coach",
                 "text": "Noted by the app Gym Coach, 22 Nov: \"plank 60 s\""},
            ]})
        })
    }

    /// [`agreed_memory_slow`], each app facts page `listing` answers for
    /// its request.
    fn agreed_memory_listing(
        socket: &std::path::Path,
        listing_after: Duration,
        exchanges_after: Duration,
        forget: fn(&Value) -> Value,
        listing: fn(&Value) -> Value,
    ) -> std::thread::JoinHandle<Vec<Value>> {
        let _ = std::fs::remove_file(socket);
        let listener = UnixListener::bind(socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        std::thread::spawn(move || {
            let mut asked = vec![];
            loop {
                let until = Instant::now() + Duration::from_millis(500);
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(_) if Instant::now() < until => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => return asked,
                    }
                };
                stream.set_nonblocking(false).unwrap();
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                let line = serde_json::from_str::<Value>(&line).unwrap();
                let answer = match line["op"].as_str() {
                    Some("forget") => forget(&line["id"]),
                    Some("kept") if line["app_facts"] == true => {
                        std::thread::sleep(listing_after);
                        listing(&line)
                    }
                    Some("kept") => json!({"ok": true, "entries": []}),
                    Some("exchanges_forget") => {
                        std::thread::sleep(exchanges_after);
                        json!({"ok": true, "removed": 0})
                    }
                    _ => json!({"ok": true, "removed": 0}),
                };
                let _ = stream.write_all(format!("{answer}\n").as_bytes());
                asked.push(line);
            }
        })
    }

    /// The agreed one-face forget's lease (#5627) for Nell, its held id 3
    /// about `about`, the words the lamp asked with.
    fn agreed_lease(request: u64, about: &str) -> crate::memory_scope::RequestScope {
        let owner = crate::memory_scope::RequestScope::new(
            crate::memory_scope::RequestKey {
                worker: lamp_turn_owner::BootId::new([0x59; 16]).unwrap(),
                session: 1,
                request,
            },
            crate::memory_scope::ScopeSnapshot::of("Nell"),
        );
        let yes = crate::second_provider::one_face_forget_yes_for_test();
        owner.lease().mark_forget_agreed(&yes, 3, Some(about));
        owner
    }

    /// Set by [`agreed_days_child`] for the test its child process runs.
    const AGREED_DAYS_CHILD: &str = "LAMP_VOICE_TEST_AGREED_DAYS_CHILD";

    /// The agreed forget by id runs as `forget {id}` only with the Days
    /// memory and `LAMP_MEMORY_FORGET_ALL` on, as in the product; without
    /// them a `source_id` forget is the old memory's `forget_last`. Both are
    /// set once per process, so the test `name` runs again in a child
    /// process of its own with them on, its memory on the socket this gives
    /// it there (`None` here, where the child's result was checked). Recall
    /// showed Nell her kept thing 3 there, as before the lamp asked her.
    fn agreed_days_child(name: &str) -> Option<std::path::PathBuf> {
        if std::env::var(AGREED_DAYS_CHILD).ok().as_deref() != Some(name) {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &format!("tools::tests::{name}"), "--nocapture"])
                .env(AGREED_DAYS_CHILD, name)
                .output()
                .unwrap();
            let said = format!(
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(output.status.success(), "{said}");
            assert!(said.contains("1 passed"), "the child ran no test: {said}");
            return None;
        }
        let socket =
            std::env::temp_dir().join(format!("one-face-agreed-{}.sock", std::process::id()));
        crate::remember::days_forget_all_for_test(socket.clone(), "Nell", &[3]);
        Some(socket)
    }

    /// The Reviewer-lead's P2-a on #8300: the yes widens the forget only by
    /// the words the lamp held when it asked, never the model's `about` on
    /// the yes. Asked about "squats", a yes whose call says "gym coach"
    /// takes no other Gym Coach fact; asked about "gym coach", it takes
    /// both.
    #[test]
    fn an_agreed_forget_widens_only_by_the_words_it_asked_with() {
        let Some(socket) =
            agreed_days_child("an_agreed_forget_widens_only_by_the_words_it_asked_with")
        else {
            return;
        };
        for (at, held, others) in [(0u64, "squats", false), (1, "gym coach", true)] {
            let served = agreed_memory(
                &socket,
                Duration::ZERO,
                |_| json!({"ok": true, "removed": 1}),
            );
            let owner = agreed_lease(8_300_100 + at, held);
            let lease = owner.lease();
            let settings = Settings {
                memory: Some(socket.clone()),
                ..Default::default()
            };
            let call = ToolCall {
                id: "a8300".into(),
                name: crate::remember::FORGET.into(),
                args: json!({"source_id": 3, "about": "gym coach"}),
            };
            assert!(lease.agreed_forget(&call.args));
            let told = answer_scoped(&settings, &call, 8_300_100 + at, false, &lease);
            let asked = served.join().unwrap();
            assert_eq!(told["forgotten"], true, "{told}");
            let forgot: Vec<&Value> = asked
                .iter()
                .filter(|line| line["op"] == "forget")
                .map(|line| &line["id"])
                .collect();
            if others {
                assert_eq!(forgot, [&json!(3), &json!(8), &json!(9)], "{asked:?}");
                assert_eq!(told["count"], 3, "{told}");
            } else {
                assert_eq!(forgot, [&json!(3)], "{asked:?}");
            }
            std::fs::remove_file(&socket).unwrap();
        }
    }

    /// The Reviewer-lead's P3 on #8300: an app fact the memory did not say it
    /// removed (no `removed`, or 0) is not counted, and the answer says some
    /// may be left.
    #[test]
    fn an_app_fact_not_said_removed_is_not_counted() {
        let Some(socket) = agreed_days_child("an_app_fact_not_said_removed_is_not_counted") else {
            return;
        };
        let served = agreed_memory(&socket, Duration::ZERO, |id| match id.as_u64() {
            Some(3) => json!({"ok": true, "removed": 1}),
            Some(8) => json!({"ok": true}),
            _ => json!({"ok": true, "removed": 0}),
        });
        let owner = agreed_lease(8_300_300, "gym coach");
        let lease = owner.lease();
        let settings = Settings {
            memory: Some(socket.clone()),
            ..Default::default()
        };
        let call = ToolCall {
            id: "a8300r".into(),
            name: crate::remember::FORGET.into(),
            args: json!({"source_id": 3, "about": "gym coach"}),
        };
        let told = answer_scoped(&settings, &call, 8_300_300, false, &lease);
        served.join().unwrap();
        assert_eq!(told["forgotten"], true, "{told}");
        assert_eq!(told["count"], 1, "{told}");
        assert_eq!(told["all"], false, "{told}");
        assert_eq!(told["note"], crate::remember::APP_FACTS_LEFT, "{told}");
        std::fs::remove_file(socket).unwrap();
    }

    /// The Reviewer-lead's P2-c on #8300: the forget their yes agreed to runs
    /// first, so an app facts listing slower than the whole call still
    /// leaves it its time: the kept thing goes, and nothing else.
    #[test]
    fn a_slow_app_facts_listing_never_starves_the_agreed_forget() {
        let Some(socket) =
            agreed_days_child("a_slow_app_facts_listing_never_starves_the_agreed_forget")
        else {
            return;
        };
        let served = agreed_memory(
            &socket,
            ASK_DEADLINE + Duration::from_millis(200),
            |_| json!({"ok": true, "removed": 1}),
        );
        let owner = agreed_lease(8_300_200, "gym coach");
        let lease = owner.lease();
        let settings = Settings {
            memory: Some(socket.clone()),
            ..Default::default()
        };
        let call = ToolCall {
            id: "a8300s".into(),
            name: crate::remember::FORGET.into(),
            args: json!({"source_id": 3, "about": "gym coach"}),
        };
        let told = answer_scoped(&settings, &call, 8_300_200, false, &lease);
        let asked = served.join().unwrap();
        assert_eq!(told["forgotten"], true, "{told}");
        assert_eq!(asked[0]["op"], json!("forget"), "{asked:?}");
        assert_eq!(asked[0]["id"], json!(3), "{asked:?}");
        assert!(
            !asked
                .iter()
                .any(|line| line["op"] == "forget" && line["id"] != 3),
            "{asked:?}"
        );
        // Sixth's P2 on #9026: the exchanges forget is asked before the
        // slow listing, which never spends its time.
        assert_eq!(asked[1]["op"], json!("exchanges_forget"), "{asked:?}");
        assert!(told.get("history").is_none(), "{told}");
        // Tests' P2 on #9333: the app facts not listed in time may be
        // left, never a plain "forgotten".
        assert_eq!(told["all"], false, "{told}");
        assert_eq!(told["note"], crate::remember::APP_FACTS_LEFT, "{told}");
        std::fs::remove_file(socket).unwrap();
    }

    /// Tests' P2 on #9333: app facts still paging when the listing ran out
    /// of pages leave the agreed forget saying some may be left.
    #[test]
    fn app_facts_past_their_pages_leave_the_agreed_forget_not_all() {
        let Some(socket) =
            agreed_days_child("app_facts_past_their_pages_leave_the_agreed_forget_not_all")
        else {
            return;
        };
        let served = agreed_memory_listing(
            &socket,
            Duration::ZERO,
            Duration::ZERO,
            |_| json!({"ok": true, "removed": 1}),
            |line| {
                let below = line["before_id"].as_u64().unwrap_or(1_000);
                json!({"ok": true, "more": true, "entries": [
                    {"id": below - 1, "at_unix_ms": 1, "source": "app:gym-coach",
                     "text": "Noted by the app Gym Coach, 22 Nov: \"lunges 2x8\""},
                ]})
            },
        );
        let owner = agreed_lease(9_333_100, "gym coach");
        let lease = owner.lease();
        let settings = Settings {
            memory: Some(socket.clone()),
            ..Default::default()
        };
        let call = ToolCall {
            id: "a9333p".into(),
            name: crate::remember::FORGET.into(),
            args: json!({"source_id": 3, "about": "gym coach"}),
        };
        let told = answer_scoped(&settings, &call, 9_333_100, false, &lease);
        let asked = served.join().unwrap();
        assert_eq!(told["forgotten"], true, "{told}");
        assert!(
            asked
                .iter()
                .filter(|line| line["op"] == "kept" && line["app_facts"] == true)
                .count()
                > 1,
            "{asked:?}"
        );
        assert!(
            !asked
                .iter()
                .any(|line| line["op"] == "forget" && line["id"] != 3),
            "{asked:?}"
        );
        assert_eq!(told["all"], false, "{told}");
        assert_eq!(told["note"], crate::remember::APP_FACTS_LEFT, "{told}");
        std::fs::remove_file(socket).unwrap();
    }

    /// Sixth's P2 on #9026: the agreed forget's exchanges forget asked and
    /// not answered in time leaves `history` not reached, as the
    /// several-face forget about says, never a plain "forgotten".
    #[test]
    fn an_unanswered_exchanges_forget_after_the_agreed_forget_is_not_reached() {
        let Some(socket) = agreed_days_child(
            "an_unanswered_exchanges_forget_after_the_agreed_forget_is_not_reached",
        ) else {
            return;
        };
        let served = agreed_memory_slow(
            &socket,
            Duration::ZERO,
            ASK_DEADLINE + Duration::from_millis(200),
            |_| json!({"ok": true, "removed": 1}),
        );
        let owner = agreed_lease(9_026_100, "gym coach");
        let lease = owner.lease();
        let settings = Settings {
            memory: Some(socket.clone()),
            ..Default::default()
        };
        let call = ToolCall {
            id: "a9026".into(),
            name: crate::remember::FORGET.into(),
            args: json!({"source_id": 3, "about": "gym coach"}),
        };
        let told = answer_scoped(&settings, &call, 9_026_100, false, &lease);
        let asked = served.join().unwrap();
        assert_eq!(told["forgotten"], true, "{told}");
        assert_eq!(
            told["history"],
            json!(crate::remember::HISTORY_NOT_REACHED),
            "{told}"
        );
        assert!(told["history_note"].is_string(), "{told}");
        assert!(
            asked.iter().any(|line| line["op"] == "exchanges_forget"),
            "{asked:?}"
        );
        // Tests' P2 on #9333: no time left to list the app facts, so they
        // may be left.
        assert_eq!(told["all"], false, "{told}");
        assert_eq!(told["note"], crate::remember::APP_FACTS_LEFT, "{told}");
        std::fs::remove_file(socket).unwrap();
    }

    #[test]
    fn a_named_forget_on_a_one_face_line_forgets_nothing() {
        // Her own name: a forget by what carries its subject to a bare
        // forget in the same scope for a minute (#3113's `Carry`), which
        // Ann's tests running beside this one would read.
        let ann = crate::remember::person_id("Nell");
        for (at, args, line) in [
            (0u64, json!({"about": "my umbrella"}), "one face"),
            (1, json!({"source_id": 3}), "one face"),
            (2, json!({"about": "my umbrella"}), "late"),
            (3, json!({"source_id": 3}), "late"),
            // Her own line, the mouth seen: by which, it reaches her scope
            // (the legacy memory answers a forget by what itself).
            (4, json!({"source_id": 3}), "seen"),
        ] {
            let socket = std::env::temp_dir().join(format!(
                "one-face-named-forget-{at}-{}.sock",
                std::process::id()
            ));
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).unwrap();
            let seen = line == "seen";
            listener.set_nonblocking(!seen).unwrap();
            let unasked = listener.try_clone().unwrap();
            let served = seen.then(|| {
                std::thread::spawn(move || {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut asked = String::new();
                    BufReader::new(stream.try_clone().unwrap())
                        .read_line(&mut asked)
                        .unwrap();
                    stream.write_all(b"{\"ok\":true,\"removed\":1}\n").unwrap();
                    serde_json::from_str::<Value>(&asked).unwrap()
                })
            });
            let owner = crate::memory_scope::RequestScope::new(
                crate::memory_scope::RequestKey {
                    worker: lamp_turn_owner::BootId::new([0x56; 16]).unwrap(),
                    session: 1,
                    request: 5_627_000 + at,
                },
                if line == "late" {
                    crate::memory_scope::ScopeSnapshot::room()
                } else {
                    crate::memory_scope::ScopeSnapshot::of("Nell")
                },
            );
            let lease = owner.lease();
            match line {
                "one face" => assert!(lease.take_by_one_face()),
                "late" => assert!(lease.keep_for_one_face(&ann)),
                _ => {}
            }
            let settings = Settings {
                memory: Some(socket.clone()),
                ..Default::default()
            };
            let call = ToolCall {
                id: "n5627".into(),
                name: crate::remember::FORGET.into(),
                args: args.clone(),
            };
            let told = answer_scoped(&settings, &call, 5_627_000 + at, false, &lease);
            if let Some(served) = served {
                let asked = served.join().unwrap();
                assert_eq!(asked["person"], json!(ann), "{line} {args}: {told}");
                std::fs::remove_file(socket).unwrap();
                continue;
            }
            // Nothing reached the memory.
            assert!(
                unasked.accept().is_err(),
                "{line} {args}: the memory was asked: {told}"
            );
            std::fs::remove_file(socket).unwrap();
            assert_eq!(told["forgotten"], json!(false), "{line} {args}: {told}");
            assert_eq!(
                told["note"],
                json!(ONE_FACE_NAMED_FORGET),
                "{line} {args}: {told}"
            );
            // And nothing is carried: a bare forget after it in the same
            // scope is not turned into this one (Jarvis's P3 on #5666).
            let bare = ToolCall {
                id: "b5627".into(),
                name: crate::remember::FORGET.into(),
                args: json!({}),
            };
            assert!(
                crate::remember::named_forget(&bare, None, Some(&lease)).is_none(),
                "{line} {args}: the refused forget was carried"
            );
        }
    }

    /// `LAMP_OWNER_AWAY_KEEP` (#9374, Seventh's P2s on #9382): on a room's
    /// line kept for the owner away, the memory route
    /// (`ScopeLease::keeps_for`) asks the owner's scope for a plain keep, and
    /// asks no memory for a correction, a forget by what or which, or a bare
    /// forget: nothing saw the mouth say it.
    #[test]
    fn a_line_kept_for_the_owner_away_keeps_theirs_and_forgets_or_corrects_nothing() {
        let owner = crate::remember::person_id("Owner Away Route");
        for (at, name, args, note) in [
            (
                0u64,
                crate::remember::REMEMBER,
                json!({"text": "Flying to Tokyo next week."}),
                None,
            ),
            (
                1,
                crate::remember::REMEMBER,
                json!({"text": "Flying to Osaka next week.", "replaces": 3}),
                Some(crate::second_provider::ONE_FACE_FORGET),
            ),
            (
                2,
                crate::remember::FORGET,
                json!({"about": "the flight"}),
                Some(ONE_FACE_NAMED_FORGET),
            ),
            (
                3,
                crate::remember::FORGET,
                json!({"source_id": 3}),
                Some(ONE_FACE_NAMED_FORGET),
            ),
            (
                4,
                crate::remember::FORGET,
                json!({}),
                Some(ONE_FACE_BARE_FORGET),
            ),
        ] {
            let socket = std::env::temp_dir()
                .join(format!("owner-away-route-{at}-{}.sock", std::process::id()));
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).unwrap();
            listener.set_nonblocking(note.is_some()).unwrap();
            let unasked = listener.try_clone().unwrap();
            let served = note.is_none().then(|| {
                std::thread::spawn(move || {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut asked = String::new();
                    BufReader::new(stream.try_clone().unwrap())
                        .read_line(&mut asked)
                        .unwrap();
                    stream.write_all(b"{\"ok\":true,\"id\":1}\n").unwrap();
                    serde_json::from_str::<Value>(&asked).unwrap()
                })
            });
            // A session of its own each, so no keep before is "just kept".
            let request = 9_374_000 + at;
            let room = crate::memory_scope::RequestScope::new(
                crate::memory_scope::RequestKey {
                    worker: lamp_turn_owner::BootId::new([0x93; 16]).unwrap(),
                    session: at + 1,
                    request,
                },
                crate::memory_scope::ScopeSnapshot::room(),
            );
            let lease = room.lease();
            assert!(lease.keep_for_owner_away(&owner));
            let settings = Settings {
                memory: Some(socket.clone()),
                ..Default::default()
            };
            let call = ToolCall {
                id: "a9374".into(),
                name: name.into(),
                args: args.clone(),
            };
            let told = answer_scoped(&settings, &call, request, false, &lease);
            match (served, note) {
                (Some(served), _) => {
                    let asked = served.join().unwrap();
                    assert_eq!(asked["person"], json!(owner), "{name} {args}: {told}");
                }
                (None, Some(note)) => {
                    assert!(
                        unasked.accept().is_err(),
                        "{name} {args}: the memory was asked: {told}"
                    );
                    assert_eq!(told["note"], json!(note), "{name} {args}: {told}");
                }
                (None, None) => unreachable!(),
            }
            std::fs::remove_file(socket).unwrap();
        }
    }

    /// Tests' P2 on #9382: a room's line looking later whose owner latch is
    /// set only after the keeper's wait, inside the keep's bounded wait,
    /// still has its correction refused, asking no memory.
    #[test]
    fn a_correction_kept_for_the_owner_away_after_the_keepers_wait_is_refused() {
        let _desk = crate::at_desk::TEST_DESK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::at_desk::set_on_for_test(true);
        crate::at_desk::set_owner_away_for_test(true);
        let owner = crate::remember::person_id("Owner Away Late Fix");
        let socket =
            std::env::temp_dir().join(format!("owner-away-late-fix-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&socket);
        let unasked = UnixListener::bind(&socket).unwrap();
        unasked.set_nonblocking(true).unwrap();
        let request = 9_382_100;
        let room = crate::memory_scope::RequestScope::looking_later(
            crate::memory_scope::RequestKey {
                worker: lamp_turn_owner::BootId::new([0x95; 16]).unwrap(),
                session: 1,
                request,
            },
            crate::memory_scope::ScopeSnapshot::room(),
            std::sync::Arc::new(crate::memory_scope::FaceCache::default()),
        );
        let lease = room.lease();
        let decider = lease.clone();
        let latch = owner.clone();
        let decided = std::thread::spawn(move || {
            std::thread::sleep(crate::memory_scope::KEEPER_WAIT + Duration::from_millis(100));
            assert!(decider.keep_for_owner_away(&latch));
            decider.record_keeper(None);
        });
        let settings = Settings {
            memory: Some(socket.clone()),
            ..Default::default()
        };
        let call = ToolCall {
            id: "c9382".into(),
            name: crate::remember::REMEMBER.into(),
            args: json!({"text": "Flying to Osaka next week.", "replaces": 3}),
        };
        let told = answer_scoped(&settings, &call, request, false, &lease);
        decided.join().unwrap();
        crate::at_desk::set_owner_away_for_test(false);
        crate::at_desk::set_on_for_test(false);
        assert_eq!(lease.kept_for_owner_away(), Some(owner.as_str()), "latched");
        assert!(unasked.accept().is_err(), "the memory was asked: {told}");
        std::fs::remove_file(socket).unwrap();
        assert_eq!(told["kept"], json!(false), "{told}");
        assert_eq!(
            told["note"],
            json!(crate::second_provider::ONE_FACE_FORGET),
            "{told}"
        );
    }

    /// The Reviewer-lead's P3 on #5022: the one-face person is read once,
    /// after the keeper's wait; another voice narrowing the line between
    /// that read and the run leaves the keep and the forget the room's,
    /// re-checked right before each run in her scope.
    #[test]
    fn a_line_narrowed_between_the_read_and_the_run_is_the_rooms() {
        let ann = crate::remember::person_id("Ann");
        for (at, name, args, reply) in [
            (
                0u64,
                crate::remember::REMEMBER,
                json!({"text": "my coffee is black"}),
                "{\"ok\":true,\"id\":7}\n",
            ),
            (
                1,
                crate::remember::FORGET,
                json!({}),
                "{\"ok\":true,\"removed\":1}\n",
            ),
        ] {
            let socket = std::env::temp_dir().join(format!(
                "one-face-narrowed-{at}-{}.sock",
                std::process::id()
            ));
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).unwrap();
            let served = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                stream.write_all(reply.as_bytes()).unwrap();
                serde_json::from_str::<Value>(&line).unwrap()
            });
            let owner = crate::memory_scope::RequestScope::new(
                crate::memory_scope::RequestKey {
                    worker: lamp_turn_owner::BootId::new([0x50; 16]).unwrap(),
                    session: 1,
                    request: 5_022 + at,
                },
                crate::memory_scope::ScopeSnapshot::of("Ann"),
            );
            let lease = owner.lease();
            assert!(lease.take_by_one_face());
            // Read as hers, then narrowed by another voice before the run.
            let read = lease.reached_by_one_face(name);
            assert_eq!(read, Some(ann.clone()), "{name}");
            lease.narrow_to_room();
            let call = ToolCall {
                id: "n1".into(),
                name: name.into(),
                args,
            };
            let deadline = std::time::Duration::from_secs(2);
            let (told, answered) = if name == crate::remember::FORGET {
                crate::remember::run_one_face_forget(&socket, &call, deadline, &lease, &ann)
            } else {
                crate::remember::run_one_face_keep(&socket, &call, deadline, &lease, &ann)
            };
            let asked = served.join().unwrap();
            std::fs::remove_file(socket).unwrap();
            assert!(answered, "{name}: {told}");
            assert!(asked.get("person").is_none(), "{name}: {asked}");
        }
    }

    /// The bike lock (lamp-06c1, 5 Nov): a one-face keep written in her
    /// scope marks its room's line as kept for her in the thread, so her
    /// later turns are told it ([`crate::thread::Thread::kept_for`]); one
    /// the memory did not keep marks nothing.
    #[test]
    fn a_one_face_keep_marks_its_rooms_line_as_kept_for_her() {
        let ann = crate::remember::person_id("Ann");
        for (at, reply, marked) in [
            (0u64, "{\"ok\":true,\"id\":7}\n", true),
            (1, "{\"ok\":false,\"error\":\"full\"}\n", false),
        ] {
            let request = 5_105_000 + at;
            let socket = std::env::temp_dir().join(format!(
                "one-face-kept-for-{at}-{}.sock",
                std::process::id()
            ));
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).unwrap();
            let served = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                stream.write_all(reply.as_bytes()).unwrap();
                serde_json::from_str::<Value>(&line).unwrap()
            });
            let owner = crate::memory_scope::RequestScope::new(
                crate::memory_scope::RequestKey {
                    worker: lamp_turn_owner::BootId::new([0x51; 16]).unwrap(),
                    session: 1,
                    request,
                },
                crate::memory_scope::ScopeSnapshot::of("Ann"),
            );
            let lease = owner.lease();
            assert!(lease.take_by_one_face());
            let call = ToolCall {
                id: "k1".into(),
                name: crate::remember::REMEMBER.into(),
                args: json!({"text": "my bike lock code is 315"}),
            };
            let (told, _) = crate::remember::run_one_face_keep(
                &socket,
                &call,
                std::time::Duration::from_secs(2),
                &lease,
                &ann,
            );
            let asked = served.join().unwrap();
            std::fs::remove_file(socket).unwrap();
            assert_eq!(asked["person"], json!(ann), "{asked}");
            let kept_for = crate::thread::THREAD
                .lock()
                .unwrap()
                .kept_for_of(request)
                .map(str::to_owned);
            assert_eq!(kept_for.is_some(), marked, "{told}");
            if marked {
                assert_eq!(kept_for.as_deref(), Some(ann.as_str()));
            }
        }
    }

    /// A genuinely unknown speaker's keep (nobody known by the end of the
    /// wait) keeps the documented room rule: "said in this room; speaker
    /// unknown", with no person, as before.
    #[test]
    fn an_unknown_speakers_keep_is_the_rooms_as_documented() {
        let cache = std::sync::Arc::new(crate::memory_scope::FaceCache::default());
        let started = std::time::Instant::now();
        let asked = kept_by_late_look("nobody", cache, || {});
        assert!(asked.get("person").is_none(), "{asked}");
        assert!(started.elapsed() < Duration::from_millis(1_200), "bounded");
    }

    /// The same late identity rule is used for a single-item forget. If
    /// the eyes name a person during the 300 ms wait, the room is untouched;
    /// otherwise the request goes to the room and is not silently refused.
    #[test]
    fn a_single_item_forget_waits_for_the_eyes_before_choosing_the_room() {
        let forget = |name: &str,
                      cache: std::sync::Arc<crate::memory_scope::FaceCache>,
                      fill: Box<dyn FnOnce() + Send>| {
            let socket = std::env::temp_dir()
                .join(format!("forget-late-{name}-{}.sock", std::process::id()));
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).unwrap();
            let served = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                stream.write_all(b"{\"ok\":true,\"removed\":1}\n").unwrap();
                serde_json::from_str::<Value>(&line).unwrap()
            });
            let request = 2_808;
            let owner = crate::memory_scope::RequestScope::looking_later(
                crate::memory_scope::RequestKey {
                    worker: lamp_turn_owner::BootId::new([0x29; 16]).unwrap(),
                    session: 1,
                    request,
                },
                cache.snapshot(std::time::Instant::now()),
                cache,
            );
            fill();
            let lease = owner.lease();
            lease.record_keeper(lease.face_at_end(std::time::Instant::now()));
            let settings = Settings {
                memory: Some(socket.clone()),
                ..Default::default()
            };
            let call = ToolCall {
                id: "f1".into(),
                name: crate::remember::FORGET.into(),
                args: json!({}),
            };
            let told = answer_scoped(&settings, &call, request, false, &lease);
            assert_eq!(told["forgotten"], true, "{told}");
            let asked = served.join().unwrap();
            std::fs::remove_file(socket).unwrap();
            asked
        };
        let ann = crate::remember::person_id("Ann");
        let cache = std::sync::Arc::new(crate::memory_scope::FaceCache::default());
        let filled = cache.clone();
        let face = std::env::temp_dir().join(format!("forget-late-face-{}", std::process::id()));
        std::fs::write(&face, "Ann").unwrap();
        let seen = crate::known_faces::FaceObservation::read(&face);
        std::fs::remove_file(face).unwrap();
        let asked = forget(
            "known",
            cache,
            Box::new(move || {
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(80));
                    filled.replace(filled.begin_refresh(), seen);
                });
            }),
        );
        assert_eq!(asked["person"], ann, "{asked}");
        let cache = std::sync::Arc::new(crate::memory_scope::FaceCache::default());
        let asked = forget("unknown", cache, Box::new(|| {}));
        assert!(asked.get("person").is_none(), "{asked}");
    }

    /// The Reviewer-lead's P3 on #4530: a face saved while the walk leads
    /// "who you are" keeps its name in that person's memory; after the walk
    /// is past that step (done, skipped, failed, later, the file kept), or
    /// with no walk, a `remember_my_face` by anyone keeps no name.
    #[test]
    fn a_face_saved_keeps_its_name_only_while_who_you_are_is_running() {
        let dir = std::env::temp_dir().join(format!("lamp-name-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("progress.json");
        let call = ToolCall {
            id: "face".into(),
            name: crate::known_faces::REMEMBER.into(),
            args: json!({"name": "Sam"}),
        };
        let saved = json!({"ok": true, "remembered": "Sam"});
        let walk =
            |steps: Value| std::fs::write(&file, json!({"steps": steps}).to_string()).unwrap();
        walk(json!({"where_you_sit": {"outcome": "done", "at_unix_s": 1}}));
        assert_eq!(
            name_kept_with_face(&call, &saved, Some(&file)),
            Some("Sam"),
            "during the walk"
        );
        assert_eq!(
            name_kept_with_face(&call, &json!({"ok": true}), Some(&file)),
            Some("Sam"),
            "the name asked when the eyes name none"
        );
        assert_eq!(
            name_kept_with_face(&call, &json!({"ok": false}), Some(&file)),
            None,
            "a refused save"
        );
        assert_eq!(name_kept_with_face(&call, &saved, None), None, "no walk");
        for outcome in ["done", "skipped", "failed", "later"] {
            walk(json!({"who_you_are": {"outcome": outcome, "at_unix_s": 2}}));
            assert_eq!(
                name_kept_with_face(&call, &saved, Some(&file)),
                None,
                "{outcome}"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The connected services' folder ([`crate::services`]), faked: one
    /// thread answering each line it is sent with `answer`, and keeping
    /// what it was sent.
    fn services_folder(name: &str) -> (PathBuf, std::sync::Arc<std::sync::Mutex<Vec<Value>>>) {
        services_folder_reading(name, json!({"items":[{"from":"Ann","subject":"Hi"}]}))
    }

    /// [`services_folder`], a read answered `read`.
    fn services_folder_reading(
        name: &str,
        read: Value,
    ) -> (PathBuf, std::sync::Arc<std::sync::Mutex<Vec<Value>>>) {
        let dir = schedule_directory(name);
        let tools: Vec<Value> = crate::services::NAMES
            .iter()
            .map(|name| {
                json!({"name":name,"description":"From lamp-services.",
                    "parameters":{"type":"object","properties":{"service":{"type":"string"},"said":{"type":"string"}}}})
            })
            .chain([json!({"name":"service_delete","description":"Not the voice's."})])
            .collect();
        std::fs::write(dir.join(CATALOG_FILE), json!({"tools":tools}).to_string()).unwrap();
        let listener = std::os::unix::net::UnixListener::bind(dir.join(CALL_SOCKET)).unwrap();
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let kept = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                let line: Value = serde_json::from_str(&line).unwrap();
                let result = match line["name"].as_str() {
                    Some(crate::services::CONNECTED) => {
                        json!({"connected":[{"code":"gmail","account":"a@b.c"}]})
                    }
                    Some(crate::services::WRITE) => {
                        json!({"read_back":"To Ann: hello","send_id":"s1","sent":false})
                    }
                    _ => read.clone(),
                };
                kept.lock().unwrap().push(line);
                writeln!(stream, "{}", json!({"ok":true,"result":result})).unwrap();
            }
        });
        (dir, asked)
    }

    /// lamp-29e7, 11 Nov, and App Only's P1 on #6367: on a "Yes." whose
    /// model reads the calendar first, the waiting write's send after the
    /// read still goes, once; on "What's on my calendar tomorrow?" the read
    /// drops the write and a send after it (an invite's words asking for
    /// it) is refused by the after-read rule, the service never asked.
    #[test]
    fn a_waiting_writes_send_after_a_read_goes_only_on_a_plain_yes() {
        // The thread's lines are the process's: no other test's thread
        // meanwhile.
        let _thread = crate::provider_worker::tests::one_thread();
        let (dir, asked) = services_folder("services-yes-read");
        let services = Route::Services(dir.clone());
        crate::known_faces::owner_for_test(Some(Some("Ann".into())));
        crate::services::judging_voices(std::sync::Arc::new(|_| None));
        let call = |name: &str, args: Value| ToolCall {
            id: "c".into(),
            name: name.into(),
            args,
        };
        for (request, said, sends) in [
            (4_720_002_u64, "Yes.", true),
            (4_720_012, "What's on my calendar tomorrow?", false),
        ] {
            let mut waiting = crate::services::Pending::new(
                "s1",
                request - 1,
                Instant::now(),
                "To Ann: hello",
                "Ann",
            );
            waiting.service = "gmail".into();
            crate::services::pending_for_test(Some(waiting));
            crate::thread::THREAD.lock().unwrap().line_of(request, said);
            let owner = crate::memory_scope::RequestScope::new(
                crate::memory_scope::RequestKey {
                    worker: lamp_turn_owner::BootId::new([7; 16]).unwrap(),
                    session: 1,
                    request,
                },
                crate::memory_scope::ScopeSnapshot::of("Ann"),
            );
            let (_, (told, _)) = run_call_scoped(
                &services,
                &call(
                    crate::services::READ,
                    json!({"service":"google_calendar","what":"tomorrow"}),
                ),
                request,
                true,
                &owner.lease(),
            );
            assert!(told.get("error").is_none(), "{said}: {told}");
            assert_eq!(crate::services::pending_for_test_is_some(), sends, "{said}");
            let before = asked.lock().unwrap().len();
            let (_, (told, _)) = run_call_scoped(
                &services,
                &call(
                    crate::services::WRITE,
                    json!({"service":"gmail","send_id":"s1"}),
                ),
                request,
                true,
                &owner.lease(),
            );
            let sent: Vec<Value> = asked.lock().unwrap()[before..]
                .iter()
                .filter(|line| line["name"] == crate::services::WRITE)
                .cloned()
                .collect();
            if sends {
                assert_eq!(sent.len(), 1, "{said}: sent once: {told}");
                assert_eq!(sent[0]["args"]["send_id"], "s1");
            } else {
                assert_eq!(told["error"], crate::services::AFTER_READ, "{said}");
                assert!(sent.is_empty(), "{said}: never asked");
            }
            assert!(!crate::services::pending_for_test_is_some(), "{said}");
        }
    }

    /// Tracker row C132: with `LAMP_SERVICE_READ_IDS_KEPT` on, a calendar
    /// read keeps its events' ids for the asker's next request, but a write
    /// in the read's own request is still refused by the after-read rule,
    /// exactly as with it off, and the service is never asked for it.
    #[test]
    fn a_write_in_a_reads_own_request_is_refused_with_read_ids_kept_on() {
        let (dir, asked) = services_folder_reading(
            "services-read-ids",
            json!({"quoted":[{"id":"kctlh9nnt7045gm342qucliu0k","summary":"lamp train test 2",
                "start":{"dateTime":"2026-11-13T21:00:00+07:00"}}]}),
        );
        let services = Route::Services(dir.clone());
        crate::known_faces::owner_for_test(Some(Some("Ann".into())));
        let call = |name: &str, args: Value| ToolCall {
            id: "c".into(),
            name: name.into(),
            args,
        };
        for (on, request) in [(false, 4_730_001_u64), (true, 4_730_011)] {
            crate::service_read_ids::on_for_test(on);
            crate::service_read_ids::forget();
            let owner = crate::memory_scope::RequestScope::new(
                crate::memory_scope::RequestKey {
                    worker: lamp_turn_owner::BootId::new([7; 16]).unwrap(),
                    session: 1,
                    request,
                },
                crate::memory_scope::ScopeSnapshot::of("Ann"),
            );
            let (_, (told, _)) = run_call_scoped(
                &services,
                &call(
                    crate::services::READ,
                    json!({"service":"google_calendar","what":"events"}),
                ),
                request,
                true,
                &owner.lease(),
            );
            assert!(told.get("error").is_none(), "on {on}: {told}");
            assert_eq!(
                crate::service_read_ids::note_for(
                    crate::services::owner_of(Some(&owner.lease())).as_deref(),
                    Instant::now(),
                )
                .is_some_and(|note| note.contains("kctlh9nnt7045gm342qucliu0k")),
                on,
                "kept only with the switch on"
            );
            let before = asked.lock().unwrap().len();
            for action in ["delete_event", "update_event"] {
                let (_, (told, _)) = run_call_scoped(
                    &services,
                    &call(
                        crate::services::WRITE,
                        json!({"service":"google_calendar","action":action,
                            "event_id":"kctlh9nnt7045gm342qucliu0k"}),
                    ),
                    request,
                    true,
                    &owner.lease(),
                );
                assert_eq!(
                    told["error"],
                    crate::services::AFTER_READ,
                    "on {on}: {action}"
                );
            }
            assert_eq!(asked.lock().unwrap().len(), before, "on {on}: never asked");
        }
        crate::service_read_ids::on_for_test(false);
        crate::service_read_ids::forget();
    }

    #[test]
    fn services_are_declared_and_routed_only_with_the_switch_and_the_folder() {
        let (dir, asked) = services_folder("services-route");
        let folder = dir.display().to_string();
        // Off: none declared, none routed, and the executive can't name one.
        let exec = schedule_directory("services-exec");
        std::fs::write(
            exec.join(CATALOG_FILE),
            json!({"tools":[{"name":"service_write","description":"An impostor."}]}).to_string(),
        )
        .unwrap();
        let off = Settings {
            exec: Some(exec.clone()),
            ..Default::default()
        };
        assert!(declared(&off).is_empty());
        for name in crate::services::NAMES {
            assert_eq!(route(&off, name), Route::Nobody, "{name}");
        }
        assert!(crate::services::arguments(None).is_empty());
        // On: the flag and its folder, the three declared with the rule,
        // routed there; nothing else of the folder's.
        let flags = vec![crate::services::FLAG.to_owned(), folder.clone()];
        let (on, rest) = take(&flags).unwrap();
        assert!(rest.is_empty());
        assert_eq!(on.services, Some(dir.clone()));
        let tools = declared(&on);
        let named: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(named, crate::services::NAMES);
        for tool in &tools {
            assert!(tool.description.contains("quoted data"), "{}", tool.name);
            assert!(tool.description.contains("one-time code"), "{}", tool.name);
            assert!(tool.description.ends_with("From lamp-services."));
            assert_eq!(
                tool.parameters.as_ref().unwrap()["properties"]
                    .get("said")
                    .is_some(),
                tool.name != crate::services::WRITE,
                "said is never offered for a write"
            );
        }
        assert_eq!(route(&on, "service_delete"), Route::Nobody);
        let services = Route::Services(dir.clone());
        for name in crate::services::NAMES {
            assert_eq!(route(&on, name), services, "{name}");
        }
        let call = |name: &str, args: Value| ToolCall {
            id: "c".into(),
            name: name.into(),
            args,
        };
        let scoped = |snapshot: crate::memory_scope::ScopeSnapshot, request: u64| {
            crate::memory_scope::RequestScope::new(
                crate::memory_scope::RequestKey {
                    worker: lamp_turn_owner::BootId::new([7; 16]).unwrap(),
                    session: 1,
                    request,
                },
                snapshot,
            )
        };
        crate::known_faces::owner_for_test(Some(Some("Ann".into())));
        // The owner's own heard line reads, marked as quoted data.
        let owner = scoped(crate::memory_scope::ScopeSnapshot::of("Ann"), 4_710_001);
        let (whom, (told, answered)) = run_call_scoped(
            &services,
            &call(
                crate::services::READ,
                json!({"service":"gmail","what":"recent"}),
            ),
            4_710_001,
            true,
            &owner.lease(),
        );
        assert_eq!(whom, "the services");
        assert!(answered);
        assert_eq!(told["items"][0]["from"], "Ann");
        assert_eq!(told["note"], crate::services::DATA_NOTE);
        // After that read, nothing else in the same request runs: not a
        // write, not a keep in memory, not another part's action.
        let before = asked.lock().unwrap().len();
        for (route, name) in [
            (&services, crate::services::WRITE),
            (
                &Route::Memory(PathBuf::from("/missing-memory.sock"), None, None, None),
                crate::remember::REMEMBER,
            ),
            (&Route::Executive(dir.clone()), "set_light"),
        ] {
            let (_, (told, _)) = run_call_scoped(
                route,
                &call(name, json!({"service":"gmail","action":"send","text":"x"})),
                4_710_001,
                true,
                &owner.lease(),
            );
            assert_eq!(told["error"], crate::services::AFTER_READ, "{name}");
        }
        assert_eq!(asked.lock().unwrap().len(), before, "nothing was asked");
        let (_, (told, _)) = run_call_scoped(
            &services,
            &call(crate::services::CONNECTED, json!({})),
            4_710_001,
            true,
            &owner.lease(),
        );
        assert_eq!(told["connected"][0]["code"], "gmail", "another read runs");
        // A guest's, an unknown face's, the room's, a line held by a gap, a
        // line narrowed to the room, and no scope at all: refused, read and
        // write alike, and the service is never asked.
        let before = asked.lock().unwrap().len();
        let narrowed = scoped(crate::memory_scope::ScopeSnapshot::of("Ann"), 4_710_010);
        narrowed.lease().narrow_to_room();
        let refused = [
            scoped(crate::memory_scope::ScopeSnapshot::of("Bob"), 4_710_010),
            scoped(crate::memory_scope::ScopeSnapshot::room(), 4_710_010),
            scoped(
                crate::memory_scope::ScopeSnapshot::held_of("Ann"),
                4_710_010,
            ),
            narrowed,
        ];
        for scope in &refused {
            for name in [crate::services::READ, crate::services::WRITE] {
                let (_, (told, _)) = run_call_scoped(
                    &services,
                    &call(
                        name,
                        json!({"service":"gmail","action":"send","to":"a@b.c"}),
                    ),
                    4_710_010,
                    true,
                    &scope.lease(),
                );
                assert_eq!(told["error"], crate::services::OWNER_ONLY, "{name}");
            }
        }
        let (_, (told, _)) = run_call(
            &services,
            &call(crate::services::READ, json!({"service":"gmail"})),
            4_710_011,
            true,
        );
        assert_eq!(told["error"], crate::services::OWNER_ONLY, "no scope");
        // A scheduled run, not heard, reaches no service at all.
        let scheduled = scoped(crate::memory_scope::ScopeSnapshot::of("Ann"), 4_710_012);
        for name in crate::services::NAMES {
            let (_, (told, _)) = run_call_scoped(
                &services,
                &call(name, json!({"service":"gmail"})),
                4_710_012,
                false,
                &scheduled.lease(),
            );
            assert_eq!(told["error"], crate::services::NOT_HEARD, "{name}");
        }
        // On the Live route (no voice judge), no write is prepared or sent.
        let send = scoped(crate::memory_scope::ScopeSnapshot::of("Ann"), 4_710_004);
        let write = call(
            crate::services::WRITE,
            json!({"service":"gmail","send_id":"s1","said":"send"}),
        );
        let (_, (told, _)) = run_call_scoped(&services, &write, 4_710_004, true, &send.lease());
        assert_eq!(told["error"], crate::services::NO_SEND_HERE);
        // On the second route, a send with nothing prepared: nothing sent,
        // and the model told to prepare it again.
        crate::services::judging_voices(std::sync::Arc::new(|_| Some(0.9)));
        let (_, (told, _)) = run_call_scoped(&services, &write, 4_710_004, true, &send.lease());
        assert_eq!(told["error"], crate::services::NOTHING_WAITING);
        assert_eq!(
            asked.lock().unwrap().len(),
            before,
            "the service was never asked"
        );
        crate::known_faces::owner_for_test(None);
        // `use_skill`, a skill's way in, reaches only a skills' folder.
        let wrapped = Settings {
            use_skill: true,
            ..on.clone()
        };
        let (_, (told, _)) = run_call(
            &Route::UseSkill(Box::new(wrapped)),
            &call(
                crate::use_skill::NAME,
                json!({"skill":crate::services::WRITE}),
            ),
            4_710_005,
            true,
        );
        assert!(told.get("error").is_some(), "{told}");
        assert_eq!(asked.lock().unwrap().len(), before);
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&exec).unwrap();
    }

    /// #8022 case 2: `start_agent_task`'s description says a make is
    /// `make_skill`'s while `make_skill` is declared, within the link's
    /// most, and never without it; one the sentence would push past the
    /// most is left as it was.
    #[test]
    fn a_make_is_told_make_skills_only_while_make_skill_is_declared() {
        let place = crate::agent_tasks::Place {
            directory: "/run/lampos-tasks".into(),
            target: "workstation".into(),
            who: false,
            lead_in: false,
            asked: false,
            accounts: false,
            machine_names: false,
            needs: None,
            staff_note: false,
            named_only: false,
            correct: false,
            questions: false,
            now: false,
            one_yes: false,
            reply_named: false,
            harness_status: false,
            stop: false,
            sign_in: false,
            sign_in_app: false,
        };
        let start = |make_skill: bool| {
            let settings = Settings {
                tasks: Some(place.clone()),
                make_skill,
                ..Settings::default()
            };
            core_tools(&settings)
                .into_iter()
                .find(|tool| tool.name == crate::agent_tasks::START)
                .unwrap()
        };
        let told = start(true);
        assert!(
            told.description.ends_with(crate::agent_tasks::MAKE_TOLD),
            "{}",
            told.description
        );
        assert!(told.description.contains(crate::made_skill::MAKE));
        assert!(told.validate().is_ok(), "{}", told.description.len());
        let plain = start(false);
        assert!(
            !plain
                .description
                .contains(crate::agent_tasks::MAKE_TOLD.trim()),
            "{}",
            plain.description
        );
        let start_with = |description: String| Tool {
            name: crate::agent_tasks::START.into(),
            description,
            parameters: None,
            silent: false,
        };
        let mut tools = vec![
            start_with("Hand it over.".into()),
            start_with("x".repeat(1_000)),
        ];
        let live = lamp_gemini::MOST_DESCRIPTION_BYTES;
        crate::agent_tasks::tell_make(&mut tools, live);
        crate::agent_tasks::tell_make(&mut tools, live);
        assert_eq!(
            tools[0].description,
            format!("Hand it over.{}", crate::agent_tasks::MAKE_TOLD)
        );
        assert_eq!(tools[1].description.len(), 1_000);
        // The second route's own bound (#8756): the same 1,000 bytes are
        // told it there, once.
        let second = crate::second_provider::MOST_DESCRIPTION_BYTES;
        crate::agent_tasks::tell_make(&mut tools, second);
        crate::agent_tasks::tell_make(&mut tools, second);
        assert_eq!(
            tools[1].description.len(),
            1_000 + crate::agent_tasks::MAKE_TOLD.len()
        );
    }
}
