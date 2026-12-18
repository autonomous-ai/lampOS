//! The clean switch (the Lead's proposal, the PM's yes, #9961, 18 Dec):
//! between the old OS stopping and the new one starting, what a reboot
//! would clear is cleared. Never the person's data, and never a refusal:
//! each step that can't finish is one line, and the move goes on.
//!
//! 1. **The old OS's processes gone.** The fence has stopped its units; a
//!    child that outlived its unit can still hold the microphone, the
//!    speaker, the camera or the bus. Wait, bounded, until `lampos.slice`
//!    holds nothing but the updater's own units: `lamp-update.service`
//!    runs this job in `lampos-parts.slice`, in the new build too, so the
//!    slice itself is never stopped and never waited empty.
//! 2. **The devices free.** Whatever still holds a sound, camera or GPIO
//!    device is said, by program name and count.
//! 3. **A fresh bus.** The old bus is set aside, read-only for a look
//!    afterwards, and the new OS's boot rules make a new one: no stale
//!    publisher, topic or `latest` from the old OS's starts reaches the new
//!    one (lamp-dbda on 22108, Core Loop's guests). `/run` is a tmpfs, so
//!    the next boot clears what is set aside.
use std::{
    collections::BTreeMap,
    fs, io,
    os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
    path::Path,
    time::{Duration, Instant},
};

/// The old OS's slice, under the cgroup root.
const SLICE: &str = "sys/fs/cgroup/lampos.slice";
/// The updater's own units, which run this job: never waited for.
const OURS: &[&str] = &["lamp-update.service", "lamp-update-writer.service"];
/// What the new OS opens and the old OS may still hold.
const DEVICES: &[&str] = &["/dev/snd/", "/dev/video", "/dev/gpiochip", "/dev/media"];
/// The bus root (`deploy/product/pai.conf`: `/run/pai-bus` links here).
const BUS: &str = "run/lampos-bus";
/// How long the old OS's last processes get.
const WAIT: Duration = Duration::from_secs(20);

/// The three steps, before the new OS's boot rules and units.
pub(super) fn clean(root: &Path, sequence: u64) {
    clean_with(root, sequence, WAIT, Duration::from_millis(200));
}

fn clean_with(root: &Path, sequence: u64, wait: Duration, step: Duration) {
    let until = Instant::now() + wait;
    let mut left = remaining(root);
    while !left.is_empty() && Instant::now() < until {
        std::thread::sleep(step);
        left = remaining(root);
    }
    if !left.is_empty() {
        eprintln!(
            "lamp-update: the old OS's processes still running after {} s, the move goes on: {}",
            wait.as_secs(),
            said(&left)
        );
    }
    let held = holders(root, std::process::id());
    if !held.is_empty() {
        eprintln!(
            "lamp-update: devices the new OS opens still held, the move goes on: {}",
            said(&held)
        );
    }
    match set_aside(root, sequence) {
        Ok(true) => {
            eprintln!("lamp-update: the old bus set aside; the new OS starts on a fresh one")
        }
        Ok(false) => (),
        Err(why) => eprintln!("lamp-update: the old bus not set aside, the move goes on: {why}"),
    }
}

fn said(counts: &BTreeMap<String, usize>) -> String {
    counts
        .iter()
        .map(|(name, n)| format!("{name} ({n})"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Processes left in the old OS's slice, by the unit or scope holding them,
/// the updater's own units left out.
fn remaining(root: &Path) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    walk(&root.join(SLICE), &mut out);
    out
}

fn walk(dir: &Path, out: &mut BTreeMap<String, usize>) {
    let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    if OURS.contains(&name) {
        return;
    }
    if let Ok(procs) = fs::read_to_string(dir.join("cgroup.procs")) {
        let n = procs.lines().filter(|l| !l.trim().is_empty()).count();
        if n > 0 {
            *out.entry(name.to_owned()).or_default() += n;
        }
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            walk(&entry.path(), out);
        }
    }
}

/// Programs holding a device the new OS opens, by name, this process left out.
fn holders(root: &Path, me: u32) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    let Ok(procs) = fs::read_dir(root.join("proc")) else {
        return out;
    };
    for entry in procs.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        if pid == me {
            continue;
        }
        let Ok(fds) = fs::read_dir(entry.path().join("fd")) else {
            continue;
        };
        let n = fds
            .flatten()
            .filter_map(|fd| fs::read_link(fd.path()).ok())
            .filter(|to| {
                to.to_str()
                    .is_some_and(|to| DEVICES.iter().any(|d| to.starts_with(d)))
            })
            .count();
        if n > 0 {
            let comm = fs::read_to_string(entry.path().join("comm"))
                .map(|c| c.trim().to_owned())
                .unwrap_or_else(|_| "?".to_owned());
            *out.entry(comm).or_default() += n;
        }
    }
    out
}

