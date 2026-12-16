//! A line that plainly asks for a timer or a reminder calls the schedule
//! (always on; it was `LAMP_SCHEDULE_ASKED`, on in the product). On lamp-4ace on 25 Oct (20:07, the ship build
//! 6819 on the product unit, a played line), "Lamp, remind me in three
//! minutes to call my sister." was answered "Three minutes, call your
//! sister." with no call at all, so nothing was set and nothing was said
//! three minutes later; the two asks before it had called `set_timer`.
//! Such a line's first chat round must call the function that sets it
//! (`tool_choice`): a duration from now `set_timer`, a clock time
//! `set_reminder`, as their descriptions ask. A line whose kind isn't
//! plain, a question about what is set, a cancel, and a line that takes the
//! ask back are asked as before.
use crate::known_faces::lower_words;

/// The removed switch's name, kept only as the journal's tag and for the
/// second route's and `process.rs`'s code that still names it; it is
/// read nowhere.
pub const ENVIRONMENT: &str = "LAMP_SCHEDULE_ASKED";

/// Always on: the switch was removed, as the product's unit had it on.
pub fn on() -> bool {
    true
}

/// The function a duration from now is set with.
pub const TIMER: &str = "set_timer";
/// The function a clock time is set with.
pub const REMINDER: &str = "set_reminder";

/// What may stand before the ask at a sentence's start, past a greeting.
const BEFORE: &[&str] = &[
    "hey", "hi", "hello", "ok", "okay", "lamp", "so", "and", "oh",
];
/// "Can you …", "Could you …": an ask, even ending in a question mark.
const ASKING: &[&str] = &["can", "could", "would", "will"];
/// The plain asks, at a sentence's start, and whether each is a timer's,
/// which may take its length with "for" ("a timer for ten minutes"); a
/// reminder's takes it only with "in", so "remind me to exercise for ten
/// minutes" says what to do, not when (reviewer-two's P2 on `50e0a193b`).
pub(crate) const ASKS: &[(&[&str], bool)] = &[
    (&["remind", "me"], false),
    (&["set", "a", "timer"], true),
    (&["set", "a", "reminder"], false),
    (&["set", "an", "alarm"], false),
    (&["start", "a", "timer"], true),
    (&["timer", "for"], true),
    (&["wake", "me"], false),
];
/// Units of a duration, whole words.
const UNITS: &[&str] = &[
    "second", "seconds", "minute", "minutes", "min", "mins", "hour", "hours", "half",
];

/// A word that, anywhere in the line, may take the ask back or put it in
/// doubt: "Actually no, don't.", "No wait, don't.", "don't bother", "Hold
/// on", "Can you cancel the timer?" (reviewer-three's and reviewer-two's P2s
/// on `52fbf23c4`). With one, nothing is forced: a missed force only means
/// the model answers as it would without the switch, while a wrong one sets
/// what nobody asked for. Words, not phrases, so no form of them slips past.
const DOUBT: &[&str] = &[
    "don't",
    "dont",
    "not",
    "no",
    "nope",
    "wait",
    "hold",
    "cancel",
    "stop",
    "never",
    "nevermind",
    "scratch",
    "forget",
    "bother",
    "actually",
    "instead",
    "rather",
    "unless",
    "maybe",
    "whichever",
    "either",
    "or",
    "ignore",
    "skip",
    "scrap",
    "changed",
    "mind",
    // Another operation, or a constraint the ask's time doesn't carry: a
    // repeat ("every day", repeat_reminder's), a later start ("starting at
    // noon"), a window (Third's P2s on `463b13972`).
    "every",
    "each",
    "daily",
    "weekly",
    "weekday",
    "weekdays",
    "weekend",
    "weekends",
    "starting",
    "from",
    "until",
    "till",
    "between",
    "before",
    "after",
    // A condition ("when the oven is ready", "if it rains"), a day of the
    // week or a span ("on Mondays", "twice a day", "for a week"): a one-off
    // from now or at a clock time may not be what was asked (Third's,
    // reviewer-three's and reviewer-two's P2s on `8e797acfe`).
    "when",
    "whenever",
    "if",
    "once",
    "soon",
    "while",
    "whilst",
    "monday",
    "mondays",
    "tuesday",
    "tuesdays",
    "wednesday",
    "wednesdays",
    "thursday",
    "thursdays",
    "friday",
    "fridays",
    "saturday",
    "saturdays",
    "sunday",
    "sundays",
    "everyday",
    "mornings",
    "afternoons",
    "evenings",
    "nights",
    "day",
    "days",
    "week",
    "weeks",
    "month",
    "months",
    "year",
    "years",
    "twice",
    "times",
    "per",
    "always",
];

