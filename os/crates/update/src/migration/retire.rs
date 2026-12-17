//! Called by detached setup reset with all writers stopped. The live side
//! remains setup's responsibility. Keep the receipt until the backup and
//! every withdrawn/staged copy have been durably retired.
use super::*;
use crate::{private_stores, records::Records};
use std::io::ErrorKind;

const BAD: &str = "cannot confirm retirement of migration data";
const WIPING: &[u8] = b"{\"reset\":\"wiping\",\"version\":1}\n";

pub fn reset() -> Result<(), String> {
    run(Path::new("/"), || Ok(()))
}

fn absent(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(false),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(true),
        Err(_) => Err(BAD.into()),
    }
}

fn wiping(root: &Path, setup: &str) -> Result<bool, String> {
    let dir = root.join(BASE).join(setup);
    if absent(&dir)? {
        return Ok(false);
    }
    let journal = rooted(root, &format!("{BASE}/{setup}/reset.json"))?;
    if absent(&journal)? {
        return Ok(false);
    }
    if !absent(&dir.join("done"))? || regular_file::read(&journal, 64).map_err(|_| BAD)? != WIPING {
        return Err(BAD.into());
    }
    Ok(true)
}

fn stages(root: &Path, sequence: Option<u64>) -> Result<Vec<PathBuf>, String> {
    let mut result = vec![];
    let base = root.join(BASE);
    let parent = fs::symlink_metadata(&base).map_err(|_| BAD)?;
    for entry in fs::read_dir(&base).map_err(|_| BAD)? {
        let entry = entry.map_err(|_| BAD)?;
        let name = entry.file_name();
        if !name.as_encoded_bytes().starts_with(STAGE.as_bytes()) {
            continue;
        }
        let seq = sequence.ok_or(BAD)?;
        let name = name.to_str().ok_or(BAD)?;
        let archived = name
            .strip_prefix(".pai-rename-withdrawn-")
            .is_some_and(|hash| {
                hash.len() == 64
                    && hash
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            });
        let m = fs::symlink_metadata(entry.path()).map_err(|_| BAD)?;
        if !(archived || entry.path() == scratch(root, seq))
            || !m.is_dir()
            || m.dev() != parent.dev()
            || m.uid() != parent.uid()
            || m.mode() & 0o077 != 0
        {
            return Err(BAD.into());
        }
        result.push(entry.path());
    }
    Ok(result)
}

fn erase(path: &Path, store: copy::Store) -> Result<(), String> {
    if !absent(path)? {
        store.capacity(path)?;
        let meta = fs::symlink_metadata(path).map_err(|_| BAD)?;
        if meta.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
        .map_err(|_| BAD)?;
    }
    records::sync_parent(path).map_err(|_| BAD.into())
}

// Called under the round lock, with both generations still fenced. A
// reversed copy may contain a prior owner's data even after an old setup
// resets the originals. Never release legacy writers with such a copy.
pub(in crate::migration) fn withdrawn(root: &Path, sequence: u64) -> Result<(), String> {
    let mut journal = Journal::load(root, sequence)?;
    if journal.phase != Phase::Reversed {
        return Err(BAD.into());
    }
    if journal.retired() {
        stages(root, None)?;
        return Ok(());
    }
    for path in stages(root, Some(sequence))? {
        if journal.version == 2 {
            if path != scratch(root, sequence) || journal.legacy_parents.is_empty() {
                return Err(BAD.into());
            }
            fs::remove_dir(&path).map_err(|_| BAD)?;
        } else {
            erase(&path, copy::Store::Withdrawn)?;
        }
    }
    records::sync_folder(&root.join(BASE)).map_err(|_| BAD)?;
    stages(root, None)?;
    if journal.version == 2 {
        journal.moves = Some(moves::Plan::default());
        journal.legacy_parents.clear();
    }
    journal.accounts = None;
    journal.items.clear();
    journal.secret.fill(0);
    journal.people = people::Proof::default();
    journal.save(root)
}

