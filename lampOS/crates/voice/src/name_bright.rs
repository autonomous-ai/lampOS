//! How bright the sound around a hearing of the lamp's name is, for a
//! hearing in no line the voice took (#9697): a shadow measure, one journal
//! line of numbers. No verdict reads it and it opens nothing.
//!
//! Why: a call said close to the lamp and speech from across a room differ
//! in how much of their sound is above 2 kHz, which a room swallows first.
//! On lamp-dbda's recording of 8 Dec, of the 22 played calls lamp-name
//! heard at 0.9 or over that the voice took no line for, 18 measured -5 dB
//! or brighter, and of 15 hearings of the name in far speech none did (the
//! first builder on #9697). Whether a bar on this could let a quiet call in
//! is what the lamps' own journals are to say.
//!
//! **Numbers are kept, never sound** (the first builder's ruling of 8 Dec:
//! no free ring of room sound). Of each 10 ms block the coordinator hears,
//! three numbers are worked out over the newest 512 samples (32 ms, the
//! transform's own input) and kept for 3.2 s ([`Ring`]): the energy, the
//! power from 150 Hz to 1 kHz, and the power from 2 kHz to 7 kHz. Two band
//! levels a frame cannot be turned back into words. They are in memory
//! only, never sent and never written, and they go on a privacy change or
//! any break in the microphone's sound (a mute, a close, a gap).
//!
//! The measure ([`measure`]) is the bench's (`bands` in its
//! `nearfar_bands.py`), over the 297 frames that end 0.2 s after the
//! hearing's top step:
//!
//! - the quiet floor: the quietest 15% of the frames by energy;
//! - the active frames: more than 8 dB over the floor; under 12 of them
//!   there is nothing to measure;
//! - each band's mean over the active frames of what it holds over its
//!   floor, never under zero; `bright_db` is the high band's over the low
//!   band's, in dB.
//!
//! Only with `LAMP_NAME_WORDS=on` ([`ENVIRONMENT`]), read once: unset,
//! nothing is worked out, kept or read from the bus.

use std::collections::VecDeque;

/// The words rule's switch: this shadow runs with it and has none of its own.
pub const ENVIRONMENT: &str = "LAMP_NAME_WORDS";

const WINDOW: usize = 512;
const BLOCK: usize = 160;
const RATE: f64 = 16_000.0;
const BLOCK_US: u64 = 10_000;
/// The frames kept: 3.2 s.
const RING: usize = 320;
/// The frames measured: the 3.0 s of sound that end 0.2 s after the top step.
pub const FRAMES: usize = 297;
pub const AFTER_TOP_US: u64 = 200_000;
/// Under this many frames there is no floor to take.
const FRAMES_LEAST: usize = 30;
const QUIET_SHARE: f64 = 0.15;
const ACTIVE_OVER_DB: f64 = 8.0;
/// Under this many active frames the sound is not measurable.
pub const ACTIVE_LEAST: usize = 12;
/// A hearing counts from this score.
pub const SCORE_LEAST: f32 = 0.5;
/// Steps this far apart are two hearings (as the words rule's segments).
const HEARING_APART_US: u64 = 1_000_000;
/// A block later than this after the one before is a break in the sound.
const BREAK_US: u64 = 50_000;
/// A line's start counts for a hearing this long before its first sound,
/// and to this long after it at the least (the words rule's own window).
const LINE_BEFORE_US: u64 = 300_000;
const LINE_AFTER_US: u64 = 2_500_000;
const LINES_KEPT: usize = 8;

/// One frame's three numbers: its energy in dB against full scale, and its
/// power in the low and the high band.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub energy_db: f64,
    pub low: f64,
    pub high: f64,
}

/// What a hearing's sound measured as.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bright {
    Measured {
        bright_db: f64,
        level_db: f64,
        active: usize,
    },
    /// Under [`ACTIVE_LEAST`] active frames, or too few frames for a floor.
    NotMeasurable { active: usize },
}

