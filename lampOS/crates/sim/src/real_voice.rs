//! The real `lamp-voice` on a developer's computer (`lamp-sim run DIR --real-voice --microphone`): the
//! voice's LIVE route with one Google (Gemini) key, from `~/.config/lampos/voice-keys.toml` or the
//! environment (`keys.rs`). This is the voice's Live route, not the route a customer lamp runs (every
//! product lamp answers through its second route); `--real-voice=second` starts that second route on the
//! developer's own DeepSeek, Deepgram and ElevenLabs-or-OpenAI keys ([`prepare_second`]).
//!
//! lamp-sim writes the voice's private files in `DIR/voice` (folder 0700, files 0600, gone with the
//! lamp's folder) and starts `lamp-voice serve` with the least argv that starts it. The key goes into
//! ONE file, `gemini.key` in a private folder (`key_home`: `$XDG_RUNTIME_DIR`'s memory-backed storage when there is one, else
//! `DIR/voice/keep`), removed when the run ends or fails; it is never in an argument, in the environment lamp-voice is given,
//! in `provider.json` (which names the file) or in anything lamp-sim prints. Without a key, one plain
//! line says so and nothing starts. Linux only: lamp-voice's capture and speaker workers are ALSA, and
//! its start asks `systemctl` whether the legacy services are idle (`coordinator.rs`
//! `refuse_legacy_owners`).
use crate::keys::Key;
use std::{
    ffi::{OsStr, OsString},
    fs,
    io::{self, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Command,
};

/// The flag that asks for it; off unless given (a key costs money and the microphone is used).
pub const FLAG: &str = "--real-voice";
/// The binary, beside `lamp-control` and `lamp-body`.
pub const PROGRAM: &str = "lamp-voice";
/// Google's own Live endpoint, as `lamp_gemini::GOOGLE_ENDPOINT` (`crates/gemini/src/config.rs`): the one
/// `config.rs`'s `google_credential_file` sends an API key to. The product's `voice-provider.json` names
/// its relay instead, whose key is never a developer's.
pub const ENDPOINT: &str = "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
/// The product's model name (`deploy/product/settings/voice-provider.json`). It may differ on Google's own
/// API; `LAMPOS_VOICE_GEMINI_MODEL` names another, and the first real run settles it.
pub const DEFAULT_MODEL: &str = "gemini-3.8-live";
/// The variable that names another model.
pub const MODEL_ENVIRONMENT: &str = "LAMPOS_VOICE_GEMINI_MODEL";
/// The ALSA device lamp-voice plays to (`--speaker-device`); the host's default unless this names another.
pub const SPEAKER_ENVIRONMENT: &str = "LAMP_SIM_VOICE_SPEAKER";
/// The names `lamp-voice` reads its own keys by (`second_config.rs`): each file in `CREDENTIALS_DIRECTORY`.
const OWN_DEEPSEEK_KEY: &str = "own_deepseek.key";
const OWN_DEEPSEEK_URL: &str = "own_deepseek.url";
const OWN_DEEPGRAM_KEY: &str = "own_deepgram.key";
/// The ONLY names of lamp-sim's own environment that reach the voice, besides what [`launch`] sets by hand: a login's
/// basics, the locale and the sound and session variables a capture and a speaker need. Everything else stays with
/// lamp-sim: a developer's `LAMP_*` switches (the product turns many on, a desktop run none: `docs`/K3), every
/// `LAMPOS_VOICE_*` key, and any other secret their shell holds (a `FOO_TOKEN`). If a real lamp-voice needs another
/// name, the first real run says so.
const PASSED_NAMES: [&str; 19] = [
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "TZ",
    "XDG_RUNTIME_DIR",
    "DBUS_SESSION_BUS_ADDRESS",
    // Behind a proxy, or with a custom CA store, the voice cannot reach Google without these. A proxy URL may carry a
    // password: it is passed to lamp-voice only and never printed.
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "ALL_PROXY",
    "all_proxy",
    "NO_PROXY",
    "no_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    // The voice tells lamp-expression its timing only with this on (the virtual lamp sets it where expression runs).
    "LAMP_EXPRESSION_OUT",
];
/// And the names that start with one of these.
const PASSED_PREFIXES: [&str; 4] = ["LC_", "PULSE_", "PIPEWIRE_", "ALSA_"];

/// `--real-voice=second`: the voice's SECOND route, the one a customer lamp runs, on the developer's own keys.
pub const FLAG_SECOND: &str = "--real-voice=second";

/// Whether `--real-voice` (the Live route) or `--real-voice=second` was given to `lamp-sim run`.
pub fn wanted(args: &[String]) -> bool {
    args.iter().any(|arg| arg == FLAG || arg == FLAG_SECOND)
}

/// Whether it is the second route that was asked for.
pub fn second_wanted(args: &[String]) -> bool {
    args.iter().any(|arg| arg == FLAG_SECOND)
}

/// `--region CN`: the lamp is placed in mainland China, as the backend's ping places a customer lamp there (lamp-cloud keeps the
/// answer in `/var/lib/lampos-cloud/region`; the voice reads it once at its second route's start). `CN` is the one value the
/// voice acts on (longer first-round limits), so it is the one taken.
pub const FLAG_REGION: &str = "--region";

/// The region given with `--region CN` or `--region=CN`: `Ok(None)` without the flag; an error, said before anything starts,
/// for any other value, for no value, or for the flag without `--real-voice=second` (nothing else reads the region).
pub fn region_wanted(args: &[String]) -> Result<Option<&'static str>, String> {
    let equals = format!("{FLAG_REGION}=");
    let given = args.iter().enumerate().find_map(|(at, arg)| {
        if arg == FLAG_REGION {
            Some(args.get(at + 1).map(String::as_str))
        } else {
            arg.strip_prefix(&equals).map(Some)
        }
    });
    let Some(value) = given else {
        return Ok(None);
    };
    if value != Some("CN") {
        return Err(format!(
            "{FLAG_REGION} takes CN (a lamp the backend places in mainland China), the one region the voice acts on; got {}",
            value.map_or_else(|| "nothing".to_owned(), |value| format!("{value:?}"))
        ));
    }
    if !second_wanted(args) {
        return Err(format!(
            "{FLAG_REGION} CN needs {FLAG_SECOND}: the region changes the second route's limits (the Live route has no standby to fall back to)"
        ));
    }
    Ok(Some("CN"))
}

/// The region file the voice reads (`LAMP_REGION_FILE`, `DIR/voice/region`), written after the voice's folder is made new: a
/// start or a restart makes the folder again and removes the file, so this runs after every preparation, before the voice starts.
pub fn write_region(dir: &Path, region: &str) -> io::Result<()> {
    write_private(&dir.join("voice"), "region", &format!("{region}\n")).map(|_| ())
}

/// [`write_region`] after a preparation that has made the key's copy: if the region cannot be written the copy goes
/// with the error, as on the first start no [`KeyGuard`] exists yet to remove it.
pub fn write_region_or_forget_key(dir: &Path, region: &str, key_home: &Path) -> io::Result<()> {
    write_region(dir, region).inspect_err(|_| remove_key_home(key_home))
}

/// Why the real voice is refused off Linux, said as one line. Not a claim that macOS has no
/// lamp-voice: it builds there and takes `bus:` devices; what it waits for is the Mac privacy rule.
fn refused_off_linux() -> String {
    format!(
        "{FLAG} is for Linux only for now: lamp-voice builds on macOS and takes bus devices there, \
         but nothing opens a host microphone on a Mac until the Mac privacy rule is written and read twice (#6811)"
    )
}

/// Why the voice cannot be started with these flags and this bin folder, said before anything starts.
pub fn check(args: &[String], bin: &Path) -> Result<(), String> {
    // The browser as the microphone (`--page-audio`, `--page`): no host microphone is opened, so the Mac's rule is not in play.
    let page = args
        .iter()
        .any(|arg| arg == "--page-audio" || arg == "--page" || arg.starts_with("--page="));
    let host = args.iter().any(|arg| arg == "--microphone");
    if !cfg!(target_os = "linux") && (host || !page) {
        return Err(refused_off_linux());
    }
    if !host && !page {
        return Err(format!(
            "{FLAG} needs --microphone (the host's) or --page-audio (the page's): the voice hears the room through a microphone on the lamp's bus"
        ));
    }
    // `sim-paths`: a look's still and the eyes' `camera/image` file under the lamp's own `/run` (eyes.rs), as a laptop has no `/run`.
    if !bin.join(PROGRAM).is_file() {
        return Err(format!(
            "{FLAG} needs {PROGRAM} in {} (build it: cargo build --release -p lamp-voice --features sim-paths)",
            bin.display()
        ));
    }
    Ok(())
}

/// What the voice's same-voice check needs (the second route runs it, as the product's unit does): `lamp-same-voice` beside the voice (the
/// voice starts it as its own process) and the model, fetched once on first use into `models` from the product's pin (`models.rs`). The
/// model's path, or why there is no check this run.
pub fn same_voice_model(bin: &Path, models: &Path) -> Result<PathBuf, String> {
    if !bin.join(SAME_VOICE_PROGRAM).is_file() {
        return Err(format!(
            "no {SAME_VOICE_PROGRAM} in {} (build it: cargo build --release -p lamp-same-voice)",
            bin.display()
        ));
    }
    crate::models::ensure(models, crate::models::SAME_VOICE)
}

/// The program the voice starts beside itself (`lamp-voice`'s `same_voice::EXECUTABLE`; lamp-sim does not link the voice).
pub const SAME_VOICE_PROGRAM: &str = "lamp-same-voice";

/// What the voice is set to for the check: the three the product's lamp-voice.service sets for the check
/// (`LAMP_SAME_VOICE_MODEL`, `LAMP_SAME_VOICE_FOR=services`, and `LAMP_JOIN_SAME_VOICE=on`, which joins one person's cut words). The
/// prints it makes stay in the voice's memory and are never written.
pub fn same_voice_environment(model: &Path) -> Vec<(String, String)> {
    vec![
        (
            "LAMP_SAME_VOICE_MODEL".to_owned(),
            model.display().to_string(),
        ),
        ("LAMP_SAME_VOICE_FOR".to_owned(), "services".to_owned()),
        ("LAMP_JOIN_SAME_VOICE".to_owned(), "on".to_owned()),
    ]
}

/// The one line when no key is found: where to put it, and what runs instead.
pub fn no_key_line(file: Option<&Path>) -> String {
    format!(
        "no voice key: set main.gemini in {} (or LAMPOS_VOICE_GEMINI_KEY); using the stand-in voice",
        file.map_or_else(
            || "~/.config/lampos/voice-keys.toml".to_owned(),
            |path| path.display().to_string()
        )
    )
}

/// Where the key's one copy lives for the run: lamp-voice reads its credential only from a file, so a
/// private copy is unavoidable, but it is kept in memory-backed storage (`$XDG_RUNTIME_DIR`, a tmpfs the
/// user owns) when there is one, and removed when the voice or lamp-sim ends. Without one it is on the
/// disk, in `DIR/voice/keep`, and lamp-sim says so.
#[derive(Debug, PartialEq, Eq)]
pub struct KeyHome {
    pub path: PathBuf,
    /// In the runtime folder (memory), not under the lamp's folder.
    pub in_memory: bool,
}

/// The key's folder for the lamp in `dir`: `$XDG_RUNTIME_DIR/lamp-sim-voice-<name>-<hash>` when that
/// variable names an absolute folder that is the user's own and mode 0700; else `dir/voice/keep`.
pub fn key_home(dir: &Path, runtime: Option<&OsStr>) -> KeyHome {
    match runtime_folder(dir, runtime, "lamp-sim-voice", 32) {
        Some(path) => KeyHome {
            path,
            in_memory: true,
        },
        None => KeyHome {
            path: dir.join("voice").join("keep"),
            in_memory: false,
        },
    }
}

/// `$XDG_RUNTIME_DIR/<prefix>-<name>-<hash>` for the lamp in `dir`, when that variable names an absolute folder that is the
/// user's own and mode 0700 (memory-backed storage on a lamp's computer); else none.
fn runtime_folder(
    dir: &Path,
    runtime: Option<&OsStr>,
    prefix: &str,
    name_chars: usize,
) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    let runtime = runtime
        .map(Path::new)
        .filter(|path| path.is_absolute())
        .filter(|path| {
            fs::metadata(path).is_ok_and(|info| {
                info.is_dir()
                    && info.uid() == rustix::process::geteuid().as_raw()
                    && info.mode() & 0o077 == 0
            })
        })?;
    let name: String = dir
        .file_name()
        .map_or_else(|| "lamp".to_owned(), |n| n.to_string_lossy().into_owned())
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(name_chars)
        .collect();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    dir.hash(&mut hasher);
    let name = if name.is_empty() {
        String::new()
    } else {
        format!("{name}-")
    };
    Some(runtime.join(format!("{prefix}-{name}{:08x}", hasher.finish() as u32)))
}

/// Where the lamp's bus lives for the run: `$XDG_RUNTIME_DIR/lamp-sim-bus-<name>-<hash>` (memory) when there is one, else `DIR/bus`.
/// A lamp's bus is on tmpfs (`/run/lampos-bus`); on a disk the bus's own filesystem work inside every publish (the presence file
/// rewritten once a second: truncate and rename, and a scan of the subscribers) stalls for 70-120 ms when the disk is busy, which
/// stalled lamp-controls' loop past the privacy reading's 50 ms and the real voice with it.
pub fn bus_root(dir: &Path, runtime: Option<&OsStr>) -> PathBuf {
    // No lamp name in it, and a runtime folder whose own path is long is not used: a Unix socket's address holds 103 bytes and the
    // socket suffix under the bus (`<topic>/subs/<subscriber>.<pid>.<n>.sock`) can use
    // about 56 of them, so a root of up to 44 leaves room.
    runtime_folder(dir, runtime, "lamp-sim-bus", 0)
        .filter(|path| path.as_os_str().len() <= 44)
        .unwrap_or_else(|| dir.join("bus"))
}

/// Removes the run's bus folder when it is dropped, on every way out of `run` (an error, a signal's end, the normal end): the bus is in
/// the runtime folder's memory, where a run's leftovers stay until logout, not in the lamp's own folder that the caller removes.
pub struct BusGuard(PathBuf);

impl BusGuard {
    pub fn new(path: &Path) -> Self {
        Self(path.to_owned())
    }
}

impl Drop for BusGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The line said when the key's copy is on the disk.
pub fn on_disk_line(home: &KeyHome) -> String {
    format!(
        "the key's copy is on disk in {} until lamp-sim ends (no private runtime folder: XDG_RUNTIME_DIR)",
        home.path.display()
    )
}

/// Removes the key's copy (the folder and what it holds); absent is fine.
pub fn remove_key_home(path: &Path) {
    let _ = fs::remove_dir_all(path);
}

/// Removes the key's copy when it is dropped, on every way out (an early `?`, a panic, the end of the run): the copy
/// cannot outlive the code that made it. `prepare` holds one until it has returned a `Launch`, then hands the job to
/// the run (`disarm` returns the folder to keep); `run` holds the next.
pub struct KeyGuard(Option<PathBuf>);

impl KeyGuard {
    pub fn new(path: &Path) -> Self {
        Self(Some(path.to_owned()))
    }

    /// Stops it removing anything (`prepare` succeeded: the caller's own guard takes over).
    pub fn disarm(mut self) {
        self.0 = None;
    }
}

impl Drop for KeyGuard {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            remove_key_home(path);
        }
    }
}

/// One new file in `folder`, mode 0600 (never over an existing one).
fn write_private(folder: &Path, name: &str, text: &str) -> io::Result<PathBuf> {
    let path = folder.join(name);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    file.write_all(text.as_bytes())?;
    Ok(path)
}

/// What to run: the program, its arguments and the variables set (the rest of its environment is [`PASSED_NAMES`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub set: Vec<(String, String)>,
    pub session: PathBuf,
    /// The folder that holds the key's copy (and `provider.json`): removed when the voice ends.
    pub key_home: PathBuf,
}

/// An ALSA device name as `--speaker-device` takes one: 1 to 64 of letters, digits and `: , . _ = -`,
/// starting with a letter or a digit (`crates/voice/src/options.rs`).
pub fn speaker_name_ok(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ":,._=-".contains(c))
}

/// What a start is made of, besides the key: the lamp's folder, the folder of the binaries, the bus root,
/// the model and the speaker (see [`DEFAULT_MODEL`], [`SPEAKER_ENVIRONMENT`]), a unique number for the
/// session folder, and where the key's copy goes.
#[derive(Clone, Copy)]
pub struct Setup<'a> {
    pub dir: &'a Path,
    pub bin: &'a Path,
    pub bus_root: &'a Path,
    pub model: &'a str,
    pub speaker: &'a str,
    pub unix_ms: u128,
    pub home: &'a KeyHome,
}

/// The paths of a [`Setup`] made absolute (lamp-voice refuses a relative `--controls-mute`, `credential_file` or bus
/// root): the lamp's folder, the binaries, the bus root and the key's folder. Nothing is resolved through symbolic
/// links; a relative path is joined to the working directory.
fn absolute_paths(setup: &Setup) -> io::Result<(PathBuf, PathBuf, PathBuf, KeyHome)> {
    Ok((
        std::path::absolute(setup.dir)?,
        std::path::absolute(setup.bin)?,
        std::path::absolute(setup.bus_root)?,
        KeyHome {
            path: std::path::absolute(&setup.home.path)?,
            in_memory: setup.home.in_memory,
        },
    ))
}

/// A model name as `lamp_gemini` takes one: letters, digits, `.`, `_` and `-`, at most 128 (so not `models/...`).
fn model_name_ok(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 128
        && model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// Whether `name` in the voice's folder belongs to its software mute record (`mute.json`, the markers a cut save leaves, and
/// the `.recovered` names those are set aside to; see `MuteRecord` in lamp-controls). That is the lamp's privacy state.
fn mute_state(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy();
    name == "mute.json" || name.starts_with(".mute.json.")
}

/// Whether `mute.json.restart-guard` in `voice` is the guard's own and names the record beside it, as the voice takes it
/// (`restore_guard_marker`, `hand_controls.rs`): a file of two lines, the record's `clock_id` then its `through_us`, over a record
/// that is muted with no reason. The marker alone is not enough: a person's mute is saved with its `through_us` moved on, and if
/// removing the marker failed at that save (`persist_muted` says so) the marker is stale, beside a mute that is the person's.
fn guard_marker_names_the_record(voice: &Path) -> bool {
    let marker = voice.join("mute.json.restart-guard");
    if !marker.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
        return false;
    }
    let (Ok(text), Ok(record)) = (
        fs::read_to_string(&marker),
        fs::read(voice.join("mute.json")),
    ) else {
        return false;
    };
    let mut lines = text.lines();
    let (Some(clock_id), Some(through_us), None) = (lines.next(), lines.next(), lines.next())
    else {
        return false;
    };
    let Ok(record) = serde_json::from_slice::<serde_json::Value>(&record) else {
        return false;
    };
    !clock_id.is_empty()
        && record["muted"] == true
        && record.get("reason").is_none_or(serde_json::Value::is_null)
        && record["clock_id"] == clock_id
        && record["through_us"].as_u64() == through_us.parse().ok()
}

