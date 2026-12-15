//! Product status cues. The caller supplies the clock and retains the device.
//! A wait sounds once. It never paints over a light.
use std::time::Duration;
pub struct Status {
    pub offline: [f32; 3],
    pub update_breath_us: u64,
    pub wait_words: [&'static str; 3],
    pub slow_answer: Duration,
    pub lead_in_gap: Duration,
    pub keep_path: &'static str,
    pub keep_every_us: u64,
    pub request_refresh: Duration,
    pub request_hold_us: u64,
    pub sleep_window_us: (u64, u64),
    pub sleep_rgb: [u8; 3],
}
pub const STATUS: Status = Status {
    offline: [1.0, 0.55, 0.12],
    update_breath_us: 10_000_000,
    wait_words: ["Hmm.", "Mm.", "Hm."],
    slow_answer: Duration::from_millis(1500),
    lead_in_gap: Duration::from_secs(1),
    keep_path: "/var/lib/lampOS/light/person.json",
    keep_every_us: 1_000_000,
    request_refresh: Duration::from_secs(10),
    request_hold_us: 15_000_000,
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
    pub fn reset(&self, phase: lamp_msgs::ResetPhase) -> Reset {
        use lamp_msgs::ResetPhase as Phase;
        match phase {
            Phase::Setup => Reset::Setup,
            Phase::GapFirstHalf | Phase::Reset => Reset::Red,
            Phase::GapSecondHalf => Reset::Dark,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn setup_and_reset_do_not_overlap() {
        for (us, cue) in [
            (990_000, None),
            (1_000_000, Some(Reset::Setup)),
            (3_990_000, Some(Reset::Setup)),
            (4_000_000, Some(Reset::Red)),
            (4_500_000, Some(Reset::Dark)),
            (4_990_000, Some(Reset::Dark)),
            (5_000_000, Some(Reset::Red)),
        ] {
            assert_eq!(
                lamp_msgs::reset_phase(us).map(|phase| STATUS.reset(phase)),
                cue,
                "{us}"
            );
        }
    }
}
