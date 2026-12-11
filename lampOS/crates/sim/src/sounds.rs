//! The room's sound chain on the simulator, behind one switch: `LAMP_SOUNDS=on` starts the real `lamp-ears` (the room sound classes
//! and the body sounds, YAMNet on the CPU) and the real `lamp-name` ("Hey Lamp"), both reading the lamp's microphone off the bus
//! (`mic1/audio`, which `--microphone` or `--page` publishes). On when the variable is exactly `on`, and by itself with
//! `--kit --page` where both programs are beside lamp-sim (the bundle of `tools/native-sim.sh`; the variable set to anything
//! else, `off` say, stops that). Otherwise the stand-ins stay and their timing is untouched.
//!
//! The switch, or the page's microphone button, IS the developer's yes to hearing their own room and their own voice from their
//! own microphone: the yes the product's code asks for is written inside the lamp's own folder (`DIR/consent/room-sounds.json`, [`give_yes`]), never under
//! `/var/lib`, and lamp-ears is told where it is (`LAMP_EARS_ROOM_SOUNDS_FILE`, read only with `--device bus:mic1`). lamp-sim
//! says once what is heard and from which microphone. Nothing is recorded: lamp-ears keeps only its two-second
//! classifier window in memory and no bus recorder is started (`LAMP_BUS_AUDIO` is not set); lamp-name keeps no sound at all.
//!
//! The microphone lease is the voice's, as on a lamp: lamp-ears' privacy route (`no-slide`) opens the microphone only while
//! `voice/privacy` says it is permitted. The real voice says it when it runs; with no key the stand-in voice says exactly the
//! same lease (`voice.rs` `standing`: no slide, permitted, renewed every 10 ms) and nothing more, so the chain works keyless too.
//! The switch needs a microphone: `--microphone` (the host's) or `--page` (the browser's); without one it is refused in words
//! before anything starts. `--page-audio` alone (the container's try-it page) is not read.
//!
//! The weights are the product's own, fetched once on first use by `models::ensure` against `deploy/product/models.json`'s pins.
use std::path::{Path, PathBuf};

/// The switch.
pub const SWITCH: &str = "LAMP_SOUNDS";
pub const EARS: &str = "lamp-ears";
pub const NAME: &str = "lamp-name";

/// The room-sound model's two files (the graph and its weights beside it) and the name's three, by the names the product places.
pub const YAMNET: [&str; 2] = ["yamnet.onnx", "yamnet.data"];
pub const NAME_FILES: [&str; 3] = ["melspectrogram.onnx", "embedding_model.onnx", "name.onnx"];

/// Whether the switch is on: exactly `on`.
pub fn wanted(value: Option<&str>) -> bool {
    value == Some("on")
}

/// Whether the chain runs: asked for, or the variable unset on a kit lamp with its own page and both programs there.
pub fn asked(value: Option<&str>, kit_with_page: bool, bin: &Path) -> bool {
    wanted(value)
        || (value.is_none()
            && kit_with_page
            && [EARS, NAME]
                .iter()
                .all(|program| bin.join(program).is_file()))
}

/// Why the chain cannot start with these options, or nothing.
pub fn refusal(microphone: bool, bin: &Path) -> Option<String> {
    if !microphone {
        return Some(format!(
            "{SWITCH}=on needs a microphone: start with --page (the browser's) or --microphone (this computer's)"
        ));
    }
    [EARS, NAME]
        .into_iter()
        .find(|program| !bin.join(program).is_file())
        .map(|program| {
            format!(
                "{SWITCH}=on needs {program} in {} (build it: cargo build --release -p {program})",
                bin.display()
            )
        })
}

/// What to run: the program, its arguments and the environment it is given.
#[derive(Debug, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// Variables the program must not inherit from the developer's shell.
    pub env_remove: Vec<String>,
}

/// What neither program may inherit: `LAMP_BUS_AUDIO=on` in a developer's shell would make lamp-ears publish raw PCM on `mic1/audio`,
/// the topic it reads (a loop, and a raw-sound publisher against "nothing is recorded or exported").
pub const NOT_INHERITED: [&str; 1] = ["LAMP_BUS_AUDIO"];

/// `launch`'s arguments, environment and removals put on `command` (whose program is already chosen).
pub fn apply(launch: &Launch, command: &mut std::process::Command) {
    command.args(&launch.args);
    for name in &launch.env_remove {
        command.env_remove(name);
    }
    for (name, value) in &launch.env {
        command.env(name, value);
    }
}

/// The said-once line: what is heard and from which microphone.
pub fn told(page: bool) -> String {
    let microphone = if page {
        "the browser's microphone, once its page turns it on"
    } else {
        "this computer's microphone"
    };
    format!(
        "lamp-sim: room sounds (speech, music, laughter, door, footsteps, coughs, sneezes, sniffs, wheezes) and \"Hey Lamp\" are heard from {microphone}; nothing is kept ({SWITCH}=off stops it)"
    )
}

