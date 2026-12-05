//! YuNet, the face mesh and the face print on the lamp's NPU (#8964),
//! behind `LAMP_EYES_NPU`: `off` (unset, the default: nothing here runs and
//! nothing changes), `shadow` or `on`, each with `,mesh`, `,print` (or
//! `,print=shadow`), both, or neither.
//!
//! The eyes' own picture (`picture.rs`: 320x256, planes of blue, green and
//! red, whole numbers 0 to 255) goes as bytes to lamp-npu's `faces` socket
//! (`/run/lampos-npu/faces.sock`, `lamp_npu::faces`), which answers with
//! YuNet's twelve raw output tensors. They are read through their own
//! quantisation, put back in the order the ONNX model gives them (the cut
//! graph keeps each output's channels apart, `[1, C, H, W]`; the ONNX gives
//! each cell's channels together), and decoded by [`faces::decode`], the
//! function the CPU detector's outputs go through: one decode for both.
//!
//! - `shadow`: each look runs the CPU detector (tract) as before, and its
//!   faces are the look's; the NPU is asked too and the two compared. Every
//!   10 s the journal says how they agreed.
//! - `on`: the NPU's faces are the look's. Any failure (no socket, a
//!   refusal such as `private`, `rate` or `busy`, a late or malformed
//!   answer) makes that look the CPU detector's, counted in the journal.
//!
//! With `,mesh` after either (`shadow,mesh`, `on,mesh`), the face mesh
//! (`--mouth-model`, Face Mesh V2) is asked of the same socket's `mesh` op
//! for each face meshed whose eyes are [`MESH_LEAST_EYES_PX`] or more apart
//! in the picture: the crop as `mesh::crop` cuts it, as bytes (each value
//! times 255, rounded), and the landmarks back, read as the CPU's mesh
//! gives them, so `mouth_open` and everything after take them unchanged.
//! A face under that stays on the CPU's mesh, counted: on lamp-6baf's
//! session the NPU's landmarks were within the CPU's to 0.33 px (p95) from
//! 12 px between the eyes, and up to 28 px off under it, where the CPU's
//! own mesh moves as much for a level of camera noise.
//!
//! - `shadow,mesh`: the CPU's landmarks are used; the NPU's are compared
//!   with them, and every minute the journal says the landmark drift, the
//!   `mouth_open` difference, both paths' times and the faces gated off.
//! - `on,mesh`: the NPU's landmarks are used, and the CPU's mesh for a face
//!   on any failure or timeout, counted.
//!
//! With `,print`, SFace (`--recogniser`) on the same socket's `print` op
//! for each recognition check ([`print`]): `,print` follows the first word,
//! and `,print=shadow` keeps the CPU's print deciding while the detector
//! and the mesh are `on`.
//!
//! One ask at a time, on the look's thread, with [`WAIT`] for all of it;
//! nothing is kept between asks but the counts.
use crate::{
    faces::{self, Face, LEAST_SCORE},
    picture::{HEIGHT, Picture, WIDTH},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// The switch.
pub const ENVIRONMENT: &str = "LAMP_EYES_NPU";
/// lamp-npu's `faces` socket.
pub const SOCKET: &str = "/run/lampos-npu/faces.sock";
/// The longest one ask may take, from connecting to the last byte of the
/// answer: an NPU run is about 2 ms on lamp-6baf, the CPU's about 57 ms.
pub const WAIT: Duration = Duration::from_millis(150);
/// How often the journal says how the two agreed, or how often `on` fell
/// back.
pub const REPORT_EVERY: Duration = Duration::from_secs(10);
/// Times kept for one report, at most (four looks a second for 10 s is 40).
const MOST_TIMES: usize = 400;
/// The longest answer line, and the most answer bytes, read.
const MOST_LINE_BYTES: u64 = 4096;
const MOST_ANSWER_BYTES: u64 = 1 << 20;
/// A face is meshed on the NPU from this many pixels between its eyes in
/// the picture the detector ran on; under it, on the CPU (lamp-6baf, 4 Dec:
/// from 12 px the NPU's landmarks were 0.15 px mean, 0.33 p95 and its
/// `mouth_open` within 0.0036 of the CPU's on 131 faces of a session).
pub const MESH_LEAST_EYES_PX: f32 = 12.0;
/// How often the journal says how the two meshes agreed.
pub const MESH_REPORT_EVERY: Duration = Duration::from_secs(60);
/// The mesh's crop and landmarks.
const MESH_SIDE: usize = 256;
const MESH_NUMBERS: usize = 478 * 3;
/// Two faces are the same face at this IoU or more.
pub const SAME_FACE_IOU: f32 = 0.5;
const STRIDES: [usize; 3] = [8, 16, 32];
/// Each output's channels, in YuNet's order: cls, obj, bbox, kps at
/// strides 8, 16 and 32.
const CHANNELS: [usize; 12] = [1, 1, 1, 1, 1, 1, 4, 4, 4, 10, 10, 10];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Shadow,
    On,
}

