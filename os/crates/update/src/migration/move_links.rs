//! Hermes is the one store where stock absolute links may need rewriting.
//! The transaction holds the writer fence and pins the root and normalized
//! tree seal. Conversion runs at the old name, on either side of the move.
use super::copy::{self, Store};
use rustix::fs::{self as unix, AtFlags, Gid, Uid};
use serde::{Deserialize, Serialize, de::IgnoredAny};
use std::{
    ffi::OsStr,
    fs::File,
    io,
    num::NonZeroU64,
    os::unix::ffi::OsStrExt,
    path::{Component, Path, PathBuf},
};

const BAD: &str = "cannot verify a Hermes link conversion";
const OLD: &str = "var/lib/lampos-hermes";
const NEW: &str = "var/lib/pai-hermes";

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Links {
    entries: Vec<Entry>,
}
impl std::fmt::Debug for Links {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Links")
            .field("count", &self.entries.len())
            .finish()
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Entry {
    path: Vec<u8>,
    original: Vec<u8>,
    relative: Vec<u8>,
}

fn bytes(p: &Path) -> Vec<u8> {
    p.as_os_str().as_bytes().to_vec()
}

fn text(dir: &File, name: &OsStr) -> io::Result<Vec<u8>> {
    Ok(unix::readlinkat(dir, name, Vec::new())?.into_bytes())
}

impl Entry {
    fn path(&self) -> Result<&Path, String> {
        let path = Path::new(OsStr::from_bytes(&self.path));
        if self.path.is_empty() || !path.components().all(|p| matches!(p, Component::Normal(_))) {
            return Err(BAD.into());
        }
        let original = Path::new(OsStr::from_bytes(&self.original));
        let suffix = original
            .strip_prefix("/var/lib/lampos-hermes")
            .map_err(|_| BAD)?;
        let mut rel = PathBuf::new();
        for _ in path.parent().ok_or(BAD)?.components() {
            rel.push("..");
        }
        rel.push(suffix);
        if rel.as_os_str().is_empty() {
            rel.push(".");
        }
        if bytes(&rel) != self.relative {
            return Err(BAD.into());
        }
        Ok(path)
    }
    fn desired(&self, forward: bool) -> &[u8] {
        if forward {
            &self.relative
        } else {
            &self.original
        }
    }
    fn temp(&self) -> String {
        format!(".pai-link-{}", crate::manifest::sha256_hex(&self.path))
    }
    fn edit(
        &self,
        root: &Path,
        forward: bool,
        cut: &mut impl FnMut(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        let path = root.join(self.path()?);
        let (dir, name) = copy::location(&path).map_err(|_| BAD)?;
        let tmp = self.temp();
        let tmp = OsStr::new(&tmp);
        let wanted = self.desired(forward);
        let prior = self.desired(!forward);
        let current = text(&dir, name).map_err(|_| BAD)?;
        let staged = match text(&dir, tmp) {
            Ok(target) if target == wanted || target == prior => Some(target),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            _ => return Err(BAD.into()),
        };
        if current == wanted {
            // A forward attempt can be abandoned after making its temp.
            if let Some(old) = staged {
                if old != prior {
                    return Err(BAD.into());
                }
                unix::unlinkat(&dir, tmp, AtFlags::empty()).map_err(|_| BAD)?;
            }
            return dir.sync_all().map_err(|_| BAD.into());
        }
        if current != prior {
            return Err(BAD.into());
        }
        let meta = unix::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW).map_err(|_| BAD)?;
        if meta.st_nlink != 1 {
            return Err(BAD.into());
        }
        match staged {
            None => {
                unix::symlinkat(OsStr::from_bytes(wanted), &dir, tmp).map_err(|_| BAD)?;
                cut("link-created")?;
            }
            Some(target) if target == wanted => (),
            Some(_) => return Err(BAD.into()),
        }
        unix::chownat(
            &dir,
            tmp,
            Some(Uid::from_raw(meta.st_uid)),
            Some(Gid::from_raw(meta.st_gid)),
            AtFlags::SYMLINK_NOFOLLOW,
        )
        .map_err(|_| BAD)?;
        #[cfg(target_os = "linux")]
        if copy::links::link_label(&dir, name).map_err(|_| BAD)?
            != copy::links::link_label(&dir, tmp).map_err(|_| BAD)?
        {
            return Err(BAD.into());
        }
        dir.sync_all().map_err(|_| BAD)?;
        cut("link-before-rename")?;
        unix::renameat(&dir, tmp, &dir, name).map_err(|_| BAD)?;
        cut("link-after-rename")?;
        dir.sync_all().map_err(|_| BAD)?;
        cut("link-synced")
    }
}

impl Links {
    pub fn plan(old: &Path) -> Result<Self, String> {
        if !old.ends_with(OLD) {
            return Err(BAD.into());
        }
        let mut entries = Vec::new();
        for (path, relative) in Store::Hermes.link_targets(old).map_err(|_| BAD)? {
            let full = old.join(&path);
            let (dir, name) = copy::location(&full).map_err(|_| BAD)?;
            let original = text(&dir, name).map_err(|_| BAD)?;
            if original.starts_with(b"/") {
                entries.push(Entry {
                    path: bytes(&path),
                    original,
                    relative: bytes(&relative),
                });
            }
        }
        let out = Self { entries };
        out.verify(old, false)?;
        Ok(out)
    }

