//! Word counts and stop-phrase classification for voice requests.
/// Sounds that do not count as words in a request.
pub const FILLERS: &[&str] = &[
    "um", "uh", "er", "erm", "eh", "hm", "hmm", "mm", "mhm", "mmm", "ah", "oh", "huh",
];

/// Acknowledgements alone do not count as a new question.
/// "Wait" and "stop" alone are a stop ([`only_a_stop`]).
pub const ACKNOWLEDGEMENTS: &[&str] = &[
    "okay", "ok", "yeah", "yes", "yep", "yup", "right", "alright", "sure",
];

/// Whether `word`, one of `crate::not_speech::plain_words`'s, asks nothing:
/// a filler, an acknowledgement, a hum of only m and h ("hmmm"; "mm-hm"
/// comes split in two), or a laugh of only h, a and e ("haha", "heh").
fn asks_nothing(word: &str) -> bool {
    FILLERS.contains(&word)
        || ACKNOWLEDGEMENTS.contains(&word)
        || word.chars().all(|c| c == 'm' || c == 'h')
        || (word.contains('h') && word.chars().all(|c| matches!(c, 'h' | 'a' | 'e')))
}

/// Unspaced Japanese or Chinese counts one word for each this many of its
/// characters (#4866). Ordinary speech is about 5 to 6 written characters a
/// second in Japanese (kana are morae, a kanji one to two) and 4 to 5 in
/// Chinese (a character a syllable), against 2 to 3 English words, so 2
/// characters a word puts both at about 2 to 3 words a second, as English is.
/// Characters, not morae: a kanji's reading is not known from the text.
const CJK_CHARS_A_WORD: usize = 2;

/// Whether `c` is Han, Hiragana or Katakana, written without spaces.
/// Hangul is not: Korean is spaced, and counted by its spaces.
fn unspaced(c: char) -> bool {
    matches!(c,
        '\u{3040}'..='\u{30FF}' // Hiragana, Katakana and the long-vowel mark
        | '\u{31F0}'..='\u{31FF}' // Katakana extensions
        | '\u{3400}'..='\u{4DBF}' // Han extension A
        | '\u{4E00}'..='\u{9FFF}' // Han
        | '\u{F900}'..='\u{FAFF}' // Han compatibility
        | '\u{FF66}'..='\u{FF9F}' // half-width Katakana
        | '\u{20000}'..='\u{3134F}') // Han extensions B to G
}

/// How many words of `text` ask something: its words past those that ask
/// nothing (fillers, acknowledgements, hums and laughs). A run of unspaced
/// Japanese or Chinese counts one for each [`CJK_CHARS_A_WORD`] characters,
/// rounded up, and any other letters in the same word one more; text with
/// none is counted by its spaces exactly as before.
pub fn words_in(text: &str) -> usize {
    crate::not_speech::plain_words(text)
        .iter()
        .filter(|word| !asks_nothing(word))
        .map(|word| {
            let cjk = word.chars().filter(|&c| unspaced(c)).count();
            let other = word.chars().count() > cjk;
            usize::from(other) + cjk.div_ceil(CJK_CHARS_A_WORD)
        })
        .sum()
}

/// Words said with a stop that ask nothing more: the lamp's name (and its
/// mishearing "lamb"), a greeting, a short time and words that fill.
/// "Stop it, please.", "Lamp, stop now.", "Hold on a second, Lamp.", "Wait
/// a sec.", "Okay, that is enough.", "Stop telling the story." "No" is not
/// among them: it asks (see [`ACKNOWLEDGEMENTS`]). "A" goes with a stop
/// only before a short time ([`SHORT_TIMES`]).
const WITH_A_STOP: &[&str] = &[
    "it", "please", "now", "lamp", "lamb", "hey", "hi", "talking", "telling", "story", "the",
    "that", "that's", "is", "just", "sec", "second", "moment", "minute",
];

/// A short time asked for with a stop: "Wait a sec.", "Hold on a second."
const SHORT_TIMES: &[&str] = &["sec", "second", "moment", "minute"];

/// Words that open a question: after a stop word they ask, so "Wait, is
/// that it" is no bare stop even when the transcript has no "?" (#7613,
/// the reviewer's HOLD).
const QUESTION_WORDS: &[&str] = &[
    "is", "are", "what", "where", "who", "when", "why", "how", "which", "can", "could", "do",
    "does", "did", "will", "would", "should",
];

/// Whether `text` only tells the lamp to stop (the reviewer's P3 on #1277):
/// a stop phrase by the stop words' own list
/// ([`crate::stop_words::stop_phrase`]), and every other word one that asks
/// nothing, a stop word, or one that only goes with a stop
/// ([`WITH_A_STOP`]). "Stop.", "Okay, stop it, please." and "Hold on." do.
/// A line that ends in "?", or has a question word ([`QUESTION_WORDS`])
/// after its first stop word, asks: "Wait, is there a story?" and "Hold
/// on, is that it" are no bare stop, "Okay, that is enough." is (#7613).
/// "Wait, what about tomorrow?" asks something more and takes the turn as
/// before, and "Don't stop." is no stop. In the loop a stop with the
/// lamp's name, or one still going at its 1 s mark, is decided by `on`
/// before its words come, and takes the turn as before (the seventh's P3
/// on #1352). It alone decides a bare stop: the second route's cut-in note
/// reads it too ([`crate::stop_words::a_stop_and_more`], #7285).
pub fn only_a_stop(text: &str) -> bool {
    if !crate::stop_words::stop_phrase(text) || text.trim_end().ends_with(['?', '？']) {
        return false;
    }
    let words = crate::not_speech::plain_words(text);
    let first_stop = words
        .iter()
        .position(|word| crate::stop_words::stop_word(word))
        .unwrap_or(words.len());
    if words[first_stop..]
        .iter()
        .any(|word| QUESTION_WORDS.contains(&word.as_str()))
    {
        return false;
    }
    words.iter().enumerate().all(|(at, word)| {
        asks_nothing(word)
            || crate::stop_words::stop_word(word)
            || WITH_A_STOP.contains(&word.as_str())
            || (word == "a"
                && words
                    .get(at + 1)
                    .is_some_and(|next| SHORT_TIMES.contains(&next.as_str())))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The reviewer's P3 on #1277: words that only tell the lamp to stop,
    /// by the stop words' own list, stop it, ended or not, before `on`
    /// would decide or after. A stop with something more asked takes the
    /// turn as before, and "Don't stop." is no stop.
    #[test]
    fn words_that_only_say_stop_stop_and_more_take_the_turn() {
        for said in [
            "Stop.",
            "Stop!",
            "Okay, stop it, please.",
            "Lamp, stop now.",
            "Hold on.",
            "Wait.",
            "Uh, enough.",
            "Hush, hush.",
            "Hold on a second, Lamp.",
            "Wait a sec.",
            "Okay, that is enough.",
        ] {
            assert!(only_a_stop(said), "{said:?}");
        }
        // Questions after a stop take the turn (#7613, the reviewer's HOLD),
        // with or without their "?".
        for said in [
            "Wait, is there a story?",
            "Wait, is that the one?",
            "Hold on, is that it?",
            "Wait, is it now?",
            "Wait, is there one?",
            "Hold on, is that it",
            "Wait a second?",
        ] {
            assert!(!only_a_stop(said), "{said:?}");
        }
        for said in [
            "Don't stop.",
            "Wait, what about tomorrow?",
            "Stop, what's the weather?",
            "No.",
            "Okay.",
            "",
        ] {
            assert!(!only_a_stop(said), "{said:?}");
        }
    }
}
