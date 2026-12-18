//! The first renamed switch holds both graphs behind one persistent condition.
//! The update lock spans this operation. A crash never releases the barrier.
//! Recovery supplies the same reviewed graph and sequence from its own journal.
use super::{
    boundary::{Boundary, VOICE},
    transaction,
};
use crate::{records, regular_file, world::Systemd};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

const INSTANCE: &str = "cannot prove product instances stopped";
const DIR: &str = "etc/systemd/system";
const MARK: &str = ".lampos-rename-fence";
pub(in crate::migration) const DROP: &str = "zzzz-lampos-rename-fence.conf";
const TEXT: &[u8] = b"[Unit]\nConditionPathExists=!/etc/systemd/system/.lampos-rename-fence\n";

/// Both canonical names of every installed product writer and trigger, including
/// optional units. Templates also need their running instances enumerated.
pub struct Fence {
    pub(super) sequence: u64,
    pub(super) root: PathBuf,
    units: BTreeSet<String>,
    aliases: BTreeMap<String, String>,
    marker: Vec<u8>,
}

fn safe(name: &str) -> bool {
    let Some((stem, kind)) = name.rsplit_once('.') else {
        return false;
    };
    matches!(kind, "target" | "service" | "socket" | "path" | "timer")
        && (stem == "lampos"
            || stem == "pai"
            || ["lamp-", "lampos-", "pai-"]
                .iter()
                .any(|p| stem.starts_with(p)))
        && !["lamp-update", "lampos-update", "pai-update"]
            .iter()
            .any(|p| stem.starts_with(p))
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"@._-".contains(&b))
        && !name.contains("..")
}

fn exists(path: &Path, bytes: &[u8]) -> Result<bool, String> {
    match regular_file::read(path, bytes.len() as u64) {
        Ok(found) if found == bytes => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        _ => Err("unexpected migration barrier file".into()),
    }
}

fn directory(path: &Path) -> Result<(), String> {
    if !fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) {
        return Err("invalid migration barrier directory".into());
    }
    Ok(())
}

impl Fence {
    pub fn new(
        root: &Path,
        sequence: u64,
        aliases: &BTreeMap<String, String>,
    ) -> Result<Self, String> {
        if sequence == 0 || !root.is_absolute() || aliases.is_empty() {
            return Err("missing migration graph".into());
        }
        let mut units = BTreeSet::new();
        for (old, new) in aliases {
            let expected = if old == "lampos.target" {
                "pai.target".into()
            } else {
                let suffix = old
                    .strip_prefix("lamp-")
                    .or_else(|| old.strip_prefix("lampos-"))
                    .ok_or("invalid legacy unit")?;
                format!("pai-{suffix}")
            };
            if !safe(old)
                || !safe(new)
                || *new != expected
                || !units.insert(old.clone())
                || !units.insert(new.clone())
            {
                return Err("invalid migration pair".into());
            }
        }
        // Harness at boot: the product account's own manager runs Harness
        // and the agents it launched, writers in the stores being moved.
        // Held under the same condition; its uid is the same in both layouts.
        if let Some(manager) = super::host::harness_boot::manager_unit(root)? {
            units.insert(manager);
        }
        let marker =
            serde_json::to_vec(&(sequence, aliases)).map_err(|_| "invalid migration graph")?;
        Ok(Self {
            sequence,
            root: root.to_owned(),
            units,
            aliases: aliases.clone(),
            marker,
        })
    }

    // The updater can add a gateway or the start helper after Kept.
    // Stop these writers even if the old product had no such service.
    pub(super) fn include_generated(&mut self) {
        self.units
            .extend(super::host::late::UNITS.map(String::from));
    }

    /// Whether this fence stops `unit`, one of the system's manager as a
    /// process's cgroup names it: one of its units, or a running instance
    /// of one of its templates.
    pub(super) fn stops(&self, unit: &str) -> bool {
        self.units.contains(unit)
            || unit
                .strip_suffix(".service")
                .and_then(|name| name.split_once('@'))
                .is_some_and(|(stem, instance)| {
                    !instance.is_empty() && self.units.contains(&format!("{stem}@.service"))
                })
    }

