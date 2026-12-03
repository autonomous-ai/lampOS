//! Two continuous histories, one vote, dated by each score's sound.
use crate::{
    hear::{Hearer, Score},
    quiet::Quiet,
};
use lamp_bus::{Message, Subscriber};
use lamp_msgs::PlaybackWake;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// Keep four seconds, longer than the normal late grids and the 800 ms
/// witness. A score with an expired interval cannot authorize a hearing.
#[derive(Default)]
struct History {
    blocks: VecDeque<(bool, bool)>,
    end: u64,
}
impl History {
    fn push(&mut self, post: &[i16], routed: bool) {
        let energy: i64 = post.iter().map(|&s| i64::from(s).pow(2)).sum();
        // ceil(160 * 32768² * 10^(-45/10)).
        let audible = energy >= 5_432_752;
        if self.blocks.len() == 400 {
            self.blocks.pop_front();
        }
        self.blocks.push_back((routed, audible));
        self.end += 1;
    }
    fn evidence(&self, step: u64, late: u32) -> Option<(bool, bool)> {
        let end = step.checked_sub(u64::from(late))? * 8;
        let oldest = self.end - self.blocks.len() as u64;
        let start = end.saturating_sub(80);
        if start < oldest || end > self.end {
            return None;
        }
        let from = (start - oldest) as usize;
        let until = (end - oldest) as usize;
        let routed = self
            .blocks
            .range(until.saturating_sub(8)..until)
            .any(|(on, _)| *on);
        let audible = self
            .blocks
            .range(from..until)
            .filter(|(_, loud)| *loud)
            .take(8)
            .count()
            == 8;
        Some((routed, audible))
    }
    fn vote(&self, step: u64, ordinary: Score, mixed: Score) -> (f32, u32) {
        let plain = self
            .evidence(step, ordinary.late)
            .is_some_and(|(on, _)| !on);
        let mixed_ok = mixed.name >= 0.95 && self.evidence(step, mixed.late) == Some((true, true));
        if mixed_ok && (!plain || mixed.name > ordinary.name) {
            (mixed.name, mixed.late)
        } else {
            (if plain { ordinary.name } else { 0.0 }, ordinary.late)
        }
    }
}

pub struct Playback {
    model: Quiet<Hearer>,
    input: Subscriber,
    pending: Option<(u64, PlaybackWake)>,
    history: History,
    routed: u64,
    steps: u64,
    busy: Duration,
    overruns: u64,
}
impl Playback {
    pub fn new(model: Quiet<Hearer>, input: Subscriber) -> Self {
        Self {
            model,
            input,
            pending: None,
            history: History::default(),
            routed: 0,
            steps: 0,
            busy: Duration::ZERO,
            overruns: 0,
        }
    }
    pub fn forget(&mut self) {
        self.model.forget();
        self.history = History::default();
        self.pending = None;
    }
    fn halves(&mut self, message: &Message, sequence: u64) -> [Option<Vec<i16>>; 2] {
        for _ in 0..32 {
            let entry = self.pending.take().or_else(|| {
                let item = self.input.recv(Duration::ZERO).ok()??;
                if item.header.source != "voice" {
                    return None;
                }
                Some((item.header.at_us, item.parse::<PlaybackWake>().ok()?))
            });
            let Some((at, frame)) = entry else { break };
            if frame.audio_boot != message.header.boot {
                continue;
            }
            if frame.sequence > sequence {
                self.pending = Some((at, frame));
                break;
            }
            if frame.sequence == sequence
                && at == message.header.at_us
                && frame.halves.iter().flatten().all(|h| h.len() == 160)
            {
                return frame.halves;
            }
        }
        Default::default()
    }
    pub fn hear(
        &mut self,
        post: &[i16],
        message: &Message,
        sequence: u64,
    ) -> Result<Vec<Score>, String> {
        if post.len() != 320 {
            return Err("expected one 20 ms mic2 block".into());
        }
        let start = Instant::now();
        let mut mixed = [0; 320];
        let halves = self.halves(message, sequence);
        for ((dst, original), half) in mixed
            .chunks_exact_mut(160)
            .zip(post.chunks_exact(160))
            .zip(halves)
        {
            self.history.push(original, half.is_some());
            self.routed += u64::from(half.is_some());
            dst.copy_from_slice(half.as_deref().unwrap_or(original));
        }
        let result = self.model.hear(&mixed)?;
        self.steps += result.scores.len() as u64;
        self.busy += start.elapsed();
        Ok(result.scores)
    }
    pub fn vote(&self, step: u64, post: Score, mixed: Score) -> (f32, u32) {
        self.history.vote(step, post, mixed)
    }
    pub fn report(&mut self) -> String {
        let overruns = self.model.models().overruns();
        let line = format!(
            "playback wake: steps={} routed_10ms={} foreground_ms={} overruns={}",
            self.steps,
            self.routed,
            self.busy.as_millis(),
            overruns.saturating_sub(self.overruns)
        );
        self.steps = 0;
        self.routed = 0;
        self.busy = Duration::ZERO;
        self.overruns = overruns;
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn score(name: f32, late: u32) -> Score {
        Score {
            name,
            late,
            stop: None,
            rescue: None,
        }
    }
    #[test]
    fn strict_bar_and_eight_residual_blocks_at_sound_time() {
        let mut h = History::default();
        for i in 0..80 {
            h.push(&[185; 160], i == 65);
        }
        assert_eq!(h.vote(10, score(0.91, 0), score(0.96, 1)), (0.96, 1));
        assert_eq!(h.vote(10, score(0.99, 1), score(0.949, 1)).0, 0.0);
        assert_eq!(h.vote(10, score(0.91, 0), score(0.949, 1)), (0.91, 0));
        for loud in [7, 8] {
            let mut h = History::default();
            for i in 0..80 {
                h.push(&[if i < loud { 185 } else { 184 }; 160], i == 79);
            }
            assert_eq!(
                h.vote(10, score(0.99, 0), score(0.95, 0)).0,
                if loud == 8 { 0.95 } else { 0.0 }
            );
        }
    }
    #[test]
    fn expired_and_future_intervals_cannot_authorize_either_head() {
        let mut h = History::default();
        for _ in 0..500 {
            h.push(&[1000; 160], true);
        }
        assert_eq!(h.vote(62, score(1.0, 55), score(1.0, 55)).0, 0.0);
        assert_eq!(h.vote(70, score(1.0, 0), score(1.0, 0)).0, 0.0);
    }
}