/// An in-place radix-2 transform of `WINDOW` points.
fn transform(re: &mut [f64; WINDOW], im: &mut [f64; WINDOW]) {
    let mut j = 0;
    for i in 1..WINDOW {
        let mut bit = WINDOW >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= WINDOW {
        let angle = -2.0 * std::f64::consts::PI / len as f64;
        let (step_re, step_im) = (angle.cos(), angle.sin());
        for start in (0..WINDOW).step_by(len) {
            let (mut w_re, mut w_im) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (t_re, t_im) = (re[b] * w_re - im[b] * w_im, re[b] * w_im + im[b] * w_re);
                re[b] = re[a] - t_re;
                im[b] = im[a] - t_im;
                re[a] += t_re;
                im[a] += t_im;
                (w_re, w_im) = (
                    w_re * step_re - w_im * step_im,
                    w_re * step_im + w_im * step_re,
                );
            }
        }
        len <<= 1;
    }
}

/// The three numbers of `WINDOW` samples on the scale of -1 to 1.
pub fn frame(sound: &[f64; WINDOW]) -> Frame {
    let energy = sound.iter().map(|s| s * s).sum::<f64>() / WINDOW as f64;
    let mut re = [0.0; WINDOW];
    let mut im = [0.0; WINDOW];
    for (index, (to, sample)) in re.iter_mut().zip(sound).enumerate() {
        // A symmetric Hann window.
        let weight =
            0.5 - 0.5 * (2.0 * std::f64::consts::PI * index as f64 / (WINDOW - 1) as f64).cos();
        *to = sample * weight;
    }
    transform(&mut re, &mut im);
    let band = |from: f64, to: f64| {
        (0..=WINDOW / 2)
            .filter(|bin| {
                let hz = *bin as f64 * RATE / WINDOW as f64;
                hz >= from && hz < to
            })
            .map(|bin| re[bin] * re[bin] + im[bin] * im[bin])
            .sum::<f64>()
    };
    Frame {
        energy_db: 10.0 * (energy + 1e-12).log10(),
        low: band(150.0, 1_000.0),
        high: band(2_000.0, 7_000.0),
    }
}

/// How bright the sound `frames` are of is.
pub fn measure(frames: &[Frame]) -> Bright {
    let count = frames.len();
    if count < FRAMES_LEAST {
        return Bright::NotMeasurable { active: 0 };
    }
    // The 15th percentile, between the two frames it falls between.
    let mut sorted: Vec<f64> = frames.iter().map(|frame| frame.energy_db).collect();
    sorted.sort_by(f64::total_cmp);
    let at = QUIET_SHARE * (count - 1) as f64;
    let (under, part) = (at.floor() as usize, at.fract());
    let bar = sorted[under] + (sorted[(under + 1).min(count - 1)] - sorted[under]) * part;
    let quiet: Vec<&Frame> = frames.iter().filter(|f| f.energy_db <= bar).collect();
    let mean = |of: &[&Frame], what: fn(&Frame) -> f64| {
        of.iter().map(|frame| what(frame)).sum::<f64>() / of.len() as f64
    };
    let floor = 10.0 * (mean(&quiet, |f| 10f64.powf(f.energy_db / 10.0)) + 1e-12).log10();
    let active: Vec<&Frame> = frames
        .iter()
        .filter(|f| f.energy_db > floor + ACTIVE_OVER_DB)
        .collect();
    if active.len() < ACTIVE_LEAST {
        return Bright::NotMeasurable {
            active: active.len(),
        };
    }
    let (low_floor, high_floor) = (mean(&quiet, |f| f.low), mean(&quiet, |f| f.high));
    let over = |what: fn(&Frame) -> f64, floor: f64| {
        active
            .iter()
            .map(|frame| (what(frame) - floor).max(0.0))
            .sum::<f64>()
            / active.len() as f64
            + 1e-15
    };
    Bright::Measured {
        bright_db: 10.0 * (over(|f| f.high, high_floor) / over(|f| f.low, low_floor)).log10(),
        level_db: mean(&active, |f| f.energy_db),
        active: active.len(),
    }
}

