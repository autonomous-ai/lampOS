//! Copy a quiescent, private store. The caller owns the lock, private staging
//! parent and recovery journal. An interrupted destination is never reused or
//! removed here. Only a completely verified tree may be published.
//!
//! Engine and Hermes links must stay inside one store. An absolute link that
//! names its own original store reads as its relative spelling. Sockets in an
//! engine's home are runtime files and are left out. A shared regular
//! file is valid only when the walk accounts for every alias in that store.
//! App code permits only the installer’s links to sibling version directories.
//! Ordinary stores still require directories and singly linked regular files.
//! Neither the paths nor the transient tree hash leave this module.

use ring::digest::{Context, SHA256};
use rustix::fs::{self, AtFlags, Dir, FileType, Gid, Mode, OFlags, Uid};
use std::{
    ffi::{OsStr, OsString},
    fs::{File, Metadata, Permissions},
    io::{self, Read, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, PermissionsExt},
    },
    path::{Component, Path},
};

pub(super) mod links;
use links::Links;

#[derive(Clone, Copy)]
pub(crate) enum Store {
    Strict,
    Apps,
    Engine,
    Hermes,
    // Only for erasure. An archived stage can predate the current journal's
    // slot order. Validate confinement separately inside each numbered slot.
    Withdrawn,
}

const HERMES: &str = "var/lib/lampos-hermes";
// The engines' installers and runtimes (the Harness CLI, npm) may spell a
// link inside their own home absolutely (lamp-dbda's tasks home, #9961).
const ENGINES: [&str; 7] = [
    "var/lib/lampos-tasks",
    "var/lib/lampos-codex",
    "var/lib/lampos-claude",
    "var/lib/lampos-openclaw",
    "var/lib/lampos-openclaw.old",
    "var/lib/lampos-openclaw.next",
    "var/lib/lampos-openclaw.interrupted",
];

pub(crate) fn store(old: &str) -> Store {
    match old {
        "opt/lampOS/apps" => Store::Apps,
        HERMES => Store::Hermes,
        _ if ENGINES.contains(&old) => Store::Engine,
        _ => Store::Strict,
    }
}

impl Store {
    // The root an absolute link may name: the store's own name where it
    // sits, original or renamed. A renamed store never names its original,
    // and an original store never names its renamed path. After the switch
    // an engine's runtime spells new links with the renamed root.
    fn own_root(self, path: &Path) -> Option<&'static str> {
        let names: &[&'static str] = match self {
            Self::Hermes => &[HERMES],
            Self::Engine => &ENGINES,
            _ => return None,
        };
        names.iter().find_map(|old| {
            if path.ends_with(old) {
                return Some(*old);
            }
            crate::private_stores::renamed_store(old).filter(|new| path.ends_with(new))
        })
    }
}

/// A store's seal, by its old path: the person's data is sealed as before;
/// an old-OS store is never walked or checked ([`super::scope`]).
pub(crate) fn seal_of(old: &str, path: &Path, secret: &[u8; 32]) -> Result<String, String> {
    if !super::scope::data(old) {
        return Ok(super::scope::UNCHECKED.into());
    }
    store(old).receipt(path, secret)
}

/// Bytes for a full copy, charging logical sizes even for sparse files and
/// rounding allocations to 4 KiB. The caller budgets journal and free reserve.
pub fn footprint(source: &Path) -> Result<u64, String> {
    Store::Strict.capacity(source).map(|(bytes, _)| bytes)
}

impl Store {
    pub(super) fn capacity(self, source: &Path) -> Result<(u64, u64), String> {
        self.scan(source, None, false)
            .map(|tree| (tree.space, tree.inodes))
            .map_err(|_| "cannot size a private store safely".into())
    }

    /// Pin the initial tree even if both copies later change in the same way.
    /// Only the keyed value can leave this module.
    /// A refused store says every kind of entry it refuses in one pass, one
    /// line each, with how many when more than one, so a check finds them
    /// all at once. Read only: the walk writes nothing.
    pub(crate) fn seal(
        self,
        path: &Path,
        key: &ring::hmac::Key,
    ) -> Result<(u64, ring::hmac::Tag), String> {
        // Never include a path, a link target or an OS error message here.
        let mut stage = "root";
        let mut found = Vec::new();
        match self.scan_links(path, None, true, None, &mut stage, Some(&mut found)) {
            Ok(tree) => return Ok((tree.space, ring::hmac::sign(key, &tree.digest))),
            Err(err) if err.to_string() != COLLECTED => found.push((stage, err.kind())),
            Err(_) => (),
        }
        let mut kinds: Vec<((&str, io::ErrorKind), usize)> = Vec::new();
        for refusal in found {
            match kinds.iter_mut().find(|(kind, _)| *kind == refusal) {
                Some((_, count)) => *count += 1,
                None => kinds.push((refusal, 1)),
            }
        }
        Err(kinds
            .iter()
            .map(|((stage, kind), count)| match count {
                1 => format!("cannot seal private store ({stage}, {kind:?})"),
                n => format!("cannot seal private store ({stage}, {kind:?}; {n} entries)"),
            })
            .collect::<Vec<_>>()
            .join("\n"))
    }

