//! Resolve only the link text recorded by this very walk. Never ask the
//! filesystem to follow a link, even to check whether its target is local.
use super::*;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Default)]
pub(super) struct Links {
    pub(super) path: PathBuf,
    targets: BTreeMap<PathBuf, PathBuf>,
}

impl Links {
    pub(super) fn check(&self, withdrawn: bool) -> io::Result<()> {
        for (path, target) in &self.targets {
            let mut dir = path.parent().ok_or_else(invalid)?.to_owned();
            let mut base = Path::new("");
            if withdrawn {
                let slot = path
                    .parent()
                    .ok_or_else(invalid)?
                    .iter()
                    .next()
                    .ok_or_else(invalid)?;
                if !slot.as_bytes().iter().all(u8::is_ascii_digit) {
                    return Err(invalid());
                }
                base = Path::new(slot);
            }
            // One hop is the link itself. Linux allows 40 in total.
            self.expand(&mut dir, base, target, &mut 39)?;
        }
        Ok(())
    }

    // Expand a linked directory before processing a subsequent "..". A
    // lexical depth count alone misses escapes via a link to a shallower dir.
    fn expand(
        &self,
        dir: &mut PathBuf,
        base: &Path,
        target: &Path,
        left: &mut u8,
    ) -> io::Result<()> {
        for part in target.components() {
            match part {
                Component::CurDir => (),
                Component::ParentDir if dir != base && dir.pop() => (),
                Component::Normal(name) => {
                    dir.push(name);
                    if let Some(next) = self.targets.get(dir.as_path()) {
                        *left = left.checked_sub(1).ok_or_else(invalid)?;
                        dir.pop();
                        self.expand(dir, base, next, left)?;
                    }
                }
                _ => return Err(invalid()),
            }
        }
        Ok(())
    }
}

impl Walk {
    pub(super) fn link(
        &mut self,
        parent: &File,
        name: &OsStr,
        target: Option<(&File, &OsStr)>,
        before: &fs::Stat,
    ) -> io::Result<()> {
        let links = self.links.as_mut().ok_or_else(invalid)?;
        if before.st_nlink != 1 || before.st_uid == u32::MAX || before.st_gid == u32::MAX {
            return Err(invalid());
        }
        // SELinux can label even a freshly created link. Seal the exact
        // label and let policy assign it at the destination. Never relabel.
        #[cfg(target_os = "linux")]
        let label = link_label(parent, name)?;
        let text = fs::readlinkat(parent, name, Vec::new())?;
        let path = Path::new(OsStr::from_bytes(text.to_bytes()));
        let after = fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
        if path.is_absolute()
            || before.st_dev != after.st_dev
            || before.st_ino != after.st_ino
            || before.st_mode != after.st_mode
            || before.st_uid != after.st_uid
            || before.st_gid != after.st_gid
            || after.st_nlink != 1
        {
            return Err(invalid());
        }
        links.targets.insert(links.path.clone(), path.to_owned());
        self.charge(4096)?;
        self.charge(text.to_bytes().len() as u64)?;
        self.hash.update(&before.st_mode.to_le_bytes());
        self.hash.update(&before.st_uid.to_le_bytes());
        self.hash.update(&before.st_gid.to_le_bytes());
        self.field(text.to_bytes());
        #[cfg(target_os = "linux")]
        self.hash.update(&[u8::from(label.is_some())]);
        #[cfg(target_os = "linux")]
        if let Some(value) = &label {
            self.charge(value.len() as u64)?;
            self.field(b"security.selinux");
            self.field(value);
        }
        if let Some((dest, leaf)) = target {
            fs::symlinkat(path, dest, leaf)?;
            fs::chownat(
                dest,
                leaf,
                Some(Uid::from_raw(before.st_uid)),
                Some(Gid::from_raw(before.st_gid)),
                AtFlags::SYMLINK_NOFOLLOW,
            )?;
            #[cfg(target_os = "linux")]
            if link_label(dest, leaf)? != label {
                return Err(invalid());
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn link_label(parent: &File, name: &OsStr) -> io::Result<Option<Vec<u8>>> {
    use std::os::fd::AsRawFd;
    let entry = PathBuf::from(format!("/proc/self/fd/{}", parent.as_raw_fd())).join(name);
    // The buffer fits exactly one allowed name. Longer lists fail with
    // ERANGE. Both operations inspect the link itself, never its target.
    let mut names = [0u8; b"security.selinux\0".len()];
    let len = fs::llistxattr(&entry, &mut names[..])?;
    match &names[..len] {
        b"" => Ok(None),
        b"security.selinux\0" => {
            let mut label = vec![0u8; 65536];
            let size = fs::lgetxattr(&entry, "security.selinux", label.as_mut_slice())?;
            label.truncate(size);
            Ok(Some(label))
        }
        _ => Err(invalid()),
    }
}
