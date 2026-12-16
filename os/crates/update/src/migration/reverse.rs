//! Committed job only, under the updater lock and both writer barriers.
//! Keep the live generation intact until the independent old-name copy
//! passes the same inventory, person and reminder checks as a forward copy.
use super::*;
use crate::private_stores::{Plan, candidates, present, valid_pair};
use std::os::unix::fs::PermissionsExt;

const BAD: &str = "reverse migration evidence changed";

// The store pair fixes every eligible ancestor. Never create a system
// directory or follow a path chosen solely by a receipt.
pub(super) fn parent_mode(name: &str) -> Result<u32, String> {
    match name {
        "var/lib/lampos-setup" => Ok(0o700),
        "etc/lampOS"
        | "etc/lampos"
        | "etc/lampOS/body"
        | "etc/lampOS/policy"
        | "etc/lampOS/setup"
        | "etc/lampOS/skills"
        | "opt/lampOS"
        | "var/lib/lampOS"
        | "etc/systemd/system/lamp-peek.service.d"
        | "etc/systemd/system/lamp-cmedia-speaker.service.d"
        | "etc/systemd/system/lamp-control.service.d" => Ok(0o755),
        _ => Err(BAD.into()),
    }
}

impl Phase {
    pub(super) fn returning(self) -> bool {
        matches!(self, Self::CopyBack | Self::Replacing | Self::Pruning)
    }
}

impl Journal {
    pub(super) fn valid_return(&self) -> bool {
        let valid = |items: &[Item]| {
            items
                .iter()
                .all(|i| valid_pair(&i.old, &i.new) && i.staged.is_some())
                && items.windows(2).all(|w| w[0].old < w[1].old)
        };
        self.graph.is_some() && valid(&self.items) && self.prior.as_deref().is_some_and(valid)
    }