/// The journal's line for a hearing of the name at `score` in no line the
/// voice took: numbers only. `frames` is how many were measured, and
/// `late_ms` how long after its moment the measure was taken, when it was.
pub fn line(score: f32, bright: Bright, frames: usize, late_ms: Option<u64>) -> String {
    let measured = match bright {
        Bright::Measured {
            bright_db,
            level_db,
            active,
        } => format!("bright_db {bright_db:.1} level_db {level_db:.1} active {active}"),
        Bright::NotMeasurable { active } => format!("not measurable active {active}"),
    };
    // The sound the frames are of: the first's 32 ms and 10 ms more for each.
    let window_ms = if frames == 0 {
        0
    } else {
        (WINDOW + BLOCK * (frames - 1)) * 1_000 / RATE as usize
    };
    let late = late_ms.map_or(String::new(), |late| format!(" late_ms {late}"));
    format!(
        "lamp-voice: a hearing of the name in no line: score {score:.2} {measured} window_ms {window_ms}{late} (path=no_line)"
    )
}

/// A hearing being followed: its steps at [`SCORE_LEAST`] or over.
#[derive(Debug)]
struct Hearing {
    first_us: u64,
    last_us: u64,
    top_us: u64,
    top: f32,
    /// Its measure, once the frames to 0.2 s after its top step are in:
    /// taken again if a later step is higher.
    taken: Option<(Bright, usize, Option<u64>)>,
}

/// The shadow's whole state: the newest 512 samples (the transform's
/// input, 32 ms), 3.2 s of frames' numbers, the lines the voice took
/// lately, and the hearing in hand.
#[derive(Debug, Default)]
pub struct Shadow {
    sound: VecDeque<f64>,
    last_block_us: Option<u64>,
    /// Each frame's numbers and when its last sample was heard.
    ring: VecDeque<(u64, Frame)>,
    /// When each line began and, once it has, ended.
    lines: VecDeque<(u64, Option<u64>)>,
    hearing: Option<Hearing>,
    privacy: Option<u64>,
}

impl Shadow {
    /// Everything kept goes: a privacy change, a mute, a close.
    pub fn forget(&mut self) {
        *self = Self {
            privacy: self.privacy,
            ..Self::default()
        };
    }

    /// The microphone's privacy generation: a change empties everything.
    pub fn privacy(&mut self, generation: u64) {
        if self
            .privacy
            .replace(generation)
            .is_some_and(|was| was != generation)
        {
            self.forget();
        }
    }

    /// The voice took a line whose first sound was heard at `began_us`.
    pub fn line_began(&mut self, began_us: u64) {
        if self.lines.len() == LINES_KEPT {
            self.lines.pop_front();
        }
        self.lines.push_back((began_us, None));
    }

    /// The line in hand ended at `ended_us`.
    pub fn line_ended(&mut self, ended_us: u64) {
        if let Some((_, ended)) = self.lines.back_mut()
            && ended.is_none()
        {
            *ended = Some(ended_us);
        }
    }

    /// A step of lamp-name's (`name/step`) for the sound at `at_us`.
    pub fn step(&mut self, at_us: u64, score: f32) {
        if score < SCORE_LEAST {
            return;
        }
        match &mut self.hearing {
            Some(hearing) if at_us <= hearing.last_us.saturating_add(HEARING_APART_US) => {
                hearing.first_us = hearing.first_us.min(at_us);
                hearing.last_us = hearing.last_us.max(at_us);
                if score > hearing.top {
                    (hearing.top, hearing.top_us, hearing.taken) = (score, at_us, None);
                }
            }
            // One hearing at a time: the one before was over, and `block`
            // said it if it was to be said.
            _ => {
                self.hearing = Some(Hearing {
                    first_us: at_us,
                    last_us: at_us,
                    top_us: at_us,
                    top: score,
                    taken: None,
                });
            }
        }
    }

    /// Whether the voice took a line the hearing fell in: one whose window
    /// (0.3 s before its first sound to its end, and 2.5 s at the least)
    /// holds any of the hearing's steps.
    fn in_a_line(&self, hearing: &Hearing) -> bool {
        self.lines.iter().any(|(began, ended)| {
            let to = ended
                .unwrap_or(u64::MAX)
                .max(began.saturating_add(LINE_AFTER_US));
            hearing.last_us >= began.saturating_sub(LINE_BEFORE_US) && hearing.first_us <= to
        })
    }

