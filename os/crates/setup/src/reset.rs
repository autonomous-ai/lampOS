//! The reset (#806): the reset button held 5 s and released, as Controls
//! publishes it on `controls/touch`, stops the lamp, wipes the person's data,
//! removes the setup marker and starts setup again: in place on a product lamp
//! (#4500, [`stop_and_wait_keeping`]), else by the plan's reboot.
//!
//! A journal is written durably first, then the setup marker is removed, and
//! only then is the lamp stopped and its data wiped. So a power cut, or a stop
//! that fails, leaves a lamp with no marker and a journal: at the next start
//! the keeper sees no marker and starts only setup, and setup finishes the
//! wipe before anything else (`resume`), with nothing of the lamp running.

use pai_msgs::{TOUCH_EVENT_TTL_US, TouchEvent, TouchGesture, TouchIntent, TouchSource};
use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, Mode, OFlags},
};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
};

mod engine_homes;
mod logs;
pub(crate) mod query;
#[cfg(test)]
mod skill_reset_tests;
mod skill_staging;

pub use engine_homes::{ENGINE_HOMES, forget_engine_homes, plan_engine_homes};
pub use logs::{
    COPY_JOURNAL, LOG_FOLDERS, LogStep, LogsForgotten, TEXT_LOGS, forget_logs, forget_logs_saying,
    plan_logs,
};

/// Where every one of [`System`]'s code steps that removes files finds `/`
/// (the agents', the engines' homes, the logs, the Store apps, the skills
/// put on from a package and `/run`'s folders), for the tests that run the
/// reset through the program (#8671's ARM64 run: with none, a test's reset
/// emptied the CI host's own `/var/log`; Reviewer-four's P2 on #8671: the
/// agents' step still took the host's `/`). Never set on a lamp: unset or
/// empty, it is `/`.
pub const ROOT_ENV: &str = "PAI_SETUP_RESET_ROOT";

/// [`ROOT_ENV`]'s folder, `/` when it is unset or empty.
pub fn system_root() -> PathBuf {
    pai_env::var_os(ROOT_ENV)
        .filter(|root| !root.is_empty())
        .map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

/// `path`, absolute on a lamp, under [`system_root`].
fn under_system_root(path: &str) -> PathBuf {
    system_root().join(path.trim_start_matches('/'))
}

/// The product plan's journal, read by Wi-Fi's restore of an old network
/// ([`wifi_restore_allowed`]).
pub const PRODUCT_JOURNAL: &str = "/var/lib/pai-setup/reset.json";

/// The Wi-Fi file whose rollback and staging copies beside it are wiped with
/// it, matched by name so that a plan installed before them wipes them too.
const WIFI_FILE: &str = "wpa_supplicant-wlan0.conf";

/// What Wi-Fi keeps beside its file: the old network a change may put back
/// (`.conf.lamp-previous`, which the boot's `pai-setup-wifi-restore.service`
/// puts back), and setup's staging copies (Third on #3579).
const WIFI_COPIES: [&str; 3] = [
    "conf.lamp-previous",
    "conf.pai-setup",
    "conf.lamp-setup-tmp",
];

/// The extension setup's staging copy of a file takes (`serve::stage`).
const STAGED: &str = "lamp-setup-tmp";
/// The journal the image keeps on the eMMC (`pai-journal-keep`, #5358):
/// once a reset has wiped the folder of this name, it leaves a mark there
/// with this boot's id, so this boot's shutdown keeps nothing of it. A reset
/// that ends in a reboot, not a start in place (which empties the journal),
/// would otherwise copy the old owner's lines back (Twelve's P2 on #5365).
const KEPT_JOURNAL: &str = "pai-journal";
/// The keep's mark, and where this boot's id is read.
const FORGOTTEN_BOOT: &str = ".forgotten-boot";
const BOOT_ID: &str = "/proc/sys/kernel/random/boot_id";

/// Whether Wi-Fi may put an old network back (`pai-setup wifi-restore`, at
/// boot and after a change helper's stop): never while a reset is
/// journalled, so a reset's wipe of the Wi-Fi cannot be undone from the
/// rollback copy, which the reset wipes before it removes its journal
/// (Third on #3579). A journal that cannot be read counts as there.
pub fn wifi_restore_allowed(journal: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(journal) {
        Ok(_) => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error),
    }
}

/// What is never wiped, whatever a plan says: the software, its update trust,
/// and the system itself.
const PROTECTED: [&str; 12] = [
    "/opt/pai",
    // The rollback updater still verifies releases with the key here.
    "/etc/lampOS/update",
    "/usr",
    "/bin",
    "/sbin",
    "/lib",
    "/boot",
    "/proc",
    "/sys",
    "/dev",
    "/root",
    "/home",
];

const UPDATER: &str = "/opt/lampOS/update/current/lamp-update";

#[test]
fn reset_calls_the_installed_updater_and_cannot_wipe_its_key() {
    let exec = include_str!("../../../deploy/product/lamp-update.service")
        .lines()
        .find_map(|line| line.strip_prefix("ExecStart="))
        .unwrap();
    let mut words = exec.split_whitespace();
    assert_eq!(words.next(), Some(UPDATER));
    let key = words
        .skip_while(|word| *word != "--key-file")
        .nth(1)
        .unwrap();
    let (mut plan, _) = read(include_bytes!("../fixtures/reset-plan-product.json")).unwrap();
    plan.wipe.push(key.into());
    let why = plan.check().unwrap_err();
    assert!(why.contains(key) && why.contains("never wiped"), "{why}");
}

/// The written reset plan. Paths are absolute and plain (no `.` or `..`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// Present once setup is done; a reset removes it.
    pub marker: PathBuf,
    /// Written before the lamp is stopped; removed once the wipe is done.
    pub journal: PathBuf,
    /// The person's data. A file is removed; a directory keeps itself, its
    /// owner and mode, and loses everything in it (systemd units name some
    /// of these directories and would not start without them).
    pub wipe: Vec<PathBuf>,
    /// Run before the wipe: the lamp's parts stopped (`pai-keeper stop
    /// lamp`, or `systemctl stop pai.target` on a lamp put on by
    /// `lamp-update install`, which has no keeper, run with each part of
    /// the target named: [`stop_and_wait`]). If it fails, the lamp reboots
    /// without wiping, into setup, which finishes the wipe with nothing
    /// running.
    pub stop: Vec<String>,
    /// Run after the wipe when setup isn't started in place (#4500): a
    /// keeper's plan, a lamp without setup's unit, a start that fails, or a
    /// stop or wipe that fails.
    pub reboot: Vec<String>,
    /// How `watch-reset` hands the reset to a unit of its own, outside
    /// `pai.target`, so stopping the lamp cannot stop the reset
    /// (`systemd-run --no-block --collect --unit=lamp-setup-wipe`). Empty:
    /// the reset runs in the watcher itself (tests).
    #[serde(default)]
    pub detach: Vec<String>,
}

/// The plan's fields, as [`read`] knows them.
pub const FIELDS: [&str; 6] = ["marker", "journal", "wipe", "stop", "reboot", "detach"];

/// The one field a newer build keeps something back from the reset in
/// (#1680, Third on #2060). This build knows no entry of it yet, so every
/// entry is dropped with a line and what it would keep is wiped: the
/// privacy-safe side, a pairing lost at worst.
pub const KEEP_BACK: &str = "keep_back";

/// What the person is told when a reset is refused (Third on #2060).
pub const SAY_REFUSED: &str = "Nothing was wiped. Update me, then reset again.";

/// Why a written plan is not acted on. Either way no reset runs: nothing is
/// journalled, the marker stays, nothing is wiped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A newer build's plan asks what this build cannot do: a `wipe` entry
    /// of a kind it does not know, or a field it does not know. The person
    /// is told ([`SAY_REFUSED`]) when they hold the button.
    Ahead(String),
    /// The plan does not read, or a known value is bad.
    Bad(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ahead(why) => write!(
                f,
                "the reset plan is a newer build's: {why}; a reset is refused and nothing is wiped (update the lamp, then reset again)"
            ),
            Self::Bad(why) => write!(f, "the plan: {why}"),
        }
    }
}

impl std::error::Error for Refused {}

/// Read a written plan, one version ahead (#1680, the rule agreed on #2060).
/// Anything to wipe is a plain path's text in `wipe`, which every build
/// wipes, so a newer plan's extra path is wiped here too (and still checked
/// against [`PROTECTED`]). A newer build keeps something back only in
/// [`KEEP_BACK`]: an entry this build does not understand there is dropped
/// with a returned line, so the reset wipes more, never less. Everything
/// else this build cannot do refuses the whole reset ([`Refused::Ahead`]):
/// a `wipe` entry that is not a path's text (wiping it as a path could wipe
/// what a newer build keeps, skipping it would keep the person's data), and
/// any other unknown field (it could be a step the reset needs). So a reset
/// is all or nothing, never a half-done one that reads as done.
pub fn read(bytes: &[u8]) -> Result<(Plan, Vec<String>), Refused> {
    let mut value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|error| Refused::Bad(error.to_string()))?;
    let mut notes = Vec::new();
    if let Some(object) = value.as_object_mut() {
        if let Some(field) = object
            .keys()
            .find(|field| *field != KEEP_BACK && !FIELDS.contains(&field.as_str()))
        {
            return Err(Refused::Ahead(format!(
                "field `{field}` is not one this build knows"
            )));
        }
        if let Some(entries) = object.remove(KEEP_BACK) {
            let Some(entries) = entries.as_array() else {
                return Err(Refused::Bad(format!("`{KEEP_BACK}` is a list")));
            };
            for at in 1..=entries.len() {
                notes.push(format!(
                    "reset plan: {KEEP_BACK} entry {at} is not one this build understands; dropped, so what it keeps is wiped"
                ));
            }
        }
    }
    if let Some(entries) = value.get("wipe").and_then(|wipe| wipe.as_array())
        && let Some(at) = entries.iter().position(|entry| !entry.is_string())
    {
        return Err(Refused::Ahead(format!(
            "wipe entry {} is of a kind this build does not know",
            at + 1
        )));
    }
    let plan: Plan =
        serde_json::from_value(value).map_err(|error| Refused::Bad(error.to_string()))?;
    plan.check().map_err(Refused::Bad)?;
    Ok((plan, notes))
}

fn plain(path: &Path) -> bool {
    // Read the text itself: `Path::components` quietly drops a `.` in the
    // middle and a trailing `/`, which would let `/var/lib/./x` through.
    let Some(text) = path.to_str() else {
        return false;
    };
    text.len() > 1
        && text.starts_with('/')
        && text[1..]
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn command(argv: &[String]) -> bool {
    argv.first()
        .is_some_and(|program| plain(Path::new(program)))
        && argv.len() <= 16
        && argv.iter().all(|arg| !arg.is_empty() && arg.len() <= 256)
}

/// The most paths a plan wipes: a bound on a mistaken plan, not a budget. 64 until pai-peek's kept
/// turns (#9211) made the product plan's 65th; 96 leaves room without letting a plan run away.
pub const MOST_WIPES: usize = 96;

impl Plan {
    pub fn check(&self) -> Result<(), String> {
        if !plain(&self.marker) || !plain(&self.journal) {
            return Err("the marker and the journal are absolute, plain paths".into());
        }
        if self.wipe.is_empty() || self.wipe.len() > MOST_WIPES {
            return Err(format!("a plan wipes 1 to {MOST_WIPES} paths"));
        }
        for path in &self.wipe {
            if !plain(path) || path.components().count() < 4 {
                return Err(format!(
                    "{} is not an absolute plain path two levels below a top directory",
                    path.display()
                ));
            }
            if PROTECTED
                .iter()
                .any(|kept| path.starts_with(kept) || Path::new(kept).starts_with(path))
            {
                return Err(format!(
                    "{} is software or system, never wiped",
                    path.display()
                ));
            }
            if self.journal.starts_with(path) {
                return Err("the journal must not be inside a wiped path".into());
            }
        }
        if !command(&self.stop)
            || !command(&self.reboot)
            || (!self.detach.is_empty() && !command(&self.detach))
        {
            return Err("stop and reboot are commands with an absolute program".into());
        }
        Ok(())
    }
}

/// Whether a `controls/touch` event asks for the reset now. Only an enabled
/// Controls (not shadow), on this boot's clock, fresh, with a valid release
/// after 5 s or more of the reset button.
pub fn accept(event: &TouchEvent, clock_id: &str, now_us: u64) -> Result<(), &'static str> {
    event.check().map_err(|_| "invalid touch event")?;
    if event.source != TouchSource::Reset
        || event.gesture != TouchGesture::Hold
        || event.when_quiet != TouchIntent::FactoryReset
    {
        return Err("not the reset button held");
    }
    fresh(event, clock_id, now_us)
}

