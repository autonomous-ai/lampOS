//! Project only the reviewed /run entries of the two boot profiles. A full
//! tmpfiles pass would change sealed stores and unrelated user settings.
use crate::regular_file;
use std::{
    fs::{self, File},
    io,
    os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt, fchown, symlink},
    path::Path,
};

const BUS: &str = "/run/lampos-bus";
const AGENT: &str = "/run/pai-agent/agent.sock";
const BAD: &str = "unverified product runtime path";

fn account(root: &Path, file: &str, user: &str) -> Result<u32, String> {
    let data = regular_file::read(&root.join(file), 4 * 1024 * 1024).map_err(|_| BAD)?;
    let mut rows = data.split(|b| *b == b'\n').filter_map(|row| {
        let mut fields = row.split(|b| *b == b':');
        (fields.next()? == user.as_bytes()).then_some(fields)
    });
    let id = rows
        .next()
        .and_then(|mut row| row.nth(1))
        .and_then(|n| std::str::from_utf8(n).ok()?.parse::<u32>().ok())
        .filter(|id| *id != 0 && *id != u32::MAX)
        .ok_or(BAD)?;
    if rows.next().is_some() {
        return Err(BAD.into());
    }
    Ok(id)
}

fn folder(path: &Path, uid: u32, gid: u32, mode: u32) -> io::Result<()> {
    // All parents are either /run or the previously checked root-owned
    // lock directory. Never follow a leaf or chmod a socket or regular file.
    if let Err(e) = fs::DirBuilder::new().mode(0o700).create(path)
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(e);
    }
    use rustix::fs::{Mode, OFlags, open};
    let dir = File::from(open(
        path,
        OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    let m = dir.metadata()?;
    if (m.uid(), m.gid()) != (uid, gid) {
        fchown(&dir, Some(uid), Some(gid))?;
    }
    if dir.metadata()?.mode() & 0o7777 != mode {
        dir.set_permissions(fs::Permissions::from_mode(mode))?;
    }
    let found = fs::symlink_metadata(path)?;
    if (
        found.dev(),
        found.ino(),
        found.uid(),
        found.gid(),
        found.mode() & 0o7777,
    ) != (m.dev(), m.ino(), uid, gid, mode)
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Check,
    Forward,
    Reverse,
}

fn alias(path: &Path, target: &str, action: Action, uid: u32) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_symlink() && fs::read_link(path).is_ok_and(|p| p == Path::new(target)) => {
            if action == Action::Reverse {
                fs::remove_file(path).map_err(|_| BAD)?;
            }
            return Ok(());
        }
        // Control may have left its old socket. Only this L+ entry may
        // replace it, after Control has stopped. Never unlink other files.
        Ok(m) if target == AGENT && m.file_type().is_socket() && m.uid() == uid => {
            if action != Action::Forward {
                return Ok(());
            }
            fs::remove_file(path).map_err(|_| BAD)?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        // The legacy product does not use the candidate bus name. An
        // occupied destination must block promotion but never prevent undo.
        Ok(_) if action == Action::Reverse && target == BUS => return Ok(()),
        _ => return Err(BAD.into()),
    }
    if action == Action::Forward {
        symlink(target, path).map_err(|_| BAD)?;
    }
    Ok(())
}

// Check both profiles while the old product is still running. A destination
// conflict must not first surface when undo needs that same legacy name.
pub(super) fn admit(root: &Path, manager: &mut dyn crate::world::Systemd) -> Result<(), String> {
    super::starts::admit(manager)?;
    check_paths(root)
}

pub(super) fn check_paths(root: &Path) -> Result<(), String> {
    // Absent boot rules project nothing for the old profile.
    let legacy = match regular_file::read(
        &root.join("etc/tmpfiles.d/lampos.conf"),
        crate::manifest::MOST_SETTINGS_BYTES as u64,
    ) {
        Ok(legacy) => legacy,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(_) => return Err(BAD.into()),
    };
    project(root, false, &legacy, Action::Check)?;
    project(root, true, &legacy, Action::Check)
}

pub(super) fn apply(root: &Path, forward: bool, legacy: &[u8]) -> Result<(), String> {
    project(
        root,
        forward,
        legacy,
        if forward {
            Action::Forward
        } else {
            Action::Reverse
        },
    )
}

