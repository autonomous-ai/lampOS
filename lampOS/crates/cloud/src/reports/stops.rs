//! Stops, counted, in the health report (`docs/cloud.md`, "Stops,
//! counted"; #9697, the PM, 12 Dec 08:05): by the lamp's local day, how
//! many of the lamp's replies a person stopped within 3 s of their first
//! sound, by [`StopReason`]: the one sign of a reply nobody wanted that
//! carries no words. An added field under `lamp-report/1`, `stops`:
//! counts and reasons only, one row a day, nothing per reply and no time
//! finer than the day.
//!
//! The voice tells each stop on `voice/reply_stopped`
//! ([`lamp_msgs::VoiceReplyStopped`]); `lamp-cloud` takes them every
//! second and counts them here only while the person's yes to reports
//! stands, and only once the clock is set. A day is sent only once it is
//! over, in the lamp's own zone, as the skills' days are, until the report
//! carrying it is acknowledged; every day counted on is sent, its counts 0
//! or not, so a day with no stop is told apart from a day not counted.
//! A no deletes them all.
use lamp_msgs::StopReason;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

/// The most days kept waiting: a week, as the queue keeps a report.
const DAYS_MOST: u64 = 7;
const DAY_S: u64 = 86_400;

/// The lamp's local day at `now_s`, `offset_minutes` east of UTC, in days
/// since 1970-01-01.
fn local_day(now_s: u64, offset_minutes: i32) -> u64 {
    let local = i64::try_from(now_s).unwrap_or(i64::MAX) + i64::from(offset_minutes) * 60;
    u64::try_from(local.div_euclid(DAY_S as i64)).unwrap_or_default()
}

/// The key a reason is kept and sent under.
fn key(reason: StopReason) -> &'static str {
    match reason {
        StopReason::Touch => "touch",
        StopReason::Button => "button",
        StopReason::TalkOver => "talk_over",
        StopReason::StopWord => "stop_word",
        StopReason::Mute => "mute",
    }
}

/// The days' counts kept beside the queue, until acknowledged, by reason
/// key: a key a later build adds never stops a state file being read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Days {
    /// By the lamp's local day (days since 1970), the counts not yet
    /// acknowledged.
    days: BTreeMap<u64, BTreeMap<String, u64>>,
    /// The zone last counted in, minutes east of UTC: whether a day is over
    /// is judged by it.
    offset_minutes: i32,
    /// The latest day acknowledged: a day at or before it is never counted
    /// on again, so a zone moved west across midnight can't send it twice.
    acked_through: Option<u64>,
}

/// One of the lamp's local days as a report carries it: only ever a day
/// that is over, every reason there, 0 or not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Day {
    /// `YYYY-MM-DD`, the lamp's local date.
    pub date: String,
    /// Replies stopped within 3 s of their first sound, by reason.
    pub stopped: BTreeMap<StopReason, u64>,
}

/// The `stops` field of a health report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StopsBody {
    /// The oldest day not yet acknowledged, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<Day>,
}

impl Days {
    /// `now_s`'s local day, in `offset_minutes`, after any acknowledged.
    fn today(&mut self, now_s: u64, offset_minutes: i32) -> u64 {
        self.offset_minutes = offset_minutes;
        let today = local_day(now_s, offset_minutes)
            .max(self.acked_through.map_or(0, |day| day.saturating_add(1)));
        self.days.entry(today).or_default();
        let oldest = today.saturating_sub(DAYS_MOST);
        self.days.retain(|day, _| *day >= oldest);
        today
    }

    /// `now_s`'s day is counted on, with or without a stop: it is sent
    /// once over.
    pub fn counting(&mut self, now_s: u64, offset_minutes: i32) {
        self.today(now_s, offset_minutes);
    }

    /// One stop, on `now_s`'s local day.
    pub fn add(&mut self, now_s: u64, offset_minutes: i32, reason: StopReason) {
        let today = self.today(now_s, offset_minutes);
        let count = self
            .days
            .entry(today)
            .or_default()
            .entry(key(reason).to_owned())
            .or_default();
        *count = count.saturating_add(1);
    }

