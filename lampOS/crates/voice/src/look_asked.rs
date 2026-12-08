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
//! the lamp look when nobody asked. Only the line's first sentence that is
//! more than call words is read ([`first_said`]), and its whole clause must
//! be one of the plain visual questions ([`RULES`]) after at most a call
//! ("Hey Lamp,"), or a look's opener ("Take a look.") with at most one of
//! them after it; a line with a word of [`DOUBT`] anywhere forces nothing,
//! and a promise to look is taken only for a line about something in view
//! ([`about_in_view`]). Off, nothing is forced and nothing is taken.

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
    /// Between the two counts of words, each one of these.
    Of(usize, usize, &'static [&'static str]),
}

use P::{Alt, Many, Of, Opt, Seq, W};

/// "Can you …", "Could you please …", "Please …".
const POLITE: P = Seq(&[
    Opt(&Seq(&[
        W(&["can", "could", "would", "will"]),
        W(&["you"]),
        Opt(&W(&["please"])),
    ])),
    Opt(&W(&["please"])),
]);
/// What is near: only "this" and "these", never "that", "those" or "it",
/// which may be far, said before, or no thing at all (the review's P2 on
/// #9903: "What colour is that?", "What does that study say?", "I got a
/// text from my mom. What does it say?").
const NEAR: P = W(&["this", "these"]);
/// Things that can be in front of the lamp, the words a short noun after
/// "this" may be made of: "this label", "these sticky notes". Never what
/// the lamp holds or what no picture shows (a message, an email, a text, a
/// reminder, an article, a subscription: the review's P2 on #9903).
const THINGS: &[&str] = &[
    "sign",
    "display",
    "screen",
    "label",
    "labels",
    "note",
    "notes",
    "sticky",
    "receipt",
    "card",
    "cards",
    "box",
    "boxes",
    "page",
    "paper",
    "letter",
    "menu",
    "board",
    "slide",
    "poster",
    "sticker",
    "stickers",
    "tag",
    "tags",
    "bottle",
    "bottles",
    "package",
    "packet",
    "can",
    "cans",
    "jar",
    "jars",
    "clock",
    "meter",
    "scale",
    "book",
    "books",
    "notebook",
    "whiteboard",
    "price",
    "bill",
    "envelope",
    "sheet",
    "thing",
    "things",
    "object",
    "objects",
    "mug",
    "cup",
    "cups",
    "glass",
    "plate",
    "bowl",
    "pen",
    "pens",
    "pencil",
    "pencils",
    "coin",
    "finger",
    "fingers",
    "marble",
    "marbles",
    "coins",
    "key",
    "keys",
    "toy",
    "toys",
    "plant",
    "flower",
    "flowers",
    "fruit",
    "apple",
    "apples",
    "banana",
    "bananas",
    "shirt",
    "shoe",
    "shoes",
    "hat",
    "bag",
    "ball",
    "balls",
    "block",
    "blocks",
    "brick",
    "bricks",
    "cable",
    "charger",
    "remote",
    "watch",
    "ring",
    "piece",
    "pieces",
    "part",
    "parts",
    "tool",
    "tools",
    "screw",
    "screws",
    "bead",
    "beads",
    "button",
    "buttons",
    "candy",
    "candies",
    "cookie",
    "cookies",
    "pill",
    "pills",
    "kind",
    "kinds",
    "drawing",
    "map",
    "wrapper",
    "carton",
    "tin",
    "lid",
    "cap",
];
/// A short noun after "this": at most two of [`THINGS`].
const NOUN: P = Of(0, 2, THINGS);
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
        Opt(&W(&[
            "thing", "things", "one", "ones", "stuff", "called", "object", "here",
        ])),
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
    // What kind of plant is this? What brand is this?
    Seq(&[
        W(&["what"]),
        Alt(&[
            Seq(&[W(&["kind", "sort", "type"]), W(&["of"]), NOUN]),
            W(&["brand", "make"]),
        ]),
        W(&["is", "are"]),
        NEAR,
        TAIL,
    ]),
    // What's in my hand?
    Seq(&[WHAT_IS, W(&["in"]), W(&["my"]), W(&["hand", "hands"]), TAIL]),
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
        NEAR,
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
    // How many coins do you see? How many are here? "Are there" only with
    // "here" or "in front of you": "How many planets are there?" asks no
    // look (the review's P1 on #9903).
    Seq(&[
        W(&["how"]),
        W(&["many"]),
        NOUN,
        Alt(&[
            Seq(&[W(&["are"]), W(&["here"])]),
            Seq(&[W(&["are"]), W(&["there"]), IN_VIEW]),
            Seq(&[W(&["do", "can"]), W(&["you"]), W(&["see"])]),
            Seq(&[W(&["do"]), W(&["i"]), W(&["have"]), W(&["here"])]),
        ]),
        TAIL,
    ]),
    // How many of these are there?
    Seq(&[
        W(&["how"]),
        W(&["many"]),
        W(&["of"]),
        NEAR,
        Opt(&Seq(&[W(&["are"]), W(&["there"])])),
        TAIL,
    ]),
    // Can you count these for me?
    Seq(&[POLITE, W(&["count"]), W(&["these"]), TAIL]),
    // Can you read this for me? Read this label. Never "read this again",
    // "read this email" or "read this later": the noun is a thing's, and
    // nothing but the tail may follow.
    Seq(&[POLITE, W(&["read"]), NEAR, NOUN, TAIL]),
    // What does this say? What does this sign say?
    Seq(&[
        W(&["what"]),
        W(&["does", "do"]),
        NEAR,
        NOUN,
        W(&["say"]),
        TAIL,
    ]),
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
        Opt(&Alt(&[W(&["here"]), Seq(&[W(&["on"]), NEAR, NOUN])])),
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
        Opt(&W(&["one", "ones", "thing", "things"])),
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

