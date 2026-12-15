//! `skills/catalog` (#10709): the running program says every skill folder it
//! found at its start, and again when one is put on or taken off.
use lamp_bus::Bus;
use lamp_msgs::SkillCatalog;
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(10);

struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn skill(root: &Path, name: &str, tool: &str) {
    let folder = root.join("skills").join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: Says hello for {name}.\n---\n"),
    )
    .unwrap();
    fs::write(
        folder.join("skill.toml"),
        format!(
            "version = \"1.2.0\"\ntool = \"{tool}\"\n[permissions]\nspeak = true\n[[do]]\nsay = \"Say: hello.\"\n"
        ),
    )
    .unwrap();
}

/// The kept catalog once `held` holds of its names, the program's clock
/// skipped past its reload each look.
fn catalog_when(root: &Path, bus: &Bus, held: impl Fn(&[&str]) -> bool) -> SkillCatalog {
    let until = Instant::now() + WAIT;
    loop {
        if let Some(catalog) = bus
            .latest(SkillCatalog::TOPIC)
            .unwrap()
            .map(|message| message.parse::<SkillCatalog>().unwrap())
        {
            let names: Vec<&str> = catalog.skills.iter().map(|s| s.name.as_str()).collect();
            if held(&names) {
                return catalog;
            }
        }
        assert!(
            Instant::now() < until,
            "no catalog as wanted: {}",
            fs::read_to_string(root.join("stderr")).unwrap_or_default()
        );
        if let Ok(mut stream) = UnixStream::connect(root.join("clock.sock")) {
            writeln!(stream, "{{\"skip_us\":{}}}", 2_100_000).unwrap();
            let mut line = String::new();
            BufReader::new(stream.take(1_024))
                .read_line(&mut line)
                .unwrap();
            let _: Value = serde_json::from_str(&line).unwrap();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn the_catalog_is_said_at_the_start_and_again_after_an_install_and_a_remove() {
    let dir = tempfile::Builder::new()
        .prefix("cat")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    fs::create_dir(root.join("state")).unwrap();
    fs::create_dir(root.join("tools")).unwrap();
    skill(root, "tea-time", "tea_time");
    let bus = Bus::new(root.join("bus")).unwrap();
    let _child = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-skills"))
            .env_clear()
            .env("LAMP_SKILLS_ANY_ASKER", "on")
            .env("LAMP_SKILLS_ASK", "skip")
            .env("LAMP_SKILLS_DAILY_FILE", root.join("state/daily.json"))
            .arg("--trust-clock")
            .args(["--zone", "UTC", "--boot-id", "catalog-host"])
            .arg("--dir")
            .arg(root.join("skills"))
            .arg("--bus-root")
            .arg(root.join("bus"))
            .arg("--tools-dir")
            .arg(root.join("tools"))
            .arg("--clock-control")
            .arg(root.join("clock.sock"))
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
    // At the start: the one folder, its metadata and where it is.
    let first = catalog_when(root, &bus, |names| names == ["tea-time"]);
    // Said before it: where the voice reads the skills' tools (#10709).
    let tools = bus
        .latest(lamp_msgs::SkillTools::TOPIC)
        .unwrap()
        .unwrap()
        .parse::<lamp_msgs::SkillTools>()
        .unwrap();
    assert_eq!(Path::new(&tools.file), root.join("tools/tools.json"));
    let tea = &first.skills[0];
    assert!(tea.loads && tea.enabled && !tea.pushed, "{tea:?}");
    assert_eq!(tea.tool.as_deref(), Some("tea_time"));
    assert_eq!(tea.version.as_deref(), Some("1.2.0"));
    assert_eq!(tea.source.as_deref(), Some("other"));
    assert_eq!(tea.description, "Says hello for tea-time.");
    assert_eq!(Path::new(&tea.folder), root.join("skills/tea-time"));
    // A folder put on, and one that does not load, are said at the next load.
    skill(root, "dim-now", "dim_now");
    fs::create_dir_all(root.join("skills/broken")).unwrap();
    let second = catalog_when(root, &bus, |names| {
        names == ["broken", "dim-now", "tea-time"]
    });
    assert!(!second.skills[0].loads && second.skills[0].why.is_some());
    assert_eq!(second.by_tool_or_name("dim_now").unwrap().name, "dim-now");
    // A folder taken off is gone from it.
    fs::remove_dir_all(root.join("skills/tea-time")).unwrap();
    catalog_when(root, &bus, |names| names == ["broken", "dim-now"]);
}