fn run(root: &Path, mut cut: impl FnMut() -> Result<(), String>) -> Result<(), String> {
    let records = Records::new(root.join("var/lib/lampos-update"));
    let _lock = records
        .lock()
        .map_err(|_| "reset waits for the updater lock")?;
    if !absent(&root.join("etc/systemd/system/.lampos-rename-fence"))? {
        return Err(BAD.into());
    }
    let new = wiping(root, "pai-setup")?;
    if new == wiping(root, "lampos-setup")? {
        return Err(BAD.into());
    }
    let receipt = journal_path(root);
    let temp = receipt.with_file_name(".rename-data.json.lamp-update");
    if absent(&receipt)? {
        stages(root, None)?;
        if new && !private_stores::remaining_originals(root)?.is_empty() {
            return Err(BAD.into());
        }
        // A first interrupted receipt write precedes any copy.
        erase(&temp, copy::Store::Strict)?;
        return Ok(());
    }
    let bytes = regular_file::read(&receipt, MAX_RECORD).map_err(|_| BAD)?;
    let journal: Journal = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
    if !journal.format_ok()
        || journal.sequence == 0
        || !matches!(
            (new, journal.phase),
            (true, Phase::Committed) | (false, Phase::Reversed)
        )
    {
        return Err(BAD.into());
    }
    if journal.version == 2 {
        stages(root, None)?;
        if new && !private_stores::remaining_originals(root)?.is_empty() {
            return Err(BAD.into());
        }
        // No second tree or scratch backup exists for a moved store.
        erase(&temp, copy::Store::Strict)?;
        erase(&receipt, copy::Store::Strict)?;
        return records::sync_parent(&receipt).map_err(|_| BAD.into());
    }
    let mut originals = std::collections::BTreeMap::new();
    for item in &journal.items {
        if !private_stores::valid_pair(&item.old, &item.new)
            || originals.insert(item.old.as_str(), item.original).is_some()
        {
            return Err(BAD.into());
        }
    }
    let staged = stages(root, Some(journal.sequence))?;
    if new {
        // Re-scan the old namespace even on retry. Every remaining store
        // must be a recorded original; nothing on the live side is removed.
        for source in private_stores::remaining_originals(root)? {
            let old = source.as_str();
            let path = rooted(root, old)?;
            if id(&path)?.as_ref() != Some(originals.get(old).ok_or(BAD)?) {
                return Err(BAD.into());
            }
        }
        for old in originals.keys() {
            let path = rooted(root, old)?;
            if let Some(name) = old.strip_prefix("var/lib/private/") {
                let alias = root.join(BASE).join(name);
                if !absent(&alias)? {
                    let target = fs::read_link(&alias).map_err(|_| BAD)?;
                    if target != Path::new("private").join(name)
                        && target != Path::new("/").join(old)
                    {
                        return Err(BAD.into());
                    }
                    fs::remove_file(&alias).map_err(|_| BAD)?;
                }
                records::sync_parent(&alias).map_err(|_| BAD)?;
            }
            if let Some(found) = id(&path)?
                && found != originals[old]
            {
                return Err(BAD.into());
            }
            erase(&path, copy::store(old))?;
            cut()?;
        }
        if !private_stores::remaining_originals(root)?.is_empty() {
            return Err(BAD.into());
        }
    }
    for path in staged {
        erase(&path, copy::Store::Withdrawn)?;
        cut()?;
    }
    records::sync_folder(&root.join(BASE)).map_err(|_| BAD)?;
    stages(root, None)?;
    erase(&temp, copy::Store::Strict)?;
    cut()?;
    erase(&receipt, copy::Store::Strict)
}

#[cfg(test)]
mod tests {
    use super::super::tests::image;
    use super::*;

