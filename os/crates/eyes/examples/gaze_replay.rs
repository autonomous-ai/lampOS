//! The eyes' gaze reader over a recording made with `lamp-eyes --record on`
//! (#10529): each look's frame through the detector, the largest face's
//! mesh on the frame's own crop (`mesh::crop_full`), `gaze::features`,
//! `gaze::patch` and the ETH-XGaze model (its float ONNX here, where the lamp
//! runs its uint8 .nb, within 0.71 degrees of it), then `gaze::HeadIris`,
//! `gaze::Fused` and each one's `gaze::Votes`, as the look loop and the bus
//! do. One line of numbers per look; no picture is written. A tool for the
//! laptop; nothing deploys it.
//!
//!     cargo run --release -p pai-eyes --example gaze_replay -- \
//!         --recording DIR --models DIR --gaze-model ONNX --out JSONL [--threads N]
//!
//! `--models` holds `face_detection_yunet_2023mar.onnx` and
//! `face_mesh_v2.onnx`; `--gaze-model` is the ETH-XGaze ResNet-18 ONNX
//! (`[1, 3, 224, 224]` in, ImageNet's mean and deviation, `[1, 2]` out).
use pai_eyes::{
    faces::Detector,
    gaze::{self, Reader},
    mesh::{self, Mesh},
    picture::Picture,
};
use std::{
    collections::BTreeMap,
    io::{BufRead, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tract_onnx::prelude::*;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

struct Read {
    at_us: u64,
    at_unix_ms: u64,
    eyes_px: Option<f32>,
    head_iris: Option<f32>,
    fused: Option<f32>,
}

fn eth(model: &Arc<TypedRunnableModel>, patch: &[u8]) -> Result<[f32; 2]> {
    let (mean, deviation) = ([0.485f32, 0.456, 0.406], [0.229f32, 0.224, 0.225]);
    let side = gaze::PATCH_SIDE;
    let mut input = vec![0f32; 3 * side * side];
    for at in 0..side * side {
        for colour in 0..3 {
            input[colour * side * side + at] =
                (f32::from(patch[at * 3 + colour]) / 255.0 - mean[colour]) / deviation[colour];
        }
    }
    let input = Tensor::from_shape(&[1, 3, side, side], &input)?;
    let output = model.run(tvec!(input.into()))?;
    let values = output[0].to_plain_array_view::<f32>()?;
    let values: Vec<f32> = values.iter().copied().collect();
    Ok([values[0], values[1]])
}

fn one(
    detector: &Detector,
    mesh: &mut Mesh,
    model: &Arc<TypedRunnableModel>,
    jpeg: &Path,
) -> Result<(Option<f32>, Option<f32>, Option<f32>)> {
    // A frame the camera sent broken is a look with no face, as on the lamp.
    let Ok((picture, frame)) = Picture::from_jpeg_full(&std::fs::read(jpeg)?) else {
        return Ok((None, None, None));
    };
    let faces = detector.find(&picture)?;
    let heights: Vec<f32> = faces.iter().map(|face| face.height).collect();
    let Some(index) = mesh::largest_face(&heights) else {
        return Ok((None, None, None));
    };
    let face = &faces[index];
    let eyes = pai_eyes::npu::eye_distance(face);
    if eyes < pai_eyes::npu::MESH_LEAST_EYES_PX {
        return Ok((Some(eyes), None, None));
    }
    let Some(input) = mesh::crop_full(&frame, face) else {
        return Ok((Some(eyes), None, None));
    };
    let landmarks = mesh.landmarks_of(input)?;
    let Some(features) = gaze::features(&landmarks) else {
        return Ok((Some(eyes), None, None));
    };
    let angles = match gaze::patch(&frame, face, features.head_yaw) {
        Some(patch) => Some(eth(model, &patch)?),
        None => None,
    };
    let look = |model| gaze::Look {
        landmarks: &landmarks,
        face,
        frame: &frame,
        model,
    };
    let head_iris = gaze::HeadIris.read(&look(None)).map(|r| r.angle_deg());
    let fused = gaze::Fused.read(&look(angles)).map(|r| r.angle_deg());
    Ok((Some(eyes), head_iris, fused))
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| {
        args.iter()
            .position(|arg| arg == name)
            .and_then(|at| args.get(at + 1))
            .cloned()
    };
    let (Some(recording), Some(models), Some(gaze_model), Some(out)) = (
        value("--recording"),
        value("--models"),
        value("--gaze-model"),
        value("--out"),
    ) else {
        return Err("usage: gaze_replay --recording DIR --models DIR --gaze-model ONNX --out JSONL [--threads N]".into());
    };
    let threads: usize = value("--threads").map_or(Ok(6), |n| n.parse())?;
    let recording = PathBuf::from(recording);
    let mut looks = Vec::new();
    for line in std::io::BufReader::new(std::fs::File::open(recording.join("looks.jsonl"))?).lines()
    {
        let line: serde_json::Value = serde_json::from_str(&line?)?;
        let (Some(at_us), Some(at_unix_ms), Some(frame)) = (
            line["at_us"].as_u64(),
            line["at_unix_ms"].as_u64(),
            line["frame"].as_str(),
        ) else {
            continue;
        };
        looks.push((at_us, at_unix_ms, recording.join("frames").join(frame)));
    }
    let jobs = Arc::new(Mutex::new(
        looks.into_iter().enumerate().collect::<Vec<_>>(),
    ));
    let reads = Arc::new(Mutex::new(BTreeMap::new()));
    let (models, gaze_model) = (PathBuf::from(models), PathBuf::from(gaze_model));
    let mut handles = Vec::new();
    for _ in 0..threads {
        let (jobs, reads, models, gaze_model) = (
            jobs.clone(),
            reads.clone(),
            models.clone(),
            gaze_model.clone(),
        );
        handles.push(std::thread::spawn(move || -> Result<()> {
            let detector = Detector::load(&models.join(pai_eyes::faces::MODEL_FILE))?;
            let mut mesh = Mesh::load(&models.join(mesh::MODEL_FILE))?;
            let model = tract_onnx::onnx()
                .model_for_path(&gaze_model)?
                .with_input_fact(
                    0,
                    f32::fact([1, 3, gaze::PATCH_SIDE, gaze::PATCH_SIDE]).into(),
                )?
                .into_optimized()?
                .into_runnable()?;
            loop {
                let Some((index, (at_us, at_unix_ms, jpeg))) =
                    jobs.lock().map_err(|_| "poisoned")?.pop()
                else {
                    return Ok(());
                };
                let (eyes_px, head_iris, fused) = one(&detector, &mut mesh, &model, &jpeg)?;
                reads.lock().map_err(|_| "poisoned")?.insert(
                    index,
                    Read {
                        at_us,
                        at_unix_ms,
                        eyes_px,
                        head_iris,
                        fused,
                    },
                );
            }
        }));
    }
    for handle in handles {
        handle.join().map_err(|_| "a worker panicked")??;
    }
    // The votes, in the looks' order, as the bus keeps them: one face, its
    // vote begun again when no face was seen, and each look's gaze voted
    // from the next look on (the eyes read it on the gaze's thread).
    let (mut votes_head, mut votes_fused) = (gaze::Votes::default(), gaze::Votes::default());
    let mut out = std::io::BufWriter::new(std::fs::File::create(out)?);
    let reads = reads.lock().map_err(|_| "poisoned")?;
    let mut pending: (Option<gaze::Read>, Option<gaze::Read>) = (None, None);
    for read in reads.values() {
        if let Some(head) = pending.0.take() {
            votes_head.saw(&head);
        }
        if let Some(fused) = pending.1.take() {
            votes_fused.saw(&fused);
        }
        if read.eyes_px.is_none() {
            votes_head.keep_only(&[], read.at_us);
            votes_fused.keep_only(&[], read.at_us);
        } else {
            votes_head.keep_only(&[1], read.at_us);
            votes_fused.keep_only(&[1], read.at_us);
        }
        let of = |angle: Option<f32>| {
            angle.map(|angle_deg| gaze::Read {
                id: 1,
                at_us: read.at_us,
                angle_deg,
            })
        };
        pending = (of(read.head_iris), of(read.fused));
        let line = serde_json::json!({
            "at_unix_ms": read.at_unix_ms,
            "eyes_px": read.eyes_px,
            "head_iris_deg": read.head_iris,
            "fused_deg": read.fused,
            "looking_head_iris": read.eyes_px.and(votes_head.looking(1, read.at_us)),
            "looking_fused": read.eyes_px.and(votes_fused.looking(1, read.at_us)),
        });
        writeln!(out, "{line}")?;
    }
    out.flush()?;
    Ok(())
}
