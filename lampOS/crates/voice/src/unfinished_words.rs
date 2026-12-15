//! A line whose words so far end unfinished waits longer before its end
//! (#3026), always.
//!
//! On the second route a line's end is decided by the coordinator's
//! detector alone, by the sound: the silence window, or the end-of-turn
//! model's verdict (`activity::TurnDetector`). Neither looks at the words.
//! In the owner's test on lamp-4ace on 22 Oct, 19:04–19:08, 5 of 28 lines
//! were cut at a mid-sentence pause ("Lamp, I'm thinking about … going for
//! a run tomorrow morning, is that a good idea?") and the second half was
//! answered alone.
//!
//! The second route's worker tells the coordinator, as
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
//! Two rules look at more than the last word: this one ([`names_a_phrase`])
//! and the clock opener below ([`only_a_clock`], #10680). The first
//! (#10046, no switch of its
//! own, the product owner's yes on #9961): the line's words so far, all its
//! segments, that open it with "when", "whenever" or "if", then "I say",
//! then at most [`SAY_PHRASE_MOST`] words, with only a greeting, the lamp's
//! name or a filler before them ("Hey Lamp, when I say ocean,"), are
//! unfinished ([`Trailing::SayTrigger`]): a phrase is being named and what it
//! should do comes next. A line that says the act first ("Flash the light
//! when I say party.") is whole, and so is one with a comma (or ";", ":",
//! "!", "?") inside the phrase's words and a word after it ("When I say
//! night, lights off."). English words only. On 11 Dec 15 of 23 phrase-ask
//! tries (f31-f42) were cut at the comma
//! (kit-10046-report/gap-1211-hermes-rest.md:24), a pause of 0.28 to 0.44 s
//! on the say clips measured (s05, s13, f33, w03; gap-1211-jade-art.md:39),
//! and the act was asked alone. A person who did stop there waits the same
//! [`WAIT_BLOCKS`] at most, and so does a short ask with none of those
//! marks ("When I say night lights off.").
//!
//! A line opened by a clock is unfinished the same way (#10680, no switch
//! of its own, the fix is the product's): words so far that, past a
//! greeting, the lamp's name or a filler, are only a clock phrase opened by
//! "every", "everyday", "each", "at", "daily", "weekday" or a plural day
//! ("Every morning at eight,", "At noon each day,", "Sundays at six pm,")
//! are [`Trailing::ClockOpener`]: when comes first and what comes next. The
//! first word that is not a clock word ("read") makes the line whole.
//! English words only. On 14 Dec s01 and s06 (Hermes, Finn) were cut at
//! the comma, a pause of 0.30 and 0.34 s on their clips
//! (kit-10046-report/gap-1214-hermes-gmail.md:36), and the act was asked
//! alone with no make (try-2-s01, try-7-s06). Over all Gmail runs 11-14
//! Dec, both arms (base and art), Jade and Finn, they split 7 of 11 (s01)
//! and 4 of 6 (s06) tries; the art arm alone 2 of 4 and 2 of 3
//! (kit-10046c-jade/out-*-121[134]-*, gap-1214-hermes-gmail.md:66). That the
//! 1.3 s bound covers this pause is not measured on a lamp, and the clips
//! are a TTS voice (ElevenLabs): a person's pause may differ. The 1.06 to
//! 1.33 s gap mark on those splits is the worker's clock, not the pause.
//! Its cost: a person who did stop there ("At noon.", or "At eight." said
//! in answer to the lamp's question) is answered at most [`WAIT_BLOCKS`]
//! later, and so is a short answer that only looks like one ("At 50%.",
//! "At $5.", "Each one.").
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

/// The name the switch had, now always on. Kept only because the worker's
/// journal line and its pass list (`second_provider/worker.rs`,
/// `process.rs`) still name it; nothing reads it.
pub const ENVIRONMENT: &str = "LAMP_SECOND_UNFINISHED_WAIT";

