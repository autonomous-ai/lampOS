//! How often skills run, by where each came from, for `lamp-cloud`'s opt-in
//! health report (`docs/cloud.md`, "Skills, counted"; the owner's ask on
//! #4710, 3 Nov). Numbers only: a run is counted against its skill's
//! [`Source`], a made skill's by its [`Maker`] as its card says it, and a
//! Store package's by its SHA-256 (the id the Store's catalogue names it
//! by), never its name, words or files.
//!
//! A run is counted where it starts (`main.rs`'s `start`), on an atomic in
//! memory: no lock and no file on a run's way. A thread of its own adds what
//! was counted to [`RUNS_FILE`] in the part's `--state-dir` at most every
//! [`FLUSH_EVERY`], so a restart loses at most that much. The file is
//! running totals; `lamp-cloud`, the same user, reads it when it builds a
//! report, and makes a day's counts from two readings. When the person
//! says no to reports, the manage helper deletes it ([`forget`], asked by
//! `lamp-cloud`): the count begins again from nothing.
//!
//! Both writers hold [`LOCK`], a file of its own in the folder, never the
//! folder itself: the daily journal (`daily::Journal`, `daily.json` in the
//! same folder) holds the folder's lock for as long as `lamp-skills` runs,
//! so a writer waiting for the folder would wait for ever.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The totals' file, in the part's `--state-dir`.
pub const RUNS_FILE: &str = "runs.json";
/// What every writer of [`RUNS_FILE`] holds across its read and write:
/// beside it, 0600, made by `lamp-skills` (its user, the folder's owner).
pub const LOCK: &str = ".runs.lock";
/// The longest a flush waits for [`LOCK`]: then what was counted is
/// counted again at the next flush. The manage helper's own wait, so no
/// writer holds it longer than the helper waits for it.
const FLUSH_LOCK_WAIT: Duration = crate::package::ASKED_LOCK_WAIT;
/// The most often what was counted is written.
pub const FLUSH_EVERY: Duration = Duration::from_secs(60);
/// The most Store packages kept by SHA-256 in the file; past
/// it the smallest totals are let go (a skill long removed, most likely).
pub const MOST_IDS: usize = 256;
/// The most bytes of [`RUNS_FILE`] read.
const MOST_BYTES: u64 = 128 * 1024;
/// The file's own version. Adding a field keeps 1.
pub const VERSION: u64 = 1;

/// Where a skill came from, as far as this part can tell: a core skill, a
/// package from the Skills Store, a skill made on this lamp (`made: here`)
/// by its [`Maker`], one a paired computer pushed, or any other installable
/// (put on from a folder or a file).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Source {
    Core,
    Store(String),
    Made(Maker),
    Pushed,
    Other,
}

/// Who asked for a skill made on this lamp, as its card's front matter
/// says it: `made_by: voice` or `made_by: app`, written when the voice
/// packs it (`lamp_voice::made_skill::Maker`), inside the package, so its
/// SHA-256 and the spoken yes cover it. A skill written in the app (`written:
/// app`) is the app's too. A card that says neither was made before the
/// maker was written on it: `Unknown`, never guessed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Maker {
    Voice,
    App,
    Unknown,
}

/// `skill`'s source, from its folder in the skills folder: its kind, who
/// pushed it, its install record ([`crate::package::installed_from`]) and
/// its card's `made: here` and maker ([`made_by`]). A SHA-256 is kept only
/// as 64 lowercase hex.
pub fn source_of(skill: &crate::Skill, folder: &Path) -> Source {
    if skill.kind == crate::SkillKind::Core {
        return Source::Core;
    }
    if skill.pushed_by.is_some() {
        return Source::Pushed;
    }
    if let Some(installed) = crate::package::installed_from(folder)
        && installed.from_store
    {
        return Source::Store(installed.sha256);
    }
    match made_by(folder) {
        Some(maker) => Source::Made(maker),
        None => Source::Other,
    }
}

impl Source {
    /// Its name on `skills/catalog` (#10709), as [`Totals`] names its counts.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Store(_) => "store",
            Self::Made(Maker::Voice) => "made_voice",
            Self::Made(Maker::App) => "made_app",
            Self::Made(Maker::Unknown) => "made_unknown",
            Self::Pushed => "pushed",
            Self::Other => "other",
        }
    }
}

