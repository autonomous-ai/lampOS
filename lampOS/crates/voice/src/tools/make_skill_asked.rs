//! A line that plainly asks the lamp to make a skill calls `make_skill`
//! (always on, #6835 gap 3; it was `LAMP_MAKE_SKILL_ASKED`). On lamp-52e6 on 13 Nov (build
//! 12635, the second route on deepseek-flash, `LAMP_MADE_SCRIPTS` on in all
//! three units and #6755's script words in the function's description), a
//! played ask to make a skill that checks the processor temperature and sets
//! the light was answered "I can't read my own processor temperature, so I
//! can't make that happen on my own. A skill can, though… Want me to make
//! one?" with no call, as on 12 Nov before #6755 ("I can't run a script or
//! check a temperature"). The description was right: the chat model judged
//! the ask by what it can do itself, not by what a made skill can. Now such
//! a line's first chat round must call
//! [`crate::made_skill::MAKE`] (`tool_choice`), and only when it is declared
//! (`LAMP_MAKE_SKILL`); what the skill does, and whether it can, is the
//! making model's and the checker's. A line with the ask further in, a
//! question about skills, a refusal, a make taken back, and a round after a
//! call are asked as before.
use crate::known_faces::lower_words;
use crate::second_provider::net::{Force, Forced, Message};

/// The removed switch's name (always on since 11 Dec), kept as the label
/// the second route's log line carries and the coordinator passes on.
pub const ENVIRONMENT: &str = "LAMP_MAKE_SKILL_ASKED";

/// Always on: the switch was removed (it was on in the product). Kept for
/// the second route's caller.
pub fn on() -> bool {
    true
}

/// A phrase trigger or standing clock ask read as a make too
/// ([`asks_standing`], #10046, #10680): only the exact value `on`; off unless
/// set. It widens [`make_asked`], so it acts
/// only where the force is installed: wherever `make_skill` is declared
/// (offered).
pub const TRIGGER_ENVIRONMENT: &str = "LAMP_STANDING_MAKE_ASKED";

