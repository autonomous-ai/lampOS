//! The eyes' own speech detector's gate against quieter talk, offline:
//! `cargo run -q -p lamp-eyes --release --example own_speech_sweep MODEL
//! [--levels 0,10,20,30] [--bars -50,-60] [--show] WAV HELD [WAV HELD ...]`, the
//! model the pinned Silero VAD (`models/speech/SOURCE.md`), each WAV 16-bit
//! mono 16 kHz PCM and HELD its held windows (lines `FROM TO`, as
//! `own_speech_wav --held` takes them; `-` for none).
//!
//! Each recording is turned down by each level in dB (its samples scaled
//! and rounded to 16 bits, in memory only) and read as lamp-eyes reads it
//! (`own_speech::Feed`, bursts of 4, the held windows taken held, in
//! window-sized blocks): once with every window given to the model (the
//! reference: lamp-eyes before #10240), and once with the gate at each bar
//! (dBFS; lamp-eyes' is `own_speech::GATE_DBFS`). Against the reference's
//! spans at the same level it prints, per level and bar, summed over the
//! recordings: the reference's spans and seconds; those the gate found (a
//! gated span overlaps them), missed (and of those, the ones with no window
//! at or over the bar, which the model never read, and their seconds), and
//! delayed (the first gated span over them starts a window or more later),
//! with the most a span was delayed; the reference's seconds no gated span covers (lost) and the
//! gated seconds outside the reference (added); and the windows the gate
//! left unread, of those not held. For each level, the level of the
//! reference's speech windows (together, and their 10th, 50th and 90th
//! percentiles) and of all windows not held, dBFS as the gate measures it. With `--show`, each
//! missed span: where, its windows' levels, and the most a window of it
//! read with every window read and gated. Numbers only; nothing is
//! written.
use std::{cell::RefCell, path::Path, rc::Rc};

use lamp_eyes::own_speech::{Feed, GATE_DBFS, Spans, Vad, WINDOW, WINDOW_US, window_dbfs};

#[path = "shared/wav.rs"]
mod wav;

use wav::{Error, Kept, held_windows, samples, track, turned_down};

/// One read of a recording: its spans, each window's probability (in
/// order, the held ones left out; 0 for one the gate left unread), the
/// windows read and those the gate left unread.
struct Read {
    spans: Vec<(u64, u64)>,
    probabilities: Vec<f32>,
    windows: u64,
    skipped: u64,
}

/// `pcm` through the detector with the gate at `bar_dbfs`, in window-sized
/// blocks, the windows `held` taken held; at the end a break, which reads
/// what waits and ends the span open.
fn read(model: &Path, pcm: &[i16], held: &[bool], bar_dbfs: f64) -> Result<Read, Error> {
    let out = Rc::new(RefCell::new(Vec::with_capacity(held.len())));
    let kept = Kept {
        vad: Vad::load(model)?,
        out: out.clone(),
    };
    let mut feed = Feed::new(kept).with_gate_dbfs(bar_dbfs);
    let mut spans = Spans::default();
    let mut found = Vec::new();
    for (k, block) in pcm.chunks_exact(WINDOW).enumerate() {
        let at_us = (k as u64 + 1) * WINDOW_US;
        feed.take(block, k as u64, at_us, false, false, held[k], &mut spans);
        track(&spans, &mut found);
    }
    feed.broke(&mut spans);
    track(&spans, &mut found);
    let probabilities = out.borrow().clone();
    Ok(Read {
        spans: found,
        probabilities,
        windows: feed.windows,
        skipped: feed.skipped,
    })
}

fn length(spans: &[(u64, u64)]) -> u64 {
    spans.iter().map(|(from, end)| end - from).sum()
}

/// The time two lists of spans (each in order, none overlapping) share.
fn shared(a: &[(u64, u64)], b: &[(u64, u64)]) -> u64 {
    let (mut i, mut j, mut total) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        let (from, end) = (a[i].0.max(b[j].0), a[i].1.min(b[j].1));
        total += end.saturating_sub(from);
        if a[i].1 < b[j].1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    total
}

/// The gate's read against the reference's at one level.
#[derive(Default)]
struct Against {
    spans: u64,
    seconds_us: u64,
    found: u64,
    missed: u64,
    /// Missed with no window at or over the gate's bar, never read, and
    /// their seconds.
    never_read: u64,
    never_read_us: u64,
    delayed: u64,
    most_late_us: u64,
    lost_us: u64,
    added_us: u64,
    extra: u64,
    windows: u64,
    skipped: u64,
}

