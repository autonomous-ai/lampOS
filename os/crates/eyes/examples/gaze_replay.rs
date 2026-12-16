//! The eyes' gaze reader over a recording of looks (#10529): each look's
//! frame through the detector, the largest face's mesh on the frame's own
//! crop (`mesh::crop_full`), `gaze::features`, then `gaze::HeadIris` and,
//! with `--gaze-model`, `gaze::patch` and the ETH-XGaze model (its float
//! ONNX here, where the lamp runs its uint8 .nb, within 0.71 degrees of it)
//! through `gaze::Fused` and `gaze::Blend` (the eyes' reader), and each
//! one's `gaze::Votes`, as the look loop and the bus do. One line of
//! numbers per look: the face's size and box, the mesh's six features, each
//! reader's angle and vote; never a point of the mesh, and no picture is
//! written. A tool for the laptop and the lamp kits (built for aarch64, run
//! on a lamp over frames taken from `camera/image`, which the kit deletes
//! after); nothing deploys it.
//!
//!     cargo run --release -p pai-eyes --example gaze_replay -- \
//!         --recording DIR --models DIR [--gaze-model ONNX] --out JSONL [--threads N]
//!
//! `--recording` holds `looks.jsonl` (one look a line: `frame`, `at_us`,
//! `at_unix_ms`) and `frames/`. `--models` holds
//! `face_detection_yunet_2023mar.onnx` and `face_mesh_v2.onnx`;
//! `--gaze-model` is the ETH-XGaze ResNet-18 ONNX (`[1, 3, 224, 224]` in,
//! ImageNet's mean and deviation, `[1, 2]` out).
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
    look: Looked,
}

