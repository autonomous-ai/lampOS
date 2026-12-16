//! Ground truth from the runner's timeline: who sits in the seat at any
//! moment, the condition tags of the step under way, and the seat's changes.

use std::collections::BTreeMap;

use crate::script::{Event, Person, SCREEN};

/// After any change of the seat, this long is not scored for a wrong name
/// or a held name: the eyes need a check or two to see who sits there.
pub const GRACE_MS: u64 = 5_000;

/// The seat changed at `at_ms`, from one occupant to another.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub at_ms: u64,
    pub from: Option<String>,
    pub to: Option<String>,
}

/// One second's label.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    /// Who sits in the seat, none when empty.
    pub seat: Option<String>,
    /// The step under way, empty before the first.
    pub step: String,
    /// The step's condition tags.
    pub tags: Vec<String>,
    /// Whether the second falls in the grace after a change.
    pub grace: bool,
}

/// A session's labels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Labels {
    pub day: u32,
    pub people: Vec<Person>,
    pub changes: Vec<Change>,
    /// Steps as (start ms, name, tags), in order.
    steps: Vec<(u64, String, Vec<String>)>,
    pub start_ms: u64,
    pub end_ms: u64,
    /// When the eyes said they remembered someone (enrolment), and whom.
    pub remembered: Vec<(u64, String)>,
}

impl Labels {
    /// The labels a timeline gives. It needs its begin and end events.
    pub fn from_events(events: &[Event]) -> Result<Self, String> {
        let mut labels = Self::default();
        let mut seat: Option<String> = None;
        let (mut begun, mut ended) = (false, false);
        for event in events {
            match event {
                Event::Begin {
                    at_unix_ms,
                    day,
                    people,
                    ..
                } => {
                    (labels.start_ms, labels.day, labels.people) =
                        (*at_unix_ms, *day, people.clone());
                    begun = true;
                }
                Event::Step {
                    at_unix_ms,
                    step,
                    tags,
                    ..
                } => labels.steps.push((*at_unix_ms, step.clone(), tags.clone())),
                Event::Seat {
                    at_unix_ms, who, ..
                } => {
                    if *who != seat {
                        labels.changes.push(Change {
                            at_ms: *at_unix_ms,
                            from: seat.clone(),
                            to: who.clone(),
                        });
                        seat.clone_from(who);
                    }
                }
                Event::Remembered {
                    at_unix_ms,
                    who,
                    answer,
                    ..
                } => {
                    if answer.contains("\"remembered\"") {
                        labels.remembered.push((*at_unix_ms, who.clone()));
                    }
                }
                Event::End { at_unix_ms, .. } => {
                    labels.end_ms = *at_unix_ms;
                    ended = true;
                }
            }
        }
        if !begun || !ended || labels.end_ms < labels.start_ms {
            return Err("a timeline needs one begin and one end, in that order".into());
        }
        Ok(labels)
    }

    /// Whether `id` is someone the lamp is meant to know.
    pub fn enrolled(&self, id: &str) -> bool {
        self.people
            .iter()
            .any(|person| person.id == id && person.enrolled)
    }

    /// Who sits in the seat at `at_ms`.
    pub fn seat_at(&self, at_ms: u64) -> Option<&str> {
        self.changes
            .iter()
            .take_while(|change| change.at_ms <= at_ms)
            .last()
            .and_then(|change| change.to.as_deref())
    }

    /// Whether `at_ms` falls within the grace after a change of the seat.
    pub fn in_grace(&self, at_ms: u64) -> bool {
        self.changes
            .iter()
            .take_while(|change| change.at_ms <= at_ms)
            .last()
            .is_some_and(|change| at_ms - change.at_ms < GRACE_MS)
    }

    /// The label at `at_ms`.
    pub fn at(&self, at_ms: u64) -> Label {
        let (step, tags) = self
            .steps
            .iter()
            .take_while(|(start, _, _)| *start <= at_ms)
            .last()
            .map(|(_, step, tags)| (step.clone(), tags.clone()))
            .unwrap_or_default();
        Label {
            seat: self.seat_at(at_ms).map(str::to_owned),
            step,
            tags,
            grace: self.in_grace(at_ms),
        }
    }

