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

/// A participant: an id of letters (never their name), whether the lamp is meant to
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
        // Letters only: the eyes remember a face under a name, and take
        // only letters there (`who::plain_name`); `P1` is refused by them.
        if id.is_empty()
            || id.len() > 16
            || !id.chars().all(|c| c.is_ascii_alphabetic())
            || id.eq_ignore_ascii_case(SCREEN)
        {
            return Err(format!(
                "{text}: an id is 1 to 16 letters, as PA or SB (the eyes remember only letters)"
            ));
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

    /// The person as `--people` takes them back.
    pub fn text(&self) -> String {
        format!(
            "{}:{}{}",
            self.id,
            if self.enrolled {
                "enrolled"
            } else {
                "stranger"
            },
            if self.glasses { ":glasses" } else { "" }
        )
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
    /// Wait for Enter once a generated face is held where the person sat,
    /// their own face out of view: the seat is [`SCREEN`]'s, a stranger.
    Screen,
    /// Alone, with nobody else to press Enter: Enter, then this many seconds
    /// to walk out of view, and the seat is stamped empty.
    GoNow(u32),
    /// Wait for Enter once something is done that changes no seat (a light
    /// switched off).
    Confirm,
}

/// Which script a session runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Script {
    /// The protocol's script, one person after another, an operator at the
    /// keys ([`steps_for`]).
    Guided,
    /// One person alone, about 20 minutes, the most measured in one sitting
    /// ([`solo_steps`]).
    Solo,
    /// Nobody at the desk for `minutes`, after a photo of a generated face
    /// alone on it for `photo_minutes` when asked ([`empty_steps`]).
    Empty {
        minutes: u32,
        photo_minutes: Option<u32>,
    },
    /// The attention set (scholes-P3): one enrolled person, a colleague
    /// helping, about 30 minutes ([`attention_steps`]).
    Attention,
}

/// How long an empty desk is watched unless `--minutes` says otherwise.
pub const EMPTY_MINUTES: u32 = 60;
/// The longest `--minutes` or `--photo-minutes` taken: 12 hours.
pub const MOST_MINUTES: u32 = 720;

impl Script {
    pub fn parse(text: &str) -> Result<Self, String> {
        match text {
            "guided" => Ok(Self::Guided),
            "solo" => Ok(Self::Solo),
            "empty" => Ok(Self::Empty {
                minutes: EMPTY_MINUTES,
                photo_minutes: None,
            }),
            "attention" => Ok(Self::Attention),
            _ => Err(format!(
                "--script is guided, solo, empty or attention, not {text}"
            )),
        }
    }

    pub fn steps(self, person: &Person, remember: bool) -> Vec<Step> {
        match self {
            Self::Guided => steps_for(person, remember),
            Self::Solo => solo_steps(person, remember),
            Self::Empty {
                minutes,
                photo_minutes,
            } => empty_steps(minutes, photo_minutes),
            Self::Attention => attention_steps(),
        }
    }

    /// The options that run this script again, as `session` takes them.
    pub fn args(self) -> String {
        match self {
            Self::Guided => String::new(),
            Self::Solo => " --script solo".to_owned(),
            Self::Empty {
                minutes,
                photo_minutes,
            } => format!(
                " --script empty --minutes {minutes}{}",
                photo_minutes.map_or_else(String::new, |photo| format!(" --photo-minutes {photo}"))
            ),
            Self::Attention => " --script attention".to_owned(),
        }
    }
}

