//! `lamp-eyes-replay --asd`: a recording's frames at 25 a second and its
//! sound's MFCCs run through the lamp's own Light-ASD read ([`super::Reader`]:
//! the same crop, ring, second and head), with the two encoders run by tract
//! on the laptop from their ONNX files instead of asked of lamp-npu, so the
//! offline numbers come from the code the lamp runs (the contract §3).
//!
//! The recording, `DIR`:
//! - `frames.bin`: each frame as `u64 at_us`, `u32 length` and its JPEG,
//!   little-endian, in time order;
//! - `faces.jsonl`: one line a frame, in the same order,
//!   `{"at_us": T, "faces": [[id, x1, y1, x2, y2], ...]}`, the near faces as
//!   the eyes' look gave them, in the frame's pixels;
//! - `mfcc.f32`: `u64 start_us`, then 13 f32 a frame, 10 ms apart from it,
//!   as the voice sends them.
//!
//! It writes `scores.jsonl`: one line per face per second read,
//! `{"face": id, "end_us": T, "scores": [25 numbers], "yes": bool}`.

use super::{
    Counts, Decoded, EMBEDDING, Encoders, FRAMES, FaceBox, Grey, Head, MFCC, MFCC_FRAMES,
    MfccRecord, Reader, SIDE, Smoothing, Sound, Verdicts, decode_for_faces, decode_grey,
    decode_rows_for_faces,
};
use crate::npu::Failure;
use std::{
    fs,
    io::{BufRead, BufReader, BufWriter, Read, Write},
    path::Path,
    sync::{Arc, Mutex},
};
use tract_onnx::prelude::*;

type Plan = Arc<TypedRunnableModel>;

/// The two encoders by tract, from the ONNX files lamp-npu's `.nb` were
/// made from (`asd_npu_export.py`).
pub struct Tract {
    visual: Plan,
    audio: Plan,
}

fn plan(path: &Path, shape: &[usize]) -> Result<Plan, String> {
    let read = || -> TractResult<Plan> {
        tract_onnx::onnx()
            .model_for_path(path)?
            .with_input_fact(0, f32::fact(shape).into())?
            .into_optimized()?
            .into_runnable()
    };
    read().map_err(|error| format!("{}: {error}", path.display()))
}

fn run(plan: &Plan, shape: &[usize], input: &[f32]) -> Result<Vec<f32>, Failure> {
    let tensor =
        Tensor::from_shape(shape, input).map_err(|error| Failure::Failed(error.to_string()))?;
    let outputs = plan
        .run(tvec!(tensor.into()))
        .map_err(|error| Failure::Failed(error.to_string()))?;
    let numbers: Vec<f32> = outputs[0]
        .to_plain_array_view::<f32>()
        .map_err(|error| Failure::Failed(error.to_string()))?
        .iter()
        .copied()
        .collect();
    if numbers.len() != FRAMES * EMBEDDING {
        return Err(Failure::Failed(format!("{} numbers out", numbers.len())));
    }
    Ok(numbers)
}

impl Tract {
    pub fn load(visual: &Path, audio: &Path) -> Result<Self, String> {
        Ok(Self {
            visual: plan(visual, &[1, 1, FRAMES, SIDE, SIDE])?,
            audio: plan(audio, &[1, 1, MFCC, MFCC_FRAMES])?,
        })
    }
}

impl Encoders for Tract {
    fn visual(&mut self, crops: &[f32]) -> Result<Vec<f32>, Failure> {
        run(&self.visual, &[1, 1, FRAMES, SIDE, SIDE], crops)
    }

    fn audio(&mut self, mfcc: &[f32]) -> Result<Vec<f32>, Failure> {
        run(&self.audio, &[1, 1, MFCC, MFCC_FRAMES], mfcc)
    }
}

#[derive(serde::Deserialize)]
struct FacesLine {
    at_us: u64,
    faces: Vec<[f64; 5]>,
    /// 1 when this frame's boxes came from a look (the prep's every 6th
    /// frame, or every frame); without it every frame counts as a look.
    #[serde(default = "a_look")]
    look: u8,
}

fn a_look() -> u8 {
    1
}

