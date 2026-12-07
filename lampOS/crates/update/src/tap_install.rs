//! The agents installed only on the app's tap (#9646 Codex, #9647 Claude
//! Code, part 2; docs/install.md, "Codex and Claude Code on the lamp"):
//! what [`crate::codex_install`] and [`crate::claude_install`] share, each
//! an [`Engine`] of constants. Shaped like [`crate::openclaw_install`]
//! (#6226), with three differences:
//!
//! - **Only on a tap.** [`Engine::switch`] in lamp-update's own unit is off
//!   unless `tap` exactly ([`switch_on`]); no product unit turns it on, and
//!   `PRODUCT_DEFAULT` is false. With it `tap`, a round never installs the
//!   agent on its own: only the app's `update/engine_install` for it
//!   (`crate::engines::Asks`, marking it pending) has the next round's
//!   step ([`after_round`]) ask Harness's one-shot, in
//!   [`crate::hermes_schedule::Window::Asked`], with the same memory and
//!   disk floors, freeze while the voice is not quiet and stop on a lost
//!   privacy reading ([`crate::hermes_schedule::carry_out_turns`]).
//! - **npm only, Node from OpenClaw.** The pinned npm package
//!   ([`Engine::package`] at [`Engine::version`]) and its tree are installed
//!   by `npm ci` from a lockfile shipped in this build ([`Engine::lockfile`],
//!   checked by its SHA-256 and every [`Pin`]'s registry tarball and sha512
//!   integrity, [`lockfile_pinned`]), as `lampos`, into the agent's own
//!   prefix ([`Engine::prefix`]), with no package's install scripts, by
//!   the Node OpenClaw's install unpacked
//!   ([`crate::openclaw_install::NODE`]). No Node there: `no_node`.
//! - **No namespace yet.** [`Engine::wrapper`] in `/usr/local/bin` (so
//!   Harness finds it by `command -v`) reads lamp-cloud's forwarder token
//!   (the one Hermes and OpenClaw are given) and gives it in the agent's
//!   environment only, never in a file the install writes; the agent's
//!   config names the forwarder, `http://127.0.0.1:7741/v1/deepseek`, and
//!   no key.
//!
//! **Removed** by a round with the switch off ([`after_round_off`], the
//! path Hermes's and OpenClaw's switch-off take): the one-shot, asked
//! with [`Ask::remove`], takes out the wrapper and the agent's whole
//! folder ([`Engine::place`]: the package, npm's tree and the agent's
//! home), so the disk is freed, and the record with them.
use crate::{
    harness_install,
    hermes_install::{
        self, NEEDS_AVAILABLE_KB, STUCK_AFTER, available_kb, free_kb, gid_of, holds, lock_named, on,
    },
    hermes_schedule::Window,
    install::{self, Runner, USER},
    openclaw_install,
    records::write_whole,
    world::Systemd,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, ErrorKind},
    os::unix::fs::DirBuilderExt,
    path::Path,
};

/// The value of [`Engine::switch`] that lets the app's tap install the
/// agent. Any other value, or none, is off.
pub const TAP: &str = "tap";

/// Whether a switch's value lets a tap install the agent: `tap` exactly.
pub fn switch_on(value: Option<&str>) -> bool {
    value == Some(TAP)
}

/// One package of the pinned tree, as [`Engine::lockfile`] must give it:
/// its key in the lockfile's `packages` (`node_modules/<name>`), its
/// version (as its installed `package.json` says it), its registry tarball
/// and its integrity (`dist.integrity`, as the registry gives it).
pub struct Pin {
    pub key: &'static str,
    pub version: &'static str,
    pub url: &'static str,
    pub integrity: &'static str,
}

