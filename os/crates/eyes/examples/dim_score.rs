//! The eyes' own face path on frames given one after another, for the dim
//! light measure (the Vision goal "95% of the time it sees you in dim
//! light"): each JPEG is made the detector's picture as a look makes it
//! (`Picture::from_jpeg_full`: decoded, nearest-sampled to 320 across), run
//! through the pinned YuNet under tract (the CPU's detector; the NPU runs the
//! same network, int16 inside) and decoded by `faces::decode`, here at a
//! lower bar so that the scores under the eyes' 0.6 are seen too.
//!
//! Each variant names a change to the picture before the detector, for the
//! first lever's offline measure:
//!
//! - `base`: the look as it is;
//! - `gain`: when the picture's mean is under 70, every value multiplied to
//!   bring it to 110 (at most 8 times), clipped at 255;
//! - `gamma`: when under 70, a power curve that takes the mean to 110;
//! - `box`: the picture made from the frame by area means (each picture
//!   pixel the mean of the frame's pixels it covers) instead of one sample;
//! - `boxgain`: `box`, then `gain`;
//! - `gainp`: as `gain`, but never so much that the picture's 99th
//!   percentile goes past 240: a face lit by a screen in a dark room keeps
//!   its shades;
//! - `lifted`: the eyes' own lifted picture (`pai_eyes::dark`, as
//!   shipped): in a dark picture, the faces of the picture lifted that the
//!   eyes count (at the bar of 0.6, at least `LIFTED_LEAST_TALL` tall); in
//!   normal light, `base`'s. Which picture a look is made from is the eyes'
//!   order between looks (`dark::Lift`), which the caller plays over a run
//!   of frames; `mean` is the picture's luma, and `ms_pre` the luma and the
//!   lift.
//!
//! - `dark`: the lifted look as `lifted` makes it, with the dark model
//!   (`DIM_DARK_MODEL`, the YuNet graph with weights tuned for lifted dark
//!   pictures) in place of the pinned one.
//!
//! `base` must come first: a variant that leaves the picture as it is
//! (`gain` and `gamma` on a picture that is not dark) is given base's faces.
//!
//! Input on stdin: frames one after another, each its length (4 bytes,
//! big-endian) and its JPEG. Output: one JSON line a frame and variant,
//! `{"i","v","mean","faces":[[score,x,y,w,h],..],"ms_pre","ms_net"}`, the
//! boxes as shares of the filled picture, scores 0.3 and over.
//!
//! `[DIM_DARK_MODEL=dark.onnx] cargo run --release -p pai-eyes --example dim_score MODEL VARIANT,..`
//! Numbers only: no picture is written anywhere.
use pai_eyes::{
    faces::{self, MODEL_BYTES},
    picture::{HEIGHT, Picture, WIDTH},
};
use std::{
    io::{BufWriter, Read, Write},
    time::Instant,
};
use tract_onnx::prelude::*;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const LEAST: f32 = 0.3;
const DARK_UNDER: f32 = 70.0;
const LIFT_TO: f32 = 110.0;
const MOST_GAIN: f32 = 8.0;

/// The mean of the filled part of the picture, over its three planes.
fn mean(picture: &Picture) -> f32 {
    let (w, h) = picture.filled;
    let plane = WIDTH * HEIGHT;
    let mut sum = 0.0f64;
    for p in 0..3 {
        for y in 0..h {
            let row = &picture.planes[p * plane + y * WIDTH..p * plane + y * WIDTH + w];
            sum += row.iter().map(|v| f64::from(*v)).sum::<f64>();
        }
    }
    (sum / (3 * w * h) as f64) as f32
}

fn gain(picture: &mut Picture, m: f32) {
    if m >= DARK_UNDER || m <= 0.0 {
        return;
    }
    let g = (LIFT_TO / m).min(MOST_GAIN);
    for v in &mut picture.planes {
        *v = (*v * g).min(255.0);
    }
}

