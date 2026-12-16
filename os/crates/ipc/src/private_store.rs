//! Bounded, blocking private atomic storage shared by required-face clients.
//!
//! A future caller must use one off-thread executor: filesystem calls can block
//! despite the byte limits and nonblocking advisory lock. This module does not
//! parse JSON, start a worker, or connect storage to a production caller.
//!
//! The caller supplies an absolute path under an existing, owned, private parent
//! directory. Symlink components, special files, hard links, and nonprivate files
//! are rejected. Ancestors must be trusted against rename/replacement, and all
//! writers must cooperate with this module's stable per-directory lock. Directory
//! descriptors anchor operations, but advisory locking cannot exclude unrelated
//! code running as the same user. Local filesystem rename, flock, and fsync
//! semantics are required; this is not a network-filesystem transaction protocol.
//!
//! A durable write means file sync, atomic rename, and parent-directory sync all
//! succeeded. A failure after rename is indeterminate: callers must reload and
//! reconcile, never assume that the old bytes remain. Reads may see either side
//! of a concurrent rename and are not themselves durability receipts.

use std::ffi::{OsStr, OsString};
use std::fs::{File, Metadata};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};

use rustix::fs::{AtFlags, FlockOperation, Mode, OFlags};
use sha2::{Digest as _, Sha256};

/// Hard ceiling; each caller supplies its own narrower record limit.
pub const MAX_BYTES: usize = 2 * 1024 * 1024;
pub type Digest = [u8; 32];

const MAX_PATH_BYTES: usize = 4096;
const TEMP_ATTEMPTS: usize = 8;
const RESERVED_PREFIX: &[u8] = b".required-face-store.";
const LOCK_NAME: &str = ".required-face-store.lock";
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Expected {
    Missing,
    Digest(Digest),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Snapshot {
    pub bytes: Vec<u8>,
    pub digest: Digest,
}

/// Bounded error categories; no path or snapshot bytes escape in an outcome.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fault {
    InvalidBytes,
    Path,
    Lock,
    Busy,
    Read,
    Stale,
    Create,
    Write,
    FileSync,
    Rename,
    DirectorySync,
    Revoked,
    Cleanup,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WriteOutcome {
    Durable(Digest),
    NotWritten(Fault),
    Indeterminate(Fault),
}

/// Read at most `MAX_BYTES + 1` bytes; a missing leaf alone returns `None`.
///
/// Empty or oversized files are invalid. The bytes are otherwise opaque. Parent
/// directories must already exist; this function never creates files or locks.
pub fn load(path: &Path, max_bytes: usize) -> io::Result<Option<Snapshot>> {
    if max_bytes == 0 || max_bytes > MAX_BYTES {
        return Err(invalid_size());
    }
    let location = Location::open(path)?;
    read_snapshot(&location, max_bytes)
}

/// Compare the current digest under a stable, nonblocking advisory lock, then
/// replace it with nonempty bounded bytes. `Missing` never overwrites a file.
///
/// The lock is shared by all snapshots in the parent directory, so aliases on
/// case-insensitive filesystems cannot acquire independent writer locks. It is
/// never unlinked, even on failure. Exclusive temp-name collisions are skipped
/// with a bounded retry count; stale temps are never deleted. A failed write may
/// leave its own temp if cleanup cannot verify its inode or complete safely.
pub fn replace(path: &Path, expected: Expected, bytes: &[u8], max_bytes: usize) -> WriteOutcome {
    replace_with(path, expected, bytes, max_bytes, &mut SystemIo)
}

/// Scoped replacement whose final permit is acquired after file sync, directly
/// before rename, and held until directory sync finishes. The owner must order
/// revocation against this permit; a boolean check alone cannot close that race.
/// Scoped crash temporaries can subsequently be removed by `cleanup_temps`.
pub fn replace_fenced<G>(
    path: &Path,
    expected: Expected,
    bytes: &[u8],
    max_bytes: usize,
    final_check: impl FnOnce() -> Option<G>,
) -> WriteOutcome {
    replace_guarded(
        path,
        expected,
        bytes,
        max_bytes,
        &mut SystemIo,
        true,
        final_check,
    )
}

fn scoped_prefix(name: &OsStr) -> String {
    let hash = digest(name.as_bytes());
    let hex: String = hash.iter().map(|v| format!("{v:02x}")).collect();
    format!(".required-face-store.scoped-{hex}-")
}

/// Remove only this target's scoped crash temporaries under the same writer
/// lock, then sync the directory. No canonical file, legacy temp, or another
/// target's temp is touched. Every unlink is anchored and inode checked. This
/// is logical file erasure, not a claim about flash remnants or backups.
/// Unexpected special files, excessive entries, or any failure withhold success.
pub fn cleanup_temps(path: &Path) -> Result<usize, Fault> {
    let location = Location::open(path).map_err(|_| Fault::Path)?;
    let _lock = writer_lock(&location)?;
    let prefix = scoped_prefix(&location.name);
    let mut entries = rustix::fs::Dir::read_from(&location.parent).map_err(|_| Fault::Cleanup)?;
    let mut scanned = 0usize;
    let mut removed = 0usize;
    for entry in &mut entries {
        scanned += 1;
        if scanned > 4096 {
            return Err(Fault::Cleanup);
        }
        let entry = entry.map_err(|_| Fault::Cleanup)?;
        let bytes = entry.file_name().to_bytes();
        if !bytes.starts_with(prefix.as_bytes()) {
            continue;
        }
        let suffix = &bytes[prefix.len()..];
        if suffix.is_empty() || !suffix.iter().all(|b| b.is_ascii_digit() || *b == b'-') {
            return Err(Fault::Cleanup);
        }
        let name = OsStr::from_bytes(bytes);
        let file = open_read(&location.parent, name).map_err(|_| Fault::Cleanup)?;
        let metadata = private_metadata(&file).map_err(|_| Fault::Cleanup)?;
        if metadata.len() > MAX_BYTES as u64 {
            return Err(Fault::Cleanup);
        }
        ensure_named(&location.parent, name, &metadata).map_err(|_| Fault::Cleanup)?;
        rustix::fs::unlinkat(&location.parent, name, AtFlags::empty())
            .map_err(|_| Fault::Cleanup)?;
        removed += 1;
    }
    location
        .parent
        .sync_all()
        .map_err(|_| Fault::DirectorySync)?;
    Ok(removed)
}

struct Location {
    parent: File,
    name: OsString,
}

impl Location {
    fn open(path: &Path) -> io::Result<Self> {
        let raw = path.as_os_str().as_bytes();
        if !path.is_absolute()
            || raw.len() > MAX_PATH_BYTES
            || raw.contains(&0)
            || raw[1..]
                .split(|byte| *byte == b'/')
                .any(|part| part.is_empty() || part == b"." || part == b"..")
        {
            return Err(invalid_path());
        }
        let name = path.file_name().ok_or_else(invalid_path)?;
        if name
            .as_bytes()
            .get(..RESERVED_PREFIX.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(RESERVED_PREFIX))
        {
            return Err(invalid_path());
        }
        let flags = OFlags::RDONLY
            | OFlags::DIRECTORY
            | OFlags::NOFOLLOW
            | OFlags::NONBLOCK
            | OFlags::CLOEXEC;
        let mut parent = File::from(rustix::fs::open("/", flags, Mode::empty())?);
        for component in path.parent().ok_or_else(invalid_path)?.components() {
            match component {
                Component::RootDir => {}
                Component::Normal(name) => {
                    parent = File::from(rustix::fs::openat(&parent, name, flags, Mode::empty())?);
                }
                _ => return Err(invalid_path()),
            }
        }
        let metadata = parent.metadata()?;
        if !metadata.is_dir()
            || metadata.uid() != rustix::process::geteuid().as_raw()
            || metadata.mode() & 0o7077 != 0
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "snapshot parent must be owned and private",
            ));
        }
        Ok(Self {
            parent,
            name: name.to_owned(),
        })
    }
}

