//! Private roots for the installed rename. The caller fences writers through
//! verification and owns the journal, private staging parents and publication.
//! No product constructor, repair, activation, removal or log of user data here.
use crate::migration::{copy, people};
use ring::hmac;
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Component, Path},
};

type Pair = (&'static str, &'static str);

/// A live check's read of the stores ([`Plan::inspect_live`]).
pub(crate) struct Live<'a> {
    /// A line for each store still written, only by processes the switch's
    /// fence stops.
    pub writing: &'a mut Vec<String>,
    /// For a store still changing: `None` when only processes the fence
    /// stops can write it; otherwise the kind of writer it would leave
    /// running, said in the refusal, or `""` to refuse it as it is.
    pub outside: &'a dyn Fn(&Path) -> Option<&'static str>,
}

/// How often a live check reads a store that keeps changing, and the pause
/// between reads: an agent's write is over in moments, so a store still
/// changing after these is one that is written all the time it runs.
pub(crate) const LIVE_READS: usize = 3;
const LIVE_PAUSE: std::time::Duration = if cfg!(test) {
    std::time::Duration::ZERO
} else {
    std::time::Duration::from_secs(1)
};

#[cfg(test)]
thread_local! {
    /// Stores a test writes to while they are read: each named store's
    /// next reads, as many as given, find an entry changed.
    pub(crate) static WRITING: std::cell::RefCell<Vec<(&'static str, usize)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn seal(old: &str, path: &Path, key: &hmac::Key) -> Result<(u64, hmac::Tag), String> {
    #[cfg(test)]
    {
        let changed = WRITING.with(|writing| {
            let mut writing = writing.borrow_mut();
            let found = writing
                .iter_mut()
                .find(|(store, left)| *store == old && *left > 0);
            found.map(|(_, left)| *left -= 1).is_some()
        });
        if changed {
            // The walk reads on past a changing entry: what else it
            // refuses is said with it.
            let live = "cannot seal private store (entry changed, Other)";
            return Err(match copy::store(old).seal(path, key) {
                Ok(_) => live.into(),
                Err(why) => format!("{why}\n{live}"),
            });
        }
    }
    copy::store(old).seal(path, key)
}

// Paths are relative to the two filesystem roots. Keep the updater and its
// recovery inputs out of mixed parents. Never flatten a nested store.
macro_rules! stores {
    ($($state:literal),* ; $($data:literal),* ; $($etc:literal),*) => {
        &[
            $((concat!("var/lib/lampos-", $state), concat!("var/lib/pai-", $state)),)*
            $((concat!("var/lib/lampOS/", $data), concat!("var/lib/pai/", $data)),)*
            $((concat!("etc/lampOS/", $etc), concat!("etc/pai/", $etc)),)*
            ("opt/lampOS/apps", "opt/pai/apps"),
            ("etc/lampos/decisions.key", "etc/pai/decisions.key"),
            // The image timer, shutdown and fault hooks keep writing
            // lamp-journal throughout the switch. Never move that root.
            ("etc/systemd/system/lamp-peek.service.d/monitor.conf", "etc/systemd/system/pai-peek.service.d/monitor.conf"),
            ("etc/systemd/system/lamp-cmedia-speaker.service.d/zz-factory-speaker.conf", "etc/systemd/system/pai-cmedia-speaker.service.d/zz-factory-speaker.conf"),
            ("etc/systemd/system/lamp-cmedia-speaker.service.d/zzz-loudness-boost.conf", "etc/systemd/system/pai-cmedia-speaker.service.d/zzz-loudness-boost.conf"),
        ]
    };
}

// System Wi-Fi stays in place. Engine homes include dotfiles, work trees and held generations.
const STORES: &[Pair] = stores![
    "actions", "locks", "memory", "eyes", "seen", "policy", "peek", "schedule", "tasks",
    "skills-state", "cloud", "services", "control", "bridge", "apps-state",
    "apps-staging", "output-caps", "body", "agents", "hermes", "hermes.old",
    "hermes.new", "hermes-gateway", "openclaw", "openclaw.old", "openclaw.next",
    "openclaw.interrupted", "openclaw.interrupted-id", "codex", "claude",
    "setup/done", "setup/first-update";
    "voice", "light", "consent", "skills", "skills-dev", "selftest";
    "body/lamp.env", "person", "voice", "policy/jev.key", "skills/store.env", "zone.env",
    "setup/backend.json", "setup/display-name", "setup/voice", "setup/character",
    "setup/energy", "setup/language", "setup/quiet-hours", "setup/reports.json",
    "setup/wifi-setup.json", "sysstat-on", "skills/store-key.pub", "robot.toml", "ROBOT.md"
];

/// The fixed store list's renamed path, without allocating.
pub(crate) fn renamed_store(old: &str) -> Option<&'static str> {
    STORES
        .iter()
        .find_map(|(from, to)| (*from == old).then_some(*to))
}

