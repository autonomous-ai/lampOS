//! Closed list of public settings and systemd overrides. Preserve old inodes
//! outside the *.conf glob, even when a cut interrupts publication. Private
//! data and the updater's own environment never enter this writer.
use super::body_v2;
use super::helpers::{clear_partial, path, read, scratch};
use crate::{
    apply, install,
    manifest::{self, Manifest},
    migration::{scope, transaction::publish},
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
    // Older receipts have no proof these parents were absent. Keep them.
    #[serde(default)]
    missing: BTreeSet<String>,
    // Only a new capture authorizes creating or withdrawing an explicit
    // Off. Older receipts never owned a flag for an absent legacy file.
    #[serde(default)]
    kit_off: bool,
    // Only a captured absence authorizes withdrawing the build's pair.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    build_profile: bool,
    // The lamp's own Controls settings, carried in place of the build's
    // defaults: pin lines, pad names and switches, no personal data. The
    // old files stay untouched, so a return needs nothing from here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    own_controls: BTreeMap<String, String>,
    // The digest of the HAT v2 kit's reset stand-in, set aside at the
    // switch because the carried pins have Controls read BT_3 itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stand_in: Option<String>,
    // Lamp body v2 exactly as the hardware kit put it on (body_v2.rs): its
    // drop-in is set aside with the others on lamp-body (`retired`), and the
    // lamp's own lamp.env is given the kit's stand and `--body v2` once the
    // move is committed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kit_body: Option<body_v2::Carried>,
}

// The settings a build writes and a lamp keeps as its own, old path then
// new, carried in place of the build's defaults. The build's pins are the
// v1 board's: a HAT v2 lamp's own pins read its privacy slide the other way,
// and every lamp's hold its factory head calibration. None names a path.
// records.json does, and stays the build's.
const OWN_CONTROLS: [(&str, &str); 3] = [
    (
        "/etc/lampOS/controls/controls.json",
        "/etc/pai/controls/controls.json",
    ),
    (
        "/etc/lampOS/controls/controls-pins.json",
        "/etc/pai/controls/controls-pins.json",
    ),
    (
        "/etc/lampOS/expression/expression.json",
        "/etc/pai/expression/expression.json",
    ),
];

// The lamp's own Controls settings as the renamed Controls will read them.
// The pins gain HAT v2's buttons by the round's own rule (#11361) unless a
// unit that is not the kit's stand-in holds BT_3. Returns the digest of the
// kit's stand-in when the carried pins take BT_3 from it.
fn own_controls(root: &Path) -> Result<(BTreeMap<String, String>, Option<String>), String> {
    use crate::hatv2_buttons as v2;
    let mut own = BTreeMap::new();
    // An old unit the updater cannot read is not the kit's stand-in: it
    // stays in place and keeps BT_3, as an unknown unit does.
    let unit = bytes(root, v2::STAND_IN_PATH).unwrap_or_else(|why| {
        scope::skip(v2::STAND_IN_PATH, &why);
        Some(Vec::new())
    });
    let free = match &unit {
        Some(unit) => std::str::from_utf8(unit).is_ok_and(v2::is_stand_in),
        None => true,
    };
    for (old, new) in OWN_CONTROLS {
        let Some(found) = bytes(root, old).map_err(|why| format!("{why} {old}"))? else {
            continue;
        };
        let text = String::from_utf8(found).map_err(|_| format!("{BAD} {old}"))?;
        let text = match (new == OWN_CONTROLS[1].1 && free)
            .then(|| v2::given_text(&text, false))
            .flatten()
        {
            Some(given) => given,
            None => text,
        };
        own.insert(new.to_owned(), text);
    }
    let stand_in = match unit {
        Some(unit)
            if free
                && own
                    .get(OWN_CONTROLS[1].1)
                    .is_some_and(|pins| v2::reads_bt3(pins)) =>
        {
            Some(manifest::sha256_hex(&unit))
        }
        _ => None,
    };
    Ok((own, stand_in))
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
    if old_dropin(name.strip_suffix(".before-pai").unwrap_or(name)) {
        return found_digest(root, name);
    }
    Ok(bytes(root, name)?.map(|b| manifest::sha256_hex(&b)))
}
/// An old unit's drop-in, at its name or parked, whatever its mode, owner
/// or links (the PM's (a), #9961 c7841077557): read as root for its
/// digest, bounded, never through a link. It is parked by rename, so its
/// bytes, mode and owner come back as found on a return. Nothing old stays
/// live in a new unit, and nothing old stops the move.
fn found_digest(root: &Path, name: &str) -> Result<Option<String>, String> {
    let file = path(root, name, false)?;
    match std::fs::symlink_metadata(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Ok(m) if m.is_file() => {
            crate::regular_file::read(&file, manifest::MOST_SETTINGS_BYTES as u64)
                .map(|b| Some(manifest::sha256_hex(&b)))
                .map_err(|_| BAD.into())
        }
        _ => Err(BAD.into()),
    }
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

const UNITS_DIR: &str = "/etc/systemd/system";

// An old unit's drop-in folder: the switch makes the old unit an alias of
// the new one, so whatever is left in it loads into the new product.
fn old_dropin(name: &str) -> bool {
    name.strip_prefix(UNITS_DIR)
        .and_then(|rest| rest.strip_prefix('/'))
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(dir, file)| {
            (dir.starts_with("lamp-") || dir.starts_with("lampos"))
                && dir.ends_with(".d")
                && file.ends_with(".conf")
                && !file.contains('/')
                // A unit the product ships under its own old name (the
                // updater's, the slices) is no alias: its drop-ins, such as
                // the CDN feed, are the new OS's own and stay.
                && !install::PRODUCT
                    .iter()
                    .any(|(unit, _)| dir.strip_suffix(".d") == Some(*unit))
        })
}

// Every `*.conf` in an old unit's drop-in folder, as the lamp has it,
// beyond the pinned ones (#9961, tests-9674 on #11515): parked as found,
// never judged. A link or other non-file is skipped with a line.
fn found_dropins(root: &Path) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    let units = root.join(UNITS_DIR.trim_start_matches('/'));
    let entries = match std::fs::read_dir(&units) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(found),
        Err(_) => return Err(BAD.into()),
    };
    for entry in entries {
        let entry = entry.map_err(|_| BAD)?;
        let Some(dir) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !entry.file_type().map_err(|_| BAD)?.is_dir() {
            continue;
        }
        let Ok(inner) = std::fs::read_dir(entry.path()) else {
            scope::skip("drop-in folder", "unreadable; left as found");
            continue;
        };
        for inner in inner {
            let Ok(inner) = inner else {
                scope::skip("drop-in folder", "unreadable; left as found");
                continue;
            };
            let Some(file) = inner.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let name = format!("{UNITS_DIR}/{dir}/{file}");
            if !old_dropin(&name) {
                continue;
            }
            // The move carries it as a store (`private_stores` `stores!`):
            // parked here too, the move would find it gone and Settings
            // would find neither name (tests-9674 on #11562).
            if crate::private_stores::renamed_store(name.trim_start_matches('/')).is_some() {
                continue;
            }
            if inner.file_type().map_err(|_| BAD)?.is_file() {
                found.push(name);
            } else {
                scope::skip("drop-in", "not a regular file; left as found");
            }
        }
    }
    Ok(found)
}

