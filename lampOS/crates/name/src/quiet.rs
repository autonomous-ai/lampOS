//! A window less one step of silence primes the models at startup and
//! after each gap. The first 80 ms of new sound can then give a score.
//! The state after that silence is computed once at load and restored
//! without running inference on the listening loop (#6462).
use crate::hear::{Hearer, STEP, Score, WINDOW};

/// What gives the scores: [`Hearer`], or a test's stand-in.
pub trait Models {
    /// More sound; a score for each step that became whole with it.
    fn hear(&mut self, samples: &[i16]) -> Result<Vec<Score>, String>;
    /// Start again, as if nothing had been heard.
    fn forget(&mut self);
    /// Start again, as if `samples` of silence (under a window) had just
    /// been heard: here by hearing them.
    fn lead(&mut self, samples: usize) -> Result<(), String> {
        self.forget();
        self.hear(&vec![0; samples]).map(|_| ())
    }
}

impl Models for Hearer {
    fn hear(&mut self, samples: &[i16]) -> Result<Vec<Score>, String> {
        Hearer::hear(self, samples)
    }

    fn forget(&mut self) {
        Hearer::forget(self)
    }

    /// The state after the silence, worked out once at load
    /// ([`Hearer::with_lead`]), copied back: no model run (#6462). A
    /// hearer without that lead hears it.
    fn lead(&mut self, samples: usize) -> Result<(), String> {
        if samples > 0 && self.led() == samples {
            self.forget_to_lead();
            Ok(())
        } else {
            self.forget();
            self.hear(&vec![0; samples]).map(|_| ())
        }
    }
}

/// The silence taken as heard before a start or a forget: a window less a
/// step, so the first step of sound is the first score's.
pub const LEAD: usize = WINDOW - STEP;

/// What is said of no sound at all, in dBFS.
pub const SILENCE_DB: f32 = -96.0;
const FULL: f32 = 32_768.0;

/// A sample's size in dBFS, from [`SILENCE_DB`] to 0.
pub fn dbfs(peak: u16) -> f32 {
    if peak == 0 {
        SILENCE_DB
    } else {
        (20.0 * (f32::from(peak) / FULL).log10()).clamp(SILENCE_DB, 0.0)
    }
}

fn loudest(samples: &[i16]) -> u16 {
    samples
        .iter()
        .map(|sample| sample.unsigned_abs())
        .max()
        .unwrap_or(0)
}

/// How many steps have become whole by `fed` samples since the start.
fn steps_by(fed: usize) -> usize {
    if fed < WINDOW {
        0
    } else {
        (fed - WINDOW) / STEP + 1
    }
}

/// What one block gave.
#[derive(Debug, Default, PartialEq)]
pub struct Heard {
    /// The scores, oldest first, each of the step `Quiet::steps` counts
    /// back to: the last one is of the newest whole step.
    pub scores: Vec<Score>,
}

/// Count complete steps and restore the leading silence after gaps.
pub struct Quiet<M> {
    models: M,
    /// Samples since the last forget, including the leading silence.
    fed: usize,
    /// Restore [`LEAD`] at the next block.
    lead_due: bool,
}

impl<M: Models> Quiet<M> {
    pub fn new(models: M) -> Self {
        Self {
            models,
            fed: LEAD,
            lead_due: true,
        }
    }

    pub fn models(&self) -> &M {
        &self.models
    }

    /// Steps whole since the last forget: the last score given is of this
    /// one, counted from 1.
    pub fn steps(&self) -> usize {
        steps_by(self.fed)
    }

    /// Start again, as if nothing had been heard.
    pub fn forget(&mut self) {
        self.models.forget();
        self.fed = LEAD;
        self.lead_due = true;
    }

    /// One block of what the microphone hears.
    pub fn hear(&mut self, block: &[i16]) -> Result<Heard, String> {
        if self.lead_due {
            // A window less a step: never a score of its own. A copy
            // of the state after it, for a hearer led at load.
            self.models.lead(LEAD)?;
            self.lead_due = false;
        }
        self.fed += block.len();
        Ok(Heard {
            scores: self.models.hear(block)?,
        })
    }
}

