//! Replay activation intent, including enabled units that failed before the switch.
use crate::{judge::UnitState, migration::host::health, world::Systemd};
use std::{collections::BTreeSet, fs, io, path::Path};

// Both directions start the product target. The new product must also
// publish fresh health without waking a previously dormant service.
pub(super) fn admit(manager: &mut dyn Systemd) -> Result<(), String> {
    let names = ["lampos.target", "pai.target", "lamp-health.service"].map(String::from);
    let live = active(&names, manager.states(&names)?)?;
    if live != BTreeSet::from([names[0].clone(), names[2].clone()]) {
        return Err("need active legacy target and health with candidate target inactive".into());
    }
    Ok(())
}

pub(super) fn legacy_only(manager: &mut dyn Systemd) -> Result<(), String> {
    let targets = ["lampos.target".to_owned(), "pai.target".to_owned()];
    let live = active(&targets, manager.states(&targets)?)?;
    if live != BTreeSet::from([targets[0].clone()]) {
        return Err("expected only the legacy target active".into());
    }
    Ok(())
}

fn active(names: &[String], states: Vec<UnitState>) -> Result<BTreeSet<String>, String> {
    let mut result = BTreeSet::new();
    for name in names {
        let mut found = states.iter().filter(|s| s.unit == *name);
        let s = found
            .next()
            .ok_or_else(|| format!("missing activation state for {name}"))?;
        if found.next().is_some() || !matches!(s.active.as_str(), "active" | "inactive") {
            return Err(format!("unsettled activation state for {name}"));
        }
        if s.active == "active" {
            result.insert(name.clone());
        }
    }
    Ok(result)
}

#[cfg(test)]
pub(super) fn capture(
    units: &BTreeSet<String>,
    manager: &mut dyn Systemd,
) -> Result<BTreeSet<String>, String> {
    let names: Vec<_> = units.iter().cloned().collect();
    if names.is_empty() {
        return Ok(BTreeSet::new());
    }
    active(&names, manager.states(&names)?)
}

fn plan(
    units: &BTreeSet<String>,
    running: &BTreeSet<String>,
    forward: bool,
) -> Result<Vec<String>, String> {
    if !running.is_subset(units) {
        return Err("activation receipt contains unknown units".into());
    }
    let mut units = Vec::new();
    for old in running {
        let suffix = old
            .strip_prefix("lamp-")
            .or_else(|| old.strip_prefix("lampos-"))
            .ok_or("unexpected activation name")?;
        units.push(if forward {
            format!("pai-{suffix}")
        } else {
            old.clone()
        });
    }
    units.push(
        if forward {
            "pai.target"
        } else {
            "lampos.target"
        }
        .to_owned(),
    );
    // Sockets (and the start folder) before what they serve; timers last,
    // after the services they look at. A timer with `Persistent=true` that
    // missed its hour while the stores moved fires as soon as it starts:
    // first, it ran lamp-records before the old voice it checks had started
    // (fifth, Alex's return, #9961 c7861131500: "manager did not provide a
    // valid invocation ID").
    units.sort_by_key(|name| {
        if name.ends_with(".timer") {
            3
        } else if name.ends_with("skill-start-dir.service")
            || !name.ends_with(".service") && !name.ends_with(".target")
        {
            0
        } else if name.ends_with(".target") {
            1
        } else {
            2
        }
    });
    Ok(units)
}

// A target starts its wants even when their conditions changed since
// capture. Keep dormant units in the graph, but make them skip this start.
// A reboot discards /run. A same-boot reversal also withdraws exact files
// left by an interrupted forward start. Never edit the enablement links.
fn condition(root: &Path, name: &str, install: bool) -> Result<(), String> {
    const BAD: &str = "cannot secure dormant unit condition";
    if !name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
    {
        return Err(BAD.into());
    }
    let dir = format!("{name}.d");
    let drop = "zzzz-lampos-migration-idle.conf";
    let folder = root.join("run/systemd/system").join(&dir);
    let path = folder.join(drop);
    let text = format!("[Unit]\nConditionPathExists=!/run/systemd/system/{dir}/{drop}\n");
    if install {
        if !super::absent(&root.join("etc/systemd/system").join(&dir).join(drop)) {
            return Err(BAD.into());
        }
        match crate::records::create_folder(&folder, 0o755) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(_) => return Err(BAD.into()),
        }
    }
    match crate::regular_file::read(&path, 512) {
        Ok(bytes) if bytes == text.as_bytes() => {
            if !install {
                fs::remove_file(&path).map_err(|_| BAD)?;
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if install {
                crate::records::write_whole(&path, text.as_bytes(), 0o644).map_err(|_| BAD)?;
            }
        }
        _ => return Err(BAD.into()),
    }
    Ok(())
}

