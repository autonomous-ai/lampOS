//! The build's own lampos SDK, with the pure-Python `websockets` it needs, on the lamp as ONE read-only copy
//! for every agent (#6507, #6071): a skill's script runs in whichever Python the engine has (`/usr/bin/python3`
//! has no `websockets`; Hermes's venv has both), so `from lampos import Lamp` must not depend on it.
//!
//! - **The files are this build's own**, embedded in lamp-update when it is built ([`FILES`]:
//!   `crates/tasks/script-helper/src/lampos` and `crates/tasks/script-helper/runtime/websockets`, a list a test holds to the two folders), so
//!   the SDK on a lamp is the one of the build that updated it, with no fetch at run time and nothing from an
//!   index.
//! - **Where:** [`DIR`], `/usr/local/lib/lampos/sdk-python`, root's, folders 0755 and files 0644. The Hermes
//!   namespace leaves `/usr` as it is, so a run reads it and cannot change it (`lamp-tasks` puts it on the run's
//!   `PYTHONPATH`, [`DIR`] as `pai_tasks::skill_task::SDK_PYTHONPATH`).
//! - **Who writes it:** root's one-shot, as it writes Hermes's entry points ([`crate::hermes_install`]):
//!   [`write`] stages a copy beside [`DIR`] and renames it in. [`present`] says the folder holds exactly
//!   [`FILES`]; Hermes counts as missing, and is put there again, while it does not, so a round of a newer
//!   build has the SDK written again at its next one-shot.
use crate::records::write_whole;
use std::{
    collections::BTreeSet,
    fs, io,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
};

include!("sdk_tree_files.rs");

/// Original SDK. A confirmed updater can precede its product by many rounds.
pub const DIR: &str = "/usr/local/lib/lampos/sdk-python";

pub(crate) const PRODUCT: &str = "/usr/local/lib/pai/sdk-python";

pub fn directory(root: &Path) -> &'static str {
    if on(root, "/etc/systemd/system/pai.target").is_file() {
        PRODUCT
    } else {
        DIR
    }
}

// Never let a writer refresh on an installed target change the SDK used
// by the old services. A partial switch is also ineligible. The standalone
// writer retains its original operation on images with no product target.
pub(crate) fn standalone(root: &Path) -> bool {
    ["lampos.target", "pai.target", ".lampos-rename-fence"]
        .iter()
        .all(|name| {
            matches!(fs::symlink_metadata(root.join(crate::writer_unit::FOLDER).join(name)),
                 Err(e) if e.kind() == io::ErrorKind::NotFound)
        })
}

pub fn admitted(root: &Path) -> bool {
    crate::migration::admission::settled(root).is_ok()
        && crate::migration::admission::ordinary(&root.join(crate::writer_unit::FOLDER), true)
            .is_ok()
}

/// Used by the fenced migration and subsequent admitted refreshes. The old
/// SDK stays at its original location even when this step is interrupted.
pub(crate) fn stage_product(root: &Path) -> Result<(), String> {
    let parent = on(root, "/usr/local/lib/pai");
    let mut dir = root.to_path_buf();
    for component in ["usr", "local", "lib", "pai"] {
        dir.push(component);
        if dir == parent
            && matches!(fs::symlink_metadata(&dir), Err(e) if e.kind()==io::ErrorKind::NotFound)
        {
            fs::DirBuilder::new()
                .mode(0o755)
                .create(&dir)
                .map_err(|_| "cannot create SDK parent")?;
            crate::records::sync_parent(&dir).map_err(|_| "cannot persist SDK parent")?;
        }
        let meta = fs::symlink_metadata(&dir).map_err(|_| "missing SDK parent")?;
        if !meta.is_dir()
            // Only /usr and /usr/local on this path can qualify. Keep the
            // library directory and SDK parent strictly owner-writable.
            || (meta.mode() & 0o022 != 0
                && !crate::migration::stock_parent::allowed(
                    root, dir.strip_prefix(root).map_err(|_| "unsafe SDK parent")?, &meta,
                ))
            || meta.uid() != fs::metadata(root).map_err(|_| "missing SDK root")?.uid()
        {
            return Err("unsafe SDK parent".into());
        }
    }
    if !present_at(root, PRODUCT) {
        write_at(root, PRODUCT)?;
    }
    if !present_at(root, PRODUCT) {
        return Err("staged SDK differs".into());
    }
    Ok(())
}

