use std::{path::PathBuf, process::Command};

#[test]
fn disabled_process_does_not_require_or_create_bus_state_or_identity() {
    let root = PathBuf::from(format!("/tmp/scorecard-disabled-{}", std::process::id()));
    assert!(!root.exists());
    for switch in [None, Some("off")] {
        for implicit in [None, Some("off"), Some("on"), Some("invalid")] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_lamp-scorecard"));
            command
                .arg("serve")
                .arg("--bus-root")
                .arg(root.join("bus"))
                .arg("--state-root")
                .arg(root.join("state"))
                .arg("--identity-file")
                .arg(root.join("identity"))
                .env_remove("LAMP_SCORECARD")
                .env_remove("LAMP_SCORECARD_IMPLICIT");
            if let Some(value) = switch {
                command.env("LAMP_SCORECARD", value);
            }
            if let Some(value) = implicit {
                command.env("LAMP_SCORECARD_IMPLICIT", value);
            }
            let output = command.output().unwrap();
            assert!(output.status.success());
            assert!(output.stdout.is_empty() && output.stderr.is_empty());
            assert!(!root.exists());
        }
    }
}

#[test]
fn invalid_implicit_switch_is_refused_before_bus_or_state_access() {
    let root = PathBuf::from(format!(
        "/tmp/scorecard-invalid-implicit-{}",
        std::process::id()
    ));
    for value in ["ON", "yes", "1", ""] {
        let output = Command::new(env!("CARGO_BIN_EXE_lamp-scorecard"))
            .args(["serve", "--bus-root"])
            .arg(root.join("bus"))
            .arg("--state-root")
            .arg(root.join("state"))
            .arg("--identity-file")
            .arg(root.join("identity"))
            .env("LAMP_SCORECARD", "on")
            .env("LAMP_SCORECARD_IMPLICIT", value)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(
            output.stderr,
            b"lamp-scorecard: LAMP_SCORECARD_IMPLICIT is on or off\n"
        );
        assert!(!root.exists());
    }
}

#[test]
fn disabled_process_preserves_existing_evidence_and_consent_state() {
    let root = PathBuf::from(format!("/tmp/scorecard-kept-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let kept = ["identity.json", "ledger.json", "measurements.json"];
    for file in kept {
        std::fs::write(root.join(file), b"existing private evidence").unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_lamp-scorecard"))
        .args(["serve", "--state-root"])
        .arg(&root)
        .arg("--identity-file")
        .arg(root.join("identity.json"))
        .env("LAMP_SCORECARD", "off")
        .env("LAMP_SCORECARD_IMPLICIT", "on")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stdout.is_empty() && output.stderr.is_empty());
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), kept.len());
    for file in kept {
        assert_eq!(
            std::fs::read(root.join(file)).unwrap(),
            b"existing private evidence"
        );
    }
    std::fs::remove_dir_all(root).unwrap();
}
