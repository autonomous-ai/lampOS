//! A line that plainly asks about something in front of the lamp calls
//! `take_a_look` (`LAMP_LOOK_ASKED_FORCED`), and an answer that says it will
//! look with no look called takes the look.
//!
//! On lamp-6baf on 8 Dec (the look set's quiet-room run), "Color is this?"
//! was answered "I don't have anything in front of me to look at right
//! now" and "What colors are these?" "I still can't make out colours" from
//! an older picture, both with `forced=none` and `calls=none`; in the busy
//! run "How many kinds are there?" got "Kinds of what?". A new question
//! about "this" is a new thing in view, whatever picture the conversation
//! holds already. With the switch such a line's first chat round must call
//! `take_a_look` (`tool_choice`), as `LAMP_SCHEDULE_ASKED`,
//! `LAMP_MEMORY_KEEP_ASKED` and `LAMP_REMINDERS_ASKED` force theirs. And in
//! the busy run obj-29, read-15 and read-10 were answered only "I'll look."
//! with no call, and nothing more came: with the switch, a spoken turn's
//! answer that is only such a promise, with no call in its round, takes the
//! look as its call would ([`promises_a_look`]).
//!
//! The matcher errs toward not forcing, as the schedule's does: a missed
//! force leaves the line to the model as before, while a wrong one makes
//! the lamp look when nobody asked. A sentence's whole clause must be one of
//! the plain visual questions ([`RULES`]) after at most a call ("Hey Lamp,"),
//! or a look's opener ("Take a look.") with at most one of them after it; a
//! line with a word of [`DOUBT`] anywhere forces nothing. Off, nothing is
//! forced and nothing is taken.

/// Only the exact value `on`; off unless set.
pub const ENVIRONMENT: &str = "LAMP_LOOK_ASKED_FORCED";

/// Whether the switch is on.
pub fn on() -> bool {
    std::env::var(ENVIRONMENT).ok().as_deref() == Some("on")
}

