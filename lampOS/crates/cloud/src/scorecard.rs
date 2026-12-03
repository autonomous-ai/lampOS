//! The nightly scorecard's uploader (#9115): the lamp sends each completed
//! night's `measurements.json`, as the lamp-side collector wrote it, to the
//! fleet scorecard. Off unless `LAMP_SCORECARD_UPLOAD=on`, with
//! `LAMP_CLOUD=on` and `LAMP_REPORTS=on`, and then only while the person's
//! reports choice is on (`docs/cloud.md`, "The nightly scorecard upload").
//!
//! The collector owns `days/YYYY-MM-DD/` under [`ROOT`]; this module only
//! reads `measurements.json` there, at send time, and sends its bytes as
//! they are. It writes two things and nothing else ([`writable`]):
//!
//! - [`IDENTITY`], `{"schema":"lamp-scorecard-identity/1","lampId":"lamp-XXXX"}`,
//!   the lamp's own hardware name and no credential, mode 0644, written as
//!   a temporary file renamed into place, at start and after each sign-in;
//! - [`UPLOADS`]: one `YYYY-MM-DD.json` per finished night,
//!   `{"night","state":"stored"|"refused","code","at"}`, and
//!   [`WINDOW_FILE`], this window's tries, so a restart does not reset them.
//!
//! When it sends ([`Uploader::pass`]): in the night window, 03:00 to 06:00
//! local, after 20 minutes of quiet with the privacy slide open
//! ([`night`]), cancelled by activity or a privacy close. Before each send
//! the reports choice is read again; while it is off nothing is sent and
//! `uploads/` is deleted. A night that started before the latest "on" is
//! never sent. Oldest night first, at most [`MOST_TRIES_A_NIGHT`] tries of
//! one night and [`MOST_SENDS_A_WINDOW`] sends in one window.
//!
//! What each answer does ([`answer`]):
//!
//! | Answer | Uploader does |
//! |---|---|
//! | 200 with `enabled: true` | `stored`, final |
//! | 200 with `enabled: false` | keep, no state; the window ends |
//! | 400, 413, 415 | `refused`, final; only the code is logged |
//! | 401, 429 (its `Retry-After` kept), 5xx, no network | keep; the next window tries again |
//!
//! Nothing of a file's contents is logged: only the night's date and the
//! answer's status code.
use std::collections::BTreeMap;
use std::fs;
use std::future::Future;
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::reports::Consent;

pub mod night;
mod real;

pub use real::{Real, run};

/// `on` sends the nights, with `LAMP_CLOUD` and `LAMP_REPORTS`.
pub const ENVIRONMENT: &str = "LAMP_SCORECARD_UPLOAD";
/// The scorecard's folder; the collector's unit makes it (lampos, 0700).
pub const ROOT: &str = "/var/lib/lampos-scorecard";
/// The identity file, in [`ROOT`].
pub const IDENTITY: &str = "identity.json";
/// The identity file's temporary name while it is written, in [`ROOT`].
pub const IDENTITY_TEMPORARY: &str = ".identity.json.tmp";
/// The identity file's schema.
pub const IDENTITY_SCHEMA: &str = "lamp-scorecard-identity/1";
/// The collector's nights, in [`ROOT`]: read only.
pub const DAYS: &str = "days";
/// The one file of a night that is sent.
pub const MEASUREMENTS: &str = "measurements.json";
/// The uploader's own state, in [`ROOT`].
pub const UPLOADS: &str = "uploads";
/// This window's tries, in [`UPLOADS`].
pub const WINDOW_FILE: &str = "window.json";
/// Where a night goes, above the backend's origin.
pub const PATH: &str = "/api/v1/ai/scorecard/measurements";
/// The most bytes of one night's file: the backend's own limit.
pub const MOST_BYTES: u64 = 256 * 1_024;
/// The most nights listed in [`DAYS`]: the collector keeps seven.
pub const MOST_DAYS: usize = 32;
/// Tries of one night in one window.
pub const MOST_TRIES_A_NIGHT: u8 = 2;
/// Sends in one window, all nights together: the backend takes six a day.
pub const MOST_SENDS_A_WINDOW: u8 = 6;
/// Before a night's second try in the same window, after a 5xx or no
/// network.
pub const RETRY_PAUSE: Duration = Duration::from_secs(30);
/// A `429` with no `Retry-After` the lamp can read waits this long.
pub const RETRY_AFTER_DEFAULT: Duration = Duration::from_secs(60 * 60);
/// The longest `Retry-After` taken.
pub const RETRY_AFTER_MOST: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// The most bytes of an answer read: only a 200's `enabled` is read.
pub const MOST_ANSWER_BYTES: usize = 16 * 1_024;