/// One agent installed on the tap: everything that differs between Codex
/// and Claude Code.
pub struct Engine {
    /// Its name among the engines, as the app reads it and Harness's engine
    /// id: also the command the wrapper is.
    pub name: &'static str,
    /// As said in the journal.
    pub title: &'static str,
    /// Its switch, in lamp-update's own unit: [`TAP`] exactly, else off.
    pub switch: &'static str,
    /// Where the install is, in lamp-update's records (0600).
    pub record: &'static str,
    /// What the round hands the one-shot.
    pub ask: &'static str,
    /// One install of it at a time.
    pub lock: &'static str,
    /// Its folder: `lampos`'s, 0700, the `HOME` npm runs with. Removed
    /// whole by an uninstall.
    pub place: &'static str,
    /// The npm folder, `lampos`'s: the manifest and lockfile written there
    /// by root, then `npm ci` run there.
    pub prefix: &'static str,
    /// The agent's own home (its config and state), `lampos`'s, 0700.
    pub home: &'static str,
    /// The npm package.
    pub package: &'static str,
    /// Its pinned version.
    pub version: &'static str,
    /// The package and its linux-arm64 build, as the lockfile must pin them.
    pub pins: [Pin; 2],
    /// The npm project `npm ci` installs: [`Engine::package`] at
    /// [`Engine::version`] exactly.
    pub manifest: &'static str,
    /// Its lockfile, made once on a developer's machine by `npm install
    /// --package-lock-only --ignore-scripts` (npm 11, lockfile version 3).
    pub lockfile: &'static str,
    /// [`Engine::lockfile`]'s SHA-256, checked by a test and before each
    /// install.
    pub lockfile_sha256: &'static str,
    /// The `/usr/local/bin` command Harness finds: [`Engine::wrapper_text`],
    /// root's, 0755, written last.
    pub wrapper: &'static str,
    pub wrapper_text: &'static str,
    /// Files root writes for the agent, 0644, checked by [`present`]: its
    /// config, with no key in it.
    pub config: &'static [(&'static str, &'static str)],
    /// Files written once for the agent when not there, `lampos`'s, 0600:
    /// what it changes itself as it runs (Claude Code's onboarding mark).
    pub seeds: &'static [(&'static str, &'static str)],
    /// Free space `/var/lib` must hold before an install.
    pub needs_free_kb: u64,
}

impl Engine {
    fn manifest_at(&self) -> String {
        format!("{}/package.json", self.prefix)
    }

    fn lockfile_at(&self) -> String {
        format!("{}/package-lock.json", self.prefix)
    }

    /// npm's cache, under [`Engine::place`]: removed once `npm ci` ended.
    fn cache(&self) -> String {
        format!("{}/npm-cache", self.place)
    }

    fn installed_version(&self, root: &Path, pin: &Pin) -> Option<String> {
        let at = on(root, &format!("{}/{}/package.json", self.prefix, pin.key));
        let json: serde_json::Value = serde_json::from_slice(&fs::read(at).ok()?).ok()?;
        json.get("version")?.as_str().map(str::to_owned)
    }
}

/// Where the install is, as [`Engine::record`] keeps it: `install` one of
/// [`TapInstall::INSTALL`], `error` (with `failed` only) one of
/// [`TapInstall::ERRORS`], `version` with `installed` only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TapInstall {
    pub install: String,
    pub revision: u64,
    pub at_unix_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl TapInstall {
    /// As Hermes's.
    pub const INSTALL: [&str; 4] = hermes_install::HermesInstall::INSTALL;
    /// Why the last try failed: a lockfile not this build's pin, no
    /// `lampos`, no Node of OpenClaw's, too little memory or disk, `npm ci`
    /// failing, a package not at its pin after it, an entry point not
    /// written, the one-shot not started, or stopped by the watch.
    pub const ERRORS: [&str; 11] = [
        "pin_mismatch",
        "no_user",
        "no_node",
        "no_memory",
        "no_space",
        "installer",
        "version",
        "entry",
        "not_started",
        "privacy_lost",
        "interrupted",
    ];

    fn new(install: &str, error: Option<&str>, at_unix_ms: u64) -> Self {
        Self {
            install: install.to_owned(),
            revision: 0,
            at_unix_ms,
            version: None,
            error: error.map(str::to_owned),
        }
    }

    fn installed(engine: &Engine, at_unix_ms: u64) -> Self {
        Self {
            version: Some(engine.version.to_owned()),
            ..Self::new("installed", None, at_unix_ms)
        }
    }

    /// Whether every field is one lamp-update could have written.
    pub fn check(&self) -> bool {
        Self::INSTALL.contains(&self.install.as_str())
            && match &self.error {
                None => self.install != "failed",
                Some(error) => self.install == "failed" && Self::ERRORS.contains(&error.as_str()),
            }
            && self.version.as_ref().is_none_or(|version| {
                self.install == "installed"
                    && !version.is_empty()
                    && version.len() <= 64
                    && version
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'.')
            })
    }
}

