//! The eyes' own speech detector (`LAMP_EYES_SPEECH_OWN`, #9157) on a WAV
//! file, offline: `cargo run -q -p lamp-eyes --release --example
//! own_speech_wav MODEL WAV [--held FILE] [--probs FILE]`, the model the
//! pinned Silero VAD (`models/speech/SOURCE.md`) and the file 16-bit mono
//! 16 kHz PCM. The detector's CPU savers are read from the environment as
//! lamp-eyes reads them (`LAMP_EYES_SPEECH_GATE`, `LAMP_EYES_SPEECH_BURST`,
//! `own_speech::Cost`); unset, every window is read as it comes.
//!
//! The file goes through `own_speech::Feed` in the microphone topic's 20 ms
//! blocks, timed as published at each block's end from 0, so its spans are
//! the ones the eyes would make, on the file's own clock. It prints one JSON
//! line: the spans in seconds, when each opened (the end of the block it
//! opened on: with bursts, later than one window at a time), the windows
//! read, those the gate left unread, the bursts, the seconds of sound and
//! the seconds the model took (wall time on this thread; tract runs one
//! thread), for the tuning's check (lamp-vision-evals
//! `data/attention-own-vad-20261209/`, `data/npu-silero-20261211/`) and the
//! cost on a lamp.
//!
//! With `--held FILE` (lines `FROM TO`, windows `FROM` to before `TO`) the
//! file goes in blocks of one window each, so the windows are the file's
//! own 512-sample grid, and those listed are taken held, as while the lamp
//! speaks: not read, the model and the gate started afresh after them, as
//! the study's `gen_probs.py` runs it. With `--probs FILE`, each window's
//! probability as little-endian f32 (0 for a held window or one the gate
//! left unread). Nothing else is written; the sound is read from the file
//! only.
use std::{cell::RefCell, rc::Rc, time::Instant};

use lamp_eyes::own_speech::{Cost, Feed, Probability, Spans, Vad, WINDOW};

type Error = Box<dyn std::error::Error + Send + Sync>;

fn samples(path: &str) -> Result<Vec<i16>, Error> {
    let bytes = std::fs::read(path)?;
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into()?) as usize;
        let body = at + 8;
        if id == b"fmt " {
            let format = u16::from_le_bytes(bytes[body..body + 2].try_into()?);
            let channels = u16::from_le_bytes(bytes[body + 2..body + 4].try_into()?);
            let rate = u32::from_le_bytes(bytes[body + 4..body + 8].try_into()?);
            let bits = u16::from_le_bytes(bytes[body + 14..body + 16].try_into()?);
            if (format, channels, rate, bits) != (1, 1, 16_000, 16) {
                return Err("the file must be 16-bit mono 16 kHz PCM".into());
            }
        } else if id == b"data" {
            let end = (body + size).min(bytes.len());
            return Ok(bytes[body..end]
                .chunks_exact(2)
                .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                .collect());
        }
        at = body + size + (size & 1);
    }
    Err("no data chunk".into())
}

/// The held windows, `n` of them: each line of `path` is `FROM TO`.
fn held_windows(path: &str, n: usize) -> Result<Vec<bool>, Error> {
    let mut held = vec![false; n];
    for line in std::fs::read_to_string(path)?.lines() {
        let mut parts = line.split_whitespace();
        let (Some(from), Some(to), None) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let (from, to) = (from.parse::<usize>()?, to.parse::<usize>()?.min(n));
        for window in held.iter_mut().take(to).skip(from) {
            *window = true;
        }
    }
    Ok(held)
}

/// The model, each window's probability kept in order: 0 for one the gate
/// left unread.
struct Kept {
    vad: Vad,
    out: Rc<RefCell<Vec<f32>>>,
}

impl Probability for Kept {
    fn probability(&mut self, window: &[f32]) -> Result<f32, Error> {
        let probability = self.vad.probability(window)?;
        self.out.borrow_mut().push(probability);
        Ok(probability)
    }

    fn skip(&mut self, window: &[f32]) {
        self.vad.skip(window);
        self.out.borrow_mut().push(0.0);
    }

    fn reset(&mut self) {
        self.vad.reset();
    }
}

