//! Light-ASD's sound, made inside the eyes (#9157), always: the MFCCs
//! `lamp-eyes-mfcc-standin` served every measured run with
//! `LAMP_MFCC_STANDIN_ALWAYS=on`, made here from the `mic2/audio` blocks the
//! eyes' own speech detector already reads ([`crate::own_speech`]), on that
//! detector's thread, into the read's [`Sound`] as the stand-in's socket
//! records went ([`Filler`]). Nothing after the ring changes. The read has
//! no other source of sound.
//!
//! - **What:** 13 MFCCs per 10 ms of 16 kHz mono, 25 ms windows, as
//!   `python_speech_features.mfcc(audio, 16000, numcep=13, winlen=0.025,
//!   winstep=0.010)` with its defaults ([`Mfcc`]): the stand-in's arithmetic
//!   in its order (but the FFT's, a real-input split), a filter's sum over its
//!   nonzero bins only (the rest add only zeros), so the frames are the
//!   stand-in's on every frame measured (`the_frames_are_python_speech_features_own`
//!   checks them against python_speech_features' own, a fixture, within 1e-5).
//! - **When:** while the camera is open with seeing permitted (the ring
//!   [`Target::is_open`], from `Asd::seeing` to `Asd::clear`) and looks are
//!   made (one within `own_speech::LOOKS_GONE_US`): every block the
//!   detector's thread takes then, whatever the line, the lamp speaking too,
//!   as the stand-in served them all the time, so a read finds the sound of
//!   any second it reads. Otherwise none is made, and the samples not yet
//!   framed and the timing are let go ([`Filler::close`]).
//! - **Timed** as the stand-in timed them ([`Feed::block`]): a block's start
//!   is its count times its length after the first block's, plus the
//!   smallest publish delay of the last 5 s; a block lost on the way starts
//!   the framing again (no window spans the gap), and a voice that restarted
//!   the timing too. Beyond the stand-in, a hole the voice's count does not
//!   show (every block of the last 0.5 s 60 ms or more later than the
//!   timing has them: sound dropped without a count, an overrun) starts the
//!   timing and the framing over from that block, as the detector's own
//!   timing does (`own_speech::HOLE_US`). A frame's time is its first
//!   sample's block's start and its offset in it; the times keep rising.
//! - **Bounded:** the samples not yet framed (under a window and a block),
//!   the blocks they came in, 5 s of publish delays and the read's ring of
//!   the last 2 s (`RING_US`, the read's one-second window and as much
//!   again). All are kept in buffers that reach their size in the first
//!   seconds; after that a block allocates nothing.
//! - **Privacy:** in memory only: never written, logged, sent or said on the
//!   bus. Each goes from the ring 2 s after it
//!   was heard (by its own age, on the read's crop thread), and all at once
//!   when the read clears (the camera closed, failed or seeing not
//!   permitted): the clear shuts the ring first, and [`Filler::block`]
//!   checks it under the ring's lock, so nothing goes in after the clear
//!   until the camera is open again.

use super::{Counts, MfccRecord, Sound};
use crate::npu::asd::MFCC;
use crate::own_speech::{HOLE_US, RECENT_BLOCKS};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// The sound's rate: `mic2/audio`'s.
pub const RATE: u32 = 16_000;
/// A frame's window: 25 ms.
pub const WINDOW: usize = 400;
/// A frame's step: 10 ms.
pub const STEP: usize = 160;
const NFFT: usize = 512;
/// The complex FFT's points: a real FFT of [`NFFT`] is one of half as many
/// complex points, the even samples real and the odd imaginary, then split.
const HALF: usize = NFFT / 2;
const NFILT: usize = 26;
const PREEMPH: f64 = 0.97;
const LIFTER: f64 = 22.0;
const BINS: usize = NFFT / 2 + 1;
// The window's samples pair up as the FFT's complex points, and fit in it.
const _: () = assert!(WINDOW.is_multiple_of(2) && WINDOW <= NFFT);
/// Blocks whose publish delay is kept for the timing: 5 s of 20 ms blocks.
pub const DELAYS_KEPT: usize = 250;
/// Room for the samples not yet framed: a window and a few blocks.
const SAMPLES_ROOM: usize = WINDOW + 4 * 320;
/// Room for the blocks those samples came in.
const BLOCKS_ROOM: usize = 8;
/// Room for one block's frames.
const FRAMES_ROOM: usize = 16;

fn hz_to_mel(hz: f64) -> f64 {
    2595.0 * (1.0 + hz / 700.0).log10()
}

fn mel_to_hz(mel: f64) -> f64 {
    700.0 * (10f64.powf(mel / 2595.0) - 1.0)
}

