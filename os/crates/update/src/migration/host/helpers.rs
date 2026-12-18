//! The stock engines' public entry points. Run behind the writer fence.
//! Keep the original namespaces in place. Only the four public command
//! names are shared, so save their original inodes on the same filesystem.
//! This never opens an agent home, an installer or an install record.
use crate::{
    agent_ns::{self, wrapper},
    claude_install, codex_install, hermes_gateway,
    hermes_install::{self, Shown},
    manifest::{self, Manifest},
    migration::{scope, transaction::publish},
    openclaw_install, records, regular_file, tap_install,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

pub(in crate::migration) mod boot;
pub(super) mod harness;

const BAD: &str = "unverified agent entry point";
const LAUNCHER: &str = "skill-start";
/// An old entry point the updater can't read as a script of its own: a
/// link, another mode or owner, a second name, too big. It's the old OS's:
/// parked like any old script (renamed aside, or left at its old name), and
/// the build's own is written. Never a refusal.
const ODD: &str = "odd";
// Names and destinations are compiled in. No pathname in a saved receipt
// can direct a privileged write. Namespace files precede their callers.
const FILES: &[(&str, &str)] = &[
    ("harness-hook", agent_ns::HOOK_SHIM),
    ("hermes-run-env.sh", hermes_install::RUN_ENV),
    ("agent-ns", wrapper::NS),
    ("hermes-ns", hermes_install::NS),
    ("hermes-gateway-ns", hermes_gateway::NS),
    ("openclaw-ns", openclaw_install::NS),
    ("codex-ns", codex_install::NS),
    ("claude-ns", claude_install::NS),
    (LAUNCHER, openclaw_install::SKILL_START),
    ("hermes", hermes_install::WRAPPER),
    ("openclaw", openclaw_install::WRAPPER),
    ("codex", codex_install::WRAPPER),
    ("claude", claude_install::WRAPPER),
];

// Every text the generators produced, from os/tools/agent-script-history.py.
// The three digits select skills, tasks and one-path respectively. Equal
// bytes collapse to the first matching profile. Do not infer ownership
// from a marker.
fn profile(name: &str, old: &str) -> Option<&'static str> {
    include_str!("helpers/scripts.txt")
        .lines()
        .find_map(|line| {
            let (key, rest) = line.split_once(' ')?;
            let (hash, profile) = rest.split_once(' ')?;
            (key == name && old == hash).then_some(profile)
        })
}

// What the build shows an agent on a product lamp with its switches as
// shipped: what a lamp's first round would write, and writes again later
// for any switch the lamp has turned (`preinstall::wanted`).
fn shipped() -> Shown {
    crate::preinstall::wanted(true, crate::switches::UpdateSwitches::default(), &|_| None)
        .hermes
        .1
}

// An old script is the old OS's: one this updater does not know gets the
// build's own text, never a refusal. Says so once, when it is captured.
fn known(name: &str, old: &str) -> bool {
    let known = profile(name, old).is_some();
    if !known {
        scope::skip(
            &format!("agent script {name}"),
            "not a text this updater knows; the build's own is written",
        );
    }
    known
}

// `openclaw` is the digest of the lamp's own OpenClaw wrapper. An OpenClaw
// namespace from the 12-16 Nov builds reads the same with one path on and
// off, so its one-path digit is `w`: the wrapper's, whose text tells them
// apart. Without a recognized wrapper it takes the build's one path.
fn script(name: &str, old: &str, openclaw: Option<&str>) -> Result<String, String> {
    let (generic, shown) = match profile(name, old) {
        Some(listed) => {
            let flags = listed.strip_prefix("generic").unwrap_or(listed);
            let one_path = if name == "openclaw-ns" && flags.ends_with('w') {
                openclaw
                    .and_then(|digest| profile("openclaw", digest))
                    .map_or(shipped().one_path, |wrapper| wrapper.ends_with('1'))
            } else {
                flags.ends_with('1')
            };
            let shown = Shown {
                skills: flags.starts_with('1'),
                tasks: flags.as_bytes().get(1) == Some(&b'1'),
                one_path,
            };
            (listed.starts_with("generic"), shown)
        }
        None => (shipped().one_path, shipped()),
    };
    Ok(match name {
        "harness-hook" => agent_ns::HOOK_SHIM_TEXT.into(),
        "hermes-run-env.sh" => hermes_install::RUN_ENV_TEXT.into(),
        "agent-ns" => wrapper::ns_text(shown),
        "hermes-ns" => hermes_install::ns_text(shown.skills, shown.tasks),
        "hermes-gateway-ns" => hermes_gateway::ns_text(shown),
        "openclaw-ns" => openclaw_install::ns_text(shown),
        "hermes" => hermes_install::wrapper_for(shown),
        "openclaw" => openclaw_install::wrapper_text_for(shown),
        "codex" | "claude" if generic => wrapper::text_for(name, shown)?,
        "codex" | "claude" => tap_install::named(name).ok_or(BAD)?.wrapper_text.into(),
        other => tap_install::ns_text(
            tap_install::named(other.strip_suffix("-ns").ok_or(BAD)?).ok_or(BAD)?,
            shown,
        ),
    })
}

