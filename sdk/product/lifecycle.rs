//! Connect SDK and the organiser CLI share the same developer setting.
//! One atomic flag is authoritative; interrupted transitions recover closed.
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub use pai_msgs::kit::{FLAG, OFF, ON};
pub const PENDING: &str = "/etc/systemd/system/pai-control.service.d/developer.pending";
pub const CONTROL: &str = "pai-control.service";
pub const BRIDGE: &str = "pai-bridge.service";
pub const READERS: [&str; 3] = [BRIDGE, "pai-eyes.service", "pai-tasks.service"];
pub const RESTART: [&str; 2] = ["pai-eyes.service", "pai-tasks.service"];
const OLD_TARGET: &str = "../pai-control.service.d/developer.conf";

/// One fail-closed check of the setting written by Connect SDK or the CLI.
pub fn on() -> bool {
    pai_msgs::kit::on()
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Debt {
    restore: Vec<String>,
}
impl Debt {
    fn verb(&self, unit: &str) -> &'static str {
        if unit == CONTROL || self.restore.iter().any(|name| name == unit) {
            "restart"
        } else {
            "try-restart"
        }
    }
}

#[derive(Clone)]
pub struct Paths {
    pub flag: PathBuf,
    pub units: PathBuf,
    pub pending: PathBuf,
    // The live installation root is owned by uid 0; offline images/fixtures
    // are checked against their installation root owner. on() always uses 0.
    owner: u32,
}
impl Paths {
    pub fn new(flag: &Path) -> Self {
        let folder = flag.parent().expect("developer setting has a parent");
        let units = folder.parent().expect("developer folder has a parent");
        Self {
            flag: flag.to_owned(),
            units: units.to_owned(),
            pending: folder.join("developer.pending"),
            owner: fs::metadata(units).map(|meta| meta.uid()).unwrap_or(0),
        }
    }
    pub fn under(root: &Path) -> Self {
        let mut paths = Self::new(&root.join(FLAG.trim_start_matches('/')));
        paths.owner = fs::metadata(root).map(|meta| meta.uid()).unwrap_or(0);
        paths
    }
    pub fn installed(&self) -> bool {
        self.units.join(BRIDGE).is_file()
    }
    pub fn enabled(&self) -> io::Result<bool> {
        pai_msgs::kit::read(&self.flag, self.owner)
    }
    fn check_folder(&self) -> io::Result<()> {
        pai_msgs::kit::check_folder(&self.flag, self.owner)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let folder = path.parent().unwrap();
        if !folder.exists() {
            fs::create_dir_all(folder)?;
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(folder, fs::Permissions::from_mode(0o755))?;
        }
        self.check_folder()?;
        crate::records::write_whole(path, bytes, 0o644)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        match fs::remove_file(path) {
            Ok(()) => crate::records::sync_parent(path),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }
    fn old_link(&self, unit: &str) -> PathBuf {
        self.units.join(format!("{unit}.d/developer-kit.conf"))
    }
    fn reader_absent(&self, unit: &str) -> bool {
        fs::symlink_metadata(self.old_link(unit)).is_err_and(|error| {
            matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            )
        })
    }
    /// Record systemd reload debt before removing obsolete shared wiring.
    pub fn needs_reconcile(&self) -> bool {
        READERS.iter().any(|unit| !self.reader_absent(unit))
    }
    /// Keep the existing Connect SDK choice and create no links. Preserve foreign wiring,
    /// and attempt every owned link even when a different reader conflicts.
    pub fn reconcile(&self) -> io::Result<()> {
        let mut failure = None;
        for unit in READERS {
            let path = self.old_link(unit);
            let result = match fs::symlink_metadata(&path) {
                Ok(meta)
                    if meta.is_symlink()
                        && fs::read_link(&path)
                            .is_ok_and(|target| target == Path::new(OLD_TARGET)) =>
                {
                    self.remove(&path)
                }
                Ok(_) => Err(io::Error::other(format!(
                    "{} is not the old shared kit link",
                    path.display()
                ))),
                // A foreign unit.d plain file cannot contain an old kit link.
                // Preserve it; the updater's unrelated exit-note path handles it.
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                    ) =>
                {
                    Ok(())
                }
                Err(error) => Err(error),
            };
            if let Err(error) = result {
                failure.get_or_insert(error);
            }
        }
        failure.map_or(Ok(()), Err)
    }
    // Removing the drop-in would restore the default (open) network door.
    fn disable(&self) -> io::Result<()> {
        self.write(&self.flag, OFF.as_bytes())
    }
    fn closed(&self) -> bool {
        matches!(self.enabled(), Ok(false))
            && self.flag.is_file()
            && self
                .flag
                .with_file_name("agent.conf")
                .symlink_metadata()
                .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    }
    /// A record that is invalid or names an unknown reader is read as both
    /// readers stopped: recovery restores Eyes and Tasks, rewrites the record
    /// and clears it on success, so it never refuses every later change.
    fn debt(&self) -> Result<Debt, String> {
        let bytes = match fs::read(&self.pending) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Debt::default()),
            Err(error) => return Err(error.to_string()),
        };
        Ok(serde_json::from_slice::<Debt>(&bytes)
            .ok()
            .filter(|debt| {
                debt.restore.len() <= RESTART.len()
                    && debt
                        .restore
                        .iter()
                        .all(|unit| RESTART.contains(&unit.as_str()))
            })
            .unwrap_or_else(|| Debt {
                restore: RESTART.map(str::to_owned).to_vec(),
            }))
    }
    fn keep_debt(&self, debt: &Debt) -> Result<(), String> {
        self.write(
            &self.pending,
            &serde_json::to_vec(debt).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())
    }
    /// The updater round's recovery of a pending change. When it fails, only
    /// the kit is closed (close_for_update); the change's error and that
    /// closure's result are returned for the round to log.
    pub fn recover_for_update(
        &self,
        run: &mut impl FnMut(&[&str]) -> Result<bool, String>,
    ) -> Result<(), (String, Result<(), String>)> {
        // change(false) restarts Control only once Off is committed, the agent removed and
        // reloaded, so Control runs closed if its last action here was a
        // restart that succeeded; a stop or a failed restart after it is not.
        let mut closed = false;
        let changed = self.change(false, &mut |args| {
            let result = run(args);
            match args {
                ["restart", CONTROL] => closed = result.is_ok(),
                ["stop", CONTROL] => closed = false,
                _ => {}
            }
            result
        });
        changed.map_err(|why| (why, self.close_for_update(closed, run)))
    }

    /// Best-effort closure after failed updater recovery, including failures
    /// before change() reaches its rollback. Keep the debt for a later retry;
    /// a broken optional reader must not prevent fetching a fixing build.
    /// Close only the kit, so no healthy part is left stopped round after
    /// round: record Off, remove the agent choice and stop Bridge. Control reads them only
    /// when it starts, and the disk state alone cannot confirm a running Control:
    /// a restart and stop that failed, or a cut before the reload, leave it
    /// holding them. Unless `closed` (restarted closed this round), it is
    /// reloaded and restarted without its network door, keeping its local
    /// product sockets, and stopped only when that cannot be confirmed, as
    /// change() rolls back. Eyes and Tasks are never stopped here.
    pub fn close_for_update(
        &self,
        closed: bool,
        run: &mut impl FnMut(&[&str]) -> Result<bool, String>,
    ) -> Result<(), String> {
        let agent = self.flag.with_file_name("agent.conf");
        let mut failures = Vec::new();
        if let Err(error) = self.disable() {
            failures.push(error.to_string());
        }
        if let Err(error) = self.remove(&agent) {
            failures.push(error.to_string());
        }
        if let Err(error) = run(&["stop", BRIDGE]) {
            failures.push(error);
        }
        if !closed {
            let result = match run(&["daemon-reload"]) {
                Ok(_) if self.closed() => run(&["restart", CONTROL]).map(|_| ()),
                Ok(_) => Err("kit closure was not confirmed".into()),
                Err(error) => Err(error),
            };
            if let Err(error) = result {
                failures.push(error);
                if let Err(error) = run(&["stop", CONTROL]) {
                    failures.push(error);
                }
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("; "))
        }
    }

    /// Called by root under the updater lock. Stop Bridge first, commit the
    /// flag, reload and restore readers, then start Bridge last. Failure closes
    /// the shared setting and retains durable recovery debt. The app and organiser
    /// CLI enter this same transition; neither has a separate override.
    pub fn change(
        &self,
        on: bool,
        run: &mut impl FnMut(&[&str]) -> Result<bool, String>,
    ) -> Result<(), String> {
        let was_on = self.enabled();
        let pending = self.pending.exists();
        if on {
            was_on.as_ref().map_err(ToString::to_string)?;
        }
        if on
            && was_on.as_ref().is_ok_and(|on| *on)
            && !pending
            && !self.needs_reconcile()
            && run(&["active", BRIDGE])?
        {
            return Ok(());
        }
        let change = was_on.unwrap_or(true)
            || on
            || pending
            || self.needs_reconcile()
            || self.flag.with_file_name("agent.conf").exists();
        let mut debt = self.debt()?;
        if !change {
            self.keep_debt(&debt)?;
            run(&["stop", BRIDGE]).map_err(|why| format!("kit closure must be retried: {why}"))?;
            return self
                .remove(&self.pending)
                .map_err(|error| error.to_string());
        }
        for unit in RESTART {
            if run(&["active", unit])? && !debt.restore.iter().any(|name| name == unit) {
                debt.restore.push(unit.to_owned());
            }
        }
        self.keep_debt(&debt)?;
        let apply = (|| {
            run(&["stop", BRIDGE])?;
            if on {
                self.reconcile().map_err(|error| error.to_string())?;
                self.write(&self.flag, ON.as_bytes())
                    .map_err(|error| error.to_string())?;
            } else {
                self.disable().map_err(|error| error.to_string())?;
                self.remove(&self.flag.with_file_name("agent.conf"))
                    .map_err(|error| error.to_string())?;
                self.reconcile().map_err(|error| error.to_string())?;
            }
            run(&["daemon-reload"])?;
            for unit in RESTART.into_iter().chain([CONTROL]) {
                run(&[debt.verb(unit), unit])?;
            }
            if on {
                run(&["restart", BRIDGE])?;
            }
            self.remove(&self.pending)
                .map_err(|error| error.to_string())
        })();
        if let Err(why) = apply {
            let mut failures = vec![why];
            if let Err(error) = self.disable() {
                failures.push(error.to_string());
            }
            if let Err(error) = self.remove(&self.flag.with_file_name("agent.conf")) {
                failures.push(error.to_string());
            }
            if let Err(error) = self.reconcile() {
                failures.push(error.to_string());
            }
            if let Err(error) = run(&["stop", BRIDGE]) {
                failures.push(error);
            }
            let reload = run(&["daemon-reload"]);
            if let Err(error) = &reload {
                failures.push(error.clone());
            }
            for unit in RESTART.into_iter().chain([CONTROL]) {
                let result = if reload.is_ok() && self.closed() && self.reader_absent(unit) {
                    run(&[debt.verb(unit), unit])
                } else {
                    Err("kit closure was not confirmed and reloaded".into())
                };
                if let Err(error) = result {
                    failures.push(error);
                    if let Err(error) = run(&["stop", unit]) {
                        failures.push(error);
                    }
                }
            }
            return Err(format!(
                "kit change was not applied; closure must be retried: {}",
                failures.join("; ")
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