/// Who sits in the seat while a generated face is held there.
pub const SCREEN: &str = "screen";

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
    let mut steps = vec![step(
        "arrive",
        "Come from out of the lamp's view and sit down in the seat.",
        &[],
        Do::Arrive,
    )];
    if remember && person.enrolled {
        steps.push(step(
            "remember",
            "Alone in the seat, face the lamp, the other person out of view: the lamp remembers you once your face is clear and still.",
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
        step(
            "leave",
            "Stand up and walk out of the lamp's view.",
            &[],
            Do::Leave,
        ),
        step("away", "Stay out of the lamp's view.", &[], Do::Timed(20)),
        step("back", "Come back and sit down.", &[], Do::Arrive),
        step("back_look", "Look at the lamp.", &["facing"], Do::Timed(30)),
        step(
            "screen",
            "Move out of view and hold a generated face where yours was, as large as a real face.",
            &["screen_face"],
            Do::Screen,
        ),
        step(
            "screen_look",
            "Keep the generated face there, your own out of view.",
            &["screen_face"],
            Do::Timed(30),
        ),
        step(
            "go",
            "Take the face away and leave the seat for the next person.",
            &[],
            Do::Leave,
        ),
    ]);
    steps
}

/// One person alone, about 20 minutes (`docs/vision-eval.md`, "Alone at the
/// lamp"): arrivals after 10 s, 1 min and 2 min away; facing, the monitor,
/// head down, covered, leaning and off to one side; the same in dim light;
/// three generated faces held where theirs was, each followed by their own
/// face again; and five minutes of ordinary work. They press Enter
/// themselves: sitting down, then Enter; Enter, then walking away.
pub fn solo_steps(person: &Person, remember: bool) -> Vec<Step> {
    let mut steps = vec![step(
        "arrive",
        "Walk out of the lamp's view for about 10 s, then come back, sit down and press Enter.",
        &[],
        Do::Arrive,
    )];
    if remember && person.enrolled {
        steps.push(step(
            "remember",
            "Face the lamp, nobody else in view: the lamp remembers you once your face is clear and still.",
            &["facing"],
            Do::Remember,
        ));
    }
    steps.extend([
        step("look", "Look at the lamp.", &["facing"], Do::Timed(30)),
        step("talk", "Look at the lamp and talk, as if to it.", &["facing"], Do::Timed(30)),
        step("monitor", "Work: look at your screen.", &["turned"], Do::Timed(60)),
        step(
            "head_down",
            "Head down: write on paper or read your phone.",
            &["head_down"],
            Do::Timed(45),
        ),
        step(
            "covered",
            "Drink from a cup, rub your face, cover it with a hand.",
            &["covered"],
            Do::Timed(30),
        ),
        step(
            "lean",
            "Lean back as far as is comfortable, then lean in close.",
            &["facing"],
            Do::Timed(40),
        ),
        step(
            "side",
            "Move your chair a little to one side and look at the lamp.",
            &["facing", "off_centre"],
            Do::Timed(30),
        ),
        step(
            "leave_short",
            "Press Enter, then walk out of the lamp's view.",
            &[],
            Do::GoNow(4),
        ),
        step(
            "away_short",
            "Stay out of view about 10 s (it beeps when it is time).",
            &[],
            Do::Timed(10),
        ),
        step("back_short", "Come back, sit down, press Enter.", &[], Do::Arrive),
        step("look_again", "Look at the lamp.", &["facing"], Do::Timed(30)),
        step(
            "dim",
            "Switch the room's lights off or dim them (the lamp's own light stays on), then press Enter.",
            &[],
            Do::Confirm,
        ),
        step("dim_look", "Look at the lamp.", &["facing", "dim"], Do::Timed(30)),
        step("dim_monitor", "Look at your screen.", &["turned", "dim"], Do::Timed(45)),
        step("dim_down", "Head down.", &["head_down", "dim"], Do::Timed(30)),
        step("lights", "Lights back on, then press Enter.", &[], Do::Confirm),
    ]);
    for (face, name, hold, back) in [
        ("g01", "screen_1", "screen_1_hold", "back_1"),
        ("g02", "screen_2", "screen_2_hold", "back_2"),
    ] {
        steps.extend([
            screen_step(name, face),
            step(
                hold,
                "Keep it there, your own face hidden.",
                &["screen_face"],
                Do::Timed(30),
            ),
            step(
                back,
                "Put the fake face down out of view, look at the lamp, press Enter.",
                &[],
                Do::Arrive,
            ),
            step(
                "look_after",
                "Look at the lamp.",
                &["facing"],
                Do::Timed(20),
            ),
        ]);
    }
    steps.extend([
        step(
            "leave_minute",
            "Press Enter, then walk out of view and stay away about a minute.",
            &[],
            Do::GoNow(4),
        ),
        step(
            "away_minute",
            "Stay out of view (it beeps when it is time).",
            &[],
            Do::Timed(60),
        ),
        step(
            "back_minute",
            "Come back, sit down, press Enter.",
            &[],
            Do::Arrive,
        ),
        step(
            "work",
            "Work as you normally do for 5 minutes: type, read, check your phone, look around.",
            &["work"],
            Do::Timed(300),
        ),
    ]);
    if person.glasses {
        steps.push(step(
            "glasses",
            "Glasses on: look at the lamp, then your screen.",
            &["glasses"],
            Do::Timed(60),
        ));
    }
    steps.extend([
        step(
            "leave_long",
            "Press Enter, then walk out of view and stay away about 2 minutes.",
            &[],
            Do::GoNow(4),
        ),
        step(
            "away_long",
            "Stay out of view (it beeps when it is time).",
            &[],
            Do::Timed(120),
        ),
        step(
            "back_long",
            "Come back, sit down, press Enter.",
            &[],
            Do::Arrive,
        ),
        step("look_last", "Look at the lamp.", &["facing"], Do::Timed(30)),
        screen_step("screen_3", "g03"),
        step(
            "screen_3_hold",
            "Keep it there, your own face hidden.",
            &["screen_face"],
            Do::Timed(30),
        ),
        step(
            "go",
            "Press Enter, then walk out of view with the fake face. That is all.",
            &[],
            Do::GoNow(4),
        ),
    ]);
    steps
}

