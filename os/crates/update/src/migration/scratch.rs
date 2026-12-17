//! Under the fence, just before the stores are sealed: finish what a cut-off
//! writer would have finished itself, so a leftover it removes anyway never
//! refuses the migration. Only these two shapes, each at its own fixed path:
//! - the Body's first stand cut between its link and its removal, which
//!   leaves `lamp.env` with a second name, `lamp.env.new` (a hard link);
//! - a skill make's folder left in the tasks store, whose home links into
//!   the Hermes store (a link outside the store).
//!
//! It runs as root inside folders that other accounts own, so every step
//! is taken by handle: each folder is opened without following a link, and
//! each entry is checked and removed under its own folder's handle. A step
//! swapped for a link fails to open and leaves everything in place.
use rustix::{
    fd::OwnedFd,
    fs::{self as at, AtFlags, FileType, Mode, OFlags},
    io::Errno,
};
use std::{ffi::OsStr, os::unix::ffi::OsStrExt, path::Path};

/// The forward direction's paths, then the return's.
const FORWARD: (&str, &str, &str) = (
    "etc/lampOS/body",
    "var/lib/lampos-tasks",
    "harnesses/lamp-tasks/lamp",
);
const RETURN: (&str, &str, &str) = (
    "etc/pai/body",
    "var/lib/pai-tasks",
    "harnesses/pai-tasks/lamp",
);
/// Deeper than any make folder's tree; a deeper one is left for the seal.
const MOST_DEPTH: usize = 64;

pub(super) fn settle(root: &Path, returning: bool) -> Result<(), String> {
    let (body, store, work) = if returning { RETURN } else { FORWARD };
    first_stand(root, body).map_err(|_| "cannot finish the first stand's lamp.env")?;
    make_folders(root, store, work).map_err(|_| "cannot remove a skill make's folder".into())
}

