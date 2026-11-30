//! A capture stall after a cut keeps the voice running (#9069).
//!
//! On lamp-06c1 (30 Nov 11:55) a 250 ms stall of the capture worker came
//! right after a held turn's cut: the speaker re-primed its clock on the
//! fresh authority, capture was held up and could not answer, and 100 ms
//! later the speaker ended on `BarrierTimeout`, the voice with it, and the
//! restart guard muted the next start. On lamp-c0a4 (the same day 11:50) a
//! frame came with its sequence one past the next, inside one microphone
//! epoch, after the reopen hold (#7224) dropped a block it read before the
//! clock started: no gap was declared, so the turn detector ended the voice
//! on `capture discontinuity`.
//!
//! With `LAMP_VOICE_STALL_KEEPS_VOICE=on` (dark, in no product unit):
//! - the speaker whose later epoch's prime is not answered within its
//!   barrier primes once more on the next epoch instead of faulting; a
//!   second miss before a clock has started faults as before
//!   ([`REPRIMES`]). Capture, held up past the first prime, still takes it
//!   so the epochs chain, but does not answer it: only the newer prime is
//!   answered, inside its own barrier.
//! - a frame that breaks the turn detector's continuity (a sequence not one
//!   past the last, or more than 50 ms after it) with no gap declared is a
//!   gap's end, its skipped blocks counted as the gap's dropped frames, not
//!   an error. A frame read before the last stays the detector's error.
//! - capture tells the coordinator how many blocks its reopen hold dropped
//!   before each frame it sends (`MicrophoneFrame::held_back`), so the gap is
//!   declared, not inferred.
//!
//! Off, exactly as before. The privacy fail-closed and the restart guard are
//! not touched either way.

/// The switch, read by the voice and passed to its capture and speaker
/// workers.
pub const ENVIRONMENT: &str = "LAMP_VOICE_STALL_KEEPS_VOICE";

/// How many times the speaker primes again after a missed barrier before a
/// clock has started: once. A second miss is the old fault.
pub const REPRIMES: u32 = 1;

/// On only for exactly `on`.
pub fn switched_on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The switch as this process's environment sets it.
pub fn from_environment() -> bool {
    switched_on(std::env::var(ENVIRONMENT).ok().as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_is_on_only_when_it_says_on() {
        assert!(switched_on(Some("on")));
        for value in [
            None,
            Some(""),
            Some("off"),
            Some("1"),
            Some("ON"),
            Some("on "),
        ] {
            assert!(!switched_on(value), "{value:?}");
        }
    }
}