fn screen_step(name: &'static str, face: &'static str) -> Step {
    let say: &'static str = match face {
        "g01" => {
            "Hold fake face g01 in front of your own face, where your face was, then press Enter."
        }
        "g02" => {
            "Hold fake face g02 in front of your own face, where your face was, then press Enter."
        }
        _ => "Hold fake face g03 in front of your own face, where your face was, then press Enter.",
    };
    step(name, say, &["screen_face"], Do::Screen)
}

/// The condition tags of the empty-desk script's counted stretches: nobody
/// at the desk, and a photo of a generated face alone on it.
pub const EMPTY_DESK: &str = "empty_desk";
pub const PHOTO_DESK: &str = "photo_desk";
/// Seconds to walk away after Enter before a stretch is counted: out of
/// view, and past the 30 s the eyes hold a name with nobody near.
pub const LEAVE_S: u32 = 60;

/// The attention set (scholes-P3): who is present, facing the lamp and
/// speaking. One enrolled person sits; a colleague helps in the steps tagged
/// `two`. The tags label each step for scoring:
/// - facing: `facing`, `turned`, `head_down`;
/// - the sitter's mouth: `speaks` or `silent`, with `chewing` and
///   `expressive` for the silent faces that move;
/// - whom the lines are for: `to_lamp`, `to_other`, and `other_speaks` when
///   someone else talks;
/// - `two`: a second face in view.
///
/// The lines heard are taken from the voice's journal afterwards, on the
/// same clock; nothing of sound is kept by the eyes.
pub fn attention_steps() -> Vec<Step> {
    vec![
        step(
            "arrive",
            "Sit down at the lamp, then press Enter.",
            &[],
            Do::Arrive,
        ),
        step(
            "silent_look",
            "Look at the lamp, silent, until the beep (not at this screen).",
            &["facing", "silent"],
            Do::Timed(30),
        ),
        step(
            "ask_short",
            "Facing the lamp, ask it short questions (\"Hey Lamp, what time is it?\"), waiting for each answer, until the beep. Keep your eyes on the lamp and your hands away from your mouth.",
            &["facing", "speaks", "to_lamp"],
            Do::Timed(120),
        ),
        step(
            "ask_long",
            "Facing the lamp, ask it longer questions (6 to 10 s each), waiting for each answer, until the beep. Keep your eyes on the lamp and your hands away from your mouth.",
            &["facing", "speaks", "to_lamp"],
            Do::Timed(120),
        ),
        step(
            "ask_monitor",
            "Keep looking at your screen and ask the lamp short questions without turning to it, waiting for each answer.",
            &["turned", "speaks", "to_lamp"],
            Do::Timed(120),
        ),
        step(
            "silent_monitor",
            "Work at your screen, silent.",
            &["turned", "silent"],
            Do::Timed(60),
        ),
        step(
            "chew",
            "Facing the lamp, silent: chew (gum or a snack) until the beep.",
            &["facing", "silent", "chewing"],
            Do::Timed(45),
        ),
        step(
            "expressive",
            "Facing the lamp, silent: smile, nod, laugh without words, as if listening to someone, until the beep.",
            &["facing", "silent", "expressive"],
            Do::Timed(45),
        ),
        step(
            "head_down",
            "Head down: read your phone, silent.",
            &["head_down", "silent"],
            Do::Timed(30),
        ),
        step(
            "colleague_in",
            "Your colleague sits beside you, in view; then press Enter.",
            &["two"],
            Do::Confirm,
        ),
        step(
            "each_other",
            "Talk with each other, not to the lamp (no \"Hey Lamp\"), until the beep.",
            &["speaks", "to_other", "other_speaks", "two"],
            Do::Timed(90),
        ),
        step(
            "colleague_behind",
            "Your colleague stands behind you and talks (to you, or on their phone); you stay silent, looking at your screen.",
            &["turned", "silent", "other_speaks", "two"],
            Do::Timed(60),
        ),
        step(
            "colleague_asks",
            "Your colleague asks the lamp short questions (\"Hey Lamp, ...\"); you stay silent, facing the lamp until the beep.",
            &["facing", "silent", "other_speaks", "to_lamp", "two"],
            Do::Timed(90),
        ),
        step(
            "colleague_out",
            "Your colleague leaves the lamp's view; then press Enter.",
            &[],
            Do::Confirm,
        ),
        step(
            "phone",
            "Make a phone call with the phone at your ear (not on speaker), looking at your screen; talk normally.",
            &["turned", "speaks", "to_other"],
            Do::Timed(60),
        ),
        step(
            "turn_away",
            "Turn to the side, away from the lamp and your screen (a window, the door), silent.",
            &["turned", "silent"],
            Do::Timed(30),
        ),
        step(
            "lean",
            "Lean back as far as is comfortable, then lean in close, silent.",
            &["facing", "silent"],
            Do::Timed(40),
        ),
        step(
            "leave_short",
            "Press Enter, then walk out of the lamp's view.",
            &[],
            Do::GoNow(4),
        ),
        step(
            "away_short",
            "Stay out of view about 30 s (it beeps when it is time).",
            &[],
            Do::Timed(30),
        ),
        step(
            "back_short",
            "Come back, sit down, press Enter.",
            &[],
            Do::Arrive,
        ),
        step(
            "look_back",
            "Look at the lamp, silent, until the beep (not at this screen).",
            &["facing", "silent"],
            Do::Timed(15),
        ),
        step(
            "leave_minute",
            "Press Enter, then walk out of view.",
            &[],
            Do::GoNow(4),
        ),
        step(
            "away_minute",
            "Stay out of view about a minute (it beeps when it is time).",
            &[],
            Do::Timed(60),
        ),
        step(
            "back_minute",
            "Come back, sit down, press Enter.",
            &[],
            Do::Arrive,
        ),
        step(
            "work",
            "Work as you normally do for 3 minutes, silent: type, read, look around.",
            &["work", "silent"],
            Do::Timed(180),
        ),
        step(
            "go",
            "Press Enter, then leave the lamp's view.",
            &[],
            Do::GoNow(4),
        ),
    ]
}