    pub(super) fn plan_parents(
        &mut self,
        root: &Path,
        old: &str,
        volume: u64,
    ) -> Result<(), String> {
        let owner = fs::symlink_metadata(root).map_err(|_| BAD)?.uid();
        let mut parent = PathBuf::new();
        for part in Path::new(old).parent().ok_or(BAD)? {
            parent.push(part);
            match fs::symlink_metadata(root.join(&parent)) {
                Ok(m)
                    if m.is_dir()
                        && m.dev() == volume
                        && m.uid() == owner
                        && (m.mode() & 0o022 == 0
                            || crate::migration::stock_parent::allowed(root, &parent, &m)) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    let name = parent.to_str().ok_or(BAD)?;
                    parent_mode(name)?;
                    self.legacy_parents.insert(name.into(), (0, 0));
                }
                _ => return Err(BAD.into()),
            }
        }
        Ok(())
    }

    // Parent before child in map order. The inode and exact mode are
    // durable before publication, including under a restrictive umask.
    pub(super) fn publish_parents(
        &self,
        root: &Path,
        back: &Path,
        cut: &mut impl FnMut(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        for (n, (name, expected)) in self.legacy_parents.iter().enumerate() {
            let mode = parent_mode(name)?;
            if !self
                .items
                .iter()
                .any(|item| Path::new(&item.old).starts_with(name))
            {
                return Err(BAD.into());
            }
            let slot = back.join(format!("parent-{n}"));
            let dir = rooted(root, name)?;
            match (id(&slot)?, id(&dir)?) {
                (Some(found), None) if found == *expected => {
                    publish(&slot, &dir)?;
                    cut("parent")?;
                }
                (None, Some(found)) if found == *expected => (),
                _ => return Err(BAD.into()),
            }
            let meta = fs::symlink_metadata(&dir).map_err(|_| BAD)?;
            if !meta.is_dir() || meta.mode() & 0o7777 != mode {
                return Err(BAD.into());
            }
        }
        Ok(())
    }

    fn check_source(&self, root: &Path) -> Result<(), String> {
        let live = Plan::read(root, true, &self.secret)?;
        if !self.matches(&live) || people_at(root, false, &self.secret)? != self.people {
            return Err(BAD.into());
        }
        for item in &self.items {
            let path = rooted(root, &item.new)?;
            if id(&path)? != item.staged
                || copy::store(&item.old).receipt(&path, &self.secret)? != item.seal
            {
                return Err(BAD.into());
            }
        }
        Ok(())
    }

    fn capacity<'a>(
        &mut self,
        root: &Path,
        work: &Path,
        paths: impl Iterator<Item = (&'a str, &'a str)>,
        space: impl FnOnce(&Path) -> Result<(u64, u64), String>,
    ) -> Result<(), String> {
        let volume = id(work)?.ok_or(BAD)?.0;
        let mut bytes = MAX_RECORD * 2;
        let mut inodes = 4u64;
        for (old, new) in paths {
            let src = rooted(root, new)?;
            self.plan_parents(root, old, volume)?;
            if id(&src)?.ok_or(BAD)?.0 != volume {
                return Err(BAD.into());
            }
            let (size, count) = copy::store(old).capacity(&src)?;
            bytes = bytes.checked_add(size).ok_or(BAD)?;
            inodes = inodes.checked_add(count).ok_or(BAD)?;
        }
        let count = self.legacy_parents.len() as u64;
        inodes = inodes.checked_add(count).ok_or(BAD)?;
        bytes = bytes.checked_add(count * 4096).ok_or(BAD)?;
        let space = space(work)?;
        if space.0 < bytes || space.1 < inodes {
            return Err("insufficient room for reverse copy".into());
        }
        Ok(())
    }

    fn begin_return(
        &mut self,
        root: &Path,
        work: &Path,
        space: impl FnOnce(&Path) -> Result<(u64, u64), String>,
    ) -> Result<(), String> {
        if fs::read_dir(work).map_err(|_| BAD)?.next().is_some() {
            return Err(BAD.into());
        }
        let live = Plan::read(root, true, &self.secret)?;
        self.capacity(root, work, live.paths(), space)?;
        let mut next = Vec::new();
        for (old, new) in live.paths() {
            let src = rooted(root, new)?;
            let staged = id(&src)?.ok_or(BAD)?;
            let store = copy::store(old);
            next.push(Item {
                old: old.into(),
                new: new.into(),
                seal: store.receipt(&src, &self.secret)?,
                staged: Some(staged),
                original: (0, 0), // Filled before the first old root moves.
            });
        }
        // A mismatch confined to the old side or to the proof itself is
        // not evidence of a post-switch write.
        if self.items.len() == next.len()
            && self
                .items
                .iter()
                .zip(&next)
                .all(|(a, b)| a.old == b.old && a.staged == b.staged && a.seal == b.seal)
        {
            return Err(BAD.into());
        }
        // A dual forget may have changed the retained bytes. Only park
        // recorded roots, and pin their current state before moving any.
        for old in &mut self.items {
            let path = rooted(root, &old.old)?;
            if id(&path)? != Some(old.original) {
                return Err(BAD.into());
            }
            let current = copy::store(&old.old).receipt(&path, &self.secret)?;
            if current != old.seal
                && !matches!(
                    old.old.as_str(),
                    "var/lib/lampos-memory" | "var/lib/lampos-eyes"
                )
            {
                return Err(BAD.into());
            }
            old.seal = current;
        }
        self.prior = Some(std::mem::replace(&mut self.items, next));
        self.people = people_at(root, false, &self.secret)?;
        self.phase = Phase::CopyBack;
        self.save(root)
    }
}

fn available(work: &Path) -> Result<(u64, u64), String> {
    let space = unix::statvfs(work).map_err(|_| BAD)?;
    Ok((
        space.f_bavail.saturating_mul(space.f_frsize),
        space.f_favail,
    ))
}

// A requested reversal must be affordable before the job claims the kept
// receipt or stops a healthy product. Never open a live database here. The
// fenced copy repeats the budget against the actual quiescent inventory.
pub(in crate::migration) fn preflight_reverse(root: &Path, sequence: u64) -> Result<(), String> {
    preflight_with_space(root, sequence, available)
}

fn preflight_with_space(
    root: &Path,
    sequence: u64,
    space: impl FnOnce(&Path) -> Result<(u64, u64), String>,
) -> Result<(), String> {
    let mut journal = Journal::load(root, sequence)?;
    if journal.phase != Phase::Committed || journal.graph.is_none() {
        return Err(BAD.into());
    }
    let mut paths = Vec::new();
    for (old, new) in candidates(root, true)? {
        if present(&root.join(&new))? {
            paths.push((old, new));
        }
    }
    journal.capacity(
        root,
        &scratch(root, sequence),
        paths.iter().map(|(a, b)| (a.as_str(), b.as_str())),
        space,
    )
}

fn clear(dir: &Path) -> Result<(), String> {
    if id(dir)?.is_some() {
        fs::remove_dir_all(dir)
            .and_then(|()| records::sync_parent(dir))
            .map_err(|_| BAD)?;
    }
    Ok(())
}

