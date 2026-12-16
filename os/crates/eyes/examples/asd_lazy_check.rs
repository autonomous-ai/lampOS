//! Light-ASD's read two ways, side by side on recorded frames: every frame
//! decoded and every due second read (`Cropper::new`, as before), against
//! frames decoded and seconds read only for a line (`Cropper::lazy`, as the
//! eyes' crop thread does now). The lines are a seeded schedule of gaps and
//! lines, each found some delay after it began, as the eyes' own speech
//! detector finds one. Every second the lazy read asks of the NPU is
//! compared with the same face's same second read as before, byte for byte
//! (its 25 crops and its 100 MFCC frames), and every second a line wants
//! must be among them. Numbers only: no frame, crop or sound is written or
//! kept; the sound is made up, each MFCC frame numbered.
//!
//! `cargo run --release -p pai-eyes --example asd_lazy_check -- capture FRAMES_BIN FACES_JSONL`
//! or `... -- looks DIR [DIR..]`: the inputs of `asd_rows_read_check`.
//! `--lag-ms MAX` (default 400): a line is found up to MAX after it began.
//! `--seed N`, `--gap-s MIN,MAX` (default 2,8), `--line-s MIN,MAX` (1,6).
use pai_eyes::asd::{
    Ask, Counts, Cropper, FaceBox, LINE_TAIL_US, MfccRecord, Sound, header_size, jpeg_size,
};
use pai_eyes::npu::asd::MFCC;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{BufRead, Read},
    path::PathBuf,
    sync::{Arc, Mutex},
};

/// One frame for both reads.
struct Frame {
    at_us: u64,
    jpeg: Vec<u8>,
    shares: Vec<(u32, FaceBox)>,
    look: bool,
}

/// A line of the schedule: when it began, from which frame on it is known,
/// and the last frame offered with it.
#[derive(Clone, Copy, Debug)]
struct Line {
    began: u64,
    found: u64,
    last: u64,
}

struct Options {
    lag_us: u64,
    seed: u64,
    gap_us: (u64, u64),
    line_us: (u64, u64),
}

/// A small seeded generator: the schedule is the same on every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn between(&mut self, (low, high): (u64, u64)) -> u64 {
        low + self.next() % (high - low + 1)
    }
}

fn schedule(from_us: u64, to_us: u64, options: &Options) -> Vec<Line> {
    let mut rng = Rng(options.seed.max(1));
    let mut lines = Vec::new();
    let mut at = from_us + rng.between(options.gap_us);
    while at < to_us {
        let length = rng.between(options.line_us);
        let lag = rng.between((0, options.lag_us));
        lines.push(Line {
            began: at,
            found: at + lag,
            last: at + length + 100_000,
        });
        at += length + rng.between(options.gap_us);
    }
    lines
}

fn line_at(lines: &[Line], at_us: u64) -> Option<u64> {
    lines
        .iter()
        .find(|line| line.found <= at_us && at_us <= line.last)
        .map(|line| line.began)
}

/// Whether a line wants the second ending at `end_us`: it began before it,
/// and the last frame offered with it (`seen`: each line's start and that
/// frame's time) is at most the tail before it.
fn wanted(seen: &BTreeMap<u64, u64>, end_us: u64) -> bool {
    seen.iter()
        .any(|(began, last)| end_us > *began && end_us <= last + LINE_TAIL_US)
}

type Key = (u32, u64);

#[derive(Default)]
struct Tally {
    frames: u64,
    with_faces: u64,
    base_asks: u64,
    lazy_asks: u64,
    wanted: u64,
    missing: u64,
    /// The seconds the looks' SPAN can use, by the schedule alone (not the
    /// read's own rule): ending inside a line found while it lasted, after
    /// it began and by its end. And those the lazy read did not read.
    used: u64,
    unused_missing: u64,
    extra: u64,
    differ: u64,
    /// For each line, its first second's read: how many frames (40 ms
    /// each) later the lazy read made it than the read as before, and the
    /// frames decoded in the step that made it (a line's waiting frames).
    first: Vec<(u64, u64)>,
    /// The most frames the lazy read decoded in one step.
    longest_decodes: u64,
}

