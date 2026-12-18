//! Reversible systemd graph switch. A private directory on the unit volume
//! holds both the untouched originals and the as-yet unpublished entries.
//! An entry is always on exactly one side of a no-replace rename. Recover
//! from those identities, never by guessing whether a command ran.
mod dropins;
use super::{
    fence::Fence,
    host::{late, sdk},
    inventory,
    transaction::{self, publish},
};
use crate::{install, manifest, records, regular_file, unit::activation, world::Systemd};
pub(crate) use dropins::image_dropin;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    os::unix::fs::{MetadataExt, symlink},
    path::{Path, PathBuf},
};

const BAD: &str = "unit migration state disagrees with the reviewed graph";
const INDEX: &str = "entries.json";
const GRANT: &str = "lamp-update.service.d/90-pai-product.conf";
/// Add to the installed sandbox. Missing product storage must never prevent
/// the updater itself starting for recovery.
pub const PRODUCT_GRANT: &str =
    "[Service]\nReadWritePaths=-/opt/pai -/var/lib/pai/skills -/var/lib/pai-skills-state\n";

fn grant_roots(root: &Path) -> Result<(), String> {
    for path in ["opt/pai", "var/lib/pai/skills", "var/lib/pai-skills-state"] {
        let mut dir = root.to_owned();
        for component in path.split('/') {
            dir.push(component);
            plain(&dir).map_err(|_| format!("grant_roots: invalid /{path}"))?;
        }
    }
    Ok(())
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Entry {
    path: String,
    original: bool,
    identity: (u64, u64),
    digest: String,
}

type Identity = ((u64, u64), String);
fn identify(path: &Path) -> Result<Option<Identity>, String> {
    let m = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        _ => return Err(BAD.into()),
    };
    let bytes = if m.is_file() {
        regular_file::read(path, manifest::MOST_UNIT_BYTES).map_err(|_| BAD)?
    } else if m.is_symlink() {
        fs::read_link(path)
            .map_err(|_| BAD)?
            .as_os_str()
            .as_encoded_bytes()
            .to_vec()
    } else {
        return Err(BAD.into());
    };
    Ok(Some(((m.dev(), m.ino()), manifest::sha256_hex(&bytes))))
}

fn plain(dir: &Path) -> Result<(), String> {
    if !fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
        return Err(BAD.into());
    }
    Ok(())
}

fn create(dir: &Path, mode: u32) -> Result<(), String> {
    records::create_folder(dir, mode)
        .and_then(|()| records::sync_parent(dir))
        .map_err(|_| BAD.into())
}

enum Action<'a> {
    Save,
    File(&'a str),
    Link(String),
}

/// Supply exactly the reviewed triples and previously enabled links from
/// the outer journal again on recovery. The index never supplies a path.
pub struct Graph<'a> {
    fence: Fence,
    pub(super) original_links: Option<Vec<String>>,
    pub(super) sdk: Option<sdk::Plan>,
    late: Option<late::Late>,
    work: PathBuf,
    actions: Vec<(String, Action<'a>)>,
}

impl<'a> Graph<'a> {
    // Publish the new conditions before Region runs. Its idempotent write
    // then leaves the indexed inodes in place for interrupted return.
    pub(super) fn track_sysstat(&mut self, present: [bool; 2]) {
        let mut steps = Vec::new();
        for (path, existed) in install::SYSSTAT_DROPINS.into_iter().zip(present) {
            let name = path.strip_prefix(install::UNITS).expect("sysstat drop-in");
            if existed {
                steps.push((name.to_owned(), Action::Save));
            }
            steps.push((name.to_owned(), Action::File(install::SYSSTAT_DROPIN)));
        }
        let grant = self.actions.len() - 1;
        self.actions.splice(grant..grant, steps);
    }

    pub(super) fn track_late(&mut self, plan: late::Late) {
        self.late = Some(plan);
        self.fence.include_generated();
        // Match the service writers so an already indexed wants link is
        // not replaced with a new inode on the first maintenance pass.
        for (path, action) in &mut self.actions {
            if let Action::Link(target) = action
                && let Some(name) = path.strip_prefix("multi-user.target.wants/")
                && late::UNITS.contains(&name)
            {
                *target = format!("/etc/systemd/system/{name}");
            }
        }
    }

    /// Whether the switch's fence for this graph stops `unit`.
    pub(super) fn stops(&self, unit: &str) -> bool {
        self.fence.stops(unit)
    }

    pub(super) fn pending_units(&self) -> Result<Option<late::Pending>, String> {
        self.late
            .map(|plan| {
                plan.inspect(&self.fence.root, |name| {
                    self.actions.iter().any(|(path, _)| path == name)
                })
            })
            .transpose()
    }

    // Fence conditions and published activation links can both need parents.
    // Reconstruct this set from the reviewed graph on every recovery.
    pub(super) fn unit_dirs(&self) -> std::collections::BTreeSet<String> {
        self.fence
            .dropin_dirs()
            .chain(self.actions.iter().filter_map(|(name, _)| {
                let (dir, _) = name.split_once('/')?;
                Some(format!("/etc/systemd/system/{dir}"))
            }))
            .collect()
    }