/// The coefficients of one window: python_speech_features' filter bank,
/// DCT and lifter after a real-input FFT (a 256-point complex radix-2 FFT
/// and its split), all in f64. The FFT does half the work of a 512-point
/// complex one with its imaginary half zero. In f32 it missed
/// python_speech_features by 1.5e-5 (a quiet filter's log), over the 1e-5
/// bar, so it stays f64.
pub struct Mfcc {
    bank: Vec<[f64; BINS]>,
    /// Each filter's bins from its first nonzero weight to past its last.
    spans: [(usize, usize); NFILT],
    dct: [[f64; NFILT]; MFCC],
    lift: [f64; MFCC],
    /// Where each of the complex FFT's inputs goes: its index's bits reversed.
    reversed: [usize; HALF],
    /// Each radix-2 stage's twiddles, one after another, so a stage reads
    /// its own in order: for a stage of half size `h`, `h` of them from
    /// `h - 1`, e^(-2 pi i k / 2h).
    stage_re: [f64; HALF - 1],
    stage_im: [f64; HALF - 1],
    /// The split's: e^(-2 pi i k / NFFT) for each output bin k.
    split_re: [f64; BINS],
    split_im: [f64; BINS],
}

impl Default for Mfcc {
    fn default() -> Self {
        Self::new()
    }
}

impl Mfcc {
    pub fn new() -> Self {
        let (low, high) = (hz_to_mel(0.0), hz_to_mel(f64::from(RATE) / 2.0));
        let points: Vec<f64> = (0..NFILT + 2)
            .map(|i| {
                if i == NFILT + 1 {
                    high
                } else {
                    low + i as f64 * ((high - low) / (NFILT + 1) as f64)
                }
            })
            .map(|mel| ((NFFT + 1) as f64 * mel_to_hz(mel) / f64::from(RATE)).floor())
            .collect();
        let bank: Vec<[f64; BINS]> = (0..NFILT)
            .map(|j| {
                let mut filter = [0.0; BINS];
                let (a, b, c) = (points[j], points[j + 1], points[j + 2]);
                for (i, weight) in filter
                    .iter_mut()
                    .enumerate()
                    .take(b as usize)
                    .skip(a as usize)
                {
                    *weight = (i as f64 - a) / (b - a);
                }
                for (i, weight) in filter
                    .iter_mut()
                    .enumerate()
                    .take(c as usize)
                    .skip(b as usize)
                {
                    *weight = (c - i as f64) / (c - b);
                }
                filter
            })
            .collect();
        let mut spans = [(0, 0); NFILT];
        for (span, filter) in spans.iter_mut().zip(&bank) {
            if let (Some(first), Some(last)) = (
                filter.iter().position(|weight| *weight != 0.0),
                filter.iter().rposition(|weight| *weight != 0.0),
            ) {
                *span = (first, last + 1);
            }
        }
        let mut dct = [[0.0; NFILT]; MFCC];
        for (k, row) in dct.iter_mut().enumerate() {
            let scale = if k == 0 {
                (1.0 / NFILT as f64).sqrt()
            } else {
                (2.0 / NFILT as f64).sqrt()
            };
            for (n, cell) in row.iter_mut().enumerate() {
                *cell = scale
                    * (std::f64::consts::PI * k as f64 * (2 * n + 1) as f64 / (2 * NFILT) as f64)
                        .cos();
            }
        }
        let mut lift = [0.0; MFCC];
        for (n, value) in lift.iter_mut().enumerate() {
            *value = 1.0 + (LIFTER / 2.0) * (std::f64::consts::PI * n as f64 / LIFTER).sin();
        }
        let bits = HALF.trailing_zeros();
        let mut reversed = [0; HALF];
        for (i, slot) in reversed.iter_mut().enumerate() {
            *slot = i.reverse_bits() >> (usize::BITS - bits);
        }
        let mut stage_re = [0.0; HALF - 1];
        let mut stage_im = [0.0; HALF - 1];
        let mut half = 1;
        while half < HALF {
            for k in 0..half {
                let angle = -std::f64::consts::PI * k as f64 / half as f64;
                stage_re[half - 1 + k] = angle.cos();
                stage_im[half - 1 + k] = angle.sin();
            }
            half *= 2;
        }
        let mut split_re = [0.0; BINS];
        let mut split_im = [0.0; BINS];
        for k in 0..BINS {
            let angle = -2.0 * std::f64::consts::PI * k as f64 / NFFT as f64;
            split_re[k] = angle.cos();
            split_im[k] = angle.sin();
        }
        Self {
            bank,
            spans,
            dct,
            lift,
            reversed,
            stage_re,
            stage_im,
            split_re,
            split_im,
        }
    }

