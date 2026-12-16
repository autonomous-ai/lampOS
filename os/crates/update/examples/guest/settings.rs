//! The synthetic 21233 profile has no hand edits. Never grant ownership
//! of a copied private leaf to the settings writer.
use pai_update::{
    apply, install,
    manifest::{self, Manifest},
    records::{self, State},
};
use std::{fs, path::Path};

const OLD: &str = "/etc/tmpfiles.d/lampos.conf";
const BACK: &str = "/etc/tmpfiles.d/.lampos.conf.guest-original";
const NEW: &str = install::TMPFILES_PATH;
const WITHDRAWN: &str = "/etc/tmpfiles.d/.pai.conf.guest-withdrawn";

fn regular(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => fs::read(path)
            .map(Some)
            .map_err(|_| "cannot read guest setting".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => Err("unsafe guest setting".into()),
    }
}
fn put(root: &Path, name: &str, data: &[u8]) -> Result<(), String> {
    let path = root.join(name.trim_start_matches('/'));
    let mut parent = root.to_owned();
    for component in Path::new(name.trim_start_matches('/'))
        .parent()
        .ok_or("no parent")?
        .components()
    {
        if !matches!(component, std::path::Component::Normal(_)) {
            return Err("unsafe setting component".into());
        }
        parent.push(component);
        if fs::symlink_metadata(&parent).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            fs::create_dir(&parent).map_err(|_| "cannot create setting directory")?;
        }
        if !fs::symlink_metadata(&parent).is_ok_and(|m| m.is_dir()) {
            return Err("unsafe setting parent".into());
        }
    }
    match regular(&path)? {
        Some(existing) if existing == data => Ok(()),
        Some(_) => Err(format!("different setting already at {name}")),
        None => {
            records::write_whole(&path, data, 0o644).map_err(|_| format!("cannot stage {name}"))
        }
    }
}

pub fn check_old(root: &Path) -> Result<(), String> {
    let old = regular(&root.join(&OLD[1..]))?.ok_or("missing old tmpfiles")?;
    if !apply::TMPFILES_SHIPPED.contains(&manifest::sha256_hex(&old).as_str()) {
        return Err("unrecognized original tmpfiles".into());
    }
    for path in [BACK, NEW, WITHDRAWN] {
        if regular(&root.join(&path[1..]))?.is_some() {
            return Err("occupied tmpfiles destination".into());
        }
    }
    Ok(())
}

fn move_rules(root: &Path, from: &str, to: &str, expected: &[u8]) -> Result<(), String> {
    let a = root.join(&from[1..]);
    let b = root.join(&to[1..]);
    match (regular(&a)?, regular(&b)?) {
        (Some(bytes), None) if bytes == expected => fs::rename(&a, &b)
            .and_then(|()| records::sync_parent(&b))
            .map_err(|_| "cannot move boot rules".into()),
        (None, Some(bytes)) if bytes == expected => Ok(()),
        _ => Err("unexpected boot rule contents".into()),
    }
}

pub fn install(
    root: &Path,
    build: &Manifest,
    state: &mut State,
    original: &[u8],
) -> Result<(), String> {
    if !needs_profile(state) {
        markers(root)?;
    }
    for setting in build.settings.iter().chain(build.reset_plan.as_deref()) {
        let path = setting.path.as_str();
        // The updater's own paths are frozen. The private Store pair was
        // copied by the transaction and is checked with the old inventory.
        if matches!(
            path,
            manifest::MODELS_ENV
                | manifest::UPDATE_ENV
                | manifest::STORE_ENV
                | install::STORE_KEY_SETTING
        ) {
            continue;
        }
        if !(path.starts_with("/etc/pai/") || path == NEW)
            || setting.removed
            || setting.mode.as_deref() == Some("0600")
        {
            return Err(format!("unexpected guest setting {path}"));
        }
        let bytes = setting.text.as_ref().ok_or("no signed setting")?.as_bytes();
        let digest = manifest::sha256_hex(bytes);
        if setting.sha256.as_ref() != Some(&digest) {
            return Err("wrong settings digest".into());
        }
        put(root, path, bytes)?;
        state.settings.insert(path.into(), digest);
    }
    if !state.settings.contains_key(NEW) {
        return Err("candidate lacks tmpfiles".into());
    }
    for &(path, text) in install::SETUP_SETTINGS {
        put(root, path, text.as_bytes())?;
    }
    move_rules(root, OLD, BACK, original)
}

