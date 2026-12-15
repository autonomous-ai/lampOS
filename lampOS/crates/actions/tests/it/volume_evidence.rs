//! Production startup and amixer probe wiring, with a deterministic host mixer.
use lamp_bus::Bus;
use lamp_msgs::ActionDone;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn startup_restores_volume_without_an_evidence_probe() {
    let root = tempfile::Builder::new()
        .prefix("avp-")
        .tempdir_in("/tmp")
        .unwrap();
    let bin = root.path().join("bin");
    let caps = root.path().join("caps");
    let runtime = root.path().join("run");
    fs::create_dir(&bin).unwrap();
    fs::create_dir(&caps).unwrap();
    fs::set_permissions(&caps, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(caps.join("kept-volume"), "40\n").unwrap();
    fs::write(root.path().join("raw"), "80\n").unwrap();
    let script = bin.join("amixer");
    fs::write(
        &script,
        r##"#!/bin/sh
printf '%s\n' "$3" >> "$MIXER_LOG"
if [ "$3" = sget ]; then
    if [ "$SLOW_PROBE" = on ] && [ ! -e "$SET_STARTED" ]; then
        exec sleep 1
    fi
    read -r raw < "$MIXER_RAW"
    printf '[%s%%]\n' "$raw"
else
    : > "$SET_STARTED"
    printf '%s\n' "${6%\%}" > "$MIXER_RAW"
fi
"##,
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let bus = Bus::new(root.path().join("bus")).unwrap();
    let mut input = bus
        .subscribe_typed(ActionDone::TOPIC, "t", ActionDone::TYPE)
        .unwrap();
    let mut child = Process(
        Command::new(env!("CARGO_BIN_EXE_lamp-actions"))
            .args([
                "--dir",
                runtime.to_str().unwrap(),
                "--bus-root",
                bus.root().to_str().unwrap(),
                "--caps-dir",
                caps.to_str().unwrap(),
                "--mixer-card",
                "fixture",
                "--mixer-control",
                "Speaker",
            ])
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env("MIXER_RAW", root.path().join("raw"))
            .env("MIXER_LOG", root.path().join("log"))
            .env("SET_STARTED", root.path().join("set-started"))
            .env("SLOW_PROBE", "off")
            .env("LAMP_REQUESTED_AUDIO", "off")
            .env("LAMP_SCHEDULE_TOOLS", "off")
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    while !runtime.join("ready").exists() {
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "actions failed to start"
        );
        assert!(Instant::now() < deadline, "actions never ready");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        fs::read_to_string(root.path().join("raw")).unwrap().trim(),
        "40"
    );
    let reads = fs::read_to_string(root.path().join("log")).unwrap();
    assert!(
        !bus.publishers(lamp_msgs::OutputCaps::TOPIC)
            .unwrap()
            .is_empty()
    );
    // Startup reads once for restore readback and once for
    // speaker/volume publication before ready (server.rs).
    let read_count = reads.lines().filter(|line| *line == "sget").count();
    assert_eq!(read_count, 2, "off adds no probe: {reads}");
    assert_eq!(reads.lines().filter(|line| *line == "-q").count(), 1);
    assert!(bus.publishers(ActionDone::TOPIC).unwrap().is_empty());
    assert!(
        bus.declaration(lamp_msgs::ActionCoverage::TOPIC)
            .unwrap()
            .is_none()
    );
    assert!(
        input.recv(Duration::from_millis(30)).unwrap().is_none(),
        "off creates no events; startup never creates receipts"
    );
}
