//! Private, bounded, immutable day bundles. Backend owns delivery state;
//! reading a file here is never an acknowledgment or permission to delete it.
use crate::{
    measurements::{self, Bundle, MAX_FILE},
    schedule::Day,
};
use rustix::fs::{self as unix, AtFlags, FlockOperation, Mode, OFlags, RenameFlags};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    path::Path,
};

fn bad(why: &'static str) -> io::Error {
    io::Error::other(why)
}
fn flags() -> OFlags {
    OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK
}

fn directory(parent: &File, name: &str) -> io::Result<File> {
    let file: File = unix::openat(parent, name, flags() | OFlags::DIRECTORY, Mode::empty())?.into();
    if file.metadata()?.mode() & 0o077 != 0 {
        return Err(bad("scorecard directory is not private"));
    }
    Ok(file)
}

fn mkdir(parent: &File, name: &str) -> io::Result<File> {
    match unix::mkdirat(parent, name, Mode::from_bits_truncate(0o700)) {
        Ok(()) | Err(rustix::io::Errno::EXIST) => directory(parent, name),
        Err(error) => Err(error.into()),
    }
}

pub fn read_private(path: &Path, most: usize) -> io::Result<Vec<u8>> {
    let file: File = unix::open(path, flags(), Mode::empty())?.into();
    read(file, most)
}

/// Backend's credential-free hardware identity has a separate pinned mode:
/// service-owned 0644 (lampos:lampos in the product). It is never treated as
/// private account configuration.
pub fn read_identity(path: &Path) -> io::Result<Vec<u8>> {
    let mut file: File = unix::open(path, flags(), Mode::empty())?.into();
    let before = file.metadata()?;
    if !before.is_file()
        || before.len() > 1024
        || before.mode() & 0o7777 != 0o644
        || before.uid() != rustix::process::geteuid().as_raw()
        || before.gid() != rustix::process::getegid().as_raw()
        || before.nlink() != 1
    {
        return Err(bad("scorecard identity has unexpected ownership or shape"));
    }
    let mut bytes = Vec::new();
    (&mut file).take(1025).read_to_end(&mut bytes)?;
    let after = file.metadata()?;
    if bytes.len() > 1024
        || before.len() != after.len()
        || before.mtime() != after.mtime()
        || before.mtime_nsec() != after.mtime_nsec()
        || before.ctime() != after.ctime()
        || before.ctime_nsec() != after.ctime_nsec()
    {
        return Err(bad("scorecard identity changed while reading"));
    }
    Ok(bytes)
}

fn read(mut file: File, most: usize) -> io::Result<Vec<u8>> {
    let before = file.metadata()?;
    if !before.is_file()
        || before.len() > most as u64
        || before.mode() & 0o077 != 0
        || before.nlink() != 1
    {
        return Err(bad("scorecard file is not a bounded private regular file"));
    }
    let mut bytes = Vec::new();
    (&mut file).take(most as u64 + 1).read_to_end(&mut bytes)?;
    let after = file.metadata()?;
    if bytes.len() > most
        || before.len() != after.len()
        || before.mtime() != after.mtime()
        || before.mtime_nsec() != after.mtime_nsec()
        || before.ctime() != after.ctime()
        || before.ctime_nsec() != after.ctime_nsec()
    {
        return Err(bad("scorecard file changed while reading"));
    }
    Ok(bytes)
}

fn read_at(parent: &File, name: &str, most: usize) -> io::Result<Vec<u8>> {
    read(
        unix::openat(parent, name, flags(), Mode::empty())?.into(),
        most,
    )
}

fn write_new(parent: &File, name: &str, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() > MAX_FILE {
        return Err(bad("scorecard file exceeds limit"));
    }
    let mut file: File = unix::openat(
        parent,
        name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::from_bits_truncate(0o600),
    )?
    .into();
    file.write_all(bytes)?;
    file.sync_all()
}

