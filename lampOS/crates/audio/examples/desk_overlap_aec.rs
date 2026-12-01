//! File-only desk bench. Interleaved input records hold 240 accepted render
//! samples at 24 kHz and 160 microphone samples at 16 kHz (little-endian i16).
use lamp_audio::{CAPTURE_SAMPLES, EchoProcessor, RENDER_SAMPLES};
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
};

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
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
        let mut delayed = [0_i16; 64];
        let mut usable_history = false;
        let mut tail = 0_usize;
        let (mut active, mut substituted) = (0, 0);
        for block in bytes.chunks_exact(record) {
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
            if render.iter().any(|&x| x != 0) {
                tail = 16;
            }
            let use_linear = tail > 0;
            tail = tail.saturating_sub(1);
            active += usize::from(use_linear);
            let mut selected = clean;
            if let Some(linear) = echo.linear() {
                if use_linear && usable_history {
                    selected[..64].copy_from_slice(&delayed);
                    selected[64..].copy_from_slice(&linear[..CAPTURE_SAMPLES - 64]);
                    substituted += 1;
                }
                delayed.copy_from_slice(&linear[CAPTURE_SAMPLES - 64..]);
                usable_history = true;
            } else {
                usable_history = false;
            }
            for sample in clean {
                base.write_all(&sample.to_le_bytes())?;
            }
            for sample in selected {
                trial.write_all(&sample.to_le_bytes())?;
            }
        }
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