// The exit notes of the units the product ships under their old names
// (the updater's three, #9961 c7846419962): the old OS's note and the
// new one share a path, so the old is parked beside it as `.before-pai`
// while the new OS runs, and a return puts it back. Left as it was, the
// updater's stops would run the old OS's `lamp-cloud`, lost without a
// word once that program is gone.
fn same_place_notes() -> impl Iterator<Item = String> {
    install::EXIT_NOTE_UNITS
        .iter()
        .filter(|n| !n.starts_with("pai-"))
        .map(|n| format!("{}{n}.d/exit-note.conf", install::UNITS))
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
    for name in same_place_notes() {
        pins.insert(name, EXIT.into());
    }
    pins.insert(
        "/etc/systemd/system/lamp-skills-manage@.service.d/store.conf".into(),
        STORE.into(),
    );
    // Exact kit::ON and local_agent::DROPIN_TEXT from 21233 and 21434.
    // The legacy bytes must remain pinned even if the new settings change.
    pins.insert(
        format!("{CONTROL}developer.conf"),
        "9bf95ecedf81d683a6276fd91fbe277c6ed3d5440539546f9a9524d16a08d972".into(),
    );
    pins.insert(
        format!("{CONTROL}agent.conf"),
        "3a3ec8b3b8ee0592940021c077876e7c9e73100f31a3ec3cc8f5f734627c9c73".into(),
    );
    pins
}

const FACTS: &str = include_str!("../../../../../deploy/robots/lamp/robot.toml");
const WORDS: &str = include_str!("../../../../../deploy/robots/lamp/ROBOT.md");
const PAIR: [&str; 2] = [pai_robot_file::WORDS_PATH, pai_robot_file::ROBOT_PATH];

fn missing_pair(root: &Path, folder: &str) -> Result<bool, String> {
    // An old pair the new OS cannot use is left where it is, out of the
    // move, and counts as missing: the build's pair is used (#9961).
    if folder == "lampOS" && !crate::private_stores::robot_pair_usable(root, folder) {
        // The move's own links to the moved pair are not a pair left.
        let present = ["robot.toml", "ROBOT.md"].iter().any(|name| {
            let old = format!("etc/lampOS/{name}");
            std::fs::symlink_metadata(root.join(&old)).is_ok()
                && !crate::private_stores::moved_to_new(root, &old)
        });
        if present {
            scope::skip(
                "robot profile pair",
                "not usable; left as found, the build's pair is used",
            );
        }
        return Ok(true);
    }
    let mut missing = 0;
    for name in ["robot.toml", "ROBOT.md"] {
        let file = path(root, &format!("/etc/{folder}/{name}"), false)?;
        match std::fs::symlink_metadata(file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => missing += 1,
            Ok(m) if m.is_file() => (),
            _ => return Err("invalid robot profile pair".into()),
        }
    }
    match missing {
        0 => Ok(false),
        2 => Ok(true),
        _ => Err("incomplete robot profile pair".into()),
    }
}

pub(super) fn check_pair(root: &Path) -> Result<(), String> {
    parts(root, "lampOS", missing_pair(root, "lampOS")?).map(drop)
}

fn parts(root: &Path, folder: &str, from_build: bool) -> Result<BTreeSet<String>, String> {
    let robot = if from_build {
        pai_robot_file::RobotFile::parse(FACTS, WORDS)
    } else {
        pai_robot_file::RobotFile::read(&path(root, &format!("/etc/{folder}/robot.toml"), false)?)
    }
    .map_err(|_| "invalid robot profile")?;
    if robot.id != "lamp" || !pai_robot_file::Part::ALL.into_iter().all(|p| robot.has(p)) {
        return Err("unsupported robot profile".into());
    }
    Ok(robot.parts().map(|p| p.as_str().to_owned()).collect())
}

// Limit directory cleanup to destinations compiled into this updater. The
// fence and private transaction own their own parent folders.
fn parents(files: BTreeMap<String, String>) -> BTreeSet<String> {
    let mut dirs = BTreeSet::new();
    for name in files.keys() {
        if let Some((dir, _)) = name.rsplit_once('/')
            && (dir.starts_with("/etc/pai/")
                || dir.starts_with("/etc/systemd/system/pai-") && dir.ends_with(".d")
                || dir.starts_with("/usr/local/lib/pai/"))
        {
            dirs.insert(dir.to_owned());
        }
    }
    // The hook is withdrawn before settings. Remove its empty directory
    // before trying the shared SDK parent, including on interrupted installs.
    dirs.insert(crate::agent_ns::BIN.into());
    dirs.insert("/usr/local/lib/pai".into());
    dirs
}

fn absent(root: &Path, dir: &str) -> Result<bool, String> {
    let child = path(root, &format!("{dir}/check"), false)?;
    match std::fs::symlink_metadata(child.parent().ok_or(BAD)?) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Ok(m) if m.is_dir() => Ok(false),
        _ => Err(BAD.into()),
    }
}
impl Settings {
    /// Whether the switch sets the HAT v2 kit's reset stand-in aside.
    /// For an old note sharing its place with the new one
    /// ([`same_place_notes`]): `back`, the old one is in its place;
    /// else, it is parked beside it already.
    fn in_place(&self, root: &Path, name: &str, sha: &str, back: bool) -> Result<bool, String> {
        if !same_place_notes().any(|n| n == name) {
            return Ok(false);
        }
        let at = if back { name.to_owned() } else { backup(name) };
        Ok(digest(root, &at)?.as_deref() == Some(sha))
    }

    pub(super) fn stand_in_aside(&self) -> bool {
        self.stand_in.is_some()
    }

    pub(super) fn parks(&self, path: &str) -> bool {
        self.retired
            .contains_key(&format!("/etc/systemd/system/{path}"))
    }

    pub(super) fn capture(root: &Path, installs_hook: bool) -> Result<(Self, Vec<u8>), String> {
        if bytes(root, &backup(OLD))?.is_some()
            || bytes(root, &format!("{CONTROL}developer.pending"))?.is_some()
        {
            return Err(BAD.into());
        }
        // The old OS's boot rules and drop-ins are never judged: whatever
        // is there is parked as found, because tmpfiles and an alias would
        // otherwise act on the new product's folders and units.
        let mut retired = BTreeMap::new();
        let rules = match bytes(root, OLD)? {
            Some(rules) => {
                let sha = manifest::sha256_hex(&rules);
                if !apply::TMPFILES_SHIPPED.contains(&sha.as_str()) {
                    scope::skip(OLD, "not a shipped text; parked as found");
                }
                retired.insert(OLD.into(), sha);
                rules
            }
            None => {
                scope::skip(OLD, "absent; nothing to park");
                Vec::new()
            }
        };
        for (name, pin) in overrides() {
            if bytes(root, &backup(&name))?.is_some() {
                return Err(BAD.into());
            }
            if let Some(actual) = digest(root, &name)? {
                if actual != pin {
                    scope::skip(&name, "not a shipped text; parked as found");
                }
                retired.insert(name, actual);
            }
        }
        for name in found_dropins(root)? {
            if retired.contains_key(&name) {
                continue;
            }
            match (digest(root, &backup(&name)), digest(root, &name)) {
                (Ok(None), Ok(Some(actual))) => {
                    scope::skip("drop-in", "not a shipped one; parked as found");
                    retired.insert(name, actual);
                }
                _ => scope::skip("drop-in", "unreadable or already set aside; left as found"),
            }
        }
        let build_profile = missing_pair(root, "lampOS")?;
        let kept = backup(crate::hatv2_buttons::STAND_IN_PATH);
        if bytes(root, &kept)
            .map_err(|why| format!("{why} {kept}"))?
            .is_some()
        {
            return Err(format!("{BAD} {kept}"));
        }
        let (own_controls, stand_in) = own_controls(root)?;
        for kept in [backup(body_v2::DROP_IN), backup(body_v2::NEW_ENV)] {
            if bytes(root, &kept)
                .map_err(|why| format!("{why} {kept}"))?
                .is_some()
            {
                return Err(format!("{BAD} {kept}"));
            }
        }
        // Every drop-in on lamp-body, the kit's included, is parked above as
        // found (`found_dropins`). Only an exact kit is carried (body_v2.rs).
        let kit_body = body_v2::recognise(root);
        if kit_body
            .as_ref()
            .is_some_and(|kit| retired.get(body_v2::DROP_IN) != Some(&kit.drop_in))
        {
            return Err(format!("{BAD} {}", body_v2::DROP_IN));
        }
        let mut this = Self {
            missing: BTreeSet::new(),
            kit_off: !retired.contains_key(&format!("{CONTROL}developer.conf")),
            retired,
            parts: parts(root, "lampOS", build_profile)?,
            build_profile,
            own_controls,
            stand_in,
            kit_body,
        };
        for dir in parents(this.files()?) {
            if (dir != crate::agent_ns::BIN || installs_hook) && absent(root, &dir)? {
                this.missing.insert(dir);
            }
        }
        this.verify(root, &rules)?;
        Ok((this, rules))
    }

