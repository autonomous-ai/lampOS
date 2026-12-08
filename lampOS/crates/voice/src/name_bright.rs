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

/// The bright reader's name on the bus, which takes only `[a-z][a-z0-9_]{0,31}`
/// (a hyphen kept the reader off on build 18572, #9697).
const SUBSCRIBER: &str = "voice_name_bright";

/// The quiet path's switch (`on` exactly; off unless set; only with
/// [`ENVIRONMENT`] on): a hearing in no line the voice took is a call when
/// it is sure, or at lamp-name's bar with a bright sound ([`quiet`]).
///
/// Why (lamp-dbda's recording of 8 Dec, the first builder on #9697): 34 of
/// the 400 played calls got no line from the voice, too quiet for it to
/// open one, and the words rule opens no call without a line. With this,
/// 344 of the 400 against 326, and 24 non-call plays opened against 22;
/// the played meeting's two no-line hearings at 0.9 measured -11.5 and
/// -18.7 dB and stay closed.
pub const QUIET_ENVIRONMENT: &str = "LAMP_NAME_QUIET";
/// Sure by its score: a call with no measure asked.
pub const QUIET_SURE: f32 = 0.999;
/// lamp-name's own bar: under it the quiet path opens nothing.
pub const QUIET_SCORE: f32 = 0.9;
/// At that bar, the sound is to measure this bright or brighter.
pub const QUIET_BRIGHT_DB: f64 = -5.0;

/// Which tier of the quiet path made a hearing in no line a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quiet {
    Sure,
    Bright,
}

/// Why the quiet path left a hearing in no line closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// Under lamp-name's bar.
    UnderTheBar,
    /// Measured, and duller than [`QUIET_BRIGHT_DB`].
    Dull,
    /// Its sound was not measurable.
    NotMeasurable,
    /// It began in the lamp's own voice or within
    /// [`crate::room_floor::ECHO_TAIL_US`] after it (the floor hold's own
    /// window, #9343): the lamp saying its name is no call, at any score.
    OwnVoice,
    /// Its steps came too late for its own frames: the numbers on the line
    /// are of later sound, and no ruling is made from another sound's.
    Late,
    /// Its own window is not whole: the sound began, or broke, inside it.
    ShortWindow,
}

/// The quiet path's bars' switch: `<sure>,<bright>,<bright_db>`, read only
/// with [`QUIET_ENVIRONMENT`] on ([`QuietBars::from`]).
pub const QUIET_BARS_ENVIRONMENT: &str = "LAMP_NAME_QUIET_BARS";

/// The quiet path's bars. A tier with a bar off opens nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuietBars {
    /// Sure by its score, with no measure asked.
    pub sure: Option<f32>,
    /// The bright tier's score…
    pub bright: Option<f32>,
    /// …and how bright its sound is to measure, in dB.
    pub bright_db: Option<f64>,
}

impl QuietBars {
    /// The bars unless set: [`QUIET_SURE`], [`QUIET_SCORE`],
    /// [`QUIET_BRIGHT_DB`], as the path was built (#9742).
    pub const DEFAULT: Self = Self {
        sure: Some(QUIET_SURE),
        bright: Some(QUIET_SCORE),
        bright_db: Some(QUIET_BRIGHT_DB),
    };

    /// The bars from [`QUIET_BARS_ENVIRONMENT`]'s value: three of them,
    /// `sure,bright,bright_db`, each a number or `off`: the two scores from
    /// 0.5 to 1, the brightness from -20 to 20 dB. Unset or empty:
    /// [`Self::DEFAULT`]. Anything else is refused whole, and the default
    /// ones stand; so is a sure bar under the bright tier's score. With `bright` or `bright_db` off the bright tier is off.
    ///
    /// Why they can be set (the first builder's offline replay of
    /// lamp-dbda's 800 plays and the played meeting of 8 Dec, one lamp, not
    /// a lamp result): with the bright tier from 0.8, three more calls of
    /// 400 open (hearings in no line at 0.899, 0.860 and 0.824, measured
    /// -3.2, -4.9 and 14.4 dB), no non-call play (the only one in no line
    /// from 0.5 to 0.9 is a bare "Lamp" at 0.764), and nothing in the
    /// meeting's 0.99 h (its four hearings in no line at 0.8 or over
    /// measured -11.5, -18.7, -29.1 and -33.6 dB). From 0.6 that bare
    /// "Lamp" would open, so 0.8 is the lowest to be tried.
    pub fn from(value: Option<&str>) -> Result<Self, &'static str> {
        let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
            return Ok(Self::DEFAULT);
        };
        let bar = |text: &str, from: f64, to: f64| match text.trim() {
            "off" => Ok(None),
            number => number
                .parse::<f64>()
                .ok()
                .filter(|number| (from..=to).contains(number))
                .map(Some)
                .ok_or("a score is from 0.5 to 1, the brightness from -20 to 20, or off"),
        };
        let parts: Vec<&str> = value.split(',').collect();
        let [sure, bright, bright_db] = parts[..] else {
            return Err("not three bars");
        };
        let bars = Self {
            sure: bar(sure, 0.5, 1.0)?.map(|score| score as f32),
            bright: bar(bright, 0.5, 1.0)?.map(|score| score as f32),
            bright_db: bar(bright_db, -20.0, 20.0)?,
        };
        // Sure under the bright tier's score would open every hearing from
        // it with no measure asked, the bright tier's bars notwithstanding.
        if let (Some(sure), Some(bright)) = (bars.sure, bars.bright)
            && sure < bright
        {
            return Err("the sure bar is under the bright tier's score");
        }
        Ok(bars)
    }

    /// The bars as the journal says them.
    pub fn told(&self) -> String {
        fn told<T: ToString>(bar: Option<T>) -> String {
            bar.map_or("off".to_owned(), |bar| bar.to_string())
        }
        format!(
            "sure={} bright={} bright_db={}",
            told(self.sure),
            told(self.bright),
            told(self.bright_db)
        )
    }
}

