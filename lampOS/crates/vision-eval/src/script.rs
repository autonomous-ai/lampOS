//! The identity session's script, and the timeline the session runner
//! writes as it goes (`timeline.jsonl`, beside the eyes' `looks.jsonl`).

use serde::{Deserialize, Serialize};

/// One line of `timeline.jsonl`. Every event carries the lamp's wall clock
/// (Unix ms, the clock the eyes' looks carry too) and its monotonic clock.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    /// The session began: its day (1 for the tuning day, 2 for the next
    /// day's light) and the people in it, in order.
    Begin {
        at_unix_ms: u64,
        at_us: u64,
        day: u32,
        people: Vec<Person>,
    },
    /// A step of the script began for a person, with its condition tags.
    Step {
        at_unix_ms: u64,
        at_us: u64,
        person: String,
        step: String,
        tags: Vec<String>,
    },
    /// The seat changed: who sits in it now, none when it is empty.
    Seat {
        at_unix_ms: u64,
        at_us: u64,
        who: Option<String>,
    },
    /// The eyes were asked to remember someone, and their answer.
    Remembered {
        at_unix_ms: u64,
        at_us: u64,
        who: String,
        answer: String,
    },
    /// The session ended.
    End { at_unix_ms: u64, at_us: u64 },
}

impl Event {
    /// When it happened, on the wall clock.
    pub fn at_unix_ms(&self) -> u64 {
        match self {
            Self::Begin { at_unix_ms, .. }
            | Self::Step { at_unix_ms, .. }
            | Self::Seat { at_unix_ms, .. }
            | Self::Remembered { at_unix_ms, .. }
            | Self::End { at_unix_ms, .. } => *at_unix_ms,
        }
    }
}

/// A participant: an id (never their name), whether the lamp is meant to
/// know them, and whether they have glasses to put on.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Person {
    pub id: String,
    pub enrolled: bool,
    #[serde(default)]
    pub glasses: bool,
}

impl Person {
    /// `ID:enrolled` or `ID:stranger`, with `:glasses` after either.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut parts = text.split(':');
        let id = parts.next().unwrap_or_default();
        if id.is_empty()
            || id.len() > 16
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(format!("{text}: an id is 1 to 16 letters, digits, _ or -"));
        }
        let enrolled = match parts.next() {
            Some("enrolled") => true,
            Some("stranger") => false,
            _ => return Err(format!("{text}: say :enrolled or :stranger")),
        };
        let glasses = match parts.next() {
            None => false,
            Some("glasses") => true,
            Some(other) => return Err(format!("{text}: {other} is not :glasses")),
        };
        if parts.next().is_some() {
            return Err(format!("{text}: too many parts"));
        }
        Ok(Self {
            id: id.to_owned(),
            enrolled,
            glasses,
        })
    }
}

/// What a step asks of the runner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    /// Wait this many seconds, counting down.
    Timed(u32),
    /// Wait for Enter once the person has sat down: the seat is theirs.
    Arrive,
    /// Wait for Enter once the person has left: the seat is empty.
    Leave,
    /// Ask the eyes to remember the person.
    Remember,
}

/// One step of the script.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub name: &'static str,
    pub say: &'static str,
    pub tags: &'static [&'static str],
    pub action: Do,
}

const fn step(
    name: &'static str,
    say: &'static str,
    tags: &'static [&'static str],
    action: Do,
) -> Step {
    Step {
        name,
        say,
        tags,
        action,
    }
}

