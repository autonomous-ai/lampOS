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
    let robot = pai_robot_file::RobotFile::read(&root.join("etc/pai/robot.toml"))
        .map_err(|_| "missing copied profile")?;
    for part in robot.parts() {
        put(root, &format!("/etc/pai/parts/{}", part.as_str()), b"")?;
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
    for &(path, text) in install::SETUP_SETTINGS
        .iter()
        .chain(install::STORE_SETTINGS)
    {
        if path != manifest::STORE_ENV {
            put(root, path, text.as_bytes())?
        }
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
