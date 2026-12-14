//! `lamp-sim`: the virtual desktop lamp's hardware edge (docs/simulator-lamp.md).
//!
//! lamp-sim run DIR [--bin-dir BIN] [--listen ADDR] [--camera|--camera=always [--camera-gain N] [--camera-warp=off]] [--faces[=mouth,seems,who] [--faces-models DIR] (real faces on the camera's picture, the page's or --camera=always's; on with --full; the weights are fetched once on first use)] [--microphone] [--controls] [--kit[=PORT]]
//!     Starts everything in DIR (short, private, outside a world-writable
//!     folder): the simulated servo bus, the real lamp-body on it, the ring,
//!     the voice and the volume, and the real lamp-control; prints a pairing
//!     code on demand with `lamp-sim code DIR`.
use lamp_sim::{
    camera::{Camera, Warp},
    mic,
    people::People,
    pty::Port,
    ring::Ring,
    senses::Senses,
    servo::Bus,
    stimuli::Stimuli,
    voice,
};
use std::{
    os::unix::{fs::symlink, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command},
    thread,
    time::Duration,
};

/// Every grant, as lamp-control names them: the sim is a developer's own desk
/// lamp, so its pairing gives all of them unless `--grants` says fewer.
const ALL_GRANTS: &str =
    "body,light,speak,speech,look,hear,sound,skills,air,device,camera,microphone,speaker,notes";

/// A short id of the lamp's folder, so that two virtual lamps (or one made
/// again elsewhere) are two lamps to a computer's key store, not one.
fn lamp_name(dir: &Path) -> String {
    let full = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_owned());
    let hash = full
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
        });
    format!("virtual-{:06x}", hash & 0xff_ffff)
}

const USAGE: &str = "usage: lamp-sim people N DIR | hear TEXT DIR | hand DIR | sound music|laughter|door|footsteps DIR | touch tap|pet DIR | button press|long_press DIR | air KEY=VALUE... DIR | clap DIR | push DIR | sat MINUTES DIR (a person in front of the lamp, by hand) | lamp-sim run DIR [--bin-dir BIN] [--listen ADDR] [--camera|--camera=always [--camera-gain N] [--camera-warp=off]] [--microphone] [--controls (the real lamp-controls beside the lamp: controls/state, no slide)] [--kit[=PORT] (the developer kit door for lm and import lamp, 127.0.0.1:8765, no pairing)] [--full (with --kit: the real memory and policy beside the lamp, and real faces on its camera)] [--tasks (a stand-in lamp-tasks for agent.task: no real agent runs)] [--agent (the real agent on your relay key, OpenClaw with no command or file tool; the stand-in without a key)] [--models DIR] [--mujoco SOCKET (the servos follow a MuJoCo world, tools/mujoco)] [--mujoco-world DIR --mujoco-python PATH (lamp-sim starts that world itself)] [--real-voice[=second] (the real lamp-voice: the Live route with your Gemini key, or =second its second route with your team's relay key, or your own DeepSeek, Deepgram and ElevenLabs/OpenAI keys; needs --microphone) [--region CN (with =second: the voice's region file says mainland China, so its first-round limits are the China ones; sim only)]] | lamp-sim code DIR [--grants a,b,...] (default: every grant) | lamp-sim forget-faces DIR (removes the prints and names --faces=who kept) | lamp-sim servo DIR | lamp-sim speech DIR [--listen 127.0.0.1:PORT] [--engine resident|say] [--language en-US] (a local OpenAI-compatible /audio/speech in the host's voice, pcm only, for the real voice's second route; its token in DIR/speech.token; on macOS the resident synthesizer unless --engine say) | lamp-sim listen DIR [--listen 127.0.0.1:PORT] [--whisper http://127.0.0.1:PORT] (a local speech-to-text socket in Deepgram's protocol, before your own whisper-server, for the real voice's second route; its token in DIR/listen.token) | lamp-sim voice-keys (which of your voice keys are set, from the environment, a .env or the file; never a value) | lamp-sim keys set NAME [--stdin] [--no-check] [--fix-mode] | keys remove NAME (an older way to put a voice key in your keys file from a hidden prompt, mode 0600; the relay key goes in a .env: LAMP_RELAY_KEY=...)";

fn option(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|k| args.get(k + 1))
        .cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().skip(1).any(|a| a == "--help" || a == "-h") || args.len() == 1 {
        println!("{USAGE}");
        return;
    }
    // `voice-keys`: which of the developer's voice keys are set, and from where; no lamp folder, never a value.
    if args.get(1).map(String::as_str) == Some("voice-keys") && args.len() == 2 {
        let (text, code) = lamp_sim::keys::report(&|name| std::env::var_os(name));
        if code == 0 {
            print!("{text}");
        } else {
            eprint!("{text}");
        }
        std::process::exit(code);
    }
    // `keys`: the voice keys file, from a hidden prompt (key_store.rs); `keys` alone is `voice-keys`. Never a value in any output.
    if args.get(1).map(String::as_str) == Some("keys") {
        let environment = |name: &str| std::env::var_os(name);
        if args.len() == 2 {
            let (text, code) = lamp_sim::keys::report(&environment);
            if code == 0 {
                print!("{text}");
            } else {
                eprint!("{text}");
            }
            std::process::exit(code);
        }
        let Some(path) = lamp_sim::keys::path_from(&environment) else {
            eprintln!("lamp-sim: no home folder is known (set HOME or LAMPOS_VOICE_KEYS_FILE)");
            std::process::exit(2);
        };
        let from_stdin = args.iter().any(|a| a == "--stdin");
        let mut read_key = |question: &str| {
            if from_stdin {
                lamp_sim::key_store::read_line(&mut std::io::stdin().lock())
            } else {
                lamp_sim::key_store::prompt(question)
            }
        };
        let (text, code) = lamp_sim::key_store::command(&args[2..], &path, "curl", &mut read_key);
        if code == 0 {
            print!("{text}");
        } else {
            eprint!("{text}");
        }
        std::process::exit(code);
    }
    if let Some(done) = stimulus(&args) {
        if let Err(error) = done {
            eprintln!("lamp-sim: {error}");
            std::process::exit(1);
        }
        return;
    }
    let dir = args.get(2).map(PathBuf::from);
    let result = match (args.get(1).map(String::as_str), dir) {
        (Some("servo"), Some(dir)) => servo(&dir),
        (Some("run"), Some(dir)) => run(&dir, &args),
        (Some("code"), Some(dir)) => code(&dir, &args),
        (Some("speech"), Some(dir)) => speech(&dir, &args),
        (Some("listen"), Some(dir)) => listen(&dir, &args),
        (Some("forget-faces"), Some(dir)) => forget_faces(&dir),
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    if let Err(error) = result {
        eprintln!("lamp-sim: {error}");
        if let Some(log) = lamp_sim::quiet::log() {
            lamp_sim::quiet::say(&format!(
                "lamp-sim: the lamp stopped: {error} (log: {})",
                log.display()
            ));
        }
        std::process::exit(1);
    }
}

/// `lamp-sim forget-faces DIR`: removes the prints and names `--faces=who` kept in `DIR/faces`.
fn forget_faces(dir: &Path) -> std::io::Result<()> {
    if lamp_sim::who_here::forget_all(dir)? {
        eprintln!("lamp-sim: the faces the lamp remembered are removed");
    } else {
        eprintln!("lamp-sim: no faces were remembered here");
    }
    Ok(())
}

/// A fresh token for a local service, written to `DIR/NAME` (0600, in a 0700
/// folder made if need be) for the route's credential file: 16 random bytes.
fn new_token(dir: &Path, name: &str) -> std::io::Result<(String, PathBuf)> {
    use std::io::Read;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let mut random = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    let token: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let file = dir.join(name);
    let _ = std::fs::remove_file(&file);
    std::io::Write::write_all(
        &mut std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&file)?,
        format!("{token}\n").as_bytes(),
    )?;
    Ok((token, file))
}

/// `listen DIR [--listen ADDR] [--whisper http://127.0.0.1:PORT]`: the local
/// speech-to-text socket (listen.rs) on loopback, before the developer's own
/// whisper-server, its token written to `DIR/listen.token` (0600). Runs until
/// stopped.
fn listen(dir: &Path, args: &[String]) -> std::io::Result<()> {
    let listen = option(args, "--listen").unwrap_or_else(|| "127.0.0.1:7733".to_owned());
    let address = listen
        .parse()
        .map_err(|_| std::io::Error::other(format!("--listen {listen}: not an address")))?;
    let whisper = option(args, "--whisper").unwrap_or_else(|| "http://127.0.0.1:7734".to_owned());
    let recognizer = lamp_sim::listen::Whisper::at(&whisper)?;
    let listener = lamp_sim::listen::bind(address)?;
    let (token, file) = new_token(dir, "listen.token")?;
    eprintln!(
        "lamp-sim listen: on ws://{} (/ws/audio/transcriptions, /v1/listen; linear16 16 kHz), whisper-server at {whisper}, token in {}",
        listener.local_addr()?,
        file.display()
    );
    lamp_sim::listen::serve(listener, token, std::sync::Arc::new(recognizer))
}

/// `speech DIR [--listen ADDR]`: the local text-to-speech service (speech.rs) on
/// loopback, its token written to `DIR/speech.token` (0600) for the route's
/// TTS credential file. Runs until stopped.
fn speech(dir: &Path, args: &[String]) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    let listen = option(args, "--listen").unwrap_or_else(|| "127.0.0.1:7732".to_owned());
    let address = listen
        .parse()
        .map_err(|_| std::io::Error::other(format!("--listen {listen}: not an address")))?;
    let listener = lamp_sim::speech::bind(address)?;
    let (token, file) = new_token(dir, "speech.token")?;
    let folder = dir.join("speech");
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    // A killed run leaves its ready say's file behind: only the engine's own
    // files (`say-<pid>-<n>.wav`) are cleared, never anything else a folder of
    // that name may hold (nine's P3 on #6954).
    for entry in std::fs::read_dir(&folder)?.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("say-") && name.ends_with(".wav") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    // macOS: the resident synthesizer (apple_speech.rs) unless `--engine say`;
    // it owns the main thread, so the HTTP side runs on another. Elsewhere, say.
    let engine = option(args, "--engine").unwrap_or_else(|| "resident".to_owned());
    if engine != "resident" && engine != "say" {
        return Err(std::io::Error::other(format!(
            "--engine {engine}: resident or say"
        )));
    }
    eprintln!(
        "lamp-sim speech: on http://{} (POST /audio/speech, pcm), token in {}, engine {}",
        listener.local_addr()?,
        file.display(),
        if cfg!(target_os = "macos") {
            engine.as_str()
        } else {
            "say"
        }
    );
    #[cfg(target_os = "macos")]
    if engine == "resident" {
        let language = option(args, "--language").unwrap_or_else(|| "en-US".to_owned());
        let (resident, lines) = lamp_sim::apple_speech::resident();
        let server = std::thread::Builder::new()
            .name("speech-http".to_owned())
            .spawn(move || {
                lamp_sim::speech::serve(listener, token, std::sync::Arc::new(resident))
            })?;
        lamp_sim::apple_speech::serve_on_main_thread(lines, &language)?;
        return server
            .join()
            .unwrap_or_else(|_| Err(std::io::Error::other("the speech service ended")));
    }
    lamp_sim::speech::serve(
        listener,
        token,
        std::sync::Arc::new(lamp_sim::speech::Say::new(folder)),
    )
}

