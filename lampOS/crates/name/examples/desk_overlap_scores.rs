//! File-only replay. Output every score with its sound time and arrival step,
//! and the product's grouped hearing times, for a given model and bar.
use lamp_name::{
    hear::Hearer,
    quiet::{LEAD, Quiet},
    said::Hearings,
};
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    time::{Duration, Instant},
};

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut args = env::args().skip(1);
    let models = args.next().ok_or("missing models path")?;
    let bar: f32 = args.next().ok_or("missing threshold")?.parse()?;
    let hearer = Hearer::load(Path::new(&models))?
        .with_step_ms(10)?
        .with_wake(0.03, bar)?
        .waiting(true)
        .with_lead(LEAD)?;
    let mut hearer = Quiet::new(hearer, None);
    let mut out = io::BufWriter::new(io::stdout().lock());
    for file in args {
        let bytes = fs::read(&file)?;
        if bytes.len() % 640 != 0 {
            return Err("incomplete 20 ms frame".into());
        }
        hearer.forget();
        let mut hearings = Hearings::new(bar);
        let clock = Instant::now();
        for frame in bytes.chunks_exact(640) {
            let mut pairs = frame.chunks_exact(2);
            let pcm: [i16; 320] = std::array::from_fn(|_| {
                let p = pairs.next().unwrap();
                i16::from_le_bytes([p[0], p[1]])
            });
            let block = hearer.hear(&pcm)?;
            let first = hearer.steps() + 1 - block.scores.len();
            for (step, score) in (first..).zip(block.scores) {
                let now = (step * 80) as u64;
                let sound = now.saturating_sub(u64::from(score.late) * 80);
                if score.name >= 0.00001 {
                    writeln!(out, "{file}\ts\t{sound}\t{now}\t{:.7}", score.name)?;
                }
                if let Some(h) = hearings.score_of(
                    score.name,
                    clock + Duration::from_millis(sound),
                    clock + Duration::from_millis(now),
                ) {
                    writeln!(
                        out,
                        "{file}\th\t{}\t{now}\t{:.7}",
                        now.saturating_sub(u64::from(h.ago_ms)),
                        h.score
                    )?;
                }
            }
        }
        writeln!(
            out,
            "{file}\tend\t{}\t{}\t0",
            bytes.len() / 32,
            hearer.steps()
        )?;
    }
    out.flush()?;
    Ok(())
}