    /// A block of the microphone's sound, its last sample heard at `at_us`:
    /// its frame's three numbers are kept and the samples are not. The
    /// journal's line, when a hearing in no line is over.
    pub fn block(&mut self, samples: &[i16], at_us: u64) -> Option<String> {
        if self
            .last_block_us
            .is_some_and(|last| at_us.saturating_sub(last) > BREAK_US || at_us < last)
        {
            // A break in the sound: frames across it would be of no one
            // stretch, and a mute or a close keeps nothing.
            self.sound.clear();
            self.ring.clear();
        }
        self.last_block_us = Some(at_us);
        self.sound
            .extend(samples.iter().map(|sample| f64::from(*sample) / 32_768.0));
        let over = self.sound.len().saturating_sub(WINDOW);
        self.sound.drain(..over);
        if self.sound.len() == WINDOW {
            let mut sound = [0.0; WINDOW];
            for (to, from) in sound.iter_mut().zip(&self.sound) {
                *to = *from;
            }
            if self.ring.len() == RING {
                self.ring.pop_front();
            }
            self.ring.push_back((at_us, frame(&sound)));
        }
        self.due(at_us)
    }

    /// The hearing in hand measured when its moment has come, and said when
    /// it is over and in no line.
    fn due(&mut self, now_us: u64) -> Option<String> {
        let hearing = self.hearing.as_mut()?;
        let moment = hearing.top_us.saturating_add(AFTER_TOP_US);
        if hearing.taken.is_none() && now_us >= moment {
            let to = self.ring.partition_point(|(at, _)| *at <= moment);
            let reaches_back = self.ring.front().is_some_and(|(at, _)| {
                *at <= moment.saturating_sub(BLOCK_US * (FRAMES as u64 - 1))
            });
            // Its moment is past by more than the ring's slack: the newest
            // frames, and how late they are.
            let late = self.ring.len() == RING && !reaches_back;
            let (frames, late_ms): (Vec<Frame>, _) = if !late {
                (
                    self.ring
                        .range(to.saturating_sub(FRAMES)..to)
                        .map(|(_, frame)| *frame)
                        .collect(),
                    None,
                )
            } else {
                (
                    self.ring
                        .range(self.ring.len().saturating_sub(FRAMES)..)
                        .map(|(_, frame)| *frame)
                        .collect(),
                    Some(now_us.saturating_sub(moment) / 1_000),
                )
            };
            hearing.taken = Some((measure(&frames), frames.len(), late_ms));
        }
        // Over: no step for a second, by when a line begun at it is known.
        if now_us <= hearing.last_us.saturating_add(HEARING_APART_US) {
            return None;
        }
        let hearing = self.hearing.take()?;
        let (bright, frames, late_ms) = hearing.taken?;
        (!self.in_a_line(&hearing)).then(|| line(hearing.top, bright, frames, late_ms))
    }
}

/// Whether the switch is on, from its value: `on` exactly.
pub fn on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The running shadow, if the switch is on: made at the first call, with a
/// reader of lamp-name's steps from the bus. None with the switch unset, or
/// with no bus to read the steps from (said once).
fn running() -> Option<&'static std::sync::Mutex<Shadow>> {
    static RUNNING: std::sync::OnceLock<Option<std::sync::Mutex<Shadow>>> =
        std::sync::OnceLock::new();
    RUNNING
        .get_or_init(|| {
            if !on(std::env::var(ENVIRONMENT).ok().as_deref()) {
                return None;
            }
            let root = std::env::var_os(lamp_bus::ROOT_VARIABLE)
                .filter(|root| !root.is_empty())
                .unwrap_or_else(|| lamp_bus::DEFAULT_ROOT.into());
            let steps = lamp_bus::Bus::new(std::path::Path::new(&root)).and_then(|bus| {
                bus.subscribe_typed(
                    lamp_msgs::NameHeard::STEP_TOPIC,
                    "voice-name-bright",
                    lamp_msgs::NameHeard::TYPE,
                )
            });
            let reader = steps.and_then(|steps| {
                std::thread::Builder::new()
                    .name("lamp-voice-name-bright".to_owned())
                    .spawn(move || read(steps))
            });
            match reader {
                Ok(_) => {
                    eprintln!(
                        "lamp-voice: a hearing of the name in no line is measured for how bright its sound is and said in the journal, numbers only: three numbers a 10 ms frame are kept for 3.2 s, never sound; it opens nothing ({ENVIRONMENT})"
                    );
                    Some(std::sync::Mutex::new(Shadow::default()))
                }
                Err(why) => {
                    eprintln!(
                        "lamp-voice: a hearing of the name in no line is not measured: lamp-name's steps cannot be read: {why} ({ENVIRONMENT})"
                    );
                    None
                }
            }
        })
        .as_ref()
}