pub(crate) fn classified(path: &str) -> bool {
    STORES.iter().any(|(old, _)| {
        *old == path
            || old
                .strip_prefix(path)
                .is_some_and(|tail| tail.starts_with('/'))
    })
}

pub(crate) fn empty_destination(root: &Path) -> Result<(), String> {
    for (_, new) in candidates(root, true)? {
        if present(&root.join(new))? {
            return Err(BAD.into());
        }
    }
    Ok(())
}

const BAD: &str = "private store inventory failed";
const DRIFT: &str = "private store inventory changed";

// Missing optional parts are allowed. A dangling ancestor must not look
// absent. The copy walker reopens each component with O_NOFOLLOW.
pub(crate) fn present(path: &Path) -> Result<bool, String> {
    if !path.is_absolute() {
        return Err(BAD.into());
    }
    let mut current = Path::new("/").to_owned();
    for part in path.components().skip(1) {
        let Component::Normal(name) = part else {
            return Err(BAD.into());
        };
        current.push(name);
        match fs::symlink_metadata(&current) {
            Ok(m) if m.is_dir() || (current == path && m.is_file()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            _ => return Err(BAD.into()),
        }
    }
    Ok(true)
}

fn root_ok(root: &Path) -> Result<(), String> {
    if !present(root)? || !root.is_dir() {
        return Err(BAD.into());
    }
    Ok(())
}

// Same byte grammar as skills::app_package::app_name_ok.
pub(crate) fn app_name(suffix: &[u8]) -> bool {
    (1..=24).contains(&suffix.len())
        && suffix[0].is_ascii_lowercase()
        && suffix
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

const OLD_APP: &str = "var/lib/private/lampapp-";
const NEW_APP: &str = "var/lib/private/paiapp-";

/// Only fixed product names may leave the private inventory. App names
/// and any unexpected journal strings are never diagnostic labels.
pub(crate) fn restore_label(name: &str) -> &'static str {
    STORES
        .iter()
        .find_map(|&(_, new)| (new == name).then_some(new))
        .unwrap_or("private app state")
}

pub(crate) fn live_roots(root: &Path) -> Result<Vec<String>, String> {
    let mut live = Vec::new();
    for (_, new) in candidates(root, true)? {
        if present(&root.join(&new))
            .map_err(|_| format!("cannot inspect {}", restore_label(&new)))?
        {
            live.push(new);
        }
    }
    Ok(live)
}

/// Check an untrusted journal pair even when one side is only partly staged.
/// Exact relative strings only. The copier still validates the actual inodes.
pub fn valid_pair(old: &str, new: &str) -> bool {
    STORES.contains(&(old, new))
        || old.strip_prefix(OLD_APP).is_some_and(|name| {
            app_name(name.as_bytes()) && new.strip_prefix(NEW_APP) == Some(name)
        })
}

pub(crate) fn renamed_path(old: &str) -> Option<String> {
    if let Some(name) = old.strip_prefix(OLD_APP) {
        return app_name(name.as_bytes()).then(|| format!("{NEW_APP}{name}"));
    }
    STORES
        .iter()
        .find_map(|(from, to)| (*from == old).then(|| (*to).to_owned()))
}

/// The text of the link a moved store leaves at its old name (#9961): its
/// new folder, relative to the old name's parent, so a path written as text
/// in the person's own files (an agent's launcher, a gateway's unit) still
/// reaches it. The updater makes it as root in the old name's parent, which
/// only root can write. The move makes one for every moved folder and file
/// (the Lead's rule, #9961), apps' private state included; never for a unit
/// drop-in, where a link would load into the renamed unit a second time
/// through its alias.
pub(crate) fn pointer_text(old: &str, new: &str) -> Option<std::path::PathBuf> {
    if old.starts_with("etc/systemd/") {
        return None;
    }
    let old: Vec<&str> = old.split('/').collect();
    let new: Vec<&str> = new.split('/').collect();
    let parent = &old[..old.len().checked_sub(1)?];
    let common = parent.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let mut text = std::path::PathBuf::new();
    for _ in common..parent.len() {
        text.push("..");
    }
    for part in &new[common..] {
        text.push(part);
    }
    Some(text)
}

/// Whether the old name holds exactly the link the move left there: the
/// updater's own, with [`pointer_text`]. Anything else is not a pointer.
pub(crate) fn is_pointer(root: &Path, old: &str, new: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Some(text) = pointer_text(old, new) else {
        return false;
    };
    let path = root.join(old);
    fs::symlink_metadata(&path)
        .is_ok_and(|m| m.file_type().is_symlink() && m.uid() == rustix::process::geteuid().as_raw())
        && fs::read_link(&path).is_ok_and(|to| to == text)
}

/// Whether `old`, a name in the move's list, holds the move's own link to
/// its new name: the file or folder moved, and a reader of the old name
/// reads it as gone. Any other link is not this, and stays a refusal.
pub(crate) fn moved_to_new(root: &Path, old: &str) -> bool {
    renamed_path(old).is_some_and(|new| is_pointer(root, old, &new))
}

const ROBOT_PAIR: [&str; 2] = ["etc/lampOS/robot.toml", "etc/lampOS/ROBOT.md"];

/// Whether the robot profile pair in `/etc/<folder>` is one the new OS can
/// use: both regular files, and a lamp profile with every part. A pair that
/// is absent, half there, linked, unreadable or for another robot is not.
pub(crate) fn robot_pair_usable(root: &Path, folder: &str) -> bool {
    let at = |name: &str| root.join(format!("etc/{folder}/{name}"));
    ["robot.toml", "ROBOT.md"]
        .iter()
        .all(|name| fs::symlink_metadata(at(name)).is_ok_and(|m| m.is_file()))
        && pai_robot_file::RobotFile::read(&at("robot.toml")).is_ok_and(|robot| {
            robot.id == "lamp"
                && pai_robot_file::Part::ALL
                    .into_iter()
                    .all(|part| robot.has(part))
        })
}

/// Reset can be interrupted with a partially erased database. Only inspect
/// path components here, never parse records that are being retired. A
/// moved store's pointer is not an original.
pub(crate) fn remaining_originals(root: &Path) -> Result<Vec<String>, String> {
    let mut remaining = Vec::new();
    for (old, new) in candidates(root, false)? {
        if !is_pointer(root, &old, &new) && present(&root.join(&old))? {
            remaining.push(old);
        }
    }
    Ok(remaining)
}

// DynamicUser exposes a public symlink. Only copy the real private state.
// The service manager recreates the public alias after the switch.
pub(crate) fn candidates(root: &Path, renamed: bool) -> Result<Vec<(String, String)>, String> {
    // An old robot profile pair the new OS cannot use stays where it is:
    // the build writes its own (#9961, train 7.3).
    let left = !renamed && !robot_pair_usable(root, "lampOS");
    let mut pairs: Vec<_> = STORES
        .iter()
        .filter(|(old, _)| !(left && ROBOT_PAIR.contains(old)))
        .map(|&(a, b)| (a.to_owned(), b.to_owned()))
        .collect();
    let dir = root.join("var/lib/private");
    if present(&dir)? {
        let prefix = if renamed { "paiapp-" } else { "lampapp-" };
        for entry in fs::read_dir(dir).map_err(|_| BAD)? {
            let entry = entry.map_err(|_| BAD)?;
            let name = entry.file_name();
            let Some(suffix) = name.as_encoded_bytes().strip_prefix(prefix.as_bytes()) else {
                continue;
            };
            // A moved app's old name is the move's pointer, not an app.
            if !renamed
                && let Ok(name) = std::str::from_utf8(suffix)
                && is_pointer(
                    root,
                    &format!("{OLD_APP}{name}"),
                    &format!("{NEW_APP}{name}"),
                )
            {
                continue;
            }
            if !app_name(suffix) || !entry.file_type().map_err(|_| BAD)?.is_dir() {
                return Err(BAD.into());
            }
            let name = std::str::from_utf8(suffix).map_err(|_| BAD)?;
            pairs.push((format!("{OLD_APP}{name}"), format!("{NEW_APP}{name}")));
        }
    }
    Ok(pairs)
}

// No Debug or serialization of the inventory or key. The plan lives only
// while the old writers are fenced.
#[derive(PartialEq, Eq)]
pub struct Plan {
    bytes: u64,
    trees: BTreeMap<String, (String, Vec<u8>)>,
    people: people::Proof,
    reminders: BTreeMap<Vec<u8>, (usize, Vec<u8>)>,
}

impl Plan {
    pub fn inspect(old_root: &Path, secret: &[u8; 32]) -> Result<Self, String> {
        Self::read(old_root, false, secret)
    }

    pub(crate) fn read(root: &Path, renamed: bool, secret: &[u8; 32]) -> Result<Self, String> {
        Self::read_with(root, renamed, secret, None, true)
    }

    /// A live check's read (`migrate --check` on a running lamp): a store
    /// whose entries keep changing ([`copy::only_live_writes`]) is read up to
    /// [`LIVE_READS`] times. One that changes on every read, and that only
    /// processes the switch's fence stops can write ([`Live::outside`]), is
    /// said in [`Live::writing`], one line, never a refusal, and has no seal
    /// in the plan returned: that plan is the check's alone. Written by
    /// anything else, it stays a refusal, saying what kind of writer. The
    /// switch never reads so: it seals every store strictly, once its
    /// writers are stopped.
    pub(crate) fn inspect_live(
        old_root: &Path,
        secret: &[u8; 32],
        live: Live<'_>,
    ) -> Result<Self, String> {
        Self::read_with(old_root, false, secret, Some(live), true)
    }

    /// Which stores are here, and the person's data counted (people and
    /// reminders), without walking any store's contents. For a move by
    /// rename in place, which cannot change a file's bytes (the owner's
    /// rule, #9961): a store's seal and size are left empty.
    pub(crate) fn layout(root: &Path, renamed: bool, secret: &[u8; 32]) -> Result<Self, String> {
        Self::read_with(root, renamed, secret, None, false)
    }

    fn read_with(
        root: &Path,
        renamed: bool,
        secret: &[u8; 32],
        mut live: Option<Live<'_>>,
        sealed: bool,
    ) -> Result<Self, String> {
        root_ok(root)?;
        let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
        let mut bytes = 0u64;
        let mut trees = BTreeMap::new();
        // Every store is read, so one check names every refusal: one line
        // each, the store by its fixed name.
        let mut refused = Vec::new();
        for (old, new) in candidates(root, renamed)? {
            let name = if renamed { &new } else { &old };
            let path = root.join(name);
            if present(&path)? && !sealed {
                trees.insert(old, (new, Vec::new()));
            } else if present(&path)? {
                // The fixed store name is safe to report. Inner paths and
                // link targets never leave copy::seal.
                let mut sealed = seal(&old, &path, &key);
                if live.is_some() {
                    let mut reads = 1;
                    while reads < LIVE_READS
                        && sealed
                            .as_ref()
                            .is_err_and(|why| copy::only_live_writes(why))
                    {
                        std::thread::sleep(LIVE_PAUSE);
                        sealed = seal(&old, &path, &key);
                        reads += 1;
                    }
                    if let (Err(why), Some(live)) = (&sealed, live.as_mut()) {
                        // A store's own shape is refused as it is; what says
                        // only that it changed while read goes by who wrote it.
                        let (changing, shape): (Vec<&str>, Vec<&str>) =
                            why.lines().partition(|line| copy::only_live_writes(line));
                        refused.extend(shape.iter().map(|line| format!("{line} in /{name}")));
                        if !changing.is_empty() {
                            match (live.outside)(&path) {
                                None => live.writing.push(format!(
                                    "live writes in /{name} on {reads} read{}; the switch seals it again after stopping writers",
                                    if reads == 1 { "" } else { "s" }
                                )),
                                Some("") => refused
                                    .extend(changing.iter().map(|line| format!("{line} in /{name}"))),
                                Some(who) => refused.extend(changing.iter().map(|line| {
                                    format!(
                                        "{line} in /{name}, written live by {who}, which the switch does not stop"
                                    )
                                })),
                            }
                        }
                        if shape.is_empty() {
                            trees.insert(old, (new, Vec::new()));
                        }
                        continue;
                    }
                }
                match sealed {
                    Ok((size, tag)) => {
                        bytes = bytes.checked_add(size).ok_or(BAD)?;
                        trees.insert(old, (new, tag.as_ref().to_vec()));
                    }
                    Err(why) => {
                        refused.extend(why.lines().map(|line| format!("{line} in /{name}")))
                    }
                }
            }
        }
        if !refused.is_empty() {
            return Err(refused.join("\n"));
        }
        let prefix = if renamed {
            "var/lib/pai-"
        } else {
            "var/lib/lampos-"
        };
        let at = |name: &str| root.join(format!("{prefix}{name}"));
        let people = people::inspect(&at("memory"), &at("eyes"), secret)?;
        let mut plan = Self {
            bytes,
            trees,
            people,
            reminders: BTreeMap::new(),
        };
        let db = at("schedule/store/schedule.sqlite3");
        if present(&db)? {
            plan.reminders(&db, &key).map_err(|_| BAD.to_owned())?;
        }
        Ok(plan)
    }

    /// Independent copy only. Budget recovery, parents and reserve separately.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// The caller prepares private parents and journals these relative pairs.
    pub fn paths(&self) -> impl Iterator<Item = (&str, &str)> {
        self.trees
            .iter()
            .map(|(old, (new, _))| (old.as_str(), new.as_str()))
    }

    pub fn duplicate(&self, old: &Path, stage: &Path, secret: &[u8; 32]) -> Result<(), String> {
        root_ok(stage)?;
        if self != &Self::inspect(old, secret)? {
            return Err(DRIFT.into());
        }
        for (_, new) in candidates(stage, true)? {
            if present(&stage.join(new))? {
                return Err("private destination occupied".into());
            }
        }
        for (_, to) in self.paths() {
            root_ok(stage.join(to).parent().ok_or(BAD)?)?;
        }
        for (from, to) in self.paths() {
            copy::store(from).duplicate(&old.join(from), &stage.join(to))?;
        }
        self.verify(old, stage, secret)
    }

    /// Both independently read trees must match the original sealed plan.
    pub fn verify(&self, old: &Path, new: &Path, secret: &[u8; 32]) -> Result<(), String> {
        if self != &Self::inspect(old, secret)? || self != &Self::read(new, true, secret)? {
            return Err(DRIFT.into());
        }
        Ok(())
    }

    fn reminders(
        &mut self,
        path: &Path,
        key: &hmac::Key,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let db = people::database(path)?;
        let mut stmt = db.prepare("SELECT singleton, snapshot FROM state")?;
        let mut rows = stmt.query([])?;
        let Some(row) = rows.next()? else {
            return Ok(());
        };
        let raw = row.get_ref(1)?.as_blob()?;
        if row.get::<_, i64>(0)? != 1 || raw.len() > 1_048_576 {
            return Err(BAD.into());
        }
        let snapshot: serde_json::Value = serde_json::from_slice(raw)?;
        if rows.next()?.is_some() || !snapshot["items"].is_array() {
            return Err(BAD.into());
        }
        // Hash the complete stored item, including unknown fields. The tree
        // seal also binds the exact raw bytes, receipt and counters.
        for group in ["items", "said", "dropped_late"] {
            let Some(items) = snapshot.get(group) else {
                continue;
            };
            for item in items.as_array().ok_or(BAD)? {
                let person = item.get("person").filter(|v| !v.is_null());
                let bucket = serde_json::to_vec(&("schedule", group, person))?;
                let id = hmac::sign(key, &bucket).as_ref().to_vec();
                let (count, digest) = self.reminders.entry(id).or_default();
                let record = serde_json::to_vec(&("item", &bucket, *count, &digest, item))?;
                *digest = hmac::sign(key, &record).as_ref().to_vec();
                *count += 1;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::fs::symlink, path::PathBuf};

    const KEY: &[u8; 32] = &[4; 32];
    fn roots() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let old = root.join("old");
        let new = root.join("stage");
        fs::create_dir(&old).unwrap();
        fs::create_dir(&new).unwrap();
        (temp, old, new)
    }
    fn put(path: &Path, data: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }
    fn prepare(plan: &Plan, new: &Path) {
        for (_, to) in plan.paths() {
            fs::create_dir_all(new.join(to).parent().unwrap()).unwrap();
        }
    }

    #[test]
    fn recovery_requires_exact_relative_pairs_even_before_copying() {
        for &(old, new) in STORES {
            assert!(valid_pair(old, new));
            assert!(!valid_pair(new, old));
            assert!(!valid_pair(&format!("/{old}"), new));
            assert!(!valid_pair(old, &format!("{new}/.")));
        }
        for (old, new) in [
            ("var/lib/lampos-memory", "var/lib/pai-eyes"),
            ("var/lib/lampos-update", "var/lib/pai-update"),
            ("var/lib/lampos-setup", "var/lib/pai-setup"),
            (
                "etc/lampOS/setup/auto-update-off",
                "etc/pai/setup/auto-update-off",
            ),
            ("var/lib/lampapp-x", "var/lib/paiapp-x"),
            ("var/lib/private/lampapp-x", "var/lib/private/paiapp-y"),
        ] {
            assert!(!valid_pair(old, new));
        }
        for name in ["a", "a-2", "abcdefghijklmnopqrstuvwx"] {
            assert!(valid_pair(
                &format!("{OLD_APP}{name}"),
                &format!("{NEW_APP}{name}")
            ));
        }
        for name in [
            "",
            "-a",
            "1a",
            "A",
            "a_b",
            "a/../b",
            "a/",
            "a\\b",
            "a\0b",
            "é",
            "abcdefghijklmnopqrstuvwxy",
        ] {
            assert!(!valid_pair(
                &format!("{OLD_APP}{name}"),
                &format!("{NEW_APP}{name}")
            ));
        }
    }

    #[test]
    fn every_root_round_trips_once_without_updater_or_public_aliases() {
        let (_tmp, old, new) = roots();
        for &(from, to) in STORES {
            for &(other, target) in STORES {
                if from != other {
                    assert!(!Path::new(from).starts_with(other));
                    assert!(!Path::new(to).starts_with(target));
                }
            }
            fs::create_dir_all(old.join(from)).unwrap();
        }
        // The robot profile pair is two files, and moves only as a lamp's
        // whole profile: an unusable pair is left where it is (#9961).
        for (name, text) in [
            (
                "robot.toml",
                include_str!("../tests/fixtures/21233/robot.toml.fixture"),
            ),
            (
                "ROBOT.md",
                include_str!("../../../deploy/robots/lamp/ROBOT.md"),
            ),
        ] {
            let at = old.join("etc/lampOS").join(name);
            fs::remove_dir(&at).unwrap();
            fs::write(at, text).unwrap();
        }
        for path in [
            "var/lib/lampos-update/state.json",
            "etc/lampOS/update/key.pub",
            "etc/lampOS/setup/auto-update-off",
            "var/lib/lampos-setup/reset.json",
        ] {
            put(&old.join(path), b"unchanged");
        }
        put(
            &old.join("var/lib/private/lampapp-clock/.secret"),
            b"hidden",
        );
        symlink("private/lampapp-clock", old.join("var/lib/lampapp-clock")).unwrap();
        let plan = Plan::inspect(&old, KEY).unwrap();
        assert_eq!(plan.paths().count(), STORES.len() + 1);
        assert!(plan.paths().all(|(a, b)| valid_pair(a, b)));
        assert!(plan.bytes() > 0);
        prepare(&plan, &new);
        plan.duplicate(&old, &new, KEY).unwrap();
        assert!(new.join("var/lib/private/paiapp-clock/.secret").exists());
        assert!(!new.join("var/lib/pai-update").exists());
        assert!(!new.join("etc/pai/setup/auto-update-off").exists());
        assert!(!new.join("var/lib/pai-setup/reset.json").exists());
        fs::remove_dir(new.join("var/lib/pai-cloud")).unwrap();
        assert!(plan.verify(&old, &new, KEY).is_err());
    }

    #[test]
    fn changed_both_sides_and_unplanned_additions_are_detected() {
        let (_tmp, old, new) = roots();
        let source = old.join("etc/lampOS/person/name");
        let target = new.join("etc/pai/person/name");
        put(&source, b"one");
        let plan = Plan::inspect(&old, KEY).unwrap();
        prepare(&plan, &new);
        plan.duplicate(&old, &new, KEY).unwrap();
        put(&target, b"two");
        assert_eq!(fs::read(&source).unwrap(), b"one");
        put(&source, b"two");
        assert!(plan.verify(&old, &new, KEY).is_err());
        put(&old.join("var/lib/lampos-services/new"), b"new");
        assert!(plan.duplicate(&old, &new, KEY).is_err());
    }

    #[test]
    fn a_live_read_says_a_store_always_written_and_settles_one_written_once() {
        let (_tmp, old, _) = roots();
        put(&old.join("var/lib/lampos-hermes/state.db"), b"agent");
        put(&old.join("var/lib/lampos-tasks/store/kept"), b"task");
        let writing = |reads: usize| {
            WRITING.with(|w| *w.borrow_mut() = vec![("var/lib/lampos-hermes", reads)]);
        };
        let fenced = |_: &Path| None;
        let live = |said: &mut Vec<String>, outside: &dyn Fn(&Path) -> Option<&'static str>| {
            Plan::inspect_live(
                &old,
                &[3; 32],
                Live {
                    writing: said,
                    outside,
                },
            )
        };
        // Written on every read, only by what the fence stops: said once,
        // never refused, no seal.
        writing(LIVE_READS);
        let mut said = Vec::new();
        let plan = live(&mut said, &fenced).unwrap();
        assert_eq!(
            said,
            [
                "live writes in /var/lib/lampos-hermes on 3 reads; the switch seals it again after stopping writers"
            ]
        );
        assert!(plan.trees["var/lib/lampos-hermes"].1.is_empty());
        assert!(!plan.trees["var/lib/lampos-tasks"].1.is_empty());
        // Written by a process the fence leaves running: still a refusal,
        // with the kind of writer, never a promise.
        writing(LIVE_READS);
        let mut said = Vec::new();
        let manager = |_: &Path| Some("the user manager");
        assert_eq!(
            live(&mut said, &manager).err().as_deref(),
            Some(
                "cannot seal private store (entry changed, Other) in /var/lib/lampos-hermes, written live by the user manager, which the switch does not stop"
            )
        );
        assert!(said.is_empty());
        // A snapshot that changes is refused as it is.
        writing(LIVE_READS);
        let snapshot = |_: &Path| Some("");
        assert_eq!(
            live(&mut Vec::new(), &snapshot).err().as_deref(),
            Some("cannot seal private store (entry changed, Other) in /var/lib/lampos-hermes")
        );
        // Written once: the next read seals it, as the switch would, and
        // who writes is never asked.
        writing(1);
        let mut said = Vec::new();
        let settled = live(&mut said, &manager).unwrap();
        assert!(said.is_empty(), "{said:?}");
        let strict = Plan::inspect(&old, &[3; 32]).unwrap();
        assert_eq!(
            settled.trees["var/lib/lampos-hermes"],
            strict.trees["var/lib/lampos-hermes"]
        );
        // The switch's own read stays strict: one change is a refusal.
        writing(1);
        assert_eq!(
            Plan::inspect(&old, &[3; 32]).err().as_deref(),
            Some("cannot seal private store (entry changed, Other) in /var/lib/lampos-hermes")
        );
        // A store's own shape is refused live too, on its first read: here
        // folders deeper than the walk goes (a link into the old OS is left
        // out by the owner's rule, #9961, never refused).
        writing(0);
        let mut deep = old.join("var/lib/lampos-hermes/x");
        for _ in 0..130 {
            deep.push("d");
        }
        fs::create_dir_all(&deep).unwrap();
        let mut said = Vec::new();
        let refused = live(&mut said, &fenced).err();
        assert!(refused.is_some_and(|why| why.ends_with(" in /var/lib/lampos-hermes")));
        assert!(said.is_empty());
        // Both in one read: the shape is refused, never read again, and the
        // changing entry goes by who writes it.
        writing(LIVE_READS);
        let mut said = Vec::new();
        assert_eq!(
            live(&mut said, &fenced).err().as_deref(),
            Some("cannot seal private store (entry metadata, Other) in /var/lib/lampos-hermes")
        );
        assert_eq!(
            said,
            [
                "live writes in /var/lib/lampos-hermes on 1 read; the switch seals it again after stopping writers"
            ]
        );
        writing(LIVE_READS);
        assert_eq!(
            live(&mut Vec::new(), &manager).err().as_deref(),
            Some(
                "cannot seal private store (entry metadata, Other) in /var/lib/lampos-hermes\ncannot seal private store (entry changed, Other) in /var/lib/lampos-hermes, written live by the user manager, which the switch does not stop"
            )
        );
    }

    #[test]
    fn no_overwrite_or_following_missing_ancestors() {
        let (_tmp, old, new) = roots();
        put(&old.join("var/lib/lampos-cloud/rotated.json"), b"private");
        let plan = Plan::inspect(&old, KEY).unwrap();
        let target = new.join("var/lib/pai-cloud/rotated.json");
        put(&target, b"keep");
        assert!(plan.duplicate(&old, &new, KEY).is_err());
        assert_eq!(fs::read(target).unwrap(), b"keep");
        symlink("/missing", old.join("etc")).unwrap();
        assert!(Plan::inspect(&old, KEY).is_err());
    }

    #[test]
    fn equal_counts_cannot_hide_a_change_of_reminder_owner() {
        let (_tmp, old, new) = roots();
        let db = old.join("var/lib/lampos-schedule/store/schedule.sqlite3");
        fs::create_dir_all(db.parent().unwrap()).unwrap();
        let save = |a, b| {
            let conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS state(singleton INTEGER PRIMARY KEY, snapshot BLOB)",
            )
            .unwrap();
            let value = serde_json::json!({"items":[{"person":a,"id":1},{"person":b,"id":2},{"id":3}],"said":[{"person":"p-a"}],"dropped_late":[{"person":"p-b"}]});
            conn.execute(
                "REPLACE INTO state VALUES(1,?)",
                [serde_json::to_vec(&value).unwrap()],
            )
            .unwrap();
        };
        save("p-a", "p-b");
        let plan = Plan::inspect(&old, KEY).unwrap();
        assert_eq!(plan.reminders.len(), 5);
        prepare(&plan, &new);
        plan.duplicate(&old, &new, KEY).unwrap();
        save("p-b", "p-a");
        let other = Plan::inspect(&old, KEY).unwrap();
        assert!(
            plan.reminders.iter().all(|(id, (count, _))| {
                other.reminders.get(id).is_some_and(|(n, _)| n == count)
            })
        );
        assert_eq!(plan.reminders.len(), other.reminders.len());
        assert!(plan.reminders != other.reminders);
        assert!(plan.verify(&old, &new, KEY).is_err());
        put(&db.with_extension("sqlite3-wal"), b"unrecovered");
        assert!(Plan::inspect(&old, KEY).is_err());
    }
}
