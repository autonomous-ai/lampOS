//! A line whose words so far end unfinished waits longer before its end
//! (`LAMP_SECOND_UNFINISHED_WAIT=on`, #3026). Off unless set.
//!
//! On the second route a line's end is decided by the coordinator's
//! detector alone, by the sound: the silence window, or the end-of-turn
//! model's verdict (`activity::TurnDetector`). Neither looks at the words.
//! In the owner's test on lamp-4ace on 22 Oct, 19:04–19:08, 5 of 28 lines
//! were cut at a mid-sentence pause ("Lamp, I'm thinking about … going for
//! a run tomorrow morning, is that a good idea?") and the second half was
//! answered alone.
//!
//! With the switch, the second route's worker tells the coordinator, as
//! the words come back from speech to text, whether the words so far end
//! on one of [`UNFINISHED_WORDS`] (`ProviderOutput::WordsEnd`, only when
//! that changes). While they do, an end the detector decides is held for
//! [`WAIT_BLOCKS`] more of quiet at most, in all, a line: speech in that
//! time goes on with the same line, and a person who truly stopped after
//! "um" is answered when it runs out. An end the end-of-turn model already
//! held as incomplete (`model_incomplete`) is not held again. Each held end
//! is told in the journal, counts only: the trailing word's class, how long
//! it waited, and whether more speech came.
//!
//! With `LAMP_SECOND_SAY_TRIGGER_WAIT=on` too (#10046), off unless set, one
//! rule does look at the words before the last: words so far that end on
//! "when", "whenever" or "if", then "I say", then at most
//! [`SAY_PHRASE_MOST`] words ("Hey Lamp, when I say ocean,") are unfinished
//! ([`Trailing::SayTrigger`]): a phrase is being named and what it should do
//! comes next. On 11 Dec 15 of 23 phrase-ask tries (f31-f42) were cut at
//! the comma (kit-10046-report/gap-1211-hermes-rest.md:24), a pause of 0.28
//! to 0.44 s on the say clips measured (s05, s13, f33, w03;
//! gap-1211-jade-art.md:39), and the act was asked alone. A comma with a word
//! after it ends the rule: the act has begun. English words only. A person
//! who did stop there waits the same [`WAIT_BLOCKS`] at most, and so does a
//! short ask with no comma ("When I say night lights off.") or an idiom such
//! as "if I say so myself".
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

/// Only the exact value `on`.
pub const ENVIRONMENT: &str = "LAMP_SECOND_UNFINISHED_WAIT";

/// Whether the switch is on for this process; read once.
pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var(ENVIRONMENT).ok().as_deref() == Some("on"))
}

/// Only the exact value `on`; read by the second worker only with
/// [`ENVIRONMENT`] on, since nothing is told without it.
pub const SAY_TRIGGER_ENVIRONMENT: &str = "LAMP_SECOND_SAY_TRIGGER_WAIT";

/// Whether the say-trigger rule is on for this process; read once.
pub(crate) fn say_trigger_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var(SAY_TRIGGER_ENVIRONMENT).ok().as_deref() == Some("on"))
}

/// The most words after "I say" still read as the phrase being named: the
/// corpus's phrases are 1 or 2 words ("ocean", "movie time"). Fewer than one
/// counts too, for words so far that end on "when I say" itself.
pub const SAY_PHRASE_MOST: usize = 3;

/// The extra quiet an unfinished line waits after its end was due: 1.3 s,
/// in the detector's 10 ms blocks. The first builder's guess for a real
/// mid-sentence pause is 1.2 to 1.5 s (#3026); a pause longer than this
/// still ends the line, so a person who stopped after "um" is answered at
/// most this much later than before. It is the line's, not a pause's: holds
/// on one line add up to no more, and no line's quiet passes the silence
/// window plus this. To be set from lamp-4ace's journal.
pub const WAIT_BLOCKS: u16 = 130;

