//! The owner's yes to a skill seeing the camera's picture ([`crate::CAMERA_FILE`], #3504's piece C) and to its hearing
//! `humans/doing_more` ([`crate::SEEN_MORE_FILE`], #6543), kept in a folder of their own that only root writes:
//! [`FOLDER_NAME`] beside the skills' state folder (`/var/lib/lampos-skills-consent` on a lamp). The manage helper,
//! run as root, is their one writer ([`keep`]); the running program, `lamp-cloud`'s skills page and the helper
//! itself read them only by handle ([`read`]), and anything they can't show to be root's own counts as no yes.
//!
//! Before, they were kept in the skills' state folder, which `lamp-skills` (user `lampos`) owns; the helper copies
//! what was there once ([`move_once`]), as `lamp-skills.service` starts, and the old files are then never read.
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// The folder's name, beside the skills' state folder (`/var/lib/lampos-skills-state`).
pub const FOLDER_NAME: &str = "lampos-skills-consent";
/// The most a kept file is read: one skill's name a line.
const MOST_BYTES: u64 = 64 << 10;

/// The folder beside `state`, the skills' state folder.
pub fn folder_beside(state: &Path) -> PathBuf {
    state.with_file_name(FOLDER_NAME)
}

/// The file `which` ([`crate::CAMERA_FILE`] or [`crate::SEEN_MORE_FILE`]) for `state`.
pub fn file(state: &Path, which: &str) -> PathBuf {
    folder_beside(state).join(which)
}

/// Whether `uid` may own the folder or a file in it: root, or this process itself (the helper is root; a test
/// runs as its own user). A reader that isn't root may then also take a file of its own user, but the folder,
/// root's and written by nobody else, holds none.
fn owner_ok(uid: u32) -> bool {
    uid == 0 || uid == rustix::process::geteuid().as_raw()
}

/// Whether `meta`'s owner and mode keep it root's alone: an owner [`owner_ok`] takes, and no write for its group
/// or others.
fn kept_alone(meta: &fs::Metadata) -> bool {
    owner_ok(meta.uid()) && meta.mode() & 0o022 == 0
}

