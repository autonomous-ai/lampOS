//! One small, bounded response to a qualified name; no speech or authority.

pub(crate) const DELIVERY_US: u64 = 100_000;
pub(crate) const NAME_AGE_MS: u32 = 1_500;
const IN_US: u64 = 100_000;
const HOLD_US: u64 = 200_000;
const OUT_US: u64 = 300_000;
const COOLDOWN_US: u64 = 2_500_000;

// Name publishes a completed hearing; ago_ms dates its beginning, not a
// separate stale event. Underflow cannot establish a valid local onset.
pub(crate) fn onset_us(stamp: u64, age_ms: u32) -> Option<u64> {
    stamp.checked_sub(u64::from(age_ms).checked_mul(1_000)?)
}

#[derive(Debug, Default)]
pub(crate) struct Ack {
    score: Option<f32>,
    started: Option<u64>,
    last: Option<u64>,
}

impl Ack {
    pub(crate) fn configure(&mut self, score: Option<f32>) {
        self.score = score.filter(|s| s.is_finite() && *s > 0.0 && *s <= 1.0);
        self.clear();
    }

    pub(crate) fn observe(
        &mut self,
        now: u64,
        stamp: u64,
        age_ms: u32,
        score: f32,
        eligible: bool,
    ) {
        if !eligible {
            self.clear();
            return;
        }
        if self
            .score
            .is_none_or(|bar| !score.is_finite() || score < bar || score > 1.0)
            || stamp > now
            || now - stamp >= DELIVERY_US
            || onset_us(stamp, age_ms)
                .and_then(|onset| now.checked_sub(onset))
                .is_none_or(|age| age > u64::from(NAME_AGE_MS) * 1_000)
            || self
                .last
                .is_some_and(|last| now.saturating_sub(last) < COOLDOWN_US)
        {
            return;
        }
        self.started = Some(now);
        self.last = Some(now);
    }

    pub(crate) fn clear(&mut self) {
        self.started = None;
    }

    pub(crate) fn share(&mut self, now: u64, eligible: bool) -> Option<f32> {
        if !eligible {
            self.clear();
        }
        let elapsed = now.checked_sub(self.started?)?;
        let share = if elapsed < IN_US {
            elapsed as f32 / IN_US as f32
        } else if elapsed < IN_US + HOLD_US {
            1.0
        } else if elapsed < IN_US + HOLD_US + OUT_US {
            1.0 - (elapsed - IN_US - HOLD_US) as f32 / OUT_US as f32
        } else {
            self.clear();
            return None;
        };
        // Smooth start and finish, with no new oscillator or repeated flash.
        Some(share * share * (3.0 - 2.0 * share))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_score_stale_or_low_hearing_never_starts() {
        let mut ack = Ack::default();
        ack.observe(1, 1, 10, 1.0, true);
        assert_eq!(ack.share(20_001, true), None);
        ack.configure(Some(0.99));
        for (now, stamp, age, score) in [
            (200_000, 100_000, 0, 1.0),
            (200_000, 200_001, 0, 1.0),
            (200_000, 200_000, 1_501, 1.0),
            (200_000, 200_000, 0, 0.98),
        ] {
            ack.observe(now, stamp, age, score, true);
            assert_eq!(ack.share(now + 20_000, true), None);
        }
    }

    #[test]
    fn onset_age_includes_transit_and_underflow_is_refused() {
        for (now, stamp, age, accepted) in [
            (2_000_000, 1_910_000, 1_500, false),
            (2_000_000, 1_910_000, 1_410, true),
            (2_000_000, 1_910_000, 1_411, false),
            (2_000_000, 2_000_000, 1_500, true),
            (100_000, 100_000, 101, false),
            (100_000, 100_000, u32::MAX, false),
        ] {
            let mut ack = Ack::default();
            ack.configure(Some(0.99));
            ack.observe(now, stamp, age, 1.0, true);
            assert_eq!(ack.share(now + 20_000, true).is_some(), accepted);
        }
    }

    #[test]
    fn cue_starts_next_tick_coalesces_and_does_not_replay_after_loss() {
        let mut ack = Ack::default();
        ack.configure(Some(0.99));
        ack.observe(1_000_000, 1_000_000, 10, 0.99, true);
        assert!(ack.share(1_020_000, true).unwrap() > 0.0);
        assert_eq!(ack.share(1_100_000, true), Some(1.0));
        ack.observe(1_200_000, 1_200_000, 10, 1.0, true);
        assert_eq!(ack.share(1_600_000, true), None);
        ack.observe(3_500_000, 3_500_000, 10, 1.0, true);
        assert!(ack.share(3_520_000, true).is_some());
        assert_eq!(ack.share(3_540_000, false), None);
        assert_eq!(ack.share(3_560_000, true), None);
    }
}
