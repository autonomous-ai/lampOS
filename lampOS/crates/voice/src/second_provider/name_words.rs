//! What the words of a line began with, beside lamp-name's hearing at its
//! start, counted in the journal and nothing else (`LAMP_NAME_WORDS_SHADOW=on`,
//! #9697). A shadow: no verdict reads it, and no word is written down.
//!
//! Why: on lamp-52e6's recording of 30 Nov, heylamp-7 heard 340 of 400
//! held-out calls at its bar, and 36 of the 60 it missed scored 0.5 to 0.9
//! (`name/near`); 15 of the 19 lines that woke it and were no call began
//! with other words ("OK Lamp", "Hey Lynn"). Whether the speech to text
//! writes "Hey Lamp" for those near misses, and something else for the false
//! wakes, is what no kept set can say: the journals keep no words. This
//! counts it on a lamp. For each line the one rule judged that had a hearing
//! at its start (from 0.3 s before its first sound to
//! [`crate::attention::HEY_AT_THE_START_US`], 2.5 s, after it), one line:
//! the hearing's band ([`Band`]: under lamp-name's bar, or at it), its
//! score, what the words began with ([`Began`]), and whether the line was
//! answered.

/// The switch, in the second worker's environment: `on` exactly.
pub const ENVIRONMENT: &str = "LAMP_NAME_WORDS_SHADOW";

/// Whether the switch is on, from its value.
pub fn on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// lamp-name's hearing at a line's start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Band {
    /// Said on `name/near` only: 0.5 up to lamp-name's bar.
    Near,
    /// Said on `name/heard`: at lamp-name's bar or over, today's call.
    Bar,
}

impl Band {
    fn as_str(self) -> &'static str {
        match self {
            Self::Near => "near",
            Self::Bar => "bar",
        }
    }
}

/// What a line's words began with. Never the words themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Began {
    /// "Hey Lamp", "Hi Lamp" or "Hello Lamp".
    GreetingLamp,
    /// A greeting, then "Lam" or "Lamb": the name in another accent (the
    /// Team Lead's ruling of 7 Dec 2026 on #9697 counts these as calls).
    GreetingLamOrLamb,
    /// "OK Lamp" or "Okay Lamp": not a call (the product owner, 30 Nov).
    OkLamp,
    /// A greeting, then a word set off as a name is ("Hey Lynn,", "Hi Mark.").
    GreetingAnotherName,
    /// Any other words.
    Other,
    /// No words came back.
    NoWords,
}

impl Began {
    fn as_str(self) -> &'static str {
        match self {
            Self::GreetingLamp => "greeting_lamp",
            Self::GreetingLamOrLamb => "greeting_lam_or_lamb",
            Self::OkLamp => "ok_lamp",
            Self::GreetingAnotherName => "greeting_another_name",
            Self::Other => "other",
            Self::NoWords => "no_words",
        }
    }
}

const GREETINGS: [&str; 3] = ["hey", "hi", "hello"];
/// Said before a call and no part of it ("Um, hey Lamp", "Okay, hey Lamp").
const FILLERS: [&str; 6] = ["um", "uh", "oh", "so", "well", "hmm"];

/// A word of `heard` in lower case without its marks, and whether it was
/// set off: a stop, comma or the like right after it, or the line's end.
fn words(heard: &str) -> Vec<(String, bool, bool)> {
    heard
        .split_whitespace()
        .filter_map(|piece| {
            let word: String = piece
                .chars()
                .filter(|letter| letter.is_alphanumeric() || *letter == '\'')
                .collect();
            if word.is_empty() {
                return None;
            }
            let set_off = piece
                .chars()
                .last()
                .is_some_and(|last| matches!(last, ',' | '.' | '!' | '?' | ';' | ':'));
            let capital = word.chars().next().is_some_and(char::is_uppercase);
            Some((word.to_lowercase(), set_off, capital))
        })
        .collect()
}

/// What `heard`, a line's words as the speech to text wrote them, began with.
pub fn began_with(heard: &str) -> Began {
    if let Some(robot) = crate::call_name::robot() {
        return if robot.called(heard) {
            Began::GreetingLamp
        } else if heard.trim().is_empty() {
            Began::NoWords
        } else {
            Began::Other
        };
    }
    let mut words = words(heard);
    if words.is_empty() {
        return Began::NoWords;
    }
    let last = words.len() - 1;
    words[last].1 = true;
    let mut rest = words.as_slice();
    while let [(word, _, _), more @ ..] = rest
        && FILLERS.contains(&word.as_str())
    {
        rest = more;
    }
    // "Okay, hey Lamp" is a call; "Okay Lamp" is not one.
    if let [(first, _, _), (second, _, _), ..] = rest
        && matches!(first.as_str(), "ok" | "okay")
    {
        if second == "lamp" {
            return Began::OkLamp;
        }
        rest = &rest[1..];
    }
    match rest {
        [(greeting, _, _), (name, set_off, capital), ..]
            if GREETINGS.contains(&greeting.as_str()) =>
        {
            match name.as_str() {
                "lamp" => Began::GreetingLamp,
                "lam" | "lamb" => Began::GreetingLamOrLamb,
                // "Hey Lynn," and "Hi mark." are names; "Hey can you" is not,
                // and neither is "Hey I think".
                _ if *set_off || (*capital && name != "i" && !name.starts_with("i'")) => {
                    Began::GreetingAnotherName
                }
                _ => Began::Other,
            }
        }
        _ => Began::Other,
    }
}

