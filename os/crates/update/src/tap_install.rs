//! The agents installed only on the app's tap (#9646 Codex, #9647 Claude
//! Code, part 2, #10676 Gemini CLI, #10734 Grok; docs/install.md, "Codex
//! and Claude Code on the lamp", "Gemini CLI on the lamp" and "Grok on the
//! lamp"): what [`crate::codex_install`], [`crate::claude_install`],
//! [`crate::gemini_install`], [`crate::grok_install`] and [`crate::opencode_install`] share, each an
//! [`Engine`] of constants.
//! Shaped like [`crate::openclaw_install`] (#6226), with three differences:
//!
//! - **Only on a tap.** [`Engine::switch`], in lamp-update's environment
//!   or its carried switch file `/etc/lampOS/update.env`
//!   (crate::switches::update_switches, the environment winning), is off
//!   unless [`TAP`] exactly; the product's unit and that file set it `tap`
//!   (after the #9646/#9647 ROW), and `PRODUCT_DEFAULT` (unset) is false;
//!   Gemini CLI, Grok and OpenCode have none ([`switched_on`], #10584): a tap alone. With it
//!   `tap`, a round never installs the agent on its own: only the app's `update/engine_install` for it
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
//!   Grok (#10734) is no npm package but one prebuilt binary
//!   ([`Engine::binary`]): fetched by `curl` as `lampos` into its own
//!   folder and kept only when its size and SHA-256 are the ones this build
//!   pins ([`Binary`], our own hash: none is published), else taken out
//!   (`pin_mismatch`); it needs no Node.
//! - **Its own namespace, as Hermes's gateway's** (#9646 #9647).
//!   [`Engine::wrapper`] in `/usr/local/bin` (so Harness and pai-tasks
//!   find it) runs only [`Engine::ns`] in its own user, mount and PID
//!   namespace, as Hermes's wrapper does, with no skill run's token or
//!   socket in its environment. [`ns_text`] is Hermes's gateway's starting
//!   text ([`hermes_gateway::base_text`], so pai-skills' and
//!   pai-control's sockets are shown by the same switches as there) with
//!   [`ns_edits`]: pai-cloud's forwarder token read before `/var/lib` is
//!   hidden and given in the agent's environment only
//!   ([`Engine::token_env`]), never in a file the install writes; the
//!   agent's folder ([`Engine::place`]: its npm tree, home and work root)
//!   and pai-tasks' work folder shown read-only, with one read-write
//!   folder only, the one the agent was started in when its parent is
//!   exactly the work root (a turn), pai-tasks' work folder (a `skill-*`
//!   run) or its `lamp` folder (`make-` or a `make-*`: a make or live ask);
//!   the home a fresh tmpfs
//!   each run with the agent's config pinned read-only; the skills and
//!   [`Engine::reads`] read-only; pai-tasks' skill-start socket folder
//!   ([`START_DIR`]) shown read-only and the launcher first on `PATH` as
//!   `skill-start`; `/run` read-only. Codex's, Claude Code's and Grok's
//!   config names the forwarder, `http://127.0.0.1:7741/v1/deepseek`, and no key;
//!   Gemini CLI's names no route and no key (its route and key are in its
//!   namespace's environment). A round
//!   keeps [`START_DIR`] there at each boot by [`START_UNIT`], while an
//!   agent of the tap's is there ([`keep_start_dir`]).
//!
//! **Refreshed.** A round that finds the agent's tree at its pins and its
//! wrapper this installer's (this build's text or an earlier one,
//! [`Engine::old_wrappers`]) but an entry point not as this build writes
//! it (the wrapper of before the namespace, or the namespace script for
//! other switches) asks the one-shot again, which writes only the entry
//! points: no `npm ci`.
//!
//! **Removed** by a round with the switch off ([`after_round_off`], the
//! path Hermes's and OpenClaw's switch-off take): the one-shot, asked
//! with [`Ask::remove`], takes out the wrapper (only when it is this
//! installer's text byte for byte: never Harness's own nor the one agent
//! namespace's), its namespace script and the agent's whole folder ([`Engine::place`]: the
//! package, npm's tree and the agent's home), so the disk is freed, and
//! the record with them. Root writes in that folder (`lampos`'s) only by
//! descriptor, no link followed ([`write_own`]).
use crate::{
    harness_install, hermes_gateway,
    hermes_install::{
        self, NEEDS_AVAILABLE_KB, STUCK_AFTER, Shown, available_kb, free_kb, gid_of, holds,
        lock_named, on,
    },
    hermes_schedule::Window,
    install::{self, Runner, USER},
    openclaw_install,
    records::write_whole,
    world::Systemd,
};
use rustix::fs::{Mode, OFlags};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, ErrorKind, Write},
    os::{fd::OwnedFd, unix::fs::DirBuilderExt},
    path::Path,
};

/// The value of [`Engine::switch`] that lets the app's tap install the
/// agent, in lamp-update's environment or its carried switch file
/// (crate::switches::update_switch_is). Any other value, or none, is off.
pub const TAP: &str = "tap";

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

/// One prebuilt binary an agent is, in place of an npm tree (Grok, #10734):
/// fetched from [`Binary::url`] and kept only with exactly [`Binary::bytes`]
/// and [`Binary::sha256`], a hash this build pins itself (its upstream
/// publishes none; where and when it was taken is said beside the pin).
pub struct Binary {
    /// Where it is fetched, https only.
    pub url: &'static str,
    /// Its SHA-256, hex.
    pub sha256: &'static str,
    /// Its size in bytes.
    pub bytes: u64,
    /// Where it is kept, under [`Engine::prefix`], 0755: the program
    /// [`Engine::program`] runs.
    pub file: &'static str,
}

impl Binary {
    /// Where `curl` writes it, beside [`Binary::file`], until it is checked.
    pub fn partial(&self) -> String {
        format!("{}.download", self.file)
    }
}