/// `people N DIR`, `hear TEXT DIR`, `hand DIR`, `air KEY=VALUE... DIR`,
/// `clap DIR`, `push DIR`, `sat MINUTES DIR` (this sitting is that old): what a
/// person in front of the lamp does, written as a file in the lamp's folder
/// for the running lamp to take. None if `args` is not one of these.
fn stimulus(args: &[String]) -> Option<std::io::Result<()>> {
    let (what, rest) = (args.get(1)?.as_str(), &args[2..]);
    // The lamp's folder is the last word.
    let (dir, rest) = rest.split_last()?;
    let mut words = vec![what];
    words.extend(rest.iter().map(String::as_str));
    if words == ["people", "0"] {
        eprintln!(
            "lamp-sim: nobody in view; person.arrived comes from `people 1` only after person.left, which needs 5 s of nobody (arrival itself wants 3 s since the last face; watch.rs)"
        );
    }
    lamp_sim::stimuli::do_word(Path::new(dir), &words)
}

/// The servo bus alone, on a pty linked at `DIR/servo`.
fn servo(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut port = Port::open()?;
    let link = dir.join("servo");
    let _ = std::fs::remove_file(&link);
    symlink(&port.slave, &link)?;
    eprintln!(
        "lamp-sim: servo bus on {} ({})",
        link.display(),
        port.slave.display()
    );
    port.serve(&mut found_bus(&body_counts()?)?, &link, || false)
}

/// Servos found folded at the body counts' home (lamp-fc4b's, or lamp-75c9's): base
/// yaw, shoulder, elbow, head roll, head pitch.
fn found_bus(counts: &lamp_sim::servo::Counts) -> std::io::Result<Bus> {
    // The limits the servos store: a real lamp's spans around this body's home unless `LAMP_SIM_SERVO_RANGES` says (README).
    let ranges = lamp_sim::servo::stored_ranges_from(
        std::env::var("LAMP_SIM_SERVO_RANGES").ok().as_deref(),
        counts,
    )
    .map_err(std::io::Error::other)?;
    Ok(Bus::new(counts.found, ranges))
}

/// The body's counts: `LAMP_SIM_ARM`'s, else lamp-fc4b's, or lamp-75c9's with a MuJoCo world (README).
fn body_counts() -> std::io::Result<lamp_sim::servo::Counts> {
    let args: Vec<String> = std::env::args().collect();
    lamp_sim::servo::counts_for(
        std::env::var("LAMP_SIM_ARM").ok().as_deref(),
        lamp_sim::mujoco::asked(&args),
    )
    .map_err(std::io::Error::other)
}

/// `1,2,3` for `--home` and the like.
fn counts_arg(counts: &[u16]) -> String {
    counts
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// Why `lamp-body` would refuse an ancestor of its lock folder, the rule of
/// `trusted_metadata` in crates/body/src/linux.rs, copied: any group or other
/// write bit (a sticky `/tmp` and a root-owned folder are NOT exempt), and an
/// owner that is neither root nor the user running it. (Its last rule, the lock
/// folder's own mode 0700, is lamp-sim's own `private_dir`.)
fn ancestor_trouble(mode: u32, owner: u32, uid: u32) -> Option<&'static str> {
    if owner != 0 && owner != uid {
        Some("owned by another user")
    } else if mode & 0o022 != 0 {
        Some("writable by group or others")
    } else {
        None
    }
}

/// The first folder above (or at) `path` that `lamp-body` would refuse, and why.
/// The body walks the literal path with no symlink followed (so a path with a
/// link in it fails there whatever it points to); this walks the real path, so
/// it never refuses a folder the body would take.
fn writable_ancestor(path: &Path) -> Option<(PathBuf, u32, &'static str)> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let uid = rustix::process::geteuid().as_raw();
    let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    full.ancestors().find_map(|folder| {
        let metadata = std::fs::metadata(folder).ok()?;
        let mode = metadata.permissions().mode() & 0o7777;
        ancestor_trouble(mode, metadata.uid(), uid).map(|why| (folder.to_owned(), mode, why))
    })
}

fn private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir.join("locks"))?;
    std::fs::create_dir_all(dir.join("state"))?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    std::fs::set_permissions(dir.join("locks"), std::fs::Permissions::from_mode(0o700))?;
    Ok(())
}

/// What it takes to prepare the real voice again: its keys and settings. The voice is started up to three times when it ends right after
/// its start (real_voice.rs `Voice`), and each start writes the key's copy again (the voice's watcher removes it when the voice ends).
struct VoicePlan {
    keys: lamp_sim::keys::Keys,
    second: bool,
    model: String,
    speaker: String,
    home: lamp_sim::real_voice::KeyHome,
    dir: PathBuf,
    bin: PathBuf,
    bus_root: PathBuf,
    /// `--region CN`: written to `DIR/voice/region` after every preparation (a start makes the folder new).
    region: Option<&'static str>,
    /// The lamp's eyes' picture (`sight.jpg`) for the voice's looks and full looks, only when the lamp has the camera grant (`--camera`).
    look_file: Option<PathBuf>,
    /// lamp-tasks' sockets' folder, when the real lamp-tasks serves it (`--tasks-outside`): the voice hands spoken work to it.
    tasks_folder: Option<PathBuf>,
    /// The real lamp-skills, lamp-actions and lamp-schedule run beside lamp-sim (`--services-outside`, the container): only then are the voice's skills and
    /// schedule switches set, as a voice with nothing behind them would offer functions that fail.
    services_outside: bool,
    /// `--faces=...who`: the eyes' request socket the voice asks to remember, forget and say who is at the lamp (who_here.rs).
    who_socket: Option<PathBuf>,
    /// The same-voice model's path, once fetched (second route); the voice is set to use it (real_voice.rs).
    same_voice: Option<PathBuf>,
    /// The real ears and name run beside the lamp: a microphone, and their programs and weights in hand.
    sounds: bool,
    /// `--full`'s lamp-memory: its socket and folder.
    memory: Option<(PathBuf, PathBuf)>,
}

impl VoicePlan {
    fn prepare(&self) -> std::io::Result<lamp_sim::real_voice::Launch> {
        let unix_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis());
        let setup = lamp_sim::real_voice::Setup {
            dir: &self.dir,
            bin: &self.bin,
            bus_root: &self.bus_root,
            model: &self.model,
            speaker: &self.speaker,
            unix_ms,
            home: &self.home,
        };
        let mut launch = if self.second {
            match lamp_sim::real_voice::second_route(&self.keys).map_err(std::io::Error::other)? {
                lamp_sim::real_voice::SecondRoute::Own(own) => {
                    lamp_sim::real_voice::prepare_second(&setup, &own)?
                }
                lamp_sim::real_voice::SecondRoute::Relay(relay) => {
                    lamp_sim::real_voice::prepare_second_relay(&setup, &relay)?
                }
            }
        } else {
            let key = self
                .keys
                .gemini
                .as_ref()
                .ok_or_else(|| std::io::Error::other("no Gemini key"))?;
            lamp_sim::real_voice::prepare(&setup, key)?
        };
        // The preparation made the voice's folder new: the region goes in it now, before the voice starts.
        if let Some(region) = self.region {
            lamp_sim::real_voice::write_region_or_forget_key(&self.dir, region, &launch.key_home)?;
        }
        // lamp-memory beside the lamp (the container's entrypoint starts the product's service and says where its socket is): the voice is told as the
        // product unit tells it, and its conversation thread is kept in the same folder, so a restart finds both.
        // With `--full`, lamp-sim runs lamp-memory itself (kit_parts.rs).
        let outside = |name: &str| {
            std::env::var_os(name)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
        };
        let socket = outside("LAMP_SIM_MEMORY_SOCKET")
            .or_else(|| self.memory.as_ref().map(|(socket, _)| socket.clone()));
        if let Some(socket) = socket {
            launch
                .set
                .extend(lamp_sim::real_voice::memory_environment(&socket));
            let folder = outside("LAMP_SIM_MEMORY_DIR")
                .or_else(|| self.memory.as_ref().map(|(_, folder)| folder.clone()));
            if let Some(folder) = folder {
                let thread = folder.join("thread.json");
                launch.set.retain(|(name, _)| name != "LAMP_THREAD_FILE");
                launch
                    .set
                    .push(("LAMP_THREAD_FILE".to_owned(), thread.display().to_string()));
            }
        }
        // `--faces=who`: the voice asks the simulator's recognition, as it asks a lamp's eyes, to remember and forget a face.
        if let Some(socket) = &self.who_socket {
            launch.set.push((
                lamp_sim::who_here::ENVIRONMENT.to_owned(),
                socket.display().to_string(),
            ));
        }
        if let Some(model) = &self.same_voice {
            launch
                .set
                .extend(lamp_sim::real_voice::same_voice_environment(model));
        }
        // The voice's own say socket is the lamp's (DIR/say.sock, where lamp-control asks), as the product's lamp-voice.service sets LAMP_SAY and
        // LAMP_SAY_SOCKET: a line a computer or a skill says is spoken by the real voice (its relay speech, played in the page), not by lamp-sim's stand-in.
        launch
            .set
            .retain(|(name, _)| name != "LAMP_SAY_SOCKET" && name != "LAMP_SAY");
        launch
            .set
            .extend(lamp_sim::real_voice::say_environment(&self.dir));
        // With the sounds, lamp-name says the name on the bus, so the voice hears a call as the product's unit has it.
        if self.sounds {
            launch.set.extend(lamp_sim::real_voice::name_environment());
        }
        if self.services_outside {
            // The lamp's built-in skills: the voice reads each skill's function from the tools folder lamp-skills keeps (`LAMP_SKILLS_DIR`) and offers them
            // through `use_skill`, as the product unit sets both (the container's entrypoint runs lamp-skills on the same folder).
            launch
                .set
                .retain(|(name, _)| name != "LAMP_SKILLS_DIR" && name != "LAMP_USE_SKILL");
            launch
                .set
                .extend(lamp_sim::real_voice::skills_environment(&self.dir));
            // Timers and reminders: the voice's switches as the product unit sets them, and the lamp-schedule the container runs.
            launch.set.retain(|(name, _)| {
                !name.starts_with("LAMP_SCHEDULE_") && name != "LAMP_TIMER_ASKS_HOW_LONG"
            });
            launch
                .set
                .extend(lamp_sim::real_voice::schedule_environment(&self.dir));
        }
        // Spoken work for the lamp's agent: the voice finds lamp-tasks through its folder and the Harness program the unit names (the container's stub),
        // as the product's unit tells it, so "ask the agent to ..." is offered and handed over instead of "I cannot reach an agent".
        if let Some(folder) = &self.tasks_folder {
            let harness = Path::new("/usr/local/bin/harness");
            if harness.exists() {
                launch
                    .set
                    .extend(lamp_sim::real_voice::tasks_environment(folder, harness));
            }
        }
        // As the product's service sets it: the voice sends the eyes' latest picture (fresh within a second) with a request that is a look.
        // Only with the camera grant; without it no picture exists and none is sent.
        if let Some(file) = &self.look_file {
            // As the product's lamp-voice.service sets them: the working frame, and the full look ("what do you see" is one still the eyes
            // keep in look.jpg for the ask's id) with the eyes' socket the ask goes to. `lamp_sim::eyes` answers it from the same picture.
            let dir = file.parent().unwrap_or(Path::new("."));
            launch.set.extend([
                ("LAMP_EYES_LOOK_FILE".to_owned(), file.display().to_string()),
                (
                    "LAMP_EYES_FULL_LOOK_FILE".to_owned(),
                    dir.join(lamp_sim::eyes::STILL).display().to_string(),
                ),
                (
                    "LAMP_EYES_PERMIT_SOCKET".to_owned(),
                    dir.join(lamp_sim::eyes::SOCKET).display().to_string(),
                ),
            ]);
        }
        // The eyes' stand-in (people.rs) says eyes/near from DIR/people (`lamp-sim people N`, the MuJoCo person) on the
        // sim's bus, which the voice reads (#10152: once a file named here), so news held for a person is told once one is
        // in view.
        Ok(launch)
    }
}

