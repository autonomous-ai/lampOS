//! Private-store leaves are published by the transaction. Only the fixed
//! empty product parents below can be missing on a stock legacy installation.
use super::{Graph, helpers::path};
use crate::records;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs, io,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::Path,
};

// Systemd drop-in directories belong to the fence, /opt/pai to programs,
// and /var/lib/private already exists when a DynamicUser store is present.
const DIRS: &[(&str, u32)] = &[
    ("/var/lib/pai", 0o755),
    ("/var/lib/pai-setup", 0o700),
    ("/etc/pai", 0o755),
    ("/etc/pai/body", 0o755),
    ("/etc/pai/policy", 0o755),
    ("/etc/pai/setup", 0o755),
    ("/etc/pai/skills", 0o755),
];
// A unit drop-in the move carries as a store (private_stores `stores!`)
// lands in its new unit's folder. The fence makes that folder only for units
// in its graph, and the image's speaker unit isn't one: a lamp with a factory
// speaker drop-in failed with "invalid migration parent" (Jade, 22140,
// #9961). Made, like the parents above, only when the old one is there.
const UNIT_PARENTS: &[(&str, &str)] = &[
    (
        "/etc/systemd/system/lamp-cmedia-speaker.service.d",
        "/etc/systemd/system/pai-cmedia-speaker.service.d",
    ),
    (
        "/etc/systemd/system/lamp-peek.service.d",
        "/etc/systemd/system/pai-peek.service.d",
    ),
];
// Program staging creates this parent. It can be retired only after the
// authenticated program inventory has been withdrawn.
const PROGRAMS: &str = "/opt/pai";
const BAD: &str = "invalid private store parent";

#[derive(Default, Serialize, Deserialize)]
pub(in crate::migration) struct Parents(BTreeSet<String>);

fn missing(root: &Path, dir: &str) -> Result<bool, String> {
    // Check the last component too, including ownership and write bits.
    let child = path(root, &format!("{dir}/check"), false)?;
    match fs::symlink_metadata(child.parent().ok_or(BAD)?) {
        Ok(m) if m.is_dir() => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
        _ => Err(BAD.into()),
    }
}

impl Parents {
    pub(in crate::migration) fn capture(root: &Path) -> Result<Self, String> {
        let mut absent = BTreeSet::new();
        for &(dir, _) in DIRS {
            if missing(root, dir)? {
                absent.insert(dir.into());
            }
        }
        if missing(root, PROGRAMS)? {
            absent.insert(PROGRAMS.into());
        }
        for &(old, new) in UNIT_PARENTS {
            if !missing(root, old)? && missing(root, new)? {
                absent.insert(new.into());
            }
        }
        Ok(Self(absent))
    }

