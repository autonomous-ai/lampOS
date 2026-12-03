//! Optional digital gain for the name process's local copy of 16 kHz PCM.
const PLUS_TWO_QUARTER_DB: f32 = 1.295_686_7;
const PLUS_SIX_DB: f32 = 1.995_262_3;
const TARGET_RMS: f32 = 2_603.0; // -22 dBFS
const SPEECH_FLOOR: f32 = 184.3; // -45 dBFS

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Off,
    Fixed(f32),
    Slow,
}

pub(super) struct InputGain {
    mode: Mode,
    gain: f32,
}

impl InputGain {
    pub fn configured() -> Self {
        Self::new(std::env::var("LAMP_NAME_INPUT_GAIN").as_deref().ok())
    }

    fn new(value: Option<&str>) -> Self {
        let mode = match value {
            Some("plus2.25") => Mode::Fixed(PLUS_TWO_QUARTER_DB),
            Some("plus6") => Mode::Fixed(PLUS_SIX_DB),
            Some("slow") => Mode::Slow,
            _ => Mode::Off,
        };
        Self { mode, gain: 1.0 }
    }

    pub fn reset(&mut self) {
        self.gain = 1.0;
    }

    pub fn apply(&mut self, pcm: &mut [i16]) {
        match self.mode {
            Mode::Off => {}
            Mode::Fixed(gain) => {
                for sample in pcm {
                    *sample = (f32::from(*sample) * gain).round() as i16;
                }
            }
            Mode::Slow => {
                for block in pcm.chunks_mut(320) {
                    let n = block.len() as f32;
                    let rms = (block.iter().map(|&x| f32::from(x).powi(2)).sum::<f32>() / n).sqrt();
                    let target = if rms >= SPEECH_FLOOR {
                        (TARGET_RMS / rms).clamp(1.0, PLUS_SIX_DB)
                    } else {
                        1.0
                    };
                    let seconds = if target > self.gain { 1.5 } else { 0.25 };
                    let change = (target - self.gain) * -(-n / (16_000.0 * seconds)).exp_m1();
                    let start = self.gain;
                    for (i, sample) in block.iter_mut().enumerate() {
                        let gain = start + change * (i + 1) as f32 / n;
                        *sample = (f32::from(*sample) * gain).round() as i16;
                    }
                    self.gain = start + change;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_preserves_bits_and_fixed_gain_saturates_both_polarities() {
        let input = [i16::MIN, -1000, 0, 1000, i16::MAX];
        for value in [None, Some("on"), Some("off")] {
            let mut pcm = input;
            InputGain::new(value).apply(&mut pcm);
            assert_eq!(pcm, input);
        }
        let mut pcm = input;
        InputGain::new(Some("plus2.25")).apply(&mut pcm);
        assert_eq!(pcm, [i16::MIN, -1296, 0, 1296, i16::MAX]);
        pcm = input;
        InputGain::new(Some("plus6")).apply(&mut pcm);
        assert_eq!(pcm, [i16::MIN, -1995, 0, 1995, i16::MAX]);
    }

    #[test]
    fn slow_gain_rises_on_quiet_speech_and_releases_on_noise_or_a_gap() {
        let mut level = InputGain::new(Some("slow"));
        let mut quiet = [50; 320];
        level.apply(&mut quiet);
        assert_eq!(quiet, [50; 320]);
        let mut speech = vec![1000; 16_000];
        level.apply(&mut speech);
        assert!(speech.windows(2).all(|p| p[0] <= p[1]));
        assert!((1450..1550).contains(speech.last().unwrap()));
        let mut floor = vec![50; 16_000];
        level.apply(&mut floor);
        assert_eq!(floor.last(), Some(&50));
        level.reset();
        assert_eq!(level.gain, 1.0);
    }
}
