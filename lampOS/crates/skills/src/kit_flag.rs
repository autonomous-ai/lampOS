//! The developer kit's own switch, as the skills' manage helper reads it:
//! a flag file only root writes, `/etc/lampOS/kit/on`, set and cleared by
//! `lamp-setup kit on|off` (#9438). It is the kit's alone. The app's
//! "Connect SDK" (lamp-control's `developer.conf`, the older SDK's door) is
//! never read here, and turning it on or off changes nothing for the kit.
//!
//! A local stand-in for `lamp_update::developer::on()`, #9438's reader,
//! with its name and behaviour as #9438 has them (3 Dec): on only for a
//! plain file, never a link, owned by root with mode 0644 and holding
//! exactly `on` and a line end ([`ON`]), in a folder root owns with mode
//! 0755 (`/etc/lampOS/kit`) inside one root owns, no one else may write and
//! anyone may pass through (`/etc/lampOS`). Off for anything else, a
//! missing flag first.
// TODO(#9438): call `lamp_update::developer::on()` once #9438 lands, and
// drop this module, so the bridge's unit and this helper read one switch.
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

/// Where the flag is on a lamp.
pub const FLAG: &str = "/etc/lampOS/kit/on";

/// What the flag holds while the kit is on, as `lamp-setup kit on` writes it.
pub const ON: &str = "on\n";

/// Whether the kit is on: [`FLAG`], root's.
pub fn on() -> bool {
    on_at(Path::new(FLAG), 0)
}

/// [`on`] for the flag at `flag`, owned by `owner`: the manage helper's own
/// user on a lamp is root, so only root's flag counts; a test or a desktop
/// lamp names a flag of its own user's.
pub fn on_at(flag: &Path, owner: u32) -> bool {
    read(flag, owner).unwrap_or(false)
}

/// `Ok(false)` with no flag, `Ok(true)` for the kit's own, and an error for
/// a flag that is there but is not one its owner made as the kit's switch.
fn read(flag: &Path, owner: u32) -> io::Result<bool> {
    // Never a link followed, never a pipe waited on.
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(flag)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    // The file opened, not its path again: what is read is what was checked.
    let meta = file.metadata()?;
    if !meta.is_file() || meta.uid() != owner || meta.mode() & 0o7777 != 0o644 {
        return Err(io::Error::other(
            "the kit's flag is not a plain file of its owner's with mode 0644",
        ));
    }
    folders(flag, owner)?;
    let mut held = Vec::new();
    file.take(ON.len() as u64 + 1).read_to_end(&mut held)?;
    if held != ON.as_bytes() {
        return Err(io::Error::other("the kit's flag holds something else"));
    }
    Ok(true)
}