/// A day, which may stand only before a clock time ("remind me tomorrow at
/// six") or after one ("at nine tonight"); a length runs from now, so "set
/// a timer tomorrow for ten minutes" forces nothing.
const DAY: &[&str] = &["today", "tonight", "tomorrow"];
/// A part of the day, only after a clock time ("at seven in the morning",
/// "at six this evening", "at nine tomorrow night").
const PARTS: &[&str] = &["morning", "afternoon", "evening", "night"];

/// Words that may stand between the ask and its time ("remind me tomorrow
/// at six", "wake me up at seven"), with a [`DAY`].
const BETWEEN: &[&str] = &["up", "please", "again"];

/// Which function a line that plainly asks for a timer or a reminder
/// ([`ASKS`]) at a sentence's start must call, from the words right after
/// the ask (reviewer-two's and reviewer-three's P2s on `50e0a193b` and
/// `52fbf23c4`): [`TIMER`] for a length from now ("remind me in three
/// minutes …", "set a timer for ten minutes"), [`REMINDER`] for a clock time
/// ("remind me at nine …", "remind me tomorrow at 6:30 …", "wake me up at
/// seven", "at noon"). A time later in the line ("remind me to tell her I got
/// home at nine", "it needs 20 minutes at 180 degrees") forces nothing, nor
/// one with more after the time than "to" and its task ([`plain_task`]), nor
/// a line with a word of [`DOUBT`] anywhere, nor one with a mark
/// ([`marked`]), nor one that is a question that isn't an ask, nor a keep
/// taken back ([`crate::remember::asked::withdrawn`]). It errs toward not
/// forcing.
pub fn asks_to_set(said: &str) -> Option<&'static str> {
    let said = said.replace('\u{2019}', "'");
    let all = lower_words(&said);
    if marked(&said)
        || crate::remember::asked::withdrawn(&said)
        || all.iter().any(|word| DOUBT.contains(&word.as_str()))
        // "…, leave it." (the reviewer-lead's P3 on `8e797acfe`); not "to
        // leave early".
        || all
            .windows(2)
            .any(|pair| pair[0] == "leave" && ["it", "that", "this", "them"].contains(&pair[1].as_str()))
    {
        return None;
    }
    // One sentence, the ask, beside at most greetings ("Lamp.", "Hey Lamp."):
    // a second one may take it back ("Ignore that.", "I changed my mind.")
    // or frame it (a translation), so it leaves the line to the model.
    let mut sentences = said
        .split_inclusive(['.', '!', '?', ';'])
        .filter(|sentence| {
            !lower_words(sentence)
                .iter()
                .all(|word| BEFORE.contains(&word.as_str()))
        });
    let (Some(sentence), None) = (sentences.next(), sentences.next()) else {
        return None;
    };
    let (words, timer, dated) = {
        // Its words with each comma kept as one (","), so a clause after the
        // ask's time ("…, translate that into French") is seen.
        let words: Vec<String> = sentence
            .split(',')
            .enumerate()
            .flat_map(|(at, clause)| {
                (at > 0)
                    .then(|| ",".to_owned())
                    .into_iter()
                    .chain(lower_words(clause))
            })
            .collect();
        let mut at = 0;
        while words
            .get(at)
            .is_some_and(|word| word == "," || word == "please" || BEFORE.contains(&word.as_str()))
        {
            at += 1;
        }
        let asking = words
            .get(at)
            .is_some_and(|word| ASKING.contains(&word.as_str()))
            && words.get(at + 1).is_some_and(|word| word == "you");
        if asking {
            at += 2;
            if words.get(at).is_some_and(|word| word == "please") {
                at += 1;
            }
        }
        if sentence.trim_end().ends_with('?') && !asking {
            return None;
        }
        ASKS.iter().find_map(|(phrase, timer)| {
            (words.len() > at + phrase.len()
                && words[at..at + phrase.len()]
                    .iter()
                    .zip(phrase.iter())
                    .all(|(word, ask)| word == ask))
            .then(|| {
                // "timer for" ends with its own "for": the length follows it.
                let after = at + phrase.len() - usize::from(phrase.last() == Some(&"for"));
                let mut from = after;
                while words.get(from).is_some_and(|word| {
                    BETWEEN.contains(&word.as_str()) || DAY.contains(&word.as_str())
                }) {
                    from += 1;
                }
                let dated = words[after..from]
                    .iter()
                    .any(|word| DAY.contains(&word.as_str()));
                (words[from..].to_vec(), *timer, dated)
            })
        })?
    };
    let (name, end) = match (length_end(&words, timer), clock_end(&words)) {
        (Some(end), None) if !dated => (TIMER, end),
        (None, Some(end)) => (REMINDER, end),
        _ => return None,
    };
    plain_task(&words[end..]).then_some(name)
}