/// The product account's own manager, again as a boot starts it: only
/// when Harness at boot lingers under the account's current name. The
/// fence held it with the product writers ([`crate::migration::host::harness_boot`]).
pub(super) fn harness_manager(root: &Path, manager: &mut dyn Systemd) -> Result<(), String> {
    if let Some(unit) = crate::migration::host::harness_boot::lingering_manager(root)? {
        manager.reload()?;
        manager.start_added(&unit)?;
    }
    Ok(())
}

#[cfg(test)]
fn start(
    root: &Path,
    units: &BTreeSet<String>,
    running: &BTreeSet<String>,
    forward: bool,
    manager: &mut dyn Systemd,
) -> Result<(), String> {
    replay(root, units, running, None, forward, manager)
}

pub(super) fn replay(
    root: &Path,
    units: &BTreeSet<String>,
    running: &BTreeSet<String>,
    required: Option<&BTreeSet<String>>,
    forward: bool,
    manager: &mut dyn Systemd,
) -> Result<(), String> {
    let names = plan(units, running, forward)?;
    let required = required
        .map(|live| live.intersection(running).cloned().collect())
        .unwrap_or_else(|| running.clone());
    let required = plan(units, &required, forward)?;
    let idle: BTreeSet<_> = units.difference(running).cloned().collect();
    if idle.is_empty() {
        return activate(&names, &required, forward, manager);
    }
    let inactive = |direction| -> Result<Vec<String>, String> {
        let mut list = plan(units, &idle, direction)?;
        list.retain(|name| !name.ends_with(".target"));
        Ok(list)
    };
    let dormant = inactive(forward)?;
    let result = (|| {
        for name in &dormant {
            condition(root, name, true)?;
        }
        manager.reload()?;
        activate(&names, &required, forward, manager)
    })();
    let mut cleanup = Ok(());
    for name in dormant.iter().chain(&inactive(!forward)?) {
        if let Err(why) = condition(root, name, false) {
            cleanup = Err(why);
        }
    }
    manager.reload()?;
    cleanup?;
    result?;
    if !active(&dormant, manager.states(&dormant)?)?.is_empty() {
        return Err("dormant unit unexpectedly started".into());
    }
    Ok(())
}

