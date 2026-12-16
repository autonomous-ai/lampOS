//! Activation outside the product target. Record independent units before
//! fencing. Do not run a dormant device or setup action just because it is enabled.
use crate::{judge::UnitState, world::Systemd};
use std::collections::BTreeSet;

fn independent(enabled: &[String]) -> BTreeSet<String> {
    enabled
        .iter()
        .filter_map(|link| {
            let (parent, name) = link.split_once('/')?;
            (parent != "lampos.target.wants" && name != "lampos.target").then(|| name.to_owned())
        })
        .collect()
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

pub(super) fn capture(
    enabled: &[String],
    manager: &mut dyn Systemd,
) -> Result<BTreeSet<String>, String> {
    let names: Vec<_> = independent(enabled).into_iter().collect();
    if names.is_empty() {
        return Ok(BTreeSet::new());
    }
    active(&names, manager.states(&names)?)
}

fn plan(
    enabled: &[String],
    running: &BTreeSet<String>,
    forward: bool,
) -> Result<Vec<String>, String> {
    let links = independent(enabled);
    if !running.is_subset(&links) {
        return Err("activation receipt differs from enabled links".into());
    }
    let mut units = Vec::new();
    for old in links {
        let generated = matches!(
            old.as_str(),
            "lamp-skill-start-dir.service"
                | "lamp-hermes-gateway.service"
                | "lamp-openclaw-gateway.service"
        );
        if running.contains(&old) || forward && generated {
            let suffix = old
                .strip_prefix("lamp-")
                .ok_or("unexpected activation name")?;
            units.push(if forward {
                format!("pai-{suffix}")
            } else {
                old
            });
        }
    }
    units.push(
        if forward {
            "pai.target"
        } else {
            "lampos.target"
        }
        .to_owned(),
    );
    units.sort_by_key(|name| {
        if name.ends_with("skill-start-dir.service")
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

pub(super) fn start(
    enabled: &[String],
    running: &BTreeSet<String>,
    forward: bool,
    manager: &mut dyn Systemd,
) -> Result<(), String> {
    let names = plan(enabled, running, forward)?;
    for name in &names {
        manager.start_unit(name)?;
    }
    let live = active(&names, manager.states(&names)?)?;
    if let Some(missing) = names.iter().find(|name| !live.contains(*name)) {
        return Err(format!("required unit did not start: {missing}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Fake(BTreeSet<String>);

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
        fn start_unit(&mut self, name: &str) -> Result<(), String> {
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
            unreachable!()
        }
        fn restart(&mut self, _: &str) -> Result<(), String> {
            unreachable!()
        }
        fn last_line(&mut self, _: &str) -> Option<String> {
            unreachable!()
        }
    }

    #[test]
    fn skipped_selected_gateway_fails_and_restore_restarts_its_original() {
        let enabled = [
            "multi-user.target.wants/lamp-hermes-gateway.service",
            "timers.target.wants/lamp-records.timer",
        ]
        .map(String::from);
        let mut manager = Fake(independent(&enabled));
        let prior = capture(&enabled, &mut manager).unwrap();
        manager.0.clear();
        assert!(start(&enabled, &prior, true, &mut manager).is_err());
        manager.0.clear();
        start(&enabled, &prior, false, &mut manager).unwrap();
        assert_eq!(capture(&enabled, &mut manager).unwrap(), prior);
    }

    #[test]
    fn both_directions_start_independent_units_without_waking_dormant_setup() {
        let enabled = [
            "sockets.target.wants/lamp-eyes-camera.socket",
            "timers.target.wants/lamp-records.timer",
            "multi-user.target.wants/lamp-hermes-gateway.service",
            "multi-user.target.wants/lamp-skill-start-dir.service",
            "multi-user.target.wants/lampos.target",
            "lampos.target.wants/lamp-control.service",
            "multi-user.target.wants/lamp-setup.service",
        ]
        .map(String::from);
        let prior = independent(&enabled)
            .into_iter()
            .filter(|name| name != "lamp-setup.service")
            .collect();
        assert_eq!(
            plan(&enabled, &prior, true).unwrap(),
            [
                "pai-eyes-camera.socket",
                "pai-records.timer",
                "pai-skill-start-dir.service",
                "pai.target",
                "pai-hermes-gateway.service"
            ]
        );
        assert_eq!(
            plan(&enabled, &prior, false).unwrap(),
            [
                "lamp-eyes-camera.socket",
                "lamp-records.timer",
                "lamp-skill-start-dir.service",
                "lampos.target",
                "lamp-hermes-gateway.service"
            ]
        );
    }
}
