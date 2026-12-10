//! Phonon in the native virtual lamp: `lamp-sim run DIR --kit` starts the `lamp-phonon` beside lamp-sim (`LAMP_PHONON=off` does not) and the
//! stand-in voice speaks through it (phonon_say.rs), on this computer's speaker or the browser page's (`--page-audio`). The container does the same in its
//! entrypoint (tools/virtual-lamp/entrypoint.sh) and never passes `--kit`.
//!
//! As the unit holds it on a lamp: one tensor thread, a ceiling of 600 MB (MemoryMax), and at most five starts (StartLimitBurst), after which
//! the stand-in speaks as before. The model (about 65 MB, every file checked against its pinned
//! SHA-256 by lamp-phonon itself) is fetched on the first start and kept in `~/.lampsim/phonon` for every later run. A fetch that fails
//! leaves the stand-in voice, and one line says so.
//!
//! `LAMP_SIM_SPEAKER=silent`: Phonon is not started, fetched or asked, so none of its sound reaches this computer's speaker or a page.
use std::{
    fs,
    io::{self, Write},
    os::unix::{
        fs::{DirBuilderExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Stdio,
    sync::OnceLock,
    thread,
    time::Duration,
};

const PROGRAM: &str = "lamp-phonon";
/// The switch and the voice's name, the container's own.
const SWITCH: &str = "LAMP_PHONON";
const VOICE: &str = "LAMP_PHONON_VOICE";
const STARTS: u32 = 5;
const AGAIN: Duration = Duration::from_secs(5);
/// `watched` (main.rs) with the unit's MemoryMax of 600 MB (in KiB, as `ps` says it on Linux and macOS).
const WATCH: &str = "\"$@\" & F=$!; \
    while kill -0 \"$OWNER\" 2>/dev/null && kill -0 $F 2>/dev/null; do \
      R=$(ps -o rss= -p $F 2>/dev/null); \
      if [ $((${R:-0})) -gt 614400 ]; then echo 'lamp-phonon: above its 600 MB ceiling, ended' >&2; kill -KILL $F; fi; \
      sleep 2; \
    done; kill $F 2>/dev/null; wait $F 2>/dev/null";

static STARTED: OnceLock<(PathBuf, &'static str)> = OnceLock::new();

/// The socket and voice of the `lamp-phonon` this lamp-sim started, for the stand-in voice.
pub(crate) fn started() -> Option<(PathBuf, &'static str)> {
    STARTED.get().cloned()
}

/// On unless `LAMP_PHONON=off`.
pub fn wanted() -> bool {
    std::env::var(SWITCH).map_or(true, |value| value != "off")
}

/// Whether the model is already kept in `state` (its largest file, the last of the fetch to matter here).
fn kept(state: &Path) -> bool {
    state.join("phonon-31m-en").join("model.q8.gguf").is_file()
}

/// A program on `PATH` that can play the sound (voice.rs's players).
fn player() -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|folder| {
            ["paplay", "aplay", "ffplay"]
                .iter()
                .any(|name| folder.join(name).is_file())
        })
    })
}

fn private(folder: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
}

/// Starts `lamp-phonon` and keeps it started, if it is beside lamp-sim and its sound can be heard. `page`: the page is the speaker.
/// True when the stand-in voice will speak through it.
pub fn start(bin: &Path, dir: &Path, page: bool) -> io::Result<bool> {
    start_with(bin, dir, page, crate::voice::silent())
}

fn start_with(bin: &Path, dir: &Path, page: bool, silent: bool) -> io::Result<bool> {
    if silent {
        return Ok(false);
    }
    let program = bin.join(PROGRAM);
    if !program.is_file() {
        // A build from source with no lamp-phonon is as it was; said only to one who asked for it.
        if std::env::var(SWITCH).is_ok_and(|value| value == "on") {
            eprintln!(
                "lamp-sim: {SWITCH}=on, but there is no {PROGRAM} beside lamp-sim: the stand-in voice speaks as before"
            );
        }
        return Ok(false);
    }
    if !page && !player() {
        eprintln!(
            "lamp-sim: the lamp's own voice (Phonon) needs paplay, aplay or ffplay to be heard here (macOS: brew install ffmpeg): the stand-in voice speaks as before"
        );
        return Ok(false);
    }
    let voice = std::env::var(VOICE)
        .ok()
        .and_then(|name| lamp_msgs::phonon::voice(&name))
        .unwrap_or(lamp_msgs::phonon::VOICES[0])
        .name;
    // Kept between runs, so the model is fetched once.
    let state = match std::env::var_os("HOME") {
        Some(home) => Path::new(&home).join(".lampsim").join("phonon"),
        None => dir.join("phonon").join("state"),
    };
    let socket = prepare(dir, &state, voice)?;
    let _ = STARTED.set((socket.clone(), voice));
    let log = dir.join("phonon.log");
    if !kept(&state) {
        eprintln!(
            "lamp-sim: fetching the lamp's voice (Phonon), about 65 MB, once, into {} ({SWITCH}=off to skip); the stand-in voice speaks until it serves",
            state.display()
        );
    }
    thread::Builder::new()
        .name("phonon".to_owned())
        .spawn(move || keep(&program, &socket, &state, &log, AGAIN))?;
    Ok(true)
}

