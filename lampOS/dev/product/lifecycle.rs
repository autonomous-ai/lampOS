//! The existing owner developer setting, shared by the kit's three parts.
//! One atomic file is authoritative. Unit-local links are wiring, not new
//! settings. A pending transition is recovered closed before another update.
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

pub const CONTROL: &str = "/etc/systemd/system/lamp-control.service.d/developer.conf";
pub const LEGACY: &str = "[Service]\nEnvironment=LAMP_CONTROL=on\n";
pub const ON: &str = "[Service]\nEnvironment=LAMP_CONTROL=on\nEnvironment=LAMP_BRIDGE=on\nEnvironment=LAMP_EYES_CAMERA_IMAGE=on\nEnvironment=LAMP_TASKS_THINK=on\n";
pub const BRIDGE: &str = "lamp-bridge.service";
pub const READERS: [&str; 3] = [
    "lamp-bridge.service",
    "lamp-eyes.service",
    "lamp-tasks.service",
];
pub const RESTART: [&str; 3] = [
    "lamp-eyes.service",
    "lamp-tasks.service",
    "lamp-control.service",
];
pub const PENDING: &str = "/etc/systemd/system/lamp-control.service.d/developer.pending";

const LEGACY_PENDING: &[u8] = b"close before the next update or retry\n";

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Debt {
    restore: Vec<String>,
}
impl Debt {
    fn verb(&self, unit: &str) -> &'static str {
        if unit == "lamp-control.service" || self.restore.iter().any(|name| name == unit) {
            "restart"
        } else {
            "try-restart"
        }
    }
}