/// A folder's source, loaded or not: [`source_of`] for one that loads; for
/// one that does not, the Store's by its install record, else made here by
/// its card, else other.
pub fn folder_source(folder: &Path, loaded: &Result<crate::Skill, String>) -> Source {
    match loaded {
        Ok(skill) => source_of(skill, folder),
        Err(_) => match crate::package::installed_from(folder) {
            Some(installed) if installed.from_store => Source::Store(installed.sha256),
            _ => made_by(folder).map_or(Source::Other, Source::Made),
        },
    }
}

/// A skill folder's maker, when its `SKILL.md` says `made: here` in its
/// front matter: `made_by: voice` or `made_by: app` ([`Maker`]), or
/// `written: app` (a skill written in the app); [`Maker::Unknown`] when it
/// says none of them. `None` for a skill not made here.
pub fn made_by(folder: &Path) -> Option<Maker> {
    let mut card = String::new();
    fs::File::open(folder.join("SKILL.md"))
        .and_then(|file| file.take(64 * 1024).read_to_string(&mut card))
        .ok()?;
    let (front, _) = card.strip_prefix("---\n")?.split_once("\n---")?;
    let field = |key: &str| {
        front.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            (name.trim() == key).then(|| value.trim())
        })
    };
    if field("made") != Some("here") {
        return None;
    }
    Some(match (field("made_by"), field("written")) {
        (Some("voice"), _) => Maker::Voice,
        (Some("app"), _) | (None, Some("app")) => Maker::App,
        _ => Maker::Unknown,
    })
}

/// [`RUNS_FILE`]: runs since the file began, by source, made skills by
/// their [`Maker`], and by package for the Store's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Totals {
    pub version: u64,
    pub core: u64,
    pub store: u64,
    pub made_voice: u64,
    pub made_app: u64,
    /// Made here before the maker was written on the card.
    pub made_unknown: u64,
    pub pushed: u64,
    pub other: u64,
    /// By the Store package's SHA-256.
    pub store_ids: BTreeMap<String, u64>,
}

impl Totals {
    /// `runs` more for `source`.
    pub fn add(&mut self, source: &Source, runs: u64) {
        let total = match source {
            Source::Core => &mut self.core,
            Source::Store(sha256) => {
                if crate::package::sha256_ok(sha256) {
                    let total = self.store_ids.entry(sha256.to_owned()).or_default();
                    *total = total.saturating_add(runs);
                }
                &mut self.store
            }
            Source::Made(Maker::Voice) => &mut self.made_voice,
            Source::Made(Maker::App) => &mut self.made_app,
            Source::Made(Maker::Unknown) => &mut self.made_unknown,
            Source::Pushed => &mut self.pushed,
            Source::Other => &mut self.other,
        };
        *total = total.saturating_add(runs);
    }

    /// The Store's map at most [`MOST_IDS`], the largest totals kept, and any key
    /// that is not a SHA-256 dropped.
    fn bounded(&mut self) {
        let ids = &mut self.store_ids;
        ids.retain(|id, _| crate::package::sha256_ok(id));
        if ids.len() > MOST_IDS {
            let mut by_runs: Vec<(String, u64)> = std::mem::take(ids).into_iter().collect();
            by_runs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            by_runs.truncate(MOST_IDS);
            *ids = by_runs.into_iter().collect();
        }
    }
}

/// The totals kept in `path`; empty when there is none, and none when it
/// can't be read whole.
pub fn read(path: &Path) -> Option<Totals> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Some(Totals::default()),
        Err(_) => return None,
    };
    let mut bytes = Vec::new();
    file.take(MOST_BYTES).read_to_end(&mut bytes).ok()?;
    let mut totals: Totals = serde_json::from_slice(&bytes).ok()?;
    totals.bounded();
    Some(totals)
}

/// The counts of runs not yet written, by source: one atomic each, found
/// at a skill's load and counted on at each run with no lock.
#[derive(Clone, Default)]
pub struct Counting {
    by_source: Arc<Mutex<HashMap<Source, Arc<AtomicU64>>>>,
}

impl Counting {
    /// The counter for `source`, made the first time; asked at each load,
    /// never at a run.
    pub fn counter(&self, source: Source) -> Arc<AtomicU64> {
        let mut by_source = self.by_source.lock().unwrap_or_else(|e| e.into_inner());
        by_source.entry(source).or_default().clone()
    }

