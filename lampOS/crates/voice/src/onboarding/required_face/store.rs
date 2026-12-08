//! Voice's 16 KiB required-face checkpoint limit over the shared private CAS writer.
//! Blocking I/O must run on the caller's one off-thread executor.

pub use lamp_ipc::private_store::{Digest, Expected, Fault, Snapshot, WriteOutcome};
use std::{io, path::Path};
pub const MAX_BYTES: usize = 16 * 1024;

pub fn load(path: &Path) -> io::Result<Option<Snapshot>> {
    lamp_ipc::private_store::load(path, MAX_BYTES)
}

pub fn replace(path: &Path, expected: Expected, bytes: &[u8]) -> WriteOutcome {
    lamp_ipc::private_store::replace_fenced(path, expected, bytes, MAX_BYTES, || Some(()))
}

/// Attribute old unscoped crash copies before retiring the target binding.
/// The private checkpoint directory has one writer. Unknown, partial, linked,
/// substituted or different-target copies withhold completion rather than being
/// guessed away. All opens/unlinks stay anchored to checked descriptors.
pub(crate) fn cleanup_private_copies(path: &Path, target: [u8; 32]) -> io::Result<()> {
    use rustix::fs::{AtFlags, FlockOperation, Mode, OFlags};
    use std::{
        ffi::OsStr,
        io::Read,
        os::unix::{ffi::OsStrExt, fs::MetadataExt},
    };
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut dir = std::fs::File::from(rustix::fs::open("/", flags, Mode::empty())?);
    for component in path
        .parent()
        .ok_or_else(|| io::Error::other("missing parent"))?
        .components()
    {
        match component {
            std::path::Component::RootDir => {}
            std::path::Component::Normal(part) => {
                dir = std::fs::File::from(rustix::fs::openat(&dir, part, flags, Mode::empty())?)
            }
            _ => return Err(io::Error::other("invalid checkpoint path")),
        }
    }
    let meta = dir.metadata()?;
    if meta.uid() != rustix::process::geteuid().as_raw() || meta.mode() & 0o7077 != 0 {
        return Err(io::Error::other("checkpoint directory not private"));
    }
    let lock = std::fs::File::from(rustix::fs::openat(
        &dir,
        ".required-face-store.lock",
        OFlags::RDWR | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )?);
    let lock_meta = lock.metadata()?;
    if !lock_meta.is_file()
        || lock_meta.nlink() != 1
        || lock_meta.uid() != meta.uid()
        || lock_meta.mode() & 0o7077 != 0
    {
        return Err(io::Error::other("checkpoint lock invalid"));
    }
    rustix::fs::flock(&lock, FlockOperation::NonBlockingLockExclusive)?;
    let mut entries = rustix::fs::Dir::read_from(&dir)?;
    for (count, entry) in (&mut entries).enumerate() {
        if count >= 4096 {
            return Err(io::Error::other("too many checkpoint entries"));
        }
        let entry = entry?;
        let bytes = entry.file_name().to_bytes();
        let prefix = b".required-face-store.tmp-";
        if !bytes.starts_with(prefix) {
            continue;
        }
        let suffix = &bytes[prefix.len()..];
        if suffix.is_empty() || !suffix.iter().all(|b| b.is_ascii_digit() || *b == b'-') {
            return Err(io::Error::other("unattributed checkpoint temporary"));
        }
        let name = OsStr::from_bytes(bytes);
        let file = std::fs::File::from(rustix::fs::openat(
            &dir,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )?);
        let kept = file.metadata()?;
        if !kept.is_file()
            || kept.nlink() != 1
            || kept.uid() != meta.uid()
            || kept.mode() & 0o7077 != 0
            || kept.len() > MAX_BYTES as u64
        {
            return Err(io::Error::other("checkpoint temporary invalid"));
        }
        let mut contents = Vec::new();
        file.take(MAX_BYTES as u64 + 1).read_to_end(&mut contents)?;
        if super::Checkpoint::decode(&contents)
            .ok()
            .is_none_or(|c| c.binding().target != target)
        {
            return Err(io::Error::other("checkpoint temporary not attributed"));
        }
        let named = rustix::fs::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
        if named.st_dev as u64 != kept.dev() || named.st_ino != kept.ino() || named.st_nlink != 1 {
            return Err(io::Error::other("checkpoint temporary substituted"));
        }
        rustix::fs::unlinkat(&dir, name, AtFlags::empty())?;
    }
    dir.sync_all()?;
    drop(lock);
    lamp_ipc::private_store::cleanup_temps(path)
        .map_err(|_| io::Error::other("checkpoint scoped cleanup"))?;
    Ok(())
}

/// Remove one exact non-reserved owned snapshot after replacing its private
/// payload. No symlink, hardlink, different digest or substituted inode qualifies.
pub(crate) fn remove_snapshot(path: &Path, expected: Digest) -> io::Result<()> {
    use rustix::fs::{AtFlags, Mode, OFlags};
    use std::{io::Read, os::unix::fs::MetadataExt};
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut dir = std::fs::File::from(rustix::fs::open("/", flags, Mode::empty())?);
    for component in path
        .parent()
        .ok_or_else(|| io::Error::other("missing parent"))?
        .components()
    {
        match component {
            std::path::Component::RootDir => {}
            std::path::Component::Normal(part) => {
                dir = std::fs::File::from(rustix::fs::openat(&dir, part, flags, Mode::empty())?)
            }
            _ => return Err(io::Error::other("invalid snapshot path")),
        }
    }
    let owner = dir.metadata()?;
    if owner.uid() != rustix::process::geteuid().as_raw() || owner.mode() & 0o7077 != 0 {
        return Err(io::Error::other("snapshot directory invalid"));
    }
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("snapshot name missing"))?;
    let file = std::fs::File::from(rustix::fs::openat(
        &dir,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    let kept = file.metadata()?;
    if !kept.is_file()
        || kept.nlink() != 1
        || kept.uid() != owner.uid()
        || kept.mode() & 0o7077 != 0
        || kept.len() > MAX_BYTES as u64
    {
        return Err(io::Error::other("snapshot object invalid"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    if super::super::reconcile::digest(&bytes) != expected {
        return Err(io::Error::other("snapshot changed"));
    }
    let named = rustix::fs::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
    if named.st_dev as u64 != kept.dev() || named.st_ino != kept.ino() || named.st_nlink != 1 {
        return Err(io::Error::other("snapshot substituted"));
    }
    rustix::fs::unlinkat(&dir, name, AtFlags::empty())?;
    dir.sync_all()
}