/// `DIR/voice` made new for an attempt: the old attempt's files go (its session, thread and language), the folder is private
/// (0700), and the lamp's software mute stays. A retry or a restart must never bring the voice back unmuted: only the person's
/// own request lifts a mute (`docs/control.md`), and removing the record with the folder was a forgotten mute.
fn fresh_voice_folder(voice: &Path) -> io::Result<()> {
    match fs::symlink_metadata(voice) {
        Ok(found) if found.is_dir() => {
            // The voice's own restart guard (`LAMP_RESTORED_MUTE=on`, see `launch`): every run saves the record MUTED with
            // `mute.json.restart-guard` beside it and lifts both only on a verified clean stop, so a crash leaves them. That mute is
            // the guard's, not the person's, and a virtual lamp has no hand to lift it: kept, the restarted voice found a muted
            // record, started only its serve and privacy workers and left the lamp private for good (the person's Mac, 2 Dec).
            // A mute the person chose has no marker (the voice removes it when one is chosen) and is kept.
            let guards_mute = guard_marker_names_the_record(voice);
            for entry in fs::read_dir(voice)? {
                let entry = entry?;
                if mute_state(&entry.file_name()) && !guards_mute {
                    continue;
                }
                let path = entry.path();
                if entry.file_type()?.is_dir() {
                    fs::remove_dir_all(&path)?;
                } else {
                    fs::remove_file(&path)?;
                }
            }
            fs::set_permissions(voice, fs::Permissions::from_mode(0o700))
        }
        // A link or a file where the folder belongs is not kept.
        Ok(_) => {
            fs::remove_file(voice)?;
            fs::DirBuilder::new().mode(0o700).create(voice)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::DirBuilder::new().mode(0o700).create(voice)
        }
        Err(error) => Err(error),
    }
}

/// The voice's folder `DIR/voice`, its files, and what to start. `key` is written to `gemini.key` and
/// nowhere else; `model` and `speaker` are the choices (see [`DEFAULT_MODEL`], [`SPEAKER_ENVIRONMENT`]).
pub fn prepare(setup: &Setup, key: &Key) -> io::Result<Launch> {
    let (dir_abs, bin_abs, bus_abs, home_abs) = absolute_paths(setup)?;
    let setup = &Setup {
        dir: &dir_abs,
        bin: &bin_abs,
        bus_root: &bus_abs,
        home: &home_abs,
        ..*setup
    };
    let Setup {
        dir,
        model,
        speaker,
        home,
        ..
    } = *setup;
    if !speaker_name_ok(speaker) {
        return Err(io::Error::other(format!(
            "{SPEAKER_ENVIRONMENT} is not an ALSA device name (letters, digits and : , . _ = -, 1 to 64, starting with a letter or digit)"
        )));
    }
    if !model_name_ok(model) {
        return Err(io::Error::other(format!(
            "{MODEL_ENVIRONMENT} is not a model name (letters, digits, . _ - only: write gemini-3.8-live, not models/gemini-3.8-live)"
        )));
    }
    let voice = dir.join("voice");
    // A stale copy from a killed run goes first, then the folders are made private.
    remove_key_home(&home.path);
    fresh_voice_folder(&voice)?;
    fs::DirBuilder::new().mode(0o700).create(&home.path)?;
    // From here the copy exists: any early return below removes it again.
    let guard = KeyGuard::new(&home.path);
    let credential = write_private(&home.path, "gemini.key", key.expose())?;
    let provider = serde_json::json!({
        "endpoint": ENDPOINT,
        "model": model,
        "voice": "Kore",
        "thinking_budget": 0,
        "resumption": "off",
        "credential_file": credential,
        "authentication": "api_key",
    });
    let provider = write_private(&home.path, "provider.json", &provider.to_string())?;
    let language = write_private(&voice, "language", "en\n")?;
    guard.disarm();
    Ok(launch(setup, &provider, &language, Vec::new()))
}

/// The product unit's switches for what the lamp keeps (deploy/product/lamp-voice.service: every `LAMP_MEMORY_*` line, `LAMP_SESSION_PERSON`,
/// `LAMP_SECOND_MEMORY_HITS`, `LAMP_NIGHTLY_ANY_QUIET`, and the memory stack's (#9390) `LAMP_DESK_OWNER_HOLD`, `LAMP_LAMP_LINES_OWNER`,
/// `LAMP_NIGHTLY_RETRY_ONCE`, `LAMP_REFUSED_KEEP_KEEPS_EXCHANGE` and
/// `LAMP_TOLD_DATES`, with `LAMP_NEXT_WEEKDAY_NEXT_WEEK`), the same values, for a virtual lamp that runs the product's own lamp-memory
/// (the container: tools/virtual-lamp/entrypoint.sh). `LAMP_MEMORY_SOCKET` is the one line that differs: where lamp-memory's socket is here.
/// A test below reads the unit and fails when one of these differs from it.
const MEMORY_SWITCHES: &[(&str, &str)] = &[
    ("LAMP_MEMORY_LINK_USED", "on"),
    ("LAMP_MEMORY_NOTE_HABITS", "on"),
    ("LAMP_MEMORY_ROOM_AFTER_FORGET", "on"),
    ("LAMP_MEMORY_ROOM_SPEAKER", "on"),
    ("LAMP_SECOND_MEMORY_HITS", "on"),
    ("LAMP_MEMORY_RULES", "on"),
    ("LAMP_MEMORY_DAYS", "on"),
    ("LAMP_MEMORY_PERSONAL_NEEDS_FACE", "on"),
    ("LAMP_MEMORY_KEEP_ASKED", "on"),
    ("LAMP_MEMORY_OBSERVE", "on"),
    ("LAMP_MEMORY_EVENTS", "on"),
    ("LAMP_MEMORY_THREADS", "on"),
    ("LAMP_MEMORY_FORGET_ALL", "on"),
    ("LAMP_MEMORY_JOURNAL_RESUMES", "on"),
    ("LAMP_MEMORY_EXCHANGE_WAIT", "on"),
    ("LAMP_MEMORY_RENEW_BEFORE_BOUND", "on"),
    ("LAMP_MEMORY_REMEMBER_ONCE", "on"),
    ("LAMP_MEMORY_ROOM_NOT_ASKER", "on"),
    ("LAMP_MEMORY_FORGET_ASKS", "on"),
    ("LAMP_MEMORY_FOLLOWS_FACE", "on"),
    ("LAMP_SESSION_PERSON", "on"),
    ("LAMP_MEMORY_STABLE_ID", "on"),
    ("LAMP_MEMORY_KEEP_HEARD", "on"),
    ("LAMP_MEMORY_TOLD_RANKED", "on"),
    ("LAMP_MEMORY_TOLD_OWN_PRIVATE", "on"),
    ("LAMP_MEMORY_ABOUT_ME_TOLD", "on"),
    ("LAMP_MEMORY_ABOUT_ME_NARROW", "on"),
    ("LAMP_MEMORY_REPLACES", "on"),
    ("LAMP_MEMORY_FORGET_ABOUT", "on"),
    ("LAMP_MEMORY_FORGET_JUST_KEPT", "on"),
    ("LAMP_MEMORY_FORGET_DROPS_TALK", "on"),
    ("LAMP_MEMORY_RECALL_V2", "on"),
    ("LAMP_MEMORY_RECALL_ALSO", "on"),
    ("LAMP_MEMORY_DAY_LINES_NO_WORD", "on"),
    ("LAMP_MEMORY_DOUBT_UNDOES", "on"),
    ("LAMP_MEMORY_UNSURE_NOT_KEPT", "on"),
    ("LAMP_MEMORY_GUEST_MARKED", "on"),
    ("LAMP_MEMORY_STRENGTH", "on"),
    ("LAMP_MEMORY_PROFILE", "on"),
    ("LAMP_MEMORY_NOTE_RICH", "on"),
    ("LAMP_MEMORY_NIGHTLY", "on"),
    ("LAMP_MEMORY_NIGHTLY_PATTERNS", "on"),
    ("LAMP_MEMORY_NIGHTLY_FEELINGS", "on"),
    ("LAMP_MEMORY_TIERS", "shadow"),
    ("LAMP_MEMORY_SEMANTIC", "on"),
    ("LAMP_MEMORY_WEEKLY_CHAPTERS", "on"),
    ("LAMP_DESK_OWNER_HOLD", "on"),
    ("LAMP_LAMP_LINES_OWNER", "on"),
    ("LAMP_NIGHTLY_RETRY_ONCE", "on"),
    ("LAMP_REFUSED_KEEP_KEEPS_EXCHANGE", "on"),
    ("LAMP_MEMORY_OBSERVE_FOLDS", "on"),
    ("LAMP_MEMORY_DONE_YES_AGAIN", "on"),
    ("LAMP_MEMORY_HITS_ROOM_NOT_ASKER", "on"),
    ("LAMP_TOLD_DATES", "on"),
    ("LAMP_NEXT_WEEKDAY_NEXT_WEEK", "on"),
    ("LAMP_MEMORY_ROLE", "on"),
    ("LAMP_MEMORY_HITS_JOURNAL", "on"),
    ("LAMP_MEMORY_HITS_TOLD", "on"),
    ("LAMP_MEMORY_NOTE_NIGHTLY_SUMMARY", "on"),
    ("LAMP_MEMORY_NOTE_ABOUT_MOST", "640"),
    ("LAMP_MEMORY_NIGHTLY_SUMMARY", "on"),
    ("LAMP_NIGHTLY_ANY_QUIET", "on"),
    ("LAMP_MEMORY_HITS_WITHIN_MS", "400"),
    ("LAMP_MEMORY_RECALL_STEM", "on"),
    ("LAMP_MEMORY_TOLD_SAID_DAY", "on"),
    ("LAMP_MEMORY_RECALL_FUSED", "on"),
    ("LAMP_MEMORY_LOOKUP_FOCUS", "on"),
    ("LAMP_MEMORY_OVERALL_SPAN", "on"),
    ("LAMP_MEMORY_HITS_MEANING", "on"),
    ("LAMP_MEMORY_HITS_MEANING_SENTENCE", "on"),
    ("LAMP_MEMORY_TOLD_MEANING", "on"),
    ("LAMP_MEMORY_TOLD_MEANING_FILL", "on"),
    ("LAMP_MEMORY_NOTICED_IN_RANK", "on"),
    ("LAMP_MEMORY_TOLD_LATER_HOLDS", "on"),
    ("LAMP_MEMORY_TOLD_ALIAS", "on"),
    ("LAMP_MEMORY_TOLD_DATED_DAY", "on"),
    ("LAMP_MEMORY_HITS_PLACES_20", "on"),
    ("LAMP_MEMORY_TOLD_FOLLOW", "on"),
];

/// What the voice's environment gets when lamp-memory runs beside the lamp: the product's switches and the socket.
pub fn memory_environment(socket: &Path) -> Vec<(String, String)> {
    let mut set: Vec<(String, String)> = vec![(
        "LAMP_MEMORY_SOCKET".to_owned(),
        socket.display().to_string(),
    )];
    set.extend(
        MEMORY_SWITCHES
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
    );
    set
}

/// The product unit's switches for handing work to the lamp's agent by voice (deploy/product/lamp-voice.service: the `LAMP_TASKS_*` lines that do not need Harness's own
/// sign-in or status, and `LAMP_TASK_NEWS`), the same values, for a virtual lamp whose real lamp-tasks serves `DIR/tasks` (`--tasks-outside`). `LAMP_TASKS_DIR` (the
/// folder of lamp-tasks' sockets) and `LAMP_TASKS_NEEDS` (the Harness program the unit's condition names) are the two lines that differ in value: where they are here.
/// A test below reads the unit and fails when one of these differs from it.
const TASKS_SWITCHES: &[(&str, &str)] =
    &[("LAMP_TASKS_AFTER_NEWS", "on"), ("LAMP_TASK_NEWS", "skill")];

/// Whether `lamp-sim run` was told the real lamp-skills, lamp-actions and lamp-schedule run beside it (`--services-outside`: tools/virtual-lamp/entrypoint.sh
/// passes it when it starts them, so an image without them does not): the voice's skills and schedule switches are set only then.
pub fn services_outside(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--services-outside")
}

/// The lamp's built-in skills for the real voice, as the product unit sets them: `LAMP_USE_SKILL=on` and the folder lamp-skills writes the skills' functions to
/// (`DIR/skills-tools`; `/run/lampos-skills` on a lamp). The skills themselves are in `DIR/skills`, served by the lamp-skills the container's entrypoint runs.
pub fn skills_environment(dir: &Path) -> Vec<(String, String)> {
    vec![
        ("LAMP_USE_SKILL".to_owned(), "on".to_owned()),
        (
            "LAMP_SKILLS_DIR".to_owned(),
            dir.join("skills-tools").display().to_string(),
        ),
        // The lamp's executive (lamp-actions): the voice's own light functions (`set_light`) are read from its folder (`DIR/actions`).
        (
            "LAMP_ACTIONS_DIR".to_owned(),
            dir.join("actions").display().to_string(),
        ),
    ]
}

/// The switches of the product unit's voice for timers and reminders (deploy/product/lamp-voice.service), the same values; a test reads the unit.
const SCHEDULE_SWITCHES: &[(&str, &str)] = &[
    ("LAMP_SCHEDULE_TOOLS", "on"),
    ("LAMP_SCHEDULE_SPEAK", "skill"),
    ("LAMP_TIMER_ASKS_HOW_LONG", "on"),
];

/// Timers and reminders for the real voice: the product's switches, the lamp-schedule socket (`DIR/schedule/call.sock`, the container runs lamp-schedule there)
/// and the folder where a due reminder's words wait for the Reminders skill (`DIR/schedule-delivery`).
pub fn schedule_environment(dir: &Path) -> Vec<(String, String)> {
    let mut set: Vec<(String, String)> = SCHEDULE_SWITCHES
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    set.push((
        "LAMP_SCHEDULE_SOCKET".to_owned(),
        dir.join("schedule").join("call.sock").display().to_string(),
    ));
    set.push((
        "LAMP_SCHEDULE_DELIVERY_DIR".to_owned(),
        dir.join("schedule-delivery").display().to_string(),
    ));
    set
}

/// What the voice's environment gets so that a spoken "ask the agent to ..." goes to the real lamp-tasks: its sockets' folder, the Harness program that makes
/// the part count as installed, and the product's switches.
pub fn tasks_environment(folder: &Path, harness: &Path) -> Vec<(String, String)> {
    let mut set = vec![
        ("LAMP_TASKS_DIR".to_owned(), folder.display().to_string()),
        ("LAMP_TASKS_NEEDS".to_owned(), harness.display().to_string()),
        // The one target the container's targets.json names (tools/virtual-lamp/entrypoint.sh): the lamp's OpenClaw. The product's default alias is `office`.
        ("LAMP_TASKS_TARGET".to_owned(), "lamp".to_owned()),
    ];
    set.extend(
        TASKS_SWITCHES
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
    );
    set
}

/// The real voice's own say service as the product unit sets it (`LAMP_SAY=on`, `LAMP_SAY_SOCKET`): `DIR/say.sock` is the voice's, where lamp-control asks,
/// and lamp-sim's stand-in does not listen there.
pub fn say_environment(dir: &Path) -> Vec<(String, String)> {
    vec![
        ("LAMP_SAY".to_owned(), "on".to_owned()),
        (
            "LAMP_SAY_SOCKET".to_owned(),
            dir.join("say.sock").display().to_string(),
        ),
    ]
}

/// The product unit's switches for the voice's hearing of a call, by name: each is set as `deploy/product/lamp-voice.service` has it, and one the unit no longer
/// has (its behaviour always on) is not set. They matter only when lamp-name says `name/heard`, `name/rising` and `name/near` on the bus, which the virtual lamp
/// has with its microphone on (sounds.rs), and are set then only: with the stand-in default the voice is as it was.
const NAME_SWITCHES: &[&str] = &[
    "LAMP_SECOND_NAME_CARRIES",
    "LAMP_CALL_TAKES_NEXT_LINE",
    "LAMP_CALL_WORDS_OVER_WAIT",
    "LAMP_NAME_NEAR",
    "LAMP_NAME_SECOND_SIGN",
    "LAMP_NAME_SIGN_TIED",
    "LAMP_NAME_HEY_ONLY",
    "LAMP_SIMPLE_CALL",
    "LAMP_NAME_GREETED_STAND_IN",
    "LAMP_MOM_NOT_THE_NAME",
    "LAMP_NAME_AS_A_SENTENCE",
    "LAMP_NAME_SAID_TO_A_PERSON",
    "LAMP_NAME_SURE_OVER_A_PERSON_WORD",
    "LAMP_NAMED_ALWAYS",
    "LAMP_NAME_STAYS_IN_ITS_LINE",
    "LAMP_NAME_START_USUAL",
    "LAMP_NAME_IN_PASSING",
];

/// The unit's `LAMP_NAME*` lines that are NOT a call's: what the lamp keeps of the people it names (a face's name, a note of a name, a rename). Every other `LAMP_NAME*` line
/// of the unit is in [`NAME_SWITCHES`], and a test fails when the unit gains one in neither list.
#[cfg(test)]
const NAME_NOT_A_CALL: &[&str] = &[
    "LAMP_NAMES",
    "LAMP_NAMES_RENAME_ASKED",
    "LAMP_NAMES_RENAME_YES",
    "LAMP_NAME_LEARN_FIX",
    "LAMP_NAME_NOTE",
    "LAMP_NAME_NOTE_BUSY",
];

/// The `Environment=` lines of a unit file, name and value.
fn unit_environment(unit: &str) -> impl Iterator<Item = (&str, &str)> {
    unit.lines()
        .filter_map(|line| line.strip_prefix("Environment="))
        .filter_map(|line| line.split_once('='))
}

