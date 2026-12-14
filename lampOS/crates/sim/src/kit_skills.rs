//! The lamp's built-in skills beside the kit's door (`--kit`): the bundle's `builtin-skills` holds
//! the folders a lamp gets (lamp-update's product skills, off where a lamp has them off). They are
//! copied into `DIR/skills`, as a lamp's update places them, then the real lamp-skills serves
//! them, and what a paired computer pushed, with their tools in `DIR/skills-tools` (the bridge's
//! `skills/call`). `lm skill push` works too ([`push`]): the bridge and the manage helper are
//! given this lamp's folders, and the kit's switch is on. A skill's `run` step needs lamp-tasks,
//! which is not here: no skill's script runs on the developer's computer.
use std::{
    fs, io,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
};

/// The folder of skills beside lamp-sim.
pub const FOLDER: &str = "builtin-skills";
/// The switches the container's entrypoint gives lamp-skills: a subset of those the product's
/// `lamp-skills.service` sets, so this is not the product's skills switch for switch.
pub const SWITCHES: [&str; 9] = [
    "LAMP_SKILLS_ASK=skip",
    "LAMP_SKILL_ROUTINES=on",
    "LAMP_OUTPUT_CAPS=on",
    "LAMP_LIGHT_REQUESTS=on",
    "LAMP_BODY_POSE_ASK=on",
    "LAMP_SKILL_READS=on",
    "LAMP_PRIVATE_ROOM=on",
    "LAMP_TOLD_WHEN_ASKED=on",
    "LAMP_REQUESTED_AUDIO=on",
];

