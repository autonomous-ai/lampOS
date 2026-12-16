//! What `own_speech_wav` and `own_speech_sweep` share: a WAV file's
//! samples, turned down if asked, its held windows, the model with each
//! window's probability kept, and the spans as they end. The sound is read
//! from the file only and kept in memory.
use std::{cell::RefCell, rc::Rc};

use lamp_eyes::own_speech::{Probability, Spans, Vad};

pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// The samples of a 16-bit mono 16 kHz PCM WAV file.
pub fn samples(path: &str) -> Result<Vec<i16>, Error> {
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

/// `pcm` turned down by `db`, rounded to 16 bits as the microphone's would
/// be.
pub fn turned_down(pcm: &[i16], db: f64) -> Vec<i16> {
    let gain = 10f64.powf(-db / 20.0);
    pcm.iter()
        .map(|sample| (f64::from(*sample) * gain).round() as i16)
        .collect()
}

/// The held windows, `n` of them: each line of `path` is `FROM TO`.
pub fn held_windows(path: &str, n: usize) -> Result<Vec<bool>, Error> {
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

/// Each span once, as it ends: every span kept that ended after the last
/// one found, with its own start. One block can end more than one: at a
/// held block the burst waiting is read first, which can end one span and
/// open the next, and the break then ends that one too.
pub fn track(spans: &Spans, found: &mut Vec<(u64, u64)>) {
    let last = found.last().map_or(0, |(_, end)| *end);
    found.extend(spans.closed().filter(|(_, end)| *end > last));
}

/// The model, each window's probability kept in order: 0 for one the gate
/// left unread.
pub struct Kept {
    pub vad: Vad,
    pub out: Rc<RefCell<Vec<f32>>>,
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