pub(super) fn path(root: &Path, absolute: &str, create: bool) -> Result<PathBuf, String> {
    let owner = fs::symlink_metadata(root).map_err(|_| BAD)?;
    if !root.is_absolute() || !owner.is_dir() {
        return Err(BAD.into());
    }
    let relative = absolute.strip_prefix('/').ok_or(BAD)?;
    if relative
        .split('/')
        .any(|part| matches!(part, "" | "." | ".."))
    {
        return Err(BAD.into());
    }
    let mut dir = root.to_owned();
    for part in Path::new(relative).parent().ok_or(BAD)?.components() {
        dir.push(part);
        if create && fs::symlink_metadata(&dir).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        {
            fs::create_dir(&dir)
                .and_then(|()| fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)))
                .and_then(|()| records::sync_parent(&dir))
                .map_err(|_| BAD)?;
        }
        match fs::symlink_metadata(&dir) {
            Ok(m)
                if m.is_dir()
                    && m.uid() == owner.uid()
                    && (m.mode() & 0o022 == 0
                        || super::super::stock_parent::allowed(
                            root,
                            dir.strip_prefix(root).map_err(|_| BAD)?,
                            &m,
                        )) => {}
            Err(e) if !create && e.kind() == io::ErrorKind::NotFound => break,
            _ => return Err(BAD.into()),
        }
    }
    Ok(root.join(relative))
}

pub(super) fn read(
    root: &Path,
    file: &Path,
    mode: u32,
    max: u64,
) -> Result<Option<Vec<u8>>, String> {
    let relative = file.strip_prefix(root).map_err(|_| BAD)?;
    if relative
        .components()
        .any(|piece| !matches!(piece, std::path::Component::Normal(_)))
    {
        return Err(BAD.into());
    }
    match fs::symlink_metadata(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Ok(m)
            if m.is_file()
                && m.nlink() == 1
                && m.mode() & 0o7777 == mode
                && m.uid() == fs::symlink_metadata(root).map_err(|_| BAD)?.uid() =>
        {
            regular_file::read(file, max)
                .map(Some)
                .map_err(|_| BAD.into())
        }
        _ => Err(BAD.into()),
    }
}

// Mirror records::write_whole's temporary name exactly. Capture reserves
// both names before the journal allows any writes. Normal retries may
// encounter a short write, a complete file awaiting rename, or an empty
// file created under the service umask just before set_permissions.
pub(super) fn scratch(stage: &Path) -> PathBuf {
    stage.with_file_name(format!(
        ".{}.lamp-update",
        stage.file_name().unwrap_or_default().to_string_lossy()
    ))
}

fn withdraw(file: &Path) -> Result<(), String> {
    fs::remove_file(file)
        .and_then(|()| records::sync_parent(file))
        .map_err(|_| BAD.into())
}

pub(super) fn clear_partial(
    root: &Path,
    stage: &Path,
    expected: &[u8],
    mode: u32,
) -> Result<(), String> {
    let file = scratch(stage);
    let meta = match fs::symlink_metadata(&file) {
        Ok(m) => m,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        _ => return Err(BAD.into()),
    };
    let actual_mode = meta.mode() & 0o7777;
    if actual_mode != mode && (meta.len() != 0 || actual_mode & !mode != 0) {
        return Err(BAD.into());
    }
    let partial = read(root, &file, actual_mode, expected.len() as u64)?.ok_or(BAD)?;
    if !expected.starts_with(&partial) {
        return Err(BAD.into());
    }
    withdraw(&file)
}

