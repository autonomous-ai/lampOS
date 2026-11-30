use std::{path::PathBuf, process::Command};

#[test]
fn disabled_process_does_not_require_or_create_bus_state_or_identity() {
    let root = PathBuf::from(format!("/tmp/scorecard-disabled-{}", std::process::id()));
    assert!(!root.exists());
    for switch in [None, Some("off")] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_lamp-scorecard"));
        command
            .arg("serve")
            .arg("--bus-root")
            .arg(root.join("bus"))
            .arg("--state-root")
            .arg(root.join("state"))
            .arg("--identity-file")
            .arg(root.join("identity"))
            .env_remove("LAMP_SCORECARD");
        if let Some(value) = switch {
            command.env("LAMP_SCORECARD", value);
        }
        let output = command.output().unwrap();
        assert!(output.status.success());
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
        assert!(!root.exists());
    }
}