fn on(root: &Path, path: &str) -> PathBuf {
    root.join(path.trim_start_matches('/'))
}

/// Every plain file under `dir`, by its path in the folder; `None` for a link or a name that is not UTF-8.
fn found(dir: &Path, owner: Option<u32>) -> Option<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    let mut folders = vec![(dir.to_path_buf(), String::new())];
    while let Some((folder, prefix)) = folders.pop() {
        for entry in fs::read_dir(&folder).ok()? {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            let path = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            let meta = fs::symlink_metadata(entry.path()).ok()?;
            if owner.is_some_and(|uid| meta.uid() != uid || meta.mode() & 0o022 != 0) {
                return None;
            }
            // Python's own byte-code cache, made by a root run that imported the SDK, is never the build's
            // and never counts against it: otherwise every round would ask for the SDK again (the
            // Reviewer-lead's P3 on #7899). A write replaces the whole folder, cache and all.
            if meta.is_dir() && entry.file_name() == "__pycache__" {
                continue;
            }
            if meta.is_dir() {
                folders.push((entry.path(), path));
            } else if meta.is_file() {
                names.insert(path);
            } else {
                return None;
            }
        }
    }
    Some(names)
}

/// Whether [`DIR`] under `root` holds exactly [`FILES`]: every file there with these bytes, root's alone to
/// write (not group- or world-writable), and no other file or link.
pub fn present(root: &Path) -> bool {
    present_at(root, directory(root))
}

fn present_at(root: &Path, path: &str) -> bool {
    let dir = on(root, path);
    let Ok(owner) = fs::metadata(root).map(|m| m.uid()) else {
        return false;
    };
    if !fs::symlink_metadata(&dir)
        .is_ok_and(|m| m.is_dir() && m.uid() == owner && m.mode() & 0o022 == 0)
    {
        return false;
    }
    let Some(names) = found(&dir, Some(owner)) else {
        return false;
    };
    if names != FILES.iter().map(|(name, _)| (*name).to_owned()).collect() {
        return false;
    }
    FILES.iter().all(|(name, bytes)| {
        let place = dir.join(name);
        fs::symlink_metadata(&place).is_ok_and(|meta| meta.is_file() && meta.mode() & 0o022 == 0)
            && fs::read(&place).is_ok_and(|read| read == *bytes)
    })
}

/// [`FILES`] written to a new folder beside [`DIR`] under `root` (folders 0755, files 0644), then renamed in
/// place of the old one, which is removed. The folder above [`DIR`] must be there.
pub fn write(root: &Path) -> Result<(), String> {
    write_at(root, directory(root))
}

