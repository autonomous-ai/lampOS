//! Exceptional recovery while both writer generations are fenced. This
//! decision never authorizes ordinary withdrawal, erasure or publication.
use super::*;
use crate::{
    migration::accounts::files::Locked,
    private_stores::{candidates, present, valid_pair},
};
use std::collections::BTreeSet;

const BAD: &str = "cannot verify held migration";

// A damaged store must not prevent checking unrelated roots. Validate the
// pinned receipt structurally, then require evidence per root below. Do not
// use this weaker read in ordinary transaction recovery.
fn pinned(root: &Path, sequence: u64) -> Result<Journal, String> {
    let bytes = regular_file::read(&journal_path(root), MAX_RECORD).map_err(|_| BAD)?;
    let j: Journal = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
    if j.version == 2
        && j.format_ok()
        && j.sequence == sequence
        && j.graph.is_some()
        && matches!(
            j.phase,
            Phase::Committed | Phase::Restoring | Phase::Withdrawing
        )
    {
        return Ok(j);
    }
    if !j.format_ok()
        || j.version != 1
        || j.sequence != sequence
        || j.graph.is_none()
        || j.phase.returning() != j.prior.is_some()
        || if j.phase.returning() {
            !j.valid_return()
        } else {
            !matches!(
                j.phase,
                Phase::Committed | Phase::Restoring | Phase::Withdrawing
            ) || !j
                .items
                .iter()
                .all(|i| valid_pair(&i.old, &i.new) && i.staged.is_some())
                || !j.items.windows(2).all(|w| w[0].old < w[1].old)
        }
    {
        return Err(BAD.into());
    }
    Ok(j)
}

pub(in crate::migration) fn held_graph(root: &Path, sequence: u64) -> Result<String, String> {
    pinned(root, sequence)?.graph.ok_or_else(|| BAD.into())
}

// A v1 copy can have two populated sides. A v2 move has one authoritative
// side. After reclaiming space it can attempt normal fenced reversal once,
// including when the first settings write failed before the return plan.
pub(in crate::migration) fn isolation_required(root: &Path, sequence: u64) -> bool {
    pinned(root, sequence).is_ok_and(|j| j.version == 1)
}

// The guarded held-job path can resume after a cut between account files.
// Locked checks the entire projected snapshot, including already old files.
pub(in crate::migration) fn restore_held_accounts(
    root: &Path,
    sequence: u64,
    needs_accounts: bool,
) -> Result<(), String> {
    let j = pinned(root, sequence)?;
    if needs_accounts != j.accounts.is_some() {
        return Err(BAD.into());
    }
    if let Some(expected) = j.accounts {
        let locked = Locked::load(root, &j.secret, false)?;
        if locked.seal != expected {
            return Err(BAD.into());
        }
        locked.apply(false, || Ok(()))?;
    }
    Ok(())
}

fn task_proof(path: &Path) -> Result<(), String> {
    let file = path.join("store/tasks.sqlite3");
    if !present(&file)? {
        return Ok(());
    }
    let db = people::database(&file).map_err(|_| BAD)?;
    let mut stmt = db.prepare("SELECT singleton, CASE WHEN typeof(snapshot) = 'blob' AND length(snapshot) BETWEEN 1 AND 8388608 THEN snapshot END FROM state LIMIT 2").map_err(|_| BAD)?;
    let mut rows = stmt.query([]).map_err(|_| BAD)?;
    if let Some(row) = rows.next().map_err(|_| BAD)? {
        if row.get::<_, i64>(0).map_err(|_| BAD)? != 1 {
            return Err(BAD.into());
        }
        let bytes = row
            .get_ref(1)
            .map_err(|_| BAD)?
            .as_blob()
            .map_err(|_| BAD)?;
        serde_json::from_slice::<serde_json::Value>(bytes).map_err(|_| BAD)?;
        if rows.next().map_err(|_| BAD)?.is_some() {
            return Err(BAD.into());
        }
    }
    Ok(())
}

fn verified(root: &Path, j: &Journal, old: &str, new: &str) -> Result<bool, String> {
    let left = root.join(old);
    let right = root.join(new);
    let Some(item) = j.items.iter().find(|item| item.old == old) else {
        return Ok(!present(&left)? && !present(&right)?);
    };
    if !present(&left)? || !present(&right)? || id(&right)? != item.staged {
        return Ok(false);
    }
    // During CopyBack and Replacing an unchanged original can still be in
    // its original slot. A replacement must carry the new pinned identity.
    let original = id(&left)?.ok_or(BAD)?;
    let prior = j
        .prior
        .as_ref()
        .and_then(|items| items.iter().find(|i| i.old == old));
    if original != item.original
        && !prior.is_some_and(|i| i.original == original && i.seal == item.seal)
    {
        return Ok(false);
    }
    let store = copy::store(old);
    for path in [&left, &right] {
        if store.receipt(path, &j.secret)? != item.seal {
            return Ok(false);
        }
        if old == "var/lib/lampos-tasks" {
            task_proof(path)?;
        }
    }
    Ok(true)
}

