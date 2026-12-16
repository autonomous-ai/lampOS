//! The identity rubric (`docs/vision-eval.md`, "The rubric, defined"),
//! scored from a session's labels and the lamp's answers.

use std::collections::BTreeSet;

use crate::{
    labels::Labels,
    looks::{self, Look},
    script::{EMPTY_DESK, PHOTO_DESK},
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
/// An arrival's start is searched for in the pictures this far back from
/// its seat stamp, and no further than the seat's previous change.
const SEARCH_BACK_MS: u64 = 20_000;
/// The steps whose name starts so are the scripts' time away from the desk.
const AWAY: &str = "away";

/// Where a known person's arrival begins in the pictures, and how long the
/// lamp took to name them from there (`docs/vision-eval.md`, "Time to name").
#[derive(Clone, Debug, PartialEq)]
pub enum Seen {
    /// A near face from `start_ms` on, after a look with none; named this
    /// many seconds later (the first look whose name held is theirs), none
    /// if not before the seat changed again.
    Timed { start_ms: u64, named: Option<f64> },
    /// The same start, but their name was held at the look before it,
    /// carried through the absence: not timed.
    HeldThrough { start_ms: u64 },
    /// Every look of the search had a near face (or there was none): the
    /// start is not in the pictures.
    InView,
    /// No near face after the last look without one, until the seat changed
    /// again.
    Unseen,
    /// The sitting was their enrolment.
    Enrolment,
}

/// A known person's arrival: their seat stamp (Enter), the step under way
/// before it, and how it reads in the pictures.
#[derive(Clone, Debug, PartialEq)]
pub struct Arrival {
    pub at_ms: u64,
    pub step: String,
    pub who: String,
    pub seen: Seen,
}

/// A face found, or a name held, while the seat is empty in a stretch where
/// nobody should be at the desk: a ghost.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ghosts {
    /// The stretch's seconds.
    pub seconds: u32,
    /// Unbroken runs of seconds in which a look found a face at least 0.10
    /// of the picture high, and those seconds.
    pub events: u32,
    pub face_seconds: u32,
    /// Seconds whose answer is a name.
    pub name_seconds: u32,
}

impl Ghosts {
    fn add(&mut self, other: &Self) {
        self.seconds += other.seconds;
        self.events += other.events;
        self.face_seconds += other.face_seconds;
        self.name_seconds += other.name_seconds;
    }

    /// Count one second: a face found in it, whether the second before was
    /// one of this stretch's with a face too, a name held.
    fn count(&mut self, face: bool, run: bool, name: bool) {
        self.seconds += 1;
        self.face_seconds += u32::from(face);
        self.events += u32::from(face && !run);
        self.name_seconds += u32::from(name);
    }

    fn text(&self) -> String {
        format!(
            "{} events, {} s with a face, {} s with a name held, in {:.1} min",
            self.events,
            self.face_seconds,
            self.name_seconds,
            f64::from(self.seconds) / 60.0
        )
    }
}

/// The stretches where ghosts are counted.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stretch {
    EmptyDesk,
    PhotoDesk,
    Away,
}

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
    /// The old time to name, from the seat stamp: seconds from each arrival
    /// of a known person to their name; none if they were never named that
    /// sitting. Timed only when the lamp did not hold their name as they
    /// sat, and they were not being enrolled.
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
    /// Known people's arrivals, timed from the pictures.
    pub arrivals: Vec<Arrival>,
    /// Ghosts with the desk empty (`empty_desk`), with a photo alone on it
    /// (`photo_desk`), and in the other scripts' time away (`away*` steps,
    /// where the person may still be in view walking off).
    pub empty_desk: Ghosts,
    pub photo_desk: Ghosts,
    pub away: Ghosts,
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
        self.arrivals.extend_from_slice(&other.arrivals);
        self.empty_desk.add(&other.empty_desk);
        self.photo_desk.add(&other.photo_desk);
        self.away.add(&other.away);
    }
}