/// What the round hands the one-shot in [`Engine::ask`].
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    pub version: u32,
    /// Take the agent out: its wrapper and its whole folder.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub remove: bool,
}

/// The install as [`Engine::record`] has it, when lamp-update could have
/// written it; else none.
pub fn record(records: &Path, engine: &Engine) -> Option<TapInstall> {
    let bytes = fs::read(records.join(engine.record)).ok()?;
    serde_json::from_slice::<TapInstall>(&bytes)
        .ok()
        .filter(TapInstall::check)
}

fn write(records: &Path, engine: &Engine, mut said: TapInstall) -> TapInstall {
    said.revision = record(records, engine).map_or(1, |before| before.revision.saturating_add(1));
    if let Ok(text) = serde_json::to_vec(&said) {
        let _ = write_whole(&records.join(engine.record), &text, 0o600);
    }
    said
}

fn failed(at_unix_ms: u64, error: &str) -> TapInstall {
    TapInstall::new("failed", Some(error), at_unix_ms)
}

/// Whether its install is under way as the record says.
pub fn installing(records: &Path, engine: &Engine) -> bool {
    record(records, engine).is_some_and(|said| said.install == "installing")
}

/// Whether its install is under way and not taken as stuck.
pub fn under_way(records: &Path, engine: &Engine, now_unix_ms: u64) -> bool {
    record(records, engine).is_some_and(|said| {
        said.install == "installing"
            && now_unix_ms.saturating_sub(said.at_unix_ms) < STUCK_AFTER.as_millis() as u64
    })
}

/// Whether any tap agent's record says an install is under way, stuck or
/// not: what the watch looks after ([`crate::hermes_schedule`]).
pub fn any_installing(records: &Path) -> bool {
    ENGINES.iter().any(|engine| installing(records, engine))
}

/// Whether any tap agent's install is under way: what holds Hermes's and
/// OpenClaw's asks to a later round, as they hold each other's (the
/// one-shot runs Hermes, OpenClaw, then these, so an ask written while one
/// of these runs would be left behind).
pub fn any_under_way(records: &Path, now_unix_ms: u64) -> bool {
    ENGINES
        .iter()
        .any(|engine| under_way(records, engine, now_unix_ms))
}

/// An install the watch stopped: recorded `failed` with `error`, its ask
/// taken away.
pub fn stopped(records: &Path, engine: &Engine, error: &str, now_unix_ms: u64) -> TapInstall {
    let _ = fs::remove_file(records.join(engine.ask));
    write(records, engine, failed(now_unix_ms, error))
}

/// The tap agents this build has, in the order the one-shot installs them.
pub const ENGINES: [&Engine; 2] = [
    &crate::codex_install::ENGINE,
    &crate::claude_install::ENGINE,
];

/// The engine named `name`, if this build installs it on a tap.
pub fn named(name: &str) -> Option<&'static Engine> {
    ENGINES.into_iter().find(|engine| engine.name == name)
}

/// The agent there as this build puts it, under `root`: each [`Pin`] at
/// its version, this build's lockfile, its config and its wrapper.
pub fn present(root: &Path, engine: &Engine) -> bool {
    engine
        .pins
        .iter()
        .all(|pin| engine.installed_version(root, pin).as_deref() == Some(pin.version))
        && holds(root, &engine.lockfile_at(), engine.lockfile)
        && engine
            .config
            .iter()
            .all(|(path, text)| holds(root, path, text))
        && holds(root, engine.wrapper, engine.wrapper_text)
}

/// Anything of the agent's left under `root`: its wrapper or its folder.
fn there(root: &Path, engine: &Engine) -> bool {
    [engine.wrapper, engine.place]
        .iter()
        .any(|path| fs::symlink_metadata(on(root, path)).is_ok())
}