/// A pattern over a clause's words, matched whole, with backtracking.
#[derive(Clone, Copy)]
enum P {
    /// One word of these.
    W(&'static [&'static str]),
    /// These in order.
    Seq(&'static [P]),
    /// One of these.
    Alt(&'static [P]),
    /// This or nothing.
    Opt(&'static P),
    /// This, any number of times.
    Many(&'static P),
    /// Between the two counts of any words.
    Any(usize, usize),
    /// Nothing, when the next word is none of these.
    Not(&'static [&'static str]),
}

use P::{Alt, Any, Many, Not, Opt, Seq, W};

/// "Can you …", "Could you please …", "Please …".
const POLITE: P = Seq(&[
    Opt(&Seq(&[
        W(&["can", "could", "would", "will"]),
        W(&["you"]),
        Opt(&W(&["please"])),
    ])),
    Opt(&W(&["please"])),
]);
/// What is near: only "this" and "these" (never "that", which may be far).
const NEAR: P = W(&["this", "these"]);
/// What is pointed at, near or not.
const DEM: P = W(&["this", "these", "that", "those"]);
/// A short noun after it: "this label", "these sticky notes".
const NOUN: P = Any(0, 2);
/// What may follow the question: "for me", "out loud", "please".
const TAIL: P = Many(&Alt(&[
    Seq(&[W(&["for", "to"]), W(&["me"])]),
    Seq(&[W(&["out"]), W(&["loud"])]),
    Seq(&[W(&["right"]), W(&["now"])]),
    W(&["out", "aloud", "please", "here"]),
]));
/// "What is", "what are", "what's".
const WHAT_IS: P = Alt(&[
    Seq(&[W(&["what"]), W(&["is", "are"])]),
    W(&["what's", "whats"]),
]);
const COLOUR: P = W(&["colour", "color", "colours", "colors"]);
/// What is read off a thing: "the number on this", "the price on this tag".
const READ_OFF: P = Alt(&[
    Seq(&[W(&["phone", "serial"]), W(&["number"])]),
    Seq(&[W(&["expiry", "expiration"]), W(&["date"])]),
    W(&[
        "number", "total", "price", "name", "date", "code", "password", "address", "text", "title",
        "brand", "amount", "time",
    ]),
]);
/// Things with words on them: "what does the label say?".
const WRITTEN_ON: P = W(&[
    "sign",
    "display",
    "screen",
    "label",
    "note",
    "receipt",
    "card",
    "box",
    "page",
    "paper",
    "letter",
    "menu",
    "board",
    "slide",
    "poster",
    "sticker",
    "tag",
    "bottle",
    "package",
    "packet",
    "can",
    "jar",
    "clock",
    "meter",
    "scale",
    "book",
    "notebook",
    "whiteboard",
    "price",
    "bill",
    "ticket",
    "envelope",
    "sheet",
]);

/// The plain visual questions, each a whole clause.
const RULES: &[P] = &[
    // What is this? What are these things? What's this called?
    Seq(&[
        WHAT_IS,
        NEAR,
        Opt(&W(&["thing", "one", "stuff", "called", "object", "here"])),
        TAIL,
    ]),
    // Can you tell me what this is?
    Seq(&[
        POLITE,
        Alt(&[
            Seq(&[W(&["tell"]), W(&["me"])]),
            Seq(&[W(&["do"]), W(&["you"]), W(&["know"])]),
        ]),
        W(&["what"]),
        NEAR,
        W(&["is", "are"]),
        TAIL,
    ]),
    // What am I holding?
    Seq(&[
        W(&["what"]),
        Alt(&[Seq(&[W(&["am"]), W(&["i"])]), W(&["i'm", "im"])]),
        W(&["holding"]),
        Opt(&W(&["up"])),
        TAIL,
    ]),
    // What do I have here?
    Seq(&[
        W(&["what"]),
        W(&["do"]),
        W(&["i"]),
        W(&["have"]),
        Alt(&[W(&["here"]), Seq(&[W(&["in"]), W(&["my"]), W(&["hand"])])]),
        TAIL,
    ]),
    // What colour is this? Colour are these sticky notes?
    Seq(&[
        Opt(&W(&["what"])),
        COLOUR,
        W(&["is", "are"]),
        DEM,
        NOUN,
        TAIL,
    ]),
    // What colours do you see?
    Seq(&[
        W(&["what"]),
        COLOUR,
        W(&["do", "can"]),
        W(&["you"]),
        W(&["see"]),
        TAIL,
    ]),
    // How many are there? How many kinds do you see?
    Seq(&[
        W(&["how"]),
        W(&["many"]),
        Any(0, 2),
        Alt(&[
            Seq(&[W(&["are"]), W(&["there", "here"])]),
            Seq(&[W(&["do", "can"]), W(&["you"]), W(&["see"])]),
            Seq(&[W(&["do"]), W(&["i"]), W(&["have"]), W(&["here"])]),
        ]),
        TAIL,
    ]),
    // Can you count these for me?
    Seq(&[POLITE, W(&["count"]), W(&["these", "those"]), TAIL]),
    // Can you read this for me? Read this label. Never "read this again".
    Seq(&[
        POLITE,
        W(&["read"]),
        NEAR,
        Not(&["again", "back"]),
        NOUN,
        TAIL,
    ]),
    // What does this say? What does that sign say?
    Seq(&[
        W(&["what"]),
        W(&["does", "do"]),
        DEM,
        NOUN,
        W(&["say"]),
        TAIL,
    ]),
    Seq(&[W(&["what"]), W(&["does"]), W(&["it"]), W(&["say"]), TAIL]),
    Seq(&[
        W(&["what"]),
        W(&["does", "do"]),
        W(&["the"]),
        WRITTEN_ON,
        W(&["say"]),
        TAIL,
    ]),
    // What's written on this?
    Seq(&[
        Alt(&[Seq(&[W(&["what"]), W(&["is"])]), W(&["what's", "whats"])]),
        W(&["written"]),
        Opt(&Alt(&[W(&["here"]), Seq(&[W(&["on"]), DEM, NOUN])])),
        TAIL,
    ]),
    // What's the number on this?
    Seq(&[
        Alt(&[Seq(&[W(&["what"]), W(&["is"])]), W(&["what's", "whats"])]),
        W(&["the"]),
        READ_OFF,
        W(&["on"]),
        NEAR,
        NOUN,
        TAIL,
    ]),
    // How much is this?
    Seq(&[
        W(&["how"]),
        W(&["much"]),
        W(&["is", "are"]),
        NEAR,
        Opt(&W(&["one", "thing"])),
        TAIL,
    ]),
    // How much does this cost?
    Seq(&[
        W(&["how"]),
        W(&["much"]),
        W(&["does", "do"]),
        NEAR,
        NOUN,
        W(&["cost"]),
        TAIL,
    ]),
    // What do you see?
    Seq(&[
        POLITE,
        Opt(&Seq(&[W(&["tell"]), W(&["me"])])),
        W(&["what"]),
        W(&["do", "can"]),
        W(&["you"]),
        W(&["see"]),
        TAIL,
    ]),
];

/// Questions whose first word was lost in hearing ("Many are there?"),
/// only in a sentence that ends in a question mark.
const FRAGMENTS: &[P] = &[
    Seq(&[
        Opt(&W(&["how"])),
        W(&["many"]),
        Any(0, 2),
        Opt(&W(&["are"])),
        W(&["there"]),
    ]),
    Seq(&[W(&["am"]), W(&["i"]), W(&["holding"])]),
    Seq(&[COLOUR, W(&["do"]), W(&["you"]), W(&["see"])]),
];

/// "Take a look.", "Have a look at this.", "Look at these."
const OPENER: P = Seq(&[
    POLITE,
    Alt(&[
        Seq(&[W(&["take"]), W(&["a", "the"]), W(&["look"])]),
        Seq(&[W(&["have"]), W(&["a"]), W(&["look"])]),
        Seq(&[W(&["look"]), W(&["at"]), NEAR, NOUN]),
        Seq(&[W(&["look"]), W(&["here"])]),
    ]),
    Opt(&Seq(&[W(&["at"]), NEAR, NOUN])),
    TAIL,
]);

/// What may stand before the question: a call or a greeting.
const CALLS: &[&str] = &[
    "hey", "hi", "hello", "okay", "ok", "so", "um", "uh", "oh", "well", "lamp", "lamb", "please",
];

/// A word that, anywhere in the line, takes the ask back or makes it no
/// look: "never mind", "don't", "stop", "what is this song?". With one,
/// nothing is forced.
const DOUBT: &[&str] = &[
    "nevermind",
    "never",
    "don't",
    "dont",
    "not",
    "stop",
    "cancel",
    "forget",
    "ignore",
    "song",
    "music",
    "sound",
    "noise",
    "word",
    "joke",
    "website",
];

/// Whether `pattern` matches `words` from `at`, going on with `then`.
fn matches(pattern: &P, words: &[String], at: usize, then: &mut dyn FnMut(usize) -> bool) -> bool {
    match pattern {
        W(set) => {
            words
                .get(at)
                .is_some_and(|word| set.contains(&word.as_str()))
                && then(at + 1)
        }
        Seq(parts) => seq(parts, words, at, then),
        Alt(options) => options
            .iter()
            .any(|option| matches(option, words, at, then)),
        Opt(part) => matches(part, words, at, then) || then(at),
        Many(part) => {
            // Each repeat must take a word, so this always ends.
            matches(part, words, at, &mut |next| {
                next > at && matches(&Many(part), words, next, then)
            }) || then(at)
        }
        Any(least, most) => (*least..=*most)
            .filter(|count| at + count <= words.len())
            .any(|count| then(at + count)),
        Not(set) => {
            !words
                .get(at)
                .is_some_and(|word| set.contains(&word.as_str()))
                && then(at)
        }
    }
}

fn seq(parts: &[P], words: &[String], at: usize, then: &mut dyn FnMut(usize) -> bool) -> bool {
    match parts.split_first() {
        None => then(at),
        Some((first, rest)) => matches(first, words, at, &mut |next| seq(rest, words, next, then)),
    }
}

/// Whether `pattern` matches all of `words`.
fn whole(pattern: &P, words: &[String]) -> bool {
    matches(pattern, words, 0, &mut |end| end == words.len())
}

/// A clause's words, lower case, with "wi-fi" as one word.
fn clause_words(clause: &str) -> Vec<String> {
    let lower = clause
        .to_lowercase()
        .replace(['\u{2019}', '\u{2018}'], "'")
        .replace("wi-fi", "wifi")
        .replace("wi fi", "wifi");
    lower
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '\''))
        .map(|word| word.trim_matches('\''))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether a clause, its call words taken off, is one plain visual
/// question; in a sentence ending in a question mark (`asked`), a fragment
/// of one too.
fn visual(words: &[String], asked: bool) -> bool {
    RULES.iter().any(|rule| whole(rule, words))
        || (asked && FRAGMENTS.iter().any(|fragment| whole(fragment, words)))
}

/// Whether one sentence plainly asks about something in view: after at
/// most call words ("Hey, Lamp,"), one clause that is a visual question or
/// a look's opener, or an opener and then one visual question ("Take a
/// look, what is this?"). More clauses ask nothing.
fn sentence_asks(sentence: &str, asked: bool) -> bool {
    let mut clauses: Vec<Vec<String>> = sentence
        .split(',')
        .map(clause_words)
        .filter(|words| !words.is_empty())
        .collect();
    // Call words, set off or not, before the question.
    for clause in &mut clauses {
        let calls = clause
            .iter()
            .take_while(|word| CALLS.contains(&word.as_str()))
            .count();
        clause.drain(..calls);
        if !clause.is_empty() {
            break;
        }
    }
    clauses.retain(|words| !words.is_empty());
    match clauses.as_slice() {
        [one] => visual(one, asked) || whole(&OPENER, one),
        [opener, question] => whole(&OPENER, opener) && visual(question, asked),
        _ => false,
    }
}

/// Whether the person's line plainly asks about something in front of the
/// lamp, so its first round must call `take_a_look`: any sentence of it,
/// read at its start past a call or a greeting, is one of [`RULES`] (or a
/// fragment of one, in a question), or a look's opener ([`OPENER`]),
/// alone or with one of them after it. A line with a word of [`DOUBT`]
/// anywhere asks nothing. "What time is it?" and "What day is it?" never
/// match. It errs toward not forcing.
pub fn asks_to_look(said: &str) -> bool {
    if clause_words(said)
        .iter()
        .any(|word| DOUBT.contains(&word.as_str()))
    {
        return false;
    }
    let mut rest = said;
    while !rest.trim().is_empty() {
        let end = rest.find(['.', '?', '!']).unwrap_or(rest.len());
        let (sentence, after) = rest.split_at(end);
        let marks = after.len() - after.trim_start_matches(['.', '?', '!']).len();
        let asked = after[..marks].starts_with('?');
        if sentence_asks(sentence, asked) {
            return true;
        }
        rest = &after[marks..];
    }
    false
}

/// Whether a spoken turn's whole answer is only a promise to look ("I'll
/// look.", "Let me take a look at it."), which needs the look its words
/// promise: `I'll`, `I will` or `let me`, then `look`, `take a look` or
/// `have a look`, then at most `at it`/`at this`/`at that`, and nothing
/// else. Never "look it up", "look into" or "look for": those are a
/// search's words, never the eyes'.
pub fn promises_a_look(answer: &str) -> bool {
    const PROMISE: P = Seq(&[
        Opt(&W(&["okay", "ok", "sure", "alright"])),
        Alt(&[
            W(&["i'll", "ill"]),
            Seq(&[W(&["i"]), W(&["will"])]),
            Seq(&[W(&["let"]), W(&["me"])]),
        ]),
        Alt(&[
            W(&["look"]),
            Seq(&[W(&["take", "have"]), W(&["a"]), W(&["look"])]),
        ]),
        Opt(&Seq(&[
            W(&["at"]),
            W(&["it", "this", "that", "these", "those"]),
        ])),
    ]);
    let words = clause_words(answer);
    !words.is_empty() && whole(&PROMISE, &words)
}

/// The force the second route's chat is given with the switch on
/// (`second_provider::net::Chat::forcing`): a request whose last message is
/// a person's line that plainly asks about something in view must call
/// `take_a_look`, read past the lamp's name too
/// (`second_provider::forced_past_the_name`). Only where the look is
/// declared: a round without it is forced nothing (`net::forced_among`).
pub(crate) fn force() -> crate::second_provider::net::Force {
    crate::second_provider::forced_past_the_name(as_said())
}

/// [`force`] on the line as said.
fn as_said() -> crate::second_provider::net::Force {
    std::sync::Arc::new(|messages: &[crate::second_provider::net::Message]| {
        let last = messages.last().filter(|message| message.role == "user")?;
        asks_to_look(last.words()?).then_some(crate::second_provider::net::Forced {
            name: crate::second_provider::LOOK_CALL,
            only: None,
            fields: None,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::second_provider::net::Message;

    /// The look set's plain visual questions (`lamp-vision-evals`
    /// `scenes.jsonl`), as said and as speech to text wrote them on
    /// lamp-6baf on 8 Dec, each one forced: cc-06 "Color is this?" and
    /// cc-12 "What colors are these?" were answered with no look.
    #[test]
    fn a_plain_question_about_something_in_view_asks_to_look() {
        for asked in [
            "Hey Lamp, what is this?",
            "Hey Lamp, take a look, what is this?",
            "Hey Lamp, what am I holding?",
            "Hey Lamp, can you tell me what this is?",
            "Hey Lamp, look at this, what do you see?",
            "Hey Lamp, what colour is this?",
            "Hey Lamp, what colours do you see?",
            "Hey Lamp, what colour are these sticky notes?",
            "Hey Lamp, how many are there?",
            "Hey Lamp, can you count these for me?",
            "Hey Lamp, read this for me.",
            "Hey Lamp, can you read this label for me?",
            "Hey Lamp, what does this say?",
            "Hey Lamp, what's the number on this note?",
            "Hey Lamp, how much is this?",
            "Hey Lamp, how much does this cost?",
            "Hey Lamp, what's written on this?",
            "Hey Lamp, take a look.",
            // As heard.
            "Color is this?",
            "What colors are these?",
            "How many kinds are there?",
            "Halen. How much is this?",
            "Taylor. What color are these sticky notes?",
            "Can you count these for me?",
            "Take a look. What is this?",
            "Many are there?",
            "What's this?",
        ] {
            assert!(asks_to_look(asked), "{asked}");
        }
    }

    /// The look set's lines that need no look (`nolook-*`), and others that
    /// only sound like one, ask nothing: the force errs toward not looking.
    #[test]
    fn a_line_that_needs_no_look_asks_nothing() {
        for not_asked in [
            "Hey Lamp, what time is it?",
            "Hey Lamp, what day is it?",
            "Hey Lamp, how are you?",
            "Hey Lamp, tell me a joke.",
            "Hey Lamp, what's the weather like today?",
            "Hey Lamp, what colour is the sky on a clear day?",
            "Hey Lamp, how many days are there in a week?",
            "What's the weather on this weekend?",
            "Can you read that again?",
            "How much is that?",
            "Look at those two.",
            "What is this song?",
            "Take a look at my calendar.",
            "Never mind, what is this?",
            "Don't look, what is this?",
            "What's the Wi Fi password?",
            "Can you leave this for me?",
            "I wonder what this is, said my friend, and so on.",
            "Look, I told you what this is.",
            // #7069: never a word alone.
            "Lamp, point the light at my book.",
            "Light up my life.",
            "",
        ] {
            assert!(!asks_to_look(not_asked), "{not_asked}");
        }
    }

    /// An answer that is only a promise to look ("I'll look.": the busy
    /// run's obj-29, read-15, read-10) needs the look; one that says more,
    /// or looks something up, never.
    #[test]
    fn only_an_answer_that_is_a_promise_to_look_needs_the_look() {
        for promise in [
            "I'll look.",
            "Let me look.",
            "Let me take a look.",
            "Sure, I'll have a look at it.",
            "I will look at this.",
        ] {
            assert!(promises_a_look(promise), "{promise}");
        }
        for not_a_promise in [
            "I'll look it up.",
            "Let me look into that.",
            "I'll look for it.",
            "Let me look. It's a red mug.",
            "Looks like a red mug.",
            "I'm still here. What's up?",
            "",
        ] {
            assert!(!promises_a_look(not_a_promise), "{not_a_promise}");
        }
    }

    /// The force names `take_a_look` for a person's line that asks, read
    /// past the lamp's name; nothing for any other line, for a message not
    /// the person's, or after a call's answer (no round but the first).
    #[test]
    fn the_force_names_the_look_for_a_plain_visual_question_only() {
        let force = force();
        let asked = |said: &str| {
            force(&[Message::system("You are a lamp."), Message::user(said)])
                .map(|forced| forced.name)
        };
        assert_eq!(
            asked("Hey Lamp, how much is this?"),
            Some(crate::second_provider::LOOK_CALL)
        );
        assert_eq!(asked("Hey Lamp, what time is it?"), None);
        assert!(
            force(&[
                Message::user("Hey Lamp, how much is this?"),
                Message::assistant("Let me look."),
            ])
            .is_none()
        );
    }
}