    pub fn new(
        root: &Path,
        sequence: u64,
        units: &[(&str, &str, &'a str)],
        enabled: &[&str],
    ) -> Result<Self, String> {
        let links = activation::plan(units, enabled)?;
        let fence = Fence::new(root, sequence, &links.aliases)?;
        let work = root
            .join("etc/systemd/system")
            .join(format!(".lampos-units-{sequence}"));
        let mut actions = Vec::new();
        for path in links.retire {
            actions.push((path, Action::Save));
        }
        for name in links.aliases.keys() {
            actions.push((name.clone(), Action::Save));
        }
        for &(_, name, text) in units {
            actions.push((name.to_string(), Action::File(text)));
        }
        for (name, target) in links.aliases {
            actions.push((name, Action::Link(target)));
        }
        for (path, target) in links.enable {
            actions.push((path, Action::Link(target)));
        }
        // Systemd EnvironmentFile values take precedence over Environment.
        // Preserve the old spelling byte-for-byte and set both defaults off.
        // An explicit later PAI_SKILLS_STORE in store.env still takes effect.
        if inventory::check_store(root, true)? {
            for path in inventory::STORE_DEFAULTS {
                actions.push((path.into(), Action::File(inventory::STORE_OFF)));
            }
        }
        // Publish last and withdraw first. Never replace the base service
        // or another drop-in (including the installed feed selection).
        actions.push((GRANT.into(), Action::File(PRODUCT_GRANT)));
        Ok(Self {
            fence,
            work,
            original_links: None,
            sdk: None,
            late: None,
            actions,
        })
    }

    /// A verified older baseline predates this whole unit. There is no
    /// original to retire. Publish the alias and WantedBy link only into
    /// vacant slots, and withdraw both on restore. Never infer this from a
    /// missing file alone: replay needs the same baseline decision.
    pub fn adding_unit(mut self, old: &str) -> Result<Self, String> {
        let new = self
            .actions
            .iter()
            .find_map(|(name, action)| match action {
                Action::Link(target) if name == old => Some(target.clone()),
                _ => None,
            })
            .ok_or(BAD)?;
        let text = self
            .actions
            .iter()
            .find_map(|(name, action)| match action {
                Action::File(text) if name == &new => Some(*text),
                _ => None,
            })
            .ok_or(BAD)?;
        if self.actions.iter().any(|(path, action)| {
            matches!(action, Action::Save) && path.ends_with(&format!("/{old}"))
        }) {
            return Err(BAD.into());
        }
        let index = self
            .actions
            .iter()
            .position(|(name, a)| name == old && matches!(a, Action::Save))
            .ok_or(BAD)?;
        self.actions.remove(index);
        if crate::install::enabled().contains(&new) {
            // Graph::new validated each WantedBy component. Never activate
            // a template or a dependency-only service.
            let mut targets = text
                .lines()
                .filter_map(|s| s.trim().strip_prefix("WantedBy="))
                .flat_map(str::split_whitespace)
                .peekable();
            targets.peek().ok_or(BAD)?;
            for target in targets {
                let wanted = format!("{target}.wants/{new}");
                if self.actions.iter().any(|(name, _)| name == &wanted) {
                    return Err(BAD.into());
                }
                self.actions.insert(
                    self.actions.len() - 1,
                    (wanted, Action::Link(format!("../{new}"))),
                );
            }
        }
        Ok(self)
    }

    /// A compatibility alias also inherits its old systemd drop-ins.
    /// Journal only product hooks. The updater and its fallback stay put.
    /// Call after adding units absent from the pinned original inventory.
    pub fn with_exit_notes(mut self) -> Self {
        let mut hooks = Vec::new();
        for (old, action) in &self.actions {
            let Action::Link(new) = action else { continue };
            if old.contains('/')
                || !new.starts_with("pai-")
                || !crate::install::EXIT_NOTE_UNITS.contains(&new.as_str())
            {
                continue;
            }
            // Levels 8 and 10 installed the setup key hook even though
            // they left its socket and template out of PRODUCT.
            if old == "lamp-setup-keys@.service"
                || self
                    .actions
                    .iter()
                    .any(|(name, a)| name == old && matches!(a, Action::Save))
            {
                hooks.push((format!("{old}.d/exit-note.conf"), Action::Save));
            }
            hooks.push((
                format!("{new}.d/exit-note.conf"),
                Action::File(crate::install::EXIT_NOTE),
            ));
        }
        let grant = self.actions.len() - 1;
        self.actions.splice(grant..grant, hooks);
        self
    }

    /// All old unit texts must match the prior build or known local units
    /// approved by the caller. Reject unrelated files and overrides.
    fn stage(&self, approved: &BTreeMap<String, String>) -> Result<(), String> {
        if let Some(links) = &self.original_links {
            super::host::recheck(&self.fence.root, approved, links)?;
        }
        let dir = self.fence.armed()?;
        let pending = self.work.with_extension("pending");
        create(&pending, 0o700)?;
        grant_roots(&self.fence.root)?;
        let mut entries = Vec::new();
        for (i, (name, action)) in self.actions.iter().enumerate() {
            let invalid = || format!("stage /etc/systemd/system/{name}: {BAD}");
            let live = dir.join(name);
            let parent = live.parent().ok_or_else(invalid)?;
            if matches!(action, Action::Link(_) | Action::File(_))
                && !parent.try_exists().map_err(|_| invalid())?
            {
                create(parent, 0o755).map_err(|_| invalid())?;
            }
            plain(parent).map_err(|_| invalid())?;
            let slot = pending.join(i.to_string());
            let original = matches!(action, Action::Save);
            match action {
                Action::Save
                    if install::SYSSTAT_DROPINS
                        .iter()
                        .any(|path| path.strip_prefix(install::UNITS) == Some(name.as_str())) =>
                {
                    if regular_file::read(&live, manifest::MOST_UNIT_BYTES)
                        .map_err(|_| invalid())?
                        != super::host::legacy_sysstat().as_bytes()
                    {
                        return Err(invalid());
                    }
                }
                Action::Save if name == dropins::OLD => {
                    if !dropins::stock(&live) {
                        return Err(invalid());
                    }
                }
                Action::Save if name.ends_with(".d/exit-note.conf") => {
                    // Same reserved file on all five original release tags.
                    let content = regular_file::read(&live, manifest::MOST_UNIT_BYTES)
                        .map_err(|_| invalid())?;
                    if manifest::sha256_hex(&content)
                        != "bd4bd677a345a5d742666c8214d1b3d0e70e7c146ba0b671abf963e2a101f46c"
                    {
                        return Err(invalid());
                    }
                }
                Action::Save if name.contains('/') => {
                    let target = fs::read_link(&live).map_err(|_| invalid())?;
                    let file = live.file_name().ok_or_else(invalid)?;
                    if target != Path::new("..").join(file)
                        && target != Path::new("/etc/systemd/system").join(file)
                    {
                        return Err(invalid());
                    }
                }
                Action::Save => {
                    let content = regular_file::read(&live, manifest::MOST_UNIT_BYTES)
                        .map_err(|_| invalid())?;
                    if approved.get(name).map(String::as_bytes) != Some(content.as_slice()) {
                        return Err(invalid());
                    }
                }
                Action::File(text) => {
                    let saved = matches!(self.actions[..i].last(), Some((previous, Action::Save)) if previous == name);
                    if !saved && identify(&live).map_err(|_| invalid())?.is_some() {
                        return Err(invalid());
                    }
                    records::write_whole(&slot, text.as_bytes(), 0o644).map_err(|_| invalid())?;
                }
                Action::Link(target) => {
                    let retired = self
                        .actions
                        .iter()
                        .any(|(path, step)| path == name && matches!(step, Action::Save));
                    if !retired && identify(&live).map_err(|_| invalid())?.is_some() {
                        return Err(invalid());
                    }
                    symlink(target, &slot).map_err(|_| invalid())?;
                }
            }
            let (identity, digest) =
                identify(if original { &live } else { &slot })?.ok_or_else(invalid)?;
            entries.push(Entry {
                path: name.clone(),
                original,
                identity,
                digest,
            });
        }
        records::sync_folder(&pending).map_err(|_| BAD)?;
        let bytes = serde_json::to_vec(&entries).map_err(|_| BAD)?;
        if bytes.len() > 1024 * 1024 {
            return Err(BAD.into());
        }
        records::write_whole(&pending.join(INDEX), &bytes, 0o600).map_err(|_| BAD)?;
        publish(&pending, &self.work)?;
        // No live rename is allowed until its index is pinned independently.
        self.fence.pin_graph(manifest::sha256_hex(&bytes))
    }

    pub(super) fn installed_files(&self) -> impl Iterator<Item = String> + '_ {
        self.actions
            .iter()
            .filter(|(_, action)| matches!(action, Action::File(_)))
            .map(|(name, _)| format!("{}{name}", install::UNITS))
    }

    // Before parking, known settings still own their old drop-ins. The
    // stage writer may only replace a slot this graph explicitly retires.
    pub(super) fn conflicts(&self) -> Vec<String> {
        let mut errors = Vec::new();
        for (name, action) in &self.actions {
            if matches!(action, Action::Save)
                || self
                    .actions
                    .iter()
                    .any(|(path, step)| path == name && matches!(step, Action::Save))
            {
                continue;
            }
            let path = self.fence.root.join("etc/systemd/system").join(name);
            if !fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                errors.push(format!(
                    "occupied migration destination /etc/systemd/system/{name}"
                ));
            }
        }
        errors
    }