/// How the real voice hears a call as a lamp's does: the product unit's own lines for [`NAME_SWITCHES`].
pub fn name_environment() -> Vec<(String, String)> {
    unit_environment(include_str!("../../../deploy/product/lamp-voice.service"))
        .filter(|(name, _)| NAME_SWITCHES.contains(name))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

/// What to start, whichever route: the same argv and the same fenced environment, with `extra` set besides (the second
/// route's switches). `provider` is the file `serve` is given first; `language` is the owner's language file.
fn launch(setup: &Setup, provider: &Path, language: &Path, extra: Vec<(String, String)>) -> Launch {
    let voice = setup.dir.join("voice");
    let session = voice.join(format!("session-{}", setup.unix_ms));
    let path = |name: &str| voice.join(name).display().to_string();
    let mut set = vec![
        ("LAMP_BUS".to_owned(), "on".to_owned()),
        (
            "LAMP_BUS_ROOT".to_owned(),
            setup.bus_root.display().to_string(),
        ),
        ("LAMP_PRIVACY_CONTROLS".to_owned(), "no-slide".to_owned()),
        // The stall ride-outs the product unit sets (`deploy/product/lamp-voice.service`): a virtual lamp runs the voice as a lamp
        // does. Without them a stall of the whole voice over 50 ms (a loaded laptop, as lamp-06c1's SD flush) lapses the privacy
        // lease and ends the voice with "privacy switch unreadable"; with them it is ridden (privacy_gap.rs).
        ("LAMP_PRIVACY_RIDES_STALL".to_owned(), "on".to_owned()),
        ("LAMP_PRIVACY_GAP_RIDE".to_owned(), "on".to_owned()),
        (
            "LAMP_VOICE_UNSTARTED_FRAME_DROP".to_owned(),
            "on".to_owned(),
        ),
        (
            "LAMP_LANGUAGE_FILE".to_owned(),
            language.display().to_string(),
        ),
        ("LAMP_REGION_FILE".to_owned(), path("region")),
        ("LAMP_THREAD_FILE".to_owned(), path("thread.json")),
        // The speech cache and the day's tally in the lamp's own folder, kept between runs (`lamp_voice::sim_state`): a
        // developer's computer may not write the lamp's /var/lib.
        (
            "LAMP_SIM_STATE_DIR".to_owned(),
            setup.dir.join("voice-state").display().to_string(),
        ),
        // No LAMP_RING_EYE: the voice's ring worker (the eye's breath and blink) writes only to the ring's SPI device
        // (ring/src/linux.rs), never to lamp-sim's ring, and starts only with --ring-channel-ceiling, which lamp-sim
        // never passes: on a machine with that device it would drive real hardware (the Reviewer's P2 on #9288).
        // The voice's moods (listening, thinking, speaking) to the sim's lamp-body, as the product unit routes them to
        // /run/lampos-body/mood.sock: without it the body never listens or speaks, so its gaze never turns (the
        // Reviewer's P2 on #9288).
        (
            "LAMP_BODY_MOOD_SOCKET".to_owned(),
            setup.dir.join("mood.sock").display().to_string(),
        ),
        // The restart guard leaves a marker beside the mute record, so a mute it restored can be told from one the person chose
        // (`fresh_voice_folder` clears the first and keeps the second).
        ("LAMP_RESTORED_MUTE".to_owned(), "on".to_owned()),
    ];
    set.extend(extra);
    Launch {
        program: setup.bin.join(PROGRAM),
        args: vec![
            "serve".to_owned(),
            provider.display().to_string(),
            session.display().to_string(),
            "--microphone".to_owned(),
            "mic1".to_owned(),
            "--microphone-device".to_owned(),
            "bus:mic1".to_owned(),
            "--speaker-device".to_owned(),
            setup.speaker.to_owned(),
            // The reference (what the speaker plays, for the echo canceller) follows the capture clock, as both product units
            // pass it (`deploy/product/lamp-voice.service`): the speaker (bus:speaker1) and the microphone (bus:mic1) are
            // two clocks here too, and on the default fixed margin their drift ends the voice with `ReferenceBacklog` or
            // `ReferenceLate` within a minute (seen on lamp-sim: ~56 s).
            // And as the product unit passes them, `--turn-taking duplex --reference-recovery bounded`: a capture loop that is held up
            // with nothing missing is used and counted late, not a fault (reference/recovery.rs); bounded recovery is refused only on
            // `vad-only`. Duplex alone is a pairing the product never runs without its cut-in switches (`LAMP_CUT_IN_*`,
            // `LAMP_FIRST_WORDS`), which stay out here with the other feature switches; the asker's record is always on.
            "--turn-taking".to_owned(),
            "duplex".to_owned(),
            // The turn ends after 600 ms of silence, as the product's unit says: duplex without it falls back to the 1.2 s window
            // (`V1_END_SILENCE_BLOCKS`), which made every turn here 0.6 s slower than a lamp's. The product's `--endpoint
            // smart-turn-fast` is left out: it needs the `lamp-turn-end` worker and its pinned model beside the executable, which
            // a laptop's binary folder does not have, and without them every pause is the silence window's anyway.
            "--end-silence-ms".to_owned(),
            "600".to_owned(),
            "--reference-clock".to_owned(),
            "capture".to_owned(),
            "--reference-recovery".to_owned(),
            "bounded".to_owned(),
            "--controls-stop".to_owned(),
            "--controls-mute".to_owned(),
            path("mute.json"),
        ],
        set,
        session,
        key_home: setup.home.path.clone(),
    }
}

/// What speaks on the second route: ElevenLabs or OpenAI, with the developer's key for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speech {
    ElevenLabs,
    OpenAi,
}

impl Speech {
    /// `tts_provider` and `LAMP_SECOND_SPEECH` as lamp-voice names it.
    fn name(self) -> &'static str {
        match self {
            Self::ElevenLabs => "elevenlabs",
            Self::OpenAi => "openai",
        }
    }

    /// The provider's own API, as `net::tts` joins its paths onto it (`{base}/text-to-speech/..`,
    /// `{base}/audio/speech`): with the `/v1`, so the request is the one the provider documents, the key in its
    /// own header (`xi-api-key`, a bearer) and nothing through the company's relay.
    fn base_url(self) -> &'static str {
        match self {
            Self::ElevenLabs => "https://api.elevenlabs.io/v1",
            Self::OpenAi => "https://api.openai.com/v1",
        }
    }
}

/// The developer's own keys for the second route: DeepSeek (text, with its endpoint when it is not DeepSeek's own),
/// Deepgram (speech to text) and the one that speaks.
pub struct SecondKeys<'a> {
    pub deepseek: &'a Key,
    pub deepseek_url: Option<&'a Key>,
    pub deepgram: &'a Key,
    pub speech: Speech,
    pub speech_key: &'a Key,
}

/// Why the developer's own provider keys do not make the second route: some are not given (`Incomplete`: the relay key may serve
/// instead), or what is given is wrong (`Invalid`: said, never worked around, since a fallback would send speech somewhere else).
#[derive(Debug, PartialEq, Eq)]
enum OwnFault {
    Incomplete(String),
    Invalid(String),
}

impl OwnFault {
    fn into_text(self) -> String {
        match self {
            OwnFault::Incomplete(text) | OwnFault::Invalid(text) => text,
        }
    }
}

/// The second route's keys from what was found: all three services, or why not (said before anything starts).
pub fn second_keys(keys: &crate::keys::Keys) -> Result<SecondKeys<'_>, String> {
    own_keys(keys).map_err(OwnFault::into_text)
}

fn own_keys(keys: &crate::keys::Keys) -> Result<SecondKeys<'_>, OwnFault> {
    let mut missing = Vec::new();
    if keys.deepseek.is_none() {
        missing.push("own.deepseek");
    }
    if keys.deepgram.is_none() {
        missing.push("own.deepgram");
    }
    let speech = match (&keys.elevenlabs, &keys.openai) {
        (Some(key), _) => Some((Speech::ElevenLabs, key)),
        (None, Some(key)) => Some((Speech::OpenAi, key)),
        (None, None) => {
            missing.push("own.elevenlabs or own.openai");
            None
        }
    };
    if let Some(url) = &keys.deepseek_url
        && !service_url_ok(url.expose().trim())
    {
        return Err(OwnFault::Invalid(
            "own.deepseek_url must be an https:// address with a host and no ? # or @ (your DeepSeek key is sent there)"
                .to_owned(),
        ));
    }
    match (&keys.deepseek, &keys.deepgram, speech) {
        (Some(deepseek), Some(deepgram), Some((speech, speech_key))) => Ok(SecondKeys {
            deepseek,
            deepseek_url: keys.deepseek_url.as_ref(),
            deepgram,
            speech,
            speech_key,
        }),
        _ => Err(OwnFault::Incomplete(format!(
            "{FLAG_SECOND} needs {} in ~/.config/lampos/voice-keys.toml (or the LAMPOS_VOICE_* variables); `lamp-sim voice-keys` says which are set",
            missing.join(", ")
        ))),
    }
}

/// The model the second route asks DeepSeek for: lamp-voice's own default (`second_config.rs` `DEEPSEEK_MODEL`).
const DEEPSEEK_MODEL: &str = "deepseek-flash";

/// A service address as lamp-voice takes one (`second_config.rs` `checked_url`): `https://` and a host, at most 2048 bytes, no
/// `?`, `#` or `@`. Said here first, so a typo gets one plain line and the stand-in voice, not lamp-voice's error at its start.
pub(crate) fn service_url_ok(url: &str) -> bool {
    let host = url
        .strip_prefix("https://")
        .map(|rest| rest.split('/').next().unwrap_or(""));
    url.len() <= 2048 && !url.contains(['?', '#', '@']) && host.is_some_and(|host| !host.is_empty())
}

/// `path` with every symbolic link resolved as far as it exists (the rest, not yet made, follows as written): the place a file
/// really goes, whatever a link says.
fn resolved(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut at = path.to_path_buf();
    loop {
        if let Ok(found) = fs::canonicalize(&at) {
            return rest
                .iter()
                .rev()
                .fold(found, |joined, name| joined.join(name));
        }
        match (
            at.parent().map(Path::to_path_buf),
            at.file_name().map(OsStr::to_owned),
        ) {
            (Some(parent), Some(name)) => {
                rest.push(name);
                at = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// Whether `path`, links resolved, is `product` or anywhere under `folder`.
fn under_product(path: &Path, product: &Path, folder: Option<&Path>) -> bool {
    let path = resolved(path);
    let product = resolved(product);
    path == product || folder.is_some_and(|folder| path.starts_with(resolved(folder)))
}

/// The product's own second-route file. lamp-sim never names it: lamp-voice WRITES it when it is asked for exactly
/// there and nothing is, and a run on a developer's keys must never touch the product's place. Built from two
/// pieces so that no file of lamp-sim holds the whole name (the test below looks for it).
fn product_second_path() -> String {
    ["/etc/lampOS", "voice/second.json"].join("/")
}

/// The second route (`LAMP_VOICE_ROUTE=second`) on the developer's own keys: `DIR/voice` as for the Live route, and in
/// the key's folder (`CREDENTIALS_DIRECTORY` for the voice) one file per key, `second.json` (the route's own
/// configuration, which names the key files and holds no key) and a `provider.json` the voice reads first. Every
/// copy of a key is in that one folder, which a [`KeyGuard`] removes on any failure here, and the run's own guard and
/// the voice's watcher remove at the end.
pub fn prepare_second(setup: &Setup, keys: &SecondKeys) -> io::Result<Launch> {
    let (dir_abs, bin_abs, bus_abs, home_abs) = absolute_paths(setup)?;
    let setup = &Setup {
        dir: &dir_abs,
        bin: &bin_abs,
        bus_root: &bus_abs,
        home: &home_abs,
        ..*setup
    };
    let Setup {
        dir, speaker, home, ..
    } = *setup;
    if !speaker_name_ok(speaker) {
        return Err(io::Error::other(format!(
            "{SPEAKER_ENVIRONMENT} is not an ALSA device name (letters, digits and : , . _ = -, 1 to 64, starting with a letter or digit)"
        )));
    }
    // The file the voice is told to read, and the folder it takes its credentials from, are in the key's folder: neither may
    // be the product's file nor anywhere under the product's own folder, checked before anything is written.
    // Links are resolved first: a key folder that is a symbolic link into the product's folder is the product's place.
    let config_path = home.path.join("second.json");
    let product = product_second_path();
    let product_folder = Path::new(&product).ancestors().nth(2);
    if under_product(&config_path, Path::new(&product), product_folder)
        || under_product(&home.path, Path::new(&product), product_folder)
    {
        return Err(io::Error::other(
            "the second route's configuration and credentials may not be the product's own",
        ));
    }
    // And the address the key is sent to, again (second_keys said it first): before any key file is written.
    if let Some(url) = keys.deepseek_url
        && !service_url_ok(url.expose().trim())
    {
        return Err(io::Error::other(
            "own.deepseek_url must be an https:// address with a host and no ? # or @",
        ));
    }
    let voice = dir.join("voice");
    remove_key_home(&home.path);
    fresh_voice_folder(&voice)?;
    fs::DirBuilder::new().mode(0o700).create(&home.path)?;
    let guard = KeyGuard::new(&home.path);
    let deepseek = write_private(&home.path, OWN_DEEPSEEK_KEY, keys.deepseek.expose())?;
    if let Some(url) = keys.deepseek_url {
        write_private(&home.path, OWN_DEEPSEEK_URL, url.expose())?;
    }
    let deepgram = write_private(&home.path, OWN_DEEPGRAM_KEY, keys.deepgram.expose())?;
    let speech = write_private(&home.path, "speech.key", keys.speech_key.expose())?;
    // The route's required fields name key files; the chat is DeepSeek's (LAMP_SECOND_CHAT=deepseek) with the
    // developer's own key over the relay's (LAMP_OWN_KEYS=on), so `llm_*` is DeepSeek's too and is never the company's.
    let deepseek_base = keys
        .deepseek_url
        .map_or("https://api.deepseek.com", |url| url.expose().trim());
    let second = serde_json::json!({
        "llm_base_url": deepseek_base,
        // One name for the model: lamp-voice's own default for `LAMP_SECOND_CHAT=deepseek` (the file requires a name; the chat
        // asks this one). A test ties it to lamp-voice's `DEEPSEEK_MODEL`.
        "llm_model": DEEPSEEK_MODEL,
        "llm_credential_file": deepseek,
        "deepgram_credential_file": deepgram,
        "tts_provider": keys.speech.name(),
        "tts_base_url": keys.speech.base_url(),
        "tts_credential_file": speech,
    });
    let second = write_private(&home.path, "second.json", &second.to_string())?;
    // `serve`'s first argument: the Live route's file, which the second route still reads for the character. Its credential
    // is a file of its own holding a fixed word that is no key, never another service's key paired with Google's endpoint:
    // whatever path ever opened the Live route under the second route would send that word and nothing of the developer's.
    let placeholder = write_private(&home.path, "provider.key", "no-key-on-the-second-route")?;
    let provider = serde_json::json!({
        "endpoint": ENDPOINT,
        "model": DEFAULT_MODEL,
        "voice": "Kore",
        "thinking_budget": 0,
        "resumption": "off",
        "credential_file": placeholder,
        "authentication": "api_key",
    });
    let provider = write_private(&home.path, "provider.json", &provider.to_string())?;
    let language = write_private(&voice, "language", "en\n")?;
    guard.disarm();
    let extra = vec![
        ("LAMP_VOICE_ROUTE".to_owned(), "second".to_owned()),
        (
            "LAMP_VOICE_SECOND_CONFIG".to_owned(),
            second.display().to_string(),
        ),
        ("LAMP_OWN_KEYS".to_owned(), "on".to_owned()),
        ("LAMP_SECOND_CHAT".to_owned(), "deepseek".to_owned()),
        (
            "LAMP_SECOND_SPEECH".to_owned(),
            keys.speech.name().to_owned(),
        ),
        (
            "CREDENTIALS_DIRECTORY".to_owned(),
            home.path.display().to_string(),
        ),
    ];
    Ok(launch(setup, &provider, &language, extra))
}

/// The company relay's address, the product's `second.json` `llm_base_url` (`deploy/product/settings/second.json`): the one
/// place a team's relay key goes unless `relay.url` names another (a staging relay, a test's stand-in).
pub const RELAY_URL: &str = "https://campaign-api.autonomous.ai/api/v1/ai";
/// The model the product's `second.json` names (`llm_model`; the chat asks DeepSeek's own name, as above).
const RELAY_MODEL: &str = "gpt-4.1-mini";

/// A team's one key for the relay: the way a product lamp's voice runs (text, listening and speech all through the relay
/// on that one key, no provider key of the developer's).
pub struct Relay<'a> {
    pub key: &'a Key,
    pub url: Option<&'a Key>,
}

/// How the second route is fed: the developer's own provider keys, or the team's one relay key.
pub enum SecondRoute<'a> {
    Own(SecondKeys<'a>),
    Relay(Relay<'a>),
}

/// The second route's keys: the own provider keys when all three are given (as on a lamp with `LAMP_OWN_KEYS` on, an own key
/// beats the relay's), else the relay key; or why neither, said before anything starts.
pub fn second_route(keys: &crate::keys::Keys) -> Result<SecondRoute<'_>, String> {
    let own = match own_keys(keys) {
        Ok(own) => return Ok(SecondRoute::Own(own)),
        // What the developer gave is wrong: said, not worked around (the relay would be sent speech they meant for their own endpoint).
        Err(fault @ OwnFault::Invalid(_)) => return Err(fault.into_text()),
        Err(fault) => fault,
    };
    if let Some(key) = &keys.relay {
        if let Some(url) = &keys.relay_url
            && !service_url_ok(url.expose().trim())
        {
            return Err(
                "relay.url must be an https:// address with a host and no ? # or @ (your relay key is sent there)"
                    .to_owned(),
            );
        }
        return Ok(SecondRoute::Relay(Relay {
            key,
            url: keys.relay_url.as_ref(),
        }));
    }
    Err(format!(
        "{} (or put the team's one relay key: LAMP_RELAY_KEY=... in .env)",
        own.into_text()
    ))
}

/// DeepSeek through the relay at `base`, as lamp-voice derives it for the company's host (`second_config.rs`
/// `relay_deepseek`): `…/ai` gives `…/ai/v1/deepseek`. Said in `second.json` so a relay at another address (a stand-in)
/// is reached the same way.
pub(crate) fn relay_deepseek(base: &str) -> String {
    let base = base.trim_end_matches('/');
    if base.ends_with("/ai") {
        format!("{base}/v1/deepseek")
    } else {
        format!("{base}/deepseek")
    }
}

/// The relay's ElevenLabs service at `base`, as the voice reaches it through the company relay: `…/ai` gives `…/ai/v1/elevenlabs`.
pub(crate) fn relay_elevenlabs(base: &str) -> String {
    let base = base.trim().trim_end_matches('/');
    if base.ends_with("/ai") {
        format!("{base}/v1/elevenlabs")
    } else {
        format!("{base}/elevenlabs")
    }
}

/// The second route on a team's relay key, as a product lamp runs it: `DIR/voice` and one key folder as for
/// [`prepare_second`], but with ONE private copy of the key (`relay.key`), named by `llm_credential_file` alone: the route's
/// listening and speech default to it and to the relay's address. The product's switches that make the lamp's voice what it
/// is (the relay's chat, ElevenLabs' model) are given; `LAMP_OWN_KEYS` is not (no provider key of the developer's here).
pub fn prepare_second_relay(setup: &Setup, relay: &Relay) -> io::Result<Launch> {
    let (dir_abs, bin_abs, bus_abs, home_abs) = absolute_paths(setup)?;
    let setup = &Setup {
        dir: &dir_abs,
        bin: &bin_abs,
        bus_root: &bus_abs,
        home: &home_abs,
        ..*setup
    };
    let Setup {
        dir, speaker, home, ..
    } = *setup;
    if !speaker_name_ok(speaker) {
        return Err(io::Error::other(format!(
            "{SPEAKER_ENVIRONMENT} is not an ALSA device name (letters, digits and : , . _ = -, 1 to 64, starting with a letter or digit)"
        )));
    }
    let config_path = home.path.join("second.json");
    let product = product_second_path();
    let product_folder = Path::new(&product).ancestors().nth(2);
    if under_product(&config_path, Path::new(&product), product_folder)
        || under_product(&home.path, Path::new(&product), product_folder)
    {
        return Err(io::Error::other(
            "the second route's configuration and credentials may not be the product's own",
        ));
    }
    let base = relay.url.map_or(RELAY_URL, |url| url.expose().trim());
    if !service_url_ok(base) {
        return Err(io::Error::other(
            "relay.url must be an https:// address with a host and no ? # or @",
        ));
    }
    let voice = dir.join("voice");
    remove_key_home(&home.path);
    fresh_voice_folder(&voice)?;
    fs::DirBuilder::new().mode(0o700).create(&home.path)?;
    let guard = KeyGuard::new(&home.path);
    let key = write_private(&home.path, "relay.key", relay.key.expose())?;
    let second = serde_json::json!({
        "llm_base_url": base,
        "llm_model": RELAY_MODEL,
        "llm_credential_file": key,
        "deepseek_base_url": relay_deepseek(base),
        "tts_provider": "elevenlabs",
    });
    let second = write_private(&home.path, "second.json", &second.to_string())?;
    let placeholder = write_private(&home.path, "provider.key", "no-key-on-the-second-route")?;
    let provider = serde_json::json!({
        "endpoint": ENDPOINT,
        "model": DEFAULT_MODEL,
        "voice": "Kore",
        "thinking_budget": 0,
        "resumption": "off",
        "credential_file": placeholder,
        "authentication": "api_key",
    });
    let provider = write_private(&home.path, "provider.json", &provider.to_string())?;
    let language = write_private(&voice, "language", "en\n")?;
    guard.disarm();
    let extra = vec![
        ("LAMP_VOICE_ROUTE".to_owned(), "second".to_owned()),
        (
            "LAMP_VOICE_SECOND_CONFIG".to_owned(),
            second.display().to_string(),
        ),
        ("LAMP_SECOND_CHAT".to_owned(), "deepseek".to_owned()),
        (
            "LAMP_SECOND_SPEECH_MODEL".to_owned(),
            "eleven_v4_turbo".to_owned(),
        ),
        (
            "CREDENTIALS_DIRECTORY".to_owned(),
            home.path.display().to_string(),
        ),
    ];
    Ok(launch(setup, &provider, &language, extra))
}

/// The environment lamp-voice is given: what lamp-sim inherited (any bytes: a name or a value need not be
/// Unicode), only the names in [`PASSED_NAMES`] and [`PASSED_PREFIXES`], plus exactly `launch.set`. The caller clears
/// the command's own environment and gives it this (`env_clear`, `envs`), so nothing else leaks in.
pub fn environment(
    launch: &Launch,
    inherited: impl Iterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    let mut out: Vec<(OsString, OsString)> = inherited
        .filter(|(name, _)| {
            (PASSED_NAMES
                .iter()
                .any(|kept| name.as_bytes() == kept.as_bytes())
                || PASSED_PREFIXES
                    .iter()
                    .any(|prefix| name.as_bytes().starts_with(prefix.as_bytes())))
                && !launch
                    .set
                    .iter()
                    .any(|(set, _)| name.as_bytes() == set.as_bytes())
        })
        .collect();
    out.extend(
        launch
            .set
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value))),
    );
    out
}

