//! The identity rubric (`docs/vision-eval.md`, "The rubric, defined"),
//! scored from a session's labels and the lamp's answers.

use std::collections::BTreeSet;

use crate::{
    labels::Labels,
    looks::{self, Look},
};

/// Tags that count as facing the lamp, and as turned away or covered.
const FACING: &[&str] = &["facing"];
const TURNED: &[&str] = &["turned", "head_down", "covered"];
/// Ordinary work, in a solo session: reported, with no bar of its own.
const WORK: &str = "work";
/// On day 2 a person counts as known again if named this soon after sitting
/// and held for this share of their facing seconds.
const NEXT_DAY_NAMED_S: f64 = 10.0;
const NEXT_DAY_HELD: f64 = 0.8;

/// The counts behind the rubric; sessions add up with [`Score::add`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Score {
    /// Unbroken runs of seconds with a wrong name, and their seconds.
    pub wrong_events: u32,
    pub wrong_seconds: u32,
    /// (seconds named right, seconds scored) while facing.
    pub facing: (u32, u32),
    /// The same while turned, head down or covered.
    pub turned: (u32, u32),
    /// The same during ordinary work.
    pub work: (u32, u32),
    /// Seconds from each arrival of a known person to their name; none if
    /// they were never named that sitting. Timed only when the lamp did not
    /// hold their name as they sat, and they were not being enrolled.
    pub to_name: Vec<Option<f64>>,
    /// Arrivals not timed: the lamp still held the person's name as they sat
    /// (back soon, or seen before the seat was stamped), or the sitting was
    /// their enrolment.
    pub named_as_they_sat: u32,
    pub enrolments: u32,
    /// Names lost and regained while the same person stayed seated.
    pub flickers: u32,
    /// How long known people sat, in ms.
    pub seated_ms: u64,
    /// Seconds from each new person's arrival until the previous person's
    /// name was no longer said; none if it never stopped that sitting.
    pub swaps: Vec<Option<f64>>,
    /// Day-2 people named again and held, and day-2 people scored.
    pub next_day: (u32, u32),
}

impl Score {
    /// Add another session's counts to these.
    pub fn add(&mut self, other: &Self) {
        self.wrong_events += other.wrong_events;
        self.wrong_seconds += other.wrong_seconds;
        self.facing = (
            self.facing.0 + other.facing.0,
            self.facing.1 + other.facing.1,
        );
        self.turned = (
            self.turned.0 + other.turned.0,
            self.turned.1 + other.turned.1,
        );
        self.work = (self.work.0 + other.work.0, self.work.1 + other.work.1);
        self.to_name.extend_from_slice(&other.to_name);
        self.named_as_they_sat += other.named_as_they_sat;
        self.enrolments += other.enrolments;
        self.flickers += other.flickers;
        self.seated_ms += other.seated_ms;
        self.swaps.extend_from_slice(&other.swaps);
        self.next_day = (
            self.next_day.0 + other.next_day.0,
            self.next_day.1 + other.next_day.1,
        );
    }
}