fn names(dir: &File) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in unix::Dir::read_from(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_bytes();
        if name == b"." || name == b".." {
            continue;
        }
        if names.len() >= 32 {
            return Err(bad("scorecard directory exceeds entry limit"));
        }
        names.push(
            std::str::from_utf8(name)
                .map_err(|_| bad("unexpected scorecard filename"))?
                .into(),
        );
    }
    Ok(names)
}

fn date(text: &str) -> bool {
    text.len() == 10 && text.starts_with("20") && text.parse::<jiff::civil::Date>().is_ok()
}

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    schema: String,
    last_night: Option<String>,
    not_before_us: u64,
    blocked: bool,
    #[serde(default)]
    cleanup_pending: bool,
}

pub struct Store {
    // Holding this descriptor holds the exclusive directory lock. A second
    // runner cannot replenish the allowance or race an immutable commit.
    root: File,
    days: File,
    ledger: Ledger,
}

impl Store {
    pub fn open(root: &Path) -> io::Result<Self> {
        let root: File = unix::open(root, flags() | OFlags::DIRECTORY, Mode::empty())?.into();
        if root.metadata()?.mode() & 0o077 != 0 {
            return Err(bad("scorecard root is not private"));
        }
        unix::flock(&root, FlockOperation::NonBlockingLockExclusive)?;
        let ledger = match read_at(&root, "ledger.json", 4096) {
            Ok(bytes) => {
                let ledger: Ledger =
                    serde_json::from_slice(&bytes).map_err(|_| bad("invalid scorecard ledger"))?;
                if ledger.schema != "lamp-scorecard-ledger/1"
                    || ledger.last_night.as_deref().is_some_and(|n| !date(n))
                {
                    return Err(bad("unknown scorecard ledger"));
                }
                ledger
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ledger {
                schema: "lamp-scorecard-ledger/1".into(),
                ..Ledger::default()
            },
            Err(error) => return Err(error),
        };
        let days = mkdir(&root, "days")?;
        let mut store = Self { root, days, ledger };
        // Only the fixed staging names owned by this writer can be removed.
        store.remove_pending()?;
        match unix::unlinkat(&store.root, "ledger.tmp", AtFlags::empty()) {
            Ok(()) | Err(rustix::io::Errno::NOENT) => {}
            Err(error) => return Err(error.into()),
        }
        store.finish_cleanup()?;
        Ok(store)
    }

    fn save(&self) -> io::Result<()> {
        let bytes =
            serde_json::to_vec(&self.ledger).map_err(|_| bad("cannot encode scorecard ledger"))?;
        write_new(&self.root, "ledger.tmp", &bytes)?;
        unix::renameat(&self.root, "ledger.tmp", &self.root, "ledger.json")?;
        self.root.sync_all()
    }

    pub fn reserve(&mut self, night: &str) -> io::Result<bool> {
        if !date(night) {
            return Err(bad("invalid night"));
        }
        if self.ledger.blocked
            || self
                .ledger
                .last_night
                .as_deref()
                .is_some_and(|last| last >= night)
        {
            return Ok(false);
        }
        self.ledger.last_night = Some(night.into());
        // The entire pass is reserved before a child starts. Crash/cancel
        // consumes it. A damaged/unreadable ledger stops work, not resets it.
        self.save()?;
        Ok(true)
    }

    pub fn allows(&self, day: &Day) -> bool {
        !self.ledger.blocked && day.start_us >= self.ledger.not_before_us
    }

    /// No is effective even without a trusted clock. A yes waits for a valid
    /// trusted timestamp; unknown wall time can never become a backfill fence.
    pub fn consent(
        &mut self,
        share: bool,
        now_us: Option<u64>,
        choice_us: Option<u64>,
    ) -> io::Result<bool> {
        let now_us = now_us.filter(|us| crate::schedule::utc(*us).is_ok());
        if share && now_us.is_none() {
            return Ok(false);
        }
        let choice_us = now_us.and_then(|now| {
            choice_us.filter(|choice| *choice <= now && crate::schedule::utc(*choice).is_ok())
        });
        let changed = self.ledger.blocked == share;
        let floor = self
            .ledger
            .not_before_us
            .max(choice_us.unwrap_or(0))
            .max(if changed { now_us.unwrap_or(0) } else { 0 });
        let floor_advanced = floor != self.ledger.not_before_us;
        if changed || floor_advanced {
            self.ledger.blocked = !share;
            self.ledger.not_before_us = floor;
            self.ledger.cleanup_pending |= !share || floor_advanced;
            // Persist the refusal before removing pending output. A crash must
            // not recreate the discarded days, including the day of re-enabling.
            self.save()?;
        }
        self.finish_cleanup()?;
        Ok(true)
    }

    fn finish_cleanup(&mut self) -> io::Result<()> {
        if self.ledger.cleanup_pending {
            self.clear()?;
            self.ledger.cleanup_pending = false;
            self.save()?;
        }
        Ok(())
    }

    /// Preserve existing date slots across timezone changes and avoid counting
    /// any overlapping UTC interval twice. Other missing days can still run.
    pub fn available(&self, day: &Day, lamp_id: &str) -> io::Result<bool> {
        let mut available = true;
        for name in names(&self.days)? {
            if !date(&name) {
                return Err(bad("unexpected scorecard day"));
            }
            let dir = directory(&self.days, &name)?;
            let envelope = measurements::validate(
                &read_at(&dir, "measurements.json", MAX_FILE)?,
                &read_at(&dir, "source.json", MAX_FILE)?,
            )
            .map_err(bad)?;
            let row = &envelope.records[0];
            if row.lamp_id != lamp_id {
                return Err(bad("completed day has different identity"));
            }
            let micros = |text: &str| -> io::Result<u64> {
                let time: jiff::Timestamp =
                    text.parse().map_err(|_| bad("invalid stored window"))?;
                u64::try_from(time.as_microsecond()).map_err(|_| bad("invalid stored window"))
            };
            if name == day.date
                || (micros(&row.window_start)? < day.end_us
                    && day.start_us < micros(&row.window_end)?)
            {
                available = false;
            }
        }
        Ok(available)
    }

    pub fn completed(&self, day: &Day, lamp_id: &str) -> io::Result<bool> {
        if !date(&day.date) {
            return Err(bad("invalid day"));
        }
        let dir = match directory(&self.days, &day.date) {
            Ok(dir) => dir,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error),
        };
        let envelope = measurements::validate(
            &read_at(&dir, "measurements.json", MAX_FILE)?,
            &read_at(&dir, "source.json", MAX_FILE)?,
        )
        .map_err(bad)?;
        let row = &envelope.records[0];
        if row.lamp_id != lamp_id
            || row.window_start != crate::schedule::utc(day.start_us).map_err(bad)?
            || row.window_end != crate::schedule::utc(day.end_us).map_err(bad)?
        {
            return Err(bad("completed day has different identity or boundaries"));
        }
        Ok(true)
    }