    /// The journal uses the same store seal, encoded for its private receipt.
    pub(super) fn receipt(self, path: &Path, secret: &[u8; 32]) -> Result<String, String> {
        use ring::hmac;
        let (_, tag) = self.seal(path, &hmac::Key::new(hmac::HMAC_SHA256, secret))?;
        Ok(crate::manifest::hex(tag.as_ref()))
    }

    /// Create a new, independent copy and check both ends again from disk.
    pub(crate) fn duplicate(self, source: &Path, destination: &Path) -> Result<(), String> {
        distinct(source, destination)?;
        if matches!(self, Self::Engine | Self::Hermes) {
            // Establish that every alias is local before materializing any bytes.
            self.capacity(source)?;
        }
        let copied = self
            .scan(source, Some(destination), true)
            .map_err(|_| "private store copy failed".to_owned())?;
        self.check(source, &copied)?;
        self.check(destination, &copied)
    }

    fn check(self, path: &Path, expected: &Tree) -> Result<(), String> {
        if self
            .scan(path, None, true)
            .is_ok_and(|got| got == *expected)
        {
            Ok(())
        } else {
            Err("private store verification failed".into())
        }
    }
}

/// Copy an ordinary store without permitting any links.
pub fn duplicate(source: &Path, destination: &Path) -> Result<(), String> {
    Store::Strict.duplicate(source, destination)
}

/// Compare independently opened trees, including names, owners and permissions.
pub fn verify(source: &Path, destination: &Path) -> Result<(), String> {
    distinct(source, destination)?;
    let original = Store::Strict
        .scan(source, None, true)
        .map_err(|_| "cannot check private store".to_owned())?;
    Store::Strict.check(destination, &original)
}

fn distinct(a: &Path, b: &Path) -> Result<(), String> {
    if a.starts_with(b) || b.starts_with(a) {
        return Err("private store paths overlap".into());
    }
    Ok(())
}

#[derive(PartialEq, Eq)]
struct Tree {
    space: u64,
    inodes: u64,
    digest: [u8; 32],
}

struct Walk {
    apps: bool,
    // Entries left out because they are never the person's data.
    skipped: u64,
    links: Option<Links>,
    hard: Option<links::Groups>,
    space: u64,
    inodes: u64,
    hash: Context,
    read_data: bool,
    // A check's refusals, by the kind of entry and error, never its name.
    refusals: Option<Vec<(&'static str, io::ErrorKind)>>,
}

fn invalid() -> io::Error {
    io::Error::other("unverifiable private store")
}

// A walk that recorded its refusals ends with this, and says them itself.
const COLLECTED: &str = "private store refusals recorded";

// An entry replaced between its first look and its opening: a live write.
const REPLACED: &str = "private store entry replaced";

/// Whether a seal's refusal says only that the store changed while it was
/// read: an entry changed or replaced, gone, or cut short. A live check
/// reads such a store again, and if it still changes says so, never as a
/// refusal: a lamp's agents write their stores while they run. Every other
/// refusal is the store's own shape, which no second read can change.
pub(crate) fn only_live_writes(why: &str) -> bool {
    !why.is_empty()
        && why.lines().all(|line| {
            let Some(found) = line
                .strip_prefix("cannot seal private store (")
                .and_then(|rest| rest.split([')', ';']).next())
            else {
                return false;
            };
            match found.split_once(", ") {
                Some(("entry changed", _)) => true,
                Some(("root", _)) => false,
                Some((_, kind)) => matches!(kind, "NotFound" | "UnexpectedEof"),
                None => false,
            }
        })
}

impl Store {
    /// Return only links from a complete, confinement-checked tree walk.
    pub(super) fn link_targets(
        self,
        path: &Path,
    ) -> io::Result<std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>> {
        let mut out = std::collections::BTreeMap::new();
        self.scan_links(path, None, false, Some(&mut out), &mut "root", None)?;
        Ok(out)
    }