    pub(in crate::migration) fn create(&self, root: &Path) -> Result<(), String> {
        for &(dir, mode) in DIRS {
            if missing(root, dir)? != self.0.contains(dir) {
                return Err(BAD.into());
            }
            if self.0.contains(dir) {
                let folder = path(root, dir, false)?;
                fs::DirBuilder::new()
                    .mode(mode)
                    .create(&folder)
                    .and_then(|()| fs::set_permissions(&folder, fs::Permissions::from_mode(mode)))
                    .and_then(|()| records::sync_parent(&folder))
                    .map_err(|_| format!("cannot create {dir}"))?;
            }
        }
        for &(_, dir) in UNIT_PARENTS {
            // The fence may have made it already, for a unit in its graph.
            if self.0.contains(dir) && missing(root, dir)? {
                let folder = path(root, dir, false)?;
                fs::DirBuilder::new()
                    .mode(0o755)
                    .create(&folder)
                    .and_then(|()| fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)))
                    .and_then(|()| records::sync_parent(&folder))
                    .map_err(|_| format!("cannot create {dir}"))?;
            }
        }
        Ok(())
    }

    pub(in crate::migration) fn record_units(
        &mut self,
        root: &Path,
        graph: &Graph<'_>,
    ) -> Result<(), String> {
        for dir in graph.unit_dirs() {
            if missing(root, &dir)? {
                self.0.insert(dir);
            }
        }
        Ok(())
    }

    pub(in crate::migration) fn undo_units(
        &self,
        root: &Path,
        graph: &Graph<'_>,
    ) -> Result<(), String> {
        for dir in graph.unit_dirs() {
            self.remove_empty(root, &dir)?;
        }
        Ok(())
    }

    pub(in crate::migration) fn undo(&self, root: &Path) -> Result<(), String> {
        // Only compiled paths, never a path supplied by the receipt.
        let units = UNIT_PARENTS.iter().map(|&(_, dir)| dir);
        for dir in units
            .chain(DIRS.iter().rev().map(|&(dir, _)| dir))
            .chain([PROGRAMS])
        {
            self.remove_empty(root, dir)?;
        }
        Ok(())
    }

    fn remove_empty(&self, root: &Path, dir: &str) -> Result<(), String> {
        if self.0.contains(dir) && !missing(root, dir)? {
            let folder = path(root, dir, false)?;
            match fs::remove_dir(&folder) {
                Ok(()) => records::sync_parent(&folder).map_err(|_| BAD)?,
                Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => (),
                Err(_) => return Err(BAD.into()),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migration::transaction;
    use std::os::unix::fs::symlink;

    #[test]
    fn stock_setup_and_skills_publish_without_guest_parents_and_retry() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for name in [
            "var/lib/lampos-setup",
            "var/lib/lampos-update",
            "var/lib/lampOS/skills",
            "etc/lampOS/body",
            "etc/systemd/system/lamp-cmedia-speaker.service.d",
        ] {
            fs::create_dir_all(root.join(name)).unwrap();
        }
        fs::write(root.join("var/lib/lampos-setup/done"), b"done").unwrap();
        fs::write(root.join("etc/lampOS/body/lamp.env"), b"poses").unwrap();
        // Jade (22140): a factory speaker drop-in, whose unit isn't fenced.
        let speaker = "systemd/system/lamp-cmedia-speaker.service.d/zzz-loudness-boost.conf";
        fs::write(root.join("etc").join(speaker), b"boost").unwrap();
        assert_eq!(
            transaction::prepare(&root, 17, 0).unwrap_err(),
            "invalid migration parent /etc/pai (missing)"
        );
        for _ in 0..2 {
            let parents = Parents::capture(&root).unwrap();
            parents.create(&root).unwrap();
            transaction::prepare(&root, 17, 0).unwrap();
            assert_eq!(
                fs::read(root.join("var/lib/pai-setup/done")).unwrap(),
                b"done"
            );
            assert!(root.join("var/lib/pai/skills").is_dir());
            assert_eq!(
                fs::read(root.join("etc/pai/body/lamp.env")).unwrap(),
                b"poses"
            );
            let moved = speaker.replace("lamp-cmedia", "pai-cmedia");
            assert_eq!(fs::read(root.join("etc").join(&moved)).unwrap(), b"boost");
            transaction::put_back(&root, 17).unwrap();
            transaction::retire::withdrawn(&root, 17).unwrap();
            parents.undo(&root).unwrap();
            parents.undo(&root).unwrap();
            for &(dir, _) in DIRS {
                assert!(missing(&root, dir).unwrap());
            }
            assert!(missing(&root, UNIT_PARENTS[0].1).unwrap());
            assert!(!missing(&root, UNIT_PARENTS[0].0).unwrap());
            assert!(
                missing(&root, UNIT_PARENTS[1].1).unwrap(),
                "no peek drop-in, none made"
            );
        }
    }

    #[test]
    fn parent_recovery_preserves_existing_and_nonempty_directories_and_refuses_links() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("etc/pai")).unwrap();
        fs::create_dir_all(root.join("var/lib")).unwrap();
        let parents = Parents::capture(&root).unwrap();
        fs::create_dir(root.join("var/lib/pai")).unwrap();
        parents.undo(&root).unwrap();
        assert!(!root.join("var/lib/pai").exists());
        parents.create(&root).unwrap();
        fs::write(root.join("etc/pai/body/local"), b"keep").unwrap();
        parents.undo(&root).unwrap();
        assert!(root.join("etc/pai/body/local").exists());
        symlink(root.join("etc/pai/body"), root.join("etc/pai/setup")).unwrap();
        assert!(parents.undo(&root).is_err());
        assert!(Parents::capture(&root).is_err());
    }
}
