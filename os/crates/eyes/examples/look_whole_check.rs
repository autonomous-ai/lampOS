//! What the look's whole frame decoded by libjpeg-turbo (`look_decode::whole`,
//! the look with the gaze on) changes in what the eyes decide, against
//! zune-jpeg's (`Picture::from_jpeg_full`, before), on recorded frames:
//! `look_whole_check MODELS XGAZE THREADS DIR[=PEOPLE]...`, each DIR a
//! `--record on` recording (`looks.jsonl`, `frames/`), PEOPLE its people
//! file. Numbers only: no picture is written or shown (`asd` below writes
//! boxes and links to the recording's own files).
//!
//! Every look frame is decoded four ways: A, zune-jpeg's whole frame (before);
//! W, libjpeg-turbo's (the change: accurate IDCT, fancy upsampling); M,
//! libjpeg-turbo with merged upsampling (a further cut, asked about); S,
//! zune-jpeg's frame with the picture shrunk from the next pixel each way (as
//! right as A: the noise any change of picture brings). Each way's picture
//! goes through the eyes' own code on the CPU (MODELS: YuNet, Face Mesh V2,
//! SFace; XGAZE: the ETH-XGaze ONNX), standing in for the NPU's, and each is
//! compared with A:
//!
//! - **faces:** looks whose near-face count differs; whose reported face
//!   (`sight::choose`) is there in one and not the other, or is another face;
//!   that face's IoU and five marks' shift;
//! - **mouth:** the largest face's openness from its picture's crop, and its
//!   lips' state for the speaking read (open from `LIPS_OPEN_AT`, shut to
//!   `LIPS_SHUT_AT`, else between);
//! - **print:** the near face's print aligned at the frame's size, its
//!   likeness to A's, and with PEOPLE whether it matches someone
//!   (`SAME_PERSON`) or is held (0.30);
//! - **gaze:** the largest face's mesh on its frame crop, `gaze::Blend`'s
//!   angle (the eyes' reader, with the model), voted as the bus votes it, and
//!   whether the face is looking at the lamp, look by look;
//! - **activity:** each way's faces through `activity::Judge` with prints, as
//!   the bus drives it, and what it says each look, and its stood-up events.
//!
//! `look_whole_check asd MODELS IN OUT`: Light-ASD's crops come from its own
//! libjpeg-turbo grey region decode, which the change leaves alone; only the
//! looks' boxes, found in the picture, could move. IN is a 25-a-second
//! recording (`frames.bin`, `faces.jsonl`, `mfcc.f32`; `pai-eyes-replay
//! --asd`); at each look frame (`"look": 1`, else every sixth) each way's
//! picture is searched, each recorded face takes the found box most like it
//! (IoU 0.3 or more, else its own), held to the next look, and
//! OUT/{A,W,M,S}/ each get that `faces.jsonl` beside links to the frames and
//! MFCCs, for `pai-eyes-replay --asd` to read each way.
#![allow(unsafe_code)]
use pai_eyes::{
    activity::{Judge, Look},
    bus_out::{self, Ids},
    faces::{Detector, Face},
    gaze::{self, Reader},
    look_decode::{self, LookPixels},
    mesh::{self, Mesh},
    picture::{Frame, HEIGHT, Picture, WIDTH},
    sight, speaking,
    who::{self, People, Recogniser},
};
use std::{
    collections::BTreeMap,
    io::BufRead,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tract_onnx::prelude::*;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// libjpeg-turbo's RGB at the frame's size with merged upsampling
/// (`do_fancy_upsampling` off), as `look_decode::whole` calls it otherwise.
mod merged {
    use mozjpeg_sys::*;

    unsafe extern "C-unwind" fn error_exit(cinfo: &mut jpeg_common_struct) {
        let code = unsafe { (*cinfo.err).msg_code };
        std::panic::resume_unwind(Box::new(format!("libjpeg error {code}")));
    }

    unsafe extern "C-unwind" fn output_message(_cinfo: &mut jpeg_common_struct) {}

    struct Guard(jpeg_decompress_struct);

    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe { jpeg_destroy_decompress(&mut self.0) };
        }
    }

    pub fn decode(jpeg: &[u8]) -> Option<(Vec<u8>, usize, usize)> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut err: Box<jpeg_error_mgr> = Box::new(unsafe { std::mem::zeroed() });
            unsafe { jpeg_std_error(&mut err) };
            err.error_exit = Some(error_exit);
            err.output_message = Some(output_message);
            let mut guard = Guard(unsafe { std::mem::zeroed() });
            let cinfo = &mut guard.0;
            cinfo.common.err = &mut *err;
            unsafe {
                jpeg_create_decompress(cinfo);
                jpeg_mem_src(cinfo, jpeg.as_ptr(), jpeg.len() as _);
                jpeg_read_header(cinfo, 1);
            }
            cinfo.out_color_space = J_COLOR_SPACE::JCS_RGB;
            cinfo.do_fancy_upsampling = 0;
            unsafe { jpeg_start_decompress(cinfo) };
            let (width, height) = (cinfo.output_width as usize, cinfo.output_height as usize);
            let stride = width * 3;
            let mut out = vec![0u8; stride * height];
            while (cinfo.output_scanline as usize) < height {
                let mut row = out[cinfo.output_scanline as usize * stride..].as_mut_ptr();
                if unsafe { jpeg_read_scanlines(cinfo, &mut row, 1) } == 0 {
                    break;
                }
            }
            let good = (cinfo.output_scanline as usize) == height
                && unsafe { (*cinfo.common.err).num_warnings } == 0;
            unsafe { jpeg_abort_decompress(cinfo) };
            good.then_some((out, width, height))
        }))
        .ok()
        .flatten()
    }
}

