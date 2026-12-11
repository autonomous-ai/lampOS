//! The room's sound chain on the simulator: with a microphone on (`--microphone`, or the page's with `--page`/`--page-audio`), the real
//! `lamp-ears` (the room sound classes and the body sounds, YAMNet on the CPU) and the real `lamp-name` ("Hey Lamp") read it off the bus
//! (`mic1/audio`), when both programs are beside lamp-sim.
//!
//! Turning the microphone on (the flag, or the browser's permission for the page) IS the developer's yes to hearing their own room and
//! voice: the yes the product's code asks for is written inside the lamp's own folder (`DIR/consent/room-sounds.json`, [`give_yes`]),
//! never under `/var/lib`, and lamp-ears is told where it is (`LAMP_EARS_ROOM_SOUNDS_FILE`, read only with `--device bus:mic1`). lamp-sim
//! says once what is heard. Nothing is recorded: lamp-ears keeps only its two-second classifier window in memory and no bus recorder is
//! started (`LAMP_BUS_AUDIO` is not set); lamp-name keeps no sound at all.
//!
//! The microphone lease is the voice's, as on a lamp: lamp-ears' privacy route (`no-slide`) opens the microphone only while
//! `voice/privacy` says it is permitted. The real voice says it when it runs; with no key the stand-in voice says exactly the
//! same lease (`voice.rs` `standing`: no slide, permitted, renewed every 10 ms) and nothing more, so the chain works keyless too.
//!
//! The weights are the product's own, fetched once on first use by `models::ensure` against `deploy/product/models.json`'s pins.
use std::path::{Path, PathBuf};

pub const EARS: &str = "lamp-ears";
pub const NAME: &str = "lamp-name";

/// The room-sound model's two files (the graph and its weights beside it) and the name's three, by the names the product places.
pub const YAMNET: [&str; 2] = ["yamnet.onnx", "yamnet.data"];
pub const NAME_FILES: [&str; 3] = ["melspectrogram.onnx", "embedding_model.onnx", "name.onnx"];

/// Why the chain cannot run here, or nothing: both programs beside lamp-sim.
pub fn missing(bin: &Path) -> Option<String> {
    [EARS, NAME]
        .into_iter()
        .find(|program| !bin.join(program).is_file())
        .map(|program| {
            format!(
                "lamp-sim: room sounds and \"Hey Lamp\" are not heard: no {program} in {} (build it: cargo build --release -p {program})",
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
pub const TOLD: &str = "lamp-sim: the microphone is on, so the room's sounds (speech, music, laughter, door, footsteps, and coughs, sneezes, sniffs, wheezes) and the name \"Hey Lamp\" are heard from it, by the product's own lamp-ears and lamp-name; nothing is recorded or kept";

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
            // The yes is the microphone's, kept in the lamp's own folder.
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
            "--steps",
            "0.1",
            "--bus-root",
            &bus_root.display().to_string(),
        ]
        .map(str::to_owned)
        .to_vec(),
        env: Vec::new(),
        env_remove: NOT_INHERITED.map(str::to_owned).to_vec(),
    }
}

/// What the body is given beside the real lamp-name: it turns to a call (`--look-at-name on`, as `deploy/product/lamp-body.service` has it).
/// Nothing without them, so the stand-in body is as it was.
pub fn body_arguments(sounds_on: bool) -> &'static [&'static str] {
    if sounds_on {
        &["--look-at-name", "on"]
    } else {
        &[]
    }
}

/// The developer's yes to room sounds, in the lamp's own folder (`DIR/consent/room-sounds.json`, mode 0600), as the product's
/// readers read it (`lamp_msgs::consent`). Given by turning the microphone on, said at start, kept only in that folder. The file's path.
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
        "lamp-sim: room sounds and \"Hey Lamp\" are off for this run: {why}. The lamp goes on without room sounds or the name; check the network (or the proxy) and start again to retry"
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
    fn it_runs_only_with_both_programs_beside_lamp_sim_and_says_which_is_missing() {
        let bin = crate::test_root().join(format!("lamp-sim-sounds-{}", std::process::id()));
        std::fs::create_dir_all(&bin).unwrap();
        assert!(missing(&bin).unwrap().contains("lamp-ears"));
        std::fs::write(bin.join(EARS), "").unwrap();
        assert!(missing(&bin).unwrap().contains("lamp-name"));
        std::fs::write(bin.join(NAME), "").unwrap();
        assert_eq!(missing(&bin), None);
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
    fn the_body_turns_to_a_call_only_with_the_sounds_and_as_the_product_unit_says() {
        assert!(body_arguments(false).is_empty());
        let unit = include_str!("../../../deploy/product/lamp-body.service");
        let line = unit
            .lines()
            .find(|line| line.starts_with("ExecStart="))
            .unwrap();
        assert!(!body_arguments(true).is_empty());
        assert!(line.contains(&body_arguments(true).join(" ")), "{line}");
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
        for pair in [
            "--least 0.9",
            "--step-ms 10",
            "--wake 0.03",
            "--near 0.5",
            "--steps 0.1",
        ] {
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