fn invalid_path() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "invalid snapshot path")
}

fn private_metadata(file: &File) -> io::Result<Metadata> {
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.nlink() != 1
        || metadata.uid() != rustix::process::geteuid().as_raw()
        || metadata.mode() & 0o7077 != 0
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "snapshot object must be an owned private regular file with one link",
        ));
    }
    Ok(metadata)
}

fn open_read(parent: &File, name: &OsStr) -> io::Result<File> {
    Ok(File::from(rustix::fs::openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )?))
}

fn read_snapshot(location: &Location, max_bytes: usize) -> io::Result<Option<Snapshot>> {
    let file = match open_read(&location.parent, &location.name) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let metadata = private_metadata(&file)?;
    if metadata.len() == 0 || metadata.len() > max_bytes as u64 {
        return Err(invalid_size());
    }
    let bytes = read_bounded(file, max_bytes)?;
    Ok(Some(Snapshot {
        digest: digest(&bytes),
        bytes,
    }))
}

fn read_bounded(reader: impl Read, max_bytes: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(max_bytes + 1);
    reader
        .take((max_bytes + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() > max_bytes {
        return Err(invalid_size());
    }
    Ok(bytes)
}

fn invalid_size() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid snapshot byte count")
}

fn digest(bytes: &[u8]) -> Digest {
    Sha256::digest(bytes).into()
}

fn ensure_named(parent: &File, name: &OsStr, metadata: &Metadata) -> io::Result<()> {
    let named = private_metadata(&open_read(parent, name)?)?;
    if named.dev() != metadata.dev() || named.ino() != metadata.ino() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "snapshot object changed identity",
        ));
    }
    Ok(())
}