fn activate(
    names: &[String],
    required: &[String],
    forward: bool,
    manager: &mut dyn Systemd,
) -> Result<(), String> {
    // Forward, the new OS has started: the move is kept whatever a unit
    // does (the owner's ruling, #9961). Every unit is queued in the same
    // order, none waited for, and a failure said.
    let required: &[String] = if forward { &[] } else { required };
    let mut failure = None;
    for name in names {
        // Queue already degraded jobs without waiting for a restart loop.
        let result = if required.contains(name) {
            manager.start_unit(name)
        } else {
            manager.start_added(name)
        };
        if let Err(why) = result {
            if forward {
                health::kept(name, &why);
                continue;
            }
            // Even a broken auxiliary service must not strand the old target.
            failure.get_or_insert(why);
        }
    }
    if let Some(why) = failure {
        return Err(why);
    }
    // Queued jobs do not participate in the live-unit check.
    // A legacy worker can still be activating after the target starts,
    // including during systemd's RestartSec delay. Never count it as live.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let live = loop {
        let rows = manager.states(required)?;
        if forward
            || std::time::Instant::now() >= until
            || !rows.iter().any(|row| {
                super::essentials::UNITS.contains(&row.unit.as_str()) && row.active == "activating"
            })
        {
            break active(required, rows)?;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    };
    if let Some(missing) = required.iter().find(|name| !live.contains(*name)) {
        return Err(format!("required unit did not start: {missing}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harness_manager_starts_only_where_the_account_lingers_now() {
        use crate::migration::fence::tests::Manager;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("etc")).unwrap();
        fs::create_dir_all(root.join("var/lib/systemd/linger")).unwrap();
        let passwd = |name: &str| {
            fs::write(
                root.join("etc/passwd"),
                format!("{name}:x:996:990::/nonexistent:/bin/false\n"),
            )
            .unwrap()
        };
        let started = |manager: &mut Manager| manager.queued.take().unwrap_or_default();
        let mut manager = Manager::default();
        manager.queued = Some(Vec::new());
        passwd("lampos");
        harness_manager(root, &mut manager).unwrap();
        assert!(started(&mut manager).is_empty(), "no Harness at boot");
        fs::write(root.join("var/lib/systemd/linger/lampos"), "").unwrap();
        manager.queued = Some(Vec::new());
        harness_manager(root, &mut manager).unwrap();
        assert_eq!(started(&mut manager), ["user@996.service"]);
        // Switched account, linger still under the old name: as a boot, no start.
        passwd("pai");
        manager.queued = Some(Vec::new());
        harness_manager(root, &mut manager).unwrap();
        assert!(started(&mut manager).is_empty());
        fs::rename(
            root.join("var/lib/systemd/linger/lampos"),
            root.join("var/lib/systemd/linger/pai"),
        )
        .unwrap();
        manager.queued = Some(Vec::new());
        harness_manager(root, &mut manager).unwrap();
        assert_eq!(started(&mut manager), ["user@996.service"]);
    }
    #[derive(Default)]
    struct Fake(BTreeSet<String>, Option<std::path::PathBuf>);

    impl Systemd for Fake {
        fn states(&mut self, names: &[String]) -> Result<Vec<UnitState>, String> {
            Ok(names
                .iter()
                .map(|name| UnitState {
                    unit: name.clone(),
                    active: if self.0.contains(name) {
                        "active"
                    } else {
                        "inactive"
                    }
                    .to_string(),
                    ..UnitState::default()
                })
                .collect())
        }
        fn start_added(&mut self, name: &str) -> Result<(), String> {
            self.0.insert(format!("queued-{name}"));
            // With a runtime folder, a queued job runs as a waited one does,
            // unwaited (its failure is not the caller's), so the condition
            // tests see what it wants started.
            if self.1.is_some() {
                let _ = self.start_unit(name);
            }
            Ok(())
        }
        fn start_unit(&mut self, name: &str) -> Result<(), String> {
            if let Some(root) = &self.1
                && name.ends_with(".target")
            {
                let member = if name == "pai.target" {
                    "pai-control.service"
                } else {
                    "lamp-control.service"
                };
                let drop = format!("run/systemd/system/{member}.d/zzzz-lampos-migration-idle.conf");
                if fs::read_to_string(root.join(&drop)).ok()
                    != Some(format!("[Unit]\nConditionPathExists=!/{drop}\n"))
                {
                    // Simulate a condition which was false when captured but is now true.
                    self.0.insert(member.to_owned());
                }
            }
            if let Some(root) = &self.1
                && let Some(prefix) = name.strip_suffix("-control.service")
            {
                let helper = format!("{prefix}-apps-folders.service");
                let drop = format!("run/systemd/system/{helper}.d/zzzz-lampos-migration-idle.conf");
                if !root.join(drop).exists() {
                    self.0.insert(helper);
                }
            }
            if matches!(
                name,
                "lamp-broken.timer" | "pai-broken.timer" | "pai-voice.service"
            ) && !self.0.contains("voice-ok")
            {
                return Err("timer unavailable".into());
            }
            // A condition skip returns success but leaves the service down.
            if name != "pai-hermes-gateway.service" {
                self.0.insert(name.to_string());
            }
            Ok(())
        }
        fn self_recovery_ready(&mut self) -> Result<(), String> {
            unreachable!()
        }
        fn reload(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn restart(&mut self, _: &str) -> Result<(), String> {
            unreachable!()
        }
        fn last_line(&mut self, _: &str) -> Option<String> {
            unreachable!()
        }
    }

    fn runtime() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("run/systemd/system")).unwrap();
        root
    }

    #[test]
    fn target_wants_respect_prior_activity_even_after_a_condition_change() {
        let root = runtime();
        let (tmp, old, _) = crate::migration::host::tests::fixture();
        let mut baseline = crate::migration::host::capture(tmp.path(), &old).unwrap();
        baseline
            .enabled
            .push("lampos.target.wants/lamp-control.service".into());
        let units = baseline.independent();
        let mut prior = Fake::default();
        let idle = capture(&units, &mut prior).unwrap();
        prior.0.insert("lamp-control.service".into());
        let live = capture(&units, &mut prior).unwrap();
        assert_ne!(idle, live);
        for forward in [false, true] {
            let member = if forward {
                "pai-control.service"
            } else {
                "lamp-control.service"
            };
            for running in [&idle, &live] {
                let mut manager = Fake(BTreeSet::new(), Some(root.path().to_owned()));
                start(root.path(), &units, running, forward, &mut manager).unwrap();
                assert_eq!(manager.0.contains(member), running == &live);
                assert!(
                    !root
                        .path()
                        .join(format!(
                            "run/systemd/system/{member}.d/zzzz-lampos-migration-idle.conf"
                        ))
                        .exists()
                );
            }
        }
    }

    #[test]
    fn control_wants_static_helper_without_an_enablement_link() {
        let root = runtime();
        let (tmp, old, _) = crate::migration::host::tests::fixture();
        let mut baseline = crate::migration::host::capture(tmp.path(), &old).unwrap();
        baseline
            .enabled
            .push("lampos.target.wants/lamp-control.service".into());
        let units = baseline.independent();
        for forward in [false, true] {
            for was_active in [false, true] {
                let mut before = Fake::default();
                before.0.insert("lamp-control.service".into());
                if was_active {
                    before.0.insert("lamp-apps-folders.service".into());
                }
                let prior = capture(&units, &mut before).unwrap();
                let mut manager = Fake(BTreeSet::new(), Some(root.path().to_owned()));
                start(root.path(), &units, &prior, forward, &mut manager).unwrap();
                let name = if forward {
                    "pai-apps-folders.service"
                } else {
                    "lamp-apps-folders.service"
                };
                assert_eq!(manager.0.contains(name), was_active);
                assert_eq!(prior, before.0);
            }
        }
    }

    #[test]
    fn admission_rejects_idle_or_mixed_products_without_starting_anything() {
        for mask in 0..8 {
            let live: BTreeSet<_> = ["lampos.target", "pai.target", "lamp-health.service"]
                .into_iter()
                .enumerate()
                .filter(|(index, _)| mask & (1 << index) != 0)
                .map(|(_, name)| name.to_owned())
                .collect();
            let mut manager = Fake(live.clone(), None);
            assert_eq!(admit(&mut manager).is_ok(), mask == 5);
            assert_eq!(manager.0, live);
        }
    }

    #[test]
    fn isolation_queues_only_unavailable_body_and_still_starts_both_ring_workers() {
        use super::super::essentials;
        let root = runtime();
        let units = BTreeSet::from(essentials::UNITS.map(String::from));
        let required = essentials::required(false).map(String::from).collect();
        let mut manager = Fake::default();
        replay(
            root.path(),
            &units,
            &units,
            Some(&required),
            false,
            &mut manager,
        )
        .unwrap();
        assert_eq!(
            manager.0,
            BTreeSet::from([
                "queued-lamp-body.service".into(),
                "lamp-voice.service".into(),
                "lamp-expression.service".into(),
                "lampos.target".into(),
            ])
        );
    }

    #[test]
    fn degraded_services_are_queued_in_both_directions_without_waiting_for_readiness() {
        let root = runtime();
        let units = BTreeSet::from(["lamp-body.service".into(), "lamp-health.service".into()]);
        let live = BTreeSet::from(["lamp-health.service".into()]);
        for forward in [true, false] {
            let mut manager = Fake::default();
            replay(
                root.path(),
                &units,
                &units,
                Some(&live),
                forward,
                &mut manager,
            )
            .unwrap();
            let prefix = if forward { "pai" } else { "lamp" };
            assert!(manager.0.contains(&format!("queued-{prefix}-body.service")));
            // Forward nothing is waited for (the owner's ruling, #9961);
            // the return still starts Health and waits for it.
            let health = if forward {
                "queued-pai-health.service"
            } else {
                "lamp-health.service"
            };
            assert!(manager.0.contains(health), "{health}");
        }
    }

    /// The owner's ruling (#9961, 18 Dec): forward, the new OS has
    /// started and the move is kept whatever a unit does. Every unit is
    /// queued, none waited for: a failed timer, a skipped gateway and a
    /// voice that does not start are said, never an error. The return
    /// still waits for every unit that ran before.
    #[test]
    fn forward_no_unit_returns_the_move() {
        let root = runtime();
        let units: BTreeSet<String> = [
            "lamp-broken.timer",
            "lamp-records.timer",
            "lamp-hermes-gateway.service",
            "lamp-voice.service",
        ]
        .map(String::from)
        .into();
        let mut manager = Fake::default();
        replay(
            root.path(),
            &units,
            &units,
            Some(&units),
            true,
            &mut manager,
        )
        .unwrap();
        for unit in [
            "pai-records.timer",
            "pai-broken.timer",
            "pai-hermes-gateway.service",
            "pai-voice.service",
        ] {
            assert!(manager.0.contains(&format!("queued-{unit}")), "{unit}");
        }
        let mut manager = Fake::default();
        assert!(start(root.path(), &units, &units, false, &mut manager).is_err());
    }

    #[test]
    fn failed_timer_does_not_leave_both_targets_down() {
        let root = runtime();
        let mut manager = Fake::default();
        let units = BTreeSet::from(["lamp-broken.timer".into()]);
        assert!(legacy_only(&mut manager).is_err());
        assert!(start(root.path(), &units, &units, false, &mut manager).is_err());
        legacy_only(&mut manager).unwrap();
        manager.0.insert("pai.target".into());
        assert!(legacy_only(&mut manager).is_err());
    }

    #[test]
    fn dormant_gateway_and_start_directory_stay_off_in_both_directions() {
        let root = runtime();
        let units = [
            "lamp-openclaw-gateway.service",
            "lamp-skill-start-dir.service",
        ]
        .map(String::from)
        .into_iter()
        .collect();
        for forward in [false, true] {
            let mut manager = Fake::default();
            start(root.path(), &units, &BTreeSet::new(), forward, &mut manager).unwrap();
            assert_eq!(
                manager.0,
                // Forward the target is queued like every unit (#9961).
                BTreeSet::from([if forward {
                    "queued-pai.target"
                } else {
                    "lampos.target"
                }
                .into()])
            );
            manager.0.insert(
                if forward {
                    "pai-openclaw-gateway.service"
                } else {
                    "lamp-openclaw-gateway.service"
                }
                .into(),
            );
            assert!(start(root.path(), &units, &BTreeSet::new(), forward, &mut manager).is_err());
        }
    }

    #[test]
    fn skipped_selected_gateway_is_kept_forward_and_restore_restarts_its_original() {
        let root = runtime();
        let enabled = ["lamp-hermes-gateway.service", "lamp-records.timer"]
            .map(String::from)
            .into_iter()
            .collect::<BTreeSet<_>>();
        let mut manager = Fake(enabled.clone(), None);
        let prior = capture(&enabled, &mut manager).unwrap();
        manager.0.clear();
        // Forward, a skipped gateway is a kept line, never a return
        // (the owner's ruling, #9961).
        start(root.path(), &enabled, &prior, true, &mut manager).unwrap();
        assert!(manager.0.contains("queued-pai-hermes-gateway.service"));
        manager.0.clear();
        start(root.path(), &enabled, &prior, false, &mut manager).unwrap();
        assert_eq!(capture(&enabled, &mut manager).unwrap(), prior);
    }

    /// fifth on Alex's return (#9961 c7861131500): the records timer missed
    /// its hour during the move and fired at its start, before the old voice
    /// it checks had started. Timers start after every service, both ways.
    #[test]
    fn timers_start_after_the_services_they_look_at() {
        let units: BTreeSet<String> = [
            "lamp-records.timer",
            "lamp-voice.service",
            "lamp-eyes-camera.socket",
        ]
        .map(String::from)
        .into();
        for forward in [false, true] {
            let names = plan(&units, &units, forward).unwrap();
            let at = |end: &str| names.iter().position(|n| n.ends_with(end)).unwrap();
            assert!(at("-voice.service") < at("-records.timer"), "{names:?}");
            assert!(
                at("-eyes-camera.socket") < at("-voice.service"),
                "{names:?}"
            );
            assert_eq!(names.last().map(|n| n.ends_with(".timer")), Some(true));
        }
    }

    #[test]
    fn both_directions_start_independent_units_without_waking_dormant_setup() {
        let enabled = [
            "lamp-eyes-camera.socket",
            "lamp-records.timer",
            "lamp-hermes-gateway.service",
            "lamp-skill-start-dir.service",
            "lamp-openclaw-gateway.service",
            "lamp-setup.service",
        ]
        .map(String::from)
        .into_iter()
        .collect::<BTreeSet<_>>();
        let prior = enabled
            .clone()
            .into_iter()
            .filter(|name| name != "lamp-setup.service" && name != "lamp-openclaw-gateway.service")
            .collect();
        assert_eq!(
            plan(&enabled, &prior, true).unwrap(),
            [
                "pai-eyes-camera.socket",
                "pai-skill-start-dir.service",
                "pai.target",
                "pai-hermes-gateway.service",
                "pai-records.timer"
            ]
        );
        assert_eq!(
            plan(&enabled, &prior, false).unwrap(),
            [
                "lamp-eyes-camera.socket",
                "lamp-skill-start-dir.service",
                "lampos.target",
                "lamp-hermes-gateway.service",
                "lamp-records.timer"
            ]
        );
    }
}
