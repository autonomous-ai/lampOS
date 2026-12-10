//! `cargo run --release -p lamp-sim --example sounds_check -- BIN_DIR [SECONDS]`: the `LAMP_SOUNDS=on` chain with a SYNTHETIC
//! microphone and no host device, for a run with no key and no sound of anyone's. The real lamp-ears and lamp-name are started with the
//! launch lamp-sim gives them (`sounds::ears`, `sounds::name`), on a fresh bus, beside the stand-in voice (which says the same
//! `voice/privacy` lease a keyless virtual lamp does) and the microphone's own clock (`mic_feed`). The sound is made here, in memory:
//! a quiet room of noise, one click, a tone, a noise burst. Nothing is recorded, written or kept, and no speech is made, so the name is
//! checked only for silence. It prints what the topics carried and the processes' CPU and memory.
use lamp_bus::Bus;
use lamp_msgs::{BodySound, NameHeard, RoomSound, SoundClasses, SuddenSound};
use lamp_sim::{mic_feed, sounds, voice};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// A cheap deterministic noise, so a run is the same every time.
struct Noise(u64);
impl Noise {
    fn next(&mut self, amplitude: i32) -> i16 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 % (2 * amplitude as u64 + 1)) as i64 - i64::from(amplitude)) as i16
    }
}

fn block(at_ms: u64, noise: &mut Noise) -> Vec<u8> {
    let mut samples = Vec::with_capacity(320);
    for k in 0..320u64 {
        let t = (at_ms * 16 + k) as f64 / 16_000.0;
        let sample = match at_ms {
            12_000..12_020 => noise.next(24_000),
            15_000..17_000 => (8_000.0 * (2.0 * std::f64::consts::PI * 440.0 * t).sin()) as i16,
            19_000..21_000 => noise.next(12_000),
            _ => noise.next(40),
        };
        samples.push(sample);
    }
    samples.iter().flat_map(|s| s.to_le_bytes()).collect()
}

fn ticks(pid: u32) -> Option<(u64, u64)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after = stat
        .rsplit_once(')')?
        .1
        .split_whitespace()
        .collect::<Vec<_>>();
    let cpu = after.get(11)?.parse::<u64>().ok()? + after.get(12)?.parse::<u64>().ok()?;
    let rss = std::fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?;
    Some((cpu, rss))
}

