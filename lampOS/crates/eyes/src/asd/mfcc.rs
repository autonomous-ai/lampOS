//! Light-ASD's sound made inside the eyes (`LAMP_EYES_ASD_MFCC=own`, #9157):
//! the MFCCs `lamp-eyes-mfcc-standin` served every measured run with
//! `LAMP_MFCC_STANDIN_ALWAYS=on`, made here from the `mic2/audio` blocks the
//! eyes' own speech detector already reads ([`crate::own_speech`]), on that
//! detector's thread, into the read's [`Sound`] as the stand-in's socket
//! records went ([`Filler`]). Nothing after the ring changes.
//!
//! - **What:** 13 MFCCs per 10 ms of 16 kHz mono, 25 ms windows, as
//!   `python_speech_features.mfcc(audio, 16000, numcep=13, winlen=0.025,
//!   winstep=0.010)` with its defaults ([`Mfcc`]): the stand-in's arithmetic
//!   in its order, a filter's sum taken over its nonzero bins only (the bins
//!   left out add nothing but zeros), so the frames are the stand-in's bit
//!   for bit (the stand-in's tests compare the two).
//! - **When:** every block the detector's thread takes, whatever the line and
//!   whatever holds the detector (no look, the lamp speaking), as the
//!   stand-in served them all the time: a read finds the sound of any second.
//! - **Timed** as the stand-in timed them ([`Feed::block`]): a block's start
//!   is its count times its length after the first block's, plus the
//!   smallest publish delay of the last 5 s; a block lost on the way starts
//!   the framing again (no window spans the gap), and a voice that restarted
//!   the timing too. A frame's time is its first sample's block's start and
//!   its offset in it; the times keep rising.
//! - **Bounded:** the samples not yet framed (under a window and a block),
//!   the blocks they came in, 5 s of publish delays and the read's ring of
//!   the last 2 s (`RING_US`, the read's one-second window and as much
//!   again). All are kept in buffers that reach their size in the first
//!   seconds; after that a block allocates nothing.
//! - **Privacy:** in memory only, as the socket's MFCCs were: never written,
//!   logged, sent or said on the bus. Each goes from the ring 2 s after it
//!   was heard (by its own age, on the read's crop thread), and all at once
//!   when the read clears (the camera closed).

use super::{Counts, MfccRecord, Sound};
use crate::npu::asd::MFCC;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// `own` exactly: Light-ASD's MFCCs are the eyes' own, with
/// `LAMP_EYES_SPEECH_OWN` in force; off (unset or anything else), the
/// voice's socket as before.
pub const ENVIRONMENT: &str = "LAMP_EYES_ASD_MFCC";
/// The sound's rate: `mic2/audio`'s.
pub const RATE: u32 = 16_000;
/// A frame's window: 25 ms.
pub const WINDOW: usize = 400;
/// A frame's step: 10 ms.
pub const STEP: usize = 160;
const NFFT: usize = 512;
const NFILT: usize = 26;
const PREEMPH: f64 = 0.97;
const LIFTER: f64 = 22.0;
const BINS: usize = NFFT / 2 + 1;
/// Blocks whose publish delay is kept for the timing: 5 s of 20 ms blocks.
pub const DELAYS_KEPT: usize = 250;
/// Room for the samples not yet framed: a window and a few blocks.
const SAMPLES_ROOM: usize = WINDOW + 4 * 320;
/// Room for the blocks those samples came in.
const BLOCKS_ROOM: usize = 8;
/// Room for one block's frames.
const FRAMES_ROOM: usize = 16;

/// [`ENVIRONMENT`] read from its value: on for `own` exactly.
pub fn own_for(value: Option<&str>) -> bool {
    value == Some("own")
}

fn hz_to_mel(hz: f64) -> f64 {
    2595.0 * (1.0 + hz / 700.0).log10()
}

fn mel_to_hz(mel: f64) -> f64 {
    700.0 * (10f64.powf(mel / 2595.0) - 1.0)
}

