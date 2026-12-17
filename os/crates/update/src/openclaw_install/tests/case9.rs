//! #10966 case 9. Compare to the first Kept A snapshot, before B can run.
//! Model the signed guest's installed unit and missing boot link. The fake
//! manager handles service requests only. The link itself is real.
use super::*;
use crate::gateway_keeper::{Keeper, Kept, round_gateways};

#[derive(Debug)]
enum Look {
    Round,
    Keeper,
}

fn check(look: Look, selected: Option<&str>, enabled: bool) {
    let lamp = Lamp::new();
    lamp.harness_there();
    round(&lamp, &mut Fake::default(), true, 1);
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 2).unwrap().install, "installed");
    assert_eq!(setup_due(lamp.root(), sk(true)), None);
    // A fresh install otherwise looks identical and must still enable
    // at boot. The receipt contents stay private to the migration job.
    fs::write(lamp.records().join("migration-kept.json"), b"{}").unwrap();
    let link = lamp.at(WANTS);
    let target = Path::new("/etc/systemd/system/pai-openclaw-gateway.service");
    if enabled {
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(target, &link).unwrap();
    }
    let capture = || match fs::read_link(&link) {
        Ok(path) => Some(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => panic!("{e}"),
    };
    let original = capture();
    assert_eq!(original.as_deref(), enabled.then_some(target));
    let mut systemd = Fake {
        active: Some("inactive"),
        ..Fake::default()
    };
    let said = selected.map(|name| Said {
        default: Some(name.into()),
    });
    let mut lines = Vec::new();
    let mut say = |line: &str| lines.push(line.to_owned());
    match look {
        Look::Round => {
            let (gateway, _) = round_gateways(
                lamp.root(),
                &mut systemd,
                Some(gateway_wanted(true, said)),
                None,
                &mut say,
            );
            after_round_with(
                lamp.root(),
                &lamp.records(),
                sk(true),
                gateway.unwrap(),
                true,
                &mut systemd,
                &mut runs.runner(),
                3,
                crate::hermes_schedule::window(&crate::hermes_schedule::Moment {
                    walk_under_way: true,
                }),
                &mut say,
            );
        }
        Look::Keeper => Keeper::new(Kept {
            openclaw: Some(false),
            hermes: false,
        })
        .look(
            lamp.root(),
            &lamp.records(),
            &mut systemd,
            said,
            &mut runs.runner(),
            &mut say,
        ),
    }
    assert_eq!(
        systemd.asked.contains(&"start-gateway"),
        selected == Some("openclaw"),
        "{look:?}: {:?}",
        systemd.asked
    );
    assert_eq!(
        capture(),
        original,
        "{look:?} changed {WANTS} before B: {lines:?}"
    );
}

#[test]
fn first_round_preserves_disabled_at_kept() {
    check(Look::Round, Some("openclaw"), false);
}

#[test]
fn between_rounds_preserves_disabled_at_kept() {
    check(Look::Keeper, Some("openclaw"), false);
}

#[test]
fn unknown_selection_leaves_disabled_alone() {
    for look in [Look::Round, Look::Keeper] {
        check(look, None, false);
    }
}

#[test]
fn already_enabled_is_unchanged() {
    for look in [Look::Round, Look::Keeper] {
        check(look, Some("openclaw"), true);
    }
}

#[test]
fn kept_disabled_gateway_settles_without_restarting_or_resetting_a_failed_unit() {
    let lamp = Lamp::new();
    lamp.harness_there();
    round(&lamp, &mut Fake::default(), true, 1);
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 2).unwrap().install, "installed");
    fs::write(lamp.records().join("migration-kept.json"), b"{}").unwrap();
    for state in ["active", "activating", "failed"] {
        let mut systemd = Fake {
            active: Some("inactive"),
            gateway: Some(state),
            ..Fake::default()
        };
        assert_eq!(
            keep_between_rounds(
                lamp.root(),
                &mut systemd,
                Gateway::Wanted,
                true,
                &mut quiet()
            ),
            None
        );
        assert!(!systemd.asked.contains(&"start-gateway"));
        assert!(!systemd.asked.contains(&"reset-failed"));
    }
    let mut systemd = Fake {
        gateway: Some("failed"),
        ..Fake::default()
    };
    keep_gateway(
        lamp.root(),
        &mut systemd,
        Gateway::Wanted,
        true,
        &mut quiet(),
    );
    assert_eq!(
        systemd.asked,
        ["gateway-state", "reset-failed", "start-gateway"]
    );
    assert!(fs::symlink_metadata(lamp.at(WANTS)).is_err());
}

#[test]
fn carried_relative_link_survives_selection_and_switching_away_disables_it() {
    use std::os::unix::fs::MetadataExt;
    let lamp = Lamp::new();
    fs::create_dir_all(lamp.records()).unwrap();
    fs::write(lamp.records().join("migration-kept.json"), b"{}").unwrap();
    let link = lamp.at(WANTS);
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    let target = Path::new("..").join(UNIT);
    symlink(&target, &link).unwrap();
    let inode = fs::symlink_metadata(&link).unwrap().ino();
    let mut systemd = Fake {
        gateway: Some("active"),
        ..Fake::default()
    };
    keep_gateway(
        lamp.root(),
        &mut systemd,
        Gateway::Wanted,
        true,
        &mut quiet(),
    );
    assert_eq!(fs::read_link(&link).unwrap(), target);
    assert_eq!(fs::symlink_metadata(&link).unwrap().ino(), inode);
    assert_eq!(systemd.asked, ["gateway-state"]);
    keep_gateway(
        lamp.root(),
        &mut systemd,
        Gateway::NotWanted,
        true,
        &mut quiet(),
    );
    assert!(fs::symlink_metadata(link).is_err());
    assert!(systemd.asked.contains(&"stop-gateway"));
}
