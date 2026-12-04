//! The reset pinhole's short press (`docs/setup.md`, "Setting the Wi-Fi
//! again"): pressed 1 s and let go before 4 s, a set-up lamp opens setup's
//! hotspot and page so the app can set its Wi-Fi again, nothing wiped. Held
//! 5 s or more it is still the factory reset; let go between 4 and 5 s,
//! nothing happens, as before.

/// The switch: `on` exactly; off unless set. Read by Controls (the press is
/// said on `controls/touch`), Voice's ring worker (its cue while held) and
/// `lamp-setup watch-reset` (which hands it to `lamp-setup recover`).
pub const SETUP_PRESS_SWITCH: &str = "LAMP_RESET_OPENS_SETUP";
/// The pinhole let go from this long asks for setup's hotspot.
pub const SETUP_PRESS_FROM_US: u64 = 1_000_000;
/// ... and only before this long: from here to the reset's 5 s, nothing.
pub const SETUP_PRESS_UNDER_US: u64 = 4_000_000;

/// Whether [`SETUP_PRESS_SWITCH`] is on in this process's environment.
pub fn setup_press_switched_on() -> bool {
    std::env::var(SETUP_PRESS_SWITCH).as_deref() == Ok("on")
}

/// Whether the pinhole let go after `held_us` asks for setup's hotspot:
/// from [`SETUP_PRESS_FROM_US`], under [`SETUP_PRESS_UNDER_US`].
pub fn setup_press(held_us: u64) -> bool {
    (SETUP_PRESS_FROM_US..SETUP_PRESS_UNDER_US).contains(&held_us)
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
