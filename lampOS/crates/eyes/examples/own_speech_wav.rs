//! The eyes' own speech detector (`LAMP_EYES_SPEECH_OWN`, #9157) on a WAV
//! file, offline: `cargo run -q -p lamp-eyes --release --example
//! own_speech_wav MODEL WAV`, the model the pinned Silero VAD
//! (`models/speech/SOURCE.md`) and the file 16-bit mono 16 kHz PCM.
//!
//! The file goes through `own_speech::Feed` in the microphone topic's 20 ms
//! blocks, timed as published at each block's end from 0, so its spans are
//! the ones the eyes would make, on the file's own clock. It prints one JSON
//! line: the spans in seconds, the windows read, the seconds of sound and
//! the seconds the model took (wall time on this thread; tract runs one
//! thread), for the tuning's check (lamp-vision-evals
//! `data/attention-own-vad-20261209/`) and the cost on a lamp. Nothing is
//! written; the sound is read from the file only.
use std::time::Instant;

use lamp_eyes::own_speech::{Feed, Spans, Vad};

fn samples(path: &str) -> Result<Vec<i16>, Box<dyn std::error::Error + Send + Sync>> {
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

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let args: Vec<String> = std::env::args().collect();
    let [_, model, wav] = &args[..] else {
        return Err("usage: own_speech_wav MODEL WAV".into());
    };
    let pcm = samples(wav)?;
    let mut feed = Feed::new(Vad::load(std::path::Path::new(model))?);
    let mut spans = Spans::default();
    let mut found: Vec<(u64, u64)> = Vec::new();
    let mut open_from: Option<u64> = None;
    let began = Instant::now();
    for (k, block) in pcm.chunks(320).enumerate() {
        let k = k as u64;
        feed.block(block, k, (k + 1) * 20_000, false, &mut spans);
        // Each span once: as it opens and as it closes.
        match (open_from, spans.is_open()) {
            (None, true) => open_from = Some(spans.open_from_us().unwrap_or(0)),
            (Some(from), false) => {
                found.push((from, spans.last_end_us()));
                open_from = None;
            }
            _ => {}
        }
    }
    let wall = began.elapsed();
    if let Some(from) = open_from {
        found.push((from, u64::MAX));
    }
    let spans_s: Vec<String> = found
        .iter()
        .map(|(from, end)| {
            let end = if *end == u64::MAX {
                "null".to_string()
            } else {
                format!("{:.6}", *end as f64 / 1e6)
            };
            format!("[{:.6},{end}]", *from as f64 / 1e6)
        })
        .collect();
    println!(
        "{{\"spans\":[{}],\"windows\":{},\"audio_s\":{:.3},\"model_s\":{:.4},\"wall_s\":{:.4}}}",
        spans_s.join(","),
        feed.windows,
        pcm.len() as f64 / 16_000.0,
        feed.spent.as_secs_f64(),
        wall.as_secs_f64()
    );
    Ok(())
}