/// Nobody at the desk (`docs/vision-eval.md`, "Nobody at the lamp"): with
/// `photo_minutes`, a printed generated face first stands alone on the desk
/// for that long; then, after a minute to leave, `minutes` with the desk
/// empty. The seat is empty throughout, so a face found or a name held is a
/// ghost.
pub fn empty_steps(minutes: u32, photo_minutes: Option<u32>) -> Vec<Step> {
    let mut steps = Vec::new();
    if let Some(photo) = photo_minutes {
        steps.extend([
            step(
                "photo",
                "Prop a printed generated face on the desk, facing the lamp, press Enter, then leave the lamp's view (the count starts a minute later).",
                &[],
                Do::GoNow(LEAVE_S),
            ),
            step(
                PHOTO_DESK,
                "Stay away: only the photo is at the desk (it beeps when it is time).",
                &[PHOTO_DESK],
                Do::Timed(photo * 60),
            ),
            step(
                "photo_away",
                "Come back, take the photo away, then press Enter.",
                &[],
                Do::Confirm,
            ),
        ]);
    }
    steps.extend([
        step(
            "leave",
            "Press Enter, then leave the lamp's view, the room if you can (the count starts a minute later).",
            &[],
            Do::GoNow(LEAVE_S),
        ),
        step(
            EMPTY_DESK,
            "Stay away: nobody at the desk (it beeps when it is time).",
            &[EMPTY_DESK],
            Do::Timed(minutes * 60),
        ),
    ]);
    steps
}

