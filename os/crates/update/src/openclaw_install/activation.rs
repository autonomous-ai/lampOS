//! Switch only OpenClaw's two runtime directories. The caller has stopped
//! the gateway and holds the install lock through the switch or rollback.

use super::{PLACE, on, staged::STAGE};
use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, FileType, Mode, OFlags, RenameFlags, open, renameat_with, statat},
    io::Errno,
};
use std::path::Path;

/// Dropping the handle keeps the new trees. Rollback is explicit so it
/// can only run while the caller has the gateway stopped.
pub(super) struct Activation {
    live: OwnedFd,
    stage: OwnedFd,
    changed: Vec<(&'static str, RenameFlags)>,
}

/// A populated live name never disappears, even between syscalls. Its
/// previous tree (or link) takes the staged name in that same operation.
impl Activation {
    pub(super) fn open(root: &Path) -> Result<Self, String> {
        let directory = |path: &str| {
            open(
                on(root, path),
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(|error| format!("open {path} for the OpenClaw switch: {error}"))
        };
        Ok(Self {
            live: directory(PLACE)?,
            stage: directory(STAGE)?,
            changed: Vec::with_capacity(2),
        })
    }

    pub(super) fn switch(&mut self) -> Result<(), String> {
        for name in ["node", "npm"] {
            self.switch_tree(name)?;
        }
        self.sync_directories()
    }

    fn sync_directories(&self) -> Result<(), String> {
        for dir in [&self.live, &self.stage] {
            rustix::fs::fsync(dir)
                .map_err(|e| format!("persist OpenClaw directory exchange: {e}"))?;
        }
        Ok(())
    }

    fn switch_tree(&mut self, name: &'static str) -> Result<(), String> {
        let file = statat(&self.stage, name, AtFlags::SYMLINK_NOFOLLOW)
            .map_err(|error| format!("inspect {STAGE}/{name}: {error}"))?;
        if FileType::from_raw_mode(file.st_mode) != FileType::Directory {
            return Err(format!("{STAGE}/{name} must be a directory"));
        }
        let rename = |flags| renameat_with(&self.stage, name, &self.live, name, flags);
        let flags = match rename(RenameFlags::EXCHANGE) {
            Ok(()) => RenameFlags::EXCHANGE,
            Err(Errno::NOENT) => {
                rename(RenameFlags::NOREPLACE)
                    .map_err(|error| format!("install {PLACE}/{name}: {error}"))?;
                RenameFlags::NOREPLACE
            }
            Err(error) => return Err(format!("exchange {PLACE}/{name}: {error}")),
        };
        self.changed.push((name, flags));
        Ok(())
    }

    /// Whether no exchange is left to reverse: the stage then holds only
    /// the candidate's trees, never the prior runtime.
    pub(super) fn restored(&self) -> bool {
        self.changed.is_empty()
    }

    /// Reverse successful renames in reverse order. A failed rollback
    /// keeps its entry here so the caller can retry it.
    pub(super) fn rollback(&mut self) -> Result<(), String> {
        let mut errors = Vec::new();
        for i in (0..self.changed.len()).rev() {
            let (name, flags) = self.changed[i];
            match renameat_with(&self.live, name, &self.stage, name, flags) {
                Ok(()) => {
                    self.changed.remove(i);
                }
                Err(error) => errors.push(format!("restore {PLACE}/{name}: {error}")),
            }
        }
        if errors.is_empty() {
            self.sync_directories()
        } else {
            Err(errors.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    fn fixture() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(on(root.path(), PLACE)).unwrap();
        let stage = on(root.path(), STAGE);
        for name in ["node", "npm"] {
            let tree = stage.join(name);
            fs::create_dir_all(&tree).unwrap();
            fs::write(tree.join("version"), "candidate").unwrap();
        }
        root
    }

    #[test]
    fn switch_and_rollback_exchange_both_trees_and_keep_the_state_in_place() {
        let root = fixture();
        let live = on(root.path(), PLACE);
        let stage = on(root.path(), STAGE);
        fs::create_dir(live.join("state")).unwrap();
        fs::write(live.join("state/settings"), "saved").unwrap();
        fs::write(live.join("gateway-token"), "saved token").unwrap();
        for name in ["node", "npm"] {
            fs::create_dir(live.join(name)).unwrap();
            fs::write(live.join(name).join("version"), "previous").unwrap();
        }
        let mut activation = Activation::open(root.path()).unwrap();
        activation.switch().unwrap();
        for name in ["node", "npm"] {
            assert_eq!(
                fs::read(live.join(name).join("version")).unwrap(),
                b"candidate"
            );
            assert_eq!(
                fs::read(stage.join(name).join("version")).unwrap(),
                b"previous"
            );
        }
        assert_eq!(fs::read(live.join("state/settings")).unwrap(), b"saved");
        assert_eq!(
            fs::read(live.join("gateway-token")).unwrap(),
            b"saved token"
        );
        activation.rollback().unwrap();
        activation.rollback().unwrap();
        for name in ["node", "npm"] {
            assert_eq!(
                fs::read(live.join(name).join("version")).unwrap(),
                b"previous"
            );
            assert_eq!(
                fs::read(stage.join(name).join("version")).unwrap(),
                b"candidate"
            );
        }
    }

    #[test]
    fn first_install_can_be_reversed_then_published() {
        let root = fixture();
        let live = on(root.path(), PLACE);
        let stage = on(root.path(), STAGE);
        let mut activation = Activation::open(root.path()).unwrap();
        activation.switch().unwrap();
        activation.rollback().unwrap();
        for name in ["node", "npm"] {
            assert!(!live.join(name).exists());
            assert!(stage.join(name).join("version").is_file());
        }
        let mut activation = Activation::open(root.path()).unwrap();
        activation.switch().unwrap();
        for name in ["node", "npm"] {
            assert_eq!(
                fs::read(live.join(name).join("version")).unwrap(),
                b"candidate"
            );
            assert!(!stage.join(name).exists());
        }
    }

    #[test]
    fn a_live_symlink_can_be_replaced_and_restored_as_a_link() {
        let root = fixture();
        let live = on(root.path(), PLACE);
        let stage = on(root.path(), STAGE);
        symlink("missing-old-npm", live.join("npm")).unwrap();
        let mut activation = Activation::open(root.path()).unwrap();
        activation.switch().unwrap();
        assert_eq!(
            fs::read_link(stage.join("npm")).unwrap(),
            Path::new("missing-old-npm")
        );
        assert_eq!(fs::read(live.join("npm/version")).unwrap(), b"candidate");
        activation.rollback().unwrap();
        assert_eq!(
            fs::read_link(live.join("npm")).unwrap(),
            Path::new("missing-old-npm")
        );
        assert!(!live.join("node").exists());
    }

    #[test]
    fn a_bad_second_tree_restores_the_first_and_leaves_the_live_npm_alone() {
        let root = fixture();
        let live = on(root.path(), PLACE);
        let stage = on(root.path(), STAGE);
        for name in ["node", "npm"] {
            fs::create_dir(live.join(name)).unwrap();
            fs::write(live.join(name).join("version"), "previous").unwrap();
        }
        fs::rename(stage.join("npm"), stage.join("other")).unwrap();
        symlink("other", stage.join("npm")).unwrap();
        let mut activation = Activation::open(root.path()).unwrap();
        assert!(
            activation
                .switch()
                .unwrap_err()
                .contains("must be a directory")
        );
        activation.rollback().unwrap();
        for name in ["node", "npm"] {
            assert_eq!(
                fs::read(live.join(name).join("version")).unwrap(),
                b"previous"
            );
        }
        assert_eq!(fs::read(stage.join("node/version")).unwrap(), b"candidate");
        assert_eq!(
            fs::read_link(stage.join("npm")).unwrap(),
            Path::new("other")
        );
    }
}
