//! The lamp's local time (#820): a fixed offset east of UTC, as the parts had
//! it (`--utc-offset-minutes`), or a time zone whose offset is taken at each
//! moment (`--zone`), so the hour of the day and the day's boundary stay right
//! across a daylight-saving change in a home outside Vietnam.
//!
//! `--zone system` follows `/etc/localtime`. The lamp's setup points it at the
//! phone's zone by renaming a new link over it (`crates/setup`), often after
//! the parts have started with the image's zone. So the file is looked at again
//! at every reading (three `stat` calls and a `readlink`) and read again only when it changed: a
//! new zone counts from the next reading, without a restart. `TZ` is not read;
//! the lamp's units do not set it, and the file is what setup writes.

use jiff::{
    Timestamp,
    tz::{TimeZone, TimeZoneDatabase},
};
use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

/// The window the app offers when the owner turns quiet hours on, 22:00 to
/// 07:00 local (`docs/control.md`, "Limits, rates and quiet hours"). It is
/// no longer kept by default: the lamp's quiet hours are off unless the
/// owner sets them in the app ([`QUIET_HOURS_FILE`]).
pub const QUIET_FROM_MINUTE: u16 = 22 * 60;
pub const QUIET_TO_MINUTE: u16 = 7 * 60;

/// The owner's quiet hours, set in the app (`quiet.set`, kept by setup's
/// change helper): one line, `HH:MM-HH:MM`, root's, 0644, there only while
/// they are on. Absent, or anything else, and the lamp has none. A reset
/// wipes it.
pub const QUIET_HOURS_FILE: &str = "/etc/lampOS/setup/quiet-hours";

/// The most a kept window's file is read: one short line.
const QUIET_FILE_MOST: u64 = 64;

/// The owner's quiet hours kept in `path`: the window while they are on,
/// none while off (no file) and for a file that does not hold one window.
pub fn quiet_window_in(path: &Path) -> Option<QuietWindow> {
    let mut text = String::new();
    File::open(path)
        .and_then(|file| file.take(QUIET_FILE_MOST).read_to_string(&mut text))
        .ok()?;
    QuietWindow::parse(&text).ok().flatten()
}

std::thread_local! {
    /// A test's own setting for this thread ([`hold_quiet_window`]).
    static HELD: std::cell::Cell<Option<Option<QuietWindow>>> =
        const { std::cell::Cell::new(None) };
}

/// The lamp's quiet hours now: the owner's setting ([`QUIET_HOURS_FILE`]),
/// read again at each call so a change in the app counts at once, with no
/// restart; none (off) unless set.
pub fn quiet_window() -> Option<QuietWindow> {
    HELD.with(std::cell::Cell::get)
        .unwrap_or_else(|| quiet_window_in(Path::new(QUIET_HOURS_FILE)))
}

/// Whether the local `minute_of_day` (0 to 1439) is in the lamp's quiet
/// hours: never while the owner has none set (the default).
pub fn quiet_hours(minute_of_day: u16) -> bool {
    quiet_window().is_some_and(|window| window.contains(minute_of_day))
}

/// For tests: this thread reads `window` as the owner's setting until the
/// returned guard is dropped, whatever the lamp's file holds.
#[doc(hidden)]
pub fn hold_quiet_window(window: Option<QuietWindow>) -> HeldQuietWindow {
    let before = HELD.with(|held| held.replace(Some(window)));
    HeldQuietWindow(before)
}

/// [`hold_quiet_window`]'s guard: dropped, the thread reads as before.
#[doc(hidden)]
pub struct HeldQuietWindow(Option<Option<QuietWindow>>);

impl Drop for HeldQuietWindow {
    fn drop(&mut self) {
        HELD.with(|held| held.set(self.0));
    }
}

/// A lamp's own quiet hours, local minutes from `from` up to `to`, across
/// midnight when `to` comes first: the owner's setting ([`quiet_window`])
/// and lamp-control's `--quiet-hours`. [`QuietWindow::DEFAULT`] is the one
/// the app offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuietWindow {
    pub from: u16,
    pub to: u16,
}