struct Slot<'a> {
    root: &'a Path,
    name: &'static str,
    live: PathBuf,
    prior: PathBuf,
    shared: bool,
}
impl<'a> Slot<'a> {
    fn new(
        root: &'a Path,
        name: &'static str,
        dest: &'static str,
        create: bool,
    ) -> Result<Self, String> {
        let live = path(root, dest, create)?;
        let shared = dest.starts_with("/usr/local/bin/");
        let prior = if shared {
            live.with_file_name(format!(".{name}.pai-original"))
        } else {
            path(root, &dest.replacen("/lib/pai/", "/lib/lampos/", 1), false)?
        };
        Ok(Self {
            root,
            name,
            live,
            prior,
            shared,
        })
    }
    fn mode(&self) -> u32 {
        if self.name == "hermes-run-env.sh" {
            0o644
        } else {
            0o755
        }
    }
    fn hash(&self, file: &Path) -> Result<Option<String>, String> {
        let limit = if self.name == LAUNCHER {
            manifest::MOST_FILE_BYTES
        } else {
            128 * 1024
        };
        Ok(read(self.root, file, self.mode(), limit)?.map(|data| manifest::sha256_hex(&data)))
    }
    // `hash`, with an old file of another shape as [`ODD`]. Only renamed,
    // never read or followed.
    fn seen(&self, file: &Path) -> Result<Option<String>, String> {
        match self.hash(file) {
            Err(_) if fs::symlink_metadata(file).is_ok() => Ok(Some(ODD.into())),
            result => result,
        }
    }
    fn stage(&self) -> PathBuf {
        self.live
            .with_file_name(format!(".{}.pai-stage", self.name))
    }
    fn original(&self, openclaw: Option<&str>) -> Result<Option<String>, String> {
        let (source, empty) = if self.shared {
            (&self.live, &self.prior)
        } else {
            (&self.prior, &self.live)
        };
        if self.hash(empty)?.is_some()
            || self.hash(&self.stage())?.is_some()
            || !fs::symlink_metadata(scratch(&self.stage()))
                .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        {
            return Err(format!("occupied agent destination {}", self.name));
        }
        let old = self.seen(source)?;
        if old.as_deref() == Some(ODD) {
            scope::skip(
                &format!("agent script {}", self.name),
                "not a plain file of its own; parked, the build's own is written",
            );
        } else if let Some(pin) = &old
            && self.name != LAUNCHER
            && known(self.name, pin)
        {
            script(self.name, pin, openclaw)?;
        }
        Ok(old)
    }
    fn candidate(
        &self,
        build: &Manifest,
        old: &str,
        openclaw: Option<&str>,
    ) -> Result<(String, Option<Vec<u8>>), String> {
        if self.name == LAUNCHER {
            let file = build
                .files
                .iter()
                .find(|f| f.name == "pai-tasks")
                .ok_or(BAD)?;
            if file.sha256.len() != 64
                || !manifest::is_lower_hex(&file.sha256)
                || !(1..=manifest::MOST_FILE_BYTES).contains(&file.size)
            {
                return Err(BAD.into());
            }
            return Ok((file.sha256.clone(), None));
        }
        let bytes = script(self.name, old, openclaw)?.into_bytes();
        Ok((manifest::sha256_hex(&bytes), Some(bytes)))
    }
    fn switch(
        &self,
        build: &Manifest,
        old: &str,
        openclaw: Option<&str>,
        forward: bool,
    ) -> Result<(), String> {
        let (pin, bytes) = self.candidate(build, old, openclaw)?;
        let prior = self.seen(&self.prior)?;
        let live = self.seen(&self.live)?;
        let initial = self.shared && prior.is_none() && live.as_deref() == Some(old);
        if !initial && (prior.as_deref() != Some(old) || live.as_ref().is_some_and(|v| v != &pin)) {
            return Err(format!("agent entry point changed: {}", self.name));
        }
        let stage = self.stage();
        let staged = self.hash(&stage)?;
        let torn = !fs::symlink_metadata(scratch(&stage))
            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound);
        let published = !initial && live.is_some();
        // No transition writes another candidate alongside a staged or
        // published one. Reject impossible combinations before touching either.
        if staged.as_ref().is_some_and(|v| v != &pin)
            || (torn && staged.is_some())
            || (published && (torn || staged.is_some()))
        {
            return Err(BAD.into());
        }
        if torn || (forward && !published && staged.is_none()) {
            let bytes = match bytes {
                Some(text) => text,
                None => {
                    // Use the signed hash directory directly, never the current link.
                    let file = path(self.root, &format!("/opt/pai/tasks/{pin}/pai-tasks"), false)?;
                    read(self.root, &file, 0o755, manifest::MOST_FILE_BYTES)?.ok_or(BAD)?
                }
            };
            if manifest::sha256_hex(&bytes) != pin {
                return Err(BAD.into());
            }
            clear_partial(self.root, &stage, &bytes, self.mode())?;
            if forward {
                records::write_whole(&stage, &bytes, self.mode()).map_err(|_| BAD)?;
            }
        }
        if forward {
            if published {
                return Ok(());
            }
            if initial {
                publish(&self.live, &self.prior)?;
            }
            publish(&stage, &self.live)?;
            if self.hash(&self.live)? != Some(pin) {
                return Err(BAD.into());
            }
        } else {
            if staged.is_some() {
                withdraw(&stage)?;
            }
            if published {
                withdraw(&self.live)?;
            }
            if self.shared && !initial {
                publish(&self.prior, &self.live)?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Helpers {
    installed: BTreeMap<String, String>,
    #[serde(default)]
    pub(super) harness: bool,
    // Receipts from before Harness at boot was carried keep their bytes.
    #[serde(default, skip_serializing_if = "boot::Boot::is_none")]
    boot: boot::Boot,
}
impl Helpers {
    pub fn capture(root: &Path) -> Result<Self, String> {
        let mut errors = Vec::new();
        let result = Self::inspect(root, &mut errors);
        match errors.into_iter().next() {
            Some(why) => Err(why),
            None => result,
        }
    }

    pub(super) fn inspect(root: &Path, errors: &mut Vec<String>) -> Result<Self, String> {
        let mut installed = BTreeMap::new();
        // Read first, so the OpenClaw namespace can be checked against it.
        // A failure here is reported by the loop below.
        let openclaw = Slot::new(root, "openclaw", openclaw_install::WRAPPER, false)
            .and_then(|slot| slot.hash(&slot.live))
            .ok()
            .flatten();
        for &(name, dest) in FILES {
            match Slot::new(root, name, dest, false)
                .and_then(|slot| slot.original(openclaw.as_deref()))
            {
                Ok(Some(old)) => {
                    installed.insert(name.to_owned(), old);
                }
                Ok(None) => (),
                Err(why) => errors.push(format!("{name} entry point: {why}")),
            }
        }
        // A wrapper alone is not an installation. The generic command and
        // one-path Hermes share agent-ns. The others each have their own.
        for name in ["hermes", "openclaw", "codex", "claude"] {
            if let Some(digest) = installed.get(name) {
                let command = script(name, digest, openclaw.as_deref())?;
                let namespace = if command.contains(wrapper::NS) {
                    "agent-ns".to_owned()
                } else {
                    format!("{name}-ns")
                };
                // Broken on the old OS already. The new OS's first round
                // installs what the agent's switches ask for.
                if !installed.contains_key(&namespace) {
                    scope::skip(
                        &format!("agent {name}"),
                        &format!("its old wrapper has no {namespace}"),
                    );
                }
            }
        }
        let boot = boot::Boot::capture(root).unwrap_or_else(|why| {
            errors.push(why);
            boot::Boot::default()
        });
        Ok(Self {
            installed,
            harness: harness::capture(root)?,
            boot,
        })
    }
    pub(super) fn destinations(&self) -> impl Iterator<Item = String> + '_ {
        FILES
            .iter()
            .filter(|(name, _)| self.installed.contains_key(*name))
            .map(|(_, dest)| dest.to_string())
    }
    pub(super) fn installs_hook(&self) -> bool {
        self.installed.contains_key("harness-hook")
    }
    pub(super) fn gateway_ready(&self, name: &str) -> bool {
        let has = |key: &str| self.installed.contains_key(key);
        self.installs_hook()
            && match name {
                "lamp-hermes-gateway.service" => {
                    has("hermes") && has("hermes-gateway-ns") && has("hermes-run-env.sh")
                }
                "lamp-openclaw-gateway.service" => has("openclaw") && has("openclaw-ns"),
                _ => false,
            }
    }
    fn openclaw(&self) -> Option<&str> {
        self.installed.get("openclaw").map(String::as_str)
    }
    pub fn install(&self, root: &Path, build: &Manifest) -> Result<(), String> {
        for &(name, dest) in FILES {
            if let Some(old) = self.installed.get(name) {
                Slot::new(root, name, dest, true)?.switch(build, old, self.openclaw(), true)?;
            }
        }
        harness::switch(root, self.harness, true)?;
        self.boot.switch(root, true)
    }
    pub fn restore(&self, root: &Path, build: &Manifest) -> Result<(), String> {
        self.boot.switch(root, false)?;
        harness::switch(root, self.harness, false)?;
        for &(name, dest) in FILES.iter().rev() {
            if let Some(old) = self.installed.get(name) {
                Slot::new(root, name, dest, false)?.switch(build, old, self.openclaw(), false)?;
            }
        }
        super::unchecked("agent helpers", self.verify_restored(root));
        Ok(())
    }
    pub fn verify_restored(&self, root: &Path) -> Result<(), String> {
        // Harness at boot is the owner's to turn off or on after the switch:
        // capture already refuses any part left in its new form.
        let mut now = Self::capture(root)?;
        now.boot = self.boot;
        if now != *self {
            return Err(BAD.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
