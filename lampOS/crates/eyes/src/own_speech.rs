//! The eyes' own speech detector (`LAMP_EYES_SPEECH_OWN`, #9157): whether
//! someone near the lamp is making speech sound now, from the microphone's
//! sound itself, so the speaking read's line gate (`LAMP_EYES_SPEAKING_HEARD`,
//! and `LAMP_EYES_SPEAKING_ONE_FACE` with it) opens on the talk: the eyes'
//! own spans, or the voice's own speech parts (`voice/activity`), in place of
//! `voice/heard`'s finished lines. The voice's line detector is made for
//! conversation turns: on 9 Dec's first two monitor runs its lines covered
//! 73% and 86% of the played talk (172 and 201 of 235 s), opened late and
//! missed short or quiet bursts, while the same rule with the talk itself as
//! its lines caught 95.0% of the speaking seconds (433 of 456; lamp-vision-evals
//! `data/attention-own-vad-20261209/`, counted in
//! `docs/verification/attention-20261208-10/own-speech/`).
//!
//! - **What:** Silero VAD v6, its 16 kHz ONNX at opset 15 ([`MODEL_FILE`],
//!   pinned by [`MODEL_SHA256`]), run with tract on this process's own
//!   thread: one probability per 512 samples (32 ms), each window with the
//!   64 samples before it as context and the model's state carried, as the
//!   silero-vad package runs it ([`Vad`]).
//! - **Smoothed** into spans ([`Smoother`]): a span opens after
//!   [`ONSET_WINDOWS`] windows in a row at or over [`ON_BAR`] (64 ms at
//!   0.98: only speech Silero is sure of), from 96 ms before the first of
//!   them ([`PRE_US`]); a pause in which no window is at or over [`OFF_BAR`] for
//!   less than [`HANGOVER_US`] is inside it; it ends [`TAIL_BACK_US`]
//!   before the end of its last window at or over [`OFF_BAR`].
//! - **Joined with the voice's own speech parts** (`voice/activity`'s runs
//!   of `speaking`, each held [`VOICE_HOLD_US`] past its end, the bundle's
//!   live line): the line is either. Without `voice/activity` (it cannot be
//!   subscribed), the line is the eyes' spans alone, said once at start. The settings were chosen on the lamp's
//!   own microphone over the three live monitor runs that kept it, tuned on
//!   two and tested on the third each way (lamp-vision-evals
//!   `data/attention-own-vad-20261209/lampmic-cv/`); every fold chose the
//!   union, the eyes' spans filling in talk the voice's lines miss.
//! - **From:** `mic2/audio` on the bus, the voice's echo-cancelled 16 kHz
//!   blocks (`LAMP_BUS_AUDIO`, on in the product): what lamp-name hears.
//!   Each block is timed by its sequence from the smallest publish delay of
//!   the last 5 s. A block lost, a
//!   voice that restarted, a hole its count does not show ([`HOLE_US`]), or
//!   no sound for [`GAP_US`] (a mute, sleep, the voice gone) ends an open
//!   span at once and starts the model and the timing afresh. Nothing is
//!   read while no look has been made for [`LOOKS_GONE_US`] (the camera
//!   closed) or while the lamp itself speaks (`voice/state`) and
//!   [`OWN_VOICE_TAIL_US`] after.
//! - **Used:** at each look, whether a span or a voice part covers the
//!   look's frame ([`Spans::speech_at`]) is the line, in place of `voice/heard`
//!   ([`feed_heard`] into [`crate::mesh::Heard`]). A span still open covers
//!   its start to [`TAIL_BACK_US`] before its last speech window's end and,
//!   while its newest window is speech, up to [`GAP_US`] past that window's
//!   end: a look asked while the talk goes on is in it, and a look in a
//!   pause is not until the talk comes back. `LAMP_EYES_SPEAKING_SPAN`'s
//!   line and its veto's start are
//!   [`Spans::span_at`]: the eyes' own span joined with the voice's line by
//!   its speech marks, kept here since the look's thread reads no
//!   `voice/activity` with this switch on.
//! - **Light-ASD's sound** (`LAMP_EYES_ASD_MFCC=own`, given by
//!   [`Shared::send_mfcc_to`] once the read has started): while the camera
//!   is open with seeing permitted and looks are made
//!   ([`Shared::mfcc_target`]), every block taken, the lamp speaking too,
//!   also makes the read's MFCCs ([`crate::asd::mfcc`]), as the stand-in
//!   served them all the time, in place of the voice's socket; before the
//!   hold is asked, the voice's restart before the block is split.
//! - **Privacy:** the sound is in memory only, a window at a time (576
//!   samples and the model's 256 numbers of state), and never written,
//!   logged, sent or said on the bus. What is kept is the spans' times of
//!   the last [`KEPT_US`] (and with `LAMP_EYES_ASD_MFCC=own` the read's
//!   MFCCs of the last 2 s, in its ring). The journal says counts once a
//!   minute.
//! - **Cheaper on the CPU ([`Cost`], two switches, each off unless set;
//!   lamp-vision-evals `data/npu-silero-20261211/`, counted in
//!   `docs/verification/eyes-speech-cost-20261211/`).** On lamp-6baf a
//!   window costs about 3.4 ms, mostly a cold call on a waking core, for a
//!   model of about 0.68 M multiply-adds. `LAMP_EYES_SPEECH_GATE=on`
//!   ([`GATE_ENVIRONMENT`]): a window under [`GATE_DBFS`] is not given to
//!   the model unless one it read reached [`GATE_HOLD_BAR`] within the last
//!   [`GATE_HOLD_WINDOWS`] (640 ms); it counts as probability 0, the model's
//!   state stays as it was and the next window's context is its end, as
//!   the study's `gen_probs.py` ran it (variant `g50k20`).
//!   `LAMP_EYES_SPEECH_BURST` ([`BURST_ENVIRONMENT`], `on` for
//!   [`BURST_WINDOWS`] or a count): the windows wait for a burst's worth
//!   and are read back to back, each timed as one at a time, the same
//!   probabilities a little later (the first of 4 up to 96 ms of sound,
//!   100 ms in 20 ms blocks; at most 6, [`BURST_MOST`]): a span opens that
//!   much later and the line lasts up to that much longer into a pause.
//!   With either saver on, the spans' lock is taken for each push alone
//!   ([`SpansAt`]), never across a model call. Both off, the detector reads
//!   every window as it comes under the lock held for the whole block, as
//!   before.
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
pub const ON_BAR: f32 = 0.98;
/// Once a span is open, a window at or over this is speech in it.
pub const OFF_BAR: f32 = 0.05;
/// The windows in a row at or over [`ON_BAR`] that open a span: 64 ms.
pub const ONSET_WINDOWS: u32 = 2;
/// How far before its first speech window a span is put to start.
pub const PRE_US: u64 = 96_000;
/// A pause with no window at or over [`OFF_BAR`] this long ends a span;
/// a shorter one is inside it.
pub const HANGOVER_US: u64 = 640_000;
/// How long before the end of its last window at or over [`OFF_BAR`] a span
/// ends: Silero's probability falls after the talk does.
pub const TAIL_BACK_US: u64 = 0;
/// No sound for this long ends an open span and starts the model afresh.
pub const GAP_US: u64 = 200_000;
/// Blocks whose smallest publish delay of the last [`RECENT_BLOCKS`] is this
/// much over the timing's base came after a hole the voice's count does not
/// show (it drops frames without counting them): the timing starts afresh.
pub const HOLE_US: u64 = 60_000;
/// The blocks the hole check looks back over: 0.5 s.
pub const RECENT_BLOCKS: usize = 25;
/// While the lamp itself speaks (`voice/state` speaking) and this long after,
/// no span opens and an open one ends: what is left of its own voice after
/// the echo canceller is not someone at the desk.
pub const OWN_VOICE_TAIL_US: u64 = 300_000;
/// How long past the end of one of the voice's own speech parts its line
/// still holds a look (the bundle's live line: each part to 0.5 s past it).
pub const VOICE_HOLD_US: u64 = 500_000;
/// The voice's lines kept for [`Spans::span_at`]: the request going on and
/// those just before it.
pub const VOICE_LINES_KEPT: usize = 4;
/// No `voice/activity` mark for this long ends a part going on.
pub const VOICE_MARKS_GONE_US: u64 = 1_000_000;
/// With no look made for this long (the camera closed), the sound is not
/// read at all.
pub const LOOKS_GONE_US: u64 = 5_000_000;
/// How long a span is kept after its end, for the looks to ask about.
pub const KEPT_US: u64 = 10_000_000;
/// The block publish delays kept for the timing: 5 s of 20 ms blocks.
const DELAYS_KEPT: usize = 250;
/// The energy gate's switch: `on` exactly; off unless set.
pub const GATE_ENVIRONMENT: &str = "LAMP_EYES_SPEECH_GATE";
/// The bursts' switch: `on` ([`BURST_WINDOWS`]) or a count of windows from
/// 1 to [`BURST_MOST`]; anything else, or unset, one window at a time.
pub const BURST_ENVIRONMENT: &str = "LAMP_EYES_SPEECH_BURST";
/// With the gate on, a window quieter than this (its mean square, in dB
/// under full scale) is not given to the model ...
pub const GATE_DBFS: f64 = -50.0;
/// ... unless a window the model read reached this probability ...
pub const GATE_HOLD_BAR: f32 = 0.05;
/// ... within this many windows before it: 640 ms.
pub const GATE_HOLD_WINDOWS: u32 = 20;
/// The windows of a burst with `LAMP_EYES_SPEECH_BURST=on`: 128 ms, its
/// first window's probability up to 96 ms of sound later.
pub const BURST_WINDOWS: usize = 4;
/// The most windows a burst may be set to: 192 ms, the first up to 160 ms
/// later. In steady talk the newest window read is then at most 188 ms
/// behind the newest block, inside [`GAP_US`], so a look at that block's
/// own time still reads the line; with 7 it could fall 220 ms behind and
/// looks mid-talk would read none. 6 is only the cap: 4 ([`BURST_WINDOWS`],
/// `on`) is the setting the lamp check measures. The 12 ms margin assumes
/// no audio jitter and a look at its block's own time (the host test); on
/// the lamp a look, made a frame's latency after its frame, asks about the
/// frame's capture time, and the newest block may then be up to 20 ms old,
/// so there the margin is the frame's latency less 8 ms less the audio's
/// jitter.
pub const BURST_MOST: usize = 6;