/// Whether an unfinished line waits longer: always (its switch was removed,
/// on in the product).
pub fn on() -> bool {
    true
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
    /// A line opened by "when I say" and at most [`SAY_PHRASE_MOST`]
    /// words ([`trailing`], #10046).
    SayTrigger,
    /// A line opened by a clock phrase and nothing more yet ([`trailing`],
    /// #10680).
    ClockOpener,
}

impl Trailing {
    /// Its name in the journal.
    pub fn name(self) -> &'static str {
        match self {
            Self::Joining => "joining",
            Self::Filler => "filler",
            Self::SayTrigger => "say_trigger",
            Self::ClockOpener => "clock_opener",
        }
    }
}

/// Words that can't end a whole request, lower case, with their class:
/// English, and Vietnamese for a route whose speech to text is set to it.
/// No question words: interim results rarely carry the "?", and "tell me
/// why", "show me how" or "you know what" are whole requests (El on #3045).
/// A rule by the words before one would be one more guess; none is simpler,
/// but for the one the product owner said yes to ([`names_a_phrase`],
/// #10046) and the clock opener ([`only_a_clock`], #10680).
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
/// it was said as an end ("What?"); commas and dots after the last word
/// are only the service's formatting and are ignored. Both sides are compared composed (NFC), so a
/// service's decomposed "và" (a, then the grave accent) is "và". Words that
/// only name a phrase so far ([`names_a_phrase`]) are
/// [`Trailing::SayTrigger`], and words that are only a clock phrase so far
/// ([`only_a_clock`]) [`Trailing::ClockOpener`], when the last word has no
/// class of its own.
pub fn trailing(words: &str) -> Option<Trailing> {
    let last = words.split_whitespace().last()?;
    if last.ends_with(['?', '!']) {
        return None;
    }
    class(last)
        .or_else(|| names_a_phrase(words).then_some(Trailing::SayTrigger))
        .or_else(|| only_a_clock(words).then_some(Trailing::ClockOpener))
}

/// The words a clock phrase may open with ([`only_a_clock`]).
const CLOCK_OPENS: &[&str] = &[
    "every",
    "everyday",
    "each",
    "at",
    "daily",
    "weekday",
    "weekdays",
    "weekends",
    "mondays",
    "tuesdays",
    "wednesdays",
    "thursdays",
    "fridays",
    "saturdays",
    "sundays",
];

/// The words a clock phrase may go on with, besides [`CLOCK_OPENS`] and
/// numbers ("8", "6:30", "3pm").
const CLOCK_WORDS: &[&str] = &[
    "the",
    "around",
    "other",
    "on",
    "in",
    "day",
    "days",
    "morning",
    "mornings",
    "afternoon",
    "afternoons",
    "evening",
    "evenings",
    "night",
    "nights",
    "noon",
    "midnight",
    "hour",
    "hours",
    "minute",
    "minutes",
    "week",
    "weekday",
    "weekend",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "am",
    "pm",
    "a.m",
    "p.m",
    "o'clock",
    "oclock",
    "half",
    "past",
    "quarter",
    "oh",
    "and",
    "hundred",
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
];

/// `words` are, past any greeting, the lamp's name or a filler
/// ([`opens_a_call`]), a word of [`CLOCK_OPENS`] and then clock words only
/// ([`CLOCK_WORDS`], numbers, fillers): a clock phrase opens the line and
/// its act has not begun. English only.
fn only_a_clock(words: &str) -> bool {
    let bare: Vec<String> = words.split_whitespace().map(bare).collect();
    let at = bare.iter().take_while(|word| opens_a_call(word)).count();
    let Some((first, rest)) = bare.get(at..).and_then(<[String]>::split_first) else {
        return false;
    };
    CLOCK_OPENS.contains(&first.as_str())
        && rest.iter().all(|word| {
            class(word) == Some(Trailing::Filler)
                || word.split('-').all(|part| {
                    CLOCK_OPENS.contains(&part) || CLOCK_WORDS.contains(&part) || is_a_time(part)
                })
        })
}