/// "In front of you", "here": where a count's things are.
const IN_VIEW: P = Alt(&[
    W(&["here"]),
    Seq(&[W(&["in"]), W(&["front"]), W(&["of"]), W(&["you", "me"])]),
]);

/// Questions whose first word was lost in hearing ("Am I holding?"), only
/// in a sentence that ends in a question mark.
const FRAGMENTS: &[P] = &[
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
    "hey", "hi", "hello", "okay", "ok", "so", "um", "uh", "oh", "well", "wait", "hmm", "ah",
    "yeah", "alright", "lamp", "lamb", "please",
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
        Of(least, most, set) => (*least..=*most)
            .filter(|count| {
                words
                    .get(at..at + count)
                    .is_some_and(|run| run.iter().all(|word| set.contains(&word.as_str())))
            })
            .any(|count| then(at + count)),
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
    match clauses_past_the_call(sentence).as_slice() {
        [one] => visual(one, asked) || whole(&OPENER, one),
        [opener, question] => whole(&OPENER, opener) && visual(question, asked),
        _ => false,
    }
}

/// A sentence's clauses, split at its commas, their words, with the call
/// words before the question taken off ("Hey, Lamp, …").
fn clauses_past_the_call(sentence: &str) -> Vec<Vec<String>> {
    let mut clauses: Vec<Vec<String>> = sentence
        .split(',')
        .map(clause_words)
        .filter(|words| !words.is_empty())
        .collect();
    // "Look," or "Listen," set off before the question ("Look, what is
    // this?"), never "Look at this".
    if clauses.len() > 1
        && clauses.first().is_some_and(
            |first| matches!(first.as_slice(), [one] if one == "look" || one == "listen"),
        )
    {
        clauses.remove(0);
    }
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
    // Call words or "please" after the question ("What colour is this,
    // Lamp?").
    while clauses.len() > 1
        && clauses
            .last()
            .is_some_and(|words| words.iter().all(|word| CALLS.contains(&word.as_str())))
    {
        clauses.pop();
    }
    clauses
}

/// The line's sentences, each with whether it ends in a question mark.
fn sentences(said: &str) -> Vec<(&str, bool)> {
    let mut sentences = Vec::new();
    let mut rest = said;
    while !rest.trim().is_empty() {
        let end = rest.find(['.', '?', '!']).unwrap_or(rest.len());
        let (sentence, after) = rest.split_at(end);
        let marks = after.len() - after.trim_start_matches(['.', '?', '!']).len();
        sentences.push((sentence, after[..marks].starts_with('?')));
        rest = &after[marks..];
    }
    sentences
}

/// The line's first sentence that is more than call words ("Hey Lamp."),
/// the one the line is read by: anything before it would be talk the
/// question may be about ("I sent you a document. Take a look.", "I saw a
/// phone online. How much is this?") or a person it is said to ("Mom. What
/// is this?"), so a later sentence is never read (the re-review's P3 on
/// #9903). A name heard as another word ("Palen. What is this?") is passed
/// over only by the force: when lamp-name heard the name as the line began
/// ([`name_led`], [`past_a_short_lead`]), or when the line's words name the
/// lamp (`second_provider::forced_past_the_name`). With `LAMP_SIMPLE_CALL`
/// on, as in the product, the second is rare: the name note is off, so
/// only the first passes over a misheard name.
fn first_said(said: &str) -> Option<(&str, bool)> {
    sentences(said)
        .into_iter()
        .find(|(sentence, _)| !calls_only(sentence))
}

