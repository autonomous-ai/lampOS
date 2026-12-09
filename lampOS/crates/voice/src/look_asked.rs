//! A line that plainly asks about something in front of the lamp calls
//! `take_a_look` (`LAMP_LOOK_ASKED_FORCED`).
//!
//! On lamp-6baf on 8 Dec (the look set's quiet-room run), "Color is this?"
//! was answered "I don't have anything in front of me to look at right
//! now" and "What colors are these?" "I still can't make out colours" from
//! an older picture, both with `forced=none` and `calls=none`; in the busy
//! run "How many kinds are there?" got "Kinds of what?". A new question
//! about "this" is a new thing in view, whatever picture the conversation
//! holds already. With the switch such a line's first chat round must call
//! `take_a_look` (`tool_choice`), as `LAMP_SCHEDULE_ASKED`,
//! `LAMP_MEMORY_KEEP_ASKED` and `LAMP_REMINDERS_ASKED` force theirs. An
//! answer that only promises a look ("I'll look.") with no call is left as
//! it was: taking a picture for it leaked onto lines that asked for none in
//! three reviews running (#9903), so it is no part of this switch.
//!
//! The matcher errs toward not forcing, as the schedule's does: a missed
//! force leaves the line to the model as before, while a wrong one makes
//! the lamp look when nobody asked. Only the line's first sentence that is
//! more than call words is read ([`first_said`]), and its whole clause must
//! be one of the plain visual questions ([`RULES`]) after at most a call
//! ("Hey Lamp,"), or a look's opener ("Take a look.") with at most one of
//! them after it; a line with a word of [`DOUBT`] anywhere forces nothing.
//! Off, nothing is forced.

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
    "alright", "lamp", "lamb", "please",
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
    // Call words, set off or not, and "Look," set off, before the question,
    // in either order ("Look, what is this?", "Hey Lamp, look, what is
    // this?", "Look, Lamp, what is this?"; the fifth review's P3 on #9903),
    // never "Look at this"; never "Listen,", which is about a sound.
    while let Some(first) = clauses.first_mut() {
        let calls = first
            .iter()
            .take_while(|word| CALLS.contains(&word.as_str()))
            .count();
        if calls > 0 {
            first.drain(..calls);
            if first.is_empty() {
                clauses.remove(0);
            }
            continue;
        }
        if clauses.len() > 1 && matches!(clauses[0].as_slice(), [one] if one == "look") {
            clauses.remove(0);
            continue;
        }
        break;
    }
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
/// after at most a greeting ("Palen. …", "Hey, Lynn, …", "Pray lens. …",
/// "Hey, man, …"): the lamp's name heard as another word, read past only
/// when lamp-name heard the name as the line began ([`led`]), as its one
/// caller ([`forces`]) checks first.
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
        // Only words that could be the lamp's name misheard: never a word in
        // its own right, a person called or a look asked against ("No
        // peeking.", "Listen.", "Mom,", "Buddy,", "Without looking,"; the
        // fourth and fifth reviews' P2 and P3 on #9903), but a stand-in
        // that is a person's word too alone ("man", "Lynn"; the name was
        // heard here, [`refused_lead`]).
        let lead: Vec<String> = lead.into_iter().cloned().collect();
        return (matches!(lead.len(), 1 | 2)
            && !refused_lead(&lead, true)
            && !after.trim().is_empty())
        .then_some(after);
    }
}

/// `said` past the lamp's name, heard as itself or, on a line that names
/// the lamp, as another word (`second_provider::past_the_name`: "Hey,
/// Lynn, what is this?"), unless a word passed over, past a greeting and
/// the name itself, is one never passed over ([`refused_lead`]): "Hey,
/// man, what is this?", "Kids, read this." and "Grandpa, …" call a person,
/// and "man" and "mom" stand for the lamp's name in its call
/// (`attention::called_by_name_on`) though a person is called by them too
/// (the fifth review's P2 on #9903). A stand-in that is a person's word
/// too ("man", "Helen", "Lynn") is passed over only alone and when
/// lamp-name heard the name as the line began (`led`, [`refused_lead`]).
fn past_a_stand_in(said: &str, led: bool) -> Option<&str> {
    let rest = crate::second_provider::past_the_name(said)?;
    let lead = said.strip_suffix(rest)?;
    let call = |word: &String| {
        matches!(
            word.as_str(),
            "hey"
                | "hi"
                | "hello"
                | "ok"
                | "okay"
                | "lamp"
                | "lamb"
                | "good"
                | "morning"
                | "afternoon"
                | "evening"
                | "alo"
        )
    };
    let lead: Vec<String> = clause_words(lead)
        .into_iter()
        .filter(|word| !call(word))
        .collect();
    (!refused_lead(&lead, led)).then_some(rest)
}

