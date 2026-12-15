//! Admission of a person's line. Both clocks use speech onset so a long
//! question neither loses its window nor renews it by itself.
use crate::attention::{Verdict, explicit_greeting};
use crate::second_provider::{
    SIMPLE_HELD, SIMPLE_NO_WORDS,
    worker::{SIMPLE_AFTER_THE_CALL, SIMPLE_CALLED, SIMPLE_GOING_ON},
};
use std::time::Duration;

pub(crate) const CALL_CARRIES_FOR: Duration = Duration::from_secs(15);

/// A detector-only call supplies no recognized words for admission.
pub(crate) fn judged_words(wordless_call: bool, words: &str) -> &str {
    if wordless_call { "" } else { words }
}

pub(crate) fn admit(
    detector: bool,
    touch: bool,
    words: &str,
    began: u64,
    last_words: Option<u64>,
    last_call: Option<u64>,
) -> Verdict {
    if detector || touch || explicit_greeting(words) {
        return Verdict::Play(SIMPLE_CALLED);
    }
    if !words.chars().any(char::is_alphanumeric) {
        return Verdict::Hold(SIMPLE_NO_WORDS);
    }
    if crate::follows_on::due(true, false, last_words, began) {
        return Verdict::Play(SIMPLE_GOING_ON);
    }
    if last_call.is_some_and(|at| {
        last_words.is_none_or(|end| end < at)
            && began.saturating_sub(at) <= CALL_CARRIES_FOR.as_micros() as u64
    }) {
        return Verdict::Play(SIMPLE_AFTER_THE_CALL);
    }
    Verdict::Hold(SIMPLE_HELD)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_call_or_touch_opens_a_turn_but_room_talk_does_not() {
        for (wake, tap, line) in [
            (true, false, ""),
            (false, true, "Weather?"),
            (false, false, "Hey Lamp, what time is it?"),
        ] {
            assert_eq!(
                admit(wake, tap, line, 1, None, None),
                Verdict::Play(SIMPLE_CALLED)
            );
        }
        assert_eq!(
            admit(false, false, "Look at the lamp.", 1, None, None),
            Verdict::Hold(SIMPLE_HELD)
        );
    }
    #[test]
    fn only_an_answer_renews_the_twenty_seconds() {
        let ask = |t, w, c| admit(false, false, "What about tomorrow?", t, w, c);
        assert_eq!(
            ask(21_000_000, Some(1_000_000), None),
            Verdict::Play(SIMPLE_GOING_ON)
        );
        assert_eq!(
            ask(22_000_000, Some(1_000_000), None),
            Verdict::Hold(SIMPLE_HELD)
        );
        assert_eq!(
            ask(22_000_000, Some(2_000_000), None),
            Verdict::Play(SIMPLE_GOING_ON)
        );
        assert_eq!(
            ask(16_000_000, None, Some(1_000_000)),
            Verdict::Play(SIMPLE_AFTER_THE_CALL)
        );
        assert_eq!(
            ask(16_000_001, None, Some(1_000_000)),
            Verdict::Hold(SIMPLE_HELD)
        );
        assert_eq!(
            admit(false, false, "...", 2, Some(1), None),
            Verdict::Hold(SIMPLE_NO_WORDS)
        );
    }
}