// A failed first scratch allocation can send undo straight to isolation.
// The reserve has now been released and both generations are fenced. Retry
// only the path conversion, never ordinary withdrawal or a pinned return.
fn restore_settings(root: &Path) -> Result<(), String> {
    let journal = journal_path(root);
    crate::migration::setting_paths::apply(root, journal.parent().ok_or(BAD)?, false)
}

fn restored_profile(
    root: &Path,
    item: &Item,
    secret: &[u8; 32],
) -> Result<Option<(u64, u64)>, String> {
    let path = rooted(root, &item.new)?;
    if id(&rooted(root, &item.old)?)?.is_none()
        && let Some(identity) = id(&path)?
        && identity != item.original
        && identity.0 == item.original.0
        && copy::store(&item.old).receipt(&path, secret)? == item.seal
    {
        return Ok(Some(identity));
    }
    Ok(None)
}

pub(in crate::migration) fn held_stores(root: &Path, sequence: u64) -> Result<Vec<String>, String> {
    let mut j = pinned(root, sequence)?;
    if j.version == 2 {
        if j.phase == Phase::Committed {
            restore_settings(root)?;
        }
        // Atomic path translation replaces the profile inode. An unrelated
        // store fault can prevent the normal live inventory. Only re-pin a
        // sole, restored profile with the original keyed seal, before even
        // the first held rename. Replay then uses the durable identity.
        if j.phase == Phase::Committed
            && let Some(item) = j
                .items
                .iter_mut()
                .find(|i| i.old == "etc/lampOS/robot.toml")
            && let Some(identity) = restored_profile(root, item, &j.secret)?
        {
            item.original = identity;
            j.save(root)?;
        }
        return moves::isolate(root, &j);
    }
    let mut pairs: BTreeSet<_> = candidates(root, false)?.into_iter().collect();
    pairs.extend(candidates(root, true)?);
    // Include vanished dynamic application stores as well.
    pairs.extend(
        j.items
            .iter()
            .chain(j.prior.iter().flatten())
            .map(|i| (i.old.clone(), i.new.clone())),
    );
    let mut held = BTreeSet::new();
    for (old, new) in pairs {
        if !matches!(verified(root, &j, &old, &new), Ok(true)) {
            held.insert(old);
        }
    }
    // Memory and face links form one scoped proof. Do not traverse a tree
    // with failed identity or confinement checks to try to read that proof.
    let people = ["var/lib/lampos-memory", "var/lib/lampos-eyes"];
    if people.iter().any(|p| held.contains(*p))
        || ![true, false]
            .into_iter()
            .all(|old| people_at(root, old, &j.secret).is_ok_and(|proof| proof == j.people))
    {
        held.extend(people.map(String::from));
    }
    Ok(held.into_iter().collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn profile_repin_requires_both_original_seal_and_single_location() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("etc/lampOS")).unwrap();
        fs::create_dir_all(root.join("etc/pai")).unwrap();
        let old = "etc/lampOS/robot.toml";
        let new = "etc/pai/robot.toml";
        let profile = root.join(new);
        let secret = [17; 32];
        let original = include_str!("../../../../deploy/robots/lamp/robot.toml");
        fs::write(&profile, original).unwrap();
        let _pin = File::open(&profile).unwrap();
        let item = Item {
            old: old.into(),
            new: new.into(),
            original: id(&profile).unwrap().unwrap(),
            seal: copy::store(old).receipt(&profile, &secret).unwrap(),
            staged: None,
        };
        let apply =
            |forward| crate::migration::setting_paths::apply(&root, &root, forward).unwrap();
        apply(true);
        assert_eq!(restored_profile(&root, &item, &secret).unwrap(), None);
        apply(false);
        let replaced = id(&profile).unwrap();
        assert_ne!(replaced, Some(item.original));
        assert_eq!(restored_profile(&root, &item, &secret).unwrap(), replaced);
        fs::write(root.join(old), original).unwrap();
        assert_eq!(restored_profile(&root, &item, &secret).unwrap(), None);
    }
    use super::*;

    #[test]
    fn held_retries_settings_after_unavailable_scratch_before_first_rename() {
        blocked_settings(false);
    }

    #[test]
    fn committed_move_retries_settings_without_reviving_forgotten_data() {
        blocked_settings(true);
    }

    fn blocked_settings(retry: bool) {
        use crate::migration::setting_paths;
        use std::os::unix::fs::PermissionsExt;
        let (_dir, root) = super::super::tests::image();
        let old = root.join("etc/lampOS");
        let new = root.join("etc/pai");
        fs::create_dir_all(old.join("voice")).unwrap();
        fs::create_dir_all(&new).unwrap();
        let profile = include_str!("../../../../deploy/robots/lamp/robot.toml");
        fs::write(old.join("robot.toml"), profile).unwrap();
        fs::write(
            old.join("ROBOT.md"),
            include_str!("../../../../deploy/robots/lamp/ROBOT.md"),
        )
        .unwrap();
        let config = r#"{"credential_file":"/etc/lampOS/voice/credential"}"#;
        let provider = old.join("voice/provider.json");
        fs::write(&provider, config).unwrap();
        fs::set_permissions(&provider, fs::Permissions::from_mode(0o600)).unwrap();
        let _pin = File::open(old.join("robot.toml")).unwrap();
        prepare(&root, 17, 0).unwrap();
        pin_graph(&root, 17, "g".repeat(64)).unwrap();
        commit(&root, 17).unwrap();
        let records = root.join("var/lib/lampos-update");
        setting_paths::apply(&root, &records, true).unwrap();
        let scratch = records.join(".migration-setting.tmp");
        // Refuse the first replacement without exhausting the host volume.
        fs::create_dir(&scratch).unwrap();
        assert!(setting_paths::apply(&root, &records, false).is_err());
        fs::remove_dir(&scratch).unwrap();
        assert_ne!(fs::read_to_string(new.join("robot.toml")).unwrap(), profile);
        assert_ne!(
            fs::read_to_string(new.join("voice/provider.json")).unwrap(),
            config
        );
        if retry {
            assert!(held_graph(&root, 17).is_ok());
            assert!(!isolation_required(&root, 17));
            let forgotten = "everyone/kept.jsonl";
            fs::remove_file(root.join("var/lib/pai-memory").join(forgotten)).unwrap();
            setting_paths::apply(&root, &records, false).unwrap();
            reverse::run(&root, 17, false, |_| Ok(())).unwrap();
            authorize_restore(&root, 17, false).unwrap();
            withdraw(&root, 17, Some(|| Ok(()))).unwrap();
            assert!(!root.join("var/lib/lampos-memory").join(forgotten).exists());
            assert!(!root.join("var/lib/pai-memory").exists());
            assert_eq!(fs::read_to_string(old.join("robot.toml")).unwrap(), profile);
            assert_eq!(fs::read_to_string(&provider).unwrap(), config);
            assert!(held_graph(&root, 17).is_err());
            return;
        }
        for _ in 0..2 {
            assert!(held_stores(&root, 17).unwrap().is_empty());
            assert_eq!(fs::read_to_string(old.join("robot.toml")).unwrap(), profile);
            assert_eq!(fs::read_to_string(&provider).unwrap(), config);
        }
    }

    fn committed() -> (tempfile::TempDir, PathBuf) {
        let (dir, root) = super::super::tests::image();
        prepare_copy(&root, 17, 0).unwrap();
        pin_graph(&root, 17, "g".repeat(64)).unwrap();
        commit(&root, 17).unwrap();
        (dir, root)
    }

    #[test]
    fn a_forget_or_unreadable_store_never_reopens_the_prior_copy() {
        let (_dir, root) = committed();
        assert!(isolation_required(&root, 17));
        assert!(held_stores(&root, 17).unwrap().is_empty());
        let kept = root.join("var/lib/lampos-memory/everyone/kept.jsonl");
        let original = fs::read(&kept).unwrap();
        fs::remove_file(root.join("var/lib/pai-memory/everyone/kept.jsonl")).unwrap();
        fs::create_dir(root.join("var/lib/pai-tasks")).unwrap();
        let db = root.join("var/lib/pai-memory/memory-days.sqlite3");
        fs::write(&db, b"bad").unwrap();
        assert_eq!(
            held_stores(&root, 17).unwrap(),
            [
                "var/lib/lampos-eyes",
                "var/lib/lampos-memory",
                "var/lib/lampos-tasks"
            ]
        );
        assert_eq!(fs::read(kept).unwrap(), original);
        assert_eq!(fs::read(db).unwrap(), b"bad");
        assert!(restore_held_accounts(&root, 17, true).is_err());
        restore_held_accounts(&root, 17, false).unwrap();
        assert!(held_graph(&root, 18).is_err());
        assert!(check_direction(&root, 17, false).is_err());
    }

    #[test]
    fn a_changed_pinned_source_is_held_without_moving_either_side() {
        let (_dir, root) = committed();
        let new = root.join("var/lib/pai/voice/mute/record.json");
        fs::write(&new, b"changed").unwrap();
        reverse::run(&root, 17, false, |_| Err("cut".into())).unwrap_err();
        fs::write(&new, b"again").unwrap();
        assert_eq!(held_stores(&root, 17).unwrap(), ["var/lib/lampOS/voice"]);
        assert_eq!(fs::read(new).unwrap(), b"again");
        assert_eq!(
            fs::read(root.join("var/lib/lampOS/voice/mute/record.json")).unwrap(),
            b"choice"
        );
    }
}
