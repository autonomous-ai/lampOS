//! Read-only inventory for the first switch, under the migration lock.
//! Each old root stays in place as the independent backup for at least one
//! release. A partial destination belongs to recovery, never to this planner.
//! This covers private stores only. Program files and /etc have separate maps.

use rustix::fs::{self, AtFlags, Dir, Mode, OFlags};
use std::{
    ffi::OsStr,
    fs::File,
    io,
    os::unix::ffi::OsStrExt,
    path::{Component, Path},
};

#[derive(Debug, PartialEq, Eq)]
pub struct Store {
    /// Absolute on the device, even when inspecting a staged root.
    pub old: String,
    pub new: String,
}

// A suffix only enters a path after an exact match here. Include mixed agent
// homes whole: omitting a hidden file can lose a login. Non-plain installs
// must wait for explicit runtime/link handling rather than be partly copied.
const STATE: &[&str] = &[
    "agents",
    "apps-staging",
    "apps-state",
    "body",
    "bridge",
    "claude",
    "cloud",
    "codex",
    "control",
    "eyes",
    "hermes",
    "hermes-gateway",
    "memory",
    "openclaw",
    "output-caps",
    "peek",
    "policy",
    "schedule",
    "seen",
    "services",
    "setup",
    "skills-state",
    "tasks",
];

const DATA: &[&str] = &["consent", "light", "skills", "skills-dev", "voice"];

pub(super) fn valid_pair(old: &str, new: &str) -> bool {
    old.strip_prefix("/var/lib/lampos-")
        .is_some_and(|s| STATE.contains(&s) && new == format!("/var/lib/pai-{s}"))
        || old
            .strip_prefix("/var/lib/lampOS/")
            .is_some_and(|s| DATA.contains(&s) && new == format!("/var/lib/pai/{s}"))
}

/// All present private directory trees. Missing is distinct from empty.
/// No absolute name from an input file or directory is accepted as a path.
pub fn stores(root: &Path) -> Result<Vec<Store>, String> {
    let mut plan = inventory(root)
        .map_err(|_| "private store inventory is unsafe or incomplete".to_owned())?;
    plan.sort_unstable_by(|a, b| a.old.cmp(&b.old));
    for store in &plan {
        // Reject nested links, special files and mount crossings before the
        // first copy. The copier repeats the checks on its own descriptors.
        super::copy::footprint(&root.join(&store.old[1..]))?;
    }
    Ok(plan)
}

fn invalid() -> io::Error {
    io::Error::other("unclassified private store")
}

fn directory(parent: &File, name: &OsStr) -> io::Result<File> {
    Ok(File::from(fs::openat(
        parent,
        name,
        OFlags::CLOEXEC | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY,
        Mode::empty(),
    )?))
}

fn absent(parent: &File, name: &str) -> io::Result<()> {
    match fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW) {
        Err(rustix::io::Errno::NOENT) => Ok(()),
        _ => Err(invalid()),
    }
}

fn entries(parent: &File, mut check: impl FnMut(&OsStr) -> io::Result<()>) -> io::Result<()> {
    for entry in Dir::read_from(parent)? {
        let entry = entry?;
        let name = entry.file_name().to_bytes();
        if name != b"." && name != b".." {
            check(OsStr::from_bytes(name))?;
        }
    }
    Ok(())
}

