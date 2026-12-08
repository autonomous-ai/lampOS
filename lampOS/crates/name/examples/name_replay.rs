//! Offline: the product's own listener over files of sound, at any bars
//! (#9697). It runs only when named, on this machine's files: it opens no
//! device and no connection, and writes no sound.
//!
//! ```text
//! cargo run --release -p lamp-name --example name_replay -- \
//!     MODELS_DIR [--bars 0.5,0.9] [--least 0.9] [--step-ms 10] [--wake 0.03] \
//!     [--scores] [--fresh on|off] FILE...
//! ```
//!
//! - `MODELS_DIR` holds `melspectrogram.onnx`, `embedding_model.onnx` and
//!   `name.onnx`, as on the lamp. A `FILE` is 16 kHz mono S16LE, raw or a
//!   44-byte-header WAV, as `lamp-name check` reads it.
//! - Each file is given to `Hearer` 20 ms at a time under `Quiet` with no
//!   rest bar and the start's silence before it, exactly as `check` does
//!   (the product unit: `--step-ms 10 --wake 0.03`, both the defaults here;
//!   `--least` is the bar the woken grids are told, 0.9).
//! - One `Hearings` runs for each of `--bars` on the same scores: 0.9 is
//!   what the lamp says on `name/heard`, 0.5 what `--near 0.5` says on
//!   `name/near`. A line a hearing:
//!   `FILE<TAB>hearing<TAB>BAR<TAB>BEGAN_S<TAB>SCORE<TAB>SAID_S`
//!   (when it began and when it was said, from the file's start; a hearing
//!   still open at the file's end is said there).
//! - `--scores`: also every step, `FILE<TAB>step<TAB>SOUND_S<TAB>SCORE<TAB>LATE`.
//! - `--fresh off`: the files are one stream, not started afresh between
//!   them (times stay from each file's start).
//! - Last for each file: `FILE<TAB>highest<TAB>SOUND_S<TAB>SCORE`.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use lamp_name::hear::Hearer;
use lamp_name::quiet::{self, Quiet};
use lamp_name::said::Hearings;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

struct Given {
    models: String,
    bars: Vec<f32>,
    least: f32,
    step_ms: usize,
    wake: Option<f32>,
    scores: bool,
    fresh: bool,
    files: Vec<String>,
}

fn given() -> Result<Given, String> {
    let mut words = std::env::args().skip(1);
    let models = words.next().ok_or("MODELS_DIR is missing")?;
    let mut read = Given {
        models,
        bars: vec![0.5, 0.9],
        least: 0.9,
        step_ms: 10,
        wake: Some(0.03),
        scores: false,
        fresh: true,
        files: Vec::new(),
    };
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("{word} needs a value"));
        let number = |text: String| {
            text.parse::<f32>()
                .map_err(|_| format!("not a score: {text}"))
        };
        match word.as_str() {
            "--bars" => {
                read.bars = value()?
                    .split(',')
                    .map(|bar| number(bar.to_owned()))
                    .collect::<Result<_, _>>()?;
            }
            "--least" => read.least = number(value()?)?,
            "--step-ms" => {
                read.step_ms = value()?
                    .parse()
                    .map_err(|_| "--step-ms is 80, 40, 20 or 10")?;
            }
            "--wake" => {
                let text = value()?;
                read.wake = if text == "off" {
                    None
                } else {
                    Some(number(text)?)
                };
            }
            "--fresh" => read.fresh = value()? != "off",
            "--scores" => read.scores = true,
            _ => read.files.push(word),
        }
    }
    if read.files.is_empty() {
        return Err("no FILE".into());
    }
    Ok(read)
}

/// The samples of a file of sound: raw, or after a WAV file's 44 bytes
/// (as `lamp-name check`).
fn samples_of(bytes: &[u8]) -> Vec<i16> {
    let sound = if bytes.starts_with(b"RIFF") && bytes.len() >= 44 {
        &bytes[44..]
    } else {
        bytes
    };
    sound
        .chunks_exact(2)
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

fn run(given: &Given) -> Result<(), String> {
    let loaded = Hearer::load(Path::new(&given.models))
        .and_then(|loaded| loaded.with_step_ms(given.step_ms))
        .and_then(|loaded| match given.wake {
            Some(bar) if given.step_ms < 80 => loaded
                .with_wake(bar, given.least)
                .map(|loaded| loaded.waiting(true)),
            _ => Ok(loaded),
        })?
        .with_lead(quiet::LEAD)?;
    let mut hearer = Quiet::new(loaded, None);
    let seconds = |step: u64| step as f64 * 0.08;
    let mut first_file = true;
    for file in &given.files {
        let samples = samples_of(&std::fs::read(file).map_err(|error| format!("{file}: {error}"))?);
        if given.fresh || first_file {
            hearer.forget();
        }
        first_file = false;
        let base = hearer.steps() as u64;
        let mut hearings: Vec<Hearings> =
            given.bars.iter().map(|bar| Hearings::new(*bar)).collect();
        let (mut highest, mut at_step) = (0f32, 0u64);
        let clock = Instant::now();
        let at = |step: u64| clock + Duration::from_millis(80 * step);
        let said = |bar: f32, heard: Option<lamp_msgs::NameHeard>, step: u64| {
            if let Some(heard) = heard {
                let began_s = seconds(step) - f64::from(heard.ago_ms) / 1e3;
                println!(
                    "{file}\thearing\t{bar}\t{began_s:.2}\t{:.4}\t{:.2}",
                    heard.score,
                    seconds(step)
                );
            }
        };
        let mut newest = 0u64;
        for block in samples.chunks(320) {
            let heard = hearer.hear(block)?;
            newest = hearer.steps() as u64 - base;
            let first = newest + 1 - heard.scores.len() as u64;
            for (step, score) in (first..).zip(heard.scores) {
                let of = step.saturating_sub(u64::from(score.late));
                if given.scores {
                    println!(
                        "{file}\tstep\t{:.2}\t{:.4}\t{}",
                        seconds(of),
                        score.name,
                        score.late
                    );
                }
                if score.name > highest {
                    (highest, at_step) = (score.name, of);
                }
                for (bar, hearings) in given.bars.iter().zip(hearings.iter_mut()) {
                    said(*bar, hearings.score_of(score.name, at(of), at(step)), step);
                }
            }
            for (bar, hearings) in given.bars.iter().zip(hearings.iter_mut()) {
                said(*bar, hearings.tick(at(newest)), newest);
            }
        }
        for (bar, hearings) in given.bars.iter().zip(hearings.iter_mut()) {
            said(*bar, hearings.cut(at(newest)), newest);
        }
        println!("{file}\thighest\t{:.2}\t{highest:.4}", seconds(at_step));
    }
    Ok(())
}

fn main() -> ExitCode {
    match given().and_then(|given| run(&given)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("name_replay: {why}");
            ExitCode::from(1)
        }
    }
}