/// One agent installed on the tap: everything that differs between Codex,
/// Claude Code, Gemini CLI, Grok and OpenCode.
pub struct Engine {
    /// Its name among the engines, as the app reads it and Harness's engine
    /// id: also the command the wrapper is.
    pub name: &'static str,
    /// As said in the journal.
    pub title: &'static str,
    /// Its switch, in lamp-update's environment or its carried switch file
    /// (crate::switches::update_switches): [`TAP`] exactly, else off. `""`
    /// for none (Gemini CLI, #10676; Grok, #10734; OpenCode, #10733): always on ([`switched_on`]), so only
    /// the person's tap installs it, and it is taken out only on a `serve`
    /// with no Harness (`PAI_HARNESS_AT_ONBOARDING` off), which is what
    /// turns OpenClaw off there.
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
    /// by root, then `npm ci` run there; for a [`Binary`], the folder it is
    /// kept in.
    pub prefix: &'static str,
    /// The agent's own home (its config and state), `lampos`'s, 0700. In
    /// [`Engine::ns`] a fresh tmpfs over it each run, its files written
    /// from [`Engine::config`] and [`Engine::seeds`] ([`fresh_home_lines`]).
    pub home: &'static str,
    /// The work root, `lampos`'s, 0700: pai-tasks makes each spoken turn's
    /// fresh folder in it, the one folder of it [`Engine::ns`] shows
    /// read-write, for that turn (a skill run's or make's is pai-tasks').
    pub work: &'static str,
    /// The npm package (`""` for a [`Binary`], as the four after
    /// [`Engine::version`]).
    pub package: &'static str,
    /// Its pinned version.
    pub version: &'static str,
    /// The package and its linux-arm64 build, as the lockfile must pin them.
    pub pins: &'static [Pin],
    /// The npm project `npm ci` installs: [`Engine::package`] at
    /// [`Engine::version`] exactly.
    pub manifest: &'static str,
    /// Its lockfile, made once on a developer's machine by `npm install
    /// --package-lock-only --ignore-scripts` (npm 11, lockfile version 3).
    pub lockfile: &'static str,
    /// [`Engine::lockfile`]'s SHA-256, checked by a test and before each
    /// install.
    pub lockfile_sha256: &'static str,
    /// The agent as one prebuilt binary, not npm (Grok, #10734): none of
    /// the npm fields above is used, and it needs no Node.
    pub binary: Option<Binary>,
    /// The `/usr/local/bin` command Harness finds: [`Engine::wrapper_text`],
    /// root's, 0755, written last.
    pub wrapper: &'static str,
    pub wrapper_text: &'static str,
    /// Earlier builds' texts of the wrapper: still this installer's (taken
    /// out, written over), never [`present`].
    pub old_wrappers: &'static [&'static str],
    /// The namespace script the wrapper runs: [`ns_text`], root's, 0755.
    pub ns: &'static str,
    /// The variable the agent reads the forwarder's token from (Gemini
    /// CLI's `GEMINI_API_KEY`, the forwarder's route #10688; Grok's
    /// `PAI_HERMES_TOKEN`, never `XAI_API_KEY`, #10734).
    pub token_env: &'static str,
    /// A folder shown read-only beside the agent's own, `""` for none:
    /// Codex's and Gemini CLI's Node, OpenClaw's.
    pub reads: &'static str,
    /// Shell lines run in the namespace before the agent: its environment.
    pub run_lines: &'static str,
    /// The agent's program and its first words, run by [`Engine::ns`].
    pub program: &'static str,
    /// The instruction file the engine reads from its fresh home.
    pub guidance: &'static str,
    /// Files root writes for the agent, 0644, checked by [`present`]: its
    /// config (Codex's and Grok's `config.toml`, Gemini CLI's
    /// `.gemini/settings.json`, its folder made when not there), with no
    /// key in it.
    pub config: &'static [(&'static str, &'static str)],
    /// Files the namespace writes fresh into each run's home (a new tmpfs),
    /// left writable: what the agent changes itself as it runs (Claude
    /// Code's onboarding mark); gone when the run ends.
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
    /// Why the last try failed: a wrapper there that this installer did
    /// not write (Harness's own, the agent namespace's: never written
    /// over), a lockfile not this build's pin, no
    /// `lampos`, no Node of OpenClaw's, too little memory or disk, `npm ci`
    /// failing, a package not at its pin after it, an entry point not
    /// written, the one-shot not started, or stopped by the watch.
    pub const ERRORS: [&str; 12] = [
        "foreign_wrapper",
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
    /// [`Shown::skills`] for the namespace script. Absent is off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skills: bool,
    /// [`Shown::tasks`] for the namespace script. Absent is off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tasks: bool,
}

impl Ask {
    fn shown(&self) -> Shown {
        Shown {
            skills: self.skills,
            tasks: self.tasks,
            one_path: false,
        }
    }
}

/// pai-tasks' skill-start socket folder, shown read-only in each
/// [`Engine::ns`]: the one Hermes's and OpenClaw's gateways show.
pub const START_DIR: &str = hermes_gateway::START_SOCKET_DIR;
/// The folder each [`Engine::ns`] makes on its read-only `/run`, first on
/// the agent's `PATH`: only a link `skill-start` to
/// [`hermes_gateway::SKILL_START`]. The name Hermes's gateway's namespace
/// gives the same link ([`hermes_gateway::LAUNCHER_DIR`]): each namespace
/// makes it on a `/run` of its own, so they never meet, and the name is
/// on the private-path list already (tools/private-path-check).
pub const LAUNCHER_DIR: &str = hermes_gateway::LAUNCHER_DIR;

/// The unit that makes [`START_DIR`] at each boot while an agent of the
/// tap's is there ([`keep_start_dir`]): a lamp with a tap's agent
/// alone may run neither OpenClaw's nor Hermes's gateway, whose units are
/// otherwise the folder's only makers. Written by a round (its sandbox
/// writes `/etc/systemd/system`, never `/run`), enabled by [`START_WANTS`].
pub const START_UNIT: &str = "pai-skill-start-dir.service";
/// What `systemctl enable` makes of [`START_UNIT`]'s `WantedBy`.
pub const START_WANTS: &str =
    "/etc/systemd/system/multi-user.target.wants/pai-skill-start-dir.service";