    pub(super) fn dropin_dirs(&self) -> impl Iterator<Item = String> + '_ {
        self.units.iter().map(|unit| format!("/{DIR}/{unit}.d"))
    }

    fn dir(&self) -> Result<PathBuf, String> {
        let mut path = self.root.clone();
        for part in DIR.split('/') {
            path.push(part);
            directory(&path)?;
        }
        Ok(path)
    }

    pub(super) fn released(&self) -> Result<bool, String> {
        Ok(!exists(&self.dir()?.join(MARK), &self.marker)?)
    }

    pub(super) fn armed(&self) -> Result<PathBuf, String> {
        let dir = self.dir()?;
        if !exists(&dir.join(MARK), &self.marker)? {
            return Err("unit migration requires its barrier".into());
        }
        for unit in &self.units {
            let folder = dir.join(format!("{unit}.d"));
            directory(&folder)?;
            if !exists(&folder.join(DROP), TEXT)? {
                return Err("unit migration condition missing".into());
            }
        }
        Ok(dir)
    }

    // Missing drop-ins can be completed after a cut. Never overwrite a local override.
    fn install(&self) -> Result<(), String> {
        let dir = self.dir()?;
        let mark = dir.join(MARK);
        let armed = exists(&mark, &self.marker)?;
        for unit in &self.units {
            let folder = dir.join(format!("{unit}.d"));
            match records::create_folder(&folder, 0o755) {
                Ok(()) => {
                    records::sync_folder(&dir).map_err(|_| "cannot persist barrier folder")?
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => directory(&folder)?,
                Err(_) => return Err("cannot create barrier folder".into()),
            }
            let path = folder.join(DROP);
            if !exists(&path, TEXT)? {
                if armed {
                    return Err("armed barrier lost a condition".into());
                }
                records::write_whole(&path, TEXT, 0o644)
                    .map_err(|_| "cannot write barrier condition")?;
            }
        }
        if !armed {
            records::write_whole(&mark, &self.marker, 0o600).map_err(|_| "cannot arm barrier")?;
        }
        Ok(())
    }

    #[cfg(test)]
    fn hold(&self, manager: &mut dyn Systemd) -> Result<(), String> {
        self.stop_both(manager, false, None)
    }

    pub(super) fn rearm(&self, manager: &mut dyn Systemd) -> Result<(), String> {
        self.stop_both(manager, true, None)
    }

    fn stop_both(
        &self,
        manager: &mut dyn Systemd,
        restoring: bool,
        boundary: Option<&mut Boundary<'_>>,
    ) -> Result<(), String> {
        self.install()?;
        manager.reload()?;
        // Stopping lampos.target also stops Voice through PartOf. Check
        // before *any* stop, then stop Voice immediately under the barrier
        // so socket, app and service shutdown cannot consume the quiet gap.
        let stop_voice = boundary.is_some();
        if let Some(boundary) = boundary {
            boundary.confirm(manager)?;
            manager.stop(VOICE)?;
        }
        let concrete: Vec<_> = self
            .units
            .iter()
            .filter(|u| !u.contains("@."))
            .cloned()
            .collect();
        let trigger = |unit: &String| !unit.ends_with(".service");
        for unit in concrete.iter().filter(|u| trigger(u)) {
            manager.stop(unit)?;
        }
        let instances = self.instances(manager)?;
        for (unit, running) in &instances {
            if *running {
                manager.stop(unit).map_err(|_| INSTANCE)?;
            }
        }
        for unit in concrete
            .iter()
            .filter(|u| !(trigger(u) || stop_voice && u.as_str() == VOICE))
        {
            manager.stop(unit)?;
        }
        for unit in instances.keys() {
            if !manager.instance_stopped(unit) {
                return Err(INSTANCE.into());
            }
        }
        if restoring {
            // A combined show can collapse two names to one Id. Request each
            // separately and accept only the exact reviewed alias on disk.
            let dir = self.armed()?;
            let mut failed = Vec::new();
            for unit in &concrete {
                let states = manager.states(std::slice::from_ref(unit))?;
                let [state] = states.as_slice() else {
                    return Err("incomplete restore stop evidence".into());
                };
                let expected = match fs::read_link(dir.join(unit)) {
                    Ok(target) => self
                        .aliases
                        .get(unit)
                        .filter(|name| target == Path::new(name.as_str()))
                        .ok_or("unexpected restore alias")?,
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::InvalidInput | io::ErrorKind::NotFound
                        ) =>
                    {
                        unit
                    }
                    Err(_) => return Err("cannot inspect restore alias".into()),
                };
                if (&state.unit != expected && &state.unit != unit)
                    || state.pid != 0
                    || !matches!(state.active.as_str(), "inactive" | "failed")
                    || state.sub == "auto-restart"
                {
                    return Err("restore writer or trigger not stopped".into());
                }
                // systemd keeps a failed unit in memory even after its file
                // disappears. Only reset a published candidate by its own Id.
                if state.active == "failed"
                    && &state.unit == unit
                    && self.aliases.values().any(|name| name == unit)
                    && fs::symlink_metadata(dir.join(unit)).is_ok_and(|m| m.is_file())
                {
                    failed.push(unit);
                }
            }
            self.check_instances(manager)?;
            for unit in failed {
                manager
                    .reset_failed(unit)
                    .map_err(|_| "cannot clear stopped candidate failure")?;
                let states = manager.states(std::slice::from_ref(unit))?;
                if !matches!(states.as_slice(), [s] if &s.unit == unit && s.pid == 0
                    && s.active == "inactive" && s.sub != "auto-restart")
                {
                    return Err("candidate did not settle after failure reset".into());
                }
            }
            return Ok(());
        }
        let mut missing: BTreeSet<_> = concrete.iter().collect();
        for state in manager.states(&concrete)? {
            if !missing.remove(&state.unit)
                || state.pid != 0
                || !matches!(state.active.as_str(), "inactive" | "failed")
                || state.sub == "auto-restart"
            {
                return Err("product writer or trigger not stopped".into());
            }
        }
        if !missing.is_empty() {
            return Err("incomplete product stop evidence".into());
        }
        self.check_instances(manager)
    }

    // Never send a pattern to systemctl. An accepted socket request may
    // have become a service just before the trigger stopped. Match the
    // canonical ID against both sides, also when reversing through aliases.
    fn instances(&self, manager: &mut dyn Systemd) -> Result<BTreeMap<String, bool>, String> {
        let mut instances = BTreeMap::new();
        if !self.units.iter().any(|u| u.ends_with("@.service")) {
            return Ok(instances);
        }
        let list = manager.service_inventory().map_err(|_| INSTANCE)?;
        if list.trim().is_empty() {
            return Err(INSTANCE.into());
        }
        for line in list.lines() {
            let mut fields = line.split_ascii_whitespace();
            let (Some(id), Some(_load), Some(active), Some(sub)) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                return Err(INSTANCE.into());
            };
            let name = id.strip_suffix(".service").ok_or(INSTANCE)?;
            let Some((stem, instance)) = name.split_once('@') else {
                continue;
            };
            if !["lamp-", "lampos-", "pai-"]
                .iter()
                .any(|prefix| stem.starts_with(prefix))
            {
                continue;
            }
            let running = !matches!((active, sub), ("inactive", "dead") | ("failed", "failed"));
            if !self.units.contains(&format!("{stem}@.service")) {
                // Unknown product templates are never authorized stop targets.
                if running {
                    return Err(INSTANCE.into());
                }
                continue;
            }
            if instance.is_empty()
                || id.len() > 255
                || !instance
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"@._-:\\".contains(&b))
                || instances.insert(id.to_owned(), running).is_some()
            {
                return Err(INSTANCE.into());
            }
        }
        Ok(instances)
    }

    fn check_instances(&self, manager: &mut dyn Systemd) -> Result<(), String> {
        // A new active or transitioning instance is a failed fence, never
        // another stop loop. The caller may retry under the persistent mark.
        for (id, running) in self.instances(manager)? {
            if running || !manager.instance_stopped(&id) {
                return Err(INSTANCE.into());
            }
        }
        Ok(())
    }

    pub fn prepare(&self, reserve: u64, manager: &mut dyn Systemd) -> Result<(), String> {
        self.prepare_with(reserve, manager, None)
    }

    pub(super) fn prepare_with(
        &self,
        reserve: u64,
        manager: &mut dyn Systemd,
        boundary: Option<&mut Boundary<'_>>,
    ) -> Result<(), String> {
        self.stop_both(manager, false, boundary)?;
        transaction::prepare(&self.root, self.sequence, reserve)
    }

    /// A failed stop, space check or inventory scan can leave a barrier
    /// without a data receipt. Only the original graph may be resumed here.
    pub fn cancel_before_copy(&self, manager: &mut dyn Systemd) -> Result<(), String> {
        transaction::before_copy(&self.root, self.sequence)?;
        self.release(manager)
    }

    pub(super) fn require_accounts(&self) -> Result<(), String> {
        transaction::require_accounts(&self.root, self.sequence)
    }

    pub(super) fn switch_accounts(&self) -> Result<(), String> {
        if !exists(&self.dir()?.join(MARK), &self.marker)? {
            return Err("missing account barrier".into());
        }
        transaction::accounts(&self.root, self.sequence, true, true)
    }

    pub(super) fn pin_graph(&self, hash: String) -> Result<(), String> {
        transaction::pin_graph(&self.root, self.sequence, hash)
    }

    pub(super) fn reversed(&self) -> Result<(), String> {
        transaction::completed(&self.root, self.sequence, false)
    }

    pub(super) fn check_direction(&self, forward: bool) -> Result<Option<String>, String> {
        transaction::check_direction(&self.root, self.sequence, forward)
    }

    /// The outer journal must first make the selected graph bootable.
    /// Finish the durable data decision before removing any condition.
    pub fn finish(&self, forward: bool, manager: &mut dyn Systemd) -> Result<(), String> {
        self.finish_with(forward, manager, || Ok(()))
    }

    pub(super) fn finish_with(
        &self,
        forward: bool,
        manager: &mut dyn Systemd,
        after_commit: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let dir = self.dir()?;
        let mark = dir.join(MARK);
        let armed = exists(&mark, &self.marker)?;
        let sequence = self.sequence;
        if !armed {
            transaction::completed(&self.root, sequence, forward)?;
        } else {
            if forward {
                transaction::commit(&self.root, sequence)?;
            } else {
                transaction::put_back(&self.root, sequence)?;
                transaction::retire::withdrawn(&self.root, sequence)?;
            }
            after_commit()?;
        }
        self.release(manager)
    }

    pub(super) fn release(&self, manager: &mut dyn Systemd) -> Result<(), String> {
        let dir = self.dir()?;
        let mark = dir.join(MARK);
        if exists(&mark, &self.marker)? {
            fs::remove_file(&mark)
                .and_then(|()| records::sync_folder(&dir))
                .map_err(|_| "cannot release barrier")?;
        }
        for unit in &self.units {
            let folder = dir.join(format!("{unit}.d"));
            if fs::symlink_metadata(&folder).is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
                continue;
            }
            directory(&folder)?;
            let path = folder.join(DROP);
            if exists(&path, TEXT)? {
                fs::remove_file(&path)
                    .and_then(|()| records::sync_folder(&folder))
                    .map_err(|_| "cannot withdraw condition")?;
            }
        }
        manager.reload()
    }
}