impl Mode {
    /// The switch's value: `shadow` or `on` exactly; unset, empty or `off`
    /// is off, and anything else is off and said.
    pub fn parse(value: Option<&str>) -> Result<Self, String> {
        match value {
            None | Some("") | Some("off") => Ok(Self::Off),
            Some("shadow") => Ok(Self::Shadow),
            Some("on") => Ok(Self::On),
            Some(other) => Err(format!(
                "{ENVIRONMENT}={other:?} is not off, shadow or on: off"
            )),
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Shadow => "shadow",
            Self::On => "on",
        }
    }
}

/// The whole switch: the detector's mode, whether the mesh goes too, and
/// the print's mode, if it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switch {
    pub mode: Mode,
    pub mesh: bool,
    pub print: Option<Mode>,
}

impl Switch {
    pub const OFF: Self = Self {
        mode: Mode::Off,
        mesh: false,
        print: None,
    };

    /// `shadow` or `on`, then any of `,mesh` and `,print` or
    /// `,print=shadow`, each once, in either order: `shadow,mesh`,
    /// `on,mesh,print=shadow`, `on,print`. Unset, empty or `off` is off;
    /// anything else (`mesh` or `print` alone, after `off`, twice, or
    /// another word) is off and said.
    pub fn parse(value: Option<&str>) -> Result<Self, String> {
        let refused = || {
            format!(
                "{ENVIRONMENT}={:?} is not off, or shadow or on with ,mesh and ,print or ,print=shadow: off",
                value.unwrap_or("")
            )
        };
        let mut parts = value.unwrap_or("").split(',');
        let mode = Mode::parse(parts.next()).map_err(|_| refused())?;
        let mut switch = Self {
            mode,
            mesh: false,
            print: None,
        };
        for part in parts {
            match part {
                _ if mode == Mode::Off => return Err(refused()),
                "mesh" if !switch.mesh => switch.mesh = true,
                "print" if switch.print.is_none() => switch.print = Some(mode),
                "print=shadow" if switch.print.is_none() => switch.print = Some(Mode::Shadow),
                _ => return Err(refused()),
            }
        }
        Ok(switch)
    }
}

/// Why the NPU gave no faces for a look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// lamp-npu refused, with its code (`private`, `rate`, `busy`,
    /// `unavailable`, `bad_request`).
    Refused(String),
    /// The socket, or a late, cut or malformed answer.
    Failed(String),
}

impl Failure {
    /// The word the journal counts it under.
    fn word(&self) -> &str {
        match self {
            Self::Refused(code) => code,
            Self::Failed(_) => "failed",
        }
    }
}

/// The NPU's faces for one look, and how long the ask took.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub faces: Vec<Face>,
    pub took: Duration,
}

/// The picture's planes as the bytes the model takes. Each value is a
/// whole number from 0 to 255 (`Picture::from_rgb`), so the cast is exact.
pub fn frame_bytes(picture: &Picture) -> Vec<u8> {
    picture.planes.iter().map(|&value| value as u8).collect()
}

/// The ask's line for one picture.
pub fn ask_line() -> Value {
    json!({"op": "faces", "width": WIDTH, "height": HEIGHT, "layout": "bgr_planar", "bytes": 3 * WIDTH * HEIGHT})
}