/// [`START_UNIT`]'s text: the folder as the gateways' units make it
/// (`lampos`'s, 0755, kept past a stop), and nothing run.
pub const START_UNIT_TEXT: &str = "\
# lamp-skill-start-dir: the folder of pai-tasks' socket for /usr/local/lib/pai/skill-start, /run/pai-skill-start, made
# at each boot while Codex or Claude Code from the app's tap is there (#9646 #9647; lampOS/docs/install.md, \"Codex and
# Claude Code on the lamp\"), as OpenClaw's and Hermes's gateway units make it. Written by a round of lamp-update; taken
# out once neither is there (the folder then stays, empty, until the next boot).
[Unit]
Description=lampOS skill-start socket folder (lamp-skill-start-dir)
Before=pai-tasks.service

[Service]
Type=oneshot
RemainAfterExit=yes
User=pai
Group=pai
ExecStart=/bin/true
RuntimeDirectory=pai-skill-start
RuntimeDirectoryMode=0755
RuntimeDirectoryPreserve=yes

[Install]
WantedBy=multi-user.target
";

/// While an agent of the tap's is there: [`START_UNIT`] written (systemd
/// reloaded when it changed), enabled, and started when [`START_DIR`] is
/// not there. Each failure is said; none fails the round.
pub fn keep_start_dir(root: &Path, systemd: &mut dyn Systemd, say: &mut dyn FnMut(&str)) {
    let mut changed = match crate::writer_unit::write_unit(root, START_UNIT, START_UNIT_TEXT) {
        Ok(written) => written,
        Err(why) => {
            say(&format!("{START_UNIT} not written: {why}"));
            return;
        }
    };
    let wants = on(root, START_WANTS);
    let target = format!("/{}/{START_UNIT}", crate::writer_unit::FOLDER);
    if fs::read_link(&wants).ok().as_deref() != Some(Path::new(&target)) {
        let made = wants
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| match fs::symlink_metadata(&wants) {
                Ok(_) => fs::remove_file(&wants),
                Err(_) => Ok(()),
            })
            .and_then(|()| std::os::unix::fs::symlink(&target, &wants));
        match made {
            Ok(()) => changed = true,
            Err(error) => say(&format!("{START_UNIT} not enabled: {error}")),
        }
    }
    if changed && let Err(why) = systemd.reload() {
        say(&format!(
            "{START_UNIT} written, but systemd not reloaded: {why}"
        ));
    }
    if !on(root, START_DIR).is_dir() {
        match systemd.start_unit(START_UNIT) {
            Ok(()) => say(&format!("{START_UNIT} started: {START_DIR} made")),
            Err(why) => say(&format!("{START_UNIT} not started: {why}")),
        }
    }
}

/// No agent of the tap's left: [`START_UNIT`] disabled and taken out
/// (systemd reloaded). [`START_DIR`] is left until the next boot: empty,
/// `lampos`'s, and a gateway's unit may keep it too.
fn drop_start_dir(root: &Path, systemd: &mut dyn Systemd, say: &mut dyn FnMut(&str)) {
    let unit = root.join(crate::writer_unit::FOLDER).join(START_UNIT);
    let mut changed = false;
    for path in [on(root, START_WANTS), unit] {
        if fs::symlink_metadata(&path).is_ok() {
            match fs::remove_file(&path) {
                Ok(()) => changed = true,
                Err(error) => say(&format!("{} not taken out: {error}", path.display())),
            }
        }
    }
    if changed {
        say(&format!(
            "{START_UNIT} taken out: no agent of the app's tap is left"
        ));
        if let Err(why) = systemd.reload() {
            say(&format!("systemd not reloaded: {why}"));
        }
    }
}

