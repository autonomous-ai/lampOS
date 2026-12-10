//! A stand-in for lamp-voice's `LAMP_VOICE_MFCC_FOR_EYES` (#9838), for the
//! live attention check only (#9157): development, nothing deploys it.
//!
//! The product voice does not serve the eyes its MFCCs yet, and the check
//! must not change lamp-voice. With `LAMP_BUS_AUDIO=on` the voice already
//! says its microphone's 20 ms blocks on `mic2/audio`; this reads them, and
//! the voice's own speech marks on `voice/activity`, and serves
//! `/run/lampos-voice-eyes/mfcc.sock` as the contract (lamp-vision-evals
//! `data/attention-climb-20261208/ASD-CONTRACT.md`, section 2) says:
//! - 13 MFCCs per 10 ms of 16 kHz mono, 25 ms windows, as
//!   `python_speech_features.mfcc(audio, 16000, numcep=13, winlen=0.025,
//!   winstep=0.010)` with its defaults (#9838's `Mfcc`, copied, with a
//!   radix-2 FFT of its own);
//! - each record `u64 at_us` (CLOCK_MONOTONIC of the window's first sample),
//!   `u32 line`, `u16 n`, then n x 13 f32, little-endian, in blocks of up to
//!   10 frames;
//! - only while a line is heard: from 0.5 s before a request's first speech
//!   mark until 1.5 s past its last (the voice's pauses inside a line keep
//!   marking it), never kept: nothing written, logged or put on the bus.
//!
//! Run as lampos (the bus's user), with the folder made by root first
//! (lampos, 0700, so only lampos may connect):
//!
//! ```text
//! install -d -o lampos -g lampos -m 0700 /run/lampos-voice-eyes
//! sudo -u lampos LAMP_BUS=on lamp-eyes-mfcc-standin
//! ```
//!
//! A block's samples are timed by the voice's sequence: the block's start is
//! its count times 20 ms after the first block's, plus the smallest publish
//! delay seen in the last 5 s (the publish jitter taken out).

use std::{
    collections::VecDeque,
    io::Write,
    os::unix::net::{UnixListener, UnixStream},
    path::Path,
    time::Duration,
};

const SOCKET: &str = "/run/lampos-voice-eyes/mfcc.sock";
const RATE: u32 = 16_000;
const WINDOW: usize = 400;
const STEP: usize = 160;
const NFFT: usize = 512;
const NFILT: usize = 26;
const NUMCEP: usize = 13;
const PREEMPH: f64 = 0.97;
const LIFTER: f64 = 22.0;
const BINS: usize = NFFT / 2 + 1;
const FRAME_US: u64 = 10_000;
/// Frames kept for a line's start: 1.5 s.
const KEPT_FRAMES: usize = 150;
/// A line is served from this long before its first speech mark (a second's
/// read ending at the mark has its sound)...
const BEFORE_US: u64 = 1_000_000;
/// ...until this long after its last: past the eyes' own gate, which holds a
/// line 3 s past its last speech mark (`mesh::SPEECH_AFTER_PIECE_US`).
const AFTER_US: u64 = 3_200_000;
/// Development: a constant taken off every frame's time, for the time from the
/// sound reaching the microphone to the voice publishing its block (ALSA's own
/// delay, which the bus's stamp does not carry), once it is measured.
const LAG_ENVIRONMENT: &str = "LAMP_MFCC_STANDIN_LAG_US";
/// Development: `on`, the sound is served all the time, not only around the
/// voice's lines: with `LAMP_EYES_SPEECH_OWN` the eyes' line is their own
/// spans, which the voice's lines don't cover (still only to lamp-eyes, in
/// memory, never kept).
const ALWAYS_ENVIRONMENT: &str = "LAMP_MFCC_STANDIN_ALWAYS";
const BLOCK_FRAMES: usize = 10;
/// Blocks whose publish delay is kept for the timing: 5 s.
const DELAYS_KEPT: usize = 250;