fn run(dir: &Path, args: &[String]) -> std::io::Result<()> {
    private_dir(dir)?;
    if let Some(log) = option(args, "--log") {
        lamp_sim::quiet::to_log(Path::new(&log))?;
    }
    // One absolute folder for the whole lamp: the real voice's files and bus root must be absolute paths.
    let dir = &dir.canonicalize()?;
    // Say it here, not as five silent body restarts: the real lamp-body refuses
    // a lock folder under a folder others can write to.
    if let Some((folder, mode, why)) = writable_ancestor(dir) {
        return Err(std::io::Error::other(format!(
            "{} is {why} (mode {mode:o}): lamp-body refuses a lock folder under it. \
             Make the lamp folder under a private parent, e.g. `mkdir -m 700 ~/.lampsim` and `lamp-sim run ~/.lampsim/b`",
            folder.display()
        )));
    }
    let bin = option(args, "--bin-dir")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf))
                .unwrap_or_default()
        });
    // `--controls` without the binary is said before anything starts.
    if lamp_sim::controls::wanted(args) {
        lamp_sim::controls::present(&bin).map_err(std::io::Error::other)?;
    }
    // `--kit`: the developer kit's door (kit.rs), checked before anything starts.
    let kit_port = lamp_sim::kit::wanted(args).map_err(std::io::Error::other)?;
    if let Some(port) = kit_port {
        lamp_sim::kit::ready(&bin, port).map_err(std::io::Error::other)?;
    }
    // `--agent`: the real agent (agent.rs), or why not, before anything starts.
    let mut agent = None;
    if lamp_sim::agent::wanted(args) {
        match lamp_sim::agent::plan(&bin, &|name| std::env::var_os(name)) {
            Ok(plan) => agent = Some(plan),
            Err(why) => eprintln!("lamp-sim: --agent: {why}; the stand-in answers instead"),
        }
    }
    // The relay key is in use (the real agent, or the voice's second route on it): ask the relay once, off to the side, and say in one
    // line if it refuses the key, is out of quota or does not answer. Never delays the start.
    if agent.is_some() || args.iter().any(|a| a == "--real-voice=second") {
        let keys = lamp_sim::keys::path_from(&|name| std::env::var_os(name)).and_then(|file| {
            lamp_sim::keys::load(&|name| std::env::var_os(name), Some(&file)).ok()
        });
        let relay = keys.filter(|keys| {
            agent.is_some()
                || matches!(
                    lamp_sim::real_voice::second_route(keys),
                    Ok(lamp_sim::real_voice::SecondRoute::Relay(_))
                )
        });
        if let Some(keys) = relay
            && let Some(key) = keys.relay.as_ref().map(|key| key.expose().to_owned())
        {
            let url = keys
                .relay_url
                .as_ref()
                .map(|url| url.expose().trim().to_owned());
            drop(spawn_named("relay check", move || {
                let (line, bad) = lamp_sim::key_store::relay_start("curl", &key, url.as_deref());
                eprintln!("lamp-sim: {line}");
                // A refused key, or a relay that did not answer, is said on the quiet start's terminal too: a developer with a bad
                // key would otherwise never see it. An accepted key stays in the log only.
                if bad {
                    lamp_sim::quiet::say(&format!("lamp-sim: {line}"));
                }
            }));
        }
    }
    let listen = option(args, "--listen").unwrap_or_else(|| "127.0.0.1:7731".to_owned());
    // Say so here, not as a pairing failure later: another lamp-sim (or any
    // program) already has the door's address.
    if let Err(error) = std::net::TcpListener::bind(&listen) {
        return Err(std::io::Error::other(format!(
            "cannot listen on {listen}: {error} (another lamp-sim runs there? pick another with --listen 127.0.0.1:PORT)"
        )));
    }
    // In the runtime folder's memory when there is one, as a lamp's is (lamp_sim::real_voice::bus_root): a bus on a busy disk stalls every
    // publish. A stale one of an earlier run of this lamp is removed here, and this run's goes on every way out of `run`; a killed run
    // (SIGKILL) leaves a few small files in the runtime folder until that lamp's next run. `lamp-bus --root` finds it by this name.
    let bus_root =
        lamp_sim::real_voice::bus_root(dir, std::env::var_os("XDG_RUNTIME_DIR").as_deref());
    let _ = std::fs::remove_dir_all(&bus_root);
    let _ = std::fs::create_dir_all(bus_root.parent().unwrap_or(dir));
    let _bus_guard = lamp_sim::real_voice::BusGuard::new(&bus_root);
    // `--real-voice`: the real lamp-voice on the Live route with the developer's Gemini key (real_voice.rs). Said
    // before anything starts when it cannot be; with no key, one line and the stand-in voice as always. The key
    // is read into its file here and dropped (zeroed) at once.
    // `--page-audio`: the page is the lamp's microphone and speaker (page_audio.rs), for a laptop or a container with
    // no host microphone; one microphone only.
    // `--page` (page.rs): the same, and lamp-sim serves the page itself, for the bundle that has no try-it page.
    let page_port = lamp_sim::page::wanted(args).map_err(std::io::Error::other)?;
    let page_audio = page_port.is_some() || args.iter().any(|a| a == "--page-audio");
    // The room's sounds follow the microphone (sounds.rs): the real lamp-ears and lamp-name, with their weights (the product's pins,
    // fetched once, models.rs) before anything starts. Without the programs or the weights, one line and the lamp starts without them.
    let mut sounds = false;
    if page_audio || args.iter().any(|a| a == "--microphone") {
        match lamp_sim::sounds::missing(&bin) {
            Some(why) => eprintln!("{why}"),
            None => {
                match lamp_sim::sounds::ensure_weights(&lamp_sim::faces::models_folder(dir, None)) {
                    Ok(()) => sounds = true,
                    Err(why) => eprintln!("{}", lamp_sim::sounds::without_weights(&why)),
                }
            }
        }
    }
    // `--region CN`: the voice reads a region file; this one says mainland China (said before anything starts when it cannot be).
    let region = lamp_sim::real_voice::region_wanted(args).map_err(std::io::Error::other)?;
    // The eyes' thread and still live as long as `run` does: any way out of it removes them (eyes.rs `Eyes`).
    let mut _eyes = None;
    // Off Linux the real voice does not start: one line, and the stand-in voice answers while the lamp runs.
    let real_voice_here = lamp_sim::real_voice::wanted(args)
        && match lamp_sim::real_voice::off_linux_line() {
            Some(line) => {
                eprintln!("lamp-sim: {line}");
                false
            }
            None => true,
        };
    let (mut real_voice, mut voice_plan) = if real_voice_here {
        lamp_sim::real_voice::check(args, &bin).map_err(std::io::Error::other)?;
        let environment = |name: &str| std::env::var_os(name);
        let file = lamp_sim::keys::path_from(&environment);
        let keys =
            lamp_sim::keys::load(&environment, file.as_deref()).map_err(std::io::Error::other)?;
        // The Live route needs the Gemini key; the second route (`--real-voice=second`) needs the relay key or the three own keys.
        let second = lamp_sim::real_voice::second_wanted(args);
        let second_check = if second {
            Some(lamp_sim::real_voice::second_route(&keys).map(|_| ()))
        } else {
            None
        };
        let ready = match &second_check {
            Some(Ok(())) => true,
            Some(Err(line)) => {
                eprintln!("lamp-sim: {line}; using the stand-in voice");
                false
            }
            None => keys.gemini.is_some(),
        };
        if ready {
            lamp_sim::controls::present(&bin).map_err(std::io::Error::other)?;
            let model = std::env::var(lamp_sim::real_voice::MODEL_ENVIRONMENT)
                .unwrap_or_else(|_| lamp_sim::real_voice::DEFAULT_MODEL.to_owned());
            // The page plays the voice's sound: it is on the bus, whatever the host's speaker variable says.
            // A silent lamp's voice plays onto the bus too, where it is only counted: never straight to a device.
            let speaker = if page_audio || lamp_sim::voice::silent() {
                lamp_sim::bus_speaker::DEVICE.to_owned()
            } else {
                std::env::var(lamp_sim::real_voice::SPEAKER_ENVIRONMENT)
                    .unwrap_or_else(|_| "default".to_owned())
            };
            // The keys' one folder: in memory-backed storage when there is any, and said when not.
            let home =
                lamp_sim::real_voice::key_home(dir, std::env::var_os("XDG_RUNTIME_DIR").as_deref());
            if !home.in_memory {
                eprintln!("lamp-sim: {}", lamp_sim::real_voice::on_disk_line(&home));
            }
            if args
                .iter()
                .any(|a| a == "--camera" || a == "--camera=always")
            {
                _eyes = Some(lamp_sim::eyes::start(dir)?);
            }
            // The same-voice check, on with the second route as the product has it: the model is there (fetched once) and its program is beside
            // the voice, before it starts. Without either the voice runs with no check, and says why. Only for a voice that will run: with no
            // key nothing is fetched.
            let same_voice = if second {
                let models = lamp_sim::faces::models_folder(
                    dir,
                    option(args, "--models").or_else(|| option(args, "--faces-models")),
                );
                lamp_sim::real_voice::same_voice_model(&bin, &models)
                    .map_err(|why| {
                        eprintln!("lamp-sim: the same-voice check is OFF this run: {why}");
                    })
                    .ok()
            } else {
                None
            };
            let plan = VoicePlan {
                keys,
                second,
                model,
                speaker,
                home,
                dir: dir.to_owned(),
                bin: bin.clone(),
                bus_root: bus_root.clone(),
                region,
                tasks_folder: (lamp_sim::tasks::outside(args) || agent.is_some())
                    .then(|| lamp_sim::tasks::folder(dir)),
                // With the kit, lamp-sim runs the lamp's skills, actions and schedule itself: the voice is told of them the same way.
                services_outside: lamp_sim::real_voice::services_outside(args)
                    || kit_port.is_some(),
                sounds,
                memory: lamp_sim::kit_parts::memory_of(&bin, dir, args),
                who_socket: lamp_sim::faces::who_asked(args)
                    .then(|| lamp_sim::who_here::socket_of(dir)),
                same_voice,
                look_file: args
                    .iter()
                    .any(|a| a == "--camera" || a == "--camera=always")
                    .then(|| dir.join("sight.jpg")),
            };
            (Some(plan.prepare()?), Some(plan))
        } else {
            if second_check.is_none() {
                eprintln!(
                    "lamp-sim: {}",
                    lamp_sim::real_voice::no_key_line(file.as_deref())
                );
            }
            (None, None)
        }
    } else {
        (None, None)
    };
    // The key's copy goes on every way out of this function (an error below, a signal's end, the normal end).
    let _key_guard = real_voice
        .as_ref()
        .map(|launch| lamp_sim::real_voice::KeyGuard::new(&launch.key_home));
    // The servo bus, on its own thread.
    let mut port = Port::open()?;
    let link = dir.join("servo");
    let _ = std::fs::remove_file(&link);
    symlink(&port.slave, &link)?;
    let counts = body_counts()?;
    let mut servo_bus = found_bus(&counts)?.pushed_by(dir.join("push"));
    // A MuJoCo world the servos follow (`--mujoco SOCKET`, tools/mujoco): its
    // head camera is the eyes' sight then, in place of the host's camera.
    // lamp-sim's own world (`--mujoco-world`), started and waited for, so that the servos begin where its joints are. If it cannot be had or
    // ends, the lamp runs on with its own model.
    let mut world_part: Option<Child> = None;
    let own = lamp_sim::mujoco::own_world(args, dir).map_err(std::io::Error::other)?;
    let socket = match own {
        None => lamp_sim::mujoco::wanted(args),
        Some((python, given)) => {
            let socket = dir.join("world.sock");
            let _ = std::fs::remove_file(&socket);
            let _ = std::fs::remove_file(dir.join("world.nodraw"));
            match watched_group(python).args(given).spawn() {
                Ok(mut child) => {
                    let until = std::time::Instant::now() + Duration::from_secs(60);
                    while !socket.exists()
                        && std::time::Instant::now() < until
                        && matches!(child.try_wait(), Ok(None))
                    {
                        thread::sleep(Duration::from_millis(50));
                    }
                    world_part = Some(child);
                }
                Err(error) => eprintln!("lamp-sim: the MuJoCo world did not start: {error}"),
            }
            // No socket, no world: the plain lamp, with its stand-in picture for the kit.
            if !socket.exists() {
                eprintln!(
                    "lamp-sim: the MuJoCo world did not come up: the lamp runs with its own model"
                );
                if let Some(mut child) = world_part.take() {
                    if let Some(group) = rustix::process::Pid::from_raw(child.id() as i32) {
                        let _ = rustix::process::kill_process_group(
                            group,
                            rustix::process::Signal::TERM,
                        );
                    }
                    let _ = child.wait();
                }
            }
            socket.exists().then_some(socket)
        }
    };
    let world = socket.map(lamp_sim::mujoco::Link::start);
    if let Some(world) = &world {
        servo_bus = servo_bus.following(world.clone());
    }
    let servo_pose = servo_bus.pose();
    let mut threads = vec![spawn_named("servo bus", move || {
        let _ = port.serve(&mut servo_bus, &link, || false);
    })];
    // The voice and the volume. The bus first: the voice tells its lines on it.
    let bus = lamp_bus::Bus::new(&bus_root)?;
    let (say, act) = (dir.join("say.sock"), dir.join("act.sock"));
    // With the kit: lamp-sim's own lamp-phonon (phonon_run.rs), before the stand-in voice that speaks through it. With no page
    // as the speaker, this computer's plays what it puts on `speaker1/play`.
    if kit_port.is_some()
        && real_voice.is_none()
        && lamp_sim::phonon_run::start(&bin, dir, page_audio)?
        && !page_audio
    {
        let bus = bus.clone();
        threads.push(spawn_named("voice speaker", move || {
            lamp_sim::bus_speaker::run(&bus);
        }));
    }
    {
        // The lamp-expression lamp-sim runs itself (kit.rs), which this voice feeds; the container's own is fed by its real voice.
        let own_expression = kit_port.is_some()
            && !lamp_sim::real_voice::services_outside(args)
            && bin.join("lamp-expression").is_file();
        threads.extend(stand_in_voice(
            real_voice.is_some(),
            own_expression,
            &say,
            &bus,
        ));
        let act = act.clone();
        let actions_bus = bus.clone();
        threads.push(spawn_named("volume socket", move || {
            if let Err(error) = voice::serve_actions(&act, &actions_bus) {
                eprintln!("lamp-sim: the volume socket ended: {error}");
            }
        }));
    }
    // `--tasks`: a stand-in lamp-tasks for `agent.task` (tasks.rs): no real agent runs, and it says so.
    // `--agent` with no agent: the kit's own stand-in answers think slow (kit_stand_ins.rs); with no kit, `--tasks`' one.
    let tasks_stand_in = agent.is_none()
        && (lamp_sim::tasks::wanted(args) || (lamp_sim::agent::wanted(args) && kit_port.is_none()));
    // `--tasks-outside`: the real lamp-tasks serves the same folder (the container), so lamp-control is given it and no stand-in listens.
    let agent_on = agent.is_some();
    let tasks_on = tasks_stand_in || agent_on || lamp_sim::tasks::outside(args);
    if tasks_stand_in {
        let (folder, tasks_bus) = (lamp_sim::tasks::folder(dir), bus.clone());
        threads.push(spawn_named("tasks stand-in", move || {
            if let Err(error) = lamp_sim::tasks::serve(&folder, &tasks_bus) {
                eprintln!("lamp-sim: the tasks stand-in ended: {error}");
            }
        }));
        eprintln!("lamp-sim: --tasks: {}", lamp_sim::tasks::STAND_IN);
    }
    // Skill push: the real `lamp-skills asked` on a socket of ours, as systemd's
    // manage socket starts it on a lamp, if lamp-skills is beside the others;
    // without it skill push is off, as on a lamp that has no helper.
    let skills_bin = bin.join("lamp-skills");
    let manage_on = skills_bin.is_file();
    // `lm skill push` through the kit's door, on this computer only (the container has its own).
    let kit_push =
        if manage_on && kit_port.is_some() && !lamp_sim::real_voice::services_outside(args) {
            Some(lamp_sim::kit_skills::push(&bin, dir)?)
        } else {
            None
        };
    if manage_on {
        let (socket, log) = (dir.join("manage.sock"), dir.join("skills.log"));
        let mut folders = lamp_sim::manage::Folders::in_dir(dir);
        folders.kit = kit_push
            .as_ref()
            .map(|push| (push.stage.clone(), push.flag.clone()));
        threads.push(spawn_named("skills manage socket", move || {
            if let Err(error) = lamp_sim::manage::serve(&socket, &skills_bin, folders, &log) {
                // lamp-control is still given the socket: without a word here,
                // a skill push would just fail (a long lamp folder path is the usual cause).
                eprintln!("lamp-sim: the skills manage socket ended: {error}");
            }
        }));
    } else {
        eprintln!("lamp-sim: no lamp-skills beside lamp-sim: skill.push is off");
    }
    // The ring, before lamp-control asks it anything.
    // One boot id for the ring, lamp-control and lamp-body (lib.rs `boot_id`).
    let clock_id = lamp_sim::boot_id();
    let boot_id = clock_id.clone();
    let mut ring = Ring::on(&bus)?;
    let mut people = People::on(&bus, dir)?;
    let mut stimuli = Stimuli::on(&bus, dir, &clock_id)?;
    let mut senses = Senses::on(&bus, dir, lamp_ipc::monotonic_us())?;
    // Beside the real voice, or the real ears, the microphone is real: no `ears/level` is made up.
    if real_voice.is_some() || sounds {
        senses = senses.beside_real_voice();
    }
    let view = dir.join("ring.json");
    let sight = dir.join("sight.jpg");
    // The picture turns with the head (`--camera-warp=off` leaves it as it is);
    // `--camera-gain=N` makes the head's small turns N times bigger for the camera.
    let gain: f64 = option(args, "--camera-gain")
        .and_then(|g| g.parse().ok())
        .unwrap_or(1.0);
    let warp = (!args.iter().any(|a| a == "--camera-warp=off")).then(|| Warp {
        pose: servo_pose.clone(),
        gain,
    });
    let warp_for_page = warp.clone();
    let mut camera = Camera::new(&sight, warp);
    // The host's camera is off unless asked for. `--camera=always`: open for the
    // lamp's whole life, as the eyes' is (the host's camera light stays on).
    // `--camera`: open while a computer's camera mark is on the ring (the ring
    // renews it every 250 ms while it is held, and one seen in the last 1.5 s
    // counts), and `Camera`'s own hold keeps it open 10 s after the last such
    // moment: about 10 to 11.5 s after the mark is let go. So the host's camera
    // light means someone is looking. It needs lamp-control's
    // `--camera-opens-on-demand`, which is passed. Each picture still goes only
    // while the ring shows the camera's mark.
    let camera_always = args.iter().any(|a| a == "--camera=always");
    // `--page`: the camera is the browser's, opened by the page on the same rule as `--camera` (page.rs); the host's is not opened.
    let page_camera = page_port.is_some();
    let camera_on_mark = !camera_always && (page_camera || args.iter().any(|a| a == "--camera"));
    // The world draws the lamp's view, unless lamp-sim's own says it cannot (a Mac or a Linux with nothing to draw with): then
    // the camera is as with no world. lamp-sim's own world shows the browser's camera on its room's wall; one that is there
    // (`--mujoco SOCKET`) has no wall this lamp knows of.
    let head_camera =
        world.is_some() && !(world_part.is_some() && dir.join("world.nodraw").exists());
    let wall = page_camera && head_camera && world_part.is_some();
    if wall {
        lamp_sim::page::wall_at(&dir.join("screen-feed.sock"));
    } else if page_camera {
        lamp_sim::page::sight_at(&sight, warp_for_page);
    }
    // `--faces[=mouth,seems]`: the eyes' own detector, mesh and reader on the lamp's picture, in place of the stand-in's one fixed face (faces.rs).
    // Off unless asked for: the stand-ins stay the default. It reads `sight.jpg`, so the host's webcam must be open for the lamp's whole life.
    // Whether `--faces=who` started: the eyes then know faces, and the kit gets no know-nobody stand-in.
    let mut recognising = false;
    // Whether the real eyes look through the page's camera: it is then asked for while a page is open.
    let mut eyes_on_page = false;
    let asked = args
        .iter()
        .find(|a| *a == "--faces" || a.starts_with("--faces="));
    // `--full` reads faces too, where the picture can hold one: the browser's camera (on the world's wall when there is a
    // world), or the host's own held open with no world.
    let full_reads = lamp_sim::kit_parts::full(args)
        && ((page_camera && (wall || !head_camera)) || (camera_always && !head_camera));
    if let Some(words) = asked
        .map(String::as_str)
        .or(full_reads.then_some("--faces"))
    {
        let switches = lamp_sim::faces::Switches::parse(words.strip_prefix("--faces="))
            .map_err(std::io::Error::other)?;
        if !camera_always && !page_camera {
            return Err(std::io::Error::other(
                "--faces reads the lamp's picture, so it needs the browser's camera (--page) or --camera=always (the host's webcam open for the lamp's whole life; its light stays on)",
            ));
        }
        if world.is_some() && !wall {
            eprintln!(
                "lamp-sim: --faces with --mujoco reads the head camera's picture, and the MuJoCo person is a capsule and a head with no face on it: nothing will be found. A face is found on the browser's camera or the host's webcam (the plain body)"
            );
        }
        let folder = lamp_sim::faces::models_folder(
            dir,
            option(args, "--models").or_else(|| option(args, "--faces-models")),
        );
        // A model that cannot be had (no network on the first run, a stalled one, a full disk) leaves the lamp running with its stand-in
        // face: real faces are an extra, and the rest of the lamp does not wait for them.
        match lamp_sim::faces::Eyes::start(&sight, &folder, switches, dir) {
            Err(why) => {
                eprintln!("{}", lamp_sim::faces::off_line(&why, &folder, switches.who));
                // Nothing serves the eyes' socket now, so the voice (not started yet) is not told of it, at this start or a later one.
                if let Some(plan) = &mut voice_plan {
                    plan.who_socket = None;
                }
                if let Some(launch) = &mut real_voice {
                    lamp_sim::who_here::not_told(&mut launch.set);
                }
            }
            Ok(eyes) => {
                recognising = switches.who;
                eyes_on_page = page_camera;
                let live = if page_camera {
                    lamp_sim::page::camera_live
                } else {
                    || true
                };
                people = people.seeing(&bus, eyes, switches.seems, live)?;
                if page_camera {
                    eprintln!(
                        "lamp-sim: the page's camera stays on while the page is open, so the lamp can see you (the page's camera switch turns it off; the lamp then goes by the stand-in again)"
                    );
                }
                eprintln!(
                    "lamp-sim: real faces on the lamp's picture{}{}: the eyes' own detector (CPU){}; the head does not follow a face in this version",
                    if switches.mouth {
                        ", their mouths (speaking)"
                    } else {
                        ""
                    },
                    if switches.seems {
                        ", how the near face seems (humans/seems)"
                    } else {
                        ""
                    },
                    if switches.who {
                        ", and who is there (SFace): prints of those who ask the lamp to remember them are kept in DIR/faces/people.json on this computer (no picture is kept); `lamp-sim forget-faces DIR` removes them"
                    } else {
                        ", no picture, print or name kept"
                    }
                );
            }
        }
    }
    // The microphone the same way: only with --microphone. The ears' sound
    // still goes to a computer only while the ring shows its mark.
    let host_microphone = args.iter().any(|a| a == "--microphone");
    if host_microphone && page_audio {
        return Err(std::io::Error::other(
            "--microphone and --page-audio are two microphones: give one",
        ));
    }
    let microphone_on = host_microphone || page_audio;
    // The lamp's microphone streams from here on, one block every 20 ms (silence until a source has sound): a real lamp's
    // microphone does, and the real voice (started last) needs its first block within ~80 ms (mic_feed.rs).
    // The kit's programs read `mic1/audio` too: with `--kit` and no microphone asked for it is that silence, and the host's is not opened.
    let mic_feed = if microphone_on || kit_port.is_some() {
        Some(lamp_sim::mic_feed::start(&lamp_bus::Bus::new(&bus_root)?)?)
    } else {
        None
    };
    // Bound before the microphone's thread, so a taken port ends the start; the link's file goes with the lamp.
    let page = page_port
        .map(|port| lamp_sim::page::Page::bind(dir, port))
        .transpose()?;
    let _page_link = page
        .as_ref()
        .map(|page| lamp_sim::page::LinkGuard(page.link_file().to_owned()));
    if let (true, Some(feed)) = (page_audio, mic_feed.clone()) {
        let bus = lamp_bus::Bus::new(&bus_root)?;
        let socket = dir.join("page-audio.sock");
        threads.push(spawn_named("page audio", move || {
            if let Err(error) = lamp_sim::page_audio::serve(&bus, &feed, &socket) {
                eprintln!("lamp-sim: the page's audio ended: {error}");
            }
        }));
    }
    if let Some(page) = &page {
        let socket = dir.join("page-audio.sock");
        let serving = page.server()?;
        lamp_sim::page::serving_this_lamp();
        if let Some(kit) = kit_port {
            lamp_sim::page::shows_mirror(kit);
        }
        threads.push(spawn_named("page", move || serving.serve(&socket)));
    }
    if let (true, Some(feed)) = (host_microphone, mic_feed) {
        threads.push(spawn_named("microphone", move || {
            if let Err(error) = mic::run(&feed) {
                eprintln!("{}", mic::lost(&error));
            }
            // No microphone is not the lamp's end: the thread stays, so the lamp goes on (a panic still ends it and is seen).
            loop {
                thread::park();
            }
        }));
    }
    // The real voice's speaker on the bus (`LAMP_SIM_VOICE_SPEAKER=bus:speaker1`): lamp-sim plays it on the host,
    // subscribed before the voice starts (bus_speaker.rs).
    let voice_speaker = std::env::var(lamp_sim::real_voice::SPEAKER_ENVIRONMENT).ok();
    if real_voice.is_some()
        && !page_audio
        && (lamp_sim::voice::silent() || lamp_sim::bus_speaker::wanted(voice_speaker.as_deref()))
    {
        let bus = lamp_bus::Bus::new(&bus_root)?;
        threads.push(spawn_named("voice speaker", move || {
            lamp_sim::bus_speaker::run(&bus);
        }));
    }
    // A kit program that reads the camera counts as looking, with `--page` (the browser's camera) and with a MuJoCo world (the
    // simulated head's): the kit's bridge writes this file while one does.
    let kit_wanted_here =
        ((page_camera || head_camera) && kit_port.is_some()).then(|| dir.join("camera.wanted"));
    if let Some(file) = &kit_wanted_here {
        let _ = std::fs::remove_file(file);
    }
    let kit_camera = std::env::var_os(lamp_sim::eyes::KIT_WANTED_ENVIRONMENT)
        .map(std::path::PathBuf::from)
        .or_else(|| kit_wanted_here.clone());
    threads.push(spawn_named("ring", move || {
        let mut tick = 0u32;
        loop {
            if ring.step(&clock_id).is_err() {
                thread::sleep(Duration::from_millis(100));
            }
            // A kit program that looks, or the real eyes on an open page.
            let kit_looking =
                lamp_sim::eyes::kit_wants(kit_camera.as_deref(), std::time::SystemTime::now());
            let eyes_looking = eyes_on_page && lamp_sim::page::connected();
            let marked = ring.camera_marked_us != 0
                && lamp_ipc::monotonic_us().saturating_sub(ring.camera_marked_us) < 1_500_000;
            // A client's mark (`--camera`) or the always switch opens any camera. The voice's permit (the eyes' socket) opens only the SIMULATED head
            // (the MuJoCo world's): the host's own webcam is never opened for the voice's listening, only for a mark or `--camera=always`.
            let (head_open, host_open) = lamp_sim::eyes::camera_open(
                camera_always,
                camera_on_mark,
                marked,
                lamp_sim::eyes::permitted(std::time::SystemTime::now()),
                kit_looking,
            );
            lamp_sim::eyes::note_host(host_open);
            match world.as_ref().filter(|_| head_camera) {
                // The simulated head also draws for a kit program that listens, with no `--camera`: it is nobody's webcam.
                Some(world) => {
                    world.camera(head_open || kit_looking || eyes_looking);
                    if wall {
                        lamp_sim::page::camera_step(head_open || kit_looking || eyes_looking);
                    }
                }
                None if page_camera => {
                    lamp_sim::page::camera_step(host_open || kit_looking || eyes_looking);
                }
                None => camera.step(host_open),
            }
            if tick.is_multiple_of(5) {
                let _ = people.say();
                let _ = people.say_presence();
            }
            let _ = stimuli.step();
            let _ = senses.step(lamp_ipc::monotonic_us(), people.count());
            tick += 1;
            // Whole or not at all, for a reader (a viewer) that looks at any time.
            let temp = view.with_extension("json.tmp");
            if std::fs::write(&temp, ring.view().to_string()).is_ok() {
                let _ = std::fs::rename(&temp, &view);
            }
            thread::sleep(Duration::from_millis(40));
        }
    }));
    // The real body, then the real door.
    let mut children: Vec<Child> = Vec::new();
    let d = |name: &str| dir.join(name).display().to_string();
    // With the kit, and lamp-expression to give them, the body takes its moves (kit_parts.rs).
    let expression = kit_port.is_some()
        && !lamp_sim::real_voice::services_outside(args)
        && bin.join(lamp_sim::kit_parts::EXPRESSION_PROGRAM).is_file();
    let mut body = body_command(&bin, dir, &bus_root, expression, sounds)?.spawn()?;
    thread::sleep(Duration::from_secs(1));
    // `--controls`: the real lamp-controls, which publishes `controls/state` for a real voice (controls.rs);
    // off unless asked. It ends with the lamp, as the others do.
    let mut controls: Option<Child> = if lamp_sim::controls::wanted(args) || real_voice.is_some() {
        let launch =
            lamp_sim::controls::launch(&bin, &bus_root, &boot_id).map_err(std::io::Error::other)?;
        let mut command = watched_group(launch.program);
        command.args(&launch.args);
        for (name, value) in &launch.env {
            command.env(name, value);
        }
        Some(command.spawn()?)
    } else {
        None
    };
    let agent_coming = agent.as_ref().and_then(|plan| plan.coming());
    let mut agent_parts: Vec<Child> = Vec::new();
    if let Some(plan) = agent {
        if let Some(pair) = plan.pairing(dir, &bin, &listen) {
            // Not in `threads`: it ends once paired, and an ended one ends the lamp.
            drop(spawn_named("agent pairing", pair));
        }
        agent_parts = plan.start(dir, &lamp_sim::tasks::folder(dir), &bus_root, &boot_id)?;
        eprintln!(
            "lamp-sim: --agent: OpenClaw is starting, with no command or file tool (logs in {})",
            dir.join("agent").display()
        );
    }
    // The microphone on and the weights in hand: the real lamp-ears and lamp-name, which end with the lamp.
    if sounds {
        let folder = lamp_sim::faces::models_folder(dir, None);
        let yes = lamp_sim::sounds::give_yes(dir)?;
        for launch in [
            lamp_sim::sounds::ears(&bin, &bus_root, &folder, &yes),
            lamp_sim::sounds::name(&bin, &bus_root, &folder),
        ] {
            let mut command = watched_group(launch.program.clone());
            lamp_sim::sounds::apply(&launch, &mut command);
            children.push(command.spawn()?);
        }
        eprintln!("{}", lamp_sim::sounds::TOLD);
    }
    children.push(
        watched_group(bin.join("lamp-control"))
            .env("LAMP_CONTROL", "on")
            // The door's pre-check of a pushed move finds the virtual lamp's own map as its body does (reach.rs): the same
            // switches, the file the body was given, and the body's unit with this user's file (`LAMP_BODY_REACH_MAP_VIRTUAL`,
            // lamp-sim's only), so a far move the body takes is not held to today's reach at the door.
            .env("LAMP_BODY_REACH_MAP", "on")
            .env("LAMP_BODY_APP_REACH", "on")
            .env("LAMP_BODY_REACH_MAP_FILE", dir.join(lamp_sim::reach::FILE))
            .env("LAMP_BODY_REACH_MAP_VIRTUAL", lamp_sim::reach::UNIT)
            .args([
                "serve",
                "--state-dir",
                &d("state"),
                "--listen",
                &listen,
                "--admin-socket",
                &d("a.sock"),
            ])
            .args([
                "--boot-id",
                &boot_id,
                "--name",
                &lamp_name(dir),
                "--bus-root",
                &bus_root.display().to_string(),
            ])
            .args([
                "--mood-socket",
                &d("mood.sock"),
                "--lease-socket",
                &d("lease.sock"),
            ])
            .args([
                "--say-socket",
                &d("say.sock"),
                "--actions-socket",
                &d("act.sock"),
            ])
            .args(["--sight-file", &d("sight.jpg")])
            .args(
                tasks_on
                    .then(|| {
                        [
                            "--tasks-dir".to_owned(),
                            lamp_sim::tasks::folder(dir).display().to_string(),
                        ]
                    })
                    .into_iter()
                    .flatten(),
            )
            .args(camera_on_mark.then_some("--camera-opens-on-demand"))
            .args(
                manage_on
                    .then(|| ["--manage-socket".to_owned(), d("manage.sock")])
                    .into_iter()
                    .flatten(),
            )
            .args(["--microphone", if microphone_on { "on" } else { "off" }])
            // The desk lamp's speaker is the developer's own: a program granted `speaker` may play its sound on the host
            // (the stand-in voice takes the stream; the grant is in every default pairing).
            .args(["--speaker", "on"])
            .env("LAMP_BUS_AUDIO", "on")
            .process_group(0)
            .spawn()?,
    );
    // The kit's door, under the same watcher; "up" is said once it takes a connection.
    let mut kit: Option<Child> = None;
    // The kit's own copy of the picture goes at the lamp's end, on every way out.
    let mut _kit_picture = None;
    // Parts the lamp goes on without (kit_parts.rs).
    let mut extras: Vec<(&str, Child)> = Vec::new();
    if let Some(port) = kit_port {
        let run = lamp_sim::kit::run_folder(dir)?;
        // The lamp's own schedule, expression and controls, where they are beside lamp-sim (kit_parts.rs): before lamp-actions,
        // which offers the timers when the schedule answers.
        if !lamp_sim::real_voice::services_outside(args) {
            let (parts, missing) =
                lamp_sim::kit_parts::parts(&bin, &bus_root, dir, &boot_id, controls.is_none())?;
            for line in missing {
                eprintln!("lamp-sim: {line}");
            }
            for part in parts {
                let child = watched_group(part.program)
                    .args(part.args)
                    .envs(part.env.iter().copied())
                    .spawn()?;
                extras.push((part.name, child));
            }
        }
        if lamp_sim::kit_parts::full(args) && !lamp_sim::real_voice::services_outside(args) {
            let (parts, missing) = lamp_sim::kit_parts::full_parts(&bin, &bus_root, dir)?;
            for line in missing {
                eprintln!("lamp-sim: {line}");
            }
            for part in parts {
                let child = watched_group(part.program)
                    .args(part.args)
                    .envs(part.env.iter().copied())
                    .spawn()?;
                extras.push((part.name, child));
            }
        }
        // What the container's entrypoint starts for itself (it never passes `--kit`): the lamp's own lamp-actions, and stand-ins for the
        // think sockets and, with no camera asked for, the picture (kit_stand_ins.rs).
        if !lamp_sim::real_voice::services_outside(args) {
            match lamp_sim::kit::actions(&bin, &bus_root, dir)? {
                Some((program, given)) => children.push(
                    watched_group(program)
                        .args(given)
                        .env("LAMP_SHORT_DONE", "on")
                        .envs(lamp_sim::kit_parts::actions_environment(&bin, dir))
                        .spawn()?,
                ),
                None => eprintln!(
                    "lamp-sim: no lamp-actions beside lamp-sim: light_colour and the other actions are off"
                ),
            }
        }
        if !lamp_sim::real_voice::services_outside(args) {
            match lamp_sim::kit::expression(&bin, &bus_root, dir, &boot_id)? {
                Some((program, given)) => {
                    let log = std::fs::File::create(dir.join("expression.log"))?;
                    children.push(
                        watched_group(program)
                            .args(given)
                            .env("LAMP_REST_REQUESTS", "on")
                            .stdout(log.try_clone()?)
                            .stderr(log)
                            .spawn()?,
                    );
                }
                None => eprintln!(
                    "lamp-sim: no lamp-expression beside lamp-sim: a skill cannot rest the lamp"
                ),
            }
        }
        if !lamp_sim::real_voice::services_outside(args) {
            match lamp_sim::kit_skills::service(&bin, &bus_root, dir, &boot_id)? {
                Some((program, given)) => {
                    let log = lamp_sim::kit_skills::log(dir)?;
                    children.push(
                        watched_group(program)
                            .args(given)
                            .envs(
                                lamp_sim::kit_skills::SWITCHES
                                    .iter()
                                    .filter_map(|s| s.split_once('=')),
                            )
                            .stdout(log.try_clone()?)
                            .stderr(log)
                            .spawn()?,
                    );
                }
                None => eprintln!("lamp-sim: no built-in skills beside lamp-sim"),
            }
        }
        if !lamp_sim::tasks::outside(args) {
            // With the real agent, think slow is its lamp-tasks'; think fast
            // stays a stand-in (a Mac or laptop has no /run socket of its own).
            let slow = !tasks_stand_in && !agent_on;
            lamp_sim::kit_stand_ins::think(&lamp_sim::tasks::folder(dir), slow)?;
            // While the agent downloads, think slow says so; its lamp-tasks takes these sockets once it is in (agent.rs).
            if agent_coming.as_ref().is_some_and(|mark| mark.is_file()) {
                lamp_sim::kit_stand_ins::tasks_while_coming(&lamp_sim::tasks::folder(dir))?;
            }
            eprintln!(
                "lamp-sim: {}",
                if agent_on {
                    "think slow asks your agent; think fast is a stand-in here and answers a fixed line"
                } else {
                    "think fast and think slow are stand-ins here: no model or agent is asked, each answers a fixed line"
                }
            );
        }
        if !head_camera && (page_camera || (!camera_on_mark && !camera_always)) {
            _kit_picture = Some(lamp_sim::kit_stand_ins::picture(&run)?);
        }
        if !recognising && let Err(error) = lamp_sim::kit_stand_ins::who(&run) {
            eprintln!("lamp-sim: eyes/who has no stand-in: {error}");
        }
        kit = Some(
            watched(bin.join(lamp_sim::kit::PROGRAM))
                .args(lamp_sim::kit::arguments(port, &bus_root, &run))
                .envs(
                    kit_wanted_here
                        .as_ref()
                        .map(|file| ("LAMP_BRIDGE_CAMERA_WANTED", file)),
                )
                .envs(kit_push.iter().flat_map(|push| push.bridge.clone()))
                .process_group(0)
                .spawn()?,
        );
        if lamp_sim::kit::listening(port, Duration::from_secs(5)) {
            eprintln!(
                "lamp-sim: the developer kit is on 127.0.0.1:{port} (no pairing): export LAMP=127.0.0.1:{port}"
            );
        } else {
            eprintln!("lamp-sim: the developer kit's door is not answering on 127.0.0.1:{port}");
        }
    }
    eprintln!(
        "lamp-sim: up on {listen}; pair with: lamp-sim code {}",
        dir.display()
    );
    if let Some(log) = lamp_sim::quiet::log() {
        let page = args.iter().any(|arg| arg.starts_with("--page"));
        if let Some(Ok(link)) = page.then(|| std::fs::read_to_string(dir.join("page.link"))) {
            lamp_sim::quiet::say(&format!("the lamp's page: {}", link.trim()));
        }
        if let Some(port) = kit_port {
            lamp_sim::quiet::say(&format!(
                "in another terminal: export LAMP=127.0.0.1:{port}"
            ));
        }
        lamp_sim::quiet::say(&format!("log: {}", log.display()));
    }
    // What a program can use of the room, said once: the host's camera and microphone are closed unless asked for.
    eprintln!(
        "lamp-sim: speaker stream on; camera {}; microphone {}",
        if camera_always {
            "open always (--camera=always)"
        } else if wall {
            "the simulated head's; the browser's, once its page turns it on, is on the room's wall, while a program is looking"
        } else if page_camera {
            "the browser's, once its page turns it on, while a program is looking"
        } else if camera_on_mark {
            "open while a computer's camera mark is on (--camera)"
        } else {
            "off (start with --camera to turn it on)"
        },
        if page_audio {
            "the browser's, once its page turns it on"
        } else if microphone_on {
            "on (--microphone)"
        } else {
            "off (start with --microphone to turn it on)"
        }
    );
    // Last, so the link is the line left on the screen.
    if let Some(page) = &page {
        page.announce();
    }
    // The real voice, last (it asks the bus and the door's parts): under the same watcher, with the environment
    // real_voice.rs names and none of the switches a desktop must not pass. If it ends, one line and the lamp stays up.
    let mut voice: Option<lamp_sim::real_voice::Voice<'_>> = match (&real_voice, &voice_plan) {
        (Some(first), Some(plan)) => {
            let mut first_launch = Some(first.clone());
            let owner = std::process::id();
            let started = lamp_sim::real_voice::Voice::start(move || {
                // The first start uses what is prepared above; a later one prepares again (new key copy, new session).
                let launch = match first_launch.take() {
                    Some(prepared) => prepared,
                    None => plan.prepare()?,
                };
                let given = lamp_sim::real_voice::environment(&launch, std::env::vars_os());
                let mut command = lamp_sim::real_voice::watched_command(&launch, owner, given);
                command.stderr(std::process::Stdio::piped());
                eprintln!(
                    "lamp-sim: real voice started ({}; session {})",
                    if plan.second {
                        "the second route, the one a customer lamp runs"
                    } else {
                        "the Live route, not a customer lamp's"
                    },
                    launch.session.display()
                );
                command.spawn()
            })?;
            Some(started)
        }
        _ => None,
    };
    // The body is restarted when it ends (a busy laptop can make it miss a
    // servo reply and the real body then stops, as it should), with its why
    // said; more than five times in ten minutes, or the door or a part of lamp-sim
    // ending, ends the lamp.
    let mut restarts: Vec<std::time::Instant> = Vec::new();
    // An interrupt or a TERM ends the lamp the orderly way (the parts, the still and the eyes' socket go), not by being cut off.
    let interrupted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    for signal in [
        signal_hook::consts::SIGINT,
        signal_hook::consts::SIGTERM,
        signal_hook::consts::SIGHUP,
    ] {
        let _ = signal_hook::flag::register(signal, std::sync::Arc::clone(&interrupted));
    }
    loop {
        thread::sleep(Duration::from_millis(500));
        let mut ended = false;
        if interrupted.load(std::sync::atomic::Ordering::Relaxed) {
            eprintln!("lamp-sim: stopped by a signal");
            ended = true;
        }
        if let Some(thread) = threads.iter().find(|t| t.is_finished()) {
            eprintln!(
                "lamp-sim: its {} thread ended (a panic, if nothing was said above)",
                thread.thread().name().unwrap_or("unnamed")
            );
            ended = true;
        }
        if let Ok(Some(status)) = body.try_wait() {
            eprintln!(
                "lamp-sim: lamp-body ended ({status}): {}",
                why_body_ended(dir)
            );
            restarts.retain(|at| at.elapsed() < Duration::from_secs(600));
            if restarts.len() >= 5 {
                eprintln!("lamp-sim: lamp-body ended five times in ten minutes: giving up");
                ended = true;
            } else {
                restarts.push(std::time::Instant::now());
                match body_command(&bin, dir, &bus_root, expression, sounds)
                    .and_then(|mut c| c.spawn())
                {
                    Ok(next) => {
                        body = next;
                        eprintln!("lamp-sim: lamp-body started again");
                    }
                    Err(error) => {
                        eprintln!("lamp-sim: lamp-body did not start again: {error}");
                        ended = true;
                    }
                }
            }
        }
        if children
            .iter_mut()
            .any(|c| matches!(c.try_wait(), Ok(Some(_))))
        {
            eprintln!("lamp-sim: lamp-control ended");
            ended = true;
        }
        // The agent going is not the lamp going: stop its other parts and say where to look.
        if agent_parts
            .iter_mut()
            .any(|c| matches!(c.try_wait(), Ok(Some(_))))
        {
            eprintln!(
                "lamp-sim: --agent: a part of the agent ended, so the lamp goes on without it; see the logs in {}",
                dir.join("agent").display()
            );
            lamp_sim::agent::stop(&mut agent_parts);
        }
        if let Some(running) = voice.as_mut() {
            match running.poll() {
                lamp_sim::real_voice::Poll::Running => {}
                lamp_sim::real_voice::Poll::Again(line) => eprintln!("lamp-sim: {line}"),
                lamp_sim::real_voice::Poll::Gone(line) => {
                    eprintln!("lamp-sim: {line}");
                    // Its watcher has removed the key's copy; this makes sure.
                    if let Some(launch) = &real_voice {
                        lamp_sim::real_voice::remove_key_home(&launch.key_home);
                    }
                    voice = None;
                }
            }
        }
        if let Some(child) = controls.as_mut()
            && matches!(child.try_wait(), Ok(Some(_)))
        {
            eprintln!("lamp-sim: lamp-controls ended");
            ended = true;
        }
        if let Some(child) = world_part.as_mut()
            && matches!(child.try_wait(), Ok(Some(_)))
        {
            eprintln!("lamp-sim: the MuJoCo world ended: the lamp runs on with its own model");
            world_part = None;
        }
        extras.retain_mut(|(name, child)| {
            let gone = matches!(child.try_wait(), Ok(Some(_)));
            if gone {
                eprintln!("lamp-sim: {name} ended; the lamp goes on without it");
            }
            !gone
        });
        if let Some(child) = kit.as_mut()
            && matches!(child.try_wait(), Ok(Some(_)))
        {
            eprintln!("lamp-sim: lamp-bridge ended");
            ended = true;
        }
        if ended {
            // The parts run in their own process groups under a watcher shell:
            // end each group, not only the shell.
            children.push(body);
            children.extend(controls);
            children.extend(kit);
            lamp_sim::agent::stop(&mut agent_parts);
            children.extend(world_part.take());
            children.extend(extras.drain(..).map(|(_, child)| child));
            children.extend(
                voice
                    .as_mut()
                    .and_then(lamp_sim::real_voice::Voice::take_child),
            );
            if let Some(launch) = &real_voice {
                lamp_sim::real_voice::remove_key_home(&launch.key_home);
            }
            end_parts(&mut children, PARTS_CLOSE_WITHIN);
            return Err(std::io::Error::other("the lamp ended"));
        }
    }
}

