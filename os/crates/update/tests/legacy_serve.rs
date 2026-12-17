//! A real serve process with an isolated file channel and no host tools.
use pai_update::manifest;
use ring::{rand::SystemRandom, signature::Ed25519KeyPair};
use std::{
    fs,
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

#[test]
fn old_layout_never_starts_engine_maintenance_even_when_disabled() {
    for switch in ["on", "off"] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let units = root.join("etc/systemd/system");
        let records = root.join("var/lib/lampos-update");
        let bin = root.join("usr/local/bin");
        let channel = root.join("channel");
        for dir in [&units, &records, &bin, &channel] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(
            units.join("lampos.target"),
            "[Unit]\nDescription=Original\n",
        )
        .unwrap();
        let updater = include_str!("../../../deploy/product/lamp-update.service");
        fs::write(units.join("lamp-update.service"), updater).unwrap();
        fs::write(bin.join("openclaw"), "original launcher").unwrap();
        for name in ["hermes-install.json", "openclaw-install.json"] {
            fs::write(records.join(name), br#"{"install":"installed","rev":17}"#).unwrap();
        }
        let key = Ed25519KeyPair::from_pkcs8(
            Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
                .unwrap()
                .as_ref(),
        )
        .unwrap();
        fs::write(root.join("key.pub"), manifest::public_key_text(&key)).unwrap();
        let url = format!("file://{}/", channel.display());
        let file = |name: &str| serde_json::json!({"name": name, "size": 1, "sha256": manifest::sha256_hex(b"x")});
        let bytes = serde_json::to_vec(&serde_json::json!({
            "schema": 1, "channel": "lamp-voice", "sequence": 21525,
            "commit": "a".repeat(40), "files_url": url, "min_updater": 17,
            "rollout_bps": 1000, "files": [file("lamp-update"), file("pai-voice")],
            "units": []
        }))
        .unwrap();
        fs::write(
            channel.join(manifest::ENVELOPE),
            manifest::seal(&bytes, &key).unwrap(),
        )
        .unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_lamp-update"))
            .env_clear()
            .env("PATH", root.join("no-tools"))
            .env("LAMP_HARNESS_AT_ONBOARDING", switch)
            .args([
                "serve",
                "--apply",
                "on",
                "--channel-url",
                &url,
                "--lamp",
                "lamp-abcd",
                "--root",
            ])
            .arg(&root)
            .arg("--key-file")
            .arg(root.join("key.pub"))
            .arg("--bus-root")
            .arg(root.join("bus"))
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stderr = child.stderr.take().unwrap();
        let (send, recv) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if line.contains("first product rename requires the migration job") {
                    let _ = send.send(());
                }
            }
        });
        let refused = recv.recv_timeout(Duration::from_secs(12));
        let _ = child.kill();
        child.wait().unwrap();
        reader.join().unwrap();
        assert!(!records.join("harness-install.json").exists());
        for name in ["hermes-install.json", "openclaw-install.json"] {
            assert_eq!(
                fs::read(records.join(name)).unwrap(),
                br#"{"install":"installed","rev":17}"#
            );
        }
        assert_eq!(
            fs::read_to_string(bin.join("openclaw")).unwrap(),
            "original launcher"
        );
        assert_eq!(fs::read_dir(&units).unwrap().count(), 2);
        assert_eq!(
            fs::read_to_string(units.join("lamp-update.service")).unwrap(),
            updater
        );
        refused.expect("serve should refuse the first rename");
    }
}

#[test]
fn ordinary_daemon_reenters_guard_after_publisher_dies_before_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let units = root.join("etc/systemd/system");
    let records = root.join("var/lib/lampos-update");
    fs::create_dir_all(&units).unwrap();
    fs::create_dir_all(&records).unwrap();
    fs::write(units.join("pai.target"), "[Unit]\nDescription=New\n").unwrap();
    assert!(!pai_update::migration::updater_only(&root));
    let key = Ed25519KeyPair::from_pkcs8(
        Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
            .unwrap()
            .as_ref(),
    )
    .unwrap();
    fs::write(root.join("key.pub"), manifest::public_key_text(&key)).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_lamp-update"))
        .env_clear()
        .env("PATH", root.join("no-tools"))
        .args([
            "serve",
            "--apply",
            "on",
            "--channel-url",
            &format!("file://{}/absent/", root.display()),
            "--lamp",
            "lamp-abcd",
            "--root",
        ])
        .arg(&root)
        .arg("--key-file")
        .arg(root.join("key.pub"))
        .arg("--bus-root")
        .arg(root.join("bus"))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            eprintln!("{line}");
            if line.contains("migration guard held") || line.contains("OpenClaw on the lamp") {
                let _ = tx.send(line);
            }
        }
    });
    let ready = rx.recv_timeout(Duration::from_secs(10));
    fs::write(records.join("migration-active.json"), b"pending").unwrap();
    let until = std::time::Instant::now() + Duration::from_secs(10);
    let mut held = false;
    while let Ok(line) = rx.recv_timeout(until.saturating_duration_since(std::time::Instant::now()))
    {
        if line.contains("migration guard held") {
            held = true;
            break;
        }
    }
    let _ = child.kill();
    child.wait().unwrap();
    reader.join().unwrap();
    assert!(ready.unwrap().contains("OpenClaw on the lamp"));
    assert!(held);
    assert_eq!(
        fs::read_to_string(records.join("migration-guard.pid")).unwrap(),
        child.id().to_string()
    );
}
