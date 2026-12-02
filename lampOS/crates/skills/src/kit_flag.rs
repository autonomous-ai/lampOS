//! The developer kit's own switch, as the skills' manage helper reads it:
//! a flag file only root writes, `/etc/lampOS/kit/on`, set and cleared by
//! `lamp-setup kit on|off` (#9438). It is the kit's alone. The app's
//! "Connect SDK" (lamp-control's `developer.conf`, the older SDK's door) is
//! never read here, and turning it on or off changes nothing for the kit.
//!
//! A local stand-in for `lamp_update::developer::on()`, #9438's reader,
//! with its name and behaviour: on only for a plain file (never a link),
//! owned by root, writable by its owner alone, holding `on` (a line end
//! after it, or nothing at all, is taken too); off for anything else, a
//! missing flag first.
// TODO(#9438): call `lamp_update::developer::on()` once #9438 lands, and
// drop this module, so the bridge's unit and this helper read one switch.
use std::{
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

/// Where the flag is on a lamp.
pub const FLAG: &str = "/etc/lampOS/kit/on";

/// Whether the kit is on: [`FLAG`], owned by root.
pub fn on() -> bool {
    on_at(Path::new(FLAG), 0)
}

/// [`on`] for the flag at `flag`, owned by `owner`: the manage helper's own
/// user on a lamp is root, so only root's flag counts; a test or a desktop
/// lamp names a flag of its own user's.
pub fn on_at(flag: &Path, owner: u32) -> bool {
    let Ok(meta) = fs::symlink_metadata(flag) else {
        return false;
    };
    // A plain file, its owner's alone to write: never a link, never one
    // its group or anyone else could have written.
    if !meta.is_file() || meta.uid() != owner || meta.mode() & 0o022 != 0 || meta.len() > 64 {
        return false;
    }
    let mut text = String::new();
    let read = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(flag)
        .and_then(|file| file.take(65).read_to_string(&mut text));
    read.is_ok() && matches!(text.as_str(), "" | "on" | "on\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A root folder of the test's own, laid out as a lamp's: the kit's
    /// flag and the app's Connect SDK (lamp-control's `developer.conf`) at
    /// their product paths under it.
    struct Root {
        dir: tempfile::TempDir,
    }
    impl Root {
        fn new() -> Self {
            Self {
                dir: tempfile::tempdir().unwrap(),
            }
        }
        fn at(&self, product: &str) -> std::path::PathBuf {
            self.dir.path().join(product.trim_start_matches('/'))
        }
        fn flag(&self) -> std::path::PathBuf {
            self.at(FLAG)
        }
        fn write(&self, product: &str, text: &str, mode: u32) {
            let path = self.at(product);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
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
        root.write(FLAG, "on\n", 0o644);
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
    fn only_a_plain_flag_of_its_owners_holding_on_turns_the_kit_on() {
        let root = Root::new();
        assert!(!root.kit_on(), "missing");
        for (text, on) in [
            ("on\n", true),
            ("on", true),
            ("", true),
            ("off\n", false),
            ("on\non\n", false),
            ("yes", false),
        ] {
            root.write(FLAG, text, 0o644);
            assert_eq!(root.kit_on(), on, "{text:?}");
        }
        root.write(FLAG, "on\n", 0o664);
        assert!(!root.kit_on(), "its group may write it");
        root.write(FLAG, "on\n", 0o646);
        assert!(!root.kit_on(), "anyone may write it");
        root.write(FLAG, "on\n", 0o600);
        assert!(root.kit_on());
        assert!(!on_at(&root.flag(), root.me() + 1), "another's flag");
        // A link to a good flag is no flag.
        let elsewhere = root.at("/elsewhere/on");
        root.write("/elsewhere/on", "on\n", 0o644);
        fs::remove_file(root.flag()).unwrap();
        std::os::unix::fs::symlink(&elsewhere, root.flag()).unwrap();
        assert!(!root.kit_on(), "a link");
        // A folder is no flag.
        fs::remove_file(root.flag()).unwrap();
        fs::create_dir(root.flag()).unwrap();
        assert!(!root.kit_on(), "a folder");
    }
}