fn write_at(root: &Path, path: &str) -> Result<(), String> {
    let dir = on(root, path);
    let (staged, old) = (
        dir.with_file_name("sdk-python.new"),
        dir.with_file_name("sdk-python.old"),
    );
    let failed = |what: &str, error: io::Error| format!("{what}: {error}");
    let parent = dir.parent().ok_or("no folder above the SDK's")?;
    if !parent.is_dir() {
        return Err(format!("{}: no such folder", parent.display()));
    }
    for leftover in [&staged, &old] {
        if fs::symlink_metadata(leftover).is_ok() {
            fs::remove_dir_all(leftover).map_err(|e| failed(&leftover.display().to_string(), e))?;
        }
    }
    for (name, bytes) in FILES {
        let place = staged.join(name);
        let folder = place.parent().expect("a file has a folder");
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o755)
            .create(folder)
            .map_err(|e| failed(&folder.display().to_string(), e))?;
        write_whole(&place, bytes, 0o644).map_err(|e| failed(&place.display().to_string(), e))?;
    }
    if fs::symlink_metadata(&dir).is_ok() {
        fs::rename(&dir, &old).map_err(|e| failed(&dir.display().to_string(), e))?;
    }
    fs::rename(&staged, &dir).map_err(|e| failed(&dir.display().to_string(), e))?;
    crate::records::sync_parent(&dir).map_err(|e| failed("sync SDK", e))?;
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("lamp-update-sdk-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(on(&root, "/usr/local/lib/lampos")).unwrap();
        root
    }

    /// The embedded list is the folders' files, so a file added to the SDK or the vendored websockets without
    /// making `sdk_tree_files.rs` again fails here.
    #[test]
    fn the_embedded_list_is_every_file_of_both_folders() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut listed = BTreeSet::new();
        for (prefix, folder) in [
            ("lampos", "../tasks/script-helper/src/lampos"),
            ("websockets", "../tasks/script-helper/runtime/websockets"),
        ] {
            let all = found(&here.join(folder), None).unwrap();
            let all: BTreeSet<String> = all
                .into_iter()
                .filter(|name| !name.contains("__pycache__"))
                .map(|name| format!("{prefix}/{name}"))
                .collect();
            listed.extend(all);
        }
        let embedded: BTreeSet<String> = FILES.iter().map(|(name, _)| (*name).to_owned()).collect();
        assert_eq!(
            embedded, listed,
            "make crates/update/src/sdk_tree_files.rs again"
        );
        // The SDK's own entry points are in it.
        for name in [
            "lampos/__init__.py",
            "lampos/client.py",
            "websockets/asyncio/client.py",
        ] {
            assert!(embedded.contains(name), "{name}");
        }
    }

    /// The folder lamp-tasks puts on a run's `PYTHONPATH` (`skill_task::SDK_PYTHONPATH`) is this one.
    #[test]
    fn the_folder_is_the_one_a_runs_pythonpath_names() {
        assert_eq!(DIR, "/usr/local/lib/lampos/sdk-python");
    }

    #[test]
    fn the_sdk_is_written_whole_read_only_and_put_back_when_it_differs() {
        let root = lamp("write");
        assert!(!present(&root));
        write(&root).unwrap();
        assert!(present(&root));
        let dir = on(&root, DIR);
        let client = dir.join("lampos/client.py");
        let mode = |path: &Path| fs::metadata(path).unwrap().mode() & 0o777;
        assert_eq!(mode(&client), 0o644);
        assert_eq!(mode(&dir.join("lampos")), 0o755);
        // No staging or old copy is left.
        assert!(!dir.with_file_name("sdk-python.new").exists());
        assert!(!dir.with_file_name("sdk-python.old").exists());
        // A file changed, one added, one writable by others, a link: each is "not there".
        let same = fs::read(&client).unwrap();
        fs::write(&client, "changed").unwrap();
        assert!(!present(&root));
        write(&root).unwrap();
        assert_eq!(fs::read(&client).unwrap(), same);
        fs::write(dir.join("extra.py"), "x").unwrap();
        assert!(!present(&root));
        write(&root).unwrap();
        assert!(!dir.join("extra.py").exists() && present(&root));
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&client, fs::Permissions::from_mode(0o666)).unwrap();
        assert!(!present(&root));
        write(&root).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", dir.join("lampos/link")).unwrap();
        assert!(!present(&root));
        write(&root).unwrap();
        assert!(present(&root));
        // Python's byte-code cache beside the SDK's files, from a root run that imported it, is no
        // difference (#7899): the SDK is still this build's.
        fs::create_dir_all(dir.join("lampos/__pycache__")).unwrap();
        fs::write(dir.join("lampos/__pycache__/client.cpython-311.pyc"), "pyc").unwrap();
        assert!(present(&root));
        // Written again with a leftover staging folder in the way.
        fs::create_dir_all(dir.with_file_name("sdk-python.new/stale")).unwrap();
        write(&root).unwrap();
        assert!(present(&root));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_lamp_with_no_folder_above_is_an_error_and_nothing_is_made() {
        let root =
            std::env::temp_dir().join(format!("lamp-update-sdk-bare-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        assert!(write(&root).unwrap_err().contains("no such folder"));
        assert!(!present(&root));
        let _ = fs::remove_dir_all(&root);
    }
}