/// The voice under a watcher shell, as lamp-sim's other parts are (it stops when `owner` is gone, even
/// killed), that also removes `clean` (the key's folder) once the voice has ended for any reason, and
/// gets exactly `environment` (the watcher's own `OWNER` and `CLEAN` besides). Its own process group.
/// The watcher ends with the voice's own status, so lamp-sim's "the real voice ended" says how it did.
pub fn watched_command(
    launch: &Launch,
    owner: u32,
    environment: Vec<(OsString, OsString)>,
) -> Command {
    let mut command = crate::keys::command("sh");
    command
        .args([
            "-c",
            "\"$@\" & F=$!; \
             while kill -0 \"$OWNER\" 2>/dev/null && kill -0 $F 2>/dev/null; do sleep 1; done; \
             kill $F 2>/dev/null; wait $F 2>/dev/null; S=$?; rm -rf -- \"$CLEAN\"; exit $S",
            "lamp-part",
        ])
        .arg(&launch.program)
        .args(&launch.args)
        .env_clear()
        .envs(environment)
        .env("OWNER", owner.to_string())
        .env("CLEAN", &launch.key_home)
        .process_group(0);
    command
}

/// Ends a voice this process started and does not keep: the watcher shell AND everything in its process group (the real voice is its
/// background child, `watched_command`), then reaps the shell. A child that is not the leader of its own group (a test's) is only
/// killed itself: a group is never signalled by a pid that is not its own.
pub(crate) fn end_owned(child: &mut std::process::Child) {
    use rustix::process::{Pid, Signal, getpgid, kill_process_group};
    let group =
        Pid::from_raw(child.id() as i32).filter(|pid| getpgid(Some(*pid)).ok() == Some(*pid));
    if let Some(group) = group {
        let _ = kill_process_group(group, Signal::TERM);
    }
    let _ = child.kill();
    let _ = child.wait();
    if let Some(group) = group {
        // What ignored the TERM and outlived the shell.
        let _ = kill_process_group(group, Signal::KILL);
    }
}

/// `child`'s process group when it leads one of its own (the watcher does: `watched_command`); a group is never named by a pid that
/// does not lead it.
fn owned_group(child: &std::process::Child) -> Option<rustix::process::Pid> {
    use rustix::process::{Pid, getpgid};
    Pid::from_raw(child.id() as i32).filter(|pid| getpgid(Some(*pid)).ok() == Some(*pid))
}

/// Ends every process still in `group`: TERM, a short wait for them to go, then KILL for what ignored it, then a bounded wait for
/// the group to be gone. True only when the group is CONFIRMED gone (`kill(-pgid, 0)` says no such process); false when something is
/// still in it (or it cannot be told). The group's leader may be reaped already: a process group lives as long as any member does.
fn end_group(group: rustix::process::Pid) -> bool {
    use rustix::{
        io::Errno,
        process::{Signal, kill_process_group, test_kill_process_group},
    };
    let gone = || matches!(test_kill_process_group(group), Err(Errno::SRCH));
    let wait = |ms: u64| {
        let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
        while !gone() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    if gone() {
        return true;
    }
    let _ = kill_process_group(group, Signal::TERM);
    wait(300);
    if !gone() {
        // What ignored the TERM and outlived the shell.
        let _ = kill_process_group(group, Signal::KILL);
        wait(500);
    }
    gone()
}

/// How many times the real voice is started in all when it ends right after its start.
pub const TRIES: u32 = 3;
/// An end this soon after the start is a failed start (the voice's own start race on a desktop, see below).
pub const EARLY: std::time::Duration = std::time::Duration::from_secs(10);
/// A voice that ran past [`EARLY`] and then ended (a desktop under load starves its capture: `ReferenceBacklog` after 25 s was seen
/// with MuJoCo's physics beside it) is started again after this long, then twice as long each time it ends again within [`STEADY`],
/// to [`RESTART_MOST`]; the lamp says each end and each start.
pub const RESTART_AFTER: std::time::Duration = std::time::Duration::from_secs(5);
/// The longest wait before a started-again voice.
pub const RESTART_MOST: std::time::Duration = std::time::Duration::from_secs(60);
/// A run this long counts as steady: the wait before the next restart starts over at [`RESTART_AFTER`].
pub const STEADY: std::time::Duration = std::time::Duration::from_secs(60);

/// The real voice with a few tries at starting it. On a desktop the voice's start can fail by luck: its capture worker must deliver
/// a block within about 80 ms of its speaker's clock starting, and lamp-controls must keep its 50 ms privacy reading, which the
/// product guarantees with real-time scheduling a desktop does not have (measured: about 4 starts in 10 on an idle laptop). So a
/// voice that ends within [`EARLY`] of its start is started again, at most [`TRIES`] times in all, with a line each; then it
/// stops, loudly. It hides nothing: every try says its last fault line. A voice that ran past [`EARLY`] and then ended is said and
/// started again after a growing wait ([`RESTART_AFTER`] to [`RESTART_MOST`]): a lamp's voice does not stay dead.
pub struct Voice<'a> {
    spawn: Box<dyn FnMut() -> io::Result<std::process::Child> + 'a>,
    child: Option<std::process::Child>,
    started: std::time::Instant,
    tries: u32,
    /// This attempt's last fault line (a fresh one per launch: an earlier attempt's fault is never read as this one's).
    last: std::sync::Arc<std::sync::Mutex<String>>,
    /// This attempt's stderr reader.
    reader: Option<std::thread::JoinHandle<()>>,
    /// This attempt's process group (the watcher shell's own, with the real voice as its background child), kept past the
    /// shell's reaping: what the watcher left running is ended through it before another attempt starts.
    group: Option<rustix::process::Pid>,
    /// An old attempt's group that is not confirmed gone: the replacement waits for it (it is said once, then retried by `poll`).
    stuck: Option<rustix::process::Pid>,
    /// Ends a group and says whether it is confirmed gone ([`end_group`]; a test's can be told otherwise).
    end: fn(rustix::process::Pid) -> bool,
    /// When a voice that ended late is started again.
    restart_at: Option<std::time::Instant>,
    /// Late ends in a row that were not steady runs: the wait doubles with each.
    late_ends: u32,
    early: std::time::Duration,
    restart_after: std::time::Duration,
    steady: std::time::Duration,
}

/// What a look at the voice found.
#[derive(Debug, PartialEq, Eq)]
pub enum Poll {
    /// Still running (or not asked for).
    Running,
    /// Ended early and started again: the line to say.
    Again(String),
    /// Gave up, or ended late: the line to say; the voice is gone.
    Gone(String),
}

/// The last line of `text` that is a fault of the voice: it starts with `lamp-voice` (not a JSON report) and is not empty.
pub fn fault_line(text: &str) -> Option<String> {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|line| line.starts_with("lamp-voice") && !line.starts_with('{'))
        .map(|line| line.chars().take(300).collect())
}

impl<'a> Voice<'a> {
    /// Starts it. `spawn` makes a fresh one each time (the key's copy is written again: the watcher removes it when the voice ends);
    /// the child's standard error must be piped, which `Voice` reads, says and keeps the last fault line of.
    pub fn start(spawn: impl FnMut() -> io::Result<std::process::Child> + 'a) -> io::Result<Self> {
        Self::start_timed(spawn, EARLY, RESTART_AFTER, STEADY)
    }

    /// [`Voice::start`] with its three times given (a test's).
    pub fn start_timed(
        spawn: impl FnMut() -> io::Result<std::process::Child> + 'a,
        early: std::time::Duration,
        restart_after: std::time::Duration,
        steady: std::time::Duration,
    ) -> io::Result<Self> {
        let mut voice = Voice {
            restart_at: None,
            late_ends: 0,
            early,
            restart_after,
            steady,
            child: None,
            started: std::time::Instant::now(),
            tries: 1,
            last: Default::default(),
            reader: None,
            group: None,
            stuck: None,
            end: end_group,
            spawn: Box::new(spawn),
        };
        voice.launch()?;
        Ok(voice)
    }

    fn launch(&mut self) -> io::Result<()> {
        let mut child = (self.spawn)()?;
        // A new attempt has its own fault state and its own reader: nothing of the one before can be read as this one's.
        let last: std::sync::Arc<std::sync::Mutex<String>> = Default::default();
        let mut reader = None;
        if let Some(stderr) = child.stderr.take() {
            let mine = std::sync::Arc::clone(&last);
            let spawned = std::thread::Builder::new()
                .name("voice stderr".into())
                .spawn(move || {
                    use io::BufRead;
                    for line in io::BufReader::new(stderr).lines().map_while(Result::ok) {
                        eprintln!("{line}");
                        if let Some(fault) = fault_line(&line)
                            && let Ok(mut held) = mine.lock()
                        {
                            *held = fault;
                        }
                    }
                });
            match spawned {
                Ok(handle) => reader = Some(handle),
                Err(error) => {
                    // The child is ours until setup has succeeded: a failed setup ends it, it is never left untracked.
                    end_owned(&mut child);
                    return Err(error);
                }
            }
        }
        self.last = last;
        self.reader = reader;
        self.started = std::time::Instant::now();
        self.group = owned_group(&child);
        self.child = Some(child);
        Ok(())
    }

    /// Ends what the attempt that has just ended left running in its group: the watcher is gone (killed, or ended by itself) and the
    /// real voice, its background child, may not be. Nothing of an old attempt runs when another begins, or when none does.
    /// It returns the group when it is NOT confirmed gone (a bounded wait after TERM and KILL): no replacement may start beside it.
    fn end_group(&mut self) -> Option<rustix::process::Pid> {
        let group = self.group.take()?;
        if (self.end)(group) { None } else { Some(group) }
    }

    /// The child, for a caller that ends the lamp (to end its process group).
    pub fn take_child(&mut self) -> Option<std::process::Child> {
        self.child.take()
    }

    fn fault(&mut self) -> String {
        // The stderr reader ends at the pipe's end once the child is gone: wait for it (at most 200 ms, in case something else holds
        // the pipe open) so the voice's last lines are in `last`.
        if let Some(reader) = self.reader.take() {
            let until = std::time::Instant::now() + std::time::Duration::from_millis(200);
            while !reader.is_finished() && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            if reader.is_finished() {
                let _ = reader.join();
            }
        }
        self.last
            .lock()
            .map(|held| held.clone())
            .unwrap_or_default()
    }