/// One tensor's numbers from its raw little-endian bytes, through its
/// quantisation (`q / 2^dfp`, `(q - zero) * scale`, or as they are).
fn dequantise(described: &Value, raw: &[u8]) -> Result<Vec<f32>, String> {
    let (size, read): (usize, fn(&[u8]) -> f32) = match described["format"].as_str() {
        Some("i16") => (2, |b| f32::from(i16::from_le_bytes([b[0], b[1]]))),
        Some("u8") => (1, |b| f32::from(b[0])),
        Some("i8") => (1, |b| f32::from(b[0] as i8)),
        Some("f32") => (4, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        other => return Err(format!("a tensor of format {other:?}")),
    };
    let quant = &described["quant"];
    let (scale, zero) = if quant.is_null() {
        (1.0, 0.0)
    } else if let Some(pos) = quant["dfp"].as_i64() {
        (2f32.powi(-(pos as i32)), 0.0)
    } else if let (Some(scale), Some(zero)) = (
        quant["affine"]["scale"].as_f64(),
        quant["affine"]["zero"].as_i64(),
    ) {
        (scale as f32, zero as f32)
    } else {
        return Err(format!("a quantisation of {quant}"));
    };
    Ok(raw
        .chunks_exact(size)
        .map(|bytes| (read(bytes) - zero) * scale)
        .collect())
}

/// The twelve tensors the answer describes, read from `bytes` and put in
/// the ONNX model's order of numbers: each cell's channels together
/// (`(cell, c)`), as [`faces::decode`] takes them.
pub fn outputs_of(tensors: &[Value], bytes: &[u8]) -> Result<Vec<Vec<f32>>, String> {
    if tensors.len() != CHANNELS.len() {
        return Err(format!("{} tensors, not 12", tensors.len()));
    }
    let mut outputs = Vec::with_capacity(CHANNELS.len());
    let mut at = 0usize;
    for (index, described) in tensors.iter().enumerate() {
        let stride = STRIDES[index % 3];
        let (channels, rows, columns) = (CHANNELS[index], HEIGHT / stride, WIDTH / stride);
        let want = json!([1, channels, rows, columns]);
        if described["dims"] != want {
            return Err(format!(
                "output {index} is {}, not {want}",
                described["dims"]
            ));
        }
        let cells = rows * columns;
        let size = match described["format"].as_str() {
            Some("i16") => 2,
            Some("u8" | "i8") => 1,
            Some("f32") => 4,
            other => return Err(format!("output {index} of format {other:?}")),
        };
        let length = channels * cells * size;
        let raw = bytes
            .get(at..at + length)
            .ok_or("the answer's bytes are short")?;
        at += length;
        let planes = dequantise(described, raw)?;
        let mut cell_major = vec![0.0f32; planes.len()];
        for channel in 0..channels {
            for cell in 0..cells {
                cell_major[cell * channels + channel] = planes[channel * cells + cell];
            }
        }
        outputs.push(cell_major);
    }
    if at != bytes.len() {
        return Err("the answer has bytes past its tensors".to_owned());
    }
    Ok(outputs)
}

/// A stream read until one deadline, however its bytes come.
struct Within<'a> {
    stream: &'a UnixStream,
    until: Instant,
}

impl Read for Within<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        // macOS refuses the timeout (EINVAL) once the other end has sent its
        // last byte and closed; what it sent is still there to read, and a
        // closed socket never blocks, so read it anyway.
        let _ = self.stream.set_read_timeout(Some(left));
        let mut stream = self.stream;
        stream.read(buf)
    }
}

/// One ask on the socket at `socket`: `line`, then `bytes`; the answer's
/// line and the bytes after it, all within `wait`.
fn exchange(
    socket: &Path,
    line: &Value,
    bytes: &[u8],
    wait: Duration,
) -> Result<(Value, Vec<u8>), Failure> {
    let began = Instant::now();
    let failed = |why: String| Failure::Failed(why);
    let stream = UnixStream::connect(socket)
        .map_err(|error| failed(format!("{}: {error}", socket.display())))?;
    let until = began + wait;
    stream
        .set_write_timeout(Some(wait))
        .map_err(|error| failed(error.to_string()))?;
    let mut writer = &stream;
    writeln!(writer, "{line}")
        .and_then(|()| writer.write_all(bytes))
        .map_err(|error| failed(format!("ask: {error}")))?;
    let mut reader = BufReader::new(Within {
        stream: &stream,
        until,
    });
    let mut answer = String::new();
    (&mut reader)
        .take(MOST_LINE_BYTES)
        .read_line(&mut answer)
        .map_err(|error| failed(format!("answer: {error}")))?;
    if !answer.ends_with('\n') {
        return Err(failed("no whole answer line".to_owned()));
    }
    let answer: Value = serde_json::from_str(answer.trim_end())
        .map_err(|_| failed("an answer not JSON".to_owned()))?;
    if answer["ok"] != true {
        return Err(Failure::Refused(
            answer["code"].as_str().unwrap_or("refused").to_owned(),
        ));
    }
    let length = answer["bytes"]
        .as_u64()
        .filter(|length| *length <= MOST_ANSWER_BYTES)
        .ok_or_else(|| failed("an answer of no size, or too large".to_owned()))?;
    let mut tensors = vec![0u8; length as usize];
    reader
        .read_exact(&mut tensors)
        .map_err(|error| failed(format!("tensors: {error}")))?;
    Ok((answer, tensors))
}