/// Where `who`'s arrival, stamped at `stamp_ms`, begins in the pictures
/// (`sorted`, in time order): the first look with a near face after the
/// last look without one, searched back from the stamp to `from_ms` (the
/// seat's previous change), at most [`SEARCH_BACK_MS`], and on to
/// `until_ms` (its next change).
fn seen(sorted: &[&Look], who: &str, from_ms: u64, stamp_ms: u64, until_ms: u64) -> Seen {
    let search_from = from_ms.max(stamp_ms.saturating_sub(SEARCH_BACK_MS));
    let first = sorted.partition_point(|look| look.at_unix_ms < search_from);
    let through_stamp = sorted.partition_point(|look| look.at_unix_ms <= stamp_ms);
    let until = sorted.partition_point(|look| look.at_unix_ms < until_ms);
    let Some(absent) = (first..through_stamp)
        .rev()
        .find(|index| !sorted[*index].near_face())
    else {
        return Seen::InView;
    };
    let Some(start) = (absent + 1..until).find(|index| sorted[*index].near_face()) else {
        return Seen::Unseen;
    };
    let start_ms = sorted[start].at_unix_ms;
    // The look before the start has no near face: a name there was carried.
    if sorted[start - 1].known.as_deref() == Some(who) {
        return Seen::HeldThrough { start_ms };
    }
    let named = sorted[start..until]
        .iter()
        .find(|look| look.known.as_deref() == Some(who))
        .map(|look| (look.at_unix_ms - start_ms) as f64 / 1_000.0);
    Seen::Timed { start_ms, named }
}

/// Whether a look within the second from `second` found a face at least
/// 0.10 of the picture high.
fn face_in(sorted: &[&Look], second: u64) -> bool {
    let first = sorted.partition_point(|look| look.at_unix_ms < second);
    sorted[first..]
        .iter()
        .take_while(|look| look.at_unix_ms < second + 1_000)
        .any(|look| look.big_face())
}