/// The folder, if it is one that only root writes: not a link, a folder, [`kept_alone`]. Missing is `Ok(false)`.
fn folder_ok(folder: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(folder) {
        Ok(meta) if meta.is_dir() && kept_alone(&meta) => Ok(true),
        Ok(_) => Err(io::Error::other(format!(
            "{} is not a folder only root writes",
            folder.display()
        ))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// The names kept as `which` for `state`, read by handle: the folder only root writes, the file opened once
/// without following a link or waiting on a FIFO (`O_NOFOLLOW | O_NONBLOCK`) and judged by its own `fstat` (a
/// regular file, [`kept_alone`], at most [`MOST_BYTES`]). No folder or no file is no yes; anything else is an
/// error, which every caller takes as no yes (closed).
pub fn read(state: &Path, which: &str) -> io::Result<BTreeSet<String>> {
    let folder = folder_beside(state);
    if !folder_ok(&folder)? {
        return Ok(BTreeSet::new());
    }
    read_file(&folder.join(which), true)
}

/// The names in the file at `path`, opened once without following a link or waiting on a FIFO
/// (`O_NOFOLLOW | O_NONBLOCK`) and judged by its own `fstat`: a regular file of at most [`MOST_BYTES`], read to at
/// most that, and with `own`, [`kept_alone`]. No file is none.
fn read_file(path: &Path, own: bool) -> io::Result<BTreeSet<String>> {
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(error) => return Err(error),
    };
    let meta = file.metadata()?;
    if !meta.is_file() || (own && !kept_alone(&meta)) || meta.len() > MOST_BYTES {
        return Err(io::Error::other(format!(
            "{} is not a file only root writes, of at most {MOST_BYTES} bytes",
            path.display()
        )));
    }
    let mut text = String::new();
    file.take(MOST_BYTES + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MOST_BYTES {
        return Err(io::Error::other(format!("{} is too long", path.display())));
    }
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|name| crate::plain_name(name))
        .map(str::to_owned)
        .collect())
}

/// `names` kept as `which` for `state`, whole (`crate::keep_names`): the folder made first if missing (0755), and
/// written only once it is one only root writes. The manage helper's alone.
pub fn keep(state: &Path, which: &str, names: &BTreeSet<String>) -> io::Result<()> {
    let folder = folder_beside(state);
    if !folder_ok(&folder)? {
        fs::DirBuilder::new().mode(0o755).create(&folder)?;
        if !folder_ok(&folder)? {
            return Err(io::Error::other(format!(
                "{} was not made",
                folder.display()
            )));
        }
    }
    crate::keep_names(&folder.join(which), names)
}

/// What was kept in the state folder before ([`crate::CAMERA_FILE`] and [`crate::SEEN_MORE_FILE`] in `state`),
/// copied once into the folder only root writes, for each one not there yet; the old file is then never read.
/// What it did, for the journal.
pub fn move_once(state: &Path) -> io::Result<String> {
    // The folder first, whatever the old files hold: the manage helper can't make it later (`/var/lib` is read-only
    // to it under `ProtectSystem=strict`), so an old file refused below must not leave the yes with nowhere to be
    // kept (Reviewer 1's P3 on #10354).
    let folder = folder_beside(state);
    if !folder_ok(&folder)? {
        fs::DirBuilder::new().mode(0o755).create(&folder)?;
    }
    let mut said = Vec::new();
    for which in [crate::CAMERA_FILE, crate::SEEN_MORE_FILE] {
        if folder_ok(&folder_beside(state))? && fs::symlink_metadata(file(state, which)).is_ok() {
            said.push(format!("{which}: already kept"));
            continue;
        }
        // The old file is `lampos`'s by design, so no owner rule; but root reads it as the new ones are read:
        // never a FIFO it would wait on, never more than the bound (Reviewer 1's point on #10354).
        let old = read_file(&state.join(which), false)?;
        keep(state, which, &old)?;
        said.push(format!("{which}: {} name(s) kept", old.len()));
    }
    Ok(said.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("lamp-skills-consent-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("lampos-skills-state")).unwrap();
        dir
    }

    fn names(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_yes_is_kept_and_read_back_in_the_folder_only_root_writes() {
        let dir = scratch("kept");
        let state = dir.join("lampos-skills-state");
        assert_eq!(
            read(&state, crate::CAMERA_FILE).unwrap(),
            names(&[]),
            "no folder: no yes"
        );
        keep(&state, crate::CAMERA_FILE, &names(&["eyes"])).unwrap();
        assert_eq!(
            file(&state, crate::CAMERA_FILE),
            dir.join(FOLDER_NAME).join(crate::CAMERA_FILE)
        );
        assert_eq!(read(&state, crate::CAMERA_FILE).unwrap(), names(&["eyes"]));
        let mode = fs::metadata(dir.join(FOLDER_NAME)).unwrap().mode() & 0o777;
        assert_eq!(mode, 0o755);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_link_a_fifo_a_writable_file_or_folder_and_a_long_file_are_no_yes() {
        let dir = scratch("refused");
        let state = dir.join("lampos-skills-state");
        keep(&state, crate::CAMERA_FILE, &names(&["eyes"])).unwrap();
        let kept = file(&state, crate::CAMERA_FILE);
        // A file others may write.
        fs::set_permissions(&kept, fs::Permissions::from_mode(0o666)).unwrap();
        assert!(read(&state, crate::CAMERA_FILE).is_err());
        fs::set_permissions(&kept, fs::Permissions::from_mode(0o644)).unwrap();
        // A link in its place, to a file that holds a yes.
        let elsewhere = dir.join("elsewhere");
        fs::write(&elsewhere, "eyes\n").unwrap();
        fs::remove_file(&kept).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &kept).unwrap();
        assert!(read(&state, crate::CAMERA_FILE).is_err());
        fs::remove_file(&kept).unwrap();
        // A FIFO: refused at once, never waited on.
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&kept)
                .status()
                .unwrap()
                .success()
        );
        let began = std::time::Instant::now();
        assert!(read(&state, crate::CAMERA_FILE).is_err());
        assert!(began.elapsed() < std::time::Duration::from_secs(1));
        fs::remove_file(&kept).unwrap();
        // Over the bound.
        fs::write(&kept, "a\n".repeat((MOST_BYTES as usize) / 2 + 1)).unwrap();
        assert!(read(&state, crate::CAMERA_FILE).is_err());
        fs::write(&kept, "eyes\n").unwrap();
        // A folder others may write.
        fs::set_permissions(dir.join(FOLDER_NAME), fs::Permissions::from_mode(0o777)).unwrap();
        assert!(read(&state, crate::CAMERA_FILE).is_err());
        assert!(keep(&state, crate::CAMERA_FILE, &names(&["eyes"])).is_err());
        fs::set_permissions(dir.join(FOLDER_NAME), fs::Permissions::from_mode(0o755)).unwrap();
        // A link as the folder.
        fs::rename(dir.join(FOLDER_NAME), dir.join("moved")).unwrap();
        std::os::unix::fs::symlink(dir.join("moved"), dir.join(FOLDER_NAME)).unwrap();
        assert!(read(&state, crate::CAMERA_FILE).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_old_file_that_is_a_fifo_or_too_long_is_refused_at_once_and_nothing_is_kept() {
        let dir = scratch("old-refused");
        let state = dir.join("lampos-skills-state");
        let old = state.join(crate::CAMERA_FILE);
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&old)
                .status()
                .unwrap()
                .success()
        );
        let began = std::time::Instant::now();
        assert!(move_once(&state).is_err());
        assert!(began.elapsed() < std::time::Duration::from_secs(1));
        assert!(!file(&state, crate::CAMERA_FILE).exists());
        // The folder is made all the same, so the helper can keep a new yes there.
        assert!(folder_ok(&folder_beside(&state)).unwrap());
        keep(&state, crate::CAMERA_FILE, &names(&["eyes"])).unwrap();
        fs::remove_file(file(&state, crate::CAMERA_FILE)).unwrap();
        fs::remove_file(&old).unwrap();
        fs::write(&old, "a\n".repeat((MOST_BYTES as usize) / 2 + 1)).unwrap();
        assert!(move_once(&state).is_err());
        assert!(!file(&state, crate::CAMERA_FILE).exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_old_yes_is_copied_once_and_then_never_read() {
        let dir = scratch("moved");
        let state = dir.join("lampos-skills-state");
        fs::write(state.join(crate::CAMERA_FILE), "eyes\nnot a name!\n").unwrap();
        fs::write(state.join(crate::SEEN_MORE_FILE), "coach\n").unwrap();
        let said = move_once(&state).unwrap();
        assert_eq!(said, "camera: 1 name(s) kept; seen_more: 1 name(s) kept");
        assert_eq!(read(&state, crate::CAMERA_FILE).unwrap(), names(&["eyes"]));
        assert_eq!(
            read(&state, crate::SEEN_MORE_FILE).unwrap(),
            names(&["coach"])
        );
        // The old file changed after: never read again, and not copied again.
        fs::write(state.join(crate::CAMERA_FILE), "eyes\nwatcher\n").unwrap();
        assert_eq!(
            move_once(&state).unwrap(),
            "camera: already kept; seen_more: already kept"
        );
        assert_eq!(read(&state, crate::CAMERA_FILE).unwrap(), names(&["eyes"]));
        fs::remove_dir_all(&dir).unwrap();
    }
}