const WAYS: [&str; 4] = ["A", "W", "M", "S"];

/// One way's picture and frame of a look's JPEG.
fn decode(jpeg: &[u8], way: usize) -> Option<(Picture, Frame)> {
    match way {
        0 => Picture::from_jpeg_full(jpeg).ok(),
        1 => look_decode::whole(jpeg)
            .ok()
            .filter(|(_, _, turbo)| *turbo)
            .map(|(picture, frame, _)| (picture, frame)),
        2 => {
            let (rgb, width, height) = merged::decode(jpeg)?;
            let picture = Picture::from_rgb(&rgb, width, height).ok()?;
            let scale = (WIDTH as f32 / width as f32)
                .min(HEIGHT as f32 / height as f32)
                .min(1.0);
            Some((
                picture,
                Frame {
                    rgb,
                    width,
                    height,
                    scale,
                },
            ))
        }
        _ => {
            let (picture, frame) = Picture::from_jpeg_full(jpeg).ok()?;
            Some((shifted(&frame, &picture), frame))
        }
    }
}

/// The frame shrunk as `Picture::from_rgb` shrinks it, from the pixel one
/// up and one left of the one it takes (`look_half_check`'s S).
fn shifted(frame: &Frame, like: &Picture) -> Picture {
    let mut planes = vec![0.0f32; 3 * WIDTH * HEIGHT];
    for y in 0..like.filled.1 {
        let from_y = (((y as f32 + 0.5) / frame.scale) as usize)
            .saturating_sub(1)
            .min(frame.height - 1);
        for x in 0..like.filled.0 {
            let from_x = (((x as f32 + 0.5) / frame.scale) as usize)
                .saturating_sub(1)
                .min(frame.width - 1);
            let at = (from_y * frame.width + from_x) * 3;
            for plane in 0..3 {
                planes[plane * WIDTH * HEIGHT + y * WIDTH + x] =
                    f32::from(frame.rgb[at + 2 - plane]);
            }
        }
    }
    Picture {
        planes,
        filled: like.filled,
    }
}

/// What one way gave for one look.
#[derive(Clone, Default)]
struct Got {
    read: bool,
    faces: Vec<Face>,
    filled: (usize, usize),
    mouth: Option<f32>,
    /// Which face the mouth is of.
    mouth_of: Option<usize>,
    print: Option<Vec<f32>>,
    gaze: Option<f32>,
    /// This way's picture against A's: bytes, bytes differing, the most and
    /// the sum of the differences.
    picture: Option<(u64, u64, u8, u64)>,
}

struct Models {
    detector: Detector,
    mesh: Mesh,
    recogniser: Recogniser,
    xgaze: Arc<TypedRunnableModel>,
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
    let output = model.run(tvec!(
        Tensor::from_shape(&[1, 3, side, side], &input)?.into()
    ))?;
    let values: Vec<f32> = output[0]
        .to_plain_array_view::<f32>()?
        .iter()
        .copied()
        .collect();
    Ok([values[0], values[1]])
}