/// Whether a lead is never passed over as the lamp's name misheard
/// ([`past_a_short_lead`], [`past_a_stand_in`]): `lead`, its greetings and
/// the name itself taken off, each word read without a possessive's "'s",
/// as the name check reads it ("Man's," is "Man"; the sixth review's P3
/// on #9903). A word never passed over ([`refused_word`]) refuses it; so
/// does a stand-in for the lamp's name that is a person's word too
/// ([`NAMED_STAND_INS`]: "man", "Helen", "Milan", "Lynn"), unless it is
/// the whole lead and lamp-name heard the name as the line began (`led`).
/// "Hey Lamp" is written "Hey, man." often (24 of the look set's heard
/// lines on lamp-6baf, 8 Dec, none said to a person), and with no hearing
/// of the name nothing is forced; "Old man," or "Yo man," never is.
fn refused_lead(lead: &[String], led: bool) -> bool {
    let words: Vec<&str> = lead
        .iter()
        .map(|word| word.trim_end_matches("'s"))
        .collect();
    if led && matches!(words.as_slice(), [one] if NAMED_STAND_INS.contains(one)) {
        return false;
    }
    words
        .iter()
        .any(|word| refused_word(word) || NAMED_STAND_INS.contains(word))
}

/// Whether a word is never passed over as the lamp's name misheard
/// ([`refused_lead`]): a plain word, one that calls a person
/// ([`NOT_A_LEAD`], [`PERSON_LEADS`], `attention::SAID_TO_A_PERSON`), one
/// that asks for no look ([`NOT_LOOKING`], [`DOUBT`]), or one a line opens
/// with (`second_provider::OPENS_SET_OFF`, `NOT_A_NAME`).
fn refused_word(word: &str) -> bool {
    NOT_A_LEAD.contains(&word)
        || PERSON_LEADS.contains(&word)
        || NOT_LOOKING.contains(&word)
        || DOUBT.contains(&word)
        || crate::attention::SAID_TO_A_PERSON.contains(&word)
        || crate::second_provider::OPENS_SET_OFF.contains(&word)
        || crate::second_provider::NOT_A_NAME.contains(&word)
}

/// Stand-ins for the lamp's name that are a person's word too
/// (`attention::STAND_INS` and its stand-alone ones: "man", a person's
/// name): passed over as the lamp's name misheard only alone and with the
/// name heard as the line began ([`refused_lead`]; the coordinator's call on
/// #9903). The other stand-ins ("Plan", "Louvre", "Lampy") name nobody.
const NAMED_STAND_INS: &[&str] = &[
    "man", "helen", "milan", "lynn", "len", "lin", "lan", "lam", "palin", "weiland",
];

/// Words that call a person beside [`NOT_A_LEAD`]'s: a title, a family
/// word, a group ("Mister,", "Doctor,", "Auntie,", "Everyone,"; the fifth
/// review's P3 on #9903).
const PERSON_LEADS: &[&str] = &[
    "mister",
    "mr",
    "mrs",
    "miss",
    "ms",
    "doctor",
    "dr",
    "doc",
    "professor",
    "teacher",
    "officer",
    "boss",
    "captain",
    "uncle",
    "aunt",
    "auntie",
    "granny",
    "nana",
    "grandad",
    "mother",
    "father",
    "sister",
    "brother",
    "daughter",
    "wife",
    "husband",
    "kid",
    "kiddo",
    "children",
    "girls",
    "boys",
    "everyone",
    "everybody",
    "folks",
    "friend",
    "mate",
    "pal",
    "love",
    "sweetheart",
    "bud",
];

/// Words that ask for an answer without a look ("Without looking, …",
/// "Eyes closed, …", "Guess. …"; the fifth review's P3 on #9903).
const NOT_LOOKING: &[&str] = &[
    "without",
    "looking",
    "eyes",
    "eye",
    "closed",
    "shut",
    "guess",
    "blind",
    "blindfolded",
    "imagine",
    "pretend",
];

