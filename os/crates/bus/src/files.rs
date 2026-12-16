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
//!
//! Its handle-level helpers are public, for any lamp program that works in
//! a folder through its handle ([`dir`], [`dir_at`],
//! [`names_at`], [`kind_at`], [`rename_at`], [`unlink_at`],
//! [`remove_tree_at`], [`create_new_at`], [`read_regular_at`]).
pub use rustix::fs::FileType;
use rustix::fs::{AtFlags, CWD, Mode, OFlags};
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

/// Removes `path` below the bus `root`, through its folder's handle. One
/// already gone is no error.
pub(crate) fn remove(root: &Path, path: &Path) -> io::Result<()> {
    let (below, name) = place(root, path)?;
    let dir = folder(root, below)?;
    match rustix::fs::unlinkat(&dir, name, AtFlags::empty()) {
        Err(rustix::io::Errno::NOENT) => Ok(()),
        done => done.map_err(errno),
    }
}

/// Makes the folder `path` below the bus `root`, and each folder above it
/// that isn't there, one name at a time through its parent's handle, none
/// followed if it is a link: mode `mode`, and its parent's shared-group bit
/// when the parent has one. The root is made by its path if it isn't there:
/// the bus's, as the caller named it.
pub(crate) fn make_folders(root: &Path, path: &Path, mode: u32) -> io::Result<()> {
    const SET_GROUP_ID: u32 = 0o2000;
    let below = path.strip_prefix(root).map_err(|_| {
        invalid(format!(
            "{} is not below {}",
            path.display(),
            root.display()
        ))
    })?;
    if !root.is_dir() {
        make_root(root, mode)?;
    }
    let mut dir = folder(root, Path::new(""))?;
    for part in below.components() {
        let name = match part {
            Component::Normal(name) => name,
            Component::CurDir => continue,
            _ => return Err(invalid(format!("{} is not below the bus", below.display()))),
        };
        let open = |dir: &OwnedFd| {
            rustix::fs::openat(
                dir,
                name,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
        };
        dir = match open(&dir) {
            Ok(next) => next,
            Err(rustix::io::Errno::NOENT) => {
                let made = rustix::fs::mkdirat(&dir, name, Mode::from_bits_truncate(mode as _));
                match made {
                    // Another process made it first: it is opened as found.
                    Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                    Err(error) => return Err(errno(error)),
                }
                let next = open(&dir).map_err(errno)?;
                if made.is_ok() {
                    // The umask may have taken bits away.
                    let parent = rustix::fs::fstat(&dir).map_err(errno)?.st_mode as u32;
                    let wanted = mode | (parent & SET_GROUP_ID);
                    rustix::fs::fchmod(&next, Mode::from_bits_truncate(wanted as _))
                        .map_err(errno)?;
                }
                next
            }
            Err(error) => return Err(errno(error)),
        };
    }
    Ok(())
}

/// The bus root, and whatever is missing above it, by its path (the bus's,
/// as the caller named it), each with `mode` and its parent's shared-group
/// bit when the parent has one.
fn make_root(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    const SET_GROUP_ID: u32 = 0o2000;
    let create = || match std::fs::DirBuilder::new().mode(mode).create(path) {
        // The umask may have taken bits away.
        Ok(()) => {
            let shared = path
                .parent()
                .and_then(|parent| std::fs::metadata(parent).ok())
                .map_or(0, |parent| parent.permissions().mode() & SET_GROUP_ID);
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode | shared))
        }
        // Another process made it first.
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && path.is_dir() => Ok(()),
        Err(error) => Err(error),
    };
    match create() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => match path.parent() {
            Some(parent) => {
                make_root(parent, mode)?;
                create()
            }
            None => Err(error),
        },
        done => done,
    }
}

/// A folder below the bus root, held open by its handle: names in it are
/// reached through the handle ([`Held::join`] on Linux, as
/// `/proc/self/fd/<handle>/<name>`), listed and removed by it, so a folder
/// put in its place later is never gone through.
pub(crate) struct Held {
    fd: OwnedFd,
    id: (u64, u64),
    base: std::path::PathBuf,
}

