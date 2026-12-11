//! The look's holding phrase said as the round is asked
//! (`LAMP_LOOK_SAYS_AT_ONCE`).
//!
//! On lamp-6baf on 11 Dec (01:55, request 14, a forced look) the words were
//! heard, round 1 was asked with `take_a_look` forced
//! (`LAMP_LOOK_ASKED_FORCED`), its first event came 1600 ms later, and only
//! then did the route say its own "Let me look." (1647 ms after the words),
//! whose first audio came 391 ms after that: the first sound was about
//! 4.2 s after the question ended, against the train's bar of 3 s. The
//! force had already decided, when the words were heard, that the round
//! must look; the phrase waited on the model for nothing.
//!
//! With the switch, a spoken line whose round 1 the force makes call
//! `take_a_look` hears the route's holding phrase as that round is asked,
//! from its clip rendered ahead when there is one (`FixedClips`), and the
//! model's call goes on as before: the still, the look turn, its answer.
//! The phrase said at once takes the place of the one after the call, never
//! beside it: the round's own words are held, as `LAMP_LOOK_BEFORE_WORDS`
//! holds a round that opened with the phrase, and a later round's or the
//! look turn's leading look phrase is not said again ([`LookSaid`]). A
//! round that then fails, is not begun in time or calls nothing ends in the
//! look as `LAMP_LOOK_BEFORE_WORDS` ends a "Let me look." with no call: the
//! look is asked as its call would ask it, and the look turn says it could
//! not look rather than nothing. Off, or without `LAMP_LOOK_ASKED_FORCED`,
//! nothing changes.

use crate::speak_up::{LookOpening, look_opening};

/// The switch: `on`, and nothing else; off unless set.
pub const ENVIRONMENT: &str = "LAMP_LOOK_SAYS_AT_ONCE";

/// Whether `value` (the switch's) turns it on.
pub fn on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// Whether the route says the phrase at once: the switch `on`, with the
/// look's force (`forced`, `LAMP_LOOK_ASKED_FORCED`) and the look by call
/// (`by_call`), without which nothing is forced to look.
pub fn wanted(on: bool, forced: bool, by_call: bool) -> bool {
    on && forced && by_call
}

/// The most of an answer's opening held while it may still be the lamp's
/// words for a look, as the coordinator reads them (`record_look_intent`).
const OPENING_MOST: usize = 64;

/// An answer whose look phrase the lamp has said already
/// ([`ENVIRONMENT`]): a leading one of its own ("Let me look.", "Let me
/// take a look —", by [`crate::speak_up::look_opening`]) is not said again.
/// Its opening is held only while it may still be one, never past
/// [`OPENING_MOST`]; what follows the phrase, and any answer that does not
/// open with it, is said as it comes.
#[derive(Debug, Default)]
pub struct LookSaid {
    opening: String,
    decided: bool,
    dropped: bool,
    /// The phrase was dropped and nothing after it said yet: the marks and
    /// spaces that closed it go with it.
    after_phrase: bool,
}

/// What may close the phrase, as [`crate::speak_up::look_opening`] reads it,
/// and the spaces after it: never the first thing said after a dropped one.
fn closing(c: char) -> bool {
    c.is_whitespace() || matches!(c, '.' | '!' | '…' | ',' | ';' | ':' | '—' | '–' | '-')
}

impl LookSaid {
    /// What of `piece`, the answer's next words, may be said: none while its
    /// opening may still be the lamp's words for a look (`None`); the rest
    /// past the phrase and its closing marks once it is one; all that was
    /// held once it is not.
    pub fn piece(&mut self, piece: String) -> Option<String> {
        if self.decided {
            if !self.after_phrase {
                return Some(piece);
            }
            let rest = piece.trim_start_matches(closing);
            if rest.is_empty() {
                return None;
            }
            self.after_phrase = false;
            return Some(rest.to_owned());
        }
        self.opening.push_str(&piece);
        match look_opening(&self.opening) {
            LookOpening::Said(end) => {
                self.decided = true;
                self.dropped = true;
                let rest = self.opening[end..].trim_start_matches(closing).to_owned();
                self.opening.clear();
                self.after_phrase = rest.is_empty();
                (!rest.is_empty()).then_some(rest)
            }
            LookOpening::Undecided if self.opening.len() < OPENING_MOST => None,
            LookOpening::Undecided | LookOpening::Not => {
                self.decided = true;
                Some(std::mem::take(&mut self.opening))
            }
        }
    }

