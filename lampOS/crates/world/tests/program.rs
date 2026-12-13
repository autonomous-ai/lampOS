//! lamp-world as the lamp runs it: its names on the bus, and the program
//! itself started with its switch on and stopped as systemd stops it
//! (#9161, Reviewer-three: `lamp-world` as a publisher name was refused, so
//! it could not start, and the tests of its parts never started it).
use lamp_bus::Bus;
use lamp_msgs::{Diagnostic, WorldState};
use std::io::{self, Read};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// A bus of its own under a short path in `/tmp`: a subscriber's socket
/// path must fit a Unix socket address. Removed when the test ends.
fn root(prefix: &str) -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in("/tmp")
        .unwrap()
}

/// Every name lamp-world takes on the bus is one the bus takes. The bus's
/// own check (`[a-z][a-z0-9_]{0,31}`) is reached through a real publisher
/// and subscriber, so the rule is never copied here.
#[test]
fn every_name_lamp_world_takes_on_the_bus_is_one_the_bus_takes() {
    let root = root("wbn");
    let bus = Bus::new(root.path()).unwrap();
    for name in lamp_world::PUBLISHERS {
        if let Err(error) =
            bus.publisher_declared(WorldState::TOPIC, &WorldState::declaration(), name)
        {
            panic!("the bus refuses publisher {name:?}: {error}");
        }
    }
    for name in lamp_world::SUBSCRIBERS {
        if let Err(error) = bus.subscribe_typed(WorldState::TOPIC, name, WorldState::TYPE) {
            panic!("the bus refuses subscriber {name:?}: {error}");
        }
    }
}

#[test]
fn the_old_publisher_name_is_refused_by_the_bus() {
    let root = root("wbo");
    let bus = Bus::new(root.path()).unwrap();
    let error = bus
        .publisher_declared(WorldState::TOPIC, &WorldState::declaration(), "lamp-world")
        .err()
        .unwrap();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{error}");
    assert!(error.to_string().contains("publisher name"), "{error}");
}

/// The running program, ended if a test fails before it stops it.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Running {
    fn stderr(&mut self) -> String {
        let mut text = String::new();
        if let Some(mut stderr) = self.0.stderr.take() {
            let _ = stderr.read_to_string(&mut text);
        }
        text
    }
}

/// The program's own entry with the product unit's setting, against a bus of its own:
/// it starts, says one moment on `world/state` under its name, reports on
/// `diagnostics`, and on SIGTERM (systemd's stop) says that it stops on
/// purpose and exits with success.
#[test]
fn with_its_switch_on_it_starts_says_the_moment_and_stops_cleanly() {
    let setting = include_str!("../../../deploy/product/lamp-world.service")
        .lines()
        .filter_map(|line| line.strip_prefix("Environment=LAMP_WORLD="))
        .next_back()
        .expect("the product unit enables the world publisher");
    let root = root("wst");
    let bus = Bus::new(root.path()).unwrap();
    let mut moments = bus
        .subscribe_typed(WorldState::TOPIC, "test", WorldState::TYPE)
        .unwrap();
    let mut reports = bus
        .subscribe_typed(Diagnostic::TOPIC, "test", Diagnostic::TYPE)
        .unwrap();
    let mut world = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-world"))
            .env_clear()
            .env("LAMP_WORLD", setting)
            .args(["--zone", "UTC", "--bus-root"])
            .arg(root.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );

    let deadline = Instant::now() + Duration::from_secs(20);
    let first = loop {
        if let Some(message) = moments.recv(Duration::from_millis(100)).unwrap() {
            break message;
        }
        if let Some(status) = world.0.try_wait().unwrap() {
            panic!(
                "lamp-world ended at its start, {status}: {}",
                world.stderr()
            );
        }
        assert!(Instant::now() < deadline, "no world/state in 20 s");
    };
    assert_eq!(first.header.source, lamp_world::PUBLISHER);
    let moment: WorldState = first.parse().unwrap();
    assert!(moment.check().is_ok(), "{moment:?}");

    let sent = Command::new("kill")
        .args(["-TERM", &world.0.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success(), "kill -TERM: {sent}");
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = world.0.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "still running 10 s after TERM");
        thread::sleep(Duration::from_millis(20));
    };
    assert!(bus.latest(lamp_msgs::MindState::TOPIC).unwrap().is_none());
    let stderr = world.stderr();
    assert!(status.success(), "{status}: {stderr}");
    assert!(stderr.contains("stopped on purpose"), "{stderr}");

    // Its reports: well while it ran, and stopping on purpose last.
    let mut said = Vec::new();
    while let Some(message) = reports.recv(Duration::from_millis(200)).unwrap() {
        if message.header.source == lamp_world::PUBLISHER {
            said.push(message.parse::<Diagnostic>().unwrap());
        }
    }
    assert!(
        said.first()
            .is_some_and(|report| report.name == "world" && !report.is_stopping()),
        "{said:?}"
    );
    assert!(said.last().is_some_and(Diagnostic::is_stopping), "{said:?}");
}

#[test]
fn draft_mind_publishes_a_typed_latest_on_a_private_bus() {
    use lamp_msgs::MindState;
    let dir = root("wm");
    let bus = Bus::new(dir.path()).unwrap();
    let mut reader = bus
        .subscribe_typed(MindState::TOPIC, "test", MindState::TYPE)
        .unwrap();
    let start = Instant::now();
    let mut child = Running(
        Command::new(env!("CARGO_BIN_EXE_lamp-world"))
            .env_clear()
            .env("LAMP_WORLD", "on")
            .args(["--mind", "--zone", "UTC", "--bus-root"])
            .arg(dir.path())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut times = Vec::new();
    for _ in 0..4 {
        let m = reader
            .recv(Duration::from_secs(5))
            .unwrap()
            .unwrap_or_else(|| panic!("missing world/mind, child {:?}", child.0.try_wait()));
        let v = m.parse::<MindState>().unwrap();
        assert!(v.quiet_hours.is_some());
        assert!(v.people_in_view.is_none() && v.mic_muted.is_none());
        assert_eq!(m.header.clock.as_deref(), bus.this_boot());
        assert_eq!(m.header.expires_ms, Some(3000));
        times.push(start.elapsed());
    }
    eprintln!(
        "launch to first view {:?}, subsequent intervals {:?}",
        times[0],
        times.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>()
    );
    assert!(bus.latest(MindState::TOPIC).unwrap().is_some());
    assert!(bus.latest(WorldState::TOPIC).unwrap().is_some());
}