/// Whether the switch is on: `on` exactly.
pub fn on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// A burst's windows from [`BURST_ENVIRONMENT`]'s value: `on` is
/// [`BURST_WINDOWS`], a count from 1 to [`BURST_MOST`] in plain digits is
/// itself, anything else (or unset) 1, one window at a time.
pub fn burst_windows(value: Option<&str>) -> usize {
    match value {
        Some("on") => BURST_WINDOWS,
        Some(count) if !count.is_empty() && count.bytes().all(|byte| byte.is_ascii_digit()) => {
            count
                .parse::<usize>()
                .ok()
                .filter(|count| (1..=BURST_MOST).contains(count))
                .unwrap_or(1)
        }
        _ => 1,
    }
}

/// The detector's two CPU savers, both off unless set: the energy gate
/// (`LAMP_EYES_SPEECH_GATE`) and bursts (`LAMP_EYES_SPEECH_BURST`).
/// Off ([`Cost::default`]), every window is read as it comes, as before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cost {
    /// Windows under [`GATE_DBFS`] left unread, save in the hold.
    pub gate: bool,
    /// Windows read back to back, once this many have come; 1 is each as
    /// it comes.
    pub burst: usize,
}

impl Default for Cost {
    fn default() -> Self {
        Self {
            gate: false,
            burst: 1,
        }
    }
}

impl Cost {
    /// From the two switches' values.
    pub fn from_values(gate: Option<&str>, burst: Option<&str>) -> Self {
        Self {
            gate: on(gate),
            burst: burst_windows(burst),
        }
    }

    /// From [`GATE_ENVIRONMENT`] and [`BURST_ENVIRONMENT`], read once at
    /// start.
    pub fn from_environment() -> Self {
        Self::from_values(
            std::env::var(GATE_ENVIRONMENT).ok().as_deref(),
            std::env::var(BURST_ENVIRONMENT).ok().as_deref(),
        )
    }

    /// Neither saver is in force.
    pub fn is_off(&self) -> bool {
        !self.gate && self.burst == 1
    }

    /// What is in force, for the start line; empty when off.
    pub fn describe(&self) -> String {
        let mut said = Vec::new();
        if self.gate {
            said.push(format!(
                "{GATE_ENVIRONMENT}=on: a window under {GATE_DBFS} dBFS is not given to the model unless one it read reached {GATE_HOLD_BAR} in the last {} ms",
                u64::from(GATE_HOLD_WINDOWS) * WINDOW_US / 1_000
            ));
        }
        if self.burst > 1 {
            said.push(format!(
                "{BURST_ENVIRONMENT}: windows read {} back to back, the first up to {} ms later",
                self.burst,
                (self.burst as u64 - 1) * WINDOW_US / 1_000
            ));
        }
        said.join("; ")
    }
}