struct Both {
    base: Cropper,
    lazy: Cropper,
    base_counts: Arc<Mutex<Counts>>,
    lazy_counts: Arc<Mutex<Counts>>,
    sound: Sound,
    fed_us: u64,
    last_look_us: u64,
    lines: Vec<Line>,
    /// Each line found: its start, and the newest frame offered with it.
    seen: BTreeMap<u64, u64>,
    /// Each second asked as before, with the frame it was asked at.
    base_asked: BTreeMap<Key, (u64, Vec<u8>, Vec<f32>)>,
    lazy_asked: BTreeMap<Key, (u64, u64)>,
    /// Every second asked as before, in the order asked: its id, end, crops
    /// and MFCC frames' bits, for comparing with pai-voice's own read.
    base_digest: Sha256,
    tally: Tally,
}

impl Both {
    fn new(lines: Vec<Line>) -> Self {
        let base_counts = Arc::new(Mutex::new(Counts::default()));
        let lazy_counts = Arc::new(Mutex::new(Counts::default()));
        Self {
            base: Cropper::new(base_counts.clone()),
            lazy: Cropper::new(lazy_counts.clone()).lazy(),
            base_counts,
            lazy_counts,
            sound: Sound::default(),
            fed_us: 0,
            last_look_us: 0,
            lines,
            seen: BTreeMap::new(),
            base_asked: BTreeMap::new(),
            lazy_asked: BTreeMap::new(),
            base_digest: Sha256::new(),
            tally: Tally::default(),
        }
    }

    fn frame(&mut self, frame: Frame) {
        self.tally.frames += 1;
        if frame.shares.is_empty() || frame.shares.len() > pai_eyes::asd::MOST_FACES {
            return;
        }
        let Ok(size) = header_size(&frame.jpeg) else {
            return;
        };
        self.tally.with_faces += 1;
        if frame.look {
            self.last_look_us = frame.at_us;
        }
        // The sound heard to 100 ms past the frame, as the eyes make it.
        if self.fed_us == 0 {
            self.fed_us = frame.at_us.saturating_sub(2_000_000) / 100_000 * 100_000;
        }
        while self.fed_us <= frame.at_us + 100_000 {
            self.sound.push(&MfccRecord {
                at_us: self.fed_us,
                line: 1,
                frames: (0..10u64)
                    .map(|k| [((self.fed_us / 10_000 + k) % 9_973) as f32; MFCC])
                    .collect(),
            });
            self.fed_us += 100_000;
        }
        let asks = self.base.frame_jpeg(
            frame.at_us,
            frame.jpeg.clone(),
            size,
            &frame.shares,
            frame.look,
            self.last_look_us,
            &self.sound,
        );
        for ask in asks {
            self.tally.base_asks += 1;
            self.base_digest.update(ask.id.to_le_bytes());
            self.base_digest.update(ask.end_us.to_le_bytes());
            self.base_digest.update(&ask.crops);
            for v in &ask.mfcc {
                self.base_digest.update(v.to_bits().to_le_bytes());
            }
            self.base_asked
                .insert((ask.id, ask.end_us), (frame.at_us, ask.crops, ask.mfcc));
        }
        let decodes_before = self.lazy_counts.lock().expect("counts").decodes;
        let line = line_at(&self.lines, frame.at_us);
        if let Some(began) = line {
            self.seen.insert(began, frame.at_us);
        }
        let mut asks: Vec<Ask> = self.lazy.line(line, frame.at_us, &self.sound);
        asks.extend(self.lazy.frame_jpeg(
            frame.at_us,
            frame.jpeg,
            size,
            &frame.shares,
            frame.look,
            self.last_look_us,
            &self.sound,
        ));
        let decodes = self.lazy_counts.lock().expect("counts").decodes - decodes_before;
        self.tally.longest_decodes = self.tally.longest_decodes.max(decodes);
        for ask in asks {
            self.tally.lazy_asks += 1;
            let key = (ask.id, ask.end_us);
            match self.base_asked.get(&key) {
                Some((_, crops, mfcc)) => {
                    let same = *crops == ask.crops
                        && mfcc.len() == ask.mfcc.len()
                        && mfcc
                            .iter()
                            .zip(&ask.mfcc)
                            .all(|(a, b)| a.to_bits() == b.to_bits());
                    if !same {
                        self.tally.differ += 1;
                    }
                }
                None => self.tally.extra += 1,
            }
            self.lazy_asked.insert(key, (frame.at_us, decodes));
        }
    }