struct Mfcc {
    bank: Vec<[f64; BINS]>,
    dct: [[f64; NFILT]; NUMCEP],
    lift: [f64; NUMCEP],
    twiddles: Vec<(f64, f64)>,
}

fn hz_to_mel(hz: f64) -> f64 {
    2595.0 * (1.0 + hz / 700.0).log10()
}

fn mel_to_hz(mel: f64) -> f64 {
    700.0 * (10f64.powf(mel / 2595.0) - 1.0)
}

impl Mfcc {
    fn new() -> Self {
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
        let bank = (0..NFILT)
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
        let mut dct = [[0.0; NFILT]; NUMCEP];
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
        let mut lift = [0.0; NUMCEP];
        for (n, value) in lift.iter_mut().enumerate() {
            *value = 1.0 + (LIFTER / 2.0) * (std::f64::consts::PI * n as f64 / LIFTER).sin();
        }
        let twiddles = (0..NFFT / 2)
            .map(|k| {
                let angle = -2.0 * std::f64::consts::PI * k as f64 / NFFT as f64;
                (angle.cos(), angle.sin())
            })
            .collect();
        Self {
            bank,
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

    /// The coefficients of one window of preemphasised sound.
    fn frame(&self, window: &[f64; WINDOW]) -> [f32; NUMCEP] {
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
        for (slot, filter) in logs.iter_mut().zip(&self.bank) {
            let sum = filter.iter().zip(&power).map(|(w, p)| w * p).sum::<f64>();
            *slot = if sum == 0.0 { f64::EPSILON } else { sum }.ln();
        }
        let mut out = [0.0f32; NUMCEP];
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

fn record(at_us: u64, line: u32, frames: &[[f32; NUMCEP]]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(14 + frames.len() * NUMCEP * 4);
    bytes.extend_from_slice(&at_us.to_le_bytes());
    bytes.extend_from_slice(&line.to_le_bytes());
    bytes.extend_from_slice(&(frames.len() as u16).to_le_bytes());
    for frame in frames {
        for value in frame {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

/// The sound turned into frames as it comes: the preemphasised samples not
/// yet framed, and the start time of each block they came in, so each frame
/// takes its time from its own first sample's block (the timing estimate is
/// recomputed with every block, never frozen at the first).
struct Framer {
    mfcc: Mfcc,
    samples: VecDeque<f64>,
    /// The overall index of `samples[0]`.
    consumed: u64,
    /// Each block still holding unframed samples: its first sample's overall
    /// index and its start time.
    blocks: VecDeque<(u64, u64)>,
    previous: f64,
    last_at: Option<u64>,
}

impl Framer {
    fn new() -> Self {
        Self {
            mfcc: Mfcc::new(),
            samples: VecDeque::new(),
            consumed: 0,
            blocks: VecDeque::new(),
            previous: 0.0,
            last_at: None,
        }
    }

    /// Lost sound (a block missing, or the voice restarted): the framing
    /// starts again, so no window joins sound from either side of a gap.
    fn reset(&mut self) {
        self.consumed += self.samples.len() as u64;
        self.samples.clear();
        self.blocks.clear();
        self.previous = 0.0;
    }

    fn push(&mut self, pcm: &[i16], start_us: u64) -> Vec<(u64, [f32; NUMCEP])> {
        self.blocks
            .push_back((self.consumed + self.samples.len() as u64, start_us));
        for &sample in pcm {
            let value = f64::from(sample);
            self.samples.push_back(value - PREEMPH * self.previous);
            self.previous = value;
        }
        let mut out = Vec::new();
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
            // Kept rising: the eyes keep only a frame later than the last.
            if let Some(last) = self.last_at
                && at <= last
            {
                at = last + 1;
            }
            self.last_at = Some(at);
            out.push((at, self.mfcc.frame(&window)));
            self.samples.drain(..STEP);
            self.consumed += STEP as u64;
        }
        out
    }
}

/// Records of up to BLOCK_FRAMES consecutive frames, each 10 ms after the
/// one before, as they go to the eyes.
fn grouped(due: &[(u64, [f32; NUMCEP])]) -> Vec<(u64, Vec<[f32; NUMCEP]>)> {
    let mut records: Vec<(u64, Vec<[f32; NUMCEP]>)> = Vec::new();
    for (at, frame) in due {
        match records.last_mut() {
            Some((first, frames))
                if frames.len() < BLOCK_FRAMES
                    && *at == *first + frames.len() as u64 * FRAME_US =>
            {
                frames.push(*frame);
            }
            _ => records.push((*at, vec![*frame])),
        }
    }
    records
}

/// The sound as it comes, a block at a time: each block timed by the voice's
/// count from the smallest publish delay of the last 5 s, then framed. The
/// eyes' own `asd::mfcc::Feed` (`LAMP_EYES_ASD_MFCC=own`) does the same;
/// the tests below compare the two.
struct Timed {
    framer: Framer,
    last_sequence: Option<u64>,
    first_block: Option<(u64, u64)>,
    delays: VecDeque<i64>,
}

impl Timed {
    fn new() -> Self {
        Self {
            framer: Framer::new(),
            last_sequence: None,
            first_block: None,
            delays: VecDeque::new(),
        }
    }

    /// The voice restarted: the timing and the framing start again.
    fn restarted(&mut self) {
        self.first_block = None;
        self.delays.clear();
        self.framer.reset();
    }

    /// One block: its samples, the voice's count for it, its publish time,
    /// whether the bus lost any before it, and the lag taken off.
    fn block(
        &mut self,
        pcm: &[i16],
        sequence: u64,
        at_us: u64,
        gap: bool,
        lag_us: u64,
    ) -> Vec<(u64, [f32; NUMCEP])> {
        let block_us = pcm.len() as u64 * 1_000_000 / u64::from(RATE);
        // A block lost on the way, or skipped by the voice: no window
        // spans the gap.
        if gap || self.last_sequence.is_some_and(|last| sequence != last + 1) {
            self.framer.reset();
        }
        self.last_sequence = Some(sequence);
        let (seq0, _) = *self.first_block.get_or_insert((sequence, at_us));
        let nominal_end = (sequence.saturating_sub(seq0) + 1) * block_us;
        self.delays.push_back(at_us as i64 - nominal_end as i64);
        if self.delays.len() > DELAYS_KEPT {
            self.delays.pop_front();
        }
        let base = self.delays.iter().copied().min().unwrap_or(0);
        let start_us = (base + (sequence.saturating_sub(seq0) * block_us) as i64).max(0) as u64;
        let start_us = start_us.saturating_sub(lag_us);
        self.framer.push(pcm, start_us)
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("lamp-eyes-mfcc-standin: {error}");
        std::process::exit(1);
    }
}

/// `--wav FILE` (16-bit mono 16 kHz, a plain 44-byte header): each frame's
/// coefficients as a JSON line, to check against python_speech_features.
fn from_wav(path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let bytes = std::fs::read(path)?;
    let pcm: Vec<i16> = bytes[44..]
        .chunks_exact(2)
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let mut framer = Framer::new();
    let mut out = std::io::stdout().lock();
    for (k, block) in pcm.chunks(320).enumerate() {
        for (at, frame) in framer.push(block, k as u64 * 20_000) {
            writeln!(out, "[{at},{}]", frame.map(|v| v.to_string()).join(","))?;
        }
    }
    Ok(())
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "--wav" {
        return from_wav(&args[2]);
    }
    let socket = Path::new(SOCKET);
    let _ = std::fs::remove_file(socket);
    let listener = UnixListener::bind(socket)?;
    listener.set_nonblocking(true)?;
    let bus = lamp_bus::Bus::from_environment()?;
    let mut audio =
        bus.subscribe_typed("mic2/audio", "eyes_mfcc_standin", lamp_msgs::Audio::TYPE)?;
    let mut activity = bus.subscribe_typed(
        lamp_msgs::PersonActivity::TOPIC,
        "eyes_mfcc_standin",
        lamp_msgs::PersonActivity::TYPE,
    )?;
    eprintln!("lamp-eyes-mfcc-standin: serving {SOCKET} from mic2/audio and voice/activity");
    let mut timed = Timed::new();
    let always = std::env::var(ALWAYS_ENVIRONMENT).ok().as_deref() == Some("on");
    if always {
        eprintln!(
            "lamp-eyes-mfcc-standin: {ALWAYS_ENVIRONMENT}=on: the sound is served all the time"
        );
    }
    let lag_us: u64 = std::env::var(LAG_ENVIRONMENT)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let mut kept: VecDeque<(u64, [f32; NUMCEP])> = VecDeque::new();
    let mut client: Option<UnixStream> = None;
    // The line being served: its request, the last speech mark, and the
    // newest frame time already sent.
    let mut line: Option<(u64, u64)> = None;
    let mut sent_until: u64 = 0;
    let (mut frames_sent, mut lines_served, mut blocks) = (0u64, 0u64, 0u64);
    let mut last_said = std::time::Instant::now();
    loop {
        if let Ok((stream, _)) = listener.accept() {
            stream.set_nonblocking(false)?;
            stream.set_write_timeout(Some(Duration::from_millis(50)))?;
            eprintln!("lamp-eyes-mfcc-standin: the eyes connected");
            client = Some(stream);
            sent_until = 0;
        }
        while let Ok(Some(message)) = activity.recv(Duration::ZERO) {
            if let Ok(mark) = message.parse::<lamp_msgs::PersonActivity>()
                && mark.speaking
            {
                let at = message.header.at_us;
                match line {
                    Some((request, _)) if request == mark.request => line = Some((request, at)),
                    _ => {
                        line = Some((mark.request, at));
                        lines_served += 1;
                        sent_until = sent_until.max(at.saturating_sub(BEFORE_US));
                    }
                }
            }
        }
        let mut new_frames = Vec::new();
        while let Ok(Some(message)) = audio.recv(Duration::from_millis(5)) {
            if message.publisher_restarted {
                timed.restarted();
            }
            let Ok((head, bytes)) = lamp_msgs::Audio::split(&message.payload) else {
                continue;
            };
            if head.sample_rate != RATE || head.channels != 1 {
                continue;
            }
            let pcm: Vec<i16> = bytes
                .chunks_exact(2)
                .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            new_frames.extend(timed.block(
                &pcm,
                head.sequence,
                message.header.at_us,
                message.gap > 0,
                lag_us,
            ));
            blocks += 1;
            if new_frames.len() >= BLOCK_FRAMES {
                break;
            }
        }
        for frame in new_frames {
            kept.push_back(frame);
            if kept.len() > KEPT_FRAMES {
                kept.pop_front();
            }
        }
        let newest = kept.back().map_or(0, |(at, _)| *at);
        if always && newest > 0 {
            line = Some((line.map_or(0, |(request, _)| request), newest));
        }
        if let Some((request, last)) = line {
            if newest > last + AFTER_US {
                line = None;
            } else if let Some(stream) = client.as_mut() {
                let due: Vec<(u64, [f32; NUMCEP])> = kept
                    .iter()
                    .filter(|(at, _)| *at > sent_until || sent_until == 0)
                    .copied()
                    .collect();
                let records = grouped(&due);
                let mut failed = false;
                for (first, frames) in &records {
                    // Any failed write may have left part of a record: the
                    // stream is dropped and the eyes connect again.
                    if let Err(error) = stream.write_all(&record(*first, request as u32, frames)) {
                        eprintln!("lamp-eyes-mfcc-standin: the eyes went ({error})");
                        failed = true;
                        break;
                    }
                    frames_sent += frames.len() as u64;
                }
                if failed {
                    client = None;
                }
                if let Some((at, _)) = due.last() {
                    sent_until = *at;
                }
            }
        }
        if last_said.elapsed() >= Duration::from_secs(60) {
            eprintln!(
                "lamp-eyes-mfcc-standin: a minute: {blocks} blocks heard, {lines_served} lines, {frames_sent} frames sent, eyes {}",
                if client.is_some() {
                    "connected"
                } else {
                    "not connected"
                }
            );
            (frames_sent, lines_served, blocks) = (0, 0, 0);
            last_said = std::time::Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fft_matches_a_direct_transform() {
        let mfcc = Mfcc::new();
        let mut re = [0.0; NFFT];
        let mut im = [0.0; NFFT];
        for (i, value) in re.iter_mut().enumerate() {
            *value = ((i * 7919) % 97) as f64 - 48.0;
        }
        let input = re;
        mfcc.fft(&mut re, &mut im);
        for k in [0usize, 1, 5, 100, 256, 300] {
            let (mut r, mut i) = (0.0, 0.0);
            for (n, value) in input.iter().enumerate() {
                let angle = -2.0 * std::f64::consts::PI * (k * n) as f64 / NFFT as f64;
                r += value * angle.cos();
                i += value * angle.sin();
            }
            assert!(
                (re[k] - r).abs() < 1e-6 && (im[k] - i).abs() < 1e-6,
                "bin {k}"
            );
        }
    }

    #[test]
    fn frames_come_every_ten_ms_from_the_first_sample() {
        let mut framer = Framer::new();
        let block: Vec<i16> = (0..320).map(|i| ((i * 37) % 200) as i16 - 100).collect();
        let mut all = Vec::new();
        for k in 0..10u64 {
            all.extend(framer.push(&block, 1_000_000 + k * 20_000));
        }
        // 3200 samples: (3200 - 400) / 160 + 1 = 18 windows.
        assert_eq!(all.len(), 18);
        assert_eq!(all[0].0, 1_000_000);
        assert!(all.windows(2).all(|pair| pair[1].0 == pair[0].0 + FRAME_US));
    }

    #[test]
    fn each_frame_takes_its_own_blocks_time_and_a_gap_starts_again() {
        let mut framer = Framer::new();
        let block: Vec<i16> = (0..320).map(|i| ((i * 37) % 200) as i16 - 100).collect();
        let mut all = Vec::new();
        for k in 0..5u64 {
            all.extend(framer.push(&block, 1_000_000 + k * 20_000));
        }
        // The timing moves 4 ms from the sixth block on: frames starting in it
        // follow it, not the first block's estimate.
        for k in 5..10u64 {
            all.extend(framer.push(&block, 1_000_000 + k * 20_000 - 4_000));
        }
        let moved = all
            .iter()
            .find(|(at, _)| *at >= 1_100_000 - 4_000)
            .expect("a frame in the moved blocks");
        assert_eq!((moved.0 - (1_100_000 - 4_000)) % FRAME_US, 0);
        // A lost block: no window spans it, and the frames go on rising.
        framer.reset();
        let after = framer.push(&block, 2_000_000);
        assert!(after.is_empty());
        let after = framer.push(&block, 2_020_000);
        assert_eq!(after[0].0, 2_000_000);
        assert!(all.last().unwrap().0 < after[0].0);
    }

    // The eyes' own MFCCs (`LAMP_EYES_ASD_MFCC=own`, `lamp_eyes::asd::mfcc`)
    // against this stand-in's: the same frames, timed alike, reaching the
    // read's ring alike.

    use lamp_eyes::asd::{self, mfcc as own};
    use std::{
        sync::{Arc, Mutex},
        time::Instant,
    };

    /// One block as the bus gives it.
    struct Block {
        pcm: Vec<i16>,
        sequence: u64,
        at_us: u64,
        gap: bool,
        restarted: bool,
    }

    /// A made-up sound, 6 s at 16 kHz, a second each: a chirp from 200 Hz to
    /// 3.2 kHz, two tones in noise, silence, a tone clipped at full scale,
    /// loud noise, and a whisper of a tone.
    fn made_up() -> Vec<i16> {
        let mut seed = 0x2545_f491_u64;
        let mut noise = move || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) % 2_001) as f64 - 1_000.0
        };
        let tau = 2.0 * std::f64::consts::PI;
        (0..96_000u32)
            .map(|n| {
                let t = f64::from(n) / f64::from(RATE);
                let value = match n / RATE {
                    0 => 8_000.0 * (tau * (200.0 * t + 1_500.0 * t * t)).sin(),
                    1 => {
                        6_000.0 * (tau * 440.0 * t).sin()
                            + 3_000.0 * (tau * 3_100.0 * t).sin()
                            + 2.0 * noise()
                    }
                    2 => 0.0,
                    3 => 40_000.0 * (tau * 150.0 * t).sin(),
                    4 => 8.0 * noise(),
                    _ => 3.0 * (tau * 1_000.0 * t).sin() + 0.01 * noise(),
                };
                value.round().clamp(-32_768.0, 32_767.0) as i16
            })
            .collect()
    }

    /// `pcm` in 20 ms blocks as the bus gives them from `t0_us`, each
    /// published 30 to 90 ms after its end; with `troubles`, block 120 lost
    /// (its count skipped), block 180 after a gap the bus counted, and the
    /// voice restarted at block 240 (its count from 0, 7 ms later).
    fn as_the_bus_gives(pcm: &[i16], t0_us: u64, troubles: bool) -> Vec<Block> {
        let mut blocks = Vec::new();
        for (k, chunk) in pcm.chunks(320).enumerate() {
            let k = k as u64;
            if troubles && k == 120 {
                continue;
            }
            let after_restart = troubles && k >= 240;
            blocks.push(Block {
                pcm: chunk.to_vec(),
                sequence: if after_restart { k - 240 } else { 1_000 + k },
                at_us: t0_us
                    + (k + 1) * 20_000
                    + 30_000
                    + (k * 7_919) % 60_000
                    + if after_restart { 7_000 } else { 0 },
                gap: troubles && k == 180,
                restarted: troubles && k == 240,
            });
        }
        blocks
    }

    /// Both paths over `blocks`, block by block: the stand-in's frames, its
    /// socket's records taken into one read's ring as the eyes read them,
    /// and the eyes' own frames and ring. Every frame's time and the rings'
    /// spans must agree; the largest difference of any coefficient (frames
    /// and the rings' seconds), and the frames made.
    fn compare(blocks: &[Block]) -> (f32, usize) {
        let mut timed = Timed::new();
        let mut feed = own::Feed::new();
        let mut filler = own::Filler::new();
        let target = own::Target {
            sound: Arc::new(Mutex::new(asd::Sound::default())),
            counts: Arc::new(Mutex::new(asd::Counts::default())),
        };
        let mut socket = asd::Sound::default();
        let mut bytes = Vec::new();
        let (mut most, mut frames) = (0f32, 0usize);
        for (k, block) in blocks.iter().enumerate() {
            if block.restarted {
                timed.restarted();
                feed.restarted();
                filler.restarted();
            }
            let theirs = timed.block(&block.pcm, block.sequence, block.at_us, block.gap, 0);
            let mut ours = Vec::new();
            feed.block(
                &block.pcm,
                block.sequence,
                block.at_us,
                block.gap,
                &mut |at, frame| ours.push((at, frame)),
            );
            assert_eq!(ours.len(), theirs.len(), "block {k}");
            for ((at, frame), (their_at, their_frame)) in ours.iter().zip(&theirs) {
                assert_eq!(at, their_at, "block {k}");
                for (a, b) in frame.iter().zip(their_frame) {
                    most = most.max((a - b).abs());
                }
            }
            frames += ours.len();
            for (first, group) in grouped(&theirs) {
                bytes.extend_from_slice(&record(first, 0, &group));
            }
            for taken in asd::take_records(&mut bytes).expect("in step") {
                socket.push(&taken);
            }
            filler.block(&block.pcm, block.sequence, block.at_us, block.gap, &target);
            let ring = target.sound.lock().unwrap();
            assert_eq!(
                (ring.oldest_us(), ring.newest_us(), ring.len()),
                (socket.oldest_us(), socket.newest_us(), socket.len()),
                "block {k}"
            );
            if k % 25 == 0
                && let Some(newest) = ring.newest_us()
            {
                let start = newest.saturating_sub(asd::WINDOW_US);
                match (ring.second(start), socket.second(start)) {
                    (Some(a), Some(b)) => {
                        for (x, y) in a.iter().zip(&b) {
                            most = most.max((x - y).abs());
                        }
                    }
                    (a, b) => assert_eq!(a.is_some(), b.is_some(), "block {k}"),
                }
            }
        }
        assert_eq!(target.counts.lock().unwrap().mfcc_records as usize, frames);
        (most, frames)
    }

    #[test]
    fn the_eyes_own_mfccs_are_the_standins_on_a_made_up_sound() {
        let sound = made_up();
        for troubles in [false, true] {
            let (most, frames) = compare(&as_the_bus_gives(&sound, 5_000_000, troubles));
            assert!(frames > 550, "{frames} frames");
            assert!(most <= 1e-5, "differs by {most:e}");
        }
    }

    /// A recording of the lamp's microphone (`LAMP_EYES_MFCC_WAV`: a 16-bit
    /// mono 16 kHz WAV with a plain 44-byte header; recordings stay off git)
    /// through both paths, as the bus would give it, with and without
    /// troubles; then each path alone over it, timed. In release for the
    /// times: `LAMP_EYES_MFCC_WAV=... cargo test --release -p lamp-eyes --bin
    /// lamp-eyes-mfcc-standin -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a recording, which is not in git"]
    fn the_eyes_own_mfccs_are_the_standins_on_a_recording() {
        let Some(path) = std::env::var_os("LAMP_EYES_MFCC_WAV") else {
            eprintln!("LAMP_EYES_MFCC_WAV unset: nothing compared");
            return;
        };
        let bytes = std::fs::read(&path).expect("the recording");
        assert!(&bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE", "a WAV");
        assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 1, "mono");
        assert_eq!(
            u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]),
            RATE,
            "16 kHz"
        );
        assert_eq!(u16::from_le_bytes([bytes[34], bytes[35]]), 16, "16-bit");
        let pcm: Vec<i16> = bytes[44..]
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        let seconds = pcm.len() as f64 / f64::from(RATE);
        let mut most = 0f32;
        for troubles in [false, true] {
            let (differs, frames) = compare(&as_the_bus_gives(&pcm, 497_126_775_210, troubles));
            eprintln!(
                "{}: {seconds:.1} s, troubles {troubles}: {frames} frames, largest difference {differs:e}",
                path.to_string_lossy()
            );
            most = most.max(differs);
        }
        let blocks = as_the_bus_gives(&pcm, 497_126_775_210, false);
        let began = Instant::now();
        let mut timed = Timed::new();
        let mut made = 0;
        for block in &blocks {
            made += timed
                .block(&block.pcm, block.sequence, block.at_us, block.gap, 0)
                .len();
        }
        let theirs = began.elapsed();
        let target = own::Target {
            sound: Arc::new(Mutex::new(asd::Sound::default())),
            counts: Arc::new(Mutex::new(asd::Counts::default())),
        };
        let mut filler = own::Filler::new();
        let began = Instant::now();
        for block in &blocks {
            filler.block(&block.pcm, block.sequence, block.at_us, block.gap, &target);
        }
        let ours = began.elapsed();
        assert_eq!(filler.made as usize, made);
        eprintln!(
            "a second of sound: the eyes' own (framing, MFCCs and the ring) {:.1} us, the stand-in's framing and MFCCs {:.1} us",
            ours.as_secs_f64() * 1e6 / seconds,
            theirs.as_secs_f64() * 1e6 / seconds
        );
        assert!(most <= 1e-5, "differs by {most:e}");
    }
}