#[derive(Clone)]
pub struct Paths {
    pub control: PathBuf,
    pub units: PathBuf,
    pub pending: PathBuf,
}
impl Paths {
    pub fn new(control: &Path) -> Self {
        let folder = control.parent().unwrap_or(Path::new("/"));
        Self {
            control: control.to_owned(),
            units: folder.parent().unwrap_or(folder).to_owned(),
            pending: folder.join("developer.pending"),
        }
    }
    pub fn under(root: &Path) -> Self {
        Self::new(&root.join(CONTROL.trim_start_matches('/')))
    }
    pub fn installed(&self) -> bool {
        self.units.join(BRIDGE).is_file()
    }
    pub fn enabled(&self) -> io::Result<bool> {
        match fs::read(&self.control) {
            Ok(bytes) if bytes == ON.as_bytes() || bytes == LEGACY.as_bytes() => Ok(true),
            Ok(_) => Err(io::Error::other(
                "developer setting is not the owner's known on setting",
            )),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        fs::create_dir_all(path.parent().unwrap())?;
        crate::records::write_whole(path, bytes, 0o644)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        match fs::remove_file(path) {
            Ok(()) => crate::records::sync_parent(path),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
    /// Whether installation owes systemd a reload, recorded before any write.
    pub fn needs_reconcile(&self) -> bool {
        !READERS.iter().all(|unit| {
            fs::read_link(self.units.join(format!("{unit}.d/developer-kit.conf")))
                .is_ok_and(|p| p == Path::new("../lamp-control.service.d/developer.conf"))
        }) || fs::read(&self.control).is_ok_and(|bytes| bytes == LEGACY.as_bytes())
    }

    // Missing shared wiring is safe while Off. Foreign wiring is not: it may
    // retain an independent On and must be resolved without overwriting it.
    fn reader_safe_off(&self, unit: &str) -> bool {
        let path = self.units.join(format!("{unit}.d/developer-kit.conf"));
        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                meta.file_type().is_symlink()
                    && fs::read_link(path).is_ok_and(|target| {
                        target == Path::new("../lamp-control.service.d/developer.conf")
                    })
            }
            Err(error) => error.kind() == io::ErrorKind::NotFound,
        }
    }
    /// Install shared links before committing the single owner setting.
    /// Unknown local files are never replaced or followed.
    pub fn wire(&self) -> io::Result<()> {
        let target = Path::new("../lamp-control.service.d/developer.conf");
        for unit in READERS {
            let path = self.units.join(format!("{unit}.d/developer-kit.conf"));
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.file_type().is_symlink() && fs::read_link(&path)? == target => {
                    continue;
                }
                Ok(_) => {
                    return Err(io::Error::other(format!(
                        "{} is not the shared developer link",
                        path.display()
                    )));
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
            fs::create_dir_all(path.parent().unwrap())?;
            symlink(target, &path)?;
            crate::records::sync_parent(&path)?;
        }
        Ok(())
    }
    /// Under the updater lock, before reload. Also safe on rollback: this
    /// never changes an owner's choice, and old readers ignore the new flags.
    pub fn reconcile(&self) -> io::Result<()> {
        if !self.installed() {
            return Ok(());
        }
        let on = self.enabled()?;
        self.wire()?;
        if on && fs::read(&self.control)? != ON.as_bytes() {
            self.write(&self.control, ON.as_bytes())?;
        }
        Ok(())
    }
    fn debt(&self) -> Result<Debt, String> {
        let bytes = match fs::read(&self.pending) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Debt::default()),
            Err(e) => return Err(e.to_string()),
        };
        if bytes == LEGACY_PENDING {
            return Ok(Debt::default());
        }
        let debt: Debt = serde_json::from_slice(&bytes)
            .map_err(|_| "developer recovery record is invalid".to_owned())?;
        if debt.restore.len() > 2
            || debt
                .restore
                .iter()
                .any(|unit| unit != "lamp-eyes.service" && unit != "lamp-tasks.service")
        {
            return Err("developer recovery record names an unknown reader".into());
        }
        Ok(debt)
    }
    fn keep_debt(&self, debt: &Debt) -> Result<(), String> {
        self.write(
            &self.pending,
            &serde_json::to_vec(debt).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    }

    /// Apply with the updater lock held. Only an entirely applied change is
    /// success. On failure, close the whole kit and keep retry debt. A repeated
    /// successful On changes nothing; Off always closes a stray bridge first.
    /// The callback returns active state for ["active", unit]; action return
    /// values are ignored. Query errors refuse before any service mutation.
    pub fn change(
        &self,
        on: bool,
        run: &mut impl FnMut(&[&str]) -> Result<bool, String>,
    ) -> Result<(), String> {
        let was_on = self.enabled();
        let pending = self.pending.exists();
        if on
            && was_on.as_ref().is_ok_and(|on| *on)
            && !pending
            && fs::read(&self.control).is_ok_and(|bytes| bytes == ON.as_bytes())
            && READERS.iter().all(|unit| {
                fs::read_link(self.units.join(format!("{unit}.d/developer-kit.conf")))
                    .is_ok_and(|p| p == Path::new("../lamp-control.service.d/developer.conf"))
            })
        {
            self.wire().map_err(|e| e.to_string())?;
            return Ok(());
        }
        if on {
            was_on.as_ref().map_err(ToString::to_string)?;
        }
        let change = was_on.unwrap_or(true)
            || on
            || pending
            || self.control.with_file_name("agent.conf").exists()
            || READERS.iter().any(|unit| !self.reader_safe_off(unit));
        let mut debt = self.debt()?;
        if !change {
            // Durable before entering a callback that can outlive this process.
            self.keep_debt(&debt)?;
            run(&["stop", BRIDGE])
                .map_err(|why| format!("bridge closure must be retried: {why}"))?;
            return self.remove(&self.pending).map_err(|e| e.to_string());
        }
        // Remember only readers already running (or owed by an earlier cut).
        // Persist this before a restart/cleanup can stop them. Recovery may
        // then start those readers without reviving deliberately inactive ones.
        for unit in ["lamp-eyes.service", "lamp-tasks.service"] {
            if run(&["active", unit])? && !debt.restore.iter().any(|name| name == unit) {
                debt.restore.push(unit.to_owned());
            }
        }
        self.keep_debt(&debt)?;
        let apply = (|| {
            run(&["stop", BRIDGE])?;
            if on {
                self.wire().map_err(|e| e.to_string())?;
            }
            if on {
                self.write(&self.control, ON.as_bytes())
                    .map_err(|e| e.to_string())?;
            } else {
                self.remove(&self.control).map_err(|e| e.to_string())?;
                self.remove(&self.control.with_file_name("agent.conf"))
                    .map_err(|e| e.to_string())?;
            }
            if !on && READERS.iter().any(|unit| !self.reader_safe_off(unit)) {
                return Err(
                    "shared developer wiring is unknown; resolve it before retrying".into(),
                );
            }
            run(&["daemon-reload"])?;
            for unit in RESTART {
                let verb = debt.verb(unit);
                run(&[verb, unit])?;
            }
            if on {
                run(&["restart", BRIDGE])?;
            }
            self.remove(&self.pending).map_err(|e| e.to_string())
        })();
        if let Err(why) = apply {
            // Every close is attempted, including when reload or unlink fails.
            // Stop a reader whose restart failed: never leave an old ON process.
            let mut failures = vec![why];
            if let Err(e) = self.remove(&self.control) {
                failures.push(e.to_string());
            }
            if let Err(e) = self.remove(&self.control.with_file_name("agent.conf")) {
                failures.push(e.to_string());
            }
            if let Err(e) = run(&["stop", BRIDGE]) {
                failures.push(e);
            }
            let reload = run(&["daemon-reload"]);
            if let Err(e) = &reload {
                failures.push(e.clone());
            }
            for unit in RESTART {
                let verb = debt.verb(unit);
                let result = if reload.is_ok()
                    && !self.control.exists()
                    && !self.control.with_file_name("agent.conf").exists()
                    && self.reader_safe_off(unit)
                {
                    run(&[verb, unit])
                } else {
                    Err("developer configuration was not removed and reloaded".into())
                };
                if let Err(e) = result {
                    failures.push(e);
                    if let Err(e) = run(&["stop", unit]) {
                        failures.push(e);
                    }
                }
            }
            return Err(format!(
                "developer change was not applied; closure must be retried: {}",
                failures.join("; ")
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