/// Whether a `controls/touch` event asks for setup's hotspot now
/// (`docs/setup.md`, "Setting the Wi-Fi again"): the reset pinhole let go
/// after 1 to 4 s ([`pai_msgs::setup_press`]), held to the same as
/// [`accept`]: an enabled Controls, this boot's clock, fresh.
pub fn accept_setup_press(
    event: &TouchEvent,
    clock_id: &str,
    now_us: u64,
) -> Result<(), &'static str> {
    event.check().map_err(|_| "invalid touch event")?;
    if event.source != TouchSource::Reset
        || event.gesture != TouchGesture::Tap
        || event.when_quiet != TouchIntent::OpenSetup
    {
        return Err("not the reset pinhole's short press");
    }
    fresh(event, clock_id, now_us)
}

fn fresh(event: &TouchEvent, clock_id: &str, now_us: u64) -> Result<(), &'static str> {
    if !event.enabled {
        return Err("controls is in shadow");
    }
    if event.stamp.clock_id != clock_id {
        return Err("another boot's clock");
    }
    let age = now_us
        .checked_sub(event.stamp.at_us)
        .ok_or("from the future")?;
    if age >= TOUCH_EVENT_TTL_US {
        return Err("stale");
    }
    Ok(())
}

/// What the reset does outside the filesystem. Injected for tests.
pub trait Effects {
    fn run(&mut self, argv: &[String]) -> io::Result<()>;
    /// What a command that only reads printed: the parts of the lamp's
    /// target and whether they stopped ([`stop_and_wait`]).
    fn read(&mut self, argv: &[String]) -> io::Result<String>;
    fn sync(&mut self);
    /// The last resort when the reboot command fails: a lamp left dark with
    /// no marker must still come back, into setup.
    fn force_reboot(&mut self);
    /// Before setup is started in place (#4500): what a reboot cleared by
    /// being memory, [`VOLATILE`], emptied, each folder kept.
    fn clear_volatile(&mut self) -> io::Result<()>;
    /// One of [`FORGET`]'s commands. A lamp's runs bounded, as setup's other
    /// `wpa_cli` and `journalctl` calls are ([`System`]'s, `QUERY_TIMEOUT`);
    /// by default as [`Effects::run`].
    fn forget(&mut self, argv: &[String]) -> io::Result<()> {
        self.run(argv)
    }
    /// The skills a person put on from a package removed,
    /// [`remove_installed_skills`] in [`SKILLS`]; how many.
    fn remove_installed_skills(&mut self) -> io::Result<usize>;
    /// The Store apps a person installed removed, [`remove_installed_apps`]
    /// under [`APPS_FOLDERS`]; how many entries (#7415 piece 8, #7956).
    fn remove_installed_apps(&mut self) -> io::Result<usize>;
    /// Wait for the updater to retire recoverable copies under its lock.
    /// A refusal must leave the reset journal in place for the next attempt.
    fn retire_rename(&mut self) -> io::Result<()>;
    /// Hermes's and OpenClaw's per-person files removed and both programs
    /// kept, [`forget_agents`] in [`AGENT_FOLDERS`] (#6343); how many.
    fn forget_agents(&mut self) -> io::Result<usize>;
    /// Every other engine's home emptied, [`forget_engine_homes`] in
    /// [`ENGINE_HOMES`] (#7771); how many.
    fn forget_engine_homes(&mut self) -> io::Result<usize>;
    /// The text logs and the eMMC log copy emptied, files only,
    /// [`forget_logs`] (#7771); how many. Best effort: an error here is
    /// said and the reset goes on.
    fn forget_logs(&mut self) -> io::Result<usize>;
    /// [`AGENT_USER`]'s own systemd manager, `user@<uid>.service`, its uid
    /// read from [`PASSWD`] at the reset ([`agent_manager_unit`]); none when
    /// there is no such user or the file can't be read (#6343).
    fn agent_manager(&mut self) -> Option<String> {
        agent_manager_unit(&fs::read_to_string(PASSWD).ok()?)
    }
}

/// The product's skills folder (`pai_update::product_skills::FOLDER`).
pub const SKILLS: &str = pai_update::product_skills::FOLDER;

/// What a skill put on from a package keeps beside it,
/// `pai_skills::package::INSTALLED_FROM`, named here so the reset needs no
/// skills crate, and with it no voice (Third on the branch, 1 Nov 11:30); a
/// test holds the two equal.
pub const INSTALLED_FROM: &str = ".package.json";

/// A reset's one pending skill, renamed before deletion so neither the
/// selection mark nor the person's chosen folder name is needed to resume.
const SKILL_PENDING: &str = ".reset-skill-pending";

/// Each skill in `folder` a person put on from a package, made by voice
/// (`PAI_MAKE_SKILL`) or from the Store, removed with its folder: it holds
/// [`INSTALLED_FROM`], which a skill that comes with
/// the lamp never does, so the lamp's own stay, as install and each round
/// put them back. A made skill is the person's, and it outlived the plan's
/// wipes (the Queue, #4710, 1 Nov 02:4x). Not a plan path: the plan empties
/// a path and keeps it, and a plan field this build doesn't know refuses
/// the whole reset. Each selected folder is renamed to [`SKILL_PENDING`]
/// and its parent synced before deleting contents. Resume always finishes
/// that pending folder, even without its package mark. Installer staging
/// and retired folders are selected by their
/// reserved names, even before a package mark was written. A link is passed
/// over and a missing folder removes nothing. Returns removed folders in order.
/// `folder` must be absolute: selection and no-follow deletion use the same
/// root, never the caller's current directory. Relative paths are refused
/// with [`io::ErrorKind::InvalidInput`] before reading any directory.
pub fn remove_installed_skills(folder: &Path) -> io::Result<Vec<PathBuf>> {
    remove_installed_skills_with(folder, &mut || Ok(()))
}

// The callback lets tests interrupt the actual deletion traversal, including
// inside nested folders and immediately after the package mark is unlinked.
fn remove_installed_skills_with(
    folder: &Path,
    after_remove: &mut impl FnMut() -> io::Result<()>,
) -> io::Result<Vec<PathBuf>> {
    if !folder.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the reset's skills folder must be absolute",
        ));
    }
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut skills = Vec::new();
    let pending = folder.join(SKILL_PENDING);
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            if entry.file_name() == SKILL_PENDING {
                return Err(io::Error::other("reset's pending skill is not a directory"));
            }
            continue;
        }
        let skill = entry.path();
        if skill == pending
            || entry
                .file_name()
                .to_str()
                .is_some_and(skill_staging::left_by_a_run)
        {
            skills.push(skill);
            continue;
        }
        match fs::symlink_metadata(skill.join(INSTALLED_FROM)) {
            Ok(_) => skills.push(skill),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    // Finish a prior interruption before reusing the single pending place.
    skills.sort_by_key(|skill| (skill != &pending, skill.clone()));
    if skills.is_empty() {
        return Ok(skills);
    }
    let parent = open_dir(folder)?;
    for skill in &skills {
        if skill != &pending {
            rustix::fs::renameat(&parent, skill.file_name().unwrap(), &parent, SKILL_PENDING)?;
            after_remove()?;
        }
        // No contents are touched until the deletion decision and removal
        // of the person's folder name are durable. A retry needs no marker.
        rustix::fs::fsync(&parent)?;
        after_remove()?;
        let dir = open_dir(&pending)?;
        empty_with(&dir, after_remove)?;
        rustix::fs::fsync(&dir)?;
        after_remove()?;
        rustix::fs::unlinkat(&parent, SKILL_PENDING, AtFlags::REMOVEDIR)?;
        after_remove()?;
        rustix::fs::fsync(&parent)?;
    }
    Ok(skills)
}

/// One of the lamp's agents' folders (#6343): what in it is the program,
/// kept, and the folders the program makes, emptied and kept; everything
/// else in it is the person's and removed.
pub struct AgentFolder {
    pub folder: &'static str,
    pub keep: &'static [&'static str],
    pub empty: &'static [&'static str],
}

