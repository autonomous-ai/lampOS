//! The eyes' own speech detector (`LAMP_EYES_SPEECH_OWN`, #9157): whether
//! someone near the lamp is making speech sound now, from the microphone's
//! sound itself, so the speaking read's line gate (`LAMP_EYES_SPEAKING_HEARD`,
//! and `LAMP_EYES_SPEAKING_ONE_FACE` with it) opens on the talk and not on
//! the voice's lines. The voice's line detector is made for conversation
//! turns: on the 9 Dec monitor runs its lines covered 73-86% of the played
//! talk, opened late and missed short or quiet bursts, while the same rule
//! with the talk itself as its lines caught 94.7-96% of the speaking seconds
//! (lamp-vision-evals `data/attention-own-vad-20261209/`).
//!
//! - **What:** Silero VAD v6, its 16 kHz ONNX at opset 15 ([`MODEL_FILE`],
//!   pinned by [`MODEL_SHA256`]), run with tract on this process's own
//!   thread: one probability per 512 samples (32 ms), each window with the
//!   64 samples before it as context and the model's state carried, as the
//!   silero-vad package runs it ([`Vad`]).
//! - **Smoothed** into spans ([`Smoother`]): a span opens after
//!   [`ONSET_WINDOWS`] windows in a row at or over [`ON_BAR`] (96 ms), its
//!   start put back to the first of them less [`PRE_US`]; a pause in which
//!   no window is at or over [`OFF_BAR`] for less than [`HANGOVER_US`] is
//!   inside it, as the attention truth's own words merged under 0.5 s are;
//!   it ends [`TAIL_US`] after its last window at or over [`OFF_BAR`], so it
//!   holds on only that long after the talk. The bars and times were tuned
//!   offline on AMI (lamp-vision-evals `data/attention-own-vad-20261209/`):
//!   on the tuning meetings' own headsets played as the monitor's alone
//!   steps are, 95.2% of talk seconds caught and 2.0% of silent seconds read
//!   speech, per second as the attention scorer counts.
//! - **From:** `mic2/audio` on the bus, the voice's echo-cancelled 16 kHz
//!   blocks (`LAMP_BUS_AUDIO`, on in the product): what lamp-name hears.
//!   Each block is timed by its sequence from the smallest publish delay of
//!   the last 5 s, as `lamp-eyes-mfcc-standin` times them. A block lost, a
//!   voice that restarted, or no sound for [`GAP_US`] (a mute, sleep, the
//!   voice gone) ends an open span at once and starts the model afresh.
//! - **Used:** at each look, whether a span covers the look's frame
//!   ([`Spans::speech_at`]) is the line gate's answer in place of
//!   `voice/heard` ([`line_heard`]). A span still open covers its start to
//!   [`TAIL_US`] past its last speech window: a look in a pause the talk has
//!   not come back from yet reads no speech, and the same look asked once
//!   the talk is back reads it, as the span finally covers it.
//! - **Privacy:** the sound is in memory only, a window at a time (576
//!   samples and the model's 256 numbers of state), and never written,
//!   logged, sent or said on the bus. What is kept is the spans' times of
//!   the last [`KEPT_US`]. The journal says counts once a minute.
//!
//! Off unless `LAMP_EYES_SPEECH_OWN=on` ([`ENVIRONMENT`]), read once at
//! start, and only with `LAMP_EYES_SPEAKING_HEARD` in force: off, nothing
//! is loaded, nothing is subscribed and the gate reads `voice/heard` as
//! before.