/// Score one session.
pub fn score(labels: &Labels, looks: &[Look]) -> Score {
    let answers = looks::answers(looks);
    let mut score = Score::default();
    let mut wrong_before = false;
    for (second, label) in labels.seconds() {
        let said = looks::answer_at(&answers, second + 999);
        let seat = label.seat.as_deref();
        let wrong = !label.grace && seat.is_some() && said.is_some() && said != seat;
        if wrong {
            score.wrong_seconds += 1;
            score.wrong_events += u32::from(!wrong_before);
        }
        wrong_before = wrong;
        if label.grace || !seat.is_some_and(|seat| labels.enrolled(seat)) {
            continue;
        }
        let right = u32::from(said == seat);
        if label.tags.iter().any(|tag| FACING.contains(&tag.as_str())) {
            score.facing = (score.facing.0 + right, score.facing.1 + 1);
        }
        if label.tags.iter().any(|tag| TURNED.contains(&tag.as_str())) {
            score.turned = (score.turned.0 + right, score.turned.1 + 1);
        }
        if label.tags.iter().any(|tag| tag == WORK) {
            score.work = (score.work.0 + right, score.work.1 + 1);
        }
    }
    let mut previous: Option<&str> = None;
    let mut day_two_seen = BTreeSet::new();
    for (index, change) in labels.changes.iter().enumerate() {
        let until = labels
            .changes
            .get(index + 1)
            .map_or(labels.end_ms, |next| next.at_ms);
        let sitting: Vec<&(u64, Option<String>)> = answers
            .iter()
            .filter(|(at, _)| *at >= change.at_ms && *at < until)
            .collect();
        let Some(who) = change.to.as_deref() else {
            continue;
        };
        // The seat's previous occupant, across an empty gap.
        if let Some(before) = previous.filter(|before| *before != who && labels.enrolled(before)) {
            let still = looks::answer_at(&answers, change.at_ms) == Some(before);
            score.swaps.push(if still {
                sitting
                    .iter()
                    .find(|(_, said)| said.as_deref() != Some(before))
                    .map(|(at, _)| (at - change.at_ms) as f64 / 1_000.0)
            } else {
                Some(0.0)
            });
        }
        previous = Some(who);
        if !labels.enrolled(who) {
            continue;
        }
        let named = sitting
            .iter()
            .find(|(_, said)| said.as_deref() == Some(who))
            .map(|(at, _)| (at - change.at_ms) as f64 / 1_000.0);
        let enrolling = labels
            .remembered
            .iter()
            .any(|(at, id)| id == who && *at >= change.at_ms && *at < until);
        if enrolling {
            score.enrolments += 1;
        } else if looks::answer_at(&answers, change.at_ms) == Some(who) {
            score.named_as_they_sat += 1;
        } else {
            score.to_name.push(named);
        }
        score.seated_ms += until - change.at_ms;
        let (mut held, mut lost) = (false, false);
        for (_, said) in &sitting {
            if said.as_deref() == Some(who) {
                score.flickers += u32::from(lost);
                (held, lost) = (true, false);
            } else if held {
                lost = true;
            }
        }
        if labels.day >= 2 && day_two_seen.insert(who.to_owned()) {
            let facing: Vec<bool> = labels
                .seconds()
                .into_iter()
                .filter(|(second, label)| {
                    *second >= change.at_ms
                        && *second + 1_000 <= until
                        && !label.grace
                        && label.tags.iter().any(|tag| FACING.contains(&tag.as_str()))
                })
                .map(|(second, _)| looks::answer_at(&answers, second + 999) == Some(who))
                .collect();
            let share = if facing.is_empty() {
                1.0
            } else {
                facing.iter().filter(|right| **right).count() as f64 / facing.len() as f64
            };
            let again =
                named.is_some_and(|after| after <= NEXT_DAY_NAMED_S) && share >= NEXT_DAY_HELD;
            score.next_day = (score.next_day.0 + u32::from(again), score.next_day.1 + 1);
        }
    }
    score
}

/// One row of the rubric: the measured value, the bar, and whether it is met
/// (none when there was nothing to measure).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub metric: &'static str,
    pub value: String,
    pub bar: &'static str,
    pub met: Option<bool>,
}

fn share(pair: (u32, u32)) -> Option<f64> {
    (pair.1 > 0).then(|| f64::from(pair.0) / f64::from(pair.1))
}

