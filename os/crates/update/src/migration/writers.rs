//! Who writes a store while a live `migrate --check` reads it, from `/proc`.
//! Only the kind of a writer the switch would leave running leaves this
//! module, never a process, unit or file name: a lamp's own services can
//! carry locally chosen names.
use std::{fs, io, os::unix::fs::MetadataExt, path::Path};

/// What a check says when it cannot tell who writes a store.
pub(crate) const UNREAD: &str = "a process the check cannot read";

/// `None` when every process that can write `store` runs in a unit the
/// switch's fence stops (`stops`, the fence's own units). Otherwise the kind of
/// writer the switch would leave running, for the refusal. A writer is a
/// process running as the store's owner, or one whose folder or an open
/// file of which is inside the store. `proc` is `/proc` on the lamp.
pub(crate) fn outside_fence(
    proc: &Path,
    store: &Path,
    stops: &dyn Fn(&str) -> bool,
) -> Option<&'static str> {
    let Ok(owner) = fs::symlink_metadata(store).map(|meta| meta.uid()) else {
        return Some(UNREAD);
    };
    let Ok(entries) = fs::read_dir(proc) else {
        return Some(UNREAD);
    };
    for entry in entries {
        let Ok(entry) = entry else {
            return Some(UNREAD);
        };
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .filter(|pid| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()))
        else {
            continue;
        };
        let process = proc.join(pid);
        // A process that ended while it was read writes nothing more.
        let found = writes(&process, owner, store).and_then(|writes| {
            Ok(match writes {
                true => outside(&fs::read_to_string(process.join("cgroup"))?, stops),
                false => None,
            })
        });
        match found {
            Ok(None) => (),
            Ok(Some(who)) => return Some(who),
            Err(error) if gone(&error) => (),
            Err(_) => return Some(UNREAD),
        }
    }
    None
}

fn gone(error: &io::Error) -> bool {
    // ESRCH: the process ended between its listing and its reading.
    error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(3)
}

/// Whether the process in `process` can write `store`.
fn writes(process: &Path, owner: u32, store: &Path) -> io::Result<bool> {
    let status = fs::read_to_string(process.join("status"))?;
    let runs_as_owner = status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .is_some_and(|uids| uids.split_whitespace().any(|uid| uid.parse() == Ok(owner)));
    if runs_as_owner || fs::read_link(process.join("cwd"))?.starts_with(store) {
        return Ok(true);
    }
    for fd in fs::read_dir(process.join("fd"))? {
        // A file closed while the list was read is no longer open.
        match fs::read_link(fd?.path()) {
            Ok(target) if target.starts_with(store) => return Ok(true),
            Ok(_) => (),
            Err(error) if gone(&error) => (),
            Err(error) => return Err(error),
        }
    }
    Ok(false)
}