use std::{
    collections::VecDeque,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use sha2::{Digest, Sha256};
use tract_onnx::prelude::*;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// The switch: `on` exactly; off unless set.
pub const ENVIRONMENT: &str = "LAMP_EYES_SPEECH_OWN";
/// The model's path, for a test or a lamp run: [`MODEL_FILE`] unless set.
pub const MODEL_ENVIRONMENT: &str = "LAMP_EYES_SPEECH_OWN_MODEL";
/// Where the product's eyes models are.
pub const MODEL_FILE: &str = "/opt/lampOS/eyes/models/silero_vad_16k_op15.onnx";
/// The pinned model's size: the silero-vad 6.3 wheel's
/// `silero_vad/data/silero_vad_16k_op15.onnx` (MIT), `models/speech/SOURCE.md`.
pub const MODEL_BYTES: u64 = 1_250_932;
/// The pinned model's SHA-256.
pub const MODEL_SHA256: &str = "59892301a48e373121ff29ef512598b4e5ff7ebba1a461e05d490fb3c21b354b";
/// The topic the sound is read from.
pub const TOPIC: &str = "mic2/audio";
/// The sound's rate: the topic's and the model's.
pub const RATE: u32 = 16_000;
/// A window the model reads: 32 ms.
pub const WINDOW: usize = 512;
/// The samples before a window the model reads with it.
pub const CONTEXT: usize = 64;
/// A window's length.
pub const WINDOW_US: u64 = WINDOW as u64 * 1_000_000 / RATE as u64;
/// A window at or over this probability is speech, toward a span's start.
pub const ON_BAR: f32 = 0.4;
/// Once a span is open, a window at or over this is speech in it.
pub const OFF_BAR: f32 = 0.15;
/// The windows in a row at or over [`ON_BAR`] that open a span: 96 ms.
pub const ONSET_WINDOWS: u32 = 3;
/// How far before its first speech window a span is put to start.
pub const PRE_US: u64 = 128_000;
/// A pause with no window at or over [`OFF_BAR`] this long ends a span;
/// a shorter one is inside it.
pub const HANGOVER_US: u64 = 480_000;
/// How long a span lasts past its last window at or over [`OFF_BAR`].
pub const TAIL_US: u64 = 64_000;
/// No sound for this long ends an open span and starts the model afresh.
pub const GAP_US: u64 = 200_000;
/// How long a span is kept after its end, for the looks to ask about.
pub const KEPT_US: u64 = 10_000_000;
/// The block publish delays kept for the timing: 5 s of 20 ms blocks.
const DELAYS_KEPT: usize = 250;

/// Whether the switch is on: `on` exactly.
pub fn on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The model's path: [`MODEL_ENVIRONMENT`] if set, else [`MODEL_FILE`].
pub fn model_path() -> PathBuf {
    model_path_from(std::env::var_os(MODEL_ENVIRONMENT))
}

/// [`model_path`] from the variable's value.
pub fn model_path_from(value: Option<std::ffi::OsString>) -> PathBuf {
    value
        .filter(|path| !path.is_empty())
        .map_or_else(|| PathBuf::from(MODEL_FILE), PathBuf::from)
}

/// What the speaking read's line gate is given at a look: with the switch
/// on, whether the eyes' own spans cover the look's frame (`look_us`); off
/// (`own` is `None`), exactly what it was given before, `voice/heard`'s line
/// at the look (`now_us`).
pub fn line_heard(
    own: Option<&Shared>,
    heard: &crate::mesh::Heard,
    look_us: u64,
    now_us: u64,
) -> bool {
    match own {
        Some(spans) => spans.speech_at(look_us),
        None => heard.speech(now_us),
    }
}

/// A speech probability for each window, in order: the model, or a test's.
pub trait Probability {
    /// The probability that `window` ([`WINDOW`] samples, -1 to 1) is speech.
    fn probability(&mut self, window: &[f32]) -> Result<f32>;
    /// Forget what came before: the next window follows nothing.
    fn reset(&mut self);
}

/// Silero VAD under tract, its state carried from window to window.
pub struct Vad {
    plan: Arc<TypedRunnableModel>,
    state: Tensor,
    context: [f32; CONTEXT],
    rate: Tensor,
}

impl Vad {
    /// Loads the model at `path`, its exact pinned bytes checked before the
    /// ONNX parser sees them.
    pub fn load(path: &Path) -> Result<Self> {
        let file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
        if file.metadata()?.len() != MODEL_BYTES {
            return Err(format!("{} has an unexpected size", path.display()).into());
        }
        let mut bytes = Vec::with_capacity(MODEL_BYTES as usize);
        file.take(MODEL_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != MODEL_BYTES {
            return Err(format!("{} changed while it was read", path.display()).into());
        }
        let digest = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        if digest != MODEL_SHA256 {
            return Err(format!("{} does not match the pinned SHA256", path.display()).into());
        }
        let plan = tract_onnx::onnx()
            .model_for_read(&mut bytes.as_slice())?
            .with_input_fact(0, f32::fact([1, CONTEXT + WINDOW]).into())?
            .with_input_fact(1, f32::fact([2, 1, 128]).into())?
            .with_input_fact(2, i64::scalar_fact().into())?
            .into_optimized()?
            .into_runnable()?;
        Ok(Self {
            plan,
            state: Tensor::zero::<f32>(&[2, 1, 128])?,
            context: [0.0; CONTEXT],
            rate: tensor0(i64::from(RATE)),
        })
    }
}

impl Probability for Vad {
    fn probability(&mut self, window: &[f32]) -> Result<f32> {
        if window.len() != WINDOW {
            return Err(format!("a window is {WINDOW} samples, not {}", window.len()).into());
        }
        let mut input = Vec::with_capacity(CONTEXT + WINDOW);
        input.extend_from_slice(&self.context);
        input.extend_from_slice(window);
        let input = Tensor::from_shape(&[1, CONTEXT + WINDOW], &input)?;
        let outputs = self.plan.run(tvec!(
            input.into(),
            self.state.clone().into(),
            self.rate.clone().into()
        ))?;
        let probability = *outputs[0]
            .to_plain_array_view::<f32>()?
            .iter()
            .next()
            .ok_or("the model gave no probability")?;
        self.state = outputs[1].clone().into_tensor();
        self.context.copy_from_slice(&window[WINDOW - CONTEXT..]);
        Ok(probability)
    }

    fn reset(&mut self) {
        self.state = Tensor::zero::<f32>(&[2, 1, 128]).expect("a fixed shape");
        self.context = [0.0; CONTEXT];
    }
}

/// The spans' rules, one window at a time ([`ON_BAR`], [`OFF_BAR`],
/// [`ONSET_WINDOWS`], [`PRE_US`], [`HANGOVER_US`], [`TAIL_US`]). The tuning's Python
/// mirror is `smooth()` in lamp-vision-evals
/// `data/attention-own-vad-20261209/scripts/vad_common.py`.
#[derive(Debug, Default)]
pub struct Smoother {
    /// Windows in a row at or over the on bar, while no span is open, and
    /// the first one's start.
    run: u32,
    run_from_us: u64,
    /// The open span's start.
    open_from_us: Option<u64>,
    /// The end of the open span's last window at or over the off bar.
    voiced_until_us: u64,
}

impl Smoother {
    /// One window's probability, the window starting at `start_us`. The
    /// spans change in `spans`.
    pub fn push(&mut self, probability: f32, start_us: u64, spans: &mut Spans) {
        let end_us = start_us + WINDOW_US;
        match self.open_from_us {
            None if probability >= ON_BAR => {
                if self.run == 0 {
                    self.run_from_us = start_us;
                }
                self.run += 1;
                if self.run >= ONSET_WINDOWS {
                    let from = self
                        .run_from_us
                        .saturating_sub(PRE_US)
                        .max(spans.last_end_us());
                    self.open_from_us = Some(from);
                    self.voiced_until_us = end_us;
                    spans.open(from, end_us + TAIL_US);
                }
            }
            None => self.run = 0,
            Some(_) if probability >= OFF_BAR => {
                self.voiced_until_us = end_us;
                spans.voiced(end_us + TAIL_US);
            }
            Some(from) => {
                if end_us.saturating_sub(self.voiced_until_us) >= HANGOVER_US {
                    spans.close(from, self.voiced_until_us + TAIL_US, end_us);
                    self.open_from_us = None;
                    self.run = 0;
                }
            }
        }
    }

    /// The sound broke at `last_us` (the last window's end): an open span
    /// ends as it would, its tail cut to what was heard, and the next window
    /// starts afresh.
    pub fn broke(&mut self, last_us: u64, spans: &mut Spans) {
        if let Some(from) = self.open_from_us.take() {
            let end = (self.voiced_until_us + TAIL_US).min(last_us.max(from));
            spans.close(from, end, last_us);
        }
        self.run = 0;
    }
}

/// The spans of the last [`KEPT_US`], for the looks to ask about.
#[derive(Debug, Default, Clone)]
pub struct Spans {
    closed: VecDeque<(u64, u64)>,
    open_from_us: Option<u64>,
    /// The open span's end so far: its last speech window's end and the tail.
    open_until_us: u64,
    /// Spans opened since start, for the journal.
    pub opened: u64,
}

impl Spans {
    /// The last span's end, 0 before any ended.
    pub fn last_end_us(&self) -> u64 {
        self.closed.back().map_or(0, |(_, end)| *end)
    }

    /// The open span's start, if one is open.
    pub fn open_from_us(&self) -> Option<u64> {
        self.open_from_us
    }

    fn open(&mut self, from_us: u64, until_us: u64) {
        self.open_from_us = Some(from_us);
        self.open_until_us = until_us;
        self.opened += 1;
    }

    fn voiced(&mut self, until_us: u64) {
        self.open_until_us = self.open_until_us.max(until_us);
    }

    fn close(&mut self, from_us: u64, end_us: u64, now_us: u64) {
        self.open_from_us = None;
        self.closed.push_back((from_us, end_us));
        while self
            .closed
            .front()
            .is_some_and(|(_, end)| end + KEPT_US < now_us)
        {
            self.closed.pop_front();
        }
    }

    /// Whether speech was heard at `at_us`: a kept span covers it, or the
    /// open one does as far as it has come (its start to its last speech
    /// window's end and the tail).
    pub fn speech_at(&self, at_us: u64) -> bool {
        self.open_from_us
            .is_some_and(|from| from <= at_us && at_us < self.open_until_us)
            || self
                .closed
                .iter()
                .any(|(from, end)| *from <= at_us && at_us < *end)
    }

    /// Whether a span is open now.
    pub fn is_open(&self) -> bool {
        self.open_from_us.is_some()
    }
}

/// The spans as the detector's thread keeps them, for the looks.
#[derive(Clone, Debug, Default)]
pub struct Shared(Arc<Mutex<Spans>>);

impl Shared {
    /// [`Spans::speech_at`] now.
    pub fn speech_at(&self, at_us: u64) -> bool {
        self.0
            .lock()
            .map(|spans| spans.speech_at(at_us))
            .unwrap_or(false)
    }

    fn with<T>(&self, f: impl FnOnce(&mut Spans) -> T) -> Option<T> {
        self.0.lock().ok().map(|mut spans| f(&mut spans))
    }
}

/// Blocks of sound in, windows to the model, spans out: the detector's
/// thread's work, without the bus, so a test can give it blocks.
pub struct Feed<P: Probability> {
    model: P,
    smoother: Smoother,
    /// Samples not yet in a window, and the first one's time.
    samples: Vec<f32>,
    samples_from_us: u64,
    last_sequence: Option<u64>,
    /// The first block of this run of the voice's sequence, and its time.
    first_block: Option<u64>,
    delays: VecDeque<i64>,
    /// The end of the last window read.
    last_window_end_us: Option<u64>,
    /// For the journal: windows read, and the time they took.
    pub windows: u64,
    pub spent: Duration,
    pub breaks: u64,
    pub failed: u64,
}

impl<P: Probability> Feed<P> {
    pub fn new(model: P) -> Self {
        Self {
            model,
            smoother: Smoother::default(),
            samples: Vec::with_capacity(2 * WINDOW),
            samples_from_us: 0,
            last_sequence: None,
            first_block: None,
            delays: VecDeque::with_capacity(DELAYS_KEPT),
            last_window_end_us: None,
            windows: 0,
            spent: Duration::ZERO,
            breaks: 0,
            failed: 0,
        }
    }

    /// The sound broke: whatever was open ends, and the model starts afresh.
    ///
    /// The blocks' timing starts over too: after a mute or sleep the next
    /// block's count may follow the last one's though much time has passed.
    pub fn broke(&mut self, spans: &mut Spans) {
        if let Some(last) = self.last_window_end_us.take() {
            self.smoother.broke(last, spans);
            self.breaks += 1;
        }
        self.model.reset();
        self.samples.clear();
        self.last_sequence = None;
        self.first_block = None;
        self.delays.clear();
    }

    /// The voice began again: as a break.
    pub fn restarted(&mut self, spans: &mut Spans) {
        self.broke(spans);
    }

    /// One block: its samples, the voice's sequence for it, when it was
    /// published (`at_us`, the monotonic clock) and whether the bus lost any
    /// before it (`gap`).
    pub fn block(&mut self, pcm: &[i16], sequence: u64, at_us: u64, gap: bool, spans: &mut Spans) {
        if pcm.is_empty() {
            return;
        }
        if gap || self.last_sequence.is_some_and(|last| sequence != last + 1) {
            self.broke(spans);
        }
        self.last_sequence = Some(sequence);
        // Each block's start: its count after the first, from the smallest
        // publish delay of the last 5 s (the publishing's jitter taken out).
        let block_us = pcm.len() as u64 * 1_000_000 / u64::from(RATE);
        let first = *self.first_block.get_or_insert(sequence);
        let count = sequence.saturating_sub(first);
        let nominal_end = (count + 1) * block_us;
        if self.delays.len() == DELAYS_KEPT {
            self.delays.pop_front();
        }
        self.delays.push_back(at_us as i64 - nominal_end as i64);
        let base = self.delays.iter().copied().min().unwrap_or(0);
        let start_us = (base + (count * block_us) as i64).max(0) as u64;
        if self.samples.is_empty() {
            self.samples_from_us = start_us;
        }
        self.samples
            .extend(pcm.iter().map(|sample| f32::from(*sample) / 32_768.0));
        while self.samples.len() >= WINDOW {
            let window_us = self.samples_from_us;
            let began = Instant::now();
            match self.model.probability(&self.samples[..WINDOW]) {
                Ok(probability) => {
                    self.spent += began.elapsed();
                    self.windows += 1;
                    self.smoother.push(probability, window_us, spans);
                    self.last_window_end_us = Some(window_us + WINDOW_US);
                }
                Err(_) => {
                    self.failed += 1;
                    self.broke(spans);
                    return;
                }
            }
            self.samples.drain(..WINDOW);
            self.samples_from_us = window_us + WINDOW_US;
        }
    }

    /// No sound has come since `now_us - GAP_US` or longer: the sound broke.
    pub fn quiet_since(&mut self, last_block_us: u64, now_us: u64, spans: &mut Spans) {
        if now_us.saturating_sub(last_block_us) >= GAP_US && self.last_window_end_us.is_some() {
            self.broke(spans);
        }
    }
}

/// Starts the detector: loads the model at `model` and subscribes to
/// [`TOPIC`] before it returns, so a missing model or bus is said at start,
/// then reads the sound on a thread of its own.
pub fn start(model: &Path) -> Result<Shared> {
    let vad = Vad::load(model)?;
    let bus = lamp_bus::Bus::from_environment()?;
    let mut audio = bus.subscribe_typed(TOPIC, "eyes_speech", lamp_msgs::Audio::TYPE)?;
    let shared = Shared::default();
    let spans = shared.clone();
    std::thread::Builder::new()
        .name("eyes-speech".into())
        .spawn(move || {
            let mut feed = Feed::new(vad);
            let mut last_block_us = 0u64;
            let mut said = Instant::now();
            let (mut blocks, mut refused, mut unread) = (0u64, 0u64, 0u64);
            loop {
                let now_us = lamp_ipc::monotonic_us();
                match audio.recv(Duration::from_millis(50)) {
                    Ok(Some(message)) => {
                        let restarted = message.publisher_restarted;
                        let gap = message.gap > 0;
                        let at_us = message.header.at_us.min(now_us);
                        let Ok((head, bytes)) = lamp_msgs::Audio::split(&message.payload) else {
                            refused += 1;
                            continue;
                        };
                        if head.sample_rate != RATE
                            || head.channels != 1
                            || head.sample_format != lamp_msgs::Audio::S16LE
                        {
                            refused += 1;
                            continue;
                        }
                        let pcm: Vec<i16> = bytes
                            .chunks_exact(2)
                            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                            .collect();
                        spans.with(|spans| {
                            if restarted {
                                feed.restarted(spans);
                            }
                            feed.block(&pcm, head.sequence, at_us, gap, spans);
                        });
                        last_block_us = now_us;
                        blocks += 1;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        // Said once; then counted in the minute's line.
                        if unread == 0 {
                            eprintln!("lamp-eyes: {ENVIRONMENT}: {TOPIC} could not be read ({error})");
                        }
                        unread += 1;
                        std::thread::sleep(Duration::from_millis(200));
                    }
                }
                let now_us = lamp_ipc::monotonic_us();
                spans.with(|spans| feed.quiet_since(last_block_us, now_us, spans));
                if said.elapsed() >= Duration::from_secs(60) {
                    let opened = spans.with(|spans| spans.opened).unwrap_or(0);
                    let mean_ms = if feed.windows == 0 {
                        0.0
                    } else {
                        feed.spent.as_secs_f64() * 1_000.0 / feed.windows as f64
                    };
                    eprintln!(
                        "lamp-eyes: {ENVIRONMENT}, last minute: {blocks} blocks, {} windows at {mean_ms:.3} ms each, {opened} spans opened since start, {} breaks, {} failed, {refused} refused, {unread} reads failed since start",
                        feed.windows, feed.breaks, feed.failed
                    );
                    (blocks, refused) = (0, 0);
                    feed.windows = 0;
                    feed.spent = Duration::ZERO;
                    feed.breaks = 0;
                    feed.failed = 0;
                    said = Instant::now();
                }
            }
        })?;
    Ok(shared)
}

#[cfg(test)]
mod tests;