/// What kind of word the words so far end on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trailing {
    /// A word that needs one after it: "about", "the", "and", "to", "my",
    /// or a Vietnamese one such as "và", "của", "để".
    Joining,
    /// A filler: "um", "uh".
    Filler,
    /// "when I say" and at most [`SAY_PHRASE_MOST`] words
    /// (`LAMP_SECOND_SAY_TRIGGER_WAIT`).
    SayTrigger,
}

impl Trailing {
    /// Its name in the journal.
    pub fn name(self) -> &'static str {
        match self {
            Self::Joining => "joining",
            Self::Filler => "filler",
            Self::SayTrigger => "say_trigger",
        }
    }
}

/// Words that can't end a whole request, lower case, with their class:
/// English, and Vietnamese for a route whose speech to text is set to it.
/// No question words: interim results rarely carry the "?", and "tell me
/// why", "show me how" or "you know what" are whole requests (El on #3045).
/// A rule by the words before one would be one more guess; none is simpler,
/// but for the one behind its own switch ([`names_a_phrase`], #10046).
pub const UNFINISHED_WORDS: &[(&str, Trailing)] = &[
    ("about", Trailing::Joining),
    ("the", Trailing::Joining),
    ("a", Trailing::Joining),
    ("and", Trailing::Joining),
    ("to", Trailing::Joining),
    ("so", Trailing::Joining),
    ("like", Trailing::Joining),
    ("but", Trailing::Joining),
    ("or", Trailing::Joining),
    ("of", Trailing::Joining),
    ("for", Trailing::Joining),
    ("with", Trailing::Joining),
    ("my", Trailing::Joining),
    ("um", Trailing::Filler),
    ("uh", Trailing::Filler),
    ("và", Trailing::Joining),
    ("của", Trailing::Joining),
    ("là", Trailing::Joining),
    ("thì", Trailing::Joining),
    ("mà", Trailing::Joining),
    ("để", Trailing::Joining),
];

/// The class of the last word of `words`, if it is one of
/// [`UNFINISHED_WORDS`]. A word with a question or exclamation mark after
/// it was said as an end ("What?"); commas and dots are only the service's
/// formatting and are ignored. Both sides are compared composed (NFC), so a
/// service's decomposed "và" (a, then the grave accent) is "và". With
/// `LAMP_SECOND_SAY_TRIGGER_WAIT=on`, words ending on a phrase being named
/// are [`Trailing::SayTrigger`] when the last word has no class of its own;
/// the second route's engine holds that switch and asks [`trailing_with`].
pub fn trailing(words: &str) -> Option<Trailing> {
    trailing_with(words, say_trigger_on())
}

/// [`trailing`] with the say-trigger rule given, not read from the
/// environment: the second route's engine holds it.
pub(crate) fn trailing_with(words: &str, say_trigger: bool) -> Option<Trailing> {
    let last = words.split_whitespace().last()?;
    if last.ends_with(['?', '!']) {
        return None;
    }
    class(last).or_else(|| (say_trigger && names_a_phrase(words)).then_some(Trailing::SayTrigger))
}

/// `words` end on "when", "whenever" or "if", "I say", and at most
/// [`SAY_PHRASE_MOST`] words more; any words may come before it. A comma
/// inside those words, with a word after it, means the act has begun
/// ("When I say night, lights off."): that line is whole. English only.
fn names_a_phrase(words: &str) -> bool {
    let said: Vec<&str> = words.split_whitespace().collect();
    let bare: Vec<String> = said.iter().copied().map(bare).collect();
    (0..=SAY_PHRASE_MOST).any(|after| {
        bare.len() >= after + 3 && {
            let at = bare.len() - after - 3;
            let phrase = &said[at + 3..];
            matches!(bare[at].as_str(), "when" | "whenever" | "if")
                && bare[at + 1] == "i"
                && bare[at + 2] == "say"
                && !phrase
                    .split_last()
                    .is_some_and(|(_, before)| before.iter().any(|word| word.ends_with(',')))
        }
    })
}

