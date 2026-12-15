include!(concat!(env!("OUT_DIR"), "/attention.rs"));
// Run the thinking glance and pause nod on the current expression tick.
fn glance(now_us: u64, voice_since: u64, delay_us: u64) -> Option<u64> {
    now_us.checked_sub(voice_since.saturating_add(delay_us))
}
impl ClipState {
    fn pause(
        &mut self,
        now_us: u64,
        pause_since: Option<u64>,
        clip: &crate::catalogue::Behaviour,
        energy: u8,
    ) -> Option<u64> {
        if let Some(pause) = pause_since {
            let start = pause.saturating_add(clip.delay_us);
            if self.pause_seen != Some(pause) && now_us >= start {
                self.pause_seen = Some(pause);
                // Skip a stroke missed by a stalled loop, rather
                // than starting a fresh full nod after the pause.
                if now_us <= start.saturating_add(clip.stroke_us)
                    && self.last_started.is_none_or(|last| {
                        now_us.saturating_sub(last)
                            >= lamp_body::energy::pause_cooldown_us(
                                clip.cooldown_us.max(MIN_PAUSE_GAP_US),
                                energy,
                            )
                    })
                {
                    self.started = Some(start);
                    self.last_started = Some(now_us);
                }
            }
        }
        self.started.and_then(|at| now_us.checked_sub(at))
    }
}