pub fn restore(root: &Path, build: &Manifest, original: &[u8]) -> Result<(), String> {
    let new = build
        .settings
        .iter()
        .find(|s| s.path == NEW)
        .and_then(|s| s.text.as_ref())
        .ok_or("missing signed tmpfiles")?;
    move_rules(root, NEW, WITHDRAWN, new.as_bytes())?;
    move_rules(root, BACK, OLD, original)
}

#[test]
fn restore_replays_both_durable_boot_rule_moves_after_a_process_cut() {
    use std::os::unix::fs::MetadataExt;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    put(root, BACK, b"stock").unwrap();
    put(root, NEW, b"candidate").unwrap();
    let inode = |path: &str| fs::metadata(root.join(&path[1..])).unwrap().ino();
    let original = inode(BACK);
    let candidate = inode(NEW);
    for _ in 0..3 {
        move_rules(root, NEW, WITHDRAWN, b"candidate").unwrap();
        move_rules(root, BACK, OLD, b"stock").unwrap();
        assert_eq!(inode(OLD), original);
        assert_eq!(inode(WITHDRAWN), candidate);
        for absent in [BACK, NEW] {
            assert!(regular(&root.join(&absent[1..])).unwrap().is_none());
        }
    }
}

#[test]
fn boot_rules_reverse_without_overwriting_an_edit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    put(root, OLD, b"before").unwrap();
    assert!(check_old(root).is_err());
    move_rules(root, OLD, BACK, b"before").unwrap();
    put(root, OLD, b"changed").unwrap();
    assert!(move_rules(root, BACK, OLD, b"before").is_err());
    assert_eq!(fs::read(root.join(&OLD[1..])).unwrap(), b"changed");
    fs::remove_file(root.join(&OLD[1..])).unwrap();
    for _ in 0..2 {
        move_rules(root, BACK, OLD, b"before").unwrap();
    }
}

// The oldest reported team image predates robot files. These pins are
// guest-only, generated from the product unit directory at the release tag.
// Never let one version's entry substitute for another version's entry.
const COMMIT_20631: &str = "0165f4d7ba5a385e6582b792173b54db8311be68";
const UPDATER_20631: &str = "c16c8a6c53f46760b440f232187a0b7b93ffc021f34c555f8c967789c5c0d210";

pub fn originals(
    root: &Path,
    state: &State,
    climbed: Option<&Manifest>,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let build = state.installed.as_ref().ok_or("missing baseline")?;
    let (pins, commit, digest) = match build.sequence {
        8474 => (
            include_str!("8474.txt"),
            "2fc9e6a82452a9c27b89d0b97ddd386512fbddb9",
            "b935019babe8244897ffa99a41b77288b84ecd3785594d18284d9198c1c3d549",
        ),
        9980 => (
            include_str!("9980.txt"),
            "2e6f1a8f0532a1dbeb52cc6aa3597241dbd324fb",
            "7ce3fd117eac635bcf9b51d41baf337ef88a7fc83889d57f536c614ddeb4266d",
        ),
        17946 => (
            include_str!("17946.txt"),
            "c3f1ad57a64e26f056f921209cc11ee6d87ab156",
            "b217d721961dbd59b4f9538e3bf0b5f1cecc2f9be9c76ae448a2698366b0b258",
        ),
        20631 => (include_str!("20631.txt"), COMMIT_20631, UPDATER_20631),
        _ if climbed.is_some() => return pai_update::migration::catalog::originals(root),
        _ => return Err("unknown preflight image".into()),
    };
    let back = root.join(pai_update::own::BACK.trim_start_matches('/'));
    if build.commit != commit {
        return Err("wrong legacy baseline".into());
    }
    let bytes = regular(&back)?.ok_or("missing recovery updater")?;
    match climbed {
        Some(release) => pai_update::migration::catalog::verify_release(release, &bytes)?,
        None if manifest::sha256_hex(&bytes) == digest => (),
        None => return Err("wrong original recovery updater".into()),
    }
    let mut result = std::collections::BTreeMap::new();
    for row in pins.lines() {
        let (name, hash) = row.split_once(' ').ok_or("bad legacy pin")?;
        let path = root.join("etc/systemd/system").join(name);
        let text = regular(&path)?.ok_or_else(|| format!("absent legacy unit {name}"))?;
        if manifest::sha256_hex(&text) != hash {
            return Err(format!("edited legacy unit {name}"));
        }
        result.insert(
            name.to_owned(),
            String::from_utf8(text).map_err(|_| "invalid unit")?,
        );
    }
    Ok(result)
}

