//! The files the bus writes and reads in its folder: each written new, each
//! reached through its folder's handle.
//!
//! A writer opens its file's folder below the bus root one name at a time,
//! never following a link ([`folder`]), makes the file new there (it is not
//! there before, and a link there is not followed: one in the way is removed
//! and the file made once more, [`write_new`]), and renames it into place in
//! that same folder ([`rename`], [`link`]). A reader opens a file only as the
//! regular file it names, never through a link, and never waits on it
//! ([`read_regular`]).
use rustix::fs::{AtFlags, CWD, FileType, Mode, OFlags};
use std::{
    fs::File,
    io::{self, Read, Write},
    os::fd::OwnedFd,
    path::{Component, Path},
    time::SystemTime,
};

fn errno(error: rustix::io::Errno) -> io::Error {
    io::Error::from(error)
}

fn invalid(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

/// The folder `path` is in, below `root`, and the file's name in it.
fn place<'a>(root: &Path, path: &'a Path) -> io::Result<(&'a Path, &'a std::ffi::OsStr)> {
    let name = path
        .file_name()
        .ok_or_else(|| invalid(format!("{}: no file name", path.display())))?;
    let below = path
        .parent()
        .and_then(|parent| parent.strip_prefix(root).ok())
        .ok_or_else(|| {
            invalid(format!(
                "{} is not below {}",
                path.display(),
                root.display()
            ))
        })?;
    Ok((below, name))
}