    fn archive_reversed(&self) -> Result<(), String> {
        for path in [&self.work, &self.work.with_extension("pending")] {
            match fs::symlink_metadata(path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Ok(m) if m.is_dir() && self.fence.released()? => {
                    self.fence.reversed()?;
                    let archive = self.work.with_extension(format!("reversed-{}", m.ino()));
                    publish(path, &archive)?;
                }
                _ => return Err(BAD.into()),
            }
        }
        Ok(())
    }

    fn replay(&self, forward: bool, cut: impl FnMut() -> Result<(), String>) -> Result<(), String> {
        self.walk(forward, false, cut)
    }

    fn walk(
        &self,
        forward: bool,
        verify_only: bool,
        cut: impl FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        self.walk_pinned(
            forward,
            verify_only,
            self.fence.check_direction(forward)?,
            cut,
        )
    }

    fn walk_pinned(
        &self,
        forward: bool,
        verify_only: bool,
        pin: Option<String>,
        mut cut: impl FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        let dir = self.fence.armed()?;
        plain(&self.work)?;
        let bytes = regular_file::read(&self.work.join(INDEX), 1024 * 1024).map_err(|_| BAD)?;
        if pin.as_deref() != Some(&manifest::sha256_hex(&bytes)) {
            return Err(BAD.into());
        }
        let entries: Vec<Entry> = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
        if entries.len() != self.actions.len() {
            return Err(BAD.into());
        }
        if forward {
            grant_roots(&self.fence.root)?;
        }
        for offset in 0..entries.len() {
            let i = if forward {
                offset
            } else {
                entries.len() - 1 - offset
            };
            let entry = &entries[i];
            let (name, action) = &self.actions[i];
            if entry.path != *name || entry.original != matches!(action, Action::Save) {
                return Err(BAD.into());
            }
            match action {
                Action::File(text) if manifest::sha256_hex(text.as_bytes()) != entry.digest => {
                    return Err(BAD.into());
                }
                Action::Link(target) if manifest::sha256_hex(target.as_bytes()) != entry.digest => {
                    return Err(BAD.into());
                }
                _ => {}
            }
            let live = dir.join(name);
            plain(live.parent().ok_or(BAD)?)?;
            let slot = self.work.join(i.to_string());
            let (from, to) = if forward == entry.original {
                (&live, &slot)
            } else {
                (&slot, &live)
            };
            let expected = Some((entry.identity, entry.digest.clone()));
            // Old file and alias share a live pathname. The slot proves a
            // step is already undone even if the old file has returned.
            if identify(to)? == expected {
                continue;
            }
            if verify_only || identify(from)? != expected || identify(to)?.is_some() {
                return Err(format!("replay /etc/systemd/system/{name}: {BAD}"));
            }
            publish(from, to).map_err(|e| format!("publish /etc/systemd/system/{name}: {e}"))?;
            cut()?;
        }
        Ok(())
    }

    fn stage_sdk(&self) -> Result<(), String> {
        if self
            .actions
            .iter()
            .any(|(name, _)| name == "pai-tasks.service")
        {
            if let Some(sdk::Plan::Keep) = self.sdk {
                return sdk::Plan::Keep.verify(&self.fence.root);
            }
            sdk::Plan::stage(&self.fence.root)?;
        }
        Ok(())
    }

    fn needs_accounts(&self) -> bool {
        self.actions.iter().any(|(_, action)| {
            let Action::File(text) = action else {
                return false;
            };
            text.lines()
                .filter_map(|line| line.split_once('='))
                .any(|(key, value)| {
                    matches!(key.trim(), "User" | "Group" | "SupplementaryGroups")
                        && value
                            .split_whitespace()
                            .any(|v| matches!(v, "pai" | "pai-memory"))
                })
        })
    }

    /// The caller journals this graph before preparing it. On error keep the
    /// barrier up until the old graph and private data have both returned.
    pub fn prepare(
        &self,
        approved: &BTreeMap<String, String>,
        reserve: u64,
        manager: &mut dyn Systemd,
    ) -> Result<(), String> {
        self.preflight(approved)?;
        self.prepare_with(approved, reserve, manager, || Ok(()))
    }

    pub(super) fn preflight(&self, approved: &BTreeMap<String, String>) -> Result<(), String> {
        if let Some(links) = &self.original_links {
            super::host::recheck(&self.fence.root, approved, links)?;
        }
        self.recheck_dropins()?;
        if let Some(sdk) = self.sdk {
            sdk.verify(&self.fence.root)?;
        }
        self.archive_reversed()?;
        Ok(())
    }

    pub(super) fn prepare_with(
        &self,
        approved: &BTreeMap<String, String>,
        reserve: u64,
        manager: &mut dyn Systemd,
        before_publish: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        self.fence.prepare(reserve, manager)?;
        if let Some(plan) = self.late {
            plan.verify(&self.fence.root)?;
        }
        self.stage(approved)?;
        before_publish()?;
        self.stage_sdk()?;
        if self.needs_accounts() {
            self.fence.switch_accounts()?;
        }
        self.replay(true, || Ok(()))?;
        manager.reload()
    }

    /// Explicit offline restore drill under the update lock. A normal failed
    /// round must still refuse to reverse a commit. Verify before *any* graph
    /// withdrawal and repeat the checks when resuming a cut.
    /// The callback restores outer updater state and tmpfiles while both
    /// graphs are stopped. It must be safe to retry after a power cut.
    pub fn restore_verified(
        &self,
        manager: &mut dyn Systemd,
        before_release: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        self.restore_inner(manager, before_release, None)
    }

    pub(super) fn restore_inner(
        &self,
        manager: &mut dyn Systemd,
        before_release: impl FnOnce() -> Result<(), String>,
        before_copy_back: Option<&mut dyn FnMut() -> Result<(), String>>,
    ) -> Result<(), String> {
        self.restore_with_runtime(manager, before_release, before_copy_back, || Ok(()))
    }

    pub(super) fn restore_with_runtime(
        &self,
        manager: &mut dyn Systemd,
        before_release: impl FnOnce() -> Result<(), String>,
        before_copy_back: Option<&mut dyn FnMut() -> Result<(), String>>,
        runtime: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let root = &self.fence.root;
        let sequence = self.fence.sequence;
        let (initial, copying) = match transaction::restore_state(root, sequence)? {
            transaction::Restore::Done => return self.fence.finish_with(false, manager, runtime),
            transaction::Restore::Committed => (true, false),
            transaction::Restore::Copying => (true, true),
            transaction::Restore::Resuming => {
                self.fence.armed()?;
                (false, false)
            }
        };
        self.fence.rearm(manager)?;
        if initial {
            // A missing unit or an edited backup must not be repaired as a
            // side effect of testing whether the switch can be undone.
            self.walk(true, true, || Ok(()))?;
            if let Some(pending) = self.pending_units()? {
                pending.withdraw(root)?;
            }
        }
        if initial && let Some(prepare) = before_copy_back {
            if !copying {
                prepare()?;
            }
            transaction::reverse::run(root, sequence, self.needs_accounts(), |_| Ok(()))?;
        }
        transaction::authorize_restore(root, sequence, self.needs_accounts())?;
        self.replay(false, || Ok(()))?;
        manager.reload()?;
        manager.restart(crate::round::OWN_UNIT)?;
        transaction::withdraw(root, sequence, Some(before_release))?;
        self.fence.finish_with(false, manager, runtime)
    }