    // Reconstruct destinations from the running signed updater, not paths
    // supplied by a receipt. No guessed optional parts or old service flags.
    pub(super) fn files(&self) -> Result<BTreeMap<String, String>, String> {
        let mut files = Self::fixed_files(&self.parts)?;
        files.extend(self.own_controls.clone());
        for (old, new, text) in controls() {
            if self.retired.contains_key(&old) {
                files.insert(new.into(), text.into());
            }
        }
        if self.kit_off {
            files.insert(pai_msgs::kit::FLAG.into(), pai_msgs::kit::OFF.into());
        }
        Ok(files)
    }

    fn fixed_files(parts: &BTreeSet<String>) -> Result<BTreeMap<String, String>, String> {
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
        for name in install::EXIT_NOTE_UNITS {
            files.insert(
                format!("{}{name}.d/exit-note.conf", install::UNITS),
                install::EXIT_NOTE.into(),
            );
        }
        for part in parts {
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

    pub(super) fn controls_match(&self, root: &Path, installed: bool) -> Result<(), String> {
        for (old, new, text) in controls() {
            let expected = if new == pai_msgs::kit::FLAG && self.kit_off {
                if self.retired.contains_key(&old) {
                    return Err(BAD.into());
                }
                Some(pai_msgs::kit::OFF)
            } else {
                self.retired.contains_key(&old).then_some(text)
            };
            let actual = bytes(root, new)?;
            // An interrupted install or withdrawal may have no file yet.
            // A serving candidate must still match even when a file vanished.
            if (installed || actual.is_some()) && actual.as_deref() != expected.map(str::as_bytes) {
                return Err("unexpected control setting".into());
            }
        }
        Self::controls_settled(root)
    }

    fn controls_settled(root: &Path) -> Result<(), String> {
        if bytes(root, &format!("{CONTROL}developer.pending"))?.is_some()
            || bytes(
                root,
                "/etc/systemd/system/pai-control.service.d/developer.pending",
            )?
            .is_some()
        {
            return Err("control change in progress".into());
        }
        Ok(())
    }

    fn validate(&self, root: &Path, rules: &[u8]) -> Result<(), String> {
        self.controls_match(root, false)?;
        let mut pins = overrides();
        pins.insert(OLD.into(), manifest::sha256_hex(rules));
        // Parked by name, as found: only the boot rules' digest must be
        // the one this receipt carries. Captured absent, they stay absent.
        if self.retired.get(OLD).is_some_and(|pin| *pin != pins[OLD])
            || self
                .retired
                .keys()
                .any(|key| !pins.contains_key(key) && !old_dropin(key))
            || self
                .kit_body
                .as_ref()
                .is_some_and(|kit| self.retired.get(body_v2::DROP_IN) != Some(&kit.drop_in))
            || self.parts
                != parts(
                    root,
                    if missing_pair(root, "lampOS")? {
                        "pai"
                    } else {
                        "lampOS"
                    },
                    self.build_profile,
                )?
        {
            return Err(BAD.into());
        }
        let same_place: BTreeSet<String> = same_place_notes().collect();
        for name in pins.keys().filter(|n| !self.retired.contains_key(*n)) {
            // A note in an old note's own place is this move's while the
            // new OS runs (absent old one: none parked).
            let ours = same_place.contains(name)
                && bytes(root, name)?.is_none_or(|b| b == install::EXIT_NOTE.as_bytes());
            if (!ours && bytes(root, name)?.is_some()) || bytes(root, &backup(name))?.is_some() {
                return Err(BAD.into());
            }
        }
        Ok(())
    }
    pub(super) fn verify(&self, root: &Path, rules: &[u8]) -> Result<(), String> {
        self.validate(root, rules)?;
        for (name, sha) in &self.retired {
            if digest(root, name)?.as_ref() != Some(sha) || digest(root, &backup(name))?.is_some() {
                return Err(BAD.into());
            }
        }
        let mut names = self.files()?.into_keys().collect::<BTreeSet<_>>();
        if self.build_profile {
            // An old pair appearing since the capture stays as found (#9961).
            if !missing_pair(root, "lampOS").unwrap_or(true) {
                scope::skip(
                    "robot profile pair",
                    "appeared after the capture; left as found, the build's pair is used",
                );
            }
            names.extend(PAIR.map(String::from));
        }
        Self::include_controls(&mut names);
        for name in names {
            // The old OS's note in the same place: it is what was parked
            // (checked above, by digest), only its stage must be free.
            Self::vacant_beside(root, &name, self.retired.contains_key(&name))?;
        }
        Ok(())
    }

    fn include_controls(names: &mut BTreeSet<String>) {
        names.extend(controls().into_iter().map(|(_, new, _)| new.to_string()));
        names.insert("/etc/systemd/system/pai-control.service.d/developer.pending".into());
    }

    // No file can be adopted here, even if its bytes match the build.
    // Check the slot without opening it, including wrong-mode files.
    // `parked`: the file there is the old OS's, parked by the move in
    // place (an updater's exit note): only its stage must be free.
    fn vacant_beside(root: &Path, name: &str, parked: bool) -> Result<(), String> {
        let file = path(root, name, false).map_err(|_| format!("unsafe setting path {name}"))?;
        let stage = file.with_file_name(format!(
            "{}.pai-stage",
            file.file_name().ok_or(BAD)?.to_string_lossy()
        ));
        if [&file, &stage, &scratch(&stage)]
            .into_iter()
            .skip(usize::from(parked))
            .all(|p| crate::migration::job::absent(p))
        {
            Ok(())
        } else {
            Err(format!("occupied setting {name}"))
        }
    }

    // A valid lamp always needs every part. Reconstruct only the fixed
    // destinations when a failed capture cannot supply a Settings receipt.
    pub(super) fn inspect_destinations(
        root: &Path,
        planned: &mut BTreeSet<String>,
        errors: &mut Vec<String>,
    ) -> Result<(), String> {
        let mut names: BTreeSet<_> = Self::fixed_files(&parts(root, "lampOS", true)?)?
            .into_keys()
            .collect();
        if missing_pair(root, "lampOS") == Ok(true) {
            names.extend(PAIR.map(String::from));
        }
        planned.extend(names.iter().cloned());
        Self::include_controls(&mut names);
        let same_place: BTreeSet<String> = same_place_notes().collect();
        errors.extend(
            names.iter().filter_map(|name| {
                Self::vacant_beside(root, name, same_place.contains(name)).err()
            }),
        );
        Ok(())
    }

    pub(super) fn verify_kit(&self, root: &Path) -> Result<bool, String> {
        Self::controls_settled(root)?;
        let on = self
            .retired
            .contains_key(&format!("{CONTROL}developer.conf"));
        let expected = if on {
            pai_msgs::kit::ON
        } else {
            pai_msgs::kit::OFF
        };
        if on == self.kit_off
            || bytes(root, pai_msgs::kit::FLAG)?.as_deref() != Some(expected.as_bytes())
            || crate::developer::Paths::under(root)
                .enabled()
                .map_err(|_| BAD)?
                != on
        {
            return Err("developer access differs from the captured choice".into());
        }
        Ok(on)
    }

    pub(super) fn install(
        &self,
        root: &Path,
        build: &Manifest,
        next: &mut State,
        rules: &[u8],
    ) -> Result<(), String> {
        self.validate(root, rules)?;
        if !self.kit_off
            && !self
                .retired
                .contains_key(&format!("{CONTROL}developer.conf"))
        {
            return Err("missing developer access receipt".into());
        }
        if self.build_profile && (!missing_pair(root, "pai")? || !missing_pair(root, "lampOS")?) {
            return Err("unexpected robot profile before commit".into());
        }
        if parts(root, "pai", self.build_profile)? != self.parts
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
        // Body is stopped. Every drop-in on its old unit is among these, the
        // kit's included: lamp-body becomes pai-body's alias, and the renamed
        // Body reads an exact kit's stand from lamp.env after the commit.
        for (name, sha) in &self.retired {
            // An old note parked in its own place already (a switch run
            // again): its place holds the new note now.
            if self.in_place(root, name, sha, false)? {
                continue;
            }
            flip(root, name, sha, true)?
        }
        // The caller stopped the stand-in. Its unit is kept beside, by
        // digest, and its enablement link is left: systemd skips a link
        // without a unit, and a return finds it in place.
        if let Some(sha) = &self.stand_in {
            flip(root, crate::hatv2_buttons::STAND_IN_PATH, sha, true)?;
        }
        for (name, text) in self.files()? {
            // Until Committed, a reboot must not populate a planned
            // absence or change permissions in the sealed inventory.
            if name != install::TMPFILES_PATH {
                put(root, &name, text.as_bytes())?;
            }
        }
        self.verify_kit(root)?;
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
    // Both stores must be vacant when the transaction verifies the move.
    // Publish after Committed and withdraw before the live reverse inventory.
    pub(super) fn generated(&self) -> Result<Vec<(&'static str, String)>, String> {
        if !self.build_profile {
            return Ok(vec![]);
        }
        let facts = crate::migration::setting_paths::profile(FACTS, true).map_err(|_| BAD)?;
        Ok(vec![(PAIR[0], WORDS.into()), (PAIR[1], facts)])
    }

    pub(super) fn check_profile(&self, root: &Path) -> Result<(), String> {
        // An old pair that appears after the capture is the old OS's: it is
        // not in the move, so it stays as found and the build's pair stands.
        if self.build_profile && !missing_pair(root, "lampOS").unwrap_or(true) {
            scope::skip(
                "robot profile pair",
                "appeared after the capture; left as found, the build's pair is used",
            );
        }
        for (name, text) in self.generated()? {
            let stage = format!("{name}.pai-stage");
            if bytes(root, name)?.as_deref() != Some(text.as_bytes())
                || bytes(root, &stage)?.is_some()
                || !std::fs::symlink_metadata(scratch(&path(root, &stage, false)?))
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                return Err("changed generated robot profile".into());
            }
        }
        if let Some(kit) = &self.kit_body {
            let stage = format!("{}.pai-stage", body_v2::NEW_ENV);
            if bytes(root, body_v2::NEW_ENV)?.as_deref() != Some(kit.converted.as_bytes())
                || digest(root, &backup(body_v2::NEW_ENV))?.as_ref() != Some(&kit.lamp_env)
                || bytes(root, &stage)?.is_some()
            {
                return Err("changed lamp body v2 poses".into());
            }
        }
        Ok(())
    }

    pub(super) fn publish_profile(&self, root: &Path) -> Result<(), String> {
        for (name, text) in self.generated()? {
            put(root, name, text.as_bytes())?;
        }
        if let Some(kit) = &self.kit_body {
            kit_poses(root, kit, true)?;
        }
        self.check_profile(root)
    }

    pub(super) fn withdraw_profile(&self, root: &Path) -> Result<(), String> {
        let pair = self.generated()?;
        for (name, text) in &pair {
            if bytes(root, name)?.is_some_and(|b| b != text.as_bytes()) {
                return Err("changed generated robot profile".into());
            }
        }
        if let Some(kit) = &self.kit_body {
            kit_poses(root, kit, false)?;
        }
        for (name, text) in pair.into_iter().rev() {
            withdraw(root, name, text.as_bytes())?;
        }
        Ok(())
    }

    pub(super) fn restore(&self, root: &Path, rules: &[u8]) -> Result<(), String> {
        self.validate(root, rules)?;
        for (name, text) in self.files()? {
            // An old note still (or again) in its own place, never parked
            // or already back: it is the old OS's, only a stage is cleared.
            let old_there = match self.retired.get(&name) {
                Some(sha) => self.in_place(root, &name, sha, true)?,
                None => false,
            };
            withdraw_from(root, &name, text.as_bytes(), !old_there)?
        }
        for (name, sha) in &self.retired {
            flip(root, name, sha, false)?
        }
        if let Some(sha) = &self.stand_in {
            flip(root, crate::hatv2_buttons::STAND_IN_PATH, sha, false)?;
        }
        // rmdir only. A private copy, the SDK or another owner can still
        // need the parent. Never descend into a directory to make it empty.
        for dir in parents(self.files()?).iter().rev() {
            if self.missing.contains(dir) && !absent(root, dir)? {
                let folder = path(root, dir, false)?;
                match std::fs::remove_dir(&folder) {
                    Ok(()) => records::sync_parent(&folder).map_err(|_| BAD)?,
                    Err(e) if e.kind() == std::io::ErrorKind::DirectoryNotEmpty => (),
                    Err(_) => return Err(BAD.into()),
                }
            }
        }
        self.verify(root, rules)
    }
}

// tmpfiles runs at boot before either product target. A condition on
// the services cannot prevent it from recreating a withdrawn directory.
pub(super) fn legacy_boot(root: &Path, rules: &[u8], park: bool) -> Result<(), String> {
    // Captured absent: nothing was parked, and nothing comes back.
    if rules.is_empty() {
        return Ok(());
    }
    flip(root, OLD, &manifest::sha256_hex(rules), park)
}

pub(super) fn publish_boot(root: &Path) -> Result<(), String> {
    put(root, install::TMPFILES_PATH, install::TMPFILES.as_bytes())
}

pub(super) fn withdraw_boot(root: &Path) -> Result<(), String> {
    withdraw(root, install::TMPFILES_PATH, install::TMPFILES.as_bytes())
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
// The lamp's own lamp.env, which the committed move put at the new path.
// Forward: kept beside, by digest, and the kit's stand with `--body v2`
// put in its place. Back: that withdrawn and the lamp's own put back, the
// same inode, before the reverse inventory. Either repeats after a cut. A
// lamp.env changed since is refused, as a changed profile is.
fn kit_poses(root: &Path, kit: &body_v2::Carried, forward: bool) -> Result<(), String> {
    let name = body_v2::NEW_ENV;
    let kept = digest(root, &backup(name))?;
    if forward {
        if kept.as_ref() != Some(&kit.lamp_env) {
            flip(root, name, &kit.lamp_env, true)?;
        }
        return put(root, name, kit.converted.as_bytes());
    }
    if kept.is_none() && digest(root, name)?.as_ref() == Some(&kit.lamp_env) {
        return Ok(());
    }
    withdraw(root, name, kit.converted.as_bytes())
        .map_err(|_| "changed lamp body v2 poses".to_owned())?;
    flip(root, name, &kit.lamp_env, false)
}

fn put(root: &Path, name: &str, data: &[u8]) -> Result<(), String> {
    let live = path(root, name, true)?;
    if let Some(now) = bytes(root, name)? {
        return if now == data { Ok(()) } else { Err(BAD.into()) };
    }
    let tmp = format!("{name}.pai-stage");
    let stage = path(root, &tmp, false)?;
    clear_partial(root, &stage, data, 0o644)?;
    match bytes(root, &tmp)? {
        None => records::write_whole(&stage, data, 0o644).map_err(|_| BAD)?,
        Some(b) if b == data => (),
        _ => return Err(BAD.into()),
    }
    publish(&stage, &live)
}
fn withdraw(root: &Path, name: &str, data: &[u8]) -> Result<(), String> {
    withdraw_from(root, name, data, true)
}
// `live`: the file in its place too, else only its stage.
fn withdraw_from(root: &Path, name: &str, data: &[u8], live: bool) -> Result<(), String> {
    let tmp = format!("{name}.pai-stage");
    clear_partial(root, &path(root, &tmp, false)?, data, 0o644)?;
    let items = if live {
        vec![name.to_string(), tmp]
    } else {
        vec![tmp]
    };
    for item in items {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// tests-9674 on #11562: a drop-in the move carries as a store is the
    /// move's, never parked; a drop-in of the person's own still is.
    #[test]
    fn a_dropin_the_move_carries_is_never_found_to_park() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let units = root.join(UNITS_DIR.trim_start_matches('/'));
        for name in [
            "lamp-cmedia-speaker.service.d/zz-factory-speaker.conf",
            "lamp-cmedia-speaker.service.d/zzz-loudness-boost.conf",
            "lamp-peek.service.d/monitor.conf",
            "lamp-peek.service.d/mine.conf",
        ] {
            std::fs::create_dir_all(units.join(name).parent().unwrap()).unwrap();
            std::fs::write(units.join(name), b"[Service]\n").unwrap();
        }
        assert_eq!(
            found_dropins(root).unwrap(),
            [format!("{UNITS_DIR}/lamp-peek.service.d/mine.conf")]
        );
    }
    use std::{
        fs,
        os::unix::fs::{MetadataExt, symlink},
    };

    /// The old OS's own robot.toml, as 21233 shipped it (`/etc/lampOS` paths).
    const OLD_FACTS: &str = include_str!("../../../tests/fixtures/21233/robot.toml.fixture");

    #[test]
    fn own_controls_are_carried_and_the_kit_stand_in_hands_bt3_over() {
        use crate::hatv2_buttons as v2;
        use crate::migration::{fence::tests::Manager, host};
        use std::os::unix::fs::PermissionsExt;
        // A HAT v2 lamp's own pins (the Controls fixture: v2's slide is
        // active-high) and 21233's v1 pins, each with a factory head
        // calibration from `discover-head`.
        let calibrated = |text: &str| {
            let mut pins: serde_json::Value = serde_json::from_str(text).unwrap();
            pins["head_pads"] = serde_json::json!([
                {"name": "head-3", "line": 97, "active_low": false, "pull": "down"}
            ]);
            pins["head_rest"] = serde_json::json!({"head-3": 812});
            pins
        };
        let v2_pins = calibrated(include_str!(
            "../../../../controls/fixtures/privacy-pins-hat-v2.json"
        ));
        assert_eq!(v2_pins["privacy"]["active_low"], false);
        let v1_pins = calibrated(include_str!(
            "../../../../../deploy/product/settings/controls-pins.json"
        ));
        assert_eq!(v1_pins["privacy"]["active_low"], true);
        let kit = fs::read_to_string("tests/fixtures/lamp-hatv2-reset.service").unwrap();
        let person = kit.replace("lamp-hatv2-reset.py", "my-reset.py");
        let own = "{\n  \"enabled\": true\n}\n";
        let face = "{\"own\": \"catalogue\"}\n";
        // (pins, unit at the stand-in's path, whether BT_3 moves to Controls)
        for (pins, unit, hands_over) in [
            (&v2_pins, Some(&kit), true),
            (&v2_pins, Some(&person), false),
            (&v2_pins, None, true),
            (&v1_pins, Some(&kit), false),
        ] {
            let (tmp, mut state, build) = host::tests::stock();
            let root = tmp.path().canonicalize().unwrap();
            // As a lamp has them, whatever the test's umask.
            let put = |name: &str, text: &[u8]| {
                let file = root.join(name);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::set_permissions(file.parent().unwrap(), fs::Permissions::from_mode(0o755))
                    .unwrap();
                records::write_whole(&file, text, 0o644).unwrap();
            };
            let old = root.join("etc/lampOS/controls");
            let pins_text = serde_json::to_string_pretty(pins).unwrap() + "\n";
            put(
                "etc/lampOS/controls/controls-pins.json",
                pins_text.as_bytes(),
            );
            put("etc/lampOS/controls/controls.json", own.as_bytes());
            put("etc/lampOS/expression/expression.json", face.as_bytes());
            let stand_in = root.join(&v2::STAND_IN_PATH[1..]);
            if let Some(unit) = unit {
                put(&v2::STAND_IN_PATH[1..], unit.as_bytes());
            }
            let baseline = host::capture(&root, &state).unwrap();
            // The receipt carries the decision through a restart.
            let baseline: host::Baseline =
                serde_json::from_slice(&serde_json::to_vec(&baseline).unwrap()).unwrap();
            let aside = hands_over && unit == Some(&kit);
            assert_eq!(baseline.stand_in_aside(), aside);
            let mut parents = host::Parents::capture(&root).unwrap();
            let mut manager = Manager::default();
            let graph = baseline.graph(&root, build.sequence).unwrap();
            parents.record_units(&root, &graph).unwrap();
            parents.create(&root).unwrap();
            graph
                .prepare(&baseline.originals(&root).unwrap(), 0, &mut manager)
                .unwrap();
            baseline.install(&root, &build, &mut state).unwrap();
            let new = root.join("etc/pai/controls");
            assert_eq!(fs::read_to_string(new.join("controls.json")).unwrap(), own);
            assert_eq!(
                fs::read_to_string(root.join("etc/pai/expression/expression.json")).unwrap(),
                face
            );
            let carried: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(new.join("controls-pins.json")).unwrap())
                    .unwrap();
            let mut expected = pins.clone();
            if hands_over {
                expected["button_chip"] = v2::button_chip();
            }
            // Pins, slide direction and calibration come through exactly.
            assert_eq!(carried, expected);
            assert_eq!(carried["privacy"], pins["privacy"]);
            assert_eq!(carried["head_rest"], pins["head_rest"]);
            assert_eq!(stand_in.exists(), unit.is_some() && !aside);
            // A return gives the old product its stand-in, byte for byte,
            // and leaves the lamp's own old settings as they were.
            baseline.restore(&root, &build).unwrap();
            assert!(!new.join("controls-pins.json").exists());
            assert_eq!(
                fs::read_to_string(old.join("controls-pins.json")).unwrap(),
                pins_text
            );
            assert_eq!(fs::read_to_string(&stand_in).ok().as_ref(), unit);
            assert!(
                !root
                    .join(format!("{}.before-pai", &v2::STAND_IN_PATH[1..]))
                    .exists()
            );
        }
    }

    #[test]
    fn the_kits_body_v2_is_carried_with_its_stand_and_given_back_byte_for_byte() {
        use crate::migration::{fence::tests::Manager, host, setting_paths};
        use body_v2::tests::{DROP_IN_9ADF, LAMP_ENV_9ADF, put_kit};
        use std::os::unix::fs::PermissionsExt;
        let (tmp, mut state, build) = host::tests::stock();
        let root = tmp.path().canonicalize().unwrap();
        put_kit(&root);
        let drop_in = root.join(&body_v2::DROP_IN[1..]);
        let aside = root.join(format!("{}.before-pai", &body_v2::DROP_IN[1..]));
        let old_env = root.join("etc/lampOS/body/lamp.env");
        let new_env = root.join(&body_v2::NEW_ENV[1..]);
        let kept = root.join(format!("{}.before-pai", &body_v2::NEW_ENV[1..]));
        let baseline = host::capture(&root, &state).unwrap();
        // The receipt carries the decision through a restart.
        let baseline: host::Baseline =
            serde_json::from_slice(&serde_json::to_vec(&baseline).unwrap()).unwrap();
        let mut parents = host::Parents::capture(&root).unwrap();
        let mut manager = Manager::default();
        let graph = baseline.graph(&root, build.sequence).unwrap();
        // The kit's drop-in no longer stops the check.
        baseline.check_dropins(&graph).unwrap();
        parents.record_units(&root, &graph).unwrap();
        parents.create(&root).unwrap();
        graph
            .prepare(&baseline.originals(&root).unwrap(), 0, &mut manager)
            .unwrap();
        baseline.install(&root, &build, &mut state).unwrap();
        assert!(!drop_in.exists());
        assert_eq!(fs::read_to_string(&aside).unwrap(), DROP_IN_9ADF);
        let records = root.join("var/lib/lampos-update");
        graph
            .finish_with(true, &mut manager, || {
                baseline.publish_boot(&root)?;
                setting_paths::apply(&root, &records, true)
            })
            .unwrap();
        // The renamed Body: this product's body v2 on the kit's stand.
        let converted = fs::read_to_string(&new_env).unwrap();
        let poses = "BODY_POSES=\"--home 1989,1955,1988 --folded-arm 2408,2043 --stand 995,1955,1988,2839,2044 --pitch-window 1740,2030 --torque on --gaze 755,555 --body v2\"";
        assert_eq!(
            converted
                .lines()
                .filter(|l| l.starts_with("BODY_POSES="))
                .collect::<Vec<_>>(),
            [poses]
        );
        assert_eq!(fs::metadata(&new_env).unwrap().mode() & 0o7777, 0o644);
        assert_eq!(fs::read_to_string(&kept).unwrap(), LAMP_ENV_9ADF);
        // The old name is the move's link to the new one (#11568), so it
        // reads the converted file too.
        assert_eq!(
            fs::read_link(&old_env).unwrap(),
            Path::new("../../pai/body/lamp.env")
        );
        // Again after a cut: nothing changes.
        baseline.publish_boot(&root).unwrap();
        baseline.check_return_controls(&root).unwrap();
        assert_eq!(fs::read_to_string(&new_env).unwrap(), converted);
        // A cut after the lamp's own lamp.env went beside and before the
        // kit's stand was put in its place, with the new text staged: the
        // check finds it, and the next publish finishes it.
        fs::remove_file(&new_env).unwrap();
        let staged = root.join(format!("{}.pai-stage", &body_v2::NEW_ENV[1..]));
        fs::write(&staged, &converted).unwrap();
        fs::set_permissions(&staged, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(baseline.settings.check_profile(&root).is_err());
        baseline.publish_boot(&root).unwrap();
        assert_eq!(fs::read_to_string(&new_env).unwrap(), converted);
        assert_eq!(fs::read_to_string(&kept).unwrap(), LAMP_ENV_9ADF);
        assert!(!staged.exists());
        baseline.settings.check_profile(&root).unwrap();
        // A lamp.env changed since the switch: no optional return, and
        // nothing is withdrawn.
        fs::write(&new_env, "BODY_POSES=\"--home 1,2,3\"\n").unwrap();
        assert!(baseline.check_return_controls(&root).is_err());
        assert!(baseline.withdraw_profile(&root).is_err());
        assert!(kept.exists());
        fs::write(&new_env, &converted).unwrap();
        graph
            .restore_with_runtime(
                &mut manager,
                || Ok(()),
                Some(&mut || {
                    baseline.withdraw_profile(&root)?;
                    baseline.withdraw_profile(&root)?;
                    setting_paths::apply(&root, &records, false)?;
                    baseline.withdraw_boot(&root)
                }),
                || baseline.restore(&root, &build),
            )
            .unwrap();
        // Back as the kit left it, byte for byte: its start line and the
        // lamp's own lamp.env.
        assert_eq!(fs::read_to_string(&drop_in).unwrap(), DROP_IN_9ADF);
        assert_eq!(fs::read_to_string(&old_env).unwrap(), LAMP_ENV_9ADF);
        for gone in [&aside, &new_env, &kept] {
            assert!(!gone.exists(), "{}", gone.display());
        }
    }

    #[test]
    fn any_other_body_dropin_is_parked_as_found_and_not_carried() {
        use crate::migration::{fence::tests::Manager, host, setting_paths};
        use body_v2::tests::{DROP_IN_9ADF, LAMP_ENV_9ADF, put_kit};
        use std::os::unix::fs::PermissionsExt;
        let (tmp, mut state, build) = host::tests::stock();
        let root = tmp.path().canonicalize().unwrap();
        put_kit(&root);
        // The kit's drop-in edited (a near-match), and a person's own beside
        // it: both are parked by their actual digest, neither is refused,
        // and nothing is carried, so this Body runs the lamp's own poses.
        let folder = root.join("etc/systemd/system/lamp-body.service.d");
        let drop_in = root.join(&body_v2::DROP_IN[1..]);
        let near = DROP_IN_9ADF.replace("the lower stand", "the low stand");
        fs::write(&drop_in, &near).unwrap();
        let mine = folder.join("zz-mine.conf");
        fs::write(&mine, "[Service]\nNice=5\n").unwrap();
        fs::set_permissions(&mine, fs::Permissions::from_mode(0o644)).unwrap();
        let old_env = root.join("etc/lampOS/body/lamp.env");
        let new_env = root.join(&body_v2::NEW_ENV[1..]);
        let kept = root.join(format!("{}.before-pai", &body_v2::NEW_ENV[1..]));
        let baseline = host::capture(&root, &state).unwrap();
        let baseline: host::Baseline =
            serde_json::from_slice(&serde_json::to_vec(&baseline).unwrap()).unwrap();
        assert_eq!(baseline.settings.kit_body, None);
        let mut parents = host::Parents::capture(&root).unwrap();
        let mut manager = Manager::default();
        let graph = baseline.graph(&root, build.sequence).unwrap();
        baseline.check_dropins(&graph).unwrap();
        parents.record_units(&root, &graph).unwrap();
        parents.create(&root).unwrap();
        graph
            .prepare(&baseline.originals(&root).unwrap(), 0, &mut manager)
            .unwrap();
        baseline.install(&root, &build, &mut state).unwrap();
        // Nothing stays live on the old Body, its unit pai-body's alias, but
        // the switch's own fence while the move runs.
        let live = |folder: &Path| {
            fs::read_dir(folder)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .filter(|n| n.ends_with(".conf"))
                .collect::<Vec<_>>()
        };
        assert_eq!(live(&folder), [crate::migration::fence::DROP]);
        assert_eq!(
            fs::read_to_string(folder.join("zz-hw-body-v2.conf.before-pai")).unwrap(),
            near
        );
        assert_eq!(
            fs::read_to_string(folder.join("zz-mine.conf.before-pai")).unwrap(),
            "[Service]\nNice=5\n"
        );
        let records = root.join("var/lib/lampos-update");
        graph
            .finish_with(true, &mut manager, || {
                baseline.publish_boot(&root)?;
                setting_paths::apply(&root, &records, true)
            })
            .unwrap();
        assert_eq!(live(&folder), Vec::<String>::new());
        // Not carried: the lamp's own lamp.env, moved as it is.
        assert_eq!(fs::read_to_string(&new_env).unwrap(), LAMP_ENV_9ADF);
        assert!(!kept.exists());
        baseline.check_return_controls(&root).unwrap();
        graph
            .restore_with_runtime(
                &mut manager,
                || Ok(()),
                Some(&mut || {
                    baseline.withdraw_profile(&root)?;
                    setting_paths::apply(&root, &records, false)?;
                    baseline.withdraw_boot(&root)
                }),
                || baseline.restore(&root, &build),
            )
            .unwrap();
        // Both given back byte for byte, and nothing else left there.
        assert_eq!(fs::read_to_string(&drop_in).unwrap(), near);
        assert_eq!(fs::read_to_string(&mine).unwrap(), "[Service]\nNice=5\n");
        assert_eq!(fs::read_to_string(&old_env).unwrap(), LAMP_ENV_9ADF);
        let mut left = live(&folder);
        left.sort();
        assert_eq!(
            left,
            ["exit-note.conf", "zz-hw-body-v2.conf", "zz-mine.conf"]
        );
        assert!(fs::read_dir(&folder).unwrap().all(|e| {
            !e.unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".before-pai")
        }));
    }

    #[test]
    fn the_kits_dropin_already_set_aside_stops_the_capture_by_name() {
        use crate::migration::host;
        use body_v2::tests::put_kit;
        // The updater's own name for the kit's drop-in is taken: the capture
        // says which. Any other drop-in so found is left as found
        // (`found_dropins`, #11562), as on every old unit.
        let (tmp, state, _) = host::tests::stock();
        let root = tmp.path().canonicalize().unwrap();
        put_kit(&root);
        let drop_in = root.join(&body_v2::DROP_IN[1..]);
        fs::copy(
            &drop_in,
            drop_in.with_file_name("zz-hw-body-v2.conf.before-pai"),
        )
        .unwrap();
        let why = host::capture(&root, &state).err().unwrap();
        assert!(why.ends_with("zz-hw-body-v2.conf.before-pai"), "{why}");
    }

    #[test]
    fn absent_profile_is_installed_after_commit_and_never_moves_back() {
        use crate::migration::{fence::tests::Manager, host, setting_paths};
        for (sequence, commit) in [
            (21233, "0fc31b4f00d76bf4515e4f5b325a021fb2c1c261"),
            (21434, "64f4a6417b372f9798561444a19a1a70c3ed590d"),
        ] {
            let (tmp, mut state, build) = host::tests::stock();
            let root = tmp.path().canonicalize().unwrap();
            assert!(missing_pair(&root, "lampOS").unwrap());
            assert!(missing_pair(&root, "pai").unwrap());
            state.installed = Some(records::Build {
                sequence,
                commit: commit.into(),
            });
            let baseline = host::capture(&root, &state).unwrap();
            let mut parents = host::Parents::capture(&root).unwrap();
            let mut manager = Manager::default();
            let graph = baseline.graph(&root, build.sequence).unwrap();
            parents.record_units(&root, &graph).unwrap();
            parents.create(&root).unwrap();
            graph
                .prepare(&baseline.originals(&root).unwrap(), 0, &mut manager)
                .unwrap();
            baseline.install(&root, &build, &mut state).unwrap();
            assert!(missing_pair(&root, "pai").unwrap());
            let records = root.join("var/lib/lampos-update");
            graph
                .finish_with(true, &mut manager, || {
                    baseline.publish_boot(&root)?;
                    setting_paths::apply(&root, &records, true)
                })
                .unwrap();
            let baseline: host::Baseline =
                serde_json::from_slice(&serde_json::to_vec(&baseline).unwrap()).unwrap();
            baseline.check_return_controls(&root).unwrap();
            let robot = pai_robot_file::RobotFile::read(&root.join("etc/pai/robot.toml")).unwrap();
            assert_eq!(robot.words, WORDS);
            assert_eq!(robot.parts().count(), 8);
            for part in robot.parts() {
                assert!(root.join("etc/pai/parts").join(part.as_str()).is_file());
            }
            assert_eq!(
                robot.controls.unwrap().pins.as_deref(),
                Some("/etc/pai/controls/controls-pins.json")
            );
            let words = root.join("etc/pai/ROBOT.md");
            fs::write(&words, "edited").unwrap();
            assert!(baseline.check_return_controls(&root).is_err());
            assert!(baseline.withdraw_profile(&root).is_err());
            assert_eq!(fs::read_to_string(&words).unwrap(), "edited");
            assert!(root.join("etc/pai/robot.toml").is_file());
            fs::write(words, WORDS).unwrap();
            graph
                .restore_with_runtime(
                    &mut manager,
                    || Ok(()),
                    Some(&mut || {
                        baseline.withdraw_profile(&root)?;
                        baseline.withdraw_profile(&root)?;
                        setting_paths::apply(&root, &records, false)?;
                        baseline.withdraw_boot(&root)
                    }),
                    || baseline.restore(&root, &build),
                )
                .unwrap();
            parents.undo_units(&root, &graph).unwrap();
            parents.undo(&root).unwrap();
            baseline.verify_restored(&root).unwrap();
            assert!(missing_pair(&root, "lampOS").unwrap());
            assert!(!root.join("etc/pai").exists());
        }
    }

    /// The PM's (a) (#9961 c7841077557): an old unit's drop-in is parked
    /// whatever its mode, and a return puts it back with the same bytes and
    /// mode. Before, only a 0644 one was, and the rest stayed live in the
    /// `pai-*` unit their old name now aliases.
    #[test]
    fn an_old_dropin_is_parked_whatever_its_mode_and_comes_back_as_found() {
        use std::os::unix::fs::PermissionsExt;
        let (tmp, _, _) = super::super::tests::stock();
        let root = tmp.path();
        let dir = root.join("etc/systemd/system/lamp-voice.service.d");
        fs::create_dir_all(&dir).unwrap();
        let mut found = vec![];
        for (file, mode) in [
            ("own.conf", 0o600),
            ("group.conf", 0o640),
            ("wide.conf", 0o664),
        ] {
            let live = dir.join(file);
            fs::write(&live, format!("[Service]\n# {file}\n")).unwrap();
            fs::set_permissions(&live, fs::Permissions::from_mode(mode)).unwrap();
            found.push((file, live, mode));
        }
        let (settings, _) = Settings::capture(root, false).unwrap();
        for (file, live, mode) in found {
            let name = format!("{UNITS_DIR}/lamp-voice.service.d/{file}");
            assert!(
                settings.parks(&format!("lamp-voice.service.d/{file}")),
                "{name}"
            );
            let sha = &settings.retired[&name];
            flip(root, &name, sha, true).unwrap();
            let parked = dir.join(format!("{file}.before-pai"));
            assert!(!live.exists(), "{name} stays live");
            assert_eq!(fs::metadata(&parked).unwrap().mode() & 0o7777, mode);
            assert!(digest(root, &backup(&name)).unwrap().is_some());
            flip(root, &name, sha, false).unwrap();
            assert!(!parked.exists());
            assert_eq!(fs::metadata(&live).unwrap().mode() & 0o7777, mode);
            assert_eq!(
                fs::read_to_string(&live).unwrap(),
                format!("[Service]\n# {file}\n")
            );
        }
    }

    #[test]
    fn partial_profiles_are_never_filled_and_generated_files_replay_after_a_cut() {
        let (tmp, _, _) = super::super::tests::profiled_stock();
        let root = tmp.path();
        let facts = root.join("etc/lampOS/robot.toml");
        let words = root.join("etc/lampOS/ROBOT.md");
        // An old pair the new OS cannot use (half there, unreadable, linked)
        // is left as found, and the build's pair is used (#9961, 7.3).
        fs::remove_file(&facts).unwrap();
        assert!(Settings::capture(root, false).is_ok());
        fs::write(&facts, "bad").unwrap();
        assert!(Settings::capture(root, false).is_ok());
        fs::remove_file(&words).unwrap();
        fs::write(&facts, OLD_FACTS).unwrap();
        assert!(Settings::capture(root, false).is_ok());
        fs::remove_file(&facts).unwrap();
        symlink("absent", &facts).unwrap();
        assert!(Settings::capture(root, false).is_ok());
        fs::remove_file(&facts).unwrap();
        let (settings, _) = Settings::capture(root, false).unwrap();
        put(root, PAIR[0], WORDS.as_bytes()).unwrap();
        assert!(Settings::capture(root, false).is_err());
        assert!(settings.check_profile(root).is_err());
        settings.withdraw_profile(root).unwrap();
        assert!(missing_pair(root, "pai").unwrap());
        settings.publish_profile(root).unwrap();
        settings.publish_profile(root).unwrap();
        fs::write(&facts, OLD_FACTS).unwrap();
        settings.check_profile(root).unwrap();
        fs::write(&words, WORDS).unwrap();
        settings.check_profile(root).unwrap();
        fs::remove_file(&words).unwrap();
        fs::remove_file(&facts).unwrap();
        settings.withdraw_profile(root).unwrap();
        assert!(missing_pair(root, "pai").unwrap());
    }

    #[test]
    fn legacy_kit_off_survives_interrupted_install_reboot_return_and_retry() {
        let (tmp, mut state, build) = super::super::tests::fixture();
        let root = tmp.path();
        let original = path(root, &format!("{CONTROL}developer.conf"), false).unwrap();
        // Both shipped setup writers remove their On drop-in and sync its
        // parent for Off. An untouched installation can lack the parent too.
        fs::remove_file(&original).unwrap();
        records::sync_parent(&original).unwrap();
        let kit = crate::developer::Paths::under(root);
        assert!(kit.enabled().unwrap());
        let stage = kit.flag.with_extension("conf.pai-stage");
        for empty_parent in [true, false] {
            if !empty_parent {
                fs::remove_dir(original.parent().unwrap()).unwrap();
            }
            let captured = super::super::capture(root, &state).unwrap();
            let receipt = serde_json::to_vec(&captured).unwrap();
            let reopen = || serde_json::from_slice::<super::super::Baseline>(&receipt).unwrap();
            assert!(captured.settings.kit_off);
            path(root, pai_msgs::kit::FLAG, true).unwrap();
            // Before and after the atomic stage rename, including ENOSPC.
            records::write_whole(&scratch(&stage), &pai_msgs::kit::OFF.as_bytes()[..6], 0o644)
                .unwrap();
            reopen().restore(root, &build).unwrap();
            assert!(!scratch(&stage).exists());
            path(root, pai_msgs::kit::FLAG, true).unwrap();
            records::write_whole(&stage, pai_msgs::kit::OFF.as_bytes(), 0o644).unwrap();
            reopen().install(root, &build, &mut state).unwrap();
            let inode = fs::metadata(&kit.flag).unwrap().ino();
            reopen().install(root, &build, &mut state).unwrap();
            assert_eq!(fs::metadata(&kit.flag).unwrap().ino(), inode);
            assert!(!reopen().settings.verify_kit(root).unwrap());
            let pending = kit.flag.with_file_name("developer.pending");
            records::write_whole(&pending, b"pending", 0o644).unwrap();
            assert!(reopen().settings.verify_kit(root).is_err());
            fs::remove_file(&pending).unwrap();
            std::os::unix::fs::symlink("missing", &pending).unwrap();
            assert!(reopen().settings.verify_kit(root).is_err());
            fs::remove_file(&pending).unwrap();
            assert!(!crate::developer::Paths::under(root).enabled().unwrap());
            assert!(!original.exists());
            assert!(!stage.exists());

            // A receipt from before Off was recorded cannot claim this file.
            let mut older: serde_json::Value = serde_json::from_slice(&receipt).unwrap();
            older["settings"].as_object_mut().unwrap().remove("kit_off");
            let older: super::super::Baseline = serde_json::from_value(older).unwrap();
            assert!(older.settings.verify_kit(root).is_err());
            assert!(older.restore(root, &build).is_err());
            assert_eq!(fs::metadata(&kit.flag).unwrap().ino(), inode);
            fs::write(&kit.flag, pai_msgs::kit::ON).unwrap();
            assert!(reopen().settings.verify_kit(root).is_err());
            assert!(reopen().restore(root, &build).is_err());
            assert_eq!(fs::read(&kit.flag).unwrap(), pai_msgs::kit::ON.as_bytes());
            fs::write(&kit.flag, pai_msgs::kit::OFF).unwrap();
            for _ in 0..2 {
                reopen().restore(root, &build).unwrap();
                reopen().verify_restored(root).unwrap();
                assert!(!original.exists() && !kit.flag.exists());
            }
            assert!(older.install(root, &build, &mut state).is_err());
            let retry = super::super::capture(root, &state).unwrap();
            retry.install(root, &build, &mut state).unwrap();
            assert!(!kit.enabled().unwrap());
            retry.restore(root, &build).unwrap();
            retry.verify_restored(root).unwrap();
        }
    }

    #[test]
    fn legacy_kit_on_is_not_an_off_receipt_and_foreign_off_is_not_owned() {
        let (tmp, mut state, build) = super::super::tests::fixture();
        let root = tmp.path();
        let original = path(root, &format!("{CONTROL}developer.conf"), false).unwrap();
        let inode = fs::metadata(&original).unwrap().ino();
        let kit = crate::developer::Paths::under(root);
        let mut captured = super::super::capture(root, &state).unwrap();
        captured.settings.kit_off = true;
        assert!(captured.install(root, &build, &mut state).is_err());
        captured.settings.kit_off = false;
        captured.install(root, &build, &mut state).unwrap();
        assert!(kit.enabled().unwrap());
        fs::remove_file(&kit.flag).unwrap();
        assert!(captured.settings.verify_kit(root).is_err());
        captured.restore(root, &build).unwrap();
        assert_eq!(fs::metadata(&original).unwrap().ino(), inode);
        fs::remove_file(original).unwrap();
        path(root, pai_msgs::kit::FLAG, true).unwrap();
        records::write_whole(&kit.flag, pai_msgs::kit::OFF.as_bytes(), 0o644).unwrap();
        assert!(super::super::capture(root, &state).is_err());
        assert!(!kit.enabled().unwrap());
    }

    #[test]
    fn settings_recover_each_publication_boundary_and_retry() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let old = path(root, OLD, true).unwrap();
        let name = install::TMPFILES_PATH;
        let expected = install::TMPFILES.as_bytes();
        let live = path(root, name, true).unwrap();
        let staged = path(root, &format!("{name}.pai-stage"), true).unwrap();
        let partial = scratch(&staged);
        let original = include_bytes!("../../../tests/fixtures/21233/lampos.conf.fixture");
        records::write_whole(&old, original, 0o644).unwrap();
        let ino = fs::metadata(&old).unwrap().ino();
        let hash = manifest::sha256_hex(original);
        // Before and after backup, create, short write (ENOSPC), sync,
        // stage rename, publish, candidate unlink and old-file restore.
        for cut in 0..=8 {
            if cut >= 1 {
                flip(root, OLD, &hash, true).unwrap()
            }
            if (2..=4).contains(&cut) {
                let len = [0, expected.len() / 2, expected.len()][cut - 2];
                records::write_whole(&partial, &expected[..len], 0o644).unwrap();
            }
            if cut == 5 {
                records::write_whole(&staged, expected, 0o644).unwrap()
            }
            if cut >= 6 {
                put(root, name, expected).unwrap()
            }
            if cut >= 7 {
                withdraw(root, name, expected).unwrap()
            }
            if cut == 8 {
                flip(root, OLD, &hash, false).unwrap()
            }
            for _ in 0..2 {
                withdraw(root, name, expected).unwrap();
                flip(root, OLD, &hash, false).unwrap();
                assert_eq!(fs::metadata(&old).unwrap().ino(), ino);
                assert_eq!(fs::read(&old).unwrap(), original);
                for f in [&live, &partial, &staged] {
                    assert!(!f.try_exists().unwrap())
                }
            }
            flip(root, OLD, &hash, true).unwrap();
            put(root, name, expected).unwrap();
            assert_eq!(fs::read(&live).unwrap(), expected);
            withdraw(root, name, expected).unwrap();
            flip(root, OLD, &hash, false).unwrap();
        }
    }

    #[test]
    fn a_foreign_or_linked_scratch_file_survives_both_directions() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let name = "/etc/pai/records.json";
        let stage = path(root, &format!("{name}.pai-stage"), true).unwrap();
        let partial = scratch(&stage);
        records::write_whole(&partial, b"other", 0o644).unwrap();
        for action in [put, withdraw] {
            assert!(action(root, name, b"signed").is_err());
            assert_eq!(fs::read(&partial).unwrap(), b"other");
        }
        fs::remove_file(&partial).unwrap();
        symlink("absent", &partial).unwrap();
        for action in [put, withdraw] {
            assert!(action(root, name, b"signed").is_err());
            assert!(partial.is_symlink());
        }
    }
}
