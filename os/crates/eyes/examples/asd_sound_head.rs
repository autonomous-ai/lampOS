//! Light-ASD's own sound and head on a laptop: what the eyes' MFCCs
//! (`asd::mfcc::Feed`) and the head (`asd::Head::scores`) cost, and the
//! MFCCs of a recording for `lamp-eyes-replay --asd`. Numbers only; the
//! sound is read from its file and nothing of it is written but the MFCCs
//! asked for. Not part of the product
//! (docs/verification/eyes-asd-head-mfcc-20261215/).
//!
//! - `mfcc WAV START_US OUT`: the MFCCs of a 16-bit mono 16 kHz WAV as the
//!   eyes make them, fed in `mic2/audio`'s 20 ms blocks, written to OUT as
//!   the replay reads `mfcc.f32` (`u64 START_US`, then 13 f32 a frame).
//! - `time WAV HEAD`: each 20 ms block's `Feed::block` and each read's
//!   `Head::scores` (25 frames of embeddings made from the WAV's samples),
//!   timed; the mean and the median in microseconds.
//!
//! `cargo run --release -p pai-eyes --example asd_sound_head -- time WAV HEAD`
use pai_eyes::{
    asd::{Head, mfcc::Feed},
    npu::asd::{EMBEDDING, FRAMES, MFCC},
};
use std::{io::Write, path::Path, time::Instant};

type Error = Box<dyn std::error::Error>;

/// The samples of a 16-bit mono WAV: those of its `data` chunk.
fn samples(path: &str) -> Result<Vec<i16>, Error> {
    let bytes = std::fs::read(path)?;
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into()?) as usize;
        if &bytes[at..at + 4] == b"data" {
            let end = (at + 8 + size).min(bytes.len());
            return Ok(bytes[at + 8..end]
                .chunks_exact(2)
                .map(|two| i16::from_le_bytes([two[0], two[1]]))
                .collect());
        }
        at += 8 + size + size % 2;
    }
    Err(format!("{path}: no data chunk").into())
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

fn mfcc(wav: &str, start_us: u64, out: &str) -> Result<(), Error> {
    let pcm = samples(wav)?;
    let mut frames: Vec<[f32; MFCC]> = Vec::new();
    let mut feed = Feed::new();
    for (k, block) in pcm.chunks_exact(320).enumerate() {
        let k = k as u64;
        feed.block(block, k, (k + 1) * 20_000, false, &mut |_, frame| {
            frames.push(frame)
        });
    }
    let mut file = std::io::BufWriter::new(std::fs::File::create(out)?);
    file.write_all(&start_us.to_le_bytes())?;
    for frame in &frames {
        for value in frame {
            file.write_all(&value.to_le_bytes())?;
        }
    }
    file.flush()?;
    println!("{} MFCC frames from {} samples", frames.len(), pcm.len());
    Ok(())
}

fn time(wav: &str, head: &str) -> Result<(), Error> {
    let pcm = samples(wav)?;
    let mut feed = Feed::new();
    let mut blocks = Vec::new();
    for (k, block) in pcm.chunks_exact(320).enumerate() {
        let k = k as u64;
        let began = Instant::now();
        feed.block(block, k, (k + 1) * 20_000, false, &mut |_, frame| {
            std::hint::black_box(frame);
        });
        blocks.push(began.elapsed().as_secs_f64() * 1e6);
    }
    let mean = blocks.iter().sum::<f64>() / blocks.len() as f64;
    println!(
        "Feed::block: {} blocks of 20 ms, mean {mean:.2} us, median {:.2} us",
        blocks.len(),
        median(blocks)
    );
    let head = Head::load(Path::new(head))?;
    let n = FRAMES * EMBEDDING;
    let embedding = |offset: usize| -> Vec<f32> {
        (0..n)
            .map(|i| f32::from(pcm[(offset + i) % pcm.len()]) / 8_192.0)
            .collect()
    };
    let mut reads = Vec::new();
    for read in 0..400 {
        let (audio, visual) = (embedding(read * 997), embedding(read * 997 + 50_000));
        let began = Instant::now();
        std::hint::black_box(head.scores(&audio, &visual)?);
        reads.push(began.elapsed().as_secs_f64() * 1e6);
    }
    let mean = reads.iter().sum::<f64>() / reads.len() as f64;
    println!(
        "Head::scores: {} reads of {FRAMES} frames, mean {mean:.1} us, median {:.1} us",
        reads.len(),
        median(reads)
    );
    Ok(())
}

fn main() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("mfcc") if args.len() == 5 => mfcc(&args[2], args[3].parse()?, &args[4]),
        Some("time") if args.len() == 4 => time(&args[2], &args[3]),
        _ => Err("usage: asd_sound_head mfcc WAV START_US OUT | time WAV HEAD".into()),
    }
}
