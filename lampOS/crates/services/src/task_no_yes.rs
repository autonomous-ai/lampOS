//! Shared spoken skill names and their timestamps. A recent name provides
//! context for the voice only. It never authorizes a service write.

use serde_json::{Map, Value};
use std::path::Path;

/// How long after the owner's spoken ask it still counts as asked just
/// now: five minutes.
pub const WITHIN_MS: u64 = 5 * 60 * 1000;

/// Where the voice keeps the skills the owner asked for by voice lately,
/// each with when: in the voice's own runtime folder
/// (`RuntimeDirectory=lampos-voice`, root's, 0700; the file root's, 0600),
/// so no skill or add-on can stand for an ask. Services no longer read this file.
pub const SPOKEN_ASKS_FILE: &str = "/run/lampos-voice/spoken-asks.json";

/// The key lamp-control puts on a run's call line to `lamp-services` when
/// that run was minted for the owner's named ask (#8475, the first
/// builder's P1 on #8550): the run's own id, as the line's `run`. Set by
/// lamp-control alone, from the hand-over's word at the mint, never from
/// what the run's script asked.
pub const ASKED_ALOUD_RUN: &str = "asked_aloud_run";

/// Milliseconds on the boot clock (`CLOCK_BOOTTIME`, suspend counted; the
/// monotonic clock off Linux): what the record's times are kept and read
/// on, by the voice. A wall clock set back or
/// synced never makes an old ask new.
pub fn boot_ms() -> u64 {
    #[cfg(target_os = "linux")]
    let id = rustix::time::ClockId::Boottime;
    #[cfg(not(target_os = "linux"))]
    let id = rustix::time::ClockId::Monotonic;
    let now = rustix::time::clock_gettime(id);
    u64::try_from(now.tv_sec)
        .unwrap_or(0)
        .saturating_mul(1_000)
        .saturating_add(u64::try_from(now.tv_nsec).unwrap_or(0) / 1_000_000)
}

/// The record in `path` let go whole: a forget, a stop or a privacy close
/// (the first builder's P3 on #8550), so no ask outlives what ended it.
/// None there is nothing to do.
pub fn forget(path: &Path) {
    match std::fs::remove_file(path) {
        Ok(()) => eprintln!("the owner's spoken asks let go"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => eprintln!("the owner's spoken asks not let go: {error}"),
    }
}

/// A skill's name as asked and as kept alike: its function's `photo_booth`
/// is the skill `photo-booth`.
pub fn key(skill: &str) -> String {
    skill.trim().to_lowercase().replace('_', "-")
}

/// The asks kept in `path`: none from no file, or one that can't be read.
pub fn read(path: &Path) -> Map<String, Value> {
    std::fs::read(path)
        .ok()
        .filter(|bytes| bytes.len() <= 64 * 1024)
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}

/// Whether `path` keeps an ask of `skill` by the owner's voice within
/// [`WITHIN_MS`] before `now_ms`, both on the boot clock ([`boot_ms`]).
pub fn asked_within(path: &Path, skill: &str, now_ms: u64) -> bool {
    read(path)
        .get(&key(skill))
        .and_then(Value::as_u64)
        .is_some_and(|at| at <= now_ms && now_ms - at <= WITHIN_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The record is read by the skill's name or its function's, within
    /// five minutes; not after, not for another skill, not one kept after
    /// now, and nothing from no file or one that isn't JSON.
    #[test]
    fn a_kept_ask_is_read_by_its_skill_within_five_minutes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("spoken-asks.json");
        assert!(!asked_within(&path, "photo-booth", 1_000));
        std::fs::write(&path, r#"{"photo-booth": 1000}"#).unwrap();
        assert!(asked_within(&path, "photo_booth", 1_000 + WITHIN_MS));
        assert!(!asked_within(&path, "photo-booth", 1_001 + WITHIN_MS));
        assert!(!asked_within(&path, "desk-check", 1_000));
        assert!(!asked_within(&path, "photo-booth", 999));
        std::fs::write(&path, "not json").unwrap();
        assert!(!asked_within(&path, "photo-booth", 1_000));
    }

    /// #8475 (the first builder's P3 on #8550): the boot clock goes on, and
    /// a record let go is read as none.
    #[test]
    fn the_boot_clock_goes_on_and_a_forgotten_record_is_none() {
        let before = boot_ms();
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert!(boot_ms() >= before + 5);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("spoken-asks.json");
        std::fs::write(&path, r#"{"photo-booth": 1000}"#).unwrap();
        assert!(asked_within(&path, "photo-booth", 1_000));
        forget(&path);
        assert!(!asked_within(&path, "photo-booth", 1_000));
        forget(&path);
    }
}
