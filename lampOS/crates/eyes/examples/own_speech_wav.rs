//! The eyes' own speech detector (`LAMP_EYES_SPEECH_OWN`, #9157) on a WAV
//! file, offline: `cargo run -q -p lamp-eyes --release --example
//! own_speech_wav MODEL WAV [--held FILE] [--probs FILE]`, the model the
//! pinned Silero VAD (`models/speech/SOURCE.md`) and the file 16-bit mono
//! 16 kHz PCM. The windows are read as lamp-eyes reads them: the gate
//! leaves a quiet one unread, and they are read in bursts of
//! `own_speech::BURST_WINDOWS`.
//!
//! The file goes through `own_speech::Feed` in the microphone topic's 20 ms
//! blocks, timed as published at each block's end from 0, so its spans are
//! the ones the eyes would make, on the file's own clock. It prints one JSON
//! line: the spans in seconds, when each opened (the end of the block it
//! opened on: up to 100 ms later than one window at a time), the windows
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
//! left unread). With `--gain-db DB` the sound is turned down (DB at or
//! under 0, its samples scaled and rounded to 16 bits, in memory), and
//! with `--gate-dbfs BAR` the gate's bar is BAR in place of
//! `own_speech::GATE_DBFS` (`every`: every window read, as before #10240),
//! for the quieter-talk check (`own_speech_sweep`). Nothing else is
//! written; the sound is read from the file only.
use std::{cell::RefCell, rc::Rc, time::Instant};

use lamp_eyes::own_speech::{Feed, GATE_DBFS, Spans, Vad, WINDOW};

#[path = "shared/wav.rs"]
mod wav;

use wav::{Error, Kept, held_windows, samples, track, turned_down};

fn main() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().collect();
    let (Some(model), Some(wav)) = (args.get(1), args.get(2)) else {
        return Err("usage: own_speech_wav MODEL WAV [--held FILE] [--probs FILE] [--gain-db DB] [--gate-dbfs BAR|every]".into());
    };
    let (mut held_path, mut probs_path) = (None, None);
    let (mut down_db, mut bar_dbfs) = (0.0, GATE_DBFS);
    let mut rest = args[3..].iter();
    while let Some(flag) = rest.next() {
        match (flag.as_str(), rest.next()) {
            ("--held", Some(path)) => held_path = Some(path.clone()),
            ("--probs", Some(path)) => probs_path = Some(path.clone()),
            ("--gain-db", Some(db)) => down_db = -db.parse::<f64>()?,
            ("--gate-dbfs", Some(bar)) if bar == "every" => bar_dbfs = f64::NEG_INFINITY,
            ("--gate-dbfs", Some(bar)) => bar_dbfs = bar.parse()?,
            _ => return Err(format!("unknown or incomplete argument {flag:?}").into()),
        }
    }
    let pcm = turned_down(&samples(wav)?, down_db);
    let n = pcm.len() / WINDOW;
    let held = match held_path.as_deref() {
        Some(path) => held_windows(path, n)?,
        None => vec![false; n],
    };
    // In window-sized blocks with --held, so a held window is exactly one.
    let block_len = if held_path.is_some() { WINDOW } else { 320 };
    let block_us = block_len as u64 * 1_000_000 / 16_000;
    let out = Rc::new(RefCell::new(Vec::with_capacity(n)));
    let mut feed = Feed::new(Kept {
        vad: Vad::load(std::path::Path::new(model))?,
        out: out.clone(),
    })
    .with_gate_dbfs(bar_dbfs);
    let mut spans = Spans::default();
    let mut found: Vec<(u64, u64)> = Vec::new();
    let mut opened_at: Vec<u64> = Vec::new();
    let began = Instant::now();
    for (k, block) in pcm.chunks(block_len).enumerate() {
        let at_us = (k as u64 + 1) * block_us;
        let opened = spans.opened;
        let is_held = block_len == WINDOW && held.get(k).copied().unwrap_or(false);
        feed.take(block, k as u64, at_us, false, false, is_held, &mut spans);
        if spans.opened > opened {
            opened_at.push(at_us);
        }
        track(&spans, &mut found);
    }
    // The windows still waiting for their burst at the end of the file.
    let opened = spans.opened;
    feed.flush(&mut spans);
    if spans.opened > opened {
        opened_at.push((pcm.len() as u64).div_ceil(block_len as u64) * block_us);
    }
    track(&spans, &mut found);
    let wall = began.elapsed();
    if let Some(from) = spans.open_from_us() {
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
        "{{\"spans\":[{}],\"opened\":[{}],\"windows\":{},\"skipped\":{},\"bursts\":{},\"audio_s\":{:.3},\"model_s\":{:.4},\"wall_s\":{:.4}}}",
        spans_s.join(","),
        opened_s.join(","),
        feed.windows,
        feed.skipped,
        feed.bursts,
        pcm.len() as f64 / 16_000.0,
        feed.spent.as_secs_f64(),
        wall.as_secs_f64()
    );
    Ok(())
}