fn inventory(root: &Path) -> io::Result<Vec<Store>> {
    let mut components = root.components();
    if components.next() != Some(Component::RootDir) {
        return Err(invalid());
    }
    let mut base = File::open("/")?;
    for part in components {
        let Component::Normal(part) = part else {
            return Err(invalid());
        };
        base = directory(&base, part)?;
    }
    let var = directory(&base, OsStr::new("var"))?;
    let lib = directory(&var, OsStr::new("lib"))?;
    let mut stores = Vec::new();
    entries(&lib, |name| {
        match name.as_bytes() {
            // Updater state, lock and recovery journal stay at their absolute
            // location. NPU and Phonon only hold replaceable model assets.
            b"lampos-update" | b"lampos-npu" | b"lampos-phonon" => {
                directory(&lib, name)?;
            }
            b"lampOS" => {
                let data = directory(&lib, name)?;
                entries(&data, |child| {
                    let suffix = child
                        .to_str()
                        .filter(|s| DATA.contains(s))
                        .ok_or_else(invalid)?;
                    directory(&data, child)?;
                    stores.push(Store {
                        old: format!("/var/lib/lampOS/{suffix}"),
                        new: format!("/var/lib/pai/{suffix}"),
                    });
                    Ok(())
                })?;
            }
            b"pai" => {
                // An already provisioned parent is fine. A single existing
                // destination, even a dangling link, requires recovery.
                let data = directory(&lib, name)?;
                for suffix in DATA {
                    absent(&data, suffix)?;
                }
            }
            b"private" => {
                // DynamicUser data is behind a public link. Do not lose
                // orphaned private data by looking only at the public side.
                entries(&directory(&lib, name)?, |child| {
                    if child.as_bytes().starts_with(b"lampapp-") {
                        return Err(invalid());
                    }
                    Ok(())
                })?;
            }
            bytes if bytes.starts_with(b"lampapp-") => return Err(invalid()),
            bytes if bytes.starts_with(b"lampos-") => {
                let suffix = name
                    .to_str()
                    .and_then(|s| s.strip_prefix("lampos-"))
                    .filter(|s| STATE.contains(s))
                    .ok_or_else(invalid)?;
                directory(&lib, name)?;
                stores.push(Store {
                    old: format!("/var/lib/lampos-{suffix}"),
                    new: format!("/var/lib/pai-{suffix}"),
                });
            }
            _ => {}
        }
        Ok(())
    })?;
    for suffix in STATE {
        absent(&lib, &format!("pai-{suffix}"))?;
    }
    Ok(stores)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::{create_dir_all, write},
        os::unix::fs::symlink,
    };

    fn fixture() -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        create_dir_all(root.join("var/lib")).unwrap();
        (tmp, root)
    }

    #[test]
    fn present_stores_only_with_one_root_per_tree_and_the_old_backup_untouched() {
        let (_tmp, root) = fixture();
        let lib = root.join("var/lib");
        for dir in [
            "lampos-memory",
            "lampos-update",
            "lampOS/voice/mute",
            "lampOS/skills",
            "lampos-skills-state",
            "lampos-npu",
            "lampos-phonon",
            "systemd",
        ] {
            create_dir_all(lib.join(dir)).unwrap();
        }
        write(lib.join("lampos-update/state.json"), b"old").unwrap();
        write(lib.join("lampOS/voice/mute/record.json"), b"old").unwrap();
        let plan = stores(&root).unwrap();
        assert_eq!(
            plan.iter()
                .map(|s| (s.old.as_str(), s.new.as_str()))
                .collect::<Vec<_>>(),
            [
                ("/var/lib/lampOS/skills", "/var/lib/pai/skills"),
                ("/var/lib/lampOS/voice", "/var/lib/pai/voice"),
                ("/var/lib/lampos-memory", "/var/lib/pai-memory"),
                ("/var/lib/lampos-skills-state", "/var/lib/pai-skills-state"),
            ]
        );
        assert!(lib.join("lampOS/voice/mute/record.json").exists());
        assert!(!lib.join("pai").exists());
    }

    #[test]
    fn unknown_store_or_unfinished_agent_transition_blocks_the_whole_plan() {
        for path in [
            "lampos-unclassified",
            "lampOS/.private",
            "lampos-hermes.new",
            "lampos-openclaw.old",
            "private/lampapp-test",
        ] {
            let (_tmp, root) = fixture();
            create_dir_all(root.join("var/lib/lampos-memory")).unwrap();
            create_dir_all(root.join("var/lib").join(path)).unwrap();
            assert!(!stores(&root).unwrap_err().contains(path));
        }
    }

    #[test]
    fn no_link_can_stand_in_for_a_store_or_its_parent_or_child() {
        for path in [
            "lampos-memory",
            "lampOS",
            "lampOS/voice",
            "lampOS/voice/nested",
            "pai",
            "pai-memory",
        ] {
            let (_tmp, root) = fixture();
            let link = root.join("var/lib").join(path);
            create_dir_all(link.parent().unwrap()).unwrap();
            symlink(&root, link).unwrap();
            assert!(stores(&root).is_err());
        }
    }

    #[test]
    fn an_existing_destination_is_never_assumed_to_be_ours() {
        for path in ["pai/voice", "pai-memory"] {
            let (_tmp, root) = fixture();
            create_dir_all(root.join("var/lib/lampOS/voice")).unwrap();
            create_dir_all(root.join("var/lib/lampos-memory")).unwrap();
            create_dir_all(root.join("var/lib").join(path)).unwrap();
            assert!(stores(&root).is_err());
        }
    }
}