/// Its folders and the voice's name, as a credential of the unit gives it. Returns the socket, with nothing of an earlier run at it.
fn prepare(dir: &Path, state: &Path, voice: &str) -> io::Result<PathBuf> {
    let folder = dir.join("phonon");
    private(&folder.join("cred"))?;
    private(state)?;
    let mut name = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(folder.join("cred").join("own_phonon.voice"))?;
    writeln!(name, "{voice}")?;
    let socket = folder.join("phonon.sock");
    let _ = fs::remove_file(&socket);
    Ok(socket)
}

/// Runs it until it has ended [`STARTS`] times, then says so once.
fn keep(program: &Path, socket: &Path, state: &Path, log: &Path, again: Duration) {
    for _ in 0..STARTS {
        let run = || -> io::Result<()> {
            let out = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .mode(0o600)
                .open(log)?;
            crate::keys::command("sh")
                .args(["-c", WATCH, "lamp-part"])
                .arg(program)
                .arg("serve")
                .arg("--socket")
                .arg(socket)
                .arg("--state")
                .arg(state)
                .env("OWNER", std::process::id().to_string())
                .env("LAMP_PHONON_THREADS", "1")
                .env("LAMP_PHONON_PIN", "all")
                .env("CREDENTIALS_DIRECTORY", socket.with_file_name("cred"))
                .stdin(Stdio::null())
                .stdout(out.try_clone()?)
                .stderr(out)
                .process_group(0)
                .status()?;
            Ok(())
        };
        if let Err(error) = run() {
            eprintln!("lamp-sim: {PROGRAM} did not start: {error}");
        }
        let _ = fs::remove_file(socket);
        thread::sleep(again);
    }
    eprintln!(
        "lamp-sim: the lamp's own voice (Phonon) ended five times in a row (no network for its model? log: {}): the stand-in voice speaks as before",
        log.display()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phonon-run-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        private(&dir).unwrap();
        dir
    }

    /// An executable `lamp-phonon` holding `text`, written by a process of its own: were it written here, a child another test forks
    /// meanwhile would hold the file open for writing, and running it would fail with "Text file busy".
    fn script(dir: &Path, text: &str) -> PathBuf {
        let program = dir.join(PROGRAM);
        let mut writer = std::process::Command::new("sh")
            .args(["-c", "cat > \"$1\" && chmod 700 \"$1\"", "sh"])
            .arg(&program)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        writer
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
        assert!(writer.wait().unwrap().success());
        program
    }

    #[test]
    fn with_no_lamp_phonon_beside_lamp_sim_the_stand_in_is_left_as_it_was() {
        let dir = folder("none");
        assert!(!start(&dir, &dir, false).unwrap());
        assert!(!dir.join("phonon").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn silent_starts_no_lamp_phonon_for_the_host_or_a_page() {
        let dir = folder("silent");
        fs::write(dir.join(PROGRAM), "").unwrap();
        for page in [false, true] {
            assert!(!start_with(&dir, &dir, page, true).unwrap());
        }
        assert!(!dir.join("phonon").exists());
        assert!(started().is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn it_is_started_five_times_with_the_unit_s_settings_and_then_given_up() {
        let dir = folder("five");
        let program = script(
            &dir,
            "#!/bin/sh\necho \"$* $LAMP_PHONON_THREADS $LAMP_PHONON_PIN $(cat \"$CREDENTIALS_DIRECTORY/own_phonon.voice\")\"\n",
        );
        let state = dir.join("state");
        let socket = prepare(&dir, &state, "Freya").unwrap();
        let log = dir.join("phonon.log");
        keep(&program, &socket, &state, &log, Duration::from_millis(1));
        let said = fs::read_to_string(&log).unwrap();
        let line = format!(
            "serve --socket {} --state {} 1 all Freya",
            socket.display(),
            state.display()
        );
        assert_eq!(said.lines().filter(|l| *l == line).count(), 5, "{said}");
        fs::remove_dir_all(dir).unwrap();
    }
}
