//! Pure calendar and continuously observed quiet-time policy.
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use serde::{Deserialize, Serialize};

pub const QUIET_MS: u64 = 20 * 60 * 1000;
pub const STATE_MS: u64 = 3_000;
pub const REPORTS_MS: u64 = 15_000;
pub const CHECK_MS: u64 = 20;
pub const NIGHT_BYTES: u64 = 32 * 1024 * 1024;
pub const NIGHT_MS: u64 = 30_000;
pub const DAYS: usize = 7;

/// Arrival times use this process's monotonic clock, never a publisher's
/// process-relative clock. A missed observation resets the whole quiet watch.
#[derive(Debug, Default)]
pub struct Quiet {
    voice: Option<(bool, u64)>,
    room: Option<(bool, u64)>,
    reports: Option<(bool, u64)>,
    privacy_until: Option<u64>,
    since: Option<u64>,
    last_check: Option<u64>,
    generation: u64,
}

impl Quiet {
    pub fn reset(&mut self) {
        self.since = None;
        self.generation = self.generation.saturating_add(1);
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn voice(&mut self, resting: bool, now: u64) {
        self.voice = Some((resting, now));
        if !resting {
            self.reset();
        }
    }

    pub fn room(&mut self, quiet: bool, now: u64) {
        self.room = Some((quiet, now));
        if !quiet {
            self.reset();
        }
    }

    pub fn reports(&mut self, share: bool, now: u64) {
        self.reports = Some((share, now));
        if !share {
            self.reset();
        }
    }

    pub fn privacy(&mut self, valid_until: Option<u64>) {
        self.privacy_until = valid_until;
        if valid_until.is_none() {
            self.reset();
        }
    }

    pub fn reports_stopped(&self, now: u64) -> bool {
        self.reports
            .is_some_and(|(share, at)| !share && now >= at && now - at < REPORTS_MS)
    }

    pub fn reports_unknown(&mut self) {
        self.reports = None;
        self.reset();
    }

    pub fn reports_enabled(&self, now: u64) -> bool {
        self.reports
            .is_some_and(|(share, at)| share && now >= at && now - at < REPORTS_MS)
    }

    pub fn ready(&mut self, now: u64) -> bool {
        let fresh = |value: Option<(bool, u64)>, lasts| {
            value.is_some_and(|(yes, at)| yes && now >= at && now - at < lasts)
        };
        // A paused process cannot credit the unseen interval as quiet.
        let continuous = self
            .last_check
            .is_none_or(|last| now >= last && now - last <= STATE_MS);
        self.last_check = Some(now);
        let safe = continuous
            && fresh(self.voice, STATE_MS)
            && fresh(self.room, STATE_MS)
            && fresh(self.reports, REPORTS_MS)
            && self.privacy_until.is_some_and(|until| now < until);
        if !safe {
            self.reset();
            return false;
        }
        now.saturating_sub(*self.since.get_or_insert(now)) >= QUIET_MS
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Day {
    pub date: String,
    pub start_us: u64,
    pub end_us: u64,
}

fn at(unix_ms: u64, zone: &TimeZone) -> Result<jiff::Zoned, &'static str> {
    let millis = i64::try_from(unix_ms).map_err(|_| "clock outside supported calendar")?;
    let value = Timestamp::from_millisecond(millis)
        .map_err(|_| "clock outside supported calendar")?
        .to_zoned(zone.clone());
    if !(2000..=2099).contains(&value.year()) {
        return Err("clock outside supported calendar");
    }
    Ok(value)
}

pub fn night(unix_ms: u64, zone: &TimeZone) -> Result<Option<String>, &'static str> {
    let local = at(unix_ms, zone)?;
    Ok((3..6)
        .contains(&local.hour())
        .then(|| local.date().to_string()))
}

/// Most recent completed local days first. Civil dates, rather than 24-hour
/// subtraction, preserve 23/25-hour DST days and midnight offset changes.
pub fn days(unix_ms: u64, zone: &TimeZone) -> Result<Vec<Day>, &'static str> {
    let mut date = at(unix_ms, zone)?.date();
    let mut result = Vec::with_capacity(DAYS);
    for _ in 0..DAYS {
        date = date.yesterday().map_err(|_| "calendar underflow")?;
        result.push(day(date, zone)?);
    }
    Ok(result)
}