/// The folder at `path` under `root`, opened step by step without following
/// a link. `None` when a step is missing, not a folder, or a link.
fn walk(root: &Path, path: &str) -> std::io::Result<Option<OwnedFd>> {
    let mut dir = at::open(
        root,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    for part in path.split('/') {
        dir = match open_dir(&dir, part) {
            Ok(next) => next,
            Err(Errno::NOENT | Errno::NOTDIR | Errno::LOOP) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
    }
    Ok(Some(dir))
}

fn open_dir<P: rustix::path::Arg>(dir: &OwnedFd, name: P) -> rustix::io::Result<OwnedFd> {
    at::openat(
        dir,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
}

/// The first stand writes `lamp.env.new`, links it to `lamp.env`, then
/// removes `lamp.env.new`. A power cut between the two leaves one file with
/// two names, and the first stand never runs again once `lamp.env` exists.
/// Remove `lamp.env.new` only when it is that same file with no third name.
fn first_stand(root: &Path, body: &str) -> std::io::Result<()> {
    let Some(dir) = walk(root, body)? else {
        return Ok(());
    };
    let stat = |name| at::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW);
    let (Ok(kept), Ok(left)) = (stat("lamp.env"), stat("lamp.env.new")) else {
        return Ok(());
    };
    let file = |st: &at::Stat| FileType::from_raw_mode(st.st_mode) == FileType::RegularFile;
    if file(&kept)
        && file(&left)
        && (kept.st_dev, kept.st_ino) == (left.st_dev, left.st_ino)
        && kept.st_nlink == 2
    {
        at::unlinkat(&dir, "lamp.env.new", AtFlags::empty())?;
        at::fsync(&dir)?;
    }
    Ok(())
}

/// lamp-tasks removes the make folders an earlier run left (its `sweep`),
/// but only when it starts again, and the fence may have stopped it in the
/// middle of a make. Remove them the same way: only real folders named
/// `make-*` in the make work folder, never a link, and only when every
/// folder from the root down is a real folder.
fn make_folders(root: &Path, store: &str, work: &str) -> std::io::Result<()> {
    let Some(dir) = walk(root, &format!("{store}/{work}"))? else {
        return Ok(());
    };
    let mut removed = false;
    for name in names(&dir)? {
        if name.as_bytes().starts_with(b"make-") && is_dir(&dir, &name)? {
            remove_tree(&dir, &name, 0)?;
            removed = true;
        }
    }
    if removed {
        at::fsync(&dir)?;
    }
    Ok(())
}

fn names(dir: &OwnedFd) -> std::io::Result<Vec<std::ffi::OsString>> {
    let mut names = vec![];
    for entry in at::Dir::read_from(dir)? {
        let entry = entry?;
        let name = OsStr::from_bytes(entry.file_name().to_bytes());
        if name != "." && name != ".." {
            names.push(name.to_owned());
        }
    }
    Ok(names)
}

fn is_dir(dir: &OwnedFd, name: &OsStr) -> std::io::Result<bool> {
    let st = at::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
    Ok(FileType::from_raw_mode(st.st_mode) == FileType::Directory)
}

/// Remove the folder `name` in `parent` and everything in it, each entry
/// under its own folder's handle. A link is removed, never followed.
fn remove_tree(parent: &OwnedFd, name: &OsStr, depth: usize) -> std::io::Result<()> {
    if depth > MOST_DEPTH {
        return Err(Errno::LOOP.into());
    }
    let dir = open_dir(parent, name)?;
    for child in names(&dir)? {
        if is_dir(&dir, &child)? {
            remove_tree(&dir, &child, depth + 1)?;
        } else {
            at::unlinkat(&dir, child.as_os_str(), AtFlags::empty())?;
        }
    }
    drop(dir);
    at::unlinkat(parent, name, AtFlags::REMOVEDIR)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{MetadataExt, symlink},
    };

    fn tree() -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        (tmp, root)
    }

    /// A power cut inside the first stand: `lamp.env.new` is `lamp.env`'s
    /// second name. It goes, and `lamp.env` keeps its bytes as one name.
    /// Any other `lamp.env.new` stays, as does a third name.
    #[test]
    fn a_cut_first_stand_loses_only_its_second_name() {
        for returning in [false, true] {
            let (_tmp, root) = tree();
            let body = root.join(if returning { RETURN.0 } else { FORWARD.0 });
            fs::create_dir_all(&body).unwrap();
            let env = body.join("lamp.env");
            let new = body.join("lamp.env.new");
            fs::write(&new, "LAMP_STAND=1\n").unwrap();
            fs::hard_link(&new, &env).unwrap();
            settle(&root, returning).unwrap();
            assert!(!new.exists());
            assert_eq!(fs::read_to_string(&env).unwrap(), "LAMP_STAND=1\n");
            assert_eq!(fs::metadata(&env).unwrap().nlink(), 1);
            // Another file of that name is not the first stand's.
            fs::write(&new, "other\n").unwrap();
            settle(&root, returning).unwrap();
            assert_eq!(fs::read_to_string(&new).unwrap(), "other\n");
            // A third name means something else linked it: leave all three.
            fs::remove_file(&new).unwrap();
            fs::hard_link(&env, &new).unwrap();
            fs::hard_link(&env, body.join("third")).unwrap();
            settle(&root, returning).unwrap();
            assert!(new.exists());
            // The other direction's paths are never touched.
            fs::remove_file(body.join("third")).unwrap();
            settle(&root, !returning).unwrap();
            assert!(new.exists());
        }
    }

    /// A make cut off by the fence leaves `make-<run>` with links into the
    /// Hermes store. Only real `make-*` folders go; other entries, links
    /// named `make-*` and their targets stay. A linked step on the way down
    /// leaves everything alone.
    #[test]
    fn a_cut_skill_make_folder_goes_and_nothing_else() {
        for returning in [false, true] {
            let (_tmp, root) = tree();
            let (_, store, work) = if returning { RETURN } else { FORWARD };
            let folder = root.join(store).join(work);
            let make = folder.join("make-r1/home/.hermes");
            fs::create_dir_all(&make).unwrap();
            symlink("/var/lib/lampos-hermes/tools", make.join("tools")).unwrap();
            fs::write(folder.join("make-notes"), "kept").unwrap();
            let outside = root.join("outside");
            fs::create_dir_all(outside.join("make-x")).unwrap();
            symlink(&outside, folder.join("make-link")).unwrap();
            // A link inside the make folder is removed, never followed.
            symlink(&outside, folder.join("make-r1/out")).unwrap();
            fs::create_dir_all(folder.join("other")).unwrap();
            settle(&root, !returning).unwrap();
            assert!(folder.join("make-r1").exists());
            settle(&root, returning).unwrap();
            assert!(!folder.join("make-r1").exists());
            assert!(folder.join("make-notes").exists());
            assert!(fs::symlink_metadata(folder.join("make-link")).is_ok());
            assert!(outside.join("make-x").exists());
            assert!(folder.join("other").exists());
            // A linked step: harnesses replaced by a link to a folder holding
            // a make folder. Nothing is removed through it.
            let harnesses = root.join(store).join("harnesses");
            let moved = root.join("moved");
            fs::rename(&harnesses, &moved).unwrap();
            fs::create_dir_all(
                moved
                    .join(work.trim_start_matches("harnesses/"))
                    .join("make-r2"),
            )
            .unwrap();
            symlink(&moved, &harnesses).unwrap();
            settle(&root, returning).unwrap();
            assert!(
                moved
                    .join(work.trim_start_matches("harnesses/"))
                    .join("make-r2")
                    .exists()
            );
        }
    }

    /// A lamp with neither shape, or without the folders at all, is fine.
    #[test]
    fn nothing_to_settle_is_not_an_error() {
        let (_tmp, root) = tree();
        settle(&root, false).unwrap();
        settle(&root, true).unwrap();
    }
}
