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

/// The capture worker's count of the blocks its reopen hold dropped since the last frame it
/// sent, for that frame's `held_back`. Off, always zero.
#[derive(Debug, Default)]
pub struct HeldBack {
    on: bool,
    count: u64,
}

impl HeldBack {
    pub fn new(on: bool) -> Self {
        Self { on, count: 0 }
    }

    /// The hold dropped a block.
    pub fn dropped(&mut self) {
        if self.on {
            self.count = self.count.saturating_add(1);
        }
    }

    /// What the next frame sent says, counted afresh after it.
    pub fn take(&mut self) -> u64 {
        std::mem::take(&mut self.count)
    }
}

/// The dropped frames a gap inferred from a frame's broken continuity adds
/// (#9069): of the `skipped` sequence numbers, those not already counted as
/// delivered and dropped since the last frame kept (`already_counted`), or
/// the blocks capture said it `held_back`, whichever is more; one for a
/// time jump alone, so the gap is declared.
pub fn inferred_drops(skipped: u64, held_back: u64, already_counted: u64) -> u64 {
    let unseen = skipped.saturating_sub(already_counted).max(held_back);
    if unseen == 0 && already_counted == 0 {
        1
    } else {
        unseen
    }
}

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
    fn the_blocks_held_back_are_told_once_with_the_next_frame_and_only_with_the_switch() {
        let mut on = HeldBack::new(true);
        on.dropped();
        on.dropped();
        assert_eq!(on.take(), 2);
        assert_eq!(on.take(), 0);
        let mut off = HeldBack::new(false);
        off.dropped();
        assert_eq!(off.take(), 0);
    }

    /// Reviewer-four's P3 on #9098: sequence 10 kept, 11-15 delivered late
    /// and dropped as stale (five counted), 16 kept: the gap's five, not ten.
    #[test]
    fn stale_deliveries_already_counted_are_not_counted_again_by_the_inferred_gap() {
        let already_counted = 5;
        let skipped = 16 - 10 - 1;
        assert_eq!(
            already_counted + inferred_drops(skipped, 0, already_counted),
            5
        );
        // Some delivered, some never: only the unseen are added.
        assert_eq!(inferred_drops(5, 0, 2), 3);
        // Blocks capture held back are never delivered: counted.
        assert_eq!(inferred_drops(2, 2, 0), 2);
        // A time jump alone, nothing counted yet: one, so the gap is declared.
        assert_eq!(inferred_drops(0, 0, 0), 1);
        // A time jump after counted drops: nothing more.
        assert_eq!(inferred_drops(0, 0, 3), 0);
    }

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