/// Hermes's (`pai_update::hermes_install::PLACE`, `HERMES_HOME`) and
/// OpenClaw's (`pai_update::openclaw_install::PLACE`, `STATE`) folders,
/// each by what it keeps, never by what it removes (#6343): Hermes keeps
/// its sessions, memories, keys, databases, pastes and caches under names
/// that change between its releases, and a name the reset does not know is
/// the person's, so it is removed. Not plan paths: a plan empties a path
/// and keeps it, and a plan of 64 paths at most has no room for each.
/// Kept, and why:
/// - Hermes's home (its `HOME`, where its terminal tool runs): `.hermes`
///   (below), `.local` (below), and the shell's `.bashrc` and `.profile`,
///   written again as exactly what the installer writes there
///   ([`HERMES_SHELL_TEXT`]), so a person's `export TOKEN=…` a tool added
///   goes (the Reviewer-lead's P2); `.cache` and `.npm` are emptied and
///   kept. Everything else goes;
/// - `.local`: `bin`, in which only `hermes` ([`HERMES_COMMAND`], the one
///   command the installer publishes there and `hermes_install::present`
///   reads; a script a tool saved there, or a `uv tool` entry point, goes:
///   Thirteen's P2), and `share/uv`'s
///   `python` (the uv-managed Python the installer's `bootstrap_python`
///   puts there, with `HOME` set to Hermes's); a `pip --user` install
///   (`lib`), a `uv tool` install (`share/uv/tools`) and anything else go;
/// - `HERMES_HOME`: the checkout `hermes-agent`, `tools` (uv, ffmpeg),
///   `installs`, the public model lists' caches, and `config.yaml`, cut
///   to lamp-update's install-time settings (no update check, no language
///   servers: `hermes_install::CONFIG`) and Harness's own `hooks:` items
///   ([`cut_hermes_config`]): a person's hooks, `mcp_servers`, skill folders,
///   personality and the rest go; pai-tasks merges the lamp's provider
///   back in at its next start, or once pai-cloud's forwarder token is
///   there again if that comes later (#9083). Its key file `.env` is removed, and
///   written again by pai-tasks with the forwarder's new token;
/// - emptied in `HERMES_HOME`: the folders the installer makes
///   (`stage_config`), the bundled skills among them, which Hermes copies
///   back at its next start, as it writes `SOUL.md` again when missing;
/// - OpenClaw's folder: its Node (`node`), its package (`npm`, `pkg` of
///   earlier installs), npm's cache `.npm`, `.cache`, the lamp's own
///   gateway token `gateway-token`, and `state` (below);
/// - OpenClaw's state: `openclaw.json`, cut to its `gateway` block (the
///   token's auth), which lamp-update writes only at an install
///   ([`cut_openclaw_config`]); pai-tasks merges the rest in at each
///   start, so another provider's key, a channel's token and a person's
///   skill folders or plugins go;
/// - Codex's and Claude Code's folders (`pai_update::codex_install::PLACE`,
///   `claude_install::PLACE`, #9646, #9647): `npm` (the program) and
///   `home`; in `home`, only the one file lamp-update writes there, Codex's
///   `config.toml` and Claude Code's `.claude.json`, each written again as
///   exactly the install's text: a person's sessions, history, logins and
///   anything else go; the work root `work` (`codex_install::WORK`,
///   `claude_install::WORK`: each spoken turn's folder, #9671) kept,
///   emptied;
/// - Gemini CLI's folder (`gemini_install::PLACE`, #10676), as theirs:
///   `npm` and `home` kept, `home` only with its settings
///   `.gemini/settings.json` written again as the install's text (no sign-in is
///   kept there: Gemini CLI signs in with the forwarder token its
///   namespace gives it, #10688, its home a fresh tmpfs each run; anything
///   else goes), `work` kept, emptied;
/// - Grok's folder (`grok_install::PLACE`, #10734), the same: `bin` (its
///   one binary) and `home` kept, `home` only with its `config.toml`
///   written again as the install's text (Grok signs in with the forwarder
///   token its namespace gives it, never a key on disk), `work` kept,
///   emptied.
/// - OpenCode's folder (`opencode_install::PLACE`, #10733), as theirs:
///   `npm` and `home` kept, `home` only with its config `opencode.json`
///   written again as the install's text (no sign-in is kept there:
///   OpenCode signs in with the forwarder token its namespace gives it, its
///   home a fresh tmpfs each run; anything else goes), `work` kept, emptied.
///
/// Beside them, the Hermes a pin change moved aside
/// (`hermes_install::ASIDE`, kept until a new Hermes runs) is removed
/// whole: it holds the old Hermes's sessions, memories and keys; so is the
/// one a pin bump cut off before its rename left staged
/// (`hermes_install::STAGE`), with the person's state carried into it.
pub const AGENT_FOLDERS: [AgentFolder; 19] = [
    AgentFolder {
        folder: "/var/lib/pai-hermes",
        keep: &[".hermes", ".local", ".bashrc", ".profile"],
        empty: &[".cache", ".npm"],
    },
    AgentFolder {
        folder: "/var/lib/pai-hermes/.local",
        keep: &["bin", "share"],
        empty: &[],
    },
    AgentFolder {
        folder: "/var/lib/pai-hermes/.local/bin",
        keep: &[HERMES_COMMAND],
        empty: &[],
    },
    AgentFolder {
        folder: "/var/lib/pai-hermes/.local/share",
        keep: &["uv"],
        empty: &[],
    },
    AgentFolder {
        folder: "/var/lib/pai-hermes/.local/share/uv",
        keep: &["python"],
        empty: &[],
    },
    AgentFolder {
        folder: "/var/lib/pai-hermes/.hermes",
        keep: &[
            "hermes-agent",
            "tools",
            "installs",
            "config.yaml",
            "models_dev_cache.json",
            "models_dev_cache.etag",
            "provider_models_cache.json",
        ],
        empty: &[
            "cron",
            "sessions",
            "logs",
            "pairing",
            "hooks",
            "image_cache",
            "audio_cache",
            "memories",
            "skills",
        ],
    },
    AgentFolder {
        folder: "/var/lib/pai-openclaw",
        keep: &[
            "node",
            "npm",
            "pkg",
            ".npm",
            ".cache",
            "gateway-token",
            "state",
        ],
        empty: &[],
    },
    AgentFolder {
        folder: "/var/lib/pai-openclaw/state",
        keep: &["openclaw.json"],
        empty: &[],
    },
    AgentFolder {
        folder: "/var/lib/pai-codex",
        keep: &["npm", "home"],
        empty: &["work"],
    },
    AgentFolder {
        folder: "/var/lib/pai-codex/home",
        keep: &["config.toml"],
        empty: &[],
    },
    AgentFolder {
        folder: "/var/lib/pai-claude",
        keep: &["npm", "home"],
        empty: &["work"],
    },
    AgentFolder {
        folder: "/var/lib/pai-claude/home",
        keep: &[".claude.json"],
        empty: &[],
    },
    AgentFolder {
        folder: "/var/lib/pai-gemini",
        keep: &["npm", "home"],
        empty: &["work"],
    },
    AgentFolder {
        folder: "/var/lib/pai-gemini/home",
        keep: &[".gemini"],
        empty: &[],
    },
    AgentFolder {
        folder: pai_update::gemini_install::SETTINGS_DIR,
        keep: &["settings.json"],
        empty: &[],
    },
    AgentFolder {
        folder: "/var/lib/pai-grok",
        keep: &["bin", "home"],
        empty: &["work"],
    },
    AgentFolder {
        folder: "/var/lib/pai-grok/home",
        keep: &["config.toml"],
        empty: &[],
    },
    AgentFolder {
        folder: "/var/lib/pai-opencode",
        keep: &["npm", "home"],
        empty: &["work"],
    },
    AgentFolder {
        folder: "/var/lib/pai-opencode/home",
        keep: &["opencode.json"],
        empty: &[],
    },
];

/// What a reset does to one entry of the agents' folders (#6343), as
/// [`plan_agents`] lists it and [`forget_agents`] does it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentStep {
    /// Kept as it is: the program.
    Keep(PathBuf),
    /// Removed, a folder with all it holds.
    Remove(PathBuf),
    /// A folder emptied and kept.
    Empty(PathBuf),
    /// A kept file cut to the lamp's own keys: the top-level key names it
    /// keeps and drops, never their values.
    Cut {
        path: PathBuf,
        kept: Vec<String>,
        dropped: Vec<String>,
    },
}

impl std::fmt::Display for AgentStep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AgentStep::Keep(path) => write!(f, "keep {}", path.display()),
            AgentStep::Remove(path) => write!(f, "remove {}", path.display()),
            AgentStep::Empty(path) => write!(f, "empty {}", path.display()),
            AgentStep::Cut {
                path,
                kept,
                dropped,
            } => write!(
                f,
                "cut {} (keys: kept {}; dropped {})",
                path.display(),
                if kept.is_empty() {
                    "none".into()
                } else {
                    kept.join(", ")
                },
                if dropped.is_empty() {
                    "none".into()
                } else {
                    dropped.join(", ")
                },
            ),
        }
    }
}

/// The Store apps' folders under a root, each emptied and kept (the units name them, and `lamp-apps-folders`
/// makes them again at every boot anyway): the apps' code (`/opt/pai/apps`, which a plan may not wipe: it is
/// [`PROTECTED`]), the helper's marks, and the staged packages.
pub const APPS_FOLDERS: [&str; 3] = [
    "opt/pai/apps",
    "var/lib/pai-apps-state",
    "var/lib/pai-apps-staging",
];

/// Where an app's own data is: systemd's dynamic user makes `/var/lib/private/paiapp-<name>` and a link to it,
/// `/var/lib/paiapp-<name>`; both are the previous owner's.
pub const APP_DATA_PARENTS: [&str; 2] = ["var/lib", "var/lib/private"];
pub const APP_DATA_PREFIX: &str = "paiapp-";

/// What a person's Store apps left, removed at a factory reset (#7415 piece 8, #7956): after "forget everything" no
/// app, its data, its marks or a staged package of the previous owner may remain to start for the next. The
/// units of the apps are stopped before this (the reset's barrier, [`WRITERS`]). Emptied and kept: the three
/// [`APPS_FOLDERS`]; removed with their contents: every `paiapp-*` entry of [`APP_DATA_PARENTS`]. A link is
/// removed, never followed. A missing folder removes nothing. Returns the entries removed, in order.
pub fn remove_installed_apps(root: &Path) -> io::Result<Vec<PathBuf>> {
    if !root.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the reset's root must be absolute",
        ));
    }
    let mut removed = Vec::new();
    let mut take = |entry: PathBuf| -> io::Result<()> {
        match fs::symlink_metadata(&entry) {
            Ok(meta) if meta.is_dir() => fs::remove_dir_all(&entry)?,
            Ok(_) => fs::remove_file(&entry)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        }
        removed.push(entry);
        Ok(())
    };
    for folder in APPS_FOLDERS {
        let folder = root.join(folder);
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let mut names: Vec<PathBuf> = entries
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<io::Result<_>>()?;
        names.sort();
        for entry in names {
            take(entry)?;
        }
    }
    for parent in APP_DATA_PARENTS {
        let parent = root.join(parent);
        let entries = match fs::read_dir(&parent) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            // `/var/lib/private` is root's (0700): the reset runs as root on a lamp, where this never happens; a
            // test that runs the binary as a user has no apps there to remove and must not fail on it.
            Err(error)
                if error.kind() == io::ErrorKind::PermissionDenied
                    && !rustix::process::geteuid().is_root() =>
            {
                continue;
            }
            Err(error) => return Err(error),
        };
        let mut names: Vec<PathBuf> = entries
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<io::Result<_>>()?;
        names.sort();
        for entry in names {
            if entry
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(APP_DATA_PREFIX))
            {
                take(entry)?;
            }
        }
    }
    Ok(removed)
}

/// The person's files in each of [`AGENT_FOLDERS`] under `root` (`/` on a
/// lamp) removed, the program kept; how many entries were removed, emptied
/// or cut. A folder that is missing, or a link, is passed over, so a lamp
/// without Hermes or OpenClaw removes nothing; nothing is followed through
/// a link. Run again after a cut, it finishes what is left.
pub fn forget_agents(root: &Path) -> io::Result<usize> {
    forget_agents_checked(root, &mut |file| openclaw_check(root, file), &mut |line| {
        eprintln!("{line}")
    })
}

/// [`forget_agents`], with `check` run on the new `openclaw.json` before
/// it is renamed into place (#7868), and what the reset says to the
/// journal given to `say`.
pub fn forget_agents_checked(
    root: &Path,
    check: &mut dyn FnMut(&Path) -> Result<(), String>,
    say: &mut dyn FnMut(&str),
) -> io::Result<usize> {
    walk_agents(root, true, &mut Vec::new(), check, say)
}

/// OpenClaw's own check of the reset's cut of `openclaw.json` in `file`
/// (#7868): lamp-update's ([`pai_update::openclaw_install::validate_argv`],
/// `config validate --json` as `lampos`, with the file's own ids), joined
/// to OpenClaw's gateway through its wrapper when the gateway's unit has a
/// `MainPID`, else in OpenClaw's namespace of its own, bounded by
/// [`pai_checked_replace::VALIDATE_WITHIN`]. With no
/// OpenClaw namespace script under `root`, OpenClaw can't run and the cut
/// is written unchecked, said.
fn openclaw_check(root: &Path, file: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let ns = pai_update::openclaw_install::NS;
    if fs::symlink_metadata(root.join(ns.trim_start_matches('/'))).is_err() {
        eprintln!("pai-setup: reset: OpenClaw's openclaw.json cut unchecked: no {ns}");
        return Ok(());
    }
    let owner = fs::metadata(file).map_err(|error| format!("{}: {error}", file.display()))?;
    let joined = pai_update::openclaw_install::gateway_is_running(
        &pai_update::openclaw_install::main_pid_argv(),
    );
    let argv = cut_check_argv(
        &file.to_string_lossy(),
        &owner.uid().to_string(),
        &owner.gid().to_string(),
        joined,
    );
    pai_checked_replace::validate(
        &argv,
        &[("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")],
        pai_checked_replace::VALIDATE_WITHIN,
    )
}

/// The command [`openclaw_check`] runs on the cut in `file`, owned by
/// `uid`:`gid`: `joined` (the gateway's unit has a `MainPID`), through
/// OpenClaw's wrapper into the running gateway; else in OpenClaw's
/// namespace of its own (`pai_update::openclaw_install::validate_argv`).
pub fn cut_check_argv(file: &str, uid: &str, gid: &str, joined: bool) -> Vec<String> {
    pai_update::openclaw_install::validate_argv(uid, gid, file, joined)
}