    fn scan(self, path: &Path, destination: Option<&Path>, read_data: bool) -> io::Result<Tree> {
        self.scan_links(path, destination, read_data, None, &mut "root", None)
    }

    fn scan_links(
        self,
        path: &Path,
        destination: Option<&Path>,
        read_data: bool,
        capture: Option<&mut std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>>,
        stage: &mut &'static str,
        refusals: Option<&mut Vec<(&'static str, io::ErrorKind)>>,
    ) -> io::Result<Tree> {
        // Only a check records refusals and walks on. A copy stops at the first.
        assert!(refusals.is_none() || destination.is_none());
        let (parent, name) = location(path)?;
        let target = destination.map(location).transpose()?;
        let mut walk = Walk {
            apps: matches!(self, Self::Apps),
            skipped: 0,
            links: (!matches!(self, Self::Strict)).then(|| Links::new(self.own_root(path))),
            hard: matches!(self, Self::Engine | Self::Hermes | Self::Withdrawn)
                .then(|| links::Groups::new(destination, matches!(self, Self::Withdrawn))),
            space: 0,
            inodes: 0,
            hash: Context::new(&SHA256),
            read_data,
            refusals: refusals.is_some().then(Vec::new),
        };
        // The root's own refusal is recorded as a child's is: a store whose
        // top level changes as it is read still says what else it refuses.
        let visited = walk.visit(
            &parent,
            name,
            target.as_ref().map(|(dir, leaf)| (dir, *leaf)),
            0,
            stage,
        );
        if let Err(err) = visited {
            walk.refuse(stage, err)?;
        }
        if walk.skipped > 0 {
            // Never a path here: one count per walk.
            super::scope::skip(
                "entries",
                &format!(
                    "{} links, sockets, pipes or devices in a store, left out of its seal and copy",
                    walk.skipped
                ),
            );
        }
        if let Some(groups) = walk.hard.take() {
            *stage = "hard link group";
            if let Err(err) = groups.complete() {
                walk.refuse(stage, err)?;
            }
        }
        if let Some(links) = walk.links.take() {
            *stage = "link confinement";
            if let Err(err) = links.check(matches!(self, Self::Withdrawn)) {
                walk.refuse(stage, err)?;
            }
            if let Some(out) = capture {
                *out = links.targets;
            }
        }
        if let (Some(out), Some(found)) = (refusals, walk.refusals.take())
            && !found.is_empty()
        {
            *out = found;
            return Err(io::Error::other(COLLECTED));
        }
        if let Some((parent, _)) = target {
            parent.sync_all()?;
        }
        Ok(Tree {
            space: walk.space,
            inodes: walk.inodes,
            digest: walk
                .hash
                .finish()
                .as_ref()
                .try_into()
                .map_err(|_| invalid())?,
        })
    }
}

// Open one component at a time. In particular, O_NOFOLLOW on the leaf alone
// would allow a symlinked ancestor to redirect a privileged copy.
pub(super) fn location(path: &Path) -> io::Result<(File, &OsStr)> {
    let mut parts = path.components();
    if parts.next() != Some(Component::RootDir) {
        return Err(invalid());
    }
    let Some(Component::Normal(name)) = parts.next_back() else {
        return Err(invalid());
    };
    let mut parent = File::open("/")?;
    for part in parts {
        let Component::Normal(part) = part else {
            return Err(invalid());
        };
        parent = File::from(fs::openat(
            &parent,
            part,
            OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::RDONLY,
            Mode::empty(),
        )?);
    }
    Ok((parent, name))
}

fn open(parent: &File, name: &OsStr, flags: OFlags, mode: Mode) -> io::Result<File> {
    let flags = flags | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    #[cfg(target_os = "linux")]
    let fd = fs::openat2(
        parent,
        name,
        flags,
        mode,
        fs::ResolveFlags::NO_XDEV | fs::ResolveFlags::NO_SYMLINKS,
    )?;
    #[cfg(not(target_os = "linux"))]
    let fd = fs::openat(parent, name, flags, mode)?;
    let file = File::from(fd);
    if file.metadata()?.dev() != parent.metadata()?.dev() {
        return Err(invalid());
    }
    Ok(file)
}

fn source(parent: &File, name: &OsStr, before: &fs::Stat) -> io::Result<File> {
    let flags = match FileType::from_raw_mode(before.st_mode) {
        FileType::RegularFile if before.st_nlink >= 1 => OFlags::RDONLY,
        // Unlinked, or renamed over, between its listing and its look (seen
        // on macOS): no name holds it, so it was replaced as it was read.
        FileType::RegularFile => return Err(io::Error::other(REPLACED)),
        FileType::Directory => OFlags::RDONLY | OFlags::DIRECTORY,
        _ => return Err(invalid()),
    };
    let file = open(parent, name, flags, Mode::empty())?;
    let held = fs::fstat(&file)?;
    // A directory's link count follows its entries (on APFS, every entry):
    // a change to them is the end-of-entry check's, after its walk.
    if before.st_dev != held.st_dev
        || before.st_ino != held.st_ino
        || before.st_mode != held.st_mode
        || (FileType::from_raw_mode(held.st_mode) == FileType::RegularFile
            && before.st_nlink != held.st_nlink)
    {
        return Err(io::Error::other(REPLACED));
    }
    Ok(file)
}

fn create(parent: &File, name: &OsStr, directory: bool) -> io::Result<File> {
    if directory {
        fs::mkdirat(parent, name, Mode::RWXU)?;
        open(
            parent,
            name,
            OFlags::RDONLY | OFlags::DIRECTORY,
            Mode::empty(),
        )
    } else {
        open(
            parent,
            name,
            OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY,
            Mode::RUSR | Mode::WUSR,
        )
    }
}

fn children(file: &File) -> io::Result<Vec<OsString>> {
    let mut names = Vec::new();
    for entry in Dir::read_from(file)? {
        let entry = entry?;
        let bytes = entry.file_name().to_bytes();
        if bytes != b"." && bytes != b".." {
            names.push(OsStr::from_bytes(bytes).to_owned());
        }
    }
    names.sort_unstable();
    Ok(names)
}

type Attribute = (Vec<u8>, Vec<u8>);

// Include POSIX ACLs and user attributes. An unsupported attribute, a
// truncated list or an inherited extra attribute must not silently pass.
pub(super) fn attributes(file: &File) -> io::Result<Vec<Attribute>> {
    let mut bytes = vec![0; 65536];
    let len = fs::flistxattr(file, bytes.as_mut_slice())?;
    let mut attrs = Vec::new();
    for name in bytes[..len].split(|b| *b == 0).filter(|s| !s.is_empty()) {
        let mut value = vec![0; 65536];
        let size = fs::fgetxattr(file, name, value.as_mut_slice())?;
        attrs.push((name.to_vec(), value[..size].to_vec()));
    }
    attrs.sort_unstable();
    Ok(attrs)
}

pub(super) fn finish(file: &File, original: &Metadata, attrs: &[Attribute]) -> io::Result<()> {
    let existing = file.metadata()?;
    if existing.uid() != original.uid() || existing.gid() != original.gid() {
        fs::fchown(
            file,
            Some(Uid::from_raw(original.uid())),
            Some(Gid::from_raw(original.gid())),
        )?;
    }
    file.set_permissions(Permissions::from_mode(original.mode() & 0o7777))?;
    for (name, value) in attrs {
        fs::fsetxattr(file, name.as_slice(), value, fs::XattrFlags::empty())?;
    }
    file.set_modified(original.modified()?)?;
    file.sync_all()
}

impl Walk {
    /// A check records a refusal and walks on; anything else stops here.
    fn refuse(&mut self, stage: &'static str, err: io::Error) -> io::Result<()> {
        match &mut self.refusals {
            Some(found) => {
                found.push((stage, err.kind()));
                Ok(())
            }
            None => Err(err),
        }
    }