/// Each span once, as it closes: by the last span's end moving on, since in
/// a burst one span can end and the next open between two looks; `open_from`
/// is the open one's start as last seen.
fn track(spans: &Spans, open_from: &mut Option<u64>, found: &mut Vec<(u64, u64)>) {
    let end = spans.last_end_us();
    if end > found.last().map_or(0, |(_, last)| *last)
        && let Some(from) = *open_from
    {
        found.push((from, end));
    }
    *open_from = spans.open_from_us();
}

fn main() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().collect();
    let (Some(model), Some(wav)) = (args.get(1), args.get(2)) else {
        return Err("usage: own_speech_wav MODEL WAV [--held FILE] [--probs FILE]".into());
    };
    let (mut held_path, mut probs_path) = (None, None);
    let mut rest = args[3..].iter();
    while let Some(flag) = rest.next() {
        match (flag.as_str(), rest.next()) {
            ("--held", Some(path)) => held_path = Some(path.clone()),
            ("--probs", Some(path)) => probs_path = Some(path.clone()),
            _ => return Err(format!("unknown or incomplete argument {flag:?}").into()),
        }
    }
    let pcm = samples(wav)?;
    let n = pcm.len() / WINDOW;
    let held = match held_path.as_deref() {
        Some(path) => held_windows(path, n)?,
        None => vec![false; n],
    };
    // In window-sized blocks with --held, so a held window is exactly one.
    let block_len = if held_path.is_some() { WINDOW } else { 320 };
    let block_us = block_len as u64 * 1_000_000 / 16_000;
    let cost = Cost::from_environment();
    let out = Rc::new(RefCell::new(Vec::with_capacity(n)));
    let mut feed = Feed::with_cost(
        Kept {
            vad: Vad::load(std::path::Path::new(model))?,
            out: out.clone(),
        },
        cost,
    );
    let mut spans = Spans::default();
    let mut found: Vec<(u64, u64)> = Vec::new();
    let mut opened_at: Vec<u64> = Vec::new();
    let mut open_from: Option<u64> = None;
    let began = Instant::now();
    for (k, block) in pcm.chunks(block_len).enumerate() {
        let at_us = (k as u64 + 1) * block_us;
        let opened = spans.opened;
        let is_held = block_len == WINDOW && held.get(k).copied().unwrap_or(false);
        feed.take(block, k as u64, at_us, false, false, is_held, &mut spans);
        if spans.opened > opened {
            opened_at.push(at_us);
        }
        track(&spans, &mut open_from, &mut found);
    }
    // The windows still waiting for their burst at the end of the file.
    let opened = spans.opened;
    feed.flush(&mut spans);
    if spans.opened > opened {
        opened_at.push((pcm.len() as u64).div_ceil(block_len as u64) * block_us);
    }
    track(&spans, &mut open_from, &mut found);
    let wall = began.elapsed();
    if let Some(from) = open_from {
        found.push((from, u64::MAX));
    }
    if let Some(path) = probs_path {
        let read = out.borrow();
        let unheld = held.iter().filter(|held| !**held).count();
        if read.len() != unheld {
            return Err(
                format!("{} probabilities for {unheld} windows not held", read.len()).into(),
            );
        }
        let mut read = read.iter();
        let mut bytes = Vec::with_capacity(4 * n);
        for held in &held {
            let probability = if *held {
                0.0
            } else {
                read.next().copied().unwrap_or(0.0)
            };
            bytes.extend_from_slice(&probability.to_le_bytes());
        }
        std::fs::write(path, bytes)?;
    }
    let seconds = |us: u64| format!("{:.6}", us as f64 / 1e6);
    let spans_s: Vec<String> = found
        .iter()
        .map(|(from, end)| {
            let end = if *end == u64::MAX {
                "null".to_string()
            } else {
                seconds(*end)
            };
            format!("[{},{end}]", seconds(*from))
        })
        .collect();
    let opened_s: Vec<String> = opened_at.iter().map(|at| seconds(*at)).collect();
    println!(
        "{{\"spans\":[{}],\"opened\":[{}],\"windows\":{},\"skipped\":{},\"bursts\":{},\"gate\":{},\"burst\":{},\"audio_s\":{:.3},\"model_s\":{:.4},\"wall_s\":{:.4}}}",
        spans_s.join(","),
        opened_s.join(","),
        feed.windows,
        feed.skipped,
        feed.bursts,
        cost.gate,
        cost.burst,
        pcm.len() as f64 / 16_000.0,
        feed.spent.as_secs_f64(),
        wall.as_secs_f64()
    );
    Ok(())
}
