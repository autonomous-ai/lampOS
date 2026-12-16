//! A kept rename leaves the old store under the same numeric owner. Forget
//! there first so a failure leaves the live identity available for a retry.
//! Never run normal startup, import, retention or repair on a backup.
use super::*;
use std::os::unix::fs::MetadataExt;

fn present(path: &Path, directory: bool) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if directory && m.is_dir() => Ok(true),
        Ok(m) if !directory && m.is_file() && m.nlink() == 1 => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        _ => Err(io::Error::other("unsafe retained memory path")),
    }
}

fn database(path: &Path) -> Result<Option<Connection>> {
    if !present(path, false)? {
        return Ok(None);
    }
    for suffix in ["-journal", "-wal", "-shm"] {
        let mut sidecar = path.as_os_str().to_owned();
        sidecar.push(suffix);
        present(Path::new(&sidecar), false)?;
    }
    let db = Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    db.busy_timeout(std::time::Duration::from_millis(50))?;
    let version: u64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > 1 {
        return Err(bad("unsupported retained memory"));
    }
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=DELETE; PRAGMA synchronous=EXTRA; PRAGMA fullfsync=ON; PRAGMA secure_delete=ON; PRAGMA temp_store=MEMORY;")?;
    Ok(Some(db))
}

pub(crate) fn forget(live: &Path, person: &Person, rules: &Person, now: u64) -> Result<()> {
    if !live.ends_with("var/lib/pai-memory") {
        return Ok(());
    }
    let dir = live.with_file_name("lampos-memory");
    if !present(&dir, true)? {
        return Ok(());
    }
    let held = File::open(&dir)?;
    held.try_lock().map_err(|_| bad("retained memory busy"))?;
    if let Some(mut db) = database(&dir.join(DATABASE))? {
        // Days normally creates this connection-local work table at startup.
        db.execute_batch("CREATE TEMP TABLE doomed(rid INTEGER PRIMARY KEY);")?;
        erase_person(&mut db, person, rules, now)?;
    }
    let tiers = dir.join(crate::tiers::DIR);
    let has_tiers = present(&tiers, true)?;
    let mut mirror = if has_tiers {
        database(&tiers.join("mirror.sqlite3"))?
    } else {
        None
    };
    for owner in [person, rules] {
        let scope = owner.as_str();
        let legacy = dir.join(scope);
        if present(&legacy, true)? {
            fs::remove_dir_all(legacy)?;
        }
        if has_tiers {
            for suffix in ["", "-journal", "-wal", "-shm", ".forget-key", ".lock"] {
                let file = tiers.join(format!("{scope}.sqlite3{suffix}"));
                if present(&file, false)? {
                    fs::remove_file(file)?;
                }
            }
            if let Some(db) = &mut mirror {
                let tx = db.transaction()?;
                tx.execute("DELETE FROM map WHERE scope=?1", [scope])?;
                tx.execute("DELETE FROM nights WHERE scope=?1", [scope])?;
                tx.commit()?;
            }
        }
    }
    if has_tiers {
        File::open(tiers)?.sync_all()?;
    }
    remove_set_aside(&dir, None)?;
    held.sync_all()?;
    Ok(())
}