/// `--gaze` for the MuJoCo head camera: counts of base yaw and head pitch that bring a face from the right and the
/// bottom edge to the middle (atan(tan 30 deg x 4/3) = 37.6 deg and 30 deg, at 4096 counts a turn).
const GAZE: &str = "428,341";

/// The real `lamp-body` on the simulated servo bus; its exit reports go to
/// `DIR/body.log`, one after another.
fn body_command(
    bin: &Path,
    dir: &Path,
    bus_root: &Path,
    expression: bool,
    sounds: bool,
) -> std::io::Result<Command> {
    let counts = body_counts()?;
    let d = |name: &str| dir.join(name).display().to_string();
    // A real V1 lamp's reach (as lamp-75c9's product unit has it): its own map, read and holding, and the app's reach under it,
    // so a computer's hold and look go as far as on that lamp and no farther. The map is written here, this user's, and taken by
    // `--reach-map-owner-self on` (the body's opt-in for the virtual lamp; no product unit passes it).
    let map = lamp_sim::reach::write_map(dir, &counts)?;
    let mut command = watched(bin.join("lamp-body"));
    if expression {
        command.env(lamp_sim::kit_parts::BODY.0, lamp_sim::kit_parts::BODY.1);
    }
    command
        .env("LAMP_BUS", "on")
        .env("LAMP_BUS_ROOT", bus_root)
        .env("LAMP_BODY_REACH_MAP", "on")
        .env("LAMP_BODY_APP_REACH", "on")
        .env("LAMP_BODY_REACH_MAP_FILE", &map)
        // The product's own idle while someone is there (#7301): it stays up and shifts every 20-60 s, from the
        // `room/presence` this sim says (people.rs), instead of folding 90 s after the last request.
        .env("LAMP_BODY_PRESENCE", "on")
        // The product's switch for a lamp whose gaze is not measured; the `--gaze` below (MuJoCo's camera) wins.
        .env("LAMP_BODY_GAZE_DEFAULT", "on")
        .args([
            "--device",
            &d("servo"),
            "--unit-id",
            lamp_sim::reach::UNIT,
            "--lock-directory",
            &d("locks"),
        ])
        .args([
            "--mood-socket",
            &d("mood.sock"),
            "--lease-socket",
            &d("lease.sock"),
        ])
        .args([
            "--reach",
            "150,15,1,250",
            "--speed",
            "300",
            "--servo-speed",
            "1000",
        ])
        .args([
            "--servo-acceleration",
            "60",
            "--stand-share",
            "100",
            "--stand-seconds",
            "6",
        ])
        .args([
            "--awake-seconds",
            "90",
            "--idle",
            "on",
            "--force-limit",
            "600",
        ])
        .args([
            "--home",
            &counts_arg(&counts.home),
            "--folded-arm",
            &counts_arg(&counts.folded_arm),
        ])
        .args([
            "--stand",
            &counts_arg(&counts.stand),
            "--pitch-window",
            "1740,2030",
            "--torque",
            "on",
        ])
        // Where a face is, as lamp-eyes says it on a lamp: the MuJoCo world (`tools/mujoco`) sends the person
        // stand-in's head there from its own geometry; nothing else does. `--gaze`: the MuJoCo head camera's
        // (60 degrees high at 4:3: 37.6 degrees from the middle to the right edge, 30 to the bottom; more yaw turns
        // right, more pitch tips the head down), in counts.
        .args(["--gaze-socket", &d("gaze.sock"), "--gaze", GAZE]);
    command.args(lease_holder(rustix::process::getuid().as_raw()));
    command.args(["--reach-map-owner-self", "on"]);
    // With the real lamp-name on the bus the body turns to a call, as the product unit has it.
    command.args(lamp_sim::sounds::body_arguments(sounds));
    command
        .stdout(
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("body.log"))?,
        )
        .process_group(0);
    Ok(command)
}

