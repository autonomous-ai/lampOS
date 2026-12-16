use super::*;
use std::path::PathBuf;

fn skills_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills")
}

/// A copy of `name`'s folder with only its `skill.toml` and `SKILL.md`, as
/// it was before the pilot.
fn core_only(name: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join(name);
    fs::create_dir(&folder).unwrap();
    for file in ["skill.toml", "SKILL.md"] {
        fs::copy(skills_root().join(name).join(file), folder.join(file)).unwrap();
    }
    root
}

fn whole(name: &str) -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join(name);
    copy_folder(&skills_root().join(name), &folder);
    if let Some(pilot) = pilot(name) {
        fs::create_dir_all(folder.join("scripts")).unwrap();
        fs::write(folder.join(RUN), script(pilot)).unwrap();
    }
    (root, folder)
}

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            copy_folder(&path, &to.join(entry.file_name()));
        } else {
            fs::copy(&path, to.join(entry.file_name())).unwrap();
        }
    }
}

#[test]
fn only_exact_pilot_folders_are_pre_approved() {
    for pilot in &PILOTS {
        let (_root, folder) = whole(pilot.name);
        assert!(pre_approved(&folder), "{}", pilot.name);
    }
    let root = core_only("sip-of-water");
    assert!(!pre_approved(&root.path().join("sip-of-water")));
    let (_root, folder) = whole("stretch-break");
    fs::write(folder.join(RUN), "print(\"Say what you like.\")\n").unwrap();
    assert!(!pre_approved(&folder));
    let (_root, folder) = whole("head-pat");
    assert!(!pre_approved(&folder));
    let (root, folder) = whole("sip-of-water");
    let renamed = root.path().join("photo-booth");
    fs::rename(&folder, &renamed).unwrap();
    assert!(!pre_approved(&renamed));
}

#[test]
fn the_posture_brief_names_the_window_lamp_seen_says() {
    // Fourth's audit on #8377: the brief said ten minutes after the window
    // became a minute. It names the said window's length, so a change to
    // one without the other fails here.
    let posture = pilot("posture").unwrap();
    let words = match pai_msgs::HumanPosture::SAID_WINDOW_S {
        60 => "the last minute",
        other => panic!("the said window is {other} s: word the posture brief for it"),
    };
    assert!(posture.fire.contains(words), "{}", posture.fire);
    assert!(!posture.fire.contains("ten minutes"), "{}", posture.fire);
}
