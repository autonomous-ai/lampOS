//! The look before the words (`LAMP_LOOK_BEFORE_WORDS`): once a spoken
//! turn's answer opens by saying it will look, nothing more the model
//! writes in that round is said or kept before the picture.
//!
//! In the take-a-look run on lamp-6baf (4 Dec 2026), 12 of 76 counted
//! questions were answered "Let me look." and then, in the same round with
//! no `take_a_look` call, a description of a picture the lamp had not taken
//! yet: request 153 said "Let me look." and then read out words that were
//! not on the blank pad in front of it (`calls=none`), and the look its words asked
//! (`coordinator::record_look_intent`) came as request 154 only after those
//! 7.7 s of audio. The words went to the voice sentence by sentence as they
//! came, and nothing held them back.
//!
//! [`LookFirst`] reads the answer's opening by the coordinator's own rule
//! ([`crate::speak_up::look_opening`]): words pass at once while the opening
//! may still be the lamp's "Let me look.", so the first sound is as soon as
//! before; once it is, the phrase passes up to its closing mark and every
//! word after it in the round is held, never said nor kept as the lamp's.
//! The round then ends in the look: by its own call, or, with none, the
//! second route asks the look as the call would (`ask_look`), so that look
//! turn gets the call's head-still note and, with `LAMP_LOOK_TOLD` and
//! `LAMP_LOOK_KEPT_WITH_ASK`, the asking line as a call with no arguments;
//! the still is taken once the lamp has finished saying "Let me look.", as
//! a call's is. A hold is one round's: every round starts watching afresh
//! (a round asked again is never held for an earlier round's words), and
//! once any round has called something the rounds after answer from what it
//! found, never held and never ending in a look (#9612's review). A round
//! that calls other functions after the words lets the hold go. An opening
//! that is not the lamp's words for a look is never held, and nothing
//! changes with the switch off.

use crate::speak_up::{LookOpening, look_opening};

/// The switch: `on`, and nothing else; off unless set.
pub const ENVIRONMENT: &str = "LAMP_LOOK_BEFORE_WORDS";

/// Whether `value` (the switch's) turns it on.
pub fn on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The most of an opening read for the lamp's words for a look, as the
/// coordinator reads it (`record_look_intent`): past it, never a look.
const OPENING_MOST: usize = 64;

/// One spoken turn's answer, read for the lamp's words for a look as it
/// streams ([`Self::piece`]).
#[derive(Debug, Default)]
pub struct LookFirst {
    /// The answer's words so far, while it is not known whether they open
    /// with the lamp's words for a look.
    opening: String,
    state: State,
    /// Characters of the model's words held after the look's, unsaid.
    held: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    /// Not known yet: words pass.
    #[default]
    Watching,
    /// The answer said it will look: words after it are held.
    Said,
    /// Not a look, or let go: words pass.
    Off,
}

impl LookFirst {
    /// A round whose look phrase the lamp has said itself as it was asked
    /// (`LAMP_LOOK_SAYS_AT_ONCE`, [`crate::look_at_once`]): its answer is
    /// held from its first word, as one that opened with the phrase is.
    pub fn said_already() -> Self {
        Self {
            state: State::Said,
            ..Self::default()
        }
    }

    /// What of `piece`, the answer's next words, may be said: all of it
    /// while the opening is not the lamp's words for a look or may still
    /// be; up to the phrase's closing mark in the piece that ends it; none
    /// after it (`None`).
    pub fn piece(&mut self, piece: String) -> Option<String> {
        match self.state {
            State::Off => Some(piece),
            State::Said => {
                self.held += piece.chars().count();
                None
            }
            State::Watching => {
                let before = self.opening.len();
                self.opening.push_str(&piece);
                match look_opening(&self.opening) {
                    LookOpening::Said(end) => {
                        self.state = State::Said;
                        self.opening.clear();
                        // The phrase ended in this piece: its mark is in it.
                        let keep = end.saturating_sub(before).min(piece.len());
                        self.held += piece[keep..].chars().count();
                        Some(piece[..keep].to_owned())
                    }
                    LookOpening::Undecided if self.opening.len() < OPENING_MOST => Some(piece),
                    LookOpening::Undecided | LookOpening::Not => {
                        self.state = State::Off;
                        self.opening.clear();
                        Some(piece)
                    }
                }
            }
        }
    }

    /// Whether the answer said it will look, and words after it are held.
    pub fn said(&self) -> bool {
        self.state == State::Said
    }

