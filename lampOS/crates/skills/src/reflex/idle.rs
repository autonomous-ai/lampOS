include!(concat!(env!("OUT_DIR"), "/idle.rs"));
impl Wake {
    fn sample(&self, elapsed_us: u64) -> BodyOffsets {
        let after = self
            .keyframes
            .partition_point(|frame| frame.at_us < elapsed_us);
        if after == 0 {
            return self.keyframes[0].offsets;
        }
        let Some(b) = self.keyframes.get(after) else {
            return self.keyframes[self.keyframes.len() - 1].offsets;
        };
        let a = self.keyframes[after - 1];
        blend(
            a.offsets,
            b.offsets,
            ease((elapsed_us - a.at_us) as f64 / (b.at_us - a.at_us) as f64),
        )
    }
}
impl Breath {
    /// How far in the breath is at `now_us`, from 0 (out) to 1 (in), as the
    /// ring's: at the lamp's one breath's phase where Mood keeps it (#1670,
    /// `mood`), else the boot clock's seconds within the hour, over the period.
    pub fn share_at(&self, now_us: u64, mood: Option<f64>) -> f64 {
        let turns = mood.unwrap_or_else(|| {
            let seconds = (now_us % RING_HOUR_US) as f64 / 1e6;
            seconds / (self.period_us as f64 / 1e6)
        });
        0.5 - 0.5 * (2.0 * PI * turns).cos()
    }

    /// Where the breath is at `now_us`, as [`Self::share_at`] says.
    fn at(&self, now_us: u64, size: f64, mood: Option<f64>) -> BodyOffsets {
        add(
            BodyOffsets::ZERO,
            self.inhale,
            self.share_at(now_us, mood) * size,
        )
    }
}