/// Score one session.
pub fn score(labels: &Labels, looks: &[Look]) -> Score {
    let answers = looks::answers(looks);
    let sorted = looks::in_order(looks);
    let mut score = Score::default();
    let mut wrong_before = false;
    let mut ghost_before: Option<(Stretch, bool)> = None;
    for (second, label) in labels.seconds() {
        let said = looks::answer_at(&answers, second + 999);
        let seat = label.seat.as_deref();
        let tagged = |tag: &str| label.tags.iter().any(|each| each == tag);
        let stretch = if seat.is_some() {
            None
        } else if tagged(EMPTY_DESK) {
            Some(Stretch::EmptyDesk)
        } else if tagged(PHOTO_DESK) {
            Some(Stretch::PhotoDesk)
        } else if label.step.starts_with(AWAY) {
            Some(Stretch::Away)
        } else {
            None
        };
        ghost_before = stretch.map(|stretch| {
            let face = face_in(&sorted, second);
            let run = ghost_before == Some((stretch, true));
            let ghosts = match stretch {
                Stretch::EmptyDesk => &mut score.empty_desk,
                Stretch::PhotoDesk => &mut score.photo_desk,
                Stretch::Away => &mut score.away,
            };
            ghosts.count(face, run, said.is_some());
            (stretch, face)
        });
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
        let from = index
            .checked_sub(1)
            .map_or(labels.start_ms, |before| labels.changes[before].at_ms);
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
        score.arrivals.push(Arrival {
            at_ms: change.at_ms,
            step: labels.at(change.at_ms.saturating_sub(1)).step,
            who: who.to_owned(),
            seen: if enrolling {
                Seen::Enrolment
            } else {
                seen(&sorted, who, from, change.at_ms, until)
            },
        });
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

/// The arrivals timed from the pictures, and the counts of those not timed:
/// held through, in view all the search, never in view, enrolments.
fn from_pictures(arrivals: &[Arrival]) -> (Vec<Option<f64>>, [usize; 4]) {
    let mut timed = Vec::new();
    let mut not = [0; 4];
    for arrival in arrivals {
        match arrival.seen {
            Seen::Timed { named, .. } => timed.push(named),
            Seen::HeldThrough { .. } => not[0] += 1,
            Seen::InView => not[1] += 1,
            Seen::Unseen => not[2] += 1,
            Seen::Enrolment => not[3] += 1,
        }
    }
    (timed, not)
}

/// A p95 row's value: the p95 and how many were timed, with each value
/// when there are few.
fn timed_text(values: &[Option<f64>], p95: Option<Option<f64>>, what: &str) -> String {
    let never = values.iter().filter(|value| value.is_none()).count();
    p95.map_or_else(
        || "no arrival timed".to_owned(),
        |p95| {
            let each = if values.len() <= 12 {
                let listed: Vec<String> = values.iter().map(|value| seconds(*value)).collect();
                format!(": {}", listed.join(", "))
            } else {
                String::new()
            };
            format!(
                "{} ({} arrivals timed {what}, {never} never named{each})",
                seconds(p95),
                values.len()
            )
        },
    )
}

impl Score {
    /// The rubric's rows, against the agreed bars.
    pub fn rows(&self) -> Vec<Row> {
        let facing = share(self.facing);
        let turned = share(self.turned);
        let to_name = percentile(&self.to_name, 0.95);
        let (seen, [held, in_view, unseen, enrolments]) = from_pictures(&self.arrivals);
        let seen_p95 = percentile(&seen, 0.95);
        let empty = self.empty_desk.seconds + self.photo_desk.seconds;
        let ghost_events = self.empty_desk.events + self.photo_desk.events;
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
                    "{}; not timed: {held} held through, {in_view} in view all the search, \
                     {unseen} never in view, {enrolments} enrolments",
                    timed_text(&seen, seen_p95, "from the pictures"),
                ),
                bar: "≤ 3 s",
                met: seen_p95.map(|p95| p95.is_some_and(|value| value <= 3.0)),
            },
            Row {
                metric: "Time to name from the seat stamp (old), p95",
                value: format!(
                    "{}; not timed: {} named as they sat, {} enrolments",
                    timed_text(&self.to_name, to_name, "from Enter"),
                    self.named_as_they_sat,
                    self.enrolments
                ),
                bar: "reported",
                met: None,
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
            Row {
                metric: "Ghosts",
                value: if empty == 0 {
                    "no empty-desk session".to_owned()
                } else if self.photo_desk.seconds == 0 {
                    format!("empty desk: {}", self.empty_desk.text())
                } else {
                    format!(
                        "{ghost_events} events; empty desk: {}; photo on the desk: {}",
                        self.empty_desk.text(),
                        self.photo_desk.text()
                    )
                },
                bar: "0 events",
                met: (empty > 0).then_some(ghost_events == 0),
            },
            Row {
                metric: "Ghosts, away steps (not an empty-desk session)",
                value: if self.away.seconds == 0 {
                    "no away step".to_owned()
                } else {
                    self.away.text()
                },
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
        labels::{
            empty_hand_overs,
            tests::{begin, end, named_step, person, remembered, seat, solo_timeline, step},
        },
        looks::tests::{face_look, look},
        script::SCREEN,
    };

    /// Looks every 500 ms from `from` to `to`, all saying `known`.
    fn looks(from: u64, to: u64, known: Option<&str>) -> Vec<Look> {
        (from..to)
            .step_by(500)
            .map(|at| look(at, known, Some("found")))
            .collect()
    }

    /// Looks every 250 ms from `from` to `to` with a near face `height`
    /// high (none when 0), all saying `known`.
    fn faces(from: u64, to: u64, height: f32, known: Option<&str>) -> Vec<Look> {
        (from..to)
            .step_by(250)
            .map(|at| {
                if height > 0.0 {
                    face_look(at, height, true, known)
                } else {
                    look(at, known, None)
                }
            })
            .collect()
    }

    fn row(score: &Score, metric: &str) -> Row {
        score
            .rows()
            .into_iter()
            .find(|row| row.metric == metric)
            .unwrap()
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
        assert_eq!(row(&score, "Wrong name").met, Some(false));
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
        assert_eq!(row(&score_held, "Seat swap, slowest").met, Some(false));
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
        assert_eq!(row(&score, "Time to name, p95").met, None);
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
    fn an_arrival_is_timed_from_the_face_coming_into_view() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![person("PA", true)]),
            named_step(0, "away_short", &[]),
            named_step(10_000, "back_short", &[]),
            seat(30_000, Some("PA")),
            named_step(30_000, "look_again", &["facing"]),
            end(60_000),
        ])
        .unwrap();
        // Nobody in view until 26 s; the face from 26 s, before Enter at 30 s;
        // named at 27.5 s.
        let mut recorded = faces(0, 26_000, 0.0, None);
        recorded.extend(faces(26_000, 27_500, 0.2, None));
        recorded.extend(faces(27_500, 60_000, 0.2, Some("PA")));
        let score = score(&labels, &recorded);
        assert_eq!(
            score.arrivals,
            vec![Arrival {
                at_ms: 30_000,
                step: "back_short".into(),
                who: "PA".into(),
                seen: Seen::Timed {
                    start_ms: 26_000,
                    named: Some(1.5)
                },
            }]
        );
        // The old measure calls it named as they sat.
        assert_eq!(score.named_as_they_sat, 1);
        assert!(score.to_name.is_empty());
        let time = row(&score, "Time to name, p95");
        assert_eq!(time.met, Some(true));
        assert!(
            time.value
                .starts_with("1.5 s (1 arrivals timed from the pictures")
        );
        assert_eq!(
            row(&score, "Time to name from the seat stamp (old), p95").met,
            None
        );
        // In view only after Enter (pressed early): timed from the face.
        let mut late = faces(0, 33_000, 0.0, None);
        late.extend(faces(33_000, 36_000, 0.2, None));
        late.extend(faces(36_000, 60_000, 0.2, Some("PA")));
        assert_eq!(
            super::score(&labels, &late).arrivals[0].seen,
            Seen::Timed {
                start_ms: 33_000,
                named: Some(3.0)
            }
        );
        // A small face far off is not near: the start is the near one.
        let mut far = faces(0, 20_000, 0.0, None);
        far.extend(faces(20_000, 25_000, 0.05, None));
        far.extend(faces(25_000, 60_000, 0.2, Some("PA")));
        assert_eq!(
            super::score(&labels, &far).arrivals[0].seen,
            Seen::Timed {
                start_ms: 25_000,
                named: Some(0.0)
            }
        );
    }

    #[test]
    fn a_name_carried_through_the_absence_is_held_through_not_timed() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![person("PA", true)]),
            seat(0, Some("PA")),
            named_step(0, "look", &["facing"]),
            named_step(20_000, "leave_short", &[]),
            seat(24_000, None),
            named_step(24_000, "away_short", &[]),
            named_step(34_000, "back_short", &[]),
            seat(40_000, Some("PA")),
            end(60_000),
        ])
        .unwrap();
        // Out of view 22 to 35 s, the name held all along (under 30 s).
        let mut recorded = faces(0, 22_000, 0.2, Some("PA"));
        recorded.extend(faces(22_000, 35_000, 0.0, Some("PA")));
        recorded.extend(faces(35_000, 60_000, 0.2, Some("PA")));
        let score = score(&labels, &recorded);
        assert_eq!(score.arrivals.len(), 2);
        assert_eq!(score.arrivals[0].seen, Seen::InView);
        assert_eq!(
            score.arrivals[1].seen,
            Seen::HeldThrough { start_ms: 35_000 }
        );
        let time = row(&score, "Time to name, p95");
        assert_eq!(time.met, None);
        assert!(
            time.value
                .contains("1 held through, 1 in view all the search")
        );
    }

    #[test]
    fn the_search_stops_at_20_s_and_at_the_previous_change() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![person("PA", true)]),
            named_step(0, "arrive", &[]),
            seat(40_000, Some("PA")),
            seat(70_000, None),
            seat(75_000, Some("PA")),
            end(90_000),
        ])
        .unwrap();
        // Out of view until 10 s: 30 s before the first Enter, past the
        // search. Out of view again 68 to 69 s, before the seat emptied at
        // 70 s: past the previous change.
        let mut recorded = faces(0, 10_000, 0.0, None);
        recorded.extend(faces(10_000, 68_000, 0.2, None));
        recorded.extend(faces(68_000, 69_000, 0.0, None));
        recorded.extend(faces(69_000, 90_000, 0.2, None));
        let score = score(&labels, &recorded);
        assert_eq!(score.arrivals[0].seen, Seen::InView);
        assert_eq!(score.arrivals[1].seen, Seen::InView);
        // Never named: timed, as never.
        let mut gap = faces(0, 72_000, 0.2, None);
        gap.extend(faces(72_000, 73_000, 0.0, None));
        gap.extend(faces(73_000, 90_000, 0.2, None));
        let score = super::score(&labels, &gap);
        assert_eq!(
            score.arrivals[1].seen,
            Seen::Timed {
                start_ms: 73_000,
                named: None
            }
        );
        assert_eq!(row(&score, "Time to name, p95").met, Some(false));
        // Nobody in view after the stamp at all.
        let score = super::score(&labels, &faces(0, 90_000, 0.0, None));
        assert_eq!(score.arrivals[0].seen, Seen::Unseen);
    }

    #[test]
    fn an_enrolment_is_not_timed_from_the_pictures_either() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![person("PA", true)]),
            seat(5_000, Some("PA")),
            remembered(6_000, "PA", r#"{"remembered":"PA"}"#),
            end(30_000),
        ])
        .unwrap();
        let mut recorded = faces(0, 3_000, 0.0, None);
        recorded.extend(faces(3_000, 30_000, 0.2, Some("PA")));
        let score = score(&labels, &recorded);
        assert_eq!(score.arrivals[0].seen, Seen::Enrolment);
        assert!(
            row(&score, "Time to name, p95")
                .value
                .contains("1 enrolments")
        );
    }

    #[test]
    fn a_face_or_a_name_at_an_empty_desk_is_a_ghost() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![person("PA", true)]),
            named_step(0, "photo", &[]),
            named_step(10_000, "photo_desk", &[PHOTO_DESK]),
            named_step(40_000, "photo_away", &[]),
            named_step(50_000, "leave", &[]),
            named_step(60_000, "empty_desk", &[EMPTY_DESK]),
            end(120_000),
        ])
        .unwrap();
        // The photo found 20 to 23 s and 30 to 31 s; at the empty desk, a
        // face 70 to 72 s, and a name held 100 to 104 s with no face.
        let mut recorded = faces(0, 10_000, 0.2, None);
        recorded.extend(faces(10_000, 20_000, 0.0, None));
        recorded.extend(faces(20_000, 23_000, 0.2, None));
        recorded.extend(faces(23_000, 30_000, 0.0, None));
        recorded.extend(faces(30_000, 31_000, 0.2, None));
        recorded.extend(faces(31_000, 70_000, 0.0, None));
        recorded.extend(faces(70_000, 72_000, 0.15, None));
        recorded.extend(faces(72_000, 100_000, 0.0, None));
        recorded.extend(faces(100_000, 104_000, 0.0, Some("PA")));
        recorded.extend(faces(104_000, 120_000, 0.0, None));
        let score = score(&labels, &recorded);
        assert_eq!(
            score.photo_desk,
            Ghosts {
                seconds: 30,
                events: 2,
                face_seconds: 4,
                name_seconds: 0
            }
        );
        assert_eq!(
            score.empty_desk,
            Ghosts {
                seconds: 60,
                events: 1,
                face_seconds: 2,
                name_seconds: 4
            }
        );
        // The photo's placing and taking away are not counted.
        let ghosts = row(&score, "Ghosts");
        assert_eq!(ghosts.met, Some(false));
        assert!(
            ghosts
                .value
                .starts_with("3 events; empty desk: 1 events, 2 s with a face")
        );
        // A face smaller than a tenth of the picture is far off: no ghost.
        let mut small = faces(0, 60_000, 0.0, None);
        small.extend(faces(60_000, 120_000, 0.08, None));
        let score = super::score(&labels, &small);
        assert_eq!(score.empty_desk.events + score.photo_desk.events, 0);
        assert_eq!(row(&score, "Ghosts").met, Some(true));
        // No empty-desk stretch: nothing to meet.
        let plain = Labels::from_events(&[begin(0, 1, vec![]), end(10_000)]).unwrap();
        assert_eq!(row(&super::score(&plain, &[]), "Ghosts").met, None);
    }

    #[test]
    fn the_time_away_is_reported_apart_and_only_while_the_seat_is_empty() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![person("PA", true)]),
            seat(0, Some("PA")),
            named_step(0, "look", &["facing"]),
            named_step(10_000, "leave_minute", &[]),
            seat(14_000, None),
            named_step(14_000, "away_minute", &[]),
            named_step(34_000, "back_minute", &[]),
            seat(40_000, Some("PA")),
            end(50_000),
        ])
        .unwrap();
        // Walking off in view until 16 s, the name held until 30 s.
        let mut recorded = faces(0, 16_000, 0.2, Some("PA"));
        recorded.extend(faces(16_000, 30_000, 0.0, Some("PA")));
        recorded.extend(faces(30_000, 50_000, 0.0, None));
        let score = score(&labels, &recorded);
        assert_eq!(
            score.away,
            Ghosts {
                seconds: 20,
                events: 1,
                face_seconds: 2,
                name_seconds: 16
            }
        );
        assert_eq!(score.empty_desk, Ghosts::default());
        let away = row(&score, "Ghosts, away steps (not an empty-desk session)");
        assert_eq!(away.met, None);
        assert_eq!(row(&score, "Ghosts").value, "no empty-desk session");
    }

    #[test]
    fn seconds_of_a_generated_face_changing_hands_are_not_scored() {
        // The solo timeline of `labels`: the generated face goes up at 21 s,
        // before the Enter at 25 s, and the lamp lets PA's name go at 23 s;
        // it comes down at 61 s, before the Enter at 64 s, and PA is named
        // from 62 s; it goes up again at 82 s, the name let go at 84 s; PA
        // walks off with it after 120 s, named from 122 s as they go.
        let mut recorded = looks(0, 23_000, Some("PA"));
        recorded.extend(looks(23_000, 62_000, None));
        recorded.extend(looks(62_000, 84_000, Some("PA")));
        recorded.extend(looks(84_000, 122_000, None));
        recorded.extend(looks(122_000, 130_000, Some("PA")));
        let events = solo_timeline();
        let as_stamped = Labels::from_events(&events).unwrap();
        let stamped = score(&as_stamped, &recorded);
        // As stamped: PA's own face, named, in the generated face's seat for
        // 62 to 64 s and from 122 s (past the grace): two wrong names.
        assert_eq!(stamped.wrong_events, 2);
        assert_eq!(stamped.wrong_seconds, 10);
        let (amended, emptied) = empty_hand_overs(&events);
        assert_eq!(emptied, 4);
        let labels = Labels::from_events(&amended).unwrap();
        let honest = score(&labels, &recorded);
        assert_eq!((honest.wrong_events, honest.wrong_seconds), (0, 0));
        // The facing seconds are the same; the swap is still timed from Enter.
        assert_eq!(honest.facing, stamped.facing);
        assert_eq!(honest.swaps.len(), stamped.swaps.len());
        assert_eq!(labels.seat_at(122_000), None);
        assert_eq!(as_stamped.seat_at(122_000), Some(SCREEN));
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
