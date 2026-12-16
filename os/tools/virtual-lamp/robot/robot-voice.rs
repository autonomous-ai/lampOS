// Container-only lamp-sim driver. The usual twin starts a servo bus, ring
// and eyes even on a keyless run. Here only the audio edge is simulated.
use pai_bus::Bus;
use pai_msgs::{Diagnostic, RoomSound, SaidLine};
use std::{collections::BTreeMap, fs, io, path::Path, thread, time::Duration};

// Read raw manifests independently of lamp-skills' eligibility filter.
// The controller checks both CLI and running inventories against these.
fn inventory() -> io::Result<()> {
    let dir = std::env::args_os().nth(1).expect("skills directory");
    let mut manifests = BTreeMap::new();
    for entry in fs::read_dir(dir)? {
        let folder = entry?;
        if folder.file_type()?.is_dir() {
            let name = folder.file_name().into_string().expect("skill name");
            let text = fs::read_to_string(folder.path().join("skill.toml"))?;
            let skill: toml::Table = toml::from_str(&text).map_err(io::Error::other)?;
            manifests.insert(name, skill);
        }
    }
    fs::write("manifests.json", serde_json::to_vec(&manifests)?)
}

fn main() -> io::Result<()> {
    inventory()?;
    let bus = Bus::from_environment()?;
    let _mic = pai_sim::mic_feed::start(&bus)?;
    let mut lines = bus.subscribe_typed(SaidLine::TOPIC, "robot_test", SaidLine::TYPE)?;
    let mut reports =
        bus.publisher_declared(Diagnostic::TOPIC, &Diagnostic::declaration(), "voice")?;
    let voice = bus.clone();
    let server =
        thread::spawn(move || pai_sim::voice::serve_say(Path::new("say.sock"), &voice, false));
    // An idle process or a closed microphone also reports health. Require
    // actual room levels from lamp-ears reading the simulator's silent feed.
    let mut levels = bus.subscribe_typed(RoomSound::TOPIC, "robot_test", RoomSound::TYPE)?;
    let level = levels
        .recv(Duration::from_secs(40))?
        .ok_or_else(|| io::Error::other("lamp-ears published no ears/level"))?;
    let _: RoomSound = level.parse()?;
    drop(levels);
    fs::File::create_new("ears-ready")?;
    while !server.is_finished() {
        if Path::new("say.sock").exists() {
            reports.publish_json(pai_ipc::monotonic_us(), &Diagnostic::ok("voice"))?;
        }
        if let Some(message) = lines.recv(Duration::from_millis(250))? {
            let line: SaidLine = message.parse()?;
            fs::write("spoken", line.text)?;
        }
    }
    server.join().expect("stand-in voice panicked")
}