/// Whether `lockfile` is `engine`'s pin: its SHA-256 `sha256`, npm's
/// version 2 or 3, a project wanting [`Engine::package`] at
/// [`Engine::version`] exactly, each [`Pin`] with its version, tarball and
/// integrity, and every other package with a registry tarball and a sha512
/// integrity (npm checks each tarball by it).
pub fn lockfile_pinned(engine: &Engine, lockfile: &str, sha256: &str) -> Result<(), String> {
    let found = crate::manifest::sha256_hex(lockfile.as_bytes());
    if found != sha256 {
        return Err(format!("the lockfile's sha256 is {found}, not {sha256}"));
    }
    let lock: serde_json::Value =
        serde_json::from_str(lockfile).map_err(|error| format!("the lockfile: {error}"))?;
    if !matches!(lock["lockfileVersion"].as_u64(), Some(2 | 3)) {
        return Err("the lockfile is not npm's version 2 or 3".to_owned());
    }
    let packages = lock["packages"]
        .as_object()
        .ok_or("the lockfile lists no packages")?;
    let wants = &packages.get("").ok_or("the lockfile has no project")?["dependencies"];
    if wants != &serde_json::json!({ engine.package: engine.version }) {
        return Err(format!(
            "the lockfile's project wants {wants}, not {} {}",
            engine.package, engine.version
        ));
    }
    for pin in &engine.pins {
        let package = packages
            .get(pin.key)
            .ok_or(format!("the lockfile has no {}", pin.key))?;
        let pinned = serde_json::json!([pin.version, pin.url, pin.integrity]);
        let given = serde_json::json!([
            package["version"],
            package["resolved"],
            package["integrity"]
        ]);
        if given != pinned {
            return Err(format!(
                "the lockfile's {} is {given}, not {pinned}",
                pin.key
            ));
        }
    }
    for (name, package) in packages {
        let fetched = package["resolved"]
            .as_str()
            .is_some_and(|url| url.starts_with("https://registry.npmjs.org/"))
            && package["integrity"]
                .as_str()
                .is_some_and(|integrity| integrity.starts_with("sha512-"));
        if !name.is_empty() && !fetched {
            return Err(format!(
                "the lockfile's {name} has no registry tarball with a sha512 integrity"
            ));
        }
    }
    Ok(())
}

fn write_ask(records: &Path, engine: &Engine, remove: bool) -> io::Result<()> {
    let text = serde_json::to_vec(&Ask { version: 1, remove }).map_err(io::Error::other)?;
    write_whole(&records.join(engine.ask), &text, 0o600)
}

/// Another install under way in Harness's one-shot, by its title.
fn other_under_way(records: &Path, engine: &Engine, now_unix_ms: u64) -> Option<&'static str> {
    if hermes_install::record(records).is_some_and(|said| {
        said.install == "installing"
            && now_unix_ms.saturating_sub(said.at_unix_ms) < STUCK_AFTER.as_millis() as u64
    }) {
        return Some("Hermes");
    }
    if openclaw_install::under_way(records, now_unix_ms) {
        return Some("OpenClaw");
    }
    ENGINES
        .into_iter()
        .find(|other| other.name != engine.name && under_way(records, other, now_unix_ms))
        .map(|other| other.title)
}

