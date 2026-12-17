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

/// Reset can be interrupted with a partially erased database. Only inspect
/// path components here, never parse records that are being retired.
pub(crate) fn remaining_originals(root: &Path) -> Result<Vec<String>, String> {
    let mut remaining = Vec::new();
    for (old, _) in candidates(root, false)? {
        if present(&root.join(&old))? {
            remaining.push(old);
        }
    }
    Ok(remaining)
}

// DynamicUser exposes a public symlink. Only copy the real private state.
// The service manager recreates the public alias after the switch.
pub(crate) fn candidates(root: &Path, renamed: bool) -> Result<Vec<(String, String)>, String> {
    let mut pairs: Vec<_> = STORES
        .iter()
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
            if present(&path)? {
                // The fixed store name is safe to report. Inner paths and
                // link targets never leave copy::seal.
                match copy::store(&old).seal(&path, &key) {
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