/// On a desktop lamp-control runs as the developer, not as `lampos` under
/// systemd, so lamp-body must be told to let this user hold the body (its own
/// opt-in, never passed by a product unit). Root may hold already, and
/// lamp-body refuses the option for uid 0 (a container, `sudo`). A lamp-body
/// from before that option does not start: its reason is in body.log.
fn lease_holder(uid: u32) -> Vec<String> {
    if uid == 0 {
        return Vec::new();
    }
    vec!["--lease-holder-uid".to_owned(), uid.to_string()]
}

/// Why the body ended, from the exit report it printed (`body.stop`), else
/// the last line it wrote.
fn why_body_ended(dir: &Path) -> String {
    let text = std::fs::read_to_string(dir.join("body.log")).unwrap_or_default();
    why_in(&text)
}

/// The reason in a body log: the stop of the last exit report, else (a body that
/// refused to start prints its reason as the report's other fields or as plain
/// text) the last line of the log itself, cut short.
fn why_in(text: &str) -> String {
    let last = text.lines().rev().find(|line| !line.trim().is_empty());
    let stop = last.and_then(|line| {
        let report: serde_json::Value = serde_json::from_str(line).ok()?;
        report["body"]["stop"].as_str().map(str::to_owned)
    });
    match (stop, last) {
        (Some(stop), _) => stop,
        (None, Some(line)) => {
            let line = line.trim();
            let cut: String = line.chars().take(400).collect();
            if line.chars().count() > 400 {
                format!("{cut}...")
            } else {
                cut
            }
        }
        (None, None) => "no exit report".to_owned(),
    }
}

