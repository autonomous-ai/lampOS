//! How the near face seems, read from labelled photos by the eyes' own
//! code (#1671; the mood goal's offline baseline): each photo is a camera
//! JPEG as the eyes take one (`Picture::from_jpeg`), its faces found by
//! YuNet (`faces::Detector`), the near face picked as the look picks it
//! (`seems::near_face`), meshed from the picture's crop (`mesh::crop`,
//! `Mesh::landmarks_of`), its 146 points turned back by the eye line
//! (`blendshapes::points`) and scored by Blendshape V2, then judged
//! (`blendshapes::judge`): the product's `--seems-blendshapes` read, under
//! tract on a laptop (the lamp runs the mesh on its NPU).
//!
//! Usage: seems_photos <models dir> <list> ; each list line is a JPEG path.
//! The models dir holds face_detection_yunet_2023mar.onnx,
//! face_mesh_v2.onnx and face_blendshapes.onnx (each checked against its
//! pinned SHA-256 as the eyes check it). Prints one JSON line a photo: the
//! path, how many faces, whether a near face was read, its eyes' distance
//! in the picture's pixels, the kind and confidence, and the 52 movement
//! scores (for fitting expression classes offline; dataset photos only).
use lamp_eyes::{blendshapes, faces::Detector, mesh, picture::Picture, seems};
use std::io::{BufRead, Write};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        eprintln!("usage: seems_photos <models dir> <list>");
        std::process::exit(2);
    }
    let models = Path::new(&args[0]);
    let detector = Detector::load(&models.join(lamp_eyes::faces::MODEL_FILE)).expect("yunet");
    let mut meshes = mesh::Mesh::load(&models.join(mesh::MODEL_FILE)).expect("mesh");
    let reader =
        blendshapes::Reader::load(&models.join(blendshapes::MODEL_FILE)).expect("blendshapes");
    let list = std::fs::File::open(&args[1]).expect("list");
    let out = std::io::stdout();
    let mut out = std::io::BufWriter::new(out.lock());
    for line in std::io::BufReader::new(list).lines() {
        let path = line.expect("list line");
        let path = path.trim();
        if path.is_empty() {
            continue;
        }
        let row = read_one(&detector, &mut meshes, &reader, path);
        writeln!(out, "{row}").expect("stdout");
    }
}

fn read_one(
    detector: &Detector,
    meshes: &mut mesh::Mesh,
    reader: &blendshapes::Reader,
    path: &str,
) -> serde_json::Value {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => return serde_json::json!({"path": path, "error": error.to_string()}),
    };
    let picture = match Picture::from_jpeg(&bytes) {
        Ok(picture) => picture,
        Err(error) => return serde_json::json!({"path": path, "error": error}),
    };
    let faces = match detector.find(&picture) {
        Ok(faces) => faces,
        Err(error) => return serde_json::json!({"path": path, "error": error.to_string()}),
    };
    let largest_eyes = faces
        .iter()
        .map(|face| {
            let ((lx, ly), (rx, ry)) = (face.marks[0], face.marks[1]);
            (rx - lx).hypot(ry - ly)
        })
        .fold(0.0f32, f32::max);
    let Some((_, face)) = seems::near_face(&faces, picture.filled.1.max(1) as f32) else {
        return serde_json::json!({
            "path": path, "faces": faces.len(), "read": false, "eyes_px": largest_eyes,
        });
    };
    let ((lx, ly), (rx, ry)) = (face.marks[0], face.marks[1]);
    let eyes_px = (rx - lx).hypot(ry - ly);
    let tall = face.height / picture.filled.1.max(1) as f32;
    // With SEEMS_DUMP_ALIGNED=<dir>, the near face as the eyes cut it for the
    // face print (`who::align`, 112 by 112, red, green and blue planes, each
    // value rounded to a byte) is written as <dir>/<photo's stem>.rgb: the
    // input an expression model on the NPU would take. Dataset photos only.
    if let Some(dir) = std::env::var_os("SEEMS_DUMP_ALIGNED")
        && let Some(aligned) = lamp_eyes::who::align(&picture, &face.marks)
    {
        let stem = Path::new(path).file_stem().unwrap_or_default();
        let bytes: Vec<u8> = aligned
            .iter()
            .map(|v| v.round().clamp(0.0, 255.0) as u8)
            .collect();
        let _ = std::fs::write(Path::new(&dir).join(stem).with_extension("rgb"), bytes);
    }
    let scored = mesh::crop(&picture, face)
        .zip(mesh::eye_line(face))
        .ok_or_else(|| "no crop".to_string())
        .and_then(|(crop, eye_line)| {
            let landmarks = meshes.landmarks_of(crop).map_err(|e| e.to_string())?;
            let points = blendshapes::points(&landmarks, eye_line).ok_or("no points")?;
            reader.scores(&points).map_err(|e| e.to_string())
        });
    match scored {
        Ok(scores) => match blendshapes::judge(&scores) {
            Some(read) => serde_json::json!({
                "path": path,
                "faces": faces.len(),
                "read": true,
                "eyes_px": eyes_px,
                "tall": tall,
                "kind": read.kind,
                "confidence": read.confidence,
                "scores": scores,
            }),
            None => serde_json::json!({"path": path, "error": "no 52 scores"}),
        },
        Err(error) => serde_json::json!({"path": path, "faces": faces.len(), "error": error}),
    }
}