impl QuietWindow {
    pub const DEFAULT: Self = Self {
        from: QUIET_FROM_MINUTE,
        to: QUIET_TO_MINUTE,
    };

    /// Whether the local `minute_of_day` is inside the window.
    pub fn contains(&self, minute_of_day: u16) -> bool {
        if self.from < self.to {
            (self.from..self.to).contains(&minute_of_day)
        } else {
            !(self.to..self.from).contains(&minute_of_day)
        }
    }

    /// The window as [`QuietWindow::parse`] reads it, `HH:MM-HH:MM`.
    pub fn setting(&self) -> String {
        format!("{}-{}", hhmm(self.from), hhmm(self.to))
    }

    /// Its start, `HH:MM`.
    pub fn from_hhmm(&self) -> String {
        hhmm(self.from)
    }

    /// Its end, `HH:MM`.
    pub fn to_hhmm(&self) -> String {
        hhmm(self.to)
    }

    /// `HH:MM-HH:MM` as a window, or `off` as none; anything else, or a
    /// window whose ends are the same minute, is refused with why.
    pub fn parse(text: &str) -> Result<Option<Self>, String> {
        let text = text.trim();
        if text == "off" {
            return Ok(None);
        }
        let minute = |end: &str| -> Option<u16> {
            let (hour, minute) = end.split_once(':')?;
            let all_digits =
                |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            if !all_digits(hour) || hour.len() > 2 || !all_digits(minute) || minute.len() != 2 {
                return None;
            }
            let (hour, minute): (u16, u16) = (hour.parse().ok()?, minute.parse().ok()?);
            (hour < 24 && minute < 60).then_some(hour * 60 + minute)
        };
        let window = text
            .split_once('-')
            .and_then(|(from, to)| {
                Some(Self {
                    from: minute(from)?,
                    to: minute(to)?,
                })
            })
            .ok_or_else(|| format!("{text:?}: HH:MM-HH:MM, such as 22:00-07:00, or off"))?;
        if window.from == window.to {
            return Err(format!("{text:?}: its two ends are the same minute"));
        }
        Ok(Some(window))
    }
}

impl std::fmt::Display for QuietWindow {
    /// "22:00 to 07:00".
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} to {}", hhmm(self.from), hhmm(self.to))
    }
}