    /// What was counted since the last take, each counter back to 0.
    fn take(&self) -> Vec<(Source, u64)> {
        let by_source = self.by_source.lock().unwrap_or_else(|e| e.into_inner());
        by_source
            .iter()
            .map(|(source, count)| (source.clone(), count.swap(0, Ordering::Relaxed)))
            .filter(|(_, runs)| *runs > 0)
            .collect()
    }

    /// What was counted, added to the totals in `path` and written whole
    /// beside it, then moved over it (0600). Nothing counted, nothing
    /// written; one that can't be written is counted again next time.
    pub fn flush(&self, path: &Path) -> io::Result<()> {
        let taken = self.take();
        if taken.is_empty() {
            return Ok(());
        }
        let written = (|| {
            // [`LOCK`] held across the read and the write, so a
            // [`forget`] between them is never undone.
            let folder = path.parent().unwrap_or(Path::new("."));
            let _held = held(folder, FLUSH_LOCK_WAIT, true)?.ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "the runs' lock is not there")
            })?;
            // A file that can't be read is begun again: lamp-cloud reads a
            // smaller total as a new beginning.
            let mut totals = read(path).unwrap_or_default();
            totals.version = VERSION;
            for (source, runs) in &taken {
                totals.add(source, *runs);
            }
            totals.bounded();
            let new = path.with_extension("json.new");
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&new)?;
            file.write_all(&serde_json::to_vec(&totals).map_err(io::Error::other)?)?;
            file.sync_all()?;
            fs::rename(&new, path)
        })();
        if written.is_err() {
            for (source, runs) in taken {
                self.counter(source).fetch_add(runs, Ordering::Relaxed);
            }
        }
        written
    }

    /// [`Self::flush`] into `state`'s [`RUNS_FILE`] every [`FLUSH_EVERY`],
    /// on a thread of its own, for as long as the part runs. [`LOCK`] is
    /// made here, before any flush, by the folder's owner, so the manage
    /// helper (root, which can't give a file it made away) finds it.
    pub fn keep_in(&self, state: &Path) -> io::Result<()> {
        lock_file(&state.join(LOCK), true)?;
        let counting = self.clone();
        let path: PathBuf = state.join(RUNS_FILE);
        std::thread::Builder::new()
            .name("lamp-skills-runs".into())
            .spawn(move || {
                let mut said = false;
                loop {
                    std::thread::sleep(FLUSH_EVERY);
                    match counting.flush(&path) {
                        Ok(()) => said = false,
                        Err(error) if !said => {
                            said = true;
                            eprintln!("lamp-skills: the runs counted not kept: {error}");
                        }
                        Err(_) => {}
                    }
                }
            })
            .map(|_| ())
    }
}

/// `folder`'s [`LOCK`], locked: what every writer of [`RUNS_FILE`] holds
/// across its read and write (`lamp-skills` as its user, the manage helper
/// as root), released when the file returned is dropped. Made (0600) only
/// with `make`, by `lamp-skills`; without it, one not there is `None`.
/// Another holder past `wait`: an error of kind `WouldBlock`, never a wait
/// without end.
/// [`LOCK`] at `path`, opened for its lock (made 0600 with `make`): never
/// through a link, never waiting on what is there, and only a regular file;
/// anything else is an error of kind `InvalidData`.
fn lock_file(path: &Path, make: bool) -> io::Result<fs::File> {
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(make)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)
        .map_err(|error| match error.raw_os_error() {
            Some(libc::ELOOP) | Some(libc::ENXIO) => io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: not a regular file", path.display()),
            ),
            _ => error,
        })?;
    if !lock.metadata()?.file_type().is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: not a regular file", path.display()),
        ));
    }
    Ok(lock)
}

fn held(folder: &Path, wait: Duration, make: bool) -> io::Result<Option<fs::File>> {
    let lock = match lock_file(&folder.join(LOCK), make) {
        Ok(lock) => lock,
        Err(error) if !make && error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let until = Instant::now() + wait;
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(Some(lock)),
            Err(fs::TryLockError::WouldBlock) if Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    format!(
                        "{}: held by another run for {} ms",
                        folder.join(LOCK).display(),
                        wait.as_millis()
                    ),
                ));
            }
            Err(fs::TryLockError::Error(error)) => return Err(error),
        }
    }
}

