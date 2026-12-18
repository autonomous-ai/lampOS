//! Fenced moves for new jobs. Version 1 remains readable for interrupted
//! copy jobs, but production never starts a new copy transaction.
use super::{copy, inventory, people};
use crate::{private_stores, records, regular_file};
use ring::rand::{SecureRandom, SystemRandom};
use rustix::fs::{self as unix, Mode, OFlags, RenameFlags};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

#[cfg(test)]
#[path = "due_reminder.rs"]
mod due_reminder;
#[path = "held_stores.rs"]
mod held;
pub(super) use held::{held_graph, held_stores, isolation_required, restore_held_accounts};
#[path = "move_links.rs"]
pub mod move_links;
#[path = "moves.rs"]
mod moves;
#[cfg(test)]
#[path = "personal_apps.rs"]
mod personal_apps;
#[path = "scratch.rs"]
mod scratch;
pub(super) use moves::mounts;

pub(super) fn preflight_reverse(root: &Path, sequence: u64) -> Result<(), String> {
    let journal = Journal::load(root, sequence)?;
    if journal.version == 2 {
        return moves::preflight(root, &journal);
    }
    reverse::preflight_reverse(root, sequence)
}
#[path = "retire.rs"]
pub mod retire;
#[path = "reverse.rs"]
pub(super) mod reverse;

const JOURNAL: &str = "rename-data.json";
const MAX_RECORD: u64 = 4 * 1024 * 1024;
const BASE: &str = "var/lib";
const STAGE: &str = ".pai-rename";
const MEMORY: &str = "memory";
const EYES: &str = "eyes";

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
enum Phase {
    Moving,
    Copying,
    Publishing,
    Verified,
    Reversing,
    Reversed,
    Committed,
    CopyBack,
    Replacing,
    Pruning,
    // Only restore_verified can cross from Committed to Restoring. Keep
    // this distinct from a failed pre-commit switch even during recovery.
    Restoring,
    Withdrawing,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    old: String,
    new: String,
    seal: String,
    original: (u64, u64),
    staged: Option<(u64, u64)>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    version: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    moves: Option<moves::Plan>,
    sequence: u64,
    phase: Phase,
    graph: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    accounts: Option<String>,
    secret: [u8; 32],
    people: people::Proof,
    items: Vec<Item>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prior: Option<Vec<Item>>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    legacy_parents: std::collections::BTreeMap<String, (u64, u64)>,
}

fn id(path: &Path) -> Result<Option<(u64, u64)>, String> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() || m.is_file() => Ok(Some((m.dev(), m.ino()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => Err("unexpected migration path".into()),
    }
}

fn rooted(root: &Path, name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || !name.split('/').all(|p| !matches!(p, "" | "." | "..")) {
        return Err("invalid private path".into());
    }
    let path = root.join(name);
    let mut dir = root.to_owned();
    for piece in path
        .strip_prefix(root)
        .map_err(|_| "outside root")?
        .parent()
        .ok_or("missing parent")?
    {
        dir.push(piece);
        let why = match fs::symlink_metadata(&dir) {
            Ok(m) if m.is_dir() => continue,
            Ok(m) if m.is_symlink() => "a link",
            Ok(_) => "not a folder",
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => "missing",
            Err(_) => "unreadable",
        };
        // Name it (Jade on 22140, #9961): product folder names only, never
        // a person's, since every parent here is above a store.
        let name = dir.strip_prefix(root).map_err(|_| "outside root")?;
        return Err(format!(
            "invalid migration parent /{} ({why})",
            name.display()
        ));
    }
    Ok(path)
}

pub(super) fn publish(from: &Path, to: &Path) -> Result<(), String> {
    publish_with(from, to, &mut |_| Ok(()))
}

fn publish_with(
    from: &Path,
    to: &Path,
    cut: &mut impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let parent = |p: &Path| -> Result<File, String> {
        unix::open(
            p.parent().ok_or("missing parent")?,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map(File::from)
        .map_err(|_| "cannot open migration parent".into())
    };
    let source = parent(from)?;
    let target = parent(to)?;
    unix::renameat_with(
        &source,
        from.file_name().ok_or("bad source")?,
        &target,
        to.file_name().ok_or("bad target")?,
        RenameFlags::NOREPLACE,
    )
    .map_err(|_| "cannot publish private copy")?;
    cut("renamed")?;
    target
        .sync_all()
        .map_err(|_| "cannot sync destination parent")?;
    cut("destination-synced")?;
    source.sync_all().map_err(|_| "cannot sync source parent")?;
    cut("source-synced")
}

fn people_at(root: &Path, old: bool, secret: &[u8; 32]) -> Result<people::Proof, String> {
    let prefix = if old { "lampos" } else { "pai" };
    let path = |name| root.join(BASE).join(format!("{prefix}-{name}"));
    people::inspect(&path(MEMORY), &path(EYES), secret)
}

fn journal_path(root: &Path) -> PathBuf {
    root.join("var/lib/lampos-update").join(JOURNAL)
}

// Do not re-scan live stores here. Once released, writers may change them.
pub(super) fn settled(root: &Path) -> Result<(), &'static str> {
    let bytes = match regular_file::read(&journal_path(root), MAX_RECORD) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Ok(bytes) => bytes,
        Err(_) => return Err("cannot read product migration receipt"),
    };
    let journal: Journal =
        serde_json::from_slice(&bytes).map_err(|_| "invalid product migration receipt")?;
    if !journal.format_ok()
        || journal.sequence == 0
        || !matches!(journal.phase, Phase::Committed | Phase::Reversed)
    {
        return Err("unfinished product migration");
    }
    Ok(())
}

impl Journal {
    fn format_ok(&self) -> bool {
        match (self.version, &self.moves) {
            (1, None) => self.phase != Phase::Moving,
            (2, Some(plan)) => self.prior.is_none() && plan.valid(self),
            _ => false,
        }
    }