/// A local minute of the day as `HH:MM`.
fn hhmm(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

/// The system's zone file, or a link to one.
pub const SYSTEM_LOCALTIME: &str = "/etc/localtime";
/// The system's zone by name, read when the zone file cannot be.
pub const SYSTEM_TIMEZONE: &str = "/etc/timezone";

/// A zone file is a few kilobytes; nothing longer is read.
const MOST_BYTES: u64 = 1 << 20;
const DAY_MS: i128 = 86_400_000;

/// Where the lamp is in time.
#[derive(Debug)]
pub enum LocalTime {
    /// Minutes east of UTC, the same all year (`--utc-offset-minutes`).
    Offset(i32),
    /// A named zone (`--zone Asia/Ho_Chi_Minh`).
    Zone(TimeZone),
    /// The system's zone (`--zone system`), followed as it changes.
    System(SystemZone),
}

impl LocalTime {
    /// `system`, or an IANA zone name. The zone data is bundled, so a lamp
    /// missing its own still knows the zones. No silent UTC: a zone that
    /// cannot be found is an error.
    pub fn zone(name: &str) -> io::Result<Self> {
        if name == "system" {
            return SystemZone::open(SYSTEM_LOCALTIME, SYSTEM_TIMEZONE).map(Self::System);
        }
        TimeZone::get(name)
            .map(Self::Zone)
            .map_err(|error| io::Error::other(format!("time zone {name} is unknown: {error}")))
    }

    /// Minutes east of UTC at the moment `unix_ms`.
    pub fn offset_minutes_at(&self, unix_ms: u64) -> i32 {
        let zoned = |zone: &TimeZone| {
            i64::try_from(unix_ms)
                .ok()
                .and_then(|ms| Timestamp::from_millisecond(ms).ok())
                .map_or(0, |at| zone.to_offset(at).seconds() / 60)
        };
        match self {
            Self::Offset(minutes) => *minutes,
            Self::Zone(zone) => zoned(zone),
            Self::System(system) => zoned(&system.current()),
        }
    }

    /// The zone's IANA name, for a part that keeps a zone by name (Schedule,
    /// #820): a named zone's own, or the system's as it is now. Nothing for a
    /// fixed offset, or a system zone that names none.
    pub fn name(&self) -> Option<String> {
        match self {
            Self::Offset(_) => None,
            Self::Zone(zone) => zone.iana_name().map(str::to_owned),
            Self::System(system) => system.name(),
        }
    }

    /// The zone itself, for a part that says a date or a time in it (a
    /// calendar read-back, `lamp-services`): a fixed offset as a fixed zone,
    /// the system's as it is now.
    pub fn time_zone(&self) -> TimeZone {
        match self {
            Self::Offset(minutes) => jiff::tz::Offset::from_seconds(minutes.saturating_mul(60))
                .map_or(TimeZone::UTC, TimeZone::fixed),
            Self::Zone(zone) => zone.clone(),
            Self::System(system) => system.current(),
        }
    }

    /// The local day of `unix_ms`, in days since 1970-01-01.
    pub fn day(&self, unix_ms: u64) -> i64 {
        self.local_ms(unix_ms).div_euclid(DAY_MS) as i64
    }

    /// The local minute of the day at `unix_ms`, 0 to 1439.
    pub fn minute_of_day(&self, unix_ms: u64) -> u16 {
        (self.local_ms(unix_ms).rem_euclid(DAY_MS) / 60_000) as u16
    }

    /// The local hour of the day at `unix_ms`, 0 to 23.
    pub fn hour_of_day(&self, unix_ms: u64) -> u8 {
        (self.minute_of_day(unix_ms) / 60) as u8
    }

    fn local_ms(&self, unix_ms: u64) -> i128 {
        i128::from(unix_ms) + i128::from(self.offset_minutes_at(unix_ms)) * 60_000
    }
}

/// Seconds east of UTC at `unix_s` (seconds since 1970 UTC) in the zone of
/// a compiled zone file (RFC 8536) already read: its listed changes, and
/// past them its closing rule, so a slim file's summer time is worked out as
/// a full one's. For a part that holds a zone's file itself, as the voice
/// does for another place's time and to tell two zones apart (#820).
/// Nothing for bytes that are no zone file.
pub fn offset_seconds_in(tzif: &[u8], unix_s: i64) -> Option<i32> {
    let zone = TimeZone::tzif("zone", tzif).ok()?;
    let at = Timestamp::from_second(unix_s).ok()?;
    Some(zone.to_offset(at).seconds())
}

/// The system's zone: the zone file at `localtime` (a link to one, as setup
/// makes it, or a copy), and, when that cannot be read, the zone `timezone`
/// names.
#[derive(Debug)]
pub struct SystemZone {
    localtime: PathBuf,
    timezone: PathBuf,
    /// Boxed: what is looked at is far larger than the other kinds of local
    /// time, and only this kind needs it.
    state: Box<Mutex<State>>,
}

#[derive(Debug)]
struct State {
    /// The files as they were when `zone` was read.
    seen: Seen,
    zone: TimeZone,
}

/// One file's identity: renaming a new one over it, or writing it in place,
/// changes it.
type Identity = (u64, u64, u64, i64, i64);

fn identity(metadata: &fs::Metadata) -> Identity {
    (
        metadata.dev(),
        metadata.ino(),
        metadata.len(),
        metadata.mtime(),
        metadata.mtime_nsec(),
    )
}

/// Everything the zone is read from, each looked at on its own (#844): the
/// link, even when what it points at is gone; where it points; the file it
/// leads to; and the name file read when that cannot be. `None` for one that
/// is not there.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Seen {
    link: Option<Identity>,
    target: Option<PathBuf>,
    file: Option<Identity>,
    named: Option<Identity>,
}