/// Whether a window is at or over [`GATE_DBFS`]: `10 log10(mean square +
/// 1e-12)`, as the study's `gen_probs.py` measured it. A window's samples are
/// a 16-bit count over 32768, so their squares and sum are exact in f64.
pub fn loud(window: &[f32]) -> bool {
    if window.is_empty() {
        return false;
    }
    let energy: f64 = window
        .iter()
        .map(|sample| {
            let sample = f64::from(*sample);
            sample * sample
        })
        .sum();
    10.0 * (energy / window.len() as f64 + 1e-12).log10() >= GATE_DBFS
}

/// The energy gate's memory: windows since the last one the model read at
/// or over [`GATE_HOLD_BAR`], none after a break.
#[derive(Debug)]
struct Gate {
    since: u32,
}

impl Default for Gate {
    fn default() -> Self {
        Self { since: u32::MAX }
    }
}

impl Gate {
    /// Whether the model reads `window`: in the hold, or loud enough.
    fn reads(&self, window: &[f32]) -> bool {
        self.since < GATE_HOLD_WINDOWS || loud(window)
    }

    /// The model read a window at `probability`.
    fn read(&mut self, probability: f32) {
        self.since = if probability >= GATE_HOLD_BAR {
            0
        } else {
            self.since.saturating_add(1)
        };
    }

    /// A window was left unread.
    fn passed(&mut self) {
        self.since = self.since.saturating_add(1);
    }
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

/// At each look, before anything reads `heard`: with the switch on, the
/// line is the eyes' own spans at the look's frame (`look_us`), so the
/// speaking read's gate, `--mouth-on-heard` and anything else that reads
/// [`crate::mesh::Heard`] follow them; the detector is told a look was made
/// (it reads the sound only while looks are made). Off (`own` is `None`),
/// nothing is touched: `heard` stays `voice/heard`'s.
pub fn feed_heard(own: Option<&Shared>, heard: &mut crate::mesh::Heard, look_us: u64, now_us: u64) {
    if let Some(spans) = own {
        spans.looked(now_us);
        heard.own_line(spans.speech_at(look_us), now_us);
        // `LAMP_EYES_SPEAKING_SPAN`'s line, with the voice's own line
        // (`mesh::Heard::span`, the union), and where its veto's mean begins:
        // the span that covers the look's frame.
        heard.own_span(spans.span_at(look_us));
    }
}

/// A speech probability for each window, in order: the model, or a test's.
pub trait Probability {
    /// The probability that `window` ([`WINDOW`] samples, -1 to 1) is speech.
    fn probability(&mut self, window: &[f32]) -> Result<f32>;
    /// `window` was left unread (`LAMP_EYES_SPEECH_GATE`): what the model
    /// carries stays as it was, save that the next window follows this one.
    fn skip(&mut self, window: &[f32]);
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

    /// The state is kept; the context moves on to the window's last
    /// [`CONTEXT`] samples, the sound before the next window.
    fn skip(&mut self, window: &[f32]) {
        if let Some(tail) = window.len().checked_sub(CONTEXT) {
            self.context.copy_from_slice(&window[tail..]);
        }
    }

