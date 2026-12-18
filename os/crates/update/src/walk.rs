//! A round holds before it fetches while the setup walk is under way
//! (#3689): a lamp updates within the hour of its setup, and its person is
//! then being walked through onboarding by its first voice. The quiet gate
//! keeps a switch off a sentence, not off a walk waiting for someone to sit.
//!
//! Looked at twice: before the fetch, and at each look of the switch's quiet
//! wait, so a walk that began while the round fetched or waited, in its
//! first step before its file, still holds the round before anything is
//! switched (Tests' P2 on #4455).
//!
//! Under way: setup is done and the voice's onboarding file has no outcome
//! for one of [`pai_msgs::ONBOARDING_STEPS`], or has not been written yet
//! while the installed voice unit has onboarding on: the 7071
//! image writes it only at the first step's end, so the walk's hello and
//! its wait for the person to sit have none (Tests' and Third's P2 on
//! #4455). The file is the one that unit names.
//! One that can't be read, or isn't the walk's, is no walk, and so is no
//! file on a lamp whose voice doesn't walk. Held at most [`MOST_HELD`]
//! rounds on a lamp, counted in the records and never reset, so a walk
//! left half done never holds updates for good, and the bound needs no
//! clock (a new lamp's clock may be set after setup ends).
use crate::{
    records,
    round::{Config, VOICE_UNIT},
    setup_lifecycle, unit,
};
use std::{fs, path::Path};

/// The legacy voice's default onboarding file.
pub const PROGRESS: &str = "/var/lib/lampOS/voice/onboarding/progress.json";
/// Rounds a lamp is held for a walk, in all: 2 hours at `serve`'s 900 s.
pub const MOST_HELD: u32 = 8;
/// In the records folder: the rounds held so far.
const HELD: &str = "walk-held";

/// Whether the setup walk is under way on the lamp under `config.root`.
pub fn under_way(config: &Config) -> bool {
    if !setup_lifecycle::done(&config.root) {
        return false;
    }
    let (walks, progress) = file(config);
    let bytes = match fs::read(config.on(&progress)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return walks,
        Err(_) => return false,
    };
    let Ok(file) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return false;
    };
    let Some(steps) = file.get("steps").and_then(serde_json::Value::as_object) else {
        return false;
    };
    pai_msgs::ONBOARDING_STEPS
        .iter()
        .any(|step| !steps.contains_key(*step))
}

/// Whether the walk holds the agents' installs (Hermes, OpenClaw and the
/// taps, [`crate::hermes_schedule::window`]): [`under_way`], on a lamp only.
/// A robot whose installed profile names another id (Reachy Mini) is not
/// onboarded through the app's walk, so its agents install in any round
/// reached, as the product owner asked (Queue #11258): without them it
/// can't take a task. A profile that is missing or doesn't read is the
/// lamp's, as everywhere else in the updater, so a lamp's walk still holds.
pub fn holds_agents(config: &Config) -> bool {
    under_way(config) && !another_robot(config)
}

/// Whether the installed robot profile reads and names a robot other than
/// the lamp.
fn another_robot(config: &Config) -> bool {
    pai_robot_file::RobotFile::read(&config.on(pai_robot_file::ROBOT_PATH))
        .is_ok_and(|robot| robot.id != "lamp")
}

/// Whether the walk holds a round: under way, and no first update after
/// setup owed before the walk began (#6284, crate::first_update), whose
/// round the walk has not begun for. With `LAMP_FIRST_UPDATE` off,
/// [`under_way`] alone.
pub fn holds(config: &Config) -> bool {
    under_way(config) && !crate::first_update::before_walk(config, records::unix_ms())
}

/// Whether the walk has begun: its progress file keeps at least one step's
/// outcome. A walk not yet begun has none, or no file.
pub fn begun(config: &Config) -> bool {
    let (_, progress) = file(config);
    fs::read(config.on(&progress))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|file| {
            file.get("steps")
                .and_then(serde_json::Value::as_object)
                .map(|steps| !steps.is_empty())
        })
        .unwrap_or(false)
}

/// Follow the installed product just as the setup marker and quiet wait
/// do. The old unit can be an alias after migration, and progress left
/// by the other layout must never decide whether a round is forced.
fn file(config: &Config) -> (bool, String) {
    let units = config.on(&config.units);
    let (name, switch, setting, default) = if units.join("pai.target").is_file() {
        (
            "pai-voice.service",
            "PAI_ONBOARDING",
            "PAI_ONBOARDING_FILE",
            "/var/lib/pai/voice/onboarding/progress.json",
        )
    } else {
        (
            VOICE_UNIT,
            "LAMP_ONBOARDING",
            "LAMP_ONBOARDING_FILE",
            PROGRESS,
        )
    };
    let voice = fs::read_to_string(units.join(name)).unwrap_or_default();
    let walks = unit::environment(&voice, switch).as_deref() == Some("on");
    let progress = unit::environment(&voice, setting).unwrap_or_else(|| default.to_owned());
    (walks, progress)
}

/// When the setup walk ended (#5978, the Hermes install's window): the
/// voice's onboarding file's `done_at_unix_ms`, which the walk sets once,
/// once its first done line has played, and keeps through a redo. None
/// while a walk is under way, before it ended, for a walk ended before it
/// was dated, or a file that can't be read.
pub fn ended_at_unix_ms(config: &Config) -> Option<u64> {
    if under_way(config) {
        return None;
    }
    let (_, progress) = file(config);
    let bytes = fs::read(config.on(&progress)).ok()?;
    serde_json::from_slice::<serde_json::Value>(&bytes)
        .ok()?
        .get("done_at_unix_ms")?
        .as_u64()
}

/// What the switch's quiet wait gives up with when a walk begins while it
/// waits (Tests' P2 on #4455): the round fetched, then waited, while the
/// walk's first step had no file yet.
pub const UNDER_WAY: &str = "the setup walk is under way";

/// The rounds held so far in `folder`, or none when the count can't be read.
fn count(folder: &Path) -> Option<u32> {
    match fs::read_to_string(folder.join(HELD)) {
        Ok(text) => text.trim().parse::<u32>().ok(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(0),
        Err(_) => None,
    }
}

/// Whether no round can be held any more: [`MOST_HELD`] spent, or a count
/// that can't be read. Then nothing need look at the walk.
pub fn spent(folder: &Path) -> bool {
    count(folder).is_none_or(|held| held >= MOST_HELD)
}

/// One more round held, counted in `folder`: its number, or none once
/// [`MOST_HELD`] are spent or the count can't be kept, so the round goes on.
pub fn hold(folder: &Path) -> Option<u32> {
    let held = count(folder)?;
    if held >= MOST_HELD {
        return None;
    }
    let now = held + 1;
    records::write_whole(&folder.join(HELD), format!("{now}\n").as_bytes(), 0o644).ok()?;
    Some(now)
}

/// The round's end for held round `round`.
pub fn held(round: u32) -> String {
    format!("{UNDER_WAY}: held, round {round} of {MOST_HELD}")
}
