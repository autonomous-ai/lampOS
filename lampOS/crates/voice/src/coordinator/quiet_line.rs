//! `LAMP_SIMPLE_CALL` (#8875): a person's line the voice detector opened is
//! shown on the ring and said on `voice/state` only once the one rule could
//! take it as the lamp's.
//!
//! The detector opens a turn on any sound over its floor, room noise too,
//! and the one rule's verdict (`Heeding::simple_verdict`) comes only after
//! the line's words are in. Until then the turn was told to every reader of
//! `voice/state` as listening, then thinking: 12 empty turns in 25 minutes
//! on lamp-75c9 with nobody talking, and the ring lit for each. So the
//! turn's phase is held off the ring and `voice/state` until one of the rule's own signs comes: the lamp's name
//! heard beginning (`name/rising`, lamp-name's first sign of every hearing)
//! from [`CALL_CARRIES_US`] before the line to
//! [`crate::attention::HEY_AT_THE_START_US`] into it, the lamp's words ended
//! within [`crate::follows_on::WITHIN_US`] (20 s) of it, a head tap within
//! [`crate::attention::TAPPED_BEFORE_US`] of it, a turn a computer
//! opened, or a call so shown within [`CALL_CARRIES_US`] before it (the
//! rule's `after_the_call`). Words alone are no sign: under the one rule they never make a
//! line the lamp's, so room talk with no call stays resting too. Once
//! shown, it stays shown. No line is answered or held by this: it decides
//! what the ring shows and `voice/state` says (the first builder on #8875,
//! 30 Nov: room noise lights no ring either). Its cost: a call outside the
//! window lights the ring at lamp-name's rising, not at the detector's
//! start (kit-8875 measures it). The body keeps the turn's own phase;
//! Expression acts on `voice/timing`, and its `voice/state` reading only
//! says "legacy voice state differs" while a line is held.

/// [`crate::second_provider::worker::CALL_CARRIES_FOR`], in microseconds:
/// a line begun this soon after a call is the call's.
const CALL_CARRIES_US: u64 = crate::second_provider::worker::CALL_CARRIES_FOR.as_micros() as u64;

/// What the coordinator knows, this tick, of the rule's signs.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Signs {
    /// When the lamp's name was last heard beginning (`name/rising`).
    pub(super) name_began_us: Option<u64>,
    /// When the head was last tapped.
    pub(super) tapped_us: Option<u64>,
}

/// The person's line in hand, and whether it is said on `voice/state`.
#[derive(Default)]
pub(super) struct QuietLine {
    line: Option<Line>,
    /// Most recent playback answering a called line, including carried words.
    last_answer_us: Option<u64>,
    /// When the last call was shown (a name, a tap, a computer's turn): a
    /// line begun within [`CALL_CARRIES_US`] of it is the call's, as the
    /// one rule's `after_the_call` lets it out.
    called_us: Option<u64>,
    /// A held line was just shown ([`Self::shown_late`]).
    shown_late: bool,
}

/// How long a call shown after its line has passed listening says listening
/// first (the first builder on #9042, 30 Nov 11:50: "a call whose rising
/// comes after its turn passed listening says listening once, at the call,
/// so no call is answered unshown"): long enough for the ring's face and
/// `voice/state`'s readers to see it.
pub(super) const LATE_LISTEN_US: u64 = 300_000;

struct Line {
    turn: u64,
    began_us: u64,
    shown: bool,
    held_said: bool,
    /// The worker is using this turn to answer an earlier admitted line.
    carries_answer: bool,
}

impl QuietLine {
    /// A person's line began in `turn` at `began_us`; `opened`, in a turn a
    /// computer opened, which is a call.
    pub(super) fn began(&mut self, turn: u64, began_us: u64, opened: bool) {
        if opened {
            self.called_us = Some(began_us);
        }
        self.line = Some(Line {
            turn,
            began_us,
            shown: opened,
            held_said: false,
            carries_answer: false,
        });
    }

    pub(super) fn carrying_answer(&mut self, request: u64, spoken_by: u64) {
        if let Some(line) = self.line.as_mut()
            && line.turn == request
            && spoken_by < request
        {
            line.carries_answer = true;
        }
    }

    pub(super) fn played(&mut self, turn: u64, at_us: u64, spoken: bool) {
        if self.line.as_ref().is_some_and(|line| {
            line.turn == turn && (line.shown || (line.carries_answer && spoken))
        }) {
            self.last_answer_us = Some(at_us);
        }
    }

    /// Whether the line held so far was shown at the last [`Self::holds`]:
    /// true once.
    pub(super) fn shown_late(&mut self) -> bool {
        std::mem::take(&mut self.shown_late)
    }

