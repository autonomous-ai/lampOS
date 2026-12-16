//! Closed list of public settings and systemd overrides. Preserve old inodes
//! outside the *.conf glob, even when a cut interrupts publication. Private
//! data and the updater's own environment never enter this writer.
use super::helpers::{path, read};
use crate::{
    apply, install,
    manifest::{self, Manifest},
    migration::transaction::publish,
    records::{self, State},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
const OLD: &str = "/etc/tmpfiles.d/lampos.conf";
const BAD: &str = "unverified migration setting";
const CONTROL: &str = "/etc/systemd/system/lamp-control.service.d/";
const EXIT: &str = "bd4bd677a345a5d742666c8214d1b3d0e70e7c146ba0b671abf963e2a101f46c";
const STORE: &str = "4fb0b8e2d396c1498a411fe2e3056e520b96ac44f33046ea4ae0253d86595cca";

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Settings {
    // Only names and digests of known public defaults, never private contents.
    retired: BTreeMap<String, String>,
    parts: BTreeSet<String>,
}

fn bytes(root: &Path, name: &str) -> Result<Option<Vec<u8>>, String> {
    read(
        root,
        &path(root, name, false)?,
        0o644,
        manifest::MOST_SETTINGS_BYTES as u64,
    )
}
fn backup(name: &str) -> String {
    format!("{name}.before-pai")
}
fn digest(root: &Path, name: &str) -> Result<Option<String>, String> {
    Ok(bytes(root, name)?.map(|b| manifest::sha256_hex(&b)))
}
fn controls() -> [(String, &'static str, &'static str); 2] {
    [
        (
            format!("{CONTROL}developer.conf"),
            pai_msgs::kit::FLAG,
            pai_msgs::kit::ON,
        ),
        (
            format!("{CONTROL}agent.conf"),
            "/etc/systemd/system/pai-control.service.d/agent.conf",
            pai_msgs::local_agent::DROPIN_TEXT,
        ),
    ]
}

fn overrides() -> BTreeMap<String, String> {
    let mut pins = BTreeMap::new();
    for name in install::EXIT_NOTE_UNITS
        .iter()
        .filter_map(|n| n.strip_prefix("pai-"))
    {
        pins.insert(
            format!("{}lamp-{name}.d/exit-note.conf", install::UNITS),
            EXIT.into(),
        );
    }
    pins.insert(
        "/etc/systemd/system/lamp-skills-manage@.service.d/store.conf".into(),
        STORE.into(),
    );
    for (name, _, text) in controls() {
        let legacy = text
            .replace("PAI_CONTROL", "LAMP_CONTROL")
            .replace("/run/pai-agent", "/run/lampos-agent");
        pins.insert(name, manifest::sha256_hex(legacy.as_bytes()));
    }
    pins
}

fn parts(root: &Path, folder: &str) -> Result<BTreeSet<String>, String> {
    let robot =
        pai_robot_file::RobotFile::read(&path(root, &format!("/etc/{folder}/robot.toml"), false)?)
            .map_err(|_| "missing robot profile")?;
    if robot.id != "lamp" {
        return Err("unsupported robot profile".into());
    }
    Ok(robot.parts().map(|p| p.as_str().to_owned()).collect())
}

impl Settings {
    pub(super) fn capture(root: &Path) -> Result<(Self, Vec<u8>), String> {
        let rules = bytes(root, OLD)?.ok_or("missing legacy boot rules")?;
        let sha = manifest::sha256_hex(&rules);
        if !apply::TMPFILES_SHIPPED.contains(&sha.as_str())
            || bytes(root, &backup(OLD))?.is_some()
            || bytes(root, &format!("{CONTROL}developer.pending"))?.is_some()
        {
            return Err(BAD.into());
        }
        let mut retired = BTreeMap::from([(OLD.into(), sha)]);
        for (name, pin) in overrides() {
            if bytes(root, &backup(&name))?.is_some() {
                return Err(BAD.into());
            }
            if let Some(actual) = digest(root, &name)? {
                if actual != pin {
                    return Err(format!("unknown drop-in {name}"));
                }
                retired.insert(name, pin);
            }
        }
        let this = Self {
            retired,
            parts: parts(root, "lampOS")?,
        };
        this.verify(root, &rules)?;
        Ok((this, rules))
    }

    // Reconstruct destinations from the running signed updater, not paths
    // supplied by a receipt. No guessed optional parts or old service flags.
    fn files(&self) -> Result<BTreeMap<String, String>, String> {
        let mut files = BTreeMap::new();
        for item in install::product_settings()
            .into_iter()
            .chain([install::reset_plan_setting()])
        {
            if !matches!(
                item.path.as_str(),
                manifest::STORE_ENV | manifest::UPDATE_ENV | manifest::MODELS_ENV
            ) {
                files.insert(item.path, item.text.ok_or(BAD)?);
            }
        }
        for &(name, text) in install::SETUP_SETTINGS
            .iter()
            .chain(install::STORE_SETTINGS)
        {
            if name != manifest::STORE_ENV {
                files.insert(name.into(), text.into());
            }
        }
        for (old, new, text) in controls() {
            if self.retired.contains_key(&old) {
                files.insert(new.into(), text.into());
            }
        }
        for name in install::EXIT_NOTE_UNITS
            .iter()
            .filter(|n| n.starts_with("pai-"))
        {
            files.insert(
                format!("{}{name}.d/exit-note.conf", install::UNITS),
                install::EXIT_NOTE.into(),
            );
        }
        for part in &self.parts {
            if part.is_empty()
                || !part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                return Err(BAD.into());
            }
            files.insert(format!("/etc/pai/parts/{part}"), String::new());
        }
        Ok(files)
    }

    fn validate(&self, root: &Path, rules: &[u8]) -> Result<(), String> {
        let mut pins = overrides();
        pins.insert(OLD.into(), manifest::sha256_hex(rules));
        if self.retired.get(OLD) != pins.get(OLD)
            || self
                .retired
                .iter()
                .any(|(key, pin)| pins.get(key) != Some(pin))
            || self.parts != parts(root, "lampOS")?
        {
            return Err(BAD.into());
        }
        for name in pins.keys().filter(|n| !self.retired.contains_key(*n)) {
            if bytes(root, name)?.is_some() || bytes(root, &backup(name))?.is_some() {
                return Err(BAD.into());
            }
        }
        Ok(())
    }
    pub(super) fn verify(&self, root: &Path, rules: &[u8]) -> Result<(), String> {
        self.validate(root, rules)?;
        for (name, sha) in &self.retired {
            if digest(root, name)?.as_ref() != Some(sha) || bytes(root, &backup(name))?.is_some() {
                return Err(BAD.into());
            }
        }
        for name in self.files()?.keys() {
            if bytes(root, name)?.is_some() {
                return Err(format!("occupied setting {name}"));
            }
        }
        Ok(())
    }
    pub(super) fn install(
        &self,
        root: &Path,
        build: &Manifest,
        next: &mut State,
        rules: &[u8],
    ) -> Result<(), String> {
        self.validate(root, rules)?;
        if parts(root, "pai")? != self.parts
            || build.reset_plan.as_deref() != Some(&install::reset_plan_setting())
        {
            return Err("incomplete product settings".into());
        }
        manifest::check_settings(&build.settings).map_err(|_| BAD)?;
        let expected = install::product_settings();
        if !expected.iter().all(|s| build.settings.contains(s))
            || build
                .settings
                .iter()
                .any(|s| s.path != install::STORE_KEY_SETTING && !expected.contains(s))
        {
            return Err("candidate settings differ from signed updater".into());
        }
        for (name, sha) in &self.retired {
            flip(root, name, sha, true)?
        }
        for (name, text) in self.files()? {
            put(root, &name, text.as_bytes())?
        }
        for setting in expected.iter().chain(build.reset_plan.as_deref()) {
            if !matches!(
                setting.path.as_str(),
                manifest::STORE_ENV | manifest::MODELS_ENV | manifest::UPDATE_ENV
            ) {
                next.settings
                    .insert(setting.path.clone(), setting.sha256.clone().ok_or(BAD)?);
            }
        }
        Ok(())
    }
    pub(super) fn restore(&self, root: &Path, rules: &[u8]) -> Result<(), String> {
        self.validate(root, rules)?;
        for (name, text) in self.files()? {
            withdraw(root, &name, text.as_bytes())?
        }
        for (name, sha) in &self.retired {
            flip(root, name, sha, false)?
        }
        self.verify(root, rules)
    }
}