/// The flag's folder, its owner's with mode 0755, inside a folder of its
/// owner's that no one else may write and anyone may pass through.
fn folders(flag: &Path, owner: u32) -> io::Result<()> {
    let folder = flag
        .parent()
        .ok_or_else(|| io::Error::other("the kit's flag has no folder"))?;
    let meta = fs::symlink_metadata(folder)?;
    if !meta.is_dir() || meta.uid() != owner || meta.mode() & 0o7777 != 0o755 {
        return Err(io::Error::other(
            "the kit's folder is not its owner's with mode 0755",
        ));
    }
    let above = folder
        .parent()
        .ok_or_else(|| io::Error::other("the kit's folder is in no folder"))?;
    let meta = fs::symlink_metadata(above)?;
    if !meta.is_dir() || meta.uid() != owner || meta.mode() & 0o022 != 0 || meta.mode() & 0o001 == 0
    {
        return Err(io::Error::other(
            "the kit's folder is in one another may write, or one not open to pass through",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
    };

    /// A root folder of the test's own, laid out as a lamp's: the kit's
    /// flag, its two folders made as a lamp has them (0755), and the app's
    /// Connect SDK (lamp-control's `developer.conf`), at their product paths
    /// under it.
    struct Root {
        dir: tempfile::TempDir,
    }
    impl Root {
        fn new() -> Self {
            let root = Self {
                dir: tempfile::tempdir().unwrap(),
            };
            fs::create_dir_all(root.kit()).unwrap();
            root.mode(&root.at("/etc/lampOS"), 0o755);
            root.mode(&root.kit(), 0o755);
            root
        }
        fn at(&self, product: &str) -> PathBuf {
            self.dir.path().join(product.trim_start_matches('/'))
        }
        fn flag(&self) -> PathBuf {
            self.at(FLAG)
        }
        fn kit(&self) -> PathBuf {
            self.at("/etc/lampOS/kit")
        }
        fn mode(&self, path: &Path, mode: u32) {
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        }
        fn write(&self, product: &str, text: &str, mode: u32) {
            let path = self.at(product);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            self.mode(&path, mode);
        }
        fn me(&self) -> u32 {
            fs::metadata(self.dir.path()).unwrap().uid()
        }
        fn kit_on(&self) -> bool {
            on_at(&self.flag(), self.me())
        }
    }

    #[test]
    fn turning_connect_sdk_on_or_off_changes_nothing_for_the_kit() {
        let root = Root::new();
        let connect_sdk = lamp_update::developer::CONTROL;
        // Connect SDK on, as the app's switch writes it, and the kit off.
        root.write(connect_sdk, lamp_update::developer::ON, 0o644);
        assert!(
            lamp_update::developer::Paths::new(&root.at(connect_sdk))
                .enabled()
                .unwrap(),
            "Connect SDK is on"
        );
        assert!(!root.kit_on(), "Connect SDK on is no kit");
        // The kit on: on, with Connect SDK on, off or the older on.
        root.write(FLAG, ON, 0o644);
        assert!(root.kit_on());
        fs::remove_file(root.at(connect_sdk)).unwrap();
        assert!(root.kit_on(), "Connect SDK off changes nothing");
        root.write(connect_sdk, lamp_update::developer::LEGACY, 0o644);
        assert!(root.kit_on());
        // The kit off again: off, Connect SDK on or not.
        fs::remove_file(root.flag()).unwrap();
        assert!(!root.kit_on());
        root.write(connect_sdk, lamp_update::developer::ON, 0o644);
        assert!(!root.kit_on());
    }

    #[test]
    fn only_a_plain_0644_flag_of_its_owners_holding_on_turns_the_kit_on() {
        let root = Root::new();
        assert!(!root.kit_on(), "missing");
        for (text, on) in [
            ("on\n", true),
            ("on", false),
            ("", false),
            ("off\n", false),
            ("on\non\n", false),
            ("on\nmore", false),
            ("yes\n", false),
        ] {
            root.write(FLAG, text, 0o644);
            assert_eq!(root.kit_on(), on, "{text:?}");
        }
        root.write(FLAG, ON, 0o644);
        for (mode, on) in [
            (0o644, true),
            (0o600, false),
            (0o444, false),
            (0o664, false),
            (0o646, false),
            (0o4644, false),
        ] {
            root.mode(&root.flag(), mode);
            assert_eq!(root.kit_on(), on, "{mode:o}");
        }
        assert!(!on_at(&root.flag(), root.me() + 1), "another's flag");
    }

    #[test]
    fn the_flags_folders_must_be_as_a_lamp_makes_them() {
        let root = Root::new();
        root.write(FLAG, ON, 0o644);
        assert!(root.kit_on());
        let (kit, above) = (root.kit(), root.at("/etc/lampOS"));
        for (folder, mode, on) in [
            (&kit, 0o700, false),
            (&kit, 0o775, false),
            (&kit, 0o777, false),
            (&above, 0o700, false),
            (&above, 0o775, false),
            (&above, 0o777, false),
            (&above, 0o711, true),
        ] {
            root.mode(folder, mode);
            assert_eq!(root.kit_on(), on, "{} {mode:o}", folder.display());
            root.mode(folder, 0o755);
        }
        assert!(root.kit_on());
    }

    #[test]
    fn a_link_a_folder_or_a_pipe_is_no_flag() {
        let root = Root::new();
        // A link to a good flag, and one to nothing.
        let elsewhere = root.at("/etc/lampOS/kit/elsewhere");
        root.write("/etc/lampOS/kit/elsewhere", ON, 0o644);
        std::os::unix::fs::symlink(&elsewhere, root.flag()).unwrap();
        assert!(!root.kit_on(), "a link");
        fs::remove_file(root.flag()).unwrap();
        std::os::unix::fs::symlink(root.at("/missing"), root.flag()).unwrap();
        assert!(!root.kit_on(), "a link to nothing");
        fs::remove_file(root.flag()).unwrap();
        // A folder.
        fs::create_dir(root.flag()).unwrap();
        root.mode(&root.flag(), 0o755);
        assert!(!root.kit_on(), "a folder");
        fs::remove_dir(root.flag()).unwrap();
        // A pipe, which is never waited on.
        let made = std::process::Command::new("mkfifo")
            .arg(root.flag())
            .status()
            .unwrap();
        assert!(made.success());
        root.mode(&root.flag(), 0o644);
        assert!(!root.kit_on(), "a pipe");
    }
}
