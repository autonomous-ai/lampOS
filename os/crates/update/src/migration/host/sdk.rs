//! The installed switch reserves an empty sibling and publishes once. Never
//! use the ordinary refresh writer, which can replace a previous SDK.
use super::helpers::{clear_partial, path, read};
use crate::{
    migration::transaction::publish,
    records,
    sdk_tree::{FILES, PRODUCT},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

const BAD: &str = "unexpected migration SDK contents";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::migration) enum Plan {
    Keep,
    Create { parent_missing: bool },
}

fn exists(file: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(file) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(BAD.into()),
    }
}

// Walk only the embedded SDK's directories, checking each ancestor before
// listing it. Even an extra empty directory is outside the receipt.
fn folders(base: &Path) -> BTreeSet<PathBuf> {
    let mut dirs = BTreeSet::from([base.to_owned()]);
    for (name, _) in FILES {
        for dir in Path::new(name).ancestors().skip(1) {
            dirs.insert(base.join(dir));
        }
    }
    dirs
}

fn check(root: &Path, base: &Path, partial: bool) -> Result<(), String> {
    let dirs = folders(base);
    let mut expected = dirs.clone();
    expected.extend(FILES.iter().map(|(name, _)| base.join(name)));
    for dir in dirs {
        let absolute = dir
            .strip_prefix(root)
            .map_err(|_| BAD)?
            .to_str()
            .ok_or(BAD)?;
        path(root, &format!("/{absolute}/check"), false)?;
        if partial && !exists(&dir)? {
            continue;
        }
        for entry in fs::read_dir(dir).map_err(|_| BAD)? {
            if !expected.contains(&entry.map_err(|_| BAD)?.path()) {
                return Err(BAD.into());
            }
        }
    }
    for (name, bytes) in FILES {
        let file = base.join(name);
        let data = read(root, &file, 0o644, bytes.len() as u64)?;
        match data {
            Some(b) if b == *bytes => (),
            None if partial => (),
            _ => return Err(BAD.into()),
        }
    }
    Ok(())
}

fn remove_empty(dir: &Path) -> Result<(), String> {
    match fs::remove_dir(dir) {
        Ok(()) => records::sync_parent(dir).map_err(|_| BAD.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(BAD.into()),
    }
}

impl Plan {
    pub(in crate::migration) fn capture(root: &Path) -> Result<Self, String> {
        let live = path(root, PRODUCT, false)?;
        if exists(&live.with_extension("new"))? || exists(&live.with_extension("old"))? {
            return Err(BAD.into());
        }
        if exists(&live)? {
            check(root, &live, false)?;
            Ok(Self::Keep)
        } else {
            Ok(Self::Create {
                parent_missing: !exists(live.parent().ok_or(BAD)?)?,
            })
        }
    }

    pub(in crate::migration) fn verify(self, root: &Path) -> Result<(), String> {
        if self != Self::capture(root)? {
            return Err(BAD.into());
        }
        Ok(())
    }

    pub(super) fn verify_restored(self, root: &Path) -> Result<(), String> {
        let now = Self::capture(root)?;
        if self == now {
            return Ok(());
        }
        // A sibling may have appeared since capture. Never require removal
        // of a nonempty shared parent when the SDK itself is gone.
        if self
            == (Self::Create {
                parent_missing: true,
            })
            && now
                == (Self::Create {
                    parent_missing: false,
                })
        {
            let live = path(root, PRODUCT, false)?;
            let mut dir = fs::read_dir(live.parent().ok_or(BAD)?).map_err(|_| BAD)?;
            if matches!(dir.next(), Some(Ok(_))) {
                return Ok(());
            }
        }
        Err(BAD.into())
    }

    pub(in crate::migration) fn stage(root: &Path) -> Result<(), String> {
        if Self::capture(root)? == Self::Keep {
            return Ok(());
        }
        let live = path(root, PRODUCT, true)?;
        let stage = live.with_extension("new");
        use std::os::unix::fs::PermissionsExt;
        fs::create_dir(&stage)
            .and_then(|()| fs::set_permissions(&stage, fs::Permissions::from_mode(0o755)))
            .map_err(|_| BAD)?;
        records::sync_parent(&stage).map_err(|_| BAD)?;
        for (name, bytes) in FILES {
            let file = path(root, &format!("{PRODUCT}.new/{name}"), true)?;
            records::write_whole(&file, bytes, 0o644).map_err(|_| BAD)?;
        }
        check(root, &stage, false)?;
        publish(&stage, &live)?;
        check(root, &live, false)
    }

    pub(in crate::migration) fn restore(self, root: &Path) -> Result<(), String> {
        let Self::Create { parent_missing } = self else {
            return self.verify(root);
        };
        let live = path(root, PRODUCT, false)?;
        let stage = live.with_extension("new");
        if exists(&live.with_extension("old"))? {
            return Err(BAD.into());
        }
        if exists(&live)? {
            check(root, &live, false)?;
            publish(&live, &stage)?;
        }
        if exists(&stage)? {
            // A cut inside write_whole can leave one short scratch file.
            for (name, data) in FILES {
                let file = path(root, &format!("{PRODUCT}.new/{name}"), false)?;
                clear_partial(root, &file, data, 0o644)?;
            }
            check(root, &stage, true)?;
            for (name, _) in FILES {
                let file = stage.join(name);
                if exists(&file)? {
                    fs::remove_file(&file)
                        .and_then(|()| records::sync_parent(&file))
                        .map_err(|_| BAD)?;
                }
            }
            for dir in folders(&stage).iter().rev() {
                remove_empty(dir)?;
            }
        }
        if parent_missing {
            let dir = live.parent().ok_or(BAD)?;
            if exists(dir)? && fs::read_dir(dir).map_err(|_| BAD)?.next().is_none() {
                remove_empty(dir)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