/// What `lm skill check|push|ls|rm` needs on this computer.
pub struct Push {
    /// Where the bridge stages a package and the manage helper reads it (`asked --kit-dir`).
    pub stage: PathBuf,
    /// The kit's switch, on (`asked --kit-flag`), as the app's Connect SDK writes it on a lamp.
    pub flag: PathBuf,
    /// The bridge's environment: this lamp's paths in place of a lamp's `/opt`, `/var` and units.
    pub bridge: [(&'static str, PathBuf); 4],
}

/// Give the virtual lamp its own validated Connect SDK flag.
pub fn control_flag(dir: &Path) -> io::Result<PathBuf> {
    let switch = dir.join("kit-switch");
    let folder = switch.join("on");
    let flag = folder.join("developer.conf");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    for path in [&switch, &folder] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    fs::write(&flag, lamp_msgs::kit::ON)?;
    fs::set_permissions(&flag, fs::Permissions::from_mode(0o644))?;
    Ok(flag)
}

/// Makes the folders, the switch and the unit the push path reads, all inside `dir`.
pub fn push(bin: &Path, dir: &Path) -> io::Result<Push> {
    let stage = dir.join("skills-kit");
    let units = dir.join("skills-units");
    let flag = control_flag(dir)?;
    for folder in [&stage, &units, &dir.join("skills")] {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
    }
    let mut unit = String::from("[Service]\n");
    for switch in SWITCHES {
        unit.push_str(&format!("Environment={switch}\n"));
    }
    fs::write(units.join("lamp-skills.service"), unit)?;
    Ok(Push {
        bridge: [
            ("LAMP_BRIDGE_SKILLS_PROGRAM", bin.join("lamp-skills")),
            ("LAMP_BRIDGE_SKILLS_STAGE", stage.clone()),
            ("LAMP_BRIDGE_LAMP_SKILLS", dir.join("skills")),
            ("LAMP_BRIDGE_SKILLS_UNITS", units),
        ],
        stage,
        flag,
    })
}

/// lamp-skills over the built-in and pushed skills: its program and arguments, or `None` where
/// the program is not beside lamp-sim.
pub fn service(
    bin: &Path,
    bus_root: &Path,
    dir: &Path,
    boot_id: &str,
) -> io::Result<Option<(PathBuf, Vec<String>)>> {
    let program = bin.join("lamp-skills");
    let builtin = bin.join(FOLDER);
    if !program.is_file() {
        return Ok(None);
    }
    let mut private = fs::DirBuilder::new();
    private.recursive(true).mode(0o700);
    for folder in ["skills", "skills-state", "skills-tools", "skills-dev"] {
        private.create(dir.join(folder))?;
    }
    if builtin.is_dir() {
        place(&builtin, &dir.join("skills"))?;
    }
    Ok(Some((program, arguments(bus_root, dir, boot_id))))
}

/// Each built-in skill's folder made again in `skills`; any other folder there is left alone.
fn place(builtin: &Path, skills: &Path) -> io::Result<()> {
    for entry in fs::read_dir(builtin)? {
        let entry = entry?;
        if !entry.path().join("skill.toml").is_file() {
            continue;
        }
        let to = skills.join(entry.file_name());
        match fs::remove_dir_all(&to) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        copy(&entry.path(), &to)?;
    }
    Ok(())
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let to = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

/// `DIR/skills.log`, appended to.
pub fn log(dir: &Path) -> io::Result<fs::File> {
    fs::File::options()
        .create(true)
        .append(true)
        .open(dir.join("skills.log"))
}

/// `--boot-id` always: without one lamp-skills reads Linux's `/proc` for it and, on macOS, ends at
/// its start, which ends the whole lamp.
fn arguments(bus_root: &Path, dir: &Path, boot_id: &str) -> Vec<String> {
    let at = |name: &str| dir.join(name).display().to_string();
    [
        ("--dir", at("skills")),
        ("--bus-root", bus_root.display().to_string()),
        ("--gaze-socket", at("gaze.sock")),
        ("--mood-socket", at("mood.sock")),
        ("--say-socket", at("say.sock")),
        ("--actions-socket", at("actions/call.sock")),
        ("--tools-dir", at("skills-tools")),
        ("--state-dir", at("skills-state")),
        ("--dev-dir", at("skills-dev")),
        ("--zone", "system".to_owned()),
        ("--boot-id", boot_id.to_owned()),
    ]
    .into_iter()
    .flat_map(|(flag, value)| [flag.to_owned(), value])
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skills_start_only_with_the_program() {
        let temp = std::env::temp_dir().join(format!("kit-skills-{}", std::process::id()));
        let (bin, dir) = (temp.join("bin"), temp.join("lamp"));
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&dir).unwrap();
        assert!(service(&bin, &dir, &dir, "b1").unwrap().is_none());
        fs::write(bin.join("lamp-skills"), "").unwrap();
        assert!(service(&bin, &dir, &dir, "b1").unwrap().is_some());
        fs::remove_dir_all(&temp).unwrap();
    }

    #[test]
    fn the_builtins_are_made_again_and_another_folder_stays() {
        let temp = std::env::temp_dir().join(format!("kit-place-{}", std::process::id()));
        let (builtin, skills) = (temp.join("builtin"), temp.join("skills"));
        fs::create_dir_all(builtin.join("dance/lights")).unwrap();
        fs::write(builtin.join("dance/skill.toml"), "new").unwrap();
        fs::write(builtin.join("dance/lights/a.toml"), "a").unwrap();
        fs::create_dir_all(skills.join("dance")).unwrap();
        fs::write(skills.join("dance/gone.toml"), "old").unwrap();
        fs::create_dir_all(skills.join("mine")).unwrap();
        place(&builtin, &skills).unwrap();
        assert!(skills.join("dance/lights/a.toml").is_file());
        assert!(!skills.join("dance/gone.toml").exists());
        assert!(skills.join("mine").is_dir());
        fs::remove_dir_all(&temp).unwrap();
    }

    #[test]
    fn a_push_has_the_switch_on_and_this_lamps_paths() {
        use std::os::unix::fs::MetadataExt;
        let temp = std::env::temp_dir().join(format!("kit-push-{}", std::process::id()));
        let dir = temp.join("lamp");
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .unwrap();
        let given = push(&temp, &dir).unwrap();
        let owner = fs::metadata(&dir).unwrap().uid();
        // Read as the manage helper reads it, and again on a second start.
        assert!(lamp_msgs::kit::read(&given.flag, owner).unwrap());
        assert!(lamp_msgs::kit::read(&push(&temp, &dir).unwrap().flag, owner).unwrap());
        assert!(given.bridge.iter().all(|(_, path)| path.starts_with(&temp)));
        let unit = fs::read_to_string(dir.join("skills-units/lamp-skills.service")).unwrap();
        assert!(unit.contains("Environment=LAMP_SKILL_READS=on\n"), "{unit}");
        fs::remove_dir_all(&temp).unwrap();
    }

    #[test]
    fn the_service_serves_this_lamps_folders_and_no_run_steps() {
        let given = arguments(Path::new("/b"), Path::new("/l"), "boot-1").join(" ");
        assert!(given.contains("--boot-id boot-1"), "{given}");
        assert!(given.contains("--dir /l/skills --bus-root /b"), "{given}");
        assert!(given.contains("--dev-dir /l/skills-dev"), "{given}");
        assert!(given.contains("--actions-socket /l/actions/call.sock"));
        assert!(!given.contains("--tasks-socket"));
        assert!(SWITCHES.iter().all(|s| !s.starts_with("LAMP_SKILLS_TASKS")));
    }
}