    /// Staging/fsync may be slow, so recheck all live fences after it and
    /// immediately before exposing the complete bundle to the uploader.
    pub fn commit(
        &self,
        day: &Day,
        bundle: &Bundle,
        still_safe: impl FnOnce() -> bool,
    ) -> io::Result<()> {
        if !date(&day.date) {
            return Err(bad("invalid day"));
        }
        measurements::validate(&bundle.measurements, &bundle.source).map_err(bad)?;
        self.remove_pending()?;
        let pending = mkdir(&self.days, ".pending")?;
        write_new(&pending, "measurements.json", &bundle.measurements)?;
        write_new(&pending, "source.json", &bundle.source)?;
        pending.sync_all()?;
        if !still_safe() {
            self.remove_pending()?;
            return Err(bad("scorecard commit cancelled"));
        }
        unix::renameat_with(
            &self.days,
            ".pending",
            &self.days,
            day.date.as_str(),
            RenameFlags::NOREPLACE,
        )?;
        self.days.sync_all()
    }

    fn remove_bundle(&self, name: &str) -> io::Result<()> {
        let dir = directory(&self.days, name)?;
        let entries = names(&dir)?;
        if entries
            .iter()
            .any(|entry| !["measurements.json", "source.json"].contains(&entry.as_str()))
        {
            return Err(bad("unexpected file in scorecard bundle"));
        }
        for entry in entries {
            unix::unlinkat(&dir, entry.as_str(), AtFlags::empty())?;
        }
        unix::unlinkat(&self.days, name, AtFlags::REMOVEDIR)?;
        self.days.sync_all()
    }