/// The recording's sound: its start and its frames.
fn read_mfcc(path: &Path) -> Result<(u64, Vec<[f32; MFCC]>), String> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if bytes.len() < 8 || !(bytes.len() - 8).is_multiple_of(4 * MFCC) {
        return Err(format!("{}: not a start and whole frames", path.display()));
    }
    let start = u64::from_le_bytes(bytes[..8].try_into().expect("8"));
    let frames = bytes[8..]
        .chunks_exact(4 * MFCC)
        .map(|frame| {
            let mut values = [0.0f32; MFCC];
            for (value, four) in values.iter_mut().zip(frame.chunks_exact(4)) {
                *value = f32::from_le_bytes(four.try_into().expect("4"));
            }
            values
        })
        .collect();
    Ok((start, frames))
}

/// `at_us` moved by a fixed pseudo-random amount in `[-jitter_us,
/// jitter_us]`, the same for the same frame index on every run.
pub fn jittered(at_us: u64, index: u64, jitter_us: u64) -> u64 {
    if jitter_us == 0 {
        return at_us;
    }
    // SplitMix64 of the frame's index.
    let mut z = index.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    let span = 2 * jitter_us + 1;
    (at_us + z % span).saturating_sub(jitter_us)
}

/// How the frames reach the read: as the lamp's camera gives them.
#[derive(Clone, Copy, Debug)]
pub struct Arrival {
    /// libjpeg-turbo's grey of the faces' region (`false`: zune-jpeg's whole
    /// frame).
    pub region: bool,
    /// With `region`, each frame cut to its faces' rows at its restart
    /// markers first (`LAMP_EYES_ASD_ROWS`, `--rows on` or `tight`).
    pub rows: super::Rows,
    /// Of each 25 frames, how many arrive, evenly spread (`--arrive-fps`).
    pub arrive_fps: u64,
    /// Each frame's timestamp moved up to this either way (`--jitter-us`).
    pub jitter_us: u64,
}

impl Default for Arrival {
    fn default() -> Self {
        Self {
            region: true,
            rows: super::Rows::Off,
            arrive_fps: 25,
            jitter_us: 0,
        }
    }
}

/// What a replay did.
#[derive(Debug, Default)]
pub struct Summary {
    pub frames: u64,
    /// Frames left out as never arrived (`--arrive-fps`).
    pub dropped: u64,
    pub seconds: u64,
    pub yes: u64,
    pub counts: Counts,
    pub decode_crop_us: u64,
    /// Frames with a face decoded (`decode_crop_us` is theirs).
    pub decoded: u64,
    /// Of them, decoded from their faces' rows alone (`--rows`).
    pub by_rows: u64,
    pub encoders_us: u64,
}

