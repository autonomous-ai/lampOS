//! One authoritative store per pair. Replay uses the durable direction and
//! inode, never a cursor that could lag a completed rename.
use super::*;
use crate::private_stores::{self, candidates, present, valid_pair};
use std::collections::{BTreeMap, BTreeSet};

type Identity = (u64, u64);
const BAD: &str = "move journal and private roots disagree";
const HERMES: &str = "var/lib/lampos-hermes";

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    absent: BTreeSet<String>,
    parents: BTreeMap<String, Identity>,
    links: move_links::Links,
    // Engine stores' own absolute links, by original store. Written only
    // when a store has some, so other journals keep their exact form.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    engine_links: BTreeMap<String, move_links::Links>,
    // On a return: absolute links the runtimes spelled with the renamed
    // root after the switch, by original store. Written only when a store
    // has some.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    back_links: BTreeMap<String, move_links::Links>,
    // Keep the original spelling of DynamicUser aliases, not another tree.
    aliases: BTreeMap<String, String>,
}

impl Plan {
    // The journaled link rewrites for one store: always Hermes's own,
    // otherwise only an engine store that had absolute links of its own.
    fn links_for(&self, old: &str) -> Option<&move_links::Links> {
        if old == HERMES {
            Some(&self.links)
        } else {
            self.engine_links.get(old)
        }
    }

    pub(super) fn valid(&self, j: &Journal) -> bool {
        if j.retired() {
            return self.absent.is_empty()
                && self.parents.is_empty()
                && self.aliases.is_empty()
                && self.links == move_links::Links::default()
                && self.engine_links.is_empty()
                && self.back_links.is_empty()
                && j.accounts.is_none()
                && j.legacy_parents.is_empty();
        }
        j.secret != [0; 32]
            && j.legacy_parents.iter().all(|(name, key)| {
                matches!(
                    j.phase,
                    Phase::Restoring | Phase::Withdrawing | Phase::Reversed
                ) && reverse::parent_mode(name).is_ok()
                    && j.items.iter().any(|i| Path::new(&i.old).starts_with(name))
                    && (*key != (0, 0) || j.phase == Phase::Restoring)
                    && self.parents.get(name).is_none_or(|pin| pin == key)
            })
            && matches!(
                j.phase,
                Phase::Moving
                    | Phase::Verified
                    | Phase::Committed
                    | Phase::Reversing
                    | Phase::Restoring
                    | Phase::Withdrawing
                    | Phase::Reversed
            )
            && j.items.windows(2).all(|w| w[0].old < w[1].old)
            && j.items.iter().all(|i| {
                valid_pair(&i.old, &i.new)
                    && i.staged.is_none()
                    && !self.absent.contains(&i.old)
                    && [&i.old, &i.new].iter().all(|name| {
                        Path::new(name)
                            .parent()
                            .and_then(Path::to_str)
                            .is_some_and(|p| self.parents.contains_key(p))
                    })
            })
            && self
                .absent
                .iter()
                .all(|old| private_stores::renamed_path(old).is_some())
            && self.aliases.iter().all(|(old, target)| {
                old.starts_with("var/lib/private/lampapp-")
                    && j.items.iter().any(|i| i.old == *old)
                    && alias_ok(old, target)
            })
            && self.engine_links.iter().all(|(old, links)| {
                matches!(copy::store(old), copy::Store::Engine)
                    && j.items.iter().any(|i| i.old == *old)
                    && *links != move_links::Links::default()
            })
            && (self.back_links.is_empty()
                || matches!(
                    j.phase,
                    Phase::Restoring | Phase::Withdrawing | Phase::Reversed
                ))
            && self.back_links.iter().all(|(old, links)| {
                matches!(copy::store(old), copy::Store::Engine | copy::Store::Hermes)
                    && j.items.iter().any(|i| i.old == *old)
                    && *links != move_links::Links::default()
            })
    }
}

fn plan(j: &Journal) -> Result<&Plan, String> {
    j.moves.as_ref().ok_or_else(|| BAD.into())
}

fn space(root: &Path, reserve: u64) -> Result<(), String> {
    let fs = unix::statvfs(root.join(BASE)).map_err(|_| BAD)?;
    if fs.f_bavail.saturating_mul(fs.f_frsize) < reserve.checked_add(MAX_RECORD * 2).ok_or(BAD)?
        || fs.f_favail < 4
    {
        return Err("insufficient migration metadata space".into());
    }
    Ok(())
}

pub(super) fn preflight(root: &Path, j: &Journal) -> Result<(), String> {
    if j.phase != Phase::Committed || j.graph.is_none() {
        return Err(BAD.into());
    }
    space(root, 0)
}

fn pairs(root: &Path) -> Result<BTreeSet<(String, String)>, String> {
    let mut pairs: BTreeSet<_> = candidates(root, false)?.into_iter().collect();
    pairs.extend(candidates(root, true)?);
    // A service manager can leave just a dangling public alias. Include
    // both namespaces even after the private directory has disappeared.
    for entry in fs::read_dir(root.join(BASE)).map_err(|_| BAD)? {
        let name = entry.map_err(|_| BAD)?.file_name();
        let bytes = name.as_encoded_bytes();
        if let Some(suffix) = bytes
            .strip_prefix(b"lampapp-")
            .or_else(|| bytes.strip_prefix(b"paiapp-"))
        {
            let suffix = std::str::from_utf8(suffix).map_err(|_| BAD)?;
            let old = format!("var/lib/private/lampapp-{suffix}");
            let new = private_stores::renamed_path(&old).ok_or(BAD)?;
            pairs.insert((old, new));
        }
    }
    Ok(pairs)
}