/// Asks the socket at `socket` for one picture's faces, within `wait`.
pub fn ask(socket: &Path, picture: &Picture, wait: Duration) -> Result<Answer, Failure> {
    let began = Instant::now();
    let failed = |why: String| Failure::Failed(why);
    let (answer, bytes) = exchange(socket, &ask_line(), &frame_bytes(picture), wait)?;
    let tensors = answer["tensors"]
        .as_array()
        .ok_or_else(|| failed("an answer without tensors".to_owned()))?;
    let outputs = outputs_of(tensors, &bytes).map_err(failed)?;
    let faces = faces::decode(&outputs, LEAST_SCORE).map_err(|why| failed(why.to_owned()))?;
    Ok(Answer {
        faces,
        took: began.elapsed(),
    })
}

/// The ask's line for one mesh crop.
pub fn mesh_ask_line() -> Value {
    json!({"op": "mesh", "width": MESH_SIDE, "height": MESH_SIDE, "layout": "rgb_interleaved", "bytes": 3 * MESH_SIDE * MESH_SIDE})
}

/// A mesh crop (`mesh::crop`: 256 square, red, green, blue interleaved,
/// each value 0 to 1) as the bytes the NPU's mesh takes: each value times
/// 255, rounded.
pub fn crop_bytes(crop: &[f32]) -> Vec<u8> {
    crop.iter()
        .map(|&value| (value * 255.0).round().clamp(0.0, 255.0) as u8)
        .collect()
}

/// The NPU's landmarks for one crop, and how long the ask took.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshAnswer {
    pub landmarks: Vec<f32>,
    pub took: Duration,
}

/// The landmarks tensor an answer describes: `[1, 1434, 1, 1]`, the same
/// 1434 numbers in the same order as the CPU's mesh gives them.
pub fn landmarks_of(tensors: &[Value], bytes: &[u8]) -> Result<Vec<f32>, String> {
    let [described] = tensors else {
        return Err(format!("{} tensors, not 1", tensors.len()));
    };
    if described["dims"] != json!([1, MESH_NUMBERS, 1, 1]) {
        return Err(format!(
            "landmarks of {}, not [1, 1434, 1, 1]",
            described["dims"]
        ));
    }
    let numbers = dequantise(described, bytes)?;
    if numbers.len() != MESH_NUMBERS {
        return Err(format!(
            "{} landmark numbers, not {MESH_NUMBERS}",
            numbers.len()
        ));
    }
    Ok(numbers)
}

/// Asks the socket at `socket` for one crop's landmarks, within `wait`.
pub fn ask_mesh(socket: &Path, crop: &[f32], wait: Duration) -> Result<MeshAnswer, Failure> {
    let began = Instant::now();
    if crop.len() != 3 * MESH_SIDE * MESH_SIDE {
        return Err(Failure::Failed(format!("a crop of {} numbers", crop.len())));
    }
    let (answer, bytes) = exchange(socket, &mesh_ask_line(), &crop_bytes(crop), wait)?;
    let tensors = answer["tensors"]
        .as_array()
        .ok_or_else(|| Failure::Failed("an answer without tensors".to_owned()))?;
    let landmarks = landmarks_of(tensors, &bytes).map_err(Failure::Failed)?;
    Ok(MeshAnswer {
        landmarks,
        took: began.elapsed(),
    })
}

/// A face's eyes apart, in the pixels of the picture the detector ran on.
pub fn eye_distance(face: &Face) -> f32 {
    let (eye, other) = (face.marks[0], face.marks[1]);
    (other.0 - eye.0).hypot(other.1 - eye.1)
}

/// Two boxes' intersection over their union.
pub fn iou(a: &Face, b: &Face) -> f32 {
    let across = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
    let down = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
    let shared = across.max(0.0) * down.max(0.0);
    shared / (a.width * a.height + b.width * b.height - shared).max(1e-6)
}

/// Faces of `one` and `other` paired one to one, best overlap first, at
/// [`SAME_FACE_IOU`] or more: `(index in one, index in other, IoU)`.
pub fn pairs(one: &[Face], other: &[Face]) -> Vec<(usize, usize, f32)> {
    let mut all: Vec<(usize, usize, f32)> = one
        .iter()
        .enumerate()
        .flat_map(|(i, a)| {
            other
                .iter()
                .enumerate()
                .map(move |(j, b)| (i, j, iou(a, b)))
        })
        .filter(|(_, _, overlap)| *overlap >= SAME_FACE_IOU)
        .collect();
    all.sort_by(|a, b| b.2.total_cmp(&a.2));
    let (mut used_one, mut used_other) = (vec![false; one.len()], vec![false; other.len()]);
    let mut kept = Vec::new();
    for (i, j, overlap) in all {
        if !used_one[i] && !used_other[j] {
            used_one[i] = true;
            used_other[j] = true;
            kept.push((i, j, overlap));
        }
    }
    kept
}

