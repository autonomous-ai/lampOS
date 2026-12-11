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
/// stored and shown keeps it. [`with_date_keys`] gives the date back as
/// keys only a date asked for matches.
pub fn without_dates(text: &str) -> std::borrow::Cow<'_, str> {
    let mut left = String::new();
    let mut copied = 0;
    written_dates(text, |open, close, _| {
        left.push_str(&text[copied..open]);
        copied = close + 1;
    });
    if copied == 0 {
        return std::borrow::Cow::Borrowed(text);
    }
    left.push_str(&text[copied..]);
    std::borrow::Cow::Owned(left)
}

/// [`without_dates`] with the date keys of `text` ([`date_keys`]) put
/// first, for the words a line is matched by on the lexical paths (the
/// memory's search index and its query, the voice's hit words and root
/// words): a dated keep "Dentist tomorrow (Fri 11 Dec)" and the ask "what
/// do I have on Friday?" both carry `0fri`, so they match, while "is the
/// sun out", "my friend" or a person called Thu or May carry no key.
pub fn with_date_keys(text: &str) -> std::borrow::Cow<'_, str> {
    let keys = date_keys(text);
    if keys.is_empty() {
        return without_dates(text);
    }
    std::borrow::Cow::Owned(format!("{} {}", keys.join(" "), without_dates(text)))
}

const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const FULL_DAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];
const FULL_MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
/// "thứ hai" to "thứ bảy" (Monday to Saturday), the word after "thứ".
const VI_DAYS: [&str; 6] = ["hai", "ba", "tư", "năm", "sáu", "bảy"];
/// A month's number word after "tháng": "tháng tư" is April. "mười" is
/// read with the word after it ("tháng mười hai" is December).
const VI_MONTHS: [(&str, u32); 11] = [
    ("giêng", 1),
    ("một", 1),
    ("hai", 2),
    ("ba", 3),
    ("tư", 4),
    ("bốn", 4),
    ("năm", 5),
    ("sáu", 6),
    ("bảy", 7),
    ("tám", 8),
    ("chín", 9),
];

/// The keys of the days and months `text` names as dates, each once, in
/// the order found: a weekday `0fri`, a month `0dec`, a day of a month
/// three characters ([`day_key`]). A written date suffix
/// ([`without_dates`]) gives all three of its day. In the rest of the text
/// only a date word counts, English or Vietnamese: a whole weekday or
/// month name ("friday", "december", "thứ sáu", "chủ nhật", "tháng mười
/// hai", "tháng 12"), and a written date ("11/12" day then month, "11
/// Dec", "December 11th", "ngày 11 tháng 12"). Never a short form alone
/// ("fri", "thu", "dec"), nor "may" without a day number by it: a name
/// ("Thu", "May") or "sun" is no date. Nor a Vietnamese ordinal ("lần thứ
/// hai", "tầng thứ ba", after lần, người, con, bước, năm, tầng, điều,
/// phần, cái or đứa), a clause opening "Thứ hai," (secondly), a "tháng"
/// with "lần" after its number ("mỗi tháng 2 lần"), "tháng năm"
/// (months and years) without a day number before it, a day a month
/// cannot have ("31/2"), "24/7", or a bare d/m of one digit each ("1/2",
/// "3/4", fractions) unless a date word comes before it ("on", "ngày").
/// Read from composed text, as speech-to-text gives it.
///
/// A key is "0" then lower-case letters ([`is_date_key`]): no word starts
/// with "0" and a letter, and no two keys share four first letters or
/// start one another (`date_keys_share_no_root`), so a matcher's prefix or
/// root comparison never joins two days, two months, or a key and a word.
/// Its limit: a written number like "0abc" would read as a key.
pub fn date_keys(text: &str) -> Vec<String> {
    read_dates(text).0
}

/// The words of `text` (lower-cased, as split there) that [`date_keys`]
/// read a date from: "friday", "thứ" and "sáu", "11/12". A ranking that
/// counts a key in their place counts a date once (lamp-memory's
/// `rank_match_first`).
pub fn date_words(text: &str) -> Vec<String> {
    read_dates(text).1
}

/// Whether `word` is one of [`date_keys`]' keys: "0" then three or two
/// lower-case ASCII letters.
pub fn is_date_key(word: &str) -> bool {
    matches!(word.len(), 3 | 4)
        && word.starts_with('0')
        && word[1..].bytes().all(|byte| byte.is_ascii_lowercase())
}