    /// Characters of the model's words held after the look's so far.
    pub fn held(&self) -> usize {
        self.held
    }

    /// The hold let go (a round that called other functions): words pass
    /// from now on. Returns the characters it held.
    pub fn let_go(&mut self) -> usize {
        self.state = State::Off;
        std::mem::take(&mut self.held)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a turn's pieces become: the words that pass, joined.
    fn passed(pieces: &[&str]) -> (String, LookFirst) {
        let mut first = LookFirst::default();
        let said = pieces
            .iter()
            .filter_map(|piece| first.piece((*piece).to_owned()))
            .collect();
        (said, first)
    }

    /// `LAMP_LOOK_SAYS_AT_ONCE`: the phrase said as the round was asked, so
    /// nothing the model writes in it passes, and the hold can be let go.
    #[test]
    fn a_round_whose_phrase_was_said_already_holds_from_its_first_word() {
        let mut first = LookFirst::said_already();
        assert!(first.said());
        assert_eq!(first.piece("Let me look.".into()), None);
        assert_eq!(first.piece(" A mug.".into()), None);
        assert_eq!(first.held(), "Let me look. A mug.".chars().count());
        assert_eq!(first.let_go(), "Let me look. A mug.".chars().count());
        assert_eq!(
            first.piece("Found it.".into()).as_deref(),
            Some("Found it.")
        );
    }

    /// Request 153 on lamp-6baf (4 Dec): "Let me look." and then, in the
    /// same round, a description of a picture not yet taken. Only "Let me
    /// look." passes, however the stream cuts it.
    #[test]
    fn after_the_lamps_words_for_a_look_nothing_more_passes() {
        let description = " It says \"Tuesday\" in blue ink across the top of the page, with a small drawing of a teapot underneath.";
        for pieces in [
            vec!["Let me look.", description],
            vec!["Let", " me", " look", ".", " It", " reads", description],
            vec!["Let me lo", "ok. It reads", description],
            vec!["Let me look. It says \"Tuesday\"", description],
        ] {
            let (said, first) = passed(&pieces);
            assert_eq!(said, "Let me look.", "{pieces:?}");
            assert!(first.said());
            assert!(
                first.held() >= description.len(),
                "{pieces:?}: {}",
                first.held()
            );
        }
        let (said, _) = passed(&["Let me take a look — ", "a green teapot."]);
        assert_eq!(said, "Let me take a look —");
    }

    /// An answer that does not open with the lamp's words for a look is
    /// said whole, as without the switch: a reply, a look-up, a guess
    /// before the words.
    #[test]
    fn any_other_opening_passes_whole() {
        for pieces in [
            vec!["It's ten past four.", " Anything else?"],
            vec!["Let me look that up.", " It's sunny in Hanoi."],
            vec!["Let me check.", " Done."],
            vec!["Sure, let me look.", " A dog."],
            vec!["Let me", " see. Four!"],
            vec!["Let me look", " into it. Done."],
        ] {
            let (said, first) = passed(&pieces);
            assert_eq!(said, pieces.concat(), "{pieces:?}");
            assert!(!first.said());
            assert_eq!(first.held(), 0);
        }
    }

    /// Let go, words pass again, and what it held is told once.
    #[test]
    fn let_go_passes_the_words_after_it() {
        let mut first = LookFirst::default();
        assert_eq!(
            first.piece("Let me look.".into()).as_deref(),
            Some("Let me look.")
        );
        assert_eq!(first.piece(" A dog.".into()), None);
        assert_eq!(first.let_go(), 7);
        assert!(!first.said());
        assert_eq!(
            first.piece("It's sunny.".into()).as_deref(),
            Some("It's sunny.")
        );
        assert_eq!(first.held(), 0);
    }

    /// An opening that stays undecided past the coordinator's 64 bytes is
    /// never a look, as there.
    #[test]
    fn a_long_undecided_opening_is_let_go() {
        let mut first = LookFirst::default();
        let long = format!("{}Let me", " ".repeat(OPENING_MOST));
        assert_eq!(first.piece(long.clone()), Some(long));
        assert_eq!(
            first.piece(" look. A dog.".into()).as_deref(),
            Some(" look. A dog.")
        );
        assert!(!first.said());
    }

    #[test]
    fn only_on_turns_it_on() {
        assert!(on(Some("on")));
        for value in [
            None,
            Some(""),
            Some("off"),
            Some("ON"),
            Some("1"),
            Some("on "),
        ] {
            assert!(!on(value), "{value:?}");
        }
    }
}