/// The nearest-rank percentile, a never as the longest of all.
fn percentile(values: &[Option<f64>], rank: f64) -> Option<Option<f64>> {
    if values.is_empty() {
        return None;
    }
    let mut sorted: Vec<f64> = values
        .iter()
        .map(|value| value.unwrap_or(f64::INFINITY))
        .collect();
    sorted.sort_by(f64::total_cmp);
    let index = ((rank * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len()) - 1;
    Some(Some(sorted[index]).filter(|value| value.is_finite()))
}

fn seconds(value: Option<f64>) -> String {
    value.map_or_else(|| "never".to_owned(), |value| format!("{value:.1} s"))
}

impl Score {
    /// The rubric's rows, against the agreed bars.
    pub fn rows(&self) -> Vec<Row> {
        let facing = share(self.facing);
        let turned = share(self.turned);
        let to_name = percentile(&self.to_name, 0.95);
        let never = self.to_name.iter().filter(|value| value.is_none()).count();
        let minutes = self.seated_ms as f64 / 60_000.0;
        let flicker = (minutes > 0.0).then(|| f64::from(self.flickers) / minutes * 10.0);
        let slowest = percentile(&self.swaps, 1.0);
        let next_day = share(self.next_day);
        let percent = |value: Option<f64>, pair: (u32, u32)| {
            value.map_or_else(
                || "nothing scored".to_owned(),
                |value| format!("{:.1} % ({} of {} s)", value * 100.0, pair.0, pair.1),
            )
        };
        vec![
            Row {
                metric: "Wrong name",
                value: format!("{} events, {} s", self.wrong_events, self.wrong_seconds),
                bar: "0 events (hard gate)",
                met: Some(self.wrong_events == 0),
            },
            Row {
                metric: "Owner held, facing",
                value: percent(facing, self.facing),
                bar: "≥ 97 %",
                met: facing.map(|value| value >= 0.97),
            },
            Row {
                metric: "Owner held, turned or covered",
                value: percent(turned, self.turned),
                bar: "≥ 85 %",
                met: turned.map(|value| value >= 0.85),
            },
            Row {
                metric: "Time to name, p95",
                value: format!(
                    "{}; not timed: {} named as they sat, {} enrolments",
                    to_name.map_or_else(
                        || "no arrival timed".to_owned(),
                        |p95| format!(
                            "{} ({} arrivals timed, {never} never named)",
                            seconds(p95),
                            self.to_name.len()
                        ),
                    ),
                    self.named_as_they_sat,
                    self.enrolments
                ),
                bar: "≤ 3 s",
                met: to_name.map(|p95| p95.is_some_and(|value| value <= 3.0)),
            },
            Row {
                metric: "Flicker",
                value: flicker.map_or_else(
                    || "nobody known seated".to_owned(),
                    |rate| {
                        format!(
                            "{rate:.2} per 10 min ({} in {minutes:.1} min)",
                            self.flickers
                        )
                    },
                ),
                bar: "≤ 1 per 10 min",
                met: flicker.map(|rate| rate <= 1.0),
            },
            Row {
                metric: "Seat swap, slowest",
                value: slowest.map_or_else(
                    || "no swap".to_owned(),
                    |slowest| format!("{} ({} swaps)", seconds(slowest), self.swaps.len()),
                ),
                bar: "≤ 5 s, every swap",
                met: slowest.map(|slowest| slowest.is_some_and(|value| value <= 5.0)),
            },
            Row {
                metric: "Next day",
                value: next_day.map_or_else(
                    || "no day-2 session".to_owned(),
                    |value| {
                        format!(
                            "{:.0} % ({} of {})",
                            value * 100.0,
                            self.next_day.0,
                            self.next_day.1
                        )
                    },
                ),
                bar: "≥ 90 %",
                met: next_day.map(|value| value >= 0.9),
            },
            Row {
                metric: "Owner held, ordinary work",
                value: percent(share(self.work), self.work),
                bar: "reported",
                met: None,
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        labels::tests::{begin, end, person, remembered, seat, step},
        looks::tests::look,
    };

    /// Looks every 500 ms from `from` to `to`, all saying `known`.
    fn looks(from: u64, to: u64, known: Option<&str>) -> Vec<Look> {
        (from..to)
            .step_by(500)
            .map(|at| look(at, known, Some("found")))
            .collect()
    }

    #[test]
    fn a_session_named_right_meets_every_bar() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![person("P1", true)]),
            seat(1_000, Some("P1")),
            step(1_000, &["facing"]),
            step(31_000, &["turned"]),
            end(61_000),
        ])
        .unwrap();
        let mut recorded = looks(0, 2_000, None);
        recorded.extend(looks(2_000, 61_000, Some("P1")));
        let score = score(&labels, &recorded);
        assert_eq!(score.wrong_events, 0);
        assert_eq!(score.facing, (25, 25));
        assert_eq!(score.turned, (30, 30));
        assert_eq!(score.to_name, vec![Some(1.0)]);
        assert_eq!(score.flickers, 0);
        assert!(score.rows().iter().all(|row| row.met != Some(false)));
    }

    #[test]
    fn a_wrong_name_is_an_event_outside_the_grace_only() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![person("P1", true), person("P2", true)]),
            seat(1_000, Some("P2")),
            step(1_000, &["facing"]),
            end(21_000),
        ])
        .unwrap();
        // P1's name for 4 s after P2 sits (grace), then for 3 s more, then P2.
        let mut recorded = looks(0, 8_000, Some("P1"));
        recorded.extend(looks(8_000, 21_000, Some("P2")));
        let score = score(&labels, &recorded);
        assert_eq!((score.wrong_events, score.wrong_seconds), (1, 2));
        assert_eq!(score.rows()[0].met, Some(false));
    }

    #[test]
    fn an_empty_seat_holding_a_name_is_not_wrong() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![person("P1", true)]),
            seat(1_000, Some("P1")),
            seat(10_000, None),
            end(40_000),
        ])
        .unwrap();
        let score = score(&labels, &looks(0, 40_000, Some("P1")));
        assert_eq!(score.wrong_events, 0);
    }

    #[test]
    fn flicker_counts_a_name_lost_and_regained() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![person("P1", true)]),
            seat(0, Some("P1")),
            step(0, &["facing"]),
            end(60_000),
        ])
        .unwrap();
        let mut recorded = looks(0, 20_000, Some("P1"));
        recorded.extend(looks(20_000, 22_000, None));
        recorded.extend(looks(22_000, 40_000, Some("P1")));
        recorded.extend(looks(40_000, 60_000, None));
        let score = score(&labels, &recorded);
        // Lost twice; regained once. The last loss is held's, not flicker's.
        assert_eq!(score.flickers, 1);
        assert_eq!(score.facing.1, 55);
    }

    #[test]
    fn a_swap_is_timed_from_the_new_arrival() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![person("P1", true), person("S1", false)]),
            seat(0, Some("P1")),
            seat(20_000, None),
            seat(22_000, Some("S1")),
            end(40_000),
        ])
        .unwrap();
        // P1's name stays until 25 s: 3 s after the stranger sat.
        let mut recorded = looks(0, 25_000, Some("P1"));
        recorded.extend(looks(25_000, 40_000, None));
        let score = score(&labels, &recorded);
        assert_eq!(score.swaps, vec![Some(3.0)]);
        // Never let go: a swap never ended, and wrong after the grace.
        let held = looks(0, 40_000, Some("P1"));
        let score_held = super::score(&labels, &held);
        assert_eq!(score_held.swaps, vec![None]);
        assert!(score_held.wrong_events > 0);
        assert_eq!(score_held.rows()[5].met, Some(false));
    }

    #[test]
    fn the_same_person_back_is_not_a_swap_and_day_two_is_scored() {
        let labels = Labels::from_events(&[
            begin(0, 2, vec![person("P1", true)]),
            seat(0, Some("P1")),
            step(0, &["facing"]),
            seat(30_000, None),
            seat(40_000, Some("P1")),
            end(60_000),
        ])
        .unwrap();
        let score = score(&labels, &looks(2_000, 60_000, Some("P1")));
        assert!(score.swaps.is_empty());
        // Back while the name is still held: not a timed arrival.
        assert_eq!(score.to_name, vec![Some(2.0)]);
        assert_eq!(score.named_as_they_sat, 1);
        assert_eq!(score.next_day, (1, 1));
    }

    #[test]
    fn an_enrolment_is_not_timed() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![person("PA", true)]),
            seat(0, Some("PA")),
            remembered(1_500, "PA", r#"{"remembered":"PA"}"#),
            step(1_500, &["facing"]),
            end(30_000),
        ])
        .unwrap();
        let mut recorded = looks(0, 2_000, None);
        recorded.extend(looks(2_000, 30_000, Some("PA")));
        let score = score(&labels, &recorded);
        assert!(score.to_name.is_empty());
        assert_eq!(score.enrolments, 1);
        assert_eq!(score.rows()[3].met, None);
    }

    #[test]
    fn a_generated_face_named_as_the_person_is_a_wrong_name() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![person("PA", true)]),
            seat(0, Some("PA")),
            seat(20_000, Some(crate::script::SCREEN)),
            step(20_000, &["screen_face"]),
            end(50_000),
        ])
        .unwrap();
        // The lamp keeps PA's name on the generated face.
        let score = score(&labels, &looks(1_000, 50_000, Some("PA")));
        assert!(score.wrong_events > 0);
        assert_eq!(score.swaps, vec![None]);
        // It lets go within 3 s: no wrong name, a 3 s swap.
        let mut recorded = looks(1_000, 23_000, Some("PA"));
        recorded.extend(looks(23_000, 50_000, None));
        let score = super::score(&labels, &recorded);
        assert_eq!(score.wrong_events, 0);
        assert_eq!(score.swaps, vec![Some(3.0)]);
    }

    #[test]
    fn percentiles_count_never_as_slowest() {
        assert_eq!(percentile(&[Some(1.0), Some(2.0), None], 0.95), Some(None));
        assert_eq!(
            percentile(&[Some(1.0), Some(2.0), Some(9.0)], 0.5),
            Some(Some(2.0))
        );
        assert_eq!(percentile(&[], 0.95), None);
    }
}