/// The value at `share` (0.5, 0.95) of `times`, by nearest rank, in ms.
fn percentile(times: &[Duration], share: f64) -> Option<f64> {
    if times.is_empty() {
        return None;
    }
    let mut sorted: Vec<Duration> = times.to_vec();
    sorted.sort();
    let rank = ((share * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len());
    Some(sorted[rank - 1].as_secs_f64() * 1e3)
}

fn ms(value: Option<f64>) -> String {
    value.map_or("-".to_owned(), |ms| format!("{ms:.1}"))
}

/// How the CPU and the NPU agreed over one report's looks, and what `on`
/// fell back for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agreement {
    /// Looks both answered, compared.
    pub looks: u64,
    pub cpu_faces: u64,
    pub npu_faces: u64,
    /// Faces both found, the CPU's alone (missed by the NPU) and the NPU's
    /// alone (extra).
    pub found: u64,
    pub missed: u64,
    pub extra: u64,
    pub iou_sum: f64,
    pub iou_min: Option<f32>,
    /// Each mark's distance between the two, in the picture's pixels.
    pub drift_sum: f64,
    pub drift_marks: u64,
    pub drift_max: f32,
    pub cpu_times: Vec<Duration>,
    pub npu_times: Vec<Duration>,
    /// Looks the NPU gave nothing for, by why.
    pub failures: BTreeMap<String, u64>,
    /// `on`: looks answered by the NPU, and those the CPU answered instead.
    pub npu_looks: u64,
    pub fallbacks: u64,
}

impl Agreement {
    /// One look both answered: the CPU's faces and the NPU's.
    pub fn compare(&mut self, cpu: &[Face], npu: &[Face]) {
        self.looks += 1;
        self.cpu_faces += cpu.len() as u64;
        self.npu_faces += npu.len() as u64;
        let paired = pairs(cpu, npu);
        self.found += paired.len() as u64;
        self.missed += (cpu.len() - paired.len()) as u64;
        self.extra += (npu.len() - paired.len()) as u64;
        for (i, j, overlap) in paired {
            self.iou_sum += f64::from(overlap);
            self.iou_min = Some(self.iou_min.map_or(overlap, |min| min.min(overlap)));
            for (a, b) in cpu[i].marks.iter().zip(&npu[j].marks) {
                let drift = (a.0 - b.0).hypot(a.1 - b.1);
                self.drift_sum += f64::from(drift);
                self.drift_marks += 1;
                self.drift_max = self.drift_max.max(drift);
            }
        }
    }

    fn time(times: &mut Vec<Duration>, took: Duration) {
        if times.len() < MOST_TIMES {
            times.push(took);
        }
    }