fn look(localtime: &Path, timezone: &Path) -> Seen {
    Seen {
        link: fs::symlink_metadata(localtime).ok().map(|m| identity(&m)),
        target: fs::read_link(localtime).ok(),
        file: fs::metadata(localtime).ok().map(|m| identity(&m)),
        named: fs::metadata(timezone).ok().map(|m| identity(&m)),
    }
}

/// `America/New_York` from a link to `/usr/share/zoneinfo/America/New_York`.
fn name_of_link(localtime: &Path) -> Option<String> {
    let target = fs::read_link(localtime).ok()?;
    let target = target.to_str()?;
    let (_, name) = target.rsplit_once("zoneinfo/")?;
    (!name.is_empty()).then(|| name.to_owned())
}

fn read(localtime: &Path, timezone: &Path) -> io::Result<TimeZone> {
    let from_file = (|| {
        let mut data = Vec::new();
        File::open(localtime)?
            .take(MOST_BYTES)
            .read_to_end(&mut data)?;
        let name = name_of_link(localtime);
        TimeZone::tzif(name.as_deref().unwrap_or("localtime"), &data).map_err(io::Error::other)
    })();
    from_file.or_else(|file_error| {
        let named = fs::read_to_string(timezone).map_err(|error| {
            io::Error::other(format!(
                "the system's time zone is unknown: {}: {file_error}; {}: {error}",
                localtime.display(),
                timezone.display(),
            ))
        })?;
        TimeZone::get(named.trim()).map_err(|error| {
            io::Error::other(format!(
                "the system's time zone is unknown: {}: {file_error}; {}: {error}",
                localtime.display(),
                timezone.display(),
            ))
        })
    })
}

impl SystemZone {
    /// Reads the zone now; a zone that cannot be read is an error.
    pub fn open(localtime: impl Into<PathBuf>, timezone: impl Into<PathBuf>) -> io::Result<Self> {
        let (localtime, timezone) = (localtime.into(), timezone.into());
        let seen = look(&localtime, &timezone);
        let zone = read(&localtime, &timezone)?;
        Ok(Self {
            localtime,
            timezone,
            state: Box::new(Mutex::new(State { seen, zone })),
        })
    }

    /// The zone's IANA name as the files are now: where the link points, or,
    /// when the zone file is no link into a zone folder, the name file's
    /// text. Only a name the bundled zones know: a system's own zone folder
    /// has names such as `localtime` that are no zone (ARM64 on #1825).
    pub fn name(&self) -> Option<String> {
        let known = |name: &str| TimeZoneDatabase::bundled().get(name).is_ok();
        name_of_link(&self.localtime)
            .filter(|name| known(name))
            .or_else(|| {
                let named = fs::read_to_string(&self.timezone).ok()?;
                let named = named.trim();
                known(named).then(|| named.to_owned())
            })
    }

    /// The zone as the files are now. Read again only when they changed; a
    /// change that cannot be read keeps the last zone and is tried again at
    /// the next reading.
    pub fn current(&self) -> TimeZone {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let seen = look(&self.localtime, &self.timezone);
        if seen != state.seen
            && let Ok(zone) = read(&self.localtime, &self.timezone)
        {
            state.zone = zone;
            state.seen = seen;
        }
        state.zone.clone()
    }
}