/// Quoted, framed or measured words ("Translate: \u{201c}Remind me …\u{201d}",
/// "'Remind me in ten minutes to stretch' — translate that into French",
/// "at 10%") are not an ask to the lamp, and the tokenizer would drop the
/// marks (reviewer-two's P2 on `8e797acfe`). An apostrophe inside a word
/// ("don't", "o'clock"), a hyphen inside one ("half-hour") and the colon of
/// "6:30" are no mark.
fn marked(said: &str) -> bool {
    let chars: Vec<char> = said.chars().collect();
    let between = |at: usize, test: fn(&char) -> bool| {
        at > 0 && chars.get(at - 1).is_some_and(test) && chars.get(at + 1).is_some_and(test)
    };
    chars.iter().enumerate().any(|(at, c)| match *c {
        '\'' => !between(at, |c| c.is_alphabetic()),
        '-' => !between(at, |c| c.is_alphanumeric()),
        ':' => !between(at, |c| c.is_ascii_digit()),
        '"' | '\u{201c}' | '\u{201d}' | '\u{2018}' | '\u{2013}' | '\u{2014}' | '%' | '(' | ')'
        | '[' | ']' => true,
        _ => false,
    })
}

/// Where a length at the start of `words` ends: "in" (or "for", `by_for`, a
/// timer's), a number, and its unit within the next two words ("in half an
/// hour"), and "and a half" after it. "a"/"an" only right before its unit
/// ("in an hour"), so "in a few minutes" is no length (the reviewer-lead's
/// P3 on `463b13972`).
fn length_end(words: &[String], by_for: bool) -> Option<usize> {
    let lead = words.first()?;
    let count = words.get(1)?;
    if !(lead == "in" || (by_for && lead == "for"))
        || !(count.chars().all(|c| c.is_ascii_digit()) || is_a_number(count))
    {
        return None;
    }
    let last = if count == "a" || count == "an" { 3 } else { 4 };
    let unit = (2..words.len().min(last)).find(|&at| UNITS.contains(&words[at].as_str()))?;
    let end = unit + 1;
    let and_a_half = words
        .get(end..end + 3)
        .is_some_and(|tail| tail.iter().map(String::as_str).eq(["and", "a", "half"]));
    Some(if and_a_half { end + 3 } else { end })
}

/// Where a clock time at the start of `words` ends, when it stands as one:
/// "at" and a time ("9", "6 30" as "6:30" is read, "nine", "noon"), then
/// "am"/"pm", "o'clock" or "sharp", then a day or part of it ("tonight",
/// "tomorrow morning", "this evening", "in the morning").
fn clock_end(words: &[String]) -> Option<usize> {
    if words.first()? != "at" || !words.get(1).is_some_and(|word| starts_a_time(word)) {
        return None;
    }
    let digits = |word: &String| word.chars().all(|c| c.is_ascii_digit());
    let is = |at: usize, these: &[&str]| {
        words
            .get(at)
            .is_some_and(|word| these.contains(&word.as_str()))
    };
    let mut end = 2;
    if digits(&words[1])
        && words
            .get(2)
            .is_some_and(|word| word.len() == 2 && digits(word))
    {
        end = 3;
    }
    if is(end, &["am", "pm", "o'clock", "sharp"]) {
        end += 1;
    }
    if is(end, &["today", "tonight"]) {
        end += 1;
    } else if is(end, &["tomorrow"]) {
        end += 1 + usize::from(is(end + 1, PARTS));
    } else if is(end, &["this"]) && is(end + 1, PARTS) {
        end += 2;
    } else if is(end, &["in"]) && is(end + 1, &["the"]) && is(end + 2, PARTS) {
        end += 3;
    }
    Some(end)
}