    /// The report's journal line.
    pub fn line(&self, mode: Mode) -> String {
        let failures = if self.failures.is_empty() {
            "none".to_owned()
        } else {
            self.failures
                .iter()
                .map(|(why, count)| format!("{why} {count}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let cpu = format!(
            "CPU p50 {} p95 {} ms",
            ms(percentile(&self.cpu_times, 0.5)),
            ms(percentile(&self.cpu_times, 0.95))
        );
        let npu = format!(
            "NPU p50 {} p95 {} ms",
            ms(percentile(&self.npu_times, 0.5)),
            ms(percentile(&self.npu_times, 0.95))
        );
        match mode {
            Mode::On => format!(
                "{ENVIRONMENT}=on, last 10 s: {} looks by the NPU, {} fell back to the CPU (NPU failed: {failures}); {npu}, {cpu}",
                self.npu_looks, self.fallbacks
            ),
            _ => {
                let iou = if self.found == 0 {
                    "IoU -".to_owned()
                } else {
                    format!(
                        "IoU mean {:.3} min {:.3}",
                        self.iou_sum / self.found as f64,
                        self.iou_min.unwrap_or(0.0)
                    )
                };
                let drift = if self.drift_marks == 0 {
                    "landmark drift -".to_owned()
                } else {
                    format!(
                        "landmark drift mean {:.2} max {:.2} px",
                        self.drift_sum / self.drift_marks as f64,
                        self.drift_max
                    )
                };
                format!(
                    "{ENVIRONMENT}=shadow, last 10 s: {} looks compared, faces CPU {} NPU {}, both {}, missed by the NPU {}, extra {}, {iou}, {drift}; {cpu}, {npu}; NPU failed: {failures}",
                    self.looks, self.cpu_faces, self.npu_faces, self.found, self.missed, self.extra
                )
            }
        }
    }
}

/// How the CPU's and the NPU's meshes agreed over one report's faces, the
/// faces gated off to the CPU, and what `on` fell back for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshAgreement {
    /// Faces both meshed, compared.
    pub compared: u64,
    /// Each landmark's x-y distance between the two, in the crop's pixels.
    pub drift_sum: f64,
    pub drift_points: u64,
    pub drift_max: f32,
    /// `mouth_open`'s difference between the two.
    pub mouth_sum: f64,
    pub mouth_max: f32,
    /// Faces whose `mouth_open` differed by half the speaking bar or more.
    pub mouth_over_half_bar: u64,
    pub cpu_times: Vec<Duration>,
    pub npu_times: Vec<Duration>,
    /// Faces under [`MESH_LEAST_EYES_PX`], meshed on the CPU only.
    pub gated: u64,
    /// `on`: faces the NPU meshed, and those the CPU meshed instead.
    pub npu_faces: u64,
    pub fallbacks: u64,
    pub failures: BTreeMap<String, u64>,
}

impl MeshAgreement {
    /// One face both meshed: the CPU's landmarks and the NPU's.
    pub fn compare(&mut self, cpu: &[f32], npu: &[f32]) {
        self.compared += 1;
        for (a, b) in cpu.chunks_exact(3).zip(npu.chunks_exact(3)) {
            let drift = (a[0] - b[0]).hypot(a[1] - b[1]);
            self.drift_sum += f64::from(drift);
            self.drift_points += 1;
            self.drift_max = self.drift_max.max(drift);
        }
        if let (Some(a), Some(b)) = (crate::mesh::mouth_open(cpu), crate::mesh::mouth_open(npu)) {
            let difference = (a - b).abs();
            self.mouth_sum += f64::from(difference);
            self.mouth_max = self.mouth_max.max(difference);
            if difference >= crate::speaking::MESH_SPEAKING_AT / 2.0 {
                self.mouth_over_half_bar += 1;
            }
        }
    }