/// `text` with each date the lamp writes after a relative day word taken
/// out (`LAMP_KEEP_DATES`, `LAMP_TOLD_DATES`: the voice's
/// `remember::dates::day_told`): exactly " (" and one day, or two joined by
/// "–" for a span, and ")". A day is "Fri 11 Dec" or "thứ Sáu 11/12", read
/// as written, lower-cased or without accents ("fri 11 dec", "thu sau
/// 11/12"), as a matcher may have folded the text first. Any other
/// parenthetical stays, with a digit or not ("(room 4B)", "(level 3)",
/// "(school ends 3:30)"). For the words a kept or told line is matched by,
/// so its date never matches "friend", "May" or "Thu" on its own; what is
/// stored and shown keeps it.
pub fn without_dates(text: &str) -> std::borrow::Cow<'_, str> {
    let mut left = String::new();
    let mut copied = 0;
    let mut from = 0;
    while let Some(open) = text[from..].find(" (").map(|at| from + at) {
        from = open + 2;
        let Some(close) = text[from..].find(')').map(|at| from + at) else {
            break;
        };
        let inner = &text[from..close];
        if inner.split('–').count() <= 2 && inner.split('–').all(is_written_day) {
            left.push_str(&text[copied..open]);
            copied = close + 1;
            from = copied;
        }
    }
    if copied == 0 {
        return std::borrow::Cow::Borrowed(text);
    }
    left.push_str(&text[copied..]);
    std::borrow::Cow::Owned(left)
}

/// Whether `part` is one day as [`without_dates`] reads it.
fn is_written_day(part: &str) -> bool {
    const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    // As written lower-cased, and without accents.
    const VI_DAYS: [&str; 14] = [
        "thứ hai",
        "thứ ba",
        "thứ tư",
        "thứ năm",
        "thứ sáu",
        "thứ bảy",
        "chủ nhật",
        "thu hai",
        "thu ba",
        "thu tu",
        "thu nam",
        "thu sau",
        "thu bay",
        "chu nhat",
    ];
    let number = |text: &str, most: u32| {
        (1..=2).contains(&text.len())
            && text.bytes().all(|byte| byte.is_ascii_digit())
            && text.parse().is_ok_and(|n: u32| (1..=most).contains(&n))
    };
    let part = part.to_lowercase();
    if let Some((day, date)) = part.rsplit_once(' ')
        && VI_DAYS.contains(&day)
    {
        return date
            .split_once('/')
            .is_some_and(|(date, month)| number(date, 31) && number(month, 12));
    }
    matches!(
        part.split(' ').collect::<Vec<_>>()[..],
        [day, date, month] if DAYS.contains(&day) && number(date, 31) && MONTHS.contains(&month)
    )
}

#[cfg(test)]
mod written_date_tests {
    use super::without_dates;

    /// Only a written day goes, raw, lower-cased or without accents, one or
    /// a span; every other parenthetical keeps its words.
    #[test]
    fn without_dates_takes_out_only_a_written_day() {
        for (dated, said) in [
            ("Dentist tomorrow (Fri 11 Dec)", "Dentist tomorrow"),
            (
                "dentist tomorrow (fri 11 dec) at nine",
                "dentist tomorrow at nine",
            ),
            ("Exams next week (Mon 7 Dec–Sun 13 Dec)", "Exams next week"),
            (
                "Họp thứ sáu tuần sau (thứ Sáu 11/12)",
                "Họp thứ sáu tuần sau",
            ),
            (
                "hop thu sau tuan sau (thu sau 11/12)",
                "hop thu sau tuan sau",
            ),
            (
                "Cuối tuần này (thứ Bảy 5/12–Chủ nhật 6/12)",
                "Cuối tuần này",
            ),
            ("Lunch (Fri 11 Dec) (room 4B)", "Lunch (room 4B)"),
        ] {
            assert_eq!(without_dates(dated), said);
        }
        for kept in [
            "Pick up the kids (school ends 3:30)",
            "Parking spot B2 (level 3)",
            "Daughter Mai (age 12)",
            "Meeting (room 4B)",
            "Flight home (flight VN 213)",
            "The gate code (code 12)",
            "Lunch (Fri 32 Dec)",
            "Lunch (Fry 11 Dec)",
            "Lunch (Fri 11 Dec 2026)",
            "Lunch (thứ Sáu 11/13)",
            "Lunch (see you) then",
            "Lunch(Fri 11 Dec)",
        ] {
            assert_eq!(without_dates(kept), kept);
        }
    }
}