/// The quiet path's ruling on a hearing in no line, from all it knows:
/// `own`, whether it began in the lamp's own voice or its tail; its top
/// score; and its measure, which counts only when it is of the hearing's
/// own whole window (`frames` of [`FRAMES`], and not `late`). Sure needs no
/// measure; the lamp's own voice is never a call. At the default bars.
pub fn quiet_ruled(
    score: f32,
    bright: Bright,
    frames: usize,
    late: bool,
    own: bool,
) -> Result<Quiet, Closed> {
    quiet_ruled_by(score, bright, frames, late, own, &QuietBars::DEFAULT)
}

/// [`quiet_ruled`], at `bars`.
pub fn quiet_ruled_by(
    score: f32,
    bright: Bright,
    frames: usize,
    late: bool,
    own: bool,
    bars: &QuietBars,
) -> Result<Quiet, Closed> {
    if own {
        return Err(Closed::OwnVoice);
    }
    if bars.sure.is_some_and(|sure| score >= sure) {
        return Ok(Quiet::Sure);
    }
    if !bars.bright.is_some_and(|bar| score >= bar) || bars.bright_db.is_none() {
        return Err(Closed::UnderTheBar);
    }
    if late {
        return Err(Closed::Late);
    }
    if frames < FRAMES {
        return Err(Closed::ShortWindow);
    }
    quiet_by(score, bright, bars)
}

/// The quiet path's rule on a hearing in no line: its top score and its
/// sound's measure. At the default bars.
pub fn quiet(score: f32, bright: Bright) -> Result<Quiet, Closed> {
    quiet_by(score, bright, &QuietBars::DEFAULT)
}

/// [`quiet`], at `bars`. With the bright tier off, a hearing that is not
/// sure is under the bar.
pub fn quiet_by(score: f32, bright: Bright, bars: &QuietBars) -> Result<Quiet, Closed> {
    if bars.sure.is_some_and(|sure| score >= sure) {
        return Ok(Quiet::Sure);
    }
    let (Some(bar), Some(least_db)) = (bars.bright, bars.bright_db) else {
        return Err(Closed::UnderTheBar);
    };
    if score < bar {
        return Err(Closed::UnderTheBar);
    }
    match bright {
        Bright::Measured { bright_db, .. } if bright_db >= least_db => Ok(Quiet::Bright),
        Bright::Measured { .. } => Err(Closed::Dull),
        Bright::NotMeasurable { .. } => Err(Closed::NotMeasurable),
    }
}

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
    line_ruled(score, bright, frames, late_ms, None)
}

/// [`line`], with the quiet path's ruling when that path is on: which tier
/// opened the call, or why it stayed closed.
pub fn line_ruled(
    score: f32,
    bright: Bright,
    frames: usize,
    late_ms: Option<u64>,
    ruled: Option<Result<Quiet, Closed>>,
) -> String {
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
    let ruled = match ruled {
        None => "",
        Some(Ok(Quiet::Sure)) => " quiet=call_sure",
        Some(Ok(Quiet::Bright)) => " quiet=call_bright",
        Some(Err(Closed::UnderTheBar)) => " quiet=closed_under_the_bar",
        Some(Err(Closed::Dull)) => " quiet=closed_dull",
        Some(Err(Closed::NotMeasurable)) => " quiet=closed_not_measurable",
        Some(Err(Closed::OwnVoice)) => " quiet=closed_own_voice",
        Some(Err(Closed::Late)) => " quiet=closed_late",
        Some(Err(Closed::ShortWindow)) => " quiet=closed_short_window",
    };
    format!(
        "lamp-voice: a hearing of the name in no line: score {score:.2} {measured} window_ms {window_ms}{late}{ruled} (path=no_line)"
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
    /// The quiet path is on ([`QUIET_ENVIRONMENT`]): a hearing in no line
    /// is ruled, not only measured.
    quiet: Option<QuietBars>,
    /// When the lamp's own voice last sounded ([`Self::sounding`]).
    sounded_us: Option<u64>,
    /// Steps for sound heard by then count for nothing: a break in the
    /// microphone's sound, or a privacy change, came after it.
    fenced_us: Option<u64>,
}

/// What the shadow says of a hearing in no line when it is over: the
/// journal's line and, with the quiet path on and the hearing ruled a call,
/// the call (its top score and when its first step was heard).
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub line: String,
    pub call: Option<(f32, u64)>,
}

impl Shadow {
    /// With the quiet path on.
    pub fn ruling_quiet_calls(self) -> Self {
        self.ruling_quiet_calls_by(QuietBars::DEFAULT)
    }

    /// With the quiet path on, at `bars`.
    pub fn ruling_quiet_calls_by(mut self, bars: QuietBars) -> Self {
        self.quiet = Some(bars);
        self
    }