    /// The oldest day that is over and not yet acknowledged, as a report
    /// carries it, and its number (so its acknowledgement lets it go).
    /// Today is never one.
    pub fn oldest(&self, now_s: u64) -> Option<(Day, u64)> {
        let (number, counts) = self.days.iter().next()?;
        if *number >= local_day(now_s, self.offset_minutes) {
            return None;
        }
        let date = crate::online::rfc3339(
            std::time::UNIX_EPOCH + Duration::from_secs(number.saturating_mul(DAY_S)),
        );
        let day = Day {
            date: date.get(..10).unwrap_or_default().to_owned(),
            stopped: StopReason::ALL
                .into_iter()
                .map(|reason| (reason, counts.get(key(reason)).copied().unwrap_or_default()))
                .collect(),
        };
        Some((day, *number))
    }

    /// The report carrying `day` was acknowledged.
    pub fn acked(&mut self, day: u64) {
        self.days.remove(&day);
        self.acked_through = self.acked_through.max(Some(day));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_792_296_000; // 2026-10-18T04:00:00Z

    #[test]
    fn a_day_goes_once_over_with_every_reason_until_its_ack() {
        let mut days = Days::default();
        days.add(NOW, 0, StopReason::TalkOver);
        days.add(NOW + 60, 0, StopReason::TalkOver);
        days.add(NOW + 120, 0, StopReason::Touch);
        // Still today: nothing goes.
        assert_eq!(days.oldest(NOW + 3_600), None);
        let (day, number) = days.oldest(NOW + 86_400).unwrap();
        assert_eq!(day.date, "2026-10-18");
        assert_eq!(
            serde_json::to_value(&day).unwrap(),
            serde_json::json!({"date": "2026-10-18", "stopped": {
                "touch": 1, "button": 0, "talk_over": 2, "stop_word": 0, "mute": 0}})
        );
        days.acked(number);
        assert_eq!(days.oldest(NOW + 86_400), None);
        // A stop on an acknowledged day goes on the day after.
        days.add(NOW + 600, 0, StopReason::Mute);
        let (day, _) = days.oldest(NOW + 2 * 86_400).unwrap();
        assert_eq!(day.date, "2026-10-19");
        assert_eq!(day.stopped[&StopReason::Mute], 1);
    }

    #[test]
    fn a_day_counted_with_no_stop_is_sent_as_zeros() {
        let mut days = Days::default();
        days.counting(NOW, 0);
        let (day, _) = days.oldest(NOW + 86_400).unwrap();
        assert!(day.stopped.values().all(|count| *count == 0));
        assert_eq!(day.stopped.len(), 5);
    }

    #[test]
    fn the_lamps_own_zone_cuts_the_day() {
        let mut days = Days::default();
        // 04:00 UTC is 11:00 at +07:00, still 18 Oct; 20:00 UTC is 03:00
        // on 19 Oct there.
        days.add(NOW, 420, StopReason::Button);
        days.add(NOW + 16 * 3_600, 420, StopReason::Button);
        let (day, number) = days.oldest(NOW + 16 * 3_600).unwrap();
        assert_eq!(day.date, "2026-10-18");
        assert_eq!(day.stopped[&StopReason::Button], 1);
        days.acked(number);
        assert_eq!(days.oldest(NOW + 16 * 3_600), None);
    }

    #[test]
    fn at_most_a_week_is_kept() {
        let mut days = Days::default();
        days.add(NOW, 0, StopReason::StopWord);
        days.add(NOW + 9 * 86_400, 0, StopReason::StopWord);
        let (day, _) = days.oldest(NOW + 10 * 86_400).unwrap();
        assert_ne!(day.date, "2026-10-18");
    }

    #[test]
    fn a_state_from_a_later_build_still_reads() {
        let days: Days = serde_json::from_str(
            r#"{"days":{"20744":{"touch":1,"wave":3}},"offset_minutes":0,"later":true}"#,
        )
        .unwrap();
        let (day, _) = days.oldest(NOW + 86_400).unwrap();
        assert_eq!(day.stopped[&StopReason::Touch], 1);
        assert_eq!(day.stopped.len(), 5);
    }
}