    /// Forget vanished links and leave new or edited relative links alone.
    pub fn current(&self, new: &Path) -> Result<Self, String> {
        if !new.ends_with(NEW) {
            return Err(BAD.into());
        }
        let live = Store::Hermes.link_targets(new).map_err(|_| BAD)?;
        let mut entries = Vec::new();
        for entry in &self.entries {
            if live
                .get(entry.path()?)
                .is_some_and(|p| bytes(p) == entry.relative)
            {
                entries.push(entry.clone());
            }
        }
        let out = Self { entries };
        out.verify(new, true)?;
        Ok(out)
    }

    pub fn apply(
        &self,
        old: &Path,
        forward: bool,
        cut: &mut impl FnMut(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        if !old.ends_with(OLD) {
            return Err(BAD.into());
        }
        // Includes a possible pending sibling from a cut. Check the entire
        // graph for escaping links before changing even the first entry.
        Store::Hermes.capacity(old)?;
        for e in &self.entries {
            e.edit(old, forward, cut)?;
        }
        self.verify(old, forward)
    }

    pub fn verify(&self, root: &Path, forward: bool) -> Result<(), String> {
        if !(root.ends_with(OLD) || forward && root.ends_with(NEW)) {
            return Err(BAD.into());
        }
        let all = Store::Hermes.link_targets(root).map_err(|_| BAD)?;
        for e in &self.entries {
            let path = e.path()?;
            let full = root.join(path);
            let (dir, name) = copy::location(&full).map_err(|_| BAD)?;
            if !all.contains_key(path)
                || text(&dir, name).map_err(|_| BAD)? != e.desired(forward)
                || !matches!(
                    unix::statat(&dir, e.temp(), AtFlags::SYMLINK_NOFOLLOW),
                    Err(rustix::io::Errno::NOENT)
                )
            {
                return Err(BAD.into());
            }
        }
        if forward && root.ends_with(OLD) {
            for path in all.keys() {
                let full = root.join(path);
                let (dir, name) = copy::location(&full).map_err(|_| BAD)?;
                if text(&dir, name).map_err(|_| BAD)?.starts_with(b"/") {
                    return Err(BAD.into());
                }
            }
        }
        Ok(())
    }
}

// Both released engines decode State directly. Never round-trip a snapshot
// through Value: doing so silently accepts duplicate state or audit fields.
// The engines keep unrecognized rows and may drop a future retry receipt.
#[derive(Deserialize)]
struct Schedule {
    schema: u32,
    store_id: String,
    #[serde(rename = "revision")]
    _revision: u64,
    next_id: NonZeroU64,
    items: Vec<serde_json::Value>,
    #[serde(rename = "said")]
    _said: Option<Vec<IgnoredAny>>,
    #[serde(rename = "dropped_late")]
    _dropped_late: Option<Vec<IgnoredAny>>,
    #[serde(rename = "last_receipt")]
    _last_receipt: Option<IgnoredAny>,
}

#[derive(Deserialize)]
struct Tasks {
    schema: u32,
    store_id: String,
    session_id: String,
    revision: u64,
    #[serde(rename = "next_task_id")]
    _next_task_id: NonZeroU64,
    #[serde(rename = "next_read_id")]
    _next_read_id: NonZeroU64,
    #[serde(rename = "next_observation_id")]
    _next_observation_id: NonZeroU64,
    #[serde(rename = "next_claim_id")]
    _next_claim_id: NonZeroU64,
    saved_at: Audit,
    tasks: Vec<IgnoredAny>,
    #[serde(rename = "last_receipt")]
    _last_receipt: Option<IgnoredAny>,
}

#[derive(Deserialize)]
struct Audit {
    boot_id: String,
    session_id: String,
    #[serde(rename = "monotonic_ms")]
    _monotonic_ms: u64,
    revision: u64,
}

fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn schedule_snapshot(raw: &[u8]) -> bool {
    serde_json::from_slice::<Schedule>(raw).is_ok_and(|s| {
        (1..=2).contains(&s.schema)
            && valid_id(&s.store_id)
            && s.items.len() <= 128
            && s.items.iter().all(|item| {
                item["id"]
                    .as_u64()
                    .is_none_or(|id| (1..s.next_id.get()).contains(&id))
            })
    })
}

fn tasks_snapshot(raw: &[u8]) -> bool {
    serde_json::from_slice::<Tasks>(raw).is_ok_and(|s| {
        (1..=9).contains(&s.schema)
            && valid_id(&s.store_id)
            && valid_id(&s.session_id)
            && s.tasks.len() <= 16
            && s.saved_at.revision == s.revision
            && s.saved_at.session_id == s.session_id
            && (1..=128).contains(&s.saved_at.boot_id.len())
            && s.saved_at
                .boot_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
    })
}

/// After the current inventory matches on the legacy side and while all
/// writers are still fenced. A higher version would be set aside as empty
/// by the old services. Never open a service for repair from the updater.
pub fn verify_readers(root: &Path) -> Result<(), String> {
    // Days (user_version <= 1) and gallery (version 1) are checked by the
    // same read-only parser used to compute the per-person receipts.
    let memory = super::rooted(root, "var/lib/lampos-memory")?;
    let eyes = super::rooted(root, "var/lib/lampos-eyes")?;
    super::people::inspect(&memory, &eyes, &[0; 32])?;
    verify_snapshot(root, "var/lib/lampos-schedule")?;
    verify_snapshot(root, "var/lib/lampos-tasks")
}

pub(super) fn verify_snapshot(root: &Path, kind: &str) -> Result<(), String> {
    const ERROR: &str = "unsupported legacy store format";
    for (name, accepts, limit) in [
        (
            "var/lib/lampos-schedule/store/schedule.sqlite3",
            schedule_snapshot as fn(&[u8]) -> bool,
            1_048_576,
        ),
        (
            "var/lib/lampos-tasks/store/tasks.sqlite3",
            tasks_snapshot,
            8_388_608,
        ),
    ] {
        if !Path::new(name).starts_with(kind) {
            continue;
        }
        let path = root.join(name);
        let mut folder = root.to_owned();
        for part in Path::new(name).parent().ok_or(ERROR)? {
            folder.push(part);
            match folder.symlink_metadata() {
                Ok(meta) if meta.is_dir() => (),
                Err(err) if err.kind() == io::ErrorKind::NotFound => break,
                _ => return Err(ERROR.into()),
            }
        }
        if super::id(&path)?.is_none() {
            continue;
        }
        let db = super::people::database(&path).map_err(|_| ERROR)?;
        if db
            .query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
            .map_err(|_| ERROR)?
            != 1
        {
            return Err(ERROR.into());
        }
        let mut stmt = db
            .prepare("SELECT singleton,snapshot FROM state")
            .map_err(|_| ERROR)?;
        let mut rows = stmt.query([]).map_err(|_| ERROR)?;
        if let Some(row) = rows.next().map_err(|_| ERROR)? {
            let raw = row
                .get_ref(1)
                .map_err(|_| ERROR)?
                .as_blob()
                .map_err(|_| ERROR)?;
            if raw.len() > limit || row.get::<_, u64>(0).map_err(|_| ERROR)? != 1 {
                return Err(ERROR.into());
            }
            if !accepts(raw) || rows.next().map_err(|_| ERROR)?.is_some() {
                return Err(ERROR.into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "snapshot_cases.rs"]
mod snapshot_cases;

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let old = root.join(OLD);
        fs::create_dir_all(old.join("bin")).unwrap();
        fs::write(old.join("pkg"), b"one").unwrap();
        symlink("/var/lib/lampos-hermes/pkg", old.join("bin/tool")).unwrap();
        symlink("bin/tool", old.join("alias")).unwrap();
        (temp, old, root.join(NEW))
    }
    #[test]
    fn each_link_cut_replays_in_either_direction_and_preserves_the_seal() {
        for point in [
            "link-created",
            "link-before-rename",
            "link-after-rename",
            "link-synced",
        ] {
            for forward in [true, false] {
                for resume in [true, false] {
                    let (_tmp, old, new) = fixture();
                    let seal = Store::Hermes.receipt(&old, &[1; 32]).unwrap();
                    let links = Links::plan(&old).unwrap();
                    let saved = serde_json::to_vec(&links).unwrap();
                    if !forward {
                        links.apply(&old, true, &mut |_| Ok(())).unwrap();
                    }
                    assert_eq!(
                        links
                            .apply(&old, forward, &mut |p| if p == point {
                                Err("cut".into())
                            } else {
                                Ok(())
                            })
                            .unwrap_err(),
                        "cut"
                    );
                    let recovered: Links = serde_json::from_slice(&saved).unwrap();
                    for _ in 0..2 {
                        recovered.apply(&old, resume, &mut |_| Ok(())).unwrap();
                    }
                    assert_eq!(Store::Hermes.receipt(&old, &[1; 32]).unwrap(), seal);
                    if resume {
                        fs::rename(&old, &new).unwrap();
                        recovered.verify(&new, true).unwrap();
                        assert_eq!(Store::Hermes.receipt(&new, &[1; 32]).unwrap(), seal);
                        assert_eq!(fs::read(new.join("alias")).unwrap(), b"one");
                    } else {
                        assert_eq!(
                            fs::read_link(old.join("bin/tool")).unwrap(),
                            Path::new("/var/lib/lampos-hermes/pkg")
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn undo_keeps_changed_and_deleted_links_and_new_content() {
        let (_tmp, old, new) = fixture();
        symlink("/var/lib/lampos-hermes/pkg", old.join("deleted")).unwrap();
        symlink("/var/lib/lampos-hermes/pkg", old.join("untouched")).unwrap();
        let links = Links::plan(&old).unwrap();
        links.apply(&old, true, &mut |_| Ok(())).unwrap();
        fs::rename(&old, &new).unwrap();
        fs::remove_file(new.join("deleted")).unwrap();
        fs::remove_file(new.join("bin/tool")).unwrap();
        fs::write(new.join("extra"), b"two").unwrap();
        symlink("../extra", new.join("bin/tool")).unwrap();
        let back = links.current(&new).unwrap();
        assert_eq!(back.entries.len(), 1);
        let seal = Store::Hermes.receipt(&new, &[9; 32]).unwrap();
        fs::rename(&new, &old).unwrap();
        back.apply(&old, false, &mut |_| Ok(())).unwrap();
        assert!(old.join("deleted").symlink_metadata().is_err());
        assert_eq!(fs::read(old.join("alias")).unwrap(), b"two");
        assert_eq!(Store::Hermes.receipt(&old, &[9; 32]).unwrap(), seal);
    }
    #[test]
    fn no_escape_or_replacement_of_an_unrelated_sibling() {
        let (_tmp, old, _) = fixture();
        let links = Links::plan(&old).unwrap();
        let slot = old.join("bin").join(links.entries[0].temp());
        fs::write(&slot, b"other").unwrap();
        assert!(links.apply(&old, true, &mut |_| Ok(())).is_err());
        assert_eq!(fs::read(&slot).unwrap(), b"other");
        fs::remove_file(&slot).unwrap();
        symlink("/elsewhere", old.join("bad")).unwrap();
        assert!(Links::plan(&old).is_err());
        fs::remove_file(old.join("bad")).unwrap();
        fs::rename(old.join("bin"), old.join("moved")).unwrap();
        symlink("moved", old.join("bin")).unwrap();
        assert!(links.apply(&old, true, &mut |_| Ok(())).is_err());
    }
    #[test]
    fn guard_matches_released_snapshot_cases_without_repair() {
        let (tmp, _, _) = fixture();
        let root = tmp.path().canonicalize().unwrap();
        verify_readers(&root).unwrap();
        for part in ["schedule", "tasks"] {
            let dir = root.join(format!("var/lib/lampos-{part}/store"));
            fs::create_dir_all(&dir).unwrap();
            let path = dir.join(format!("{part}.sqlite3"));
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute_batch("PRAGMA user_version=1; CREATE TABLE state(singleton INTEGER PRIMARY KEY,snapshot BLOB);").unwrap();
            for (case, raw, accepted) in snapshot_cases::cases(part) {
                db.execute("REPLACE INTO state VALUES (1,?)", [raw.as_bytes()])
                    .unwrap();
                let before = fs::read(&path).unwrap();
                assert_eq!(verify_readers(&root).is_ok(), accepted, "{part} {case}");
                assert_eq!(fs::read(&path).unwrap(), before);
            }
            db.execute_batch("PRAGMA user_version=2;").unwrap();
            assert!(verify_readers(&root).is_err());
            db.execute_batch("PRAGMA user_version=1;").unwrap();
        }
    }
}