/// Runs the recording in `dir` with `encoders` and `head`, writing
/// `scores.jsonl` in `out`.
pub fn replay<E: Encoders>(
    dir: &Path,
    out: &Path,
    head: Head,
    encoders: E,
    smoothing: Smoothing,
    arrival: Arrival,
) -> Result<Summary, String> {
    let Arrival {
        region,
        rows,
        arrive_fps,
        jitter_us,
    } = arrival;
    let mut cut = Vec::new();
    let (mfcc_start, mfcc) = read_mfcc(&dir.join("mfcc.f32"))?;
    let faces = BufReader::new(
        fs::File::open(dir.join("faces.jsonl")).map_err(|error| format!("faces.jsonl: {error}"))?,
    );
    let mut faces = faces.lines();
    let mut frames = BufReader::new(
        fs::File::open(dir.join("frames.bin")).map_err(|error| format!("frames.bin: {error}"))?,
    );
    fs::create_dir_all(out).map_err(|error| format!("{}: {error}", out.display()))?;
    let mut written = BufWriter::new(
        fs::File::create(out.join("scores.jsonl"))
            .map_err(|error| format!("scores.jsonl: {error}"))?,
    );
    let counts = Arc::new(Mutex::new(Counts::default()));
    let mut reader = Reader::new(
        head,
        encoders,
        Arc::new(Verdicts::default()),
        counts.clone(),
    )
    .with_smoothing(smoothing);
    let mut sound = Sound::default();
    let mut fed = 0usize;
    let mut summary = Summary::default();
    let mut last_at = 0u64;
    loop {
        let mut head_bytes = [0u8; 12];
        match frames.read_exact(&mut head_bytes) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(error) => return Err(format!("frames.bin: {error}")),
        }
        let at_us = u64::from_le_bytes(head_bytes[..8].try_into().expect("8"));
        let length = u32::from_le_bytes(head_bytes[8..].try_into().expect("4")) as usize;
        let mut jpeg = vec![0u8; length];
        frames
            .read_exact(&mut jpeg)
            .map_err(|error| format!("frames.bin: {error}"))?;
        let line = faces
            .next()
            .ok_or_else(|| "faces.jsonl ends before frames.bin".to_owned())?
            .map_err(|error| format!("faces.jsonl: {error}"))?;
        let line: FacesLine =
            serde_json::from_str(&line).map_err(|error| format!("faces.jsonl: {error}"))?;
        if line.at_us != at_us {
            return Err(format!(
                "faces.jsonl's {} against frames.bin's {at_us}",
                line.at_us
            ));
        }
        if at_us.saturating_sub(last_at) > super::RING_US {
            reader.line_over();
        }
        last_at = at_us;
        // The voice's MFCCs as they would have come: in blocks of 10, up to
        // the frame's time.
        while fed < mfcc.len() && mfcc_start + fed as u64 * super::MFCC_FRAME_US <= at_us {
            let end = (fed + 10).min(mfcc.len());
            sound.push(&MfccRecord {
                at_us: mfcc_start + fed as u64 * super::MFCC_FRAME_US,
                line: 0,
                frames: mfcc[fed..end].to_vec(),
            });
            fed = end;
        }
        let near: Vec<(u32, FaceBox)> = line
            .faces
            .iter()
            .map(|face| {
                (
                    face[0] as u32,
                    FaceBox {
                        x1: face[1] as f32,
                        y1: face[2] as f32,
                        x2: face[3] as f32,
                        y2: face[4] as f32,
                    },
                )
            })
            .collect();
        summary.frames += 1;
        // Frames the camera makes but the eyes never get: of 25 a second,
        // `arrive_fps` arrive, evenly spread.
        let index = summary.frames - 1;
        if arrive_fps < 25 && (index * arrive_fps) / 25 == ((index + 1) * arrive_fps) / 25 {
            summary.dropped += 1;
            continue;
        }
        if near.is_empty() {
            continue;
        }
        let began = std::time::Instant::now();
        // As the lamp: the boxes as shares of the frame, scaled by the size
        // it decodes at.
        let (fw, fh) = super::jpeg_size(&jpeg).ok_or_else(|| "a frame with no size".to_owned())?;
        let shares: Vec<(u32, FaceBox)> = near
            .iter()
            .map(|(id, b)| {
                (
                    *id,
                    FaceBox {
                        x1: b.x1 / fw as f32,
                        y1: b.y1 / fh as f32,
                        x2: b.x2 / fw as f32,
                        y2: b.y2 / fh as f32,
                    },
                )
            })
            .collect();
        let decoded = if region && rows != super::Rows::Off {
            let tight = rows == super::Rows::Tight;
            let (decoded, whole) = decode_rows_for_faces(&jpeg, &shares, tight, &mut cut);
            summary.by_rows += u64::from(whole.is_none());
            decoded.ok_or_else(|| "a frame not decoded".to_owned())?
        } else if region {
            decode_for_faces(&jpeg, &shares).ok_or_else(|| "a frame not decoded".to_owned())?
        } else {
            let (width, height, bytes) = decode_grey(&jpeg)?;
            Decoded {
                origin: (0, 0),
                frame: (width, height),
                width,
                height,
                bytes,
            }
        };
        let picture = Grey {
            width: decoded.width,
            height: decoded.height,
            bytes: &decoded.bytes,
        };
        summary.decode_crop_us += began.elapsed().as_micros() as u64;
        summary.decoded += 1;
        let began = std::time::Instant::now();
        let near = super::to_pixels(&shares, decoded.frame.0, decoded.frame.1);
        // A camera's timestamps are not exactly 40 ms apart: each frame's
        // moved by up to `jitter_us` either way (`--jitter-us`).
        let stamped = jittered(at_us, index, jitter_us);
        for (id, verdict, scores) in reader.frame(
            stamped,
            &picture,
            decoded.origin,
            decoded.frame,
            &near,
            line.look != 0,
            &sound,
        ) {
            summary.seconds += 1;
            summary.yes += u64::from(verdict.yes);
            writeln!(
                written,
                "{}",
                serde_json::json!({"face": id, "end_us": verdict.at_us, "scores": scores, "yes": verdict.yes})
            )
            .map_err(|error| format!("scores.jsonl: {error}"))?;
        }
        summary.encoders_us += began.elapsed().as_micros() as u64;
    }
    written
        .flush()
        .map_err(|error| format!("scores.jsonl: {error}"))?;
    summary.counts = counts.lock().expect("counts").clone();
    Ok(summary)
}