/// As [`gain`], the gain held so the filled picture's 99th percentile
/// stays at or under 240.
fn gain_capped(picture: &mut Picture, m: f32) {
    if m >= DARK_UNDER || m <= 0.0 {
        return;
    }
    let (w, h) = picture.filled;
    let plane = WIDTH * HEIGHT;
    let mut counts = [0u32; 256];
    for p in 0..3 {
        for y in 0..h {
            for v in &picture.planes[p * plane + y * WIDTH..p * plane + y * WIDTH + w] {
                counts[(*v as usize).min(255)] += 1;
            }
        }
    }
    let want = (0.99 * (3 * w * h) as f32) as u32;
    let mut seen = 0;
    let mut top = 255.0f32;
    for (v, c) in counts.iter().enumerate() {
        seen += c;
        if seen > want {
            top = (v as f32).max(1.0);
            break;
        }
    }
    let g = (LIFT_TO / m).min(MOST_GAIN).min(240.0 / top).max(1.0);
    for v in &mut picture.planes {
        *v = (*v * g).min(255.0);
    }
}

fn gamma(picture: &mut Picture, m: f32) {
    if m >= DARK_UNDER || m <= 1.0 {
        return;
    }
    let power = (LIFT_TO / 255.0).ln() / (m / 255.0).ln();
    let table: Vec<f32> = (0..256)
        .map(|v| 255.0 * (v as f32 / 255.0).powf(power))
        .collect();
    for v in &mut picture.planes {
        *v = table[(*v as usize).min(255)];
    }
}

/// The picture by area means of the frame, in the same layout.
fn boxed(rgb: &[u8], width: usize, height: usize, filled: (usize, usize)) -> Picture {
    let mut planes = vec![0.0f32; 3 * WIDTH * HEIGHT];
    let plane = WIDTH * HEIGHT;
    for y in 0..filled.1 {
        let y0 = y * height / filled.1;
        let y1 = ((y + 1) * height / filled.1).max(y0 + 1);
        for x in 0..filled.0 {
            let x0 = x * width / filled.0;
            let x1 = ((x + 1) * width / filled.0).max(x0 + 1);
            let mut sum = [0u32; 3];
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let at = (yy * width + xx) * 3;
                    sum[0] += u32::from(rgb[at]);
                    sum[1] += u32::from(rgb[at + 1]);
                    sum[2] += u32::from(rgb[at + 2]);
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as f32;
            for p in 0..3 {
                planes[p * plane + y * WIDTH + x] = sum[2 - p] as f32 / n;
            }
        }
    }
    Picture { planes, filled }
}

fn find(plan: &std::sync::Arc<TypedRunnableModel>, picture: &Picture) -> Result<Vec<faces::Face>> {
    let tensor = Tensor::from_shape(&[1, 3, HEIGHT, WIDTH], &picture.planes)?;
    let outputs = plan.run(tvec!(tensor.into()))?;
    let mut plain = Vec::with_capacity(outputs.len());
    for output in outputs.iter() {
        plain.push(
            output
                .to_plain_array_view::<f32>()?
                .iter()
                .copied()
                .collect::<Vec<f32>>(),
        );
    }
    Ok(faces::decode(&plain, LEAST)?)
}

fn load_plan(bytes: &[u8]) -> Result<std::sync::Arc<TypedRunnableModel>> {
    Ok(tract_onnx::onnx()
        .with_ignore_value_info(true)
        .with_ignore_output_shapes(true)
        .model_for_read(&mut &bytes[..])?
        .with_input_fact(0, f32::fact([1, 3, HEIGHT, WIDTH]).into())?
        .into_optimized()?
        .into_runnable()?)
}