/// What may follow the ask's time: nothing, "please", or "to" and a task
/// with no comma ("…, translate that into French"), second time or day in
/// it ("… to call Mom at ten", "… to check it in five minutes", "…
/// tomorrow"), but for a last ", please"; the task's own length stands ("…
/// to exercise for twenty minutes"). Anything else ("… when the oven is
/// ready", "… if it rains", "… on Mondays", ", leave it") leaves the line to
/// the model (the reviewer-lead's shape for the P2s on `8e797acfe`).
fn plain_task(rest: &[String]) -> bool {
    let rest = match rest {
        [rest @ .., comma, last] if comma == "," && last == "please" => rest,
        [rest @ .., last] if last == "please" => rest,
        rest => rest,
    };
    let Some((to, task)) = rest.split_first() else {
        return true;
    };
    to == "to"
        && !task.is_empty()
        && (0..task.len()).all(|at| {
            task[at] != ","
                && !DAY.contains(&task[at].as_str())
                && !PARTS.contains(&task[at].as_str())
                && length_end(&task[at..], false).is_none()
                && clock_end(&task[at..]).is_none()
        })
}

/// A number said as a word, as speech to text often writes small ones.
fn is_a_number(word: &str) -> bool {
    matches!(
        word,
        "a" | "an"
            | "one"
            | "two"
            | "three"
            | "four"
            | "five"
            | "six"
            | "seven"
            | "eight"
            | "nine"
            | "ten"
            | "fifteen"
            | "twenty"
            | "thirty"
            | "forty"
            | "fifty"
            | "sixty"
            | "half"
    )
}

/// The first word of a clock time: "9", "6:30" (split as "6", "30"),
/// "nine", "noon".
fn starts_a_time(word: &str) -> bool {
    word.chars().next().is_some_and(|c| c.is_ascii_digit())
        || (is_a_number(word) && !matches!(word, "a" | "an" | "half"))
        || matches!(word, "eleven" | "twelve" | "noon" | "midnight")
}

/// The force the second route's chat is given with the switch on
/// (`second_provider::net::Chat::forcing`): a request whose last message is
/// a person's line that plainly asks for a timer or a reminder must call
/// the function that sets it, read past the lamp's name too
/// (`second_provider::forced_past_the_name`).
pub(crate) fn force() -> crate::second_provider::net::Force {
    crate::second_provider::forced_past_the_name(as_said())
}