    fn field(&mut self, bytes: &[u8]) {
        self.hash.update(&(bytes.len() as u64).to_le_bytes());
        self.hash.update(bytes);
    }

    fn charge(&mut self, bytes: u64) -> io::Result<()> {
        let size = bytes.checked_next_multiple_of(4096).ok_or_else(invalid)?;
        self.space = self.space.checked_add(size).ok_or_else(invalid)?;
        Ok(())
    }

    fn visit(
        &mut self,
        parent: &File,
        name: &OsStr,
        target: Option<(&File, &OsStr)>,
        depth: usize,
        stage: &mut &'static str,
    ) -> io::Result<()> {
        *stage = "entry metadata";
        if depth > 128 {
            return Err(invalid());
        }
        self.inodes = self.inodes.checked_add(1).ok_or_else(invalid)?;
        let before = fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
        *stage = match FileType::from_raw_mode(before.st_mode) {
            FileType::RegularFile if before.st_nlink > 1 => "hard link",
            FileType::RegularFile => "file",
            FileType::Directory => "directory",
            FileType::Symlink => "symlink",
            FileType::Socket => "socket",
            FileType::Fifo => "fifo",
            _ => "other node",
        };
        if depth > 0 && FileType::from_raw_mode(before.st_mode) == FileType::Symlink {
            return self.link(parent, name, target, &before);
        }
        // A hard-linked file where links are not grouped (a store's root,
        // or a store without link groups) is sealed and copied as a file:
        // its bytes are the data (the owner's rule, #9961).
        let mut file = source(parent, name, &before).inspect_err(|err| {
            if err.to_string() == REPLACED {
                *stage = "entry changed";
            }
        })?;
        let meta = file.metadata()?;
        if meta.uid() == u32::MAX || meta.gid() == u32::MAX {
            return Err(invalid());
        }
        if meta.is_file() && meta.nlink() > 1 && depth > 0 && self.hard.is_some() {
            let path = &self.links.as_ref().ok_or_else(invalid)?.path;
            let first = self
                .hard
                .as_mut()
                .ok_or_else(invalid)?
                .alias(&meta, path, target)?;
            // Link identity is the first sorted relative name, never an
            // inode number, which must differ between source and copy.
            self.field(b"hardlink");
            self.hash.update(&meta.nlink().to_le_bytes());
            if let Some(first) = first {
                self.field(first.as_os_str().as_bytes());
                return Ok(());
            }
            self.field(b"");
        }
        let entry = *stage;
        *stage = "extended attributes";
        let attrs = attributes(&file)?;
        *stage = entry;
        self.charge(4096)?;
        self.hash.update(&meta.mode().to_le_bytes());
        self.hash.update(&meta.uid().to_le_bytes());
        self.hash.update(&meta.gid().to_le_bytes());
        self.hash.update(&(attrs.len() as u64).to_le_bytes());
        for (key, value) in &attrs {
            self.charge((key.len() + value.len()) as u64)?;
            self.field(key);
            self.field(value);
        }
        let mut out = target
            .map(|(p, n)| create(p, n, meta.is_dir()))
            .transpose()?;
        if meta.is_dir() {
            let mut names = children(&file)?;
            // Only files and folders are the person's data (the owner's
            // rule, #9961). A socket, pipe or device never is, and a link
            // only travels where the store rewrites its links; it is never
            // followed. What is left out is counted, never refused.
            let listed = names.len();
            let links = self.links.as_ref();
            names.retain(|child| {
                match fs::statat(&file, child.as_os_str(), AtFlags::SYMLINK_NOFOLLOW)
                    .map(|s| FileType::from_raw_mode(s.st_mode))
                {
                    Ok(FileType::RegularFile | FileType::Directory) | Err(_) => true,
                    Ok(FileType::Symlink) => links.is_some_and(|links| {
                        // An unreadable link is kept, and its own visit says so.
                        fs::readlinkat(&file, child.as_os_str(), Vec::new()).map_or(true, |t| {
                            links.keeps(Path::new(OsStr::from_bytes(t.to_bytes())))
                        })
                    }),
                    Ok(_) => false,
                }
            });
            self.skipped += (listed - names.len()) as u64;
            self.hash.update(&(names.len() as u64).to_le_bytes());
            for child in names {
                self.field(child.as_bytes());
                if let Some(links) = &mut self.links {
                    links.path.push(&child);
                }
                let visited = self.visit(
                    &file,
                    &child,
                    out.as_ref().map(|p| (p, child.as_os_str())),
                    depth + 1,
                    stage,
                );
                if let Some(links) = &mut self.links {
                    links.path.pop();
                }
                if let Err(err) = visited {
                    self.refuse(stage, err)?;
                }
            }
        } else {
            self.charge(meta.len())?;
            self.hash.update(&meta.len().to_le_bytes());
            if self.read_data {
                let mut left = meta.len();
                let mut buf = vec![0; 65536];
                while left > 0 {
                    let n = left.min(buf.len() as u64) as usize;
                    file.read_exact(&mut buf[..n])?;
                    self.hash.update(&buf[..n]);
                    if let Some(dest) = &mut out {
                        dest.write_all(&buf[..n])?;
                    }
                    left -= n as u64;
                }
            }
        }
        *stage = "entry changed";
        let current = file.metadata()?;
        if current.len() != meta.len()
            || current.ctime() != meta.ctime()
            || current.ctime_nsec() != meta.ctime_nsec()
            || current.modified()? != meta.modified()?
        {
            return Err(invalid());
        }
        if let Some(dest) = out {
            finish(&dest, &meta, &attrs)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self as disk, create_dir, write};
    use std::os::unix::{fs::symlink, net::UnixListener};

    fn roots() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let old = root.join("old");
        create_dir(&old).unwrap();
        (tmp, old, root.join("new"))
    }

