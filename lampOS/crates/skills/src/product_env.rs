//! The environment the product's `lamp-skills.service` gives the running
//! program, read from the unit itself (`lamp-skills environment`). The
//! developer kit's bridge checks and packs a skill with exactly it
//! (`dev/bridge/src/skills.rs`), so a check holds a skill to what the
//! running program will do with it, its switches (`LAMP_AGENT_SERVICES`,
//! `LAMP_SKILL_TASKS`, ...) and its developer folder included, with no list
//! of them kept anywhere but the unit.
use std::{
    fs,
    path::{Path, PathBuf},
};

/// The running program's unit.
pub const UNIT: &str = "lamp-skills.service";
/// Where the product's units are on a lamp (`lamp_update::install::UNITS`).
pub const UNITS: &str = lamp_update::install::UNITS;

/// What [`UNIT`] under `units` and its drop-ins (`UNIT.d/*.conf`, in name
/// order) set, as systemd reads them: each later value of a variable
/// winning, an empty `Environment=` clearing those before, and what the
/// unit's `EnvironmentFile=` files set winning over `Environment=`. A value
/// with a `%` specifier is left out: only systemd can work it out. An
/// error when the unit is not there.
pub fn of_unit(units: &Path) -> Result<Vec<(String, String)>, String> {
    let unit = units.join(UNIT);
    let read = |path: &Path| {
        fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let mut texts = vec![read(&unit)?];
    let mut drop_ins: Vec<PathBuf> = fs::read_dir(units.join(format!("{UNIT}.d")))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "conf")
        })
        .collect();
    drop_ins.sort();
    for path in &drop_ins {
        texts.push(read(path)?);
    }
    let mut set: Vec<(String, String)> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    for text in &texts {
        let found = lamp_update::switches::environment(text);
        if found.cleared {
            set.clear();
        }
        for (name, value) in found.set {
            assign(&mut set, name, value);
        }
        let (cleared, named) = lamp_update::switches::environment_files(text);
        if cleared {
            files.clear();
        }
        files.extend(named);
    }
    // A file that is not there sets nothing: systemd starts the unit
    // without it only when it may be missing, and then it sets nothing too.
    for path in &files {
        if let Ok(text) = fs::read_to_string(path) {
            for (name, value) in lamp_update::switches::environment_file(&text).set {
                assign(&mut set, name, value);
            }
        }
    }
    set.retain(|(_, value)| !value.contains('%'));
    Ok(set)
}

fn assign(set: &mut Vec<(String, String)>, name: String, value: String) {
    set.retain(|(was, _)| *was != name);
    set.push((name, value));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value<'a>(set: &'a [(String, String)], name: &str) -> Option<&'a str> {
        set.iter()
            .find(|(was, _)| was == name)
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn the_product_unit_gives_its_switches_and_developer_folder() {
        let product = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
        let set = of_unit(&product).unwrap();
        for (name, on) in [
            ("LAMP_AGENT_SERVICES", "on"),
            ("LAMP_SKILL_TASKS", "on"),
            ("LAMP_TASK_NO_YES", "on"),
            ("LAMP_SKILLS_DEV_DIR", crate::PUSHED_DIR),
        ] {
            assert_eq!(value(&set, name), Some(on), "{name}");
        }
        // `%d/owner`: the credentials' folder, only systemd's to name.
        assert_eq!(value(&set, "LAMP_SKILLS_OWNER_FILE"), None);
    }

    #[test]
    fn drop_ins_in_name_order_then_environment_files_win() {
        let units = tempfile::tempdir().unwrap();
        let file = units.path().join("skills.env");
        fs::write(&file, "LAMP_C=from-file\n").unwrap();
        fs::write(
            units.path().join(UNIT),
            format!(
                "[Unit]\nDescription=x\n[Service]\nEnvironment=LAMP_A=on LAMP_B=on\n\
                 Environment=\"LAMP_SAID=two words\"\nEnvironmentFile=-{}\n\
                 Environment=LAMP_C=unit\n",
                file.display()
            ),
        )
        .unwrap();
        assert!(of_unit(units.path()).is_ok());
        let drop_ins = units.path().join(format!("{UNIT}.d"));
        fs::create_dir(&drop_ins).unwrap();
        fs::write(
            drop_ins.join("20-later.conf"),
            "[Service]\nEnvironment=LAMP_B=on\n",
        )
        .unwrap();
        fs::write(
            drop_ins.join("10-off.conf"),
            "[Service]\nEnvironment=LAMP_B=off LAMP_D=%n\n",
        )
        .unwrap();
        fs::write(
            drop_ins.join("ignored.txt"),
            "[Service]\nEnvironment=LAMP_A=off\n",
        )
        .unwrap();
        let set = of_unit(units.path()).unwrap();
        assert_eq!(value(&set, "LAMP_A"), Some("on"), "not a .conf");
        assert_eq!(value(&set, "LAMP_B"), Some("on"), "20 after 10");
        assert_eq!(value(&set, "LAMP_SAID"), Some("two words"));
        assert_eq!(value(&set, "LAMP_C"), Some("from-file"));
        assert_eq!(value(&set, "LAMP_D"), None, "a specifier");
        // An empty Environment= clears what came before it.
        fs::write(
            drop_ins.join("30-clear.conf"),
            "[Service]\nEnvironment=\nEnvironment=LAMP_E=on\n",
        )
        .unwrap();
        let set = of_unit(units.path()).unwrap();
        assert_eq!(value(&set, "LAMP_A"), None);
        assert_eq!(value(&set, "LAMP_E"), Some("on"));
        assert_eq!(value(&set, "LAMP_C"), Some("from-file"));
    }

    #[test]
    fn no_unit_is_an_error() {
        let units = tempfile::tempdir().unwrap();
        let why = of_unit(units.path()).unwrap_err();
        assert!(why.contains(UNIT), "{why}");
    }
}