/// The reader: each step as it comes, dated by this process's clock.
fn read(mut steps: lamp_bus::Subscriber) {
    loop {
        match steps.recv(std::time::Duration::from_millis(100)) {
            Ok(Some(message)) => {
                let Ok(step) = message.parse::<lamp_msgs::NameHeard>() else {
                    continue;
                };
                if step.score < SCORE_LEAST {
                    continue;
                }
                let now_us = lamp_ipc::monotonic_us();
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::SystemTime::UNIX_EPOCH)
                    .map_or(0, |since| since.as_millis().try_into().unwrap_or(u64::MAX));
                // Its publisher's monotonic clock is its own: dated by the
                // wall clock both share.
                let ago_ms =
                    now_ms.saturating_sub(message.header.at_unix_ms) + u64::from(step.ago_ms);
                if let Some(shadow) = running()
                    && let Ok(mut shadow) = shadow.lock()
                {
                    shadow.step(now_us.saturating_sub(ago_ms * 1_000), step.score);
                }
            }
            Ok(None) => {}
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    }
}

/// A block the coordinator heard, its last sample at `at_us`: with the
/// switch on its numbers are kept and a line is written when one is due;
/// unset, nothing at all is done.
pub fn heard(samples: &[i16], at_us: u64) {
    let Some(shadow) = running() else {
        return;
    };
    let said = shadow
        .lock()
        .ok()
        .and_then(|mut shadow| shadow.block(samples, at_us));
    if let Some(said) = said {
        eprintln!("{said}");
    }
}

/// The microphone's privacy generation, of each frame the coordinator
/// takes: a change empties everything kept.
pub fn privacy(generation: u64) {
    if let Some(shadow) = running()
        && let Ok(mut shadow) = shadow.lock()
    {
        shadow.privacy(generation);
    }
}

/// The voice took a line whose first sound was heard at `began_us`.
pub fn line_began(began_us: u64) {
    if let Some(shadow) = running()
        && let Ok(mut shadow) = shadow.lock()
    {
        shadow.line_began(began_us);
    }
}