/// After a round that reached the channel, with the switch [`TAP`]: the
/// agent there is recorded `installed`; one missing is installed only when
/// the app `asked` (a tap the round has not taken up yet), and never while
/// another install is under way in Harness's one-shot (taken up by a later
/// round, the tap still waiting); not asked, a missing one is recorded
/// `absent` and nothing runs. A tap is a deliberate try again: a recent
/// failure does not hold it.
#[allow(clippy::too_many_arguments)]
pub fn after_round(
    root: &Path,
    records: &Path,
    engine: &Engine,
    asked: bool,
    systemd: &mut dyn Systemd,
    now_unix_ms: u64,
    window: Result<Window, String>,
    say: &mut dyn FnMut(&str),
) -> Option<TapInstall> {
    let title = engine.title;
    let before = record(records, engine);
    if before.as_ref().is_some_and(|said| {
        said.install == "installing"
            && now_unix_ms.saturating_sub(said.at_unix_ms) < STUCK_AFTER.as_millis() as u64
    }) {
        return None;
    }
    if present(root, engine) {
        if before
            .as_ref()
            .is_some_and(|said| said.install == "installed")
        {
            return None;
        }
        say(&format!(
            "{title} {} is at {}: recorded as installed",
            engine.version, engine.wrapper
        ));
        return Some(write(
            records,
            engine,
            TapInstall::installed(engine, now_unix_ms),
        ));
    }
    if !asked {
        // Never installed by a round on its own (#9646, #9647): only the
        // app's tap. A failed try stays said until the next tap.
        return match before {
            Some(said) if matches!(said.install.as_str(), "absent" | "failed") => None,
            _ => Some(write(
                records,
                engine,
                TapInstall::new("absent", None, now_unix_ms),
            )),
        };
    }
    let window = match window {
        Ok(window) => window,
        Err(why) => {
            say(&format!("{title} is not installed yet: it waits, {why}"));
            return None;
        }
    };
    if let Some(other) = other_under_way(records, engine, now_unix_ms) {
        say(&format!(
            "{title} waits its turn: {other}'s install is under way in Harness's one-shot"
        ));
        return None;
    }
    say(&format!("{title} may be installed now: {}", window.name()));
    if let Err(error) = write_ask(records, engine, false) {
        say(&format!(
            "{title} is not installed: {} not written: {error}",
            engine.ask
        ));
        return Some(write(records, engine, failed(now_unix_ms, "not_started")));
    }
    write(
        records,
        engine,
        TapInstall::new("installing", None, now_unix_ms),
    );
    match harness_install::start(root, systemd) {
        Ok(()) => {
            say(&format!(
                "{title} {}: asked from the app. Starting {}",
                engine.version,
                harness_install::UNIT
            ));
            record(records, engine)
        }
        Err(why) => {
            let _ = fs::remove_file(records.join(engine.ask));
            say(&format!(
                "{title} is not installed: {} not started: {why}",
                harness_install::UNIT
            ));
            Some(write(records, engine, failed(now_unix_ms, "not_started")))
        }
    }
}

/// After a round that reached the channel, with the switch off: anything
/// of the agent's still there (its wrapper or its folder) is taken out by
/// Harness's one-shot, asked with [`Ask::remove`] and started without
/// waiting, as Hermes's and OpenClaw's switch-off; nothing there, its
/// record and ask are taken away and nothing runs. Whether the one-shot
/// was started is returned.
pub fn after_round_off(
    root: &Path,
    records: &Path,
    engine: &Engine,
    systemd: &mut dyn Systemd,
    say: &mut dyn FnMut(&str),
) -> bool {
    let title = engine.title;
    if !there(root, engine) {
        for name in [engine.record, engine.ask] {
            let _ = fs::remove_file(records.join(name));
        }
        return false;
    }
    let started = write_ask(records, engine, true)
        .map_err(|error| error.to_string())
        .and_then(|()| harness_install::start(root, systemd));
    match started {
        Ok(()) => {
            say(&format!(
                "{title} on the lamp is off: {} started to take it out",
                harness_install::UNIT
            ));
            true
        }
        Err(why) => {
            say(&format!("{title} on the lamp is off, but it stays: {why}"));
            false
        }
    }
}

/// `lamp-update harness-install`'s part for `engine`, after OpenClaw's,
/// run by Harness's one-shot as root: none when no ask is there. Asked to
/// remove, the wrapper and the agent's folder are taken out, the record
/// with them. Else [`steps`]; a failure takes the wrapper out. An error
/// only when another install of it holds its lock.
pub fn install_now(
    root: &Path,
    records: &Path,
    engine: &Engine,
    run: &mut Runner,
    now_unix_ms: &mut dyn FnMut() -> u64,
    say: &mut dyn FnMut(&str),
) -> Result<Option<TapInstall>, String> {
    install_with(
        root,
        records,
        engine,
        run,
        now_unix_ms,
        say,
        engine.lockfile_sha256,
    )
}

fn install_with(
    root: &Path,
    records: &Path,
    engine: &Engine,
    run: &mut Runner,
    now_unix_ms: &mut dyn FnMut() -> u64,
    say: &mut dyn FnMut(&str),
    lockfile_sha256: &str,
) -> Result<Option<TapInstall>, String> {
    let Ok(bytes) = fs::read(records.join(engine.ask)) else {
        return Ok(None);
    };
    let asked = serde_json::from_slice::<Ask>(&bytes).unwrap_or_default();
    let _lock = lock_named(records, engine.lock, engine.title)?;
    let said = if asked.remove {
        remove(root, engine, say);
        let _ = fs::remove_file(records.join(engine.record));
        None
    } else {
        let said = steps(
            root,
            records,
            engine,
            run,
            now_unix_ms,
            say,
            lockfile_sha256,
        );
        if said.install == "failed" {
            remove_path(root, engine.wrapper, say);
        }
        Some(write(records, engine, said))
    };
    let _ = fs::remove_file(records.join(engine.ask));
    Ok(said)
}