/// What [`forget_agents`] would do under `root`, one step an entry, with
/// nothing changed (`pai-setup forget-agents --dry-run`): the same walk and
/// the same decisions, only not acted on, so the listing cannot drift from
/// the reset. Nothing is followed through a link.
pub fn plan_agents(root: &Path) -> io::Result<Vec<AgentStep>> {
    let mut steps = Vec::new();
    walk_agents(root, false, &mut steps, &mut |_| Ok(()), &mut |_| {})?;
    Ok(steps)
}

fn walk_agents(
    root: &Path,
    act: bool,
    steps: &mut Vec<AgentStep>,
    check: &mut dyn FnMut(&Path) -> Result<(), String>,
    say: &mut dyn FnMut(&str),
) -> io::Result<usize> {
    if !root.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the reset's agents' root must be absolute",
        ));
    }
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut removed = 0;
    for agent in &AGENT_FOLDERS {
        let folder = root.join(agent.folder.trim_start_matches('/'));
        let dir = match open_dir(&folder) {
            Ok(dir) => dir,
            Err(rustix::io::Errno::NOENT | rustix::io::Errno::NOTDIR | rustix::io::Errno::LOOP) => {
                continue;
            }
            Err(error) => return Err(error.into()),
        };
        let mut names = Vec::new();
        for entry in rustix::fs::Dir::read_from(&dir)? {
            let name = entry?.file_name().to_owned();
            let bytes = name.as_bytes();
            if bytes == b"." || bytes == b".." {
                continue;
            }
            if agent.keep.iter().any(|kept| kept.as_bytes() == bytes) {
                steps.push(AgentStep::Keep(folder.join(OsStr::from_bytes(bytes))));
            } else {
                names.push(name);
            }
        }
        names.sort();
        for name in names {
            let path = folder.join(OsStr::from_bytes(name.as_bytes()));
            let stat = match rustix::fs::statat(&dir, name.as_c_str(), AtFlags::SYMLINK_NOFOLLOW) {
                Ok(stat) => stat,
                Err(rustix::io::Errno::NOENT) => continue,
                Err(error) => return Err(error.into()),
            };
            let emptied = agent
                .empty
                .iter()
                .any(|kept| kept.as_bytes() == name.as_bytes());
            if is_dir(&stat) {
                let child = rustix::fs::openat(&dir, name.as_c_str(), flags, Mode::empty())?;
                let had = rustix::fs::Dir::read_from(&child)?
                    .filter_map(Result::ok)
                    .any(|entry| !matches!(entry.file_name().to_bytes(), b"." | b".."));
                if emptied {
                    steps.push(AgentStep::Empty(path));
                    if act {
                        empty(&child)?;
                        rustix::fs::fsync(&child)?;
                    }
                    removed += usize::from(had);
                    continue;
                }
                steps.push(AgentStep::Remove(path));
                if act {
                    empty(&child)?;
                    rustix::fs::unlinkat(&dir, name.as_c_str(), AtFlags::REMOVEDIR)?;
                }
            } else {
                steps.push(AgentStep::Remove(path));
                if act {
                    rustix::fs::unlinkat(&dir, name.as_c_str(), AtFlags::empty())?;
                }
            }
            removed += 1;
        }
        if act {
            rustix::fs::fsync(&dir)?;
        }
    }
    // The Hermes moved aside, and the one a cut-off pin bump staged with
    // the person's state carried into it (#9305), each removed whole.
    for hermes in [
        pai_update::hermes_install::ASIDE,
        pai_update::hermes_install::STAGE,
    ] {
        removed += usize::from(remove_whole(root, Path::new(hermes), act, steps)?);
    }
    // Cutover can move a foreign home whole to ASIDE, including its state.
    // Also remove the staged homes and interrupted switch receipt (#7771).
    for staged in [
        pai_update::openclaw_install::ASIDE,
        OPENCLAW_NEXT,
        OPENCLAW_INTERRUPTED,
        OPENCLAW_INTERRUPTED_ID,
    ] {
        removed += usize::from(remove_whole(root, Path::new(staged), act, steps)?);
    }
    let kept = Kept { root, act };
    removed += usize::from(kept.cut(
        pai_update::hermes_install::HERMES_HOME,
        "config.yaml",
        cut_hermes_config,
        yaml_keys,
        steps,
        CutCheck {
            check: &mut |_| Ok(()),
            say: &mut |_| {},
        },
    )?);
    removed += usize::from(kept.cut(
        OPENCLAW_STATE,
        "openclaw.json",
        cut_openclaw_config,
        json_keys,
        steps,
        CutCheck { check, say },
    )?);
    for shell in [".bashrc", ".profile"] {
        removed += usize::from(kept.cut(
            pai_update::hermes_install::PLACE,
            shell,
            |_| Some(HERMES_SHELL_TEXT.as_bytes().to_vec()),
            |_| Vec::new(),
            steps,
            CutCheck {
                check: &mut |_| Ok(()),
                say: &mut |_| {},
            },
        )?);
    }
    // Codex's, Claude Code's, Gemini CLI's, Grok's and OpenCode's one file each, as their install writes it.
    for (folder, name, cut) in [
        (
            pai_update::codex_install::HOME,
            "config.toml",
            (|_| Some(pai_update::codex_install::CONFIG_TEXT.as_bytes().to_vec()))
                as fn(&[u8]) -> Option<Vec<u8>>,
        ),
        (pai_update::claude_install::HOME, ".claude.json", |_| {
            Some(pai_update::claude_install::SEED_TEXT.as_bytes().to_vec())
        }),
        (
            pai_update::gemini_install::SETTINGS_DIR,
            "settings.json",
            |_| Some(pai_update::gemini_install::CONFIG_TEXT.as_bytes().to_vec()),
        ),
        (pai_update::grok_install::HOME, "config.toml", |_| {
            Some(pai_update::grok_install::CONFIG_TEXT.as_bytes().to_vec())
        }),
        (pai_update::opencode_install::HOME, "opencode.json", |_| {
            Some(
                pai_update::opencode_install::CONFIG_TEXT
                    .as_bytes()
                    .to_vec(),
            )
        }),
    ] {
        removed += usize::from(kept.cut(
            folder,
            name,
            cut,
            |_| Vec::new(),
            steps,
            CutCheck {
                check: &mut |_| Ok(()),
                say: &mut |_| {},
            },
        )?);
    }
    Ok(removed)
}

/// What the Hermes installer writes in Hermes's `.bashrc` and `.profile`
/// (`append_shell_path` with `SHELL_PATH_LINE`, `SHELL=/bin/sh`), and all
/// a reset leaves there: `.local/bin` on `PATH`.
pub const HERMES_SHELL_TEXT: &str = "\n# Hermes Agent command\ncase \":$PATH:\" in *\":$HOME/.local/bin:\"*) ;; *) export PATH=\"$HOME/.local/bin:$PATH\" ;; esac\n";

/// The `hermes` command's name in `.local/bin`, the file name of
/// [`pai_update::hermes_install::HERMES`] (a test checks they agree).
pub const HERMES_COMMAND: &str = "hermes";

/// OpenClaw's staged trees beside its live home, lamp-update's names
/// (`openclaw_install/staged.rs`, private there; a test checks they agree):
/// the next install's whole home, an interrupted switch's home and its
/// receipt. Each is removed whole by [`forget_agents`] when there (#7771).
pub const OPENCLAW_NEXT: &str = "/var/lib/pai-openclaw.next";
pub const OPENCLAW_INTERRUPTED: &str = "/var/lib/pai-openclaw.interrupted";
pub const OPENCLAW_INTERRUPTED_ID: &str = "/var/lib/pai-openclaw.interrupted-id";

/// OpenClaw's state folder (`pai_update::openclaw_install::STATE`).
const OPENCLAW_STATE: &str = "/var/lib/pai-openclaw/state";

/// A kept settings file larger than this is not read but removed.
const MOST_KEPT: u64 = 1 << 20;

/// `path` under `root` removed whole (when `act`), a link as a link,
/// nothing followed on the way; whether there was one. A missing parent or
/// entry, or a parent reached only through a link, is passed over, as
/// [`forget_agents`] passes over its folders; any other error is returned,
/// so the reset fails closed.
fn remove_whole(
    root: &Path,
    path: &Path,
    act: bool,
    steps: &mut Vec<AgentStep>,
) -> io::Result<bool> {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::other("a removed path has a parent and a name"));
    };
    let parent_path = root.join(parent.strip_prefix("/").unwrap_or(parent));
    let parent = match open_dir(&parent_path) {
        Ok(parent) => parent,
        Err(rustix::io::Errno::NOENT | rustix::io::Errno::NOTDIR | rustix::io::Errno::LOOP) => {
            return Ok(false);
        }
        Err(error) => return Err(error.into()),
    };
    let there = remove_at(&parent, name, act)?;
    if there {
        steps.push(AgentStep::Remove(parent_path.join(name)));
    }
    Ok(there)
}

/// `name` in `dir` removed (when `act`), a folder with all it holds;
/// whether it was there.
fn remove_at(dir: &OwnedFd, name: impl rustix::path::Arg + Copy, act: bool) -> io::Result<bool> {
    let stat = match rustix::fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => stat,
        Err(rustix::io::Errno::NOENT) => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    if !act {
        return Ok(true);
    }
    if is_dir(&stat) {
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let child = rustix::fs::openat(dir, name, flags, Mode::empty())?;
        empty(&child)?;
        rustix::fs::unlinkat(dir, name, AtFlags::REMOVEDIR)?;
    } else {
        rustix::fs::unlinkat(dir, name, AtFlags::empty())?;
    }
    rustix::fs::fsync(dir)?;
    Ok(true)
}

/// The top-level key names of a YAML file as [`cut_hermes_config`] reads
/// it: column-0 `key:` lines.
fn yaml_keys(text: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(text)
        .lines()
        .filter(|line| !line.starts_with([' ', '#', '-']))
        .filter_map(top_key)
        .map(str::to_owned)
        .collect()
}

/// The top-level key names of a JSON object.
fn json_keys(text: &[u8]) -> Vec<String> {
    match serde_json::from_slice(text) {
        Ok(serde_json::Value::Object(all)) => all.keys().cloned().collect(),
        _ => Vec::new(),
    }
}

/// What a kept file's cut is checked by before it lands, and what it says
/// when the check does not take it (#7868, [`Kept::cut`]).
struct CutCheck<'a> {
    check: &'a mut dyn FnMut(&Path) -> Result<(), String>,
    say: &'a mut dyn FnMut(&str),
}

/// The kept settings files' cut, acted on or only listed.
struct Kept<'a> {
    root: &'a Path,
    act: bool,
}