/// Words never passed over as the lamp's name misheard
/// ([`past_a_short_lead`]): plain words and words that call a person.
const NOT_A_LEAD: &[&str] = &[
    "no", "don't", "dont", "never", "listen", "hear", "heard", "look", "see", "this", "that",
    "these", "those", "it", "here", "there", "what", "how", "why", "who", "where", "when", "the",
    "a", "an", "i", "you", "we", "they", "he", "she", "my", "your", "our", "is", "are", "was",
    "mom", "mum", "mommy", "mama", "dad", "daddy", "papa", "grandma", "grandpa", "honey", "babe",
    "baby", "dear", "darling", "sweetie", "guys", "kids", "son", "sis", "bro", "dude", "man",
    "sir", "madam", "ma'am", "wow", "oops", "hmm", "oh", "um", "uh", "ah", "wait", "okay", "ok",
    "so", "well", "yes", "yeah", "stop", "quiet", "shh", "peeking", "peek",
];

/// The force the second route's chat is given with the switch on
/// (`second_provider::net::Chat::forcing`): a request whose last message is
/// a person's spoken line that plainly asks about something in view must
/// call `take_a_look` ([`forces`]: read past the lamp's name too). Only
/// while the route asks a spoken line (`spoken`, set by the route as each
/// turn is answered, [`crate::second_provider::Engine::telling_spoken_turns`]),
/// or on a person's early words a chat was begun on ([`spoken_early`]): a
/// note the lamp wrote (a look's turn, a "Sorry?", a reminder) is never
/// forced, as its call would be dropped and the turn say nothing (the
/// review's P3 on #9903). Only where the look is declared: a round without
/// it is forced nothing (`net::forced_among`).
pub(crate) fn force(
    spoken: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> crate::second_provider::net::Force {
    std::sync::Arc::new(move |messages: &[crate::second_provider::net::Message]| {
        let last = messages.last().filter(|message| message.role == "user")?;
        let said = last.words()?;
        if !(spoken.load(std::sync::atomic::Ordering::SeqCst) || early(said)) {
            return None;
        }
        forces(said).then_some(crate::second_provider::net::Forced {
            name: crate::second_provider::LOOK_CALL,
            only: None,
            fields: None,
        })
    })
}

/// Whether a person's line `said` is forced to look ([`force`]): a word
/// that takes the ask back or makes it no look counts over the whole line
/// first, every lead passed over too ("Nevermind. What is this?", "Don't
/// look, how much is this?"); then the line as said ([`asks_to_look`]),
/// past the lamp's name ([`past_a_stand_in`]), or past a lead of a word or
/// two when lamp-name heard the name as the line began
/// ([`past_a_short_lead`]). The wrapper the other forces share
/// (`second_provider::forced_past_the_name`) is not used: it passes over a
/// person called ("man", "kids") and hides the passed-over words from the
/// whole-line check (the fifth review's P2 on #9903).
fn forces(said: &str) -> bool {
    if clause_words(said)
        .iter()
        .any(|word| DOUBT.contains(&word.as_str()))
    {
        return false;
    }
    let led = led(said);
    asks_to_look(said)
        || past_a_stand_in(said, led).is_some_and(asks_to_look)
        || (led && past_a_short_lead(said).is_some_and(asks_to_look))
}

/// A person's lines whose chat was begun on their early words, before the
/// route asks them (`LAMP_SECOND_PREPARED`), newest last ([`spoken_early`]).
static EARLY: std::sync::Mutex<std::collections::VecDeque<String>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());
const EARLY_KEPT: usize = 4;

/// Keeps `words` as a person's line's early words, its chat begun on them
/// before its turn is answered (`second_provider`'s `Prepared`): [`force`]
/// reads them as a spoken line's by their words, never by the route's
/// flag, which a written turn answered meanwhile holds false (the fifth
/// review's P3 on #9903). The same words written by the lamp right after
/// would read as spoken too: four lines are kept.
pub fn spoken_early(words: &str) {
    let Ok(mut lines) = EARLY.lock() else {
        return;
    };
    lines.retain(|line| line != words);
    lines.push_back(words.to_owned());
    if lines.len() > EARLY_KEPT {
        lines.pop_front();
    }
}