fn remove_path(root: &Path, path: &str, say: &mut dyn FnMut(&str)) {
    let place = on(root, path);
    let removed = match fs::symlink_metadata(&place) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(&place),
        Ok(_) => fs::remove_file(&place),
        Err(error) => Err(error),
    };
    match removed {
        Ok(()) => say(&format!("{path} taken out")),
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => say(&format!("{path} not taken out: {error}")),
    }
}

/// The wrapper first (Harness no longer finds the agent), then the
/// agent's whole folder, a link as a link: its package, npm's tree and its
/// home, so the disk is freed.
fn remove(root: &Path, engine: &Engine, say: &mut dyn FnMut(&str)) {
    remove_path(root, engine.wrapper, say);
    remove_path(root, engine.place, say);
}

/// `args` as `lampos`, with [`Engine::place`] as `HOME`, OpenClaw's Node
/// first on the `PATH`, npm's cache in [`Engine::place`].
fn as_lampos(engine: &Engine, args: &[&str]) -> Vec<String> {
    let mut argv: Vec<String> = ["runuser", "-u", USER, "--", "env"]
        .map(str::to_owned)
        .into();
    argv.extend([
        format!("HOME={}", engine.place),
        format!("PATH={}:/usr/bin:/bin", openclaw_install::NODE_BIN),
        "SHELL=/bin/sh".to_owned(),
        format!("npm_config_cache={}", engine.cache()),
    ]);
    argv.extend(args.iter().map(|arg| (*arg).to_owned()));
    argv
}

/// `npm ci` in [`Engine::prefix`], as `lampos`, by OpenClaw's Node: the
/// pinned tree only (`--omit=dev`), no package's install scripts.
pub fn npm_ci_argv(engine: &Engine) -> Vec<String> {
    as_lampos(
        engine,
        &[
            openclaw_install::NODE,
            openclaw_install::NPM,
            "ci",
            "--prefix",
            engine.prefix,
            "--omit=dev",
            "--ignore-scripts",
            "--no-audit",
            "--no-fund",
            "--no-update-notifier",
            "--loglevel=http",
        ],
    )
}

/// Whether `argv` is a tap agent's `npm ci` ([`npm_ci_argv`]): one of the
/// long steps [`install::output_of`] gives
/// [`openclaw_install::LONG_STEP_WITHIN`], as OpenClaw's `npm ci`.
pub fn runs_long_step(argv: &[String]) -> bool {
    argv.iter().any(|arg| arg == "ci")
        && argv
            .windows(2)
            .any(|pair| pair[0] == "--prefix" && ENGINES.iter().any(|e| pair[1] == e.prefix))
}

fn make_folder(root: &Path, run: &mut Runner, path: &str, mode: u32) -> Result<(), String> {
    match fs::DirBuilder::new().mode(mode).create(on(root, path)) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        Err(error) => return Err(format!("{path}: {error}")),
    }
    run(&["chown", "-h", &format!("{USER}:{USER}"), path].map(str::to_owned))
        .map(drop)
        .map_err(|why| format!("{path} not made {USER}'s: {why}"))
}

fn write_root_file(root: &Path, path: &str, text: &str, mode: u32) -> Result<(), String> {
    write_whole(&on(root, path), text.as_bytes(), mode).map_err(|error| format!("{path}: {error}"))
}

/// The agent's entry points once its tree is there: its config (root's),
/// its seeds (`lampos`'s, only when not there), then its wrapper, last.
fn write_entry_points(root: &Path, engine: &Engine, run: &mut Runner) -> Result<(), String> {
    for (path, text) in engine.config {
        write_root_file(root, path, text, 0o644)?;
    }
    for (path, text) in engine.seeds {
        if fs::symlink_metadata(on(root, path)).is_err() {
            write_root_file(root, path, text, 0o600)?;
            run(&["chown", "-h", &format!("{USER}:{USER}"), path].map(str::to_owned))
                .map_err(|why| format!("{path} not made {USER}'s: {why}"))?;
        }
    }
    write_root_file(root, engine.wrapper, engine.wrapper_text, 0o755)
}