/// `word` composed, lower case, any punctuation around it aside.
fn bare(word: &str) -> String {
    // Composed before the trim: a decomposed accent is not alphanumeric.
    let word: String = word.nfc().collect();
    word.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

/// The class of `word`, any punctuation around it aside.
fn class(word: &str) -> Option<Trailing> {
    let word = bare(word);
    UNFINISHED_WORDS
        .iter()
        .find(|(unfinished, _)| unfinished.nfc().eq(word.chars()))
        .map(|(_, class)| *class)
}

/// `words` without its fillers ([`Trailing::Filler`]), each with its
/// punctuation: the service's fillers are asked for only so that
/// [`trailing`] sees them (#3126), and nothing else reads a line with
/// them. A "." "?" or "!" that ended the words on a filler goes to the
/// word before it, for a comma there ("eggs, um." is "eggs.").
pub fn without_fillers(words: &str) -> String {
    let mut kept: Vec<String> = Vec::new();
    for word in words.split_whitespace() {
        if class(word) != Some(Trailing::Filler) {
            kept.push(word.to_owned());
            continue;
        }
        let mark = word.chars().last().filter(|c| matches!(c, '.' | '?' | '!'));
        if let (Some(mark), Some(last)) = (mark, kept.last_mut()) {
            let bare = last.trim_end_matches(',').len();
            last.truncate(bare);
            if !last.ends_with(['.', '?', '!']) {
                last.push(mark);
            }
        }
    }
    let mut words = kept.join(" ");
    if words.ends_with(',') {
        words.pop();
    }
    words
}

/// One held end, for the journal: counts only, never the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waited {
    pub class: Trailing,
    /// Quiet waited past the end that was due, in ms.
    pub waited_ms: u64,
    /// Speech came before the wait ran out: the line went on.
    pub went_on: bool,
}