/// The person said no to reports: `state`'s [`RUNS_FILE`] deleted, under
/// [`LOCK`] waited for at most `wait` (then `WouldBlock`, nothing deleted),
/// by the manage helper (`lamp-cloud` asks it, as it cannot write
/// `lamp-skills`' state). No [`LOCK`] yet: no `lamp-skills` has begun
/// counting since this version came (it makes the lock at its start, a
/// minute before its first write), so the file is deleted without it. Runs
/// counted in the running part's memory and not yet written (at most
/// [`FLUSH_EVERY`]'s) begin the next file; none is ever sent without a
/// yes, and a yes's first reading only begins the count.
pub fn forget(state: &Path, wait: Duration) -> io::Result<()> {
    let path = state.join(RUNS_FILE);
    let _held = held(state, wait, false)?;
    match fs::remove_file(&path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("usage-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The lock is opened only as a regular file: a link in its place and a
    /// FIFO are each refused at once, with or without `make`, and nothing is
    /// made through the link.
    #[test]
    fn the_lock_is_opened_only_as_a_regular_file() {
        let dir = place("lock-kind");
        let lock = dir.join(LOCK);
        let elsewhere = dir.join("elsewhere");
        std::os::unix::fs::symlink(&elsewhere, &lock).unwrap();
        for make in [false, true] {
            assert!(held(&dir, Duration::ZERO, make).is_err());
        }
        assert!(!elsewhere.exists());
        fs::remove_file(&lock).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&lock)
                .status()
                .unwrap()
                .success()
        );
        let began = Instant::now();
        for make in [false, true] {
            assert!(held(&dir, Duration::ZERO, make).is_err());
        }
        assert!(began.elapsed() < Duration::from_secs(1));
        fs::remove_file(&lock).unwrap();
        assert!(held(&dir, Duration::ZERO, true).unwrap().is_some());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn runs_are_counted_by_source_and_added_to_the_file() {
        let dir = place("flush");
        let path = dir.join(RUNS_FILE);
        let counting = Counting::default();
        let store = "a".repeat(64);
        let core = counting.counter(Source::Core);
        let from_store = counting.counter(Source::Store(store.clone()));
        let by_app = counting.counter(Source::Made(Maker::App));
        let by_voice = counting.counter(Source::Made(Maker::Voice));
        let unknown = counting.counter(Source::Made(Maker::Unknown));
        // A key that isn't a SHA-256 counts by source only.
        let odd = counting.counter(Source::Store("Ann's skill".into()));
        for _ in 0..3 {
            core.fetch_add(1, Ordering::Relaxed);
        }
        from_store.fetch_add(2, Ordering::Relaxed);
        by_app.fetch_add(2, Ordering::Relaxed);
        by_voice.fetch_add(1, Ordering::Relaxed);
        unknown.fetch_add(5, Ordering::Relaxed);
        odd.fetch_add(1, Ordering::Relaxed);
        counting.flush(&path).unwrap();
        from_store.fetch_add(1, Ordering::Relaxed);
        counting.flush(&path).unwrap();
        let totals = read(&path).unwrap();
        assert_eq!(
            (
                totals.core,
                totals.store,
                totals.made_app,
                totals.made_voice,
                totals.made_unknown
            ),
            (3, 4, 2, 1, 5),
            "{totals:?}"
        );
        assert_eq!(totals.store_ids, BTreeMap::from([(store, 3)]));
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("Ann"), "{text}");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        // Nothing counted: nothing written.
        fs::remove_file(&path).unwrap();
        counting.flush(&path).unwrap();
        assert!(!path.exists());
    }

    /// A no deletes the totals; the next runs begin a new file, and a
    /// folder with none is forgotten already.
    #[test]
    fn a_no_forgets_the_totals() {
        let dir = place("forget");
        let path = dir.join(RUNS_FILE);
        let counting = Counting::default();
        counting
            .counter(Source::Core)
            .fetch_add(7, Ordering::Relaxed);
        counting.flush(&path).unwrap();
        assert_eq!(read(&path).unwrap().core, 7);
        forget(&dir, Duration::from_secs(1)).unwrap();
        assert!(!path.exists());
        forget(&dir, Duration::from_secs(1)).unwrap();
        counting
            .counter(Source::Core)
            .fetch_add(1, Ordering::Relaxed);
        counting.flush(&path).unwrap();
        assert_eq!(read(&path).unwrap().core, 1);
    }

    /// The daily journal holds the state folder's own lock for as long as
    /// `lamp-skills` runs: a flush and a no still go through at once, and
    /// the no deletes the totals (the manage helper killed at 60 s, its
    /// socket filled by `lamp-cloud`'s asks every 10 s, before).
    #[test]
    fn the_daily_journal_holding_the_folder_never_holds_up_a_flush_or_a_no() {
        use std::os::unix::fs::PermissionsExt;
        let dir = place("journal");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.join(RUNS_FILE);
        let counting = Counting::default();
        counting
            .counter(Source::Core)
            .fetch_add(3, Ordering::Relaxed);
        let journal = crate::daily::Journal::open(dir.join("daily.json")).unwrap();
        let (told, heard) = std::sync::mpsc::channel();
        let (place, file) = (dir.clone(), path.clone());
        std::thread::spawn(move || {
            let flushed = counting.flush(&file).map(|()| read(&file).map(|t| t.core));
            let _ = told.send((flushed, forget(&place, crate::package::ASKED_LOCK_WAIT)));
        });
        let (flushed, forgot) = heard
            .recv_timeout(Duration::from_secs(6))
            .expect("a flush and a no wait for the journal's folder lock");
        assert_eq!(flushed.unwrap(), Some(3));
        forgot.unwrap();
        assert!(!path.exists());
        drop(journal);
    }

    /// Another holder of [`LOCK`] past the wait: the no is refused,
    /// `WouldBlock`, in time, with nothing deleted; given back, it goes on.
    #[test]
    fn a_no_waits_for_the_runs_lock_only_so_long() {
        let dir = place("held");
        let path = dir.join(RUNS_FILE);
        fs::write(&path, r#"{"version":1,"core":4}"#).unwrap();
        let other = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join(".runs.lock"))
            .unwrap();
        other.try_lock().unwrap();
        let (told, heard) = std::sync::mpsc::channel();
        let place = dir.clone();
        std::thread::spawn(move || {
            let _ = told.send(forget(&place, Duration::from_millis(300)));
        });
        let forgot = heard
            .recv_timeout(Duration::from_secs(6))
            .expect("a no waits without end for the runs' lock");
        assert_eq!(forgot.unwrap_err().kind(), io::ErrorKind::WouldBlock);
        assert!(path.exists());
        drop(other);
        forget(&dir, Duration::from_secs(1)).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn a_file_that_cant_be_read_is_begun_again_and_ids_are_bounded() {
        let dir = place("bounded");
        let path = dir.join(RUNS_FILE);
        fs::write(&path, "not json").unwrap();
        assert_eq!(read(&path), None);
        let counting = Counting::default();
        for n in 0..(MOST_IDS + 10) {
            counting
                .counter(Source::Store(format!("{n:064x}")))
                .fetch_add(n as u64 + 1, Ordering::Relaxed);
        }
        counting.flush(&path).unwrap();
        let totals = read(&path).unwrap();
        assert_eq!(totals.store_ids.len(), MOST_IDS);
        assert!(!totals.store_ids.contains_key(&format!("{:064x}", 0)));
        assert_eq!(read(&dir.join("none.json")), Some(Totals::default()));
    }

    /// The maker is read from the card's front matter only; a card made
    /// before the maker was written on it is `Unknown`, never guessed.
    #[test]
    fn the_maker_is_read_from_the_front_matter_only() {
        let dir = place("made");
        let card = |front: &str| {
            fs::write(
                dir.join("SKILL.md"),
                format!("---\nname: a\n{front}---\n# A\n"),
            )
            .unwrap();
            made_by(&dir)
        };
        assert_eq!(card("made: here\nmade_by: app\n"), Some(Maker::App));
        assert_eq!(card("made: here\nmade_by: voice\n"), Some(Maker::Voice));
        // A skill written in the app (`written: app`) is the app's.
        assert_eq!(card("made: here\nwritten: app\n"), Some(Maker::App));
        assert_eq!(card("made: here\n"), Some(Maker::Unknown));
        assert_eq!(card("made: here\nmade_by: Ann\n"), Some(Maker::Unknown));
        assert_eq!(card("made_by: app\n"), None);
        assert_eq!(card("made: elsewhere\nmade_by: app\n"), None);
        fs::write(dir.join("SKILL.md"), "---\nname: a\n---\nmade: here\n").unwrap();
        assert_eq!(made_by(&dir), None);
    }
}