/// Whether the switch is on.
pub fn on_from_environment() -> bool {
    std::env::var(ENVIRONMENT).is_ok_and(|value| value == "on")
}

/// A lamp's own hardware name, as its hostname is: `lamp-` then 1 to 32
/// lowercase letters and digits.
pub fn lamp_id(hostname: &str) -> Option<&str> {
    let name = hostname.trim();
    let rest = name.strip_prefix("lamp-")?;
    ((1..=32).contains(&rest.len())
        && rest
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase()))
    .then_some(name)
}

/// The identity file's bytes: exactly its two keys, in the pinned order.
/// `lamp_id` is one [`lamp_id`] took, letters, digits and `-` only.
pub fn identity_bytes(lamp_id: &str) -> Vec<u8> {
    format!("{{\"schema\":\"{IDENTITY_SCHEMA}\",\"lampId\":\"{lamp_id}\"}}").into_bytes()
}

/// A night's name: `YYYY-MM-DD`, a real date in this century.
pub fn night_name(name: &str) -> Option<Date> {
    (name.len() == 10 && name.starts_with("20"))
        .then(|| name.parse::<Date>().ok())
        .flatten()
}

/// What one send was answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// 200 with `enabled: true`: kept by the backend. Final.
    Stored,
    /// 200 with `enabled: false`: collection is not on yet. Keep the night.
    NotOn,
    /// 400, 413 or 415: refused. Final, never sent again.
    Refused(u16),
    /// 401, 5xx, any other status, an unread 200 or no network (0): keep
    /// the night and try at the next window.
    Keep(u16),
    /// 429: keep the night, and send nothing before this many seconds.
    Later(u64),
}

/// The answer to a send of a night, from its status, its `Retry-After` and
/// its body (read only for a 200's `enabled`, at the top or under `data`).
pub fn answer(status: u16, retry_after: Option<&str>, body: &[u8]) -> Answer {
    match status {
        200 => {
            let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            let enabled = value
                .get("enabled")
                .or_else(|| value.get("data").and_then(|data| data.get("enabled")));
            match enabled.and_then(Value::as_bool) {
                Some(true) => Answer::Stored,
                Some(false) => Answer::NotOn,
                None => Answer::Keep(status),
            }
        }
        400 | 413 | 415 => Answer::Refused(status),
        429 => {
            let wait = retry_after
                .and_then(|value| value.trim().parse::<u64>().ok())
                .map_or(RETRY_AFTER_DEFAULT, Duration::from_secs)
                .clamp(Duration::from_secs(1), RETRY_AFTER_MOST);
            Answer::Later(wait.as_secs())
        }
        _ => Answer::Keep(status),
    }
}

/// A night's final state, as [`UPLOADS`] keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub night: String,
    /// `stored` or `refused`.
    pub state: String,
    /// The answer's HTTP status.
    pub code: u16,
    /// When, RFC 3339 UTC.
    pub at: String,
}

/// This window's tries, as [`WINDOW_FILE`] keeps them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Window {
    /// The window's local date.
    pub window: String,
    /// Sends in this window.
    pub sends: u8,
    /// Tries of each night in this window.
    pub tries: BTreeMap<String, u8>,
    /// An answer ended this window: nothing more is sent in it.
    pub done: bool,
    /// A `429`'s `Retry-After`: nothing is sent before this, wall ms.
    pub not_before_ms: u64,
}