fn writer_lock(location: &Location) -> Result<File, Fault> {
    let lock = File::from(
        rustix::fs::openat(
            &location.parent,
            LOCK_NAME,
            OFlags::RDWR | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::from_bits_retain(0o600),
        )
        .map_err(|_| Fault::Lock)?,
    );
    let metadata = private_metadata(&lock).map_err(|_| Fault::Lock)?;
    rustix::fs::flock(&lock, FlockOperation::NonBlockingLockExclusive).map_err(|error| {
        if io::Error::from(error).kind() == io::ErrorKind::WouldBlock {
            Fault::Busy
        } else {
            Fault::Lock
        }
    })?;
    ensure_named(&location.parent, OsStr::new(LOCK_NAME), &metadata).map_err(|_| Fault::Lock)?;
    Ok(lock)
}

struct Temporary<'a> {
    parent: &'a File,
    name: OsString,
    file: File,
    metadata: Metadata,
    renamed: bool,
}

impl<'a> Temporary<'a> {
    fn create(parent: &'a File, operations: &mut impl WriteIo, prefix: &str) -> io::Result<Self> {
        for _ in 0..TEMP_ATTEMPTS {
            let sequence = TEMP_SEQUENCE
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                    value.checked_add(1)
                })
                .map_err(|_| io::Error::other("snapshot temp sequence exhausted"))?;
            let name = OsString::from(format!("{prefix}{}-{sequence}", std::process::id()));
            let file = match operations.create(parent, &name) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            };
            // If metadata cannot be read, leave the exclusive temp for inspection.
            let metadata = file.metadata()?;
            let temporary = Self {
                parent,
                name,
                file,
                metadata,
                renamed: false,
            };
            private_metadata(&temporary.file)?;
            return Ok(temporary);
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "snapshot temp attempts exhausted",
        ))
    }
}

impl Drop for Temporary<'_> {
    fn drop(&mut self) {
        if !self.renamed && ensure_named(self.parent, &self.name, &self.metadata).is_ok() {
            // Never unlink a collision, substituted inode, or unverifiable temp.
            let _ = rustix::fs::unlinkat(self.parent, &self.name, AtFlags::empty());
        }
    }
}

/// Private seam for fault tests; production always uses the filesystem methods.
trait WriteIo {
    fn create(&mut self, parent: &File, name: &OsStr) -> io::Result<File> {
        Ok(File::from(rustix::fs::openat(
            parent,
            name,
            OFlags::WRONLY
                | OFlags::CREATE
                | OFlags::EXCL
                | OFlags::NOFOLLOW
                | OFlags::NONBLOCK
                | OFlags::CLOEXEC,
            Mode::from_bits_retain(0o600),
        )?))
    }

    fn write(&mut self, file: &mut File, bytes: &[u8]) -> io::Result<()> {
        file.write_all(bytes)
    }

    fn file_sync(&mut self, file: &File) -> io::Result<()> {
        file.sync_all()
    }

    fn rename(&mut self, parent: &File, source: &OsStr, target: &OsStr) -> io::Result<()> {
        Ok(rustix::fs::renameat(parent, source, parent, target)?)
    }

    fn directory_sync(&mut self, parent: &File) -> io::Result<()> {
        parent.sync_all()
    }
}

struct SystemIo;
impl WriteIo for SystemIo {}

fn replace_with(
    path: &Path,
    expected: Expected,
    bytes: &[u8],
    max_bytes: usize,
    operations: &mut impl WriteIo,
) -> WriteOutcome {
    replace_guarded(path, expected, bytes, max_bytes, operations, false, || {
        Some(())
    })
}