    fn say(&mut self, what: &str) {
        // Every second a line wants, read; and each line's first.
        for key in self.base_asked.keys() {
            // By the schedule: a line found before it ended, whose span the
            // looks read from its start to its end.
            let used = self.lines.iter().any(|line| {
                let end = line.last - 100_000;
                line.found <= end && key.1 > line.began && key.1 <= end
            });
            if used {
                self.tally.used += 1;
                if !self.lazy_asked.contains_key(key) {
                    self.tally.unused_missing += 1;
                }
            }
            if !wanted(&self.seen, key.1) {
                continue;
            }
            self.tally.wanted += 1;
            if !self.lazy_asked.contains_key(key) {
                self.tally.missing += 1;
            }
        }
        for (began, last) in &self.seen {
            let first = self
                .base_asked
                .iter()
                .filter(|(key, _)| key.1 > *began && key.1 <= last + LINE_TAIL_US)
                .min_by_key(|(key, _)| key.1);
            if let Some((key, (base_at, _, _))) = first
                && let Some((lazy_at, decodes)) = self.lazy_asked.get(key)
            {
                self.tally
                    .first
                    .push((lazy_at.saturating_sub(*base_at) / 40_000, *decodes));
            }
        }
        let (base, lazy) = (
            self.base_counts.lock().expect("counts").clone(),
            self.lazy_counts.lock().expect("counts").clone(),
        );
        let digest: String = std::mem::take(&mut self.base_digest)
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let t = &self.tally;
        let span = |lines: &[Line]| {
            lines
                .iter()
                .map(|line| line.last.saturating_sub(line.began))
                .sum::<u64>()
        };
        let mut late: Vec<u64> = t.first.iter().map(|(frames, _)| *frames).collect();
        late.sort_unstable();
        let mut first_decodes: Vec<u64> = t.first.iter().map(|(_, d)| *d).collect();
        first_decodes.sort_unstable();
        // On lamp-6baf (15 Dec): 40 ms a frame, 1.87 ms a decode and crop.
        let mut first_ms: Vec<f64> = t
            .first
            .iter()
            .map(|(frames, decodes)| *frames as f64 * 40.0 + *decodes as f64 * 1.87)
            .collect();
        first_ms.sort_by(f64::total_cmp);
        let qn = |v: &[u64], p: f64| {
            v.get(((v.len().max(1) - 1) as f64 * p).round() as usize)
                .copied()
                .unwrap_or(0)
        };
        let q = |v: &[f64], p: f64| {
            v.get(((v.len().max(1) - 1) as f64 * p).round() as usize)
                .copied()
                .unwrap_or(0.0)
        };
        println!(
            "{what}: {} frames, {} with one or two faces; {} lines, {:.1} s of {:.1} s ({:.0}%) on a line\n  \
             seconds read: before {}, lazy {}; a line wants {}, missing {}, extra {}, differ {} (bytes: 25 crops and 100 MFCC frames each); \
             the looks' spans can use {} (by the schedule alone), missing {}\n  \
             decodes: before {}, lazy {} ({:.1}% fewer); lazy: {} frames not decoded, {} seconds read late, {} let go\n  \
             each line's first second: {} lines; frames later than before: p50 {} p95 {} max {}; frames the step that read it decoded: p50 {} p95 {} max {}; \
             later on the lamp (40 ms a frame, 1.87 ms a decode): p50 {:.0} p95 {:.0} max {:.0} ms\n  \
             the most frames the lazy read decoded in one step: {}\n  \
             every second read as before, in order: {} decodes, {} crops, digest {digest}",
            t.frames,
            t.with_faces,
            self.lines.len(),
            span(&self.lines) as f64 / 1e6,
            t.frames as f64 * 0.04,
            100.0 * span(&self.lines) as f64 / 1e6 / (t.frames as f64 * 0.04).max(0.04),
            t.base_asks,
            t.lazy_asks,
            t.wanted,
            t.missing,
            t.extra,
            t.differ,
            t.used,
            t.unused_missing,
            base.decodes,
            lazy.decodes,
            100.0 * (1.0 - lazy.decodes as f64 / base.decodes.max(1) as f64),
            lazy.not_decoded,
            lazy.read_late,
            lazy.let_go,
            late.len(),
            late.get(late.len() / 2).copied().unwrap_or(0),
            late.get((late.len().max(1) - 1) * 95 / 100)
                .copied()
                .unwrap_or(0),
            late.last().copied().unwrap_or(0),
            qn(&first_decodes, 0.5),
            qn(&first_decodes, 0.95),
            first_decodes.last().copied().unwrap_or(0),
            q(&first_ms, 0.5),
            q(&first_ms, 0.95),
            first_ms.last().copied().unwrap_or(0.0),
            t.longest_decodes,
            base.decodes,
            base.crops,
        );
    }
}