/// Whether the person's line plainly asks about something in front of the
/// lamp, so its first round must call `take_a_look`: its first sentence
/// that is more than call words ([`first_said`]), read past a call or a
/// greeting, is one of [`RULES`] (or a fragment of one, in a question), or
/// a look's opener ([`OPENER`]), alone or with one of them after it. A
/// sentence after talk ("I saw a phone online. How much is this?") is
/// never read. A line with a word of [`DOUBT`] anywhere asks nothing. "What
/// time is it?" and "What day is it?" never match. It errs toward not
/// forcing.
pub fn asks_to_look(said: &str) -> bool {
    if clause_words(said)
        .iter()
        .any(|word| DOUBT.contains(&word.as_str()))
    {
        return false;
    }
    let Some((first, asked)) = first_said(said) else {
        return false;
    };
    // "Take a look. What is this?": a look's opener alone asks already; the
    // question after it is the same ask.
    sentence_asks(first, asked)
}

/// Whether a sentence is only call words ("Hey Lamp.").
fn calls_only(sentence: &str) -> bool {
    clause_words(sentence)
        .iter()
        .all(|word| CALLS.contains(&word.as_str()))
}

/// The person's lines lamp-name heard the name as they began, newest last
/// ([`name_led`]).
static LED: std::sync::Mutex<std::collections::VecDeque<String>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());
const LED_KEPT: usize = 16;

/// Keeps whether lamp-name heard the lamp's name as the person's line
/// `said` began (`led`: from just before its start to a second into it,
/// `second_provider::worker`'s `name_led_for`), for [`force`] alone: with
/// it, a leading word or two heard as another ("Palen.", "Pray lens.") is
/// passed over ([`past_a_short_lead`]). With `LAMP_SIMPLE_CALL` the name
/// note is off, so the line's words seldom name the lamp, and without this
/// the force read "Palen. What is this?" as a line said to someone (the
/// re-review's P2 on #9903). Nothing the model is told changes. A line
/// heard again without it is no longer read so.
pub fn name_led(said: &str, led: bool) {
    let Ok(mut lines) = LED.lock() else {
        return;
    };
    lines.retain(|line| line != said);
    if led {
        lines.push_back(said.to_owned());
        if lines.len() > LED_KEPT {
            lines.pop_front();
        }
    }
}

/// Whether lamp-name heard the name as `said` began ([`name_led`]).
fn led(said: &str) -> bool {
    LED.lock()
        .is_ok_and(|lines| lines.iter().any(|line| line == said))
}

