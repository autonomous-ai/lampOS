//! Resolve only the link text recorded by this very walk. Never ask the
//! filesystem to follow a link, even to check whether its target is local.
use super::*;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Default)]
pub(super) struct Links {
    pub(super) path: PathBuf,
    own: Option<&'static str>,
    pub(super) targets: BTreeMap<PathBuf, PathBuf>,
}

impl Links {
    pub(super) fn new(own: Option<&'static str>) -> Self {
        Self {
            own,
            ..Default::default()
        }
    }

    /// Whether a link with this text is carried and sealed: a relative one,
    /// or an absolute one into the store's own root. Any other absolute
    /// link points into the old OS, never at the person's data: it is left
    /// out of the seal and copy, never followed or refused (the owner's
    /// rule, #9961). A move by rename carries it unchanged.
    pub(super) fn keeps(&self, text: &Path) -> bool {
        !text.is_absolute()
            || self
                .own
                .is_some_and(|own| text.starts_with(Path::new("/").join(own)))
    }

    // Convert a stock absolute link naming the store's own original root
    // to a relative spelling in both the source seal and the copy. A link
    // back into the backup on the destination side is never normalized or
    // accepted, nor one naming any other root.
    fn confined(&self, path: &Path) -> io::Result<PathBuf> {
        if !path.is_absolute() {
            return Ok(path.to_owned());
        }
        let own = self.own.ok_or_else(invalid)?;
        let suffix = path
            .strip_prefix(Path::new("/").join(own))
            .map_err(|_| invalid())?;
        let mut relative = PathBuf::new();
        for _ in self.path.parent().ok_or_else(invalid)?.components() {
            relative.push("..");
        }
        relative.push(suffix);
        if relative.as_os_str().is_empty() {
            relative.push(".");
        }
        Ok(relative)
    }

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

// apps::install::switch publishes <app>/current from .current.new.
// Check the raw target against the package version grammar before statat:
// never pass a path with a separator or follow a second link.
fn app_version(parent: &File, link: &Path, target: &Path) -> io::Result<()> {
    let mut parts = link.iter();
    let app = parts.next().ok_or_else(invalid)?;
    if !crate::private_stores::app_name(app.as_bytes())
        || !matches!(
            parts.next().and_then(OsStr::to_str),
            Some("current" | ".current.new")
        )
        || parts.next().is_some()
    {
        return Err(invalid());
    }
    let mut version = target.as_os_str().as_bytes().split(|&b| b == b'.');
    for _ in 0..3 {
        let part = version.next().ok_or_else(invalid)?;
        if !(1..=9).contains(&part.len())
            || !part.iter().all(u8::is_ascii_digit)
            || (part.len() > 1 && part[0] == b'0')
        {
            return Err(invalid());
        }
    }
    if version.next().is_some()
        || FileType::from_raw_mode(fs::statat(parent, target, AtFlags::SYMLINK_NOFOLLOW)?.st_mode)
            != FileType::Directory
    {
        return Err(invalid());
    }
    Ok(())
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
        let path = links.confined(Path::new(OsStr::from_bytes(text.to_bytes())))?;
        if self.apps {
            app_version(parent, &links.path, &path)?;
        }
        let text = path.as_os_str().as_bytes();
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
        self.charge(text.len() as u64)?;
        self.hash.update(&before.st_mode.to_le_bytes());
        self.hash.update(&before.st_uid.to_le_bytes());
        self.hash.update(&before.st_gid.to_le_bytes());
        self.field(text);
        #[cfg(target_os = "linux")]
        self.hash.update(&[u8::from(label.is_some())]);
        #[cfg(target_os = "linux")]
        if let Some(value) = &label {
            self.charge(value.len() as u64)?;
            self.field(b"security.selinux");
            self.field(value);
        }
        if let Some((dest, leaf)) = target {
            fs::symlinkat(path.as_path(), dest, leaf)?;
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
pub(in crate::migration) fn link_label(parent: &File, name: &OsStr) -> io::Result<Option<Vec<u8>>> {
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

// The private destination is unreachable by writers until the complete
// inventory and its independent readback agree. Reopen parents one component
// at a time rather than retaining thousands of directory descriptors.
pub(super) struct Groups {
    dest: Option<PathBuf>,
    withdrawn: bool,
    entries: BTreeMap<(u64, u64), Group>,
}
struct Group {
    first: PathBuf,
    links: u64,
    seen: u64,
}
impl Groups {
    pub(super) fn new(dest: Option<&Path>, withdrawn: bool) -> Self {
        Self {
            dest: dest.map(Path::to_owned),
            withdrawn,
            entries: BTreeMap::new(),
        }
    }
    pub(super) fn complete(&self) -> io::Result<()> {
        if self.entries.values().any(|g| g.links != g.seen) {
            return Err(invalid());
        }
        Ok(())
    }
    pub(super) fn alias(
        &mut self,
        meta: &Metadata,
        path: &Path,
        target: Option<(&File, &OsStr)>,
    ) -> io::Result<Option<PathBuf>> {
        let g = self
            .entries
            .entry((meta.dev(), meta.ino()))
            .or_insert_with(|| Group {
                first: path.to_owned(),
                links: meta.nlink(),
                seen: 0,
            });
        if self.withdrawn
            && (g.first.iter().next() != path.iter().next()
                || !path
                    .iter()
                    .next()
                    .is_some_and(|s| s.as_bytes().iter().all(u8::is_ascii_digit)))
        {
            return Err(invalid());
        }
        if meta.nlink() != g.links || g.seen >= g.links {
            return Err(invalid());
        }
        g.seen += 1;
        if g.seen == 1 {
            return Ok(None);
        }
        if let Some((dir, name)) = target {
            let first = self.dest.as_ref().ok_or_else(invalid)?.join(&g.first);
            let (parent, leaf) = location(&first)?;
            let before = fs::statat(&parent, leaf, AtFlags::SYMLINK_NOFOLLOW)?;
            if FileType::from_raw_mode(before.st_mode) != FileType::RegularFile {
                return Err(invalid());
            }
            fs::linkat(&parent, leaf, dir, name, AtFlags::empty())?;
            let after = fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
            if before.st_dev != after.st_dev || before.st_ino != after.st_ino {
                return Err(invalid());
            }
        }
        Ok(Some(g.first.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs as disk, os::unix::fs::symlink};

    #[test]
    fn hermes_copies_link_topology_without_pointing_back_to_the_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let old = root.join("var/lib/lampos-hermes");
        let new = root.join("var/lib/pai-hermes");
        disk::create_dir_all(old.join("bin")).unwrap();
        disk::create_dir(old.join("cache")).unwrap();
        disk::write(old.join("cache/pkg"), b"original").unwrap();
        disk::hard_link(old.join("cache/pkg"), old.join("bin/pkg")).unwrap();
        symlink("/var/lib/lampos-hermes/bin/pkg", old.join("bin/tool")).unwrap();
        symlink("bin/tool", old.join("alias")).unwrap();
        let policy = store("var/lib/lampos-hermes");
        policy.duplicate(&old, &new).unwrap();
        assert_eq!(
            disk::read_link(new.join("bin/tool")).unwrap(),
            Path::new("../bin/pkg")
        );
        let copied = disk::metadata(new.join("bin/pkg")).unwrap();
        assert_ne!(
            copied.ino(),
            disk::metadata(old.join("bin/pkg")).unwrap().ino()
        );
        assert_eq!(
            copied.ino(),
            disk::metadata(new.join("cache/pkg")).unwrap().ino()
        );
        disk::write(new.join("cache/pkg"), b"changed").unwrap();
        assert_eq!(disk::read(new.join("alias")).unwrap(), b"changed");
        assert_eq!(disk::read(old.join("bin/pkg")).unwrap(), b"original");
        disk::remove_file(new.join("bin/tool")).unwrap();
        // A link back into the backup is left out, never followed or
        // carried into a copy (the owner's rule, #9961).
        symlink("/var/lib/lampos-hermes/bin/pkg", new.join("bin/tool")).unwrap();
        assert!(policy.capacity(&new).is_ok());
    }

    #[test]
    fn an_external_alias_or_a_link_across_withdrawn_slots_is_not_a_private_group() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let stage = root.join("stage");
        disk::create_dir_all(stage.join("0")).unwrap();
        disk::create_dir(stage.join("1")).unwrap();
        disk::write(stage.join("0/item"), "kept").unwrap();
        disk::hard_link(stage.join("0/item"), stage.join("1/item")).unwrap();
        assert!(
            Store::Hermes
                .duplicate(&stage.join("0"), &root.join("copy"))
                .is_err()
        );
        assert!(!root.join("copy").exists());
        assert!(Store::Withdrawn.capacity(&stage).is_err());
        assert!(Store::Engine.capacity(&stage.join("0")).is_err());
        assert!(
            Store::Engine
                .duplicate(&stage.join("0"), &root.join("copy"))
                .is_err()
        );
        assert!(!root.join("copy").exists());
    }

    #[test]
    fn engine_seals_group_topology_and_copies_only_complete_groups() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let source = root.join("source");
        let copy = root.join("copy");
        disk::create_dir(&source).unwrap();
        disk::write(source.join("one"), b"live").unwrap();
        for name in ["two", "three"] {
            disk::hard_link(source.join("one"), source.join(name)).unwrap();
        }
        let key = &[3; 32];
        let tag = Store::Engine.receipt(&source, key).unwrap();
        Store::Engine.duplicate(&source, &copy).unwrap();
        assert_eq!(Store::Engine.receipt(&copy, key).unwrap(), tag);
        assert_eq!(disk::metadata(copy.join("two")).unwrap().nlink(), 3);
        disk::remove_file(copy.join("two")).unwrap();
        disk::write(copy.join("two"), b"live").unwrap();
        assert_ne!(Store::Engine.receipt(&copy, key).unwrap(), tag);
        disk::hard_link(source.join("one"), root.join("outside")).unwrap();
        assert!(Store::Engine.receipt(&source, key).is_err());
        // Without link groups, a hard-linked file is sealed as a file.
        assert!(Store::Apps.receipt(&copy, key).is_ok());
    }

    #[test]
    fn app_links_are_only_installer_pointers_to_real_sibling_versions() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let code = root.join("apps");
        let app = code.join("demo");
        disk::create_dir_all(app.join("1.0.0")).unwrap();
        disk::create_dir_all(app.join("01.0.0")).unwrap();
        disk::write(app.join("2.0.0"), b"file").unwrap();
        let policy = store("opt/lampOS/apps");
        for (name, target) in [
            ("current", "../demo/1.0.0"),
            ("current", "1.0.0/"),
            ("current", "01.0.0"),
            ("current", "2.0.0"),
            ("current", "3.0.0"),
            ("other", "1.0.0"),
            ("1.0.0/current", "1.0.0"),
        ] {
            symlink(target, app.join(name)).unwrap();
            assert!(policy.capacity(&code).is_err(), "{name} -> {target}");
            disk::remove_file(app.join(name)).unwrap();
        }
        // An absolute link points into the old OS: left out, not refused.
        symlink("/1.0.0", app.join("current")).unwrap();
        assert!(policy.capacity(&code).is_ok());
        disk::remove_file(app.join("current")).unwrap();
        for name in ["current", ".current.new"] {
            symlink("1.0.0", app.join(name)).unwrap();
        }
        // Without link rewriting, a link is left out, not refused.
        assert!(Store::Strict.capacity(&code).is_ok());
        let dest = root.join("copy");
        policy.duplicate(&code, &dest).unwrap();
        assert_eq!(
            disk::read_link(dest.join("demo/current")).unwrap(),
            Path::new("1.0.0")
        );
    }

    #[test]
    fn task_links_are_confined_and_only_hermes_can_translate_absolute_links() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let old = root.join("var/lib/lampos-hermes");
        disk::create_dir_all(&old).unwrap();
        disk::write(old.join("item"), "a").unwrap();
        let policy = store("var/lib/lampos-tasks");
        symlink("item", old.join("alias")).unwrap();
        policy.duplicate(&old, &root.join("new")).unwrap();
        assert!(Store::Strict.capacity(&old).is_ok());
        // (link, refused in tasks, refused in Hermes). A link escaping the
        // store refuses; an absolute one outside the store's own root
        // points into the old OS and is left out (the owner's rule).
        for (path, tasks, hermes) in [
            ("/var/lib/lampos-hermes/../other", false, true),
            ("/var/lib/lampos-hermes-x/item", false, false),
            ("../../other", true, true),
            ("/etc/passwd", false, false),
        ] {
            disk::remove_file(old.join("alias")).unwrap();
            symlink(path, old.join("alias")).unwrap();
            assert_eq!(policy.capacity(&old).is_err(), tasks, "{path}");
            assert_eq!(Store::Hermes.capacity(&old).is_err(), hermes, "{path}");
        }
    }
}