impl Kept<'_> {
    /// A kept settings file `name` in `folder` under the root cut by `cut`
    /// to the lamp's own keys, in place, its owner and mode kept; whether it
    /// changed. A file that is not a regular one, is too large, or that
    /// `cut` can't read (`None`) is removed: a reset fails toward wiping.
    /// The cut is written beside it (`lamp_checked_replace`, the one checked
    /// replace) and renamed over it, so a cut stopped half-way leaves the
    /// old file whole and the leftover, a name the folder does not keep, is
    /// removed by the next run. `check` runs on the new file first (#7868:
    /// OpenClaw's own config check for `openclaw.json`): not taken
    /// (refused, past its time, not started), nothing is left beside it,
    /// the old file is removed too, as a file `cut` can't read is, so no
    /// person's key outlives the reset, `say` gets why (never a value),
    /// and the reset goes on. A missing folder or file is nothing to do.
    /// `keys` names the top-level keys for the step listed, never their
    /// values.
    fn cut(
        &self,
        folder: &str,
        name: &str,
        cut: fn(&[u8]) -> Option<Vec<u8>>,
        keys: fn(&[u8]) -> Vec<String>,
        steps: &mut Vec<AgentStep>,
        CutCheck { check, say }: CutCheck<'_>,
    ) -> io::Result<bool> {
        use std::io::Read;
        use std::os::fd::AsFd;
        let folder = self.root.join(folder.trim_start_matches('/'));
        let path = folder.join(name);
        let dir = match open_dir(&folder) {
            Ok(dir) => dir,
            Err(rustix::io::Errno::NOENT | rustix::io::Errno::NOTDIR | rustix::io::Errno::LOOP) => {
                return Ok(false);
            }
            Err(error) => return Err(error.into()),
        };
        let stat = match rustix::fs::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) => stat,
            Err(rustix::io::Errno::NOENT) => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        // Listed again below with what is done to it.
        steps.retain(|step| *step != AgentStep::Keep(path.clone()));
        // Seventh's P2 on #7872: held from the read to the rename, as
        // pai-tasks' and lamp-update's writers of `openclaw.json` hold it.
        // Not had in time, as a check not taken: removed.
        if self.act
            && let Err(error) =
                pai_checked_replace::lock(dir.as_fd(), pai_checked_replace::LOCK_WITHIN)
        {
            steps.push(AgentStep::Remove(path));
            remove_at(&dir, name, true)?;
            say(&format!(
                "pai-setup: reset: {} removed: its cut was not taken: {error}",
                folder.join(name).display()
            ));
            return Ok(true);
        }
        let regular =
            rustix::fs::FileType::from_raw_mode(stat.st_mode) == rustix::fs::FileType::RegularFile;
        if !regular || stat.st_size as u64 > MOST_KEPT {
            steps.push(AgentStep::Remove(path));
            return remove_at(&dir, name, self.act);
        }
        let file = rustix::fs::openat(
            &dir,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        let mut text = Vec::new();
        File::from(file)
            .take(MOST_KEPT + 1)
            .read_to_end(&mut text)?;
        let Some(new) = cut(&text) else {
            steps.push(AgentStep::Remove(path));
            return remove_at(&dir, name, self.act);
        };
        if new == text {
            steps.push(AgentStep::Keep(path));
            return Ok(false);
        }
        let kept = keys(&new);
        let dropped = keys(&text)
            .into_iter()
            .filter(|key| !kept.contains(key))
            .collect();
        steps.push(AgentStep::Cut {
            path,
            kept,
            dropped,
        });
        if !self.act {
            return Ok(true);
        }
        let mut refused = None;
        let written = pai_checked_replace::replace_checked_in(
            dir.as_fd(),
            &folder,
            OsStr::new(name),
            &new,
            Mode::from_raw_mode(stat.st_mode),
            Some((
                rustix::fs::Uid::from_raw(stat.st_uid),
                rustix::fs::Gid::from_raw(stat.st_gid),
            )),
            &mut |file| check(file).inspect_err(|why| refused = Some(why.clone())),
        );
        match (written, refused) {
            (Ok(()), _) => Ok(true),
            (Err(_), Some(why)) => {
                // A reset fails toward wiping: the person's keys never
                // outlive it. lamp-update's next round has Harness's
                // one-shot write the `gateway` block again into a config
                // that has none, with no install run (#7868).
                remove_at(&dir, name, true)?;
                say(&format!(
                    "pai-setup: reset: {} removed: its cut was not taken: {why}",
                    folder.join(name).display()
                ));
                Ok(true)
            }
            (Err(error), None) => Err(error),
        }
    }
}

/// Hermes's `config.yaml` cut to what the lamp wrote (#6343): the keys of
/// `pai_update::hermes_install::CONFIG`, written again with their values,
/// and Harness's own entries of the top-level `hooks:` block
/// ([`harness_hooks`]). Everything else, a
/// person's `mcp_servers`, `skills.external_dirs`, personality and the
/// rest, goes; pai-tasks merges the lamp's provider back in at its next
/// start (or as pai-cloud's forwarder token comes, #9083), and with `PAI_AGENT_SERVICES=on` the lamp's own
/// `mcp_servers.pai-services` entry too (cut here with the person's, so
/// nothing a person wrote beside it or into it survives). The workspace has no YAML crate, so it is read line by line, as
/// pai-tasks's `hermes_config` reads it, over the block style Hermes and
/// Harness write. A file it can't read so (not UTF-8, a tab, a document
/// marker, a top-level line that is not a key, `hooks` twice) is `None`,
/// and the reset removes it rather than keep what it can't sort.
pub fn cut_hermes_config(text: &[u8]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(text).ok()?;
    let mut hooks: Option<Vec<&str>> = None;
    let mut in_hooks = false;
    let mut in_key = false;
    for line in text.lines() {
        let trimmed = line.trim();
        let blank = trimmed.is_empty() || trimmed.starts_with('#');
        if line.contains('\t') && !trimmed.starts_with('#') {
            return None;
        }
        if trimmed == "---" || trimmed == "..." || trimmed.starts_with("--- ") {
            return None;
        }
        let top = !blank && !line.starts_with(' ');
        // PyYAML writes a list under a key at the key's own indent.
        let list_item = line.starts_with("- ") || line == "-";
        if top && !(list_item && in_key) {
            let key = top_key(line)?;
            in_key = true;
            in_hooks = key == "hooks";
            if in_hooks {
                if hooks.is_some() {
                    return None;
                }
                hooks = Some(vec![line]);
            }
            continue;
        }
        if in_hooks && let Some(lines) = hooks.as_mut() {
            lines.push(line);
        }
    }
    let mut out = String::new();
    let mut tops: Vec<&str> = Vec::new();
    for (key, _) in pai_update::hermes_install::CONFIG {
        let (top, _) = key.split_once('.')?;
        if !tops.contains(&top) {
            tops.push(top);
        }
    }
    for top in tops {
        out.push_str(top);
        out.push_str(":\n");
        for (key, value) in pai_update::hermes_install::CONFIG {
            if let Some((_, sub)) = key.split_once('.').filter(|(at, _)| *at == top) {
                out.push_str(&format!("  {sub}: {value}\n"));
            }
        }
    }
    if let Some(lines) = hooks {
        out.push_str(&harness_hooks(&lines));
    }
    Some(out.into_bytes())
}

/// The `hooks:` block's lines cut to Harness's own entries (the
/// Reviewer-lead's P3): under each event, only the list items whose
/// `command` starts with `harness hook `; an event left with none, and the
/// block left with no event, go. A person's hook, whose command can carry
/// a token, goes, as does anything not in the block style Harness writes
/// (an inline value, a comment, a nested mapping outside an item).
fn harness_hooks(lines: &[&str]) -> String {
    let Some((first, body)) = lines.split_first() else {
        return String::new();
    };
    let inline = first
        .split_once(':')
        .map(|(_, rest)| rest.trim())
        .unwrap_or("");
    if !(inline.is_empty() || inline.starts_with('#')) {
        return String::new();
    }
    let content = |line: &&&str| {
        let trimmed = line.trim();
        !trimmed.is_empty() && !trimmed.starts_with('#')
    };
    let is_item = |line: &str| {
        let trimmed = line.trim_start();
        trimmed.starts_with("- ") || trimmed == "-"
    };
    let indent = |line: &str| line.len() - line.trim_start_matches(' ').len();
    let body: Vec<&str> = body.iter().filter(content).copied().collect();
    let Some(events_at) = body
        .iter()
        .filter(|line| !is_item(line))
        .map(|line| indent(line))
        .min()
    else {
        return String::new();
    };
    // (event line, whether it stands alone, its items' lines)
    let mut events: Vec<(&str, bool, Vec<Vec<&str>>)> = Vec::new();
    for line in body {
        if !is_item(line) && indent(line) == events_at {
            let alone = line
                .split_once(':')
                .is_some_and(|(_, rest)| rest.trim().is_empty());
            events.push((line, alone, Vec::new()));
        } else if let Some((_, _, items)) = events.last_mut() {
            if is_item(line) {
                items.push(vec![line]);
            } else if let Some(item) = items.last_mut() {
                item.push(line);
            } else {
                // A mapping under the event, not a list: not Harness's.
                events.last_mut().unwrap().1 = false;
            }
        }
    }
    let harness = |item: &Vec<&str>| {
        let mut commands = 0;
        let fits = item.iter().all(|line| {
            let line = line.trim_start();
            let line = line.strip_prefix('-').unwrap_or(line).trim_start();
            let Some((key, value)) = line.split_once(':') else {
                return false;
            };
            let value = unquoted(value.trim());
            match key {
                "command" => {
                    commands += 1;
                    harness_command(value)
                }
                "matcher" => value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"*|._-".contains(&byte)),
                "timeout" => !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()),
                _ => false,
            }
        });
        fits && commands == 1
    };
    let mut out = String::new();
    for (event, alone, items) in events {
        let kept: Vec<&Vec<&str>> = items.iter().filter(|item| harness(item)).collect();
        if !alone || kept.is_empty() {
            continue;
        }
        out.push_str(event);
        out.push('\n');
        for line in kept.into_iter().flatten() {
            out.push_str(line);
            out.push('\n');
        }
    }
    if out.is_empty() {
        return out;
    }
    format!("{first}\n{out}")
}

/// A YAML scalar with one pair of matching quotes taken off.
fn unquoted(value: &str) -> &str {
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner;
        }
    }
    value
}

/// Harness's own hook command, exactly: `harness hook` and its engine and
/// event (`harness hook hermes session-start`), one or two plain words
/// with nothing after them, so no shell text rides along (Thirteen's P3).
fn harness_command(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("harness hook ") else {
        return false;
    };
    let words: Vec<&str> = rest.split(' ').collect();
    (1..=2).contains(&words.len())
        && words.iter().all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        })
}

/// The key of a top-level `key:` or `key: value` line, quotes allowed;
/// `None` for any other line.
fn top_key(line: &str) -> Option<&str> {
    if line.starts_with(['-', '{', '[']) {
        return None;
    }
    let (key, rest) = if let Some(quoted) = line.strip_prefix('"') {
        let end = quoted.find('"')?;
        (&quoted[..end], &quoted[end + 1..])
    } else if let Some(quoted) = line.strip_prefix('\'') {
        let end = quoted.find('\'')?;
        (&quoted[..end], &quoted[end + 1..])
    } else {
        let end = line.find(':')?;
        (&line[..end], &line[end..])
    };
    let rest = rest.strip_prefix(':')?;
    (!key.is_empty() && (rest.is_empty() || rest.starts_with(' '))).then_some(key)
}

/// OpenClaw's `openclaw.json` cut to its top-level `gateway` key, the
/// gateway's auth lamp-update wrote at the install (#6343); `{}` without
/// one. pai-tasks merges the lamp's own keys back in at each start. A file
/// that is not a JSON object is `None`, and the reset removes it.
pub fn cut_openclaw_config(text: &[u8]) -> Option<Vec<u8>> {
    let serde_json::Value::Object(mut all) = serde_json::from_slice(text).ok()? else {
        return None;
    };
    let mut kept = serde_json::Map::new();
    if let Some(gateway) = all.remove("gateway") {
        kept.insert("gateway".into(), gateway);
    }
    let mut out = serde_json::to_vec_pretty(&serde_json::Value::Object(kept)).ok()?;
    out.push(b'\n');
    Some(out)
}