/// Each step's loudest sample, for the minute line.
#[derive(Default)]
pub struct Loudness {
    step: u16,
    filled: usize,
    steps: Vec<u16>,
}

impl Loudness {
    pub fn add(&mut self, block: &[i16]) {
        for chunk in block.chunks(STEP) {
            let room = STEP - self.filled;
            let (now, rest) = chunk.split_at(room.min(chunk.len()));
            self.step = self.step.max(loudest(now));
            self.filled += now.len();
            if self.filled == STEP {
                self.steps.push(self.step);
                (self.step, self.filled) = (loudest(rest), rest.len());
            }
        }
    }

    /// The median and the 99th percentile of the steps' loudest samples,
    /// in dBFS, since the last call; none with no whole step.
    pub fn take(&mut self) -> Option<(f32, f32)> {
        let mut steps = std::mem::take(&mut self.steps);
        if steps.is_empty() {
            return None;
        }
        steps.sort_unstable();
        let at = |share: f32| dbfs(steps[((steps.len() - 1) as f32 * share).round() as usize]);
        Some((at(0.5), at(0.99)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The models as `hear.rs` cuts them: a score once `WINDOW` samples
    /// have come since a forget, then one every `STEP`, each a checksum of
    /// exactly its own 2.03 s, so a score of other samples is another
    /// number. It counts the scores worked out.
    #[derive(Default)]
    struct Sums {
        samples: Vec<i16>,
        worked: usize,
        /// Leads taken as a copy, and the longest sound given to `hear`.
        leads: usize,
        longest_heard: usize,
    }

    impl Models for Sums {
        fn hear(&mut self, samples: &[i16]) -> Result<Vec<Score>, String> {
            let before = steps_by(self.samples.len());
            self.longest_heard = self.longest_heard.max(samples.len());
            self.samples.extend(samples);
            let scores: Vec<Score> = (before..steps_by(self.samples.len()))
                .map(|step| {
                    let end = WINDOW + step * STEP;
                    let sum = self.samples[end - WINDOW..end].iter().enumerate().fold(
                        0u64,
                        |sum, (at, sample)| {
                            sum.wrapping_mul(31)
                                .wrapping_add(at as u64 ^ u64::from(sample.unsigned_abs()))
                        },
                    );
                    Score {
                        name: (sum % 1_000_003) as f32 / 1_000_003.0,
                        stop: None,
                        rescue: None,
                        late: 0,
                    }
                })
                .collect();
            self.worked += scores.len();
            Ok(scores)
        }

        fn forget(&mut self) {
            self.samples.clear();
        }

        /// As a hearer led at load: the state after the silence, never
        /// heard again.
        fn lead(&mut self, samples: usize) -> Result<(), String> {
            self.leads += 1;
            self.samples = vec![0; samples];
            Ok(())
        }
    }

    /// Samples of quiet and loud blocks as the voice sends them, 20 ms at a time.
    fn room(stretches: &[(bool, usize)]) -> Vec<(bool, Vec<i16>)> {
        let mut seed = 7u32;
        let mut blocks = Vec::new();
        for &(sound, count) in stretches {
            for _ in 0..count {
                let block = (0..320)
                    .map(|_| {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        let wobble = (seed >> 16) as i16 % 60;
                        if sound { wobble * 50 } else { wobble }
                    })
                    .collect();
                blocks.push((sound, block));
            }
        }
        blocks
    }

    /// Quiet, a call, quiet longer than 2.03 s, a short sound, quiet
    /// shorter than 2.03 s, sound, and quiet to the end.
    const STRETCHES: [(bool, usize); 7] = [
        (false, 160),
        (true, 50),
        (false, 200),
        (true, 3),
        (false, 60),
        (true, 25),
        (false, 150),
    ];

    /// Every step is scored, and a gap clears the count.
    #[test]
    fn every_step_is_scored_and_a_forget_starts_again() {
        let blocks = room(&[(false, 300)]);
        let mut quiet = Quiet::new(Sums::default());
        for (_, block) in &blocks {
            quiet.hear(block).unwrap();
        }
        assert_eq!(quiet.steps(), steps_by(LEAD + 300 * 320));
        assert_eq!(quiet.models().worked, quiet.steps());
        quiet.forget();
        assert_eq!(quiet.steps(), 0);
    }

    /// #6114: from nothing, a score needed 2.03 s of sound, so a "Lamp"
    /// said in the first second and a half after a start or a forget (the
    /// microphone's sound coming back after a restart) had no score of its
    /// own. With the silence taken as heard before it, the first step of
    /// sound gives the score of that silence and the sound.
    #[test]
    fn a_name_said_just_after_a_start_or_a_forget_is_scored() {
        let sound = room(&[(true, 20)]);
        for forgot in [false, true] {
            let mut quiet = Quiet::new(Sums::default());
            if forgot {
                for (_, block) in &room(&[(true, 200)]) {
                    quiet.hear(block).unwrap();
                }
                quiet.forget();
            }
            let mut first = None;
            for (at, (_, block)) in sound.iter().enumerate() {
                let heard = quiet.hear(block).unwrap();
                if first.is_none() && !heard.scores.is_empty() {
                    first = Some((at, quiet.steps(), heard.scores[0].name));
                }
            }
            // The step's 1280 samples are four 20 ms blocks.
            let mut alone = Sums::default();
            let mut heard = vec![0i16; LEAD];
            heard.extend(
                sound[..4]
                    .iter()
                    .flat_map(|(_, block)| block.iter().copied()),
            );
            let expected = alone.hear(&heard).unwrap()[0].name;
            assert_eq!(first, Some((3, 1, expected)), "after a forget: {forgot}");
        }
    }

    /// #6462: a start and each forget lead the models once, at
    /// the next block, and the silence is never heard on the loop: each
    /// block gives the models only itself, and the scores are those of the
    /// silence heard.
    #[test]
    fn a_forget_leads_the_models_and_hears_no_silence() {
        let blocks = room(&STRETCHES);
        let mut led = Quiet::new(Sums::default());
        let mut scores = Vec::new();
        for (at, (_, block)) in blocks.iter().enumerate() {
            if at > 0 && at % 150 == 0 {
                led.forget();
                led.forget();
            }
            scores.extend(led.hear(block).unwrap().scores);
        }
        assert_eq!(led.models().leads, 1 + (blocks.len() - 1) / 150);
        assert_eq!(led.models().longest_heard, 320);
        // The same as hearing the silence at each start.
        let mut heard = Vec::new();
        let mut alone = Sums::default();
        for (at, (_, block)) in blocks.iter().enumerate() {
            if at % 150 == 0 {
                alone.forget();
                alone.hear(&vec![0; LEAD]).unwrap();
            }
            heard.extend(alone.hear(block).unwrap());
        }
        assert_eq!(scores, heard);
    }

    #[test]
    fn loudness_is_in_dbfs() {
        assert_eq!(dbfs(0), SILENCE_DB);
        assert!((dbfs(104) - -49.96).abs() < 0.01);
        assert!(dbfs(32_767) > -0.01);
        let mut loudness = Loudness::default();
        assert_eq!(loudness.take(), None);
        // 98 quiet steps and two loud ones, in blocks that cross the steps.
        let mut samples = vec![10i16; STEP * 98];
        samples.extend(vec![3_277i16; STEP * 2]);
        for block in samples.chunks(320 * 3) {
            loudness.add(block);
        }
        let (median, top) = loudness.take().unwrap();
        assert!((median - dbfs(10)).abs() < 1e-3, "{median}");
        assert!((top - dbfs(3_277)).abs() < 1e-3, "{top}");
        assert_eq!(loudness.take(), None);
    }
}