/// The folder `below` the bus `root`, opened one name at a time from the
/// root, none of them followed if it is a link: a folder swapped for a link
/// is refused, never gone through. The root itself is the bus's, as the
/// caller named it.
pub(crate) fn folder(root: &Path, below: &Path) -> io::Result<OwnedFd> {
    let mut dir = rustix::fs::openat(
        CWD,
        root,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(errno)?;
    for part in below.components() {
        match part {
            Component::Normal(name) => {
                dir = rustix::fs::openat(
                    &dir,
                    name,
                    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                    Mode::empty(),
                )
                .map_err(errno)?;
            }
            Component::CurDir => {}
            _ => return Err(invalid(format!("{} is not below the bus", below.display()))),
        }
    }
    Ok(dir)
}

/// Makes `name` new in `dir`, mode `mode`: never a file that was there, and
/// never through a link. One there already (a file left by a stopped writer,
/// or anything else) is removed, and the file made once more.
fn create_new(dir: &OwnedFd, name: &std::ffi::OsStr, mode: u32) -> io::Result<File> {
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mode_bits = Mode::from_bits_truncate(mode as _);
    let made = match rustix::fs::openat(dir, name, flags, mode_bits) {
        Err(rustix::io::Errno::EXIST) => {
            rustix::fs::unlinkat(dir, name, AtFlags::empty()).map_err(errno)?;
            rustix::fs::openat(dir, name, flags, mode_bits)
        }
        made => made,
    }
    .map_err(errno)?;
    let file = File::from(made);
    // The mode asked for, whatever the process's umask took from it.
    rustix::fs::fchmod(&file, mode_bits).map_err(errno)?;
    Ok(file)
}

/// Writes `bytes` to `path` below the bus `root`, made new ([`create_new`]),
/// mode `mode`. `NotFound` when its folder isn't there.
pub(crate) fn write_new(root: &Path, path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let (below, name) = place(root, path)?;
    let dir = folder(root, below)?;
    create_new(&dir, name, mode)?.write_all(bytes)
}

/// Renames `from` to `to`, both in one folder below the bus `root`, through
/// that folder's handle.
pub(crate) fn rename(root: &Path, from: &Path, to: &Path) -> io::Result<()> {
    let (below, from_name) = place(root, from)?;
    let (to_below, to_name) = place(root, to)?;
    if below != to_below {
        return Err(invalid(format!(
            "{} and {} are in two folders",
            from.display(),
            to.display()
        )));
    }
    let dir = folder(root, below)?;
    rustix::fs::renameat(&dir, from_name, &dir, to_name).map_err(errno)
}

/// Links `to` to `from`, both in one folder below the bus `root`, through
/// that folder's handle: fails with `AlreadyExists` where `to` is there.
pub(crate) fn link(root: &Path, from: &Path, to: &Path) -> io::Result<()> {
    let (below, from_name) = place(root, from)?;
    let (to_below, to_name) = place(root, to)?;
    if below != to_below {
        return Err(invalid(format!(
            "{} and {} are in two folders",
            from.display(),
            to.display()
        )));
    }
    let dir = folder(root, below)?;
    rustix::fs::linkat(&dir, from_name, &dir, to_name, AtFlags::empty()).map_err(errno)
}

/// Gives `path` below the bus `root` the time it is now, made new and empty
/// (mode `mode`) if it isn't there. Only a regular file there is touched:
/// never one through a link. `NotFound` when its folder isn't there.
pub(crate) fn touch(root: &Path, path: &Path, mode: u32) -> io::Result<()> {
    let (below, name) = place(root, path)?;
    let dir = folder(root, below)?;
    let flags = OFlags::WRONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = match rustix::fs::openat(&dir, name, flags, Mode::empty()) {
        Ok(found) => {
            let file = File::from(found);
            regular(&file, path)?;
            file
        }
        Err(rustix::io::Errno::NOENT) => create_new(&dir, name, mode)?,
        Err(error) => return Err(errno(error)),
    };
    file.set_modified(SystemTime::now())
}

/// Whether `file` is a regular file, as an error naming `path` if not.
fn regular(file: &File, path: &Path) -> io::Result<()> {
    let stat = rustix::fs::fstat(file).map_err(errno)?;
    if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile {
        Ok(())
    } else {
        Err(invalid(format!("{}: not a regular file", path.display())))
    }
}

/// The bytes of the regular file at `path`, at most `most` + 1 of them, or
/// `None` when it isn't there. Never through a link, never waiting on what
/// is there (a pipe), and nothing but a regular file is read: anything else
/// is `InvalidData`.
pub(crate) fn read_regular(path: &Path, most: u64) -> io::Result<Option<Vec<u8>>> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = match rustix::fs::openat(CWD, path, flags, Mode::empty()) {
        Ok(found) => File::from(found),
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(rustix::io::Errno::LOOP) => {
            return Err(invalid(format!("{}: a link, not read", path.display())));
        }
        Err(error) => return Err(errno(error)),
    };
    regular(&file, path)?;
    let mut bytes = Vec::new();
    file.take(most + 1).read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn root(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("lbf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("topic")).unwrap();
        root
    }

    /// A file is made new each time, whatever was at its name before.
    #[test]
    fn a_file_is_made_new_each_time() {
        let root = root("link");
        let target = root.join("elsewhere");
        std::fs::write(&target, b"keep me").unwrap();
        let writing = root.join("topic/.latest.0123456789abcdef.new");
        symlink(&target, &writing).unwrap();
        write_new(&root, &writing, b"new", 0o640).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"keep me");
        assert_eq!(std::fs::read(&writing).unwrap(), b"new");
        assert!(
            !std::fs::symlink_metadata(&writing)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            std::fs::metadata(&writing).unwrap().permissions().mode() & 0o777,
            0o640
        );
        // Touching an entry that is a link is refused, and its target's time kept.
        let entry = root.join("topic/entry");
        symlink(&target, &entry).unwrap();
        assert!(touch(&root, &entry, 0o640).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"keep me");
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A folder is reached through its own handle, one name at a time.
    #[test]
    fn a_folder_is_reached_through_its_handle() {
        let root = root("folder");
        let away = root.join("away");
        std::fs::create_dir(&away).unwrap();
        std::fs::remove_dir(root.join("topic")).unwrap();
        symlink(&away, root.join("topic")).unwrap();
        let writing = root.join("topic/.latest.0123456789abcdef.new");
        assert!(write_new(&root, &writing, b"new", 0o640).is_err());
        assert_eq!(std::fs::read_dir(&away).unwrap().count(), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A reader reads a regular file only, and never waits; a file that
    /// isn't there is none.
    #[test]
    fn a_reader_reads_a_regular_file_only() {
        let root = root("read");
        let latest = root.join("topic/latest");
        assert_eq!(read_regular(&latest, 16).unwrap(), None);
        std::fs::write(&latest, b"value").unwrap();
        assert_eq!(read_regular(&latest, 16).unwrap().unwrap(), b"value");
        std::fs::remove_file(&latest).unwrap();
        let target = root.join("secret");
        std::fs::write(&target, b"secret").unwrap();
        symlink(&target, &latest).unwrap();
        assert!(read_regular(&latest, 16).is_err());
        std::fs::remove_file(&latest).unwrap();
        let made = std::process::Command::new("mkfifo")
            .arg(&latest)
            .status()
            .unwrap();
        assert!(made.success());
        let began = std::time::Instant::now();
        assert!(read_regular(&latest, 16).is_err());
        assert!(began.elapsed() < std::time::Duration::from_secs(1));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
