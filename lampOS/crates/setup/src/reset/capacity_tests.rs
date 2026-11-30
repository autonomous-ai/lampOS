use super::{MOST_WIPE_PATHS, Plan, Refused, read};
use std::path::PathBuf;

fn plan(count: usize) -> Plan {
    Plan {
        marker: PathBuf::from("/var/lib/lampos-setup/done"),
        journal: PathBuf::from("/var/lib/lampos-setup/reset.json"),
        wipe: (0..count)
            .map(|n| PathBuf::from(format!("/var/lib/reset-capacity-fixture-{n}")))
            .collect(),
        stop: vec![
            "/usr/bin/systemctl".into(),
            "stop".into(),
            "lampos.target".into(),
        ],
        reboot: vec!["/usr/bin/systemctl".into(), "reboot".into()],
        detach: vec![],
    }
}

#[test]
fn existing_and_next_plan_sizes_read_but_the_bound_remains_closed() {
    assert_eq!(MOST_WIPE_PATHS, 65);
    for count in [1, 64, 65] {
        assert!(read(&serde_json::to_vec(&plan(count)).unwrap()).is_ok());
    }
    for count in [0, 66] {
        assert!(matches!(
            read(&serde_json::to_vec(&plan(count)).unwrap()),
            Err(Refused::Bad(_))
        ));
    }
}

#[test]
fn the_extra_slot_does_not_relax_protected_paths_or_journal_ownership() {
    for path in [
        "/etc",
        "/opt/lampOS/voice",
        "/var/lib/lampos-setup",
        "/var/lib/../elsewhere",
    ] {
        let mut candidate = plan(65);
        candidate.wipe[64] = PathBuf::from(path);
        assert!(
            read(&serde_json::to_vec(&candidate).unwrap()).is_err(),
            "{path}"
        );
    }
}