impl Against {
    fn add(&mut self, reference: &[(u64, u64)], gated: &Read, pcm: &[i16], bar_dbfs: f64) {
        self.spans += reference.len() as u64;
        self.seconds_us += length(reference);
        for (from, end) in reference {
            let first = gated
                .spans
                .iter()
                .filter(|(f, e)| f < end && from < e)
                .map(|(f, _)| *f)
                .min();
            match first {
                None => {
                    self.missed += 1;
                    if span_levels(pcm, (*from, *end))
                        .iter()
                        .all(|level| *level < bar_dbfs)
                    {
                        self.never_read += 1;
                        self.never_read_us += end - from;
                    }
                }
                Some(first) => {
                    self.found += 1;
                    if first >= from + WINDOW_US {
                        self.delayed += 1;
                        self.most_late_us = self.most_late_us.max(first - from);
                    }
                }
            }
        }
        self.extra += gated
            .spans
            .iter()
            .filter(|(f, e)| !reference.iter().any(|(from, end)| f < end && from < e))
            .count() as u64;
        let both = shared(reference, &gated.spans);
        self.lost_us += length(reference) - both;
        self.added_us += length(&gated.spans) - both;
        self.windows += gated.windows;
        self.skipped += gated.skipped;
    }
}

/// The level of each window of `pcm` a span covers, dBFS as the gate
/// measures it.
fn span_levels(pcm: &[i16], (from, end): (u64, u64)) -> Vec<f64> {
    let windows =
        (from / WINDOW_US) as usize..(end.div_ceil(WINDOW_US) as usize).min(pcm.len() / WINDOW);
    windows
        .filter_map(|k| {
            let samples: Vec<f32> = pcm[k * WINDOW..(k + 1) * WINDOW]
                .iter()
                .map(|s| f32::from(*s) / 32_768.0)
                .collect();
            window_dbfs(&samples)
        })
        .collect()
}

/// The level of windows at `levels` taken together: their mean square, in
/// dBFS.
fn rms(levels: &[f64]) -> f64 {
    let power: f64 = levels.iter().map(|level| 10f64.powf(level / 10.0)).sum();
    10.0 * (power / levels.len().max(1) as f64).log10()
}

fn percentiles(mut levels: Vec<f64>) -> String {
    if levels.is_empty() {
        return "none".into();
    }
    levels.sort_by(f64::total_cmp);
    let at = |q: f64| levels[((levels.len() - 1) as f64 * q).round() as usize];
    format!("{:.1}/{:.1}/{:.1}", at(0.1), at(0.5), at(0.9))
}

/// Each window's probability by its index; none for a held one.
fn by_window(read: &Read, held: &[bool]) -> Vec<Option<f32>> {
    let mut probabilities = read.probabilities.iter();
    held.iter()
        .map(|held| {
            if *held {
                None
            } else {
                probabilities.next().copied()
            }
        })
        .collect()
}

/// One reference span the gate missed: where, how loud its windows were,
/// the most either read gave it, and how many of its windows the gate read.
fn describe(
    recording: usize,
    (from, end): (u64, u64),
    pcm: &[i16],
    reference: &[Option<f32>],
    gated: &[Option<f32>],
    bar_dbfs: f64,
) -> String {
    let windows = (from / WINDOW_US) as usize..end.div_ceil(WINDOW_US) as usize;
    let mut levels = span_levels(pcm, (from, end));
    levels.sort_by(f64::total_cmp);
    let most = |probabilities: &[Option<f32>]| {
        windows
            .clone()
            .filter_map(|k| probabilities[k])
            .fold(0.0f32, f32::max)
    };
    let over = levels.iter().filter(|level| **level >= bar_dbfs).count();
    format!(
        "  missed: recording {} at {:.2}-{:.2} s; its windows dBFS {}, loudest {:.1}, {} of {} at or over the bar; the most a window read: {:.3} every window read, {:.3} gated",
        recording + 1,
        from as f64 / 1e6,
        end as f64 / 1e6,
        percentiles(levels.clone()),
        levels.last().copied().unwrap_or(f64::NEG_INFINITY),
        over,
        levels.len(),
        most(reference),
        most(gated)
    )
}

fn list(value: &str) -> Result<Vec<f64>, Error> {
    value
        .split(',')
        .map(|item| item.trim().parse::<f64>().map_err(Error::from))
        .collect()
}