/// What the newest line's own words began with, as the speech to text wrote
/// them, and its request: noted before anything is put in their place.
static RAW: std::sync::Mutex<Option<(u64, Began)>> = std::sync::Mutex::new(None);

/// Notes what `heard` began with for `request`: its own words as the speech
/// to text wrote them, before a first word is made the name on a near
/// hearing (`LAMP_NAME_NEAR`), before the name is put in for a line with no
/// words, and before an earlier line's words are put before them. The count
/// is of the words alone: a word mended by lamp-name's hearing is no second
/// sign beside that hearing (Reviewer 1 on #9714).
pub fn raw(request: u64, heard: &str) {
    if let Ok(mut raw) = RAW.lock() {
        *raw = Some((request, began_with(heard)));
    }
}

/// What `request`'s own words began with ([`raw`]), if they were noted.
pub fn raw_began(request: u64) -> Option<Began> {
    RAW.lock()
        .ok()
        .and_then(|raw| *raw)
        .filter(|(of, _)| *of == request)
        .map(|(_, began)| began)
}

/// The hearing at a line's start: lamp-name's own (`name/heard`, `named`, its
/// score) if it counted for the line's start, else its best near hearing
/// there (`name/near`, `near`). None when it heard neither.
pub fn hearing(named: Option<f32>, near: Option<f32>) -> Option<(Band, f32)> {
    named
        .map(|score| (Band::Bar, score))
        .or(near.map(|score| (Band::Near, score)))
}

/// The journal's line for `request`: counts and a score, no words.
pub fn line(request: u64, (band, score): (Band, f32), began: Began, answered: bool) -> String {
    format!(
        "lamp-voice second: request {request}: name words shadow: band={} score={score:.3} began={} answered={} ({ENVIRONMENT})",
        band.as_str(),
        began.as_str(),
        if answered { "yes" } else { "no" },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_is_on_exactly() {
        assert!(on(Some("on")));
        for off in [
            None,
            Some(""),
            Some("off"),
            Some("ON"),
            Some("1"),
            Some("shadow"),
        ] {
            assert!(!on(off), "{off:?}");
        }
    }

    #[test]
    fn a_greeting_and_the_name_is_told_from_every_other_beginning() {
        for (heard, began) in [
            ("Hey Lamp, what time is it?", Began::GreetingLamp),
            ("hey lamp", Began::GreetingLamp),
            ("Hi, Lamp. What day is it?", Began::GreetingLamp),
            ("Hello Lamp!", Began::GreetingLamp),
            ("Um, hey Lamp, are you there?", Began::GreetingLamp),
            ("Okay, hey Lamp, what's the weather?", Began::GreetingLamp),
            ("Hey Lamb, what time is it?", Began::GreetingLamOrLamb),
            ("Hey, Lam.", Began::GreetingLamOrLamb),
            ("OK Lamp, turn the light on.", Began::OkLamp),
            ("Okay, Lamp.", Began::OkLamp),
            ("Hey Lynn, are you coming?", Began::GreetingAnotherName),
            ("Hi mark.", Began::GreetingAnotherName),
            ("Hey Lampshade is here", Began::GreetingAnotherName),
            ("Hello Lambert, how are you?", Began::GreetingAnotherName),
            ("Hey man", Began::GreetingAnotherName),
            ("Hey can you pass me that?", Began::Other),
            ("Hey I think we should go.", Began::Other),
            ("Hey I'm here", Began::Other),
            ("Lamp, what time is it?", Began::Other),
            ("Turn on the lamp.", Began::Other),
            ("Hey.", Began::Other),
            ("Okay.", Began::Other),
            ("", Began::NoWords),
            (" ... ", Began::NoWords),
        ] {
            assert_eq!(began_with(heard), began, "{heard:?}");
        }
    }

    #[test]
    fn a_hearing_at_the_bar_comes_before_a_near_one() {
        assert_eq!(hearing(Some(0.93), Some(0.97)), Some((Band::Bar, 0.93)));
        assert_eq!(hearing(None, Some(0.62)), Some((Band::Near, 0.62)));
        assert_eq!(hearing(None, None), None);
    }

    /// The journal's line has counts and a score, and never a word of the
    /// line: its text is a fixed one for every `Began`.
    #[test]
    fn the_line_says_no_words() {
        assert_eq!(
            line(
                7,
                (Band::Near, 0.6149),
                began_with("Hey Lamp, call my wife"),
                false
            ),
            "lamp-voice second: request 7: name words shadow: band=near score=0.615 began=greeting_lamp answered=no (LAMP_NAME_WORDS_SHADOW)"
        );
        let said = line(
            8,
            (Band::Bar, 1.0),
            began_with("Hey Lynn, the password is swordfish"),
            true,
        );
        assert_eq!(
            said,
            "lamp-voice second: request 8: name words shadow: band=bar score=1.000 began=greeting_another_name answered=yes (LAMP_NAME_WORDS_SHADOW)"
        );
        assert!(!said.to_lowercase().contains("lynn") && !said.contains("swordfish"));
    }
}