    /// Looks at it: still running, started again after an early end, or gone.
    pub fn poll(&mut self) -> Poll {
        if let Some(group) = self.stuck {
            // A replacement waits for the old attempt's group to be confirmed gone; it was said once, so this is quiet.
            if !(self.end)(group) {
                return Poll::Running;
            }
            self.stuck = None;
            if self.restart_at.is_none() {
                return match self.launch() {
                    Ok(()) => Poll::Again(
                        "the real voice's old process group is gone; it is started again"
                            .to_owned(),
                    ),
                    Err(error) => Poll::Gone(format!(
                        "the real voice could not be started again: {error}"
                    )),
                };
            }
            // A late end's planned wait still stands: the restart below happens when it is over.
        }
        if let Some(at) = self.restart_at
            && std::time::Instant::now() >= at
        {
            self.restart_at = None;
            self.tries = 1;
            return match self.launch() {
                Ok(()) => Poll::Again("the real voice is started again".to_owned()),
                Err(error) => Poll::Gone(format!(
                    "the real voice could not be started again: {error}"
                )),
            };
        }
        let Some(child) = self.child.as_mut() else {
            return Poll::Running;
        };
        let Ok(Some(status)) = child.try_wait() else {
            return Poll::Running;
        };
        self.child = None;
        let unconfirmed = self.end_group();
        let fault = self.fault();
        let said = if fault.is_empty() {
            "no fault line".to_owned()
        } else {
            fault
        };
        let left = if unconfirmed.is_some() {
            "; its old process group could not be confirmed gone"
        } else {
            ""
        };
        if self.started.elapsed() >= self.early {
            let ran = self.started.elapsed();
            self.late_ends = if ran >= self.steady {
                0
            } else {
                self.late_ends + 1
            };
            let wait = (self.restart_after * 2u32.saturating_pow(self.late_ends.saturating_sub(1)))
                .min(RESTART_MOST.max(self.restart_after));
            self.restart_at = Some(std::time::Instant::now() + wait);
            // Not confirmed gone: the restart waits for it as well (`stuck`), said here once.
            self.stuck = unconfirmed;
            return Poll::Again(format!(
                "the real voice ended ({status}) after running {} s (last: {said}){left}; its say and volume stand-ins serve meanwhile, and it is started again in {} s{}",
                ran.as_secs(),
                wait.as_secs(),
                if unconfirmed.is_some() {
                    " at the earliest"
                } else {
                    ""
                }
            ));
        }
        if self.tries >= TRIES {
            return Poll::Gone(format!(
                "the real voice did not start after {TRIES} tries (last: {said}){left}. This lamp stays up WITHOUT the real voice: its stand-ins say words but do not listen or answer. A desktop is not real-time, so the voice's start can fail by luck; try again, or on a quieter or faster machine"
            ));
        }
        self.tries += 1;
        let line = format!(
            "the real voice did not start (try {} of {TRIES}): {said}",
            self.tries - 1
        );
        if let Some(group) = unconfirmed {
            // Never a second voice beside an old one: the replacement waits, this is said once, `poll` looks again.
            self.stuck = Some(group);
            return Poll::Again(format!(
                "{line}; its old process group could not be confirmed gone, so the real voice is not started again until it is"
            ));
        }
        match self.launch() {
            Ok(()) => Poll::Again(line),
            Err(error) => Poll::Gone(format!(
                "{line}; and it could not be started again: {error}"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    /// The Mac's refusal says what it waits for, on every OS (the check that
    /// uses it runs only off Linux).
    #[test]
    fn the_refusal_off_linux_names_the_privacy_rule_not_a_missing_voice() {
        let said = refused_off_linux();
        assert!(said.contains("is for Linux only for now"), "{said}");
        assert!(said.contains("host microphone"), "{said}");
        assert!(said.contains("#6811"), "{said}");
        assert!(!said.contains("has no lamp-voice"), "{said}");
    }

    use super::*;
    use crate::keys::{self, Origin};

    #[test]
    fn same_voice_is_the_products_three_switches() {
        let model = Path::new("/models/campplus.onnx");
        let set = same_voice_environment(model);
        let get = |name: &str| set.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
        assert_eq!(get("LAMP_SAME_VOICE_MODEL"), Some("/models/campplus.onnx"));
        assert_eq!(get("LAMP_SAME_VOICE_FOR"), Some("services"));
        assert_eq!(get("LAMP_JOIN_SAME_VOICE"), Some("on"));
        assert_eq!(set.len(), 3);
    }

    #[test]
    fn same_voice_says_when_its_program_is_missing_and_fetches_nothing() {
        let dir = folder("same-voice-needs");
        let refused = same_voice_model(&dir, &dir.join("models"));
        assert!(refused.unwrap_err().contains(SAME_VOICE_PROGRAM));
        assert!(!dir.join("models").exists());
    }
    use std::os::unix::fs::PermissionsExt;

    const FAKE_KEY: &str = "test-key-not-real-for-the-voice";

    fn folder(name: &str) -> PathBuf {
        let dir = crate::test_root().join(format!("lsm-voice-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A stand-in for `$XDG_RUNTIME_DIR`: the user's own folder, mode 0700.
    fn runtime(name: &str) -> PathBuf {
        let dir = folder(name);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        dir
    }

    fn a_key(value: &str) -> Key {
        let environment = {
            let value = value.to_owned();
            move |name: &str| (name == "LAMPOS_VOICE_GEMINI_KEY").then(|| value.clone().into())
        };
        keys::load(&environment, None).unwrap().gemini.unwrap()
    }

    /// `prepare` with the arguments in the order a test reads them.
    #[allow(clippy::too_many_arguments)]
    fn prep(
        dir: &Path,
        bin: &Path,
        bus_root: &Path,
        key: &Key,
        model: &str,
        speaker: &str,
        unix_ms: u128,
        home: &KeyHome,
    ) -> io::Result<Launch> {
        prepare(
            &Setup {
                dir,
                bin,
                bus_root,
                model,
                speaker,
                unix_ms,
                home,
            },
            key,
        )
    }

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    /// Every file under `root`, with its text where it is text.
    fn files_under(root: &Path) -> Vec<(PathBuf, String)> {
        let mut found = Vec::new();
        let mut pending = vec![root.to_path_buf()];
        while let Some(path) = pending.pop() {
            for entry in fs::read_dir(&path).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    let text = fs::read_to_string(&path).unwrap_or_default();
                    found.push((path, text));
                }
            }
        }
        found
    }

    #[test]
    fn the_flag_is_off_unless_exact_and_needs_the_microphone_and_the_binary() {
        assert!(!wanted(&args(&["lamp-sim", "run", "/d", "--microphone"])));
        assert!(wanted(&args(&["lamp-sim", "run", "/d", "--real-voice"])));
        assert!(!wanted(&args(&[
            "lamp-sim",
            "run",
            "/d",
            "--real-voice=on"
        ])));
        let bin = folder("bin");
        if !cfg!(target_os = "linux") {
            // Off Linux it is refused before anything else is looked at.
            let refused =
                check(&args(&["run", "/d", "--real-voice", "--microphone"]), &bin).unwrap_err();
            assert!(refused.contains("is for Linux only for now"), "{refused}");
            assert!(refused.contains("host microphone"), "{refused}");
            assert!(!refused.contains("has no lamp-voice"), "{refused}");
            let _ = fs::remove_dir_all(&bin);
            return;
        }
        let without_mic = check(&args(&["run", "/d", "--real-voice"]), &bin).unwrap_err();
        assert!(without_mic.contains("needs --microphone"), "{without_mic}");
        let without_binary =
            check(&args(&["run", "/d", "--real-voice", "--microphone"]), &bin).unwrap_err();
        assert!(
            without_binary.contains("needs lamp-voice")
                && without_binary
                    .contains("cargo build --release -p lamp-voice --features sim-paths"),
            "{without_binary}"
        );
        fs::write(bin.join(PROGRAM), "#!/bin/sh\n").unwrap();
        assert!(check(&args(&["run", "/d", "--real-voice", "--microphone"]), &bin).is_ok());
        let _ = fs::remove_dir_all(&bin);
    }

    #[test]
    fn no_key_is_one_plain_line_that_names_the_file_and_the_variable() {
        let line = no_key_line(Some(Path::new("/h/.config/lampos/voice-keys.toml")));
        assert_eq!(
            line,
            "no voice key: set main.gemini in /h/.config/lampos/voice-keys.toml (or LAMPOS_VOICE_GEMINI_KEY); using the stand-in voice"
        );
        assert!(!line.contains('\n'));
    }

    #[test]
    fn the_keys_copy_goes_to_the_runtime_folder_when_it_is_the_users_own_and_private() {
        let dir = Path::new("/lamps/desk");
        let own = runtime("runtime-own");
        let home = key_home(dir, Some(own.as_os_str()));
        assert!(home.in_memory);
        assert!(home.path.starts_with(&own), "{}", home.path.display());
        assert!(
            home.path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("lamp-sim-voice-desk-"),
            "{}",
            home.path.display()
        );
        // The same lamp folder is the same place; another lamp folder of the same name is another.
        assert_eq!(key_home(dir, Some(own.as_os_str())), home);
        assert_ne!(
            key_home(Path::new("/other/desk"), Some(own.as_os_str())).path,
            home.path
        );
        // Not usable: unset, relative, missing, or open to others: the lamp's folder, and a line says so.
        let open = folder("runtime-open");
        fs::set_permissions(&open, fs::Permissions::from_mode(0o755)).unwrap();
        for bad in [
            None,
            Some(OsStr::new("relative")),
            Some(OsStr::new("/no/such/folder")),
            Some(open.as_os_str()),
        ] {
            let fallback = key_home(dir, bad);
            assert_eq!(
                (fallback.in_memory, &fallback.path),
                (false, &dir.join("voice").join("keep")),
                "{bad:?}"
            );
            assert!(
                on_disk_line(&fallback)
                    .contains("on disk in /lamps/desk/voice/keep until lamp-sim ends")
            );
        }
        let _ = (fs::remove_dir_all(&own), fs::remove_dir_all(&open));
    }

    #[test]
    fn a_failed_prepare_leaves_no_copy_of_the_key() {
        let dir = folder("late-failure");
        // The key's folder is where `prepare` later writes the language file, so that last write fails after the key and
        // `provider.json` are on disk.
        let home = KeyHome {
            path: dir.join("voice").join("language"),
            in_memory: false,
        };
        let key = a_key(FAKE_KEY);
        let result = prep(
            &dir,
            Path::new("/bin-dir"),
            Path::new("/lamp/bus"),
            &key,
            DEFAULT_MODEL,
            "default",
            1,
            &home,
        );
        assert!(result.is_err(), "the language file cannot be made");
        assert!(
            !home.path.exists(),
            "the key's folder is gone with the key in it"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_dropped_guard_removes_the_key_folder_and_a_disarmed_one_keeps_it() {
        let dir = folder("guard");
        let held = dir.join("held");
        fs::create_dir(&held).unwrap();
        fs::write(held.join("gemini.key"), "x").unwrap();
        drop(KeyGuard::new(&held));
        assert!(!held.exists());
        fs::create_dir(&held).unwrap();
        KeyGuard::new(&held).disarm();
        assert!(held.exists(), "disarmed: the caller's guard takes over");
        let _ = fs::remove_dir_all(&dir);
    }

    /// The bus is in memory when the user has a private runtime folder (as a lamp's is), on the disk beside the lamp otherwise, when
    /// the folder is not private, or when its path is so long that a socket under the bus would not fit a Unix address (103 bytes);
    /// it is the same folder for the same lamp, carries no lamp name, and is not the key's.
    /// The run's bus in the runtime folder goes when the run's guard is dropped, whichever way the run ends, and only that folder.
    #[test]
    fn the_runs_bus_is_removed_when_its_guard_is_dropped() {
        let dir = folder("bus-guard");
        let run = PathBuf::from(format!("/tmp/lsg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&run);
        fs::create_dir_all(&run).unwrap();
        fs::set_permissions(&run, fs::Permissions::from_mode(0o700)).unwrap();
        let root = bus_root(&dir, Some(run.as_os_str()));
        assert!(root.starts_with(&run), "{}", root.display());
        fs::create_dir_all(root.join("presence")).unwrap();
        fs::write(root.join("presence").join("a"), "x").unwrap();
        let other = run.join("other-lamp-bus");
        fs::create_dir_all(&other).unwrap();
        let guard = BusGuard::new(&root);
        assert!(root.exists());
        drop(guard);
        assert!(!root.exists(), "the bus is left in the runtime folder");
        assert!(other.exists(), "another run's folder is not touched");
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn the_bus_is_in_memory_when_there_is_a_short_private_runtime_folder() {
        let dir = folder("bus-root");
        let run = PathBuf::from(format!("/tmp/lsb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&run);
        fs::create_dir_all(&run).unwrap();
        fs::set_permissions(&run, fs::Permissions::from_mode(0o700)).unwrap();
        let here = bus_root(&dir, Some(run.as_os_str()));
        assert!(here.starts_with(&run), "{}", here.display());
        assert!(
            here.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("lamp-sim-bus-"),
            "{}",
            here.display()
        );
        assert!(
            !here.to_string_lossy().contains("bus-root"),
            "no lamp name in it"
        );
        assert!(
            here.as_os_str().len() + "/speaker1/play/subs/sim_page_speaker.4194304.99.sock".len()
                < 103
        );
        assert_eq!(here, bus_root(&dir, Some(run.as_os_str())));
        assert_ne!(here, key_home(&dir, Some(run.as_os_str())).path);
        assert_eq!(bus_root(&dir, None), dir.join("bus"));
        assert_eq!(
            bus_root(&dir, Some(OsStr::new("relative"))),
            dir.join("bus")
        );
        // A runtime folder with a long path is not used.
        let long = runtime("bus-root-a-long-runtime-folder-name-that-does-not-fit");
        assert_eq!(bus_root(&dir, Some(long.as_os_str())), dir.join("bus"));
        fs::set_permissions(&run, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(bus_root(&dir, Some(run.as_os_str())), dir.join("bus"));
        let _ = (
            fs::remove_dir_all(&dir),
            fs::remove_dir_all(&run),
            fs::remove_dir_all(&long),
        );
    }

    #[test]
    fn the_key_is_in_one_private_file_in_memory_storage_and_gone_when_it_is_removed() {
        let dir = folder("files");
        let run = runtime("files-runtime");
        let home = key_home(&dir, Some(run.as_os_str()));
        let key = a_key(FAKE_KEY);
        assert_eq!(key.origin(), Origin::Environment);
        let launch = prep(
            &dir,
            Path::new("/bin-dir"),
            Path::new("/lamp/bus"),
            &key,
            DEFAULT_MODEL,
            "default",
            1234,
            &home,
        )
        .unwrap();
        assert_eq!(launch.key_home, home.path);
        let voice = dir.join("voice");
        assert_eq!(fs::metadata(&home.path).unwrap().mode() & 0o777, 0o700);
        assert_eq!(fs::metadata(&voice).unwrap().mode() & 0o777, 0o700);
        for path in [
            home.path.join("gemini.key"),
            home.path.join("provider.json"),
            voice.join("language"),
        ] {
            assert_eq!(
                fs::metadata(&path).unwrap().mode() & 0o777,
                0o600,
                "{}",
                path.display()
            );
        }
        assert_eq!(
            fs::read_to_string(home.path.join("gemini.key")).unwrap(),
            FAKE_KEY
        );
        // Nothing under the lamp's folder holds the key; in the runtime folder only gemini.key does.
        for (path, text) in files_under(&dir) {
            assert!(!text.contains(FAKE_KEY), "the key is in {}", path.display());
        }
        for (path, text) in files_under(&run) {
            assert_eq!(
                text.contains(FAKE_KEY),
                path.file_name().unwrap() == "gemini.key",
                "{}",
                path.display()
            );
        }
        assert!(!format!("{launch:?}").contains(FAKE_KEY));
        // provider.json names the file and Google's own endpoint, with an API key.
        let provider: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(home.path.join("provider.json")).unwrap())
                .unwrap();
        assert_eq!(
            provider["credential_file"],
            home.path.join("gemini.key").display().to_string()
        );
        assert_eq!(
            (
                provider["endpoint"].as_str(),
                provider["authentication"].as_str(),
                provider["model"].as_str()
            ),
            (Some(ENDPOINT), Some("api_key"), Some(DEFAULT_MODEL))
        );
        // A stale copy from a killed run is replaced at the next start; removing the copy takes the folder.
        assert!(
            prep(
                &dir,
                Path::new("/bin-dir"),
                Path::new("/lamp/bus"),
                &a_key("test-key-not-real-second"),
                DEFAULT_MODEL,
                "default",
                5678,
                &home
            )
            .is_ok()
        );
        assert_eq!(
            fs::read_to_string(home.path.join("gemini.key")).unwrap(),
            "test-key-not-real-second"
        );
        remove_key_home(&launch.key_home);
        assert!(!home.path.exists());
        assert!(
            files_under(&run).is_empty(),
            "nothing of the key's is left in the runtime folder"
        );
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    /// A virtual lamp runs the voice the way a lamp does for these keys: the stall ride-outs and the duplex turn-taking with bounded
    /// reference recovery are the product unit's own lines (`deploy/product/lamp-voice.service`), read here so the two cannot part.
    #[test]
    fn the_voice_gets_the_product_units_stall_rides_and_recovery() {
        let unit = include_str!("../../../deploy/product/lamp-voice.service");
        let dir = folder("unit-parity");
        let run = runtime("unit-parity-runtime");
        let home = key_home(&dir, Some(run.as_os_str()));
        let launch = prep(
            &dir,
            Path::new("/bin-dir"),
            Path::new("/lamp/bus"),
            &a_key(FAKE_KEY),
            DEFAULT_MODEL,
            "default",
            7,
            &home,
        )
        .unwrap();
        for key in [
            "LAMP_PRIVACY_RIDES_STALL",
            "LAMP_PRIVACY_GAP_RIDE",
            "LAMP_VOICE_UNSTARTED_FRAME_DROP",
        ] {
            let line = unit
                .lines()
                .find_map(|line| line.strip_prefix(&format!("Environment={key}=")))
                .unwrap_or_else(|| panic!("{key} is not in the product unit"));
            let ours = launch.set.iter().find(|(name, _)| name == key);
            assert_eq!(ours.map(|(_, value)| value.as_str()), Some(line), "{key}");
        }
        let exec = unit
            .lines()
            .find(|line| line.starts_with("ExecStart="))
            .unwrap();
        let words: Vec<&str> = exec.split_whitespace().collect();
        for flag in [
            "--turn-taking",
            "--end-silence-ms",
            "--reference-clock",
            "--reference-recovery",
        ] {
            let theirs = words
                .iter()
                .position(|w| *w == flag)
                .map(|at| words[at + 1]);
            let at = launch
                .args
                .iter()
                .position(|a| a == flag)
                .unwrap_or_else(|| panic!("{flag} not passed"));
            assert_eq!(theirs, Some(launch.args[at + 1].as_str()), "{flag}");
        }
        remove_key_home(&launch.key_home);
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn the_argv_is_the_least_that_starts_and_the_environment_is_exactly_what_a_desktop_run_needs() {
        let dir = folder("argv");
        let run = runtime("argv-runtime");
        let home = key_home(&dir, Some(run.as_os_str()));
        let launch = prep(
            &dir,
            Path::new("/bin-dir"),
            Path::new("/lamp/bus"),
            &a_key(FAKE_KEY),
            "m-1",
            "plug:test_dev",
            42,
            &home,
        )
        .unwrap();
        // The voice's own parser takes exactly this argv (`serve CONFIG OUTPUT FLAGS`), whatever else changes in either program.
        let flags = &launch.args[3..];
        let options = lamp_voice::options::SessionOptions::parse(flags)
            .expect("lamp-voice parses lamp-sim's flags");
        options
            .validate_serve()
            .expect("lamp-voice serves with lamp-sim's flags");
        let voice = dir.join("voice");
        let v = |name: &str| voice.join(name).display().to_string();
        assert_eq!(launch.program, Path::new("/bin-dir/lamp-voice"));
        assert_eq!(
            launch.args,
            [
                "serve".to_owned(),
                home.path.join("provider.json").display().to_string(),
                v("session-42"),
                "--microphone".to_owned(),
                "mic1".to_owned(),
                "--microphone-device".to_owned(),
                "bus:mic1".to_owned(),
                "--speaker-device".to_owned(),
                "plug:test_dev".to_owned(),
                "--turn-taking".to_owned(),
                "duplex".to_owned(),
                "--end-silence-ms".to_owned(),
                "600".to_owned(),
                "--reference-clock".to_owned(),
                "capture".to_owned(),
                "--reference-recovery".to_owned(),
                "bounded".to_owned(),
                "--controls-stop".to_owned(),
                "--controls-mute".to_owned(),
                v("mute.json"),
            ]
        );
        assert_eq!(
            launch.set,
            [
                ("LAMP_BUS".to_owned(), "on".to_owned()),
                ("LAMP_BUS_ROOT".to_owned(), "/lamp/bus".to_owned()),
                ("LAMP_PRIVACY_CONTROLS".to_owned(), "no-slide".to_owned()),
                ("LAMP_PRIVACY_RIDES_STALL".to_owned(), "on".to_owned()),
                ("LAMP_PRIVACY_GAP_RIDE".to_owned(), "on".to_owned()),
                (
                    "LAMP_VOICE_UNSTARTED_FRAME_DROP".to_owned(),
                    "on".to_owned()
                ),
                ("LAMP_LANGUAGE_FILE".to_owned(), v("language")),
                ("LAMP_REGION_FILE".to_owned(), v("region")),
                ("LAMP_THREAD_FILE".to_owned(), v("thread.json")),
                (
                    "LAMP_SIM_STATE_DIR".to_owned(),
                    dir.join("voice-state").display().to_string()
                ),
                (
                    "LAMP_BODY_MOOD_SOCKET".to_owned(),
                    dir.join("mood.sock").display().to_string()
                ),
                ("LAMP_RESTORED_MUTE".to_owned(), "on".to_owned()),
            ]
        );
        // Not given: the product's tuning (waits for evidence) and every feature switch of the K3 table.
        for left_out in [
            "--noise-suppression",
            "--endpoint",
            "--playout-start-ms",
            "--failure-notice-dir",
            "--pins",
            // Never: the voice's ring worker would open the ring's SPI device, real hardware on a machine that has one.
            "--ring-channel-ceiling",
        ] {
            assert!(!launch.args.iter().any(|a| a == left_out), "{left_out}");
        }
        assert!(
            !launch.set.iter().any(|(name, _)| name == "LAMP_RING_EYE"),
            "LAMP_RING_EYE does nothing without the ring worker"
        );
        let names: Vec<&str> = launch.set.iter().map(|(n, _)| n.as_str()).collect();
        for switch in [
            "LAMP_SAY",
            "LAMP_MAKE_SKILL",
            "LAMP_ONBOARDING",
            "LAMP_SAME_VOICE_FOR",
            "LAMP_SERVICES",
            "LAMP_FIRST_OUTPUT",
            "LAMP_LIGHT_KEEP",
            "LAMP_STALLS",
            "LAMP_TASKS_TOLD",
            "LAMP_VOICE_ROUTE",
            "LAMP_VOICE_SECOND_CONFIG",
            "LAMP_PERSON_NAME",
            "LAMP_BUS_AUDIO",
        ] {
            assert!(!names.contains(&switch), "{switch} must not be set");
        }
        assert!(!launch.set.iter().any(|(_, value)| value.contains(FAKE_KEY)));
        // A speaker name that is not an ALSA name, or a model with a control character, is refused.
        for bad in ["", "-x", "a b", "a;b", &"a".repeat(65)] {
            assert!(
                prep(
                    &dir,
                    Path::new("/b"),
                    Path::new("/bus"),
                    &a_key(FAKE_KEY),
                    "m",
                    bad,
                    1,
                    &home
                )
                .is_err(),
                "{bad:?}"
            );
        }
        assert!(
            prep(
                &dir,
                Path::new("/b"),
                Path::new("/bus"),
                &a_key(FAKE_KEY),
                "m\n",
                "default",
                1,
                &home
            )
            .is_err()
        );
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn a_fake_voice_gets_that_argv_and_none_of_the_names_a_desktop_must_not_pass_and_its_key_copy_goes_when_it_ends()
     {
        use std::os::unix::ffi::OsStringExt;
        let _serial = crate::FAKE_PROGRAM
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = folder("fake");
        let run = runtime("fake-runtime");
        let home = key_home(&dir, Some(run.as_os_str()));
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let record = dir.join("seen");
        let program = bin.join(PROGRAM);
        fs::write(&program, format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > {0}\nenv | sort >> {0}\ncat \"$LC_CLEAN_PROBE/gemini.key\" > {1} 2>&1\n", record.display(), dir.join("read-key").display())).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let launch = prep(
            &dir,
            &bin,
            Path::new("/lamp/bus"),
            &a_key(FAKE_KEY),
            DEFAULT_MODEL,
            "default",
            7,
            &home,
        )
        .unwrap();
        // What lamp-sim itself holds: switches the product sets, a route, an unrelated name, the key and the
        // model by their variables, and a value that is not Unicode (std::env::vars() would panic on it).
        let mut inherited: Vec<(OsString, OsString)> = [
            ("LAMP_SAY", "on"),
            ("LAMP_VOICE_ROUTE", "second"),
            ("LAMP_ONBOARDING", "on"),
            ("LAMP_BUS_AUDIO", "on"),
            ("LAMP_SIM_MIC", "x"),
            ("LAMPOS_VOICE_GEMINI_KEY", FAKE_KEY),
            ("LAMPOS_VOICE_GEMINI_MODEL", "m"),
            ("HOME", "/h"),
            ("PATH", "/usr/bin:/bin"),
            ("FOO_TOKEN", "test-not-real-other-secret"),
            ("HTTPS_PROXY", "http://proxy.test-not-real.invalid:3128"),
            ("SSL_CERT_FILE", "/etc/ssl/test-ca.pem"),
            ("XDG_RUNTIME_DIR", "/run/user/1"),
            ("PULSE_SERVER", "unix:/p"),
            ("LAMP_BUS", "off"),
            ("LAMP_EXPRESSION_OUT", "on"),
            ("LC_CLEAN_PROBE", home.path.to_str().unwrap()),
        ]
        .iter()
        .map(|(n, v)| (OsString::from(n), OsString::from(v)))
        .collect();
        inherited.push((
            OsString::from("LC_ODD_VALUE"),
            OsString::from_vec(vec![b'o', 0xff, 0xfe, b'k']),
        ));
        inherited.push((
            OsString::from_vec(vec![b'L', b'C', b'_', b'O', 0xff]),
            OsString::from("name"),
        ));
        let given = environment(&launch, inherited.into_iter());
        assert!(
            given
                .iter()
                .any(|(n, v)| n == "LAMP_EXPRESSION_OUT" && v == "on"),
            "the switch expression's timing needs reaches the voice"
        );
        assert!(
            given
                .iter()
                .any(|(n, v)| n == "LC_ODD_VALUE" && v.as_bytes() == [b'o', 0xff, 0xfe, b'k']),
            "a value that is not Unicode is passed through"
        );
        assert!(
            watched_command(&launch, std::process::id(), given)
                .status()
                .unwrap()
                .success()
        );
        let bytes = fs::read(&record).unwrap();
        assert!(
            bytes.windows(4).any(|w| w == [b'o', 0xff, 0xfe, b'k']),
            "the voice saw the value that is not Unicode, byte for byte"
        );
        let seen = String::from_utf8_lossy(&bytes).into_owned();
        assert!(
            !seen.contains(FAKE_KEY),
            "the key reached the voice's argv or environment:\n{seen}"
        );
        for gone in [
            "LAMP_SAY=",
            "LAMP_VOICE_ROUTE=",
            "LAMP_ONBOARDING=",
            "LAMP_BUS_AUDIO=",
            "LAMP_SIM_MIC=",
            "LAMPOS_VOICE_",
            "FOO_TOKEN",
            "test-not-real-other-secret",
        ] {
            assert!(!seen.contains(gone), "{gone} reached the voice:\n{seen}");
        }
        // The names that are not switches stay (the voice needs a PATH); a switch lamp-sim sets wins over an inherited one.
        for given in [
            "HOME=/h",
            "PATH=/usr/bin:/bin",
            "XDG_RUNTIME_DIR=/run/user/1",
            "PULSE_SERVER=unix:/p",
            "HTTPS_PROXY=http://proxy.test-not-real.invalid:3128",
            "SSL_CERT_FILE=/etc/ssl/test-ca.pem",
            "LAMP_BUS=on",
            "LAMP_BUS_ROOT=/lamp/bus",
            "LAMP_PRIVACY_CONTROLS=no-slide",
            "--microphone-device\nbus:mic1",
            "--controls-mute",
        ] {
            assert!(seen.contains(given), "{given} missing:\n{seen}");
        }
        assert!(!seen.contains("LAMP_BUS=off"));
        // The voice could read its credential while it ran, and when it ended its watcher removed the copy.
        assert_eq!(fs::read_to_string(dir.join("read-key")).unwrap(), FAKE_KEY);
        assert!(
            !home.path.exists(),
            "the key's copy is gone once the voice has ended"
        );
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    /// A voice that fails is said as failed: the watcher ends with its status, after removing the key's copy.
    #[test]
    fn the_watcher_ends_with_the_voices_own_status_and_still_removes_the_key() {
        let _serial = crate::FAKE_PROGRAM
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = folder("status");
        let run = runtime("status-runtime");
        let home = key_home(&dir, Some(run.as_os_str()));
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let program = bin.join(PROGRAM);
        fs::write(&program, "#!/bin/sh\nexit 3\n").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let launch = prep(
            &dir,
            &bin,
            Path::new("/lamp/bus"),
            &a_key(FAKE_KEY),
            DEFAULT_MODEL,
            "default",
            7,
            &home,
        )
        .unwrap();
        let given = environment(&launch, std::iter::empty());
        let status = watched_command(&launch, std::process::id(), given)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(3), "{status}");
        assert!(!home.path.exists(), "the key's copy is gone all the same");
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn a_relative_lamp_folder_gives_only_absolute_paths() {
        // lamp-voice refuses a relative --controls-mute, credential_file or bus root.
        let relative = PathBuf::from(format!("lsm-relative-{}", std::process::id()));
        let _ = fs::remove_dir_all(&relative);
        fs::create_dir_all(&relative).unwrap();
        let home = key_home(&relative, None);
        assert!(
            home.path.is_relative(),
            "the fallback home follows the relative folder"
        );
        let launch = prep(
            &relative,
            Path::new("bin"),
            &relative.join("bus"),
            &a_key(FAKE_KEY),
            DEFAULT_MODEL,
            "default",
            1,
            &home,
        )
        .unwrap();
        let absolute = |what: &str, path: &str| {
            assert!(Path::new(path).is_absolute(), "{what} is relative: {path}")
        };
        absolute("the program", &launch.program.display().to_string());
        absolute("the provider file", &launch.args[1]);
        absolute("the session folder", &launch.args[2]);
        let mute = launch
            .args
            .iter()
            .position(|a| a == "--controls-mute")
            .unwrap();
        absolute("--controls-mute", &launch.args[mute + 1]);
        for (name, value) in &launch.set {
            if name.ends_with("_ROOT") || name.ends_with("_FILE") {
                absolute(name, value);
            }
        }
        absolute("key_home", &launch.key_home.display().to_string());
        let provider: serde_json::Value =
            serde_json::from_slice(&fs::read(Path::new(&launch.args[1])).unwrap()).unwrap();
        absolute(
            "credential_file",
            provider["credential_file"].as_str().unwrap(),
        );
        let _ = fs::remove_dir_all(&relative);
    }

    #[test]
    fn a_model_name_is_letters_digits_and_dots_and_models_slash_is_refused_in_words() {
        let dir = folder("model");
        let run = runtime("model-run");
        let home = key_home(&dir, Some(run.as_os_str()));
        let key = a_key(FAKE_KEY);
        for bad in ["models/gemini-3.8-live", "a b", "m\u{e9}", "", "x?y"] {
            let why = prep(
                &dir,
                Path::new("/b"),
                Path::new("/bus"),
                &key,
                bad,
                "default",
                1,
                &home,
            )
            .err()
            .unwrap()
            .to_string();
            assert!(
                why.contains("is not a model name") && why.contains("models/gemini-3.8-live"),
                "{bad}: {why}"
            );
            assert!(!home.path.exists(), "nothing was written for {bad}");
        }
        assert!(
            prep(
                &dir,
                Path::new("/b"),
                Path::new("/bus"),
                &key,
                "gemini-3.8-live_2.5",
                "default",
                1,
                &home
            )
            .is_ok()
        );
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    const OWN: [(&str, &str); 5] = [
        ("LAMPOS_VOICE_DEEPSEEK_KEY", "test-not-real-deepseek-key"),
        (
            "LAMPOS_VOICE_DEEPSEEK_URL",
            "https://deepseek.test-not-real.invalid/v1",
        ),
        ("LAMPOS_VOICE_DEEPGRAM_KEY", "test-not-real-deepgram-key"),
        (
            "LAMPOS_VOICE_ELEVENLABS_KEY",
            "test-not-real-elevenlabs-key",
        ),
        ("LAMPOS_VOICE_OPENAI_KEY", "test-not-real-openai-key"),
    ];

    /// The keys found with exactly these variables set (no file).
    fn keys_with(set: &[(&str, &str)]) -> keys::Keys {
        let given: Vec<(String, String)> = set
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let environment = move |name: &str| {
            given
                .iter()
                .find(|(set, _)| set == name)
                .map(|(_, value)| OsString::from(value))
        };
        keys::load(&environment, None).unwrap()
    }

    fn prep_second(dir: &Path, home: &KeyHome, set: &[(&str, &str)]) -> io::Result<Launch> {
        let found = keys_with(set);
        let own = second_keys(&found).unwrap();
        prepare_second(
            &Setup {
                dir,
                bin: Path::new("/bin-dir"),
                bus_root: Path::new("/lamp/bus"),
                model: DEFAULT_MODEL,
                speaker: "default",
                unix_ms: 7,
                home,
            },
            &own,
        )
    }

    #[test]
    fn the_second_route_needs_the_three_services_and_says_which_are_missing() {
        let found = keys_with(&OWN[..1]);
        let why = second_keys(&found).err().unwrap();
        assert!(
            why.contains("own.deepgram, own.elevenlabs or own.openai"),
            "{why}"
        );
        assert!(!why.contains("own.deepseek,"), "{why}");
        for (_, value) in OWN {
            assert!(!why.contains(value), "no value in the words");
        }
        // ElevenLabs speaks when both are set; OpenAI when it is the only one.
        let both = keys_with(&OWN);
        assert_eq!(second_keys(&both).unwrap().speech, Speech::ElevenLabs);
        let openai = keys_with(&[OWN[0], OWN[2], OWN[4]]);
        assert_eq!(second_keys(&openai).unwrap().speech, Speech::OpenAi);
    }

    #[test]
    fn the_second_route_writes_each_key_once_in_one_private_folder_and_names_them_in_its_files() {
        let dir = folder("second");
        let run = runtime("second-run");
        let home = key_home(&dir, Some(run.as_os_str()));
        let launch = prep_second(&dir, &home, &OWN).unwrap();
        // One folder holds every copy, mode 0700, each file 0600.
        assert_eq!(fs::metadata(&home.path).unwrap().mode() & 0o777, 0o700);
        let mut names: Vec<String> = fs::read_dir(&home.path)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "own_deepgram.key",
                "own_deepseek.key",
                "own_deepseek.url",
                "provider.json",
                "provider.key",
                "second.json",
                "speech.key"
            ]
        );
        for name in &names {
            assert_eq!(
                fs::metadata(home.path.join(name)).unwrap().mode() & 0o777,
                0o600,
                "{name}"
            );
        }
        assert_eq!(
            fs::read_to_string(home.path.join("speech.key")).unwrap(),
            OWN[3].1,
            "ElevenLabs speaks"
        );
        // The route's own file names the key files and holds no key; the provider file neither.
        let second: serde_json::Value =
            serde_json::from_slice(&fs::read(home.path.join("second.json")).unwrap()).unwrap();
        assert_eq!(second["tts_provider"], "elevenlabs");
        assert_eq!(
            second["tts_base_url"], "https://api.elevenlabs.io/v1",
            "the provider's own address, with its /v1"
        );
        assert_eq!(
            second["llm_base_url"], OWN[1].1,
            "the developer's own DeepSeek endpoint"
        );
        assert_eq!(
            second["deepgram_credential_file"],
            home.path.join("own_deepgram.key").display().to_string()
        );
        for file in ["second.json", "provider.json"] {
            let text = fs::read_to_string(home.path.join(file)).unwrap();
            for (name, value) in OWN {
                if name != "LAMPOS_VOICE_DEEPSEEK_URL" {
                    assert!(!text.contains(value), "{file} holds a key");
                }
            }
        }
        // The environment names the second route and the credentials folder; neither it nor the argv holds a key.
        let set: std::collections::HashMap<_, _> = launch.set.iter().cloned().collect();
        assert_eq!(set["LAMP_VOICE_ROUTE"], "second");
        assert_eq!(
            set["LAMP_VOICE_SECOND_CONFIG"],
            home.path.join("second.json").display().to_string()
        );
        assert_eq!(set["LAMP_OWN_KEYS"], "on");
        assert_eq!(set["LAMP_SECOND_CHAT"], "deepseek");
        assert_eq!(set["LAMP_SECOND_SPEECH"], "elevenlabs");
        assert_eq!(
            set["CREDENTIALS_DIRECTORY"],
            home.path.display().to_string()
        );
        let everything = format!("{:?} {:?}", launch.args, launch.set);
        for (_, value) in OWN {
            assert!(
                !everything.contains(value),
                "a key is in the argv or the environment"
            );
        }
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn a_failed_second_prepare_leaves_no_copy_of_any_key() {
        let dir = folder("second-late");
        let home = KeyHome {
            path: dir.join("voice").join("language"),
            in_memory: false,
        };
        assert!(
            prep_second(&dir, &home, &OWN).is_err(),
            "the language file cannot be made"
        );
        assert!(!home.path.exists(), "every key's folder is gone");
        let _ = fs::remove_dir_all(&dir);
    }

    /// The DANGER TEST: lamp-voice WRITES the product's second.json (under /etc/lampOS/voice) when the second route is configured at exactly
    /// that path and it is absent (`second_config.rs` `place_product_if_missing`). lamp-sim never names it, in the
    /// files it writes, the argv and environment it builds, or its own source.
    #[test]
    fn lamp_sim_never_names_the_products_second_json() {
        let product = product_second_path();
        assert_eq!(
            product,
            ["/etc", "lampOS", "voice", "second.json"].join("/"),
            "the name the test looks for is lamp-voice's"
        );
        // The name is the one lamp-voice has as its `PRODUCT_PATH`.
        let voice_source = include_str!("../../voice/src/second_config.rs");
        assert!(
            voice_source.contains(&format!("pub const PRODUCT_PATH: &str = \"{product}\";")),
            "lamp-voice's PRODUCT_PATH is no longer the name this test guards"
        );
        let dir = folder("danger");
        let run = runtime("danger-run");
        let home = key_home(&dir, Some(run.as_os_str()));
        let launch = prep_second(&dir, &home, &OWN).unwrap();
        let built = format!("{:?} {:?}", launch.args, launch.set);
        assert!(
            !built.contains(&product),
            "the argv or the environment names the product's file"
        );
        for entry in fs::read_dir(&home.path).unwrap() {
            let text = fs::read_to_string(entry.unwrap().path()).unwrap();
            assert!(
                !text.contains(&product),
                "a written file names the product's file"
            );
        }
        // Where the second route is configured is inside the lamp's own folder, never the product's place.
        let set: std::collections::HashMap<_, _> = launch.set.iter().cloned().collect();
        assert_ne!(set["LAMP_VOICE_SECOND_CONFIG"], product);
        // And no source file of this crate holds the whole name (this test builds it from pieces).
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for entry in fs::read_dir(&source).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "rs") {
                let text = fs::read_to_string(&path).unwrap();
                assert!(
                    !text.contains(&product),
                    "{} names the product's second.json",
                    path.display()
                );
            }
        }
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn no_file_pairs_one_services_key_with_anothers_endpoint() {
        let dir = folder("pairing");
        let run = runtime("pairing-run");
        let home = key_home(&dir, Some(run.as_os_str()));
        prep_second(&dir, &home, &OWN).unwrap();
        let provider: serde_json::Value =
            serde_json::from_slice(&fs::read(home.path.join("provider.json")).unwrap()).unwrap();
        // Google's endpoint is paired with a file that holds no key of anyone's.
        assert_eq!(provider["endpoint"], ENDPOINT);
        let credential = provider["credential_file"].as_str().unwrap();
        for key_file in [OWN_DEEPSEEK_KEY, OWN_DEEPGRAM_KEY, "speech.key"] {
            assert!(
                !credential.ends_with(key_file),
                "provider.json names {key_file}"
            );
        }
        let held = fs::read_to_string(credential).unwrap();
        assert_eq!(held, "no-key-on-the-second-route");
        for (_, value) in OWN {
            assert!(!held.contains(value));
        }
        // And second.json pairs each key with its own service only: DeepSeek's file with DeepSeek's address, the speech key
        // with its provider's.
        let second: serde_json::Value =
            serde_json::from_slice(&fs::read(home.path.join("second.json")).unwrap()).unwrap();
        assert_eq!(
            second["llm_credential_file"],
            home.path.join(OWN_DEEPSEEK_KEY).display().to_string()
        );
        assert_eq!(
            second["tts_credential_file"],
            home.path.join("speech.key").display().to_string()
        );
        assert!(
            second["llm_base_url"]
                .as_str()
                .unwrap()
                .starts_with("https://deepseek.")
        );
        assert_eq!(second["tts_base_url"], "https://api.elevenlabs.io/v1");
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn the_second_routes_files_may_not_be_the_products() {
        let dir = folder("product-home");
        // A key folder under the product's own folder (where lamp-voice would place the product's second.json).
        let home = KeyHome {
            path: PathBuf::from(["/etc", "lampOS", "voice", "mine"].join("/")),
            in_memory: false,
        };
        let why = prep_second(&dir, &home, &OWN).err().unwrap().to_string();
        assert!(why.contains("may not be the product's own"), "{why}");
        assert!(
            !home.path.exists() && !dir.join("voice").exists(),
            "nothing was written"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_deepseek_address_that_is_not_https_is_refused_before_anything_is_written() {
        let plain = keys_with(&[
            OWN[0],
            (
                "LAMPOS_VOICE_DEEPSEEK_URL",
                "http://deepseek.test-not-real.invalid",
            ),
            OWN[2],
            OWN[3],
        ]);
        let why = second_keys(&plain).err().unwrap();
        assert!(why.contains("must be an https:// address"), "{why}");
        assert!(
            !why.contains("test-not-real"),
            "no value in the words: {why}"
        );
        assert!(second_keys(&keys_with(&OWN)).is_ok());
    }

    #[test]
    fn a_deepseek_address_is_checked_as_lamp_voice_checks_it_and_the_line_is_one() {
        for bad in [
            "http://deepseek.test-not-real.invalid",
            "https://",
            "https:///path",
            "https://deepseek.test-not-real.invalid/v1?x=1",
            "https://deepseek.test-not-real.invalid/v1#frag",
            "https://user@deepseek.test-not-real.invalid",
        ] {
            let found = keys_with(&[OWN[0], ("LAMPOS_VOICE_DEEPSEEK_URL", bad), OWN[2], OWN[3]]);
            let why = second_keys(&found)
                .err()
                .unwrap_or_else(|| panic!("{bad} was taken"));
            assert!(
                why.contains("own.deepseek_url must be an https:// address"),
                "{bad}: {why}"
            );
            assert!(
                !why.contains("nothing is started"),
                "the line says one thing: {why}"
            );
            assert!(!why.contains("test-not-real"), "no value in the words");
        }
        let long = format!(
            "https://deepseek.test-not-real.invalid/{}",
            "a".repeat(2100)
        );
        assert!(
            second_keys(&keys_with(&[
                OWN[0],
                ("LAMPOS_VOICE_DEEPSEEK_URL", &long),
                OWN[2],
                OWN[3]
            ]))
            .is_err()
        );
        assert!(second_keys(&keys_with(&OWN)).is_ok());
        // The same rule is held again before any key file is written (a SecondKeys built by hand, not through second_keys).
        let dir = folder("url-again");
        let run = runtime("url-again-run");
        let home = key_home(&dir, Some(run.as_os_str()));
        let found = keys_with(&[
            OWN[0],
            (
                "LAMPOS_VOICE_DEEPSEEK_URL",
                "http://plain.test-not-real.invalid",
            ),
            OWN[2],
            OWN[3],
        ]);
        let by_hand = SecondKeys {
            deepseek: found.deepseek.as_ref().unwrap(),
            deepseek_url: found.deepseek_url.as_ref(),
            deepgram: found.deepgram.as_ref().unwrap(),
            speech: Speech::ElevenLabs,
            speech_key: found.elevenlabs.as_ref().unwrap(),
        };
        let setup = Setup {
            dir: &dir,
            bin: Path::new("/bin-dir"),
            bus_root: Path::new("/lamp/bus"),
            model: DEFAULT_MODEL,
            speaker: "default",
            unix_ms: 1,
            home: &home,
        };
        assert!(prepare_second(&setup, &by_hand).is_err());
        assert!(
            !home.path.exists() && !dir.join("voice").exists(),
            "no key file, no folder"
        );
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn the_models_name_is_lamp_voices_own_default_for_the_deepseek_chat() {
        let voice_source = include_str!("../../voice/src/second_config.rs");
        assert!(
            voice_source.contains(&format!(
                "pub const DEEPSEEK_MODEL: &str = \"{DEEPSEEK_MODEL}\";"
            )),
            "lamp-voice's DEEPSEEK_MODEL is no longer the name second.json asks"
        );
        let dir = folder("model-name");
        let run = runtime("model-name-run");
        let home = key_home(&dir, Some(run.as_os_str()));
        prep_second(&dir, &home, &OWN).unwrap();
        let second: serde_json::Value =
            serde_json::from_slice(&fs::read(home.path.join("second.json")).unwrap()).unwrap();
        assert_eq!(second["llm_model"], DEEPSEEK_MODEL);
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn a_key_folder_that_is_a_link_into_the_products_folder_is_the_products() {
        use std::os::unix::fs::symlink;
        let base = folder("link");
        let product_folder = base.join("etc").join("lampOS");
        let product = product_folder.join("voice").join("second.json");
        fs::create_dir_all(product.parent().unwrap()).unwrap();
        // A plain path outside is fine.
        let outside = base.join("run").join("keys");
        assert!(!under_product(&outside, &product, Some(&product_folder)));
        // A link made inside the run folder that points into the product's folder is not, whether the folder it names exists
        // or not yet, and not through a second link either.
        let link = base.join("link-in");
        symlink(product.parent().unwrap(), &link).unwrap();
        assert!(
            under_product(&link.join("mine"), &product, Some(&product_folder)),
            "through a link, a folder not yet made"
        );
        assert!(
            under_product(&link, &product, Some(&product_folder)),
            "the link itself"
        );
        let second = base.join("link-two");
        symlink(&link, &second).unwrap();
        assert!(
            under_product(&second.join("mine"), &product, Some(&product_folder)),
            "through two links"
        );
        // The product's file itself, through a link to the file.
        let to_file = base.join("link-file");
        fs::write(&product, "x").unwrap();
        symlink(&product, &to_file).unwrap();
        assert!(under_product(&to_file, &product, Some(&product_folder)));
        let _ = fs::remove_dir_all(&base);
    }

    const RELAY_KEY: &str = "test-not-real-relay-key-lamp";

    fn relay_launch(dir: &Path, home: &KeyHome, set: &[(&str, &str)]) -> io::Result<Launch> {
        let found = keys_with(set);
        let SecondRoute::Relay(relay) = second_route(&found).unwrap() else {
            panic!("the relay route was expected");
        };
        prepare_second_relay(
            &Setup {
                dir,
                bin: Path::new("/bin-dir"),
                bus_root: Path::new("/lamp/bus"),
                model: DEFAULT_MODEL,
                speaker: "default",
                unix_ms: 7,
                home,
            },
            &relay,
        )
    }

    #[test]
    fn the_second_route_takes_all_three_own_keys_first_then_the_relay_key_else_says_both() {
        let relay = [("LAMPOS_VOICE_RELAY_KEY", RELAY_KEY)];
        assert!(matches!(
            second_route(&keys_with(&relay)),
            Ok(SecondRoute::Relay(_))
        ));
        assert!(matches!(
            second_route(&keys_with(&OWN)),
            Ok(SecondRoute::Own(_))
        ));
        let both: Vec<(&str, &str)> = OWN.iter().chain(relay.iter()).copied().collect();
        assert!(matches!(
            second_route(&keys_with(&both)),
            Ok(SecondRoute::Own(_))
        ));
        // Two of the three own keys do not make the route, and the relay key is then the way.
        let part: Vec<(&str, &str)> = OWN[..2].iter().chain(relay.iter()).copied().collect();
        assert!(matches!(
            second_route(&keys_with(&part)),
            Ok(SecondRoute::Relay(_))
        ));
        let why = second_route(&keys_with(&OWN[..1])).err().unwrap();
        assert!(
            why.contains("own.deepgram") && why.contains("LAMP_RELAY_KEY"),
            "{why}"
        );
        let bad = [
            relay[0],
            ("LAMPOS_VOICE_RELAY_URL", "http://relay.invalid/ai"),
        ];
        let why = second_route(&keys_with(&bad)).err().unwrap();
        assert!(why.contains("relay.url must be an https://"), "{why}");
        assert!(!why.contains(RELAY_KEY));
    }

    #[test]
    fn the_relay_route_writes_one_copy_of_the_key_and_names_it_once() {
        let dir = folder("relay");
        let run = runtime("relay-run");
        let home = key_home(&dir, Some(run.as_os_str()));
        let launch = relay_launch(&dir, &home, &[("LAMPOS_VOICE_RELAY_KEY", RELAY_KEY)]).unwrap();
        let mut names: Vec<String> = fs::read_dir(&home.path)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(
            names,
            ["provider.json", "provider.key", "relay.key", "second.json"]
        );
        for name in &names {
            assert_eq!(
                fs::metadata(home.path.join(name)).unwrap().mode() & 0o777,
                0o600,
                "{name}"
            );
        }
        // The key is in exactly one file, which only `llm_credential_file` names; the rest of the route defaults to it.
        let holding: Vec<&String> = names
            .iter()
            .filter(|name| {
                fs::read_to_string(home.path.join(name))
                    .unwrap()
                    .contains(RELAY_KEY)
            })
            .collect();
        assert_eq!(holding, ["relay.key"]);
        let second: serde_json::Value =
            serde_json::from_slice(&fs::read(home.path.join("second.json")).unwrap()).unwrap();
        assert_eq!(second["llm_base_url"], RELAY_URL);
        assert_eq!(
            second["llm_credential_file"],
            home.path.join("relay.key").display().to_string()
        );
        assert_eq!(
            second["deepseek_base_url"],
            format!("{RELAY_URL}/v1/deepseek")
        );
        assert_eq!(second["tts_provider"], "elevenlabs");
        for absent in [
            "stt_credential_file",
            "tts_credential_file",
            "deepgram_credential_file",
            "tts_base_url",
            "stt_base_url",
        ] {
            assert!(
                second.get(absent).is_none(),
                "{absent} would send the key elsewhere"
            );
        }
        // No provider key of the developer's, no own-keys switch; the product's relay chat and its voice model.
        let set: std::collections::BTreeMap<&str, &str> = launch
            .set
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(set["LAMP_VOICE_ROUTE"], "second");
        assert_eq!(set["LAMP_SECOND_CHAT"], "deepseek");
        assert_eq!(set["LAMP_SECOND_SPEECH_MODEL"], "eleven_v4_turbo");
        assert!(!set.contains_key("LAMP_OWN_KEYS"));
        assert!(
            launch
                .args
                .iter()
                .chain(launch.set.iter().map(|(_, v)| v))
                .all(|word| !word.contains(RELAY_KEY))
        );
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn a_stand_in_relay_is_the_address_the_key_goes_to_and_a_bad_address_writes_nothing() {
        let dir = folder("relay-stub");
        let run = runtime("relay-stub-run");
        let home = key_home(&dir, Some(run.as_os_str()));
        let stub = "https://relay.example.invalid/team/ai/";
        relay_launch(
            &dir,
            &home,
            &[
                ("LAMPOS_VOICE_RELAY_KEY", RELAY_KEY),
                ("LAMPOS_VOICE_RELAY_URL", stub),
            ],
        )
        .unwrap();
        let second: serde_json::Value =
            serde_json::from_slice(&fs::read(home.path.join("second.json")).unwrap()).unwrap();
        assert_eq!(second["llm_base_url"], stub);
        assert_eq!(
            second["deepseek_base_url"],
            "https://relay.example.invalid/team/ai/v1/deepseek"
        );
        // Built by hand (not through second_route): the address is checked again before a file is written.
        let by_hand = keys_with(&[
            ("LAMPOS_VOICE_RELAY_KEY", RELAY_KEY),
            ("LAMPOS_VOICE_RELAY_URL", "https://x.invalid/a?b"),
        ]);
        let relay = Relay {
            key: by_hand.relay.as_ref().unwrap(),
            url: by_hand.relay_url.as_ref(),
        };
        let home2 = key_home(&folder("relay-bad"), Some(run.as_os_str()));
        let refused = prepare_second_relay(
            &Setup {
                dir: &dir,
                bin: Path::new("/b"),
                bus_root: Path::new("/bus"),
                model: DEFAULT_MODEL,
                speaker: "default",
                unix_ms: 1,
                home: &home2,
            },
            &relay,
        );
        assert!(refused.is_err());
        assert!(!home2.path.exists());
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn the_relay_defaults_are_the_products_second_json() {
        let product = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product/settings/second.json"),
        )
        .unwrap();
        let product: serde_json::Value = serde_json::from_str(&product).unwrap();
        assert_eq!(product["llm_base_url"], RELAY_URL);
        assert_eq!(product["llm_model"], RELAY_MODEL);
        assert_eq!(product["tts_provider"], "elevenlabs");
    }

    #[test]
    fn an_invalid_own_endpoint_is_said_not_worked_around_by_the_relay_key() {
        // All three own keys given, the DeepSeek address invalid, and a relay key too: the answer is the error, never the relay.
        let mut all: Vec<(&str, &str)> = OWN
            .iter()
            .filter(|(name, _)| *name != "LAMPOS_VOICE_DEEPSEEK_URL")
            .copied()
            .collect();
        all.push(("LAMPOS_VOICE_DEEPSEEK_URL", "http://own.example.invalid/v1"));
        all.push(("LAMPOS_VOICE_RELAY_KEY", RELAY_KEY));
        let why = second_route(&keys_with(&all))
            .err()
            .expect("an error, not the relay");
        assert!(
            why.contains("own.deepseek_url must be an https://"),
            "{why}"
        );
        assert!(!why.contains(RELAY_KEY));
        // An invalid address with the own keys incomplete is still the error (what was given is wrong), not the relay.
        let partial = [
            OWN[0],
            ("LAMPOS_VOICE_DEEPSEEK_URL", "http://own.example.invalid/v1"),
            ("LAMPOS_VOICE_RELAY_KEY", RELAY_KEY),
        ];
        assert!(
            second_route(&keys_with(&partial))
                .err()
                .unwrap()
                .contains("own.deepseek_url must be an https://")
        );
        // Incomplete and valid: the relay key serves, as before.
        let incomplete = [OWN[0], ("LAMPOS_VOICE_RELAY_KEY", RELAY_KEY)];
        assert!(matches!(
            second_route(&keys_with(&incomplete)),
            Ok(SecondRoute::Relay(_))
        ));
    }

    fn fake(script: &str) -> io::Result<std::process::Child> {
        std::process::Command::new("sh")
            .args(["-c", script])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
    }

    fn until_poll(voice: &mut Voice<'_>) -> Poll {
        for _ in 0..200 {
            match voice.poll() {
                Poll::Running => std::thread::sleep(std::time::Duration::from_millis(25)),
                other => return other,
            }
        }
        Poll::Running
    }

    #[test]
    fn the_fault_line_is_the_last_voice_line_that_is_not_a_json_report() {
        let text = "lamp-voice: first\nlamp-voice: reference ReferenceBacklog: x\n{\"kind\":\"report\"}\nlamp-sim: other\n";
        assert_eq!(
            fault_line(text).as_deref(),
            Some("lamp-voice: reference ReferenceBacklog: x")
        );
        assert_eq!(fault_line("nothing\n{\"a\":1}\n"), None);
    }

    #[test]
    fn a_voice_that_ends_at_once_is_started_again_three_tries_in_all_then_gone_with_its_last_fault()
    {
        let starts = std::cell::Cell::new(0);
        let mut voice = Voice::start(|| {
            starts.set(starts.get() + 1);
            fake("echo 'lamp-voice: reference ReferenceBacklog: test' >&2; exit 1")
        })
        .unwrap();
        let first = until_poll(&mut voice);
        assert_eq!(
            first,
            Poll::Again("the real voice did not start (try 1 of 3): lamp-voice: reference ReferenceBacklog: test".to_owned())
        );
        let second = until_poll(&mut voice);
        assert!(
            matches!(&second, Poll::Again(line) if line.contains("(try 2 of 3)")),
            "{second:?}"
        );
        let third = until_poll(&mut voice);
        let Poll::Gone(line) = third else {
            panic!("gone expected, got {third:?}")
        };
        assert!(
            line.contains("did not start after 3 tries") && line.contains("ReferenceBacklog: test"),
            "{line}"
        );
        assert!(line.contains("WITHOUT the real voice"), "{line}");
        assert_eq!(starts.get(), 3);
        assert_eq!(voice.poll(), Poll::Running, "nothing more after it is gone");
    }

    #[test]
    fn a_voice_that_starts_on_a_later_try_is_kept_and_one_that_runs_is_not_started_again() {
        let starts = std::cell::Cell::new(0);
        let mut voice = Voice::start(|| {
            starts.set(starts.get() + 1);
            if starts.get() < 2 {
                fake("echo 'lamp-voice: privacy freshness lost' >&2; exit 1")
            } else {
                fake("sleep 30")
            }
        })
        .unwrap();
        let again = until_poll(&mut voice);
        assert!(
            matches!(&again, Poll::Again(line) if line.contains("privacy freshness lost")),
            "{again:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(voice.poll(), Poll::Running);
        assert_eq!(starts.get(), 2);
        let mut child = voice.take_child().unwrap();
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn a_voice_that_ends_after_running_is_started_again_after_a_growing_wait() {
        let starts = std::cell::Cell::new(0);
        let mut voice = Voice::start_timed(
            || {
                starts.set(starts.get() + 1);
                fake("sleep 0.3; echo 'lamp-voice: reference ReferenceBacklog: late' >&2; exit 1")
            },
            std::time::Duration::from_millis(100),
            std::time::Duration::from_millis(200),
            std::time::Duration::from_secs(60),
        )
        .unwrap();
        let first = until_poll(&mut voice);
        let Poll::Again(line) = first else {
            panic!("{first:?}")
        };
        assert!(
            line.contains("ReferenceBacklog: late") && line.contains("started again in 0 s"),
            "{line}"
        );
        assert_eq!(starts.get(), 1, "not started before its wait");
        let second = until_poll(&mut voice);
        assert_eq!(
            second,
            Poll::Again("the real voice is started again".to_owned())
        );
        assert_eq!(starts.get(), 2);
        // It ends late again: the wait doubled (400 ms, said as 0 s: whole seconds), and it is started a third time.
        let third = until_poll(&mut voice);
        assert!(
            matches!(&third, Poll::Again(line) if line.contains("started again in")),
            "{third:?}"
        );
        let fourth = until_poll(&mut voice);
        assert_eq!(
            fourth,
            Poll::Again("the real voice is started again".to_owned())
        );
        assert_eq!(starts.get(), 3);
        let mut child = voice.take_child().unwrap();
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn a_spawn_that_fails_is_said_not_hidden() {
        assert!(Voice::start(|| Err(io::Error::other("no such voice"))).is_err());
    }

    #[test]
    fn each_attempt_has_its_own_fault_and_the_second_does_not_report_the_first() {
        let tries = std::cell::Cell::new(0);
        let mut voice = Voice::start(|| {
            tries.set(tries.get() + 1);
            if tries.get() == 1 {
                fake("echo 'lamp-voice: capture fault ReferenceBacklog' >&2; exit 1")
            } else {
                fake("exit 1")
            }
        })
        .unwrap();
        let mut said = Vec::new();
        for _ in 0..200 {
            match voice.poll() {
                Poll::Again(line) => said.push(line),
                Poll::Gone(line) => {
                    said.push(line);
                    break;
                }
                Poll::Running => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        }
        assert!(said[0].contains("ReferenceBacklog"), "{said:?}");
        assert!(said[1].contains("no fault line"), "{said:?}");
        assert!(!said[1].contains("ReferenceBacklog"), "{said:?}");
    }

    #[test]
    fn ending_an_owned_voice_ends_the_background_process_in_the_watchers_group_too() {
        // As `watched_command`: a shell in its own group with the real voice as its background child.
        let dir = folder("endowned");
        let pidfile = dir.join("pid");
        let mut shell = std::process::Command::new("sh");
        shell
            .args(["-c", "sleep 60 & echo $! > \"$1\"; wait", "lamp-part"])
            .arg(&pidfile)
            .stdin(std::process::Stdio::null())
            .process_group(0);
        let mut child = shell.spawn().unwrap();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !pidfile.exists() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        let background: i32 = fs::read_to_string(&pidfile)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let alive = |pid: i32| {
            rustix::process::Pid::from_raw(pid)
                .is_some_and(|pid| rustix::process::test_kill_process(pid).is_ok())
        };
        assert!(alive(background), "the background process runs before");
        end_owned(&mut child);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while alive(background) && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(
            !alive(background),
            "the background process was left running"
        );
    }

    /// What the voice's mute record leaves in its folder (`MuteRecord` in lamp-controls): the record, its two save markers, and
    /// the `.recovered` names a cut save's markers are set aside to. All of it is the privacy state of the lamp.
    const MUTE_FILES: [(&str, &str); 4] = [
        ("mute.json", "{\"version\":1,\"muted\":true}"),
        (".mute.json.pending", "pending"),
        (".mute.json.replacement", "replacement"),
        (".mute.json.pending.recovered-1", "evidence"),
    ];

    /// Puts a muted lamp's record (and a stale attempt's own files) in `DIR/voice`.
    fn mute_the_lamp(dir: &Path) {
        let voice = dir.join("voice");
        fs::create_dir_all(voice.join("session-1")).unwrap();
        fs::write(voice.join("session-1/output"), "old").unwrap();
        fs::write(voice.join("thread.json"), "old").unwrap();
        for (name, text) in MUTE_FILES {
            fs::write(voice.join(name), text).unwrap();
        }
    }

    /// After a retry's preparation the lamp is as muted as before, and the old attempt's own files are gone.
    fn assert_still_muted(dir: &Path) {
        let voice = dir.join("voice");
        for (name, text) in MUTE_FILES {
            assert_eq!(
                fs::read_to_string(voice.join(name)).ok().as_deref(),
                Some(text),
                "{name} did not survive the retry"
            );
        }
        assert!(!voice.join("session-1").exists(), "the old session stays");
        assert!(!voice.join("thread.json").exists(), "the old thread stays");
        assert_eq!(fs::metadata(&voice).unwrap().mode() & 0o777, 0o700);
    }

    #[test]
    fn a_retry_on_the_own_gemini_route_keeps_the_lamps_software_mute() {
        let dir = folder("retry-mute-live");
        let run = runtime("retry-mute-live-run");
        let home = key_home(&dir, Some(run.as_os_str()));
        let key = a_key(FAKE_KEY);
        let bin = Path::new("/bin-dir");
        let bus = Path::new("/lamp/bus");
        prep(&dir, bin, bus, &key, DEFAULT_MODEL, "default", 1, &home).unwrap();
        mute_the_lamp(&dir);
        prep(&dir, bin, bus, &key, DEFAULT_MODEL, "default", 2, &home).unwrap();
        assert_still_muted(&dir);
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn a_retry_on_the_own_second_route_keeps_the_lamps_software_mute() {
        let dir = folder("retry-mute-own");
        let run = runtime("retry-mute-own-run");
        let home = key_home(&dir, Some(run.as_os_str()));
        prep_second(&dir, &home, &OWN).unwrap();
        mute_the_lamp(&dir);
        prep_second(&dir, &home, &OWN).unwrap();
        assert_still_muted(&dir);
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn a_retry_on_the_relay_route_keeps_the_lamps_software_mute() {
        let dir = folder("retry-mute-relay");
        let run = runtime("retry-mute-relay-run");
        let home = key_home(&dir, Some(run.as_os_str()));
        let set = [("LAMPOS_VOICE_RELAY_KEY", RELAY_KEY)];
        relay_launch(&dir, &home, &set).unwrap();
        mute_the_lamp(&dir);
        relay_launch(&dir, &home, &set).unwrap();
        assert_still_muted(&dir);
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn a_mute_the_restart_guard_left_is_not_the_persons_and_does_not_outlive_the_voice_that_crashed()
     {
        // A crash leaves the voice's own guard: the record muted, with `mute.json.restart-guard` beside it (LAMP_RESTORED_MUTE=on).
        // That mute was not chosen, and nothing in a virtual lamp lifts it (no hand): a restart that kept it came up deaf and
        // private for good (the person's Mac, 2 Dec: the voice never started its capture, second and speaker workers).
        let dir = folder("retry-guard");
        let run = runtime("retry-guard-run");
        let home = key_home(&dir, Some(run.as_os_str()));
        let key = a_key(FAKE_KEY);
        let bin = Path::new("/bin-dir");
        let bus = Path::new("/lamp/bus");
        prep(&dir, bin, bus, &key, DEFAULT_MODEL, "default", 1, &home).unwrap();
        mute_the_lamp(&dir);
        let voice = dir.join("voice");
        // The marker names the record it was written with (its `clock_id`, then its `through_us`), as the voice reads it.
        let guard_record =
            "{\"version\":1,\"clock_id\":\"boot-1\",\"muted\":true,\"through_us\":100}";
        fs::write(voice.join("mute.json"), guard_record).unwrap();
        fs::write(voice.join("mute.json.restart-guard"), "boot-1\n100\n").unwrap();
        prep(&dir, bin, bus, &key, DEFAULT_MODEL, "default", 2, &home).unwrap();
        for name in [
            "mute.json",
            "mute.json.restart-guard",
            ".mute.json.pending",
            ".mute.json.replacement",
        ] {
            assert!(
                !voice.join(name).exists(),
                "{name} outlived the crashed voice"
            );
        }
        // A mute the person chose has no guard marker: it stays (the three routes' tests above).
        mute_the_lamp(&dir);
        prep(&dir, bin, bus, &key, DEFAULT_MODEL, "default", 3, &home).unwrap();
        assert_still_muted(&dir);
        let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
    }

    #[test]
    fn a_marker_that_does_not_name_the_record_beside_it_leaves_the_persons_mute() {
        // `persist_muted` saves a person's mute with `through_us` moved on and returns the error when it could not remove the marker:
        // the stale marker then sits beside a mute that is the person's, which the voice does not take for its guard's (it checks
        // the identity) and this must not clear either. Nor a mute with a reason, nor a marker that is not two lines.
        let key = a_key(FAKE_KEY);
        let bin = Path::new("/bin-dir");
        let bus = Path::new("/lamp/bus");
        for (case, record, marker) in [
            (
                "a person's mute, through_us moved on",
                "{\"version\":1,\"clock_id\":\"boot-1\",\"muted\":true,\"through_us\":200}",
                "boot-1\n100\n",
            ),
            (
                "another boot's clock",
                "{\"version\":1,\"clock_id\":\"boot-2\",\"muted\":true,\"through_us\":100}",
                "boot-1\n100\n",
            ),
            (
                "a mute with a reason",
                "{\"version\":1,\"clock_id\":\"boot-1\",\"muted\":true,\"through_us\":100,\"reason\":\"sleep\"}",
                "boot-1\n100\n",
            ),
            (
                "a marker that is not the guard's two lines",
                "{\"version\":1,\"clock_id\":\"boot-1\",\"muted\":true,\"through_us\":100}",
                "guard",
            ),
        ] {
            let dir = folder("retry-stale-marker");
            let run = runtime("retry-stale-marker-run");
            let home = key_home(&dir, Some(run.as_os_str()));
            prep(&dir, bin, bus, &key, DEFAULT_MODEL, "default", 1, &home).unwrap();
            let voice = dir.join("voice");
            fs::write(voice.join("mute.json"), record).unwrap();
            fs::write(voice.join("mute.json.restart-guard"), marker).unwrap();
            prep(&dir, bin, bus, &key, DEFAULT_MODEL, "default", 2, &home).unwrap();
            assert_eq!(
                fs::read_to_string(voice.join("mute.json")).ok().as_deref(),
                Some(record),
                "{case}: the mute was cleared"
            );
            let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&run));
        }
    }

    /// Whether `pid` is a process that still runs: `kill(pid, 0)`, portable (no `/proc`, so it runs on a Mac too). A zombie still
    /// answers it, but these tests ask after the whole group is confirmed gone (`end_group`), which has no zombie in it.
    fn runs(pid: i32) -> bool {
        rustix::process::Pid::from_raw(pid)
            .is_some_and(|pid| rustix::process::test_kill_process(pid).is_ok())
    }

    #[test]
    fn a_watcher_that_is_killed_leaves_nothing_of_its_attempt_running_when_the_retry_starts() {
        // As `watched_command`: a shell in its own group with the real voice as its background child. The watcher dies
        // (killed, as the voice's own failure can do); the old voice, its background child, outlives it until poll ends the group.
        let dir = folder("retry-group");
        let pidfile = dir.join("pid");
        let background = std::cell::Cell::new(0i32);
        let alive_at_retry = std::cell::Cell::new(None);
        let starts = std::cell::Cell::new(0);
        let mut voice = Voice::start(|| {
            starts.set(starts.get() + 1);
            if starts.get() == 2 {
                // The retry begins here: nothing of the first attempt may still run.
                alive_at_retry.set(Some(runs(background.get())));
                return fake("sleep 60");
            }
            let mut shell = std::process::Command::new("sh");
            shell
                .args(["-c", "sleep 60 & echo $! > \"$1\"; wait", "lamp-part"])
                .arg(&pidfile)
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .process_group(0);
            shell.spawn()
        })
        .unwrap();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !pidfile.exists() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        background.set(
            fs::read_to_string(&pidfile)
                .unwrap()
                .trim()
                .parse()
                .unwrap(),
        );
        assert!(runs(background.get()), "the old voice runs before");
        // Kill only the watcher shell, as the failure does.
        let watcher = voice.child.as_ref().unwrap().id() as i32;
        rustix::process::kill_process(
            rustix::process::Pid::from_raw(watcher).unwrap(),
            rustix::process::Signal::KILL,
        )
        .unwrap();
        assert!(matches!(until_poll(&mut voice), Poll::Again(_)));
        assert_eq!(starts.get(), 2);
        assert_eq!(
            alive_at_retry.get(),
            Some(false),
            "the old attempt's background voice was still running when the retry began"
        );
        if let Some(mut child) = voice.take_child() {
            end_owned(&mut child);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_watcher_that_ends_late_leaves_nothing_of_its_attempt_running_either() {
        // A voice that ran past EARLY and ended is started again later, not at once: its group is ended when it ends.
        let dir = folder("late-group");
        let pidfile = dir.join("pid");
        let mut voice = Voice::start(|| {
            let mut shell = std::process::Command::new("sh");
            shell
                .args(["-c", "sleep 60 & echo $! > \"$1\"; wait", "lamp-part"])
                .arg(&pidfile)
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .process_group(0);
            shell.spawn()
        })
        .unwrap();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !pidfile.exists() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        let background: i32 = fs::read_to_string(&pidfile)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        voice.started -= EARLY + std::time::Duration::from_secs(1);
        let watcher = voice.child.as_ref().unwrap().id() as i32;
        rustix::process::kill_process(
            rustix::process::Pid::from_raw(watcher).unwrap(),
            rustix::process::Signal::KILL,
        )
        .unwrap();
        assert!(matches!(until_poll(&mut voice), Poll::Again(_)));
        assert!(!runs(background), "the old voice outlived its watcher");
        let _ = fs::remove_dir_all(&dir);
    }

    /// A watcher-shaped shell in its own group (so `Voice` owns the group), running `script`.
    fn grouped(script: &str, argument: &Path) -> io::Result<std::process::Child> {
        let mut shell = std::process::Command::new("sh");
        shell
            .args(["-c", script, "lamp-part"])
            .arg(argument)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .process_group(0);
        shell.spawn()
    }

    #[test]
    fn a_group_is_confirmed_gone_even_when_its_members_ignore_the_term() {
        // The leader is killed and reaped; what is left in its group ignores TERM (and so do its children): only KILL ends it,
        // and `end_group` says true only once `kill(-pgid, 0)` says there is nothing left.
        let dir = folder("end-group-confirm");
        let pidfile = dir.join("pid");
        let mut child =
            grouped("trap '' TERM; sleep 60 & echo $! > \"$1\"; wait", &pidfile).unwrap();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !pidfile.exists() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        let background: i32 = fs::read_to_string(&pidfile)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let group = owned_group(&child).expect("the shell leads its own group");
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(runs(background), "the member ignoring TERM runs before");
        assert!(end_group(group), "the group was not confirmed gone");
        assert!(!runs(background), "a member of the group is still running");
        assert!(end_group(group), "an empty group is gone at once");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_replacement_is_not_started_while_the_old_group_is_not_confirmed_gone_and_it_is_said_once()
    {
        static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        // The first two looks say the group is still there; the third says it is gone.
        fn third_time(_: rustix::process::Pid) -> bool {
            CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= 2
        }
        let dir = folder("unconfirmed");
        let starts = std::cell::Cell::new(0);
        let mut voice = Voice::start(|| {
            starts.set(starts.get() + 1);
            if starts.get() == 1 {
                grouped("echo 'lamp-voice: test fault' >&2; exit 1", &dir)
            } else {
                fake("sleep 30")
            }
        })
        .unwrap();
        voice.end = third_time;
        // The first end: said once, and nothing new is started.
        let Poll::Again(line) = until_poll(&mut voice) else {
            panic!("the end of the first attempt was not said");
        };
        assert!(line.contains("could not be confirmed gone"), "{line}");
        assert!(line.contains("not started again until it is"), "{line}");
        assert_eq!(
            starts.get(),
            1,
            "a replacement started beside the old group"
        );
        // The second look still finds it: quiet, and still nothing new.
        assert_eq!(voice.poll(), Poll::Running);
        assert_eq!(
            starts.get(),
            1,
            "a replacement started beside the old group"
        );
        // The third finds it gone: now the replacement starts, and says so.
        let Poll::Again(line) = voice.poll() else {
            panic!("the replacement was not started once the group was gone");
        };
        assert!(line.contains("is gone"), "{line}");
        assert_eq!(starts.get(), 2);
        if let Some(mut child) = voice.take_child() {
            end_owned(&mut child);
        }
        let _ = fs::remove_dir_all(&dir);
    }
    fn arguments(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn region_cn_is_taken_with_the_second_route_in_either_spelling() {
        for spelling in [
            &["--real-voice=second", "--page-audio", "--region", "CN"][..],
            &["--region=CN", "--real-voice=second", "--page-audio"][..],
        ] {
            assert_eq!(region_wanted(&arguments(spelling)), Ok(Some("CN")));
        }
        assert_eq!(
            region_wanted(&arguments(&["--real-voice=second", "--page-audio"])),
            Ok(None),
            "no flag, no region"
        );
    }

    #[test]
    fn a_region_the_voice_does_not_act_on_is_refused_before_anything_starts() {
        for refused in [
            &["--real-voice=second", "--region", "VN"][..],
            &["--real-voice=second", "--region", "cn"][..],
            &["--real-voice=second", "--region"][..],
            &["--real-voice=second", "--region="][..],
            &["--region", "CN"][..],
            &["--page-audio", "--region=CN"][..],
            &["--real-voice", "--page-audio", "--region", "CN"][..],
        ] {
            let said = region_wanted(&arguments(refused)).expect_err(&format!("{refused:?}"));
            assert!(said.contains("--region"), "{said}");
        }
    }

    #[test]
    fn the_region_file_is_private_and_written_again_after_every_fresh_voice_folder() {
        let dir = folder("region-file");
        let voice = dir.join("voice");
        fresh_voice_folder(&voice).unwrap();
        write_region(&dir, "CN").unwrap();
        let file = voice.join("region");
        assert_eq!(fs::read_to_string(&file).unwrap(), "CN\n");
        assert_eq!(fs::metadata(&file).unwrap().mode() & 0o777, 0o600);
        // A restart makes the folder new: the file is gone with it (what a kill-and-rewrite loop had to work around) and is
        // written again, the same, by the next preparation.
        fresh_voice_folder(&voice).unwrap();
        assert!(!file.exists(), "a new folder keeps no region");
        write_region(&dir, "CN").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "CN\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_memory_switches_are_the_product_units_lines() {
        let unit = include_str!("../../../deploy/product/lamp-voice.service");
        let product: Vec<(&str, &str)> = unit
            .lines()
            .filter_map(|line| line.strip_prefix("Environment="))
            .filter_map(|line| line.split_once('='))
            .filter(|(name, _)| {
                (name.starts_with("LAMP_MEMORY_") && *name != "LAMP_MEMORY_SOCKET")
                    || [
                        "LAMP_SESSION_PERSON",
                        "LAMP_SECOND_MEMORY_HITS",
                        "LAMP_DESK_OWNER_HOLD",
                        "LAMP_LAMP_LINES_OWNER",
                        "LAMP_NIGHTLY_RETRY_ONCE",
                        "LAMP_REFUSED_KEEP_KEEPS_EXCHANGE",
                        "LAMP_TOLD_DATES",
                        "LAMP_NEXT_WEEKDAY_NEXT_WEEK",
                        "LAMP_NIGHTLY_ANY_QUIET",
                    ]
                    .contains(name)
            })
            .collect();
        assert_eq!(
            MEMORY_SWITCHES,
            &product[..],
            "the virtual lamp's memory switches follow the product unit's, line for line"
        );
        let set = memory_environment(Path::new("/m/memory.sock"));
        assert_eq!(
            set[0],
            ("LAMP_MEMORY_SOCKET".to_owned(), "/m/memory.sock".to_owned())
        );
        assert_eq!(set.len(), MEMORY_SWITCHES.len() + 1);
    }

    /// Virtual = real: the voice's call switches are the product unit's own lines, and a call switch the unit gains is not left out unseen.
    #[test]
    fn the_voices_call_switches_are_the_product_units_and_the_unit_gains_none_unseen() {
        let unit = include_str!("../../../deploy/product/lamp-voice.service");
        let set = name_environment();
        assert!(set.contains(&("LAMP_NAME_NEAR".to_owned(), "on".to_owned())));
        for (key, _) in unit_environment(unit).filter(|(key, _)| {
            ["LAMP_NAME", "LAMP_CALL_"]
                .iter()
                .any(|prefix| key.starts_with(prefix))
        }) {
            assert!(
                NAME_SWITCHES.contains(&key) || NAME_NOT_A_CALL.contains(&key),
                "{key} is a new line of the unit: a call's switch (NAME_SWITCHES) or not (NAME_NOT_A_CALL)?"
            );
        }
    }

    #[test]
    fn the_say_service_is_on_and_its_socket_is_the_lamp_s() {
        let unit = include_str!("../../../deploy/product/lamp-voice.service");
        assert!(
            unit.lines().any(|line| line == "Environment=LAMP_SAY=on"),
            "the product unit's line"
        );
        let set = say_environment(Path::new("/lamp/dir"));
        assert!(set.contains(&("LAMP_SAY".to_owned(), "on".to_owned())));
        assert!(set.contains(&(
            "LAMP_SAY_SOCKET".to_owned(),
            "/lamp/dir/say.sock".to_owned()
        )));
    }

    #[test]
    fn the_skills_and_schedule_switches_wait_for_the_services_outside() {
        let none: Vec<String> = vec!["run".into(), "--real-voice=second".into()];
        let outside: Vec<String> = vec!["run".into(), "--services-outside".into()];
        assert!(
            !services_outside(&none),
            "a plain real-voice run has no lamp-skills behind it"
        );
        assert!(services_outside(&outside));
    }

    #[test]
    fn the_built_in_skills_are_offered_through_the_product_units_switch_and_folder() {
        let unit = include_str!("../../../deploy/product/lamp-voice.service");
        assert!(
            unit.lines()
                .any(|line| line == "Environment=LAMP_USE_SKILL=on"),
            "the product unit's line"
        );
        let set = skills_environment(Path::new("/lamp/dir"));
        assert!(set.contains(&("LAMP_USE_SKILL".to_owned(), "on".to_owned())));
        assert!(set.contains(&(
            "LAMP_SKILLS_DIR".to_owned(),
            "/lamp/dir/skills-tools".to_owned()
        )));
        assert!(set.contains(&(
            "LAMP_ACTIONS_DIR".to_owned(),
            "/lamp/dir/actions".to_owned()
        )));
    }

    #[test]
    fn the_schedule_switches_are_the_product_units_lines() {
        let unit = include_str!("../../../deploy/product/lamp-voice.service");
        for (name, value) in SCHEDULE_SWITCHES {
            assert!(
                unit.lines()
                    .any(|line| line == format!("Environment={name}={value}")),
                "{name}={value} is not a line of the product unit"
            );
        }
        let set = schedule_environment(Path::new("/lamp/dir"));
        assert!(set.contains(&(
            "LAMP_SCHEDULE_SOCKET".to_owned(),
            "/lamp/dir/schedule/call.sock".to_owned()
        )));
        assert!(set.contains(&(
            "LAMP_SCHEDULE_DELIVERY_DIR".to_owned(),
            "/lamp/dir/schedule-delivery".to_owned()
        )));
    }

    #[test]
    fn the_tasks_switches_are_the_product_units_lines() {
        let unit = include_str!("../../../deploy/product/lamp-voice.service");
        for (name, value) in TASKS_SWITCHES {
            assert!(
                unit.lines().any(|line| line
                    .strip_prefix("Environment=")
                    .is_some_and(|kv| kv == format!("{name}={value}"))),
                "{name}={value} is not a line of the product unit"
            );
        }
        let set = tasks_environment(
            Path::new("/lamp/tasks"),
            Path::new("/usr/local/bin/harness"),
        );
        assert_eq!(
            set[0],
            ("LAMP_TASKS_DIR".to_owned(), "/lamp/tasks".to_owned())
        );
        assert_eq!(set[1].0, "LAMP_TASKS_NEEDS");
        assert_eq!(set.len(), TASKS_SWITCHES.len() + 3);
    }

    #[test]
    fn a_region_that_cannot_be_written_takes_the_key_copy_with_it() {
        let dir = std::env::temp_dir().join(format!("lamp-sim-region-fail-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let key_home = dir.join("keys");
        fs::create_dir_all(&key_home).unwrap();
        fs::write(key_home.join("gemini.key"), "not a key").unwrap();
        // A folder where the region file goes: the write fails.
        fs::create_dir_all(dir.join("voice").join("region").join("in-the-way")).unwrap();
        assert!(write_region_or_forget_key(&dir, "CN", &key_home).is_err());
        assert!(!key_home.exists(), "the key's copy stayed");
        fs::remove_dir_all(&dir).unwrap();
    }
}