fn main() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().collect();
    let usage = "usage: own_speech_sweep MODEL [--levels 0,10,20,30] [--bars -50,-60] [--show] WAV HELD [WAV HELD ...]";
    let model = args.get(1).ok_or(usage)?;
    let (mut levels, mut bars) = (vec![0.0, 10.0, 20.0, 30.0], vec![GATE_DBFS]);
    let mut show = false;
    let mut runs = Vec::new();
    let mut rest = args[2..].iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--show" => show = true,
            "--levels" => levels = list(rest.next().ok_or(usage)?)?,
            "--bars" => bars = list(rest.next().ok_or(usage)?)?,
            wav if !wav.starts_with("--") => {
                runs.push((wav.to_string(), rest.next().ok_or(usage)?.clone()));
            }
            _ => return Err(format!("{usage}: {arg:?}").into()),
        }
    }
    if runs.is_empty() {
        return Err(usage.into());
    }
    let recordings: Vec<(Vec<i16>, Vec<bool>)> = runs
        .iter()
        .map(|(wav, held)| {
            let mut pcm = samples(wav)?;
            pcm.truncate(pcm.len() / WINDOW * WINDOW);
            let n = pcm.len() / WINDOW;
            let held = if held == "-" {
                vec![false; n]
            } else {
                held_windows(held, n)?
            };
            Ok((pcm, held))
        })
        .collect::<Result<_, Error>>()?;
    let model = Path::new(model);
    println!(
        "# own_speech_sweep: {} recordings, {:.0} s of sound; the gate against every window read, each level turned down",
        recordings.len(),
        recordings.iter().map(|(pcm, _)| pcm.len()).sum::<usize>() as f64 / 16_000.0
    );
    let seconds = |us: u64| us as f64 / 1e6;
    for level in &levels {
        let mut against: Vec<Against> = bars.iter().map(|_| Against::default()).collect();
        let (mut speech_levels, mut all_levels) = (Vec::new(), Vec::new());
        let mut shown: Vec<Vec<String>> = bars.iter().map(|_| Vec::new()).collect();
        for (recording, (pcm, held)) in recordings.iter().enumerate() {
            let pcm = turned_down(pcm, *level);
            let reference = read(model, &pcm, held, f64::NEG_INFINITY)?;
            for (k, window) in pcm.chunks_exact(WINDOW).enumerate() {
                if held[k] {
                    continue;
                }
                let samples: Vec<f32> = window.iter().map(|s| f32::from(*s) / 32_768.0).collect();
                let Some(dbfs) = window_dbfs(&samples) else {
                    continue;
                };
                all_levels.push(dbfs);
                let start = k as u64 * WINDOW_US;
                if reference
                    .spans
                    .iter()
                    .any(|(from, end)| *from <= start && start < *end)
                {
                    speech_levels.push(dbfs);
                }
            }
            let reference_by_window = by_window(&reference, held);
            for (k, bar) in bars.iter().enumerate() {
                let gated = read(model, &pcm, held, *bar)?;
                against[k].add(&reference.spans, &gated, &pcm, *bar);
                if show {
                    let gated_by_window = by_window(&gated, held);
                    for span in &reference.spans {
                        if !gated.spans.iter().any(|(f, e)| *f < span.1 && span.0 < *e) {
                            shown[k].push(describe(
                                recording,
                                *span,
                                &pcm,
                                &reference_by_window,
                                &gated_by_window,
                                *bar,
                            ));
                        }
                    }
                }
            }
        }
        let first = &against[0];
        println!(
            "{level:.0} dB down: every window read: {} spans, {:.1} s; speech windows' RMS {:.1} dBFS, dBFS p10/50/90 {}; all windows not held {}",
            first.spans,
            seconds(first.seconds_us),
            rms(&speech_levels),
            percentiles(speech_levels),
            percentiles(all_levels)
        );
        for (k, (bar, a)) in bars.iter().zip(&against).enumerate() {
            println!(
                "{level:.0} dB down, gate {bar:.0} dBFS: found {}, missed {} ({} never read, {:.1} s), delayed {} (at most {} ms); lost {:.1} s ({:.2}%), added {:.1} s, {} spans not in the reference; unread {} of {} windows ({:.1}%)",
                a.found,
                a.missed,
                a.never_read,
                seconds(a.never_read_us),
                a.delayed,
                a.most_late_us / 1_000,
                seconds(a.lost_us),
                100.0 * a.lost_us as f64 / a.seconds_us.max(1) as f64,
                seconds(a.added_us),
                a.extra,
                a.skipped,
                a.windows,
                100.0 * a.skipped as f64 / a.windows.max(1) as f64
            );
            for line in &shown[k] {
                println!("{line}");
            }
        }
    }
    Ok(())
}