fn largest(faces: &[Face]) -> Option<usize> {
    mesh::largest_face(&faces.iter().map(|f| f.height).collect::<Vec<_>>())
}

/// The near face a print check reads: the largest, if it is near enough.
fn near_face(faces: &[Face], filled: (usize, usize)) -> Option<usize> {
    largest(faces).filter(|&i| faces[i].height / filled.1.max(1) as f32 >= who::NEAR_ENOUGH)
}

fn one(models: &mut Models, jpeg: &[u8], way: usize) -> Result<Got> {
    let Some((picture, frame)) = decode(jpeg, way) else {
        return Ok(Got::default());
    };
    let faces = models.detector.find(&picture)?;
    let mut got = Got {
        read: true,
        filled: picture.filled,
        ..Got::default()
    };
    if let Some(i) = largest(&faces) {
        let face = &faces[i];
        got.mouth = models.mesh.mouth_open(&picture, face)?;
        got.mouth_of = Some(i);
        if pai_eyes::npu::eye_distance(face) >= pai_eyes::npu::MESH_LEAST_EYES_PX
            && let Some(input) = mesh::crop_full(&frame, face)
        {
            let landmarks = models.mesh.landmarks_of(input)?;
            if let Some(features) = gaze::features(&landmarks) {
                let angles = gaze::patch(&frame, face, features.head_yaw)
                    .map(|patch| eth(&models.xgaze, &patch))
                    .transpose()?;
                got.gaze = gaze::Blend
                    .read(&gaze::Look {
                        landmarks: &landmarks,
                        face,
                        frame: &frame,
                        model: angles,
                    })
                    .map(|r| r.angle_deg());
            }
        }
    }
    // The print as the look reads it whichever way the picture came:
    // libjpeg-turbo's region at the frame's size (`LookPixels`, as main.rs's
    // print check does), aligned by this way's marks.
    if let Some(i) = near_face(&faces, picture.filled) {
        got.print = LookPixels::new(jpeg)
            .align(picture.filled, &faces[i].marks, true)
            .and_then(|aligned| models.recogniser.print(&aligned).ok());
    }
    got.faces = faces;
    Ok(got)
}

#[derive(Default)]
struct Stats(Vec<f64>);
impl Stats {
    fn push(&mut self, v: f64) {
        if v.is_finite() {
            self.0.push(v);
        }
    }
    fn line(&self) -> String {
        let mut s = self.0.clone();
        if s.is_empty() {
            return "n 0".to_owned();
        }
        s.sort_by(f64::total_cmp);
        let q = |p: f64| s[((s.len() - 1) as f64 * p).round() as usize];
        format!(
            "n {} p50 {:.4} p95 {:.4} max {:.4}",
            s.len(),
            q(0.5),
            q(0.95),
            s[s.len() - 1]
        )
    }
}

fn iou(a: &Face, b: &Face) -> f64 {
    let across = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
    let down = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
    let shared = across.max(0.0) * down.max(0.0);
    f64::from(shared / (a.width * a.height + b.width * b.height - shared))
}

fn shift(a: &Face, b: &Face) -> f64 {
    let sum: f32 = a
        .marks
        .iter()
        .zip(&b.marks)
        .map(|(p, q)| (p.0 - q.0).hypot(p.1 - q.1))
        .sum();
    f64::from(sum / 5.0)
}

fn near_count(got: &Got) -> usize {
    let tall = got.filled.1.max(1) as f32;
    got.faces
        .iter()
        .filter(|f| f.height / tall >= who::NEAR_ENOUGH)
        .count()
}

/// The reported face (`sight::choose`'s: the largest by area from
/// `LEAST_SIZE` of the picture's height).
fn reported(got: &Got) -> Option<&Face> {
    sight::choose(&got.faces, got.filled)?;
    let tall = got.filled.1.max(1) as f32;
    got.faces
        .iter()
        .filter(|f| f.height / tall >= sight::LEAST_SIZE)
        .max_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
}

fn lips(open: Option<f32>) -> &'static str {
    match open {
        None => "none",
        Some(o) if o >= speaking::LIPS_OPEN_AT => "open",
        Some(o) if o <= speaking::LIPS_SHUT_AT => "shut",
        Some(_) => "between",
    }
}