// Also catch bind mounts which share a device number. The paths in the
// fixed catalog and validated app names have no mountinfo escape bytes.
pub(in crate::migration) fn mounts(root: &Path) -> Result<Vec<PathBuf>, String> {
    #[cfg(target_os = "linux")]
    {
        let table = fs::read_to_string("/proc/self/mountinfo").map_err(|_| BAD)?;
        let mut paths = vec![];
        for row in table.lines() {
            let name = row.split_ascii_whitespace().nth(4).ok_or(BAD)?;
            let path = PathBuf::from(
                name.replace("\\040", " ")
                    .replace("\\011", "\t")
                    .replace("\\012", "\n")
                    .replace("\\134", "\\"),
            );
            if path.starts_with(root) {
                paths.push(path)
            }
        }
        Ok(paths)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = root;
        Ok(vec![])
    }
}

fn same_mount(paths: &[PathBuf], left: &Path, right: &Path) -> bool {
    paths.iter().all(|p| {
        !p.starts_with(left) && !p.starts_with(right) && left.starts_with(p) == right.starts_with(p)
    })
}

fn alias_ok(store: &str, target: &str) -> bool {
    target == format!("/{store}") || store.strip_prefix("var/lib/") == Some(target)
}

fn alias(root: &Path, store: &str) -> Result<Option<String>, String> {
    let Some(name) = store.strip_prefix("var/lib/private/") else {
        return Ok(None);
    };
    match fs::read_link(root.join(BASE).join(name)) {
        Ok(path) => {
            let target = path.to_str().ok_or(BAD)?;
            if !alias_ok(store, target) {
                return Err(BAD.into());
            }
            Ok(Some(target.to_owned()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => Err(BAD.into()),
    }
}

fn vacant(root: &Path, old: &str, new: &str) -> Result<bool, String> {
    Ok(!present(&root.join(old))?
        && !present(&root.join(new))?
        && alias(root, old)?.is_none()
        && alias(root, new)?.is_none())
}

fn reconcile_alias(root: &Path, store: &str, wanted: Option<&String>) -> Result<(), String> {
    let Some(name) = store.strip_prefix("var/lib/private/") else {
        return Ok(());
    };
    let path = root.join(BASE).join(name);
    let found = alias(root, store)?;
    match (found.as_ref(), wanted) {
        (None, Some(target)) if alias_ok(store, target) => {
            std::os::unix::fs::symlink(target, &path).map_err(|_| BAD)?
        }
        (Some(_), None) => fs::remove_file(&path).map_err(|_| BAD)?,
        (a, b) if a == b => {}
        _ => return Err(BAD.into()),
    }
    records::sync_parent(&path).map_err(|_| BAD.into())
}

// Reuse the existing approved parent list. Only empty parents may be
// created here. Stage and pin their identities before publication.
fn parents(root: &Path, j: &mut Journal, paths: &[(String, String)]) -> Result<(), String> {
    let volume = id(&root.join(BASE))?.ok_or(BAD)?.0;
    for (old, _) in paths {
        j.plan_parents(root, old, volume)?;
    }
    Ok(())
}

fn stage_parents(
    root: &Path,
    j: &mut Journal,
    cut: &mut impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    if !j.legacy_parents.values().any(|key| *key == (0, 0)) {
        return Ok(());
    }
    for i in &j.items {
        let path = rooted(root, &i.new)?;
        if id(&path)? != Some(i.original) {
            return Err(BAD.into());
        }
    }
    use std::os::unix::fs::PermissionsExt;
    let scratch = scratch(root, j.sequence);
    if id(&scratch)?.is_none() {
        records::create_folder(&scratch, 0o700).map_err(|_| BAD)?;
    }
    let meta = fs::symlink_metadata(&scratch).map_err(|_| BAD)?;
    if !meta.is_dir()
        || meta.uid() != fs::metadata(root).map_err(|_| BAD)?.uid()
        || meta.mode() & 0o077 != 0
    {
        return Err(BAD.into());
    }
    records::sync_parent(&scratch).map_err(|_| BAD)?;
    for (n, (name, identity)) in j.legacy_parents.iter_mut().enumerate() {
        let slot = scratch.join(format!("parent-{n}"));
        let mode = reverse::parent_mode(name)?;
        if id(&slot)?.is_none() {
            records::create_folder(&slot, 0o700).map_err(|_| BAD)?;
        }
        let m = fs::symlink_metadata(&slot).map_err(|_| BAD)?;
        if !m.is_dir()
            || m.uid() != meta.uid()
            || m.dev() != meta.dev()
            || fs::read_dir(&slot).map_err(|_| BAD)?.next().is_some()
        {
            return Err(BAD.into());
        }
        fs::set_permissions(&slot, fs::Permissions::from_mode(mode)).map_err(|_| BAD)?;
        records::sync_folder(&slot).map_err(|_| BAD)?;
        cut("parent-slot")?;
        *identity = id(&slot)?.ok_or(BAD)?;
    }
    records::sync_folder(&scratch).map_err(|_| BAD)?;
    for (parent, key) in &mut j.moves.as_mut().ok_or(BAD)?.parents {
        if let Some(identity) = j.legacy_parents.get(parent) {
            *key = *identity;
        }
    }
    j.save(root)
}

fn pin(root: &Path, j: &mut Journal, returning: bool) -> Result<(), String> {
    // A move renames each store in place, which cannot change a file's
    // bytes: no store's contents are walked or sealed (the owner's rule,
    // #9961). Each store's inode says which side it is on.
    let live = if returning {
        private_stores::Plan::layout(root, true, &j.secret)?
    } else {
        inventory::preflight_layout(root, &j.secret)?
    };
    let paths: Vec<_> = live
        .paths()
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .collect();
    if returning {
        if !private_stores::remaining_originals(root)?.is_empty() {
            return Err(BAD.into());
        }
        parents(root, j, &paths)?;
    }
    let prev = plan(j)?;
    let mut next = Plan::default();
    let mut items = vec![];
    let mounts = mounts(root)?;
    let mut all = pairs(root)?;
    all.extend(j.items.iter().map(|i| (i.old.clone(), i.new.clone())));
    for (old, new) in all {
        if !paths.iter().any(|(a, _)| a == &old) {
            if !vacant(root, &old, &new)? {
                return Err(BAD.into());
            }
            next.absent.insert(old);
            continue;
        }
        let source = if returning { &new } else { &old };
        let path = rooted(root, source)?;
        let original = id(&path)?.ok_or(BAD)?;
        if !same_mount(&mounts, &root.join(&old), &root.join(&new)) {
            return Err(BAD.into());
        }
        for name in [&old, &new] {
            let parent = Path::new(name).parent().and_then(Path::to_str).ok_or(BAD)?;
            let key = if let Some(key) = j.legacy_parents.get(parent) {
                *key
            } else {
                let leaf = rooted(root, name)?;
                id(leaf.parent().ok_or(BAD)?)?.ok_or(BAD)?
            };
            if (key != (0, 0) && key.0 != original.0)
                || prev
                    .parents
                    .get(parent)
                    .is_some_and(|expected| *expected != key)
            {
                return Err(BAD.into());
            }
            next.parents.insert(parent.into(), key);
        }
        if old == HERMES {
            next.links = if returning {
                prev.links.current(&path, &old)?
            } else {
                move_links::Links::plan(&path, &old)?
            };
        } else if matches!(copy::store(&old), copy::Store::Engine) {
            let links = if returning {
                prev.engine_links
                    .get(&old)
                    .map(|links| links.current(&path, &old))
                    .transpose()?
            } else {
                Some(move_links::Links::plan(&path, &old)?)
            };
            if let Some(links) = links.filter(|l| *l != move_links::Links::default()) {
                next.engine_links.insert(old.clone(), links);
            }
        }
        if returning && matches!(copy::store(&old), copy::Store::Engine | copy::Store::Hermes) {
            let back = move_links::Links::plan_back(&path, &old)?;
            if back != move_links::Links::default() {
                next.back_links.insert(old.clone(), back);
            }
        }
        if let Some(text) = alias(root, &old)? {
            if returning {
                return Err(BAD.into());
            }
            next.aliases.insert(old.clone(), text);
        }
        if returning {
            if let Some(text) = prev.aliases.get(&old) {
                next.aliases.insert(old.clone(), text.clone());
            }
            alias(root, &new)?;
        } else if alias(root, &new)?.is_some() {
            return Err(BAD.into());
        }
        // Only the robot's profile keeps a seal: one file, read by the held
        // return to tell the updater's translated profile from the original
        // (`held_stores::restored_profile`). No store is walked.
        let seal = if old == PROFILE {
            copy::seal_of(&old, &path, &j.secret)?
        } else {
            crate::migration::scope::UNCHECKED.into()
        };
        items.push(Item {
            old,
            new,
            original,
            seal,
            staged: None,
        });
    }
    j.people = people_at(root, !returning, &j.secret)?;
    j.items = items;
    j.moves = Some(next);
    if !j.matches(&live) || !j.format_ok() {
        return Err(BAD.into());
    }
    Ok(())
}

const PROFILE: &str = "etc/lampOS/robot.toml";

fn location(root: &Path, p: &Plan, item: &Item) -> Result<bool, String> {
    for name in [&item.old, &item.new] {
        let path = rooted(root, name)?;
        let parent = path.parent().ok_or(BAD)?;
        if id(parent)?.as_ref()
            != Some(
                p.parents
                    .get(
                        parent
                            .strip_prefix(root)
                            .map_err(|_| BAD)?
                            .to_str()
                            .ok_or(BAD)?,
                    )
                    .ok_or(BAD)?,
            )
        {
            return Err(BAD.into());
        }
    }
    // The pointer a move leaves at the old name is not the store.
    let old = if private_stores::is_pointer(root, &item.old, &item.new) {
        None
    } else {
        id(&root.join(&item.old))?
    };
    match (old, id(&root.join(&item.new))?) {
        (Some(found), None) if found == item.original => Ok(false),
        (None, Some(found)) if found == item.original => Ok(true),
        _ => Err(BAD.into()),
    }
}

fn check_slots(root: &Path, j: &Journal) -> Result<(), String> {
    let p = plan(j)?;
    for (old, new) in pairs(root)? {
        if !j.items.iter().any(|i| i.old == old)
            && (!p.absent.contains(&old) || !vacant(root, &old, &new)?)
        {
            return Err(BAD.into());
        }
    }
    let mounts = mounts(root)?;
    for item in &j.items {
        if !same_mount(&mounts, &root.join(&item.old), &root.join(&item.new)) {
            return Err(BAD.into());
        }
        // Which side the store is on, by its inode. Its contents are never
        // walked: a rename cannot change them.
        location(root, p, item)?;
    }
    Ok(())
}

// A moved folder leaves its old name as a link to the new one (#9961), so
// paths written as text in the person's files keep working. Nothing inside
// a store is edited for it. Made after the rename, taken before the return.
// A single settings file gets one too (the Lead's rule, #9961: every old
// name points at the new one); each reader of an old name reads this exact
// link as the file moved, and any other link stays a refusal.
fn point(root: &Path, i: &Item) -> Result<(), String> {
    let Some(text) = private_stores::pointer_text(&i.old, &i.new) else {
        return Ok(());
    };
    let old = root.join(&i.old);
    if private_stores::is_pointer(root, &i.old, &i.new)
        || !fs::symlink_metadata(root.join(&i.new)).is_ok_and(|m| m.is_dir() || m.is_file())
    {
        return Ok(());
    }
    std::os::unix::fs::symlink(&text, &old)
        .and_then(|()| records::sync_parent(&old))
        .map_err(|_| BAD.into())
}

fn unpoint(root: &Path, i: &Item) -> Result<(), String> {
    if private_stores::is_pointer(root, &i.old, &i.new) {
        let old = root.join(&i.old);
        fs::remove_file(&old)
            .and_then(|()| records::sync_parent(&old))
            .map_err(|_| BAD)?;
    }
    Ok(())
}

fn drive_one(
    root: &Path,
    j: &Journal,
    i: &Item,
    forward: bool,
    cut: &mut impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let p = plan(j)?;
    if !forward {
        unpoint(root, i)?;
    }
    let new = location(root, p, i)?;
    let old_path = root.join(&i.old);
    let new_path = root.join(&i.new);
    let (src, dst) = if forward {
        (&old_path, &new_path)
    } else {
        (&new_path, &old_path)
    };
    let links = p.links_for(&i.old);
    let back = p.back_links.get(&i.old);
    if !new && let Some(links) = links {
        links.apply(&old_path, &i.old, forward, cut)?;
    }
    if new
        && !forward
        && let Some(back) = back
    {
        back.apply_back(&new_path, &i.old, cut)?;
    }
    if new != forward {
        if let Some(links) = links {
            links.verify(src, &i.old, true)?;
        }
        cut("before-rename")?;
        publish_with(src, dst, cut)?;
    } else {
        // The earlier rename may have returned before either parent sync.
        records::sync_parent(dst)
            .and_then(|()| records::sync_parent(src))
            .map_err(|_| BAD)?;
    }
    if let Some(links) = links {
        if !forward && new {
            links.apply(dst, &i.old, false, cut)?;
        }
        links.verify(dst, &i.old, forward)?;
    }
    if !forward && let Some(back) = back {
        back.verify_back(dst, &i.old)?;
    }
    reconcile_alias(root, &i.new, None)?;
    reconcile_alias(
        root,
        &i.old,
        if forward { None } else { p.aliases.get(&i.old) },
    )?;
    if location(root, p, i)? != forward {
        return Err(BAD.into());
    }
    if forward {
        point(root, i)?;
    }
    cut("moved")
}

pub(super) fn verify(root: &Path, j: &Journal, forward: bool) -> Result<(), String> {
    check_slots(root, j)?;
    let p = plan(j)?;
    for i in &j.items {
        if location(root, p, i)? != forward {
            return Err(BAD.into());
        }
        let path = root.join(if forward { &i.new } else { &i.old });
        if let Some(links) = p.links_for(&i.old) {
            links.verify(&path, &i.old, forward)?;
        }
        if let Some(back) = p.back_links.get(&i.old) {
            back.verify_back(&path, &i.old)?;
        }
    }
    let live = private_stores::Plan::layout(root, forward, &j.secret)?;
    if !j.matches(&live) || people_at(root, !forward, &j.secret)? != j.people {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn start(
    root: &Path,
    sequence: u64,
    reserve: u64,
    cut: &mut impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    if sequence == 0 || !root.is_absolute() {
        return Err(BAD.into());
    }
    before_copy(root, sequence)?;
    space(root, reserve)?;
    let mut secret = [0; 32];
    SystemRandom::new().fill(&mut secret).map_err(|_| BAD)?;
    let mut j = Journal {
        version: 2,
        sequence,
        phase: Phase::Moving,
        graph: None,
        accounts: None,
        secret,
        people: people::Proof::default(),
        items: vec![],
        moves: Some(Plan::default()),
        prior: None,
        legacy_parents: Default::default(),
    };
    scratch::settle(root, false)?;
    pin(root, &mut j, false)?;
    j.save(root)?;
    cut("planned")?;
    check_slots(root, &j)?;
    for item in &j.items {
        drive_one(root, &j, item, true, cut)?;
    }
    verify(root, &j, true)?;
    j.phase = Phase::Verified;
    j.save(root)
}

pub(super) fn authorize(
    root: &Path,
    mut j: Journal,
    cut: &mut impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    verify_accounts(root, &j, false)?;
    // A link whose store is gone (an app deleted after the move) reaches
    // nothing and goes now. Every other old-name link stays until its own
    // store's rename back (`drive_one`): a check refused here leaves the
    // running new OS whole, its launchers still reaching their stores (#9961).
    for i in &j.items {
        if fs::symlink_metadata(root.join(&i.new))
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            unpoint(root, i)?;
        }
    }
    match j.phase {
        Phase::Committed => {
            space(root, 0)?;
            j.phase = Phase::Restoring;
            if id(&scratch(root, j.sequence))?.is_some() {
                return Err(BAD.into());
            }
            scratch::settle(root, true)?;
            pin(root, &mut j, true)?;
            j.save(root)?;
        }
        Phase::Restoring | Phase::Withdrawing => {}
        _ => return Err(BAD.into()),
    }
    stage_parents(root, &mut j, cut)?;
    j.publish_parents(root, &scratch(root, j.sequence), cut)?;
    check_slots(root, &j)
}

pub(super) fn undo(
    root: &Path,
    mut j: Journal,
    restore: Option<impl FnOnce() -> Result<(), String>>,
    cut: &mut impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    if restore.is_some() {
        verify_accounts(root, &j, true)?;
        j.phase = Phase::Withdrawing;
    } else {
        if j.accounts.is_some() && j.phase == Phase::Verified {
            accounts(root, j.sequence, false, false)?;
        }
        j.phase = Phase::Reversing;
    }
    j.save(root)?;
    cut("return-plan")?;
    check_slots(root, &j)?;
    for item in j.items.iter().rev() {
        drive_one(root, &j, item, false, cut)?;
    }
    verify(root, &j, false)?;
    if let Some(restore) = restore {
        move_links::verify_readers(root)?;
        restore()?;
    }
    j.phase = Phase::Reversed;
    j.save(root)
}

// Keep suspect roots behind the hold. Only proven unchanged stores may
// return under legacy names when a complete current inventory is impossible.
pub(super) fn isolate(root: &Path, j: &Journal) -> Result<Vec<String>, String> {
    let mut held = BTreeSet::new();
    // A held store is never reachable from the old OS through its old-name
    // link (#9961): every link goes first.
    for i in &j.items {
        if unpoint(root, i).is_err() {
            held.insert(i.old.clone());
        }
    }
    let mut all = pairs(root)?;
    all.extend(j.items.iter().map(|i| (i.old.clone(), i.new.clone())));
    let mounts = mounts(root)?;
    for (old, new) in all {
        if let Some(i) = j.items.iter().find(|i| i.old == old) {
            if !same_mount(&mounts, &root.join(&old), &root.join(&new))
                || drive_one(root, j, i, false, &mut |_| Ok(())).is_err()
                || move_links::verify_snapshot(root, &old).is_err()
            {
                held.insert(old);
            }
        } else if !matches!(vacant(root, &old, &new), Ok(true)) {
            held.insert(old);
        }
    }
    if held.contains("var/lib/lampos-memory")
        || held.contains("var/lib/lampos-eyes")
        || !people_at(root, true, &j.secret).is_ok_and(|proof| proof == j.people)
    {
        held.insert("var/lib/lampos-memory".into());
        held.insert("var/lib/lampos-eyes".into());
    }
    Ok(held.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::super::tests::image;
    use super::*;

    #[test]
    fn every_rename_cut_preserves_one_inode_and_replays_twice() {
        for point in [
            "planned",
            "before-rename",
            "renamed",
            "destination-synced",
            "source-synced",
            "moved",
            "return-plan",
        ] {
            for reverse in [false, true] {
                if (point == "planned" && reverse) || (point == "return-plan" && !reverse) {
                    continue;
                }
                // The fixture has three roots. Exercise the first, middle
                // and final rename in each direction, including mixed layouts.
                let count = if matches!(point, "planned" | "return-plan") {
                    1
                } else {
                    3
                };
                for occurrence in 1..=count {
                    let (_tmp, root) = image();
                    let mut seen = 0;
                    let mut stop = |step: &str| {
                        if step != point {
                            return Ok(());
                        }
                        seen += 1;
                        if seen == occurrence {
                            Err("cut".into())
                        } else {
                            Ok(())
                        }
                    };
                    let err = if reverse {
                        prepare(&root, 17, 0).unwrap();
                        undo(
                            &root,
                            Journal::load(&root, 17).unwrap(),
                            None::<fn() -> Result<(), String>>,
                            &mut stop,
                        )
                    } else {
                        start(&root, 17, 0, &mut stop)
                    };
                    assert_eq!(err.unwrap_err(), "cut", "{point} occurrence {occurrence}");
                    let j = Journal::load(&root, 17).unwrap();
                    assert_eq!(j.items.len(), 3);
                    assert!(!scratch(&root, 17).exists());
                    check_slots(&root, &j).unwrap();
                    put_back(&root, 17).unwrap();
                    put_back(&root, 17).unwrap();
                    verify(&root, &j, false).unwrap();
                }
            }
        }
    }

    #[test]
    fn installed_keeper_writes_and_forgets_across_a_populated_return() {
        let (_tmp, root) = image();
        let kept = root.join("var/lib/lamp-journal");
        fs::create_dir_all(kept.join("setup")).unwrap();
        let original = id(&kept).unwrap();
        let log = kept.join("setup/old.journal");
        fs::write(&log, "old").unwrap();
        prepare(&root, 17, 0).unwrap();
        pin_graph(&root, 17, "graph".into()).unwrap();
        commit(&root, 17).unwrap();
        assert!(isolation_required(&root, 17));
        assert_eq!(id(&kept).unwrap(), original);
        assert!(!root.join("var/lib/pai-journal").exists());
        fs::remove_file(&log).unwrap();
        fs::write(kept.join(".forgotten-boot"), "boot").unwrap();
        fs::write(kept.join("setup/.forgotten"), "").unwrap();
        reverse::run(&root, 17, false, |_| Ok(())).unwrap();
        assert!(!isolation_required(&root, 17));
        authorize_restore(&root, 17, false).unwrap();
        withdraw(&root, 17, Some(|| Ok(()))).unwrap();
        retire::withdrawn(&root, 17).unwrap();
        assert_eq!(id(&kept).unwrap(), original);
        assert!(!root.join("var/lib/pai-journal").exists());
        assert!(!log.exists());
        assert_eq!(fs::read(kept.join(".forgotten-boot")).unwrap(), b"boot");
        assert!(kept.join("setup/.forgotten").is_file());
    }

    /// lamp-dbda, 18 Dec: Hermes's launcher names its old home as text, so
    /// the gateway exited 127 after the move. Each moved folder leaves its
    /// old name as a link to its new one; a return takes the links away
    /// before renaming back. Nothing inside a store is edited.
    #[test]
    fn a_moved_store_leaves_its_old_name_pointing_at_it_until_a_return() {
        let (_tmp, root) = image();
        let launcher = "var/lib/lampos-memory/everyone/kept.jsonl";
        let before = fs::read(root.join(launcher)).unwrap();
        let app = root.join("var/lib/private/lampapp-clock");
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join("state"), b"app").unwrap();
        for dir in ["etc/lampOS/body", "etc/pai/body"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        fs::write(root.join("etc/lampOS/body/lamp.env"), b"ZONE=1\n").unwrap();
        prepare(&root, 17, 0).unwrap();
        let pointers = [
            ("var/lib/lampos-memory", "pai-memory"),
            ("var/lib/lampOS/voice", "../pai/voice"),
            ("var/lib/private/lampapp-clock", "paiapp-clock"),
            ("etc/lampOS/body/lamp.env", "../../pai/body/lamp.env"),
        ];
        for (old, text) in pointers {
            let link = root.join(old);
            assert!(link.symlink_metadata().unwrap().is_symlink(), "{old}");
            assert_eq!(fs::read_link(&link).unwrap(), Path::new(text));
        }
        // A path written as text before the move reaches the moved store.
        assert_eq!(fs::read(root.join(launcher)).unwrap(), before);
        assert_eq!(fs::read(app.join("state")).unwrap(), b"app");
        assert_eq!(
            fs::read(root.join("etc/pai/body/lamp.env")).unwrap(),
            b"ZONE=1\n"
        );
        pin_graph(&root, 17, "graph".into()).unwrap();
        commit(&root, 17).unwrap();
        commit(&root, 17).unwrap();
        assert!(
            private_stores::remaining_originals(&root)
                .unwrap()
                .is_empty()
        );
        // A return refused before it starts keeps every link: the new OS
        // runs on with its launchers' old paths.
        fs::create_dir(scratch(&root, 17)).unwrap();
        assert!(authorize_restore(&root, 17, false).is_err());
        for (old, text) in pointers {
            assert_eq!(fs::read_link(root.join(old)).unwrap(), Path::new(text));
        }
        fs::remove_dir(scratch(&root, 17)).unwrap();
        reverse::run(&root, 17, false, |_| Ok(())).unwrap();
        authorize_restore(&root, 17, false).unwrap();
        withdraw(&root, 17, Some(|| Ok(()))).unwrap();
        for (old, _) in pointers {
            assert!(
                !root.join(old).symlink_metadata().unwrap().is_symlink(),
                "{old}"
            );
        }
        assert_eq!(fs::read(app.join("state")).unwrap(), b"app");
        assert_eq!(
            fs::read(root.join("etc/lampOS/body/lamp.env")).unwrap(),
            b"ZONE=1\n"
        );
        assert_eq!(fs::read(root.join(launcher)).unwrap(), before);
        assert!(!root.join("var/lib/pai-memory").exists());
        assert!(!root.join("var/lib/pai/voice").exists());
    }

    #[test]
    fn refuses_both_neither_and_substituted_roots() {
        for mode in ["both", "neither", "substituted", "parent"] {
            let (_tmp, root) = image();
            prepare(&root, 17, 0).unwrap();
            let new = root.join("var/lib/pai/voice");
            match mode {
                "both" => {
                    // A real folder where the move's pointer was.
                    let old = root.join("var/lib/lampOS/voice");
                    fs::remove_file(&old).unwrap();
                    fs::create_dir(old).unwrap();
                }
                "parent" => {
                    fs::rename(root.join("var/lib/pai"), root.join("saved")).unwrap();
                    fs::create_dir(root.join("var/lib/pai")).unwrap();
                    fs::rename(root.join("saved/voice"), &new).unwrap();
                }
                _ => {
                    fs::rename(&new, root.join("saved")).unwrap();
                    if mode == "substituted" {
                        fs::create_dir(&new).unwrap();
                    }
                }
            }
            assert!(put_back(&root, 17).is_err());
            assert!(root.join("var/lib/pai-memory").exists());
        }
    }

    #[test]
    fn committed_engine_three_names_return_as_one_inode() {
        let (_tmp, root) = image();
        let old = root.join("var/lib/lampos-tasks");
        let new = root.join("var/lib/pai-tasks");
        // 21666 on both baselines: one name at admission, then one inode
        // with three names at depths 5, 6 and 7 in one Engine root.
        let names = ["a/b/c/d/item", "a/b/c/d/e/second", "a/b/c/d/e/f/third"];
        fs::create_dir_all(old.join("a/b/c/d/e/f")).unwrap();
        fs::write(old.join(names[0]), b"live").unwrap();
        let original = id(&old.join(names[0])).unwrap().unwrap();
        prepare(&root, 17, 0).unwrap();
        pin_graph(&root, 17, "graph".into()).unwrap();
        commit(&root, 17).unwrap();
        let file = new.join(names[0]);
        assert_eq!(id(&file).unwrap(), Some(original));
        for name in &names[1..] {
            fs::hard_link(&file, new.join(name)).unwrap();
        }
        // No seal on a move by rename (the owner's rule, #9961): names
        // added after the switch go back with their store, one inode.
        reverse::run(&root, 17, false, |_| Ok(())).unwrap();
        authorize_restore(&root, 17, false).unwrap();
        withdraw(&root, 17, Some(|| Ok(()))).unwrap();
        assert!(!new.exists());
        for name in names {
            assert_eq!(id(&old.join(name)).unwrap(), Some(original));
            assert_eq!(fs::read(old.join(name)).unwrap(), b"live");
        }
    }

    #[test]
    fn undo_pins_current_writes_and_deletions_before_parent_publication() {
        let (_tmp, root) = image();
        prepare(&root, 17, 0).unwrap();
        pin_graph(&root, 17, "graph".into()).unwrap();
        commit(&root, 17).unwrap();
        fs::remove_file(root.join("var/lib/pai-memory/everyone/kept.jsonl")).unwrap();
        fs::create_dir_all(root.join("etc/pai/setup")).unwrap();
        let new = root.join("etc/pai/setup/display-name");
        fs::write(&new, b"new").unwrap();
        let identity = id(&new).unwrap();
        assert!(put_back(&root, 17).is_err());
        assert_eq!(
            reverse::run(&root, 17, false, |point| if point == "parent-slot" {
                Err("cut".into())
            } else {
                Ok(())
            })
            .unwrap_err(),
            "cut"
        );
        authorize_restore(&root, 17, false).unwrap();
        withdraw(&root, 17, Some(|| Ok(()))).unwrap();
        assert_eq!(
            id(&root.join("etc/lampOS/setup/display-name")).unwrap(),
            identity
        );
        assert!(
            !root
                .join("var/lib/lampos-memory/everyone/kept.jsonl")
                .exists()
        );
        retire::withdrawn(&root, 17).unwrap();
        assert!(!scratch(&root, 17).exists());
    }

    #[test]
    fn rejects_mixed_versions_and_an_edit_after_return_plan() {
        let (_tmp, root) = image();
        prepare(&root, 17, 0).unwrap();
        pin_graph(&root, 17, "graph".into()).unwrap();
        commit(&root, 17).unwrap();
        reverse::run(&root, 17, false, |_| Ok(())).unwrap();
        let mut j = Journal::load(&root, 17).unwrap();
        for version in [1, 3] {
            j.version = version;
            j.save(&root).unwrap();
            assert!(Journal::load(&root, 17).is_err());
        }
        j.version = 2;
        j.save(&root).unwrap();
        // An edit after the return plan goes back with its store: a rename
        // carries the person's bytes as they are (the owner's rule, #9961).
        fs::write(root.join("var/lib/pai/voice/changed"), b"after").unwrap();
        authorize_restore(&root, 17, false).unwrap();
        assert_eq!(
            fs::read(root.join("var/lib/pai/voice/changed")).unwrap(),
            b"after"
        );
    }

    #[test]
    fn dynamic_alias_and_hermes_links_survive_the_same_round_trip() {
        use std::os::unix::fs::symlink;
        let (_tmp, root) = image();
        let base = root.join(BASE);
        let old = base.join("lampos-hermes");
        fs::create_dir_all(old.join("bin")).unwrap();
        fs::write(old.join("pkg"), b"tool").unwrap();
        symlink("/var/lib/lampos-hermes/pkg", old.join("bin/tool")).unwrap();
        fs::create_dir_all(base.join("private/lampapp-demo")).unwrap();
        symlink("private/lampapp-demo", base.join("lampapp-demo")).unwrap();
        prepare(&root, 17, 0).unwrap();
        assert!(!base.join("lampapp-demo").is_symlink());
        assert!(base.join("pai-hermes/bin/tool").is_file());
        pin_graph(&root, 17, "graph".into()).unwrap();
        commit(&root, 17).unwrap();
        symlink("private/paiapp-demo", base.join("paiapp-demo")).unwrap();
        reverse::run(&root, 17, false, |_| Ok(())).unwrap();
        withdraw(&root, 17, Some(|| Ok(()))).unwrap();
        assert_eq!(
            fs::read_link(old.join("bin/tool")).unwrap(),
            Path::new("/var/lib/lampos-hermes/pkg")
        );
        assert!(base.join("lampapp-demo").is_dir());
        assert!(!base.join("paiapp-demo").is_symlink());
    }

    /// lamp-dbda's tasks home holds one absolute link into itself and
    /// sockets its runtime left (#9961). Both cross the switch and return,
    /// and the link comes back spelled as it was.
    #[test]
    fn an_engine_stores_own_absolute_link_and_socket_survive_the_round_trip() {
        use std::os::unix::{fs::symlink, net::UnixListener};
        let spelled = "/var/lib/lampos-tasks/h/lamp/.local/share/harness/cli";
        let (_tmp, root) = image();
        let base = root.join(BASE);
        let home = base.join("lampos-tasks/h/lamp");
        fs::create_dir_all(home.join(".local/share/harness/cli")).unwrap();
        fs::create_dir_all(home.join(".harness")).unwrap();
        symlink(spelled, home.join(".harness/cli")).unwrap();
        let _socket = UnixListener::bind(base.join("lampos-tasks/d.sock")).unwrap();
        prepare(&root, 17, 0).unwrap();
        let moved = base.join("pai-tasks/h/lamp/.harness/cli");
        assert_eq!(
            fs::read_link(&moved).unwrap(),
            Path::new("../../../h/lamp/.local/share/harness/cli")
        );
        assert!(moved.is_dir());
        pin_graph(&root, 17, "graph".into()).unwrap();
        commit(&root, 17).unwrap();
        reverse::run(&root, 17, false, |_| Ok(())).unwrap();
        withdraw(&root, 17, Some(|| Ok(()))).unwrap();
        assert_eq!(
            fs::read_link(home.join(".harness/cli")).unwrap(),
            Path::new(spelled)
        );
    }

    /// core-loop-m2's probe on #11470: after the switch, a runtime spells a
    /// new link with the renamed root. The return carries it back relative,
    /// also when cut anywhere in that rewrite or the rename after it.
    #[test]
    fn a_link_written_after_the_switch_with_the_renamed_root_returns_relative() {
        use std::os::unix::fs::symlink;
        for (store, renamed) in [
            ("lampos-tasks", "pai-tasks"),
            ("lampos-hermes", "pai-hermes"),
        ] {
            for point in [
                "link-created",
                "link-before-rename",
                "link-after-rename",
                "link-synced",
                "before-rename",
                "moved",
            ] {
                let (_tmp, root) = image();
                let base = root.join(BASE);
                fs::create_dir_all(base.join(store).join("h/.local/cli")).unwrap();
                fs::write(base.join(store).join("h/.local/cli/run"), b"cli").unwrap();
                prepare(&root, 17, 0).unwrap();
                pin_graph(&root, 17, "graph".into()).unwrap();
                commit(&root, 17).unwrap();
                fs::create_dir_all(base.join(renamed).join("h/.harness")).unwrap();
                symlink(
                    format!("/var/lib/{renamed}/h/.local/cli"),
                    base.join(renamed).join("h/.harness/cli"),
                )
                .unwrap();
                reverse::run(&root, 17, false, |_| Ok(())).unwrap();
                let j = Journal::load(&root, 17).unwrap();
                assert_eq!(plan(&j).unwrap().back_links.len(), 1, "{store}");
                let mut seen = false;
                let cut = undo(&root, j, Some(|| Ok(())), &mut |p| {
                    if p == point && !seen {
                        seen = true;
                        Err("cut".into())
                    } else {
                        Ok(())
                    }
                });
                assert_eq!(cut.unwrap_err(), "cut", "{store} {point}");
                withdraw(&root, 17, Some(|| Ok(()))).unwrap();
                let link = base.join(store).join("h/.harness/cli");
                assert_eq!(
                    fs::read_link(&link).unwrap(),
                    Path::new("../../h/.local/cli")
                );
                assert_eq!(fs::read(link.join("run")).unwrap(), b"cli");
            }
        }
    }

    #[test]
    fn deleted_app_requires_both_aliases_absent_at_plan_and_replay() {
        use std::os::unix::fs::symlink;
        let (_tmp, root) = image();
        let base = root.join(BASE);
        let old = base.join("private/lampapp-demo");
        let new = base.join("private/paiapp-demo");
        fs::create_dir_all(&old).unwrap();
        symlink("private/lampapp-demo", base.join("lampapp-demo")).unwrap();
        prepare(&root, 17, 0).unwrap();
        pin_graph(&root, 17, "graph".into()).unwrap();
        commit(&root, 17).unwrap();
        fs::remove_dir(&new).unwrap();
        for replay in [false, true] {
            for name in ["paiapp-demo", "lampapp-demo"] {
                let link = base.join(name);
                symlink(format!("private/{name}"), &link).unwrap();
                assert!(reverse::run(&root, 17, false, |_| Ok(())).is_err());
                assert!(link.is_symlink());
                assert!(!old.exists() && !new.exists());
                let j = Journal::load(&root, 17).unwrap();
                assert_eq!(
                    j.phase,
                    if replay {
                        Phase::Restoring
                    } else {
                        Phase::Committed
                    }
                );
                fs::remove_file(link).unwrap();
            }
            reverse::run(&root, 17, false, |_| Ok(())).unwrap();
        }
        withdraw(&root, 17, Some(|| Ok(()))).unwrap();
        assert!(!old.exists() && !new.exists());
        assert!(!base.join("lampapp-demo").is_symlink() && !base.join("paiapp-demo").is_symlink());
    }

    #[test]
    fn rejects_mounts_inside_or_across_a_pair() {
        let left = Path::new("/a/store");
        let right = Path::new("/b/store");
        for path in ["/a", "/b/store", "/a/store/sub"] {
            assert!(!same_mount(&[path.into()], left, right));
        }
        assert!(same_mount(&["/".into(), "/a/sibling".into()], left, right));
    }
}
