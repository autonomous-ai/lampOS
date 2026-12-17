//! Only a daemon still outside product maintenance can hold this lock.
use super::{absent, mounts, switch::ACTIVE};
use crate::{
    records::Records,
    round::{Config, OWN_UNIT},
    world::Systemd,
};
use std::{
    fs::File,
    io::{Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
    time::{Duration, Instant},
};

const ACK: &str = "migration-guard.pid";

pub fn pending(config: &Config) -> bool {
    !absent(&config.on(&config.records).join(ACTIVE))
}

// A new inode per daemon. A dead daemon leaves only an unlocked file,
// which cannot acknowledge a retry even if its PID has been reused.
pub fn acknowledge(config: &Config) -> std::io::Result<File> {
    let folder = config.on(&config.records);
    match publish(&folder, std::process::id()) {
        Err(e) if e.kind() == std::io::ErrorKind::StorageFull => {
            super::reserve::bootstrap(&folder)?;
            publish(&folder, std::process::id())
        }
        result => result,
    }
}
fn publish(folder: &Path, id: u32) -> std::io::Result<File> {
    let mut temp = tempfile::NamedTempFile::new_in(folder)?;
    temp.as_file()
        .set_permissions(std::fs::Permissions::from_mode(0o600))?;
    temp.as_file().try_lock()?;
    write!(temp, "{id}")?;
    Ok(temp.persist(folder.join(ACK))?)
}

fn guarded(folder: &Path, id: u32) -> bool {
    let Ok(file) = File::options()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(folder.join(ACK))
    else {
        return false;
    };
    let mut bytes = Vec::new();
    file.metadata().is_ok_and(|m| m.is_file())
        && matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock))
        && file.take(16).read_to_end(&mut bytes).is_ok()
        && bytes == id.to_string().as_bytes()
}

pub(super) fn ensure(records: &Records, manager: &mut dyn Systemd) -> Result<(), String> {
    handoff(
        records.folder(),
        || manager.restart(OWN_UNIT),
        mounts::pid,
        Duration::from_secs(20),
    )
}

fn handoff(
    folder: &Path,
    restart: impl FnOnce() -> Result<(), String>,
    pid: impl Fn() -> Result<u32, String>,
    wait: Duration,
) -> Result<(), String> {
    if absent(&folder.join(ACTIVE)) {
        return Err("missing active migration".into());
    }
    let ready = || {
        pid().is_ok_and(|id| {
            id > 1 && guarded(folder, id) && pid() == Ok(id) && !absent(&folder.join(ACTIVE))
        })
    };
    if ready() {
        return Ok(());
    }
    restart()?;
    let until = Instant::now() + wait;
    loop {
        if ready() {
            return Ok(());
        }
        if Instant::now() >= until {
            return Err("updater has not acknowledged its migration guard".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    #[test]
    fn cut_after_publishing_active_requires_a_live_guard_even_on_retry() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path();
        std::fs::write(folder.join(ACTIVE), b"pending").unwrap();
        let pid = Cell::new(42);
        drop(publish(folder, 42).unwrap());
        assert_eq!(
            folder.join(ACK).metadata().unwrap().permissions().mode() & 0o777,
            0o600
        );
        let probe = || Ok(pid.get());
        assert!(handoff(folder, || Ok(()), probe, Duration::ZERO).is_err());
        let mut lease = None;
        handoff(
            folder,
            || {
                pid.set(43);
                lease = Some(publish(folder, 43).unwrap());
                Ok(())
            },
            probe,
            Duration::ZERO,
        )
        .unwrap();
        handoff(folder, || panic!(), probe, Duration::ZERO).unwrap();
        drop(lease);
        assert!(handoff(folder, || Ok(()), probe, Duration::ZERO).is_err());
    }
}