/// What a pass did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The reports choice is off: nothing sent, `uploads/` deleted.
    Off,
    /// Nothing waits to be sent.
    Nothing,
    /// The night gate closed, or the choice changed, before a send.
    Cancelled,
    /// The window's sends or tries are spent, or an answer ended it.
    Ended,
}

/// What a pass needs of the lamp: the clock, the night gate, the person's
/// reports choice, the zone and the backend.
pub trait Lamp {
    /// Wall clock, ms since 1970 UTC.
    fn now_ms(&mut self) -> u64;
    /// Whether the night gate admits a send now: in the window, quiet for
    /// 20 minutes, the slide open. Looked at again at each call.
    fn admits(&mut self) -> bool;
    /// The reports choice, read now from where it is kept.
    fn consent(&mut self) -> Consent;
    /// The lamp's zone now.
    fn zone(&mut self) -> TimeZone;
    /// One send of `night`'s bytes.
    fn post(&mut self, night: &str, body: Vec<u8>) -> impl Future<Output = Answer>;
    /// Waits.
    fn pause(&mut self, wait: Duration) -> impl Future<Output = ()>;
    /// One line for the journal.
    fn say(&mut self, line: &str);
}

/// The day an "on" was given, in the lamp's zone: a night on or before it
/// started before the "on" and is never sent. None with no time kept (a
/// yes by default, or a choice kept before times were); an error for a
/// time that can't be read, which sends nothing.
pub fn fence(consent: &Consent, zone: &TimeZone) -> Result<Option<Date>, &'static str> {
    match consent.since.as_deref() {
        None => Ok(None),
        Some(since) => since
            .parse::<jiff::Timestamp>()
            .map(|at| Some(at.to_zoned(zone.clone()).date()))
            .map_err(|_| "the reports choice's time can't be read"),
    }
}

/// Whether the uploader may write `path`: the identity file and its
/// temporary name, and [`UPLOADS`] and the files directly in it. Never
/// anything under [`DAYS`], nor the collector's ledger.
pub fn writable(root: &Path, path: &Path) -> bool {
    let uploads = root.join(UPLOADS);
    path == root.join(IDENTITY)
        || path == root.join(IDENTITY_TEMPORARY)
        || path == uploads
        || (path.parent() == Some(uploads.as_path())
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| !name.is_empty() && !name.contains('/')))
}

fn refused_write(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("the scorecard uploader never writes {}", path.display()),
    )
}

/// `bytes` at `path` with `mode`: a temporary file in the same folder,
/// synced, renamed over it, the folder synced. Both names are checked by
/// [`writable`].
fn write_whole(
    root: &Path,
    temporary: &Path,
    path: &Path,
    bytes: &[u8],
    mode: u32,
) -> io::Result<()> {
    for name in [temporary, path] {
        if !writable(root, name) {
            return Err(refused_write(name));
        }
    }
    match fs::remove_file(temporary) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(temporary)?;
    // The process's umask never narrows or widens the pinned mode.
    file.set_permissions(fs::Permissions::from_mode(mode))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temporary, path)?;
    if let Some(parent) = path.parent() {
        fs::File::open(parent)?.sync_all()?;
    }
    Ok(())
}

/// The uploader: the scorecard's folder, and what it writes there.
#[derive(Clone, Debug)]
pub struct Uploader {
    root: PathBuf,
}

impl Uploader {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn uploads(&self) -> PathBuf {
        self.root.join(UPLOADS)
    }