impl Held {
    /// The folder `path` below the bus `root`, opened through each
    /// folder's handle ([`folder`]).
    pub(crate) fn open(root: &Path, path: &Path) -> io::Result<Self> {
        let below = path.strip_prefix(root).map_err(|_| {
            invalid(format!(
                "{} is not below {}",
                path.display(),
                root.display()
            ))
        })?;
        let fd = folder(root, below)?;
        let stat = rustix::fs::fstat(&fd).map_err(errno)?;
        let base = if cfg!(target_os = "linux") {
            use std::os::fd::AsRawFd;
            std::path::PathBuf::from(format!("/proc/self/fd/{}", fd.as_raw_fd()))
        } else {
            // No /proc: by its path, as before (development machines only).
            path.to_path_buf()
        };
        Ok(Self {
            fd,
            id: (stat.st_dev as u64, stat.st_ino as u64),
            base,
        })
    }

    pub(crate) fn private_requests(&self) -> io::Result<bool> {
        Ok(self.kind(".private")?.is_some())
    }

    /// Only the owner can register a listener. Group members can open the
    /// folder through its handle and send to the well-known socket.
    pub(crate) fn restrict_requests(&self) -> io::Result<()> {
        let stat = rustix::fs::fstat(&self.fd)?;
        if stat.st_uid != rustix::process::geteuid().as_raw() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mode = Mode::from_bits_truncate(stat.st_mode) & Mode::SGID;
        rustix::fs::fchmod(&self.fd, mode | Mode::from_bits_truncate(0o750))?;
        if !self.private_requests()? {
            create_new_at(&self.fd, ".private".as_ref(), 0o600)?;
        }
        Ok(())
    }

    /// Check the mode on the connected inode. Group write alone denotes a
    /// private service, even during the interval before its folder is marked.
    #[allow(clippy::unnecessary_cast)]
    pub(crate) fn check_service(&self, id: (u64, u64), private: bool) -> io::Result<()> {
        let socket = rustix::fs::statat(&self.fd, "service.sock", AtFlags::SYMLINK_NOFOLLOW)?;
        let folder = rustix::fs::fstat(&self.fd)?;
        if id != (socket.st_dev as u64, socket.st_ino as u64)
            || private != self.private_requests()?
            || private != (socket.st_mode & 0o040 == 0)
            || (private && (socket.st_uid != folder.st_uid || folder.st_mode & 0o027 != 0))
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }

    /// Check the owner of the socket just connected, including its identity
    /// in case the caller has already replaced the name.
    #[allow(clippy::unnecessary_cast)]
    pub(crate) fn owned_by(&self, name: &str, id: (u64, u64), uid: u32) -> io::Result<bool> {
        let stat = rustix::fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW)?;
        Ok((stat.st_dev as u64, stat.st_ino as u64) == id && stat.st_uid == uid)
    }

    /// The folder `name` in this one, opened through this one's handle and
    /// never followed if it is a link: the same folder [`Self::open`] finds
    /// by its path, with one name opened in place of the whole chain.
    pub(crate) fn below(&self, name: &str) -> io::Result<Self> {
        let fd = dir_at(&self.fd, name.as_ref())?;
        let stat = rustix::fs::fstat(&fd).map_err(errno)?;
        let base = if cfg!(target_os = "linux") {
            use std::os::fd::AsRawFd;
            std::path::PathBuf::from(format!("/proc/self/fd/{}", fd.as_raw_fd()))
        } else {
            // No /proc: by its path, as before (development machines only).
            self.base.join(name)
        };
        Ok(Self {
            fd,
            id: (stat.st_dev as u64, stat.st_ino as u64),
            base,
        })
    }

    /// Puts `bytes` in `name` in this folder: written to `writing`, made new
    /// there ([`create_new`]: never a file that was there, never through a
    /// link), mode `mode`, and renamed over `name`, both through this
    /// folder's handle. A reader of `name` sees the bytes before or these,
    /// never part of either. `NotFound` when this folder has been removed
    /// since it was opened: no file can be made in a removed folder.
    pub(crate) fn replace(
        &self,
        writing: &str,
        name: &str,
        bytes: &[u8],
        mode: u32,
    ) -> io::Result<()> {
        create_new(&self.fd, writing.as_ref(), mode)?.write_all(bytes)?;
        rustix::fs::renameat(&self.fd, writing, &self.fd, name).map_err(errno)
    }

    /// Whether `other` is the same folder as this one.
    pub(crate) fn same(&self, other: &Self) -> bool {
        self.id == other.id
    }

    /// The path of `name` in this folder, through its handle.
    pub(crate) fn join(&self, name: &str) -> std::path::PathBuf {
        self.base.join(name)
    }

    /// The names in this folder with their kinds, never following a link.
    pub(crate) fn names(&self) -> io::Result<Vec<(String, FileType)>> {
        let mut dir = rustix::fs::Dir::read_from(&self.fd).map_err(errno)?;
        let mut found = Vec::new();
        while let Some(entry) = dir.read() {
            let entry = entry.map_err(errno)?;
            let Ok(name) = entry.file_name().to_str() else {
                continue;
            };
            if name == "." || name == ".." {
                continue;
            }
            let kind = match entry.file_type() {
                FileType::Unknown => rustix::fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW)
                    .map(|stat| FileType::from_raw_mode(stat.st_mode))
                    .unwrap_or(FileType::Unknown),
                kind => kind,
            };
            found.push((name.to_owned(), kind));
        }
        Ok(found)
    }

    /// When `name` in this folder was last changed, never through a link.
    pub(crate) fn modified(&self, name: &str) -> io::Result<SystemTime> {
        let stat = rustix::fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW).map_err(errno)?;
        Ok(SystemTime::UNIX_EPOCH
            + std::time::Duration::new(stat.st_mtime as u64, stat.st_mtime_nsec as u32))
    }

    /// Removes `name` from this folder, through its handle. One already
    /// gone is no error.
    pub(crate) fn remove(&self, name: &str) -> io::Result<()> {
        match rustix::fs::unlinkat(&self.fd, name, AtFlags::empty()) {
            Err(rustix::io::Errno::NOENT) => Ok(()),
            done => done.map_err(errno),
        }
    }

    /// What `name` in this folder is, never following a link; `None` when it
    /// isn't there.
    pub(crate) fn kind(&self, name: &str) -> io::Result<Option<FileType>> {
        match rustix::fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) => Ok(Some(FileType::from_raw_mode(stat.st_mode))),
            Err(rustix::io::Errno::NOENT) => Ok(None),
            Err(error) => Err(errno(error)),
        }
    }

    /// The identity (device, inode) of `name` in this folder while it is a
    /// socket, never following a link; `None` for anything else or nothing.
    // The casts are needed where `st_dev` and `st_ino` are narrower (macOS's `st_dev` is i32).
    #[allow(clippy::unnecessary_cast)]
    pub(crate) fn socket_id(&self, name: &str) -> io::Result<Option<(u64, u64)>> {
        match rustix::fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) if FileType::from_raw_mode(stat.st_mode) == FileType::Socket => {
                Ok(Some((stat.st_dev as u64, stat.st_ino as u64)))
            }
            Ok(_) | Err(rustix::io::Errno::NOENT) => Ok(None),
            Err(error) => Err(errno(error)),
        }
    }

    /// The socket `name` in this folder, opened as itself and never through a
    /// link (`O_PATH | O_NOFOLLOW`), with its identity from that open: what is
    /// done through [`Self::at_socket`] reaches that inode and no other,
    /// whatever the name holds a moment later. A name that is no socket (a
    /// link included) is `NotFound`.
    #[cfg(target_os = "linux")]
    #[allow(clippy::unnecessary_cast)]
    fn socket_itself(&self, name: &str) -> io::Result<(OwnedFd, (u64, u64))> {
        let fd = rustix::fs::openat(
            &self.fd,
            name,
            OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(errno)?;
        let stat = rustix::fs::fstat(&fd).map_err(errno)?;
        if FileType::from_raw_mode(stat.st_mode) != FileType::Socket {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{name} is not a socket"),
            ));
        }
        Ok((fd, (stat.st_dev as u64, stat.st_ino as u64)))
    }

    /// The path that reaches the inode `fd` was opened on, and only it.
    #[cfg(target_os = "linux")]
    fn at_socket(fd: &OwnedFd) -> std::path::PathBuf {
        use std::os::fd::AsRawFd;
        std::path::PathBuf::from(format!("/proc/self/fd/{}", fd.as_raw_fd()))
    }

    /// Connects `socket` to the socket `name` in this folder, through the
    /// handle: only a socket, never a link. On Linux the connect goes to the
    /// inode that was checked ([`Self::socket_itself`]); elsewhere (no
    /// `O_PATH`: development machines only) it is checked before and after.
    /// Its identity is returned; a name that is no socket is `NotFound`.
    pub(crate) fn connect(
        &self,
        socket: &std::os::unix::net::UnixDatagram,
        name: &str,
    ) -> io::Result<(u64, u64)> {
        #[cfg(target_os = "linux")]
        {
            let (fd, id) = self.socket_itself(name)?;
            socket.connect(Self::at_socket(&fd))?;
            Ok(id)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let Some(id) = self.socket_id(name)? else {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("{name} is not a socket"),
                ));
            };
            socket.connect(self.join(name))?;
            if self.socket_id(name)? != Some(id) {
                return Err(invalid(format!("{name} changed while it was connected")));
            }
            Ok(id)
        }
    }

    /// Removes `name` only while it is still the socket `id` (a name a new
    /// socket has taken since is left to it), through the handle.
    pub(crate) fn remove_socket(&self, name: &str, id: (u64, u64)) -> io::Result<()> {
        if self.socket_id(name)? == Some(id) {
            self.remove(name)
        } else {
            Ok(())
        }
    }

    /// A datagram socket bound at `name` in this folder, through the handle.
    /// A name that is there already, a link included, is `AddrInUse`.
    pub(crate) fn bind(&self, name: &str) -> io::Result<std::os::unix::net::UnixDatagram> {
        std::os::unix::net::UnixDatagram::bind(self.join(name))
    }

    /// The same, passing each sender's credentials from before the bind
    /// ([`crate::caller::bind_passing_credentials`]): a writer-checked
    /// subscriber's socket.
    pub(crate) fn bind_passing_credentials(
        &self,
        name: &str,
    ) -> io::Result<std::os::unix::net::UnixDatagram> {
        crate::caller::bind_passing_credentials(&self.join(name))
    }

    /// `to` made another name of the socket `from`, both in this folder, by
    /// the handle; `from` must still be a socket.
    pub(crate) fn link_socket(&self, from: &str, to: &str) -> io::Result<()> {
        if self.socket_id(from)?.is_none() {
            return Err(invalid(format!("{from} is not a socket")));
        }
        rustix::fs::linkat(&self.fd, from, &self.fd, to, AtFlags::empty()).map_err(errno)
    }

    /// The socket `name`'s mode set, by the handle; `name` must be a socket.
    /// On Linux the mode is set on the inode that was checked
    /// ([`Self::socket_itself`]), never through a link put in its name since.
    pub(crate) fn chmod_socket(&self, name: &str, mode: u32) -> io::Result<()> {
        let mode = Mode::from_bits_truncate(mode as _);
        #[cfg(target_os = "linux")]
        {
            let (fd, _) = self.socket_itself(name)?;
            rustix::fs::chmod(Self::at_socket(&fd), mode).map_err(errno)
        }
        #[cfg(not(target_os = "linux"))]
        {
            if self.socket_id(name)?.is_none() {
                return Err(invalid(format!("{name} is not a socket")));
            }
            rustix::fs::chmodat(&self.fd, name, mode, AtFlags::empty()).map_err(errno)
        }
    }
}