/// `said` past its first sentence or clause when that is a word or two
/// after at most a greeting ("Palen. …", "Hey, Lynn, …", "Pray lens. …"):
/// the lamp's name heard as another word, read past only when lamp-name
/// heard the name as the line began ([`led`]).
fn past_a_short_lead(said: &str) -> Option<&str> {
    let greeting = |word: &String| matches!(word.as_str(), "hey" | "hi" | "hello" | "ok" | "okay");
    let mut rest = said;
    loop {
        let end = rest.find(['.', '?', '!', ','])?;
        let lead = clause_words(&rest[..end]);
        let after = rest[end..].trim_start_matches(['.', '?', '!', ',', ' ']);
        if !lead.is_empty() && lead.iter().all(greeting) {
            rest = after;
            continue;
        }
        let lead: Vec<&String> = lead.iter().skip_while(|word| greeting(word)).collect();
        return (matches!(lead.len(), 1 | 2) && !after.trim().is_empty()).then_some(after);
    }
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

/// Words that make a line about something no picture shows: what the lamp
/// holds or looks up ([`about_in_view`]).
const NOT_IN_VIEW: &[&str] = &[
    "calendar",
    "email",
    "emails",
    "mail",
    "inbox",
    "message",
    "messages",
    "text",
    "texts",
    "reminder",
    "reminders",
    "timer",
    "timers",
    "alarm",
    "alarms",
    "weather",
    "forecast",
    "web",
    "internet",
    "online",
    "news",
    "schedule",
    "appointment",
    "appointments",
    "meeting",
    "meetings",
    "account",
    "website",
    "app",
    "apps",
    "notification",
    "notifications",
    "file",
    "files",
    "document",
    "documents",
    "song",
    "music",
    "video",
    "up",
    "into",
];

/// Verbs of looking something up, never with the eyes ([`about_in_view`]).
const LOOKS_UP: &[&str] = &[
    "search",
    "searching",
    "google",
    "googling",
    "lookup",
    "find",
    "research",
];

/// Whether the person's line is about something in front of the lamp, so a
/// promise to look answers it with a look ([`promises_a_look`]). An
/// allowlist (the re-review's P2 on #9903): it asks to look
/// ([`asks_to_look`]), or its first sentence past the calls has a look's
/// opener, or "this" or "these" as a thing's pronoun: at a clause's end,
/// before "is" or "are", or before one of [`THINGS`] ("Can you check
/// this?", "This is broken.", "these sticky notes"). Never a bare "look",
/// "looking" or "here", nor "this" before any other word ("How do I fix
/// this error?", "Will it rain this weekend?", "Is this a good time to buy
/// bitcoin?"), and never a line with a word of [`DOUBT`], of [`NOT_IN_VIEW`]
/// (calendar, news, web, online, into, up, …) or of [`LOOKS_UP`] (search,
/// google, find, …), nor "check … for" ("Can you check my calendar for
/// this?"). Read past the lamp's name too, as the force is
/// (`second_provider::past_the_name`).
pub fn about_in_view(said: &str) -> bool {
    if asks_to_look(said) {
        return true;
    }
    let about = |said: &str| {
        let words = clause_words(said);
        // Never a line about what no picture shows, or one that asks to look
        // something up: "Can you look into this?", "Can you check my
        // calendar for this?" (the third review's P2 on #9903).
        let checks_for = words
            .iter()
            .position(|word| word == "check")
            .is_some_and(|at| words[at..].iter().any(|word| word == "for"));
        if checks_for
            || words.iter().any(|word| {
                DOUBT.contains(&word.as_str())
                    || NOT_IN_VIEW.contains(&word.as_str())
                    || LOOKS_UP.contains(&word.as_str())
            })
        {
            return false;
        }
        let Some((first, _)) = first_said(said) else {
            return false;
        };
        clauses_past_the_call(first).iter().any(|clause| {
            whole(&OPENER, clause)
                || clause.iter().enumerate().any(|(at, word)| {
                    matches!(word.as_str(), "this" | "these")
                        && clause.get(at + 1).is_none_or(|next| {
                            matches!(next.as_str(), "is" | "are") || THINGS.contains(&next.as_str())
                        })
                })
        })
    };
    about(said) || crate::second_provider::past_the_name(said).is_some_and(about)
}

/// The force the second route's chat is given with the switch on
/// (`second_provider::net::Chat::forcing`): a request whose last message is
/// a person's spoken line that plainly asks about something in view must
/// call `take_a_look`, read past the lamp's name too
/// (`second_provider::forced_past_the_name`). Only while the route asks a
/// spoken line (`spoken`, set by the route as each turn is answered,
/// [`crate::second_provider::Engine::telling_spoken_turns`]): a note the
/// lamp wrote (a look's turn, a "Sorry?", a reminder) is never forced, as
/// its call would be dropped and the turn say nothing (the review's P3 on
/// #9903). Only where the look is declared: a round without it is forced
/// nothing (`net::forced_among`).
pub(crate) fn force(
    spoken: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> crate::second_provider::net::Force {
    crate::second_provider::forced_past_the_name(as_said(spoken))
}

/// [`force`] on the line as said.
fn as_said(
    spoken: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> crate::second_provider::net::Force {
    std::sync::Arc::new(move |messages: &[crate::second_provider::net::Message]| {
        if !spoken.load(std::sync::atomic::Ordering::SeqCst) {
            return None;
        }
        let last = messages.last().filter(|message| message.role == "user")?;
        let said = last.words()?;
        let asks =
            asks_to_look(said) || (led(said) && past_a_short_lead(said).is_some_and(asks_to_look));
        asks.then_some(crate::second_provider::net::Forced {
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
            "Hey Lamp, how many coins are there in front of you?",
            "Hey Lamp, how many of these are there?",
            "Hey Lamp, how many pens do you see?",
            "Hey Lamp, how many marbles do you see?",
            "Hey Lamp, read this note for me.",
            "Hey Lamp, what does this sign say?",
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
            "Hey Lamp. Can you count these for me?",
            "Take a look. What is this?",
            "What's this?",
            // The re-review's safe misses on #9903.
            "What are these things?",
            "How much are these ones?",
            "What colour is this, Lamp?",
            "How much is this, please?",
            // The third review's optional misses on #9903.
            "Hmm, what is this?",
            "Yeah, what colour is this?",
            "Look, what is this?",
            "What kind of plant is this?",
            "What brand is this?",
            "What's in my hand?",
            "How many fingers do you see?",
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
            // The re-review's P2s on #9903: a count of what the lamp holds,
            // a bare count, talk before the question, a person addressed.
            "How many emails do you see?",
            "Lamp, check my inbox. How many emails do you see?",
            "How many unread messages can you see?",
            "How many notifications do you see?",
            "How many meetings do you see?",
            "How many reminders can you see?",
            "How many problems do you see?",
            "How many stars do you see?",
            "How many items do you see?",
            "How many are there?",
            "So, how many are there?",
            "Okay, how many are there?",
            "Jupiter's moons. How many are there?",
            "The planets. How many are there?",
            "Many are there?",
            "Read this one.",
            "What colour is this photo?",
            "I sent you a document. Take a look.",
            "I saw a phone online. How much is this?",
            "Mom. What is this?",
            "Halen. How much is this?",
            // The review's P1 on #9903: a count of what is known, not seen.
            "How many planets are there?",
            "How many continents are there?",
            "How many bones are there?",
            "How many episodes are there?",
            "How many calories are there?",
            "How many days are there?",
            "How many kinds are there?",
            "There are lots of moons around Jupiter. How many are there?",
            "How many reminders are there?",
            "How many timers are there?",
            // Its P2s: "that", "those" and "it" are no thing in view, nor
            // a message, an email, a reminder or a subscription.
            "What colour is that?",
            "What does that study say?",
            "Count those for me.",
            "I got a text from my mom. What does it say?",
            "Read this message again.",
            "Read this email.",
            "Read this reminder for me.",
            "Read this later.",
            "Read this note again.",
            "Take a look at this email.",
            "Take a look at this article.",
            "How much does this subscription cost?",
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

    /// A promise to look answers a line about something in view with a
    /// look, never one about what no picture shows (the review's P3 on
    /// #9903).
    #[test]
    fn only_a_line_about_something_in_view_takes_a_promised_look() {
        for about in [
            "Hey Lamp, what is this?",
            "Can you look here?",
            "Lamp, what do you think of these?",
            "Can you check this?",
            "This is broken, what's wrong with it?",
            "Lamp, have a look at these sticky notes.",
        ] {
            assert!(about_in_view(about), "{about}");
        }
        for not_about in [
            "Can you check my calendar?",
            "Lamp, can you look up the weather?",
            "Did I get any messages?",
            "Is this meeting still on?",
            "Never mind this.",
            // The re-review's P2 on #9903: no bare look, looking or here,
            // and "this" only as a thing's pronoun.
            "Can you check this for me?",
            "How do I fix this error?",
            "Can you look at my essay?",
            "Will it rain this weekend?",
            "Is this a good time to buy bitcoin?",
            "What do you think of this idea?",
            "I'm looking for a good book",
            "What's happening here in Hanoi?",
            "I got an email. What is this?",
            // The third review's P2 on #9903: looking something up.
            "Can you look into this?",
            "Can you look online for this?",
            "Can you search the web for this?",
            "Can you check my calendar for this?",
            "Can you check the news on this?",
            "What are these things on my calendar?",
        ] {
            assert!(!about_in_view(not_about), "{not_about}");
        }
    }

    /// The force names `take_a_look` for a person's line that asks, read
    /// past the lamp's name; nothing for any other line, for a message not
    /// the person's, after a call's answer (no round but the first), or
    /// while the route asks a note it wrote itself.
    #[test]
    fn the_force_names_the_look_for_a_plain_visual_question_only() {
        let spoken = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let force = force(spoken.clone());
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
        // A name heard as another word, on a line that named the lamp, is
        // read past (`forced_past_the_name`); a person's name is not.
        crate::tools::make_skill_asked::heard_named("Halen. How much is this?", true);
        assert_eq!(
            asked("Halen. How much is this?"),
            Some(crate::second_provider::LOOK_CALL)
        );
        crate::tools::make_skill_asked::heard_named("Mom. What is this?", false);
        assert_eq!(asked("Mom. What is this?"), None);
        // With the simple call the line's words seldom name the lamp: a
        // lead of a word or two is passed over when lamp-name heard the name
        // as the line began (the third review's P2 on #9903), never
        // otherwise, nor a longer lead.
        for (line, led, forced) in [
            ("Palen. What is this?", true, true),
            ("Pray lens. What color is this?", true, true),
            ("Hey, Lynn, what is this?", true, true),
            ("Palen. What is this?", false, false),
            ("Mom said so. What is this?", true, false),
        ] {
            name_led(line, led);
            assert_eq!(
                asked(line),
                forced.then_some(crate::second_provider::LOOK_CALL),
                "{line} led {led}"
            );
        }
        // A note the lamp wrote is never forced, whatever its words.
        spoken.store(false, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(asked("Hey Lamp, how much is this?"), None);
    }
}