fn shares_of(boxes: &[(u32, FaceBox)], size: (usize, usize)) -> Vec<(u32, FaceBox)> {
    let (w, h) = (size.0 as f32, size.1 as f32);
    boxes
        .iter()
        .map(|(id, b)| {
            (
                *id,
                FaceBox {
                    x1: b.x1 / w,
                    y1: b.y1 / h,
                    x2: b.x2 / w,
                    y2: b.y2 / h,
                },
            )
        })
        .collect()
}

fn capture(frames: &str, faces: &str, options: &Options) -> Result<(), String> {
    let read_all = || -> Result<Vec<Frame>, String> {
        let mut source =
            std::io::BufReader::new(std::fs::File::open(frames).map_err(|e| e.to_string())?);
        let lines = std::io::BufReader::new(std::fs::File::open(faces).map_err(|e| e.to_string())?);
        let mut out = Vec::new();
        for line in lines.lines() {
            let line = line.map_err(|e| e.to_string())?;
            let mut head = [0u8; 12];
            source.read_exact(&mut head).map_err(|e| e.to_string())?;
            let length = u32::from_le_bytes(head[8..12].try_into().expect("4")) as usize;
            let mut jpeg = vec![0u8; length];
            source.read_exact(&mut jpeg).map_err(|e| e.to_string())?;
            let value: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
            let at_us = value["at_us"].as_u64().ok_or("at_us")?;
            let look = value["look"].as_u64() == Some(1);
            let boxes: Vec<(u32, FaceBox)> = value["faces"]
                .as_array()
                .ok_or("faces")?
                .iter()
                .filter_map(|face| {
                    let f = face.as_array()?;
                    let n = |i: usize| f.get(i).and_then(Value::as_f64).map(|v| v as f32);
                    Some((
                        n(0)? as u32,
                        FaceBox {
                            x1: n(1)?,
                            y1: n(2)?,
                            x2: n(3)?,
                            y2: n(4)?,
                        },
                    ))
                })
                .collect();
            let shares = match jpeg_size(&jpeg) {
                Some(size) => shares_of(&boxes, size),
                None => Vec::new(),
            };
            out.push(Frame {
                at_us,
                jpeg,
                shares,
                look,
            });
        }
        Ok(out)
    };
    let all = read_all()?;
    let (from, to) = (
        all.first().map_or(0, |f| f.at_us),
        all.last().map_or(0, |f| f.at_us),
    );
    let mut both = Both::new(schedule(from, to, options));
    for frame in all {
        both.frame(frame);
    }
    both.say(frames);
    Ok(())
}