fn replace_guarded<G>(
    path: &Path,
    expected: Expected,
    bytes: &[u8],
    max_bytes: usize,
    operations: &mut impl WriteIo,
    scoped: bool,
    final_check: impl FnOnce() -> Option<G>,
) -> WriteOutcome {
    if max_bytes == 0 || max_bytes > MAX_BYTES || bytes.is_empty() || bytes.len() > max_bytes {
        return WriteOutcome::NotWritten(Fault::InvalidBytes);
    }
    let location = match Location::open(path) {
        Ok(location) => location,
        Err(_) => return WriteOutcome::NotWritten(Fault::Path),
    };
    let _lock = match writer_lock(&location) {
        Ok(lock) => lock,
        Err(fault) => return WriteOutcome::NotWritten(fault),
    };
    let previous = match read_snapshot(&location, max_bytes) {
        Ok(previous) => previous,
        Err(_) => return WriteOutcome::NotWritten(Fault::Read),
    };
    let matches = match (expected, previous.as_ref()) {
        (Expected::Missing, None) => true,
        (Expected::Digest(expected), Some(previous)) => expected == previous.digest,
        _ => false,
    };
    if !matches {
        return WriteOutcome::NotWritten(Fault::Stale);
    }
    let prefix = if scoped {
        scoped_prefix(&location.name)
    } else {
        ".required-face-store.tmp-".to_owned()
    };
    let mut temporary = match Temporary::create(&location.parent, operations, &prefix) {
        Ok(temporary) => temporary,
        Err(_) => return WriteOutcome::NotWritten(Fault::Create),
    };
    if operations.write(&mut temporary.file, bytes).is_err() {
        return WriteOutcome::NotWritten(Fault::Write);
    }
    if operations.file_sync(&temporary.file).is_err() {
        return WriteOutcome::NotWritten(Fault::FileSync);
    }
    let Some(_permit) = final_check() else {
        return WriteOutcome::NotWritten(Fault::Revoked);
    };
    if ensure_named(&location.parent, &temporary.name, &temporary.metadata).is_err()
        || operations
            .rename(&location.parent, &temporary.name, &location.name)
            .is_err()
    {
        return WriteOutcome::NotWritten(Fault::Rename);
    }
    temporary.renamed = true;
    if operations.directory_sync(&location.parent).is_err() {
        return WriteOutcome::Indeterminate(Fault::DirectorySync);
    }
    WriteOutcome::Durable(digest(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    const MAX_BYTES: usize = 16 * 1024;
    fn load(path: &Path) -> io::Result<Option<Snapshot>> {
        super::load(path, MAX_BYTES)
    }
    fn replace(path: &Path, expected: Expected, bytes: &[u8]) -> WriteOutcome {
        super::replace(path, expected, bytes, MAX_BYTES)
    }
    fn replace_with(
        path: &Path,
        expected: Expected,
        bytes: &[u8],
        operations: &mut impl WriteIo,
    ) -> WriteOutcome {
        super::replace_with(path, expected, bytes, MAX_BYTES, operations)
    }
    fn read_bounded(reader: impl Read) -> io::Result<Vec<u8>> {
        super::read_bounded(reader, MAX_BYTES)
    }

    use std::fs::{self, DirBuilder, OpenOptions};
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, symlink};
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::{Arc, Barrier};
    use std::time::Instant;

    static TEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            // Keep Unix socket paths within macOS's small sockaddr_un limit.
            let parent = std::env::temp_dir().canonicalize().unwrap();
            for _ in 0..16 {
                let root = parent.join(format!(
                    "rfs-{}-{}",
                    std::process::id(),
                    TEST_SEQUENCE.fetch_add(1, Ordering::Relaxed)
                ));
                match DirBuilder::new().mode(0o700).create(&root) {
                    Ok(()) => return Self(root),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => panic!("create private test directory: {error}"),
                }
            }
            panic!("private test directory attempts exhausted")
        }

        fn path(&self) -> PathBuf {
            self.0.join("state")
        }

        fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
                .unwrap()
                .write_all(bytes)
                .unwrap();
            path
        }

        fn create_old(&self) -> Digest {
            let old = digest(b"old");
            assert_eq!(
                replace(&self.path(), Expected::Missing, b"old"),
                WriteOutcome::Durable(old)
            );
            old
        }

        fn temp_names(&self) -> Vec<OsString> {
            fs::read_dir(&self.0)
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .filter(|name| name.as_bytes().starts_with(b".required-face-store.tmp-"))
                .collect()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            if !std::thread::panicking() {
                fs::remove_dir_all(&self.0).unwrap();
            }
        }
    }

    #[test]
    fn opaque_round_trip_and_compare_and_replace() {
        let fixture = Fixture::new();
        assert_eq!(load(&fixture.path()).unwrap(), None);
        assert!(!fixture.0.join(LOCK_NAME).exists());
        let first = b"opaque bytes, not JSON\0\xff";
        assert_eq!(
            replace(&fixture.path(), Expected::Missing, first),
            WriteOutcome::Durable(digest(first))
        );
        assert_eq!(
            load(&fixture.path()).unwrap(),
            Some(Snapshot {
                bytes: first.to_vec(),
                digest: digest(first),
            })
        );
        assert_eq!(
            replace(&fixture.path(), Expected::Missing, b"rejected"),
            WriteOutcome::NotWritten(Fault::Stale)
        );
        assert_eq!(
            replace(&fixture.path(), Expected::Digest(digest(first)), b"next"),
            WriteOutcome::Durable(digest(b"next"))
        );
        assert_eq!(
            replace(&fixture.path(), Expected::Digest(digest(first)), b"stale"),
            WriteOutcome::NotWritten(Fault::Stale)
        );
        assert_eq!(load(&fixture.path()).unwrap().unwrap().bytes, b"next");
        assert!(fixture.temp_names().is_empty());
        assert_eq!(fs::metadata(fixture.path()).unwrap().mode() & 0o777, 0o600);
    }

    #[test]
    fn expected_digest_cannot_create_missing_state() {
        let fixture = Fixture::new();
        assert_eq!(
            replace(&fixture.path(), Expected::Digest([0; 32]), b"new"),
            WriteOutcome::NotWritten(Fault::Stale)
        );
        assert!(!fixture.path().exists());
        assert!(fixture.temp_names().is_empty());
    }

    #[test]
    fn byte_bounds_are_enforced_without_writing() {
        let fixture = Fixture::new();
        for bytes in [Vec::new(), vec![7; MAX_BYTES + 1]] {
            assert_eq!(
                replace(&fixture.path(), Expected::Missing, &bytes),
                WriteOutcome::NotWritten(Fault::InvalidBytes)
            );
            assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 0);
        }
        let bytes = vec![9; MAX_BYTES];
        assert_eq!(
            replace(&fixture.path(), Expected::Missing, &bytes),
            WriteOutcome::Durable(digest(&bytes))
        );
        assert_eq!(load(&fixture.path()).unwrap().unwrap().bytes, bytes);
    }

    #[test]
    fn reader_rejects_empty_oversized_and_sparse_files() {
        let fixture = Fixture::new();
        for (name, length) in [
            ("empty", 0),
            ("oversize", MAX_BYTES as u64 + 1),
            ("sparse", 1 << 32),
        ] {
            let path = fixture.put(name, b"");
            OpenOptions::new()
                .write(true)
                .open(&path)
                .unwrap()
                .set_len(length)
                .unwrap();
            assert_eq!(load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
            assert_eq!(
                replace(&path, Expected::Missing, b"new"),
                WriteOutcome::NotWritten(Fault::Read)
            );
            assert_eq!(fs::metadata(path).unwrap().len(), length);
        }
    }

    #[test]
    fn bounded_reader_stops_at_max_plus_one_even_if_input_never_ends() {
        struct Endless(usize);
        impl Read for Endless {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                buffer.fill(1);
                self.0 += buffer.len();
                Ok(buffer.len())
            }
        }
        let mut reader = Endless(0);
        assert_eq!(
            read_bounded(&mut reader).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(reader.0, MAX_BYTES + 1);
        assert!(read_bounded(&b""[..]).is_err());
        let maximum = vec![3; MAX_BYTES];
        assert_eq!(read_bounded(maximum.as_slice()).unwrap().len(), MAX_BYTES);
    }

    #[test]
    fn malformed_paths_and_missing_parents_are_rejected() {
        let fixture = Fixture::new();
        let mut paths = vec![
            PathBuf::new(),
            PathBuf::from("relative"),
            PathBuf::from("/"),
            fixture.0.join("."),
            fixture.0.join("../state"),
            fixture.0.join("nested/./state"),
            fixture.0.join("missing/state"),
            fixture.0.join(LOCK_NAME),
            fixture.0.join(".REQUIRED-FACE-STORE.LOCK"),
            fixture.0.join(".required-face-store.tmp-stale"),
            PathBuf::from(OsStr::from_bytes(b"/bad\0path")),
            PathBuf::from(format!("/{:x<4096}", "")),
        ];
        let mut trailing = fixture.path().into_os_string();
        trailing.push("/");
        paths.push(PathBuf::from(trailing));
        for path in paths {
            assert!(load(&path).is_err());
            assert_eq!(
                replace(&path, Expected::Missing, b"new"),
                WriteOutcome::NotWritten(Fault::Path)
            );
        }
        assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 0);
    }

    #[test]
    fn symlink_parent_and_nonprivate_parent_are_rejected() {
        let fixture = Fixture::new();
        DirBuilder::new()
            .mode(0o700)
            .create(fixture.0.join("real"))
            .unwrap();
        symlink(fixture.0.join("real"), fixture.0.join("alias")).unwrap();
        let alias = fixture.0.join("alias/state");
        assert!(load(&alias).is_err());
        assert_eq!(
            replace(&alias, Expected::Missing, b"new"),
            WriteOutcome::NotWritten(Fault::Path)
        );
        fs::set_permissions(&fixture.0, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(load(&fixture.path()).is_err());
        assert_eq!(
            replace(&fixture.path(), Expected::Missing, b"new"),
            WriteOutcome::NotWritten(Fault::Path)
        );
        fs::set_permissions(&fixture.0, fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn symlinks_hard_links_directories_and_nonprivate_files_are_not_snapshots() {
        let fixture = Fixture::new();
        let original = fixture.put("original", b"protected");
        symlink(&original, fixture.0.join("symlink")).unwrap();
        fs::hard_link(&original, fixture.0.join("hardlink")).unwrap();
        DirBuilder::new()
            .mode(0o700)
            .create(fixture.0.join("directory"))
            .unwrap();
        let readable = fixture.put("readable", b"private");
        fs::set_permissions(&readable, fs::Permissions::from_mode(0o644)).unwrap();
        for name in ["original", "symlink", "hardlink", "directory", "readable"] {
            let path = fixture.0.join(name);
            assert!(load(&path).is_err());
            assert_eq!(
                replace(&path, Expected::Missing, b"new"),
                WriteOutcome::NotWritten(Fault::Read)
            );
        }
        assert_eq!(fs::read(original).unwrap(), b"protected");
        assert!(
            fs::symlink_metadata(fixture.0.join("symlink"))
                .unwrap()
                .is_symlink()
        );
        assert!(fixture.0.join("directory").is_dir());
    }

    #[test]
    fn fifo_and_socket_cannot_block_or_become_snapshots() {
        let fixture = Fixture::new();
        let fifo = fixture.0.join("fifo");
        assert!(
            Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success()
        );
        let socket = fixture.0.join("socket");
        let _listener = UnixListener::bind(&socket).unwrap();
        for path in [fifo, socket] {
            let start = Instant::now();
            assert!(load(&path).is_err());
            assert_eq!(
                replace(&path, Expected::Missing, b"new"),
                WriteOutcome::NotWritten(Fault::Read)
            );
            assert!(start.elapsed().as_secs() < 2);
        }
    }

    #[test]
    fn lock_rejects_symlinks_special_files_and_multiple_links() {
        for kind in ["symlink", "directory", "fifo", "hardlink", "public"] {
            let fixture = Fixture::new();
            let lock = fixture.0.join(LOCK_NAME);
            let protected = fixture.put("protected", b"keep");
            match kind {
                "symlink" => symlink(&protected, &lock).unwrap(),
                "directory" => DirBuilder::new().mode(0o700).create(&lock).unwrap(),
                "fifo" => assert!(
                    Command::new("mkfifo")
                        .arg(&lock)
                        .status()
                        .unwrap()
                        .success()
                ),
                "hardlink" => fs::hard_link(&protected, &lock).unwrap(),
                "public" => {
                    fixture.put(LOCK_NAME, b"keep lock");
                    fs::set_permissions(&lock, fs::Permissions::from_mode(0o644)).unwrap();
                }
                _ => unreachable!(),
            }
            assert_eq!(
                replace(&fixture.path(), Expected::Missing, b"new"),
                WriteOutcome::NotWritten(Fault::Lock)
            );
            assert!(!fixture.path().exists());
            assert_eq!(fs::read(&protected).unwrap(), b"keep");
            assert!(fs::symlink_metadata(&lock).is_ok());
        }
    }

    #[test]
    fn stable_lock_is_nonblocking_and_is_never_replaced_or_unlinked() {
        let fixture = Fixture::new();
        let location = Location::open(&fixture.path()).unwrap();
        let lock = writer_lock(&location).unwrap();
        let identity = lock.metadata().unwrap();
        let start = Instant::now();
        assert_eq!(
            replace(&fixture.path(), Expected::Missing, b"new"),
            WriteOutcome::NotWritten(Fault::Busy)
        );
        assert!(start.elapsed().as_secs() < 2);
        drop(lock);
        let old = fixture.create_old();
        assert_eq!(
            replace(&fixture.path(), Expected::Digest(old), b"new"),
            WriteOutcome::Durable(digest(b"new"))
        );
        let after = fs::metadata(fixture.0.join(LOCK_NAME)).unwrap();
        assert_eq!((identity.dev(), identity.ino()), (after.dev(), after.ino()));
        assert_eq!(after.len(), 0);
    }

    #[test]
    fn simultaneous_compare_and_replace_has_one_winner() {
        let fixture = Fixture::new();
        let old = fixture.create_old();
        let barrier = Arc::new(Barrier::new(3));
        let handles: Vec<_> = [b"one".to_vec(), b"two".to_vec()]
            .into_iter()
            .map(|bytes| {
                let path = fixture.path();
                let barrier = Arc::clone(&barrier);
                std::thread::spawn(move || {
                    barrier.wait();
                    replace(&path, Expected::Digest(old), &bytes)
                })
            })
            .collect();
        barrier.wait();
        let outcomes: Vec<_> = handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect();
        assert_eq!(
            outcomes
                .iter()
                .filter(|outcome| matches!(outcome, WriteOutcome::Durable(_)))
                .count(),
            1
        );
        assert_eq!(
            outcomes
                .iter()
                .filter(|outcome| matches!(
                    outcome,
                    WriteOutcome::NotWritten(Fault::Busy | Fault::Stale)
                ))
                .count(),
            1
        );
        let stored = load(&fixture.path()).unwrap().unwrap();
        assert!(stored.bytes == b"one" || stored.bytes == b"two");
        assert!(outcomes.contains(&WriteOutcome::Durable(stored.digest)));
    }

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum Stage {
        Create,
        Write,
        FileSync,
        Rename,
        DirectorySync,
    }

    struct Injected {
        fail: Option<Stage>,
        calls: Vec<Stage>,
    }

    impl Injected {
        fn check(&mut self, stage: Stage) -> io::Result<()> {
            self.calls.push(stage);
            if self.fail == Some(stage) {
                Err(io::Error::other("injected storage fault"))
            } else {
                Ok(())
            }
        }
    }

    impl WriteIo for Injected {
        fn create(&mut self, parent: &File, name: &OsStr) -> io::Result<File> {
            self.check(Stage::Create)?;
            SystemIo.create(parent, name)
        }
        fn write(&mut self, file: &mut File, bytes: &[u8]) -> io::Result<()> {
            if self.fail == Some(Stage::Write) {
                file.write_all(&bytes[..1])?;
            }
            self.check(Stage::Write)?;
            SystemIo.write(file, bytes)
        }
        fn file_sync(&mut self, file: &File) -> io::Result<()> {
            self.check(Stage::FileSync)?;
            SystemIo.file_sync(file)
        }
        fn rename(&mut self, parent: &File, source: &OsStr, target: &OsStr) -> io::Result<()> {
            self.check(Stage::Rename)?;
            SystemIo.rename(parent, source, target)
        }
        fn directory_sync(&mut self, parent: &File) -> io::Result<()> {
            self.check(Stage::DirectorySync)?;
            SystemIo.directory_sync(parent)
        }
    }

    #[test]
    fn every_pre_rename_fault_preserves_old_bytes_and_inode() {
        for (stage, fault, call_count) in [
            (Stage::Create, Fault::Create, 1),
            (Stage::Write, Fault::Write, 2),
            (Stage::FileSync, Fault::FileSync, 3),
            (Stage::Rename, Fault::Rename, 4),
        ] {
            let fixture = Fixture::new();
            let old = fixture.create_old();
            let before = fs::metadata(fixture.path()).unwrap();
            let mut operations = Injected {
                fail: Some(stage),
                calls: Vec::new(),
            };
            assert_eq!(
                replace_with(
                    &fixture.path(),
                    Expected::Digest(old),
                    b"new",
                    &mut operations
                ),
                WriteOutcome::NotWritten(fault)
            );
            assert_eq!(operations.calls.len(), call_count);
            let after = fs::metadata(fixture.path()).unwrap();
            assert_eq!((before.dev(), before.ino()), (after.dev(), after.ino()));
            assert_eq!(load(&fixture.path()).unwrap().unwrap().bytes, b"old");
            assert!(fixture.temp_names().is_empty());
            assert!(fixture.0.join(LOCK_NAME).exists());
        }
    }

    #[test]
    fn pre_rename_fault_does_not_create_missing_state() {
        let fixture = Fixture::new();
        let mut operations = Injected {
            fail: Some(Stage::FileSync),
            calls: Vec::new(),
        };
        assert_eq!(
            replace_with(&fixture.path(), Expected::Missing, b"new", &mut operations),
            WriteOutcome::NotWritten(Fault::FileSync)
        );
        assert_eq!(load(&fixture.path()).unwrap(), None);
        assert!(fixture.temp_names().is_empty());
    }

    #[test]
    fn directory_sync_failure_is_indeterminate_and_keeps_new_state() {
        let fixture = Fixture::new();
        let old = fixture.create_old();
        let mut operations = Injected {
            fail: Some(Stage::DirectorySync),
            calls: Vec::new(),
        };
        assert_eq!(
            replace_with(
                &fixture.path(),
                Expected::Digest(old),
                b"new",
                &mut operations
            ),
            WriteOutcome::Indeterminate(Fault::DirectorySync)
        );
        assert_eq!(load(&fixture.path()).unwrap().unwrap().bytes, b"new");
        assert!(fixture.temp_names().is_empty());
        assert_eq!(
            operations.calls,
            vec![
                Stage::Create,
                Stage::Write,
                Stage::FileSync,
                Stage::Rename,
                Stage::DirectorySync
            ]
        );
        assert_eq!(
            replace(&fixture.path(), Expected::Digest(old), b"retry"),
            WriteOutcome::NotWritten(Fault::Stale)
        );
    }

    #[test]
    fn durable_outcome_requires_all_operations_in_order() {
        let fixture = Fixture::new();
        let mut operations = Injected {
            fail: None,
            calls: Vec::new(),
        };
        assert_eq!(
            replace_with(&fixture.path(), Expected::Missing, b"new", &mut operations),
            WriteOutcome::Durable(digest(b"new"))
        );
        assert_eq!(
            operations.calls,
            vec![
                Stage::Create,
                Stage::Write,
                Stage::FileSync,
                Stage::Rename,
                Stage::DirectorySync
            ]
        );
    }

    struct Collisions {
        remaining: usize,
        names: Vec<OsString>,
    }

    impl WriteIo for Collisions {
        fn create(&mut self, parent: &File, name: &OsStr) -> io::Result<File> {
            if self.remaining > 0 {
                self.remaining -= 1;
                self.names.push(name.to_owned());
                SystemIo.create(parent, name)?.write_all(b"stale temp")?;
            }
            SystemIo.create(parent, name)
        }
    }

    #[test]
    fn stale_temp_collisions_are_bounded_and_never_removed() {
        for collisions in [1, TEMP_ATTEMPTS] {
            let fixture = Fixture::new();
            let old = fixture.create_old();
            let mut operations = Collisions {
                remaining: collisions,
                names: Vec::new(),
            };
            let outcome = replace_with(
                &fixture.path(),
                Expected::Digest(old),
                b"new",
                &mut operations,
            );
            if collisions < TEMP_ATTEMPTS {
                assert_eq!(outcome, WriteOutcome::Durable(digest(b"new")));
            } else {
                assert_eq!(outcome, WriteOutcome::NotWritten(Fault::Create));
                assert_eq!(load(&fixture.path()).unwrap().unwrap().bytes, b"old");
            }
            assert_eq!(operations.names.len(), collisions);
            assert_eq!(fixture.temp_names().len(), collisions);
            for name in operations.names {
                assert_eq!(fs::read(fixture.0.join(name)).unwrap(), b"stale temp");
            }
        }
    }

    #[test]
    fn cleanup_does_not_unlink_a_substituted_temp() {
        let fixture = Fixture::new();
        let location = Location::open(&fixture.path()).unwrap();
        let temporary =
            Temporary::create(&location.parent, &mut SystemIo, ".required-face-store.tmp-")
                .unwrap();
        let path = fixture.0.join(&temporary.name);
        fs::remove_file(&path).unwrap();
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .unwrap()
            .write_all(b"substitute")
            .unwrap();
        drop(temporary);
        assert_eq!(fs::read(path).unwrap(), b"substitute");
    }
    #[test]
    fn final_permit_runs_after_file_sync_and_lives_through_directory_sync() {
        use std::cell::Cell;
        struct Held<'a>(&'a Cell<bool>);
        impl Drop for Held<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        struct Ordered<'a> {
            synced: &'a Cell<bool>,
            held: &'a Cell<bool>,
        }
        impl WriteIo for Ordered<'_> {
            fn file_sync(&mut self, file: &File) -> io::Result<()> {
                file.sync_all()?;
                self.synced.set(true);
                Ok(())
            }
            fn directory_sync(&mut self, parent: &File) -> io::Result<()> {
                assert!(self.held.get());
                parent.sync_all()
            }
        }
        let f = Fixture::new();
        let synced = Cell::new(false);
        let held = Cell::new(false);
        let out = super::replace_guarded(
            &f.path(),
            Expected::Missing,
            b"new",
            MAX_BYTES,
            &mut Ordered {
                synced: &synced,
                held: &held,
            },
            true,
            || {
                assert!(synced.get());
                held.set(true);
                Some(Held(&held))
            },
        );
        assert_eq!(out, WriteOutcome::Durable(digest(b"new")));
        assert!(!held.get());
        assert_eq!(
            super::replace_fenced(
                &f.path(),
                Expected::Digest(digest(b"new")),
                b"revoked",
                MAX_BYTES,
                || None::<()>
            ),
            WriteOutcome::NotWritten(Fault::Revoked)
        );
        assert_eq!(fs::read(f.path()).unwrap(), b"new");
    }

    #[test]
    fn scoped_cleanup_erases_only_owned_target_crash_copies() {
        let f = Fixture::new();
        f.create_old();
        let prefix = scoped_prefix(OsStr::new("state"));
        let target = f.put(&format!("{prefix}123-456"), b"crashed biometric snapshot");
        let other = f.put(
            &format!("{}123-456", scoped_prefix(OsStr::new("another-state"))),
            b"other target",
        );
        let legacy = f.put(".required-face-store.tmp-123-456", b"other legacy writer");
        assert_eq!(cleanup_temps(&f.path()), Ok(1));
        assert!(!target.exists());
        assert!(other.exists());
        assert!(legacy.exists());
        assert_eq!(fs::read(f.path()).unwrap(), b"old");
        assert_eq!(cleanup_temps(&f.path()), Ok(0));
    }

    #[test]
    fn scoped_cleanup_refuses_special_or_substituted_files() {
        let f = Fixture::new();
        let name = format!("{}123-456", scoped_prefix(OsStr::new("state")));
        let target = f.put("keep", b"unrelated");
        std::os::unix::fs::symlink(&target, f.0.join(&name)).unwrap();
        assert_eq!(cleanup_temps(&f.path()), Err(Fault::Cleanup));
        assert_eq!(fs::read(target).unwrap(), b"unrelated");
        assert!(
            f.0.join(name)
                .symlink_metadata()
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }
}

#[cfg(test)]
mod caller_limits {
    use super::*;
    #[test]
    fn invalid_caller_limits_fail_before_path_access() {
        for limit in [0, MAX_BYTES + 1, usize::MAX] {
            assert!(load(Path::new("not-absolute"), limit).is_err());
            assert_eq!(
                replace(Path::new("not-absolute"), Expected::Missing, b"x", limit),
                WriteOutcome::NotWritten(Fault::InvalidBytes)
            );
        }
    }
}