fn start(launch: &sounds::Launch) -> std::io::Result<Child> {
    let mut command = Command::new(&launch.program);
    command.args(&launch.args).stdin(Stdio::null());
    for (name, value) in &launch.env {
        command.env(name, value);
    }
    command.spawn()
}

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let bin = PathBuf::from(args.next().expect("BIN_DIR"));
    let seconds: u64 = args.next().map_or(30, |s| s.parse().expect("SECONDS"));
    let root = PathBuf::from(format!("/tmp/lsc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root)?;
    let bus_root = root.join("bus");
    let bus = Bus::new(&bus_root)?;
    let models =
        std::env::var_os("LAMP_SIM_MODELS").map_or_else(|| root.join("models"), PathBuf::from);
    let fetched = Instant::now();
    sounds::ensure_weights(&models).map_err(std::io::Error::other)?;
    println!(
        "weights ready in {:.1} s ({})",
        fetched.elapsed().as_secs_f64(),
        models.display()
    );
    let say = root.join("say.sock");
    let voice_bus = bus.clone();
    std::thread::spawn(move || voice::serve_say(&say, &voice_bus));
    let feed = mic_feed::start(&bus)?;
    // Subscribed before the programs start, so nothing is missed.
    let mut classes = bus.subscribe_typed(SoundClasses::TOPIC, "check", SoundClasses::TYPE)?;
    let mut body = bus.subscribe_typed(BodySound::TOPIC, "check", BodySound::TYPE)?;
    let mut sudden = bus.subscribe_typed(SuddenSound::TOPIC, "check", SuddenSound::TYPE)?;
    let mut level = bus.subscribe_typed(RoomSound::TOPIC, "check", RoomSound::TYPE)?;
    let mut name = bus.subscribe_typed(NameHeard::TOPIC, "check", NameHeard::TYPE)?;
    let started = Instant::now();
    let yes = sounds::give_yes(&root)?;
    let mut ears = start(&sounds::ears(&bin, &bus_root, &models, &yes))?;
    let mut hear = start(&sounds::name(&bin, &bus_root, &models))?;
    let (ears_pid, name_pid) = (ears.id(), hear.id());
    let mut noise = Noise(0x9E37_79B9_7F4A_7C15);
    let (mut levels, mut scored, mut unavailable, mut bodies, mut names) =
        (0u32, 0u32, 0u32, 0u32, 0u32);
    let (mut first_class_s, mut loudest) = (None::<f64>, [0f32; 4]);
    let mut suddens: Vec<f64> = Vec::new();
    let (mut ears_at, mut name_at) = (None, None);
    let run = Instant::now();
    let mut due = run;
    while run.elapsed() < Duration::from_secs(seconds) {
        let at_ms = run.elapsed().as_millis() as u64;
        feed.give(block(at_ms - at_ms % 20, &mut noise));
        due += Duration::from_millis(20);
        let wait = due.saturating_duration_since(Instant::now());
        // Whatever the bus has said meanwhile.
        while let Some(message) = classes.recv(Duration::ZERO)? {
            match message.parse::<SoundClasses>() {
                Ok(SoundClasses::Scored { scores, .. }) => {
                    scored += 1;
                    first_class_s.get_or_insert(run.elapsed().as_secs_f64());
                    loudest[0] = loudest[0].max(scores.speech);
                    loudest[1] = loudest[1].max(scores.music);
                    loudest[2] = loudest[2].max(scores.door);
                    loudest[3] = loudest[3].max(scores.laughter);
                }
                Ok(SoundClasses::Unavailable { .. }) => unavailable += 1,
                Err(_) => {}
            }
        }
        while body.recv(Duration::ZERO)?.is_some() {
            bodies += 1;
        }
        while sudden.recv(Duration::ZERO)?.is_some() {
            suddens.push(run.elapsed().as_secs_f64());
        }
        while level.recv(Duration::ZERO)?.is_some() {
            levels += 1;
        }
        while name.recv(Duration::ZERO)?.is_some() {
            names += 1;
        }
        if at_ms == 5_000 {
            ears_at = ticks(ears_pid);
            name_at = ticks(name_pid);
        }
        std::thread::sleep(wait);
    }
    let (ears_end, name_end) = (ticks(ears_pid), ticks(name_pid));
    let clk = 100.0; // CLK_TCK on Linux
    let window = (seconds.saturating_sub(5)) as f64;
    let cpu = |from: Option<(u64, u64)>, to: Option<(u64, u64)>| match (from, to) {
        (Some(a), Some(b)) => format!(
            "{:.1} % of one core, RSS {} MB",
            100.0 * (b.0 - a.0) as f64 / clk / window,
            b.1 / 1024
        ),
        _ => "not read".to_owned(),
    };
    println!(
        "run {seconds} s, synthetic room: noise, a click at 12.0 s, a 440 Hz tone 15-17 s, a noise burst 19-21 s"
    );
    println!("ears/level messages: {levels}");
    println!(
        "ears/classes: {scored} scored (first at {} s after the feed began), {unavailable} unavailable; highest scores speech {:.2} music {:.2} door {:.2} laughter {:.2}",
        first_class_s.map_or("never".to_owned(), |s| format!("{s:.1}")),
        loudest[0],
        loudest[1],
        loudest[2],
        loudest[3]
    );
    println!("ears/body: {bodies}");
    println!("ears/sudden at (s): {suddens:.2?}");
    println!("name/heard: {names} (a synthetic room is not the name: none expected)");
    println!("lamp-ears: {}", cpu(ears_at, ears_end));
    println!("lamp-name: {}", cpu(name_at, name_end));
    println!(
        "lamp-ears and lamp-name started {:.1} s before the feed began",
        started.elapsed().as_secs_f64() - run.elapsed().as_secs_f64()
    );
    let _ = ears.kill();
    let _ = hear.kill();
    let _ = ears.wait();
    let _ = hear.wait();
    let _ = std::fs::remove_dir_all(&root);
    let _: &Path = &models;
    Ok(())
}