fn looks(dir: &str, options: &Options) -> Result<(), String> {
    let root = PathBuf::from(dir);
    let lines = std::io::BufReader::new(
        std::fs::File::open(root.join("looks.jsonl")).map_err(|e| e.to_string())?,
    );
    let values: Vec<Value> = lines
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str::<Value>(&line).ok())
        .collect();
    let count = values.len() as u64;
    let mut both = Both::new(schedule(1_000_000, 1_000_000 + count * 40_000, options));
    let mut held: Vec<(u32, FaceBox)> = Vec::new();
    for (index, value) in values.iter().enumerate() {
        let Some(name) = value["frame"].as_str() else {
            continue;
        };
        let Ok(jpeg) = std::fs::read(root.join("frames").join(name)) else {
            continue;
        };
        let look = index % 3 == 0;
        if look {
            let mut near: Vec<(u32, FaceBox)> = value["faces"]
                .as_array()
                .map(|faces| {
                    faces
                        .iter()
                        .enumerate()
                        .filter_map(|(id, face)| {
                            let n = |k: &str| face[k].as_f64().map(|v| v as f32);
                            let (x, y, w, h) = (n("x")?, n("y")?, n("width")?, n("height")?);
                            (h >= pai_eyes::who::NEAR_ENOUGH).then_some((
                                id as u32 + 1,
                                FaceBox {
                                    x1: x,
                                    y1: y,
                                    x2: x + w,
                                    y2: y + h,
                                },
                            ))
                        })
                        .collect()
                })
                .unwrap_or_default();
            near.sort_by(|a, b| (b.1.y2 - b.1.y1).total_cmp(&(a.1.y2 - a.1.y1)));
            near.truncate(pai_eyes::asd::MOST_FACES);
            held = near;
        }
        both.frame(Frame {
            at_us: 1_000_000 + index as u64 * 40_000,
            jpeg,
            shares: held.clone(),
            look,
        });
    }
    both.say(dir);
    Ok(())
}

fn main() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut options = Options {
        lag_us: 400_000,
        seed: 20_261_215,
        gap_us: (2_000_000, 8_000_000),
        line_us: (1_000_000, 6_000_000),
    };
    let pair = |text: &str| -> Result<(u64, u64), String> {
        let (a, b) = text.split_once(',').ok_or("MIN,MAX")?;
        let s = |v: &str| {
            v.parse::<f64>()
                .map(|v| (v * 1e6) as u64)
                .map_err(|e| e.to_string())
        };
        Ok((s(a)?, s(b)?))
    };
    while let Some(at) = args.iter().position(|a| a.starts_with("--")) {
        let value = args
            .get(at + 1)
            .cloned()
            .ok_or("a flag without its value")?;
        match args[at].as_str() {
            "--lag-ms" => options.lag_us = value.parse::<u64>().map_err(|e| e.to_string())? * 1_000,
            "--seed" => {
                options.seed = value
                    .parse()
                    .map_err(|e: std::num::ParseIntError| e.to_string())?
            }
            "--gap-s" => options.gap_us = pair(&value)?,
            "--line-s" => options.line_us = pair(&value)?,
            other => return Err(format!("unknown flag {other}")),
        }
        args.drain(at..at + 2);
    }
    match args.first().map(String::as_str) {
        Some("capture") if args.len() == 3 => capture(&args[1], &args[2], &options),
        Some("looks") if args.len() >= 2 => {
            args[1..].iter().try_for_each(|dir| looks(dir, &options))
        }
        _ => Err("usage: asd_lazy_check [--lag-ms MAX] [--seed N] [--gap-s MIN,MAX] [--line-s MIN,MAX] capture FRAMES_BIN FACES_JSONL | looks DIR [DIR..]".into()),
    }
}