/// The old bus moved to `lampos-bus.before-<sequence>`, read-only; true
/// when it was. A retry finds it set aside already and leaves the new one.
fn set_aside(root: &Path, sequence: u64) -> Result<bool, String> {
    let bus = root.join(BUS);
    let aside = root.join(format!("{BUS}.before-{sequence}"));
    match fs::symlink_metadata(&aside) {
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(_) => return Err("its set-aside name can't be read".into()),
    }
    let old = match fs::symlink_metadata(&bus) {
        Ok(m) if m.is_dir() => m,
        Ok(_) => return Err("it isn't a folder".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err("it can't be read".into()),
    };
    // The fresh one first, as the old one was, so whichever OS starts next
    // (the new one, or the old one if the switch goes back before the
    // start) finds a bus: the new OS's boot rules then make it theirs.
    let fresh = root.join(format!("{BUS}.fresh-{sequence}"));
    let _ = fs::remove_dir(&fresh);
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&fresh)
        .and_then(|()| std::os::unix::fs::chown(&fresh, Some(old.uid()), Some(old.gid())))
        .and_then(|()| fs::set_permissions(&fresh, fs::Permissions::from_mode(old.mode() & 0o7777)))
        .map_err(|e| format!("a fresh one can't be made: {e}"))?;
    fs::rename(&bus, &aside).map_err(|e| format!("rename: {e}"))?;
    if let Err(e) = fs::rename(&fresh, &bus) {
        // Never leave the lamp without one: the old one goes back.
        let _ = fs::rename(&aside, &bus);
        return Err(format!("the fresh one not put in place: {e}"));
    }
    if fs::set_permissions(&aside, fs::Permissions::from_mode(0o500)).is_err() {
        eprintln!("lamp-update: the old bus, set aside, not made read-only");
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn procs(root: &Path, cgroup: &str, pids: &str) {
        let dir = root.join(SLICE).join(cgroup);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("cgroup.procs"), pids).unwrap();
    }

    #[test]
    fn the_updaters_own_units_are_never_waited_for() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        procs(root, "lampos-parts.slice/lamp-update.service", "41\n");
        procs(
            root,
            "lampos-parts.slice/lamp-update-writer.service",
            "42\n",
        );
        assert!(remaining(root).is_empty());
        procs(root, "lampos-voice.slice/lamp-voice.service", "7\n8\n");
        procs(
            root,
            "lampos-parts.slice/lamp-hermes-gateway.service",
            "9\n",
        );
        procs(root, "lampos-parts.slice/lamp-body.service", "");
        assert_eq!(
            said(&remaining(root)),
            "lamp-hermes-gateway.service (1), lamp-voice.service (2)"
        );
        // Bounded: the move goes on with the line said.
        let start = Instant::now();
        clean_with(
            root,
            22140,
            Duration::from_millis(50),
            Duration::from_millis(10),
        );
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_device_still_held_is_said_by_program_and_this_process_left_out() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for (pid, comm, to) in [
            ("77", "pulseaudio", "/dev/snd/pcmC0D0p"),
            ("78", "lamp-eyes", "/dev/video0"),
            ("79", "bash", "/dev/null"),
            ("80", "lamp-update", "/dev/snd/controlC0"),
        ] {
            let fd = root.join("proc").join(pid).join("fd");
            fs::create_dir_all(&fd).unwrap();
            std::os::unix::fs::symlink(to, fd.join("3")).unwrap();
            fs::write(
                root.join("proc").join(pid).join("comm"),
                format!("{comm}\n"),
            )
            .unwrap();
        }
        assert_eq!(said(&holders(root, 80)), "lamp-eyes (1), pulseaudio (1)");
    }

    #[test]
    fn the_old_bus_is_set_aside_read_only_once() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let bus = root.join(BUS);
        fs::create_dir_all(bus.join("voice/state/pubs")).unwrap();
        fs::write(bus.join("voice/state/latest"), b"old").unwrap();
        fs::set_permissions(&bus, fs::Permissions::from_mode(0o2770)).unwrap();
        assert_eq!(set_aside(root, 22140), Ok(true));
        // A fresh, empty one, as the old one was.
        assert_eq!(fs::read_dir(&bus).unwrap().count(), 0);
        assert_eq!(
            bus.metadata().unwrap().permissions().mode() & 0o7777,
            0o2770
        );
        let aside = root.join("run/lampos-bus.before-22140");
        assert_eq!(fs::read(aside.join("voice/state/latest")).unwrap(), b"old");
        assert_eq!(
            aside.metadata().unwrap().permissions().mode() & 0o777,
            0o500
        );
        // A retry: the new one stays.
        fs::write(bus.join("new"), b"").unwrap();
        assert_eq!(set_aside(root, 22140), Ok(false));
        assert!(bus.join("new").exists());
        fs::remove_file(bus.join("new")).unwrap();
        assert!(bus.is_dir());
        // No bus, nothing to do; a bus that is a link is left and said.
        fs::remove_dir(&bus).unwrap();
        assert_eq!(set_aside(root, 22141), Ok(false));
        std::os::unix::fs::symlink("elsewhere", &bus).unwrap();
        assert!(set_aside(root, 22142).is_err());
        fs::set_permissions(&aside, fs::Permissions::from_mode(0o700)).unwrap();
    }
}