    // Exceptional recovery never authorizes withdrawal or retirement.
    // Restore only the pinned units and accounts. The caller must verify
    // the original graph and persist store isolation before opening it.
    pub(super) fn hold_legacy(
        &self,
        manager: &mut dyn Systemd,
        prepared: Option<&[String]>,
        withdraw_profile: impl FnOnce() -> Result<(), String>,
        isolate: impl FnOnce(&[String]) -> Result<(), String>,
    ) -> Result<(), String> {
        let root = &self.fence.root;
        let seq = self.fence.sequence;
        let pin = transaction::held_graph(root, seq)?;
        self.fence.rearm(manager)?;
        withdraw_profile()?;
        // Once previously verified writers have resumed, their new writes
        // must not be mistaken for a change to the isolated inventory.
        let stores = match prepared {
            Some(saved) => saved.to_vec(),
            None => transaction::held_stores(root, seq)?,
        };
        self.walk_pinned(false, false, Some(pin), || Ok(()))?;
        transaction::restore_held_accounts(root, seq, self.needs_accounts())?;
        isolate(&stores)?;
        manager.reload()?;
        manager.restart(crate::round::OWN_UNIT)?;
        self.fence.release(manager)
    }

    // Retirement of withdrawn copies may fail after the durable reversal.
    // Only that decision allows reopening the original graph for service.
    pub(super) fn release_reversed(
        &self,
        manager: &mut dyn Systemd,
        runtime: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        transaction::completed(&self.fence.root, self.fence.sequence, false)?;
        if !self.fence.released()? {
            runtime()?;
        }
        self.fence.release(manager)
    }

    /// Only for a job with a recorded, independently rechecked original
    /// inventory. Installing the barrier itself may have been interrupted.
    pub(super) fn cancel_partial_fence(&self, manager: &mut dyn Systemd) -> Result<(), String> {
        self.fence.cancel_before_copy(manager)
    }

    /// Run from the independent migration job holding the update lock.
    /// Reload alone leaves the running updater in its old mount namespace.
    pub fn finish(&self, forward: bool, manager: &mut dyn Systemd) -> Result<(), String> {
        self.finish_with(forward, manager, || Ok(()))
    }