/// `words` are, past any greeting, the lamp's name or a filler
/// ([`opens_a_call`]), "when", "whenever" or "if", "I say", and at most
/// [`SAY_PHRASE_MOST`] words more: the clause opens the line and nothing
/// follows it yet. A comma inside those words with a word after it means the
/// act has begun ("When I say night, lights off."): that line is whole. So
/// does a ";", ":", "!" or "?", and any of them inside closing quotes
/// (`When I say "ocean," turn blue.`). A "." does not: the service ends a
/// segment's words with one, and a pause inside the phrase ("When I say
/// movie. time,") is not an act. Fillers among those words are not counted
/// ("When I say, um, ocean,"). English only.
fn names_a_phrase(words: &str) -> bool {
    let said: Vec<&str> = words.split_whitespace().collect();
    let bare: Vec<String> = said.iter().copied().map(bare).collect();
    let at = bare.iter().take_while(|word| opens_a_call(word)).count();
    let Some(phrase) = said.get(at + 3..) else {
        return false;
    };
    let phrase: Vec<&str> = phrase
        .iter()
        .copied()
        .filter(|word| class(word) != Some(Trailing::Filler))
        .collect();
    matches!(bare[at].as_str(), "when" | "whenever" | "if")
        && bare[at + 1] == "i"
        && bare[at + 2] == "say"
        && phrase.len() <= SAY_PHRASE_MOST
        && !phrase
            .split_last()
            .is_some_and(|(_, before)| before.iter().any(|word| begins_the_act(word)))
}

/// Whether `word`, inside the phrase's words, ends on a mark that starts
/// the act: `, ; : ! ?`, closing quotes or brackets aside.
fn begins_the_act(word: &str) -> bool {
    word.trim_end_matches(['"', '\'', '\u{201d}', '\u{2019}', ')', ']'])
        .ends_with([',', ';', ':', '!', '?'])
}

/// Whether `word` (bare) may come before the clause: a greeting a call opens
/// with, the lamp's name or a word written for it, or a filler.
fn opens_a_call(word: &str) -> bool {
    crate::attention::is_greeting(word)
        || crate::attention::written_for_the_name(word)
        || class(word) == Some(Trailing::Filler)
}