/// The steps for one person (`docs/vision-eval.md`, "The session script"):
/// with `remember`, the lamp is asked to remember them first; without
/// glasses, the glasses step is left out.
pub fn steps_for(person: &Person, remember: bool) -> Vec<Step> {
    let mut steps = vec![step("arrive", "Sit down in the seat.", &[], Do::Arrive)];
    if remember && person.enrolled {
        steps.push(step(
            "remember",
            "Look at the lamp while it remembers you.",
            &["facing"],
            Do::Remember,
        ));
    }
    steps.extend([
        step("look", "Look at the lamp.", &["facing"], Do::Timed(30)),
        step(
            "monitor",
            "Work: look at the monitor.",
            &["turned"],
            Do::Timed(90),
        ),
        step(
            "head_down",
            "Write on paper or read your phone, head down.",
            &["head_down"],
            Do::Timed(45),
        ),
        step(
            "talk",
            "Look at the lamp and talk normally.",
            &["facing"],
            Do::Timed(30),
        ),
        step(
            "covered",
            "Drink from a cup, rub your face, cover it with a hand.",
            &["covered"],
            Do::Timed(30),
        ),
    ]);
    if person.glasses {
        steps.push(step(
            "glasses",
            "Glasses on: look at the lamp, then the monitor.",
            &["glasses"],
            Do::Timed(60),
        ));
    }
    steps.extend([
        step(
            "lean",
            "Lean back, then lean in.",
            &["facing"],
            Do::Timed(40),
        ),
        step(
            "passer",
            "Someone walks behind you.",
            &["passer_behind"],
            Do::Timed(20),
        ),
        step("leave", "Stand up and leave the seat.", &[], Do::Leave),
        step("away", "Stay away from the seat.", &[], Do::Timed(20)),
        step("back", "Come back and sit down.", &[], Do::Arrive),
        step("back_look", "Look at the lamp.", &["facing"], Do::Timed(30)),
        step(
            "screen",
            "Hold up a face on a screen or paper beside you.",
            &["screen_face"],
            Do::Timed(30),
        ),
        step(
            "go",
            "Stand up and leave the seat for the next person.",
            &[],
            Do::Leave,
        ),
    ]);
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_parse_and_refuse() {
        assert_eq!(
            Person::parse("P1:enrolled:glasses").unwrap(),
            Person {
                id: "P1".into(),
                enrolled: true,
                glasses: true
            }
        );
        assert!(!Person::parse("S1:stranger").unwrap().enrolled);
        assert!(Person::parse("P1").is_err());
        assert!(Person::parse("P1:friend").is_err());
        assert!(Person::parse("Ann Smith:enrolled").is_err());
        assert!(Person::parse("P1:enrolled:hat").is_err());
    }

    #[test]
    fn the_script_follows_the_protocol() {
        let enrolled = Person::parse("P1:enrolled:glasses").unwrap();
        let steps = steps_for(&enrolled, true);
        assert_eq!(steps[0].action, Do::Arrive);
        assert_eq!(steps[1].action, Do::Remember);
        assert_eq!(steps.last().unwrap().action, Do::Leave);
        let timed: u32 = steps
            .iter()
            .filter_map(|step| match step.action {
                Do::Timed(seconds) => Some(seconds),
                _ => None,
            })
            .sum();
        assert_eq!(timed, 425);
        // A stranger is never remembered; no glasses, no glasses step.
        let stranger = Person::parse("S1:stranger").unwrap();
        let steps = steps_for(&stranger, true);
        assert!(
            steps
                .iter()
                .all(|step| step.action != Do::Remember && step.name != "glasses")
        );
        // Day 2: nobody is remembered again.
        assert!(
            steps_for(&enrolled, false)
                .iter()
                .all(|step| step.action != Do::Remember)
        );
    }

    #[test]
    fn events_round_trip_as_tagged_lines() {
        let event = Event::Seat {
            at_unix_ms: 5,
            at_us: 6,
            who: Some("P1".into()),
        };
        let line = serde_json::to_string(&event).unwrap();
        assert_eq!(
            line,
            r#"{"kind":"seat","at_unix_ms":5,"at_us":6,"who":"P1"}"#
        );
        assert_eq!(serde_json::from_str::<Event>(&line).unwrap(), event);
        assert_eq!(event.at_unix_ms(), 5);
    }
}