    /// Whether `turn`'s phase is held off `voice/state` now: only with
    /// `simple_call`, only for the person's line in hand, until a sign.
    pub(super) fn holds(
        &mut self,
        simple_call: bool,
        turn: Option<u64>,
        signs: Signs,
        now_us: u64,
    ) -> bool {
        let Some(line) = self
            .line
            .as_mut()
            .filter(|line| simple_call && Some(line.turn) == turn)
        else {
            return false;
        };
        let after_the_call = self
            .called_us
            .is_some_and(|at| at.saturating_add(CALL_CARRIES_US) >= line.began_us);
        let called = called(line.began_us, signs);
        if called {
            self.called_us = Some(now_us);
        }
        // A held line doesn't become a follow-up to the answer it carries.
        let follows_answer = !line.carries_answer
            && crate::follows_on::due(true, false, self.last_answer_us, line.began_us);
        if !line.shown && (called || after_the_call || follows_answer) {
            line.shown = true;
            self.shown_late = line.held_said;
            if line.held_said {
                eprintln!(
                    "lamp-voice: request {}: a call came {} ms into the line: said on voice/state (LAMP_SIMPLE_CALL, #8875)",
                    line.turn,
                    now_us.saturating_sub(line.began_us) / 1_000
                );
            }
        }
        if !line.shown && !line.held_said {
            line.held_said = true;
            eprintln!(
                "lamp-voice: request {}: a line with no call yet: not said on voice/state (LAMP_SIMPLE_CALL, #8875)",
                line.turn
            );
        }
        !line.shown
    }
}