/// The keys of the dates the voice wrote in `text` (its written date
/// suffixes, [`without_dates`]) alone, not of a date its words name.
pub fn written_date_keys(text: &str) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    written_dates(text, |_, _, days| {
        for (weekday, day, month) in days {
            for key in [
                format!("0{}", DAYS[weekday]),
                format!("0{}", MONTHS[month as usize - 1]),
                day_key(day, month),
            ] {
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
        }
    });
    keys
}

/// The one rank lift a line gets for its written date (1 or 0), shared by
/// the voice's kept hits and lamp-memory's `rank_match_first`: 1 when the
/// ask names a day (a weekday or a date, not a month alone) and the
/// line's written date ([`written_date_keys`]) holds every date key asked
/// (`asked`, [`date_keys`] of the ask). "Dentist on Friday (Fri 11 Dec)"
/// is lifted for "Friday", whatever its words say too.
pub fn written_date_lift(asked: &[String], text: &str) -> usize {
    if !asked.iter().any(|key| !is_month_key(key)) {
        return 0;
    }
    let written = written_date_keys(text);
    usize::from(asked.iter().all(|key| written.contains(key)))
}

/// Whether `key` is a month's key ([`date_keys`]: `0dec`), which names no
/// day.
pub fn is_month_key(key: &str) -> bool {
    key.strip_prefix('0')
        .is_some_and(|month| MONTHS.contains(&month))
}