fn project(root: &Path, forward: bool, legacy: &[u8], action: Action) -> Result<(), String> {
    let (user, rules) = if forward {
        ("pai", crate::install::TMPFILES)
    } else {
        // Only reviewed rules are projected. The old OS's own other rules
        // are its own: its tmpfiles makes their entries at its next boot.
        if !crate::apply::TMPFILES_SHIPPED.contains(&crate::manifest::sha256_hex(legacy).as_str()) {
            crate::migration::scope::skip(
                "the old profile's /run entries",
                "its boot rules are not a shipped text",
            );
            return Ok(());
        }
        ("lampos", std::str::from_utf8(legacy).map_err(|_| BAD)?)
    };
    // The account rename preserves both numeric identities.
    let active = if action == Action::Check {
        "lampos"
    } else {
        user
    };
    let ids = (
        account(root, "etc/passwd", active)?,
        account(root, "etc/group", active)?,
    );
    let owner = fs::metadata(root).map_err(|_| BAD)?;
    let admin = (owner.uid(), owner.gid());
    // Unprivileged fixture roots cannot assign the stock guest's numeric IDs.
    #[cfg(test)]
    let ids = if admin.0 != 0 {
        (admin.0, rustix::process::getegid().as_raw())
    } else {
        ids
    };
    let run = root.join("run");
    let meta = fs::symlink_metadata(&run).map_err(|_| BAD)?;
    if !meta.is_dir() || meta.uid() != admin.0 || meta.mode() & 0o022 != 0 {
        return Err(BAD.into());
    }
    // A bind mount can expose a sealed directory under an otherwise
    // legitimate runtime name, even on the same filesystem.
    let mounts = crate::migration::transaction::mounts(&run)?;
    let prepare = |name: &str, uid, gid, mode| {
        let path = run.join(name);
        if mounts.contains(&path) {
            return Err(BAD.to_owned());
        }
        if action == Action::Check {
            return match fs::symlink_metadata(&path) {
                Ok(m) if m.is_dir() => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                _ => Err(BAD.to_owned()),
            };
        }
        folder(&path, uid, gid, mode).map_err(|_| format!("cannot prepare /run/{name}"))
    };
    for line in rules.lines() {
        let mut fields = line.split_ascii_whitespace();
        let (Some("d"), Some(path)) = (fields.next(), fields.next()) else {
            continue;
        };
        let Some(name) = path.strip_prefix("/run/") else {
            continue;
        };
        if !name.split('/').all(|part| {
            !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        }) || (name.contains('/')
            && !matches!(
                name,
                "pai-locks/motor"
                    | "pai-locks/camera"
                    | "lampos-locks/motor"
                    | "lampos-locks/camera"
            ))
        {
            return Err(BAD.into());
        }
        let mode = u32::from_str_radix(fields.next().ok_or(BAD)?, 8).map_err(|_| BAD)?;
        let resolve = |field: Option<&str>, admin, id| match field {
            Some("root") => Ok(admin),
            Some(s) if s == user => Ok(id),
            _ => Err(BAD),
        };
        let uid = resolve(fields.next(), admin.0, ids.0)?;
        let gid = resolve(fields.next(), admin.1, ids.1)?;
        prepare(name, uid, gid, mode)?;
    }
    // The compatibility socket's parent belongs to the legacy profile.
    // It can be missing after a reboot with only the candidate installed.
    prepare("lampos-agent", ids.0, ids.1, 0o755)?;
    alias(&run.join("lampos-agent/agent.sock"), AGENT, action, ids.0)?;
    alias(&run.join("pai-bus"), BUS, action, ids.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    const OLD: &[u8] = include_bytes!("../../../tests/fixtures/21233/lampos.conf.fixture");

    fn image() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        for dir in ["etc", "run", "var/lib/pai"] {
            fs::create_dir_all(tmp.path().join(dir)).unwrap();
        }
        for file in ["passwd", "group"] {
            fs::write(
                tmp.path().join("etc").join(file),
                "pai:x:990:\nlampos:x:990:\n",
            )
            .unwrap();
        }
        tmp
    }

    #[test]
    fn runtime_conflicts_refuse_admission_while_legacy_remains_available() {
        use crate::{migration::fence::tests::Manager, world::Systemd};
        let tmp = image();
        let root = tmp.path();
        fs::create_dir(root.join("etc/tmpfiles.d")).unwrap();
        fs::write(root.join("etc/tmpfiles.d/lampos.conf"), OLD).unwrap();
        let mut manager = Manager::default();
        for name in ["lampos.target", "lamp-health.service"] {
            manager.start_unit(name).unwrap();
        }
        admit(root, &mut manager).unwrap();
        assert_eq!(root.join("run").read_dir().unwrap().count(), 0);
        // Old-only and new-only destinations must both be checked even
        // when a particular direction would never touch the conflict.
        for name in ["lampos-photos", "pai-photos"] {
            let conflict = root.join("run").join(name);
            fs::write(&conflict, b"untouched").unwrap();
            let before = conflict.symlink_metadata().unwrap();
            assert_eq!(admit(root, &mut manager).unwrap_err(), BAD);
            super::super::starts::legacy_only(&mut manager).unwrap();
            assert_eq!(root.join("run").read_dir().unwrap().count(), 1);
            assert_eq!(conflict.symlink_metadata().unwrap().ino(), before.ino());
            assert_eq!(fs::read(&conflict).unwrap(), b"untouched");
            fs::remove_file(conflict).unwrap();
        }
        let socket = root.join("run/lampos-agent/agent.sock");
        fs::create_dir_all(&socket).unwrap();
        fs::write(socket.join("keep"), b"untouched").unwrap();
        for _ in 0..2 {
            assert_eq!(admit(root, &mut manager).unwrap_err(), BAD);
            super::super::starts::legacy_only(&mut manager).unwrap();
            assert!(!root.join("run/pai-agent").exists());
            assert!(!root.join("run/lampos-bus").exists());
        }
        // A conflict arriving after the read-only check still fails under the fence.
        assert!(apply(root, true, OLD).is_err());
        assert_eq!(fs::read(socket.join("keep")).unwrap(), b"untouched");
    }

    #[test]
    fn unreviewed_or_absent_old_boot_rules_project_nothing_for_the_old_profile() {
        use crate::migration::fence::tests::Manager;
        let tmp = image();
        let root = tmp.path();
        fs::create_dir(root.join("etc/tmpfiles.d")).unwrap();
        let mut manager = Manager::default();
        for name in ["lampos.target", "lamp-health.service"] {
            crate::world::Systemd::start_unit(&mut manager, name).unwrap();
        }
        // Absent, then edited by hand: the check and the way back pass and
        // make no old entry; the new profile is still projected in full.
        for rules in [
            None,
            Some(&b"d /var/lib/lampos-mine-test 0700 root root -\n"[..]),
        ] {
            if let Some(rules) = rules {
                fs::write(root.join("etc/tmpfiles.d/lampos.conf"), rules).unwrap();
            }
            admit(root, &mut manager).unwrap();
            let legacy = rules.unwrap_or_default();
            apply(root, false, legacy).unwrap();
            assert!(!root.join("var/lib/lampos-mine-test").exists());
            assert!(!root.join("run/lampos-bus").exists());
            apply(root, true, legacy).unwrap();
            assert!(root.join("run/lampos-bus").is_dir());
            fs::remove_file(root.join("run/pai-bus")).unwrap();
            for entry in fs::read_dir(root.join("run")).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    fs::remove_dir_all(path).unwrap();
                } else {
                    fs::remove_file(path).unwrap();
                }
            }
        }
    }

    #[test]
    fn both_profiles_replay_without_touching_stores_or_user_settings() {
        let tmp = image();
        let root = tmp.path();
        let run = root.join("run");
        let store = root.join("var/lib/pai");
        fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
        for forward in [false, true, true, false, false] {
            apply(root, forward, OLD).unwrap();
            let user = if forward { "pai" } else { "lampos" };
            let rules = if forward {
                crate::install::TMPFILES
            } else {
                std::str::from_utf8(OLD).unwrap()
            };
            for line in rules.lines().filter(|l| l.starts_with("d /run/")) {
                let fields: Vec<_> = line.split_ascii_whitespace().collect();
                let m = root.join(&fields[1][1..]).symlink_metadata().unwrap();
                assert!(m.is_dir());
                assert_eq!(
                    m.mode() & 0o7777,
                    u32::from_str_radix(fields[2], 8).unwrap()
                );
                if rustix::process::geteuid().is_root() {
                    assert_eq!(m.uid(), if fields[3] == user { 990 } else { 0 });
                    assert_eq!(m.gid(), if fields[4] == user { 990 } else { 0 });
                }
            }
            for (name, target) in [("pai-bus", BUS), ("lampos-agent/agent.sock", AGENT)] {
                if forward {
                    assert_eq!(fs::read_link(run.join(name)).unwrap(), Path::new(target));
                } else {
                    assert!(super::super::absent(&run.join(name)));
                }
            }
            assert_eq!(store.metadata().unwrap().mode() & 0o777, 0o700);
            assert_eq!(store.read_dir().unwrap().count(), 0);
            assert!(!root.join("etc/pulse").exists());
        }
    }

    #[test]
    fn occupied_bus_refuses_promotion_but_can_restore_legacy_services() {
        let tmp = image();
        let root = tmp.path();
        let occupied = root.join("run/pai-bus");
        fs::create_dir(&occupied).unwrap();
        fs::write(occupied.join("keep"), b"untouched").unwrap();
        assert!(apply(root, true, OLD).is_err());
        apply(root, false, OLD).unwrap();
        assert!(root.join("run/lampos-bus").is_dir());
        assert!(!root.join("run/lampos-agent/agent.sock").is_symlink());
        assert_eq!(fs::read(occupied.join("keep")).unwrap(), b"untouched");
    }

    #[test]
    fn unexpected_links_and_files_are_never_replaced() {
        for name in [
            "pai-locks",
            "pai-bus",
            "lampos-agent",
            "lampos-agent/agent.sock",
        ] {
            let tmp = image();
            let root = tmp.path();
            let path = root.join("run").join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            symlink(root.join("var/lib/pai"), &path).unwrap();
            assert!(apply(root, true, OLD).is_err());
            assert!(path.is_symlink());
            assert_eq!(root.join("var/lib/pai").read_dir().unwrap().count(), 0);
            fs::remove_file(&path).unwrap();
            fs::write(&path, b"keep").unwrap();
            assert!(apply(root, true, OLD).is_err());
            assert_eq!(fs::read(path).unwrap(), b"keep");
        }
    }
}