/// The line in hand ended at `ended_us`.
pub fn line_ended(ended_us: u64) {
    if let Some(shadow) = running()
        && let Ok(mut shadow) = shadow.lock()
    {
        shadow.line_ended(ended_us);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sound made the same way here and for the bench's script, so its
    /// numbers can be checked there: `seconds` of a quiet floor (a
    /// pseudo-random sample of up to `floor` either way) and, from 1.0 s
    /// for `burst_s`, 40 tones spread evenly from `from_hz` to `to_hz`,
    /// each `tone` high. No recording is in the repository.
    fn sound(
        seconds: f64,
        floor: i32,
        (from_hz, to_hz): (f64, f64),
        tone: f64,
        burst_s: f64,
    ) -> Vec<i16> {
        let mut state: u32 = 12_345;
        (0..(seconds * RATE) as usize)
            .map(|index| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = ((state >> 16) as i32 % (2 * floor + 1)) - floor;
                let t = index as f64 / RATE;
                let burst = if (1.0..1.0 + burst_s).contains(&t) {
                    (0..40)
                        .map(|k| {
                            let hz = from_hz + (to_hz - from_hz) * f64::from(k) / 39.0;
                            tone * (2.0 * std::f64::consts::PI * hz * t + f64::from(k)).sin()
                        })
                        .sum::<f64>()
                } else {
                    0.0
                };
                (f64::from(noise) + burst).round() as i16
            })
            .collect()
    }

    const BRIGHT: (f64, f64) = (2_500.0, 6_500.0);
    const DULL: (f64, f64) = (200.0, 900.0);

    /// The frames as the bench cuts them: 512 samples every 160 from the
    /// sound's first.
    fn frames(samples: &[i16]) -> Vec<Frame> {
        (0..=(samples.len() - WINDOW) / BLOCK)
            .map(|index| {
                let mut window = [0.0; WINDOW];
                for (to, from) in window.iter_mut().zip(&samples[index * BLOCK..]) {
                    *to = f64::from(*from) / 32_768.0;
                }
                frame(&window)
            })
            .collect()
    }

    fn measured(bright: Bright) -> (f64, f64, usize) {
        match bright {
            Bright::Measured {
                bright_db,
                level_db,
                active,
            } => (bright_db, level_db, active),
            Bright::NotMeasurable { .. } => panic!("{bright:?}"),
        }
    }

    /// The same numbers as the bench's reference (`bands`, run on 8 Dec on
    /// these same made-up sounds: its tilt, level and active count), and a
    /// bright burst clearly positive, a dull one clearly negative.
    #[test]
    fn the_measure_is_the_benchs_own() {
        for (floor, band, tone, bright, level, active) in [
            (30, BRIGHT, 60.0, 41.7399, -41.8283, 102),
            (30, DULL, 60.0, -39.8280, -43.8718, 83),
            (30, (200.0, 6_500.0), 60.0, 7.4741, -41.8868, 103),
            (120, (300.0, 3_400.0), 200.0, 3.0637, -31.4267, 102),
        ] {
            let all = frames(&sound(3.0, floor, band, tone, 1.0));
            assert_eq!(all.len(), FRAMES);
            let got = measured(measure(&all));
            assert!(
                (got.0 - bright).abs() < 0.01 && (got.1 - level).abs() < 0.01 && got.2 == active,
                "{band:?}: {got:?}, the bench's {bright} {level} {active}"
            );
        }
        let bright = measured(measure(&frames(&sound(3.0, 30, BRIGHT, 60.0, 1.0)))).0;
        let dull = measured(measure(&frames(&sound(3.0, 30, DULL, 60.0, 1.0)))).0;
        assert!(bright > 20.0 && dull < -20.0, "{bright} {dull}");
    }

    /// Under 12 active frames there is nothing to measure: a burst of 80
    /// ms (the bench's `bands` counts 10 active frames in it), a floor
    /// alone, silence, and too little sound for a floor.
    #[test]
    fn too_little_active_sound_is_not_measurable() {
        assert_eq!(
            measure(&frames(&sound(3.0, 30, BRIGHT, 60.0, 0.08))),
            Bright::NotMeasurable { active: 10 }
        );
        assert!(matches!(
            measure(&frames(&sound(3.0, 30, BRIGHT, 0.0, 1.0))),
            Bright::NotMeasurable { active } if active < ACTIVE_LEAST
        ));
        assert_eq!(
            measure(&frames(&[0; 48_000])),
            Bright::NotMeasurable { active: 0 }
        );
        assert_eq!(
            measure(&frames(&sound(0.3, 30, BRIGHT, 60.0, 1.0))),
            Bright::NotMeasurable { active: 0 }
        );
        assert_eq!(measure(&[]), Bright::NotMeasurable { active: 0 });
    }

    /// The line holds a score and numbers, and nothing else: its text is
    /// fixed.
    #[test]
    fn the_line_holds_numbers_only() {
        let measured = Bright::Measured {
            bright_db: 7.84,
            level_db: -41.57,
            active: 61,
        };
        assert_eq!(
            line(0.934, measured, FRAMES, None),
            "lamp-voice: a hearing of the name in no line: score 0.93 bright_db 7.8 level_db -41.6 active 61 window_ms 2992 (path=no_line)"
        );
        assert_eq!(
            line(0.5, Bright::NotMeasurable { active: 4 }, 120, Some(350)),
            "lamp-voice: a hearing of the name in no line: score 0.50 not measurable active 4 window_ms 1222 late_ms 350 (path=no_line)"
        );
        let said = line(0.934, measured, FRAMES, None);
        assert!(
            said.split_whitespace()
                .filter(|word| word.parse::<f64>().is_ok())
                .count()
                == 5
        );
    }

    const T0: u64 = 50_000_000;

    /// `samples` heard block by block, the first sample at `from_us`: every
    /// line the shadow wrote.
    fn hear(shadow: &mut Shadow, samples: &[i16], from_us: u64) -> Vec<String> {
        samples
            .chunks(BLOCK)
            .enumerate()
            .filter_map(|(index, block)| {
                shadow.block(block, from_us + BLOCK_US * (index as u64 + 1))
            })
            .collect()
    }

    /// 3.0 s holding a burst, heard from `T0`, and 1.2 s of the floor after
    /// it: long enough for a hearing in it to be over.
    fn heard_with(shadow: &mut Shadow, band: (f64, f64)) -> Vec<String> {
        hear(shadow, &sound(4.2, 30, band, 60.0, 1.0), T0)
    }

    /// The numbers in a line, by their names.
    fn number(said: &str, name: &str) -> f64 {
        let mut words = said.split_whitespace();
        words.find(|word| *word == name).unwrap();
        words.next().unwrap().parse().unwrap()
    }

    /// A hearing at 0.5 or over in no line: one line when it is over, of
    /// the 297 frames that end 0.2 s after its top step, with the bench's
    /// numbers for that sound to 0.2 dB (the frames here end on the
    /// microphone's blocks, 2 ms off the bench's). Under 0.5: nothing.
    #[test]
    fn a_hearing_in_no_line_is_measured_once_and_one_under_half_never() {
        // The two sounds with power in both bands, as speech has: a band
        // with none in it is all leakage, which the 2 ms moves by more.
        for (floor, band, tone, bright, level, active) in [
            (30, (200.0, 6_500.0), 60.0, 7.47, -41.89, 103.0),
            (120, (300.0, 3_400.0), 200.0, 3.06, -31.43, 102.0),
        ] {
            let mut shadow = Shadow::default();
            // Rising to its top at 2.8 s: its moment is the sound's 3.0 s.
            shadow.step(T0 + 2_640_000, 0.62);
            shadow.step(T0 + 2_720_000, 0.88);
            shadow.step(T0 + 2_800_000, 0.934);
            shadow.step(T0 + 2_880_000, 0.71);
            let said = hear(&mut shadow, &sound(4.2, floor, band, tone, 1.0), T0);
            assert_eq!(said.len(), 1, "{said:?}");
            let said = &said[0];
            assert!(
                said.starts_with(
                    "lamp-voice: a hearing of the name in no line: score 0.93 bright_db "
                ) && said.ends_with(" window_ms 2992 (path=no_line)"),
                "{said}"
            );
            assert!((number(said, "bright_db") - bright).abs() < 0.2, "{said}");
            assert!((number(said, "level_db") - level).abs() < 0.2, "{said}");
            assert!((number(said, "active") - active).abs() <= 1.0, "{said}");
            // Said once: more sound says nothing more.
            assert!(hear(&mut shadow, &[0; 16_000], T0 + 4_200_000).is_empty());
        }
        // A bright burst is clearly positive and a dull one clearly negative.
        for (band, positive) in [(BRIGHT, true), (DULL, false)] {
            let mut shadow = Shadow::default();
            shadow.step(T0 + 2_800_000, 0.934);
            let said = heard_with(&mut shadow, band);
            let bright = number(&said[0], "bright_db");
            assert_eq!(bright > 20.0, positive, "{}", said[0]);
            assert_eq!(bright < -20.0, !positive, "{}", said[0]);
        }
        let mut shadow = Shadow::default();
        shadow.step(T0 + 2_800_000, 0.49);
        assert!(heard_with(&mut shadow, BRIGHT).is_empty());
        // No hearing at all: nothing.
        assert!(heard_with(&mut Shadow::default(), BRIGHT).is_empty());
    }

    /// A hearing the voice took a line for is not said: a line begun up to
    /// 0.3 s after it, one in hand, and one begun up to 2.5 s before it
    /// though it has ended. A line that was over before, or begins later,
    /// leaves it in no line.
    #[test]
    fn a_hearing_in_a_line_the_voice_took_is_not_said() {
        let top = T0 + 2_800_000;
        for (began, ended, in_it) in [
            (top + 250_000, None, true),
            (top - 1_000_000, None, true),
            (top - 6_000_000, None, true),
            (top - 2_000_000, Some(top - 1_500_000), true),
            (top - 6_000_000, Some(top - 3_000_000), false),
            (top + 400_000, None, false),
        ] {
            let mut shadow = Shadow::default();
            shadow.line_began(began);
            if let Some(ended) = ended {
                shadow.line_ended(ended);
            }
            shadow.step(top, 0.95);
            assert_eq!(
                heard_with(&mut shadow, BRIGHT).is_empty(),
                in_it,
                "{began} {ended:?}"
            );
        }
    }

    /// Only numbers are kept: at most 512 samples (32 ms, the transform's
    /// input) and 320 frames of three numbers, however long it hears.
    #[test]
    fn it_keeps_32_ms_of_samples_and_320_frames_of_numbers() {
        let mut shadow = Shadow::default();
        hear(&mut shadow, &sound(10.0, 30, BRIGHT, 60.0, 1.0), T0);
        assert_eq!((shadow.sound.len(), shadow.ring.len()), (WINDOW, RING));
    }

    /// A privacy change empties everything, a hearing in hand with it; and
    /// a break in the sound (a mute, a close, a gap) empties the frames, so
    /// a hearing after it is measured on the sound since only.
    #[test]
    fn a_privacy_change_or_a_break_in_the_sound_empties_it() {
        let mut shadow = Shadow::default();
        shadow.privacy(4);
        shadow.step(T0 + 2_800_000, 0.95);
        let whole = sound(4.2, 30, BRIGHT, 60.0, 1.0);
        assert!(hear(&mut shadow, &whole[..40_000], T0).is_empty());
        shadow.privacy(4);
        assert_eq!(shadow.ring.len(), 247);
        shadow.privacy(5);
        assert!(shadow.ring.is_empty() && shadow.sound.is_empty() && shadow.hearing.is_none());
        assert!(hear(&mut shadow, &whole[40_000..], T0 + 2_500_000).is_empty());
        // A break of 2 s after the burst: the hearing at 4.9 s has 0.6 s of
        // frames, all floor.
        let mut shadow = Shadow::default();
        assert!(hear(&mut shadow, &whole[..36_800], T0).is_empty());
        shadow.step(T0 + 4_900_000, 0.95);
        let said = hear(
            &mut shadow,
            &sound(2.0, 30, BRIGHT, 0.0, 1.0),
            T0 + 4_300_000,
        );
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].contains(" not measurable active ") && said[0].contains(" window_ms 792 "),
            "{}",
            said[0]
        );
    }

    /// Steps that come late: the moment is past by more than the ring's
    /// 0.2 s of slack, so the newest 297 frames are measured and the line
    /// says how late.
    #[test]
    fn a_hearing_told_late_is_measured_on_the_newest_frames_and_says_so() {
        let mut shadow = Shadow::default();
        let whole = sound(6.0, 30, BRIGHT, 60.0, 1.0);
        assert!(hear(&mut shadow, &whole[..64_000], T0).is_empty());
        // Its top was at 2.8 s; it is told at 4.0 s.
        shadow.step(T0 + 2_800_000, 0.95);
        let said = hear(&mut shadow, &whole[64_000..], T0 + 4_000_000);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].ends_with(" window_ms 2992 late_ms 1010 (path=no_line)"),
            "{}",
            said[0]
        );
    }

    /// The switch is `on` exactly, and in a process without it nothing
    /// runs: no state, no reader, no line.
    #[test]
    fn with_the_switch_unset_nothing_is_kept_or_written() {
        assert!(on(Some("on")));
        for off in [None, Some(""), Some("off"), Some("ON"), Some("1")] {
            assert!(!on(off), "{off:?}");
        }
        if !on(std::env::var(ENVIRONMENT).ok().as_deref()) {
            assert!(running().is_none());
            heard(&sound(0.1, 30, BRIGHT, 60.0, 1.0), T0);
            privacy(1);
            line_began(T0);
            line_ended(T0);
            assert!(running().is_none());
        }
    }
}
