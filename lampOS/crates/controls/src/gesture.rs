//! Classify already qualified contacts. No device I/O, timers, or action
//! selection. GPIO and strip readers retain their own freshness fences.

use crate::touch::{HEAD_SLEEP_US, HEAD_STROKE_US, PET_ALONE_MIN_US, PRIMARY_HOLD_US};
use lamp_msgs::{HEAD_PET_SWAPS, HEAD_PET_WITHIN_US, SHUTDOWN_HOLD_US};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gesture {
    Tap,
    Stroke,
    Hold,
    LongHold,
}

/// Head and strip contacts must still be stationary at the threshold.
pub(crate) fn still_hold(elapsed: u64, threshold: u64, stationary: bool) -> bool {
    stationary && elapsed >= threshold
}

/// The primary button and a qualified, unmoved base contact share timing.
pub fn released(duration_us: u64) -> Gesture {
    match duration_us {
        SHUTDOWN_HOLD_US.. => Gesture::LongHold,
        PRIMARY_HOLD_US.. => Gesture::Hold,
        _ => Gesture::Tap,
    }
}

/// The recessed button has a dead band between its two deliberate presses.
pub fn reset(duration_us: u64) -> Option<Gesture> {
    use lamp_msgs::ResetPhase;
    match lamp_msgs::reset_phase(duration_us)? {
        ResetPhase::Reset => Some(Gesture::LongHold),
        ResetPhase::Setup => Some(Gesture::Tap),
        ResetPhase::GapFirstHalf | ResetPhase::GapSecondHalf => None,
    }
}

/// Reset only between hands. A slow change of pad is movement even if
/// the three quick changes that make a pet never follow.
#[derive(Default)]
pub(crate) struct Head {
    alone: Option<(u16, u64)>,
    last: Option<u16>,
    pub swaps: u32,
    recent: [u64; HEAD_PET_SWAPS as usize],
    pub petted: Option<u64>,
    pub said: u64,
    pushed: bool,
}

impl Head {
    pub fn observe(&mut self, mask: u16, at: u64, pushed: bool) {
        self.pushed |= pushed;
        if self.pushed || !mask.is_power_of_two() {
            self.alone = None;
            return;
        }
        let since = match self.alone {
            Some((bit, since)) if bit == mask => since,
            _ => {
                self.alone = Some((mask, at));
                return;
            }
        };
        if at - since < PET_ALONE_MIN_US || self.last == Some(mask) {
            return;
        }
        if self.last.replace(mask).is_none() {
            return;
        }
        self.swaps = self.swaps.saturating_add(1);
        self.recent.rotate_left(1);
        self.recent[HEAD_PET_SWAPS as usize - 1] = at;
        if self.petted.is_none()
            && self.swaps >= HEAD_PET_SWAPS
            && at - self.recent[0] <= HEAD_PET_WITHIN_US
        {
            self.petted = Some(at);
        }
    }

    pub fn last_turn(&self) -> u64 {
        self.recent[HEAD_PET_SWAPS as usize - 1]
    }

    pub fn spoiled(&self) -> bool {
        self.pushed
    }

    pub fn stationary(&self) -> bool {
        // Wait through A -> both -> B and the debounce of B. A rejected
        // sliver back on A is not by itself a stroke.
        !self.pushed
            && self.swaps == 0
            && self
                .last
                .is_none_or(|bit| self.alone.is_some_and(|(now, _)| bit == now))
    }

    pub fn classify(&self, held_us: u64, released: bool, tap_min_us: u64) -> Option<Gesture> {
        if self.pushed {
            None
        } else if !released && still_hold(held_us, HEAD_SLEEP_US, self.stationary()) {
            Some(Gesture::Hold)
        } else if held_us >= HEAD_STROKE_US || self.swaps > 0 {
            Some(Gesture::Stroke)
        } else if released && held_us >= tap_min_us {
            Some(Gesture::Tap)
        } else {
            None
        }
    }
}
