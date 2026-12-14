//! What the fast camera stream's `640x480` costs and sends, on recorded
//! camera frames (#10152): each frame's bytes, and for a 1280 by 960 frame
//! the time `lamp_control::camera_topic::half` takes and the bytes it gives.
//! Numbers only: no picture is written or shown.
//!
//! ```text
//! [BEST=N] cargo run --release -p lamp-control --example camera_half_bench -- PATH...
//! ```
//!
//! With `BEST=N`, each frame is halved N times and its fastest time kept.
//!
//! A PATH is a folder (every `.jpg` in it, sorted) or a `frames.bin` (`u64
//! at_us`, `u32 length`, a JPEG, repeated, little-endian, as the attention
//! captures keep them).
use std::path::Path;
use std::time::Instant;

fn frames(path: &Path) -> Vec<Vec<u8>> {
    if path.is_dir() {
        let mut names: Vec<_> = std::fs::read_dir(path)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|name| name.extension().is_some_and(|ext| ext == "jpg"))
            .collect();
        names.sort();
        return names
            .iter()
            .map(|name| std::fs::read(name).unwrap())
            .collect();
    }
    let bytes = std::fs::read(path).unwrap();
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + 12 <= bytes.len() {
        let length = u32::from_le_bytes(bytes[at + 8..at + 12].try_into().unwrap()) as usize;
        at += 12;
        if at + length > bytes.len() {
            break;
        }
        out.push(bytes[at..at + length].to_vec());
        at += length;
    }
    out
}

/// Mean, median and 95th percentile.
fn spread(values: &mut [f64]) -> String {
    if values.is_empty() {
        return "none".to_owned();
    }
    values.sort_by(f64::total_cmp);
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let at = |share: f64| values[((values.len() - 1) as f64 * share).round() as usize];
    format!("mean {mean:.2} p50 {:.2} p95 {:.2}", at(0.5), at(0.95))
}

fn main() {
    let best_of: usize = std::env::var("BEST")
        .ok()
        .and_then(|best| best.parse().ok())
        .unwrap_or(1)
        .max(1);
    for path in std::env::args().skip(1) {
        let frames = frames(Path::new(&path));
        let mut by_size: std::collections::BTreeMap<(u32, u32), Vec<f64>> = Default::default();
        let mut half_ms = Vec::new();
        let mut half_kb = Vec::new();
        let mut failed = 0;
        for frame in &frames {
            let Some(size) = lamp_control::camera_topic::jpeg_size(frame) else {
                failed += 1;
                continue;
            };
            by_size
                .entry(size)
                .or_default()
                .push(frame.len() as f64 / 1_000.0);
            if size == (1_280, 960) {
                // The best of `BEST` runs (default 1): a busy machine's
                // waits left out.
                let mut best = f64::MAX;
                let mut kept = None;
                for _ in 0..best_of {
                    let started = Instant::now();
                    let halved = lamp_control::camera_topic::half(frame);
                    best = best.min(started.elapsed().as_secs_f64() * 1_000.0);
                    kept = Some(halved);
                }
                match kept {
                    Some(Ok((halved, (640, 480)))) => {
                        half_ms.push(best);
                        half_kb.push(halved.len() as f64 / 1_000.0);
                    }
                    _ => failed += 1,
                }
            }
        }
        println!(
            "{path}: {} frames, {failed} not read or not halved",
            frames.len()
        );
        for ((width, height), kb) in &mut by_size {
            println!("  {width}x{height}: {} frames, kB {}", kb.len(), spread(kb));
        }
        if !half_ms.is_empty() {
            println!(
                "  halved to 640x480: {} frames, ms {}, kB {}",
                half_ms.len(),
                spread(&mut half_ms),
                spread(&mut half_kb)
            );
        }
    }
}