    fn remove_pending(&self) -> io::Result<()> {
        match self.remove_bundle(".pending") {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn clear(&self) -> io::Result<()> {
        for name in names(&self.days)? {
            if name != ".pending" && !date(&name) {
                return Err(bad("unexpected scorecard day"));
            }
            self.remove_bundle(&name)?;
        }
        Ok(())
    }

    pub fn retain(&self, days: &[Day]) -> io::Result<()> {
        self.remove_pending()?;
        for name in names(&self.days)? {
            if !date(&name) {
                return Err(bad("unexpected scorecard day"));
            }
            if !days.iter().any(|day| day.date == name) {
                self.remove_bundle(&name)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::{Reducer, Window};
    use std::{
        fs,
        os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
        sync::atomic::{AtomicU64, Ordering},
    };

    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::path::PathBuf::from(format!(
                "/private/tmp/scorecard-store-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            // Linux has /tmp rather than macOS's /private/tmp.
            let path = if cfg!(target_os = "linux") {
                std::path::PathBuf::from("/tmp").join(path.file_name().unwrap())
            } else {
                path
            };
            fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn day() -> Day {
        Day {
            date: "2026-11-29".into(),
            start_us: 1_795_910_400_000_000,
            end_us: 1_795_996_800_000_000,
        }
    }
    fn bundle(day: &Day) -> Bundle {
        let result = Reducer::new(Window {
            start_us: day.start_us,
            end_us: day.end_us,
        })
        .unwrap()
        .finish()
        .unwrap();
        measurements::make("fixture-lamp", day, day.end_us + 10_000_000, result).unwrap()
    }

    #[test]
    fn restart_and_clock_rollback_do_not_replenish_the_nightly_allowance() {
        let fixture = Fixture::new();
        let mut store = Store::open(&fixture.0).unwrap();
        assert!(store.reserve("2026-11-30").unwrap());
        assert!(!store.reserve("2026-11-30").unwrap());
        assert!(Store::open(&fixture.0).is_err());
        drop(store);
        let mut store = Store::open(&fixture.0).unwrap();
        assert!(!store.reserve("2026-11-30").unwrap());
        assert!(!store.reserve("2026-11-29").unwrap());
        assert!(store.reserve("2026-12-01").unwrap());
        assert_eq!(
            fs::metadata(fixture.0.join("ledger.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }

    #[test]
    fn commit_is_atomic_private_and_never_overwrites_a_completed_day() {
        let fixture = Fixture::new();
        let store = Store::open(&fixture.0).unwrap();
        let day = day();
        let bundle = bundle(&day);
        assert!(!store.completed(&day, "fixture-lamp").unwrap());
        assert!(store.commit(&day, &bundle, || false).is_err());
        assert!(!store.completed(&day, "fixture-lamp").unwrap());
        store.commit(&day, &bundle, || true).unwrap();
        assert!(store.completed(&day, "fixture-lamp").unwrap());
        assert!(store.completed(&day, "different-lamp").is_err());
        let path = fixture.0.join("days/2026-11-29/measurements.json");
        assert_eq!(fs::read(&path).unwrap(), bundle.measurements);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(store.commit(&day, &bundle, || true).is_err());
        assert_eq!(fs::read(path).unwrap(), bundle.measurements);
    }

    #[test]
    fn legacy_and_implicit_days_stay_immutable_across_switch_changes_and_restart() {
        for enabled in [false, true] {
            let fixture = Fixture::new();
            let day = day();
            let make = |implicit| {
                let result = Reducer::with_implicit(
                    Window {
                        start_us: day.start_us,
                        end_us: day.end_us,
                    },
                    implicit,
                )
                .unwrap()
                .finish()
                .unwrap();
                measurements::make("fixture-lamp", &day, day.end_us + 10_000_000, result).unwrap()
            };
            let original = make(enabled);
            let store = Store::open(&fixture.0).unwrap();
            store.commit(&day, &original, || true).unwrap();
            drop(store);
            let store = Store::open(&fixture.0).unwrap();
            assert!(store.completed(&day, "fixture-lamp").unwrap());
            assert!(!store.available(&day, "fixture-lamp").unwrap());
            assert!(store.commit(&day, &make(!enabled), || true).is_err());
            assert_eq!(
                fs::read(fixture.0.join("days/2026-11-29/measurements.json")).unwrap(),
                original.measurements
            );
        }
    }

    #[test]
    fn consent_removes_only_our_days_and_never_backfills_the_opted_out_period() {
        let fixture = Fixture::new();
        let mut store = Store::open(&fixture.0).unwrap();
        let day = day();
        store.commit(&day, &bundle(&day), || true).unwrap();
        fs::write(
            fixture.0.join("identity.json"),
            b"credential-free identity sentinel",
        )
        .unwrap();
        fs::create_dir(fixture.0.join("uploads")).unwrap();
        fs::write(fixture.0.join("uploads/keep"), b"uploader owned").unwrap();
        store.consent(false, Some(day.end_us + 100), None).unwrap();
        assert!(!store.completed(&day, "fixture-lamp").unwrap());
        assert!(!store.allows(&day));
        assert!(!store.reserve("2026-11-30").unwrap());
        drop(store);
        let mut store = Store::open(&fixture.0).unwrap();
        store
            .consent(true, Some(day.end_us + 200), Some(day.end_us + 150))
            .unwrap();
        assert!(!store.allows(&day));
        assert!(fixture.0.join("identity.json").exists());
        assert!(fixture.0.join("uploads/keep").exists());
    }

    #[test]
    fn a_recorded_recent_yes_also_excludes_history_when_collector_missed_the_no() {
        let fixture = Fixture::new();
        let mut store = Store::open(&fixture.0).unwrap();
        store.commit(&day(), &bundle(&day()), || true).unwrap();
        store
            .consent(true, Some(day().end_us), Some(day().start_us + 1))
            .unwrap();
        assert!(!store.allows(&day()));
        assert!(!store.completed(&day(), "fixture-lamp").unwrap());
    }

    #[test]
    fn malformed_ledger_and_symlink_staging_fail_closed() {
        let fixture = Fixture::new();
        fs::write(fixture.0.join("ledger.json"), b"{invalid}").unwrap();
        fs::set_permissions(
            fixture.0.join("ledger.json"),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        assert!(Store::open(&fixture.0).is_err());
        fs::remove_file(fixture.0.join("ledger.json")).unwrap();
        let store = Store::open(&fixture.0).unwrap();
        let elsewhere = Fixture::new();
        symlink(&elsewhere.0, fixture.0.join("days/.pending")).unwrap();
        assert!(store.commit(&day(), &bundle(&day()), || true).is_err());
        assert!(elsewhere.0.exists());
    }

    #[test]
    fn retention_is_bounded_to_known_day_bundles() {
        let fixture = Fixture::new();
        let store = Store::open(&fixture.0).unwrap();
        store.commit(&day(), &bundle(&day()), || true).unwrap();
        store.retain(&[day()]).unwrap();
        assert!(store.completed(&day(), "fixture-lamp").unwrap());
        store.retain(&[]).unwrap();
        assert!(!store.completed(&day(), "fixture-lamp").unwrap());
        fs::write(fixture.0.join("days/unexpected"), b"keep").unwrap();
        assert!(store.retain(&[]).is_err());
        assert!(fixture.0.join("days/unexpected").exists());
    }

    #[test]
    fn consent_cleanup_obligation_survives_a_crash_after_the_yes_is_saved() {
        let fixture = Fixture::new();
        let mut store = Store::open(&fixture.0).unwrap();
        store.commit(&day(), &bundle(&day()), || true).unwrap();
        // Crash between the durable consent record and the directory cleanup.
        store.ledger.not_before_us = day().end_us;
        store.ledger.blocked = false;
        store.ledger.cleanup_pending = true;
        store.save().unwrap();
        drop(store);
        let store = Store::open(&fixture.0).unwrap();
        assert!(!store.completed(&day(), "fixture-lamp").unwrap());
        assert!(!store.ledger.cleanup_pending);
    }

    #[test]
    fn no_with_unknown_time_is_immediate_and_yes_waits_for_a_trusted_boundary() {
        let fixture = Fixture::new();
        let mut store = Store::open(&fixture.0).unwrap();
        store.commit(&day(), &bundle(&day()), || true).unwrap();
        assert!(store.consent(false, None, Some(u64::MAX)).unwrap());
        assert!(!store.completed(&day(), "fixture-lamp").unwrap());
        assert_eq!(store.ledger.not_before_us, 0);
        drop(store);
        let mut store = Store::open(&fixture.0).unwrap();
        assert!(!store.consent(true, None, None).unwrap());
        assert!(!store.allows(&day()));
        assert!(store.consent(true, Some(day().end_us + 10), None).unwrap());
        assert_eq!(store.ledger.not_before_us, day().end_us + 10);
        assert!(!store.allows(&day()));
    }

    #[test]
    fn changed_zone_preserves_taken_slots_and_skips_only_overlapping_windows() {
        let fixture = Fixture::new();
        let store = Store::open(&fixture.0).unwrap();
        let original = day();
        store
            .commit(&original, &bundle(&original), || true)
            .unwrap();
        let shifted = Day {
            start_us: original.start_us - 7 * 3_600_000_000,
            end_us: original.end_us - 7 * 3_600_000_000,
            ..original.clone()
        };
        assert!(!store.available(&shifted, "fixture-lamp").unwrap());
        let overlap = Day {
            date: "2026-11-30".into(),
            start_us: shifted.end_us,
            end_us: shifted.end_us + 86_400_000_000,
        };
        assert!(!store.available(&overlap, "fixture-lamp").unwrap());
        let separate = Day {
            date: "2026-12-01".into(),
            start_us: overlap.end_us,
            end_us: overlap.end_us + 86_400_000_000,
        };
        assert!(store.available(&separate, "fixture-lamp").unwrap());
        assert!(store.available(&separate, "different-lamp").is_err());
    }

    #[test]
    fn backend_identity_accepts_only_service_owned_regular_0644_files() {
        let fixture = Fixture::new();
        let path = fixture.0.join("identity.json");
        let bytes = br#"{"schema":"lamp-scorecard-identity/1","lampId":"lamp-ab12"}"#;
        fs::write(&path, bytes).unwrap();
        // macOS inherits the temporary directory's group. The product parent
        // is lampos:lampos; make this fixture match the service's primary group.
        unix::chown(&path, None, Some(rustix::process::getegid())).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(read_identity(&path).unwrap(), bytes);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
        assert!(read_identity(&path).is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        let link = fixture.0.join("link");
        symlink(&path, &link).unwrap();
        assert!(read_identity(&link).is_err());
        fs::hard_link(&path, fixture.0.join("hard-link")).unwrap();
        assert!(read_identity(&path).is_err());
    }
}