/// The install itself: already there, recorded `installed`; else, in
/// order, `lampos`, OpenClaw's Node, the pinned lockfile, the memory and
/// disk floors, the agent's folders, `npm ci`, each pin's version, then the
/// entry points. Each failure is recorded with its error.
fn steps(
    root: &Path,
    records: &Path,
    engine: &Engine,
    run: &mut Runner,
    now_unix_ms: &mut dyn FnMut() -> u64,
    say: &mut dyn FnMut(&str),
    lockfile_sha256: &str,
) -> TapInstall {
    let title = engine.title;
    if present(root, engine) {
        say(&format!(
            "{title} {} is already at {}: nothing installed",
            engine.version, engine.wrapper
        ));
        return record(records, engine)
            .filter(|said| said.install == "installed")
            .unwrap_or_else(|| TapInstall::installed(engine, now_unix_ms()));
    }
    write(
        records,
        engine,
        TapInstall::new("installing", None, now_unix_ms()),
    );
    let mut fail = |error: &str, why: String, say: &mut dyn FnMut(&str)| {
        say(&format!("{title} is not installed: {why}"));
        failed(now_unix_ms(), error)
    };
    if let Err(why) = install::uid_of(run, USER).and_then(|_| gid_of(run, USER)) {
        return fail("no_user", why, say);
    }
    if !on(root, openclaw_install::NODE).is_file() || !on(root, openclaw_install::NPM).is_file() {
        let why = format!(
            "no Node at {}: OpenClaw's install puts it there, so OpenClaw is installed first",
            openclaw_install::NODE
        );
        return fail("no_node", why, say);
    }
    if let Err(why) = lockfile_pinned(engine, engine.lockfile, lockfile_sha256) {
        return fail("pin_mismatch", why, say);
    }
    match available_kb(root) {
        Some(available) if available >= NEEDS_AVAILABLE_KB => {}
        available => {
            let why = match available {
                Some(available) => format!(
                    "{available} KiB of memory available, under the {NEEDS_AVAILABLE_KB} KiB it needs"
                ),
                None => format!("MemAvailable not read from {}", hermes_install::MEMINFO),
            };
            return fail("no_memory", why, say);
        }
    }
    match free_kb(run) {
        Some(free) if free >= engine.needs_free_kb => {}
        free => {
            let why = match free {
                Some(free) => format!(
                    "{free} KiB free in /var/lib, under the {} KiB it needs",
                    engine.needs_free_kb
                ),
                None => "the free space in /var/lib not read".to_owned(),
            };
            return fail("no_space", why, say);
        }
    }
    let folders = [
        (engine.place, 0o700),
        (engine.prefix, 0o755),
        (engine.home, 0o700),
    ];
    for (path, mode) in folders {
        if let Err(why) = make_folder(root, run, path, mode) {
            return fail("installer", why, say);
        }
    }
    for (path, text) in [
        (engine.manifest_at(), engine.manifest),
        (engine.lockfile_at(), engine.lockfile),
    ] {
        if let Err(why) = write_root_file(root, &path, text, 0o644) {
            return fail("installer", why, say);
        }
    }
    say(&format!(
        "{title} {}: npm ci of the pinned tree as {USER}, by OpenClaw's Node",
        engine.version
    ));
    let ran = run(&npm_ci_argv(engine));
    // npm's cache is only a second copy of the tarballs: freed either way.
    let _ = fs::remove_dir_all(on(root, &engine.cache()));
    if let Err(why) = ran {
        return fail("installer", format!("npm ci: {why}"), say);
    }
    for pin in &engine.pins {
        let found = engine.installed_version(root, pin);
        if found.as_deref() != Some(pin.version) {
            let why = format!(
                "{} is {} after npm ci, not {}",
                pin.key,
                found.as_deref().unwrap_or("not there"),
                pin.version
            );
            return fail("version", why, say);
        }
    }
    if let Err(why) = write_entry_points(root, engine, run) {
        return fail("entry", why, say);
    }
    say(&format!(
        "{title} {} installed at {}",
        engine.version, engine.wrapper
    ));
    TapInstall::installed(engine, now_unix_ms())
}

#[cfg(test)]
mod tests;
