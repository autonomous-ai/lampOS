//! `skills/tools` (#10709): the running program says where it keeps the
//! skills' tools file, so the voice reads it there.
use lamp_bus::Bus;
use lamp_msgs::SkillTools;
use std::{
    fs,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn the_tools_file_is_said_at_the_start_and_an_old_holds_file_removed() {
    let dir = tempfile::Builder::new()
        .prefix("st")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    for folder in ["skills", "state", "tools"] {
        fs::create_dir(root.join(folder)).unwrap();
    }
    // What a build before skills/holds left in the tools folder.
    fs::write(root.join("tools/holds.json"), "{}").unwrap();
    let bus = Bus::new(root.join("bus")).unwrap();
    let _child = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env_clear()
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .env("LAMP_SKILLS_ASK", "skip")
            .env("LAMP_SKILLS_DAILY_FILE", root.join("state/daily.json"))
            .arg("--trust-clock")
            .args(["--zone", "UTC", "--boot-id", "tools-host"])
            .arg("--dir")
            .arg(root.join("skills"))
            .arg("--bus-root")
            .arg(root.join("bus"))
            .arg("--tools-dir")
            .arg(root.join("tools"))
            .arg("--say-socket")
            .arg(root.join("say.sock"))
            .arg("--actions-socket")
            .arg(root.join("actions.sock"))
            .arg("--gaze-socket")
            .arg(root.join("gaze.sock"))
            .arg("--mood-socket")
            .arg(root.join("mood.sock"))
            .stdout(Stdio::null())
            .stderr(fs::File::create(root.join("stderr")).unwrap())
            .spawn()
            .unwrap(),
    );
    let until = Instant::now() + Duration::from_secs(10);
    let said = loop {
        if let Some(message) = bus.latest(SkillTools::TOPIC).unwrap() {
            break message.parse::<SkillTools>().unwrap();
        }
        assert!(
            Instant::now() < until,
            "skills/tools never said: {}",
            fs::read_to_string(root.join("stderr")).unwrap_or_default()
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(Path::new(&said.file), root.join("tools/tools.json"));
    let until = Instant::now() + Duration::from_secs(10);
    while root.join("tools/holds.json").exists() {
        assert!(Instant::now() < until, "the old holds.json left");
        std::thread::sleep(Duration::from_millis(50));
    }
}