    /// The power of each of the window's [`BINS`] bins, |X_k|^2 / NFFT, its
    /// samples zero-padded to [`NFFT`]: the even samples as the real parts and
    /// the odd as the imaginary of [`HALF`] complex points (each put at its
    /// bit-reversed place as it is read), an iterative radix-2 FFT of those,
    /// then each bin split from the FFT's bins k and HALF - k.
    fn power(&self, window: &[f64; WINDOW], power: &mut [f64; BINS]) {
        let mut re = [0.0; HALF];
        let mut im = [0.0; HALF];
        for (m, pair) in window.chunks_exact(2).enumerate() {
            let at = self.reversed[m];
            re[at] = pair[0];
            im[at] = pair[1];
        }
        let mut half = 1;
        while half < HALF {
            let size = 2 * half;
            let tw_re = &self.stage_re[half - 1..size - 1];
            let tw_im = &self.stage_im[half - 1..size - 1];
            for start in (0..HALF).step_by(size) {
                let (a_re, b_re) = re[start..start + size].split_at_mut(half);
                let (a_im, b_im) = im[start..start + size].split_at_mut(half);
                for k in 0..half {
                    let (wr, wi) = (tw_re[k], tw_im[k]);
                    let tr = b_re[k] * wr - b_im[k] * wi;
                    let ti = b_re[k] * wi + b_im[k] * wr;
                    b_re[k] = a_re[k] - tr;
                    b_im[k] = a_im[k] - ti;
                    a_re[k] += tr;
                    a_im[k] += ti;
                }
            }
            half = size;
        }
        // X_k = E_k + W^k O_k, E_k = (Z_k + conj Z_(HALF-k)) / 2 and
        // O_k = -i (Z_k - conj Z_(HALF-k)) / 2, the indices taken mod HALF.
        for (k, slot) in power.iter_mut().enumerate() {
            let (a, b) = (k % HALF, (HALF - k) % HALF);
            let (e_re, e_im) = (0.5 * (re[a] + re[b]), 0.5 * (im[a] - im[b]));
            let (o_re, o_im) = (0.5 * (im[a] + im[b]), -0.5 * (re[a] - re[b]));
            let (wr, wi) = (self.split_re[k], self.split_im[k]);
            let x_re = e_re + wr * o_re - wi * o_im;
            let x_im = e_im + wr * o_im + wi * o_re;
            *slot = (x_re * x_re + x_im * x_im) / NFFT as f64;
        }
    }

    /// The coefficients of one window of preemphasised sound: the first is
    /// the log of the frame's energy, as python_speech_features' `appendEnergy`.
    pub fn frame(&self, window: &[f64; WINDOW]) -> [f32; MFCC] {
        let mut power = [0.0; BINS];
        self.power(window, &mut power);
        let energy = power.iter().sum::<f64>();
        let energy = if energy == 0.0 { f64::EPSILON } else { energy };
        let mut logs = [0.0; NFILT];
        for ((slot, filter), &(from, to)) in logs.iter_mut().zip(&self.bank).zip(&self.spans) {
            let sum = filter[from..to]
                .iter()
                .zip(&power[from..to])
                .map(|(w, p)| w * p)
                .sum::<f64>();
            *slot = if sum == 0.0 { f64::EPSILON } else { sum }.ln();
        }
        let mut out = [0.0f32; MFCC];
        for (k, slot) in out.iter_mut().enumerate() {
            *slot = (self.dct[k]
                .iter()
                .zip(&logs)
                .map(|(c, l)| c * l)
                .sum::<f64>()
                * self.lift[k]) as f32;
        }
        out[0] = energy.ln() as f32;
        out
    }
}

/// Blocks of `mic2/audio` in, timed frames out, as the stand-in made them:
/// the preemphasised samples not yet framed, the start of each block they
/// came in (each frame takes its time from its own first sample's block),
/// and the blocks' timing by the voice's count.
pub struct Feed {
    mfcc: Mfcc,
    samples: VecDeque<f64>,
    /// The overall index of `samples[0]`.
    consumed: u64,
    /// Each block still holding unframed samples: its first sample's overall
    /// index and its start time.
    blocks: VecDeque<(u64, u64)>,
    previous: f64,
    last_at: Option<u64>,
    last_sequence: Option<u64>,
    /// The first block's count since the voice (re)started.
    first_block: Option<u64>,
    /// The last [`DELAYS_KEPT`] blocks' publish delays against their count.
    delays: VecDeque<i64>,
    /// The last [`RECENT_BLOCKS`] of them, for a hole the count does not show.
    recent: VecDeque<i64>,
    /// Holes found since the last [`Feed::take_holes`].
    holes: u64,
}

impl Default for Feed {
    fn default() -> Self {
        Self::new()
    }
}

impl Feed {
    pub fn new() -> Self {
        Self {
            mfcc: Mfcc::new(),
            samples: VecDeque::with_capacity(SAMPLES_ROOM),
            consumed: 0,
            blocks: VecDeque::with_capacity(BLOCKS_ROOM),
            previous: 0.0,
            last_at: None,
            last_sequence: None,
            first_block: None,
            delays: VecDeque::with_capacity(DELAYS_KEPT),
            recent: VecDeque::with_capacity(RECENT_BLOCKS),
            holes: 0,
        }
    }