/// The coefficients of one window: python_speech_features' filter bank,
/// DCT and lifter, with a radix-2 FFT, all in f64.
pub struct Mfcc {
    bank: Vec<[f64; BINS]>,
    /// Each filter's bins from its first nonzero weight to past its last.
    spans: [(usize, usize); NFILT],
    dct: [[f64; NFILT]; MFCC],
    lift: [f64; MFCC],
    twiddles: [(f64, f64); NFFT / 2],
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
        let mut twiddles = [(0.0, 0.0); NFFT / 2];
        for (k, twiddle) in twiddles.iter_mut().enumerate() {
            let angle = -2.0 * std::f64::consts::PI * k as f64 / NFFT as f64;
            *twiddle = (angle.cos(), angle.sin());
        }
        Self {
            bank,
            spans,
            dct,
            lift,
            twiddles,
        }
    }

    /// An in-place iterative radix-2 FFT of NFFT points.
    fn fft(&self, re: &mut [f64; NFFT], im: &mut [f64; NFFT]) {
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
            let stride = NFFT / size;
            for start in (0..NFFT).step_by(size) {
                for k in 0..half {
                    let (wr, wi) = self.twiddles[k * stride];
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
    }

    /// The coefficients of one window of preemphasised sound: the first is
    /// the log of the frame's energy, as python_speech_features' `appendEnergy`.
    pub fn frame(&self, window: &[f64; WINDOW]) -> [f32; MFCC] {
        let mut re = [0.0; NFFT];
        let mut im = [0.0; NFFT];
        re[..WINDOW].copy_from_slice(window);
        self.fft(&mut re, &mut im);
        let mut power = [0.0; BINS];
        for (i, slot) in power.iter_mut().enumerate() {
            *slot = (re[i] * re[i] + im[i] * im[i]) / NFFT as f64;
        }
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
        }
    }

    /// The voice began again: the timing starts over, and the framing.
    pub fn restarted(&mut self) {
        self.first_block = None;
        self.delays.clear();
        self.reset();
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
        if self.delays.len() == DELAYS_KEPT {
            self.delays.pop_front();
        }
        self.delays.push_back(at_us as i64 - nominal_end as i64);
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
/// counts, as the socket's reader fills them.
#[derive(Clone, Debug)]
pub struct Target {
    pub sound: Arc<Mutex<Sound>>,
    pub counts: Arc<Mutex<Counts>>,
}

/// The detector's thread's part: each block's frames into the [`Target`],
/// each as a record of one frame (so each keeps its own time, as the socket's
/// records of consecutive frames did), counted as the socket's records are;
/// and what that cost, for the journal's minute line.
pub struct Filler {
    feed: Feed,
    frames: Vec<(u64, [f32; MFCC])>,
    record: MfccRecord,
    /// Blocks taken, frames made, and the time that took, since the last
    /// minute's line.
    pub blocks: u64,
    pub made: u64,
    pub spent: Duration,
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
            blocks: 0,
            made: 0,
            spent: Duration::ZERO,
        }
    }

    /// The voice began again ([`Feed::restarted`]).
    pub fn restarted(&mut self) {
        self.feed.restarted();
    }

    /// One block ([`Feed::block`]), its frames pushed into `target`'s ring.
    pub fn block(&mut self, pcm: &[i16], sequence: u64, at_us: u64, gap: bool, target: &Target) {
        let began = Instant::now();
        self.frames.clear();
        let frames = &mut self.frames;
        self.feed
            .block(pcm, sequence, at_us, gap, &mut |at, frame| {
                frames.push((at, frame))
            });
        if !self.frames.is_empty() {
            if let Ok(mut sound) = target.sound.lock() {
                for (at, frame) in &self.frames {
                    self.record.at_us = *at;
                    self.record.frames[0] = *frame;
                    sound.push(&self.record);
                }
            }
            if let Ok(mut counts) = target.counts.lock() {
                counts.mfcc_records += self.frames.len() as u64;
            }
        }
        self.blocks += 1;
        self.made += self.frames.len() as u64;
        self.spent += began.elapsed();
    }

    /// The minute's numbers start again.
    pub fn said(&mut self) {
        self.blocks = 0;
        self.made = 0;
        self.spent = Duration::ZERO;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        }
    }

    #[test]
    fn the_switch_is_on_only_as_own() {
        assert!(own_for(Some("own")));
        for value in [
            None,
            Some(""),
            Some("on"),
            Some("OWN"),
            Some("own "),
            Some("voice"),
        ] {
            assert!(!own_for(value), "{value:?}");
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
}