/// What a part keeps in `/run` past its own stop: the tmpfiles' folders (the
/// bus's latest messages, which can say a person's name or words, the app's
/// photos for the eyes, the app's attachments for the voice, the eyes'
/// sitting kept across a restart, the
/// folder of `camera/image`'s frame (a picture of the room), and
/// the apps' socket folder, whose old socket a reset must not leave) and each
/// `RuntimeDirectory=` its unit
/// keeps (`RuntimeDirectoryPreserve=yes`: the voice's, with the thread's
/// set-aside words and the room, the records', pai-seen's, with the
/// eyes' visits file, pai-controls', with only the touch strip's device
/// claim, and the eyes', made at boot by the tmpfiles too and kept across
/// their stop so pai-seen's and pai-npu's hides hold, #10243: its frames,
/// full look, known name and sockets, which the eyes' unit empties at each
/// start and stop). Every other `RuntimeDirectory=` is
/// removed by systemd as its unit stops. A reboot empties `/run`; a reset
/// that starts setup in place empties these, with every part stopped.
pub const VOLATILE: [&str; 11] = [
    // Wipe the real tmpfiles directory. The product name is a symlink.
    pai_update::UPDATE_BUS_ROOT,
    "/run/pai-apps",
    "/run/pai-photos",
    "/run/pai-attachments",
    "/run/pai-eyes-kept",
    "/run/pai-eyes-image",
    "/run/pai-eyes",
    "/run/pai-seen",
    "/run/pai-voice",
    "/run/pai-records",
    "/run/pai-controls",
];

pub struct System;

impl Effects for System {
    fn run(&mut self, argv: &[String]) -> io::Result<()> {
        let status = Command::new(&argv[0]).args(&argv[1..]).status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("{} ended with {status}", argv[0])))
        }
    }
    fn read(&mut self, argv: &[String]) -> io::Result<String> {
        query::read(argv)
    }
    fn sync(&mut self) {
        rustix::fs::sync();
    }
    fn force_reboot(&mut self) {
        rustix::fs::sync();
        #[cfg(target_os = "linux")]
        let _ = rustix::system::reboot(rustix::system::RebootCommand::Restart);
    }
    fn clear_volatile(&mut self) -> io::Result<()> {
        for folder in VOLATILE {
            wipe(&under_system_root(folder))?;
        }
        Ok(())
    }
    fn forget(&mut self, argv: &[String]) -> io::Result<()> {
        run_within(argv, crate::wifi::QUERY_TIMEOUT)
    }
    fn remove_installed_skills(&mut self) -> io::Result<usize> {
        remove_installed_skills(&under_system_root(SKILLS)).map(|removed| removed.len())
    }
    fn remove_installed_apps(&mut self) -> io::Result<usize> {
        remove_installed_apps(&system_root()).map(|removed| removed.len())
    }
    fn retire_rename(&mut self) -> io::Result<()> {
        // This fixed path survives the rename. Only the updater knows which
        // generations are recoverable. Wait for its decision, never detach it.
        let status = Command::new(under_system_root(UPDATER))
            .arg("retire-rename")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()?;
        if !status.success() {
            return Err(io::Error::other("updater did not confirm retirement"));
        }
        Ok(())
    }
    fn forget_agents(&mut self) -> io::Result<usize> {
        forget_agents(&system_root())
    }
    fn forget_engine_homes(&mut self) -> io::Result<usize> {
        forget_engine_homes(&system_root())
    }
    fn forget_logs(&mut self) -> io::Result<usize> {
        forget_logs(&system_root())
    }
}