/// The folder the agent starts in (`$D`) read-write alone, the rest of the
/// agent's folder (`$H`, its tree, its home and its work root) and
/// pai-tasks' work folder (`$W`) read-only (RL's P3-1 on #9671): nothing a
/// turn, a make or a skill's run writes is loaded by a later turn as config
/// or instructions (Claude Code reads `CLAUDE.md` in every parent of its
/// folder, Codex `AGENTS.md` up to its project's root). `$D` is shown only
/// when its parent is exactly the work root (a turn's folder), `$W` (a
/// skill's run, `skill-*`) or `$W/lamp` (a make: pai-tasks' one
/// `make-`, or a `make-*`); any other has
/// no folder read-write but its fresh home and `/tmp`. Bound before its
/// parent is made read-only, so it stays read-write.
pub const PIN_LINES: &str = "\
# Nothing a turn writes is loaded by a later turn (#9671): the folder it starts in alone read-write, the agent's folder and
# pai-tasks' work folder read-only, its home a fresh tmpfs with its config written from this script, read-only.
E=
case ${D%/*}:${D##*/} in \"$H/work\":?*|\"${W:-/-}\":skill-?*|\"${W:-/-}/lamp\":make-*) E=$D ;; esac
if [ -n \"$E\" ] && [ -d \"$E\" ]; then mount --bind \"$E\" \"$E\" || fail \"$E not shown\"; fi
ro \"$H\"
if [ -n \"$W\" ]; then ro \"$W\"; fi
unset E
";

/// The end of each file's text the namespace script writes, as its
/// here-document's last line: in no file's text (a test holds it).
pub const TEXT_END: &str = "LAMPOS_TEXT_END";

/// Shared by project guidance and the fresh per-turn homes.
pub const ROBOT_POINTER: &str = "Read /etc/pai/robot.toml for this robot’s parts and limits.";

/// The lines that make [`Engine::home`] fresh for each run: a tmpfs over
/// it (the agent's, as the namespace's root is `lampos`), then each of
/// [`Engine::config`] written from this script's text (its folder made
/// first when that is not the home itself: Gemini CLI's `.gemini`) and
/// bound read-only over itself (the agent, in its nested user namespace,
/// can neither remount nor replace it), then each of [`Engine::seeds`],
/// left for the agent to write. Nothing the agent wrote in a run is there
/// the next.
pub fn fresh_home_lines(engine: &Engine) -> String {
    let home = engine.home;
    let mut lines = format!(
        "mount -t tmpfs -o size=256m,mode=0700,nosuid,nodev none {home} || fail \"no fresh {home}\"\n"
    );
    for (path, text) in engine.config {
        if let Some((dir, _)) = path.rsplit_once('/')
            && dir != home
        {
            lines += &format!("mkdir -p {dir} || fail \"no {dir}\"\n");
        }
        lines += &format!(
            "cat > {path} <<'{TEXT_END}' || fail \"no {path}\"\n{text}{TEXT_END}\n\
             mount --bind {path} {path} && ro {path} || fail \"{path} not read-only\"\n"
        );
    }
    // Direct runs start outside the lamp project. Write the engine's own
    // instruction file in its fresh config directory, never in a past run.
    let file = engine.guidance;
    // A file in a folder of the home (OpenCode's) gets that folder first.
    let dir = file
        .rsplit_once('/')
        .map(|(dir, _)| format!("  mkdir -p {home}/{dir} || fail \"no {home}/{dir}\"\n"))
        .unwrap_or_default();
    lines += &format!(
        r#"if [ -f /etc/pai/ROBOT.md ] && [ -f /etc/pai/robot.toml ]; then
{dir}  cat /etc/pai/ROBOT.md > {home}/{file} && printf '\n%s\n' '{ROBOT_POINTER}' >> {home}/{file} || fail "no {file}"
  mount --bind {home}/{file} {home}/{file} && ro {home}/{file} || fail "{file} not read-only"
fi
"#
    );
    for (path, text) in engine.seeds {
        lines += &format!("cat > {path} <<'{TEXT_END}' || fail \"no {path}\"\n{text}{TEXT_END}\n");
    }
    lines
}

/// What [`ns_text`] changes in [`hermes_gateway::base_text`] for
/// `engine`, in order, each found exactly once whatever the switches (a
/// test holds it), as Hermes's gateway's [`hermes_gateway::NS_EDITS`].
pub fn ns_edits(engine: &Engine) -> [(String, String); 11] {
    let (name, place, home) = (engine.name, engine.place, engine.home);
    let token = hermes_install::TOKEN;
    let token_env = engine.token_env;
    [
        (
            "# lampOS: Hermes on the lamp, inside the namespace /usr/local/bin/hermes makes (#5978; lampOS/docs/install.md,\n".to_owned(),
            format!(
                "# lampOS: {name}-ns, {title} for pai-tasks' direct runs (#9646 #9647), as Hermes's gateway's namespace. It reads\n\
                 # the forwarder token before /var/lib is hidden, shows {place} and pai-tasks' work folder, pai-tasks'\n\
                 # skill-start socket folder /run/pai-skill-start read-only and puts skill-start first on PATH; the rest as\n\
                 # Hermes's own, inside the namespace /usr/local/bin/{name} makes (#5978; lampOS/docs/install.md,\n",
                title = engine.title
            ),
        ),
        (
            "[ -n \"${PAI_NS_UID-}\" ] && [ -n \"${PAI_NS_GID-}\" ] || exit 1\n".to_owned(),
            "read -r _ PAI_NS_UID _ < /proc/self/uid_map && read -r _ PAI_NS_GID _ < /proc/self/gid_map || exit 1\n\
             unset HERMES_YOLO_MODE PAI_NS_HOME PAI_NS_NET PAI_NS_EGRESS PAI_CONTROL_TOKEN PAI_CONTROL_SOCKET\n\
             [ -n \"${PAI_NS_UID-}\" ] && [ -n \"${PAI_NS_GID-}\" ] || exit 1\n"
                .to_owned(),
        ),
        (
            "H=/var/lib/pai-hermes W=".to_owned(),
            format!("H={place} W="),
        ),
        (
            "S=/tmp/.lampos-ns\n".to_owned(),
            format!("S=/tmp/.lampos-ns\nQ={START_DIR}\nN={}\n", engine.reads),
        ),
        (
            "mount -t tmpfs -o size=256m,mode=1777,nosuid,nodev none /tmp || fail \"no /tmp\"\n".to_owned(),
            format!(
                "T=$(cat {token} 2>/dev/null) && [ -n \"$T\" ] || fail \"no forwarder token at {token}\"\n\
                 {token_env}=$T\n\
                 export {token_env}\n\
                 unset T\n\
                 mount -t tmpfs -o size=256m,mode=1777,nosuid,nodev none /tmp || fail \"no /tmp\"\n"
            ),
        ),
        (
            "if [ -d \"$K\" ]; then mount --bind \"$K\" \"$S/k\" || fail \"no $K\"; else K=; fi\n".to_owned(),
            "if [ -d \"$K\" ]; then mount --bind \"$K\" \"$S/k\" || fail \"no $K\"; else K=; fi\n\
             if [ -d \"$Q\" ]; then mkdir -m 0700 \"$S/q\" && mount --bind \"$Q\" \"$S/q\" || fail \"no $Q\"; else Q=; fi\n\
             if [ -n \"$N\" ] && [ -d \"$N\" ]; then mkdir -m 0700 \"$S/n\" && mount --bind \"$N\" \"$S/n\" || fail \"no $N\"; else N=; fi\n"
                .to_owned(),
        ),
        (
            "if [ -n \"$K\" ]; then mkdir -p \"$K\" && mount --move \"$S/k\" \"$K\" && ro \"$K\" || fail \"$K not shown\"; fi\n".to_owned(),
            "if [ -n \"$K\" ]; then mkdir -p \"$K\" && mount --move \"$S/k\" \"$K\" && ro \"$K\" || fail \"$K not shown\"; fi\n\
             if [ -n \"$Q\" ]; then mkdir -p \"$Q\" && mount --move \"$S/q\" \"$Q\" && ro \"$Q\" || fail \"$Q not shown\"; fi\n\
             if [ -n \"$N\" ]; then mkdir -p \"$N\" && mount --move \"$S/n\" \"$N\" && ro \"$N\" || fail \"$N not shown\"; fi\n"
                .to_owned(),
        ),
        (
            "rmdir \"$S/h\" \"$S/w\" \"$S/k\"".to_owned(),
            "{ [ -z \"$Q\" ] || rmdir \"$S/q\"; } && { [ -z \"$N\" ] || rmdir \"$S/n\"; } && rmdir \"$S/h\" \"$S/w\" \"$S/k\"".to_owned(),
        ),
        (
            "mount -o remount,bind,ro,nosuid,nodev,noexec /run || fail \"/run not read-only\"\n".to_owned(),
            format!(
                "{PIN_LINES}{}\
                 mkdir -m 0755 {LAUNCHER_DIR} && ln -s {} {LAUNCHER_DIR}/skill-start || fail \"no skill-start for {name}\"\n\
                 mount -o remount,bind,ro,nosuid,nodev,noexec /run || fail \"/run not read-only\"\n",
                fresh_home_lines(engine),
                hermes_gateway::SKILL_START
            ),
        ),
        (
            "U=$PAI_NS_UID G=$PAI_NS_GID HOME=$H\n".to_owned(),
            format!("U=$PAI_NS_UID G=$PAI_NS_GID HOME={home}\n"),
        ),
        (
            hermes_gateway::RUN_LINE.to_owned(),
            format!(
                "PATH={LAUNCHER_DIR}:$PATH\n\
                 export PATH\n\
                 {}exec /usr/bin/unshare --user --map-user=\"$U\" --map-group=\"$G\" {} \"$@\"\n",
                engine.run_lines, engine.program
            ),
        ),
    ]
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
pub const ENGINES: [&Engine; 5] = [
    &crate::codex_install::ENGINE,
    &crate::claude_install::ENGINE,
    &crate::gemini_install::ENGINE,
    &crate::grok_install::ENGINE,
    &crate::opencode_install::ENGINE,
];

/// Each of [`ENGINES`] on as far as its switch goes: `switched`
/// (crate::switches::UpdateSwitches::taps) for one with a switch, always
/// for one with none (Gemini CLI, #10676, Grok, #10734, and OpenCode, #10733: the person's
/// tap is its only gate, under the owner's no-new-flags rule, #10584).
pub fn switched_on(switched: [bool; 5]) -> [bool; 5] {
    std::array::from_fn(|at| ENGINES[at].switch.is_empty() || switched[at])
}

/// The engine named `name`, if this build installs it on a tap.
pub fn named(name: &str) -> Option<&'static Engine> {
    ENGINES.into_iter().find(|engine| engine.name == name)
}

/// [`Engine::ns`]'s text for `shown`: [`hermes_gateway::base_text`] with
/// [`ns_edits`], its messages as `<engine>-ns`.
pub fn ns_text(engine: &Engine, shown: Shown) -> String {
    let mut text = hermes_gateway::base_text(shown);
    for (from, to) in ns_edits(engine) {
        text = text.replacen(&from, &to, 1);
    }
    text.replace("hermes-ns: ", &format!("{}-ns: ", engine.name))
        .replace(
            "only inside the namespace /usr/local/bin/hermes makes",
            &format!("only inside the namespace {} makes", engine.wrapper),
        )
}

/// The agent's pinned tree there: each [`Pin`] at its version and this
/// build's lockfile; for a [`Binary`], a file of its pinned size at
/// [`Binary::file`] (its SHA-256 was checked when it was fetched: a round
/// never reads 170 MiB to hash it again).
fn tree_present(root: &Path, engine: &Engine) -> bool {
    if let Some(binary) = &engine.binary {
        return fs::symlink_metadata(on(root, binary.file))
            .is_ok_and(|meta| meta.is_file() && meta.len() == binary.bytes);
    }
    engine
        .pins
        .iter()
        .all(|pin| engine.installed_version(root, pin).as_deref() == Some(pin.version))
        && holds(root, &engine.lockfile_at(), engine.lockfile)
}

/// The agent there as this build puts it for `shown`, under `root`: its
/// pinned tree, its config, its wrapper and its namespace script.
pub fn present(root: &Path, engine: &Engine, shown: Shown) -> bool {
    tree_present(root, engine)
        && engine
            .config
            .iter()
            .all(|(path, text)| holds(root, path, text))
        && holds(root, engine.wrapper, engine.wrapper_text)
        && holds(root, engine.ns, &ns_text(engine, shown))
        && on(root, engine.work).is_dir()
}

/// Whether the wrapper at [`Engine::wrapper`] is this installer's, byte
/// for byte (this build's text or an earlier one's): only then is it ever
/// taken out or written over. Another one there (Harness's own, or the one
/// agent namespace's) is never touched.
pub fn wrapper_ours(root: &Path, engine: &Engine) -> bool {
    std::iter::once(engine.wrapper_text)
        .chain(engine.old_wrappers.iter().copied())
        .any(|text| holds(root, engine.wrapper, text))
}

/// A file at [`Engine::wrapper`] that is not this installer's: never
/// written over, so the install refuses (`foreign_wrapper`).
fn wrapper_foreign(root: &Path, engine: &Engine) -> bool {
    fs::symlink_metadata(on(root, engine.wrapper)).is_ok() && !wrapper_ours(root, engine)
}

/// Anything this installer left under `root`: its wrapper (exactly its
/// text) or its own folder.
fn there(root: &Path, engine: &Engine) -> bool {
    wrapper_ours(root, engine)
        || fs::symlink_metadata(on(root, engine.ns)).is_ok()
        || fs::symlink_metadata(on(root, engine.place)).is_ok()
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
    for pin in engine.pins {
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

fn write_ask(records: &Path, engine: &Engine, remove: bool, shown: Shown) -> io::Result<()> {
    let ask = Ask {
        version: 1,
        remove,
        skills: shown.skills,
        tasks: shown.tasks,
    };
    let text = serde_json::to_vec(&ask).map_err(io::Error::other)?;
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
/// failure does not hold it. Its tree there with this installer's wrapper
/// but an entry point not as this build writes it for `shown` (an earlier
/// build's wrapper, or the namespace script for other switches) is asked
/// for again, tap or not: the one-shot writes the entry points alone
/// ([`steps`]). First, [`keep_start_dir`].
#[allow(clippy::too_many_arguments)]
pub fn after_round(
    root: &Path,
    records: &Path,
    engine: &Engine,
    asked: bool,
    shown: Shown,
    systemd: &mut dyn Systemd,
    now_unix_ms: u64,
    window: Result<Window, String>,
    say: &mut dyn FnMut(&str),
) -> Option<TapInstall> {
    let title = engine.title;
    if there(root, engine) {
        keep_start_dir(root, systemd, say);
    }
    let before = record(records, engine);
    if before.as_ref().is_some_and(|said| {
        said.install == "installing"
            && now_unix_ms.saturating_sub(said.at_unix_ms) < STUCK_AFTER.as_millis() as u64
    }) {
        return None;
    }
    if present(root, engine, shown) {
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
    let refresh = tree_present(root, engine) && wrapper_ours(root, engine);
    if refresh && !asked {
        say(&format!(
            "{title}: its wrapper or namespace script is not as this build writes it: asked again"
        ));
    }
    if !asked && !refresh {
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
    if let Err(error) = write_ask(records, engine, false, shown) {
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
    if !ENGINES.into_iter().any(|engine| there(root, engine)) {
        drop_start_dir(root, systemd, say);
    }
    if !there(root, engine) {
        for name in [engine.record, engine.ask] {
            let _ = fs::remove_file(records.join(name));
        }
        return false;
    }
    let started = write_ask(records, engine, true, Shown::default())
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
            asked.shown(),
            run,
            now_unix_ms,
            say,
            lockfile_sha256,
        );
        if said.install == "failed" {
            if wrapper_ours(root, engine) {
                remove_path(root, engine.wrapper, say);
            }
            remove_path(root, engine.ns, say);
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

/// The wrapper first, only when it is this installer's ([`wrapper_ours`]),
/// then its namespace script, then the agent's whole folder, a link as a
/// link: its package, npm's tree and its home, so the disk is freed.
fn remove(root: &Path, engine: &Engine, say: &mut dyn FnMut(&str)) {
    if wrapper_ours(root, engine) {
        remove_path(root, engine.wrapper, say);
    }
    remove_path(root, engine.ns, say);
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

/// Whether `argv` is a tap agent's `npm ci` ([`npm_ci_argv`]) or its
/// binary's fetch ([`fetch_argv`]): one of the long steps
/// [`install::output_of`] gives [`openclaw_install::LONG_STEP_WITHIN`], as
/// OpenClaw's `npm ci`.
pub fn runs_long_step(argv: &[String]) -> bool {
    let npm_ci = argv.iter().any(|arg| arg == "ci")
        && argv
            .windows(2)
            .any(|pair| pair[0] == "--prefix" && ENGINES.iter().any(|e| pair[1] == e.prefix));
    npm_ci
        || argv.windows(2).any(|pair| {
            pair[0] == "-o"
                && ENGINES
                    .iter()
                    .filter_map(|e| e.binary.as_ref())
                    .any(|binary| pair[1] == binary.partial())
        })
}

/// `curl` fetching `binary` as `lampos` into [`Binary::partial`]: https
/// only, no `.curlrc` read (`-q`), at most its pinned size.
pub fn fetch_argv(engine: &Engine, binary: &Binary) -> Vec<String> {
    let bytes = binary.bytes.to_string();
    let partial = binary.partial();
    as_lampos(
        engine,
        &[
            "curl",
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--tlsv1.2",
            "--max-filesize",
            &bytes,
            "-o",
            &partial,
            binary.url,
        ],
    )
}

/// [`Binary::partial`], fetched as `lampos` ([`fetch_argv`]), read back by
/// root by descriptor with no link followed (and never blocking on a FIFO
/// put there): a regular file of exactly [`Binary::bytes`] whose SHA-256 is
/// [`Binary::sha256`] is made 0755, synced and renamed onto
/// [`Binary::file`], and the name must then still be that file; any other
/// is taken out (`pin_mismatch`). Every other file in its folder (an
/// earlier version's binary) is then taken out, so a version bump frees the
/// old one. Not fetched: `installer`. The file stays `lampos`'s, as an npm
/// agent's tree does: the agent runs as `lampos` anyway, so one it changed
/// later gains it nothing it did not have.
fn fetch_binary(
    root: &Path,
    engine: &Engine,
    binary: &Binary,
    run: &mut Runner,
) -> Result<(), (&'static str, String)> {
    let installer = |error: io::Error| ("installer", format!("{}: {error}", binary.file));
    let partial = binary.partial();
    let (dirs, leaf) = parts(engine, &partial).map_err(installer)?;
    let (_, name) = parts(engine, binary.file).map_err(installer)?;
    let dir = open_own(root, engine, &dirs).map_err(installer)?;
    let drop_partial = || {
        let _ = rustix::fs::unlinkat(&dir, leaf, rustix::fs::AtFlags::empty());
    };
    drop_partial();
    if let Err(why) = run(&fetch_argv(engine, binary)) {
        drop_partial();
        return Err((
            "installer",
            format!("not fetched from {}: {why}", binary.url),
        ));
    }
    let checked = rustix::fs::openat(
        &dir,
        leaf,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(io::Error::from)
    .and_then(|file| {
        let stat = rustix::fs::fstat(&file)?;
        let size = u64::try_from(stat.st_size).unwrap_or(0);
        if !rustix::fs::FileType::from_raw_mode(stat.st_mode).is_file() || size != binary.bytes {
            return Ok(Err(format!("{size} B, not {} B", binary.bytes)));
        }
        let file = fs::File::from(file);
        let found = crate::round::read_sha256(&file)?;
        if found != binary.sha256 {
            return Ok(Err(format!("sha256 {found}, not {}", binary.sha256)));
        }
        rustix::fs::fchmod(&file, Mode::from_raw_mode(0o755))?;
        // A round trusts the kept file by its size alone: its bytes are on
        // the disk before its name is.
        file.sync_all()?;
        Ok(Ok((stat.st_dev, stat.st_ino)))
    });
    match checked {
        Ok(Ok(checked)) => {
            if let Err(error) = rustix::fs::renameat(&dir, leaf, &dir, name) {
                drop_partial();
                return Err(installer(error.into()));
            }
            let _ = rustix::fs::fsync(&dir);
            let kept = rustix::fs::statat(&dir, name, rustix::fs::AtFlags::SYMLINK_NOFOLLOW)
                .map(|stat| (stat.st_dev, stat.st_ino));
            if kept.ok() != Some(checked) {
                let _ = rustix::fs::unlinkat(&dir, name, rustix::fs::AtFlags::empty());
                return Err((
                    "pin_mismatch",
                    format!("{} changed between its check and its rename", binary.file),
                ));
            }
            // An earlier version's binary (or anything else here) goes.
            // Listed by its descriptor too, never by a path a link may move.
            if let Ok(entries) = rustix::fs::Dir::read_from(&dir) {
                for other in entries.flatten() {
                    let other = other.file_name();
                    if ![&b"."[..], b"..", name.as_bytes()].contains(&other.to_bytes()) {
                        let _ = rustix::fs::unlinkat(&dir, other, rustix::fs::AtFlags::empty());
                    }
                }
            }
            Ok(())
        }
        Ok(Err(why)) => {
            drop_partial();
            Err(("pin_mismatch", format!("{} gave {why}", binary.url)))
        }
        Err(error) => {
            drop_partial();
            Err(installer(error))
        }
    }
}

/// `lampos`'s ids, as the install found them.
#[derive(Clone, Copy)]
struct Ids {
    uid: rustix::process::Uid,
    gid: rustix::process::Gid,
}

const DIR_FLAGS: OFlags = OFlags::DIRECTORY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::RDONLY)
    .union(OFlags::CLOEXEC);

/// `path` (under [`Engine::place`]) as the folders below the place and its
/// last name: what [`open_own`] and [`write_own`] walk.
fn parts<'a>(engine: &Engine, path: &'a str) -> io::Result<(Vec<&'a str>, &'a str)> {
    let rel = path
        .strip_prefix(engine.place)
        .and_then(|rel| rel.strip_prefix('/'))
        .ok_or_else(|| io::Error::other(format!("{path} is not under {}", engine.place)))?;
    let mut names: Vec<&str> = rel.split('/').collect();
    let leaf = names.pop().unwrap_or_default();
    Ok((names, leaf))
}

/// The agent's folder (`lampos`'s, so `lampos` may plant a link in it),
/// then each of `dirs` under it, each opened by its descriptor with no
/// link followed: root never writes through a link `lampos` planted
/// (RL's P3 on #9671). [`Engine::place`]'s own parent, `/var/lib`, is
/// root's.
fn open_own(root: &Path, engine: &Engine, dirs: &[&str]) -> io::Result<OwnedFd> {
    let mut dir = rustix::fs::open(on(root, engine.place), DIR_FLAGS, Mode::empty())?;
    for name in dirs {
        dir = rustix::fs::openat(&dir, *name, DIR_FLAGS, Mode::empty())?;
    }
    Ok(dir)
}

/// [`Engine::place`], [`Engine::prefix`], [`Engine::home`] and
/// [`Engine::work`], each made when not there and given to `lampos`, by
/// descriptor: a link where one should be is refused, never followed.
fn make_folders(root: &Path, engine: &Engine, ids: Ids) -> io::Result<()> {
    match fs::DirBuilder::new()
        .mode(0o700)
        .create(on(root, engine.place))
    {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let place = open_own(root, engine, &[])?;
    rustix::fs::fchown(&place, Some(ids.uid), Some(ids.gid))?;
    for (path, mode) in [
        (engine.prefix, 0o755),
        (engine.home, 0o700),
        (engine.work, 0o700),
    ] {
        let (_, name) = parts(engine, path)?;
        match rustix::fs::mkdirat(&place, name, Mode::from_raw_mode(mode as _)) {
            Err(rustix::io::Errno::EXIST) | Ok(()) => {}
            Err(error) => return Err(error.into()),
        }
        let folder = rustix::fs::openat(&place, name, DIR_FLAGS, Mode::empty())?;
        rustix::fs::fchown(&folder, Some(ids.uid), Some(ids.gid))?;
    }
    Ok(())
}

/// `text` written whole at `path` under [`Engine::place`], by descriptor:
/// a file of its own beside (made new, no link followed), given `mode` and
/// `owner`, then renamed over the name in the same folder (a link there is
/// replaced, never followed).
fn write_own(
    root: &Path,
    engine: &Engine,
    path: &str,
    text: &str,
    mode: u32,
    owner: Option<Ids>,
) -> io::Result<()> {
    let (dirs, leaf) = parts(engine, path)?;
    // A folder of the path not there yet (Gemini CLI's `home/.gemini`) is
    // made, root's, 0755, by descriptor: a link there is never followed.
    for at in 1..dirs.len() {
        match rustix::fs::mkdirat(
            open_own(root, engine, &dirs[..at])?,
            dirs[at],
            Mode::from_raw_mode(0o755),
        ) {
            Err(rustix::io::Errno::EXIST) | Ok(()) => {}
            Err(error) => return Err(error.into()),
        }
    }
    let dir = open_own(root, engine, &dirs)?;
    let beside = format!(".{leaf}.lamp-update");
    let _ = rustix::fs::unlinkat(&dir, beside.as_str(), rustix::fs::AtFlags::empty());
    let file = rustix::fs::openat(
        &dir,
        beside.as_str(),
        OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_raw_mode(mode as _),
    )?;
    rustix::fs::fchmod(&file, Mode::from_raw_mode(mode as _))?;
    if let Some(ids) = owner {
        rustix::fs::fchown(&file, Some(ids.uid), Some(ids.gid))?;
    }
    let mut file = fs::File::from(file);
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    rustix::fs::renameat(&dir, beside.as_str(), &dir, leaf)?;
    Ok(())
}

/// Whether `path` under [`Engine::place`] is there, by descriptor.
fn own_there(root: &Path, engine: &Engine, path: &str) -> io::Result<bool> {
    let (dirs, leaf) = parts(engine, path)?;
    let dir = open_own(root, engine, &dirs)?;
    match rustix::fs::statat(&dir, leaf, rustix::fs::AtFlags::SYMLINK_NOFOLLOW) {
        Ok(_) => Ok(true),
        Err(rustix::io::Errno::NOENT) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// The agent's entry points once its tree is there: its config (root's,
/// in its home), its seeds (`lampos`'s, only when not there), its
/// namespace script for `shown` (root's, 0755), then its wrapper in
/// `/usr/local/bin`, last.
fn write_entry_points(root: &Path, engine: &Engine, shown: Shown, ids: Ids) -> Result<(), String> {
    fn at(path: &str) -> impl Fn(io::Error) -> String + '_ {
        move |error| format!("{path}: {error}")
    }
    for (path, text) in engine.config {
        write_own(root, engine, path, text, 0o644, None).map_err(at(path))?;
    }
    for (path, text) in engine.seeds {
        if !own_there(root, engine, path).map_err(at(path))? {
            write_own(root, engine, path, text, 0o600, Some(ids)).map_err(at(path))?;
        }
    }
    if wrapper_foreign(root, engine) {
        return Err(format!(
            "{} appeared and is not this installer's wrapper: left as it is",
            engine.wrapper
        ));
    }
    let ns = on(root, engine.ns);
    ns.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| write_whole(&ns, ns_text(engine, shown).as_bytes(), 0o755))
        .map_err(at(engine.ns))?;
    write_whole(
        &on(root, engine.wrapper),
        engine.wrapper_text.as_bytes(),
        0o755,
    )
    .map_err(at(engine.wrapper))
}

/// The install itself: already there, recorded `installed`; else, in
/// order, `lampos`, OpenClaw's Node, the pinned lockfile, the memory and
/// disk floors, the agent's folders, `npm ci`, each pin's version, then the
/// entry points. Each failure is recorded with its error.
#[allow(clippy::too_many_arguments)]
fn steps(
    root: &Path,
    records: &Path,
    engine: &Engine,
    shown: Shown,
    run: &mut Runner,
    now_unix_ms: &mut dyn FnMut() -> u64,
    say: &mut dyn FnMut(&str),
    lockfile_sha256: &str,
) -> TapInstall {
    let title = engine.title;
    if present(root, engine, shown) {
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
    // RL's P3 on #9671: Harness's own `codex`/`claude`, or the agent
    // namespace's, is never written over.
    if wrapper_foreign(root, engine) {
        let why = format!(
            "{} is there and is not this installer's wrapper: it is left as it is",
            engine.wrapper
        );
        return fail("foreign_wrapper", why, say);
    }
    let ids = install::uid_of(run, USER).and_then(|uid| {
        let gid = gid_of(run, USER)?;
        let id = |id: String| id.parse::<u32>().map_err(|error| format!("{id}: {error}"));
        Ok(Ids {
            uid: rustix::process::Uid::from_raw(id(uid)?),
            gid: rustix::process::Gid::from_raw(id(gid)?),
        })
    });
    let ids = match ids {
        Ok(ids) => ids,
        Err(why) => return fail("no_user", why, say),
    };
    // Refreshed (#9646 #9647): the pinned tree is there, so only the entry
    // points are written, with no npm ci.
    if tree_present(root, engine) {
        if let Err(error) = make_folders(root, engine, ids) {
            return fail("installer", format!("{}: {error}", engine.place), say);
        }
        if let Err(why) = write_entry_points(root, engine, shown, ids) {
            return fail("entry", why, say);
        }
        say(&format!(
            "{title} {}: its entry points written again at {} and {}",
            engine.version, engine.wrapper, engine.ns
        ));
        return TapInstall::installed(engine, now_unix_ms());
    }
    if engine.binary.is_none()
        && (!on(root, openclaw_install::NODE).is_file()
            || !on(root, openclaw_install::NPM).is_file())
    {
        let why = format!(
            "no Node at {}: OpenClaw's install puts it there, so OpenClaw is installed first",
            openclaw_install::NODE
        );
        return fail("no_node", why, say);
    }
    if engine.binary.is_none()
        && let Err(why) = lockfile_pinned(engine, engine.lockfile, lockfile_sha256)
    {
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
    if let Err(error) = make_folders(root, engine, ids) {
        return fail("installer", format!("{}: {error}", engine.place), say);
    }
    if let Some(binary) = &engine.binary {
        say(&format!(
            "{title} {}: fetching its binary as {USER}, checked by its pinned SHA-256",
            engine.version
        ));
        if let Err((error, why)) = fetch_binary(root, engine, binary, run) {
            return fail(error, why, say);
        }
    } else {
        say(&format!(
            "{title} {}: npm ci of the pinned tree as {USER}, by OpenClaw's Node",
            engine.version
        ));
        if let Err((error, why)) = npm_tree(root, engine, run) {
            return fail(error, why, say);
        }
    }
    if let Err(why) = write_entry_points(root, engine, shown, ids) {
        return fail("entry", why, say);
    }
    say(&format!(
        "{title} {} installed at {}",
        engine.version, engine.wrapper
    ));
    TapInstall::installed(engine, now_unix_ms())
}

/// The npm agent's tree: its manifest and lockfile written, `npm ci` run
/// (npm's cache freed after), then each pin's version checked.
fn npm_tree(root: &Path, engine: &Engine, run: &mut Runner) -> Result<(), (&'static str, String)> {
    for (path, text) in [
        (engine.manifest_at(), engine.manifest),
        (engine.lockfile_at(), engine.lockfile),
    ] {
        write_own(root, engine, &path, text, 0o644, None)
            .map_err(|error| ("installer", format!("{path}: {error}")))?;
    }
    let ran = run(&npm_ci_argv(engine));
    // npm's cache is only a second copy of the tarballs: freed either way.
    let _ = fs::remove_dir_all(on(root, &engine.cache()));
    if let Err(why) = ran {
        return Err(("installer", format!("npm ci: {why}")));
    }
    for pin in engine.pins {
        let found = engine.installed_version(root, pin);
        if found.as_deref() != Some(pin.version) {
            let why = format!(
                "{} is {} after npm ci, not {}",
                pin.key,
                found.as_deref().unwrap_or("not there"),
                pin.version
            );
            return Err(("version", why));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