    #[test]
    fn a_seal_names_every_kind_it_refuses_in_one_pass_and_no_names() {
        // What still refuses is the person's data that cannot be read
        // whole: here, folders deeper than the walk goes, and a file whose
        // other name is outside the store. Links and sockets that point
        // into the old OS are left out, never listed (the owner's rule).
        let (tmp, old, _) = roots();
        create_dir(old.join("inner")).unwrap();
        write(old.join("kept"), b"bytes").unwrap();
        disk::hard_link(old.join("kept"), tmp.path().join("outside-private")).unwrap();
        for top in ["deep-private", "inner/deeper-private"] {
            let mut deep = old.join(top);
            for _ in 0..130 {
                deep.push("d");
            }
            disk::create_dir_all(&deep).unwrap();
        }
        symlink("/elsewhere/private-target", old.join("first-private")).unwrap();
        let _socket = UnixListener::bind(old.join("inner/socket-private")).unwrap();
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &[7; 32]);
        let why = Store::Engine.seal(&old, &key).unwrap_err();
        assert_eq!(
            why.lines().collect::<Vec<_>>(),
            [
                "cannot seal private store (entry metadata, Other; 2 entries)",
                "cannot seal private store (hard link group, Other)",
            ],
            "{why}"
        );
        assert!(
            !why.contains("private-") && !why.contains("target"),
            "{why}"
        );
        // A copy still stops at the first, and a store left with only
        // what the rule leaves out still seals.
        assert!(Store::Engine.capacity(&old).is_err());
        disk::remove_dir_all(old.join("deep-private")).unwrap();
        disk::remove_dir_all(old.join("inner/deeper-private")).unwrap();
        disk::remove_file(tmp.path().join("outside-private")).unwrap();
        assert!(Store::Engine.seal(&old, &key).is_ok());
    }