    /// The voice began again: the timing starts over, and the framing.
    pub fn restarted(&mut self) {
        self.first_block = None;
        self.delays.clear();
        self.recent.clear();
        self.reset();
    }

    /// The holes found since the last call.
    pub fn take_holes(&mut self) -> u64 {
        std::mem::take(&mut self.holes)
    }

    /// Lost sound: the framing starts again, so no window joins sound from
    /// either side of a gap. The frames' times still keep rising.
    fn reset(&mut self) {
        self.consumed += self.samples.len() as u64;
        self.samples.clear();
        self.blocks.clear();
        self.previous = 0.0;
    }

    /// One block: its samples, the voice's count for it, when it was
    /// published (`at_us`, the bus's stamp) and whether the bus lost any
    /// before it (`gap`). Each frame it completes goes to `out` with its
    /// time. A block with no samples is only counted: it starts no window.
    pub fn block(
        &mut self,
        pcm: &[i16],
        sequence: u64,
        at_us: u64,
        gap: bool,
        out: &mut impl FnMut(u64, [f32; MFCC]),
    ) {
        if gap || self.last_sequence.is_some_and(|last| sequence != last + 1) {
            self.reset();
        }
        self.last_sequence = Some(sequence);
        if pcm.is_empty() {
            return;
        }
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
        // the timing: sound was dropped without a count (an overrun), and
        // what follows is not where the count puts it. The timing and the
        // framing start afresh from this block, as the detector's own do.
        if self.recent.len() == RECENT_BLOCKS
            && let Some(base) = self.delays.iter().copied().min()
            && self.recent.iter().copied().min().unwrap_or(0) > base + HOLE_US as i64
        {
            self.restarted();
            self.holes += 1;
            return self.block(pcm, sequence, at_us, false, out);
        }
        if self.delays.len() == DELAYS_KEPT {
            self.delays.pop_front();
        }
        self.delays.push_back(delay);
        let base = self.delays.iter().copied().min().unwrap_or(0);
        let start_us = (base + (count * block_us) as i64).max(0) as u64;
        self.push(pcm, start_us, out);
    }

    fn push(&mut self, pcm: &[i16], start_us: u64, out: &mut impl FnMut(u64, [f32; MFCC])) {
        self.blocks
            .push_back((self.consumed + self.samples.len() as u64, start_us));
        for &sample in pcm {
            let value = f64::from(sample);
            self.samples.push_back(value - PREEMPH * self.previous);
            self.previous = value;
        }
        while self.samples.len() >= WINDOW {
            let mut window = [0.0; WINDOW];
            for (slot, value) in window.iter_mut().zip(&self.samples) {
                *slot = *value;
            }
            // The block holding this window's first sample.
            while self.blocks.len() > 1 && self.blocks[1].0 <= self.consumed {
                self.blocks.pop_front();
            }
            let (first, block_us) = self
                .blocks
                .front()
                .copied()
                .unwrap_or((self.consumed, start_us));
            let mut at = block_us + (self.consumed - first) * 1_000_000 / u64::from(RATE);
            // Kept rising: the read keeps only a frame later than the last.
            if let Some(last) = self.last_at
                && at <= last
            {
                at = last + 1;
            }
            self.last_at = Some(at);
            out(at, self.mfcc.frame(&window));
            self.samples.drain(..STEP);
            self.consumed += STEP as u64;
        }
    }
}

/// Where the frames go: the read's ring ([`super::Asd::sound`]) and its
/// counts, and whether the ring takes them now: the camera open with seeing
/// permitted (`Asd::seeing` to `Asd::clear`).
#[derive(Clone, Debug)]
pub struct Target {
    pub sound: Arc<Mutex<Sound>>,
    pub counts: Arc<Mutex<Counts>>,
    pub open: Arc<AtomicBool>,
}

impl Target {
    /// Whether the ring takes the eyes' own MFCCs now.
    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }
}

/// The detector's thread's part: each block's frames into the [`Target`],
/// each as a record of one frame (so each keeps its own time, as the
/// stand-in's records of consecutive frames did) and counted as one of the
/// read's MFCC records (so 100 a second, where the stand-in's records
/// carried up to 10 frames each); and what that cost, for the journal's
/// minute line.
pub struct Filler {
    feed: Feed,
    frames: Vec<(u64, [f32; MFCC])>,
    record: MfccRecord,
    /// Whether a block was taken since the last [`Filler::close`].
    taking: bool,
    /// Blocks taken, frames made, and the time that took in all and at most
    /// for one block, since the last minute's line.
    pub blocks: u64,
    pub made: u64,
    pub spent: Duration,
    pub most: Duration,
}

impl Default for Filler {
    fn default() -> Self {
        Self::new()
    }
}