    fn begin(root: &Path, new: bool) {
        let dir = root
            .join(BASE)
            .join(if new { "pai-setup" } else { "lampos-setup" });
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("reset.json"), WIPING).unwrap();
    }

    #[test]
    fn committed_backup_and_archives_retire_across_cuts_before_receipt() {
        let (_dir, root) = image();
        prepare_copy(&root, 17, 0).unwrap();
        put_back(&root, 17).unwrap();
        prepare_copy(&root, 18, 0).unwrap();
        commit(&root, 18).unwrap();
        begin(&root, true);
        let live = root.join("var/lib/pai-memory/everyone/kept.jsonl");
        let key = root.join("var/lib/lampos-update/unrelated");
        fs::write(&key, b"retained").unwrap();
        let mut count = 0;
        for stop in 1..=6 {
            let mut steps = 0;
            let result = run(&root, || {
                steps += 1;
                if steps == stop {
                    Err("cut".into())
                } else {
                    Ok(())
                }
            });
            if result.is_ok() {
                break;
            }
            assert_eq!(result.unwrap_err(), "cut");
            count += 1;
            assert!(journal_path(&root).exists());
        }
        assert!(count >= 3);
        for _ in 0..2 {
            run(&root, || Ok(())).unwrap();
        }
        assert!(live.exists());
        assert!(key.exists());
        assert!(!journal_path(&root).exists());
        assert!(!root.join("var/lib/lampos-memory").exists());
        assert!(stages(&root, None).unwrap().is_empty());
        assert!(put_back(&root, 18).is_err());
    }

    #[test]
    fn reset_handles_engine_links_even_after_the_slot_order_changes() {
        let (_dir, root) = image();
        let old = root.join("var/lib/lampos-codex");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("exec"), b"entry").unwrap();
        std::os::unix::fs::symlink("exec", old.join("bin")).unwrap();
        prepare_copy(&root, 17, 0).unwrap();
        put_back(&root, 17).unwrap();
        // Fence::finish retires the withdrawn generation before a legacy
        // writer can create another store and change the slot order.
        withdrawn(&root, 17).unwrap();
        assert!(!scratch(&root, 17).exists());
        fs::create_dir(root.join("var/lib/lampos-claude")).unwrap();
        prepare_copy(&root, 18, 0).unwrap();
        commit(&root, 18).unwrap();
        begin(&root, true);
        run(&root, || Ok(())).unwrap();
        assert!(!old.exists());
        assert!(stages(&root, None).unwrap().is_empty());
        assert_eq!(
            fs::read(root.join("var/lib/pai-codex/bin")).unwrap(),
            b"entry"
        );
    }

    #[test]
    fn retirement_refuses_a_link_into_another_slot() {
        let (_dir, root) = image();
        prepare_copy(&root, 17, 0).unwrap();
        put_back(&root, 17).unwrap();
        let stage = scratch(&root, 17);
        std::os::unix::fs::symlink("../1", stage.join("0/link")).unwrap();
        assert!(withdrawn(&root, 17).is_err());
        assert!(stage.join("1").exists());
    }

    #[test]
    fn reset_after_reversal_retires_only_withdrawn_copies() {
        let (_dir, root) = image();
        prepare_copy(&root, 17, 0).unwrap();
        put_back(&root, 17).unwrap();
        begin(&root, false);
        run(&root, || Ok(())).unwrap();
        assert!(
            root.join("var/lib/lampos-memory/everyone/kept.jsonl")
                .exists()
        );
        assert!(!scratch(&root, 17).exists());
        assert!(!journal_path(&root).exists());
    }

    #[test]
    fn no_migration_requires_a_real_reset_and_the_update_lock() {
        let (_dir, root) = image();
        assert!(run(&root, || Ok(())).is_err());
        begin(&root, false);
        let record = Records::new(root.join("var/lib/lampos-update"));
        let lock = record.lock().unwrap();
        assert!(run(&root, || Ok(())).is_err());
        drop(lock);
        run(&root, || Ok(())).unwrap();
        fs::write(root.join("var/lib/lampos-setup/done"), b"done").unwrap();
        assert!(run(&root, || Ok(())).is_err());
    }

    #[test]
    fn lost_receipt_cannot_turn_a_retained_backup_into_no_migration() {
        let (_dir, root) = image();
        begin(&root, true);
        assert!(run(&root, || Ok(())).is_err());
    }

    #[test]
    fn pending_transaction_or_unsafe_archive_never_authorizes_retirement() {
        let (_dir, root) = image();
        prepare_copy(&root, 17, 0).unwrap();
        begin(&root, true);
        assert!(run(&root, || Ok(())).is_err());
        commit(&root, 17).unwrap();
        std::os::unix::fs::symlink(
            root.join("var/lib/lampos-memory"),
            root.join("var/lib/.pai-rename-withdrawn-bad"),
        )
        .unwrap();
        assert!(run(&root, || Ok(())).is_err());
        assert!(
            root.join("var/lib/lampos-memory/everyone/kept.jsonl")
                .exists()
        );
        assert!(journal_path(&root).exists());
    }
}

#[cfg(test)]
#[path = "moved_reset.rs"]
mod moved_reset;
