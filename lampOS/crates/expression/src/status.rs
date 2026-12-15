//! Product status cues. The caller supplies the clock and retains the device.
//! A wait sounds once. It never paints over a light.
use std::time::Duration;
pub struct Status {
    pub offline: [f32; 3],
    pub update_breath_us: u64,
    pub slow_answer: [Duration; 2],
    pub keep_path: &'static str,
    pub keep_every_us: u64,
    pub request_refresh: Duration,
    pub request_hold_us: u64,
    pub reset_from_us: u64,
    pub reset_blink_us: u64,
    pub sleep_window_us: (u64, u64),
    pub sleep_rgb: [u8; 3],
}
pub const STATUS: Status = Status {
    offline: [1.0, 0.55, 0.12],
    update_breath_us: 10_000_000,
    slow_answer: [Duration::from_millis(1500), Duration::from_secs(1)],
    keep_path: "/var/lib/lampOS/light/person.json",
    keep_every_us: 1_000_000,
    request_refresh: Duration::from_secs(10),
    request_hold_us: 15_000_000,
    reset_from_us: 2_000_000,
    reset_blink_us: 500_000,
    sleep_window_us: (2_000_000, 5_000_000),
    sleep_rgb: [8, 24, 64],
};
#[derive(Debug, PartialEq, Eq)]
pub enum Reset {
    Setup,
    Red,
    Dark,
}
impl Status {
    pub fn reset(&self, held: u64, setup: bool, reset_at: u64) -> Option<Reset> {
        if setup && lamp_msgs::setup_press(held) {
            return Some(Reset::Setup);
        }
        let from = if setup {
            lamp_msgs::SETUP_PRESS_UNDER_US
        } else {
            self.reset_from_us
        };
        let elapsed = held.checked_sub(from)?;
        Some(
            if held >= reset_at || (elapsed / self.reset_blink_us).is_multiple_of(2) {
                Reset::Red
            } else {
                Reset::Dark
            },
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn setup_and_reset_do_not_overlap() {
        assert_eq!(STATUS.reset(999_999, true, 5_000_000), None);
        assert_eq!(STATUS.reset(1_000_000, true, 5_000_000), Some(Reset::Setup));
        assert_eq!(STATUS.reset(4_000_000, true, 5_000_000), Some(Reset::Red));
        assert_eq!(STATUS.reset(4_500_000, true, 5_000_000), Some(Reset::Dark));
        assert_eq!(STATUS.reset(5_000_000, true, 5_000_000), Some(Reset::Red));
    }
}