    /// Writes the identity file for `lamp_id`, `lampos:lampos` (this
    /// process's own user) and 0644, by a temporary file renamed into
    /// place. Nothing when the scorecard's folder isn't there: the
    /// collector's unit makes it.
    pub fn write_identity(&self, lamp_id: &str) -> io::Result<()> {
        if self::lamp_id(lamp_id) != Some(lamp_id) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a lamp's own name",
            ));
        }
        if !fs::symlink_metadata(&self.root)?.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the scorecard's folder is not a folder",
            ));
        }
        write_whole(
            &self.root,
            &self.root.join(IDENTITY_TEMPORARY),
            &self.root.join(IDENTITY),
            &identity_bytes(lamp_id),
            0o644,
        )
    }

    /// The collector's nights, oldest first: only names that are dates and
    /// folders (no link), at most [`MOST_DAYS`]. None there is none.
    pub fn nights(&self) -> io::Result<Vec<String>> {
        let days = self.root.join(DAYS);
        let entries = match fs::read_dir(&days) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut nights = Vec::new();
        for entry in entries.take(MOST_DAYS * 2) {
            let entry = entry?;
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if night_name(&name).is_some() && entry.file_type()?.is_dir() {
                nights.push(name);
            }
        }
        nights.sort();
        nights.truncate(MOST_DAYS);
        Ok(nights)
    }

    /// A night's `measurements.json`, read now: a regular file, not a link,
    /// at most [`MOST_BYTES`], unchanged while read. Its bytes as they are.
    pub fn read_night(&self, night: &str) -> io::Result<Vec<u8>> {
        if night_name(night).is_none() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a night"));
        }
        let folder = self.root.join(DAYS).join(night);
        if !fs::symlink_metadata(&folder)?.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a night that is not a folder",
            ));
        }
        let mut file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(
                (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
            )
            .open(folder.join(MEASUREMENTS))?;
        let before = file.metadata()?;
        if !before.is_file() || before.len() > MOST_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a night's file is not a bounded regular file",
            ));
        }
        let mut bytes = Vec::new();
        (&mut file).take(MOST_BYTES + 1).read_to_end(&mut bytes)?;
        let after = file.metadata()?;
        if bytes.len() as u64 != before.len() || after.len() != before.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a night's file changed while it was read",
            ));
        }
        Ok(bytes)
    }

    /// A night's final state, as kept.
    pub fn state(&self, night: &str) -> Option<State> {
        let path = self.uploads().join(format!("{night}.json"));
        serde_json::from_slice(&fs::read(path).ok()?).ok()
    }

    /// Whether a night has a final state: any file there is final.
    pub fn finished(&self, night: &str) -> bool {
        fs::symlink_metadata(self.uploads().join(format!("{night}.json"))).is_ok()
    }

    fn make_uploads(&self) -> io::Result<()> {
        let uploads = self.uploads();
        if !writable(&self.root, &uploads) {
            return Err(refused_write(&uploads));
        }
        match fs::symlink_metadata(&uploads) {
            Ok(meta) if meta.is_dir() => Ok(()),
            Ok(_) => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "uploads is not a folder",
            )),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                fs::DirBuilder::new().mode(0o700).create(&uploads)?;
                fs::set_permissions(&uploads, fs::Permissions::from_mode(0o700))
            }
            Err(error) => Err(error),
        }
    }

    fn write_in_uploads(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.make_uploads()?;
        let uploads = self.uploads();
        write_whole(
            &self.root,
            &uploads.join(format!(".{name}.tmp")),
            &uploads.join(name),
            bytes,
            0o600,
        )
    }

    /// Keeps a night's final state.
    pub fn finish(&self, state: &State) -> io::Result<()> {
        if night_name(&state.night).is_none() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a night"));
        }
        let bytes = serde_json::to_vec(state).map_err(io::Error::other)?;
        self.write_in_uploads(&format!("{}.json", state.night), &bytes)
    }

    /// This window's tries; a new window, or a file that can't be read,
    /// starts at none, keeping a `Retry-After` still ahead.
    pub fn window(&self, window: &str) -> Window {
        let kept: Option<Window> = fs::read(self.uploads().join(WINDOW_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        match kept {
            Some(kept) if kept.window == window => kept,
            kept => Window {
                window: window.to_owned(),
                not_before_ms: kept.map_or(0, |kept| kept.not_before_ms),
                ..Window::default()
            },
        }
    }

    fn keep_window(&self, window: &Window) -> io::Result<()> {
        let bytes = serde_json::to_vec(window).map_err(io::Error::other)?;
        self.write_in_uploads(WINDOW_FILE, &bytes)
    }

    /// Deletes the state of each night the collector no longer keeps.
    /// Returns how many.
    pub fn prune(&self) -> io::Result<usize> {
        let uploads = self.uploads();
        let entries = match fs::read_dir(&uploads) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(error),
        };
        let kept = self.nights()?;
        let mut removed = 0;
        for entry in entries.take(MOST_DAYS * 4) {
            let entry = entry?;
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let Some(night) = name.strip_suffix(".json") else {
                continue;
            };
            if night_name(night).is_some() && !kept.iter().any(|kept| kept == night) {
                let path = uploads.join(&name);
                if !writable(&self.root, &path) {
                    return Err(refused_write(&path));
                }
                fs::remove_file(path)?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Deletes `uploads/` whole: reports are off.
    pub fn forget(&self) -> io::Result<bool> {
        let uploads = self.uploads();
        if !writable(&self.root, &uploads) {
            return Err(refused_write(&uploads));
        }
        match fs::symlink_metadata(&uploads) {
            Ok(meta) if meta.is_dir() => fs::remove_dir_all(&uploads).map(|()| true),
            Ok(_) => fs::remove_file(&uploads).map(|()| true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// One pass in the window dated `window`: each night not yet finished,
    /// oldest first, that started after the latest "on", sent while the
    /// gate admits it and the choice stays on.
    pub async fn pass(&self, window: &str, lamp: &mut impl Lamp) -> Outcome {
        let first = lamp.consent();
        if !first.share {
            self.stop(lamp);
            return Outcome::Off;
        }
        if let Err(error) = self.prune() {
            lamp.say(&format!(
                "scorecard: the kept states could not be tidied ({})",
                error.kind()
            ));
        }
        let mut tries = self.window(window);
        if tries.done || lamp.now_ms() < tries.not_before_ms {
            return Outcome::Ended;
        }
        let zone = lamp.zone();
        let Ok(fence) = fence(&first, &zone) else {
            lamp.say("scorecard: the reports choice's time can't be read: nothing is sent");
            return Outcome::Nothing;
        };
        let nights = match self.nights() {
            Ok(nights) => nights,
            Err(error) => {
                lamp.say(&format!(
                    "scorecard: the nights can't be listed ({})",
                    error.kind()
                ));
                return Outcome::Nothing;
            }
        };
        let waiting: Vec<String> = nights
            .into_iter()
            .filter(|night| !self.finished(night))
            .filter(|night| night_name(night).is_some_and(|date| fence.is_none_or(|on| date > on)))
            .collect();
        if waiting.is_empty() {
            return Outcome::Nothing;
        }
        for night in waiting {
            loop {
                let tried = tries.tries.get(&night).copied().unwrap_or(0);
                if tries.sends >= MOST_SENDS_A_WINDOW || tried >= MOST_TRIES_A_NIGHT {
                    tries.done = true;
                    let _ = self.keep_window(&tries);
                    return Outcome::Ended;
                }
                // The gate and the choice, read again before the file.
                if !lamp.admits() {
                    return Outcome::Cancelled;
                }
                if let Some(outcome) = self.still_on(lamp, &first) {
                    return outcome;
                }
                let bytes = match self.read_night(&night) {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        lamp.say(&format!(
                            "scorecard: night {night} can't be read ({}): left for the collector",
                            error.kind()
                        ));
                        break;
                    }
                };
                // And again right before it goes: nothing read before a stop
                // is sent after it.
                if !lamp.admits() {
                    return Outcome::Cancelled;
                }
                if let Some(outcome) = self.still_on(lamp, &first) {
                    return outcome;
                }
                // The try is kept before it is made, so a restart can't add one.
                tries.sends += 1;
                tries.tries.insert(night.clone(), tried + 1);
                if self.keep_window(&tries).is_err() {
                    lamp.say("scorecard: this window's tries can't be kept: nothing is sent");
                    return Outcome::Ended;
                }
                let answer = lamp.post(&night, bytes).await;
                let now_ms = lamp.now_ms();
                match answer {
                    Answer::Stored | Answer::Refused(_) => {
                        let (state, code) = match answer {
                            Answer::Refused(code) => ("refused", code),
                            _ => ("stored", 200),
                        };
                        let kept = State {
                            night: night.clone(),
                            state: state.to_owned(),
                            code,
                            at: rfc3339(now_ms),
                        };
                        match self.finish(&kept) {
                            Ok(()) => {
                                lamp.say(&format!("scorecard: night {night} {state} ({code})"))
                            }
                            Err(error) => lamp.say(&format!(
                                "scorecard: night {night} {state} ({code}), not kept ({})",
                                error.kind()
                            )),
                        }
                        break;
                    }
                    Answer::NotOn => {
                        lamp.say(&format!(
                            "scorecard: night {night} kept: the scorecard does not take nights yet"
                        ));
                        tries.done = true;
                        let _ = self.keep_window(&tries);
                        return Outcome::Ended;
                    }
                    Answer::Later(seconds) => {
                        lamp.say(&format!(
                            "scorecard: night {night} kept (429): nothing for {seconds} s"
                        ));
                        tries.done = true;
                        tries.not_before_ms = now_ms.saturating_add(seconds.saturating_mul(1_000));
                        let _ = self.keep_window(&tries);
                        return Outcome::Ended;
                    }
                    Answer::Keep(code) => {
                        let why = if code == 0 {
                            "no network".to_owned()
                        } else {
                            code.to_string()
                        };
                        lamp.say(&format!("scorecard: night {night} kept ({why})"));
                        // A 5xx or no network gets its second try after a
                        // pause; anything else waits for the next window.
                        if (code != 0 && code < 500) || tried + 1 >= MOST_TRIES_A_NIGHT {
                            tries.done = true;
                            let _ = self.keep_window(&tries);
                            return Outcome::Ended;
                        }
                        lamp.pause(RETRY_PAUSE).await;
                    }
                }
            }
        }
        Outcome::Nothing
    }

    /// The choice read again: `Some` ends the pass (off, or a newer choice
    /// than the pass began with).
    fn still_on(&self, lamp: &mut impl Lamp, first: &Consent) -> Option<Outcome> {
        let now = lamp.consent();
        if !now.share {
            self.stop(lamp);
            return Some(Outcome::Off);
        }
        (now.since != first.since).then_some(Outcome::Cancelled)
    }

    /// Reports are off: `uploads/` is deleted.
    pub fn stop(&self, lamp: &mut impl Lamp) {
        match self.forget() {
            Ok(true) => lamp.say("scorecard: reports are off: the upload states are deleted"),
            Ok(false) => {}
            Err(error) => lamp.say(&format!(
                "scorecard: reports are off, and the upload states could not be deleted ({})",
                error.kind()
            )),
        }
    }
}

/// `ms` as RFC 3339 UTC, to the second.
pub fn rfc3339(ms: u64) -> String {
    i64::try_from(ms / 1_000)
        .ok()
        .and_then(|s| jiff::Timestamp::from_second(s).ok())
        .map_or_else(String::new, |at| {
            at.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
        })
}

/// The URL a night goes to, above the account's backend origin.
pub fn url(base: &str, night: &str) -> Option<String> {
    let origin = reqwest::Url::parse(base.trim())
        .ok()
        .filter(|url| url.has_host())?
        .origin()
        .ascii_serialization();
    night_name(night).map(|_| format!("{origin}{PATH}?night={night}"))
}

/// One send, with the lamp's key: the answer's status, `Retry-After` and a
/// bounded body. The key is only in the request's header.
pub async fn post(client: &reqwest::Client, url: &str, key: &str, body: Vec<u8>) -> Answer {
    let Ok(response) = client
        .post(url)
        .header("authorization", format!("Bearer {key}"))
        .header("content-type", "application/json")
        .body(body)
        .send()
        .await
    else {
        return Answer::Keep(0);
    };
    let status = response.status().as_u16();
    let retry_after = response
        .headers()
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    if status != 200 {
        return answer(status, retry_after.as_deref(), &[]);
    }
    if response
        .content_length()
        .is_some_and(|length| length > MOST_ANSWER_BYTES as u64)
    {
        return Answer::Keep(status);
    }
    match response.bytes().await {
        Ok(bytes) if bytes.len() <= MOST_ANSWER_BYTES => answer(status, None, &bytes),
        _ => Answer::Keep(status),
    }
}

#[cfg(test)]
mod tests;