    /// First-time generated files are not part of the copied inventory.
    /// Publish them only after durable verification, before writers run.
    /// On rollback the callback runs after restoring legacy accounts.
    pub fn finish_with(
        &self,
        forward: bool,
        manager: &mut dyn Systemd,
        after_commit: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        if self.fence.released()? {
            return self.fence.finish(forward, manager);
        }
        // A retired reversal also satisfies before_copy. Its interrupted
        // profile callback must finish under the fence before release.
        if !forward && self.fence.reversed().is_ok() {
            return self.fence.finish_with(false, manager, after_commit);
        }
        if !forward && self.fence.cancel_before_copy(manager).is_ok() {
            return Ok(());
        }
        if forward && self.needs_accounts() {
            self.fence.require_accounts()?;
        }
        if self.fence.check_direction(forward)?.is_some() {
            if forward {
                self.stage_sdk()?;
            } else if let Some(sdk) = self.sdk {
                // The graph phase can be interrupted before settings begin.
                sdk.restore(&self.fence.root)?;
            }
            self.replay(forward, || Ok(()))?;
            manager.reload()?;
            manager.restart(crate::round::OWN_UNIT)?;
        } else if forward {
            return Err(BAD.into());
        }
        self.fence.finish_with(forward, manager, after_commit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migration::fence::tests::Manager;

    const VOICE: &str = "lamp-voice.service";
    const LINK: &str = "lampos.target.wants/lamp-voice.service";
    const NEW_LINK: &str = "pai.target.wants/pai-voice.service";
    pub(super) fn fixture() -> (
        tempfile::TempDir,
        Graph<'static>,
        BTreeMap<String, String>,
        PathBuf,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let dir = root.join("etc/systemd/system");
        fs::create_dir_all(dir.join("lampos.target.wants")).unwrap();
        fs::create_dir_all(root.join("var/lib/lampos-update")).unwrap();
        fs::create_dir_all(root.join("var/lib/lampos-control")).unwrap();
        fs::create_dir_all(root.join("opt/pai")).unwrap();
        fs::create_dir_all(root.join("var/lib/pai")).unwrap();
        fs::create_dir_all(root.join("var/lib/lampOS/skills")).unwrap();
        fs::create_dir_all(root.join("var/lib/lampos-skills-state")).unwrap();
        let mut approved = BTreeMap::new();
        for name in ["lampos.target", VOICE, "lamp-control.service"] {
            fs::write(dir.join(name), name).unwrap();
            approved.insert(name.to_string(), name.to_string());
        }
        fs::write(dir.join("lamp-update.service"), "fixed").unwrap();
        symlink("../lamp-voice.service", dir.join(LINK)).unwrap();
        let graph = Graph::new(
            &root,
            17,
            &[
                ("lampos.target", "pai.target", "WantedBy=multi-user.target"),
                (VOICE, "pai-voice.service", "WantedBy=pai.target"),
                (
                    "lamp-control.service",
                    "pai-control.service",
                    "WantedBy=pai.target",
                ),
            ],
            &[LINK],
        )
        .unwrap();
        (tmp, graph, approved, dir)
    }

    #[test]
    fn legacy_store_off_requires_both_defaults_and_reverses_them_together() {
        let (_tmp, fixture_graph, approved, dir) = fixture();
        let root = &fixture_graph.fence.root;
        let source = root.join("etc/lampOS/skills/store.env");
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::create_dir_all(root.join("etc/pai/skills")).unwrap();
        let original = "# factory\nLAMP_SKILLS_STORE=off\n";
        fs::write(&source, original).unwrap();
        assert!(inventory::check_store(root, false).is_err());
        let graph = Graph::new(
            root,
            17,
            &[
                ("lampos.target", "pai.target", "WantedBy=multi-user.target"),
                (VOICE, "pai-voice.service", "WantedBy=pai.target"),
                (
                    "lamp-control.service",
                    "pai-control.service",
                    "WantedBy=pai.target",
                ),
            ],
            &[LINK],
        )
        .unwrap();
        let mut manager = Manager::default();
        graph.prepare(&approved, 0, &mut manager).unwrap();
        let copied = root.join("etc/pai/skills/store.env");
        assert_eq!(fs::read_to_string(&copied).unwrap(), original);
        inventory::require_store_defaults(root).unwrap();
        for name in inventory::STORE_DEFAULTS {
            let path = dir.join(name);
            fs::write(&path, "[Service]\nEnvironment=PAI_SKILLS_STORE=on\n").unwrap();
            assert!(transaction::commit(root, 17).is_err());
            fs::write(path, inventory::STORE_OFF).unwrap();
        }
        graph.finish(true, &mut manager).unwrap();
        graph.restore_verified(&mut manager, || Ok(())).unwrap();
        for name in inventory::STORE_DEFAULTS {
            assert!(!dir.join(name).exists());
        }
        assert_eq!(fs::read_to_string(source).unwrap(), original);
    }

    #[test]
    fn original_setup_key_hook_predates_the_template_it_serves() {
        let tmp = tempfile::tempdir().unwrap();
        let graph = crate::migration::catalog::graph(tmp.path(), 17, &[], &[])
            .unwrap()
            .adding_unit("lamp-setup-keys@.service")
            .unwrap()
            .adding_unit("lamp-setup-keys.socket")
            .unwrap()
            .adding_unit("lamp-phonon.service")
            .unwrap()
            .with_exit_notes();
        let saved = |name: &str| {
            graph
                .actions
                .iter()
                .any(|(path, action)| path == name && matches!(action, Action::Save))
        };
        assert!(saved("lamp-setup-keys@.service.d/exit-note.conf"));
        assert!(!saved("lamp-setup-keys@.service"));
        assert!(!saved("lamp-phonon.service.d/exit-note.conf"));
    }

    #[test]
    fn inherited_product_exit_notes_switch_and_restore_without_touching_recovery() {
        for edited in [true, false] {
            let (_tmp, graph, approved, dir) = fixture();
            let graph = graph.with_exit_notes();
            let mut manager = Manager::default();
            let original = crate::install::EXIT_NOTE
                .replace("pai-cloud", "lamp-cloud")
                .replace("/opt/pai/", "/opt/lampOS/")
                .replace("pai-exits", "lampos-exits");
            let old = dir.join("lamp-voice.service.d/exit-note.conf");
            let new = dir.join("pai-voice.service.d/exit-note.conf");
            let fixed = dir.join("lamp-update.service.d/exit-note.conf");
            for path in [
                &old,
                &dir.join("lamp-control.service.d/exit-note.conf"),
                &fixed,
            ] {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, &original).unwrap();
            }
            if edited {
                fs::write(&old, "edited").unwrap();
                assert!(graph.prepare(&approved, 0, &mut manager).is_err());
                assert_eq!(fs::read_to_string(old).unwrap(), "edited");
                assert!(!new.exists());
                continue;
            }
            graph.prepare(&approved, 0, &mut manager).unwrap();
            assert!(!old.exists());
            assert_eq!(fs::read_to_string(&new).unwrap(), crate::install::EXIT_NOTE);
            assert_eq!(fs::read_to_string(&fixed).unwrap(), original);
            graph.finish(false, &mut manager).unwrap();
            assert_eq!(fs::read_to_string(old).unwrap(), original);
            assert!(!new.exists());
            assert_eq!(fs::read_to_string(fixed).unwrap(), original);
        }
    }

    #[test]
    fn new_profile_is_published_after_the_exact_copy_but_before_writers() {
        let (_tmp, graph, approved, dir) = fixture();
        let root = &graph.fence.root;
        let mut manager = Manager::default();
        graph.prepare(&approved, 0, &mut manager).unwrap();
        assert!(
            graph
                .finish_with(true, &mut manager, || Err("profile fault".into()))
                .is_err()
        );
        assert!(dir.join(".lampos-rename-fence").is_file());
        graph
            .finish_with(true, &mut manager, || {
                transaction::completed(root, 17, true)?;
                assert!(dir.join(".lampos-rename-fence").is_file());
                fs::create_dir_all(root.join("etc/pai")).unwrap();
                fs::write(root.join("etc/pai/robot.toml"), "new").unwrap();
                Ok(())
            })
            .unwrap();
        assert!(!dir.join(".lampos-rename-fence").exists());
    }

    #[test]
    fn interrupted_abort_replays_profile_after_retirement_before_release() {
        let (_tmp, graph, approved, dir) = fixture();
        let mut manager = Manager::default();
        graph.prepare(&approved, 0, &mut manager).unwrap();
        let mark = dir.join(".lampos-rename-fence");
        for _ in 0..2 {
            assert_eq!(
                graph
                    .finish_with(false, &mut manager, || {
                        graph.fence.reversed()?;
                        assert!(mark.is_file());
                        Err("profile interrupted".into())
                    })
                    .unwrap_err(),
                "profile interrupted"
            );
            assert!(mark.is_file());
        }
        graph.finish(false, &mut manager).unwrap();
        assert!(!mark.exists());
    }

    #[test]
    fn absent_light_stays_absent_until_reversed_and_profile_retries_under_fence() {
        let (_tmp, graph, approved, dir) = fixture();
        let root = &graph.fence.root;
        let mut manager = Manager::default();
        let light = root.join("var/lib/lampOS/light");
        let rules = root.join("etc/tmpfiles.d/lampos.conf");
        let mark = dir.join(".lampos-rename-fence");
        let original = include_str!("../../tests/fixtures/21233/lampos.conf.fixture");
        fs::create_dir_all(rules.parent().unwrap()).unwrap();
        let boot = || {
            if fs::read_to_string(&rules).is_ok_and(|text| {
                text.lines()
                    .any(|line| line.starts_with("d /var/lib/lampOS/light "))
            }) {
                fs::create_dir_all(&light).unwrap();
            }
        };
        graph.prepare(&approved, 0, &mut manager).unwrap();
        graph.finish(true, &mut manager).unwrap();
        let save = || -> Result<(), String> {
            fs::write(root.join("var/lib/lampos-update/state.json"), "old").unwrap();
            Ok(())
        };
        // Lose power after the old-state write but before the Reversed save.
        let cut = graph.restore_with_runtime(
            &mut manager,
            || {
                save()?;
                Err("before Reversed".into())
            },
            Some(&mut || Ok(())),
            || panic!("early profile"),
        );
        assert_eq!(cut.unwrap_err(), "before Reversed");
        assert!(transaction::held_graph(root, 17).is_ok());
        assert!(!transaction::isolation_required(root, 17));
        boot();
        assert!(mark.exists() && !light.exists());
        // Replaying Withdrawing checks all planned absences again.
        let publish = || {
            transaction::completed(root, 17, false)?;
            assert!(mark.exists());
            fs::write(&rules, original).unwrap();
            Ok(())
        };
        let cut = graph.restore_with_runtime(&mut manager, save, None, || {
            publish()?;
            Err("after Reversed".into())
        });
        assert_eq!(cut.unwrap_err(), "after Reversed");
        assert!(transaction::held_graph(root, 17).is_err());
        boot();
        assert!(mark.exists() && light.is_dir());
        graph
            .restore_with_runtime(
                &mut manager,
                || panic!("state already saved"),
                None,
                publish,
            )
            .unwrap();
        assert!(!mark.exists() && light.is_dir());
    }

    #[test]
    fn rollback_runtime_failure_keeps_fence_and_retries_after_reversal() {
        let (_tmp, graph, approved, dir) = fixture();
        let mut manager = Manager::default();
        graph.prepare(&approved, 0, &mut manager).unwrap();
        graph.finish(true, &mut manager).unwrap();
        let mark = dir.join(".lampos-rename-fence");
        let check = || {
            transaction::completed(&graph.fence.root, 17, false)?;
            assert!(mark.is_file());
            Err("runtime interrupted".to_owned())
        };
        assert_eq!(
            graph
                .restore_with_runtime(&mut manager, || Ok(()), Some(&mut || Ok(())), check)
                .unwrap_err(),
            "runtime interrupted"
        );
        assert!(mark.is_file());
        let mut retried = false;
        graph
            .restore_with_runtime(
                &mut manager,
                || panic!(),
                None,
                || {
                    assert!(mark.is_file());
                    retried = true;
                    Ok(())
                },
            )
            .unwrap();
        assert!(retried && !mark.exists());
    }

    #[test]
    fn a_new_service_has_no_invented_original_and_never_overwrites_one() {
        for absent in [true, false] {
            let (_tmp, graph, mut approved, dir) = fixture();
            let old = "lamp-control.service";
            let graph = graph.adding_unit(old).unwrap();
            approved.remove(old);
            let mut manager = Manager::default();
            if !absent {
                assert!(graph.prepare(&approved, 0, &mut manager).is_err());
                assert_eq!(fs::read_to_string(dir.join(old)).unwrap(), old);
                continue;
            }
            fs::remove_file(dir.join(old)).unwrap();
            graph.prepare(&approved, 0, &mut manager).unwrap();
            let link = dir.join("pai.target.wants/pai-control.service");
            assert_eq!(
                fs::read_link(&link).unwrap(),
                Path::new("../pai-control.service")
            );
            assert_eq!(
                fs::read_link(dir.join(old)).unwrap(),
                Path::new("pai-control.service")
            );
            graph.finish(false, &mut manager).unwrap();
            assert!(dir.join(old).symlink_metadata().is_err());
            assert!(link.symlink_metadata().is_err());
        }
    }

    #[test]
    fn tasks_sdk_accepts_only_verified_stock_ancestors() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let (_tmp, previous, _, _) = fixture();
        let root = &previous.fence.root;
        let job = Graph::new(
            root,
            17,
            &[
                ("lampos.target", "pai.target", "WantedBy=multi-user.target"),
                (
                    "lamp-tasks.service",
                    "pai-tasks.service",
                    "WantedBy=pai.target",
                ),
            ],
            &[],
        )
        .unwrap();
        fs::create_dir_all(root.join("usr/local/lib/pai")).unwrap();
        fs::write(root.join("etc/passwd"), "root:x:0:0:root:/root:/bin/bash\n").unwrap();
        fs::write(root.join("etc/group"), "root:x:0:\n").unwrap();
        fs::write(
            root.join("etc/nsswitch.conf"),
            "passwd: files\ngroup: files\n",
        )
        .unwrap();
        let set = |name: &str, mode| {
            fs::set_permissions(root.join(name), fs::Permissions::from_mode(mode)).unwrap()
        };
        for name in ["usr/local/lib", "usr/local/lib/pai"] {
            set(name, 0o775);
            assert!(job.stage_sdk().is_err());
            set(name, 0o755);
        }
        for name in ["usr", "usr/local"] {
            set(name, 0o775);
        }
        let is_stock = ["usr", "usr/local"].iter().all(|name| {
            let m = root.join(name).metadata().unwrap();
            m.uid() == 0 && m.gid() == 0
        });
        assert_eq!(job.stage_sdk().is_ok(), is_stock);
        assert_eq!(root.join("usr/local/lib/pai/sdk-python").is_dir(), is_stock);
        fs::write(root.join("etc/group"), "root:x:0:other\n").unwrap();
        assert!(job.stage_sdk().is_err());
        for name in ["usr", "usr/local"] {
            assert_eq!(root.join(name).metadata().unwrap().mode() & 0o7777, 0o775);
        }
    }