#[derive(Default)]
struct Against {
    near_differs: usize,
    reported_there: usize,
    reported_other: usize,
    iou: Stats,
    shift: Stats,
    mouth: Stats,
    lips_differ: usize,
    print: Stats,
    match_differs: usize,
    held_differs: usize,
    gaze: Stats,
    look_angle_differs: usize,
    looking_differs: usize,
    said_differs: usize,
    speaking_differs: usize,
    picture_bytes: u64,
    picture_differ: u64,
    picture_most: u8,
    picture_sum: u64,
}

/// `asd MODELS IN OUT`: the four ways' boxes for Light-ASD's replay.
fn asd(models: &Path, input: &Path, out: &Path) -> Result<()> {
    use std::io::{Read, Write};
    let detector = Detector::load(&models.join(pai_eyes::faces::MODEL_FILE))?;
    let mut frames = std::io::BufReader::new(std::fs::File::open(input.join("frames.bin"))?);
    let lines: Vec<serde_json::Value> =
        std::io::BufReader::new(std::fs::File::open(input.join("faces.jsonl"))?)
            .lines()
            .map(|line| Ok(serde_json::from_str(&line?)?))
            .collect::<Result<_>>()?;
    let mut writers = Vec::new();
    for way in WAYS {
        let dir = out.join(way);
        std::fs::create_dir_all(&dir)?;
        for name in ["frames.bin", "mfcc.f32"] {
            let link = dir.join(name);
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(std::fs::canonicalize(input.join(name))?, &link)?;
        }
        writers.push(std::io::BufWriter::new(std::fs::File::create(
            dir.join("faces.jsonl"),
        )?));
    }
    // Each way's box for each face id, from its last look.
    let mut held: [BTreeMap<u64, [f32; 4]>; 4] = Default::default();
    let (mut looks, mut moved, mut kept) = (
        0usize,
        [
            Stats::default(),
            Stats::default(),
            Stats::default(),
            Stats::default(),
        ],
        [0usize; 4],
    );
    for (index, line) in lines.iter().enumerate() {
        let mut head = [0u8; 12];
        frames.read_exact(&mut head)?;
        let length = u32::from_le_bytes(head[8..12].try_into()?) as usize;
        let mut jpeg = vec![0u8; length];
        frames.read_exact(&mut jpeg)?;
        let recorded: Vec<(u64, [f32; 4])> = line["faces"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|face| {
                let f = face.as_array()?;
                Some((
                    f.first()?.as_u64()?,
                    [
                        f.get(1)?.as_f64()? as f32,
                        f.get(2)?.as_f64()? as f32,
                        f.get(3)?.as_f64()? as f32,
                        f.get(4)?.as_f64()? as f32,
                    ],
                ))
            })
            .collect();
        let look = match line.get("look") {
            Some(value) => value.as_u64() == Some(1),
            None => index % 6 == 0,
        };
        if look {
            looks += 1;
            for way in 0..4 {
                let found: Vec<[f32; 4]> = match decode(&jpeg, way) {
                    Some((picture, frame)) => detector
                        .find(&picture)?
                        .iter()
                        .map(|f| {
                            let s = frame.scale;
                            [f.x / s, f.y / s, (f.x + f.width) / s, (f.y + f.height) / s]
                        })
                        .collect(),
                    None => Vec::new(),
                };
                held[way].clear();
                for (id, b) in &recorded {
                    let overlap = |a: &[f32; 4]| {
                        let across = a[2].min(b[2]) - a[0].max(b[0]);
                        let down = a[3].min(b[3]) - a[1].max(b[1]);
                        let shared = across.max(0.0) * down.max(0.0);
                        shared
                            / ((a[2] - a[0]) * (a[3] - a[1]) + (b[2] - b[0]) * (b[3] - b[1])
                                - shared)
                    };
                    match found
                        .iter()
                        .max_by(|x, y| overlap(x).total_cmp(&overlap(y)))
                    {
                        Some(best) if overlap(best) >= 0.3 => {
                            held[way].insert(*id, *best);
                        }
                        _ => kept[way] += 1,
                    }
                }
            }
            for way in 1..4 {
                for (id, a) in &held[0] {
                    if let Some(b) = held[way].get(id) {
                        let d = (0..4).map(|k| (a[k] - b[k]).abs()).fold(0.0f32, f32::max);
                        moved[way].push(f64::from(d));
                    }
                }
            }
        }
        for way in 0..4 {
            let faces: Vec<serde_json::Value> = recorded
                .iter()
                .map(|(id, b)| {
                    let b = held[way].get(id).unwrap_or(b);
                    serde_json::json!([id, b[0], b[1], b[2], b[3]])
                })
                .collect();
            writeln!(
                writers[way],
                "{}",
                serde_json::json!({"at_us": line["at_us"], "faces": faces})
            )?;
        }
    }
    for writer in &mut writers {
        writer.flush()?;
    }
    println!(
        "== {} ({} frames, {looks} looks)",
        input.display(),
        lines.len()
    );
    for way in 1..4 {
        println!(
            "  {} against A: a box's largest edge move, frame px {}; faces kept as recorded A {} {} {}",
            WAYS[way],
            moved[way].line(),
            kept[0],
            WAYS[way],
            kept[way]
        );
    }
    Ok(())
}