/// Whether `word` (bare) is a number the service wrote for a time: "8",
/// "6:30", "3pm".
fn is_a_time(word: &str) -> bool {
    let number = word
        .strip_suffix("am")
        .or_else(|| word.strip_suffix("pm"))
        .unwrap_or(word);
    number.starts_with(|c: char| c.is_ascii_digit())
        && number.chars().all(|c| c.is_ascii_digit() || c == ':')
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

    /// The 23 corpus phrase asks ("When I say X, <act>": f31-f42, s02 s05
    /// s08 s11 s13, o01 o03 o05 o06 o08 o10, w03).
    const CORPUS_PHRASES: [&str; 23] = [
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
    ];

    /// #10046: the first half of each corpus ask, as cut at the comma, is
    /// unfinished, alone or after a greeting or the lamp's name, so its end
    /// waits for the act; the whole ask is finished.
    #[test]
    fn a_line_opened_by_naming_a_phrase_is_unfinished() {
        for phrase in CORPUS_PHRASES {
            for words in [
                format!("When I say {phrase},"),
                format!("When I say {phrase}"),
                format!("When I say {phrase}."),
                format!("Hey Lamp, when I say {phrase},"),
                format!("Lamp, when I say {phrase},"),
                format!("Um, when I say {phrase},"),
            ] {
                assert_eq!(trailing(&words), Some(Trailing::SayTrigger), "{words}");
            }
        }
        for words in [
            "When I say",
            "Hey Lamp, when I say",
            "Whenever I say good night,",
            "If I say lights off now,",
            "When I say, um, ocean,",
            // A short ask with no comma can't be told from a phrase still
            // being named: held, at most the bound (the rule's cost).
            "When I say ocean turn blue.",
            "If I say stop stop.",
            "When I say night lights off.",
            // A stop the service put at a segment's end, inside the phrase.
            "When I say movie. time,",
        ] {
            assert_eq!(trailing(words), Some(Trailing::SayTrigger), "{words}");
        }
    }

    /// The PM's condition on #9961: an ask that says the act first and ends
    /// on the clause is whole and waits no longer.
    #[test]
    fn an_ask_ending_on_the_clause_is_finished() {
        for words in [
            "Flash the light when I say party.",
            "Dim the lights if I say movie time.",
            "Turn the light blue when I say ocean.",
            "Make the light bright white when I say focus mode.",
            "Turn the light off when I say lights out.",
            "Fade the light up slowly when I say sunrise.",
            "Turn the light red whenever I say red alert.",
            "Glow the light green when I say tea break.",
            "Set the light bright when I say study hour.",
            "Flicker the light orange when I say candle.",
            "Hum a soft tune when I say calm down.",
            "Turn the light warm when I say reading time.",
            "Read my new emails when I say inbox check.",
            "Tell me my unread emails when I say mail count.",
            "Read urgent emails if I say urgent.",
            "Tell me the latest launch when I say space news.",
            "Tell me the euro rate when I say rate check.",
            "Name Billboard's top hit when I say top song.",
            "Tell me US gas prices whenever I say gas.",
            "Hey Lamp, name the top GitHub repo when I say trending.",
        ] {
            assert_eq!(trailing(words), None, "{words}");
            // Its words so far, before the final stop, too.
            assert_eq!(trailing(words.trim_end_matches('.')), None, "{words}");
        }
    }

    /// Whole lines and other sentences with "say" are not held by it: the
    /// act said after the phrase (a comma, ";", ":", "!" or "?", inside
    /// quotes too, with a word after it, or more than 3 words), anything but
    /// a greeting, the name or a filler before "when", no "when I say", or a
    /// last "?".
    #[test]
    fn a_whole_line_with_say_is_finished() {
        for phrase in CORPUS_PHRASES {
            let words = format!("When I say {phrase}, turn the light blue.");
            assert_eq!(trailing(&words), None, "{words}");
        }
        for words in [
            "When I say ocean, turn blue.",
            "If I say stop, stop.",
            "When I say night, lights off.",
            "When I say \"ocean,\" turn blue.",
            "When I say ocean; turn blue.",
            "When I say ocean: turn blue.",
            "When I say ocean! Turn blue.",
            "Make a skill: when I say desk check",
            "I laugh when I say hello",
            "So when I say ocean,",
            "I say hello to you",
            "Say hello",
            "when I say hello to my mom and dad",
            "When you say ocean,",
            "When I said ocean,",
            "When I say ocean?",
            "Hey Lamp",
        ] {
            assert_eq!(trailing(words), None, "{words}");
        }
        // A last word with a class of its own keeps it: "so" was joining
        // before this rule.
        assert_eq!(trailing("when I say so."), Some(Trailing::Joining));
    }

    /// #10680: the first half of each corpus clock ask (s01 s03 s06 s07
    /// s09 s12 s14 s16 s19 s21 s23 s26 s27 s29 s32 s34 s36 s38, f19-f30,
    /// o02 o04 o07 o09, w02), as cut at the comma and listed below as said,
    /// is unfinished, alone or
    /// after a greeting, the lamp's name or a filler, and so are the words
    /// so far before it is whole ("Every", "Every morning at"), so its end
    /// waits for the act. On 14 Dec s01 and s06 were cut there and the act
    /// was answered alone (try-2-s01, try-7-s06: `forced=none`, no make).
    #[test]
    fn a_line_opened_by_a_clock_is_unfinished() {
        for opener in [
            "Every morning at eight,",
            "Every hour,",
            "At six every evening,",
            "At nine each weekday,",
            "At noon,",
            "Every night at nine,",
            "At eight each evening,",
            "Every weekday at nine,",
            "At one pm,",
            "Sundays at six pm,",
            "Every morning at eight thirty,",
            "Weekdays at five,",
            "At seven pm,",
            "Every day at ten,",
            "Every night at ten,",
            "Every weekday at six pm,",
            "At noon each day,",
            "Every day at three pm,",
            "At eleven every night,",
            "Every Sunday at ten am,",
            "At half past five every day,",
            "Every night at midnight,",
            "At seven thirty each evening,",
            "Every morning at seven,",
            "Every morning at nine,",
            "Every day at eight,",
            "Every day at nine,",
            "At six pm,",
            "At nine every night,",
            // Not in the corpus: one word for "every day", a singular
            // weekday opener, and "around".
            "Everyday at eight,",
            "Weekday mornings at seven,",
            "Every morning around eight,",
            // As the service may write the time.
            "Every morning at 8,",
            "Every Sunday at 10 a.m.,",
            "At 6:30 p.m. every day,",
            "Every day at 3pm,",
            "At seven o'clock,",
            "Every day at five forty-five,",
            // Teen minutes and hours, and days joined by "and".
            "Every day at seven nineteen,",
            "At thirteen hundred,",
            "Every thirteen minutes,",
            "Every Monday and Wednesday at nine,",
            "Mondays and Thursdays at nine,",
            // Openers and words no other case uses.
            "Each Monday at nine,",
            "Daily at eight,",
            "Weekends at ten,",
            "Every other day at two,",
            "Every afternoon at four,",
            "Every evening on the hour,",
            "Every quarter past twelve,",
            "Every day at eight oh five,",
            "Every day at 8am,",
            // Words so far, before the clock phrase is whole.
            "Every",
            "Every morning at",
            "At",
        ] {
            for words in [
                opener.to_owned(),
                format!("Hey Lamp, {}", opener.to_lowercase()),
                format!("Lamp, {}", opener.to_lowercase()),
                format!("Um, {}", opener.to_lowercase()),
            ] {
                assert_eq!(
                    trailing(&words).map(Trailing::name),
                    Some("clock_opener"),
                    "{words}"
                );
            }
        }
    }

    /// A clock ask whose act has begun is whole, and so is a line where a
    /// clock word comes after anything but a greeting, the name or a
    /// filler, or a clock phrase asked as a question.
    #[test]
    fn a_clock_ask_with_its_act_is_finished() {
        for words in [
            "Every morning at eight, read me my new emails.",
            "Every hour, tell me if Anna emailed me.",
            "Every Sunday at ten am, hum something cheerful.",
            "At noon, tell me how many emails came this morning.",
            "Every morning at eight, read",
            "Every hour tell me",
            "Remind me every morning at eight",
            "Turn the light off at ten pm",
            "What's on at noon",
            "At noon?",
            "Every day?",
            "Everyone,",
            "Good morning",
            "Morning,",
        ] {
            assert_ne!(
                trailing(words).map(Trailing::name),
                Some("clock_opener"),
                "{words}"
            );
        }
        // "and" before an act is whole, like any other act word.
        assert_eq!(
            trailing("Every Monday and Wednesday at nine, read my inbox."),
            None
        );
        // The documented cost: a clock-only answer is held.
        assert_eq!(
            trailing("At eight.").map(Trailing::name),
            Some("clock_opener")
        );
        // A last word with a class of its own keeps it.
        assert_eq!(
            trailing("Every morning at eight and"),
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
        assert_eq!(
            serde_json::to_string(&Trailing::ClockOpener).unwrap(),
            "\"clock_opener\""
        );
        assert_eq!(Trailing::ClockOpener.name(), "clock_opener");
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
