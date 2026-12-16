//! The app's Connect SDK choice, shared by every kit runtime reader.
//! The organiser CLI writes this same setting; the default after setup is On.
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::Path,
};

pub const FLAG: &str = "/etc/systemd/system/pai-control.service.d/developer.conf";
pub const ON: &str = "[Service]\nEnvironment=PAI_CONTROL=on\n";
pub const OFF: &str = "[Service]\nEnvironment=PAI_CONTROL=off\n";

/// An untouched installation is On. Invalid or unreadable choices fail closed.
pub fn on() -> bool {
    read(Path::new(FLAG), 0).unwrap_or(false)
}

/// Validate a flag in an installation root. Live callers use uid 0; the owner
/// argument allows synthetic filesystem tests without privileged chown calls.
pub fn read(flag: &Path, owner: u32) -> io::Result<bool> {
    let fd = match rustix::fs::open(
        flag,
        rustix::fs::OFlags::RDONLY
            | rustix::fs::OFlags::NOFOLLOW
            | rustix::fs::OFlags::NONBLOCK
            | rustix::fs::OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT) => {
            // A fresh installation may have no drop-in directory. Do not
            // mistake a dangling directory link or interrupted change for it.
            let folder = flag
                .parent()
                .ok_or_else(|| io::Error::other("missing parent"))?;
            match fs::symlink_metadata(folder) {
                Ok(_) => check_folder(flag, owner)?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => check_parent(folder, owner)?,
                Err(e) => return Err(e),
            }
            return match fs::symlink_metadata(folder.join("developer.pending")) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
                Err(e) => Err(e),
                Ok(_) => Ok(false),
            };
        }
        Err(error) => return Err(error.into()),
    };
    let file = fs::File::from(fd);
    let meta = file.metadata()?;
    if !meta.is_file() || meta.uid() != owner || meta.mode() & 0o7777 != 0o644 {
        return Err(io::Error::other(
            "kit flag must be a root-owned regular file with mode 0644",
        ));
    }
    check_folder(flag, owner)?;
    let mut bytes = Vec::new();
    file.take(OFF.len() as u64 + 1).read_to_end(&mut bytes)?;
    if bytes == ON.as_bytes() {
        Ok(true)
    } else if bytes == OFF.as_bytes() {
        Ok(false)
    } else {
        Err(io::Error::other("kit flag has unknown content"))
    }
}

/// The pai service account must be able to traverse the developer drop-in directory and
/// its systemd configuration parent. Do not open an existing closed folder.
pub fn check_folder(flag: &Path, owner: u32) -> io::Result<()> {
    let folder = flag
        .parent()
        .ok_or_else(|| io::Error::other("kit flag has no parent"))?;
    let meta = fs::symlink_metadata(folder)?;
    if !meta.is_dir() || meta.uid() != owner || meta.mode() & 0o7777 != 0o755 {
        return Err(io::Error::other(
            "kit folder must be root-owned with mode 0755",
        ));
    }
    check_parent(folder, owner)
}

fn check_parent(folder: &Path, owner: u32) -> io::Result<()> {
    let parent = folder
        .parent()
        .ok_or_else(|| io::Error::other("kit folder has no parent"))?;
    let meta = fs::symlink_metadata(parent)?;
    if !meta.is_dir() || meta.uid() != owner || meta.mode() & 0o022 != 0 || meta.mode() & 0o001 == 0
    {
        return Err(io::Error::other(
            "kit configuration parent must be root-owned, non-writable and traversable by other users",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::{PermissionsExt, symlink},
        sync::atomic::{AtomicUsize, Ordering},
    };
    static NEXT: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn default_on_accepts_only_trusted_overrides_and_closes_on_pending_changes() {
        let root = std::env::temp_dir().join(format!(
            "kit-flag-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let parent = root.join("lampOS");
        let folder = parent.join("kit");
        fs::create_dir_all(&folder).unwrap();
        for path in [&parent, &folder] {
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let flag = folder.join("on");
        let owner = fs::metadata(&folder).unwrap().uid();
        assert!(read(&flag, owner).unwrap());
        fs::remove_dir(&folder).unwrap();
        assert!(read(&flag, owner).unwrap());
        assert!(read(&flag, owner + 1).is_err());
        symlink("missing", &folder).unwrap();
        assert!(read(&flag, owner).is_err());
        fs::remove_file(&folder).unwrap();
        fs::create_dir(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        let pending = folder.join("developer.pending");
        fs::write(&pending, "{}").unwrap();
        assert!(!read(&flag, owner).unwrap());
        fs::remove_file(pending).unwrap();
        fs::write(&flag, OFF).unwrap();
        fs::set_permissions(&flag, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!read(&flag, owner).unwrap());
        fs::write(&flag, ON).unwrap();
        fs::set_permissions(&flag, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read(&flag, owner).unwrap());
        assert!(read(&flag, owner + 1).is_err());
        for mode in [0o600, 0o664, 0o666, 0o4644] {
            fs::set_permissions(&flag, fs::Permissions::from_mode(mode)).unwrap();
            assert!(read(&flag, owner).is_err());
        }
        fs::set_permissions(&flag, fs::Permissions::from_mode(0o644)).unwrap();
        for bytes in ["", "off\n", "on", "on\nextra"] {
            fs::write(&flag, bytes).unwrap();
            assert!(read(&flag, owner).is_err());
        }
        fs::write(&flag, ON).unwrap();
        for path in [&parent, &folder] {
            for mode in [0o700, 0o777] {
                fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
                assert!(read(&flag, owner).is_err());
            }
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let target = folder.join("target");
        fs::rename(&flag, &target).unwrap();
        symlink(&target, &flag).unwrap();
        assert!(read(&flag, owner).is_err());
        fs::remove_file(&flag).unwrap();
        fs::create_dir(&flag).unwrap();
        assert!(read(&flag, owner).is_err());
        fs::remove_dir(&flag).unwrap();
        symlink("missing", &flag).unwrap();
        assert!(!read(&flag, owner).unwrap_or(false));
        fs::remove_dir_all(root).unwrap();
    }
}