fn needs_profile(state: &State) -> bool {
    state
        .previous
        .as_ref()
        .is_some_and(|b| matches!(b.sequence, 8474 | 9980 | 17946 | 20631))
}

pub fn after_commit(root: &Path, state: &State) -> Result<(), String> {
    if needs_profile(state) {
        legacy_profile(root)?;
        markers(root)?;
    }
    Ok(())
}

fn markers(root: &Path) -> Result<(), String> {
    let robot = pai_robot_file::RobotFile::read(&root.join("etc/pai/robot.toml"))
        .map_err(|_| "missing copied profile")?;
    for part in robot.parts() {
        put(root, &format!("/etc/pai/parts/{}", part.as_str()), b"")?;
    }
    Ok(())
}

fn legacy_profile(root: &Path) -> Result<(), String> {
    for folder in ["etc/lampOS", "etc/pai"] {
        for name in ["robot.toml", "ROBOT.md"] {
            if regular(&root.join(folder).join(name))?.is_some() {
                return Err("unexpected profile on the pre-profile fixture".into());
            }
        }
    }
    put(
        root,
        "/etc/pai/ROBOT.md",
        include_bytes!("../../../../deploy/robots/lamp/ROBOT.md"),
    )?;
    put(
        root,
        "/etc/pai/robot.toml",
        include_bytes!("../../../../deploy/robots/lamp/robot.toml"),
    )
}

#[test]
fn team_image_requires_a_complete_pinned_inventory_and_no_partial_profile() {
    let names = |text: &str| {
        text.lines()
            .map(|line| line.split_ascii_whitespace().next().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(include_str!("20631.txt")),
        names(include_str!("../../src/migration/original-units.txt"))
    );
    let mut expected = names(include_str!("20631.txt"));
    expected.retain(|s| s != "lamp-phonon.service");
    assert_eq!(names(include_str!("17946.txt")), expected);
    let tmp = tempfile::tempdir().unwrap();
    legacy_profile(tmp.path()).unwrap();
    let lamp = pai_robot_file::RobotFile::read(&tmp.path().join("etc/pai/robot.toml")).unwrap();
    assert_eq!(lamp.id, "lamp");
    assert!(legacy_profile(tmp.path()).is_err());
    let partial = tempfile::tempdir().unwrap();
    put(partial.path(), "/etc/lampOS/ROBOT.md", b"old").unwrap();
    assert!(legacy_profile(partial.path()).is_err());
    assert!(!partial.path().join("etc/pai").exists());
}

// Compute the gap from the compiled release inventories, never from the
// presence or absence of files on the guest. Slice parents stay real.
pub fn additions(sequence: u64) -> Vec<&'static str> {
    let pins = match sequence {
        8474 => include_str!("8474.txt"),
        9980 => include_str!("9980.txt"),
        17946 => include_str!("17946.txt"),
        _ => return Vec::new(),
    };
    let names = |text: &'static str| text.lines().map(|line| line.split_once(' ').unwrap().0);
    let old: std::collections::BTreeSet<_> = names(pins).collect();
    names(include_str!("20631.txt"))
        .filter(|name| !name.ends_with(".slice") && !old.contains(name))
        .collect()
}

#[test]
fn only_the_pinned_gap_gets_new_activation_links() {
    for (sequence, count) in [(8474, 20), (9980, 19), (17946, 1), (20631, 0)] {
        let tmp = tempfile::tempdir().unwrap();
        let mut graph = pai_update::migration::catalog::graph(tmp.path(), 21436, &[], &[]).unwrap();
        let missing = additions(sequence);
        assert_eq!(missing.len(), count);
        for unit in missing {
            graph = graph.adding_unit(unit).unwrap();
        }
    }
}