    fn reset(&mut self) {
        self.state = Tensor::zero::<f32>(&[2, 1, 128]).expect("a fixed shape");
        self.context = [0.0; CONTEXT];
    }
}

/// The spans' rules, one window at a time ([`ON_BAR`], [`OFF_BAR`],
/// [`ONSET_WINDOWS`], [`PRE_US`], [`HANGOVER_US`], [`TAIL_BACK_US`]). The tuning's Python
/// mirror is `smooth()` in lamp-vision-evals
/// `data/attention-own-vad-20261209/scripts/vad_common.py`.
#[derive(Debug)]
pub struct Smoother {
    /// Windows in a row at or over the on bar, while no span is open, and
    /// the first one's start.
    run: u32,
    run_from_us: u64,
    /// The open span's start.
    open_from_us: Option<u64>,
    /// The end of the open span's last window at or over the off bar.
    voiced_until_us: u64,
    /// Where reading began again after the last break: no span starts
    /// before it, its pre-roll included (the sound before it was not read,
    /// or was the lamp's own).
    floor_us: u64,
    /// The next window read is the first after a break.
    floor_pending: bool,
}

impl Default for Smoother {
    /// Before any window is read, the first one read is the floor: no span
    /// starts before the stream does.
    fn default() -> Self {
        Self {
            run: 0,
            run_from_us: 0,
            open_from_us: None,
            voiced_until_us: 0,
            floor_us: 0,
            floor_pending: true,
        }
    }
}

impl Smoother {
    /// One window's probability, the window starting at `start_us`. The
    /// spans change in `spans`.
    pub fn push(&mut self, probability: f32, start_us: u64, spans: &mut Spans) {
        let end_us = start_us + WINDOW_US;
        if self.floor_pending {
            self.floor_pending = false;
            self.floor_us = start_us;
        }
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
                        .max(spans.last_end_us())
                        .max(self.floor_us);
                    self.open_from_us = Some(from);
                    self.voiced_until_us = end_us;
                    spans.open(from, end_us.saturating_sub(TAIL_BACK_US));
                }
            }
            None => self.run = 0,
            Some(_) if probability >= OFF_BAR => {
                self.voiced_until_us = end_us;
                spans.voiced(end_us.saturating_sub(TAIL_BACK_US));
            }
            Some(from) => {
                spans.paused();
                if end_us.saturating_sub(self.voiced_until_us) >= HANGOVER_US {
                    spans.close(
                        from,
                        self.voiced_until_us.saturating_sub(TAIL_BACK_US),
                        end_us,
                    );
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
            let end = self
                .voiced_until_us
                .saturating_sub(TAIL_BACK_US)
                .min(last_us.max(from));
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
    /// The open span's end so far: its last speech window's end less the tail.
    open_until_us: u64,
    /// Whether the open span's newest window was speech: the talk goes on.
    ongoing: bool,
    /// The voice's own speech parts (`voice/activity`'s runs of `speaking`),
    /// ended, and the start of one going on.
    voice_parts: VecDeque<(u64, u64)>,
    voice_from_us: Option<u64>,
    /// The part going on's last `speaking` mark.
    voice_last_us: u64,
    /// The voice's lines by its speech marks, as `mesh::Heard::activity`
    /// keeps its one: each request, its first `speaking` mark and its last,
    /// the newest [`VOICE_LINES_KEPT`] ([`Spans::voice_line_mark`]).
    /// [`Spans::span_at`] joins them with the eyes' own span:
    /// `LAMP_EYES_SPEAKING_SPAN`'s line and where its veto begins.
    voice_lines: VecDeque<(u64, u64, u64)>,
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
        self.ongoing = true;
        self.opened += 1;
    }

    fn voiced(&mut self, until_us: u64) {
        self.open_until_us = self.open_until_us.max(until_us);
        self.ongoing = true;
    }

    fn paused(&mut self) {
        self.ongoing = false;
    }

    /// The open span ends at `end_us`; one that would end at or before its
    /// start is dropped.
    fn close(&mut self, from_us: u64, end_us: u64, now_us: u64) {
        self.open_from_us = None;
        self.ongoing = false;
        if end_us > from_us {
            self.closed.push_back((from_us, end_us));
        }
        while self
            .closed
            .front()
            .is_some_and(|(_, end)| end + KEPT_US < now_us)
        {
            self.closed.pop_front();
        }
    }

    /// The open span's start, if it covers `at_us`: from its start to its
    /// last speech window's end less the tail, and while its newest window
    /// is speech, up to [`GAP_US`] past that window's end too (the talk goes
    /// on as the look asks; a look in a pause reads no line until the talk
    /// comes back). With no sound for [`GAP_US`] the detector's thread ends
    /// the span itself ([`Feed::quiet_since`]); bounded here as well, a
    /// thread that died outside the lock leaves no span covering every later
    /// look until the eyes restart (#10076's HOLD P3).
    fn open_at(&self, at_us: u64) -> Option<u64> {
        // Going on, the newest window was speech, so `open_until_us` is its
        // end less the tail.
        let going_on_until = self.open_until_us + TAIL_BACK_US + GAP_US;
        self.open_from_us.filter(|from| {
            *from <= at_us
                && (at_us < self.open_until_us || (self.ongoing && at_us <= going_on_until))
        })
    }

    /// Whether speech was heard at `at_us`: a kept span covers it, or the
    /// open one does (`Spans::open_at`), or the voice's own detector had
    /// speech then ([`Spans::voice_at`]).
    pub fn speech_at(&self, at_us: u64) -> bool {
        self.open_at(at_us).is_some()
            || self
                .closed
                .iter()
                .any(|(from, end)| *from <= at_us && at_us < *end)
            || self.voice_at(at_us)
    }

    /// Whether the voice's own detector had speech at `at_us`: a part going
    /// on from its start, or an ended one up to [`VOICE_HOLD_US`] past its
    /// end (the voice's live line by its speech marks).
    pub fn voice_at(&self, at_us: u64) -> bool {
        self.voice_from_us
            .is_some_and(|from| from <= at_us && at_us <= self.voice_last_us + VOICE_HOLD_US)
            || self
                .voice_parts
                .iter()
                .any(|(from, end)| *from <= at_us && at_us <= end + VOICE_HOLD_US)
    }

    /// One `voice/activity` mark at `at_us`: a part starts at a `speaking`
    /// after none, and ends at the first mark that is not.
    pub fn voice_mark(&mut self, speaking: bool, at_us: u64) {
        if speaking {
            self.voice_last_us = at_us;
        }
        match (speaking, self.voice_from_us) {
            (true, None) => self.voice_from_us = Some(at_us),
            (false, Some(from)) => {
                self.voice_from_us = None;
                self.voice_parts.push_back((from, at_us));
            }
            _ => {}
        }
        while self
            .voice_parts
            .front()
            .is_some_and(|(_, end)| end + KEPT_US < at_us)
        {
            self.voice_parts.pop_front();
        }
    }

    /// The voice's marks stopped (it restarted, or its topic went quiet): a
    /// part going on ends at `at_us`.
    pub fn voice_gone(&mut self, at_us: u64) {
        if self.voice_from_us.is_some() {
            self.voice_mark(false, at_us);
        }
    }

    /// One message on `voice/activity` as the detector's thread takes it, at
    /// `at_us`: a voice that restarted ends the part going on first; then its
    /// mark, if it parsed (`speaking`).
    pub fn voice_message(&mut self, restarted: bool, speaking: Option<bool>, at_us: u64) {
        if restarted {
            self.voice_gone(at_us);
        }
        if let Some(speaking) = speaking {
            self.voice_mark(speaking, at_us);
        }
    }

    /// No mark since `last_mark_us` by `now_us`: once that is
    /// [`VOICE_MARKS_GONE_US`], the part going on ends at its last mark.
    pub fn voice_quiet(&mut self, last_mark_us: u64, now_us: u64) {
        if now_us.saturating_sub(last_mark_us) >= VOICE_MARKS_GONE_US {
            self.voice_gone(last_mark_us);
        }
    }

    /// One `voice/activity` message as the detector's thread takes it, at
    /// `at_us`, its mark (`speaking`, `request`) if it parsed: the voice's
    /// parts ([`Spans::voice_message`], the line gate), and with `line`
    /// (`LAMP_EYES_HEARD_ACTIVITY`, which SPAN's voice line needs) its line
    /// ([`Spans::voice_line_mark`], `LAMP_EYES_SPEAKING_SPAN`'s) too.
    pub fn voice_activity(
        &mut self,
        restarted: bool,
        mark: Option<(bool, u64)>,
        at_us: u64,
        line: bool,
    ) {
        self.voice_message(restarted, mark.map(|(speaking, _)| speaking), at_us);
        if line {
            self.voice_line_mark(restarted, mark, at_us);
        }
    }

    /// One `voice/activity` message's mark for the voice's line, as
    /// `mesh::Heard::activity` takes it: a voice that restarted drops its line
    /// (its requests count from 0 again); a `speaking` mark of a new request
    /// starts a line, of the same request moves its last mark on; a pause mark
    /// changes nothing.
    /// The lines of the last few requests are kept, so a look framed just
    /// before a new request's first mark, and asked after it came, is still
    /// held by the line before.
    pub fn voice_line_mark(&mut self, restarted: bool, mark: Option<(bool, u64)>, at_us: u64) {
        if restarted {
            self.voice_lines.clear();
        }
        if let Some((true, request)) = mark {
            match self.voice_lines.back_mut() {
                Some((held, _, last)) if *held == request => *last = at_us,
                _ => {
                    if self.voice_lines.len() == VOICE_LINES_KEPT {
                        self.voice_lines.pop_front();
                    }
                    self.voice_lines.push_back((request, at_us, at_us));
                }
            }
        }
    }

    /// The start of `LAMP_EYES_SPEAKING_SPAN`'s line at `at_us`, if one holds
    /// it: the earlier of the eyes' own span covering it and the newest of
    /// the voice's lines that does (from its request's first speech mark to
    /// [`VOICE_HOLD_US`] past its last, `mesh::SPAN_HOLD_US`'s shape). With `LAMP_EYES_SPEECH_OWN` the
    /// eyes read neither `voice/heard` nor `voice/activity` on the look's own
    /// thread, so `mesh::Heard::span`'s own voice line is never fed: this is
    /// where the voice's line joins the union.
    pub fn span_at(&self, at_us: u64) -> Option<u64> {
        let own = self.open_at(at_us).or_else(|| {
            self.closed
                .iter()
                .find(|(from, end)| *from <= at_us && at_us < *end)
                .map(|(from, _)| *from)
        });
        let voice = self
            .voice_lines
            .iter()
            .rev()
            .find(|(_, first, last)| *first <= at_us && at_us <= last + VOICE_HOLD_US)
            .map(|(_, first, _)| *first);
        match (own, voice) {
            (Some(own), Some(voice)) => Some(own.min(voice)),
            (own, voice) => own.or(voice),
        }
    }

    /// Whether a span is open now.
    pub fn is_open(&self) -> bool {
        self.open_from_us.is_some()
    }
}

/// The spans as the detector's thread keeps them, for the looks, when the
/// last look was made, and where Light-ASD's MFCCs go once the read is
/// given them (`LAMP_EYES_ASD_MFCC=own`, [`Shared::send_mfcc_to`]).
#[derive(Clone, Debug, Default)]
pub struct Shared(
    Arc<Mutex<Spans>>,
    Arc<std::sync::atomic::AtomicU64>,
    Arc<std::sync::OnceLock<crate::asd::mfcc::Target>>,
);

impl Shared {
    /// With `LAMP_EYES_ASD_MFCC=own`: from the next block on, the detector's
    /// thread makes Light-ASD's MFCCs of the blocks it takes into `target`
    /// while it is open and looks are made ([`Shared::mfcc_target`],
    /// [`crate::asd::mfcc`]). Once; whether this call gave it.
    pub fn send_mfcc_to(&self, target: crate::asd::mfcc::Target) -> bool {
        self.2.set(target).is_ok()
    }