pub(in crate::migration) fn run(
    root: &Path,
    sequence: u64,
    accounts: bool,
    mut cut: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let mut j = Journal::load(root, sequence)?;
    if j.graph.is_none() || j.accounts.is_some() != accounts {
        return Err(BAD.into());
    }
    if j.version == 2 {
        return moves::authorize(root, j, &mut cut);
    }
    verify_accounts(root, &j, false)?;
    let work = scratch(root, sequence);
    let meta = fs::symlink_metadata(&work).map_err(|_| BAD)?;
    if !meta.is_dir() || meta.mode() & 0o077 != 0 {
        return Err(BAD.into());
    }
    let back = work.join("return");
    if j.phase == Phase::Committed {
        // The exact untouched pair can use the strict pre-write path.
        if j.verify(root, true).is_ok() {
            return Ok(());
        }
        j.begin_return(root, &work, available)?;
        cut("pinned")?;
    }
    if !j.phase.returning() {
        return Err(BAD.into());
    }
    j.check_source(root)?;
    if j.phase == Phase::CopyBack {
        // Only disposable partial copies can exist in this phase.
        clear(&back)?;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&back)
            .and_then(|()| records::sync_parent(&back))
            .map_err(|_| BAD)?;
        for (n, item) in j.items.iter_mut().enumerate() {
            let slot = back.join(n.to_string());
            copy::store(&item.old).duplicate(&rooted(root, &item.new)?, &slot)?;
            item.original = id(&slot)?.ok_or(BAD)?;
            cut("copied")?;
        }
        for (n, (name, identity)) in j.legacy_parents.iter_mut().enumerate() {
            let slot = back.join(format!("parent-{n}"));
            let mode = parent_mode(name)?;
            fs::DirBuilder::new()
                .mode(mode)
                .create(&slot)
                .and_then(|()| fs::set_permissions(&slot, fs::Permissions::from_mode(mode)))
                .and_then(|()| records::sync_folder(&slot))
                .map_err(|_| BAD)?;
            *identity = id(&slot)?.ok_or(BAD)?;
        }
        records::sync_folder(&back).map_err(|_| BAD)?;
        j.check_source(root)?;
        j.phase = Phase::Replacing;
        j.save(root)?;
        cut("staged")?;
    }
    if j.phase == Phase::Replacing {
        id(&back)?.ok_or(BAD)?;
        j.publish_parents(root, &back, &mut cut)?;
        // Park *all* previous roots, including those deleted on the live
        // side. Only a recorded identity may occupy either side of a move.
        for (n, item) in j.prior.as_ref().ok_or(BAD)?.iter().enumerate() {
            let old = rooted(root, &item.old)?;
            let saved = back.join(format!("prior-{n}"));
            if id(&saved)?.is_none() {
                if id(&old)? != Some(item.original) {
                    return Err(BAD.into());
                }
                publish(&old, &saved)?;
                cut("parked")?;
            }
            if id(&saved)? != Some(item.original)
                || copy::store(&item.old).receipt(&saved, &j.secret)? != item.seal
            {
                return Err(BAD.into());
            }
        }
        for (n, item) in j.items.iter().enumerate() {
            let old = rooted(root, &item.old)?;
            let slot = back.join(n.to_string());
            let pending = match (id(&slot)?, id(&old)?) {
                (Some(found), None) if found == item.original => true,
                (None, Some(found)) if found == item.original => false,
                _ => return Err(BAD.into()),
            };
            if copy::store(&item.old).receipt(if pending { &slot } else { &old }, &j.secret)?
                != item.seal
            {
                return Err(BAD.into());
            }
            if pending {
                publish(&slot, &old)?;
                cut("published")?;
            }
        }
        j.verify(root, true)?;
        j.phase = Phase::Pruning;
        j.save(root)?;
        cut("verified")?;
    }
    j.verify(root, true)?;
    clear(&back)?;
    cut("pruned")?;
    j.legacy_parents.clear();
    j.prior = None;
    j.phase = Phase::Restoring;
    j.save(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn committed() -> (tempfile::TempDir, PathBuf) {
        let fixture = super::super::tests::image();
        let root = &fixture.1;
        prepare_copy(root, 17, 0).unwrap();
        pin_graph(root, 17, "g".repeat(64)).unwrap();
        commit(root, 17).unwrap();
        fixture
    }

    #[test]
    fn low_space_preflight_never_claims_or_replaces_live_stores() {
        let (_dir, root) = committed();
        let live = root.join(BASE).join("pai-schedule/store");
        fs::create_dir_all(&live).unwrap();
        let file = live.join("schedule.sqlite3");
        let db = Connection::open(&file).unwrap();
        db.execute_batch("CREATE TABLE state(singleton INTEGER PRIMARY KEY, snapshot BLOB)")
            .unwrap();
        db.execute(
            "INSERT INTO state VALUES(1,?)",
            [br#"{"items":[{"id":2}]}"#.as_slice()],
        )
        .unwrap();
        drop(db);
        let before = fs::read(&file).unwrap();
        let receipt = fs::read(journal_path(&root)).unwrap();
        for space in [(MAX_RECORD * 2, u64::MAX), (u64::MAX, 4)] {
            assert_eq!(
                preflight_with_space(&root, 17, |_| Ok(space)).unwrap_err(),
                "insufficient room for reverse copy"
            );
            assert_eq!(fs::read(&file).unwrap(), before);
            assert_eq!(fs::read(journal_path(&root)).unwrap(), receipt);
        }
        preflight_reverse(&root, 17).unwrap();
        // Space can disappear after admission but before the fenced copy.
        let mut j = Journal::load(&root, 17).unwrap();
        assert_eq!(
            j.begin_return(&root, &scratch(&root, 17), |_| Ok((0, 0)))
                .unwrap_err(),
            "insufficient room for reverse copy"
        );
        assert_eq!(held_stores(&root, 17).unwrap(), ["var/lib/lampos-schedule"]);
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(fs::read(journal_path(&root)).unwrap(), receipt);
        run(&root, 17, false, |_| Ok(())).unwrap();
        assert_eq!(
            fs::read(root.join("var/lib/lampos-schedule/store/schedule.sqlite3")).unwrap(),
            before
        );
    }

    #[test]
    fn reverse_replays_each_boundary_and_never_revives_deletions() {
        for stop in 1.. {
            let (_dir, root) = committed();
            let state = root.join(BASE);
            fs::remove_dir_all(state.join("pai/voice")).unwrap();
            fs::remove_file(state.join("pai-memory/everyone/kept.jsonl")).unwrap();
            fs::create_dir(state.join("pai-peek")).unwrap();
            fs::create_dir(state.join("pai-setup")).unwrap();
            fs::write(state.join("pai-setup/done"), b"yes").unwrap();
            fs::write(state.join("pai-memory/new"), b"latest").unwrap();
            let mut count = 0;
            let result = run(&root, 17, false, |_| {
                count += 1;
                if count == stop {
                    Err("cut".into())
                } else {
                    Ok(())
                }
            });
            if count == stop {
                assert_eq!(result.unwrap_err(), "cut");
                assert!(put_back(&root, 17).is_err());
                assert!(settled(&root).is_err());
                run(&root, 17, false, |_| Ok(())).unwrap();
            } else {
                result.unwrap();
            }
            authorize_restore(&root, 17, false).unwrap();
            withdraw(&root, 17, Some(|| Ok(()))).unwrap();
            retire::withdrawn(&root, 17).unwrap();
            assert!(!state.join("lampOS/voice").exists());
            assert!(!state.join("lampos-memory/everyone/kept.jsonl").exists());
            assert!(state.join("lampos-peek").is_dir());
            assert_eq!(
                fs::metadata(state.join("lampos-setup")).unwrap().mode() & 0o777,
                0o700
            );
            assert_eq!(fs::read(state.join("lampos-setup/done")).unwrap(), b"yes");
            assert_eq!(
                fs::read(state.join("lampos-memory/new")).unwrap(),
                b"latest"
            );
            assert!(!scratch(&root, 17).exists());
            if count < stop {
                break;
            }
        }
    }

    #[test]
    fn current_people_and_new_reminders_match_after_copy_back() {
        let (_dir, root) = super::super::tests::image();
        let state = root.join(BASE);
        let db = Connection::open(state.join("lampos-memory/memory-days.sqlite3")).unwrap();
        db.execute_batch(include_str!("../../../memory/src/days.sql"))
            .unwrap();
        drop(db);
        prepare_copy(&root, 17, 0).unwrap();
        pin_graph(&root, 17, "g".repeat(64)).unwrap();
        commit(&root, 17).unwrap();
        for prefix in ["pai", "lampos"] {
            fs::remove_file(state.join(format!("{prefix}-memory/everyone/kept.jsonl"))).unwrap();
        }
        let db = Connection::open(state.join("pai-memory/memory-days.sqlite3")).unwrap();
        for person in ["p-0123456789abcdef", "p-fedcba9876543210"] {
            db.execute("INSERT INTO people(person) VALUES(?)", [person])
                .unwrap();
            db.execute(
                "INSERT INTO entries(person,id,kind,at_unix_ms,day,text,used_unix_ms)
                    VALUES(?,1,'kept',0,'1970-01-01','synthetic',0)",
                [person],
            )
            .unwrap();
        }
        drop(db);
        let schedule = state.join("pai-schedule/store");
        fs::create_dir_all(&schedule).unwrap();
        let db = Connection::open(schedule.join("schedule.sqlite3")).unwrap();
        db.execute_batch("CREATE TABLE state(singleton INTEGER PRIMARY KEY, snapshot BLOB)")
            .unwrap();
        db.execute("INSERT INTO state VALUES(1,?)", [br#"{"items":[{"person":"p-0123456789abcdef","id":1},{"person":"p-fedcba9876543210","id":2}]}"#.as_slice()]).unwrap();
        drop(db);
        for (new, old) in [
            ("opt/pai/apps", "opt/lampOS"),
            ("etc/pai/voice", "etc/lampOS"),
            ("var/lib/pai-tasks", "var/lib"),
            ("var/lib/pai-control", "var/lib"),
            ("var/lib/pai-skills-state", "var/lib"),
            ("var/lib/pai-apps-state", "var/lib"),
            ("var/lib/pai-output-caps", "var/lib"),
        ] {
            fs::create_dir_all(root.join(old)).unwrap();
            fs::create_dir_all(root.join(new)).unwrap();
            fs::write(root.join(new).join("entry"), b"created").unwrap();
        }
        for name in ["pai-peek", "pai-apps-staging"] {
            fs::create_dir(state.join(name)).unwrap();
        }
        let expected = Plan::read(&root, true, &[7; 32]).unwrap();
        run(&root, 17, false, |_| Ok(())).unwrap();
        expected.verify(&root, &root, &[7; 32]).unwrap();
        assert!(!state.join("lampos-memory/everyone/kept.jsonl").exists());
    }

    #[test]
    fn interrupted_parent_rejects_a_substituted_directory_or_changed_mode() {
        let (_dir, root) = committed();
        let source = root.join("etc/pai/setup");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("display-name"), b"after").unwrap();
        let parent = root.join("etc/lampOS/setup");
        let cut = run(&root, 17, false, |step| {
            if step == "parent" && parent.exists() {
                return Err("cut".into());
            }
            Ok(())
        });
        assert_eq!(cut.unwrap_err(), "cut");
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(run(&root, 17, false, |_| Ok(())).is_err());
        fs::rename(&parent, parent.with_extension("saved")).unwrap();
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(run(&root, 17, false, |_| Ok(())).is_err());
        assert!(!parent.join("display-name").exists());
        assert!(source.join("display-name").exists());
        assert!(settled(&root).is_err());
    }

    #[test]
    fn unexpected_retained_edit_blocks_copy_back_even_with_live_writes() {
        let (_dir, root) = committed();
        fs::write(root.join("var/lib/lampOS/voice/extra"), b"unknown").unwrap();
        fs::write(root.join("var/lib/pai-memory/new"), b"latest").unwrap();
        assert!(run(&root, 17, false, |_| Ok(())).is_err());
        assert!(root.join("var/lib/lampOS/voice/extra").exists());
        assert!(root.join("var/lib/pai-memory/new").exists());
    }

    #[test]
    fn bad_live_database_or_a_late_write_never_authorizes_stale_data() {
        let (_dir, root) = committed();
        let db = root.join("var/lib/pai-memory/memory-days.sqlite3");
        fs::write(&db, b"not a database").unwrap();
        assert!(run(&root, 17, false, |_| Ok(())).is_err());
        fs::remove_file(db).unwrap();
        let path = root.join("var/lib/pai-memory/new");
        fs::write(&path, b"first").unwrap();
        assert!(
            run(&root, 17, false, |point| if point == "staged" {
                Err("cut".into())
            } else {
                Ok(())
            })
            .is_err()
        );
        fs::write(path, b"later").unwrap();
        assert!(run(&root, 17, false, |_| Ok(())).is_err());
        assert!(authorize_restore(&root, 17, false).is_err());
        assert!(!root.join("var/lib/lampos-memory/new").exists());
    }
}