    #[test]
    fn forward_after_pinning_requires_the_sdk_but_reversal_never_does() {
        for unsafe_parent in [false, true] {
            let (_tmp, previous, _, dir) = fixture();
            let root = &previous.fence.root;
            let original = root.join("usr/local/lib/lampos/sdk-python");
            fs::create_dir_all(&original).unwrap();
            fs::write(original.join("original"), b"untouched").unwrap();
            fs::write(dir.join("lamp-tasks.service"), "previous").unwrap();
            let job = Graph::new(
                root,
                17,
                &[
                    ("lampos.target", "pai.target", "WantedBy=multi-user.target"),
                    (
                        "lamp-tasks.service",
                        "pai-tasks.service",
                        "WantedBy=pai.target",
                    ),
                ],
                &[],
            )
            .unwrap();
            let mut manager = Manager::default();
            job.fence.prepare(0, &mut manager).unwrap();
            job.stage(&BTreeMap::from([
                ("lampos.target".into(), "lampos.target".into()),
                ("lamp-tasks.service".into(), "previous".into()),
            ]))
            .unwrap();
            // Power loss after pinning the index, before the first SDK write.
            assert!(!root.join("usr/local/lib/pai/sdk-python").exists());
            if unsafe_parent {
                symlink("lampos", root.join("usr/local/lib/pai")).unwrap();
                assert!(job.finish(true, &mut manager).is_err());
                assert!(!job.fence.released().unwrap());
                assert!(!dir.join("pai-tasks.service").exists());
                job.finish(false, &mut manager).unwrap();
                assert_eq!(
                    fs::read(dir.join("lamp-tasks.service")).unwrap(),
                    b"previous"
                );
            } else {
                job.finish(true, &mut manager).unwrap();
                assert!(crate::sdk_tree::present(root));
                assert_eq!(crate::sdk_tree::directory(root), crate::sdk_tree::PRODUCT);
            }
            assert!(job.fence.released().unwrap());
            assert_eq!(fs::read(original.join("original")).unwrap(), b"untouched");
        }
    }

    #[test]
    fn sysstat_return_can_resume_between_withdrawal_and_original_publication() {
        let (_tmp, mut graph, approved, _) = fixture();
        let [collect, summary] = install::SYSSTAT_DROPINS.map(|p| graph.fence.root.join(&p[1..]));
        let old = super::super::host::legacy_sysstat();
        fs::create_dir_all(collect.parent().unwrap()).unwrap();
        records::write_whole(&collect, old.as_bytes(), 0o644).unwrap();
        let inode = fs::metadata(&collect).unwrap().ino();
        graph.track_sysstat([true, false]);
        graph
            .prepare(&approved, 0, &mut Manager::default())
            .unwrap();
        for file in [&collect, &summary] {
            assert_eq!(fs::read_to_string(file).unwrap(), install::SYSSTAT_DROPIN);
        }
        let cut = graph.replay(false, || {
            if !collect.exists() {
                return Err("cut".into());
            }
            Ok(())
        });
        assert_eq!(cut.unwrap_err(), "cut");
        for _ in 0..2 {
            graph.replay(false, || Ok(())).unwrap();
            assert_eq!(fs::metadata(&collect).unwrap().ino(), inode);
            assert_eq!(fs::read_to_string(&collect).unwrap(), old);
            assert!(!summary.exists());
        }
    }