    /// Where Light-ASD's MFCCs go at `now_us`, if anywhere: the read's ring
    /// once given, while it is open (the camera open, seeing permitted) and
    /// looks are made ([`Shared::looking`]).
    pub fn mfcc_target(&self, now_us: u64) -> Option<&crate::asd::mfcc::Target> {
        self.2
            .get()
            .filter(|target| target.is_open() && self.looking(now_us))
    }

    /// A look was made at `now_us`.
    pub fn looked(&self, now_us: u64) {
        self.1.store(now_us, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether a look was made within [`LOOKS_GONE_US`] of `now_us` (none
    /// yet: no).
    pub fn looking(&self, now_us: u64) -> bool {
        let last = self.1.load(std::sync::atomic::Ordering::Relaxed);
        last > 0 && now_us.saturating_sub(last) < LOOKS_GONE_US
    }

    /// [`Spans::span_at`] now.
    pub fn span_at(&self, at_us: u64) -> Option<u64> {
        self.0.lock().ok().and_then(|spans| spans.span_at(at_us))
    }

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

/// Where a [`Feed`] changes the spans: [`Spans`] itself (a test, the WAV
/// example, or the detector with both savers off, its lock already held for
/// the whole block, the model's call too, as before the savers), or, with
/// either saver on, the detector's behind the lock the looks read them under
/// ([`Shared`]), taken for each change alone, never across a model call, so
/// a look waits for no window, a burst's included.
pub trait SpansAt {
    /// `change` on the spans; `None` if they cannot be had (a poisoned lock).
    fn at<T>(&mut self, change: impl FnOnce(&mut Spans) -> T) -> Option<T>;
}

impl SpansAt for Spans {
    fn at<T>(&mut self, change: impl FnOnce(&mut Spans) -> T) -> Option<T> {
        Some(change(self))
    }
}

impl SpansAt for &Shared {
    fn at<T>(&mut self, change: impl FnOnce(&mut Spans) -> T) -> Option<T> {
        self.with(change)
    }
}

/// Blocks of sound in, windows to the model, spans out: the detector's
/// thread's work, without the bus, so a test can give it blocks.
pub struct Feed<P: Probability> {
    model: P,
    smoother: Smoother,
    /// Samples not yet read: the whole windows waiting for their burst,
    /// each one's start in `ready`, then those not yet in a window, the
    /// first of them at `partial_from_us`.
    samples: Vec<f32>,
    ready: VecDeque<u64>,
    partial_from_us: u64,
    last_sequence: Option<u64>,
    /// The first block of this run of the voice's sequence, and its time.
    first_block: Option<u64>,
    delays: VecDeque<i64>,
    /// The last [`RECENT_BLOCKS`] delays, for a hole the count does not show.
    recent: VecDeque<i64>,
    /// The end of the last window read.
    last_window_end_us: Option<u64>,
    /// The CPU savers in force ([`Cost`]), and the gate's memory.
    cost: Cost,
    gate: Gate,
    /// For the journal: windows read (the gate's unread ones too), and the
    /// time they took.
    pub windows: u64,
    pub spent: Duration,
    pub breaks: u64,
    pub failed: u64,
    pub holes: u64,
    /// For the journal, with the savers on: windows the gate left unread
    /// and the time they took (in `windows` and `spent` too), and bursts.
    pub skipped: u64,
    pub skipped_spent: Duration,
    pub bursts: u64,
}

impl<P: Probability> Feed<P> {
    /// Every window read as it comes: [`Cost`] off.
    pub fn new(model: P) -> Self {
        Self::with_cost(model, Cost::default())
    }

    /// With `cost`'s savers in force.
    pub fn with_cost(model: P, cost: Cost) -> Self {
        Self {
            model,
            smoother: Smoother::default(),
            samples: Vec::with_capacity((cost.burst + 1) * WINDOW),
            ready: VecDeque::with_capacity(cost.burst),
            partial_from_us: 0,
            last_sequence: None,
            first_block: None,
            delays: VecDeque::with_capacity(DELAYS_KEPT),
            recent: VecDeque::with_capacity(RECENT_BLOCKS),
            last_window_end_us: None,
            cost,
            gate: Gate::default(),
            windows: 0,
            spent: Duration::ZERO,
            breaks: 0,
            failed: 0,
            holes: 0,
            skipped: 0,
            skipped_spent: Duration::ZERO,
            bursts: 0,
        }
    }

    /// The savers in force.
    pub fn cost(&self) -> Cost {
        self.cost
    }

    /// The sound broke: the whole windows still waiting for their burst
    /// are read first, as they would have been one at a time; then
    /// whatever was open ends, and the model starts afresh. One window at a
    /// time no whole window ever waits, so nothing is read here.
    ///
    /// The blocks' timing starts over too: after a mute or sleep the next
    /// block's count may follow the last one's though much time has passed.
    pub fn broke(&mut self, spans: &mut impl SpansAt) {
        if self.flush(spans) {
            self.afresh(spans);
        }
    }

    /// Reads the whole windows still waiting for their burst, as at the end
    /// of a file. False if the model failed, which starts it afresh.
    pub fn flush(&mut self, spans: &mut impl SpansAt) -> bool {
        let waiting = self.ready.len();
        waiting == 0 || self.read_windows(waiting, spans)
    }

    /// Whatever was open ends, and the model starts afresh; nothing waiting
    /// is read.
    fn afresh(&mut self, spans: &mut impl SpansAt) {
        if let Some(last) = self.last_window_end_us.take() {
            let smoother = &mut self.smoother;
            spans.at(|spans| smoother.broke(last, spans));
            self.breaks += 1;
        }
        // Whatever comes next starts no span before itself.
        self.smoother.floor_pending = true;
        self.model.reset();
        self.gate = Gate::default();
        self.samples.clear();
        self.ready.clear();
        self.last_sequence = None;
        self.first_block = None;
        self.delays.clear();
        self.recent.clear();
    }

    /// The voice began again: as a break.
    pub fn restarted(&mut self, spans: &mut impl SpansAt) {
        self.broke(spans);
    }

    /// One block: its samples, the voice's sequence for it, when it was
    /// published (`at_us`, the monotonic clock) and whether the bus lost any
    /// before it (`gap`).
    pub fn block(
        &mut self,
        pcm: &[i16],
        sequence: u64,
        at_us: u64,
        gap: bool,
        spans: &mut impl SpansAt,
    ) {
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
        let delay = at_us as i64 - nominal_end as i64;
        if self.recent.len() == RECENT_BLOCKS {
            self.recent.pop_front();
        }
        self.recent.push_back(delay);
        // Every block of the last 0.5 s came late by HOLE_US or more against
        // the base: sound was dropped without a count, and what follows is
        // not where the count puts it. Start afresh from this block.
        if self.recent.len() == RECENT_BLOCKS
            && let Some(base) = self.delays.iter().copied().min()
            && self.recent.iter().copied().min().unwrap_or(0) > base + HOLE_US as i64
        {
            self.broke(spans);
            self.holes += 1;
            return self.block(pcm, sequence, at_us, false, spans);
        }
        if self.delays.len() == DELAYS_KEPT {
            self.delays.pop_front();
        }
        self.delays.push_back(delay);
        let base = self.delays.iter().copied().min().unwrap_or(0);
        let start_us = (base + (count * block_us) as i64).max(0) as u64;
        // The samples not yet in a window are timed from the block they
        // began in, and each whole window takes its time as it is made, as
        // one at a time: a window's time never depends on the burst, though
        // the timing's base moves.
        let mut partial = self.samples.len() - self.ready.len() * WINDOW;
        if partial == 0 {
            self.partial_from_us = start_us;
        }
        self.samples
            .extend(pcm.iter().map(|sample| f32::from(*sample) / 32_768.0));
        partial += pcm.len();
        while partial >= WINDOW {
            self.ready.push_back(self.partial_from_us);
            self.partial_from_us += WINDOW_US;
            partial -= WINDOW;
        }
        // One window at a time (`cost.burst` 1) each is read as it comes;
        // with LAMP_EYES_SPEECH_BURST they wait for a burst's worth and are
        // read back to back, each into the smoother at its own time.
        let burst = self.cost.burst.max(1);
        while self.ready.len() >= burst {
            if !self.read_windows(burst, spans) {
                return;
            }
            if burst > 1 {
                self.bursts += 1;
            }
        }
    }

    /// Reads the first `count` whole windows waiting, in order, each into
    /// the smoother, the spans taken for each push alone ([`SpansAt`]: with
    /// either saver on the model runs with them free; with both off the
    /// detector's lock is held across the block, the model's call too).
    /// False if the model failed: then the model starts afresh and what was
    /// waiting is let go.
    fn read_windows(&mut self, count: usize, spans: &mut impl SpansAt) -> bool {
        for _ in 0..count {
            let Some(window_us) = self.ready.pop_front() else {
                break;
            };
            let began = Instant::now();
            match self.window() {
                Ok((probability, read)) => {
                    let took = began.elapsed();
                    self.spent += took;
                    self.windows += 1;
                    if !read {
                        self.skipped += 1;
                        self.skipped_spent += took;
                    }
                    let smoother = &mut self.smoother;
                    spans.at(|spans| smoother.push(probability, window_us, spans));
                    self.last_window_end_us = Some(window_us + WINDOW_US);
                }
                Err(_) => {
                    self.failed += 1;
                    self.afresh(spans);
                    return false;
                }
            }
            self.samples.drain(..WINDOW);
        }
        true
    }

    /// The first waiting window's probability, and whether the model read
    /// it. With the gate on, a window under [`GATE_DBFS`] outside the hold is
    /// 0 unread, the model's state kept and its context moved on.
    fn window(&mut self) -> Result<(f32, bool)> {
        let window = &self.samples[..WINDOW];
        if !self.cost.gate {
            return Ok((self.model.probability(window)?, true));
        }
        if !self.gate.reads(window) {
            self.model.skip(window);
            self.gate.passed();
            return Ok((0.0, false));
        }
        let probability = self.model.probability(window)?;
        self.gate.read(probability);
        Ok((probability, true))
    }

    /// One block as the detector's thread takes it: with `held` (no look
    /// made for [`LOOKS_GONE_US`], or the lamp speaking) it is not read and
    /// an open span ends; otherwise as [`Feed::block`], after a restart if
    /// the voice began again. Whether it was read.
    #[allow(clippy::too_many_arguments)]
    pub fn take(
        &mut self,
        pcm: &[i16],
        sequence: u64,
        at_us: u64,
        gap: bool,
        restarted: bool,
        held: bool,
        spans: &mut impl SpansAt,
    ) -> bool {
        if held {
            self.broke(spans);
            return false;
        }
        if restarted {
            self.restarted(spans);
        }
        self.block(pcm, sequence, at_us, gap, spans);
        true
    }

    /// No sound has come since `now_us - GAP_US` or longer: the sound broke,
    /// once for any block since the last break, a window read or not.
    pub fn quiet_since(&mut self, last_block_us: u64, now_us: u64, spans: &mut impl SpansAt) {
        if now_us.saturating_sub(last_block_us) >= GAP_US
            && (self.first_block.is_some() || self.last_window_end_us.is_some())
        {
            self.broke(spans);
        }
    }
}

/// Whether the lamp itself is speaking, or stopped less than
/// [`OWN_VOICE_TAIL_US`] ago, by `voice/state` (fresh within
/// `answered::VOICE_FRESH_US`), read at most every 100 ms.
struct OwnVoice {
    bus: Option<lamp_bus::Bus>,
    read_at_us: u64,
    speaking_until_us: u64,
}

impl OwnVoice {
    fn held(&mut self, now_us: u64) -> bool {
        if now_us.saturating_sub(self.read_at_us) >= 100_000 {
            self.read_at_us = now_us;
            let speaking = self
                .bus
                .as_ref()
                .and_then(|bus| bus.latest(lamp_msgs::VoiceState::TOPIC).ok().flatten())
                .filter(|message| {
                    now_us.saturating_sub(message.header.at_us) < crate::answered::VOICE_FRESH_US
                })
                .and_then(|message| message.parse::<lamp_msgs::VoiceState>().ok())
                .is_some_and(|state| state.state == lamp_msgs::Voice::Speaking);
            self.heard(speaking, now_us);
        }
        now_us < self.speaking_until_us
    }

    /// `voice/state` read at `now_us`: speaking holds the sound unread until
    /// [`OWN_VOICE_TAIL_US`] after.
    fn heard(&mut self, speaking: bool, now_us: u64) {
        if speaking {
            self.speaking_until_us = now_us + OWN_VOICE_TAIL_US;
        }
    }
}

/// Whether the sound is to be left unread now: no look made for
/// [`LOOKS_GONE_US`] (the camera closed), or the lamp speaking itself.
fn held_now(spans: &Shared, voice: &mut OwnVoice, now_us: u64) -> bool {
    !spans.looking(now_us) || voice.held(now_us)
}

/// One `mic2/audio` message as the detector's thread takes it.
#[derive(Clone, Copy, Debug)]
struct Block<'a> {
    /// The voice began again (`publisher_restarted`).
    restarted: bool,
    /// The bus lost some before it.
    gap: bool,
    /// Its publish stamp, as the bus gave it.
    stamp_us: u64,
    /// Its count and samples; `None` when it is not the detector's sound
    /// (refused).
    sound: Option<(u64, &'a [i16])>,
}

/// What became of one message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Took {
    /// Not the detector's sound.
    Refused,
    /// Read by the detector.
    Read,
    /// Held unread (no look, or the lamp speaking), or the spans could not
    /// be had.
    Held,
}

/// The detector's thread's work on one message at `now_us`. First
/// Light-ASD's sound (`LAMP_EYES_ASD_MFCC=own`), before anything asks
/// whether the detector is held: while the read's ring is open (the camera
/// open, seeing permitted) and looks are made ([`Shared::mfcc_target`]),
/// a voice that restarted starts its timing over, whether or not its block
/// is refused (as the stand-in did before splitting it), and every block of
/// the detector's sound goes in, the lamp speaking too, timed by its own
/// stamp, unclamped (as the stand-in timed it); otherwise its framing and
/// timing are let go ([`Filler::close`]). Then the detector's own read as
/// before: `held` asked only of a block of its sound, its time the stamp no
/// later than `now_us`. With both savers off ([`Cost::is_off`]) the spans'
/// lock is held across the whole block, the model's call too, exactly as
/// before them; with either on it is taken for each change alone
/// ([`SpansAt`]), so the looks never wait for the model. Spans that cannot
/// be had (a poisoned lock) leave the block unread, as held.
///
/// [`Filler::close`]: crate::asd::mfcc::Filler::close
fn take<P: Probability>(
    feed: &mut Feed<P>,
    mfcc: &mut Option<crate::asd::mfcc::Filler>,
    spans: &Shared,
    block: &Block<'_>,
    now_us: u64,
    held: impl FnOnce() -> bool,
) -> Took {
    if let Some(target) = spans.mfcc_target(now_us) {
        let filler = mfcc.get_or_insert_with(crate::asd::mfcc::Filler::new);
        if block.restarted {
            filler.restarted();
        }
        if let Some((sequence, pcm)) = block.sound {
            filler.block(pcm, sequence, block.stamp_us, block.gap, target);
        }
    } else if let Some(filler) = mfcc.as_mut() {
        filler.close();
    }
    let Some((sequence, pcm)) = block.sound else {
        return Took::Refused;
    };
    let resting = held();
    let at_us = block.stamp_us.min(now_us);
    if feed.cost().is_off() {
        let read = spans.with(|spans| {
            feed.take(
                pcm,
                sequence,
                at_us,
                block.gap,
                block.restarted,
                resting,
                spans,
            )
        });
        return if read == Some(true) {
            Took::Read
        } else {
            Took::Held
        };
    }
    if spans.0.is_poisoned() {
        return Took::Held;
    }
    let read = feed.take(
        pcm,
        sequence,
        at_us,
        block.gap,
        block.restarted,
        resting,
        &mut &*spans,
    );
    if read { Took::Read } else { Took::Held }
}

/// The minute line's end for the CPU savers ([`Cost`]): with either on,
/// the windows the gate left unread, those the model read and its mean
/// time a window, the bursts, and the time of all windows; off, nothing,
/// so the line is as before.
pub fn cost_words<P: Probability>(feed: &Feed<P>) -> String {
    let cost = feed.cost();
    if cost.is_off() {
        return String::new();
    }
    let read = feed.windows.saturating_sub(feed.skipped);
    let read_ms = if read == 0 {
        0.0
    } else {
        feed.spent.saturating_sub(feed.skipped_spent).as_secs_f64() * 1_000.0 / read as f64
    };
    format!(
        "; savers (gate {}, bursts of {}): {} windows left unread by the gate, {read} read by the model at {read_ms:.3} ms each, {} bursts, {:.1} ms for all windows",
        if cost.gate { "on" } else { "off" },
        cost.burst,
        feed.skipped,
        feed.bursts,
        feed.spent.as_secs_f64() * 1_000.0
    )
}

/// Starts the detector: loads the model at `model` and subscribes to
/// [`TOPIC`] before it returns, so a missing model or bus is said at start,
/// then reads the sound on a thread of its own: only while looks are made
/// ([`Shared::looked`]) and the lamp is not speaking itself; otherwise each
/// block is dropped unread and an open span ends. With `voice_line`
/// (`LAMP_EYES_HEARD_ACTIVITY`), the voice's lines by its speech marks join
/// SPAN's line ([`Spans::voice_activity`]); without it, only the line gate
/// reads the voice's parts. `cost`'s savers are in force on its thread
/// ([`Cost`]; off, every window read as it comes).
pub fn start(model: &Path, voice_line: bool, cost: Cost) -> Result<Shared> {
    let vad = Vad::load(model)?;
    let bus = lamp_bus::Bus::from_environment()?;
    let mut audio = bus.subscribe_typed(TOPIC, "eyes_speech", lamp_msgs::Audio::TYPE)?;
    // The voice's own detector's marks, whose parts join the eyes' spans in
    // the line. Without them the line is the eyes' spans alone, said once.
    let mut marks = match bus.subscribe_typed(
        lamp_msgs::PersonActivity::TOPIC,
        "eyes_speech_activity",
        lamp_msgs::PersonActivity::TYPE,
    ) {
        Ok(marks) => Some(marks),
        Err(error) => {
            eprintln!(
                "lamp-eyes: {ENVIRONMENT}: {} cannot be read ({error}): the line is the eyes' own spans alone",
                lamp_msgs::PersonActivity::TOPIC
            );
            None
        }
    };
    let mut own_voice = OwnVoice {
        bus: Some(bus),
        read_at_us: 0,
        speaking_until_us: 0,
    };
    let shared = Shared::default();
    let spans = shared.clone();
    std::thread::Builder::new()
        .name("eyes-speech".into())
        .spawn(move || {
            let mut feed = Feed::with_cost(vad, cost);
            let mut last_block_us = 0u64;
            let mut last_mark_us = 0u64;
            let mut said = Instant::now();
            let (mut blocks, mut refused, mut unread, mut held) = (0u64, 0u64, 0u64, 0u64);
            // Light-ASD's sound (`LAMP_EYES_ASD_MFCC=own`): made once the
            // read is given ([`Shared::send_mfcc_to`]), none before.
            let mut mfcc: Option<crate::asd::mfcc::Filler> = None;
            loop {
                let received = audio.recv(Duration::from_millis(50));
                // Taken after the wait, so a block is never stamped early.
                let now_us = lamp_ipc::monotonic_us();
                match received {
                    Ok(Some(message)) => {
                        // The detector's sound only: refused otherwise.
                        let sound = lamp_msgs::Audio::split(&message.payload)
                            .ok()
                            .filter(|(head, _)| {
                                head.sample_rate == RATE
                                    && head.channels == 1
                                    && head.sample_format == lamp_msgs::Audio::S16LE
                            })
                            .map(|(head, bytes)| {
                                let pcm: Vec<i16> = bytes
                                    .chunks_exact(2)
                                    .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                                    .collect();
                                (head.sequence, pcm)
                            });
                        let block = Block {
                            restarted: message.publisher_restarted,
                            gap: message.gap > 0,
                            stamp_us: message.header.at_us,
                            sound: sound.as_ref().map(|(sequence, pcm)| (*sequence, pcm.as_slice())),
                        };
                        match take(&mut feed, &mut mfcc, &spans, &block, now_us, || {
                            held_now(&spans, &mut own_voice, now_us)
                        }) {
                            Took::Refused => refused += 1,
                            Took::Read => {
                                last_block_us = now_us;
                                blocks += 1;
                            }
                            Took::Held => held += 1,
                        }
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
                // Both savers off, under the lock as before them ([`take`]).
                if feed.cost().is_off() {
                    spans.with(|spans| feed.quiet_since(last_block_us, now_us, spans));
                } else {
                    feed.quiet_since(last_block_us, now_us, &mut &spans);
                }
                if let Some(marks) = marks.as_mut() {
                    while let Ok(Some(message)) = marks.recv(Duration::ZERO) {
                        let at_us = message.header.at_us.min(now_us);
                        let mark = message
                            .parse::<lamp_msgs::PersonActivity>()
                            .ok()
                            .map(|mark| (mark.speaking, mark.request));
                        let speaking = mark.map(|(speaking, _)| speaking);
                        spans.with(|spans| {
                            spans.voice_activity(
                                message.publisher_restarted,
                                mark,
                                at_us,
                                voice_line,
                            )
                        });
                        if speaking.is_some() {
                            last_mark_us = at_us;
                        }
                    }
                    spans.with(|spans| spans.voice_quiet(last_mark_us, now_us));
                }
                if said.elapsed() >= Duration::from_secs(60) {
                    let opened = spans.with(|spans| spans.opened).unwrap_or(0);
                    let mean_ms = if feed.windows == 0 {
                        0.0
                    } else {
                        feed.spent.as_secs_f64() * 1_000.0 / feed.windows as f64
                    };
                    eprintln!(
                        "lamp-eyes: {ENVIRONMENT}, last minute: {blocks} blocks read, {held} not (no looks or the lamp speaking), {} windows at {mean_ms:.3} ms each, {opened} spans opened since start, {} breaks, {} holes, {} failed, {refused} refused, {unread} reads failed since start{}",
                        feed.windows,
                        feed.breaks,
                        feed.holes,
                        feed.failed,
                        cost_words(&feed)
                    );
                    (blocks, refused, held) = (0, 0, 0);
                    feed.windows = 0;
                    feed.spent = Duration::ZERO;
                    feed.breaks = 0;
                    feed.holes = 0;
                    feed.failed = 0;
                    feed.skipped = 0;
                    feed.skipped_spent = Duration::ZERO;
                    feed.bursts = 0;
                    if let Some(filler) = mfcc.as_mut() {
                        let mean_us = if filler.blocks == 0 {
                            0.0
                        } else {
                            filler.spent.as_secs_f64() * 1_000_000.0 / filler.blocks as f64
                        };
                        let holes = filler.take_holes();
                        eprintln!(
                            "lamp-eyes: {}=own, last minute: {} blocks made {} MFCC frames for Light-ASD, {mean_us:.1} us a block, {} us at most, {} holes",
                            crate::asd::mfcc::ENVIRONMENT,
                            filler.blocks,
                            filler.made,
                            filler.most.as_micros(),
                            holes
                        );
                        filler.said();
                    }
                    said = Instant::now();
                }
            }
        })?;
    Ok(shared)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod cost_tests;