/// A folder opened by its path, as the caller names it (its own, or one
/// only root may change): the handle the names below it are reached from.
pub fn dir(path: &Path) -> io::Result<OwnedFd> {
    folder(path, Path::new(""))
}

/// The folder `name` in `dir`, never followed if it is a link.
pub fn dir_at(dir: &OwnedFd, name: &std::ffi::OsStr) -> io::Result<OwnedFd> {
    rustix::fs::openat(
        dir,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(errno)
}

/// The names in `dir`, without `.` and `..`.
pub fn names_at(dir: &OwnedFd) -> io::Result<Vec<std::ffi::OsString>> {
    let mut read = rustix::fs::Dir::read_from(dir).map_err(errno)?;
    let mut found = Vec::new();
    while let Some(entry) = read.read() {
        let entry = entry.map_err(errno)?;
        let name = entry.file_name().to_bytes();
        if name != b"." && name != b".." {
            use std::os::unix::ffi::OsStrExt;
            found.push(std::ffi::OsStr::from_bytes(name).to_os_string());
        }
    }
    Ok(found)
}

/// What `name` in `dir` is, never through a link (a link is a link), or
/// `None` when it isn't there.
pub fn kind_at(dir: &OwnedFd, name: &std::ffi::OsStr) -> io::Result<Option<FileType>> {
    match rustix::fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => Ok(Some(FileType::from_raw_mode(stat.st_mode))),
        Err(rustix::io::Errno::NOENT) => Ok(None),
        Err(error) => Err(errno(error)),
    }
}

