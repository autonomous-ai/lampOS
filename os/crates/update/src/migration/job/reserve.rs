//! Emergency space on the product volume. Keep this across a process cut:
//! an abandoned recovery must also be able to write its isolation decision.
use crate::records;
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::Path,
};

const DIR: &str = ".migration-reserve";
const INODES: usize = 256;
// The first publication can consume its inode permanently if there was
// no previous PID file. The next daemon needs a fresh inode before rename.
const GUARDS: [&str; 2] = ["guard", "guard-next"];
// One replacement job receipt at the size limit, plus the account files,
// systemd conditions, directories and state needed to reopen the product.
const BYTES: usize = super::switch::MAX as usize + 16 * 1024 * 1024;
const BAD: &str = "cannot reserve migration recovery space";

pub(super) fn present(folder: &Path) -> bool {
    !super::absent(&folder.join(DIR))
}

fn owned(folder: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(folder.join(DIR)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Ok(m) if m.is_dir() && m.mode() & 0o077 == 0 && m.uid() == fs::metadata(folder)?.uid() => {
            Ok(true)
        }
        _ => Err(io::Error::other(BAD)),
    }
}

fn remove(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Ok(m) if m.is_file() && m.nlink() == 1 => fs::remove_file(path).map(|()| true),
        _ => Err(io::Error::other(BAD)),
    }
}

// The guard may need a temporary file before the job can reacquire the lock.
pub(super) fn bootstrap(folder: &Path) -> io::Result<()> {
    if owned(folder)? {
        for name in GUARDS {
            if remove(&folder.join(DIR).join(name))? {
                break;
            }
        }
    }
    Ok(())
}

fn clear(folder: &Path) -> io::Result<()> {
    if !owned(folder)? {
        return Ok(());
    }
    let dir = folder.join(DIR);
    remove(&dir.join("blocks"))?;
    for name in GUARDS {
        remove(&dir.join(name))?;
    }
    for n in 0..INODES {
        remove(&dir.join(n.to_string()))?;
    }
    fs::remove_dir(&dir)?;
    records::sync_folder(folder)
}

pub(super) fn release(folder: &Path) -> Result<(), String> {
    clear(folder).map_err(|_| BAD.into())
}

// A failed reversal can still need its first journal write. Retry only
// when this job actually has an allocation to free and space is low.
pub(super) fn release_failed(folder: &Path, isolation: bool) -> Result<bool, String> {
    let retry = !isolation
        && present(folder)
        && rustix::fs::statvfs(folder)
            .is_ok_and(|v| low(v.f_favail, v.f_bavail.saturating_mul(v.f_frsize)));
    release(folder)?;
    Ok(retry)
}

fn low(inodes: u64, bytes: u64) -> bool {
    inodes < INODES as u64 || bytes < BYTES as u64
}

pub(super) fn prepare(root: &Path, folder: &Path) -> Result<(), String> {
    let volume = fs::metadata(folder).map_err(|_| BAD)?.dev();
    for path in ["etc", "etc/systemd/system", "var/lib"] {
        if !fs::symlink_metadata(root.join(path)).is_ok_and(|m| m.is_dir() && m.dev() == volume) {
            return Err(BAD.into());
        }
    }
    // Only under the updater lock, before stopping anything. Reclaim an
    // interrupted allocation with exactly the reserved names.
    release(folder)?;
    let dir = folder.join(DIR);
    records::create_folder(&dir, 0o700).map_err(|_| BAD)?;
    let allocate = || -> io::Result<()> {
        let create = |name: &str| {
            let file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(dir.join(name))?;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
            Ok::<_, io::Error>(file)
        };
        for n in 0..INODES {
            create(&n.to_string())?;
        }
        for name in GUARDS {
            let mut guard = create(name)?;
            guard.write_all(&[0; 8192])?;
            guard.sync_all()?;
        }
        let mut file = create("blocks")?;
        let chunk = vec![0u8; 1024 * 1024];
        for _ in 0..BYTES / chunk.len() {
            file.write_all(&chunk)?;
        }
        file.sync_all()?;
        if file.metadata()?.blocks() * 512 < BYTES as u64 {
            return Err(io::Error::other(BAD));
        }
        records::sync_folder(&dir)?;
        records::sync_folder(folder)
    };
    if allocate().is_err() {
        release(folder)?;
        return Err(BAD.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_undo_retries_only_with_reclaimable_space() {
        let bytes = BYTES as u64;
        let inodes = INODES as u64;
        assert!(low(0, bytes));
        assert!(low(inodes, 0));
        assert!(!low(inodes, bytes));
        let tmp = tempfile::tempdir().unwrap();
        let reserve = tmp.path().join(DIR);
        fs::create_dir(&reserve).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&reserve, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(!release_failed(tmp.path(), true).unwrap());
        assert!(!present(tmp.path()));
        assert!(!release_failed(tmp.path(), false).unwrap());
    }

    #[test]
    fn durable_blocks_and_inodes_remain_available_after_guard_restart() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let folder = root.join("var/lib/lampos-update");
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(root.join("etc/systemd/system")).unwrap();
        prepare(root, &folder).unwrap();
        let dir = folder.join(DIR);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), INODES + 3);
        bootstrap(&folder).unwrap();
        assert!(!dir.join("guard").exists());
        assert_eq!(fs::metadata(dir.join("guard-next")).unwrap().len(), 8192);
        bootstrap(&folder).unwrap();
        assert!(!dir.join("guard-next").exists());
        // Further attempts cannot consume the isolated recovery allocation.
        bootstrap(&folder).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), INODES + 1);
        assert!(fs::metadata(dir.join("blocks")).unwrap().blocks() * 512 >= BYTES as u64);
        release(&folder).unwrap();
        release(&folder).unwrap();
        assert!(!dir.exists());
        std::os::unix::fs::symlink(root, &dir).unwrap();
        assert!(release(&folder).is_err());
    }
}