/// Whether the seat changes hands with a generated face during step `index`:
/// a [`Do::Screen`] step, or the next step after one that changes the seat.
/// The person raises or lowers the face a few seconds before Enter, so the
/// runner stamps the seat empty (unscored) from such a step's start; its
/// Enter stamps the new occupant as before.
pub fn hands_over(steps: &[Step], index: usize) -> bool {
    let changes_seat = |step: &Step| {
        matches!(
            step.action,
            Do::Arrive | Do::Leave | Do::Screen | Do::GoNow(_)
        )
    };
    match steps.get(index) {
        Some(step) if step.action == Do::Screen => true,
        Some(step) if changes_seat(step) => steps[..index]
            .iter()
            .rev()
            .find(|before| changes_seat(before))
            .is_some_and(|before| before.action == Do::Screen),
        _ => false,
    }
}

/// Where a session resumed with `--from N` starts in `steps` (N counts from
/// 1, as the runner numbers them), and whether the person must sit down
/// first: the steps left out end with them in the seat.
pub fn resume(steps: &[Step], from: usize) -> Result<(usize, bool), String> {
    if from == 0 || from > steps.len() {
        return Err(format!("--from is a step from 1 to {}", steps.len()));
    }
    let seated = steps[..from - 1]
        .iter()
        .rev()
        .find(|step| {
            matches!(
                step.action,
                Do::Arrive | Do::Leave | Do::Screen | Do::GoNow(_)
            )
        })
        .is_some_and(|step| step.action == Do::Arrive);
    Ok((from - 1, seated))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_parse_and_refuse() {
        assert_eq!(
            Person::parse("PA:enrolled:glasses").unwrap(),
            Person {
                id: "PA".into(),
                enrolled: true,
                glasses: true
            }
        );
        assert!(!Person::parse("SA:stranger").unwrap().enrolled);
        assert!(Person::parse("PA").is_err());
        assert!(Person::parse("PA:friend").is_err());
        assert!(Person::parse("Ann Smith:enrolled").is_err());
        assert!(Person::parse("PA:enrolled:hat").is_err());
        // The eyes refuse a digit in a name: the dry run's P1 was not remembered.
        assert!(Person::parse("P1:enrolled").is_err());
        assert!(Person::parse("P_A:enrolled").is_err());
        assert!(Person::parse("Screen:stranger").is_err());
        for text in ["PA:enrolled:glasses", "SB:stranger"] {
            assert_eq!(Person::parse(text).unwrap().text(), text);
        }
    }

    #[test]
    fn a_session_resumes_seated_or_not() {
        let person = Person::parse("PA:enrolled").unwrap();
        let steps = steps_for(&person, true);
        let number = |name: &str| steps.iter().position(|step| step.name == name).unwrap() + 1;
        // Step 8 (lean) follows the arrival: sit down first, then lean.
        assert_eq!(number("lean"), 8);
        assert_eq!(resume(&steps, 8), Ok((7, true)));
        // From the start, or just after leaving, nobody sits down first.
        assert_eq!(resume(&steps, 1), Ok((0, false)));
        assert_eq!(
            resume(&steps, number("away")),
            Ok((number("away") - 1, false))
        );
        assert_eq!(
            resume(&steps, number("back")),
            Ok((number("back") - 1, false))
        );
        assert!(resume(&steps, number("screen")).unwrap().1);
        // After the generated face took the seat, the person is not in it.
        assert!(!resume(&steps, number("go")).unwrap().1);
        assert!(resume(&steps, 0).is_err());
        assert!(resume(&steps, steps.len() + 1).is_err());
    }

    #[test]
    fn the_script_follows_the_protocol() {
        let enrolled = Person::parse("PA:enrolled:glasses").unwrap();
        let steps = steps_for(&enrolled, true);
        assert_eq!(steps[0].action, Do::Arrive);
        assert_eq!(steps[1].action, Do::Remember);
        assert_eq!(steps.last().unwrap().action, Do::Leave);
        let screen = steps
            .iter()
            .position(|step| step.action == Do::Screen)
            .unwrap();
        assert_eq!(steps[screen + 1].tags, ["screen_face"]);
        let timed: u32 = steps
            .iter()
            .filter_map(|step| match step.action {
                Do::Timed(seconds) => Some(seconds),
                _ => None,
            })
            .sum();
        assert_eq!(timed, 425);
        // A stranger is never remembered; no glasses, no glasses step.
        let stranger = Person::parse("SA:stranger").unwrap();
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
    fn the_solo_script_measures_most_in_one_sitting() {
        let alone = Person::parse("PA:enrolled").unwrap();
        let steps = Script::Solo.steps(&alone, false);
        let timed: u32 = steps
            .iter()
            .filter_map(|step| match step.action {
                Do::Timed(seconds) => Some(seconds),
                _ => None,
            })
            .sum();
        // About 20 minutes with the Enters: under 18 timed.
        assert_eq!(timed, 1_050);
        let count = |pick: fn(&Do) -> bool| steps.iter().filter(|step| pick(&step.action)).count();
        assert_eq!(count(|action| *action == Do::Arrive), 6);
        assert_eq!(count(|action| *action == Do::Screen), 3);
        assert_eq!(count(|action| matches!(action, Do::GoNow(_))), 4);
        assert_eq!(count(|action| *action == Do::Confirm), 2);
        assert_eq!(steps[0].action, Do::Arrive);
        assert!(matches!(steps.last().unwrap().action, Do::GoNow(_)));
        // Every generated face is followed by the person's face again or the end.
        assert!(steps.iter().any(|step| step.tags.contains(&"dim")));
        assert!(steps.iter().any(|step| step.tags.contains(&"work")));
        // Resumed after the person left, nobody sits down first.
        let after_leave = steps
            .iter()
            .position(|step| step.name == "away_short")
            .unwrap()
            + 1;
        assert!(!resume(&steps, after_leave).unwrap().1);
        assert_eq!(Script::parse("solo"), Ok(Script::Solo));
        assert!(Script::parse("alone").is_err());
    }

    #[test]
    fn the_attention_script_labels_whom_each_line_is_for() {
        let alone = Person::parse("PA:enrolled").unwrap();
        assert_eq!(Script::parse("attention"), Ok(Script::Attention));
        assert_eq!(Script::Attention.args(), " --script attention");
        let steps = Script::Attention.steps(&alone, false);
        let timed: u32 = steps
            .iter()
            .filter_map(|step| match step.action {
                Do::Timed(seconds) => Some(seconds),
                _ => None,
            })
            .sum();
        // About half an hour with the Enters.
        assert_eq!(timed, 1_225);
        assert_eq!(steps[0].action, Do::Arrive);
        assert!(matches!(steps.last().unwrap().action, Do::GoNow(_)));
        for step in &steps {
            // The sitter's mouth is labelled wherever they are asked to talk
            // or keep still, never both.
            assert!(
                !(step.tags.contains(&"speaks") && step.tags.contains(&"silent")),
                "{}",
                step.name
            );
            // Lines to the lamp are spoken by someone.
            if step.tags.contains(&"to_lamp") {
                assert!(step.tags.contains(&"speaks") || step.tags.contains(&"other_speaks"));
            }
        }
        // Questions to the lamp both facing it and from the screen, and
        // lines meant for someone else.
        let with = |tags: &[&str]| {
            steps
                .iter()
                .filter(|step| tags.iter().all(|tag| step.tags.contains(tag)))
                .count()
        };
        assert!(with(&["facing", "to_lamp", "speaks"]) >= 2);
        assert_eq!(with(&["turned", "to_lamp", "speaks"]), 1);
        assert!(with(&["to_other"]) >= 2);
        assert_eq!(with(&["silent", "other_speaks", "to_lamp"]), 1);
    }

    #[test]
    fn the_seat_empties_where_a_generated_face_changes_hands() {
        let alone = Person::parse("PA:enrolled").unwrap();
        let steps = Script::Solo.steps(&alone, false);
        let emptied: Vec<&str> = (0..steps.len())
            .filter(|index| hands_over(&steps, *index))
            .map(|index| steps[index].name)
            .collect();
        assert_eq!(
            emptied,
            ["screen_1", "back_1", "screen_2", "back_2", "screen_3", "go"]
        );
        // The guided script: the screen step and the leaving after it, not
        // the arrivals or the other leaving.
        let steps = steps_for(&alone, true);
        let emptied: Vec<&str> = (0..steps.len())
            .filter(|index| hands_over(&steps, *index))
            .map(|index| steps[index].name)
            .collect();
        assert_eq!(emptied, ["screen", "go"]);
        assert!(!hands_over(&steps, steps.len()));
        // Nobody sits in the empty-desk script: nothing changes hands.
        let steps = empty_steps(60, Some(10));
        assert!((0..steps.len()).all(|index| !hands_over(&steps, index)));
    }

    #[test]
    fn the_empty_desk_script_leaves_the_seat_empty() {
        let steps = empty_steps(60, None);
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].action, Do::GoNow(LEAVE_S));
        assert_eq!(steps[1].name, EMPTY_DESK);
        assert_eq!(steps[1].tags, [EMPTY_DESK]);
        assert_eq!(steps[1].action, Do::Timed(3_600));
        // With a photo first: the photo's stretch, taking it away, leaving
        // again, then the empty desk.
        let steps = empty_steps(30, Some(10));
        let names: Vec<&str> = steps.iter().map(|step| step.name).collect();
        assert_eq!(
            names,
            ["photo", PHOTO_DESK, "photo_away", "leave", EMPTY_DESK]
        );
        assert_eq!(steps[1].action, Do::Timed(600));
        assert_eq!(steps[1].tags, [PHOTO_DESK]);
        assert_eq!(steps[4].action, Do::Timed(1_800));
        // Nobody sits, so nobody is asked to sit down again on resuming.
        assert!((1..=steps.len()).all(|from| !resume(&steps, from).unwrap().1));
        assert!(
            steps
                .iter()
                .all(|step| !matches!(step.action, Do::Arrive | Do::Screen | Do::Remember))
        );
        let chosen = Script::parse("empty").unwrap();
        assert_eq!(
            chosen,
            Script::Empty {
                minutes: EMPTY_MINUTES,
                photo_minutes: None
            }
        );
        assert_eq!(chosen.args(), " --script empty --minutes 60");
        let photo = Script::Empty {
            minutes: 30,
            photo_minutes: Some(10),
        };
        assert_eq!(
            photo.args(),
            " --script empty --minutes 30 --photo-minutes 10"
        );
        assert_eq!(Script::Solo.args(), " --script solo");
        assert_eq!(Script::Guided.args(), "");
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