/// `lamp-eyes-replay --asd DIR --visual ONNX --audio ONNX --head BIN [--out DIR]`.
pub fn main(args: &[String]) -> Result<(), String> {
    let mut rest = args.iter();
    let (mut dir, mut visual, mut audio, mut head, mut out) = (None, None, None, None, None);
    let mut smoothing = Smoothing::default();
    // As the lamp: libjpeg-turbo's grey of the faces' region; all 25 a
    // second arrive, exactly 40 ms apart, unless told otherwise.
    let mut arrival = Arrival::default();
    let number = |flag: &str, value: &str| {
        value
            .parse::<u64>()
            .map_err(|_| format!("{flag} takes a whole number, not {value}"))
    };
    while let Some(flag) = rest.next() {
        let value = rest.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--asd" => dir = Some(value.clone()),
            "--visual" => visual = Some(value.clone()),
            "--audio" => audio = Some(value.clone()),
            "--head" => head = Some(value.clone()),
            "--out" => out = Some(value.clone()),
            "--lookahead" => smoothing.lookahead = number(flag, value)? as usize,
            "--interpolate" => {
                smoothing.interpolate = match value.as_str() {
                    "on" => true,
                    "off" => false,
                    other => return Err(format!("--interpolate takes on or off, not {other}")),
                }
            }
            "--hop-ms" => smoothing.hop_us = number(flag, value)? * 1000,
            "--every" => smoothing.every = number(flag, value)?.max(1) as usize,
            "--arrive-fps" => arrival.arrive_fps = number(flag, value)?.clamp(1, 25),
            "--jitter-us" => arrival.jitter_us = number(flag, value)?.min(super::FRAME_US / 2),
            "--rows" => {
                arrival.rows = match value.as_str() {
                    "off" => super::Rows::Off,
                    other => match super::rows_for(Some(other)) {
                        super::Rows::Off => {
                            return Err(format!("--rows takes on, tight or off, not {other}"));
                        }
                        rows => rows,
                    },
                }
            }
            "--region" => {
                arrival.region = match value.as_str() {
                    "on" => true,
                    "off" => false,
                    other => return Err(format!("--region takes on or off, not {other}")),
                }
            }
            other => return Err(format!("{other} is not known")),
        }
    }
    // The cut is of the region libjpeg-turbo decodes: whole frames have none.
    if !arrival.region && arrival.rows != super::Rows::Off {
        return Err("--rows needs the faces' region: not with --region off".to_owned());
    }
    let need = |value: Option<String>, flag: &str| value.ok_or_else(|| format!("{flag} is needed"));
    let dir = need(dir, "--asd")?;
    let encoders = Tract::load(
        Path::new(&need(visual, "--visual")?),
        Path::new(&need(audio, "--audio")?),
    )?;
    let head = Head::load(Path::new(&need(head, "--head")?))?;
    let out = out.unwrap_or_else(|| format!("{dir}/asd-replay"));
    let summary = replay(
        Path::new(&dir),
        Path::new(&out),
        head,
        encoders,
        smoothing,
        arrival,
    )?;
    let per = |us: u64, n: u64| {
        if n > 0 {
            us as f64 / n as f64 / 1000.0
        } else {
            0.0
        }
    };
    println!(
        "{} frames ({} never arrived), {} seconds read ({} yes); decode and crop {:.2} ms a frame ({:.2} ms each of the {} with a face, {} by their faces' rows), the encoders and head {:.1} ms a second read; fell back: no sound {}, too few frames {}, failed {}",
        summary.frames,
        summary.dropped,
        summary.seconds,
        summary.yes,
        per(summary.decode_crop_us, summary.frames),
        per(summary.decode_crop_us, summary.decoded),
        summary.decoded,
        summary.by_rows,
        per(summary.encoders_us, summary.seconds),
        summary.counts.no_sound,
        summary.counts.few_frames,
        summary.counts.npu_failed,
    );
    Ok(())
}