/// `lamp-ears --device bus:mic1` with the room-sound classes and the body sounds, on the lamp's bus, the no-slide route the real voice's lease rides.
pub fn ears(bin: &Path, bus_root: &Path, folder: &Path, yes: &Path) -> Launch {
    Launch {
        program: bin.join(EARS),
        args: vec![
            "--device".into(),
            lamp_ears_device().into(),
            "--bus-root".into(),
            bus_root.display().to_string(),
        ],
        env: [
            ("LAMP_PRIVACY_CONTROLS", "no-slide".to_owned()),
            ("LAMP_EARS_CLASSES", "on".to_owned()),
            ("LAMP_EARS_BODY_SOUNDS", "on".to_owned()),
            (
                "LAMP_EARS_CLASSES_MODEL",
                folder.join(YAMNET[0]).display().to_string(),
            ),
            // The yes is the switch's, kept in the lamp's own folder.
            ("LAMP_EARS_ROOM_SOUNDS_FILE", yes.display().to_string()),
        ]
        .map(|(name, value)| (name.to_owned(), value))
        .to_vec(),
        env_remove: NOT_INHERITED.map(str::to_owned).to_vec(),
    }
}

fn lamp_ears_device() -> &'static str {
    "bus:mic1"
}

/// `lamp-name` on mic1, with the product unit's thresholds (`deploy/product/lamp-name.service`).
pub fn name(bin: &Path, bus_root: &Path, folder: &Path) -> Launch {
    Launch {
        program: bin.join(NAME),
        args: [
            "--models",
            &folder.display().to_string(),
            "--microphone",
            "mic1",
            "--least",
            "0.9",
            "--step-ms",
            "10",
            "--wake",
            "0.03",
            "--near",
            "0.5",
            "--bus-root",
            &bus_root.display().to_string(),
        ]
        .map(str::to_owned)
        .to_vec(),
        env: Vec::new(),
        env_remove: NOT_INHERITED.map(str::to_owned).to_vec(),
    }
}

/// The developer's yes to room sounds, in the lamp's own folder (`DIR/consent/room-sounds.json`, mode 0600), as the product's
/// readers read it (`lamp_msgs::consent`). Given by the switch, said at start, kept only in that folder. The file's path.
pub fn give_yes(dir: &Path) -> std::io::Result<PathBuf> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let folder = dir.join("consent");
    std::fs::create_dir_all(&folder)?;
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700))?;
    let file = folder.join("room-sounds.json");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let bytes = lamp_msgs::consent::bytes(lamp_msgs::consent::ROOM_SOUNDS, now, "developer");
    let _ = std::fs::remove_file(&file);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file)?
        .write_all(&bytes)?;
    Ok(file)
}

/// The weights, fetched once and pinned: the folder they are in.
pub fn ensure_weights(folder: &Path) -> Result<(), String> {
    ensure_weights_through(folder, |_| {})
}

/// [`ensure_weights`] with a say in the fetching command (a test gives it a proxy that is closed).
fn ensure_weights_through(
    folder: &Path,
    set: impl Fn(&mut std::process::Command),
) -> Result<(), String> {
    for file in YAMNET.iter().chain(NAME_FILES.iter()) {
        crate::models::ensure_through(folder, file, &set)?;
    }
    Ok(())
}