#[cfg(test)]
pub(super) mod tests {
    mod turn;
    use super::*;
    use crate::judge::UnitState;
    #[derive(Default)]
    pub(crate) struct Manager {
        started: Vec<String>,
        pub(crate) stops: Vec<String>,
        failed: BTreeSet<String>,
        resets: Vec<String>,
        inventories: std::collections::VecDeque<String>,
        inspected: Vec<String>,
        pub(crate) restarts: Vec<String>,
        pub(crate) fail_restart: bool,
        pub(crate) fault: u8,
        // Units whose blocking start fails, like a Body without its
        // controller. Queued starts are recorded only when Some.
        pub(crate) broken: BTreeSet<String>,
        pub(crate) queued: Option<Vec<String>>,
    }
    impl Systemd for Manager {
        fn service_inventory(&mut self) -> Result<String, String> {
            if self.fault == 9 {
                return Err("private".into());
            }
            Ok(self
                .inventories
                .pop_front()
                .unwrap_or_else(|| "init.service loaded active running".into()))
        }
        fn instance_stopped(&mut self, unit: &str) -> bool {
            self.inspected.push(unit.to_owned());
            self.fault != 10
        }
        fn self_recovery_ready(&mut self) -> Result<(), String> {
            unreachable!()
        }
        fn restart(&mut self, unit: &str) -> Result<(), String> {
            self.restarts.push(unit.to_owned());
            if self.fail_restart {
                return Err("restart failed".into());
            }
            Ok(())
        }
        fn last_line(&mut self, _: &str) -> Option<String> {
            None
        }
        fn reload(&mut self) -> Result<(), String> {
            if self.fault == 1 {
                Err("reload".into())
            } else {
                Ok(())
            }
        }
        fn start_unit(&mut self, unit: &str) -> Result<(), String> {
            if self.broken.contains(unit) {
                self.failed.insert(unit.into());
                return Err(format!("{unit} failed to start"));
            }
            self.started.push(unit.into());
            Ok(())
        }
        fn start_added(&mut self, unit: &str) -> Result<(), String> {
            let queued = self.queued.as_mut().ok_or("no queued starts here")?;
            queued.push(unit.into());
            if !self.broken.contains(unit) {
                self.started.push(unit.into());
            }
            Ok(())
        }
        fn reset_failed(&mut self, unit: &str) -> Result<(), String> {
            self.resets.push(unit.into());
            if self.fault == 12 {
                return Err("refused".into());
            }
            if self.fault != 13 {
                self.failed.remove(unit);
            }
            Ok(())
        }
        fn stop(&mut self, unit: &str) -> Result<(), String> {
            self.started.retain(|name| name != unit);
            self.stops.push(unit.into());
            if self.fault == 11 && unit.contains('@') {
                return Err(unit.into());
            }
            if self.fault == 2 {
                Err("stop".into())
            } else {
                Ok(())
            }
        }
        fn states(&mut self, names: &[String]) -> Result<Vec<UnitState>, String> {
            let mut states: Vec<_> = names
                .iter()
                .map(|unit| UnitState {
                    unit: unit.clone(),
                    pid: if self.started.contains(unit) { 42 } else { 0 },
                    sub: if self.started.contains(unit) {
                        "running"
                    } else if self.failed.contains(unit) {
                        "failed"
                    } else {
                        "dead"
                    }
                    .into(),
                    active: if self.failed.contains(unit) {
                        "failed"
                    } else if self.started.contains(unit) {
                        "active"
                    } else {
                        "inactive"
                    }
                    .into(),
                    ..Default::default()
                })
                .collect();
            match self.fault {
                14 => {
                    if let Some(row) = states
                        .iter_mut()
                        .find(|s| s.unit == "lamp-voice.service" && s.pid > 1)
                    {
                        row.active = "activating".into();
                        row.sub = "auto-restart".into();
                        row.pid = 0;
                        self.fault = 0;
                    }
                }
                3 => states.clear(),
                4 => states[0].pid = 12,
                5 => states[0].active = "deactivating".into(),
                6 => states[0].sub = "auto-restart".into(),
                7 if states[0].unit == "lamp-voice.service" => {
                    states[0].unit = "pai-voice.service".into()
                }
                8 if states[0].unit == "lamp-voice.service" => {
                    states[0].unit = "pai-control.service".into()
                }
                _ => {}
            }
            Ok(states)
        }
    }
    fn fixture() -> (tempfile::TempDir, Fence) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for path in [DIR, "var/lib/lampos-update", "var/lib/lampos-control"] {
            fs::create_dir_all(root.join(path)).unwrap();
        }
        let pairs = BTreeMap::from([
            ("lamp-control.service".into(), "pai-control.service".into()),
            ("lamp-control.socket".into(), "pai-control.socket".into()),
        ]);
        (tmp, Fence::new(&root, 17, &pairs).unwrap())
    }
    pub(in crate::migration) fn assert_no_stop_after_voice_loss(
        manager: &mut Manager,
        boundary: &mut Boundary<'_>,
        failed: bool,
    ) {
        let (_tmp, fence) = templates();
        manager.started.clear();
        if failed {
            manager.failed.insert(VOICE.into());
        }
        let result = fence.prepare_with(0, manager, Some(boundary));
        assert!(manager.stops.is_empty(), "{:?}", manager.stops);
        assert_eq!(
            result.unwrap_err(),
            "legacy Voice disappeared after microphone wait"
        );
        fence.cancel_before_copy(manager).unwrap();
    }

    fn templates() -> (tempfile::TempDir, Fence) {
        let (tmp, job) = fixture();
        let mut pairs = job.aliases;
        for name in ["app", "skills-manage"] {
            pairs.insert(
                format!("lamp-{name}@.service"),
                format!("pai-{name}@.service"),
            );
        }
        (tmp, Fence::new(&job.root, 17, &pairs).unwrap())
    }

    #[test]
    fn harness_at_boot_holds_the_accounts_own_manager_and_keeps_its_home() {
        let (tmp, plain) = fixture();
        let root = tmp.path().canonicalize().unwrap();
        assert!(!plain.units.iter().any(|u| u.starts_with("user@")));
        // 21233's harness_at_boot_with: lingering account, HOME drop-in.
        fs::create_dir_all(root.join("etc")).unwrap();
        fs::write(
            root.join("etc/passwd"),
            "root:x:0:0::/root:/bin/sh\nlampos:x:996:996::/nonexistent:/usr/sbin/nologin\n",
        )
        .unwrap();
        let home = root.join(DIR).join("user@996.service.d/lamp-home.conf");
        fs::create_dir_all(home.parent().unwrap()).unwrap();
        fs::write(&home, "[Service]\nEnvironment=HOME=/var/lib/lampos-tasks\n").unwrap();
        fs::create_dir_all(root.join("var/lib/systemd/linger")).unwrap();
        fs::write(root.join("var/lib/systemd/linger/lampos"), "").unwrap();
        let job = Fence::new(&root, 17, &plain.aliases).unwrap();
        let unit = "user@996.service";
        assert!(job.units.contains(unit));
        let mut m = Manager::default();
        m.started.push(unit.into());
        job.hold(&mut m).unwrap();
        assert!(m.stops.iter().any(|s| s == unit));
        assert!(
            job.armed()
                .unwrap()
                .join("user@996.service.d")
                .join(DROP)
                .is_file()
        );
        // Renamed account, same uid: the same fence after a cut.
        fs::write(
            root.join("etc/passwd"),
            "root:x:0:0::/root:/bin/sh\npai:x:996:996::/nonexistent:/usr/sbin/nologin\n",
        )
        .unwrap();
        fs::rename(
            root.join("var/lib/systemd/linger/lampos"),
            root.join("var/lib/systemd/linger/pai"),
        )
        .unwrap();
        let again = Fence::new(&root, 17, &plain.aliases).unwrap();
        assert_eq!(again.units, job.units);
        again.armed().unwrap();
        again.release(&mut m).unwrap();
        assert!(!home.with_file_name(DROP).exists());
        assert_eq!(
            fs::read_to_string(&home).unwrap(),
            "[Service]\nEnvironment=HOME=/var/lib/lampos-tasks\n"
        );
    }

    #[test]
    fn reversal_clears_only_stopped_published_candidate_failures() {
        let (_tmp, job) = fixture();
        let candidate = "pai-control.service";
        let legacy = "lamp-control.service";
        let absent = "pai-control.socket";
        let mut m = Manager::default();
        m.failed
            .extend([legacy, candidate, absent].map(String::from));
        job.hold(&mut m).unwrap();
        job.rearm(&mut m).unwrap();
        assert!(m.resets.is_empty());
        fs::write(job.armed().unwrap().join(candidate), "unit").unwrap();
        for fault in [12, 13] {
            m.fault = fault;
            assert!(job.rearm(&mut m).is_err());
            job.armed().unwrap();
        }
        m.fault = 0;
        job.rearm(&mut m).unwrap();
        job.rearm(&mut m).unwrap();
        assert_eq!(m.resets, [candidate; 3]);
        assert_eq!(m.failed, BTreeSet::from([legacy.into(), absent.into()]));
    }

    #[test]
    fn both_directions_stop_exact_instances_after_triggers() {
        let (_tmp, job) = templates();
        let app = "lamp-app@private.service";
        let skill = r"pai-skills-manage@2-foo\x2dbar:42.service";
        let other = "other@private.service loaded active running";
        for restoring in [false, true] {
            let mut m = Manager::default();
            m.inventories.push_back(format!(
                "{app} loaded active running\n{skill} loaded activating start\n{other}\npai-app@exit.service loaded deactivating stop"
            ));
            m.inventories
                .push_back(format!("{other}\n{app} loaded inactive dead"));
            job.stop_both(&mut m, restoring, None).unwrap();
            assert!(m.stops[..2].iter().all(|name| name.ends_with(".socket")));
            assert_eq!(&m.stops[2..5], &[app, "pai-app@exit.service", skill]);
            assert_eq!(m.stops.len(), 7);
            assert_eq!(m.inspected.len(), 4);
            assert!(m.inventories.is_empty());
        }
    }

    #[test]
    fn lost_instance_evidence_blocks_copy_and_reversal_without_disclosing_ids() {
        let (_tmp, job) = templates();
        let app = "lamp-app@private.service loaded reloading reload";
        let empty = "init.service loaded active running";
        for (fault, first, last) in [
            (9, app, empty),
            (10, app, empty),
            (11, app, empty),
            (0, empty, app),
            (0, app, app),
            (0, "", empty),
            (0, app, ""),
            (0, "lamp-app@private.service loaded", empty),
            (0, "lamp-app@*.service loaded active running", empty),
            (
                0,
                "pai-unreviewed@private.service loaded active running",
                empty,
            ),
        ] {
            for restoring in [false, true] {
                let mut m = Manager {
                    fault,
                    ..Default::default()
                };
                m.inventories.extend([first.to_owned(), last.to_owned()]);
                let result = if restoring {
                    job.rearm(&mut m)
                } else {
                    job.prepare(0, &mut m)
                };
                assert_eq!(result.unwrap_err(), INSTANCE);
                job.armed().unwrap();
                assert!(!job.root.join("var/lib/pai-control").exists());
                assert!(
                    !m.stops
                        .iter()
                        .any(|name| name.contains('*') || name.contains("unreviewed"))
                );
            }
        }
    }

    #[test]
    fn a_cut_or_incomplete_stop_evidence_keeps_both_graphs_fenced() {
        for fault in 1..=6 {
            let (_dir, job) = fixture();
            let mut m = Manager {
                fault,
                ..Default::default()
            };
            assert!(job.prepare(0, &mut m).is_err());
            assert!(job.dir().unwrap().join(MARK).exists());
            for name in &job.units {
                assert_eq!(
                    fs::read(job.dir().unwrap().join(format!("{name}.d/{DROP}"))).unwrap(),
                    TEXT
                );
            }
            assert!(!job.root.join("var/lib/pai-control").exists());
            m = Manager::default();
            job.prepare(0, &mut m).unwrap();
            assert!(m.stops[..2].iter().all(|u| u.ends_with(".socket")));
            let forward = fault % 2 == 0;
            job.finish(forward, &mut m).unwrap();
            job.finish(forward, &mut m).unwrap();
            assert!(job.finish(!forward, &mut m).is_err());
            assert!(!job.dir().unwrap().join(MARK).exists());
            assert_eq!(job.root.join("var/lib/pai-control").exists(), forward);
        }
    }
    #[test]
    fn cancellation_before_the_first_copy_cannot_bypass_rollback() {
        let (_dir, job) = fixture();
        let mut m = Manager {
            fault: 2,
            ..Default::default()
        };
        assert!(job.prepare(0, &mut m).is_err());
        m.fault = 0;
        job.cancel_before_copy(&mut m).unwrap();
        job.cancel_before_copy(&mut m).unwrap();
        assert!(!job.dir().unwrap().join(MARK).exists());
        job.prepare(0, &mut m).unwrap();
        assert!(job.cancel_before_copy(&mut m).is_err());
        assert!(job.dir().unwrap().join(MARK).exists());
        job.finish(false, &mut m).unwrap();
    }

    #[test]
    fn legacy_reset_cannot_inherit_a_withdrawn_copy_or_private_receipt() {
        let (_dir, job) = fixture();
        let mut manager = Manager::default();
        let original = job.root.join("var/lib/lampos-control/secret");
        fs::write(&original, b"owner").unwrap();
        job.prepare(0, &mut manager).unwrap();
        let scratch = job.root.join("var/lib/.pai-rename-17");
        fs::create_dir(&scratch).unwrap();
        let unexpected = scratch.join("unsafe");
        std::os::unix::fs::symlink(&original, &unexpected).unwrap();
        assert!(job.finish(false, &mut manager).is_err());
        assert!(job.dir().unwrap().join(MARK).exists());
        fs::remove_file(unexpected).unwrap();
        fs::remove_dir(&scratch).unwrap();
        job.finish(false, &mut manager).unwrap();
        assert!(!scratch.exists());
        assert_eq!(fs::read(&original).unwrap(), b"owner");
        let receipt: serde_json::Value = serde_json::from_slice(
            &fs::read(job.root.join("var/lib/lampos-update/rename-data.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(receipt["items"], serde_json::json!([]));
        assert_eq!(receipt["secret"], serde_json::json!(vec![0; 32]));
        assert_eq!(receipt["people"]["scopes"], serde_json::json!({}));
        fs::remove_file(original).unwrap();
        job.finish(false, &mut manager).unwrap();
        assert!(job.finish(true, &mut manager).is_err());
        job.prepare(0, &mut manager).unwrap();
        job.finish(true, &mut manager).unwrap();
    }

    #[test]
    fn updater_units_and_local_overrides_are_never_touched() {
        let (_dir, job) = fixture();
        for stem in ["update", "update-back", "update-writer", "../other"] {
            let aliases = BTreeMap::from([(
                format!("lamp-{stem}.service"),
                format!("pai-{stem}.service"),
            )]);
            assert!(Fence::new(&job.root, 17, &aliases).is_err());
        }
        let dir = job.dir().unwrap().join("lamp-control.service.d");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join(DROP), b"local").unwrap();
        assert!(job.hold(&mut Manager::default()).is_err());
        assert_eq!(fs::read(dir.join(DROP)).unwrap(), b"local");
    }
}