/// Whether a call covers a line begun at `began_us`: the name, or a tap
/// just before it. A name heard further into the line than "Hey Lamp" at
/// its start is none, as `Attention::simple_called` judges it.
fn called(began_us: u64, signs: Signs) -> bool {
    signs.name_began_us.is_some_and(|at| {
        at.saturating_add(CALL_CARRIES_US) >= began_us
            && at <= began_us.saturating_add(crate::attention::HEY_AT_THE_START_US)
    }) || signs
        .tapped_us
        .is_some_and(|at| at.saturating_add(crate::attention::TAPPED_BEFORE_US) >= began_us)
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;
    const BEGAN: u64 = 100 * S;

    fn line(opened: bool) -> QuietLine {
        let mut quiet = QuietLine::default();
        quiet.began(7, BEGAN, opened);
        quiet
    }

    #[test]
    fn simple_call_9133_unasked_audio_never_shows_the_next_room_line() {
        let mut quiet = QuietLine::default();
        quiet.played(257, BEGAN, true);
        assert!(quiet.last_answer_us.is_none());
        quiet.began(258, BEGAN + 7 * S, false);
        assert!(quiet.holds(true, Some(258), Signs::default(), BEGAN + 7 * S));
        quiet.carrying_answer(257, 256); // stale request
        quiet.carrying_answer(258, 258); // not an earlier line
        quiet.played(258, BEGAN + 8 * S, true);
        assert!(quiet.last_answer_us.is_none());
        quiet.began(259, BEGAN + 30 * S, true);
        quiet.played(259, BEGAN + 32 * S, true);
        quiet.played(260, BEGAN + 47 * S, true);
        assert_eq!(quiet.last_answer_us, Some(BEGAN + 32 * S));
    }

    #[test]
    fn simple_call_9133_a_slow_computer_answer_carried_into_a_held_turn_shows_the_follow_up() {
        let mut quiet = QuietLine::default();
        quiet.began(1, BEGAN, true);
        quiet.began(2, BEGAN + 16 * S, false);
        assert!(quiet.holds(true, Some(2), Signs::default(), BEGAN + 16 * S));
        // The admitted first request's answer plays under request 2.
        quiet.carrying_answer(2, 1);
        quiet.played(2, BEGAN + 16 * S, false); // wait cue
        assert!(quiet.last_answer_us.is_none());
        quiet.played(2, BEGAN + 17 * S, true);
        assert!(quiet.holds(true, Some(2), Signs::default(), BEGAN + 17 * S));
        quiet.began(3, BEGAN + 18 * S, false);
        assert!(!quiet.holds(true, Some(3), Signs::default(), BEGAN + 18 * S));
        quiet.began(4, BEGAN + 38 * S, false);
        assert!(quiet.holds(true, Some(4), Signs::default(), BEGAN + 38 * S));
    }

    /// Room noise, or talk, with no call and no answer near it: held off
    /// `voice/state` for as long as it lasts (#8875).
    #[test]
    fn a_line_with_no_call_is_not_said() {
        let mut quiet = line(false);
        quiet.last_answer_us = Some(BEGAN - crate::follows_on::WITHIN_US - 1);
        let long_ago = Signs {
            name_began_us: Some(BEGAN - CALL_CARRIES_US - 1),
            tapped_us: Some(BEGAN - crate::attention::TAPPED_BEFORE_US - 1),
        };
        for signs in [Signs::default(), long_ago] {
            assert!(quiet.holds(true, Some(7), signs, BEGAN));
            assert!(quiet.holds(true, Some(7), signs, BEGAN + 5 * S));
        }
    }

    /// "Hey Lamp" heard as the line goes: said from then on, and kept said.
    #[test]
    fn the_name_heard_in_the_line_says_it() {
        let mut quiet = line(false);
        assert!(quiet.holds(true, Some(7), Signs::default(), BEGAN));
        let named = Signs {
            name_began_us: Some(BEGAN + S / 2),
            ..Signs::default()
        };
        assert!(!quiet.holds(true, Some(7), named, BEGAN + S));
        assert!(!quiet.holds(true, Some(7), Signs::default(), BEGAN + 2 * S));
    }

    /// The rule's other signs say a line at once: inside the 20 s after the
    /// lamp's words, 15 s after a call, a head tap, a computer's turn.
    #[test]
    fn the_rules_other_signs_say_the_line_at_once() {
        let mut answered = line(false);
        answered.last_answer_us = Some(BEGAN - crate::follows_on::WITHIN_US);
        assert!(!answered.holds(true, Some(7), Signs::default(), BEGAN));
        let signs = [
            Signs {
                name_began_us: Some(BEGAN - CALL_CARRIES_US),
                ..Signs::default()
            },
            Signs {
                tapped_us: Some(BEGAN - S),
                ..Signs::default()
            },
        ];
        for sign in signs {
            assert!(!line(false).holds(true, Some(7), sign, BEGAN), "{sign:?}");
        }
        assert!(!line(true).holds(true, Some(7), Signs::default(), BEGAN));
    }

    /// A name heard past "Hey Lamp" at the line's start is no call, as the
    /// one rule judges it, and room talk with words but no call stays
    /// resting (Sixth's notes on the draft).
    #[test]
    fn a_name_heard_past_the_lines_start_is_no_sign() {
        let mut quiet = line(false);
        let late = Signs {
            name_began_us: Some(BEGAN + crate::attention::HEY_AT_THE_START_US + 1),
            ..Signs::default()
        };
        assert!(quiet.holds(true, Some(7), late, BEGAN + 4 * S));
        let at_the_start = Signs {
            name_began_us: Some(BEGAN + crate::attention::HEY_AT_THE_START_US),
            ..Signs::default()
        };
        assert!(!line(false).holds(true, Some(7), at_the_start, BEGAN + 3 * S));
    }

    /// The Reviewer-lead's P3 on #9042: a second line within 15 s of a call
    /// shown (a tap, a computer's turn) is the call's, as the rule's
    /// `after_the_call`; one begun later is held again.
    #[test]
    fn a_line_soon_after_a_call_is_said() {
        let mut quiet = QuietLine::default();
        let tapped = Signs {
            tapped_us: Some(BEGAN - S),
            ..Signs::default()
        };
        quiet.began(7, BEGAN, false);
        assert!(!quiet.holds(true, Some(7), tapped, BEGAN));
        quiet.began(8, BEGAN + 10 * S, false);
        assert!(!quiet.holds(true, Some(8), tapped, BEGAN + 10 * S));
        quiet.began(9, BEGAN + 40 * S, false);
        assert!(quiet.holds(true, Some(9), tapped, BEGAN + 40 * S));
        let mut opened = QuietLine::default();
        opened.began(7, BEGAN, true);
        opened.began(8, BEGAN + 14 * S, false);
        assert!(!opened.holds(true, Some(8), Signs::default(), BEGAN + 14 * S));
    }

    /// #9042's ROW (request 1): a held line shown late says so once, and a
    /// line shown at its start, or never held, says nothing.
    #[test]
    fn a_held_line_shown_late_is_told_once() {
        let mut quiet = line(false);
        assert!(quiet.holds(true, Some(7), Signs::default(), BEGAN));
        assert!(!quiet.shown_late());
        let named = Signs {
            name_began_us: Some(BEGAN + S / 2),
            ..Signs::default()
        };
        assert!(!quiet.holds(true, Some(7), named, BEGAN + 2 * S));
        assert!(quiet.shown_late());
        assert!(!quiet.shown_late(), "once");
        let tapped = Signs {
            tapped_us: Some(BEGAN),
            ..Signs::default()
        };
        let mut at_once = line(false);
        assert!(!at_once.holds(true, Some(7), tapped, BEGAN));
        assert!(!at_once.shown_late());
    }

    /// Off, or any turn but the person's line in hand (a written turn, the
    /// lamp's own): nothing held, as before.
    #[test]
    fn off_or_another_turn_holds_nothing() {
        assert!(!line(false).holds(false, Some(7), Signs::default(), BEGAN));
        assert!(!line(false).holds(true, Some(8), Signs::default(), BEGAN));
        assert!(!line(false).holds(true, None, Signs::default(), BEGAN));
        assert!(!QuietLine::default().holds(true, Some(7), Signs::default(), BEGAN));
    }
}