    /// The report's journal line.
    pub fn line(&self, mode: Mode) -> String {
        let failures = if self.failures.is_empty() {
            "none".to_owned()
        } else {
            self.failures
                .iter()
                .map(|(why, count)| format!("{why} {count}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let times = |label: &str, times: &[Duration]| {
            format!(
                "{label} p50 {} p95 {} ms",
                ms(percentile(times, 0.5)),
                ms(percentile(times, 0.95))
            )
        };
        let (cpu, npu) = (times("CPU", &self.cpu_times), times("NPU", &self.npu_times));
        let gated = format!(
            "{} faces under MESH_LEAST_EYES_PX ({MESH_LEAST_EYES_PX} px between the eyes) on the CPU",
            self.gated
        );
        match mode {
            Mode::On => format!(
                "{ENVIRONMENT}=on,mesh, last minute: {} faces meshed by the NPU, {} fell back to the CPU (NPU failed: {failures}), {gated}; {npu}, {cpu}",
                self.npu_faces, self.fallbacks
            ),
            _ => {
                let (drift, mouth) = if self.compared == 0 {
                    (
                        "landmark drift -".to_owned(),
                        "mouth_open difference -".to_owned(),
                    )
                } else {
                    (
                        format!(
                            "landmark drift mean {:.2} max {:.2} px",
                            self.drift_sum / self.drift_points.max(1) as f64,
                            self.drift_max
                        ),
                        format!(
                            "mouth_open difference mean {:.4} max {:.4} ({} at half the speaking bar or more)",
                            self.mouth_sum / self.compared as f64,
                            self.mouth_max,
                            self.mouth_over_half_bar
                        ),
                    )
                };
                format!(
                    "{ENVIRONMENT}=shadow,mesh, last minute: {} faces compared, {drift}, {mouth}; {cpu}, {npu}; {gated}; NPU failed: {failures}",
                    self.compared
                )
            }
        }
    }
}

/// Asks the NPU for a picture's faces.
pub type Asker = Box<dyn FnMut(&Picture) -> Result<Answer, Failure> + Send>;
/// Asks the NPU for a crop's landmarks.
pub type MeshAsker = Box<dyn FnMut(&[f32]) -> Result<MeshAnswer, Failure> + Send>;

/// The switch's state on the look's thread.
pub struct Npu {
    pub mode: Mode,
    asker: Asker,
    pub agreement: Agreement,
    said_at: Instant,
    /// With `,mesh`: the mesh's asker, its counts and their last report.
    mesh: Option<MeshAsker>,
    pub mesh_agreement: MeshAgreement,
    mesh_said_at: Instant,
    /// With `,print`: the print's asker, mode and counts.
    pub print: Option<print::Prints>,
}

impl Npu {
    /// From the switch: `None` when off, so the look is exactly as before.
    pub fn from_environment() -> Option<Self> {
        let switch =
            Switch::parse(std::env::var(ENVIRONMENT).ok().as_deref()).unwrap_or_else(|why| {
                eprintln!("lamp-eyes: {why}");
                Switch::OFF
            });
        if switch.mode == Mode::Off {
            return None;
        }
        eprintln!(
            "lamp-eyes: {ENVIRONMENT}={}{}: faces{} asked of the NPU at {SOCKET}{}",
            switch.mode.word(),
            if switch.mesh { ",mesh" } else { "" },
            if switch.mesh {
                format!(
                    " and the mesh of faces from MESH_LEAST_EYES_PX ({MESH_LEAST_EYES_PX} px between the eyes)"
                )
            } else {
                String::new()
            },
            if switch.mode == Mode::Shadow {
                ", the CPU's kept"
            } else {
                ", the CPU's when it fails"
            }
        );
        let socket = PathBuf::from(SOCKET);
        let npu = Self::new(
            switch.mode,
            Box::new({
                let socket = socket.clone();
                move |picture| ask(&socket, picture, WAIT)
            }),
            Instant::now(),
        );
        let npu = if switch.mesh {
            npu.with_mesh(Box::new({
                let socket = socket.clone();
                move |crop| ask_mesh(&socket, crop, WAIT)
            }))
        } else {
            npu
        };
        Some(match switch.print {
            Some(mode) => {
                eprintln!(
                    "lamp-eyes: {ENVIRONMENT} print={}: each recognition check's face printed by the NPU too{}; a print that may be kept (remembering, LAMP_REMEMBER_SPEAKER) is the CPU's",
                    mode.word(),
                    if mode == Mode::Shadow {
                        ", the CPU's print deciding"
                    } else {
                        ", the CPU's when it fails or the NPU's likeness is within PRINT_BORDER (0.005) of a bar"
                    }
                );
                npu.with_print(
                    mode,
                    Box::new(move |aligned| print::ask(&socket, aligned, WAIT)),
                )
            }
            None => npu,
        })
    }

    pub fn new(mode: Mode, asker: Asker, now: Instant) -> Self {
        Self {
            mode,
            asker,
            agreement: Agreement::default(),
            said_at: now,
            mesh: None,
            mesh_agreement: MeshAgreement::default(),
            mesh_said_at: now,
            print: None,
        }
    }

    /// With the print asked of the NPU too (`,print`), in its own mode.
    pub fn with_print(mut self, mode: Mode, asker: print::PrintAsker) -> Self {
        self.print = Some(print::Prints::new(mode, asker, self.said_at));
        self
    }

    /// Every minute with `,print`, the print's journal line.
    pub fn print_report(&mut self, now: Instant) -> Option<String> {
        self.print.as_mut().and_then(|prints| prints.report(now))
    }

    /// With the mesh asked of the NPU too (`,mesh`).
    pub fn with_mesh(mut self, asker: MeshAsker) -> Self {
        self.mesh = Some(asker);
        self
    }

    /// Whether the mesh goes to the NPU (`,mesh`).
    pub fn meshes(&self) -> bool {
        self.mesh.is_some()
    }

    /// One face's landmarks from its crop (`mesh::crop_of`), its eyes
    /// `eyes_px` apart in the picture. Without `,mesh`, or under
    /// [`MESH_LEAST_EYES_PX`] (counted), the CPU's mesh as before. `shadow`:
    /// the CPU's, the NPU's compared with them; `on`: the NPU's, or the
    /// CPU's when the NPU gave none.
    pub fn mesh_landmarks<E>(
        &mut self,
        eyes_px: f32,
        crop: Vec<f32>,
        cpu: impl FnOnce(Vec<f32>) -> Result<Vec<f32>, E>,
    ) -> Result<Vec<f32>, E> {
        let Some(asker) = self.mesh.as_mut() else {
            return cpu(crop);
        };
        // A distance that is not a number is under the floor too.
        if eyes_px.is_nan() || eyes_px < MESH_LEAST_EYES_PX {
            self.mesh_agreement.gated += 1;
            return cpu(crop);
        }
        let agreement = &mut self.mesh_agreement;
        let failed = |agreement: &mut MeshAgreement, failure: &Failure| {
            *agreement
                .failures
                .entry(failure.word().to_owned())
                .or_default() += 1;
        };
        match self.mode {
            Mode::Off => cpu(crop),
            Mode::Shadow => {
                let npu = asker(&crop);
                let began = Instant::now();
                let found = cpu(crop);
                let took = began.elapsed();
                if let Ok(found) = &found {
                    Agreement::time(&mut agreement.cpu_times, took);
                    match &npu {
                        Ok(answer) => {
                            Agreement::time(&mut agreement.npu_times, answer.took);
                            agreement.compare(found, &answer.landmarks);
                        }
                        Err(failure) => failed(agreement, failure),
                    }
                }
                found
            }
            Mode::On => match asker(&crop) {
                Ok(answer) => {
                    Agreement::time(&mut agreement.npu_times, answer.took);
                    agreement.npu_faces += 1;
                    Ok(answer.landmarks)
                }
                Err(failure) => {
                    failed(agreement, &failure);
                    agreement.fallbacks += 1;
                    let began = Instant::now();
                    let found = cpu(crop);
                    Agreement::time(&mut agreement.cpu_times, began.elapsed());
                    found
                }
            },
        }
    }

    /// Every [`MESH_REPORT_EVERY`], the mesh's journal line, and its counts
    /// begin again; nothing without `,mesh` or for a quiet minute.
    pub fn mesh_report(&mut self, now: Instant) -> Option<String> {
        if self.mesh.is_none()
            || now.saturating_duration_since(self.mesh_said_at) < MESH_REPORT_EVERY
        {
            return None;
        }
        self.mesh_said_at = now;
        let agreement = std::mem::take(&mut self.mesh_agreement);
        let quiet = agreement.compared == 0
            && agreement.gated == 0
            && agreement.npu_faces == 0
            && agreement.fallbacks == 0
            && agreement.failures.is_empty();
        (!quiet).then(|| agreement.line(self.mode))
    }

    /// The look's faces. `shadow`: the CPU's, the NPU's compared with
    /// them; `on`: the NPU's, or the CPU's when the NPU gave none.
    pub fn find<E>(
        &mut self,
        picture: &Picture,
        cpu: impl FnOnce(&Picture) -> Result<Vec<Face>, E>,
    ) -> Result<Vec<Face>, E> {
        match self.mode {
            Mode::Off => cpu(picture),
            Mode::Shadow => {
                let npu = (self.asker)(picture);
                let began = Instant::now();
                let found = cpu(picture);
                let took = began.elapsed();
                if let Ok(found) = &found {
                    Agreement::time(&mut self.agreement.cpu_times, took);
                    match &npu {
                        Ok(answer) => {
                            Agreement::time(&mut self.agreement.npu_times, answer.took);
                            self.agreement.compare(found, &answer.faces);
                        }
                        Err(failure) => self.failed(failure),
                    }
                }
                found
            }
            Mode::On => match (self.asker)(picture) {
                Ok(answer) => {
                    Agreement::time(&mut self.agreement.npu_times, answer.took);
                    self.agreement.npu_looks += 1;
                    Ok(answer.faces)
                }
                Err(failure) => {
                    self.failed(&failure);
                    self.agreement.fallbacks += 1;
                    let began = Instant::now();
                    let found = cpu(picture);
                    Agreement::time(&mut self.agreement.cpu_times, began.elapsed());
                    found
                }
            },
        }
    }

    fn failed(&mut self, failure: &Failure) {
        *self
            .agreement
            .failures
            .entry(failure.word().to_owned())
            .or_default() += 1;
    }

    /// Every [`REPORT_EVERY`], the journal's line, and the counts begin
    /// again; nothing in between, and nothing for a quiet 10 s.
    pub fn report(&mut self, now: Instant) -> Option<String> {
        if now.saturating_duration_since(self.said_at) < REPORT_EVERY {
            return None;
        }
        self.said_at = now;
        let agreement = std::mem::take(&mut self.agreement);
        let quiet = agreement.looks == 0
            && agreement.npu_looks == 0
            && agreement.fallbacks == 0
            && agreement.failures.is_empty();
        (!quiet).then(|| agreement.line(self.mode))
    }
}

pub mod print;

#[cfg(test)]
mod tests;