    #[test]
    fn every_unit_rename_boundary_can_reverse_twice() {
        let (_dir, graph, _, _) = fixture();
        for stop in 1..=graph.actions.len() {
            let (_tmp, job, approved, dir) = fixture();
            job.fence.prepare(0, &mut Manager::default()).unwrap();
            job.stage(&approved).unwrap();
            let mut count = 0;
            let result = job.replay(true, || {
                count += 1;
                if count == stop {
                    Err("cut".into())
                } else {
                    Ok(())
                }
            });
            assert_eq!(result.unwrap_err(), "cut");
            for _ in 0..2 {
                job.replay(false, || Ok(())).unwrap();
            }
            assert_eq!(
                fs::read_link(dir.join(LINK)).unwrap(),
                Path::new("../lamp-voice.service")
            );
            assert_eq!(fs::read_to_string(dir.join(VOICE)).unwrap(), VOICE);
            assert_eq!(
                fs::read_to_string(dir.join("lamp-update.service")).unwrap(),
                "fixed"
            );
            assert!(!dir.join("pai-voice.service").exists());
            assert!(!dir.join(GRANT).exists());
            assert!(fs::symlink_metadata(dir.join(NEW_LINK)).is_err());
        }
    }

    #[test]
    fn updater_mounts_follow_the_graph_before_the_barrier_opens() {
        for forward in [true, false] {
            let (_tmp, job, approved, dir) = fixture();
            let feed = dir.join("lamp-update.service.d/10-feed.conf");
            fs::create_dir(feed.parent().unwrap()).unwrap();
            fs::write(&feed, "original feed").unwrap();
            let mut manager = Manager::default();
            job.prepare(&approved, 0, &mut manager).unwrap();
            assert_eq!(fs::read_to_string(dir.join(GRANT)).unwrap(), PRODUCT_GRANT);
            manager.fail_restart = true;
            assert!(job.finish(forward, &mut manager).is_err());
            assert!(!job.fence.released().unwrap());
            assert_eq!(dir.join(GRANT).exists(), forward);
            manager.fail_restart = false;
            job.finish(forward, &mut manager).unwrap();
            job.finish(forward, &mut manager).unwrap();
            assert!(job.fence.released().unwrap());
            assert_eq!(manager.restarts, ["lamp-update.service"; 2]);
            assert_eq!(fs::read_to_string(feed).unwrap(), "original feed");
            assert_eq!(
                fs::read_to_string(dir.join("lamp-update.service")).unwrap(),
                "fixed"
            );
        }
    }

    #[test]
    fn updater_grant_refuses_local_files_and_linked_storage() {
        for linked in [true, false] {
            let (_tmp, job, approved, dir) = fixture();
            let product = job.fence.root.join("opt/pai");
            let grant = dir.join(GRANT);
            if linked {
                fs::remove_dir(&product).unwrap();
                symlink("/", &product).unwrap();
            } else {
                fs::create_dir(grant.parent().unwrap()).unwrap();
                fs::write(&grant, "local").unwrap();
            }
            let mut manager = Manager::default();
            let error = job.prepare(&approved, 0, &mut manager).unwrap_err();
            if linked {
                assert_eq!(error, "private store inventory failed");
                assert_eq!(
                    grant_roots(&job.fence.root).unwrap_err(),
                    "grant_roots: invalid /opt/pai"
                );
            } else {
                assert_eq!(error, format!("stage /etc/systemd/system/{GRANT}: {BAD}"));
            }
            job.finish(false, &mut manager).unwrap();
            if linked {
                assert!(!grant.exists());
            } else {
                assert_eq!(fs::read_to_string(grant).unwrap(), "local");
            }
            assert!(manager.restarts.is_empty());
        }
    }

    #[test]
    fn enabled_units_and_legacy_callers_reach_just_one_new_owner() {
        let (_tmp, job, approved, dir) = fixture();
        let mut manager = Manager::default();
        job.prepare(&approved, 0, &mut manager).unwrap();
        job.finish(true, &mut manager).unwrap();
        job.finish(true, &mut manager).unwrap();
        assert!(job.finish(false, &mut manager).is_err());
        assert_eq!(
            fs::read_link(dir.join(VOICE)).unwrap(),
            Path::new("pai-voice.service")
        );
        assert_eq!(
            fs::read_to_string(dir.join(NEW_LINK)).unwrap(),
            "WantedBy=pai.target"
        );
        assert!(fs::symlink_metadata(dir.join(LINK)).is_err());
        assert!(!dir.join("pai.target.wants/pai-control.service").exists());
    }

    #[test]
    fn committed_data_cannot_be_given_the_old_graph_after_a_cut() {
        let (tmp, job, approved, dir) = fixture();
        let mut manager = Manager::default();
        job.prepare(&approved, 0, &mut manager).unwrap();
        crate::migration::transaction::commit(&tmp.path().canonicalize().unwrap(), 17).unwrap();
        assert!(job.finish(false, &mut manager).is_err());
        assert!(dir.join(VOICE).is_symlink());
        job.finish(true, &mut manager).unwrap();
    }

    #[test]
    fn a_lost_index_never_releases_either_graph() {
        let (_tmp, job, approved, dir) = fixture();
        let mut manager = Manager::default();
        job.prepare(&approved, 0, &mut manager).unwrap();
        fs::remove_file(job.work.join(INDEX)).unwrap();
        for direction in [true, false] {
            assert!(job.finish(direction, &mut manager).is_err());
            assert!(dir.join(".lampos-rename-fence").exists());
        }
    }

    #[test]
    fn a_missing_whole_directory_cannot_masquerade_as_unstarted() {
        let (_tmp, job, approved, dir) = fixture();
        let mut manager = Manager::default();
        job.prepare(&approved, 0, &mut manager).unwrap();
        fs::rename(&job.work, dir.join("missing")).unwrap();
        assert!(job.finish(false, &mut manager).is_err());
        assert!(dir.join(".lampos-rename-fence").exists());
        assert!(dir.join(VOICE).is_symlink());
    }

    #[test]
    fn same_sequence_retries_after_staging_error_and_after_reversal() {
        let (_tmp, job, approved, dir) = fixture();
        let mut manager = Manager::default();
        assert!(job.prepare(&BTreeMap::new(), 0, &mut manager).is_err());
        job.finish(false, &mut manager).unwrap();
        job.prepare(&approved, 0, &mut manager).unwrap();
        job.finish(false, &mut manager).unwrap();
        assert_eq!(fs::read_to_string(dir.join(VOICE)).unwrap(), VOICE);
        job.prepare(&approved, 0, &mut manager).unwrap();
        job.finish(true, &mut manager).unwrap();
        assert!(dir.join(VOICE).is_symlink());
    }