impl Filler {
    pub fn new() -> Self {
        Self {
            feed: Feed::new(),
            frames: Vec::with_capacity(FRAMES_ROOM),
            record: MfccRecord {
                at_us: 0,
                line: 0,
                frames: vec![[0.0; MFCC]],
            },
            taking: false,
            blocks: 0,
            made: 0,
            spent: Duration::ZERO,
            most: Duration::ZERO,
        }
    }

    /// The voice began again ([`Feed::restarted`]).
    pub fn restarted(&mut self) {
        self.feed.restarted();
    }

    /// No block is taken for now (the ring shut, or no look made): the
    /// samples not yet framed and the timing are let go, so nothing of the
    /// sound is held meanwhile and the next block starts afresh.
    pub fn close(&mut self) {
        if std::mem::take(&mut self.taking) {
            self.feed.restarted();
        }
    }

    /// One block ([`Feed::block`]), its frames pushed into `target`'s ring
    /// if the ring is open, checked under its lock: after `Asd::clear` has
    /// shut and emptied it, nothing goes in.
    pub fn block(&mut self, pcm: &[i16], sequence: u64, at_us: u64, gap: bool, target: &Target) {
        let began = Instant::now();
        self.taking = true;
        self.frames.clear();
        let frames = &mut self.frames;
        self.feed
            .block(pcm, sequence, at_us, gap, &mut |at, frame| {
                frames.push((at, frame))
            });
        if !self.frames.is_empty()
            && let Ok(mut sound) = target.sound.lock()
            && target.is_open()
        {
            for (at, frame) in &self.frames {
                self.record.at_us = *at;
                self.record.frames[0] = *frame;
                sound.push(&self.record);
            }
            drop(sound);
            if let Ok(mut counts) = target.counts.lock() {
                counts.mfcc_records += self.frames.len() as u64;
            }
        }
        self.blocks += 1;
        self.made += self.frames.len() as u64;
        let took = began.elapsed();
        self.spent += took;
        self.most = self.most.max(took);
    }

    /// Holes found since the last call ([`Feed::block`]).
    pub fn take_holes(&mut self) -> u64 {
        self.feed.take_holes()
    }

