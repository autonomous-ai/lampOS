//! File-only desk bench. Interleaved input records hold 240 accepted render
//! samples at 24 kHz and 160 microphone samples at 16 kHz (little-endian i16).
use lamp_audio::{CAPTURE_SAMPLES, EchoProcessor, RENDER_SAMPLES};
use serde::Deserialize;
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
};

const PLAYBACK_HOLD: usize = 16;

#[derive(Deserialize)]
struct Reply {
    // Half-open interval of accepted render, on the 16 kHz bench clock.
    start: usize,
    end: usize,
    text: Option<String>,
}

fn safe_reply(text: Option<&str>) -> bool {
    let Some(text) = text else { return false };
    let mut greeting = false;
    let mut has_word = false;
    for word in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        // Also cover a synthesizer splitting “Hey” and “Lamp” across texts.
        if (!has_word || greeting) && word.eq_ignore_ascii_case("lamp") {
            return false;
        }
        has_word = true;
        greeting = ["hey", "hi", "hello"]
            .iter()
            .any(|w| word.eq_ignore_ascii_case(w));
    }
    has_word && !greeting
}

struct RenderGuard {
    // A block straddling owners or missing part of its owner falls back.
    trusted: Vec<bool>,
    hold: usize,
}

impl RenderGuard {
    fn new(blocks: usize, replies: &[Reply]) -> Self {
        let mut trusted = vec![false; blocks];
        let mut seen = vec![false; blocks];
        for r in replies {
            if r.start >= r.end || r.end > blocks * CAPTURE_SAMPLES {
                trusted.fill(false);
                break;
            }
            let safe = safe_reply(r.text.as_deref());
            for b in r.start / CAPTURE_SAMPLES..r.end.div_ceil(CAPTURE_SAMPLES) {
                trusted[b] = !seen[b]
                    && safe
                    && r.start <= b * CAPTURE_SAMPLES
                    && r.end >= (b + 1) * CAPTURE_SAMPLES;
                seen[b] = true;
            }
        }
        Self { trusted, hold: 0 }
    }

    fn allows(&mut self, block: usize, playing: bool) -> bool {
        if playing && !self.trusted[block] {
            self.hold = PLAYBACK_HOLD;
        }
        let allowed = self.hold == 0;
        self.hold = self.hold.saturating_sub(1);
        allowed
    }
}

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let enabled = env::var("LAMP_NAME_LINEAR_PLAYBACK").as_deref() == Ok("on");
    for dir in env::args_os().skip(1) {
        let dir = Path::new(&dir);
        let bytes = fs::read(dir.join("mix.pcm"))?;
        let record = 2 * (CAPTURE_SAMPLES + RENDER_SAMPLES);
        if bytes.is_empty() || bytes.len() % record != 0 {
            return Err("incomplete synthetic block".into());
        }
        let mut product = EchoProcessor::new(false);
        let mut echo = EchoProcessor::new(false).with_linear_output();
        let mut base = io::BufWriter::new(fs::File::create(dir.join("post.pcm"))?);
        let mut trial = io::BufWriter::new(fs::File::create(dir.join("trial.pcm"))?);
        let mut wake = io::BufWriter::new(fs::File::create(dir.join("wake.pcm"))?);
        let mut route = io::BufWriter::new(fs::File::create(dir.join("linear-route.u8"))?);
        let replies: Vec<Reply> = fs::read(dir.join("render-text.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut guard = RenderGuard::new(bytes.len() / record, &replies);
        let mut delayed = [0_i16; 64];
        let mut usable_history = false;
        let mut tail = 0_usize;
        let (mut active, mut substituted) = (0, 0);
        for (index, block) in bytes.chunks_exact(record).enumerate() {
            let mut pcm = block
                .chunks_exact(2)
                .map(|p| i16::from_le_bytes([p[0], p[1]]));
            let render = std::array::from_fn(|_| pcm.next().unwrap());
            let mic = std::array::from_fn(|_| pcm.next().unwrap());
            product.render(&render)?;
            echo.render(&render)?;
            let clean = product.capture(&mic, 40)?;
            if echo.capture(&mic, 40)? != clean {
                return Err(format!("linear export changed baseline in {}", dir.display()).into());
            }
            // Include 40 ms of simulated queued playout and 120 ms of room tail.
            let playing = render.iter().any(|&x| x != 0);
            if playing {
                tail = PLAYBACK_HOLD;
            }
            let use_linear = tail > 0;
            tail = tail.saturating_sub(1);
            active += usize::from(use_linear);
            let mut selected = clean;
            let mut has_linear = false;
            if let Some(linear) = echo.linear() {
                if use_linear && usable_history {
                    selected[..64].copy_from_slice(&delayed);
                    selected[64..].copy_from_slice(&linear[..CAPTURE_SAMPLES - 64]);
                    substituted += 1;
                    has_linear = true;
                }
                delayed.copy_from_slice(&linear[CAPTURE_SAMPLES - 64..]);
                usable_history = true;
            } else {
                usable_history = false;
            }
            let linear_block = enabled && guard.allows(index, playing) && has_linear;
            route.write_all(&[u8::from(linear_block)])?;
            let guarded = if linear_block { selected } else { clean };
            for sample in guarded {
                wake.write_all(&sample.to_le_bytes())?;
            }
            for sample in clean {
                base.write_all(&sample.to_le_bytes())?;
            }
            for sample in selected {
                trial.write_all(&sample.to_le_bytes())?;
            }
        }
        route.flush()?;
        wake.flush()?;
        base.flush()?;
        trial.flush()?;
        // Every eligible block that could not be substituted used the original.
        println!(
            "{}\t{}\t{}\t{}\t{}",
            dir.display(),
            bytes.len() / record,
            active,
            substituted,
            active - substituted
        );
    }
    Ok(())
}

#[cfg(test)]
mod guard_tests {
    use super::*;

    #[test]
    fn checks_full_reply_text_and_word_boundaries() {
        for text in [
            None,
            Some(" "),
            Some("…"),
            Some("Say ‘HEY, lamp!’"),
            Some("Hi-Lamp"),
            Some("It says hey"),
            Some("Lamp, what time is it?"),
            Some("hello\nLamp"),
        ] {
            assert!(!safe_reply(text));
        }
        for text in [
            "The desk lamp is on.",
            "Say hi to the lamp",
            "Hey Liam",
            "high lamp",
            "Hey lampshade",
        ] {
            assert!(safe_reply(Some(text)));
        }
    }

    fn reply(start: usize, end: usize, text: &str) -> Reply {
        Reply {
            start,
            end,
            text: Some(text.into()),
        }
    }

    #[test]
    fn only_one_known_complete_owner_may_supply_a_playing_block() {
        let mut guard = RenderGuard::new(
            6,
            &[
                reply(160, 720, "the time is seven"),
                reply(320, 480, "the weather"),
                reply(800, 960, "say hi lamp"),
            ],
        );
        assert_eq!(guard.trusted, [false, true, false, true, false, false]);
        assert!(!guard.allows(0, true));
        assert!(!RenderGuard::new(2, &[reply(0, 321, "ok")]).allows(0, true));
    }

    #[test]
    fn unsafe_echo_holds_across_a_change_to_a_safe_reply() {
        let mut guard = RenderGuard::new(
            24,
            &[
                reply(0, 160, "Hey Lamp"),
                reply(160, 24 * 160, "plain reply"),
            ],
        );
        assert!(!guard.allows(0, true));
        for i in 1..16 {
            assert!(!guard.allows(i, i > 3));
        }
        assert!(guard.allows(16, true));
    }
}
