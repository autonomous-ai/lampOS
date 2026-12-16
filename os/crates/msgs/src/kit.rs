//! The app's Connect SDK choice, shared by every kit runtime reader.
//! The organiser CLI writes this same setting; there is no second opt-in.
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::Path,
};

pub const FLAG: &str = "/etc/systemd/system/lamp-control.service.d/developer.conf";
pub const ON: &str = "[Service]\nEnvironment=LAMP_CONTROL=on\n";

/// The live gate. Missing, unreadable or untrusted flags are always Off.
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
        Err(rustix::io::Errno::NOENT) => return Ok(false),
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
    file.take(ON.len() as u64 + 1).read_to_end(&mut bytes)?;
    if bytes != ON.as_bytes() {
        return Err(io::Error::other("kit flag has unknown content"));
    }
    Ok(true)
}

/// The lampos service account must be able to traverse the developer drop-in directory and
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
    fn only_a_valid_owned_readable_flag_enables_the_kit() {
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