/// What one look's frame gave: the largest face's eye distance, box and
/// score in the picture, the mesh's features, and each reader's angle.
#[derive(Default)]
struct Looked {
    eyes_px: Option<f32>,
    face: Option<[f32; 5]>,
    features: Option<gaze::Features>,
    head_iris: Option<f32>,
    fused: Option<f32>,
    blend: Option<f32>,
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
    model: Option<&Arc<TypedRunnableModel>>,
    jpeg: &Path,
) -> Result<Looked> {
    // A frame the camera sent broken is a look with no face, as on the lamp.
    let Ok((picture, frame)) = Picture::from_jpeg_full(&std::fs::read(jpeg)?) else {
        return Ok(Looked::default());
    };
    let faces = detector.find(&picture)?;
    let heights: Vec<f32> = faces.iter().map(|face| face.height).collect();
    let Some(index) = mesh::largest_face(&heights) else {
        return Ok(Looked::default());
    };
    let face = &faces[index];
    let eyes = pai_eyes::npu::eye_distance(face);
    let mut looked = Looked {
        eyes_px: Some(eyes),
        face: Some([face.x, face.y, face.width, face.height, face.score]),
        ..Looked::default()
    };
    if eyes < pai_eyes::npu::MESH_LEAST_EYES_PX {
        return Ok(looked);
    }
    let Some(input) = mesh::crop_full(&frame, face) else {
        return Ok(looked);
    };
    let landmarks = mesh.landmarks_of(input)?;
    let Some(features) = gaze::features(&landmarks) else {
        return Ok(looked);
    };
    looked.features = Some(features);
    // The patch is cut only when the model is there to read it.
    let angles = match model {
        Some(model) => gaze::patch(&frame, face, features.head_yaw)
            .map(|patch| eth(model, &patch))
            .transpose()?,
        None => None,
    };
    let look = |model| gaze::Look {
        landmarks: &landmarks,
        face,
        frame: &frame,
        model,
    };
    looked.head_iris = gaze::HeadIris.read(&look(None)).map(|r| r.angle_deg());
    looked.fused = angles
        .and_then(|angles| gaze::Fused.read(&look(Some(angles))))
        .map(|r| r.angle_deg());
    looked.blend = gaze::Blend.read(&look(angles)).map(|r| r.angle_deg());
    Ok(looked)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| {
        args.iter()
            .position(|arg| arg == name)
            .and_then(|at| args.get(at + 1))
            .cloned()
    };
    let (Some(recording), Some(models), Some(out)) =
        (value("--recording"), value("--models"), value("--out"))
    else {
        return Err("usage: gaze_replay --recording DIR --models DIR [--gaze-model ONNX] --out JSONL [--threads N]".into());
    };
    let gaze_model = value("--gaze-model").map(PathBuf::from);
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
    let models = PathBuf::from(models);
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
            let model = match &gaze_model {
                Some(path) => Some(
                    tract_onnx::onnx()
                        .model_for_path(path)?
                        .with_input_fact(
                            0,
                            f32::fact([1, 3, gaze::PATCH_SIDE, gaze::PATCH_SIDE]).into(),
                        )?
                        .into_optimized()?
                        .into_runnable()?,
                ),
                None => None,
            };
            loop {
                let Some((index, (at_us, at_unix_ms, jpeg))) =
                    jobs.lock().map_err(|_| "poisoned")?.pop()
                else {
                    return Ok(());
                };
                let look = one(&detector, &mut mesh, model.as_ref(), &jpeg)?;
                reads.lock().map_err(|_| "poisoned")?.insert(
                    index,
                    Read {
                        at_us,
                        at_unix_ms,
                        look,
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
    let (mut votes_head, mut votes_fused, mut votes_blend) = (
        gaze::Votes::default(),
        gaze::Votes::default(),
        gaze::Votes::default(),
    );
    let mut out = std::io::BufWriter::new(std::fs::File::create(out)?);
    let reads = reads.lock().map_err(|_| "poisoned")?;
    let mut pending: (Option<gaze::Read>, Option<gaze::Read>, Option<gaze::Read>) =
        (None, None, None);
    for read in reads.values() {
        if let Some(head) = pending.0.take() {
            votes_head.saw(&head);
        }
        if let Some(fused) = pending.1.take() {
            votes_fused.saw(&fused);
        }
        if let Some(blend) = pending.2.take() {
            votes_blend.saw(&blend);
        }
        let look = &read.look;
        if look.eyes_px.is_none() {
            votes_head.keep_only(&[], read.at_us);
            votes_fused.keep_only(&[], read.at_us);
            votes_blend.keep_only(&[], read.at_us);
        } else {
            votes_head.keep_only(&[1], read.at_us);
            votes_fused.keep_only(&[1], read.at_us);
            votes_blend.keep_only(&[1], read.at_us);
        }
        let of = |angle: Option<f32>| {
            angle.map(|angle_deg| gaze::Read {
                id: 1,
                at_us: read.at_us,
                angle_deg,
            })
        };
        pending = (of(look.head_iris), of(look.fused), of(look.blend));
        let round = |v: f32| (f64::from(v) * 1e4).round() / 1e4;
        let line = serde_json::json!({
            "at_unix_ms": read.at_unix_ms,
            "eyes_px": look.eyes_px.map(round),
            "face": look.face.map(|f| f.map(round)),
            "features": look.features.map(|x| serde_json::json!({
                "head_yaw": round(x.head_yaw),
                "head_pitch": round(x.head_pitch),
                "iris_x": round(x.iris_x),
                "iris_y": round(x.iris_y),
                "open": round(x.open),
                "iris_yc": round(x.iris_yc),
            })),
            "head_iris_deg": look.head_iris.map(round),
            "fused_deg": look.fused.map(round),
            "blend_deg": look.blend.map(round),
            "looking_head_iris": look.eyes_px.and(votes_head.looking(1, read.at_us)),
            "looking_fused": look.eyes_px.and(votes_fused.looking(1, read.at_us)),
            "looking_blend": look.eyes_px.and(votes_blend.looking(1, read.at_us)),
        });
        writeln!(out, "{line}")?;
    }
    out.flush()?;
    Ok(())
}