/// The kind of writer the fence leaves running, from a process's
/// `/proc/<pid>/cgroup`: the first unit on its path is the unit of the
/// system's manager it runs in. `None` when the fence stops that unit.
fn outside(cgroup: &str, stops: &dyn Fn(&str) -> bool) -> Option<&'static str> {
    let path = cgroup
        .lines()
        .find_map(|line| line.strip_prefix("0::"))
        .or_else(|| {
            cgroup
                .lines()
                .find_map(|line| line.split_once(":name=systemd:").map(|(_, path)| path))
        });
    let Some(path) = path else {
        return Some(UNREAD);
    };
    let unit = path
        .split('/')
        .find(|part| !part.is_empty() && !part.ends_with(".slice"));
    match unit {
        Some(unit) if stops(unit) => None,
        Some(unit) if unit.starts_with("user@") => Some("the user manager"),
        Some(unit) if unit.starts_with("session-") => Some("a login session"),
        _ => Some("another service"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::{create_dir_all, write},
        os::unix::fs::symlink,
        path::PathBuf,
    };

    fn process(proc: &Path, pid: u32, uid: u32, cgroup: &str, cwd: &Path, open: &[&Path]) {
        let dir = proc.join(pid.to_string());
        create_dir_all(dir.join("fd")).unwrap();
        write(
            dir.join("status"),
            format!("Name:\tx\nUid:\t{uid}\t{uid}\t{uid}\t{uid}\n"),
        )
        .unwrap();
        write(dir.join("cgroup"), cgroup).unwrap();
        symlink(cwd, dir.join("cwd")).unwrap();
        for (fd, target) in open.iter().enumerate() {
            symlink(target, dir.join("fd").join(fd.to_string())).unwrap();
        }
    }

    // The fence of a lamp without Harness at boot, and with it (R3).
    fn fence(unit: &str) -> bool {
        [
            "lamp-hermes.service",
            "lamp-voice.service",
            "pai-tasks.service",
            "lamp-app@.service",
        ]
        .contains(&unit)
            || unit.starts_with("lamp-app@")
    }

    fn with_manager(unit: &str) -> bool {
        fence(unit) || unit == "user@996.service"
    }

    fn lamp() -> (tempfile::TempDir, PathBuf, PathBuf, u32) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let store = root.join("var/lib/lampos-hermes");
        create_dir_all(&store).unwrap();
        let owner = fs::metadata(&store).unwrap().uid();
        let proc = root.join("proc");
        create_dir_all(&proc).unwrap();
        // Not writers: another user elsewhere, and a file that is not a pid.
        process(&proc, 1, owner + 1, "0::/init.scope\n", &root, &[&root]);
        write(proc.join("uptime"), "1 1").unwrap();
        (tmp, proc, store, owner)
    }

    #[test]
    fn writers_the_fence_stops_are_not_outside_it() {
        let (_tmp, proc, store, owner) = lamp();
        let db = store.join("state.db");
        process(
            &proc,
            10,
            owner,
            "0::/system.slice/lamp-hermes.service\n",
            &store,
            &[&db],
        );
        process(
            &proc,
            11,
            owner,
            "0::/lampos.slice/lamp-voice.service/x\n",
            Path::new("/"),
            &[],
        );
        process(
            &proc,
            12,
            owner,
            "12:pids:/\n1:name=systemd:/system.slice/pai-tasks.service\n",
            Path::new("/"),
            &[],
        );
        process(
            &proc,
            13,
            owner,
            "0::/system.slice/lamp-app@weather.service\n",
            Path::new("/"),
            &[],
        );
        assert_eq!(outside_fence(&proc, &store, &fence), None);
        // A product-looking unit the fence does not hold is not stopped.
        process(
            &proc,
            14,
            owner,
            "0::/system.slice/lamp-by-hand.service\n",
            Path::new("/"),
            &[],
        );
        assert_eq!(
            outside_fence(&proc, &store, &fence),
            Some("another service")
        );
    }

    #[test]
    fn a_writer_outside_the_fence_is_named_only_by_its_kind() {
        let (_tmp, proc, store, owner) = lamp();
        process(
            &proc,
            10,
            owner,
            "0::/system.slice/lamp-hermes.service\n",
            &store,
            &[],
        );
        // Hermes under the lingering user's manager, as on the development lamp.
        process(
            &proc,
            20,
            owner,
            "0::/user.slice/user-996.slice/user@996.service/app.slice/harnessd.service\n",
            Path::new("/"),
            &[],
        );
        assert_eq!(
            outside_fence(&proc, &store, &fence),
            Some("the user manager")
        );
        // Once the fence holds that manager (Harness at boot), it is stopped.
        assert_eq!(outside_fence(&proc, &store, &with_manager), None);
        let (_tmp, proc, store, owner) = lamp();
        // Another user, writing through an open file, in a unit named locally.
        let db = store.join("state.db");
        process(
            &proc,
            30,
            owner + 2,
            "0::/system.slice/my-own-backup.service\n",
            Path::new("/"),
            &[Path::new("/"), &db],
        );
        assert_eq!(
            outside_fence(&proc, &store, &fence),
            Some("another service")
        );
        let (_tmp, proc, store, _) = lamp();
        process(
            &proc,
            40,
            0,
            "0::/user.slice/user-0.slice/session-3.scope\n",
            &store,
            &[],
        );
        assert_eq!(
            outside_fence(&proc, &store, &fence),
            Some("a login session")
        );
        let (_tmp, proc, store, owner) = lamp();
        process(&proc, 50, owner, "", Path::new("/"), &[]);
        assert_eq!(outside_fence(&proc, &store, &fence), Some(UNREAD));
    }
}