    /// The minute's numbers start again.
    pub fn said(&mut self) {
        self.blocks = 0;
        self.made = 0;
        self.spent = Duration::ZERO;
        self.most = Duration::ZERO;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The power spectrum as lamp-eyes made it before the real FFT: a
    /// 512-point complex radix-2 FFT of the zero-padded window, all in f64.
    fn power_f64(window: &[f64; WINDOW]) -> [f64; BINS] {
        let mut re = [0.0; NFFT];
        let mut im = [0.0; NFFT];
        re[..WINDOW].copy_from_slice(window);
        let bits = NFFT.trailing_zeros();
        for i in 0..NFFT {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut size = 2;
        while size <= NFFT {
            let half = size / 2;
            for start in (0..NFFT).step_by(size) {
                for k in 0..half {
                    let angle = -2.0 * std::f64::consts::PI * k as f64 / size as f64;
                    let (wr, wi) = (angle.cos(), angle.sin());
                    let (a, b) = (start + k, start + k + half);
                    let tr = re[b] * wr - im[b] * wi;
                    let ti = re[b] * wi + im[b] * wr;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            size *= 2;
        }
        let mut power = [0.0; BINS];
        for (i, slot) in power.iter_mut().enumerate() {
            *slot = (re[i] * re[i] + im[i] * im[i]) / NFFT as f64;
        }
        power
    }

    /// A window of preemphasised made-up sound at `level` (a sample's
    /// largest size), from a seed.
    fn window_of(seed: u64, level: f64) -> [f64; WINDOW] {
        let mut state = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let mut previous = 0.0;
        let mut window = [0.0; WINDOW];
        for (n, slot) in window.iter_mut().enumerate() {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let noise = ((state >> 33) as f64 / f64::from(1u32 << 31)) - 0.5;
            let tone = (n as f64 * (0.05 + (seed % 7) as f64 * 0.11)).sin();
            let value = (level * (0.7 * tone + 0.3 * noise)).round();
            *slot = value - PREEMPH * previous;
            previous = value;
        }
        window
    }

    /// The real FFT against the complex one it replaced, on windows from
    /// quiet to full scale and silence: each bin within 1e-12 of the
    /// window's largest bin, and each f32 coefficient the same or one f32
    /// step away. An
    /// equivalence test: it passes with either code; it pins that the split
    /// gives the same spectrum.
    #[test]
    fn the_real_fft_keeps_the_f64_spectrum_and_coefficients() {
        let mfcc = Mfcc::new();
        let (mut worst_bin, mut worst_ulps) = (0f64, 0u32);
        for seed in 0..200u64 {
            let level = [30.0, 300.0, 3_000.0, 32_000.0][(seed % 4) as usize];
            let window = window_of(seed, level);
            let want = power_f64(&window);
            let mut got = [0.0; BINS];
            mfcc.power(&window, &mut got);
            let largest = want.iter().copied().fold(0.0, f64::max);
            for (got, want) in got.iter().zip(want) {
                worst_bin = worst_bin.max((got - want).abs() / largest);
            }
        }
        // The coefficients: today's frame against one made from the f64
        // spectrum through the same bank, DCT and lifter.
        for seed in 0..200u64 {
            let level = [30.0, 300.0, 3_000.0, 32_000.0][(seed % 4) as usize];
            let window = window_of(seed, level);
            let power = power_f64(&window);
            let energy = power.iter().sum::<f64>();
            let mut logs = [0.0; NFILT];
            for ((slot, filter), &(from, to)) in logs.iter_mut().zip(&mfcc.bank).zip(&mfcc.spans) {
                let sum = filter[from..to]
                    .iter()
                    .zip(&power[from..to])
                    .map(|(w, p)| w * p)
                    .sum::<f64>();
                *slot = if sum == 0.0 { f64::EPSILON } else { sum }.ln();
            }
            let got = mfcc.frame(&window);
            let mut want = [energy.ln() as f32; MFCC];
            for (k, slot) in want.iter_mut().enumerate().skip(1) {
                *slot = (mfcc.dct[k]
                    .iter()
                    .zip(&logs)
                    .map(|(c, l)| c * l)
                    .sum::<f64>()
                    * mfcc.lift[k]) as f32;
            }
            // Apart by how many f32 steps, each coefficient being f32.
            for (got, want) in got.iter().zip(want) {
                worst_ulps = worst_ulps.max(got.to_bits().abs_diff(want.to_bits()));
            }
        }
        eprintln!(
            "the real FFT: a bin at most {worst_bin:e} of the largest away, a coefficient at most {worst_ulps} f32 steps"
        );
        assert!(
            worst_bin <= 1e-12,
            "a bin {worst_bin:e} of the largest away"
        );
        assert!(worst_ulps <= 1, "a coefficient {worst_ulps} f32 steps away");
        // Silence stays silence: every bin exactly 0.
        let mut got = [1.0; BINS];
        mfcc.power(&[0.0; WINDOW], &mut got);
        assert!(got.iter().all(|bin| *bin == 0.0));
    }

    /// A 20 ms block of a made-up sound, `k` its count.
    fn block(k: u64) -> Vec<i16> {
        (0..320u64)
            .map(|i| ((((k * 320 + i) * 7919) % 4001) as i64 - 2000) as i16)
            .collect()
    }

    fn target() -> Target {
        Target {
            sound: Arc::new(Mutex::new(Sound::default())),
            counts: Arc::new(Mutex::new(Counts::default())),
            open: Arc::new(AtomicBool::new(true)),
        }
    }

    #[test]
    fn a_filters_nonzero_bins_are_inside_its_span() {
        let mfcc = Mfcc::new();
        for (filter, &(from, to)) in mfcc.bank.iter().zip(&mfcc.spans) {
            assert!(from < to, "an empty filter");
            for (bin, weight) in filter.iter().enumerate() {
                assert!(*weight == 0.0 || (from..to).contains(&bin), "bin {bin}");
            }
        }
    }

    #[test]
    fn frames_come_every_ten_ms_timed_by_the_blocks_count() {
        let mut feed = Feed::new();
        let mut all = Vec::new();
        // Published at each block's end, 30 ms late, with 0 to 40 ms more.
        for k in 0..10u64 {
            let at = 1_000_000 + (k + 1) * 20_000 + 30_000 + (k * 13_000) % 40_000;
            feed.block(&block(k), 7 + k, at, false, &mut |at, frame| {
                all.push((at, frame))
            });
        }
        // 3200 samples: (3200 - 400) / 160 + 1 = 18 windows, the first at the
        // smallest delay's start.
        assert_eq!(all.len(), 18);
        assert_eq!(all[0].0, 1_030_000);
        assert!(all.windows(2).all(|pair| pair[1].0 == pair[0].0 + 10_000));
    }

    #[test]
    fn a_lost_block_starts_the_framing_again_and_a_restart_the_timing() {
        let mut feed = Feed::new();
        let mut all = Vec::new();
        let mut take = |feed: &mut Feed, k: u64, sequence: u64, at: u64, gap: bool| {
            let mut made = Vec::new();
            feed.block(&block(k), sequence, at, gap, &mut |at, frame| {
                made.push((at, frame))
            });
            all.extend(made.iter().copied());
            made
        };
        for k in 0..5u64 {
            take(&mut feed, k, k, (k + 1) * 20_000, false);
        }
        // Block 5 lost: block 6 starts no window on its own.
        assert!(take(&mut feed, 6, 6, 7 * 20_000, false).is_empty());
        let after = take(&mut feed, 7, 7, 8 * 20_000, false);
        assert_eq!(after[0].0, 120_000, "timed by its count");
        // The bus said it lost some: the same.
        assert!(take(&mut feed, 8, 8, 9 * 20_000, true).is_empty());
        // A restart: counted afresh from its first block, at its own delay.
        feed.restarted();
        assert!(take(&mut feed, 9, 0, 5_000_020_000, false).is_empty());
        let restarted = take(&mut feed, 10, 1, 5_000_040_000, false);
        assert_eq!(restarted[0].0, 5_000_000_000);
        assert!(all.windows(2).all(|pair| pair[1].0 > pair[0].0), "rising");
    }

    #[test]
    fn the_frames_reach_the_reads_ring_and_its_count() {
        let target = target();
        let mut filler = Filler::new();
        for k in 0..150u64 {
            filler.block(&block(k), k, (k + 1) * 20_000, false, &target);
        }
        // 3 s of sound: 298 frames made, the ring holding the last 2 s.
        assert_eq!(filler.made, 298);
        assert_eq!(target.counts.lock().unwrap().mfcc_records, 298);
        let sound = target.sound.lock().unwrap();
        assert_eq!(sound.newest_us(), Some(2_970_000));
        assert_eq!(sound.oldest_us(), Some(970_000));
        assert!(sound.second(1_900_000).is_some());
    }

    #[test]
    fn a_block_with_no_samples_frames_nothing_and_holds_no_place() {
        let mut feed = Feed::new();
        let mut made = 0;
        for k in 0..1_000u64 {
            feed.block(&[], k, (k + 1) * 20_000, false, &mut |_, _| made += 1);
        }
        assert_eq!(made, 0);
        assert!(feed.blocks.is_empty() && feed.samples.is_empty() && feed.delays.is_empty());
    }

    #[test]
    fn after_the_first_seconds_the_buffers_grow_no_more() {
        let target = target();
        let mut filler = Filler::new();
        let room = |filler: &Filler, target: &Target| {
            (
                filler.feed.samples.capacity(),
                filler.feed.blocks.capacity(),
                filler.feed.delays.capacity(),
                filler.feed.recent.capacity(),
                filler.frames.capacity(),
                filler.record.frames.capacity(),
                target.sound.lock().unwrap().frames.capacity(),
            )
        };
        let blocks: Vec<Vec<i16>> = (0..10).map(block).collect();
        for k in 0..300u64 {
            filler.block(
                &blocks[k as usize % 10],
                k,
                (k + 1) * 20_000,
                false,
                &target,
            );
        }
        let before = room(&filler, &target);
        for k in 300..3_000u64 {
            filler.block(
                &blocks[k as usize % 10],
                k,
                (k + 1) * 20_000,
                false,
                &target,
            );
        }
        assert_eq!(room(&filler, &target), before);
        assert!(filler.feed.delays.len() == DELAYS_KEPT && filler.feed.blocks.len() <= 3);
    }

    #[test]
    fn a_hole_the_count_does_not_show_starts_the_timing_over() {
        let mut feed = Feed::new();
        let mut all = Vec::new();
        // 2 s on time; then the sound loses 100 ms the count does not show:
        // every later block is published 100 ms later than its count says.
        for k in 0..200u64 {
            let late = if k < 100 { 0 } else { 100_000 };
            feed.block(
                &block(k),
                k,
                (k + 1) * 20_000 + late,
                false,
                &mut |at, frame| all.push((k, at, frame)),
            );
        }
        assert_eq!(feed.take_holes(), 1, "found once");
        assert_eq!(feed.take_holes(), 0);
        // Until the hole shows (25 blocks late), frames are timed by the
        // count, 100 ms early; from the block that shows it, by their sound.
        let early = all
            .iter()
            .find(|(k, _, _)| *k == 110)
            .expect("a frame of block 110");
        // Its first frame starts block 109, as the count has it.
        assert_eq!(early.1, 109 * 20_000, "by the count, before it shows");
        let timed = all.iter().filter(|(k, _, _)| *k >= 130).collect::<Vec<_>>();
        assert!(!timed.is_empty());
        for (k, at, _) in timed {
            // A frame made with block k starts in block k - 1, which began
            // 100 ms after its count's place.
            let began = (k - 1) * 20_000 + 100_000;
            assert!((began..began + 20_000).contains(at), "block {k}: {at}");
        }
        assert!(all.windows(2).all(|pair| pair[1].1 > pair[0].1), "rising");
    }

    #[test]
    fn a_publishing_jitter_under_the_hole_is_no_hole() {
        let mut feed = Feed::new();
        for k in 0..1_000u64 {
            // Bunched publishing: up to 55 ms late, a quarter on time.
            let late = if k % 4 == 0 { 0 } else { 55_000 };
            feed.block(&block(k), k, (k + 1) * 20_000 + late, false, &mut |_, _| {});
        }
        assert_eq!(feed.take_holes(), 0);
    }

    #[test]
    fn a_shut_ring_takes_nothing_and_closing_lets_the_sound_go() {
        let target = target();
        let mut filler = Filler::new();
        for k in 0..50u64 {
            filler.block(&block(k), k, (k + 1) * 20_000, false, &target);
        }
        assert!(!target.sound.lock().unwrap().is_empty());
        // The read clears: shut, then emptied.
        target.open.store(false, Ordering::SeqCst);
        target.sound.lock().unwrap().clear();
        let counted = target.counts.lock().unwrap().mfcc_records;
        for k in 50..100u64 {
            filler.block(&block(k), k, (k + 1) * 20_000, false, &target);
        }
        assert!(target.sound.lock().unwrap().is_empty(), "stays empty");
        assert_eq!(target.counts.lock().unwrap().mfcc_records, counted);
        // Closed: nothing of the sound or its timing is held.
        filler.close();
        assert!(filler.feed.samples.is_empty() && filler.feed.delays.is_empty());
        // Open again: filled again, timed afresh from the next block.
        target.open.store(true, Ordering::SeqCst);
        for k in 200..203u64 {
            filler.block(&block(k), k, (k + 1) * 20_000 + 5_000, false, &target);
        }
        let sound = target.sound.lock().unwrap();
        assert_eq!(sound.oldest_us(), Some(200 * 20_000 + 5_000));
    }

    /// `made_up()` of `tests/fixtures/asd_mfcc/make_reference.py`, number for
    /// number, with integers only: 0.5 s of a triangle chirp from 200 Hz to
    /// 3.2 kHz, two triangle tones in noise, silence, a triangle clipped at
    /// full scale, and loud noise.
    fn made_up() -> Vec<i16> {
        fn triangle(phase: u64, amplitude: i64) -> i64 {
            let p = (phase >> 16) as i64;
            let t = if p < 32_768 { p } else { 65_535 - p };
            t * 2 * amplitude / 32_767 - amplitude
        }
        let (mut st, mut chirp, mut tone_a, mut tone_b, mut clip) =
            (12_345u64, 0u64, 0u64, 0u64, 0u64);
        (0..8_000u64)
            .map(|n| {
                st = (st * 1_103_515_245 + 12_345) % (1 << 31);
                let x = match n / 1_600 {
                    0 => {
                        chirp = (chirp + 53_687_091 + n * 503_000) % (1 << 32);
                        triangle(chirp, 8_000)
                    }
                    1 => {
                        tone_a = (tone_a + 118_111_600) % (1 << 32);
                        tone_b = (tone_b + 832_149_914) % (1 << 32);
                        triangle(tone_a, 6_000)
                            + triangle(tone_b, 3_000)
                            + ((st >> 16) % 401) as i64
                            - 200
                    }
                    2 => 0,
                    3 => {
                        clip = (clip + 40_265_318) % (1 << 32);
                        triangle(clip, 40_000)
                    }
                    _ => ((st >> 16) % 16_001) as i64 - 8_000,
                };
                x.clamp(-32_768, 32_767) as i16
            })
            .collect()
    }

    /// python_speech_features' own MFCCs of the made-up signal (the fixture,
    /// numbers only: `make_reference.py` makes it), within 1e-5, through the
    /// blocks as the bus gives them.
    #[test]
    fn the_frames_are_python_speech_features_own() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/asd_mfcc/reference.json");
        let reference: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let signal = made_up();
        assert_eq!(reference["samples"].as_u64(), Some(signal.len() as u64));
        let first: Vec<i64> = reference["first_samples"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_i64().unwrap())
            .collect();
        let ours: Vec<i64> = signal[4_790..4_810].iter().map(|&v| i64::from(v)).collect();
        assert_eq!(ours, first, "the same signal");
        let expected = reference["frames"].as_array().unwrap();
        let mut feed = Feed::new();
        let mut made = Vec::new();
        for (k, block) in signal.chunks(320).enumerate() {
            let k = k as u64;
            feed.block(block, k, (k + 1) * 20_000, false, &mut |at, frame| {
                made.push((at, frame))
            });
        }
        assert_eq!(made.len(), expected.len(), "whole windows");
        let mut most = 0f64;
        for (index, ((at, frame), want)) in made.iter().zip(expected).enumerate() {
            assert_eq!(*at, index as u64 * 10_000, "frame {index}'s time");
            let want = want.as_array().unwrap();
            assert_eq!(want.len(), MFCC);
            for (got, want) in frame.iter().zip(want) {
                most = most.max((f64::from(*got) - want.as_f64().unwrap()).abs());
            }
        }
        assert!(
            most <= 1e-5,
            "differs from python_speech_features by {most:e}"
        );
    }
}