/// A thread with a name, so that the lamp can say which one ended.
/// The stand-in voice on the say socket, and on the bus all a voice says. None beside the real one,
/// whose socket it is (`LAMP_SAY_SOCKET`, VoicePlan): never two publishers, never a made-up privacy
/// reading beside a real one.
fn stand_in_voice(
    real_voice: bool,
    for_expression: bool,
    say: &Path,
    bus: &lamp_bus::Bus,
) -> Option<thread::JoinHandle<()>> {
    if real_voice {
        return None;
    }
    let (say, bus) = (say.to_owned(), bus.clone());
    Some(spawn_named("say socket", move || {
        if let Err(error) = voice::serve_say(&say, &bus, for_expression) {
            eprintln!("lamp-sim: the say socket ended: {error}");
        }
    }))
}

/// How long the parts have to close down before they are killed. lamp-sim serves their servo bus meanwhile, so lamp-body runs its whole
/// rest after a move (2 s and more), and `tools/lamp-sim-check.sh` wants the lamp gone 3 s after the signal, half a second of which is
/// the main loop's own.
const PARTS_CLOSE_WITHIN: Duration = Duration::from_millis(1500);

/// Ends each part's group and returns only when the groups are empty. Waiting for the child alone is not enough: that is the watcher shell,
/// which the TERM ends at once while its part is still closing down, and a part of the old lamp that outlives lamp-sim removes the socket a
/// new lamp has just made at the same path (a restart within a second lost `body/mood`). A group not empty `within` the time is killed.
fn end_parts(children: &mut [Child], within: Duration) {
    let groups: Vec<_> = children
        .iter()
        .filter_map(|child| rustix::process::Pid::from_raw(child.id() as i32))
        .collect();
    for child in children {
        if let Some(group) = rustix::process::Pid::from_raw(child.id() as i32) {
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::TERM);
        }
        let _ = child.wait();
    }
    let until = std::time::Instant::now() + within;
    for group in groups {
        while rustix::process::test_kill_process_group(group) != Err(rustix::io::Errno::SRCH) {
            if std::time::Instant::now() >= until {
                let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

fn spawn_named(name: &str, work: impl FnOnce() + Send + 'static) -> thread::JoinHandle<()> {
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(work)
        .expect("a thread")
}

/// A part of the lamp (`lamp-body`, `lamp-control`) under a shell that stops it
/// when lamp-sim ends, even killed: the parts never outlive their lamp.
fn watched(program: PathBuf) -> Command {
    let mut command = lamp_sim::keys::command("sh");
    command
        .args([
            "-c",
            "\"$@\" & F=$!; \
             while kill -0 \"$OWNER\" 2>/dev/null && kill -0 $F 2>/dev/null; do sleep 1; done; \
             kill $F 2>/dev/null; wait $F 2>/dev/null",
            "lamp-part",
        ])
        .arg(program)
        .env("OWNER", std::process::id().to_string());
    command
}

/// `watched`, in a process group of its own, as the lamp's end-of-run cleanup expects: it sends TERM to the group named by
/// the child's pid, and a shell that leads no group of its own is not found by that, so it would stay until lamp-sim was
/// gone, while lamp-sim waits for it.
fn watched_group(program: PathBuf) -> Command {
    let mut command = watched(program);
    command.process_group(0);
    command
}

/// A pairing code, from the running lamp-control's admin socket.
fn code(dir: &Path, args: &[String]) -> std::io::Result<()> {
    let bin = option(args, "--bin-dir")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf))
                .unwrap_or_default()
        });
    let grants = option(args, "--grants").unwrap_or_else(|| ALL_GRANTS.to_owned());
    let status = watched(bin.join("lamp-control"))
        .args([
            "code",
            "--grants",
            &grants,
            "--admin-socket",
            &dir.join("a.sock").display().to_string(),
        ])
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(
            "lamp-control did not give a code (is `lamp-sim run` running for this DIR?)",
        ))
    }
}