    #[test]
    fn only_a_store_changing_while_read_counts_as_live_writes() {
        for live in [
            "cannot seal private store (entry changed, Other)",
            "cannot seal private store (entry metadata, NotFound)",
            "cannot seal private store (file, NotFound)",
            "cannot seal private store (file, UnexpectedEof)",
            "cannot seal private store (entry changed, Other; 2 entries)",
        ] {
            assert!(only_live_writes(live), "{live}");
        }
        for shape in [
            "",
            "cannot seal private store (symlink, Other)",
            "cannot seal private store (socket, Other)",
            "cannot seal private store (hard link, Other)",
            "cannot seal private store (file, PermissionDenied)",
            "cannot seal private store (root, NotFound)",
            "cannot seal private store (link confinement, Other)",
            "cannot seal private store (entry changed, Other)\ncannot seal private store (symlink, Other)",
            "private store copy failed",
        ] {
            assert!(!only_live_writes(shape), "{shape}");
        }
    }

    #[test]
    fn a_store_written_while_it_is_read_fails_only_as_live_writes() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let (_tmp, old, _) = roots();
        create_dir(old.join("sessions")).unwrap();
        write(old.join("sessions/state.json"), vec![1; 300_000]).unwrap();
        write(old.join("log"), b"start").unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let writer = {
            let (old, stop) = (old.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut round = 0usize;
                while !stop.load(Ordering::Relaxed) {
                    round += 1;
                    // The ways an agent writes: replace by rename, append,
                    // rewrite shorter, and a short-lived file.
                    let next = old.join("sessions/.state.json.tmp");
                    write(&next, vec![round as u8; 300_000 + round % 4096]).unwrap();
                    disk::rename(&next, old.join("sessions/state.json")).unwrap();
                    let mut log = disk::OpenOptions::new()
                        .append(true)
                        .open(old.join("log"))
                        .unwrap();
                    log.write_all(&[b'.'; 512]).unwrap();
                    if round.is_multiple_of(7) {
                        write(old.join("log"), b"rotated").unwrap();
                    }
                }
            })
        };
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &[7; 32]);
        // A few hundred refusals, as each race comes only now and then: a
        // file renamed over between its listing and its look is one.
        let (mut refused, mut wrong) = (0, None);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(90);
        while refused < 300 && std::time::Instant::now() < until {
            if let Err(why) = Store::Strict.seal(&old, &key) {
                if !only_live_writes(&why) {
                    wrong = Some(why);
                    break;
                }
                refused += 1;
            }
        }
        stop.store(true, Ordering::Relaxed);
        writer.join().unwrap();
        assert_eq!(wrong, None, "after {refused} live refusals");
        assert!(refused > 0, "the writer never overlapped a read");
        disk::remove_file(old.join("sessions/.state.json.tmp")).ok();
        assert!(Store::Strict.seal(&old, &key).is_ok());
    }

    #[test]
    fn a_store_changing_at_its_top_still_says_its_own_shape() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let (_tmp, old, _) = roots();
        for n in 0..50 {
            write(old.join(format!("kept-{n}")), b"bytes").unwrap();
        }
        let mut deep = old.join("deep");
        for _ in 0..130 {
            deep.push("d");
        }
        disk::create_dir_all(&deep).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let writer = {
            let (old, stop) = (old.clone(), stop.clone());
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    write(old.join(".tmp-entry"), b"x").unwrap();
                    disk::remove_file(old.join(".tmp-entry")).unwrap();
                }
            })
        };
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &[7; 32]);
        let mut hidden = 0;
        for _ in 0..300 {
            let why = Store::Strict.seal(&old, &key).unwrap_err();
            // Never said as live writes alone: the depth is its own shape.
            if only_live_writes(&why) || !why.contains("(entry metadata, Other)") {
                hidden += 1;
            }
        }
        stop.store(true, Ordering::Relaxed);
        writer.join().unwrap();
        assert_eq!(hidden, 0, "the shape went unsaid in {hidden} of 300 reads");
    }

    #[test]
    fn independently_reopens_and_checks_private_bytes_and_metadata() {
        let (_tmp, old, new) = roots();
        create_dir(old.join("empty")).unwrap();
        #[cfg(not(target_os = "macos"))]
        let name = OsStr::from_bytes(b"entry-\xff");
        #[cfg(target_os = "macos")]
        let name = OsStr::new("entry");
        let bytes = vec![0xa5; 70_000];
        write(old.join(name), &bytes).unwrap();
        disk::set_permissions(old.join(name), Permissions::from_mode(0o640)).unwrap();
        assert!(footprint(&old).unwrap() >= bytes.len() as u64);
        assert_eq!(Store::Strict.capacity(&old).unwrap().1, 3);
        duplicate(&old, &new).unwrap();
        verify(&old, &new).unwrap();
        let a = disk::metadata(old.join(name)).unwrap();
        let b = disk::metadata(new.join(name)).unwrap();
        assert_ne!(a.ino(), b.ino());
        assert_eq!((a.uid(), a.gid(), a.mode()), (b.uid(), b.gid(), b.mode()));
        disk::set_permissions(new.join(name), Permissions::from_mode(0o600)).unwrap();
        assert!(verify(&old, &new).is_err());
        disk::set_permissions(new.join(name), Permissions::from_mode(0o640)).unwrap();
        write(new.join(name), vec![0x55; bytes.len()]).unwrap();
        assert!(verify(&old, &new).is_err());
        assert_eq!(disk::read(old.join(name)).unwrap(), bytes);
        write(new.join(name), &bytes).unwrap();
        write(new.join("extra"), b"").unwrap();
        assert!(verify(&old, &new).is_err());
        assert!(verify(&old, &old).is_err());
    }

    #[test]
    fn interrupted_or_nested_targets_are_never_reused() {
        let (_tmp, old, new) = roots();
        create_dir(&new).unwrap();
        write(new.join("pending"), b"preserve").unwrap();
        assert!(duplicate(&old, &new).is_err());
        assert_eq!(disk::read(new.join("pending")).unwrap(), b"preserve");
        assert!(duplicate(&old, &old.join("nested")).is_err());
        assert!(!old.join("nested").exists());
        assert!(duplicate(&old, &new.join("../nested")).is_err());
    }

    #[test]
    fn a_link_in_either_root_or_an_ancestor_is_never_followed() {
        let (_tmp, old, new) = roots();
        symlink(&old, &new).unwrap();
        assert!(footprint(&new).is_err());
        assert!(duplicate(&old, &new).is_err());
        assert!(duplicate(&old, &new.join("nested")).is_err());
        assert!(!old.join("nested").exists());
        assert!(verify(&old, &new).is_err());
    }

    /// The owner's rule (#9961): only files and folders are the person's
    /// data. A link, socket or pipe in a store is left out of its seal and
    /// copy and never refused; a hard-linked file is sealed and copied as a
    /// file.
    #[test]
    fn entries_that_are_never_data_are_left_out_not_refused() {
        let (_tmp, old, new) = roots();
        write(old.join("private-name"), b"private-text").unwrap();
        let key = &[7; 32];
        let alone = Store::Strict.receipt(&old, key).unwrap();
        let size = footprint(&old).unwrap();
        symlink("private-name", old.join("link")).unwrap();
        let _socket = UnixListener::bind(old.join("sock")).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(old.join("pipe"))
                .status()
                .unwrap()
                .success()
        );
        assert_eq!(Store::Strict.receipt(&old, key).unwrap(), alone);
        assert_eq!(footprint(&old).unwrap(), size);
        disk::hard_link(old.join("private-name"), old.join("extra")).unwrap();
        let with_extra = Store::Strict.receipt(&old, key).unwrap();
        assert_ne!(with_extra, alone);
        duplicate(&old, &new).unwrap();
        for left_out in ["link", "sock", "pipe"] {
            assert!(new.join(left_out).symlink_metadata().is_err(), "{left_out}");
        }
        assert_eq!(disk::read(new.join("extra")).unwrap(), b"private-text");
        assert_eq!(disk::metadata(new.join("extra")).unwrap().nlink(), 1);
        assert_eq!(Store::Strict.receipt(&new, key).unwrap(), with_extra);
        // A store's root that is itself a hard-linked file (a first stand
        // cut between its link and its unlink) is sealed as a file.
        let file = old.join("private-name");
        let one = Store::Strict.receipt(&file, key).unwrap();
        disk::remove_file(old.join("extra")).unwrap();
        assert_eq!(Store::Strict.receipt(&file, key).unwrap(), one);
    }

    /// An old-OS store is never walked or checked: even one that cannot
    /// be read seals the same both ways. The person's data still refuses.
    #[test]
    fn an_old_os_store_is_never_checked_and_data_still_is() {
        let (_tmp, old, _new) = roots();
        let gone = old.join("gone");
        let key = &[9; 32];
        assert_eq!(
            seal_of("var/lib/lampos-locks", &gone, key).unwrap(),
            super::super::scope::UNCHECKED
        );
        assert!(seal_of("var/lib/lampos-memory", &gone, key).is_err());
        assert_eq!(
            seal_of("var/lib/lampos-memory", &old, key).unwrap(),
            store("var/lib/lampos-memory").receipt(&old, key).unwrap()
        );
    }

    /// lamp-dbda's Hermes and tasks homes hold sockets their runtimes left
    /// (#9961). Every store seals, sizes and copies as if they were not
    /// there (the owner's rule).
    #[test]
    fn sockets_are_left_out_of_every_store() {
        for policy in [Store::Engine, Store::Hermes] {
            let (_tmp, old, new) = roots();
            create_dir(old.join("run")).unwrap();
            write(old.join("run/state"), b"kept").unwrap();
            let key = &[5; 32];
            let without = policy.receipt(&old, key).unwrap();
            let size = policy.capacity(&old).unwrap();
            let _socket = UnixListener::bind(old.join("run/daemon.sock")).unwrap();
            let _top = UnixListener::bind(old.join("gateway.sock")).unwrap();
            assert_eq!(policy.receipt(&old, key).unwrap(), without);
            assert_eq!(policy.capacity(&old).unwrap(), size);
            policy.duplicate(&old, &new).unwrap();
            assert!(new.join("run/daemon.sock").symlink_metadata().is_err());
            assert!(new.join("gateway.sock").symlink_metadata().is_err());
            assert_eq!(disk::read(new.join("run/state")).unwrap(), b"kept");
            assert_eq!(policy.receipt(&new, key).unwrap(), without);
            assert!(Store::Strict.receipt(&old, key).is_ok());
            assert!(Store::Apps.capacity(&old).is_ok());
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn private_attributes_survive_and_are_verified() {
        let (_tmp, old, new) = roots();
        let key = "user.migration";
        fs::fsetxattr(
            File::open(&old).unwrap(),
            key,
            b"abc",
            fs::XattrFlags::empty(),
        )
        .unwrap();
        duplicate(&old, &new).unwrap();
        fs::fremovexattr(File::open(&new).unwrap(), key).unwrap();
        assert!(verify(&old, &new).is_err());
    }
}
