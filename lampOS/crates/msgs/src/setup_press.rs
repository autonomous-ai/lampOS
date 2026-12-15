//! The reset pinhole's short press (`docs/setup.md`, "Setting the Wi-Fi
//! again"): pressed 1 s and let go before 4 s, a set-up lamp opens setup's
//! hotspot and page so the app can set its Wi-Fi again, nothing wiped. Held
//! 5 s or more it is still the factory reset; let go between 4 and 5 s,
//! nothing happens, as before.

/// The pinhole let go from this long asks for setup's hotspot.
pub const SETUP_PRESS_FROM_US: u64 = 1_000_000;
/// ... and only before this long: from here to the reset's 5 s, nothing.
pub const SETUP_PRESS_UNDER_US: u64 = 4_000_000;

/// Whether the pinhole let go after `held_us` asks for setup's hotspot:
/// from [`SETUP_PRESS_FROM_US`], under [`SETUP_PRESS_UNDER_US`].
pub fn setup_press(held_us: u64) -> bool {
    (SETUP_PRESS_FROM_US..SETUP_PRESS_UNDER_US).contains(&held_us)
}

/// The pinhole's qualified contact on controls/touch_state. No colour or
/// display policy crosses the bus.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResetPhase {
    Setup,
    GapFirstHalf,
    GapSecondHalf,
    Reset,
}
pub const RESET_HOLD_US: u64 = 5_000_000;

/// One clock for both release classification and feedback while held.
pub fn reset_phase(held_us: u64) -> Option<ResetPhase> {
    if held_us >= RESET_HOLD_US {
        Some(ResetPhase::Reset)
    } else if held_us >= SETUP_PRESS_UNDER_US {
        let mid = SETUP_PRESS_UNDER_US + (RESET_HOLD_US - SETUP_PRESS_UNDER_US) / 2;
        Some(if held_us < mid {
            ResetPhase::GapFirstHalf
        } else {
            ResetPhase::GapSecondHalf
        })
    } else if setup_press(held_us) {
        Some(ResetPhase::Setup)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_press_is_one_second_up_to_four() {
        assert!(!setup_press(999_999));
        assert!(setup_press(1_000_000));
        assert!(setup_press(3_999_999));
        assert!(!setup_press(4_000_000));
        assert!(!setup_press(5_000_000));
    }
}