    /// One label per whole second of the session, keyed by the second's
    /// start in Unix ms and read at its middle.
    pub fn seconds(&self) -> BTreeMap<u64, Label> {
        let first = self.start_ms.div_ceil(1_000) * 1_000;
        (first..self.end_ms.saturating_sub(999))
            .step_by(1_000)
            .map(|second| (second, self.at(second + 500)))
            .collect()
    }
}

/// A timeline with the seat emptied from the start of every step in which it
/// changes hands with a generated face ([`SCREEN`]): the person raises or
/// lowers the face a few seconds before pressing Enter, so seconds of their
/// own face were stamped the generated face's, and seconds of the generated
/// face theirs. An empty seat is not scored, so those seconds are left out.
/// The runner stamps these itself since `script::hands_over`; on its
/// timelines this changes nothing. Also the number of such steps.
pub fn empty_hand_overs(events: &[Event]) -> (Vec<Event>, usize) {
    let mut amended = Vec::with_capacity(events.len());
    let mut seat: Option<&str> = None;
    let mut emptied = 0;
    for (index, event) in events.iter().enumerate() {
        amended.push(event.clone());
        match event {
            Event::Seat { who, .. } => seat = who.as_deref(),
            Event::Step {
                at_unix_ms, at_us, ..
            } if seat.is_some() => {
                // The seat's stamps until the next step or the end.
                let mut during = seat;
                let mut hands_over = false;
                for later in &events[index + 1..] {
                    match later {
                        Event::Seat { who, .. } => {
                            let to = who.as_deref();
                            hands_over |=
                                to != during && (to == Some(SCREEN) || during == Some(SCREEN));
                            during = to;
                        }
                        Event::Step { .. } | Event::End { .. } => break,
                        _ => {}
                    }
                }
                if hands_over {
                    emptied += 1;
                    amended.push(Event::Seat {
                        at_unix_ms: *at_unix_ms,
                        at_us: *at_us,
                        who: None,
                    });
                    seat = None;
                }
            }
            _ => {}
        }
    }
    (amended, emptied)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn person(id: &str, enrolled: bool) -> Person {
        Person {
            id: id.into(),
            enrolled,
            glasses: false,
        }
    }

    pub(crate) fn seat(at: u64, who: Option<&str>) -> Event {
        Event::Seat {
            at_unix_ms: at,
            at_us: 0,
            who: who.map(str::to_owned),
        }
    }

    pub(crate) fn step(at: u64, tags: &[&str]) -> Event {
        Event::Step {
            at_unix_ms: at,
            at_us: 0,
            person: "P1".into(),
            step: "x".into(),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        }
    }

    pub(crate) fn begin(at: u64, day: u32, people: Vec<Person>) -> Event {
        Event::Begin {
            at_unix_ms: at,
            at_us: 0,
            day,
            people,
        }
    }

    pub(crate) fn remembered(at: u64, who: &str, answer: &str) -> Event {
        Event::Remembered {
            at_unix_ms: at,
            at_us: 0,
            who: who.into(),
            answer: answer.into(),
        }
    }

    pub(crate) fn end(at: u64) -> Event {
        Event::End {
            at_unix_ms: at,
            at_us: 0,
        }
    }

    #[test]
    fn seats_tags_and_grace_follow_the_timeline() {
        let labels = Labels::from_events(&[
            begin(10_000, 1, vec![person("P1", true), person("S1", false)]),
            step(10_000, &[]),
            seat(12_000, Some("P1")),
            step(12_000, &["facing"]),
            seat(30_000, None),
            seat(31_000, Some("S1")),
            end(40_000),
        ])
        .unwrap();
        assert_eq!(labels.changes.len(), 3);
        assert_eq!(labels.seat_at(11_999), None);
        assert_eq!(labels.seat_at(12_000), Some("P1"));
        assert!(labels.in_grace(16_999) && !labels.in_grace(17_000));
        assert_eq!(labels.at(20_000).tags, vec!["facing".to_owned()]);
        assert_eq!(labels.seat_at(35_000), Some("S1"));
        assert_eq!(labels.changes[2].from, None);
        assert!(labels.enrolled("P1") && !labels.enrolled("S1"));
        let seconds = labels.seconds();
        assert_eq!(seconds.len(), 30);
        assert_eq!(seconds[&12_000].seat.as_deref(), Some("P1"));
    }

    #[test]
    fn a_repeated_seat_is_not_a_change_and_a_cut_timeline_is_refused() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![]),
            seat(1_000, Some("P1")),
            seat(2_000, Some("P1")),
            end(9_000),
        ])
        .unwrap();
        assert_eq!(labels.changes.len(), 1);
        assert!(Labels::from_events(&[begin(0, 1, vec![]), seat(1, None)]).is_err());
    }

    pub(crate) fn named_step(at: u64, name: &str, tags: &[&str]) -> Event {
        Event::Step {
            at_unix_ms: at,
            at_us: 0,
            person: "PA".into(),
            step: name.into(),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        }
    }

    /// A solo timeline as the runner wrote it before it stamped hand-overs:
    /// a generated face held at 20 s (Enter at 25 s), put down at 60 s
    /// (Enter at 64 s), held again at 80 s (Enter at 84 s), and the walk
    /// away with it at 120 s (Enter, and the seat empty at 130 s).
    pub(crate) fn solo_timeline() -> Vec<Event> {
        let screen = Some(SCREEN);
        vec![
            begin(0, 1, vec![person("PA", true)]),
            named_step(0, "arrive", &[]),
            seat(5_000, Some("PA")),
            named_step(5_000, "look", &["facing"]),
            named_step(20_000, "screen_1", &["screen_face"]),
            seat(25_000, screen),
            named_step(25_000, "screen_1_hold", &["screen_face"]),
            named_step(60_000, "back_1", &[]),
            seat(64_000, Some("PA")),
            named_step(64_000, "look_after", &["facing"]),
            named_step(80_000, "screen_3", &["screen_face"]),
            seat(84_000, screen),
            named_step(84_000, "screen_3_hold", &["screen_face"]),
            named_step(120_000, "go", &[]),
            seat(130_000, None),
            end(130_000),
        ]
    }

    #[test]
    fn a_generated_face_changing_hands_empties_the_seat_from_the_step() {
        let (amended, emptied) = empty_hand_overs(&solo_timeline());
        assert_eq!(emptied, 4);
        let labels = Labels::from_events(&amended).unwrap();
        // The seconds before each Enter are nobody's.
        assert_eq!(labels.seat_at(19_999), Some("PA"));
        assert_eq!(labels.seat_at(20_000), None);
        assert_eq!(labels.seat_at(25_000), Some(SCREEN));
        assert_eq!(labels.seat_at(60_000), None);
        assert_eq!(labels.seat_at(64_000), Some("PA"));
        assert_eq!(labels.seat_at(80_000), None);
        assert_eq!(labels.seat_at(84_000), Some(SCREEN));
        assert_eq!(labels.seat_at(120_000), None);
        assert_eq!(labels.at(62_000).step, "back_1");
        // The Enters still start the grace.
        assert!(labels.in_grace(25_000) && labels.in_grace(64_000));
        // Stamped the runner's new way, the rule changes nothing more.
        let (again, emptied_again) = empty_hand_overs(&amended);
        assert_eq!(emptied_again, 4);
        assert_eq!(Labels::from_events(&again).unwrap(), labels);
        // Arrivals and leavings without a generated face are left alone.
        let plain = [
            begin(0, 1, vec![person("PA", true)]),
            named_step(0, "arrive", &[]),
            seat(5_000, Some("PA")),
            named_step(5_000, "leave_short", &[]),
            seat(9_000, None),
            named_step(9_000, "back_short", &[]),
            seat(20_000, Some("PA")),
            end(30_000),
        ];
        let (amended, emptied) = empty_hand_overs(&plain);
        assert_eq!((amended.as_slice(), emptied), (plain.as_slice(), 0));
    }

    #[test]
    fn only_an_answered_remember_is_an_enrolment() {
        let labels = Labels::from_events(&[
            begin(0, 1, vec![person("PA", true)]),
            remembered(1_000, "PA", r#"{"error":"eyes_shut"}"#),
            remembered(2_000, "PA", r#"{"remembered":"PA","replaced":[]}"#),
            end(9_000),
        ])
        .unwrap();
        assert_eq!(labels.remembered, vec![(2_000, "PA".to_owned())]);
    }
}