/// The one line said when the weights cannot be had: what failed, what the lamp does without them, and how to try again.
pub fn without_weights(why: &str) -> String {
    format!(
        "lamp-sim: no room sounds this run: {why}. The lamp goes on without room sounds or the name; check the network (or the proxy) and start again to retry"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fetch_that_cannot_connect_is_one_line_with_the_why_and_the_retry_and_keeps_no_file() {
        let folder = crate::test_root().join(format!("lamp-sim-noweights-{}", std::process::id()));
        // Nothing listens on port 9: curl is refused at once, with no network used.
        let why = ensure_weights_through(&folder, |command| {
            command
                .env("https_proxy", "http://127.0.0.1:9")
                .env("HTTPS_PROXY", "http://127.0.0.1:9")
                .env_remove("no_proxy")
                .env_remove("NO_PROXY");
        })
        .unwrap_err();
        let line = without_weights(&why);
        assert!(line.contains("curl could not fetch https://"), "{line}");
        assert!(line.contains("start again to retry"), "{line}");
        assert!(!line.contains('\n'), "{line}");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn only_the_exact_word_turns_it_on() {
        assert!(wanted(Some("on")));
        for other in [
            None,
            Some(""),
            Some("off"),
            Some("ON"),
            Some("1"),
            Some("on "),
        ] {
            assert!(!wanted(other), "{other:?}");
        }
    }

    #[test]
    fn a_kit_lamp_with_its_page_hears_by_itself_only_with_both_programs() {
        let bin = crate::test_root().join(format!("lamp-sim-asked-{}", std::process::id()));
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join(EARS), "").unwrap();
        assert!(!asked(None, true, &bin), "lamp-name is missing");
        std::fs::write(bin.join(NAME), "").unwrap();
        assert!(asked(None, true, &bin));
        assert!(!asked(None, false, &bin));
        assert!(!asked(Some("off"), true, &bin));
        assert!(asked(Some("on"), false, &bin));
        let _ = std::fs::remove_dir_all(&bin);
    }

    #[test]
    fn it_is_refused_in_words_without_a_microphone_or_the_binaries() {
        let bin = crate::test_root().join(format!("lamp-sim-sounds-{}", std::process::id()));
        std::fs::create_dir_all(&bin).unwrap();
        assert!(refusal(false, &bin).unwrap().contains("--microphone"));
        assert!(refusal(true, &bin).unwrap().contains("lamp-ears"));
        std::fs::write(bin.join(EARS), "").unwrap();
        assert!(refusal(true, &bin).unwrap().contains("lamp-name"));
        std::fs::write(bin.join(NAME), "").unwrap();
        assert_eq!(refusal(true, &bin), None);
        let _ = std::fs::remove_dir_all(&bin);
    }

    #[test]
    fn the_ears_hear_the_bus_microphone_on_the_no_slide_route_and_write_no_recording() {
        let launch = ears(
            Path::new("/b"),
            Path::new("/bus"),
            Path::new("/m"),
            Path::new("/d/consent/room-sounds.json"),
        );
        assert_eq!(launch.program, Path::new("/b/lamp-ears"));
        assert_eq!(launch.args, ["--device", "bus:mic1", "--bus-root", "/bus"]);
        let env = |name: &str| {
            launch
                .env
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(env("LAMP_PRIVACY_CONTROLS"), Some("no-slide"));
        assert_eq!(env("LAMP_EARS_CLASSES"), Some("on"));
        assert_eq!(env("LAMP_EARS_BODY_SOUNDS"), Some("on"));
        assert_eq!(env("LAMP_EARS_CLASSES_MODEL"), Some("/m/yamnet.onnx"));
        assert_eq!(
            env("LAMP_EARS_ROOM_SOUNDS_FILE"),
            Some("/d/consent/room-sounds.json")
        );
        assert_eq!(
            env("LAMP_NOTICING_BY_DEFAULT"),
            None,
            "no default is switched on"
        );
        assert_eq!(
            env("LAMP_BUS_AUDIO"),
            None,
            "no raw sound is exported to anyone"
        );
    }

    /// The developer's shell has `LAMP_BUS_AUDIO=on`: neither program is given it (the parent's value is set on the command first,
    /// as a child inherits it, then the launch is applied, and the child says what it sees).
    #[test]
    fn a_bus_audio_switch_in_the_developers_shell_reaches_neither_program() {
        let launches = [
            ears(
                Path::new("/b"),
                Path::new("/bus"),
                Path::new("/m"),
                Path::new("/y"),
            ),
            name(Path::new("/b"), Path::new("/bus"), Path::new("/m")),
        ];
        for launch in &launches {
            let mut command = std::process::Command::new("/bin/sh");
            command
                .args(["-c", "printf %s \"${LAMP_BUS_AUDIO-unset}\""])
                .env("LAMP_BUS_AUDIO", "on");
            let seen = |mut command: std::process::Command| {
                String::from_utf8(command.output().unwrap().stdout).unwrap()
            };
            let before = {
                let mut again = std::process::Command::new("/bin/sh");
                again
                    .args(["-c", "printf %s \"${LAMP_BUS_AUDIO-unset}\""])
                    .env("LAMP_BUS_AUDIO", "on");
                seen(again)
            };
            assert_eq!(before, "on", "the test's parent value is inherited");
            let bare = Launch {
                program: PathBuf::new(),
                args: Vec::new(),
                env: launch.env.clone(),
                env_remove: launch.env_remove.clone(),
            };
            apply(&bare, &mut command);
            assert_eq!(seen(command), "unset", "{:?}", launch.program);
        }
    }

    #[test]
    fn the_yes_is_kept_in_the_lamps_own_folder_and_read_as_a_yes_by_the_products_rule() {
        let dir = crate::test_root().join(format!("lamp-sim-yes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = give_yes(&dir).unwrap();
        assert_eq!(file, dir.join("consent/room-sounds.json"));
        assert!(lamp_msgs::consent::allowed(
            &file,
            lamp_msgs::consent::ROOM_SOUNDS,
            false
        ));
        // Given again, it is whole again, not appended to.
        assert_eq!(give_yes(&dir).unwrap(), file);
        assert!(lamp_msgs::consent::allowed(
            &file,
            lamp_msgs::consent::ROOM_SOUNDS,
            false
        ));
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_name_listens_to_mic1_with_the_product_units_thresholds() {
        let unit = include_str!("../../../deploy/product/lamp-name.service");
        let launch = name(Path::new("/b"), Path::new("/bus"), Path::new("/m"));
        let line = unit
            .lines()
            .find(|line| line.starts_with("ExecStart="))
            .unwrap();
        for pair in ["--least 0.9", "--step-ms 10", "--wake 0.03", "--near 0.5"] {
            assert!(line.contains(pair), "{pair}");
            let (flag, value) = pair.split_once(' ').unwrap();
            let at = launch.args.iter().position(|arg| arg == flag).unwrap();
            assert_eq!(launch.args[at + 1], value);
        }
        let at = launch
            .args
            .iter()
            .position(|arg| arg == "--microphone")
            .unwrap();
        assert_eq!(launch.args[at + 1], "mic1");
    }
}