    #[test]
    fn existing_destination_and_changed_original_never_get_overwritten() {
        for name in [VOICE, "pai-voice.service"] {
            let (_tmp, job, approved, dir) = fixture();
            fs::write(dir.join(name), "local").unwrap();
            let mut manager = Manager::default();
            assert!(job.prepare(&approved, 0, &mut manager).is_err());
            assert!(job.finish(true, &mut manager).is_err());
            job.finish(false, &mut manager).unwrap();
            assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), "local");
            assert!(!dir.join(".lampos-rename-fence").exists());
        }
    }

    #[test]
    fn signed_job_carries_new_state_before_releasing_legacy_writers() {
        let (_tmp, job, approved, dir) = fixture();
        let mut manager = Manager::default();
        job.prepare(&approved, 0, &mut manager).unwrap();
        job.finish(true, &mut manager).unwrap();
        let root = &job.fence.root;
        let state = root.join("var/lib");
        fs::write(state.join("pai-control/choice"), b"changed").unwrap();
        fs::create_dir_all(root.join("etc/pai/setup")).unwrap();
        fs::write(root.join("etc/pai/setup/display-name"), b"after").unwrap();
        assert!(!root.join("etc/lampOS/setup").exists());
        fs::create_dir_all(root.join("opt/pai/apps")).unwrap();
        fs::write(root.join("opt/pai/apps/example"), b"installed").unwrap();
        job.fence.rearm(&mut manager).unwrap();
        let setup = root.join("etc/lampOS/setup");
        let err = transaction::reverse::run(root, 17, false, |point| {
            if point == "parent" && setup.exists() {
                return Err("cut".into());
            }
            Ok(())
        })
        .unwrap_err();
        assert_eq!(err, "cut");
        let ino = fs::metadata(&setup).unwrap().ino();
        assert!(job.fence.armed().is_ok());
        assert!(!setup.join("display-name").exists());
        job.restore_inner(
            &mut manager,
            || {
                job.fence.armed()?;
                assert!(dir.join(VOICE).is_file());
                assert_eq!(
                    fs::read(state.join("lampos-control/choice")).unwrap(),
                    b"changed"
                );
                assert_eq!(
                    fs::read(root.join("opt/lampOS/apps/example")).unwrap(),
                    b"installed"
                );
                assert!(!state.join("pai-control").exists());
                let meta = fs::metadata(&setup).unwrap();
                assert_eq!(meta.ino(), ino);
                assert_eq!(meta.mode() & 0o777, 0o755);
                assert_eq!(fs::read(setup.join("display-name")).unwrap(), b"after");
                Ok(())
            },
            Some(&mut || Ok(())),
        )
        .unwrap();
        job.restore_inner(&mut manager, || panic!(), Some(&mut || Ok(())))
            .unwrap();
        assert!(job.fence.released().unwrap());
    }

    #[test]
    fn guest_restore_accepts_only_the_reviewed_alias_and_replays_a_cut() {
        let (_tmp, job, approved, dir) = fixture();
        let mut manager = Manager::default();
        job.prepare(&approved, 0, &mut manager).unwrap();
        assert!(job.restore_verified(&mut manager, || panic!()).is_err());
        job.finish(true, &mut manager).unwrap();
        for fault in [3, 4, 5, 6, 8] {
            manager.fault = fault;
            assert!(job.restore_verified(&mut manager, || panic!()).is_err());
            assert!(dir.join(VOICE).is_symlink());
            assert!(!job.fence.released().unwrap());
        }
        manager.fault = 7;
        let result = job.restore_verified(&mut manager, || {
            job.fence.armed()?;
            assert_eq!(fs::read_to_string(dir.join(VOICE)).unwrap(), VOICE);
            assert!(!job.fence.root.join("var/lib/pai-control").exists());
            Err("interrupted outer restore".into())
        });
        assert_eq!(result.unwrap_err(), "interrupted outer restore");
        assert!(!job.fence.released().unwrap());
        assert!(job.finish(false, &mut manager).is_err());
        manager.fault = 0;
        job.restore_verified(&mut manager, || job.fence.armed().map(|_| ()))
            .unwrap();
        job.restore_verified(&mut manager, || panic!()).unwrap();
        assert!(job.fence.released().unwrap());
        assert_eq!(
            fs::read_link(dir.join(LINK)).unwrap(),
            Path::new("../lamp-voice.service")
        );
        assert!(job.fence.root.join("var/lib/lampos-control").is_dir());
    }

    #[test]
    fn guest_restore_refuses_changed_original_copy_or_graph_even_after_authorization() {
        // A file added inside a moved store goes back with it, by rename
        // (the owner's rule, #9961, no seal): only a second store at the old
        // name or a changed unit refuses.
        for (changed, interrupted) in [
            ("var/lib/lampos-control", false),
            ("etc/systemd/system/pai-voice.service", false),
        ] {
            let (_tmp, job, approved, dir) = fixture();
            let mut manager = Manager::default();
            job.prepare(&approved, 0, &mut manager).unwrap();
            job.finish(true, &mut manager).unwrap();
            if interrupted {
                manager.fail_restart = true;
                assert!(job.restore_verified(&mut manager, || panic!()).is_err());
                manager.fail_restart = false;
            }
            let mut path = job.fence.root.join(changed);
            // A file put in place of the move's old-name link (#9961).
            if path.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
                fs::remove_file(&path).unwrap();
            }
            if path.is_dir() {
                path.push("added");
            }
            fs::write(&path, "changed").unwrap();
            assert!(job.restore_verified(&mut manager, || panic!()).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), "changed");
            assert!(job.fence.root.join("var/lib/pai-control").is_dir());
            if !interrupted {
                assert!(dir.join(VOICE).is_symlink());
            }
            assert!(!job.fence.released().unwrap());
        }
    }

    #[test]
    fn guest_restore_checks_the_account_seal_then_returns_the_original_names() {
        use std::os::unix::fs::PermissionsExt;
        let (_tmp, previous, approved, dir) = fixture();
        let root = &previous.fence.root;
        let job = Graph::new(
            root,
            17,
            &[
                ("lampos.target", "pai.target", "WantedBy=multi-user.target"),
                (VOICE, "pai-voice.service", "User=pai\nWantedBy=pai.target"),
            ],
            &[LINK],
        )
        .unwrap();
        let old = crate::migration::accounts::Accounts {
            passwd: b"lampos:x:996:990::/nonexistent:/bin/false\nlampos-memory:x:995:991::/nonexistent:/bin/false\n".to_vec(),
            group: b"lampos:x:990:lampos-memory\nlampos-memory:x:991:\n".to_vec(),
            shadow: b"lampos:!:21100::::::\nlampos-memory:*:21100::::::\n".to_vec(),
            gshadow: b"lampos:!::lampos-memory\nlampos-memory:!::\n".to_vec(),
        };
        let etc = root.join("etc");
        fs::write(etc.join("nsswitch.conf"), "passwd: files\ngroup: files\n").unwrap();
        for (name, bytes) in [
            ("passwd", &old.passwd),
            ("group", &old.group),
            ("shadow", &old.shadow),
            ("gshadow", &old.gshadow),
        ] {
            fs::write(etc.join(name), bytes).unwrap();
            fs::set_permissions(etc.join(name), fs::Permissions::from_mode(0o600)).unwrap();
        }
        let mut manager = Manager::default();
        job.prepare(&approved, 0, &mut manager).unwrap();
        job.finish(true, &mut manager).unwrap();
        let path = etc.join("group");
        let new_group = fs::read(&path).unwrap();
        assert!(new_group != old.group);
        let mut edited = new_group.clone();
        edited.extend_from_slice(b"# edited\n");
        fs::write(&path, &edited).unwrap();
        assert!(job.restore_verified(&mut manager, || panic!()).is_err());
        assert!(fs::read(&path).unwrap() == edited);
        assert!(dir.join(VOICE).is_symlink());
        fs::write(&path, &old.group).unwrap();
        assert!(job.restore_verified(&mut manager, || panic!()).is_err());
        fs::write(&path, &new_group).unwrap();
        job.restore_verified(&mut manager, || {
            assert!(fs::read(&path).unwrap() == old.group);
            assert!(fs::read(etc.join("passwd")).unwrap() == old.passwd);
            job.fence.armed().map(|_| ())
        })
        .unwrap();
        assert!(job.fence.released().unwrap());
    }
}
