//! Under the fence, just before the stores are sealed: finish what a cut-off
//! writer would have finished itself, so a leftover it removes anyway never
//! refuses the migration. Only these two shapes, each at its own fixed path:
//! - the Body's first stand cut between its link and its removal, which
//!   leaves `lamp.env` with a second name, `lamp.env.new` (a hard link);
//! - a skill make's folder left in the tasks store, whose home links into
//!   the Hermes store (a link outside the store).
use std::{fs, os::unix::fs::MetadataExt, path::Path};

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

pub(super) fn settle(root: &Path, returning: bool) -> Result<(), String> {
    let (body, store, work) = if returning { RETURN } else { FORWARD };
    first_stand(&root.join(body))?;
    make_folders(&root.join(store), work)
}

/// The first stand writes `lamp.env.new`, links it to `lamp.env`, then
/// removes `lamp.env.new`. A power cut between the two leaves one file with
/// two names, and the first stand never runs again once `lamp.env` exists.
/// Remove `lamp.env.new` only when it is that same file with no third name.
fn first_stand(body: &Path) -> Result<(), String> {
    let env = body.join("lamp.env");
    let new = body.join("lamp.env.new");
    if !fs::symlink_metadata(body).is_ok_and(|m| m.is_dir()) {
        return Ok(());
    }
    let (Ok(kept), Ok(left)) = (fs::symlink_metadata(&env), fs::symlink_metadata(&new)) else {
        return Ok(());
    };
    if kept.is_file()
        && left.is_file()
        && (kept.dev(), kept.ino()) == (left.dev(), left.ino())
        && kept.nlink() == 2
    {
        fs::remove_file(&new).map_err(|_| "cannot finish the first stand's lamp.env")?;
        sync(body)?;
    }
    Ok(())
}

/// lamp-tasks removes the make folders an earlier run left (its `sweep`),
/// but only when it starts again, and the fence may have stopped it in the
/// middle of a make. Remove them the same way: only real folders named
/// `make-*` in the make work folder, never a link, and only when every
/// folder from the store down is a real folder.
fn make_folders(store: &Path, work: &str) -> Result<(), String> {
    let mut at = store.to_path_buf();
    if !fs::symlink_metadata(&at).is_ok_and(|m| m.is_dir()) {
        return Ok(());
    }
    for part in Path::new(work).components() {
        at.push(part);
        if !fs::symlink_metadata(&at).is_ok_and(|m| m.is_dir()) {
            return Ok(());
        }
    }
    let entries = fs::read_dir(&at).map_err(|_| "cannot read the skill make folder")?;
    let mut removed = false;
    for entry in entries {
        let entry = entry.map_err(|_| "cannot read the skill make folder")?;
        if entry.file_name().to_string_lossy().starts_with("make-")
            && entry.file_type().is_ok_and(|kind| kind.is_dir())
        {
            fs::remove_dir_all(entry.path()).map_err(|_| "cannot remove a skill make's folder")?;
            removed = true;
        }
    }
    if removed {
        sync(&at)?;
    }
    Ok(())
}

fn sync(folder: &Path) -> Result<(), String> {
    fs::File::open(folder)
        .and_then(|f| f.sync_all())
        .map_err(|_| "cannot sync a settled folder".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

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