/// Faces as `[score,x,y,w,h]`, the box in shares of the filled picture.
fn boxes_of(found: &[faces::Face], filled: (usize, usize)) -> String {
    let (fw, fh) = (filled.0 as f32, filled.1 as f32);
    found
        .iter()
        .map(|f| {
            format!(
                "[{:.4},{:.4},{:.4},{:.4},{:.4}]",
                f.score,
                f.x / fw,
                f.y / fh,
                f.width / fw,
                f.height / fh
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, model, variants] = args.as_slice() else {
        return Err("usage: dim_score MODEL VARIANT[,VARIANT..]".into());
    };
    let variants: Vec<&str> = variants.split(',').collect();
    let bytes = std::fs::read(model)?;
    if bytes.len() as u64 != MODEL_BYTES {
        return Err("not the pinned model".into());
    }
    let plan = load_plan(&bytes)?;
    let dark_plan = match std::env::var_os("DIM_DARK_MODEL") {
        Some(path) => Some(load_plan(&std::fs::read(path)?)?),
        None => None,
    };
    let mut input = std::io::stdin().lock();
    let mut out = BufWriter::new(std::io::stdout().lock());
    let mut index = 0u64;
    loop {
        let mut length = [0u8; 4];
        if input.read_exact(&mut length).is_err() {
            break;
        }
        let mut jpeg = vec![0u8; u32::from_be_bytes(length) as usize];
        input.read_exact(&mut jpeg)?;
        let started = Instant::now();
        let (base, frame) = match Picture::from_jpeg_full(&jpeg) {
            Ok(both) => both,
            Err(why) => {
                writeln!(out, "{{\"i\":{index},\"error\":{:?}}}", why)?;
                index += 1;
                continue;
            }
        };
        let decoded = started.elapsed();
        let base_mean = mean(&base);
        let mut base_faces: Option<String> = None;
        for variant in &variants {
            if matches!(*variant, "lifted" | "dark") {
                let started = Instant::now();
                let light = pai_eyes::dark::luma(&base);
                let lifted = pai_eyes::dark::lifted(&base, light);
                let pre = started.elapsed();
                // The dark detector's faces count from its own bar, as the
                // eyes count them (`npu::DARK_LEAST_SCORE`).
                let (net_plan, bar) = if variant.starts_with("dark") {
                    (
                        dark_plan.as_ref().ok_or("DIM_DARK_MODEL is not set")?,
                        pai_eyes::npu::DARK_LEAST_SCORE,
                    )
                } else {
                    (&plan, faces::LEAST_SCORE)
                };
                let (faces_json, net) = match lifted {
                    Some(lifted) => {
                        let run = Instant::now();
                        let found = pai_eyes::dark::lifted_faces(
                            find(net_plan, &lifted)?
                                .into_iter()
                                .filter(|face| face.score >= bar)
                                .collect(),
                            lifted.filled,
                        );
                        (boxes_of(&found, lifted.filled), run.elapsed())
                    }
                    None => (
                        base_faces.clone().unwrap_or_default(),
                        std::time::Duration::ZERO,
                    ),
                };
                writeln!(
                    out,
                    "{{\"i\":{index},\"v\":\"lifted\",\"mean\":{light:.2},\"faces\":[{faces_json}],\"ms_pre\":{:.4},\"ms_net\":{:.3}}}",
                    pre.as_secs_f64() * 1e3,
                    net.as_secs_f64() * 1e3
                )?;
                continue;
            }
            let started = Instant::now();
            let mut picture = if variant.starts_with("box") {
                boxed(&frame.rgb, frame.width, frame.height, base.filled)
            } else {
                base.clone()
            };
            let m = if variant.starts_with("box") {
                mean(&picture)
            } else {
                base_mean
            };
            let changed = match *variant {
                "gain" | "boxgain" => {
                    gain(&mut picture, m);
                    m < DARK_UNDER || variant.starts_with("box")
                }
                "gamma" => {
                    gamma(&mut picture, m);
                    m < DARK_UNDER
                }
                "gainp" => {
                    gain_capped(&mut picture, m);
                    m < DARK_UNDER
                }
                "box" => true,
                _ => false,
            };
            let mut pre = started.elapsed();
            if *variant == "base" {
                pre += decoded;
            }
            let (faces_json, net) = match (&base_faces, changed) {
                (Some(same), false) => (same.clone(), std::time::Duration::ZERO),
                _ => {
                    let run = Instant::now();
                    let found = find(&plan, &picture)?;
                    let net = run.elapsed();
                    (boxes_of(&found, picture.filled), net)
                }
            };
            if *variant == "base" {
                base_faces = Some(faces_json.clone());
            }
            writeln!(
                out,
                "{{\"i\":{index},\"v\":\"{variant}\",\"mean\":{m:.2},\"faces\":[{faces_json}],\"ms_pre\":{:.3},\"ms_net\":{:.3}}}",
                pre.as_secs_f64() * 1e3,
                net.as_secs_f64() * 1e3
            )?;
        }
        out.flush()?;
        index += 1;
    }
    Ok(())
}