    fn save(&self, root: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|_| "cannot encode migration receipt")?;
        if bytes.len() as u64 > MAX_RECORD {
            return Err("migration receipt too large".into());
        }
        records::write_whole(&journal_path(root), &bytes, 0o600)
            .map_err(|_| "cannot persist migration receipt".into())
    }

    fn load(root: &Path, sequence: u64) -> Result<Self, String> {
        let bytes = regular_file::read(&journal_path(root), MAX_RECORD)
            .map_err(|_| "missing migration receipt")?;
        let journal: Self =
            serde_json::from_slice(&bytes).map_err(|_| "invalid migration receipt")?;
        if !journal.format_ok() || journal.sequence != sequence {
            return Err("wrong migration receipt".into());
        }
        if journal.version == 2 {
            return Ok(journal);
        }
        if journal.phase.returning() != journal.prior.is_some()
            || (journal.phase.returning() && !journal.valid_return())
            || (!journal.retired()
                && !journal.phase.returning()
                && !journal.matches(&inventory::inspect(root, &journal.secret)?))
        {
            return Err("wrong migration receipt".into());
        }
        Ok(journal)
    }

    // After rollback the previous setup program knows nothing of this
    // receipt. Keep only the durable decision and unit index for replay.
    fn retired(&self) -> bool {
        self.phase == Phase::Reversed
            && self.items.is_empty()
            && self.secret == [0; 32]
            && self.people == people::Proof::default()
    }

    fn matches(&self, plan: &crate::private_stores::Plan) -> bool {
        self.items
            .iter()
            .map(|item| (item.old.as_str(), item.new.as_str()))
            .eq(plan.paths())
    }

    fn verify(&self, root: &Path, both: bool) -> Result<(), String> {
        let plan = inventory::inspect(root, &self.secret)?;
        if !self.matches(&plan) {
            return Err("private inventory changed".into());
        }
        if both {
            plan.verify(root, root, &self.secret)?;
        }
        for item in &self.items {
            let original = rooted(root, &item.old)?;
            if id(&original)? != Some(item.original)
                || copy::seal_of(&item.old, &original, &self.secret)? != item.seal
            {
                return Err("original private data changed".into());
            }
            if both {
                let new = rooted(root, &item.new)?;
                if item.staged.is_none()
                    || id(&new)? != item.staged
                    || copy::seal_of(&item.old, &new, &self.secret)? != item.seal
                {
                    return Err("copied private data changed".into());
                }
            }
        }
        if people_at(root, true, &self.secret)? != self.people
            || (both && people_at(root, false, &self.secret)? != self.people)
        {
            return Err("per-person verification differs".into());
        }
        Ok(())
    }
}

fn scratch(root: &Path, seq: u64) -> PathBuf {
    root.join(BASE).join(format!("{STAGE}-{seq}"))
}

/// The caller owns the writer fence and has reserved emergency metadata.
pub fn prepare(root: &Path, sequence: u64, reserve: u64) -> Result<(), String> {
    moves::start(root, sequence, reserve, &mut |_| Ok(()))
}

// Keep a v1 fixture writer for recovery regression tests only.
#[cfg(test)]
fn prepare_copy(root: &Path, sequence: u64, reserve: u64) -> Result<(), String> {
    stage(root, sequence, reserve, |_| Ok(()))
}

#[cfg(test)]
fn stage(
    root: &Path,
    sequence: u64,
    reserve: u64,
    checkpoint: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    stage_with_space(root, sequence, reserve, checkpoint, |path| {
        let space = unix::statvfs(path).map_err(|_| "cannot check available space")?;
        Ok((
            space.f_bavail.saturating_mul(space.f_frsize),
            space.f_favail,
        ))
    })
}