fn day(date: Date, zone: &TimeZone) -> Result<Day, &'static str> {
    let end = date.tomorrow().map_err(|_| "calendar overflow")?;
    let micros = |date: Date| -> Result<u64, &'static str> {
        let stamp = date
            .at(0, 0, 0, 0)
            .to_zoned(zone.clone())
            .map_err(|_| "local midnight is not representable")?
            .timestamp();
        u64::try_from(stamp.as_microsecond()).map_err(|_| "calendar underflow")
    };
    let start_us = micros(date)?;
    let end_us = micros(end)?;
    if start_us >= end_us {
        return Err("local day has no elapsed time");
    }
    Ok(Day {
        date: date.to_string(),
        start_us,
        end_us,
    })
}

pub fn utc(us: u64) -> Result<String, &'static str> {
    let micros = i64::try_from(us).map_err(|_| "clock outside supported calendar")?;
    let time =
        Timestamp::from_microsecond(micros).map_err(|_| "clock outside supported calendar")?;
    let text = format!("{time:.3}");
    if !(text.starts_with("20") && text.ends_with('Z')) {
        return Err("clock outside supported calendar");
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(q: &mut Quiet, ms: u64) {
        q.voice(true, ms);
        q.room(true, ms);
        q.reports(true, ms);
        q.privacy(Some(ms + 50));
    }

    fn watch(q: &mut Quiet, from: u64, to: u64) {
        for ms in (from..=to).step_by(CHECK_MS as usize) {
            open(q, ms);
            q.ready(ms);
        }
    }

    #[test]
    fn twenty_minutes_must_be_continuously_known_quiet() {
        assert!(!Quiet::default().ready(QUIET_MS));
        let mut q = Quiet::default();
        watch(&mut q, 0, QUIET_MS - CHECK_MS);
        assert!(!q.ready(QUIET_MS - CHECK_MS));
        open(&mut q, QUIET_MS);
        assert!(q.ready(QUIET_MS));
        assert!(!q.ready(QUIET_MS + STATE_MS + 1));
        open(&mut q, QUIET_MS + STATE_MS + 2);
        assert!(!q.ready(QUIET_MS + STATE_MS + 2));
    }

    #[test]
    fn every_stop_restarts_the_whole_watch() {
        for reason in 0..5 {
            let mut q = Quiet::default();
            watch(&mut q, 0, QUIET_MS);
            assert!(q.ready(QUIET_MS));
            match reason {
                0 => q.voice(false, QUIET_MS),
                1 => q.room(false, QUIET_MS),
                2 => q.privacy(None),
                3 => q.reports(false, QUIET_MS),
                _ => q.reset(),
            }
            open(&mut q, QUIET_MS + 1);
            assert!(!q.ready(QUIET_MS + 1));
        }
    }

    #[test]
    fn fresh_arrivals_after_a_process_pause_do_not_credit_the_pause() {
        let mut q = Quiet::default();
        watch(&mut q, 0, QUIET_MS);
        open(&mut q, 2 * QUIET_MS);
        assert!(!q.ready(2 * QUIET_MS));
    }

    fn ms(text: &str) -> u64 {
        text.parse::<Timestamp>().unwrap().as_millisecond() as u64
    }

    #[test]
    fn night_boundaries_are_local_and_half_open() {
        let zone = TimeZone::get("Asia/Ho_Chi_Minh").unwrap();
        assert_eq!(night(ms("2026-11-29T19:59:59Z"), &zone).unwrap(), None);
        assert_eq!(
            night(ms("2026-11-29T20:00:00Z"), &zone).unwrap().as_deref(),
            Some("2026-11-30")
        );
        assert!(night(ms("2026-11-29T22:59:59Z"), &zone).unwrap().is_some());
        assert_eq!(night(ms("2026-11-29T23:00:00Z"), &zone).unwrap(), None);
    }

    #[test]
    fn catchup_keeps_each_dst_day_separate_and_never_includes_today() {
        let zone = TimeZone::get("America/New_York").unwrap();
        for (now, date, hours) in [
            ("2026-03-09T08:00:00Z", "2026-03-08", 23),
            ("2026-11-02T08:00:00Z", "2026-11-01", 25),
        ] {
            let days = days(ms(now), &zone).unwrap();
            assert_eq!(days.len(), 7);
            assert_eq!(days[0].date, date);
            assert_eq!(days[0].end_us - days[0].start_us, hours * 3_600_000_000);
            for pair in days.windows(2) {
                assert_eq!(pair[1].end_us, pair[0].start_us);
            }
        }
    }
}