/// `argv` run and killed with its children once `most` has passed
/// ([`crate::wifi::within`]): a stuck journald or wpa_supplicant never holds
/// back setup's start in place (the Reviewer-lead's P3 on #4533).
pub fn run_within(argv: &[String], most: std::time::Duration) -> io::Result<()> {
    let mut command = Command::new(&argv[0]);
    command.args(&argv[1..]);
    let (status, _) = crate::wifi::within(&mut command, most)?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{} ended with {status}", argv[0])))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "step", content = "path")]
pub enum Step {
    Journal,
    Stopped,
    Wiped(PathBuf),
    MarkerRemoved,
    JournalRemoved,
    /// Skills put on from a package removed, [`remove_installed_skills`]: by
    /// count, never by name, since a made skill's name is the person's words
    /// and the journal outlives the reset (Reviewer-two's P3 on the branch).
    InstalledSkillsRemoved,
    InstalledAppsRemoved,
    /// Hermes's and OpenClaw's per-person files removed, [`forget_agents`]
    /// (#6343): by count, never by name.
    AgentsForgotten,
    /// Every other engine's home emptied, [`forget_engine_homes`] (#7771):
    /// by count, never by name.
    EngineHomesEmptied,
    /// The text logs and the eMMC log copy emptied, [`forget_logs`]
    /// (#7771): by count.
    LogsForgotten,
    /// Setup and what a boot starts, started in place of a reboot (#4500).
    Started,
    Rebooting,
}

fn sync_parent(path: &Path) -> io::Result<()> {
    match path.parent() {
        Some(parent) => File::open(parent)?.sync_all(),
        None => Ok(()),
    }
}

fn write_journal(path: &Path) -> io::Result<()> {
    let temporary = path.with_extension("tmp");
    let _ = fs::remove_file(&temporary);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    file.write_all(b"{\"reset\":\"wiping\",\"version\":1}\n")?;
    file.sync_all()?;
    fs::rename(&temporary, path)?;
    sync_parent(path)
}

fn remove_if_present(path: &Path) -> io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => {
            sync_parent(path)?;
            Ok(true)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Open a directory one component at a time from `/`, following no link at
/// any level, so a part that swaps a directory for a link mid-wipe makes the
/// wipe fail rather than reach outside the plan.
fn open_dir(path: &Path) -> rustix::io::Result<OwnedFd> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut fd = rustix::fs::open("/", flags, Mode::empty())?;
    for part in path.components().skip(1) {
        fd = rustix::fs::openat(&fd, part.as_os_str(), flags, Mode::empty())?;
    }
    Ok(fd)
}

fn is_dir(stat: &rustix::fs::Stat) -> bool {
    rustix::fs::FileType::from_raw_mode(stat.st_mode) == rustix::fs::FileType::Directory
}

/// Remove everything inside the open directory, by handle.
fn empty(dir: &OwnedFd) -> io::Result<()> {
    empty_with(dir, &mut || Ok(()))
}

/// Empty by handle, with an interruption point after each removed entry.
fn empty_with(dir: &OwnedFd, after_remove: &mut impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let mut names = Vec::new();
    for entry in rustix::fs::Dir::read_from(dir)? {
        let name = entry?.file_name().to_owned();
        if name.as_bytes() != b"." && name.as_bytes() != b".." {
            names.push(name);
        }
    }
    for name in names {
        let stat = rustix::fs::statat(dir, name.as_c_str(), AtFlags::SYMLINK_NOFOLLOW)?;
        if is_dir(&stat) {
            let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
            let child = rustix::fs::openat(dir, name.as_c_str(), flags, Mode::empty())?;
            empty_with(&child, after_remove)?;
            rustix::fs::unlinkat(dir, name.as_c_str(), AtFlags::REMOVEDIR)?;
        } else {
            rustix::fs::unlinkat(dir, name.as_c_str(), AtFlags::empty())?;
        }
        after_remove()?;
    }
    Ok(())
}

/// Remove a file, or everything inside a directory. Links are removed, never
/// followed, at the top, inside and on the way there.
pub fn wipe(path: &Path) -> io::Result<()> {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::other("a wiped path has a parent and a name"));
    };
    let parent = match open_dir(parent) {
        Ok(parent) => parent,
        Err(error) if error == rustix::io::Errno::NOENT => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let stat = match rustix::fs::statat(&parent, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => stat,
        Err(rustix::io::Errno::NOENT) => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if is_dir(&stat) {
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let dir = rustix::fs::openat(&parent, name, flags, Mode::empty())?;
        empty(&dir)?;
        rustix::fs::fsync(&dir)?;
    } else {
        rustix::fs::unlinkat(&parent, name, AtFlags::empty())?;
        rustix::fs::fsync(&parent)?;
    }
    Ok(())
}

/// Run the plan's stop and return once the lamp has stopped. A `systemctl
/// stop` of a target is run with every part of the target named too, so it
/// returns only once each part has stopped. `systemctl stop pai.target`
/// alone returns as soon as the target's own job is done, before its parts
/// have stopped (systemd 252 on lamp-4ace on 26 Oct: 0.04 s, and a part's
/// write on stop 3.1 s later; it waits only for the job it named, Third on
/// #1711). So a part that writes as it stops wrote back into what the reset
/// had just emptied: on lamp-29e7 that day, Voice's onboarding commit kept
/// the factory session's steps through the reset, and the customer got no
/// first five minutes. Named, each part's stop job is waited for. Then each
/// part must read stopped (`inactive`, or `failed` once ended by force), and
/// the parts read again must be the same, none joined during the stop
/// (Third's checks): otherwise it is a stop that failed, and nothing is
/// wiped. A stop of `pai.target` also stops the product's writers of
/// wiped paths that are not part of it ([`WRITERS`]), what starts them
/// first ([`STARTERS`]), so that none starts after they are listed, and
/// checks them the same way. A stop that is not `systemctl stop`
/// (`pai-keeper stop lamp`) is the plan's as it is.
pub fn stop_and_wait(stop: &[String], effects: &mut impl Effects) -> io::Result<()> {
    stop_and_wait_keeping(stop, effects).map(|_| ())
}

/// The lamp's setup, which serves when the marker is gone and brings up the
/// hotspot from a station live, as Wi-Fi's recovery does.
pub const SETUP_UNIT: &str = "pai-setup.service";

/// [`stop_and_wait`], and what to start again in place of a reboot after a
/// product reset's wipe (#4500, the A733 board's warm reset hangs one time
/// in three): the [`STARTERS`] and `lamp-update.service` that were active
/// before the stop, which a boot starts outside `pai.target`, and
/// [`SETUP_UNIT`]. None (empty) unless the stop is `systemctl stop` of
/// `pai.target` and setup's unit is loaded: then the lamp reboots, as
/// before. The updater's way back is not named: its timer starts it.
pub fn stop_and_wait_keeping(
    stop: &[String],
    effects: &mut impl Effects,
) -> io::Result<Vec<String>> {
    let systemctl = stop
        .first()
        .is_some_and(|program| Path::new(program).file_name() == Some("systemctl".as_ref()));
    if !systemctl || stop.get(1).map(String::as_str) != Some("stop") {
        return effects.run(stop).map(|()| Vec::new());
    }
    let product = stop[2..].iter().any(|unit| unit == "pai.target");
    // Only loaded units are named: a stop that names a unit systemd does
    // not have fails (systemd 252), and one it does not have is not running.
    let listed_starters = if product {
        listed(&stop[0], &STARTERS, effects)?
    } else {
        Vec::new()
    };
    let mut again: Vec<String> = listed_starters
        .iter()
        .filter(|(unit, active)| *active && unit != "lamp-update-back.service")
        .map(|(unit, _)| unit.clone())
        .collect();
    let starters: Vec<String> = listed_starters.into_iter().map(|(unit, _)| unit).collect();
    if !starters.is_empty() {
        let mut argv = vec![stop[0].clone(), "stop".into()];
        argv.extend(starters.iter().cloned());
        effects.run(&argv)?;
    }
    let manager = if product {
        agent_manager(effects)
    } else {
        None
    };
    let mut writer_names: Vec<&str> = WRITERS.to_vec();
    writer_names.extend(manager.as_deref());
    let writers = |effects: &mut _| -> io::Result<(Vec<String>, Listed)> {
        let mut parts = parts_of(stop, effects)?;
        let found = if product {
            listed(&stop[0], &writer_names, effects)?
        } else {
            Vec::new()
        };
        for (writer, _) in &found {
            if !stop[2..].contains(writer) && !parts.contains(writer) {
                parts.push(writer.clone());
            }
        }
        Ok((parts, found))
    };
    let (parts, listed_writers) = writers(effects)?;
    // The updater was running, and setup can be started: else no start in
    // place, and the lamp reboots.
    if listed_writers
        .iter()
        .any(|(unit, active)| *active && unit == "lamp-update.service")
    {
        again.push("lamp-update.service".into());
    }
    again.extend(
        listed_writers
            .iter()
            .filter(|(unit, active)| *active && Some(unit) == manager.as_ref())
            .map(|(unit, _)| unit.clone()),
    );
    if listed_writers.iter().any(|(unit, _)| unit == SETUP_UNIT) {
        again.push(SETUP_UNIT.into());
    } else {
        again.clear();
    }
    let mut argv = stop.to_vec();
    argv.extend(parts.iter().cloned());
    effects.run(&argv)?;
    let parts: Vec<String> = starters.into_iter().chain(parts).collect();
    if parts.is_empty() {
        return Ok(again);
    }
    let mut show = vec![
        stop[0].clone(),
        "show".into(),
        "-p".into(),
        "ActiveState".into(),
        "--value".into(),
    ];
    show.extend(parts.iter().cloned());
    let states = effects.read(&show)?;
    let states: Vec<&str> = states
        .lines()
        .map(str::trim)
        .filter(|state| !state.is_empty())
        .collect();
    if states.len() != parts.len()
        || states
            .iter()
            .any(|state| !matches!(*state, "inactive" | "failed"))
    {
        return Err(io::Error::other(format!(
            "not every part of the lamp stopped: {}",
            parts
                .iter()
                .zip(states.iter().chain(std::iter::repeat(&"unread")))
                .map(|(part, state)| format!("{part} {state}"))
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    if let Some(joined) = writers(effects)?
        .0
        .into_iter()
        .find(|part| !parts.contains(part))
    {
        return Err(io::Error::other(format!(
            "{joined} became part of the lamp during its stop"
        )));
    }
    Ok(again)
}

/// What starts a writer of wiped paths outside `pai.target` on a product
/// lamp: stopped before the writers are listed, so none starts after
/// (Second on #3579). `pai-skills-manage.socket` is the sockets target's,
/// and `pai-records.timer` the timers'. The updater's way back, its timer
/// and a worker already running, can restart `lamp-update.service` for a
/// pending self-switch (Reviewer-two's P2 on #3579), and the keeper's
/// restart socket restarts parts: each is stopped here, before the barrier,
/// so nothing restarts a writer after it.
pub const STARTERS: [&str; 9] = [
    "pai-skills-manage.socket",
    "pai-apps-manage.socket",
    "pai-setup-change.socket",
    "pai-setup-keys.socket",
    "pai-setup-wifi.socket",
    "pai-records.timer",
    "lamp-update-back.timer",
    "lamp-update-back.service",
    "pai-keeper-restart.socket",
];

/// Writers of paths the product plan wipes that are not part of
/// `pai.target` (reviewer-three's P2 on #3579, the reviewer-lead's and
/// Second's): setup serving for 600 s after setup (the setup files and the
/// credential), its recovery, the change, keys and Wi-Fi helpers' accepted
/// instances (the setup files, `/etc/pai/voice/own`, the Wi-Fi), the
/// skills' manager's instances (`/var/lib/pai-skills-state`), the
/// records' check (`/var/lib/pai/voice/sessions`), and the updater and
/// its apply (the skills' state, `/var/lib/pai`; the reboot after the
/// reset would end them all the same), and the boot's Wi-Fi restore (the
/// Wi-Fi file; Third on #3579). And `pai-peek`, an office lamp's page or
/// the owner's dev monitor (#5883),
/// which a reboot kept off by its setup condition: a start in place would
/// leave it holding port 80 from setup's page (#4536); stopped, it is not
/// started again until the lamp next boots. And OpenClaw's gateway
/// (`pai_update::openclaw_install::UNIT`, #6226), always on under
/// `multi-user.target` and writing its state as it runs: stopped before
/// [`forget_agents`] empties that state (#6343), started again by the
/// lamp's next boot or the updater's next round. Beside them, `lampos`'s own
/// manager ([`agent_manager_unit`], [`Effects::agent_manager`]). Patterns
/// name only loaded units, and none matches `lamp-setup-wipe.service`, the
/// reset's own unit.
pub const WRITERS: [&str; 15] = [
    "pai-setup.service",
    "pai-setup-recover.service",
    "pai-setup-change@*.service",
    "pai-setup-keys@*.service",
    "pai-setup-wifi@*.service",
    "pai-skills-manage@*.service",
    "pai-apps-manage@*.service",
    "pai-app@*.service",
    "pai-app-net@*.service",
    "pai-records.service",
    "lamp-update.service",
    "lamp-update-apply.service",
    "pai-setup-wifi-restore.service",
    "pai-peek.service",
    OPENCLAW_GATEWAY,
];

/// The parts' user, whose own systemd manager the reset stops
/// (`pai_update::install::USER`).
pub const AGENT_USER: &str = pai_update::install::USER;

/// Where [`Effects::agent_manager`] looks [`AGENT_USER`] up, as setup's
/// accounts and lamp-update's install do.
pub const PASSWD: &str = "/etc/passwd";

/// [`AGENT_USER`]'s own systemd manager, `user@<uid>.service`, from the text
/// of `/etc/passwd`; none when there is no such user. On a product lamp it
/// lingers (`pai_update::install::harness_at_boot_with`), outside
/// `pai.target`, and runs Harness's daemon (`harnessd.service`) and the
/// panes it launched, the lamp's own Hermes among them (#6343, lamp-c0a4,
/// 13 and 14 Nov: a reset in place left the old daemon running with the
/// last owner's connection and computer id, so `harness start` failed until
/// a reboot, and the old Hermes kept writing its state). Its uid is the
/// lamp's own, so it is read at the reset, and no other user's manager is
/// named. Stopped with the lamp, before the wipe; one that was running is
/// started again in place, as a boot starts it, so the daemon starts fresh
/// on the wiped folders.
pub fn agent_manager_unit(passwd: &str) -> Option<String> {
    passwd.lines().find_map(|line| {
        let mut fields = line.split(':');
        (fields.next() == Some(AGENT_USER)).then_some(())?;
        let uid = fields.nth(1)?;
        (!uid.is_empty() && uid.bytes().all(|b| b.is_ascii_digit()))
            .then(|| format!("user@{uid}.service"))
    })
}

/// [`Effects::agent_manager`]'s answer, with a line when there is none: no
/// [`AGENT_USER`] (or no `/etc/passwd`) means no manager of it to stop, and
/// the reset goes on.
fn agent_manager(effects: &mut impl Effects) -> Option<String> {
    let unit = effects.agent_manager();
    if unit.is_none() {
        eprintln!("pai-setup: reset: no user {AGENT_USER} in {PASSWD}; its manager is not stopped");
    }
    unit
}

/// OpenClaw's gateway unit (`pai_update::openclaw_install::UNIT`).
pub const OPENCLAW_GATEWAY: &str = "pai-openclaw-gateway.service";

/// Units as [`listed`] gives them: each name, and whether it is active.
type Listed = Vec<(String, bool)>;

/// The loaded units among `units` (names or patterns), as `systemctl
/// list-units --all` lists them: the first word of each line whose LOAD
/// column says `loaded`, never a `not-found` or masked stub, which a stop
/// would refuse (the reviewer-lead's P3 on #3579). Each with whether its
/// ACTIVE column says `active`, for what a reset starts again (#4500).
fn listed(systemctl: &str, units: &[&str], effects: &mut impl Effects) -> io::Result<Listed> {
    let mut argv: Vec<String> = [
        systemctl,
        "list-units",
        "--all",
        "--plain",
        "--no-legend",
        "--full",
    ]
    .map(str::to_owned)
    .into();
    argv.extend(units.iter().map(|unit| (*unit).to_owned()));
    Ok(effects
        .read(&argv)?
        .lines()
        .filter_map(|line| {
            let mut words = line
                .split_whitespace()
                .skip_while(|word| *word == "\u{25cf}");
            let unit = words.next()?;
            (words.next() == Some("loaded") && !unit.starts_with('-'))
                .then(|| (unit.to_owned(), words.next() == Some("active")))
        })
        .collect())
}

/// The units that are part of each target a `systemctl stop` names:
/// systemd's `ConsistsOf` of it, every unit `PartOf` it, and theirs for a
/// part that is a target itself. A printed word that reads as an option is
/// never taken, and a unit already named is not named again.
fn parts_of(stop: &[String], effects: &mut impl Effects) -> io::Result<Vec<String>> {
    // More targets than any lamp has, nested: a loop in what systemd prints
    // cannot keep the reset reading.
    const MOST_TARGETS: usize = 64;
    let mut parts: Vec<String> = Vec::new();
    let mut targets: Vec<String> = stop[2..]
        .iter()
        .filter(|unit| unit.ends_with(".target"))
        .cloned()
        .collect();
    let mut read = 0;
    while let Some(target) = targets.pop() {
        read += 1;
        if read > MOST_TARGETS {
            return Err(io::Error::other(format!(
                "more than {MOST_TARGETS} targets in the lamp's stop"
            )));
        }
        let show = [
            stop[0].clone(),
            "show".into(),
            "-p".into(),
            "ConsistsOf".into(),
            "--value".into(),
            target,
        ];
        for part in effects.read(&show)?.split_whitespace() {
            if part.starts_with('-') || stop[2..].iter().chain(&parts).any(|unit| unit == part) {
                continue;
            }
            if part.ends_with(".target") {
                targets.push(part.to_owned());
            }
            parts.push(part.to_owned());
        }
    }
    Ok(parts)
}

/// After the kept journal at `folder` is wiped: this boot's shutdown keeps
/// nothing of it ([`KEPT_JOURNAL`]). Best effort: with no boot id there is
/// nothing to mark, and a mark that can't be written is said.
fn forget_this_boot(folder: &Path) {
    let Ok(id) = fs::read_to_string(BOOT_ID) else {
        return;
    };
    let marked =
        fs::create_dir_all(folder).and_then(|()| fs::write(folder.join(FORGOTTEN_BOOT), id.trim()));
    if let Err(error) = marked {
        eprintln!(
            "pai-setup: reset: the kept journal's boot mark could not be written ({error}); this boot's shutdown may keep it"
        );
    }
}

/// What the lamp says as a reset a person asked for begins (#5929, V1's
/// "Factory reset starting"), in the owner's language from the voice's
/// speech cache.
pub use pai_msgs::RESET_STARTING;

/// The longest a reset waits for [`RESET_STARTING`] to be played whole: a
/// cached line plays in under 2 s; a voice that is not there, refuses (the
/// privacy switch, a pause) or has not said it by then never holds the reset.
pub const SAY_WITHIN: std::time::Duration = std::time::Duration::from_secs(6);

/// The reset a person asked for (`reset-now`): [`RESET_STARTING`] said
/// first, through `say` within [`SAY_WITHIN`], while every part still runs
/// and before anything of the reset is done, then [`reset`]. A reset already
/// journalled (carried on after a power cut) says nothing. Said or not, the
/// reset goes on; `log` says which.
pub fn said_then_reset(
    plan: &Plan,
    effects: &mut impl Effects,
    say: impl FnOnce(&str, std::time::Duration) -> Result<(), String>,
    mut log: impl FnMut(&str),
) -> io::Result<Vec<Step>> {
    if !plan.journal.exists() {
        match say(RESET_STARTING, SAY_WITHIN) {
            Ok(()) => log(&format!("said: {RESET_STARTING}")),
            Err(why) => log(&format!("not said ({why}); resetting all the same")),
        }
    }
    reset(plan, effects)
}

/// Begin a reset: journal, remove the marker, stop the lamp, wipe, then start
/// setup in place ([`stop_and_wait_keeping`]), or reboot where it can't.
/// If the stop fails, reboot at once without wiping: setup finishes the wipe
/// at the next start, before anything of the lamp can run again.
pub fn reset(plan: &Plan, effects: &mut impl Effects) -> io::Result<Vec<Step>> {
    plan.check().map_err(io::Error::other)?;
    let mut steps = Vec::new();
    write_journal(&plan.journal)?;
    steps.push(Step::Journal);
    if remove_if_present(&plan.marker)? {
        steps.push(Step::MarkerRemoved);
    }
    effects.sync();
    // Parts that cannot be read, or not all stopped, are as a stop that
    // fails: nothing is wiped while one may still be running.
    let again = match stop_and_wait_keeping(&plan.stop, effects) {
        Ok(again) => again,
        Err(error) => {
            eprintln!(
                "pai-setup: reset: the lamp did not stop ({error}); rebooting into setup, which finishes the wipe at its start"
            );
            reboot(plan, effects, &mut steps);
            return Ok(steps);
        }
    };
    steps.push(Step::Stopped);
    if let Err(error) = finish(plan, effects, &mut steps) {
        // The journal and the missing marker bring the lamp back into setup,
        // which finishes the wipe; a lamp left dark here would wait for a hand.
        reboot(plan, effects, &mut steps);
        return Err(error);
    }
    if again.is_empty() {
        reboot(plan, effects, &mut steps);
    } else {
        start_in_place(plan, &again, effects, &mut steps);
    }
    Ok(steps)
}

/// Run before setup is started in place, after [`VOLATILE`] is emptied, each
/// best effort (Reviewer-three's, Fourth's and Reviewer-two's P3s on #4513):
/// wpa_supplicant leaves the old owner's network, which it still holds in
/// memory with its file wiped, so the lamp is off it before setup's hotspot
/// takes the radio; then the journal, which a reboot emptied (it is a RAM
/// disk on the product) and which names the networks joined, is rotated and
/// emptied. The start's own line is written after it. Absolute, as the
/// plan's own commands are (Reviewer-two's P3 on #4513): Debian 12's
/// merged `/usr`, so a unit's `PATH` is never asked. Each is bounded, as
/// setup's other calls of them are ([`Effects::forget`]).
pub const FORGET: [&[&str]; 4] = [
    &["/usr/sbin/wpa_cli", "-i", "wlan0", "disconnect"],
    &["/usr/sbin/wpa_cli", "-i", "wlan0", "remove_network", "all"],
    &["/usr/bin/journalctl", "--rotate"],
    &["/usr/bin/journalctl", "--vacuum-time=1s"],
];

/// The lamp back into setup without a reboot (#4500): what the reset stopped
/// that a boot starts, and setup, which serves with the marker gone and
/// brings up its hotspot. Every part of `pai.target` waits for the
/// marker, which setup writes again. A start that fails reboots, as before,
/// so a reset never leaves the lamp dark by itself.
fn start_in_place(
    plan: &Plan,
    again: &[String],
    effects: &mut impl Effects,
    steps: &mut Vec<Step>,
) {
    // What a reboot would have emptied, emptied first: the last person's
    // latest messages on the bus and photos never reach the next setup.
    if let Err(error) = effects.clear_volatile() {
        eprintln!("pai-setup: reset: /run could not be emptied ({error}); rebooting");
        reboot(plan, effects, steps);
        return;
    }
    // What else a reboot dropped from memory, best effort: the old network
    // wpa_supplicant still runs, though its file is wiped, and the journal,
    // which keeps the networks joined (a RAM disk on the product). Neither
    // keeps the start from going on. What failed is said once, after the
    // vacuum, which would take a line written before it (Reviewer-three's
    // P3 on #4533).
    let mut failed = Vec::new();
    for forget in FORGET {
        let argv: Vec<String> = forget.iter().map(|word| (*word).to_owned()).collect();
        if let Err(error) = effects.forget(&argv) {
            failed.push(format!("{} ({error})", argv.join(" ")));
        }
    }
    if !failed.is_empty() {
        eprintln!(
            "pai-setup: reset: not forgotten, going on: {}",
            failed.join("; ")
        );
    }
    let mut argv = vec![plan.stop[0].clone(), "start".into()];
    argv.extend(again.iter().cloned());
    match effects.run(&argv) {
        Ok(()) => {
            eprintln!(
                "pai-setup: reset: started in place, no reboot: {}",
                again.join(" ")
            );
            steps.push(Step::Started);
        }
        Err(error) => {
            eprintln!("pai-setup: reset: setup could not be started in place ({error}); rebooting");
            reboot(plan, effects, steps);
        }
    }
}

fn reboot(plan: &Plan, effects: &mut impl Effects, steps: &mut Vec<Step>) {
    steps.push(Step::Rebooting);
    if effects.run(&plan.reboot).is_err() {
        effects.force_reboot();
    }
}

/// At start, before anything else: finish a reset a power cut interrupted.
/// Nothing of the lamp's target is running yet, and there is no second
/// reboot. But OpenClaw's gateway ([`OPENCLAW_GATEWAY`]) starts at boot
/// under `multi-user.target`, not ordered against setup, and writes its
/// state as it runs: it is stopped first, when loaded and the plan's stop
/// is systemd's, as the reset itself stops it ([`WRITERS`]), so it never
/// writes into what [`forget_agents`] empties (#6343). So is the lingering
/// `lampos`'s manager ([`agent_manager_unit`]), which a boot starts with Harness's
/// daemon signed in as the last owner; one that was running is started
/// again after the wipe, so the daemon starts fresh. A stop that fails
/// fails the start, and nothing is wiped; a start again that fails is said
/// and the start goes on, the wipe done. Returns the steps taken, empty
/// when there was no reset.
pub fn resume(plan: &Plan, effects: &mut impl Effects) -> io::Result<Vec<Step>> {
    plan.check().map_err(io::Error::other)?;
    let mut steps = Vec::new();
    match fs::symlink_metadata(&plan.journal) {
        Ok(_) => {
            let again = stop_agents(plan, effects)?;
            finish(plan, effects, &mut steps)?;
            if !again.is_empty() {
                let mut argv = vec![plan.stop[0].clone(), "start".into()];
                argv.extend(again);
                if let Err(error) = effects.run(&argv) {
                    eprintln!(
                        "pai-setup: resume-reset: not started again ({error}): {}",
                        argv[2..].join(" ")
                    );
                }
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    Ok(steps)
}

/// OpenClaw's gateway and `lampos`'s manager stopped before a resumed
/// reset, those loaded, when the plan stops by `systemctl`; the manager,
/// when it was running, to start again after it.
fn stop_agents(plan: &Plan, effects: &mut impl Effects) -> io::Result<Vec<String>> {
    let systemctl = &plan.stop[0];
    if Path::new(systemctl).file_name() != Some("systemctl".as_ref()) {
        return Ok(Vec::new());
    }
    let manager = agent_manager(effects);
    let mut units = vec![OPENCLAW_GATEWAY];
    units.extend(manager.as_deref());
    let loaded = listed(systemctl, &units, effects)?;
    if !loaded.is_empty() {
        let mut argv = vec![systemctl.clone(), "stop".into()];
        argv.extend(loaded.iter().map(|(unit, _)| unit.clone()));
        effects.run(&argv)?;
    }
    Ok(loaded
        .into_iter()
        .filter(|(unit, active)| *active && Some(unit) == manager.as_ref())
        .map(|(unit, _)| unit)
        .collect())
}

/// For one of the owner's yeses (`pai_msgs::consent::FILES`, #5500): its
/// folder held, with its key, for the wipe and the fresh revision after it,
/// as every change to a yes is made, so a `consent.set` from before the
/// reset never matches after it, even for a key that read off before and
/// after. None for any other path, a yes whose folder is not there, or one
/// that can't be held (said in the journal; the wipe goes on).
fn consent_held(path: &Path) -> Option<(pai_msgs::consent::Held, &'static str)> {
    let (folder, name) = (path.parent()?, path.file_name()?);
    let (key, _) = pai_msgs::consent::FILES
        .iter()
        .find(|(_, known)| name == std::ffi::OsStr::new(known))?;
    match pai_msgs::consent::hold(folder) {
        Ok(held) => Some((held, key)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        // Never in the wipe's way (the Reviewer-lead's P2 on #8704).
        Err(error) => {
            eprintln!(
                "pai-setup: reset: the consent folder could not be held: {}",
                error.kind()
            );
            None
        }
    }
}

fn finish(plan: &Plan, effects: &mut impl Effects, steps: &mut Vec<Step>) -> io::Result<()> {
    // A cut between writing the journal and unlinking done can leave both.
    // The updater requires the same durable boundary on reset and resume.
    if remove_if_present(&plan.marker)? {
        steps.push(Step::MarkerRemoved);
    }
    effects.retire_rename()?;
    // Before the plan's wipes (#7868, the first builder, 02:02): OpenClaw's
    // check of the cut joins a running gateway through OpenClaw's wrapper,
    // which exits without pai-cloud's forwarder token, wiped below.
    let forgotten = effects.forget_agents()?;
    if forgotten > 0 {
        eprintln!(
            "pai-setup: reset: removed {forgotten} of Hermes's and OpenClaw's per-person files"
        );
        steps.push(Step::AgentsForgotten);
    }
    // Right after (#7771): Claude Code's, Codex's and any other engine's
    // home, which the step above does not reach.
    let homes = effects.forget_engine_homes()?;
    if homes > 0 {
        eprintln!("pai-setup: reset: emptied {homes} entries of the engines' homes");
        steps.push(Step::EngineHomesEmptied);
    }
    // The text logs and the eMMC log copy (#7771), files only: no log
    // service is restarted. Best effort (#8671): a log that can't be
    // emptied never stops the wipe of the person's data below; the
    // engines' homes above hold the person's memory, so they fail the reset.
    let logs = effects.forget_logs().unwrap_or_else(|error| {
        eprintln!("pai-setup: reset: the logs could not be emptied: {error}");
        0
    });
    if logs > 0 {
        eprintln!("pai-setup: reset: emptied {logs} log entries");
        steps.push(Step::LogsForgotten);
    }
    for path in &plan.wipe {
        if path.file_name() == Some(WIFI_FILE.as_ref()) {
            for copy in WIFI_COPIES {
                wipe(&path.with_extension(copy))?;
            }
        }
        // Setup's staging copy of a file it writes (`serve::stage`), left
        // beside it by a write cut mid-way (the reviewer-lead's P3 on #3579).
        // A yes is wiped first, holding its folder, then its revision
        // renewed (#5500): a revision that can't be kept never keeps a yes
        // or stops the reset (the Reviewer-lead's P2 on #8704).
        let held = consent_held(path);
        wipe(&path.with_extension(STAGED))?;
        wipe(path)?;
        if let Some((held, key)) = held
            && let Err(error) = held.bump(key)
        {
            eprintln!(
                "pai-setup: reset: the {key} yes is wiped, but its revision could not be kept: {}",
                error.kind()
            );
        }
        steps.push(Step::Wiped(path.clone()));
        if path.file_name() == Some(KEPT_JOURNAL.as_ref()) {
            forget_this_boot(path);
        }
    }
    let removed = effects.remove_installed_skills()?;
    if removed > 0 {
        eprintln!("pai-setup: reset: removed {removed} skills put on from a package");
        steps.push(Step::InstalledSkillsRemoved);
    }
    let apps = effects.remove_installed_apps()?;
    if apps > 0 {
        eprintln!(
            "pai-setup: reset: removed {apps} Store app entries (code, data, marks, staged packages)"
        );
        steps.push(Step::InstalledAppsRemoved);
    }
    // Recheck the marker before releasing the reset journal.
    if remove_if_present(&plan.marker)? {
        steps.push(Step::MarkerRemoved);
    }
    effects.sync();
    remove_if_present(&plan.journal)?;
    steps.push(Step::JournalRemoved);
    effects.sync();
    Ok(())
}