#[cfg(test)]
fn stage_with_space(
    root: &Path,
    sequence: u64,
    reserve: u64,
    mut checkpoint: impl FnMut(&str) -> Result<(), String>,
    available: impl FnOnce(&Path) -> Result<(u64, u64), String>,
) -> Result<(), String> {
    if sequence == 0 || !root.is_absolute() {
        return Err("invalid migration sequence or root".into());
    }
    // A retry must see the latest personal data. Keep the previous scratch
    // private and disjoint even if power was lost while retiring it.
    match regular_file::read(&journal_path(root), MAX_RECORD) {
        Ok(bytes) => {
            let previous: Journal =
                serde_json::from_slice(&bytes).map_err(|_| "invalid prior migration")?;
            if previous.version != 1
                || previous.phase != Phase::Reversed
                || previous.sequence > sequence
            {
                return Err("prior migration is not safely reversed".into());
            }
            let abandoned = scratch(root, previous.sequence);
            let archive = abandoned.with_file_name(format!(
                "{STAGE}-withdrawn-{}",
                crate::manifest::sha256_hex(&bytes)
            ));
            if id(&abandoned)?.is_some() {
                publish(&abandoned, &archive)?;
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("cannot verify prior migration".into()),
    }
    let mut secret = [0u8; 32];
    SystemRandom::new()
        .fill(&mut secret)
        .map_err(|_| "no private receipt key")?;
    // Two staging directories (copy and withdrawal), journal and its atomic replacement.
    let mut inodes = 4u64;
    let mut needed = reserve
        .checked_add(MAX_RECORD * 2)
        .ok_or("space overflow")?;
    let mut items = vec![];
    let volume = id(&root.join(BASE))?.ok_or("no state directory")?.0;
    let plan = inventory::preflight(root, &secret)?;
    for (old, new) in plan.paths() {
        let original = rooted(root, old)?;
        let dest = rooted(root, new)?;
        let identity = id(&original)?.ok_or("missing source")?;
        if identity.0 != volume
            || id(&dest)?.is_some()
            || id(dest.parent().ok_or("missing parent")?)?.is_none_or(|p| p.0 != volume)
        {
            return Err("invalid destination or filesystem".into());
        }
        let (bytes, count) = copy::store(old).capacity(&original)?;
        inodes = count
            .checked_mul(2)
            .and_then(|n| inodes.checked_add(n))
            .ok_or("inode count overflow")?;
        needed = bytes
            .checked_mul(2)
            .and_then(|b| needed.checked_add(b))
            .ok_or("space overflow")?;
        items.push(Item {
            old: old.into(),
            new: new.into(),
            seal: copy::seal_of(old, &original, &secret)?,
            original: identity,
            staged: None,
        });
    }
    let (bytes_free, inodes_free) = available(&root.join(BASE))?;
    if inodes_free < inodes {
        return Err("waiting for free inodes to copy and restore private data".into());
    }
    if bytes_free < needed {
        return Err("waiting for room to copy and restore private data".into());
    }
    let mut journal = Journal {
        version: 1,
        moves: None,
        sequence,
        phase: Phase::Copying,
        graph: None,
        accounts: None,
        secret,
        people: people_at(root, true, &secret)?,
        items,
        prior: None,
        legacy_parents: Default::default(),
    };
    let work = scratch(root, sequence);
    if id(&work)?.is_some() {
        return Err("private stage already exists".into());
    }
    journal.save(root)?;
    records::create_folder(&work, 0o700)
        .and_then(|()| records::sync_folder(&root.join(BASE)))
        .map_err(|_| "cannot prepare private stage")?;
    for (index, item) in journal.items.iter_mut().enumerate() {
        let path = work.join(index.to_string());
        copy::store(&item.old).duplicate(&rooted(root, &item.old)?, &path)?;
        item.staged = Some(id(&path)?.ok_or("copy disappeared")?);
        checkpoint("copied")?;
    }
    journal.phase = Phase::Publishing;
    journal.save(root)?;
    for (index, item) in journal.items.iter().enumerate() {
        let path = work.join(index.to_string());
        if id(&path)? != item.staged || copy::seal_of(&item.old, &path, &secret)? != item.seal {
            return Err("private copy changed".into());
        }
        publish(&path, &rooted(root, &item.new)?)?;
        checkpoint("published")?;
    }
    journal.verify(root, true)?;
    journal.phase = Phase::Verified;
    journal.save(root)
}

/// No writes to stores precede the synchronized receipt. Reject a lost
/// receipt if a staging tree is present, even an empty one.
pub(super) fn before_copy(root: &Path, sequence: u64) -> Result<(), String> {
    if id(&scratch(root, sequence))?.is_some() {
        return Err("migration staging exists".into());
    }
    match regular_file::read(&journal_path(root), MAX_RECORD) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Ok(bytes) => {
            let old: Journal =
                serde_json::from_slice(&bytes).map_err(|_| "invalid prior migration")?;
            if old.format_ok() && old.retired() && old.sequence <= sequence {
                Ok(())
            } else {
                Err("migration receipt already exists".into())
            }
        }
        Err(_) => Err("cannot check migration receipt".into()),
    }
}

pub(super) fn require_accounts(root: &Path, sequence: u64) -> Result<(), String> {
    let journal = Journal::load(root, sequence)?;
    journal.accounts.ok_or("missing account seal")?;
    if journal.phase == Phase::Committed {
        return Ok(());
    }
    // A cut can leave only the seal, or a prefix of the four replacements.
    // Complete and verify them before the graph publishes any new service.
    accounts(root, sequence, true, false)
}

// The first write can happen only after a complete verified private copy
// and a durable account seal. Replays accept only exact whole-file states.
pub(super) fn accounts(
    root: &Path,
    sequence: u64,
    forward: bool,
    initial: bool,
) -> Result<(), String> {
    let mut journal = Journal::load(root, sequence)?;

    if journal.phase != Phase::Verified || (initial && (!forward || journal.accounts.is_some())) {
        return Err("invalid account transaction phase".into());
    }
    let locked = super::accounts::files::Locked::load(root, &journal.secret, initial)?;
    if initial {
        journal.accounts = Some(locked.seal.clone());
        journal.save(root)?;
    } else if journal.accounts.as_ref() != Some(&locked.seal) {
        return Err("local account snapshot changed".into());
    }
    locked.apply(forward, || Ok(()))
}

pub(super) fn pin_graph(root: &Path, sequence: u64, hash: String) -> Result<(), String> {
    let mut journal = Journal::load(root, sequence)?;
    if journal.phase != Phase::Verified || journal.graph.is_some() {
        return Err("cannot pin unit index".into());
    }
    journal.graph = Some(hash);
    journal.save(root)
}

pub(super) fn check_direction(
    root: &Path,
    sequence: u64,
    forward: bool,
) -> Result<Option<String>, String> {
    let journal = Journal::load(root, sequence)?;
    let phase = journal.phase;
    let allowed = if forward {
        phase.returning() || matches!(phase, Phase::Verified | Phase::Committed)
    } else {
        !phase.returning() && phase != Phase::Committed
    };
    allowed
        .then_some(journal.graph)
        .ok_or_else(|| "unit switch conflicts with data decision".into())
}

/// Only a durable final decision allows resuming interrupted barrier cleanup.
pub(super) fn completed(root: &Path, sequence: u64, forward: bool) -> Result<(), String> {
    let journal = Journal::load(root, sequence)?;
    if journal.phase
        != if forward {
            Phase::Committed
        } else {
            Phase::Reversed
        }
    {
        return Err("missing barrier before durable decision".into());
    }
    Ok(())
}

/// The outer switch calls this only after product checks, before opening writes.
pub fn commit(root: &Path, sequence: u64) -> Result<(), String> {
    let mut journal = Journal::load(root, sequence)?;
    if journal.phase == Phase::Committed {
        return Ok(());
    }
    if journal.phase != Phase::Verified {
        return Err("private copy not verified".into());
    }
    if journal.version == 2 {
        moves::verify(root, &journal, true)?;
    } else {
        journal.verify(root, true)?;
    }
    inventory::require_store_defaults(root)?;
    if journal.accounts.is_some() {
        accounts(root, sequence, true, false)?;
    }
    journal.phase = Phase::Committed;
    journal.save(root)
}

pub(super) enum Restore {
    Committed,
    Copying,
    Resuming,
    Done,
}

pub(super) fn restore_state(root: &Path, sequence: u64) -> Result<Restore, String> {
    let journal = Journal::load(root, sequence)?;
    if journal.graph.is_none() {
        return Err("restore requires a pinned graph".into());
    }
    match journal.phase {
        Phase::Committed => Ok(Restore::Committed),
        Phase::CopyBack | Phase::Replacing | Phase::Pruning => Ok(Restore::Copying),
        Phase::Restoring | Phase::Withdrawing => Ok(Restore::Resuming),
        Phase::Reversed => Ok(Restore::Done),
        _ => Err("restore requires a committed switch".into()),
    }
}

// On replay an exact published copy may already be in its numbered slot.
// Check the entire set before moving another entry, then check each one
// again immediately before withdrawal. A changed copy stays where it is.
fn verify_withdrawal(root: &Path, journal: &Journal) -> Result<(), String> {
    // A dual forget legitimately changes both trees. Never authorize
    // from equality between those trees or mint a new receipt here.
    let retained = journal.verify(root, false);
    let work = scratch(root, journal.sequence);
    let metadata = fs::symlink_metadata(&work).map_err(|_| "missing withdrawal stage")?;
    if !metadata.is_dir() || metadata.mode() & 0o077 != 0 {
        return Err("invalid withdrawal stage".into());
    }
    // A retry may already have withdrawn some copies. New roots must
    // still block it, even though they have no numbered slot to check.
    let expected: std::collections::BTreeSet<_> =
        journal.items.iter().map(|item| item.new.as_str()).collect();
    let mut differences = std::collections::BTreeSet::new();
    for name in private_stores::live_roots(root)? {
        if !expected.contains(name.as_str()) {
            differences.insert(format!("created {}", private_stores::restore_label(&name)));
        }
    }
    let mut staged = 0usize;
    for (index, item) in journal.items.iter().enumerate() {
        let label = private_stores::restore_label(&item.new);
        if retained.is_err() {
            let unchanged = rooted(root, &item.old).is_ok_and(|path| {
                id(&path) == Ok(Some(item.original))
                    && copy::seal_of(&item.old, &path, &journal.secret)
                        .is_ok_and(|seal| seal == item.seal)
            });
            if !unchanged {
                differences.insert(format!("changed or unverified backup for {label}"));
            }
        }
        let live = rooted(root, &item.new).and_then(|path| Ok((id(&path)?, path)));
        let slot = work.join(index.to_string());
        let expected = item.staged.ok_or("missing committed copy identity")?;
        let path = match (live, id(&slot)) {
            (Ok((Some(found), path)), Ok(None)) if found == expected => path,
            (Ok((None, _)), Ok(Some(found)))
                if journal.phase == Phase::Withdrawing && found == expected =>
            {
                staged += 1;
                slot
            }
            (Ok((None, _)), Ok(None)) => {
                differences.insert(format!("missing {label}"));
                continue;
            }
            _ => {
                differences.insert(format!("unverified identity {label}"));
                continue;
            }
        };
        match copy::seal_of(&item.old, &path, &journal.secret) {
            Ok(seal) if seal == item.seal => (),
            Ok(_) => {
                differences.insert(format!("changed {label}"));
            }
            Err(_) => {
                differences.insert(format!("unreadable {label}"));
            }
        }
    }
    if !differences.is_empty() {
        return Err(format!(
            "restore blocked: the backup cannot preserve later changes or deletions in {}. Keep both copies and reconcile before retrying",
            differences.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    retained.map_err(|why| format!("restore blocked: retained data proof failed ({why})"))?;
    let found = fs::read_dir(&work)
        .and_then(|mut entries| entries.try_fold(0usize, |count, entry| entry.map(|_| count + 1)))
        .map_err(|_| "cannot inspect withdrawal stage")?;
    if found != staged {
        return Err("unrecognized withdrawal contents".into());
    }
    Ok(())
}

fn verify_accounts(root: &Path, journal: &Journal, reverse: bool) -> Result<(), String> {
    if let Some(expected) = &journal.accounts {
        let locked = super::accounts::files::Locked::load(root, &journal.secret, false)?;
        if &locked.seal != expected {
            return Err("local account snapshot changed".into());
        }
        if journal.phase == Phase::Committed {
            // Recovery accepts a prefix of old account files only after a
            // restore decision. A freshly committed graph must still have all
            // four files spelled in the new direction.
            use super::accounts::{Accounts, Direction, remap};
            let read = |name: &str| {
                regular_file::read(&root.join("etc").join(name), 4 * 1024 * 1024)
                    .map_err(|_| "cannot read committed account set")
            };
            let live = Accounts {
                passwd: read("passwd")?,
                group: read("group")?,
                shadow: read("shadow")?,
                gshadow: read("gshadow")?,
            };
            remap(&live, Direction::Reverse)?;
        }
        if reverse {
            locked.apply(false, || Ok(()))?;
        }
    }
    Ok(())
}

pub(super) fn authorize_restore(
    root: &Path,
    sequence: u64,
    needs_accounts: bool,
) -> Result<(), String> {
    let mut journal = Journal::load(root, sequence)?;
    if journal.graph.is_none() || journal.accounts.is_some() != needs_accounts {
        return Err("restore requires the committed graph and identities".into());
    }
    if journal.version == 2 {
        if journal.phase == Phase::Committed {
            moves::verify(root, &journal, true)?;
        }
        return moves::authorize(root, journal, &mut |_| Ok(()));
    }
    match journal.phase {
        Phase::Committed | Phase::Restoring | Phase::Withdrawing => {}
        _ => return Err("unexpected restore decision".into()),
    }
    verify_withdrawal(root, &journal)?;
    if journal.phase != Phase::Withdrawing {
        journal.verify(root, true)?;
    }
    verify_accounts(root, &journal, false)?;
    if journal.phase == Phase::Committed {
        journal.phase = Phase::Restoring;
        journal.save(root)?;
    }
    Ok(())
}

/// Withdraw only a copy whose inode we durably identified before publication.
/// Never overwrite a live tree or a backup. A second power cut is replayable.
pub fn put_back(root: &Path, sequence: u64) -> Result<(), String> {
    withdraw(root, sequence, None::<fn() -> Result<(), String>>)
}

pub(super) fn withdraw(
    root: &Path,
    sequence: u64,
    before_release: Option<impl FnOnce() -> Result<(), String>>,
) -> Result<(), String> {
    let mut journal = Journal::load(root, sequence)?;
    if journal.phase.returning() || journal.phase == Phase::Committed {
        return Err("cannot withdraw a committed store".into());
    }
    if journal.phase == Phase::Reversed {
        return Ok(());
    }
    let restoring = matches!(journal.phase, Phase::Restoring | Phase::Withdrawing);
    if restoring != before_release.is_some() {
        return Err("restore requires its independent recovery job".into());
    }
    if journal.version == 2 {
        return moves::undo(root, journal, before_release, &mut |_| Ok(()));
    }
    if restoring {
        verify_withdrawal(root, &journal)?;
        if journal.phase == Phase::Restoring {
            journal.verify(root, true)?;
        }
        verify_accounts(root, &journal, true)?;
        journal.phase = Phase::Withdrawing;
    } else {
        journal.verify(root, false)?;
        if journal.accounts.is_some() && journal.phase == Phase::Verified {
            accounts(root, sequence, false, false)?;
        }
        journal.phase = Phase::Reversing;
    }
    journal.save(root)?;
    for (index, item) in journal.items.iter().enumerate().rev() {
        let live = rooted(root, &item.new)?;
        let stage = scratch(root, sequence).join(index.to_string());
        match (item.staged, id(&live)?, id(&stage)?) {
            (Some(ours), Some(found), None) if found == ours => {
                if restoring && copy::seal_of(&item.old, &live, &journal.secret)? != item.seal {
                    return Err("live copy changed during restore".into());
                }
                publish(&live, &stage)?;
            }
            (Some(ours), None, Some(found)) if found == ours => {}
            (None, None, _) => {}
            _ => return Err("unexpected copy identity during recovery".into()),
        }
    }
    if let Some(restore) = before_release {
        verify_withdrawal(root, &journal)?;
        restore()?;
    } else {
        journal.verify(root, false)?;
    }
    journal.phase = Phase::Reversed;
    journal.save(root)
}

#[cfg(test)]
mod tests {
    use super::prepare_copy as prepare;
    use super::*;
    use std::os::unix::fs::MetadataExt;

    /// Jade on 22140 (#9961) failed on a parent the error never named.
    #[test]
    fn a_bad_parent_is_named_with_what_is_wrong() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("var/lib/pai")).unwrap();
        fs::create_dir_all(root.join("opt/pai-real")).unwrap();
        std::os::unix::fs::symlink("pai-real", root.join("opt/pai")).unwrap();
        fs::write(root.join("var/lib/pai-setup"), b"").unwrap();
        for (name, said) in [
            ("etc/pai/voice", "invalid migration parent /etc (missing)"),
            ("opt/pai/apps", "invalid migration parent /opt/pai (a link)"),
            (
                "var/lib/pai-setup/done",
                "invalid migration parent /var/lib/pai-setup (not a folder)",
            ),
        ] {
            assert_eq!(rooted(&root, name).unwrap_err(), said, "{name}");
        }
        assert_eq!(
            rooted(&root, "var/lib/pai/voice").unwrap(),
            root.join("var/lib/pai/voice")
        );
    }

    pub(super) fn image() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for name in [
            "lampos-update",
            "lampos-memory/everyone",
            "lampos-eyes",
            "lampOS/voice/mute",
            "pai",
        ] {
            fs::create_dir_all(root.join(BASE).join(name)).unwrap();
        }
        fs::write(
            root.join("var/lib/lampos-memory/everyone/kept.jsonl"),
            br#"{"id":1,"at_unix_ms":2,"text":"private"}"#,
        )
        .unwrap();
        fs::write(
            root.join("var/lib/lampos-eyes/people.json"),
            br#"{"version":1,"people":[]}"#,
        )
        .unwrap();
        fs::write(
            root.join("var/lib/lampOS/voice/mute/record.json"),
            b"choice",
        )
        .unwrap();
        (dir, root)
    }

    mod engine_links {
        use super::*;
        use std::os::unix::fs::symlink;

        fn fixture(root: &Path, engine: &str, entry: &str) -> PathBuf {
            let modules = root.join(format!("var/lib/lampos-{engine}/npm/node_modules"));
            let file = modules.join(entry);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"entry").unwrap();
            fs::create_dir(modules.join(".bin")).unwrap();
            let link = modules.join(".bin").join(engine);
            symlink(format!("../{entry}"), &link).unwrap();
            link
        }

        fn round_trip(engine: &str, entry: &str) {
            let (_dir, root) = image();
            let old = fixture(&root, engine, entry);
            let new = root.join(format!(
                "var/lib/pai-{engine}/npm/node_modules/.bin/{engine}"
            ));
            inventory::preflight(&root, &[1; 32]).unwrap();
            prepare(&root, 17, 0).unwrap();
            assert_eq!(fs::read_link(&new).unwrap(), fs::read_link(&old).unwrap());
            assert_ne!(
                new.symlink_metadata().unwrap().ino(),
                old.symlink_metadata().unwrap().ino()
            );
            assert_ne!(new.metadata().unwrap().ino(), old.metadata().unwrap().ino());
            assert_eq!(fs::read(&new).unwrap(), b"entry");
            put_back(&root, 17).unwrap();
            retire::withdrawn(&root, 17).unwrap();
            assert!(new.symlink_metadata().is_err());
            assert_eq!(fs::read(old).unwrap(), b"entry");
        }

        #[test]
        fn stock_agents_survive_staging_verification_withdrawal_and_retry() {
            let (_dir, root) = image();
            fixture(&root, "tasks", "one");
            fixture(&root, "openclaw", "two");
            fixture(&root, "hermes", "three");
            let old = root.join("var/lib/lampos-hermes");
            fs::hard_link(old.join("npm/node_modules/three"), old.join("shared")).unwrap();
            symlink("/var/lib/lampos-hermes/shared", old.join("tool")).unwrap();
            let new = root.join("var/lib/pai-hermes");
            for sequence in [17, 17] {
                prepare(&root, sequence, 0).unwrap();
                assert_eq!(fs::read(new.join("tool")).unwrap(), b"entry");
                assert_eq!(
                    fs::read_link(new.join("tool")).unwrap(),
                    Path::new("shared")
                );
                assert_eq!(fs::metadata(new.join("shared")).unwrap().nlink(), 2);
                assert_ne!(
                    fs::metadata(new.join("shared")).unwrap().ino(),
                    fs::metadata(old.join("shared")).unwrap().ino()
                );
                put_back(&root, sequence).unwrap();
                retire::withdrawn(&root, sequence).unwrap();
                assert!(!new.exists());
                assert_eq!(fs::read(old.join("shared")).unwrap(), b"entry");
            }
        }

        #[test]
        fn codex() {
            round_trip("codex", "@openai/codex/bin/codex.js");
        }
        #[test]
        fn claude() {
            round_trip("claude", "@anthropic-ai/claude-code/bin/claude.exe");
        }
        #[test]
        fn openclaw() {
            round_trip("openclaw", "openclaw/openclaw.mjs");
        }

        #[test]
        fn rejects_direct_and_indirect_escapes_and_cycles_before_staging() {
            let (_dir, root) = image();
            let engine = root.join("var/lib/lampos-codex");
            let dir = engine.join("npm");
            fs::create_dir_all(&dir).unwrap();
            symlink("..", dir.join("up")).unwrap();
            // An absolute link into the old OS is left out, not refused
            // (the owner's rule, #9961); an escape still refuses.
            for text in ["../../lampos-memory", "up/../lampos-memory", "loop"] {
                let link = dir.join("loop");
                symlink(text, &link).unwrap();
                assert!(prepare(&root, 17, 0).is_err(), "{text}");
                assert!(!journal_path(&root).exists());
                assert!(!scratch(&root, 17).exists());
                fs::remove_file(link).unwrap();
            }
        }

        #[test]
        fn changed_link_text_blocks_commit_even_with_the_same_target() {
            let (_dir, root) = image();
            fixture(&root, "codex", "file");
            prepare(&root, 17, 0).unwrap();
            let link = root.join("var/lib/pai-codex/npm/node_modules/.bin/codex");
            fs::remove_file(&link).unwrap();
            symlink(".././file", link).unwrap();
            assert!(commit(&root, 17).is_err());
        }

        #[test]
        fn ordinary_stores_leave_internal_links_out() {
            // The owner's rule (#9961): a link is never the person's data.
            let (_dir, root) = image();
            fixture(&root, "memory", "file");
            assert!(inventory::preflight(&root, &[1; 32]).is_ok());
        }
    }

    #[test]
    fn restore_names_changed_created_and_missing_stores_without_private_details() {
        let (_tmp, root) = image();
        prepare(&root, 17, 0).unwrap();
        pin_graph(&root, 17, "g".repeat(64)).unwrap();
        commit(&root, 17).unwrap();
        let forgotten = root.join("var/lib/pai-memory/everyone/kept.jsonl");
        fs::remove_file(&forgotten).unwrap();
        let voice = root.join("var/lib/pai/voice");
        fs::rename(&voice, root.join("saved-voice")).unwrap();
        for name in ["pai-tasks", "pai-schedule", "private/paiapp-privateperson"] {
            let path = root.join(BASE).join(name);
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("personal-name"), b"secret text").unwrap();
        }
        let message = authorize_restore(&root, 17, false).unwrap_err();
        for expected in [
            "changed var/lib/pai-memory",
            "created var/lib/pai-tasks",
            "created var/lib/pai-schedule",
            "created private app state",
            "missing var/lib/pai/voice",
        ] {
            assert!(message.contains(expected), "{message}");
        }
        for private in [
            "privateperson",
            "personal-name",
            "secret text",
            "kept.jsonl",
            "everyone",
        ] {
            assert!(!message.contains(private));
        }
        assert!(!forgotten.exists());
        assert_eq!(
            fs::read(root.join("var/lib/pai-tasks/personal-name")).unwrap(),
            b"secret text"
        );
        assert!(
            root.join("var/lib/lampos-memory/everyone/kept.jsonl")
                .exists()
        );
        assert!(matches!(
            Journal::load(&root, 17).unwrap().phase,
            Phase::Committed
        ));
    }

    #[test]
    fn dual_forget_never_reseals_or_restores_deleted_records() {
        let (_tmp, root) = image();
        prepare(&root, 17, 0).unwrap();
        pin_graph(&root, 17, "g".repeat(64)).unwrap();
        commit(&root, 17).unwrap();
        let before = fs::read(journal_path(&root)).unwrap();
        let paths = ["lampos-memory", "pai-memory"]
            .map(|prefix| root.join(BASE).join(prefix).join("everyone/kept.jsonl"));
        for path in &paths {
            fs::remove_file(path).unwrap();
        }
        let reason = authorize_restore(&root, 17, false).unwrap_err();
        assert!(reason.contains("backup for var/lib/pai-memory"), "{reason}");
        assert!(reason.contains("changed var/lib/pai-memory"), "{reason}");
        assert_eq!(fs::read(journal_path(&root)).unwrap(), before);
        assert!(paths.iter().all(|path| !path.exists()));
    }

    #[test]
    fn restore_retry_blocks_a_new_store_after_a_cut() {
        let (_tmp, root) = image();
        prepare(&root, 17, 0).unwrap();
        pin_graph(&root, 17, "g".repeat(64)).unwrap();
        commit(&root, 17).unwrap();
        authorize_restore(&root, 17, false).unwrap();
        let cut = withdraw(&root, 17, Some(|| Err("cut".to_owned())));
        assert_eq!(cut.unwrap_err(), "cut");
        let new = root.join("var/lib/pai-schedule");
        fs::create_dir(&new).unwrap();
        fs::write(new.join("reminder"), b"new").unwrap();
        for _ in 0..2 {
            let message = authorize_restore(&root, 17, false).unwrap_err();
            assert!(
                message.contains("created var/lib/pai-schedule"),
                "{message}"
            );
            assert!(withdraw(&root, 17, Some(|| panic!())).is_err());
            assert_eq!(fs::read(new.join("reminder")).unwrap(), b"new");
        }
    }

    #[test]
    fn guest_restore_rechecks_person_proof_and_each_withdrawn_slot_on_replay() {
        let (_tmp, root) = image();
        prepare(&root, 17, 0).unwrap();
        pin_graph(&root, 17, "g".repeat(64)).unwrap();
        commit(&root, 17).unwrap();
        let mut journal = Journal::load(&root, 17).unwrap();
        let saved = std::mem::take(&mut journal.people);
        journal.save(&root).unwrap();
        assert!(authorize_restore(&root, 17, false).is_err());
        assert!(put_back(&root, 17).is_err());
        journal.people = saved;
        journal.save(&root).unwrap();
        authorize_restore(&root, 17, false).unwrap();
        journal.phase = Phase::Withdrawing;
        journal.save(&root).unwrap();
        let index = journal
            .items
            .iter()
            .position(|item| item.new == "var/lib/pai-memory")
            .unwrap();
        let slot = scratch(&root, 17).join(index.to_string());
        publish(&root.join("var/lib/pai-memory"), &slot).unwrap();
        authorize_restore(&root, 17, false).unwrap();
        fs::write(slot.join("extra"), b"changed").unwrap();
        assert!(authorize_restore(&root, 17, false).is_err());
        assert!(withdraw(&root, 17, Some(|| panic!())).is_err());
        assert!(root.join("var/lib/pai-eyes").exists());
        assert!(slot.join("extra").exists());
    }

    #[test]
    fn enough_bytes_but_one_missing_inode_stops_before_the_receipt() {
        let (_dir, root) = image();
        // Memory root, everyone, file, eyes, people.json, voice, mute and file, twice plus four.
        let result = stage_with_space(
            &root,
            17,
            0,
            |_| panic!("copy began"),
            |_| Ok((u64::MAX, 19)),
        );
        assert!(result.unwrap_err().contains("inodes"));
        assert!(!journal_path(&root).exists());
        assert!(!scratch(&root, 17).exists());
        stage_with_space(&root, 17, 0, |_| Ok(()), |_| Ok((u64::MAX, 20))).unwrap();
    }

    #[test]
    fn keeper_and_factory_records_survive_switch_and_withdrawal() {
        let (_dir, root) = image();
        let pairs = [
            (
                "var/lib/lampos-actions/action",
                "var/lib/pai-actions/action",
            ),
            (
                "var/lib/lampos-locks/motor/file",
                "var/lib/pai-locks/motor/file",
            ),
            (
                "var/lib/lampOS/selftest/report",
                "var/lib/pai/selftest/report",
            ),
            (
                "etc/systemd/system/lamp-cmedia-speaker.service.d/zz-factory-speaker.conf",
                "etc/systemd/system/pai-cmedia-speaker.service.d/zz-factory-speaker.conf",
            ),
        ];
        fs::create_dir_all(root.join("etc/systemd/system/pai-cmedia-speaker.service.d")).unwrap();
        for (old, _) in pairs {
            fs::create_dir_all(root.join(old).parent().unwrap()).unwrap();
            fs::write(root.join(old), old).unwrap();
        }
        prepare(&root, 17, 0).unwrap();
        for (old, new) in pairs {
            assert_eq!(fs::read(root.join(new)).unwrap(), old.as_bytes());
            assert_ne!(
                root.join(old).metadata().unwrap().ino(),
                root.join(new).metadata().unwrap().ino()
            );
        }
        put_back(&root, 17).unwrap();
        for (old, new) in pairs {
            assert_eq!(fs::read(root.join(old)).unwrap(), old.as_bytes());
            assert!(!root.join(new).exists());
        }
        // A folder no store names is left where it is, out of the plan.
        fs::create_dir_all(root.join("var/lib/lampOS/settings")).unwrap();
        let plan = inventory::preflight(&root, &[0; 32]).unwrap();
        assert!(plan.paths().all(|(old, _)| !old.ends_with("/settings")));
    }

    #[test]
    fn independent_live_state_and_a_retained_backup() {
        let (_dir, root) = image();
        let old = root.join("var/lib/lampOS/voice/mute/record.json");
        let new = root.join("var/lib/pai/voice/mute/record.json");
        let ino = old.metadata().unwrap().ino();
        prepare(&root, 17, 0).unwrap();
        assert_ne!(new.metadata().unwrap().ino(), ino);
        assert_eq!(old.metadata().unwrap().ino(), ino);
        assert!(commit(&root, 18).is_err());
        commit(&root, 17).unwrap();
        fs::write(&new, b"changed").unwrap();
        assert!(put_back(&root, 17).is_err());
        assert_eq!(fs::read(old).unwrap(), b"choice");
        assert_eq!(fs::read(new).unwrap(), b"changed");
        assert!(
            !fs::read_to_string(journal_path(&root))
                .unwrap()
                .contains("private")
        );
    }

    /// #9961, train 7.3: an old robot profile pair the new OS cannot use
    /// (half there, or another robot's) is left where it is, out of the
    /// move, never a refusal; the build's pair is used instead.
    #[test]
    fn an_unusable_old_robot_pair_is_left_where_it_is() {
        for (facts, words) in [
            (Some("id = \"lamp\"\n"), None),
            (Some("not toml ["), Some("# x\n")),
        ] {
            let (_dir, root) = image();
            let etc = root.join("etc/lampOS");
            fs::create_dir_all(&etc).unwrap();
            for (name, text) in [("robot.toml", facts), ("ROBOT.md", words)] {
                if let Some(text) = text {
                    fs::write(etc.join(name), text).unwrap();
                }
            }
            assert!(!private_stores::robot_pair_usable(&root, "lampOS"));
            prepare(&root, 17, 0).unwrap();
            pin_graph(&root, 17, "graph".into()).unwrap();
            commit(&root, 17).unwrap();
            assert_eq!(
                fs::read(etc.join("robot.toml")).unwrap(),
                facts.unwrap().as_bytes()
            );
            assert!(!root.join("etc/pai/robot.toml").exists());
            let journal = Journal::load(&root, 17).unwrap();
            assert!(
                journal
                    .items
                    .iter()
                    .all(|i| i.old != "etc/lampOS/robot.toml" && i.old != "etc/lampOS/ROBOT.md")
            );
        }
    }

    #[test]
    fn files_dynamic_users_and_mixed_parents_are_reversible() {
        let (_dir, root) = image();
        for dir in [
            "etc/lampOS/body",
            "etc/pai/body",
            "var/lib/private/lampapp-clock",
            "var/lib/lampos-setup",
            "var/lib/pai-setup",
        ] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for path in [
            "etc/lampOS/body/lamp.env",
            "var/lib/private/lampapp-clock/x",
            "var/lib/lampos-setup/done",
            "var/lib/lampos-setup/reset",
        ] {
            fs::write(root.join(path), b"original").unwrap();
        }
        prepare(&root, 17, 0).unwrap();
        let paths = [
            "etc/pai/body/lamp.env",
            "var/lib/private/paiapp-clock/x",
            "var/lib/pai-setup/done",
        ];
        for path in paths {
            assert_eq!(fs::read(root.join(path)).unwrap(), b"original");
        }
        assert!(!root.join("var/lib/pai-setup/reset").exists());
        put_back(&root, 17).unwrap();
        for path in paths {
            assert!(!root.join(path).exists());
        }
        assert!(root.join("var/lib/lampos-setup/reset").exists());
    }

    #[test]
    fn every_cut_before_commit_can_be_reversed_twice() {
        for cut in 1..=6 {
            let (_dir, root) = image();
            let mut count = 0;
            let result = stage(&root, 17, 0, |_| {
                count += 1;
                if count == cut {
                    Err("cut".into())
                } else {
                    Ok(())
                }
            });
            assert_eq!(result.unwrap_err(), "cut");
            put_back(&root, 17).unwrap();
            put_back(&root, 17).unwrap();
            assert_eq!(
                fs::read(root.join("var/lib/lampOS/voice/mute/record.json")).unwrap(),
                b"choice"
            );
            for name in ["pai-memory", "pai-eyes", "pai/voice"] {
                assert!(!root.join(BASE).join(name).exists());
            }
        }
    }

    #[test]
    fn a_change_to_the_verified_copy_blocks_commit_and_the_original_survives() {
        let (_dir, root) = image();
        prepare(&root, 17, 0).unwrap();
        fs::write(root.join("var/lib/pai-memory/everyone/kept.jsonl"), b"").unwrap();
        assert!(commit(&root, 17).is_err());
        put_back(&root, 17).unwrap();
        assert!(
            root.join("var/lib/lampos-memory/everyone/kept.jsonl")
                .metadata()
                .unwrap()
                .len()
                > 0
        );
    }

    /// A lamp the fence caught mid-make: the make's home links into the
    /// Hermes store and refuses the seal. The switch removes the folder
    /// first, as lamp-tasks' own sweep would, and commits.
    #[test]
    fn a_cut_skill_make_is_settled_before_the_seal() {
        let (_dir, root) = image();
        let work = root.join("var/lib/lampos-tasks/harnesses/lamp-tasks/lamp");
        let make = work.join("make-r1/home/.hermes");
        fs::create_dir_all(&make).unwrap();
        std::os::unix::fs::symlink("/var/lib/lampos-hermes/tools", make.join("tools")).unwrap();
        fs::write(work.join("notes"), b"kept").unwrap();
        // The link points into the old OS: left out, never refused (the
        // owner's rule, #9961). The switch still removes the cut make.
        inventory::preflight(&root, &[1; 32]).unwrap();
        // The switch's own version-2 prepare, not this module's v1 writer.
        super::prepare(&root, 17, 0).unwrap();
        commit(&root, 17).unwrap();
        let moved = root.join("var/lib/pai-tasks/harnesses/lamp-tasks/lamp");
        assert!(!moved.join("make-r1").exists());
        assert_eq!(fs::read(moved.join("notes")).unwrap(), b"kept");
    }

    /// lamp-dbda, 18 Dec: old test folders no store names. The check
    /// passes, the move completes, and each folder stays where it was.
    #[test]
    fn an_unclassified_old_folder_is_left_where_it_is_by_the_move() {
        let (_dir, root) = image();
        let left = root.join("var/lib/lampos-x");
        let inner = root.join("var/lib/lampOS/old-test");
        for dir in [&left, &inner] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("notes"), b"as found").unwrap();
        }
        let inodes = [&left, &inner].map(|d| fs::metadata(d).unwrap().ino());
        inventory::preflight(&root, &[1; 32]).unwrap();
        super::prepare(&root, 17, 0).unwrap();
        commit(&root, 17).unwrap();
        assert!(
            root.join("var/lib/pai-memory/everyone/kept.jsonl")
                .is_file()
        );
        for (dir, ino) in [&left, &inner].into_iter().zip(inodes) {
            assert_eq!(fs::metadata(dir).unwrap().ino(), ino);
            assert_eq!(fs::read(dir.join("notes")).unwrap(), b"as found");
        }
        assert!(!root.join("var/lib/pai-x").exists());
        assert!(!root.join("var/lib/pai/old-test").exists());
    }

    /// A first stand cut between its link and its removal leaves
    /// `lamp.env` with a second name, which the seal refuses. Settled, the
    /// seal passes and `lamp.env` keeps its bytes.
    #[test]
    fn a_cut_first_stand_is_settled_before_the_seal() {
        let (_dir, root) = image();
        let body = root.join("etc/lampOS/body");
        fs::create_dir_all(&body).unwrap();
        fs::write(body.join("lamp.env.new"), b"LAMP_STAND=1\n").unwrap();
        fs::hard_link(body.join("lamp.env.new"), body.join("lamp.env")).unwrap();
        // A hard-linked file is sealed as a file (the owner's rule, #9961);
        // settling still takes away the second name.
        inventory::preflight(&root, &[1; 32]).unwrap();
        scratch::settle(&root, false).unwrap();
        inventory::preflight(&root, &[1; 32]).unwrap();
        assert_eq!(fs::read(body.join("lamp.env")).unwrap(), b"LAMP_STAND=1\n");
    }

    #[test]
    fn retry_reads_the_current_original_instead_of_promoting_a_stale_copy() {
        let (_dir, root) = image();
        prepare(&root, 17, 0).unwrap();
        put_back(&root, 17).unwrap();
        fs::write(
            root.join("var/lib/lampOS/voice/mute/record.json"),
            b"updated",
        )
        .unwrap();
        prepare(&root, 17, 0).unwrap();
        assert_eq!(
            fs::read(root.join("var/lib/pai/voice/mute/record.json")).unwrap(),
            b"updated"
        );
        commit(&root, 17).unwrap();
    }

    #[test]
    fn insufficient_room_never_opens_a_transaction() {
        let (_dir, root) = image();
        assert!(prepare(&root, 17, u64::MAX / 2).is_err());
        assert!(!journal_path(&root).exists());
        assert!(!scratch(&root, 17).exists());
    }
}