impl Waited {
    /// The journal's line for `request`.
    pub fn told(&self, request: Option<u64>) -> String {
        let request = request.map_or("none".to_owned(), |request| request.to_string());
        format!(
            "lamp-voice: request {request}: unfinished words ({}) held its end {} ms, more speech came: {}",
            self.class.name(),
            self.waited_ms,
            if self.went_on { "yes" } else { "no" }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_word_is_classed() {
        assert_eq!(
            trailing("Lamp, I'm thinking about"),
            Some(Trailing::Joining)
        );
        assert_eq!(
            trailing("Lamp, I'm thinking about..."),
            Some(Trailing::Joining)
        );
        assert_eq!(trailing("Can you tell me, um,"), Some(Trailing::Filler));
        assert_eq!(
            trailing("Cho tôi biết thời tiết của"),
            Some(Trailing::Joining)
        );
    }

    #[test]
    fn a_decomposed_word_is_its_composed_one() {
        // "và" as "a" and U+0300, the combining grave accent.
        assert_eq!(trailing("Bật đèn va\u{300}"), Some(Trailing::Joining));
        assert_eq!(trailing("Bật đèn v\u{e0}"), Some(Trailing::Joining));
    }

    #[test]
    fn a_question_word_last_is_a_whole_request() {
        assert_eq!(trailing("tell me why"), None);
        assert_eq!(trailing("show me how"), None);
        assert_eq!(trailing("you know what"), None);
    }

    #[test]
    fn a_finished_line_has_no_class() {
        assert_eq!(trailing("What's the weather in Hanoi?"), None);
        assert_eq!(trailing("Turn on the light"), None);
        assert_eq!(trailing("What?"), None);
        assert_eq!(trailing(""), None);
        // "a" only as a word of its own.
        assert_eq!(trailing("Play some salsa"), None);
    }

    /// #3126: a filler goes, any case, with its punctuation; a mark that
    /// ended the words stays at their end; a word that only begins with
    /// one stays.
    #[test]
    fn fillers_are_taken_out_of_the_words() {
        assert_eq!(
            without_fillers("I need eggs, um, and some bread."),
            "I need eggs, and some bread."
        );
        assert_eq!(without_fillers("I need eggs, um"), "I need eggs");
        assert_eq!(without_fillers("I need eggs, Uh."), "I need eggs.");
        assert_eq!(without_fillers("Um, what time is it?"), "what time is it?");
        assert_eq!(without_fillers("uh-huh, umbrella"), "uh-huh, umbrella");
        assert_eq!(without_fillers("um"), "");
    }

    /// #10046: the first halves of the corpus's "When I say X, <act>" asks
    /// (f31-f42, s02 s05 s08 s11 s13, o01 o03 o05 o06 o08 o10, w03), as cut
    /// at the comma, are unfinished with the switch, and only with it.
    #[test]
    fn words_naming_a_phrase_are_unfinished_with_the_switch() {
        for phrase in [
            "movie time",
            "focus mode",
            "lights out",
            "party",
            "reading time",
            "calm down",
            "sunrise",
            "red alert",
            "tea break",
            "study hour",
            "ocean",
            "candle",
            "inbox check",
            "mail count",
            "any mail",
            "mail digest",
            "urgent",
            "space news",
            "rate check",
            "quake",
            "top song",
            "gas",
            "trending",
        ] {
            for words in [
                format!("When I say {phrase},"),
                format!("When I say {phrase}"),
                format!("When I say {phrase}."),
                format!("Hey Lamp, when I say {phrase},"),
            ] {
                assert_eq!(
                    trailing_with(&words, true),
                    Some(Trailing::SayTrigger),
                    "{words}"
                );
                assert_eq!(trailing_with(&words, false), None, "{words}");
            }
        }
        for words in [
            "When I say",
            "Whenever I say good night,",
            "If I say lights off now,",
            "Make a skill: when I say desk check",
            // A short ask with no comma can't be told from a phrase still
            // being named: held, at most the bound (the rule's cost).
            "When I say ocean turn blue.",
            "If I say stop stop.",
            "When I say night lights off.",
        ] {
            assert_eq!(
                trailing_with(words, true),
                Some(Trailing::SayTrigger),
                "{words}"
            );
        }
    }

    /// Whole lines and other sentences with "say" are not held by it: a
    /// comma with a word after it within 3 words of "I say" (the act has
    /// begun), more than 3 words after it, no "when I say", or a last "?".
    #[test]
    fn a_whole_line_with_say_is_finished() {
        for words in [
            "When I say ocean, turn the light blue.",
            "When I say candle, flicker the light orange.",
            "When I say ocean, turn blue.",
            "If I say stop, stop.",
            "When I say night, lights off.",
            "I say hello to you",
            "Say hello",
            "when I say hello to my mom and dad",
            "When you say ocean,",
            "When I said ocean,",
            "When I say ocean?",
        ] {
            assert_eq!(trailing_with(words, true), None, "{words}");
        }
        // A last word with a class of its own keeps it: "so" was joining
        // before this rule, with or without it.
        assert_eq!(
            trailing_with("when I say so.", true),
            Some(Trailing::Joining)
        );
        assert_eq!(
            trailing_with("when I say so.", false),
            Some(Trailing::Joining)
        );
    }

    /// The class as the worker and the journal write it.
    #[test]
    fn the_say_trigger_class_is_named_say_trigger() {
        assert_eq!(
            serde_json::to_string(&Trailing::SayTrigger).unwrap(),
            "\"say_trigger\""
        );
        assert_eq!(Trailing::SayTrigger.name(), "say_trigger");
    }

    #[test]
    fn the_journal_line_has_counts_only() {
        let told = Waited {
            class: Trailing::Filler,
            waited_ms: 1_300,
            went_on: false,
        }
        .told(Some(7));
        assert_eq!(
            told,
            "lamp-voice: request 7: unfinished words (filler) held its end 1300 ms, more speech came: no"
        );
    }
}