/// Whether `said` was kept as a person's early words ([`spoken_early`]).
fn early(said: &str) -> bool {
    EARLY
        .lock()
        .is_ok_and(|lines| lines.iter().any(|line| line == said))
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
            "Look, what is this?",
            // The fifth review's P3 on #9903: "Look," after the call too.
            "Hey Lamp, look, what is this?",
            "Look, Lamp, what is this?",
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
            // The fourth review's P2 and P3 on #9903: "Listen," is about a
            // sound, and "Yeah," replies to what was just said.
            "Listen, what is this?",
            "Listen, what are these?",
            "Listen, how much is this?",
            "Yeah, how much is this?",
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
        // read past ([`past_a_stand_in`]); a person called never is. Each
        // line is named as `answer` names it by its words
        // (`attention::called_by_name_on`), where "man" and "mom" stand for
        // the lamp's name, or by a name note (`named` true): the fifth
        // review's P2 on #9903, which found the test set it by hand.
        for (line, note, forced) in [
            ("Halen. How much is this?", true, true),
            ("Hey, Lynn, what is this?", false, false),
            ("Helen, what is this?", false, false),
            ("Milan, what is this?", false, false),
            ("Man's, what is this?", false, false),
            ("Lamp, what is this thing?", false, true),
            ("Mom. What is this?", false, false),
            ("Hey, man, what is this?", false, false),
            ("Man, how much is this?", false, false),
            ("Mom, what is this?", false, false),
            ("Nevermind. What is this?", true, false),
            ("Don't. What is this?", true, false),
            ("Kids, read this.", true, false),
            ("Grandpa, what is this?", true, false),
            ("Buddy, what is this?", true, false),
        ] {
            let named = note || crate::attention::called_by_name_on(line, true);
            crate::tools::make_skill_asked::heard_named(line, named);
            name_led(line, false);
            assert_eq!(
                asked(line),
                forced.then_some(crate::second_provider::LOOK_CALL),
                "{line} named {named}"
            );
        }
        // "Man," and "Hey, man," are the lamp's name by their words, so the
        // stand-in path is what refuses them.
        assert!(crate::attention::called_by_name_on(
            "Hey, man, what is this?",
            true
        ));
        // With the simple call the line's words seldom name the lamp: a
        // lead of a word or two is passed over when lamp-name heard the name
        // as the line began (the third review's P2 on #9903), never
        // otherwise, nor a longer lead.
        for (line, led, forced) in [
            ("Palen. What is this?", true, true),
            ("Pray lens. What color is this?", true, true),
            ("Hey, Lynn, what is this?", true, true),
            ("Polen. What is this?", false, false),
            ("Mom said so. What is this?", true, false),
            // The fourth review's P2s on #9903: a cancelling word anywhere,
            // or a plain or person-calling word as the lead, never.
            ("No peeking. What is this?", true, false),
            ("Don't look, how much is this?", true, false),
            ("This song, what is this?", true, false),
            ("That noise, what is this?", true, false),
            ("Listen. What is this?", true, false),
            ("Hear that? What is this?", true, false),
            ("Never mind. What is this?", true, false),
            ("Mom, what is this?", true, false),
            // The fifth review's P3 on #9903: a person called, or a look
            // asked against.
            ("Buddy, what is this?", true, false),
            ("Mister, what is this?", true, false),
            ("Doctor, what is this?", true, false),
            ("Without looking, what is this?", true, false),
            ("Eyes closed, what is this?", true, false),
            ("Guess. What is this?", true, false),
            // "Hey Lamp" written "Hey, man.": passed over with the name
            // heard as the line began, never without it; any other person
            // word never (the coordinator's call on #9903).
            ("Hey, man, what is this?", true, true),
            ("Hey, man. Take a look. What is this?", true, true),
            ("Man, how much is this?", true, true),
            ("Hey, man, what is this?", false, false),
            ("Hey, man. Take a look. What is this?", false, false),
            ("Hey, kids, what is this?", true, false),
            ("Hey, dude, what is this?", true, false),
            // The sixth review's P3s on #9903: "man" only alone or after a
            // greeting; a possessive read as the name check reads it; a
            // stand-in that is a person's name only with the name heard.
            ("Old man, what is this?", true, false),
            ("Young man, what is this?", true, false),
            ("Yo man, what is this?", true, false),
            ("Hey man, what is this?", true, true),
            ("Man's, what is this?", true, true),
            ("Man's, what is this?", false, false),
            ("Helen, what is this?", true, true),
            ("Helen, what is this?", false, false),
            ("Hey, Lynn, what is this?", false, false),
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
        // A person's early words a chat was begun on are read as spoken by
        // their words, whatever the route's flag says meanwhile (the fifth
        // review's P3 on #9903).
        spoken_early("Hey Lamp, what colour is this?");
        assert_eq!(
            asked("Hey Lamp, what colour is this?"),
            Some(crate::second_provider::LOOK_CALL)
        );
    }
}