/// `text` without its written dates ([`without_dates`]) and without any
/// date key in it ([`is_date_key`]), each run of white space one space:
/// for a meaning search, which reads words, not keys.
pub fn without_date_keys(text: &str) -> String {
    without_dates(text)
        .split_whitespace()
        .filter(|word| !is_date_key(word))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The most days each month can have, February's in a leap year.
const MONTH_DAYS: [u32; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// [`date_keys`] and [`date_words`].
fn read_dates(text: &str) -> (Vec<String>, Vec<String>) {
    let mut keys: Vec<String> = Vec::new();
    let mut add = |key: String| {
        if !keys.contains(&key) {
            keys.push(key);
        }
    };
    written_dates(text, |_, _, days| {
        for (weekday, day, month) in days {
            add(format!("0{}", DAYS[weekday]));
            add(format!("0{}", MONTHS[month as usize - 1]));
            add(day_key(day, month));
        }
    });
    let lower = without_dates(text).to_lowercase();
    // Each word's byte span in `lower`, for the punctuation around it.
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut start = None;
    for (at, c) in lower.char_indices() {
        if c.is_alphanumeric() || c == '/' {
            start.get_or_insert(at);
        } else if let Some(from) = start.take() {
            spans.push((from, at));
        }
    }
    if let Some(from) = start {
        spans.push((from, lower.len()));
    }
    let words: Vec<&str> = spans.iter().map(|&(from, to)| &lower[from..to]).collect();
    // "Thứ hai, …" opening a clause after a "thứ nhất" earlier in the
    // text is "secondly", not Monday; without one it is the weekday.
    let secondly = |at: usize| {
        let listed = words[..at].windows(2).any(|pair| pair == ["thứ", "nhất"]);
        let opens = lower[..spans[at].0]
            .trim_end()
            .chars()
            .last()
            .is_none_or(|c| ".!?;:\n".contains(c));
        listed
            && opens
            && spans
                .get(at + 1)
                .is_some_and(|&(_, to)| lower[to..].starts_with(','))
    };
    let mut read: Vec<String> = Vec::new();
    let mut took = |from: usize, to: usize| {
        for word in &words[from..to] {
            if !read.iter().any(|known| known == word) {
                read.push((*word).to_owned());
            }
        }
    };
    let day_number = |word: Option<&&str>| {
        word.and_then(|word| {
            let digits = ["st", "nd", "rd", "th"]
                .iter()
                .find_map(|end| word.strip_suffix(end))
                .unwrap_or(word);
            number(digits, 31)
                .then(|| digits.parse::<u32>().ok())
                .flatten()
        })
    };
    let fits = |day: u32, month: u32| day <= MONTH_DAYS[month as usize - 1];
    for (at, word) in words.iter().enumerate() {
        let next = words.get(at + 1);
        let before = at.checked_sub(1).map(|at| words[at]);
        if let Some(weekday) = FULL_DAYS.iter().position(|day| day == word) {
            add(format!("0{}", DAYS[weekday]));
            took(at, at + 1);
        }
        let month = FULL_MONTHS
            .iter()
            .position(|month| month == word)
            .or_else(|| MONTHS.iter().position(|month| month == word))
            .map(|month| month as u32 + 1);
        if let Some(month) = month {
            let after = day_number(next).map(|day| (day, at + 2));
            let ahead = day_number(before.as_ref()).map(|day| (day, at - 1));
            if let Some((day, edge)) = after.or(ahead).filter(|(day, _)| fits(*day, month)) {
                add(format!("0{}", MONTHS[month as usize - 1]));
                add(day_key(day, month));
                took(edge.min(at), edge.max(at + 1));
            } else if *word != "may" && FULL_MONTHS.contains(word) {
                add(format!("0{}", MONTHS[month as usize - 1]));
                took(at, at + 1);
            }
        }
        if *word != "24/7"
            && let Some((day, month)) = word.split_once('/').and_then(|(day, rest)| {
                let month = rest.split('/').next()?;
                if !(number(day, 31) && number(month, 12)) {
                    return None;
                }
                let (day, month): (u32, u32) = (day.parse().ok()?, month.parse().ok()?);
                // A bare one-digit d/m is a fraction ("1/2") unless a date
                // word comes before it.
                let dated = matches!(
                    before,
                    Some("on" | "by" | "until" | "from" | "since" | "ngày" | "hôm" | "vào")
                );
                (fits(day, month) && (dated || day >= 10 || month >= 10)).then_some((day, month))
            })
        {
            add(day_key(day, month));
            took(at, at + 1);
        }
        // An ordinal ("lần thứ hai", "tầng thứ ba") is no weekday.
        if *word == "thứ"
            && !matches!(
                before,
                Some(
                    "lần"
                        | "người"
                        | "con"
                        | "bước"
                        | "năm"
                        | "tầng"
                        | "điều"
                        | "phần"
                        | "cái"
                        | "đứa"
                )
            )
            && !secondly(at)
            && let Some(weekday) = next.and_then(|next| {
                VI_DAYS.iter().position(|day| day == next).or_else(|| {
                    (number(next, 7) && *next != "1")
                        .then(|| next.parse::<usize>().ok().map(|n| n - 2))
                        .flatten()
                })
            })
        {
            add(format!("0{}", DAYS[weekday]));
            took(at, at + 2);
        }
        if *word == "chủ" && next == Some(&"nhật") {
            add("0sun".to_owned());
            took(at, at + 2);
        }
        let day = day_number(before.as_ref());
        if *word == "tháng"
            && let Some((month, width)) = next.and_then(|next| {
                if *next == "mười" {
                    return Some(match words.get(at + 2) {
                        Some(&"một") => (11, 3),
                        Some(&"hai") => (12, 3),
                        _ => (10, 2),
                    });
                }
                if *next == "chạp" {
                    return Some((12, 2));
                }
                // "tháng năm" is also "months and years": May only with a
                // day number before it.
                if *next == "năm" && day.is_none() {
                    return None;
                }
                VI_MONTHS
                    .iter()
                    .find(|(name, _)| name == next)
                    .map(|(_, month)| (*month, 2))
                    .or_else(|| {
                        number(next, 12)
                            .then(|| next.parse().ok().map(|m| (m, 2)))
                            .flatten()
                    })
            })
            // "mỗi tháng 2 lần" is twice a month, no month ("N lần một
            // tháng" has no number after "tháng" to read).
            && !(before == Some("mỗi") && words.get(at + width) == Some(&"lần"))
        {
            add(format!("0{}", MONTHS[month as usize - 1]));
            took(at, at + width);
            if let Some(day) = day.filter(|day| fits(*day, month)) {
                add(day_key(day, month));
                let from = if at >= 2 && matches!(words[at - 2], "ngày" | "mùng" | "mồng") {
                    at - 2
                } else {
                    at - 1
                };
                took(from, at);
            }
        }
    }
    (keys, read)
}

/// A day of a month's key ([`date_keys`]): "0" and two letters for the
/// day's place in the year (31 a month), the first from letters no weekday
/// or month key starts with, the second never an `s` (a plural ending a
/// matcher may take off), so it shares no root with any other key.
fn day_key(day: u32, month: u32) -> String {
    const FIRST: &[u8] = b"bceghiklpqruvxyz";
    const SECOND: &[u8] = b"abcdefghijklmnopqrtuvwxyz";
    let at = ((month - 1) * 31 + day - 1) as usize;
    format!(
        "0{}{}",
        char::from(FIRST[at / SECOND.len()]),
        char::from(SECOND[at % SECOND.len()])
    )
}

/// Whether `text` is a number from 1 to `most` in one or two ASCII digits.
fn number(text: &str, most: u32) -> bool {
    (1..=2).contains(&text.len())
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && text.parse().is_ok_and(|n: u32| (1..=most).contains(&n))
}

/// Calls `found(open, close, days)` for each written date in `text`, in
/// order: the byte offsets of its " (" and ")", and each day it holds as
/// (weekday from Monday 0, day, month).
fn written_dates(text: &str, mut found: impl FnMut(usize, usize, Vec<(usize, u32, u32)>)) {
    let mut from = 0;
    while let Some(open) = text[from..].find(" (").map(|at| from + at) {
        from = open + 2;
        let Some(close) = text[from..].find(')').map(|at| from + at) else {
            break;
        };
        let inner = &text[from..close];
        let days: Option<Vec<_>> = (inner.split('–').count() <= 2)
            .then(|| inner.split('–').map(written_day).collect())
            .flatten();
        if let Some(days) = days {
            found(open, close, days);
            from = close + 1;
        }
    }
}

/// One day as [`without_dates`] reads it: (weekday from Monday 0, day,
/// month), or none.
fn written_day(part: &str) -> Option<(usize, u32, u32)> {
    // As written lower-cased, and without accents.
    const VI_WRITTEN: [&str; 14] = [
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
    let part = part.to_lowercase();
    if let Some((day, date)) = part.rsplit_once(' ')
        && let Some(weekday) = VI_WRITTEN.iter().position(|known| *known == day)
    {
        let (date, month) = date.split_once('/')?;
        if !(number(date, 31) && number(month, 12)) {
            return None;
        }
        return Some((weekday % 7, date.parse().ok()?, month.parse().ok()?));
    }
    match part.split(' ').collect::<Vec<_>>()[..] {
        [day, date, month] if number(date, 31) => Some((
            DAYS.iter().position(|known| *known == day)?,
            date.parse().ok()?,
            MONTHS.iter().position(|known| *known == month)? as u32 + 1,
        )),
        _ => None,
    }
}

#[cfg(test)]
mod written_date_tests {
    use super::{
        DAYS, MONTHS, date_keys, date_words, day_key, is_date_key, is_month_key, with_date_keys,
        without_date_keys, without_dates,
    };

    /// No key from a Vietnamese ordinal, "tháng năm" (months and years)
    /// without a day number, a fraction, "24/7", or a day a month cannot
    /// have; each of them with a date around it still gives its key.
    #[test]
    fn date_keys_read_no_ordinal_fraction_or_impossible_day() {
        for text in [
            "lần thứ hai rồi",
            "con thứ ba của tôi",
            "người thứ năm",
            "bước thứ sáu",
            "mấy tháng năm nay",
            "open 24/7",
            "add 1/2 cup",
            "3/4 of them",
            "on 31/2",
        ] {
            assert!(date_keys(text).is_empty(), "{text}: {:?}", date_keys(text));
        }
        assert_eq!(date_keys("February 30th"), ["0feb"]);
        assert_eq!(
            date_keys("ngày 1 tháng năm"),
            ["0may", day_key(1, 5).as_str()]
        );
        assert_eq!(date_keys("on 3/4"), [day_key(3, 4)]);
        assert_eq!(date_keys("thứ hai tuần sau"), ["0mon"]);
        for text in [
            "năm thứ hai đại học",
            "tầng thứ ba",
            "điều thứ tư là",
            "phần thứ năm",
            "cái thứ sáu",
            "đứa thứ bảy",
            "Thứ nhất là giá. Thứ hai, tôi muốn nói thêm",
            "Thứ nhất, nhanh. Tốt. Thứ ba, đừng quên",
            "mỗi tháng 2 lần",
            "2 lần một tháng",
        ] {
            assert!(date_keys(text).is_empty(), "{text}: {:?}", date_keys(text));
        }
        assert_eq!(date_keys("Thứ hai tôi đi khám"), ["0mon"]);
        // Without a "thứ nhất" before it, "Thứ hai," opening a line is
        // Monday (speech-to-text puts commas in).
        assert_eq!(date_keys("Thứ hai, tôi đi khám"), ["0mon"]);
        assert_eq!(date_keys("Thứ sáu, nhớ mang ô"), ["0fri"]);
        assert_eq!(date_keys("tháng 12 lần trước"), ["0dec"]);
        assert_eq!(date_keys("tháng 12 lần đầu"), ["0dec"]);
        assert_eq!(
            super::written_date_keys("Dentist on Friday (Fri 11 Dec)"),
            ["0fri", "0dec", day_key(11, 12).as_str()]
        );
        let friday = date_keys("what do I have on Friday?");
        assert_eq!(
            super::written_date_lift(&friday, "Dentist on Friday (Fri 11 Dec)"),
            1
        );
        assert_eq!(super::written_date_lift(&friday, "Maybe Friday works"), 0);
        assert_eq!(
            super::written_date_lift(&date_keys("December"), "Lunch (Fri 11 Dec)"),
            0
        );
        assert_eq!(
            super::written_date_lift(&date_keys("Friday 11 December"), "Plumber (Fri 18 Dec)"),
            0
        );
        assert_eq!(date_keys("thứ sáu tuần sau"), ["0fri"]);
        assert_eq!(date_keys("chủ nhật này"), ["0sun"]);
        assert_eq!(date_keys("thứ 6 nhé"), ["0fri"]);
        assert_eq!(date_keys("11 tháng 12"), ["0dec", day_key(11, 12).as_str()]);
        assert_eq!(
            date_keys("mùng 5 tháng 1"),
            ["0jan", day_key(5, 1).as_str()]
        );
        assert!(is_month_key("0dec") && !is_month_key("0fri") && !is_month_key(&day_key(11, 12)));
        let mut words = date_words("ngày 11 tháng 12, thứ sáu");
        words.sort();
        assert_eq!(words, ["11", "12", "ngày", "sáu", "tháng", "thứ"]);
        assert_eq!(date_words("what did I have on Friday?"), ["friday"]);
        assert!(date_words("is the sun out").is_empty());
        for key in ["0fri", "0dec", "0yb"] {
            assert!(is_date_key(key), "{key}");
        }
        for word in ["0", "007", "0abcd", "fri", "0Fri"] {
            assert!(!is_date_key(word), "{word}");
        }
        assert_eq!(
            without_date_keys("0fri 0yb   Dentist tomorrow (Fri 11 Dec)"),
            "Dentist tomorrow"
        );
    }

    /// A dated keep and an ask that names its day or month as a date carry
    /// the same key; a name, a short form or "sun" carries none.
    #[test]
    fn date_keys_join_a_date_asked_and_a_date_kept() {
        let dec11 = day_key(11, 12);
        let may1 = day_key(1, 5);
        for (text, keys) in [
            (
                "Dentist tomorrow (Fri 11 Dec)",
                vec!["0fri", "0dec", &dec11],
            ),
            (
                "Khám răng ngày mai (thứ Sáu 11/12)",
                vec!["0fri", "0dec", &dec11],
            ),
            ("hop (thu sau 11/12)", vec!["0fri", "0dec", &dec11]),
            ("what did I have on Friday?", vec!["0fri"]),
            ("anything in December?", vec!["0dec"]),
            ("thứ sáu có lịch gì?", vec!["0fri"]),
            ("thứ 6 có gì", vec!["0fri"]),
            ("chủ nhật này", vec!["0sun"]),
            ("lịch tháng mười hai", vec!["0dec"]),
            ("lịch tháng mười", vec!["0oct"]),
            ("tháng 12 có gì", vec!["0dec"]),
            ("ngày 11 tháng 12", vec!["0dec", &dec11]),
            ("what is on 11/12?", vec![&dec11]),
            ("what about Dec 11th", vec!["0dec", &dec11]),
            ("on 1 May", vec!["0may", &may1]),
        ] {
            assert_eq!(date_keys(text), keys, "{text}");
        }
        for text in [
            "is the sun out",
            "what did my friend Thu say",
            "May called about the shop",
            "I may go later",
            "fri dec thu sun",
            "room 4B, level 3",
            "Pick up the kids (school ends 3:30)",
        ] {
            assert!(date_keys(text).is_empty(), "{text}: {:?}", date_keys(text));
        }
        assert_eq!(
            with_date_keys("Dentist tomorrow (Fri 11 Dec)"),
            format!("0fri 0dec {dec11} Dentist tomorrow")
        );
        assert_eq!(with_date_keys("Parking (level 3)"), "Parking (level 3)");
    }

    /// No two keys share four first letters, nor is one the start of
    /// another: the voice's `same_root` and the memory's prefix search
    /// never join two days or two months.
    #[test]
    fn date_keys_share_no_root() {
        let mut keys: Vec<String> = DAYS.iter().map(|day| format!("0{day}")).collect();
        keys.extend(MONTHS.iter().map(|month| format!("0{month}")));
        for month in 1..=12 {
            keys.extend((1..=31).map(|day| day_key(day, month)));
        }
        for (at, one) in keys.iter().enumerate() {
            for other in &keys[at + 1..] {
                let shared = one
                    .chars()
                    .zip(other.chars())
                    .take_while(|(a, b)| a == b)
                    .count();
                assert!(
                    shared < 4 && shared < one.len().min(other.len()),
                    "{one} {other}"
                );
            }
        }
    }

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