#[cfg(test)]
thread_local! {
    static TRIGGER_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether [`TRIGGER_ENVIRONMENT`] is on in this process.
pub fn trigger_on() -> bool {
    #[cfg(test)]
    if let Some(on) = TRIGGER_HERE.with(std::cell::Cell::get) {
        return on;
    }
    std::env::var(TRIGGER_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// [`trigger_on`] for this test's thread alone.
#[cfg(test)]
pub(crate) fn set_trigger_here(on: Option<bool>) {
    TRIGGER_HERE.with(|here| here.set(on));
}

/// What may stand before the ask at a sentence's start: a greeting, the
/// lamp's name, a "please".
const BEFORE: &[&str] = &[
    "hey", "hi", "hello", "ok", "okay", "lamp", "so", "and", "oh", "please", "now",
];
/// The request constructions before the verb, whole: "can you", "I want
/// you to", "let's".
const ASKING: &[&[&str]] = &[
    &["can", "you"],
    &["could", "you"],
    &["would", "you"],
    &["will", "you"],
    &["i", "want", "you", "to"],
    &["i'd", "like", "you", "to"],
    &["id", "like", "you", "to"],
    &["i", "would", "like", "you", "to"],
    &["i", "need", "you", "to"],
    &["let's"],
    &["lets"],
];
/// The verbs of a make, whole.
const MAKE: &[&[&str]] = &[
    &["make"],
    &["create"],
    &["build"],
    &["write"],
    &["set", "up"],
    &["add"],
];
/// A want with no verb: "I want a skill that …".
const WANT: &[&[&str]] = &[
    &["i", "want"],
    &["i'd", "like"],
    &["id", "like"],
    &["i", "would", "like"],
    &["i", "need"],
];
/// Who it is for, after the verb.
const FOR: &[&str] = &["me", "us"];
/// The article, and a word that may stand before "skill".
const ARTICLE: &[&str] = &["a", "an"];
const KIND: &[&str] = &["new", "little", "small", "quick", "simple"];

/// How many words of `words` from `at` the first of `phrases` takes, if one.
fn phrase_at(words: &[String], at: usize, phrases: &[&[&str]]) -> Option<usize> {
    phrases
        .iter()
        .find(|phrase| {
            phrase
                .iter()
                .enumerate()
                .all(|(next, word)| words.get(at + next).is_some_and(|said| said == word))
        })
        .map(|phrase| phrase.len())
}

/// Whether `word` at `at` is one of `list`.
fn one_of(words: &[String], at: usize, list: &[&str]) -> bool {
    words
        .get(at)
        .is_some_and(|word| list.contains(&word.as_str()))
}

/// Where the ask in `words` ends, when the sentence opens with one: past
/// [`BEFORE`], a request ([`ASKING`]) and a make verb ([`MAKE`]) with "me"
/// or "us", or a want ([`WANT`]); then "a" (or "an"), maybe "new", and
/// "skill".
fn ask_ends(words: &[String]) -> Option<usize> {
    let mut at = 0;
    while one_of(words, at, BEFORE) {
        at += 1;
    }
    if let Some(taken) =
        phrase_at(words, at, WANT).filter(|_| phrase_at(words, at, ASKING).is_none())
    {
        at += taken;
    } else {
        if let Some(taken) = phrase_at(words, at, ASKING) {
            at += taken;
            if one_of(words, at, &["please"]) {
                at += 1;
            }
        }
        at += phrase_at(words, at, MAKE)?;
        if one_of(words, at, FOR) {
            at += 1;
        }
    }
    if !one_of(words, at, ARTICLE) {
        return None;
    }
    at += 1;
    if one_of(words, at, KIND) {
        at += 1;
    }
    (words.get(at)? == "skill").then_some(at + 1)
}

/// A word that, anywhere in the line, may take the make back, put it in
/// doubt or put it off: "No, wait.", "Actually, don't.", "On second
/// thought, no.", "Nah.", "but not now", "later" (the Reviewer-lead's P2 on
/// #6887: a skill with no code goes on at once with no spoken yes, so a
/// wrong force makes what the person said no to). Words, not phrases, as
/// `schedule_asked`'s: with one, nothing is forced, and the model answers
/// as it would without the switch. A skill whose own words carry one ("…
/// when I don't come back") is the model's too: a missed force costs a
/// question, a wrong one a skill nobody wanted.
const DOUBT: &[&str] = &[
    "don't",
    "dont",
    "not",
    "no",
    "nah",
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
    "thought",
    "instead",
    "rather",
    "unless",
    "maybe",
    "later",
    "ignore",
    "skip",
    "scrap",
    "changed",
    "mind",
    "wondering",
    "sure",
];

/// Whether what the person said plainly asks the lamp to make a skill: the
/// line is one sentence that opens with the ask ("Lamp, make a skill that
/// checks the processor temperature and sets the light", "Can you make me
/// a skill that dims the light at 10 pm?", "I want a skill that nods when
/// I come back", "Create a new skill: …") and says what it does after it,
/// in that sentence (a `:` does not end one). Never "make a skill" with
/// nothing after it (the model asks what), a second sentence after the ask
/// ("Make a skill? Nah.", "Can you make a skill? Just wondering."), a
/// question about skills ("how do I make a skill?", "what skills did you
/// make?", "can you make skills?"), the ask further in ("she said make a
/// skill"), a refusal ("don't make a skill"), a word of [`DOUBT`] anywhere
/// in the line, or a make taken back
/// ([`crate::remember::asked::withdrawn`]: "never mind", "scratch that").
pub fn asks_to_make(said: &str) -> bool {
    if crate::remember::asked::withdrawn(said) {
        return false;
    }
    let sentences = sentences(said);
    let [words] = sentences.as_slice() else {
        return false;
    };
    if words.iter().any(|word| DOUBT.contains(&word.as_str())) {
        return false;
    }
    ask_ends(words).is_some_and(|end| words.len() > end)
}

/// A phrase trigger's opening, whole: "when I say X, …".
const SAYING: &[&[&str]] = &[
    &["when", "i", "say"],
    &["whenever", "i", "say"],
    &["if", "i", "say"],
];
/// A greeting's words, which may stand in a clause of their own before the
/// opening ("Good morning, …", "Good night, …", "Hello there, …"), beside
/// [`BEFORE`].
const GREETING: &[&str] = &["good", "morning", "afternoon", "evening", "night", "there"];
/// Words that may stand before the act's verb: "…, just read …", "…, from
/// now on dim …".
const ADVERBS: &[&[&str]] = &[
    &["just"],
    &["always"],
    &["then"],
    &["only"],
    &["also"],
    &["simply"],
    &["please"],
    &["from", "now", "on"],
];
/// The verbs that open a lamp act or a fetch, whole, from the 35 of 35
/// "When I say" asks in the 103-line kit-10046 corpus: any other act ("use shorter answers",
/// "greet me", "say hi back", "call me boss", "remind me to …") is a keep
/// rule's, a reminder's or the model's. "Tell me" is read on its own
/// ([`TOLD`]).
const ACTS: &[&[&str]] = &[
    &["read"],
    &["check"],
    &["sum", "up"],
    &["summarize"],
    &["turn"],
    &["flash"],
    &["dim"],
    &["brighten"],
    &["play"],
    &["show"],
    &["look", "up"],
    &["find"],
    &["search"],
    &["count"],
    &["list"],
    &["make", "the"],
    &["hum"],
    &["fade"],
    &["glow"],
    &["set", "the", "light"],
    &["flicker"],
    &["name"],
    // Head moves.
    &["nod"],
    &["wave"],
    &["look", "at", "me"],
    &["shake", "your", "head"],
    &["spin"],
    // Light acts, narrow: never a bare "switch" ("switch to Spanish").
    &["change", "the", "light"],
    &["set", "the", "lights"],
    &["switch", "off"],
    &["switch", "on"],
    &["switch", "the", "light"],
    &["switch", "the", "lights"],
    &["light", "up"],
    &["pulse"],
    // Fetches.
    &["fetch"],
];
/// "Make it <colour>": a light act only before a colour.
const COLOURS: &[&str] = &[
    "red", "orange", "yellow", "green", "blue", "purple", "pink", "white", "warm", "cool",
];
/// An act that opens with an allowed verb but is about the person or the
/// lamp's answers: "name me …", "…, answer in Celsius", "…, read answers
/// aloud", a keep rule's.
const REFUSED: &[&[&str]] = &[&["name", "me"], &["name", "us"]];
/// A name to call the person anywhere in the act: "…, wave and call me boss".
const NAMING: &[&[&str]] = &[&["call", "me"], &["call", "us"]];
const ANSWERING: &[&str] = &["celsius", "fahrenheit", "answer", "answers"];
/// Words back anywhere in the act, after its first verb: "…, turn and say
/// hello back", "…, flash and reply hi"; never a make.
const SAYS_BACK: &[&str] = &["say", "says", "reply", "replies", "respond"];
/// A trailing take-back the act may end with: "…, just kidding", "…, haha".
const KIDDING: &[&str] = &["kidding", "joking", "haha", "jk"];
/// "Tell me" is words back, not a fetch, before a greeting, a kind word,
/// a person, "to"/"that", "how" before a person or a kind word, or "a
/// compliment": "tell me good night", "tell me I'm great", "tell me to
/// stretch", "tell me how you feel"; "tell me how many …" is a fetch.
/// Before anything else ("tell me US gas prices",
/// "tell me the weather") it reads something for them.
const TOLD: &[&[&str]] = &[&["tell", "me"], &["tell", "us"]];
const TOLD_BACK: &[&[&str]] = &[
    &["good"],
    &["goodnight"],
    &["goodbye"],
    &["bye"],
    &["hi"],
    &["hello"],
    &["hey"],
    &["sweet"],
    &["nice"],
    &["well"],
    &["thanks"],
    &["thank"],
    &["welcome"],
    &["happy"],
    &["congratulations"],
    &["something"],
    &["i"],
    &["i'm"],
    &["you"],
    &["you're"],
    &["we"],
    &["it's"],
    &["that"],
    &["to"],
    &["how", "you"],
    &["how", "i"],
    &["how", "i'm"],
    &["how", "great"],
    &["how", "are"],
    &["how", "am"],
    &["a", "compliment"],
];
/// Behind a standing clock opener, the words after "tell me" are a fetch
/// only in one of two shapes ([`clock_fetch`]); anything else is left to
/// the model, so a repeat reminder the person may mean ("tell me lunch
/// time", "tell me my meeting starts at ten", "tell me which pills to
/// take") is never made a skill (#10680 review). A clause: one of these
/// first, then an anchor ([`FETCH_EVENTS`]) and no word of
/// [`CLAUSE_REFUSED`], nor one ending "'ll" or "'d" ("tell me if Anna emailed", "tell me which emails are urgent"; never
/// "tell me who to call", "tell me which pills I should take").
const FETCHED: &[&[&str]] = &[
    &["if"],
    &["whether"],
    &["who"],
    &["which"],
    &["how", "many"],
    &["how", "much"],
];
/// Closed classes a fetch's clause never holds: "to", the modals and
/// semi-modals, and the person as its subject ("I", "we"). A clause with
/// one is a reminder the person may mean ("tell me whether I should take
/// my pills").
const CLAUSE_REFUSED: &[&str] = &[
    "to",
    "can",
    "could",
    "will",
    "would",
    "shall",
    "should",
    "may",
    "might",
    "must",
    "ought",
    "need",
    "needs",
    "needed",
    "gotta",
    "i",
    "i'm",
    "i've",
    "we",
    "we're",
    "we've",
    "can't",
    "won't",
    "shouldn't",
    "mustn't",
    "couldn't",
    "wouldn't",
    "don't",
    "doesn't",
    "didn't",
    "isn't",
    "aren't",
];
/// A clause is a fetch only with an anchor: a [`FETCH_NOUNS`] word, one of
/// these events (from the kit-10046 corpus: "if Anna emailed me", "who
/// emailed me today"), or a [`MOVES`] word, then [`BOUNDS`], then a number
/// ("if Litecoin drops under thirty"). With none, it is left to the model
/// ("tell me which pills are due", "tell me if lunch is ready").
const FETCH_EVENTS: &[&str] = &[
    "emailed", "messaged", "texted", "called", "replied", "merged", "failed", "opened",
];
/// A price's move a clause may ask about, before [`BOUNDS`] and a number.
const MOVES: &[&str] = &["drops", "dropped", "rises", "rose", "goes"];
const BOUNDS: &[&str] = &["over", "under", "above", "below"];
/// The number words a [`MOVES`] bound may name; digits count too ("$30"
/// is heard "30").
const NUMBER_WORDS: &[&str] = &[
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
    "thirty",
    "forty",
    "fifty",
    "sixty",
    "seventy",
    "eighty",
    "ninety",
    "hundred",
    "thousand",
];
/// An object: one to three words, each one of these, an owner's "'s"
/// (never one of [`NOT_OWNING`]) or a number, then a [`FETCH_NOUNS`] word,
/// then only [`FETCH_TAIL`] words or fetch nouns to the end ("tell me my
/// unread email count", "tell me tomorrow's meetings", "tell me failing
/// GitHub checks"). A closed list from the kit-10046 corpus's clock asks:
/// any other word before the noun ("tell me my dad has mail", "tell me
/// Anna's in the meeting") leaves the line to the model.
const OBJECT_WORDS: &[&str] = &[
    "my", "the", "any", "new", "next", "open", "unread", "top", "first", "failing", "latest",
    "local", "big", "daily", "on", "pull", "bbc", "github", "bitcoin",
];
/// What a clock's "tell me" object fetches ([`OBJECT_WORDS`]).
const FETCH_NOUNS: &[&str] = &[
    "inbox",
    "email",
    "emails",
    "mail",
    "mails",
    "calendar",
    "agenda",
    "schedule",
    "meeting",
    "meetings",
    "events",
    "weather",
    "forecast",
    "temperature",
    "news",
    "headlines",
    "headline",
    "article",
    "story",
    "stories",
    "post",
    "posts",
    "price",
    "prices",
    "stock",
    "stocks",
    "score",
    "scores",
    "issues",
    "count",
    "task",
    "tasks",
    "appointment",
    "appointments",
    "todo",
    "todos",
    "list",
    "requests",
    "checks",
];
/// Words ending "'s" that are a pronoun's or an adverb's "is", never an
/// owner's: "tell me there's a meeting" is words to say. "what's" is not
/// one: "tell me what's on my calendar" is a fetch.
const NOT_OWNING: &[&str] = &[
    "there's", "here's", "he's", "she's", "it's", "that's", "let's", "who's",
];
/// The words an object's fetch noun may be followed by: a time it is for
/// or another fetch ("…, tell me the weather for today", "…, tell me my
/// meetings and new emails"). Any other word, a verb above all ("tell me
/// my meeting starts", "tell me the mail went out", "tell me my meeting at
/// ten"), leaves the line to the model.
const FETCH_TAIL: &[&str] = &[
    "for",
    "of",
    "the",
    "this",
    "today",
    "tomorrow",
    "tonight",
    "now",
    "week",
    "morning",
    "afternoon",
    "evening",
    "day",
    "and",
    "my",
    "new",
];
/// A reminder's words: behind a clock opener an act holding one is
/// repeat_reminder's, never forced ("…, remind me to …", "…, read me a
/// reminder for my pills"), but for a read of their list: "read me my
/// reminders", "list my reminders".
const REMINDING: &[&str] = &["remind", "reminds", "reminder", "reminders"];

/// Whether `told`, the words after a clock opener's "tell me", are a fetch
/// ([`FETCHED`]'s clause or [`OBJECT_WORDS`]' object).
fn clock_fetch(told: &[String]) -> bool {
    if let Some(taken) = phrase_at(told, 0, FETCHED) {
        let clause = &told[taken..];
        let number = |word: &String| {
            NUMBER_WORDS.contains(&word.as_str()) || word.starts_with(|c: char| c.is_ascii_digit())
        };
        let anchored = clause.iter().enumerate().any(|(at, word)| {
            FETCH_NOUNS.contains(&word.as_str())
                || FETCH_EVENTS.contains(&word.as_str())
                || MOVES.contains(&word.as_str())
                    && clause
                        .get(at + 1)
                        .is_some_and(|bound| BOUNDS.contains(&bound.as_str()))
                    && clause.get(at + 2).is_some_and(number)
        });
        return anchored
            && !clause.iter().any(|word| {
                CLAUSE_REFUSED.contains(&word.as_str())
                    || word.ends_with("'ll")
                    || word.ends_with("'d")
            });
    }
    let before_the_noun = |word: &String| {
        OBJECT_WORDS.contains(&word.as_str())
            || word.ends_with("'s") && !NOT_OWNING.contains(&word.as_str())
            || word.chars().all(|c| c.is_ascii_digit())
    };
    (1..=3)
        .find(|&noun| {
            told.get(noun)
                .is_some_and(|word| FETCH_NOUNS.contains(&word.as_str()))
        })
        .is_some_and(|noun| {
            told[..noun].iter().all(before_the_noun)
                && told[noun + 1..].iter().all(|word| {
                    FETCH_TAIL.contains(&word.as_str()) || FETCH_NOUNS.contains(&word.as_str())
                })
        })
}

/// Whether `act` holds a reminder's word ([`REMINDING`]) other than "my
/// reminders" read or listed.
fn names_a_reminder(act: &[String]) -> bool {
    let reads = act
        .first()
        .is_some_and(|verb| verb == "read" || verb == "list");
    act.iter().enumerate().any(|(at, word)| {
        REMINDING.contains(&word.as_str())
            && !(reads && word == "reminders" && at > 0 && act[at - 1] == "my")
    })
}

/// Whether `words`, the line's opening clauses, are only a standing clock
/// time (#10680, kit-10046's f27 on lamp-9adf, 14 Dec: "Every Sunday at ten
/// am, hum something cheerful." heard as 6 of 8 words, within the kit's ±3,
/// went unforced, and OpenClaw answered in words): clock words only
/// ([`clock_said`]) with a repeat
/// ([`crate::clock_words::repeats`]). A one-off time ("at five", "tomorrow at
/// five", "on Sunday at ten") is never one: a reminder or a timer is set for
/// it, or the model answers, as before.
fn standing_clock(words: &[String]) -> bool {
    crate::clock_words::repeats(words) && words.iter().all(|word| clock_said(word))
}

/// Whether `word` (lower case) may stand in a standing clock opener: a clock
/// word ([`crate::clock_words::clock_word`]) or a repeat's
/// ([`crate::clock_words::repeat_word`]: "hourly", "every two hours").
fn clock_said(word: &str) -> bool {
    crate::clock_words::clock_word(word) || crate::clock_words::repeat_word(word)
}

/// Whether what the person said, one sentence and no question, opens with a
/// phrase trigger or a standing clock time ([`standing_clock`]) set off by
/// a comma and then a lamp act or a fetch (#10046, kit-10046c-jade's s13 on
/// lamp-361f, 11 Dec: "When I say urgent, read urgent emails." heard whole
/// called `make_skill` on try 14
/// and `remember` on try 29): "when (whenever, if) I say X, <act>", or
/// "when I say, X, <act>" as speech to text may set the phrase off, past a
/// greeting or the lamp's name. The act, past [`ADVERBS`] and [`BEFORE`],
/// must open with one of [`ACTS`], "make it" before one of [`COLOURS`], or
/// "tell me" before a fetch (never [`TOLD_BACK`]), and never be
/// [`REFUSED`], hold [`NAMING`] or hold a word of [`ANSWERING`],
/// [`SAYS_BACK`] or [`KIDDING`]; any
/// other act is the model's: a question, the past, words to say back, a way
/// to answer ("…, say hi back", "…, call me boss", "…, use shorter
/// answers"), a reminder ("…, remind me to …"). Never with a word of
/// [`DOUBT`] or a take-back in the act (the phrase said is theirs: "when I
/// say stop, …" holds), nor a line heard with no comma. A clock opener's
/// act is read the same way, so its alarms, reminders and words back ("every
/// morning at seven, wake me up", "…, remind me to stretch", "…, tell me to
/// stretch") stay the model's, and a one-off time is never read. Behind a
/// clock opener "tell me" is a fetch only as [`clock_fetch`] reads it, and
/// an act naming a reminder ([`names_a_reminder`]) is never forced, so "…,
/// tell me lunch time" and "…, tell me my pills" stay repeat_reminder's.
pub fn asks_standing(said: &str) -> bool {
    // "10 a.m." is a time, not the end of a sentence.
    let said = ["a.m.", "p.m.", "a.m", "p.m"].iter().fold(
        said.replace('\u{2019}', "'").to_lowercase(),
        |said, dotted| said.replace(dotted, &dotted.replace('.', "")),
    );
    if said.contains('?') || sentences(&said).len() != 1 {
        return false;
    }
    let mut clauses = said
        .split(',')
        .map(lower_words)
        .filter(|words| !words.is_empty())
        .peekable();
    let greeting =
        |word: &String| BEFORE.contains(&word.as_str()) || GREETING.contains(&word.as_str());
    let Some(mut opening) = clauses.find(|words| !words.iter().all(greeting)) else {
        return false;
    };
    let before = opening.iter().take_while(|word| greeting(word)).count();
    opening.drain(..before);
    let phrase = phrase_at(&opening, 0, SAYING);
    let clock = phrase.is_none();
    if let Some(taken) = phrase {
        // "When I say, urgent, …": the phrase set off on its own.
        if opening.len() == taken && clauses.next().is_none() {
            return false;
        }
    } else {
        // "Every Sunday, at ten am, …": a clock opener set off twice.
        while let Some(more) = clauses.next_if(|words| words.iter().all(|word| clock_said(word))) {
            opening.extend(more);
        }
        if !standing_clock(&opening) {
            return false;
        }
    }
    let mut act: Vec<String> = clauses.flatten().collect();
    loop {
        let taken = phrase_at(&act, 0, ADVERBS).or_else(|| one_of(&act, 0, BEFORE).then_some(1));
        let Some(taken) = taken else { break };
        act.drain(..taken);
    }
    let fetch = phrase_at(&act, 0, TOLD).is_some_and(|told| {
        phrase_at(&act, told, TOLD_BACK).is_none() && (!clock || clock_fetch(&act[told..]))
    });
    let colour = phrase_at(&act, 0, &[&["make", "it"]]).is_some_and(|it| one_of(&act, it, COLOURS));
    (fetch || colour || phrase_at(&act, 0, ACTS).is_some())
        && phrase_at(&act, 0, REFUSED).is_none()
        && !(clock && names_a_reminder(&act))
        && !(0..act.len()).any(|at| phrase_at(&act, at, NAMING).is_some())
        && !act.iter().any(|word| {
            [DOUBT, ANSWERING, SAYS_BACK, KIDDING]
                .iter()
                .any(|list| list.contains(&word.as_str()))
        })
        && !crate::remember::asked::withdrawn(&act.join(" "))
}

/// Round 1's `standing=`: whether `said` reads as a standing ask
/// ([`asks_standing`]) as said or past the lamp's name, as [`make_asked`]
/// reads it, whether or not [`TRIGGER_ENVIRONMENT`] is on.
pub fn standing_asked(said: &str) -> bool {
    asks_standing(said) || crate::second_provider::past_the_name(said).is_some_and(asks_standing)
}

/// The sentences of `said`, each as its words: a `.`, `!`, `?` or `;` ends
/// one (a `:` does not), and one with no words is none.
fn sentences(said: &str) -> Vec<Vec<String>> {
    said.replace('\u{2019}', "'")
        .split_inclusive(['.', '!', '?', ';'])
        .map(lower_words)
        .filter(|words| !words.is_empty())
        .collect()
}

/// How many sentences `said` has, as [`asks_to_make`] counts them, for
/// round 1's journal line (#8022): a count, never a word.
pub fn sentence_count(said: &str) -> usize {
    sentences(said).len()
}

/// Which sentence of `said` (1-based, split as [`asks_to_make`] splits
/// it) alone opens with the ask and says what the skill does, the first
/// read past the lamp's name as [`make_asked`] reads it
/// (`second_provider::past_the_name_heard_as`, `named` as [`heard_named`]
/// keeps it); `None` when none does, or the line takes the make back or
/// doubts it, as [`asks_to_make`] reads the whole line. For round 1's
/// journal line (#8022 case 2): a count, never a word.
pub fn ask_sentence(said: &str, named: bool) -> Option<usize> {
    if crate::remember::asked::withdrawn(said)
        || sentences(said)
            .iter()
            .flatten()
            .any(|word| DOUBT.contains(&word.as_str()))
    {
        return None;
    }
    let asks = |words: &[String]| ask_ends(words).is_some_and(|end| words.len() > end);
    let said = said.replace('\u{2019}', "'");
    said.split_inclusive(['.', '!', '?', ';'])
        .filter(|sentence| !lower_words(sentence).is_empty())
        .enumerate()
        .find(|&(at, sentence)| {
            let past = crate::second_provider::past_the_name_heard_as(sentence, named);
            let past = past.filter(|_| at == 0).map(lower_words);
            asks(&lower_words(sentence)) || past.is_some_and(|words| asks(&words))
        })
        .map(|(at, _)| at + 1)
}

/// The person's lines that name the lamp (`named`, as
/// `second_provider::answer` knows it), newest last, at most
/// [`NAMED_KEPT`], by their words: [`force`] sees only the messages
/// (#8022 case 2).
static NAMED: std::sync::Mutex<std::collections::VecDeque<String>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());
const NAMED_KEPT: usize = 16;

/// Keeps whether `said`, a person's line, names the lamp (`named`), for
/// [`force`]: a line heard again without the name is no longer read so.
pub fn heard_named(said: &str, named: bool) {
    let Ok(mut lines) = NAMED.lock() else {
        return;
    };
    lines.retain(|line| line != said);
    if named {
        lines.push_back(said.to_owned());
        if lines.len() > NAMED_KEPT {
            lines.pop_front();
        }
    }
}

/// Whether `said` was kept as a line that names the lamp ([`heard_named`]).
pub fn named(said: &str) -> bool {
    NAMED
        .lock()
        .is_ok_and(|lines| lines.iter().any(|line| line == said))
}

/// What [`force`] reads of a person's line, and round 1's `make_ask=`:
/// whether it asks to make a skill ([`asks_to_make`]) as said or, on a
/// line that names the lamp ([`heard_named`]), past the lamp's name heard
/// as another word (`second_provider::past_the_name_heard_as`, which the made-skill
/// matcher reads too): "Hey, Lynn, make me a skill that …" (kit-8101's
/// ROW, lamp-52e6, 20 Nov 14:38). Said to a person ("Hey, Anna, make me a
/// skill that …"), the line names nothing, and is read as said. With
/// [`TRIGGER_ENVIRONMENT`] on, a phrase trigger or standing clock ask
/// ([`standing_asked`]) is read so too, the same two ways.
pub fn make_asked(said: &str) -> bool {
    let past = crate::second_provider::past_the_name(said);
    asks_to_make(said) || past.is_some_and(asks_to_make) || (trigger_on() && standing_asked(said))
}

/// The force the second route's chat is given
/// (`second_provider::net::Chat::forcing`): a request whose last message is
/// a person's line that plainly asks to make a skill ([`make_asked`]) must
/// call `make_skill`. The chat forces it only when `make_skill` is
/// declared.
pub fn force() -> Force {
    std::sync::Arc::new(|messages: &[Message]| {
        let last = messages.last().filter(|message| message.role == "user")?;
        make_asked(last.words()?).then_some(Forced {
            name: crate::made_skill::MAKE,
            only: None,
            fields: None,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The played make of #6835 gap 3, and the asks a person says, as
    /// speech to text writes them, against questions, refusals and passing
    /// mentions that are not.
    #[test]
    fn a_plain_ask_to_make_a_skill_is_told_apart() {
        for said in [
            // row-6413d4b's clip on lamp-52e6, 13 Nov.
            "Lamp, make a skill that checks the processor temperature and sets the light.",
            "Hey Lamp, make a skill that sets the light from the processor temperature.",
            "Make me a skill that dims the light at 10 pm.",
            "Can you make me a skill that nods when I come back to my desk?",
            "Could you please create a skill that says hello when I sit down?",
            "Lamp, I want a skill that turns the light red when the CPU is hot.",
            "I'd like you to make a skill that checks the weather every morning.",
            "Okay, build a new skill: when I come back to my desk, nod at me.",
            "Let's make a skill that hums at noon.",
            "Write a skill that runs a script to read the temperature.",
            "Make a skill: when I come back to my desk, nod at me",
        ] {
            assert!(asks_to_make(said), "{said}");
        }
        for said in [
            "Lamp, make a skill.",
            "Can you make a skill?",
            "Can you make skills?",
            "How do I make a skill?",
            "What skills did you make?",
            "Did you make a skill for me?",
            "She said make a skill that dims the light.",
            "Don't make a skill that dims the light.",
            "Please don't make a skill for that.",
            "Make a skill that dims the light at 10 pm. Never mind.",
            "Make a skill that hums at noon, actually scratch that.",
            "Make it brighter.",
            "Make the light warmer.",
            "I like the skill that dims the light.",
            "Lamp, use the skill that dims the light.",
            "Is there a skill that dims the light?",
            // The Reviewer-lead's probes on #6887: a take-back, a doubt or
            // a put-off anywhere, or a second sentence after the ask.
            "Make a skill that dims the light. No, wait.",
            "Make a skill that dims the light. Actually, don't.",
            "Make a skill that dims the light. On second thought, no.",
            "Make a skill? Nah.",
            "Can you make a skill? Just wondering.",
            "Could you make a skill? I'm not sure you can.",
            "I want a skill that dims the light, but not now.",
            "Make a skill later that dims the light.",
            "Lamp, make a skill. It checks the processor temperature and sets the light.",
            // A skill whose own words carry a doubt word is the model's.
            "Lamp, make a skill that turns the light off when I don't come back.",
        ] {
            assert!(!asks_to_make(said), "{said}");
        }
    }

    /// #7939: "make a skill called tech news: tell me one short tech
    /// headline" (lamp-9adf, 19 Nov) and its rephrasings are asks to make; a
    /// plain headline ask is not. This gate reads them as asks, so a miss
    /// on that lamp was not this gate's wording (the cause is found first).
    #[test]
    fn a_named_make_is_an_ask_and_a_plain_headline_ask_is_not() {
        for said in [
            "Lamp, make a skill called tech news: tell me one short tech headline.",
            "Make a skill called tech news: tell me one short tech headline",
            "Can you make a skill that tells me one short tech headline?",
            "I want a skill called tech news that tells me a tech headline.",
            "Lamp, make me a new skill called tech news: read one tech headline.",
        ] {
            assert!(asks_to_make(said), "{said}");
        }
        for said in [
            "Tell me a tech headline.",
            "Lamp, tell me one short tech headline.",
            "What is the tech news?",
        ] {
            assert!(!asks_to_make(said), "{said}");
        }
    }

    /// #10046: a phrase trigger with a lamp act after it is told apart from
    /// questions, the past, words to say back, a way to answer, a clock
    /// opener's alarms and keeps, and lines heard with no comma.
    #[test]
    fn a_phrase_trigger_ask_is_told_apart() {
        for said in [
            // kit-10046c-jade's s13 on lamp-361f, 11 Dec (try 29: `remember`).
            "When I say urgent, read urgent emails.",
            "Hey Lamp, when I say urgent, read urgent emails.",
            // The phrase set off on its own, as speech to text may write it.
            "When I say, urgent, read urgent emails.",
            // A greeting in a clause of its own before the opening.
            "Good morning, when I say urgent, read urgent emails.",
            "Good night, when I say lights out, turn the light off.",
            "Hello there, when I say urgent, read urgent emails.",
            // An adverb before the act's verb.
            "When I say urgent, just read urgent emails.",
            "When I say focus, from now on dim the light.",
            "When I say urgent, always read my urgent emails first.",
            "When I say urgent, then please check my inbox.",
            "Lamp, whenever I say focus, dim the light and play rain sounds.",
            "If I say movie time, turn the light down low.",
            "When I say space news, please tell me the latest launch.",
            // "Tell me how many …" is a fetch.
            "When I say mail count, tell me how many unread emails I have.",
            // Memory and reminder reads are fetches.
            "When I say notes, read me my notes.",
            "When I say reminders, list my reminders.",
            // Head moves, light acts and fetches (#10046 round 3).
            "When I say yes, nod.",
            "When I say bye, wave at me.",
            "When I say over here, look at me.",
            "When I say no, shake your head.",
            "When I say party, spin around.",
            "When I say relax, change the light to blue.",
            "When I say night, set the lights low.",
            "When I say bedtime, switch off the light.",
            "When I say morning, switch the light on.",
            "When I say surprise, light up.",
            "When I say heartbeat, pulse the light.",
            "When I say ocean, make it blue.",
            "When I say price, fetch the Bitcoin price.",
            // A greeting word before the act.
            "When I say urgent, okay, read urgent emails.",
            // kit-10046's o08: what follows "tell me" is the fetch.
            "When I say gas, tell me US gas prices.",
            // A doubt word inside the phrase said is theirs.
            "When I say stop, turn the light off.",
            "When I say never mind, turn the light back on.",
        ] {
            assert!(asks_standing(said), "{said}");
        }
        for said in [
            // Questions.
            "When I say urgent, what happens?",
            "When I say urgent, do you read my emails",
            // The past, and statements.
            "When I said urgent, you read my emails.",
            "When I say Mom, I mean Sarah.",
            "When I say the office, it means my home office.",
            // Words to say back, or a way to answer: keep_rule's or a
            // reminder's.
            "When I say hi, call me boss.",
            "When I say good morning, say good morning back.",
            "When I say thanks, reply you're welcome.",
            "When I say goodnight, answer sleep well.",
            "When I say hello, respond with a cheerful hello.",
            "When I say goodnight, tell me sweet dreams.",
            "When I say down, tell me I'm doing great.",
            "When I say break, tell me to stretch.",
            "When I say short, keep your answers brief.",
            "When I say quiet, be quiet.",
            "When I say slow, talk slower.",
            "When I say Mom, remember I mean Sarah.",
            // The pre-review's acts outside the allow-list (#10046 round 2):
            // a keep rule's, a reminder's or the model's.
            "When I say short, use shorter answers.",
            "When I say Spanish, switch to Spanish.",
            "When I say brief, give me shorter answers.",
            "When I say hi, greet me by name.",
            "When I say boss, address me as boss.",
            "When I say secret, whisper.",
            "When I say birthday, wish me a happy birthday.",
            "When I say water, remind me to drink water.",
            "When I say idea, note that I had an idea.",
            "When I say hi, say hi back.",
            "When I say hi, always call me boss.",
            "When I say hi, then say hello.",
            // The fail-safe misses the docs name: a doubt word in the act,
            // "keep" and "tell me" before a kind word.
            "When I say quiet, stop the music.",
            "When I say mail, make sure you read my new emails.",
            "When I say inbox, read my emails, not spam.",
            "When I say bright, keep the light bright.",
            "When I say cheer, tell me good news.",
            // Round 3's refusals: about the person or the answers.
            "When I say hi, name me your favorite color.",
            "When I say team, name us a captain.",
            "When I say weather, read it in celsius.",
            "When I say temp, check it and answer in fahrenheit.",
            "When I say quiz, read the answers aloud.",
            "When I say nice, tell me a compliment.",
            "When I say mood, tell me how you feel.",
            "When I say proud, tell me how great I am.",
            // Round 4: fetch-shaped acts that fail safe, a name to call
            // them, and narrow head moves.
            "When I say usual, give me the usual.",
            "When I say what, get me the last thing I said.",
            "When I say hi, wave and call me boss.",
            "When I say party, shake things up.",
            "When I say fine, shake it off.",
            "When I say plans, look at my calendar.",
            // Sixth's P3s on #10266: words back after the first verb, and a
            // trailing take-back.
            "When I say hello, turn and say hello back.",
            "When I say hi, flash the light and reply hi.",
            "When I say urgent, read urgent emails, just kidding.",
            "When I say urgent, read urgent emails, haha.",
            "When I say urgent, read urgent emails, jk.",
            "When I say urgent, read urgent emails, I'm joking.",
            // Narrow light acts: never a bare "switch" or "make it" but a
            // colour; a timer is set_timer's.
            "When I say tea, make it quick.",
            "When I say focus, switch it up.",
            "When I say tea, set a timer for five minutes.",
            // Nothing after the opening.
            "When I say urgent.",
            "When I say, read urgent emails.",
            "When I say, urgent.",
            // Heard with no comma: the model's.
            "When I say urgent read urgent emails.",
            // A doubt or a take-back in the act, a second sentence.
            "When I say urgent, don't read my emails.",
            "When I say urgent, maybe read my emails.",
            "When I say urgent, read urgent emails. Never mind.",
            "When I say urgent, read urgent emails. Thanks.",
            // A clock opener's alarms and keeps are the model's (#10680).
            "Every morning at 7, wake me up.",
            "Each time, keep it short.",
            "Every one of these lights, turn them blue.",
            "At noon, tell me how many unread emails I have.",
            // Not a trigger at all, or reported speech before it.
            "Read my urgent emails.",
            "She said, when I say urgent, read urgent emails.",
        ] {
            assert!(!asks_standing(said), "{said}");
        }
    }

    /// #10680: a standing clock opener with a lamp act or a fetch after it is
    /// read as a standing ask; a one-off time, and a clock opener before a
    /// reminder, an alarm, a timer or words back, are not. The kit-10046
    /// corpus's clock asks (`kit-10046c-jade` and `kit-10046c-planb`
    /// `clips/lines.txt`), and the asks set_reminder, repeat_reminder and
    /// set_timer take.
    #[test]
    fn a_standing_clock_ask_is_told_apart_from_a_one_off_reminder() {
        for said in [
            // f27 on lamp-9adf, 14 Dec: OpenClaw answered in words.
            "Every Sunday at ten am, hum something cheerful.",
            "Every Sunday at 10 AM, hum something cheerful.",
            "Every Sunday at 10AM, hum something cheerful.",
            "Every Sunday at 10 a.m., hum something cheerful.",
            "Every day at five, play a tune.",
            "Every night at ten, dim the light a step.",
            "Every morning at seven, turn the light on warm.",
            "At nine every night, dim the light warm.",
            "Every weekday at six pm, turn the light off.",
            "At noon each day, hum a short tune.",
            "Every day at three pm, flash the light blue.",
            "At eleven every night, turn the light off.",
            "Every morning at eight, make the light bright white.",
            "At half past five every day, turn the light orange.",
            "Every night at midnight, turn the light red.",
            "At seven thirty each evening, glow the light purple.",
            "At nine each weekday, sum up my inbox.",
            "Every evening at eight, tell me tomorrow's meetings.",
            "Every morning at eight, read me the top Hacker News story.",
            "Every day at nine, tell me Wikipedia's article of the day.",
            "Every morning at eight, read me my new emails.",
            "At six every evening, tell me who emailed me today.",
            "Every hour, tell me if Anna emailed me.",
            "Hourly, tell me if Litecoin drops under thirty.",
            "Every night at nine, tell me my unread email count.",
            "Every weekday at nine, read my calendar for today.",
            "Sundays at six pm, tell me next week's meetings.",
            "Every morning at eight thirty, tell me my first meeting.",
            "Weekdays at five, tell me new GitHub issues.",
            "Every day at 8:30 pm, tell me my meetings and new emails.",
            "Hey Lamp, every morning at seven, turn the light warm white.",
            "Good morning, every day at nine, read me my new emails.",
            // The shared clock words (`clock_words`): one word for "every
            // day", every other day, every few hours or minutes, "around",
            // a singular weekday, and "a.m" with no last dot.
            "Everyday at eight, read me my new emails.",
            "Every other day, flash the light green.",
            "Every two hours, tell me the Bitcoin price.",
            "Every 30 minutes, check my inbox.",
            "Every morning around eight, turn the light warm.",
            "Weekday mornings at seven, read my calendar for today.",
            "Every Sunday at 10 a.m, hum something cheerful.",
            // A clock opener set off by a second comma folds into it.
            "Every Sunday, at ten am, hum something cheerful.",
            "Every day, at noon, tell me my unread email count.",
            // A fetch's object after "tell me" behind a clock.
            "Every hour, tell me which emails are urgent.",
            "Every hour, tell me any new emails.",
            // The kit-10046 corpus's standing clock "tell me" asks: f07,
            // f17, fa5, ka2/s14, o04, o07, s03, s06, s12, s16, s23, s26,
            // s27, s29, s34, s36.
            "Hourly, tell me if Litecoin drops under thirty.",
            "Hourly, tell me if Aave drops under seventy.",
            "Every evening at eight, tell me tomorrow's meetings.",
            "Every morning at seven, tell me today's meetings.",
            "Every day at nine, tell me Wikipedia's article of the day.",
            "Every morning at seven, tell me the top BBC headline.",
            "At six every evening, tell me who emailed me today.",
            "Every hour, tell me if Anna emailed me.",
            "Every night at nine, tell me my unread email count.",
            "At eight each evening, tell me tomorrow's first meeting.",
            "Sundays at six pm, tell me next week's meetings.",
            "Every morning at eight thirty, tell me my first meeting.",
            "Every morning at nine, tell me my open pull requests.",
            "Weekdays at five, tell me new GitHub issues.",
            "Every day at ten, tell me failing GitHub checks.",
            "Every day at eight, tell me my meetings and new emails.",
            // The teens and "and" between days (clock_words), and a read
            // of their reminders.
            "Every day at seven nineteen, play a tune.",
            "Every Monday and Wednesday at nine, read my inbox.",
            "Every morning, read my reminders.",
            // The fetch nouns, and one three words after "the".
            "Every morning, tell me the weather.",
            "Every hour, tell me the news.",
            "Every morning, tell me the top headlines.",
            "Every evening, tell me the latest score.",
            "Every day at five, tell me my stocks.",
            "Every day at five, tell me Bitcoin's price.",
            "Every morning, tell me the weather for today.",
            "Every morning, tell me my emails now.",
            "Every morning, tell me the big local weather.",
            "Every morning, tell me my tasks.",
            "Every morning, tell me my appointments.",
            // A read of their reminders is a fetch, not a reminder.
            "Every morning, read me my reminders.",
            "Every morning, list my reminders.",
            "Every morning at eight, tell me what's on my calendar.",
        ] {
            assert!(asks_standing(said), "{said}");
        }
        for said in [
            // One-off times: set_reminder's, or the model's. The corpus's five
            // one-off clock asks (o09, s09, s21, s32, s38) are left to the
            // model on purpose, though the kit expects a make for each.
            "At five, play a tune.",
            "At six pm, tell me the day's top Reddit post.",
            "At noon, tell me how many emails came this morning.",
            "At seven pm, list merged pull requests.",
            "Tomorrow at five, play a tune.",
            "On Sunday at ten, hum something cheerful.",
            "Tonight at ten, dim the light.",
            "In ten minutes, turn the light off.",
            "Remind me at five to call my sister.",
            "Remind me every day at five to stretch.",
            "Set a timer for ten minutes.",
            "Set an alarm for seven am.",
            "Wake me up every day at seven.",
            // A clock opener before a reminder, an alarm, a timer or words
            // back: repeat_reminder's, set_timer's or the model's.
            "Every day at five, remind me to stretch.",
            "Every morning at seven, wake me up.",
            "Every day at five, set a timer for ten minutes.",
            "Every day at five, set a reminder to stretch.",
            "Every day at five, tell me to stretch.",
            "Every morning, tell me good morning.",
            "Every night at ten, say good night.",
            "Every morning at seven, tell me I'm great.",
            // "Tell me" behind a clock before no fetch's object: a repeat
            // reminder the person may mean.
            "Every day at noon, tell me it is lunch time.",
            "Every day at noon, tell me its lunch time.",
            "Every night at ten, tell me bedtime.",
            "Every night at ten, tell me time to sleep.",
            "Every day at noon, tell me lunch is ready.",
            "Every evening at nine, tell me sleep well.",
            "Every evening at nine, tell me nite.",
            "Every day at noon, tell me lunch time.",
            "Every Friday, tell me the trash goes out.",
            "Every Tuesday night, tell me the bins go out.",
            "Every day at noon, tell me a reminder to drink water.",
            "Every morning at eight, tell me my pills.",
            "Every morning at eight, tell me my vitamins.",
            "Every morning at seven, tell me the kids need lunch.",
            "Every day at five, tell me when to leave.",
            "Every evening, tell me what to pack for tomorrow.",
            "Every day at noon, tell me mom's birthday is coming.",
            "Every morning, tell me where my keys are.",
            "Every evening at six, tell me an affirmation.",
            "Every day at noon, tell me a joke.",
            "Every morning at eight, read my calendar and remind me to stretch.",
            // RL HOLD c7736960681: a clause with no fetch anchor.
            "Every Tuesday night, tell me which bin goes out.",
            "Every Tuesday night, tell me which bins go out.",
            "Every Friday, tell me whether the trash goes out.",
            "Every Friday, tell me if the trash goes out today.",
            "Every day at noon, tell me whether lunch is ready.",
            "Every day at noon, tell me if lunch is served.",
            "Every day at noon, tell me if it is noon.",
            "Every day at noon, tell me if it's lunch.",
            "Every night at ten, tell me if it is time for bed.",
            "Every night at ten, tell me if it is bedtime.",
            "Every night at ten, tell me whether it's bedtime.",
            "Every morning, tell me whether it is time for school.",
            "Every morning, tell me whether it is school time.",
            "Every morning, tell me which pills are due.",
            "Every morning, tell me which pills are due today.",
            "Every morning, tell me which pills go with breakfast.",
            "Every morning, tell me which pills are for today.",
            "Every morning, tell me if it's time for my pills.",
            "Every morning, tell me which pills shouldn't be missed.",
            "Every morning, tell me which pills can't be skipped.",
            "Every morning, tell me which.",
            "Every morning, tell me if.",
            "Every morning, tell me how many.",
            "Every morning, tell me who.",
            // Fetches with no corpus anchor, missed safely.
            "Every hour, tell me whether it rains.",
            "Every day at five, tell me how much Bitcoin moved.",
            "Every hour, tell me if Litecoin drops a lot.",
            // RL HOLD c7736308517: a modal or the person in a clause.
            "Every morning, tell me which pills I should take.",
            "Every day at noon, tell me how much water I should drink.",
            "Every day at noon, tell me how much water I need.",
            "Every morning, tell me whether I should take my pills.",
            "Every morning, tell me who I should call.",
            "Every evening, tell me how many pills I must take.",
            "Every evening, tell me who I can call.",
            "Every evening, tell me how much I should spend.",
            "Every night at ten, tell me which book I should read.",
            "Every night at ten, tell me whether I should sleep.",
            "Every morning, tell me if I took my pills.",
            "Every morning, tell me who I'll see today.",
            // A fetch with the person as the subject, missed safely.
            "At noon every day, tell me how many unread emails I have.",
            // A word before the fetch noun outside the object's words.
            "Every Monday at nine, tell me Anna's in the meeting.",
            "Every morning, tell me Dad's got a meeting.",
            "Every morning, tell me my dad has mail.",
            "Every morning, tell me my wife has mail.",
            "Every morning, tell me my team has meetings.",
            "Every morning, tell me the kids have a meeting.",
            "Every morning, tell me my to do list.",
            // RL HOLDs on #10722: a clause with "to <verb>".
            "Every morning, tell me which pills to take.",
            "Every day at noon, tell me how much water to drink.",
            "Every day at noon, tell me how many glasses of water to drink.",
            "Every morning, tell me whether to take my pills.",
            "Every morning, tell me who to call.",
            "Every morning, tell me any chores to do.",
            "Every morning, tell me which way to walk.",
            // A fetch noun with anything but a fetch's tail after it.
            "Every Monday at nine, tell me my meeting starts at ten.",
            "Every Monday at nine, tell me the meeting starts soon.",
            "Every Monday at nine, tell me the team meeting is at ten.",
            "Every Friday at five, tell me the post goes out.",
            "Every day at five, tell me my mail is here.",
            "Every day at noon, tell me the news is on.",
            "Every day at noon, tell me the news at nine.",
            "Every morning, tell me the schedule is full.",
            "Every Monday at nine, tell me my meeting begins at ten.",
            "Every Monday at nine, tell me my meeting will start soon.",
            "Every Monday at nine, tell me my meeting was moved.",
            "Every Monday at nine, tell me the meeting started.",
            "Every Monday at nine, tell me my meeting at ten.",
            "Every Monday at nine, tell me my appointment at the dentist.",
            "Every Friday at five, tell me the mail went out.",
            "Every Friday at five, tell me the mail leaves today.",
            "Every day at five, tell me my mail arrived.",
            "Every day at five, tell me my mail has come.",
            "Every day at noon, tell me the stock market opens.",
            "Every day at noon, tell me the stock market closed.",
            "Every Monday, tell me Anna's meeting moved.",
            "Every day at noon, tell me the weather was nice yesterday.",
            "Every day at noon, tell me the forecast said rain.",
            "Every day at noon, tell me the price of milk went up.",
            // A fetch left to the model: "of" before a word not of the tail.
            "Every day at five, tell me the price of Bitcoin.",
            // A reminder's word, bare, behind any act.
            "Every morning, read me a reminder for my pills.",
            "Every morning, read a reminder about stretching.",
            "Every morning, read out a reminder for the trash.",
            "Every morning, play a reminder about my pills.",
            "Every morning, show a reminder for my pills.",
            "Every morning, read me my reminder: take pills.",
            "Every night at ten, play a reminder.",
            "Every night at ten, flash a reminder.",
            "Every night at ten, play a reminder chime.",
            "Every night at ten, flash the light as a reminder.",
            // A reminder, an alarm, a time or a greeting after a/an/the.
            "Every night at ten, tell me a reminder to stretch.",
            "Every night at ten, tell me an alarm.",
            "Every night at ten, tell me a time to sleep.",
            "Every night at ten, tell me the time to sleep.",
            "Every day at noon, tell me the time to drink water.",
            "Every day at noon, tell me a good morning.",
            "Every day at noon, tell me a good night.",
            // A pronoun's or an adverb's "'s", not an owner's.
            "Every Monday, tell me there's a meeting.",
            "Every morning at nine, tell me there's a standup meeting.",
            "Every Friday at four, tell me there's mail to post.",
            "Every day at nine, tell me he's in a meeting.",
            "Every morning, tell me let's check email.",
            // A fetch noun said as news.
            "Every day at five, tell me the meeting is over.",
            "Every Friday, tell me the mail goes out today.",
            "Every morning, tell me my email password expires.",
            // The fetch noun past the three words after "my"/"the".
            "Every morning, tell me my very own big weather.",
            // Not a clock time, or a doubt, a question, a second sentence.
            "Every time I sit down, turn the light on.",
            "Every one of these lights, turn them blue.",
            "When I sit down in the morning, read my agenda.",
            "Every day at five, don't play a tune.",
            "Every day at five, play a tune?",
            "Every day at five, play a tune. Never mind.",
            "Every day at five play a tune.",
            "Every day at five.",
            "Every one, turn the lights blue.",
            "Every Sunday, at ten am.",
        ] {
            assert!(!asks_standing(said), "{said}");
        }
    }

    /// The phrase trigger ask widens [`make_asked`], and so the force, only
    /// with [`TRIGGER_ENVIRONMENT`] on; a plain make ask is read either way.
    #[test]
    fn a_phrase_trigger_ask_is_forced_only_with_its_switch() {
        let force = force();
        let standing = "When I say urgent, read urgent emails.";
        let make = [Message::user(
            "Lamp, make a skill that checks the processor temperature and sets the light.",
        )];
        set_trigger_here(Some(false));
        assert!(!make_asked(standing));
        assert_eq!(force(&[Message::user(standing)]), None);
        assert!(force(&make).is_some());
        set_trigger_here(Some(true));
        assert!(make_asked(standing));
        assert_eq!(
            force(&[Message::user(standing)]).map(|forced| forced.name),
            Some(crate::made_skill::MAKE)
        );
        assert!(force(&make).is_some());
        for said in [
            "When I say urgent, what happens?",
            "When I say hi, call me boss.",
            "Every morning at 7, wake me up.",
            "Remind me at five to call my sister.",
            "At five, play a tune.",
        ] {
            assert_eq!(force(&[Message::user(said)]), None, "{said}");
        }
        assert_eq!(
            force(&[Message::user(
                "Every Sunday at ten am, hum something cheerful."
            )])
            .map(|forced| forced.name),
            Some(crate::made_skill::MAKE)
        );
        // Off, a standing clock ask is not forced either (#10680).
        set_trigger_here(Some(false));
        let clock = "Every Sunday at ten am, hum something cheerful.";
        assert!(!make_asked(clock));
        assert_eq!(force(&[Message::user(clock)]), None);
        set_trigger_here(None);
    }

    /// The lamp's name heard as another word on a line that names it
    /// (`heard_named`) is read past, as a make ask's is; said to a person,
    /// the line is read as said and not forced.
    #[test]
    fn a_phrase_trigger_past_the_lamps_name_heard_as_another_word_is_read() {
        let misheard = "Hey, Lynn, when I say urgent, read urgent emails.";
        let to_a_person = "Hey, Anna, when I say urgent, read urgent emails.";
        heard_named(misheard, true);
        heard_named(to_a_person, false);
        set_trigger_here(Some(true));
        assert!(standing_asked(misheard));
        assert!(make_asked(misheard));
        assert!(!standing_asked(to_a_person));
        assert!(!make_asked(to_a_person));
        // A standing clock ask past the name too (#10680).
        let clock = "Hey, Lynn, every day at five, play a tune.";
        heard_named(clock, true);
        assert!(standing_asked(clock));
        assert!(make_asked(clock));
        heard_named(clock, false);
        set_trigger_here(None);
        heard_named(misheard, false);
    }

    /// The force names `make_skill` for such a line alone, and never for a
    /// round that ends with a call's result.
    #[test]
    fn the_force_names_make_skill_for_an_ask_and_nothing_else() {
        let force = force();
        let ask = [Message::user(
            "Lamp, make a skill that checks the processor temperature and sets the light.",
        )];
        assert_eq!(
            force(&ask).map(|forced| forced.name),
            Some(crate::made_skill::MAKE)
        );
        assert_eq!(force(&[Message::user("What time is it?")]), None);
        let answered = [
            ask[0].clone(),
            Message::tool("c", "{\"made\":true}".to_owned()),
        ];
        assert_eq!(force(&answered), None);
    }

    /// On the wire: the first round of the played make carries a
    /// `tool_choice` for `make_skill` when it is declared, none without the
    /// force, and none when `make_skill` isn't declared (`LAMP_MAKE_SKILL`
    /// off).
    #[test]
    fn the_played_make_sends_a_tool_choice_for_make_skill_when_declared() {
        use crate::second_provider::net::{Chat, Declare};
        let made: Declare = std::sync::Arc::new(|| {
            let mut tools = crate::remember::tools_with(false);
            tools.push(crate::make_skill_local::tool());
            tools
        });
        let without: Declare = std::sync::Arc::new(|| crate::remember::tools_with(false));
        let forcing = Chat::deepseek("deepseek-chat", "k", made.clone(), false).unwrap();
        forcing.forcing(force());
        let plain = Chat::deepseek("deepseek-chat", "k", made, false).unwrap();
        let undeclared = Chat::deepseek("deepseek-chat", "k", without, false).unwrap();
        undeclared.forcing(force());
        let choice = |chat: &Chat, said: &str| {
            chat.wire(&[Message::system("You are a lamp."), Message::user(said)])
                .2
                .get("tool_choice")
                .cloned()
        };
        let make = Some(
            serde_json::json!({"type": "function", "function": {"name": crate::made_skill::MAKE}}),
        );
        let ask = "Lamp, make a skill that checks the processor temperature and sets the light.";
        assert_eq!(choice(&forcing, ask), make);
        assert_eq!(choice(&plain, ask), None);
        assert_eq!(choice(&undeclared, ask), None);
        assert_eq!(choice(&forcing, "How do I make a skill?"), None);
    }
}