/// Renames `from` in `from_dir` to `to` in `to_dir`, through the handles.
pub fn rename_at(
    from_dir: &OwnedFd,
    from: &std::ffi::OsStr,
    to_dir: &OwnedFd,
    to: &std::ffi::OsStr,
) -> io::Result<()> {
    rustix::fs::renameat(from_dir, from, to_dir, to).map_err(errno)
}

/// Removes the file (or link, as a link) `name` from `dir`.
pub fn unlink_at(dir: &OwnedFd, name: &std::ffi::OsStr) -> io::Result<()> {
    rustix::fs::unlinkat(dir, name, AtFlags::empty()).map_err(errno)
}

/// Removes `name` from `dir` whatever it is: a folder with all it holds,
/// each folder below opened through its parent's handle and never
/// followed, so nothing outside it is touched; a link as a link.
pub fn remove_tree_at(dir: &OwnedFd, name: &std::ffi::OsStr) -> io::Result<()> {
    match kind_at(dir, name)? {
        None => Ok(()),
        Some(FileType::Directory) => {
            let inner = dir_at(dir, name)?;
            for entry in names_at(&inner)? {
                remove_tree_at(&inner, &entry)?;
            }
            drop(inner);
            rustix::fs::unlinkat(dir, name, AtFlags::REMOVEDIR).map_err(errno)
        }
        Some(_) => unlink_at(dir, name),
    }
}

/// Makes `name` new in `dir`, mode `mode`: never a file that was there, and
/// never through a link; one there already is removed and the file made
/// once more.
pub fn create_new_at(dir: &OwnedFd, name: &std::ffi::OsStr, mode: u32) -> io::Result<File> {
    create_new(dir, name, mode)
}

/// The bytes of the regular file `name` in `dir`, at most `most` + 1 of
/// them, or `None` when it isn't there: never through a link, never waiting
/// on what is there, nothing but a regular file (`InvalidData` otherwise).
pub fn read_regular_at(
    dir: &OwnedFd,
    name: &std::ffi::OsStr,
    most: u64,
) -> io::Result<Option<Vec<u8>>> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = match rustix::fs::openat(dir, name, flags, Mode::empty()) {
        Ok(found) => File::from(found),
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(rustix::io::Errno::LOOP) => {
            return Err(invalid(format!(
                "{}: a link, not read",
                name.to_string_lossy()
            )));
        }
        Err(error) => return Err(errno(error)),
    };
    regular(&file, Path::new(name))?;
    let mut bytes = Vec::new();
    file.take(most + 1).read_to_end(&mut bytes)?;
    Ok(Some(bytes))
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