/// The product's speaking read, without Light-ASD and SPAN (no sound here):
/// set before any thread starts.
#[allow(unsafe_code)]
fn speaking_environment() {
    // SAFETY: called once at the start of main, before any thread exists.
    unsafe {
        std::env::set_var(speaking::ENVIRONMENT, "on");
        std::env::set_var(speaking::STEADY_ENVIRONMENT, "on");
        std::env::set_var(speaking::HEARD_ENVIRONMENT, "on");
        std::env::remove_var(speaking::SPAN_ENVIRONMENT);
        std::env::remove_var(pai_eyes::asd::ENVIRONMENT);
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("asd") && args.len() == 4 {
        return asd(
            Path::new(&args[1]),
            Path::new(&args[2]),
            Path::new(&args[3]),
        );
    }
    if args.len() < 4 {
        return Err("usage: look_whole_check MODELS XGAZE THREADS DIR[=PEOPLE]...".into());
    }
    speaking_environment();
    let models_dir = PathBuf::from(&args[0]);
    let xgaze_path = PathBuf::from(&args[1]);
    let threads: usize = args[2].parse()?;
    for spec in &args[3..] {
        let (dir, people) = match spec.split_once('=') {
            Some((dir, people)) => (PathBuf::from(dir), Some(PathBuf::from(people))),
            None => (PathBuf::from(spec), None),
        };
        // The people file read from a copy, so nothing beside it is touched.
        let people = match people {
            Some(path) => {
                let copy =
                    std::env::temp_dir().join(format!("look-whole-people-{}", std::process::id()));
                std::fs::create_dir_all(&copy)?;
                let file = copy.join("people.json");
                std::fs::copy(&path, &file)?;
                Some(People::open(file)?)
            }
            None => None,
        };
        let mut looks = Vec::new();
        for line in std::io::BufReader::new(std::fs::File::open(dir.join("looks.jsonl"))?).lines() {
            let line: serde_json::Value = serde_json::from_str(&line?)?;
            if let (Some(at_us), Some(frame)) = (line["at_us"].as_u64(), line["frame"].as_str()) {
                looks.push((at_us, dir.join("frames").join(frame)));
            }
        }
        let jobs = Arc::new(Mutex::new(
            looks.iter().cloned().enumerate().collect::<Vec<_>>(),
        ));
        let results: Arc<Mutex<BTreeMap<usize, [Got; 4]>>> = Arc::new(Mutex::new(BTreeMap::new()));
        let mut handles = Vec::new();
        for _ in 0..threads {
            let (jobs, results, models_dir, xgaze_path) = (
                jobs.clone(),
                results.clone(),
                models_dir.clone(),
                xgaze_path.clone(),
            );
            handles.push(std::thread::spawn(move || -> Result<()> {
                let mut models = Models {
                    detector: Detector::load(&models_dir.join(pai_eyes::faces::MODEL_FILE))?,
                    mesh: Mesh::load(&models_dir.join(mesh::MODEL_FILE))?,
                    recogniser: Recogniser::load(
                        &models_dir.join("face_recognition_sface_2021dec.onnx"),
                    )?,
                    xgaze: tract_onnx::onnx()
                        .model_for_path(&xgaze_path)?
                        .with_input_fact(
                            0,
                            f32::fact([1, 3, gaze::PATCH_SIDE, gaze::PATCH_SIDE]).into(),
                        )?
                        .into_optimized()?
                        .into_runnable()?,
                };
                loop {
                    let Some((index, (_, path))) = jobs.lock().map_err(|_| "poisoned")?.pop()
                    else {
                        return Ok(());
                    };
                    let Ok(jpeg) = std::fs::read(&path) else {
                        continue;
                    };
                    let mut got: [Got; 4] = Default::default();
                    for (way, slot) in got.iter_mut().enumerate() {
                        *slot = one(&mut models, &jpeg, way)?;
                    }
                    if let Some((a, _)) = decode(&jpeg, 0) {
                        for (way, slot) in got.iter_mut().enumerate().skip(1) {
                            if let Some((b, _)) = decode(&jpeg, way) {
                                let (mut differ, mut most, mut sum) = (0u64, 0u8, 0u64);
                                for (x, y) in a.planes.iter().zip(&b.planes) {
                                    let d = (*x as u8).abs_diff(*y as u8);
                                    differ += u64::from(d > 0);
                                    most = most.max(d);
                                    sum += u64::from(d);
                                }
                                slot.picture = Some((a.planes.len() as u64, differ, most, sum));
                            }
                        }
                    }
                    results.lock().map_err(|_| "poisoned")?.insert(index, got);
                }
            }));
        }
        for handle in handles {
            handle.join().map_err(|_| "a worker panicked")??;
        }
        let results = std::mem::take(&mut *results.lock().map_err(|_| "poisoned")?);

        // In the looks' order, as the bus keeps them: gaze votes and the
        // activity judge, each way its own.
        let mut votes: [gaze::Votes; 4] = Default::default();
        let mut pending: [Option<gaze::Read>; 4] = Default::default();
        let mut judges: [Judge; 4] = std::array::from_fn(|_| Judge::with_prints());
        let mut talk: [Ids; 4] = std::array::from_fn(|_| {
            let mut ids = Ids::default();
            ids.mouths = speaking::from_environment();
            ids
        });
        let mut stood = [0usize; 4];
        let mut speaking_yes = [0usize; 4];
        let mut against: [Against; 4] = Default::default();
        let recogniser = Recogniser::load(&models_dir.join("face_recognition_sface_2021dec.onnx"))?;
        let (mut counted, mut with_face, mut unread) = (0usize, 0usize, [0usize; 4]);
        for (index, got) in &results {
            let at_us = looks[*index].0;
            counted += 1;
            with_face += usize::from(!got[0].faces.is_empty());
            let mut looking: [Option<bool>; 4] = [None; 4];
            let mut said: [Option<String>; 4] = Default::default();
            let mut speaking_said: [Option<String>; 4] = Default::default();
            for way in 0..4 {
                let g = &got[way];
                unread[way] += usize::from(!g.read);
                if let Some(read) = pending[way].take() {
                    votes[way].saw(&read);
                }
                let ids: &[u32] = if largest(&g.faces).is_some() {
                    &[1]
                } else {
                    &[]
                };
                votes[way].keep_only(ids, at_us);
                pending[way] = g.gaze.map(|angle_deg| gaze::Read {
                    id: 1,
                    at_us,
                    angle_deg,
                });
                looking[way] = votes[way].looking(1, at_us);
                // The activity judge, with prints asked for as the bus asks.
                let judge = &mut judges[way];
                judge.looked(at_us, &Look::all(&g.faces, g.filled));
                if let Some(i) = judge.wants_print(at_us) {
                    // As the look reads the sitter's print: libjpeg-turbo's
                    // region through the picture's nearest mapping.
                    let print = std::fs::read(&looks[*index].1)
                        .ok()
                        .and_then(|jpeg| {
                            g.faces.get(i).and_then(|f| {
                                LookPixels::new(&jpeg).align(g.filled, &f.marks, false)
                            })
                        })
                        .and_then(|aligned| recogniser.print(&aligned).ok());
                    let _ = judge.printed(at_us, print.as_deref());
                }
                said[way] = judge
                    .say(at_us)
                    .map(|now| format!("{:?} baseline {}", now.state, now.baseline));
                stood[way] += usize::from(judge.stood_up(at_us).is_some());
                // The speaking read (STEADY and the lips, HEARD with a line
                // heard every look; no Light-ASD here), as the bus drives it.
                let ids = &mut talk[way];
                if let Some(mouths) = ids.mouths.as_mut() {
                    mouths.set_line_heard(true);
                    mouths.set_mesh_scale(1.0);
                    mouths.set_head_moved(Some(false), 0);
                }
                let mut opens = vec![None; g.faces.len()];
                if let Some(i) = g.mouth_of {
                    opens[i] = g.mouth;
                }
                let message = bus_out::message(&g.faces, &opens, g.filled, ids, at_us);
                speaking_said[way] = message
                    .faces
                    .iter()
                    .max_by(|a, b| (a.ymax - a.ymin).total_cmp(&(b.ymax - b.ymin)))
                    .map(|face| format!("{:?}", face.speaking.as_ref().map(|s| s.state)));
                speaking_yes[way] +=
                    usize::from(speaking_said[way].as_deref() == Some("Some(Yes)"));
            }
            let a = &got[0];
            for way in 1..4 {
                let (b, other) = (&got[way], &mut against[way]);
                other.near_differs += usize::from(near_count(a) != near_count(b));
                match (reported(a), reported(b)) {
                    (Some(fa), Some(fb)) => {
                        if iou(fa, fb) < 0.5 {
                            other.reported_other += 1;
                        } else {
                            other.iou.push(iou(fa, fb));
                            other.shift.push(shift(fa, fb));
                        }
                    }
                    (None, None) => {}
                    _ => other.reported_there += 1,
                }
                if let (Some(x), Some(y)) = (a.mouth, b.mouth) {
                    other.mouth.push(f64::from((x - y).abs()));
                }
                other.lips_differ += usize::from(lips(a.mouth) != lips(b.mouth));
                if let (Some(p), Some(q)) = (&a.print, &b.print) {
                    other.print.push(f64::from(who::likeness(p, q)));
                    if let Some(people) = &people {
                        let best = |print: &[f32]| people.best_likeness(print).map(|(l, _)| l);
                        if let (Some(la), Some(lb)) = (best(p), best(q)) {
                            other.match_differs +=
                                usize::from((la >= who::SAME_PERSON) != (lb >= who::SAME_PERSON));
                            other.held_differs += usize::from((la >= 0.30) != (lb >= 0.30));
                        }
                    }
                }
                if let (Some(x), Some(y)) = (a.gaze, b.gaze) {
                    other.gaze.push(f64::from((x - y).abs()));
                    let at = |v: f32| v <= gaze::LOOKING_AT_MOST_DEG;
                    other.look_angle_differs += usize::from(at(x) != at(y));
                }
                other.looking_differs += usize::from(looking[0] != looking[way]);
                other.speaking_differs += usize::from(speaking_said[0] != speaking_said[way]);
                if let Some((bytes, differ, most, sum)) = b.picture {
                    other.picture_bytes += bytes;
                    other.picture_differ += differ;
                    other.picture_most = other.picture_most.max(most);
                    other.picture_sum += sum;
                }
                other.said_differs += usize::from(said[0] != said[way]);
            }
        }
        println!(
            "== {} ({counted} looks, a face in A's {with_face}; unread A {} W {} M {} S {}; people {})",
            dir.display(),
            unread[0],
            unread[1],
            unread[2],
            unread[3],
            if people.is_some() { "yes" } else { "no" }
        );
        println!(
            "  activity stood-up events: A {} W {} M {} S {}",
            stood[0], stood[1], stood[2], stood[3]
        );
        println!(
            "  speaking read (STEADY, lips; HEARD with a line heard each look): the largest face's yes in A {} W {} M {} S {} looks",
            speaking_yes[0], speaking_yes[1], speaking_yes[2], speaking_yes[3]
        );
        for way in 1..4 {
            let o = &against[way];
            println!(
                "  {} against A: near-face count differs {}, reported face there in one only {}, another face {}; lips' state differs {}; match differs {}, held differs {}; looking at the lamp (angle) differs {}, looking (voted) differs {}; activity said differs {}",
                WAYS[way],
                o.near_differs,
                o.reported_there,
                o.reported_other,
                o.lips_differ,
                o.match_differs,
                o.held_differs,
                o.look_angle_differs,
                o.looking_differs,
                o.said_differs
            );
            println!("    reported face IoU {}", o.iou.line());
            println!("    five marks' shift, picture px {}", o.shift.line());
            println!("    mouth openness |change| {}", o.mouth.line());
            println!("    print likeness to A's {}", o.print.line());
            println!("    gaze angle |change|, degrees {}", o.gaze.line());
            println!(
                "    the speaking read's state of the largest face differs {}; the picture's bytes against A's: {:.2}% of {} differ, at most {}, mean {:.4}",
                o.speaking_differs,
                100.0 * o.picture_differ as f64 / o.picture_bytes.max(1) as f64,
                o.picture_bytes,
                o.picture_most,
                o.picture_sum as f64 / o.picture_bytes.max(1) as f64
            );
        }
    }
    Ok(())
}