/// [`force`] on the line as said.
fn as_said() -> crate::second_provider::net::Force {
    std::sync::Arc::new(|messages: &[crate::second_provider::net::Message]| {
        let last = messages.last().filter(|message| message.role == "user")?;
        asks_to_set(last.words()?).map(|name| crate::second_provider::net::Forced {
            name,
            only: None,
            fields: None,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The plain asks, as speech to text writes them, and which function
    /// each must call; against the questions, cancels, unclear kinds and
    /// withdrawals that are asked as before.
    #[test]
    fn a_plain_ask_for_a_timer_or_a_reminder_is_told_apart() {
        for (said, name) in [
            ("Lamp, remind me in three minutes to call my sister.", TIMER),
            ("Lamp, remind me in one minute to check the oven.", TIMER),
            ("Lamp, set a timer for two minutes.", TIMER),
            ("Set a timer for 10 minutes.", TIMER),
            ("Can you remind me in an hour to stretch?", TIMER),
            ("Remind me at nine to take my pills.", REMINDER),
            ("Lamp, remind me tomorrow at 6:30 to leave early.", REMINDER),
            ("Wake me up at seven.", REMINDER),
            ("Set a reminder at noon to eat lunch.", REMINDER),
            // The time bound to the ask, whatever else the line says.
            (
                "Remind me in ten minutes to exercise for twenty minutes.",
                TIMER,
            ),
            ("Remind me in half an hour to check the oven.", TIMER),
            ("Hey Lamp. Remind me in ten minutes to stretch.", TIMER),
            ("Remind me at 9 pm to lock the door.", REMINDER),
            // A day or part of it in its place, the task's own words.
            ("Remind me at seven in the morning to run.", REMINDER),
            ("Remind me at nine tonight to call home.", REMINDER),
            ("Remind me in an hour and a half to call home.", TIMER),
            ("Set a timer for ten minutes please.", TIMER),
            (
                "Remind me in ten minutes to check what's in the oven.",
                TIMER,
            ),
            ("Remind me in ten minutes to call Sam, please.", TIMER),
            ("Remind me in ten minutes, please.", TIMER),
            ("Please, set a timer for five minutes.", TIMER),
        ] {
            assert_eq!(asks_to_set(said), Some(name), "{said}");
        }
        for said in [
            "Lamp, do I have any reminders?",
            "Will you remind me?",
            "How long is left on the timer?",
            "Cancel the timer.",
            "Remind me to buy milk.",
            "Remind me in a bit.",
            "Remind me at nine, in ten minutes, whichever comes first.",
            "Remind me in five minutes to call Mum. Actually, never mind.",
            "Don't remind me at nine.",
            "She said remind me in ten minutes.",
            // Reviewer-two's six on `50e0a193b`: a schedule withdrawal after
            // the ask, and a time that isn't the ask's.
            "Lamp, remind me in three minutes to stretch. Actually, don't remind me.",
            "Remind me in three minutes to stretch. Actually, do not set the timer.",
            "Remind me in three minutes to stretch. Actually, cancel the timer.",
            "Remind me to buy milk. My train got in at nine.",
            "Remind me to buy milk. I waited for ten minutes.",
            "Remind me to exercise for ten minutes.",
            "Remind me at nine to call home, do not set it at all.",
            // Reviewer-three's and reviewer-two's on `52fbf23c4`.
            "Remind me in five minutes to call Mom. Actually no, don't.",
            "Remind me in five minutes to call Mom. No wait, don't.",
            "Set a timer for ten minutes. Actually, don't bother.",
            "Remind me at nine to call Mom. Hold on, don't do that.",
            "Remind me to check the oven, it needs 20 minutes at 180 degrees.",
            "Remind me to take the pills I got at 3 pharmacies.",
            "Set a timer for ten minutes. Can you cancel the timer?",
            "Remind me to tell a colleague I got home at nine.",
            "Remind me to call Mom at nine.",
            // Readers' on `463b13972`/`8a385c639`: a second sentence, a
            // withdrawal word, another operation, a later constraint,
            // quoted words, a measure, no real length.
            "Set a timer for ten minutes. Ignore that.",
            "Set a timer for ten minutes. Oh, skip it.",
            "Remind me in five minutes to call Mom. Scrap that.",
            "Remind me at nine to call Mom. Leave it.",
            "Set a timer for ten minutes. I changed my mind.",
            "Set a timer for ten minutes. Please ignore that request.",
            "Remind me at nine to take my pills every day.",
            "Set a timer for ten minutes starting at noon.",
            "Translate this sentence into French. 'Remind me in ten minutes to stretch.'",
            "Say \u{201c}remind me in ten minutes\u{201d} in French.",
            "Remind me at 10% to charge my phone.",
            "Remind me in a few minutes.",
            "My train got in at nine. Remind me in an hour to call home.",
            // Readers' on `8e797acfe`: a repeat, a condition, a later start,
            // a single-quoted ask, a take-back after a comma, and a second
            // time or day in the task.
            "Remind me at nine to take my pills on Mondays.",
            "Remind me at nine on Mondays to take my pills.",
            "Set a timer for ten minutes when the oven is ready.",
            "Set a timer tomorrow for ten minutes.",
            "Start a timer tomorrow for ten minutes.",
            "Remind me in ten minutes if it rains.",
            "'Remind me in ten minutes to stretch' \u{2014} translate that into French.",
            "Remind me in ten minutes to stretch - translate that into French.",
            "Remind me in ten minutes (to stretch).",
            "Set a timer for ten minutes, leave it.",
            "Remind me at nine to call Mom, leave it.",
            "Remind me in ten minutes to call Mom tomorrow.",
            "Remind me in ten minutes to check the oven at six.",
            "Remind me at nine to check the cake in ten minutes.",
            "Remind me at nine to take my pills twice a day.",
            "Remind me at nine to take my pills for a week.",
            "Remind me in ten minutes to stretch, translate that into French.",
        ] {
            assert_eq!(asks_to_set(said), None, "{said}");
        }
    }

    /// The force names the function for an ask alone, never for a round
    /// that ends with a call's result.
    #[test]
    fn the_force_names_the_setting_function_for_an_ask_and_nothing_else() {
        use crate::second_provider::net::Message;
        let force = force();
        let ask = [Message::user(
            "Lamp, remind me in three minutes to call my sister.",
        )];
        assert_eq!(force(&ask).map(|forced| forced.name), Some(TIMER));
        assert_eq!(force(&[Message::user("What time is it?")]), None);
        let answered = [
            Message::user("Lamp, remind me in three minutes to call my sister."),
            Message::tool("c", "{\"ok\":true}".to_owned()),
        ];
        assert_eq!(force(&answered), None);
    }

    /// The same P2s on the wire: a plain ask's first round carries a
    /// `tool_choice` for the function that sets it; a withdrawal after the
    /// ask, or a time that isn't the ask's, carries none.
    #[test]
    fn a_taken_back_or_unbound_ask_sends_no_tool_choice() {
        use crate::second_provider::net::{Chat, Declare, Message};
        let tool = |name: &str| lamp_gemini::Tool {
            name: name.into(),
            description: "Set it.".into(),
            parameters: None,
            silent: false,
        };
        let declare: Declare = std::sync::Arc::new(move || vec![tool(TIMER), tool(REMINDER)]);
        let chat = Chat::deepseek("deepseek-chat", "k", declare, false).unwrap();
        chat.forcing(force());
        let choice = |said: &str| {
            chat.wire(&[Message::system("You are a lamp."), Message::user(said)])
                .2
                .get("tool_choice")
                .cloned()
        };
        let named =
            |name: &str| Some(serde_json::json!({"type": "function", "function": {"name": name}}));
        assert_eq!(
            choice("Lamp, remind me in three minutes to call my sister."),
            named(TIMER)
        );
        assert_eq!(
            choice("Remind me at nine to take my pills."),
            named(REMINDER)
        );
        for said in [
            "Lamp, remind me in three minutes to stretch. Actually, don't remind me.",
            "Remind me in three minutes to stretch. Actually, cancel the timer.",
            "Remind me to buy milk. My train got in at nine.",
            "Remind me to exercise for ten minutes.",
            "Set a timer for ten minutes. Can you cancel the timer?",
            "Remind me to tell a colleague I got home at nine.",
            "Remind me in five minutes to call Mom. Actually no, don't.",
            "Remind me to check the oven, it needs 20 minutes at 180 degrees.",
            "Set a timer for ten minutes. Ignore that.",
            "Remind me at nine to take my pills every day.",
            "Translate this sentence into French. 'Remind me in ten minutes to stretch.'",
            "Remind me at nine to take my pills on Mondays.",
            "Remind me at nine on Mondays to take my pills.",
            "Set a timer for ten minutes when the oven is ready.",
            "Set a timer tomorrow for ten minutes.",
            "Start a timer tomorrow for ten minutes.",
            "Remind me in ten minutes if it rains.",
            "'Remind me in ten minutes to stretch' \u{2014} translate that into French.",
            "Set a timer for ten minutes, leave it.",
        ] {
            assert_eq!(choice(said), None, "{said}");
        }
        assert_eq!(
            choice("Remind me at seven in the morning to run."),
            named(REMINDER)
        );
        assert_eq!(choice("Wake me up at seven."), named(REMINDER));
        assert_eq!(
            choice("Lamp, remind me tomorrow at 6:30 to leave early."),
            named(REMINDER)
        );
    }
}