    /// Everything kept goes: a privacy change, a mute, a close.
    pub fn forget(&mut self) {
        *self = Self {
            privacy: self.privacy,
            quiet: self.quiet,
            sounded_us: self.sounded_us,
            // A step for sound from before this is of what was forgotten.
            fenced_us: self.fenced_us.max(self.last_block_us),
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

    /// The lamp's own voice sounds at `at_us`: a hearing begun in it, or
    /// within [`crate::room_floor::ECHO_TAIL_US`] after it, is its own and
    /// no quiet call (the floor hold's rule, #9343).
    pub fn sounding(&mut self, at_us: u64) {
        self.sounded_us = self.sounded_us.max(Some(at_us));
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
        if score < SCORE_LEAST || self.fenced_us.is_some_and(|fenced| at_us <= fenced) {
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
    pub fn block(&mut self, samples: &[i16], at_us: u64) -> Option<Said> {
        if self
            .last_block_us
            .is_some_and(|last| at_us.saturating_sub(last) > BREAK_US || at_us < last)
        {
            // A break in the sound: frames across it would be of no one
            // stretch, and a mute or a close keeps nothing: not the
            // hearing in hand, measured already or sure, and no step still
            // to come for sound from before it.
            self.sound.clear();
            self.ring.clear();
            self.hearing = None;
            self.fenced_us = self.fenced_us.max(Some(at_us));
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
    fn due(&mut self, now_us: u64) -> Option<Said> {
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
        if self.in_a_line(&hearing) {
            return None;
        }
        let own = self.sounded_us.is_some_and(|sounded| {
            hearing.first_us <= sounded.saturating_add(crate::room_floor::ECHO_TAIL_US)
        });
        let ruled = self
            .quiet
            .map(|bars| quiet_ruled_by(hearing.top, bright, frames, late_ms.is_some(), own, &bars));
        Some(Said {
            line: line_ruled(hearing.top, bright, frames, late_ms, ruled),
            call: ruled
                .and_then(Result::ok)
                .map(|_| (hearing.top, hearing.first_us)),
        })
    }
}

/// Whether the switch is on, from its value: `on` exactly.
pub fn on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// What runs, from the two switches' values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Nothing: the words rule is off.
    Off,
    /// Nothing, and the quiet path's switch is set without the words rule.
    QuietAlone,
    /// The shadow measure and its line.
    Shadow,
    /// The measure, and the quiet path's calls.
    Quiet,
    /// The measure alone: the quiet path's switch is on, but the second
    /// route could not act on its calls ([`consumer`]), so none is ruled.
    QuietNoConsumer,
}

/// The quiet path's line at start: what opens a call, with the bars in
/// force (`quiet=` and numbers).
pub fn quiet_said(bars: &QuietBars) -> String {
    format!(
        "lamp-voice: a hearing of the name in no line is a call when its score is at the sure bar or over, or at the bright bar or over with its own whole window measured at the brightness bar or brighter; never one begun in the lamp's own voice or 1.5 s after it; nothing else opens one, and no sound is kept or sent for it: quiet={} ({QUIET_ENVIRONMENT}, {QUIET_BARS_ENVIRONMENT})",
        bars.told().replace(' ', ",")
    )
}

/// Whether the second route can act on a quiet call: only with the one
/// simple rule (`LAMP_SIMPLE_CALL`) and a heard call taking the next line
/// (`LAMP_HEARD_CALL_TAKES_NEXT_LINE`), each `on` exactly.
pub fn consumer(simple_call: Option<&str>, takes_next_line: Option<&str>) -> bool {
    on(simple_call) && on(takes_next_line)
}

/// What `words` ([`ENVIRONMENT`]) and `quiet` ([`QUIET_ENVIRONMENT`]) ask for.
pub fn mode(words: Option<&str>, quiet: Option<&str>, consumer: bool) -> Mode {
    match (on(words), on(quiet)) {
        (false, false) => Mode::Off,
        (false, true) => Mode::QuietAlone,
        (true, false) => Mode::Shadow,
        (true, true) if consumer => Mode::Quiet,
        (true, true) => Mode::QuietNoConsumer,
    }
}

/// [`mode`], from this process's environment.
pub fn mode_here() -> Mode {
    let value = |name: &str| std::env::var(name).ok();
    mode(
        value(ENVIRONMENT).as_deref(),
        value(QUIET_ENVIRONMENT).as_deref(),
        consumer(
            value(crate::second_provider::SIMPLE_CALL_ENVIRONMENT).as_deref(),
            value(crate::second_provider::HEARD_CALL_TAKES_NEXT_ENVIRONMENT).as_deref(),
        ),
    )
}

/// The running parts: the shadow, and with the quiet path on where its
/// calls are said (`name/quiet`).
struct Running {
    shadow: std::sync::Mutex<Shadow>,
    calls: Option<std::sync::Mutex<lamp_bus::Publisher>>,
}

/// The running shadow, if the words rule is on: made at the first call,
/// with a reader of lamp-name's steps from the bus. None with it unset, or
/// with no bus to read the steps from (said once).
fn running() -> Option<&'static Running> {
    static RUNNING: std::sync::OnceLock<Option<Running>> = std::sync::OnceLock::new();
    RUNNING
        .get_or_init(|| {
            let asked = mode_here();
            if asked == Mode::QuietNoConsumer {
                eprintln!(
                    "lamp-voice: {QUIET_ENVIRONMENT} is on but rules no call: the second route acts on one only with {}=on and {}=on",
                    crate::second_provider::SIMPLE_CALL_ENVIRONMENT,
                    crate::second_provider::HEARD_CALL_TAKES_NEXT_ENVIRONMENT
                );
            }
            if asked == Mode::QuietAlone {
                eprintln!(
                    "lamp-voice: {QUIET_ENVIRONMENT} is set without {ENVIRONMENT}=on: it does nothing"
                );
            }
            if matches!(asked, Mode::Off | Mode::QuietAlone) {
                return None;
            }
            let root = std::env::var_os(lamp_bus::ROOT_VARIABLE)
                .filter(|root| !root.is_empty())
                .unwrap_or_else(|| lamp_bus::DEFAULT_ROOT.into());
            let bus = lamp_bus::Bus::new(std::path::Path::new(&root));
            let steps = bus.as_ref().map_err(|why| why.to_string()).and_then(|bus| {
                bus.subscribe_typed(
                    lamp_msgs::NameHeard::STEP_TOPIC,
                    SUBSCRIBER,
                    lamp_msgs::NameHeard::TYPE,
                )
                .map_err(|why| why.to_string())
            });
            let reader = steps.and_then(|steps| {
                std::thread::Builder::new()
                    .name("lamp-voice-name-bright".to_owned())
                    .spawn(move || read(steps))
                    .map_err(|why| why.to_string())
            });
            if let Err(why) = reader {
                eprintln!(
                    "lamp-voice: a hearing of the name in no line is not measured: lamp-name's steps cannot be read: {why} ({ENVIRONMENT})"
                );
                return None;
            }
            eprintln!(
                "lamp-voice: a hearing of the name in no line is measured for how bright its sound is and said in the journal, numbers only: three numbers a 10 ms frame are kept for 3.2 s, never sound; it opens nothing ({ENVIRONMENT})"
            );
            let mut shadow = Shadow::default();
            let mut calls = None;
            if asked == Mode::Quiet {
                let publisher = bus.as_ref().map_err(|why| why.to_string()).and_then(|bus| {
                    bus.publisher_declared(
                        lamp_msgs::NameHeard::QUIET_TOPIC,
                        &lamp_msgs::NameHeard::declaration(),
                        "voice",
                    )
                    .map_err(|why| why.to_string())
                });
                match publisher {
                    Ok(publisher) => {
                        let given = std::env::var(QUIET_BARS_ENVIRONMENT).ok();
                        let bars = QuietBars::from(given.as_deref()).unwrap_or_else(|why| {
                            eprintln!(
                                "lamp-voice: {QUIET_BARS_ENVIRONMENT} is refused ({why}): the default bars stand"
                            );
                            QuietBars::DEFAULT
                        });
                        eprintln!("{}", quiet_said(&bars));
                        shadow = shadow.ruling_quiet_calls_by(bars);
                        calls = Some(std::sync::Mutex::new(publisher));
                    }
                    Err(why) => eprintln!(
                        "lamp-voice: the quiet path is off: its calls cannot be said on the bus: {why} ({QUIET_ENVIRONMENT})"
                    ),
                }
            }
            Some(Running {
                shadow: std::sync::Mutex::new(shadow),
                calls,
            })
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
                if let Some(running) = running()
                    && let Ok(mut shadow) = running.shadow.lock()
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
/// with the quiet path on, a hearing it rules a call is said on
/// `name/quiet`. Unset, nothing at all is done.
pub fn heard(samples: &[i16], at_us: u64) {
    let Some(running) = running() else {
        return;
    };
    let said = running
        .shadow
        .lock()
        .ok()
        .and_then(|mut shadow| shadow.block(samples, at_us));
    let Some(said) = said else {
        return;
    };
    eprintln!("{}", said.line);
    if let Some((score, began_us)) = said.call
        && let Some(calls) = &running.calls
        && let Ok(mut calls) = calls.lock()
    {
        let now_us = lamp_ipc::monotonic_us();
        let call = lamp_msgs::NameHeard {
            score: score.clamp(0.0, 1.0),
            ago_ms: u32::try_from(now_us.saturating_sub(began_us) / 1_000).unwrap_or(u32::MAX),
        };
        if let Err(why) = calls.publish_json(now_us, &call) {
            eprintln!(
                "lamp-voice: a quiet call could not be said on the bus: {why} ({QUIET_ENVIRONMENT})"
            );
        }
    }
}

/// The microphone's privacy generation, of each frame the coordinator
/// takes: a change empties everything kept.
pub fn privacy(generation: u64) {
    if let Some(running) = running()
        && let Ok(mut shadow) = running.shadow.lock()
    {
        shadow.privacy(generation);
    }
}

/// The lamp's own voice sounds at `at_us` ([`Shadow::sounding`]).
pub fn sounding(at_us: u64) {
    if let Some(running) = running()
        && let Ok(mut shadow) = running.shadow.lock()
    {
        shadow.sounding(at_us);
    }
}

/// The voice took a line whose first sound was heard at `began_us`.
pub fn line_began(began_us: u64) {
    if let Some(running) = running()
        && let Ok(mut shadow) = running.shadow.lock()
    {
        shadow.line_began(began_us);
    }
}

/// The line in hand ended at `ended_us`.
pub fn line_ended(ended_us: u64) {
    if let Some(running) = running()
        && let Ok(mut shadow) = running.shadow.lock()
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

    thread_local! {
        /// The calls the quiet path made in this test's `hear`s.
        static CALLS: std::cell::RefCell<Vec<(f32, u64)>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    fn calls() -> Vec<(f32, u64)> {
        CALLS.with(|calls| std::mem::take(&mut *calls.borrow_mut()))
    }

    /// `samples` heard block by block, the first sample at `from_us`: every
    /// line the shadow wrote.
    fn hear(shadow: &mut Shadow, samples: &[i16], from_us: u64) -> Vec<String> {
        samples
            .chunks(BLOCK)
            .enumerate()
            .filter_map(|(index, block)| {
                shadow.block(block, from_us + BLOCK_US * (index as u64 + 1))
            })
            .map(|said| {
                CALLS.with(|calls| calls.borrow_mut().extend(said.call));
                said.line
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
        // Its step comes as its sound does, after the break: one told
        // before the sound came back would go with the break.
        let after = sound(2.0, 30, BRIGHT, 0.0, 1.0);
        assert!(hear(&mut shadow, &after[..9_600], T0 + 4_300_000).is_empty());
        shadow.step(T0 + 4_900_000, 0.95);
        let said = hear(&mut shadow, &after[9_600..], T0 + 4_900_000);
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

    /// The quiet path's rule: sure at 0.999 whatever the sound; at 0.9 with
    /// a sound at -5.0 dB or brighter; -5.1 closed; not measurable closed;
    /// under 0.9 closed however bright.
    #[test]
    fn the_quiet_path_opens_by_its_two_tiers_and_nothing_else() {
        let measured = |bright_db: f64| Bright::Measured {
            bright_db,
            level_db: -40.0,
            active: 60,
        };
        let unmeasured = Bright::NotMeasurable { active: 3 };
        for sound in [measured(-30.0), measured(10.0), unmeasured] {
            assert_eq!(quiet(0.999, sound), Ok(Quiet::Sure));
            assert_eq!(quiet(1.0, sound), Ok(Quiet::Sure));
            assert_eq!(quiet(0.899, sound), Err(Closed::UnderTheBar));
            assert_eq!(quiet(0.5, sound), Err(Closed::UnderTheBar));
        }
        for score in [0.9, 0.95, 0.9989] {
            assert_eq!(quiet(score, measured(-5.0)), Ok(Quiet::Bright));
            assert_eq!(quiet(score, measured(7.8)), Ok(Quiet::Bright));
            assert_eq!(quiet(score, measured(-5.1)), Err(Closed::Dull));
            assert_eq!(quiet(score, measured(-18.7)), Err(Closed::Dull));
            assert_eq!(quiet(score, unmeasured), Err(Closed::NotMeasurable));
        }
        // The line says the tier or why not, and no more than numbers.
        assert_eq!(
            line_ruled(0.93, measured(7.84), FRAMES, None, Some(Ok(Quiet::Bright))),
            "lamp-voice: a hearing of the name in no line: score 0.93 bright_db 7.8 level_db -40.0 active 60 window_ms 2992 quiet=call_bright (path=no_line)"
        );
        assert_eq!(
            line_ruled(
                0.93,
                unmeasured,
                FRAMES,
                None,
                Some(Err(Closed::NotMeasurable))
            ),
            "lamp-voice: a hearing of the name in no line: score 0.93 not measurable active 3 window_ms 2992 quiet=closed_not_measurable (path=no_line)"
        );
        // With the path off the line is #9739's own, to the letter.
        assert_eq!(
            line_ruled(0.93, measured(7.84), FRAMES, None, None),
            line(0.93, measured(7.84), FRAMES, None)
        );
    }

    /// Through the running state: a hearing in no line at 0.93 with a
    /// bright sound is a call, said once, with its score and its first
    /// step's time; a dull one is not; one in a floor alone is not; a sure
    /// one is, dull or not; one under 0.9 is not; one in a line is not.
    #[test]
    fn a_quiet_call_is_said_for_a_bright_or_sure_hearing_in_no_line_only() {
        let first = T0 + 2_720_000;
        let top = T0 + 2_800_000;
        let both = (200.0, 6_500.0);
        for (band, tone, score, line_began, ruled, call) in [
            (both, 60.0, 0.93, None, "quiet=call_bright", true),
            (BRIGHT, 60.0, 0.93, None, "quiet=call_bright", true),
            (DULL, 60.0, 0.93, None, "quiet=closed_dull", false),
            (DULL, 60.0, 0.9995, None, "quiet=call_sure", true),
            (both, 0.0, 0.93, None, "quiet=closed_not_measurable", false),
            (both, 0.0, 0.9995, None, "quiet=call_sure", true),
            (
                BRIGHT,
                60.0,
                0.89,
                None,
                "quiet=closed_under_the_bar",
                false,
            ),
            (BRIGHT, 60.0, 0.93, Some(top - 1_000_000), "", false),
            (BRIGHT, 60.0, 0.9995, Some(top + 200_000), "", false),
        ] {
            calls();
            let mut shadow = Shadow::default().ruling_quiet_calls();
            if let Some(began) = line_began {
                shadow.line_began(began);
            }
            shadow.step(first, 0.6);
            shadow.step(top, score);
            let said = hear(&mut shadow, &sound(4.2, 30, band, tone, 1.0), T0);
            let what = format!("{band:?} {tone} {score} {line_began:?}: {said:?}");
            if line_began.is_some() {
                assert!(said.is_empty(), "{what}");
            } else {
                assert_eq!(said.len(), 1, "{what}");
                assert!(
                    said[0].ends_with(&format!(" {ruled} (path=no_line)")),
                    "{what}"
                );
            }
            assert_eq!(
                calls(),
                if call { vec![(score, first)] } else { vec![] },
                "{what}"
            );
        }
    }

    /// With the quiet path off, the same hearings are measured and said as
    /// in #9739, bit for bit, and none is a call.
    #[test]
    fn with_the_quiet_path_off_no_hearing_is_a_call_and_the_line_is_unchanged() {
        for (band, score) in [(BRIGHT, 0.93), (DULL, 0.9995), ((200.0, 6_500.0), 0.95)] {
            calls();
            let whole = sound(4.2, 30, band, 60.0, 1.0);
            let mut off = Shadow::default();
            off.step(T0 + 2_800_000, score);
            let said_off = hear(&mut off, &whole, T0);
            assert_eq!(calls(), vec![], "{band:?} {score}");
            let mut on = Shadow::default().ruling_quiet_calls();
            on.step(T0 + 2_800_000, score);
            let said_on = hear(&mut on, &whole, T0);
            assert_eq!(said_off.len(), 1);
            assert!(!said_off[0].contains("quiet="), "{}", said_off[0]);
            // The path on adds its ruling and changes nothing else.
            let ruling = said_on[0].split(" quiet=").nth(1).unwrap();
            let ruling = format!(" quiet={}", ruling.split(' ').next().unwrap());
            assert_eq!(said_on[0].replace(&ruling, ""), said_off[0]);
        }
        calls();
    }

    /// A mute, a close or a privacy change opens nothing: the hearing in
    /// hand goes with the numbers, and a hearing whose sound was broken off
    /// is not measurable.
    #[test]
    fn a_privacy_change_or_a_muted_microphone_opens_no_quiet_call() {
        calls();
        let whole = sound(4.2, 30, BRIGHT, 60.0, 1.0);
        // The privacy generation changes after the call was said, before
        // the hearing is over.
        let mut shadow = Shadow::default().ruling_quiet_calls();
        shadow.privacy(4);
        shadow.step(T0 + 2_800_000, 0.93);
        assert!(hear(&mut shadow, &whole[..52_800], T0).is_empty());
        shadow.privacy(5);
        assert!(hear(&mut shadow, &whole[52_800..], T0 + 3_300_000).is_empty());
        assert_eq!(calls(), vec![]);
        // A step for sound from before the change, come after it, counts
        // for nothing either.
        shadow.step(T0 + 3_250_000, 0.9995);
        assert!(shadow.hearing.is_none());
        // Muted through the call: no block comes, so nothing is kept, and
        // when sound comes back the hearing is gone with the break, said
        // in no line and no call, bright or sure.
        for score in [0.93, 0.9995] {
            let mut shadow = Shadow::default().ruling_quiet_calls();
            assert!(hear(&mut shadow, &whole[..8_000], T0).is_empty());
            shadow.step(T0 + 2_800_000, score);
            let said = hear(&mut shadow, &whole[52_800..], T0 + 3_300_000);
            assert!(said.is_empty(), "{score}: {said:?}");
            assert_eq!(calls(), vec![], "{score}");
        }
    }

    /// Asleep, the coordinator takes no block and cuts no line: a name
    /// heard just before the lamp slept, or its steps come late, is no call
    /// when it wakes, however long after.
    #[test]
    fn a_hearing_from_before_the_lamp_slept_opens_no_quiet_call_when_it_wakes() {
        calls();
        let whole = sound(4.2, 30, BRIGHT, 60.0, 1.0);
        for score in [0.93, 0.9995] {
            let mut shadow = Shadow::default().ruling_quiet_calls();
            shadow.step(T0 + 2_800_000, score);
            // Measured already, 0.5 s before it would be over; then asleep.
            assert!(hear(&mut shadow, &whole[..52_800], T0).is_empty());
            let woke = T0 + 600_000_000;
            // A step of that hearing still on the bus at the wake.
            let mut said = hear(&mut shadow, &whole[..1_600], woke);
            shadow.step(T0 + 2_880_000, score);
            said.extend(hear(&mut shadow, &whole, woke + 100_000));
            assert!(said.is_empty(), "{score}: {said:?}");
            assert_eq!(calls(), vec![], "{score}");
        }
    }

    /// Reviewer-three's probes on #9742. A break in the microphone's blocks
    /// drops the hearing in hand with its measure already taken, bright or
    /// sure; and a hearing whose steps came too late for its own frames
    /// borrows no later sound's brightness.
    #[test]
    fn review_gap_cancels_an_already_measured_bright_hearing() {
        calls();
        let mut shadow = Shadow::default().ruling_quiet_calls();
        let whole = sound(4.2, 30, BRIGHT, 60.0, 1.0);
        shadow.step(T0 + 2_800_000, 0.93);
        assert!(hear(&mut shadow, &whole[..52_800], T0).is_empty());
        assert!(matches!(
            shadow.hearing.as_ref().unwrap().taken,
            Some((Bright::Measured { .. }, _, _))
        ));
        // 700ms without microphone blocks; old measurement must not survive.
        let said = shadow.block(&[0; BLOCK], T0 + 4_000_000);
        assert!(
            said.as_ref().is_none_or(|said| said.call.is_none()),
            "gap resumed with {said:?}"
        );
        assert!(said.is_none() && shadow.hearing.is_none());
    }

    #[test]
    fn review_gap_cancels_a_sure_hearing_too() {
        let mut shadow = Shadow::default().ruling_quiet_calls();
        shadow.block(&[0; BLOCK], T0);
        shadow.step(T0 + 100_000, 0.9995);
        let said = shadow.block(&[0; BLOCK], T0 + 2_000_000);
        assert!(
            said.as_ref().is_none_or(|said| said.call.is_none()),
            "gap resumed with {said:?}"
        );
        assert!(said.is_none() && shadow.hearing.is_none());
    }

    #[test]
    fn review_delayed_hearing_cannot_borrow_later_unrelated_brightness() {
        calls();
        let mut shadow = Shadow::default().ruling_quiet_calls();
        // The named event's own window is dull and should close at 0.93.
        let dull = sound(4.0, 30, DULL, 60.0, 1.0);
        assert!(measured(measure(&frames(&dull[..48_000]))).0 < -5.0);
        assert!(hear(&mut shadow, &dull, T0).is_empty());
        // Continuous capture then contains unrelated bright sound.
        assert!(
            hear(
                &mut shadow,
                &sound(4.0, 30, BRIGHT, 60.0, 1.0),
                T0 + 4_000_000
            )
            .is_empty()
        );
        shadow.step(T0 + 2_800_000, 0.93);
        let said = shadow.block(&[0; BLOCK], T0 + 8_010_000);
        assert!(
            said.as_ref().is_none_or(|said| said.call.is_none()),
            "old dull hearing borrowed new sound: {said:?}"
        );
        // The line keeps the later sound's numbers as a diagnostic, and
        // says the ruling was closed for being late.
        let line = said.unwrap().line;
        assert!(line.contains(" late_ms 5010 quiet=closed_late "), "{line}");
    }

    /// The bright tier rules only on the hearing's own whole window: 297
    /// frames ending 0.2 s after its top step, and not late. Sure needs no
    /// window.
    #[test]
    fn the_bright_tier_needs_the_hearings_own_whole_window() {
        let bright = Bright::Measured {
            bright_db: 9.0,
            level_db: -40.0,
            active: 80,
        };
        assert_eq!(
            quiet_ruled(0.93, bright, FRAMES, false, false),
            Ok(Quiet::Bright)
        );
        assert_eq!(
            quiet_ruled(0.93, bright, FRAMES, true, false),
            Err(Closed::Late)
        );
        assert_eq!(
            quiet_ruled(0.93, bright, FRAMES - 1, false, false),
            Err(Closed::ShortWindow)
        );
        for (frames, late) in [(FRAMES, true), (40, false), (0, false)] {
            assert_eq!(
                quiet_ruled(0.9995, bright, frames, late, false),
                Ok(Quiet::Sure)
            );
            assert_eq!(
                quiet_ruled(0.89, bright, frames, late, false),
                Err(Closed::UnderTheBar)
            );
        }
        // Through the state: the sound began 1 s before the hearing's top.
        calls();
        for (score, ruled, call) in [
            (0.93, "quiet=closed_short_window", false),
            (0.9995, "quiet=call_sure", true),
        ] {
            let mut shadow = Shadow::default().ruling_quiet_calls();
            shadow.step(T0 + 1_000_000, score);
            let said = hear(&mut shadow, &sound(4.2, 30, BRIGHT, 60.0, 1.0), T0);
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(
                said[0].ends_with(&format!(" {ruled} (path=no_line)")),
                "{}",
                said[0]
            );
            assert_eq!(calls().len(), usize::from(call), "{score}");
        }
    }

    /// Reviewer-lead's P2 on #9742: a hearing begun in the lamp's own voice,
    /// or within 1.5 s after it, is never a quiet call, bright or sure (the
    /// floor hold's window, #9343); one begun 1.6 s after is ruled as before.
    #[test]
    fn a_hearing_begun_in_the_lamps_own_voice_or_its_tail_is_no_quiet_call() {
        calls();
        let first = T0 + 2_720_000;
        let top = T0 + 2_800_000;
        let whole = sound(4.2, 30, BRIGHT, 60.0, 1.0);
        for score in [0.93, 0.9995] {
            for (sounded, closed) in [
                // The lamp is speaking as the name is heard, and on.
                (vec![first - 400_000, first, top + 300_000], true),
                // Its voice ended 1.0 s before the hearing began.
                (vec![first - 3_000_000, first - 1_000_000], true),
                (vec![first - 1_500_000], true),
                // 1.6 s before: ruled as before.
                (vec![first - 3_000_000, first - 1_600_000], false),
                (vec![], false),
            ] {
                let mut shadow = Shadow::default().ruling_quiet_calls();
                for at in &sounded {
                    shadow.sounding(*at);
                }
                shadow.step(first, 0.6);
                shadow.step(top, score);
                let said = hear(&mut shadow, &whole, T0);
                let what = format!("{score} {sounded:?}: {said:?}");
                assert_eq!(said.len(), 1, "{what}");
                if closed {
                    assert!(
                        said[0].ends_with(" quiet=closed_own_voice (path=no_line)"),
                        "{what}"
                    );
                    assert_eq!(calls(), vec![], "{what}");
                } else {
                    assert!(said[0].contains(" quiet=call_"), "{what}");
                    assert_eq!(calls(), vec![(score, first)], "{what}");
                }
            }
        }
        assert_eq!(
            quiet_ruled(1.0, Bright::NotMeasurable { active: 0 }, 0, false, true),
            Err(Closed::OwnVoice)
        );
        // With the path off the lamp's voice changes nothing of the line.
        let mut off = Shadow::default();
        off.sounding(top);
        off.step(top, 0.93);
        let said = hear(&mut off, &whole, T0);
        assert!(said.len() == 1 && !said[0].contains("quiet="), "{said:?}");
    }

    /// `LAMP_NAME_QUIET` is `on` exactly and does nothing without
    /// `LAMP_NAME_WORDS=on`.
    /// The bus takes a subscriber's name only as `[a-z][a-z0-9_]{0,31}`; with
    /// a hyphen (`voice-name-bright` on build 18572, #9697) the bright reader
    /// was refused and a hearing of the name in no line went unmeasured.
    #[test]
    fn the_bright_reader_subscribes_under_a_name_the_bus_takes() {
        // Short: a subscriber's socket path must fit a Unix socket address.
        let root = std::path::PathBuf::from("/tmp").join(format!("lvb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let taken = lamp_bus::Bus::new(&root).unwrap().subscribe_typed(
            lamp_msgs::NameHeard::STEP_TOPIC,
            SUBSCRIBER,
            lamp_msgs::NameHeard::TYPE,
        );
        let taken = taken.map(|_| ()).map_err(|why| why.to_string());
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(taken, Ok(()), "the bus refuses {SUBSCRIBER:?}");
    }

    #[test]
    fn the_quiet_paths_switch_needs_the_words_rules() {
        for consumer in [true, false] {
            assert_eq!(mode(None, None, consumer), Mode::Off);
            assert_eq!(mode(Some("on"), None, consumer), Mode::Shadow);
            assert_eq!(mode(None, Some("on"), consumer), Mode::QuietAlone);
            assert_eq!(mode(Some("off"), Some("on"), consumer), Mode::QuietAlone);
        }
        assert_eq!(mode(Some("on"), Some("on"), true), Mode::Quiet);
        // The second route acts on a quiet call only with both of its
        // switches: without, none is ruled.
        assert_eq!(mode(Some("on"), Some("on"), false), Mode::QuietNoConsumer);
        assert!(consumer(Some("on"), Some("on")));
        for (simple, next) in [
            (None, Some("on")),
            (Some("on"), None),
            (Some("1"), Some("on")),
            (Some("on"), Some("true")),
            (None, None),
        ] {
            assert!(!consumer(simple, next), "{simple:?} {next:?}");
        }
        for not_on in ["", "off", "ON", "1", "true"] {
            assert_eq!(
                mode(Some("on"), Some(not_on), true),
                Mode::Shadow,
                "{not_on:?}"
            );
            assert_eq!(mode(Some(not_on), None, true), Mode::Off, "{not_on:?}");
        }
    }

    /// `LAMP_NAME_QUIET_BARS`: three bars, each a number or `off`; unset or
    /// empty the path's own; a value that does not parse is refused whole.
    #[test]
    fn the_quiet_paths_bars_are_the_default_ones_unless_three_are_given() {
        let default = QuietBars::DEFAULT;
        assert_eq!(
            (default.sure, default.bright, default.bright_db),
            (Some(0.999), Some(0.9), Some(-5.0))
        );
        for unset in [None, Some(""), Some("  ")] {
            assert_eq!(QuietBars::from(unset), Ok(default), "{unset:?}");
        }
        assert_eq!(QuietBars::from(Some("0.999,0.9,-5.0")), Ok(default));
        assert_eq!(QuietBars::from(Some("0.999, 0.9 ,-5")), Ok(default));
        let set = QuietBars::from(Some("0.999,0.8,-5")).unwrap();
        assert_eq!(
            (set.sure, set.bright, set.bright_db),
            (Some(0.999), Some(0.8), Some(-5.0))
        );
        let only_sure = QuietBars::from(Some("0.999,off,-5")).unwrap();
        assert_eq!(only_sure.bright, None);
        assert_eq!(
            QuietBars::from(Some("off,1,20")),
            Ok(QuietBars {
                sure: None,
                bright: Some(1.0),
                bright_db: Some(20.0)
            })
        );
        for not in [
            "on",
            "0.999",
            "0.999,0.9",
            "0.999,0.9,-5,1",
            "0.999,0.49,-5",
            "1.01,0.9,-5",
            "0.999,0.9,-20.5",
            "0.999,0.9,21",
            "0.999,0.9,dull",
            "NaN,0.9,-5",
            "0.999,0.9,OFF",
            "0.999,,-5",
        ] {
            assert!(QuietBars::from(Some(not)).is_err(), "{not:?}");
        }
        // A sure bar under the bright tier's score would open every hearing
        // from it with no measure asked: refused whole, with its own reason,
        // so the default bars stand (the Reviewer-lead's P3 on #9751).
        for under in ["0.8,0.9,-5", "0.5,1,0", "0.899,0.9,-5", "0.8,0.9,off"] {
            assert_eq!(
                QuietBars::from(Some(under)),
                Err("the sure bar is under the bright tier's score"),
                "{under:?}"
            );
        }
        // At it or over, or with either of the two off, there is no such
        // order to break.
        for kept in ["0.9,0.9,-5", "0.999,0.8,-5", "off,0.8,-5", "0.8,off,-5"] {
            assert!(QuietBars::from(Some(kept)).is_ok(), "{kept:?}");
        }
        // The line at start names the bars in force: numbers and `off`.
        assert!(quiet_said(&default).contains(": quiet=sure=0.999,bright=0.9,bright_db=-5 ("));
        assert!(quiet_said(&only_sure).contains(": quiet=sure=0.999,bright=off,bright_db=-5 ("));
    }

    /// At the default bars every verdict is #9742's; with the bright tier
    /// from 0.8 a hearing at 0.85 and 0 dB opens; with it off only sure does.
    #[test]
    fn the_quiet_paths_bars_move_its_tiers_and_nothing_else() {
        let measured = |bright_db: f64| Bright::Measured {
            bright_db,
            level_db: -40.0,
            active: 60,
        };
        let unmeasured = Bright::NotMeasurable { active: 3 };
        let default = QuietBars::DEFAULT;
        let wide = QuietBars::from(Some("0.999,0.8,-5")).unwrap();
        let only_sure = QuietBars::from(Some("0.999,off,-5")).unwrap();
        let no_db = QuietBars::from(Some("0.999,0.8,off")).unwrap();
        let none = QuietBars::from(Some("off,off,off")).unwrap();
        // The defaults, over a grid: the same as the path as built.
        for score in [0.5, 0.79, 0.8, 0.85, 0.899, 0.9, 0.95, 0.9989, 0.999, 1.0] {
            for sound in [
                measured(-18.7),
                measured(-5.1),
                measured(-5.0),
                measured(0.0),
                unmeasured,
            ] {
                assert_eq!(quiet_by(score, sound, &default), quiet(score, sound));
                for (frames, late, own) in [
                    (FRAMES, false, false),
                    (FRAMES, true, false),
                    (40, false, false),
                    (FRAMES, false, true),
                ] {
                    assert_eq!(
                        quiet_ruled_by(score, sound, frames, late, own, &default),
                        quiet_ruled(score, sound, frames, late, own),
                        "{score} {sound:?} {frames} {late} {own}"
                    );
                }
            }
        }
        // 0.85 at 0 dB: closed by default, open from 0.8.
        let ruled = |bars: &QuietBars, score: f32, sound: Bright| {
            quiet_ruled_by(score, sound, FRAMES, false, false, bars)
        };
        assert_eq!(
            ruled(&default, 0.85, measured(0.0)),
            Err(Closed::UnderTheBar)
        );
        assert_eq!(ruled(&wide, 0.85, measured(0.0)), Ok(Quiet::Bright));
        assert_eq!(ruled(&wide, 0.8, measured(-5.0)), Ok(Quiet::Bright));
        assert_eq!(ruled(&wide, 0.79, measured(0.0)), Err(Closed::UnderTheBar));
        assert_eq!(ruled(&wide, 0.85, measured(-5.1)), Err(Closed::Dull));
        assert_eq!(ruled(&wide, 0.85, unmeasured), Err(Closed::NotMeasurable));
        // What #9742 closes stays closed at any bars.
        assert_eq!(
            quiet_ruled_by(0.85, measured(0.0), FRAMES, true, false, &wide),
            Err(Closed::Late)
        );
        assert_eq!(
            quiet_ruled_by(0.85, measured(0.0), FRAMES - 1, false, false, &wide),
            Err(Closed::ShortWindow)
        );
        for score in [0.85, 0.9995] {
            assert_eq!(
                quiet_ruled_by(score, measured(0.0), FRAMES, false, true, &wide),
                Err(Closed::OwnVoice)
            );
        }
        // The bright tier off, by either of its bars: only sure opens.
        for bars in [only_sure, no_db] {
            assert_eq!(ruled(&bars, 0.95, measured(10.0)), Err(Closed::UnderTheBar));
            assert_eq!(ruled(&bars, 0.9995, unmeasured), Ok(Quiet::Sure));
        }
        assert_eq!(ruled(&none, 1.0, measured(10.0)), Err(Closed::UnderTheBar));
        // Through the state: the same hearing at 0.85, bright, in no line.
        for (bars, ruled, call) in [
            (default, "quiet=closed_under_the_bar", false),
            (wide, "quiet=call_bright", true),
            (only_sure, "quiet=closed_under_the_bar", false),
        ] {
            calls();
            let mut shadow = Shadow::default().ruling_quiet_calls_by(bars);
            shadow.step(T0 + 2_800_000, 0.85);
            let said = hear(&mut shadow, &sound(4.2, 30, BRIGHT, 60.0, 1.0), T0);
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(
                said[0].ends_with(&format!(" {ruled} (path=no_line)")),
                "{}",
                said[0]
            );
            // Numbers and fixed names only.
            assert!(
                said[0].starts_with(
                    "lamp-voice: a hearing of the name in no line: score 0.85 bright_db "
                ),
                "{}",
                said[0]
            );
            assert_eq!(calls().len(), usize::from(call), "{bars:?}");
        }
    }
}