#[cfg(test)]
mod tests {
    /// A part that takes a moment to close down is gone when `end_parts` returns, not a moment after.
    #[test]
    fn the_end_of_a_run_waits_for_a_part_still_closing_down() {
        let mut children = [watched_group(PathBuf::from("/bin/sh"))
            .args(["-c", "trap 'sleep 0.5; exit 0' TERM; sleep 30 & wait"])
            .spawn()
            .unwrap()];
        let group = rustix::process::Pid::from_raw(children[0].id() as i32).unwrap();
        thread::sleep(Duration::from_millis(300));
        let began = std::time::Instant::now();
        super::end_parts(&mut children, Duration::from_secs(10));
        assert!(began.elapsed() >= Duration::from_millis(500));
        assert_eq!(
            rustix::process::test_kill_process_group(group),
            Err(rustix::io::Errno::SRCH)
        );
    }

    /// The end-of-run cleanup ends a watched part by TERM to the group of the child's pid: a part that leads its own group
    /// is gone within seconds, where one that does not stayed (and held lamp-sim's `wait`, and so a CI job, open).
    #[test]
    fn a_watched_part_ends_when_its_own_group_is_ended() {
        let mut child = watched_group(PathBuf::from("/bin/sleep"))
            .arg("30")
            .spawn()
            .unwrap();
        let group = rustix::process::Pid::from_raw(child.id() as i32).unwrap();
        assert_eq!(rustix::process::getpgid(Some(group)).unwrap(), group);
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::TERM);
        let until = std::time::Instant::now() + Duration::from_secs(5);
        let ended = loop {
            if child.try_wait().unwrap().is_some() {
                break true;
            }
            if std::time::Instant::now() > until {
                break false;
            }
            thread::sleep(Duration::from_millis(50));
        };
        if !ended {
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
            let _ = child.wait();
        }
        assert!(
            ended,
            "a watched part did not end within 5 s of its group's TERM"
        );
        // No orphan: the part itself (the shell's background child) and the shell's `sleep` are in the group too, so none is left.
        let empty = || {
            matches!(
                rustix::process::test_kill_process_group(group),
                Err(rustix::io::Errno::SRCH)
            )
        };
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while !empty() && std::time::Instant::now() < until {
            thread::sleep(Duration::from_millis(50));
        }
        if !empty() {
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }
        assert!(
            empty(),
            "a process of a watched part's group was left after its TERM"
        );
    }

    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn the_stand_in_voice_never_runs_beside_the_real_one() {
        let dir = std::path::PathBuf::from(format!("/tmp/lsm-standin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bus = lamp_bus::Bus::new(dir.join("bus")).unwrap();
        let say = dir.join("say.sock");
        assert!(stand_in_voice(true, false, &say, &bus).is_none());
        assert!(!say.exists() && bus.declaration("voice/privacy").unwrap().is_none());
        assert!(stand_in_voice(false, false, &say, &bus).is_some());
        let started = std::time::Instant::now();
        while !say.exists() {
            assert!(started.elapsed() < Duration::from_secs(5), "no say socket");
            thread::sleep(Duration::from_millis(10));
        }
        assert!(bus.declaration("voice/privacy").unwrap().is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The virtual lamp's body gets a real V1 lamp's reach: its own map, read and holding (`LAMP_BODY_REACH_MAP=on`, the file
    /// written into the run's folder, this user's), the app's reach under it, and the body's opt-in to a map owned by this user.
    #[test]
    fn the_body_takes_a_real_lamps_reach_with_its_own_map() {
        let dir = std::env::temp_dir().join(format!("lsm-reach-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let command = body_command(
            Path::new("/nowhere"),
            &dir,
            Path::new("/nowhere/bus"),
            false,
            false,
        )
        .unwrap();
        let env: std::collections::HashMap<_, _> = command
            .get_envs()
            .filter_map(|(key, value)| {
                Some((key.to_str()?.to_owned(), value?.to_str()?.to_owned()))
            })
            .collect();
        assert_eq!(env["LAMP_BODY_REACH_MAP"], "on");
        assert_eq!(env["LAMP_BODY_APP_REACH"], "on");
        let map = dir.join(lamp_sim::reach::FILE);
        assert_eq!(env["LAMP_BODY_REACH_MAP_FILE"], map.display().to_string());
        let args: Vec<_> = command.get_args().filter_map(|arg| arg.to_str()).collect();
        let after = |flag: &str| {
            args.iter()
                .position(|arg| *arg == flag)
                .map(|at| args[at + 1])
        };
        assert_eq!(after("--reach-map-owner-self"), Some("on"));
        assert_eq!(after("--unit-id"), Some(lamp_sim::reach::UNIT));
        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&map).unwrap()).unwrap();
        assert_eq!(written["unit"], lamp_sim::reach::UNIT);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_folder_names_its_own_lamp() {
        let (a, b) = (Path::new("/tmp/lamp-sim-a"), Path::new("/tmp/lamp-sim-b"));
        assert_ne!(lamp_name(a), lamp_name(b));
        assert_eq!(lamp_name(a), lamp_name(a));
        assert!(lamp_name(a).starts_with("virtual-") && lamp_name(a).len() == 14);
    }

    #[test]
    fn a_folder_others_can_write_to_is_named_as_the_lock_folders_trouble() {
        let base = std::env::temp_dir().join(format!("lsm-anc-{}", std::process::id()));
        let inner = base.join("a").join("b");
        std::fs::create_dir_all(&inner).unwrap();
        for folder in [&base, &base.join("a"), &inner] {
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        // Private all the way up to the temp folder itself (usually 1777): the
        // first offender is above `base`, never `inner`.
        let found = writable_ancestor(&inner);
        assert!(
            found
                .as_ref()
                .is_none_or(|(folder, _, _)| !folder.starts_with(&base)),
            "{found:?}"
        );
        std::fs::set_permissions(base.join("a"), std::fs::Permissions::from_mode(0o775)).unwrap();
        let (folder, mode, why) = writable_ancestor(&inner).unwrap();
        assert_eq!(why, "writable by group or others");
        assert_eq!(folder, std::fs::canonicalize(base.join("a")).unwrap());
        assert_eq!(mode, 0o775);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The same table as lamp-body's `lock_directory_policy_rejects_shared_or_untrusted_ancestors`.
    #[test]
    fn the_ancestor_rule_is_lamp_bodys() {
        for mode in [0o777, 0o1777, 0o775, 0o702] {
            assert!(ancestor_trouble(mode, 0, 1000).is_some(), "{mode:o}");
        }
        assert!(ancestor_trouble(0o755, 1001, 1000).is_some());
        assert!(ancestor_trouble(0o755, 0, 1000).is_none());
        assert!(ancestor_trouble(0o700, 1000, 1000).is_none());
        // The final folder's mode is checked by lamp-body alone, on a folder lamp-sim made 0700.
        assert!(ancestor_trouble(0o750, 1000, 1000).is_none());
    }

    #[test]
    fn only_a_user_other_than_root_is_named_to_the_body() {
        assert!(lease_holder(0).is_empty(), "root may hold already");
        assert_eq!(lease_holder(1000), ["--lease-holder-uid", "1000"]);
    }

    #[test]
    fn the_body_log_gives_the_stop_else_its_last_line() {
        assert_eq!(why_in(""), "no exit report");
        assert_eq!(
            why_in("{\"body\":{\"stop\":\"a hand held it\"}}\n"),
            "a hand held it"
        );
        // A body that refused to start: a report with no stop, or plain text.
        let refused = "{\"error\":\"lock directory ancestor is group/world writable\"}\n";
        assert_eq!(why_in(refused), refused.trim());
        assert_eq!(
            why_in("first\nlamp-body: bad flag\n\n"),
            "lamp-body: bad flag"
        );
        let long = "x".repeat(500);
        assert!(why_in(&long).ends_with("...") && why_in(&long).len() < 410);
    }
}