fn flip(root: &Path, name: &str, sha: &str, forward: bool) -> Result<(), String> {
    let saved = backup(name);
    let (from, to) = if forward {
        (name, saved.as_str())
    } else {
        (saved.as_str(), name)
    };
    match (digest(root, from)?, digest(root, to)?) {
        (Some(h), None) if h == sha => publish(&path(root, from, false)?, &path(root, to, false)?),
        (None, Some(h)) if h == sha => Ok(()),
        _ => Err(BAD.into()),
    }
}
fn put(root: &Path, name: &str, data: &[u8]) -> Result<(), String> {
    let live = path(root, name, true)?;
    if let Some(now) = bytes(root, name)? {
        return if now == data { Ok(()) } else { Err(BAD.into()) };
    }
    let tmp = format!("{name}.pai-stage");
    let stage = path(root, &tmp, false)?;
    match bytes(root, &tmp)? {
        None => records::write_whole(&stage, data, 0o644).map_err(|_| BAD)?,
        Some(b) if b == data => (),
        _ => return Err(BAD.into()),
    }
    publish(&stage, &live)
}
fn withdraw(root: &Path, name: &str, data: &[u8]) -> Result<(), String> {
    for item in [name.to_string(), format!("{name}.pai-stage")] {
        if let Some(actual) = bytes(root, &item)? {
            if actual != data {
                return Err(format!("changed setting {name}"));
            }
            let file = path(root, &item, false)?;
            std::fs::remove_file(&file)
                .and_then(|()| records::sync_parent(&file))
                .map_err(|_| BAD)?;
        }
    }
    Ok(())
}