    /// What is still held as the round ends: an opening that is only the
    /// lamp's words for a look, its closing mark not yet written ("Let me
    /// look"), is not said; any other is said whole. Nothing once decided.
    pub fn finish(&mut self) -> String {
        if self.decided || self.opening.is_empty() {
            return String::new();
        }
        self.decided = true;
        let opening = std::mem::take(&mut self.opening);
        let closed = format!("{}.", opening.trim_end());
        match look_opening(&closed) {
            LookOpening::Said(end) if end == closed.len() => {
                self.dropped = true;
                String::new()
            }
            _ => opening,
        }
    }

    /// Whether a leading look phrase was dropped.
    pub fn dropped(&self) -> bool {
        self.dropped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What an answer's pieces become: the words said, joined.
    fn said(pieces: &[&str]) -> (String, LookSaid) {
        let mut look = LookSaid::default();
        let said = pieces
            .iter()
            .filter_map(|piece| look.piece((*piece).to_owned()))
            .collect();
        (said, look)
    }

    #[test]
    fn only_the_exact_on_turns_it_on() {
        assert!(on(Some("on")));
        for value in [
            None,
            Some(""),
            Some("1"),
            Some("ON"),
            Some("true"),
            Some("off"),
        ] {
            assert!(!on(value), "{value:?}");
        }
        assert!(wanted(true, true, true));
        assert!(!wanted(true, false, true), "never without the look's force");
        assert!(!wanted(true, true, false), "never without the look by call");
        assert!(!wanted(false, true, true));
    }

    /// Tonight's "Let me look. Let me look." (the look turn's answer
    /// repeating the phrase): the answer's own is not said again.
    #[test]
    fn a_leading_look_phrase_is_not_said_again() {
        let (words, look) = said(&["Let me look.", " It's a red mug."]);
        assert_eq!(words, "It's a red mug.");
        assert!(look.dropped());
        let (words, _) = said(&["Let", " me", " take a look —", " a dog."]);
        assert_eq!(words, "a dog.");
        let (words, _) = said(&["Let me look", ".", " ", "..", " A key."]);
        assert_eq!(words, "A key.");
        let (words, _) = said(&["Let me have a look... it's a key."]);
        assert_eq!(words, "it's a key.");
        // Only the phrase: nothing is said.
        let (words, look) = said(&["Let me look."]);
        assert_eq!(words, "");
        assert!(look.dropped());
    }

    /// An answer that does not open with the lamp's words for a look is said
    /// whole, what was held first included, and a phrase later in it stands.
    #[test]
    fn any_other_answer_is_said_whole() {
        for pieces in [
            &["It's a red mug."][..],
            &["Let", " me see. A red mug."],
            &["Let me look that up."],
            &["Let's", " see: a mug."],
            &["A mug. ", "Let me look."],
        ] {
            let (words, look) = said(pieces);
            assert_eq!(words, pieces.concat(), "{pieces:?}");
            assert!(!look.dropped(), "{pieces:?}");
        }
    }

    /// The round ends with the opening still held (the independent review's
    /// P3: the round's last words skipped it): a phrase alone is not said,
    /// anything else is, whole; nothing is held twice.
    #[test]
    fn what_is_held_as_the_round_ends_is_said_unless_it_is_the_phrase() {
        let mut look = LookSaid::default();
        assert_eq!(look.piece("Let me".into()), None);
        assert_eq!(look.finish(), "Let me");
        assert!(!look.dropped());
        assert_eq!(look.finish(), "");
        assert_eq!(look.piece(" look.".into()).as_deref(), Some(" look."));
        let mut look = LookSaid::default();
        assert_eq!(look.piece("Let me look".into()), None);
        assert_eq!(look.finish(), "");
        assert!(look.dropped());
        let mut look = LookSaid::default();
        assert_eq!(look.finish(), "", "nothing held, nothing said");
        assert_eq!(
            look.piece("Let me look. A mug.".into()).as_deref(),
            Some("A mug.")
        );
    }

    /// An opening that stays undecided past the coordinator's reach is said.
    #[test]
    fn a_long_undecided_opening_is_let_go() {
        let mut look = LookSaid::default();
        assert_eq!(look.piece("Let me".into()), None);
        let long = " ".repeat(OPENING_MOST);
        let out = look.piece(long.clone()).expect("let go past the bound");
        assert_eq!(out, format!("Let me{long}"));
        assert_eq!(look.piece(" look.".into()).as_deref(), Some(" look."));
    }
}
