//! `faces`: the eyes' face detector on the NPU (#8964), for lamp-eyes alone.
//!
//! YuNet (2023mar) converted for the A733's NPU at the eyes' fixed input,
//! 320x256, B, G, R in planes, as `lamp_eyes::picture` makes it, int16
//! dynamic fixed point inside, u8 in (`docs/npu.md`, "faces"). It runs on a
//! socket of its own (`--faces-socket`), never the JSON-line one: one frame
//! is 245,760 bytes, past that socket's line in base64. Its model is pinned
//! here by its size and SHA-256 and checked at each load. In the product
//! it comes from the Store as `pose`'s does ([`Origin::Store`]: the same
//! host, signature and keys, kept in `<state>/models/faces/`), fetched
//! while `LAMP_EYES_NPU` ([`SWITCH`]) asks for it and none is kept; for
//! development, a file given by path (`--faces-model`). No crop: the eyes'
//! own planes go in as they are.
//!
//! One ask per connection:
//!
//! - the ask: one JSON line, [`ask_line`], then exactly [`FRAME_BYTES`]
//!   bytes;
//! - the answer: one JSON line, `{"ok":true,"op":"faces","model",
//!   "ms":{"input","npu"},"tensors":[{"dims","format","quant"}…12],
//!   "bytes":N}`, then exactly N bytes, the twelve raw output tensors one
//!   after another in that order (YuNet's own: cls, obj, bbox and kps at
//!   strides 8, 16 and 32), each `[1, C, H, W]` and little-endian; or one
//!   line `{"ok":false,"code","why","retry_ms"?}` and nothing after it,
//!   `code` one of `private`, `rate`, `busy`, `unavailable`, `bad_request`.
//!
//! The raw tensors go back, not faces: the eyes decode them with
//! `lamp_eyes::faces::decode`, the same function their CPU detector's
//! outputs go through, so one decode (prior cells, score 0.6, NMS 0.3, the
//! sanity checks) serves both and can never drift apart; the NPU service
//! stays a runner that knows no YuNet. The cost is 53,760 bytes back
//! instead of a few hundred, well under a millisecond on a local socket.
//!
//! With `--faces-mesh-model` the same socket also answers `mesh` (#8964):
//! Face Mesh V2 (the eyes' `--mouth-model`), converted at its 256x256
//! input, int16 inside, u8 in: [`mesh_ask_line`], then the crop's
//! [`MESH_BYTES`] bytes as `lamp_eyes::mesh::crop` cuts it (red, green,
//! blue interleaved, each value times 255, rounded); the answer is the one
//! landmarks tensor, `[1, 1434, 1, 1]`, 478 points' x, y and z in the
//! crop's pixels, which the eyes read as the CPU's mesh gives them. Its own
//! pinned file (from the Store's `mesh` folder with `,mesh` in the switch,
//! or by path) and its own heat budget (`Config::mesh_each`); the same
//! peer check, privacy rule, framing and thread as `faces`.
//!
//! With `,print` in the switch (its model from the Store's `print` folder)
//! or `--faces-print-model`, the same socket also answers `print` (#8964):
//! SFace (the eyes' `--recogniser`), int16 inside, its input half floats:
//! [`print_ask_line`], then the aligned face's [`PRINT_BYTES`] bytes as
//! `lamp_eyes::who::align` gives them, 37,632 little-endian f32 values,
//! red, green and blue planes, each 0..255. Each value is checked (a number,
//! 0..255 within [`PRINT_SLACK`], clamped) and made the nearest half float
//! here ([`half_frame`]), so the
//! fractions of the bilinear crop reach the network: bytes would round them,
//! and that rounding alone moves a likeness by up to 0.04 (`docs/npu.md`,
//! "print"). The answer is the one tensor, `fc1`, `[1, 128]`: the print
//! before it is made of length one, which the eyes do as for the CPU's. Its
//! own pinned file and heat budget (`Config::print_each`); the same peer
//! check, privacy rule, framing and thread as `faces`.
//!
//! Only `lamp-eyes.service` run as `lampos` may ask, as the kernel names
//! the connector (`SO_PEERCRED` and its cgroup); any other is closed
//! unanswered and counted. Its own heat budget (`Config::each`), apart from
//! apps' `pose`; refused while the lamp is private, read at the ask and
//! again after the run, as `pose` is. Bounded: the socket is served on one
//! thread, one ask at a time, so one frame is in flight at most; an ask has
//! [`WAIT`] for all its bytes; a run past [`RUN_DEADLINE`] has hung and the
//! watchdog ends the process, as for `pose`.
use crate::{
    engine::{Backend, Format, Input, LoadError, Net, Quant, Tensor},
    looks_first::{self, LooksFirst, Plan, Turns, Waiting},
    model::{ModelManifest, Source, Store},
    service::{Channels, Conditions, Keys, Refused, Spawn},
};
use lamp_msgs::HeatLevel;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError, TryLockError,
        atomic::{AtomicU64, Ordering},
        mpsc::{SyncSender, TrySendError},
    },
    time::{Duration, Instant},
};

/// The op's name, on the ask and the answer.
pub const OP: &str = "faces";
/// The converted model's file, as `training/npu-yunet/` makes it.
pub const MODEL_FILE: &str = "yunet_2023mar_320x256_int16.nb";
/// Its exact size and SHA-256: any other file is refused at its load.
pub const MODEL_BYTES: u64 = 208_480;
pub const MODEL_SHA256: &str = "b51681db39c65ca83d9ca0539713b66292011e8bac146affe692ed5610cae291";
/// The frame the model takes: the eyes' working picture.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 256;
pub const FRAME_BYTES: usize = 3 * WIDTH * HEIGHT;
/// Its layout: three planes of bytes, blue, green, red (OpenCV's order).
pub const LAYOUT: &str = "bgr_planar";
/// YuNet's twelve outputs.
pub const OUTPUTS: usize = 12;
/// The one unit that may ask, run as `lampos`.
pub const EYES_UNIT: &str = "lamp-eyes.service";
/// The longest ask line read.
pub const MOST_LINE_BYTES: u64 = 1024;
/// How long one asker has for its whole ask, line and frame.
pub const WAIT: Duration = Duration::from_millis(500);
/// A run longer than this has hung (one takes about 2 ms on lamp-6baf):
/// the watchdog ends the process.
pub const RUN_DEADLINE: Duration = Duration::from_secs(2);

/// The mesh's op, its converted model and its pin: the hard-calibrated
/// int16 conversion (`training/npu-yunet/`, mesh), the one with headroom
/// for small, dim and turned faces.
pub const MESH_OP: &str = "mesh";
pub const MESH_MODEL_FILE: &str = "face_mesh_v2_256_int16_hard.nb";
pub const MESH_MODEL_BYTES: u64 = 2_087_360;
pub const MESH_MODEL_SHA256: &str =
    "da9102e9a7227314c8308ae71f9275449a3b390713bc5b265d14e3a3ad5c3352";
/// The mesh's crop: 256 square, red, green, blue interleaved.
pub const MESH_SIDE: usize = 256;
pub const MESH_BYTES: usize = 3 * MESH_SIDE * MESH_SIDE;
pub const MESH_LAYOUT: &str = "rgb_interleaved";
/// The mesh's one output, its landmarks.
pub const MESH_OUTPUTS: usize = 1;

/// The print's op, its converted model and its pin: SFace, int16 inside,
/// its input half floats (`training/npu-yunet/`, the face print).
pub const PRINT_OP: &str = "print";
pub const PRINT_MODEL_FILE: &str = "face_recognition_sface_112_int16_f16in.nb";
pub const PRINT_MODEL_BYTES: u64 = 16_334_640;
pub const PRINT_MODEL_SHA256: &str =
    "d16976172f70aa009f7c022128d2a3b2aaec094315dba45c595dd8353365041c";
/// The aligned face: 112 square, red, green and blue planes, as f32 values
/// 0..255 on the wire (`who::align`'s own).
pub const PRINT_SIDE: usize = 112;
pub const PRINT_VALUES: usize = 3 * PRINT_SIDE * PRINT_SIDE;
pub const PRINT_BYTES: usize = 4 * PRINT_VALUES;
pub const PRINT_LAYOUT: &str = "rgb_planar_f32";
/// The print's one output, `fc1`.
pub const PRINT_OUTPUTS: usize = 1;

/// Light-ASD's visual encoder (#9157): its op, its converted model (the
/// authors' Conv3d, fine-tuned on 14 AMI meetings cut as the lamp cuts
/// frames, int16 inside; `training/npu-yunet/convert_asd.sh`) and its pin.
pub const ASD_VISUAL_OP: &str = "asd_visual";
pub const ASD_VISUAL_MODEL_FILE: &str = "asd_visual_conv3d_int16.nb";
pub const ASD_VISUAL_MODEL_BYTES: u64 = 24_684_624;
pub const ASD_VISUAL_MODEL_SHA256: &str =
    "d453045d2591532b3bad26d760b358a0e06f621b090de73c608a5d2470d86f8f";
/// One second of a face: 25 grey crops, 112 square, as f32 values already
/// normalised as Light-ASD takes them (`(x / 255 - 0.4161) / 0.1688`).
pub const ASD_FRAMES: usize = 25;
pub const ASD_SIDE: usize = 112;
pub const ASD_VISUAL_VALUES: usize = ASD_FRAMES * ASD_SIDE * ASD_SIDE;
pub const ASD_VISUAL_BYTES: usize = 4 * ASD_VISUAL_VALUES;
pub const ASD_VISUAL_LAYOUT: &str = "gray_f32";
/// The visual input's dynamic fixed point, as the conversion fixed it
/// (`asd_visual_conv3d_int16.nbg_meta.json`: fl 13).
pub const ASD_VISUAL_POS: i32 = 13;
/// Light-ASD's audio encoder: its op, model and pin.
pub const ASD_AUDIO_OP: &str = "asd_audio";
pub const ASD_AUDIO_MODEL_FILE: &str = "asd_audio_int16.nb";
pub const ASD_AUDIO_MODEL_BYTES: u64 = 529_264;
pub const ASD_AUDIO_MODEL_SHA256: &str =
    "3dc7122c5540f4e053031da54fa898cdb9aa14cc889da8018f220fc1becdd846";
/// The same second's sound: 100 frames of 13 MFCCs, cepstrum-major
/// (`[1, 1, 13, 100]`), f32.
pub const ASD_MFCC: usize = 13;
pub const ASD_MFCC_FRAMES: usize = 100;
pub const ASD_AUDIO_VALUES: usize = ASD_MFCC * ASD_MFCC_FRAMES;
pub const ASD_AUDIO_BYTES: usize = 4 * ASD_AUDIO_VALUES;
pub const ASD_AUDIO_LAYOUT: &str = "f32";
/// The audio input's dynamic fixed point (fl 8).
pub const ASD_AUDIO_POS: i32 = 8;
/// Each encoder's answer: 25 frames of 128 features, sent as f32.
pub const ASD_FEATURES: usize = 128;
pub const ASD_ANSWER_SHAPE: [usize; 2] = [ASD_FRAMES, ASD_FEATURES];

/// How each model's outputs are read, as its Store manifest's `head` says
/// (`model::heads_for`): YuNet's twelve raw tensors, decoded by the eyes;
/// Face Mesh V2's 1434 landmark numbers.
pub const HEAD: &str = "yunet";
pub const MESH_HEAD: &str = "face-mesh-v2";
/// SFace's 128 numbers (`fc1`), made of length one by the eyes.
pub const PRINT_HEAD: &str = "sface";
/// Light-ASD's two encoders' 25 x 128 features, read by the eyes' GRUs.
pub const ASD_VISUAL_HEAD: &str = "light-asd-visual";
pub const ASD_AUDIO_HEAD: &str = "light-asd-audio";

/// The eyes' switch, read here too (the same line in lamp-npu.service and
/// lamp-eyes.service): with `shadow` or `on` the Store's `faces` model is
/// fetched and served, with `,mesh` after either the `mesh` model too,
/// with `,print` (or `,print=shadow`) the `print` model, and with `,asd`
/// Light-ASD's two encoders (#9157).
pub const SWITCH: &str = "LAMP_EYES_NPU";

/// What [`SWITCH`] asks of lamp-npu, read as lamp-eyes reads it
/// (`lamp_eyes::npu::Switch`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub faces: bool,
    pub mesh: bool,
    pub print: bool,
    pub asd: bool,
}

impl Wanted {
    pub const OFF: Self = Self {
        faces: false,
        mesh: false,
        print: false,
        asd: false,
    };

    /// `shadow` or `on`: faces; then any of `,mesh`, `,print` or
    /// `,print=shadow`, and `,asd`, each once, in any order
    /// (`on,mesh,print,asd`): those too. Unset, empty or `off` is off;
    /// anything else is off and said, as the eyes say it.
    pub fn parse(value: Option<&str>) -> Result<Self, String> {
        let refused = || {
            format!(
                "{SWITCH}={:?} is not off, or shadow or on with ,mesh, ,print or ,print=shadow, and ,asd: off",
                value.unwrap_or("")
            )
        };
        let mut parts = value.unwrap_or("").split(',');
        let mut wanted = match parts.next() {
            None | Some("" | "off") => Self::OFF,
            Some("shadow" | "on") => Self {
                faces: true,
                ..Self::OFF
            },
            Some(_) => return Err(refused()),
        };
        for part in parts {
            match part {
                _ if !wanted.faces => return Err(refused()),
                "mesh" if !wanted.mesh => wanted.mesh = true,
                "print" | "print=shadow" if !wanted.print => wanted.print = true,
                "asd" if !wanted.asd => wanted.asd = true,
                _ => return Err(refused()),
            }
        }
        Ok(wanted)
    }
}

/// Where a model of `faces`, `mesh` or `print` comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// A file copied by hand, for development (`--faces-model`,
    /// `--faces-mesh-model`, `--faces-print-model`).
    Path(PathBuf),
    /// The Store, as `pose`'s model comes: `<base>/<op>/<board>/`, its
    /// signature checked with the Store's keys and its file with its
    /// manifest's SHA-256, kept in `<state>/models/<op>/`; and the pin
    /// below on top, so only the model measured for this build is run.
    Store,
}

/// The ask's line for a frame of [`FRAME_BYTES`].
pub fn ask_line() -> Value {
    json!({"op": OP, "width": WIDTH, "height": HEIGHT, "layout": LAYOUT, "bytes": FRAME_BYTES})
}

/// [`ask_line`], saying the eyes' next look is due `next_ms` after it
/// ([`NEXT_MS`]).
pub fn ask_line_next(next_ms: u64) -> Value {
    let mut line = ask_line();
    line[NEXT_MS] = json!(next_ms);
    line
}

/// [`ask_line_next`], from eyes that take a share ([`SHARES`]).
pub fn ask_line_shares(next_ms: u64) -> Value {
    let mut line = ask_line_next(next_ms);
    line[SHARES] = json!(true);
    line
}

/// The ask's line for a mesh crop of [`MESH_BYTES`].
pub fn mesh_ask_line() -> Value {
    json!({"op": MESH_OP, "width": MESH_SIDE, "height": MESH_SIDE, "layout": MESH_LAYOUT, "bytes": MESH_BYTES})
}

/// The ask's line for an aligned face of [`PRINT_BYTES`].
pub fn print_ask_line() -> Value {
    json!({"op": PRINT_OP, "width": PRINT_SIDE, "height": PRINT_SIDE, "layout": PRINT_LAYOUT, "bytes": PRINT_BYTES})
}

/// The ask's line for one second of a face's crops, [`ASD_VISUAL_BYTES`].
pub fn asd_visual_ask_line() -> Value {
    json!({"op": ASD_VISUAL_OP, "frames": ASD_FRAMES, "width": ASD_SIDE, "height": ASD_SIDE, "layout": ASD_VISUAL_LAYOUT, "bytes": ASD_VISUAL_BYTES})
}

/// The ask's line for one second's MFCCs, [`ASD_AUDIO_BYTES`].
pub fn asd_audio_ask_line() -> Value {
    json!({"op": ASD_AUDIO_OP, "mfcc": ASD_MFCC, "frames": ASD_MFCC_FRAMES, "layout": ASD_AUDIO_LAYOUT, "bytes": ASD_AUDIO_BYTES})
}

/// One op the socket answers: its line's fields, the input its model must
/// take, how the asked bytes become that input, how many outputs it gives
/// and how they go back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    pub op: &'static str,
    /// The line's number fields besides `bytes`, each as it must be
    /// (`width` and `height` for a frame).
    pub line: &'static [(&'static str, usize)],
    pub layout: &'static str,
    pub bytes: usize,
    pub input: Input,
    /// How the asked bytes become the model's input.
    pub convert: Convert,
    pub outputs: usize,
    /// How the outputs go back.
    pub answer: Answered,
    /// A look's op (`faces`, `mesh`, `print`): served on the socket's own
    /// thread and never queued for the NPU behind Light-ASD. The NPU runs
    /// one network at a time (on lamp-6baf a YuNet run asked during the
    /// visual encoder's waited for it, up to 0.4 s), so while an encoder
    /// runs a look's ask is answered `busy` at once, which the eyes take as
    /// "the CPU for this look", never against their breaker. Light-ASD's
    /// two are served on a thread of their own and wait for the NPU.
    pub first: bool,
    /// How many runs the heat budget lets through in each of its windows:
    /// two for the visual encoder (one each for up to two faces a second),
    /// one for any other.
    pub per_window: usize,
}

/// How an ask's bytes become the model's input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Convert {
    /// As they are (a frame of bytes).
    AsAsked,
    /// f32 values made half floats ([`half_frame`]): the print.
    F32ToHalf,
    /// f32 values made int16 dynamic fixed point at `pos`
    /// ([`dfp16_frame`]): Light-ASD's encoders.
    F32ToDfp16 { pos: i32 },
}

/// How an op's outputs go back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answered {
    /// Each raw tensor with its dims, format and quantisation, one after
    /// another ([`encode`]): the eyes read them as their CPU's.
    Tensors,
    /// The one output read back through its quantisation as little-endian
    /// f32, `shape` (outermost first) on the line: Light-ASD's features.
    F32 { shape: [usize; 2] },
}

/// YuNet's: the eyes' 320x256 picture in planes.
pub const DETECTOR: Spec = Spec {
    op: OP,
    line: &[("width", WIDTH), ("height", HEIGHT)],
    layout: LAYOUT,
    bytes: FRAME_BYTES,
    input: Input {
        width: WIDTH,
        height: HEIGHT,
        planar: true,
        half: false,
        raw: None,
    },
    convert: Convert::AsAsked,
    outputs: OUTPUTS,
    answer: Answered::Tensors,
    first: true,
    per_window: 1,
};

/// Face Mesh V2's: the eyes' 256 square crop, interleaved.
pub const MESH: Spec = Spec {
    op: MESH_OP,
    line: &[("width", MESH_SIDE), ("height", MESH_SIDE)],
    layout: MESH_LAYOUT,
    bytes: MESH_BYTES,
    input: Input {
        width: MESH_SIDE,
        height: MESH_SIDE,
        planar: false,
        half: false,
        raw: None,
    },
    convert: Convert::AsAsked,
    outputs: MESH_OUTPUTS,
    answer: Answered::Tensors,
    first: true,
    per_window: 1,
};

/// SFace's: the eyes' aligned face, f32 values on the wire, half floats in
/// planes to the model.
pub const PRINT: Spec = Spec {
    op: PRINT_OP,
    line: &[("width", PRINT_SIDE), ("height", PRINT_SIDE)],
    layout: PRINT_LAYOUT,
    bytes: PRINT_BYTES,
    input: Input {
        width: PRINT_SIDE,
        height: PRINT_SIDE,
        planar: true,
        half: true,
        raw: None,
    },
    convert: Convert::F32ToHalf,
    outputs: PRINT_OUTPUTS,
    answer: Answered::Tensors,
    first: true,
    per_window: 1,
};

/// Light-ASD's visual encoder's: one second of a face, 25 normalised grey
/// crops as f32 on the wire, int16 at fl 13 to the model.
pub const ASD_VISUAL: Spec = Spec {
    op: ASD_VISUAL_OP,
    line: &[
        ("frames", ASD_FRAMES),
        ("width", ASD_SIDE),
        ("height", ASD_SIDE),
    ],
    layout: ASD_VISUAL_LAYOUT,
    bytes: ASD_VISUAL_BYTES,
    input: Input::raw(ASD_VISUAL_VALUES, ASD_VISUAL_POS),
    convert: Convert::F32ToDfp16 {
        pos: ASD_VISUAL_POS,
    },
    outputs: 1,
    answer: Answered::F32 {
        shape: ASD_ANSWER_SHAPE,
    },
    first: false,
    per_window: 2,
};

/// Light-ASD's audio encoder's: the same second's 13 x 100 MFCCs as f32 on
/// the wire, int16 at fl 8 to the model.
pub const ASD_AUDIO: Spec = Spec {
    op: ASD_AUDIO_OP,
    line: &[("mfcc", ASD_MFCC), ("frames", ASD_MFCC_FRAMES)],
    layout: ASD_AUDIO_LAYOUT,
    bytes: ASD_AUDIO_BYTES,
    input: Input::raw(ASD_AUDIO_VALUES, ASD_AUDIO_POS),
    convert: Convert::F32ToDfp16 { pos: ASD_AUDIO_POS },
    outputs: 1,
    answer: Answered::F32 {
        shape: ASD_ANSWER_SHAPE,
    },
    first: false,
    per_window: 1,
};

/// How far past 0 and 255 an aligned face's value may be and still be
/// taken, clamped: `who::align`'s bilinear sums overshoot by float error
/// (255.00002 in 1,381 of 2,635 recorded faces on lamp-6baf, 5 Dec).
pub const PRINT_SLACK: f32 = 0.5;

/// An aligned face's f32 values (little-endian) as the model's half floats
/// (little-endian), each clamped to 0..255 and the nearest half; a value
/// that is not a number, or more than [`PRINT_SLACK`] past 0 or 255, is
/// refused, as no aligned face holds one.
pub fn half_frame(values: &[u8]) -> Result<Vec<u8>, String> {
    if !values.len().is_multiple_of(4) {
        return Err(format!("{} bytes are not f32 values", values.len()));
    }
    let mut half = Vec::with_capacity(values.len() / 2);
    for (index, value) in values.chunks_exact(4).enumerate() {
        let value = f32::from_le_bytes([value[0], value[1], value[2], value[3]]);
        if !(-PRINT_SLACK..=255.0 + PRINT_SLACK).contains(&value) {
            return Err(format!(
                "value {index} is {value}, not 0 to 255 (within {PRINT_SLACK})"
            ));
        }
        half.extend_from_slice(&crate::engine::f16_bits(value.clamp(0.0, 255.0)).to_le_bytes());
    }
    Ok(half)
}

/// f32 values (little-endian) as the model's int16 dynamic fixed point at
/// `pos` (little-endian): times `2^pos`, rounded, clamped to int16's range
/// ([`crate::engine::dfp16`]). A value that is not a number is refused;
/// one past the range the conversion calibrated is clamped, as the
/// converter's own simulation does.
pub fn dfp16_frame(values: &[u8], pos: i32) -> Result<Vec<u8>, String> {
    if !values.len().is_multiple_of(4) {
        return Err(format!("{} bytes are not f32 values", values.len()));
    }
    let mut out = Vec::with_capacity(values.len() / 2);
    for (index, value) in values.chunks_exact(4).enumerate() {
        let value = f32::from_le_bytes([value[0], value[1], value[2], value[3]]);
        if !value.is_finite() {
            return Err(format!("value {index} is {value}, not a number"));
        }
        out.extend_from_slice(&crate::engine::dfp16(value, pos).to_le_bytes());
    }
    Ok(out)
}

/// The one output tensor read back through its quantisation as
/// little-endian f32 values, if it holds `shape`'s count of numbers.
pub fn f32_answer(tensor: &Tensor, shape: [usize; 2]) -> Result<Vec<u8>, String> {
    let count = shape[0] * shape[1];
    if tensor.len() != count {
        return Err(format!(
            "the model gave {} numbers, not {count} ({}x{})",
            tensor.len(),
            shape[0],
            shape[1]
        ));
    }
    Ok((0..count)
        .flat_map(|i| tensor.at(i).to_le_bytes())
        .collect())
}

/// What `faces` is set to.
#[derive(Clone, Debug)]
pub struct Config {
    /// The shortest time between two runs, at ok, warm and hot: 10, 4 and
    /// 1 a second. The eyes look at most 4 times a second with a face.
    pub each: [Duration; 3],
    /// After a load that failed, the wait before the next; and after a
    /// Store fetch that failed, the first wait, doubled each time up to
    /// `most_retry`, as `pose`'s fetch waits (30 s to 30 minutes).
    pub retry: Duration,
    pub most_retry: Duration,
    /// [`RUN_DEADLINE`].
    pub run_deadline: Duration,
    /// The model's size and SHA-256: [`MODEL_BYTES`] and [`MODEL_SHA256`]
    /// (the tests pin a file of their own).
    pub model_bytes: u64,
    pub model_sha256: String,
    /// The mesh's own budget at ok, warm and hot: 20, 8 and 2 a second
    /// (the eyes mesh up to three faces a look, four looks a second).
    pub mesh_each: [Duration; 3],
    /// The mesh model's size and SHA-256: [`MESH_MODEL_BYTES`] and
    /// [`MESH_MODEL_SHA256`].
    pub mesh_bytes: u64,
    pub mesh_sha256: String,
    /// The print's own budget at ok, warm and hot: 4, 2 and one each 2 s
    /// (the eyes print at most about two faces a second: the 2 s check and
    /// the 0.5 s refound and unsure ones).
    pub print_each: [Duration; 3],
    /// The print model's size and SHA-256: [`PRINT_MODEL_BYTES`] and
    /// [`PRINT_MODEL_SHA256`].
    pub print_bytes: u64,
    pub print_sha256: String,
    /// Light-ASD's encoders' own budget, each, at ok, warm and hot: one
    /// window each 250 ms, 1 s and 5 s, the visual encoder's holding two
    /// runs (one for each of up to two faces) and the audio encoder's one
    /// (the eyes ask each once a second of a heard line; a visual run takes
    /// about 0.3 s on lamp-6baf).
    pub asd_each: [Duration; 3],
    /// The two models' sizes and SHA-256s: [`ASD_VISUAL_MODEL_BYTES`],
    /// [`ASD_VISUAL_MODEL_SHA256`], [`ASD_AUDIO_MODEL_BYTES`] and
    /// [`ASD_AUDIO_MODEL_SHA256`].
    pub asd_visual_bytes: u64,
    pub asd_visual_sha256: String,
    pub asd_audio_bytes: u64,
    pub asd_audio_sha256: String,
    /// Looks first ([`looks_first`], `LAMP_NPU_LOOKS_FIRST`, #9157): `None`
    /// is off, a look finding an encoder running `busy` at once and an
    /// encoder run as it comes.
    pub looks_first: Option<LooksFirst>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            each: [
                Duration::from_millis(100),
                Duration::from_millis(250),
                Duration::from_secs(1),
            ],
            retry: Duration::from_secs(30),
            most_retry: Duration::from_secs(30 * 60),
            run_deadline: RUN_DEADLINE,
            model_bytes: MODEL_BYTES,
            model_sha256: MODEL_SHA256.to_owned(),
            mesh_each: [
                Duration::from_millis(50),
                Duration::from_millis(125),
                Duration::from_millis(500),
            ],
            mesh_bytes: MESH_MODEL_BYTES,
            mesh_sha256: MESH_MODEL_SHA256.to_owned(),
            print_each: [
                Duration::from_millis(250),
                Duration::from_millis(500),
                Duration::from_secs(2),
            ],
            print_bytes: PRINT_MODEL_BYTES,
            print_sha256: PRINT_MODEL_SHA256.to_owned(),
            asd_each: [
                Duration::from_millis(250),
                Duration::from_secs(1),
                Duration::from_secs(5),
            ],
            asd_visual_bytes: ASD_VISUAL_MODEL_BYTES,
            asd_visual_sha256: ASD_VISUAL_MODEL_SHA256.to_owned(),
            asd_audio_bytes: ASD_AUDIO_MODEL_BYTES,
            asd_audio_sha256: ASD_AUDIO_MODEL_SHA256.to_owned(),
            looks_first: None,
        }
    }
}

/// The settings `lamp-npu serve` takes for `faces`.
///
/// - No `--faces-socket`: no second socket, nothing of this runs.
/// - The product: `--faces-socket` alone. `faces` runs only while
///   [`SWITCH`] asks for it (`shadow` or `on`), its model from the Store,
///   `mesh` beside it with `,mesh` and `print` with `,print`; with the
///   switch off nothing of this runs (no socket, no fetch, no file).
/// - Development: `--faces-socket` with `--faces-model PATH` (and
///   `--faces-mesh-model PATH` for `mesh`, `--faces-print-model PATH` for
///   `print`), files copied by hand; the flags alone decide, as before the
///   Store. `--faces-mesh-model` or `--faces-print-model` without
///   `--faces-model`, or any without `--faces-socket`, is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub socket: PathBuf,
    pub model: Origin,
    pub mesh_model: Option<Origin>,
    pub print_model: Option<Origin>,
    /// Light-ASD's two encoders (#9157), both or neither: from the Store
    /// with `,asd` in the switch, or by path ([`Settings::with_asd_paths`]).
    pub asd_models: Option<(Origin, Origin)>,
}

impl Settings {
    pub fn from_flags(
        socket: Option<&str>,
        model: Option<&str>,
        mesh_model: Option<&str>,
        print_model: Option<&str>,
        wanted: Wanted,
    ) -> Result<Option<Self>, String> {
        let by_path = |path: Option<&str>| path.map(|path| Origin::Path(path.into()));
        match (socket, model) {
            (None, None) if mesh_model.is_none() && print_model.is_none() => Ok(None),
            (None, _) => Err(
                "--faces-model, --faces-mesh-model and --faces-print-model need --faces-socket"
                    .to_owned(),
            ),
            (Some(socket), Some(model)) => Ok(Some(Self {
                socket: socket.into(),
                model: Origin::Path(model.into()),
                mesh_model: by_path(mesh_model),
                print_model: by_path(print_model),
                asd_models: None,
            })),
            (Some(_), None) if mesh_model.is_some() || print_model.is_some() => Err(
                "--faces-mesh-model and --faces-print-model need --faces-model (from the Store, give none)"
                    .to_owned(),
            ),
            (Some(socket), None) => Ok(wanted.faces.then(|| Self {
                socket: socket.into(),
                model: Origin::Store,
                mesh_model: wanted.mesh.then_some(Origin::Store),
                print_model: wanted.print.then_some(Origin::Store),
                asd_models: wanted.asd.then_some((Origin::Store, Origin::Store)),
            })),
        }
    }

    /// Light-ASD's two encoders by path, for development
    /// (`--faces-asd-visual-model` and `--faces-asd-audio-model`): both or
    /// neither, and only beside `faces`' own model by path. Neither given:
    /// the settings as they are.
    pub fn with_asd_paths(
        settings: Option<Self>,
        visual: Option<&str>,
        audio: Option<&str>,
    ) -> Result<Option<Self>, String> {
        match (visual, audio) {
            (None, None) => Ok(settings),
            (Some(visual), Some(audio)) => match settings {
                Some(mut settings) if matches!(settings.model, Origin::Path(_)) => {
                    settings.asd_models = Some((
                        Origin::Path(visual.into()),
                        Origin::Path(audio.into()),
                    ));
                    Ok(Some(settings))
                }
                _ => Err(
                    "--faces-asd-visual-model and --faces-asd-audio-model need --faces-socket and --faces-model"
                        .to_owned(),
                ),
            },
            _ => Err(
                "--faces-asd-visual-model and --faces-asd-audio-model go together".to_owned(),
            ),
        }
    }

    /// Whether any of its models comes from the Store.
    pub fn from_store(&self) -> bool {
        self.model == Origin::Store
            || self.mesh_model == Some(Origin::Store)
            || self.print_model == Some(Origin::Store)
            || matches!(
                self.asd_models,
                Some((Origin::Store, _) | (_, Origin::Store))
            )
    }
}

/// The Store, for a model that comes from it ([`Origin::Store`]): the
/// folder its models are kept in (`pose`'s, `<state>/models`), its source
/// (`--models-url` on `--models-host`), the board, its keys and a channel
/// to it, and a thread for each fetch.
pub struct FromStore {
    pub store: Store,
    pub source: Source,
    pub board: String,
    pub keys: Keys,
    pub channels: Channels,
    pub spawn: Spawn,
}

/// Whether a Store manifest names the pinned model: its size and SHA-256.
pub fn is_pinned(manifest: &ModelManifest, pin: &(u64, String)) -> bool {
    manifest.size == pin.0 && manifest.sha256 == pin.1
}

/// A Store model's fetch: none under way, one under way, or one that
/// failed, tried again from `retry_at`, the wait after that `wait`.
#[derive(Clone, Debug)]
enum Fetching {
    Idle,
    Running,
    Waiting {
        why: String,
        retry_at: Instant,
        wait: Duration,
    },
}

/// How long an asker is told to wait while a model is fetched.
pub const FETCHING_RETRY: Duration = Duration::from_secs(2);

/// Whether the model at `path` is the pinned one, `size` bytes with this
/// `sha256`: its size, then its SHA-256 over the bytes read.
pub fn check_model(path: &Path, size: u64, sha256: &str) -> Result<(), String> {
    let file = std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(size + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if bytes.len() as u64 != size {
        return Err(format!(
            "{} is {} bytes, not the pinned model's {size}",
            path.display(),
            bytes.len()
        ));
    }
    let digest: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if digest != sha256 {
        return Err(format!(
            "{} does not match the pinned SHA-256 ({}…)",
            path.display(),
            &sha256[..sha256.len().min(12)]
        ));
    }
    Ok(())
}

/// One answer: its line and the bytes after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub line: Value,
    pub bytes: Vec<u8>,
}

/// How many asks were answered and refused, for the journal.
#[derive(Debug, Default)]
pub struct Counts {
    pub answered: AtomicU64,
    pub refused: AtomicU64,
    /// Light-ASD's asks answered `unavailable` because its thread has
    /// stopped.
    pub asd_stopped: AtomicU64,
    pub peers_refused: AtomicU64,
    /// With looks first, since its last minute line ([`Faces::looks_first_line`]):
    /// looks' asks, those held behind an encoder and for how long in all
    /// and at most, and those told `busy` behind one.
    pub looks: AtomicU64,
    pub looks_held: AtomicU64,
    pub looks_held_us: AtomicU64,
    pub looks_held_most_us: AtomicU64,
    pub looks_busy: AtomicU64,
    /// Encoders' runs, those that waited for the looks and for how long in
    /// all, and asks told `busy` for them.
    pub runs: AtomicU64,
    pub runs_waited: AtomicU64,
    pub runs_waited_us: AtomicU64,
    pub runs_busy: AtomicU64,
    /// Of those, the audio encoder's.
    pub runs_busy_audio: AtomicU64,
    /// The longest a look's `mesh` or `print` came after the op before it
    /// was answered, and how many came past the burst
    /// ([`looks_first::LooksFirst::burst`]).
    pub op_gap_most_us: AtomicU64,
    pub op_gaps_past_burst: AtomicU64,
    /// Shares given (one visual window while a line is heard), and the
    /// longest a look's answer put the next look off by; and shares whose
    /// visual run went in its window.
    pub shares: AtomicU64,
    pub share_after_most_us: AtomicU64,
    pub shares_used: AtomicU64,
    /// Looks told `busy` behind a short run ([`looks_first::LooksFirst::short`]).
    pub looks_busy_short: AtomicU64,
}

/// One model the socket runs: its op, where its file comes from and its
/// pin, its budget, and its net, loaded on the serving thread and kept
/// while the process runs.
struct Slot {
    spec: Spec,
    origin: Origin,
    pin: (u64, String),
    /// Its fetch from the Store ([`Origin::Store`] only), shared with the
    /// fetch's thread.
    fetching: Arc<Mutex<Fetching>>,
    each: [Duration; 3],
    /// The one net: a run holds this lock, and an ask that finds it held
    /// is `busy`, never queued. Kept while the process runs, and let go
    /// only with it, so each net's `vip_init` and `vip_destroy` pair on the
    /// thread that serves its op (`vip_lite.h`): the socket's own for a
    /// look's ops, Light-ASD's for its two; the eyes ask at least twice a
    /// second while the camera is open.
    net: Mutex<Option<Box<dyn Net>>>,
    /// When the last runs started, at most `spec.per_window` of them, for
    /// the heat budget.
    last: Mutex<VecDeque<Instant>>,
    /// A load that failed: why, and when one is tried again.
    failed: Mutex<Option<(String, Instant)>>,
    /// With looks first, its last runs: when each ended and how long it
    /// took ([`looks_first::RUNS_KEPT`]).
    runs: Mutex<VecDeque<(Instant, Duration)>>,
}

impl Slot {
    fn new(spec: Spec, origin: Origin, pin: (u64, String), each: [Duration; 3]) -> Self {
        Self {
            spec,
            origin,
            pin,
            fetching: Arc::new(Mutex::new(Fetching::Idle)),
            each,
            net: Mutex::new(None),
            last: Mutex::new(VecDeque::new()),
            failed: Mutex::new(None),
            runs: Mutex::new(VecDeque::new()),
        }
    }

    /// How long its next run is expected to take at `now`: the longest of
    /// its recent runs, or a guess with none.
    fn expected_run(&self, looks: &LooksFirst, now: Instant) -> Duration {
        let guess = if self.spec.op == ASD_VISUAL_OP {
            looks_first::VISUAL_RUN_GUESS
        } else {
            looks_first::RUN_GUESS
        };
        looks.expected_run(&self.runs.lock().expect("runs"), now, guess)
    }

    /// A run that ended at `at` took `took`.
    fn ran(&self, at: Instant, took: Duration) {
        let mut runs = self.runs.lock().expect("runs");
        runs.push_back((at, took));
        while runs.len() > looks_first::RUNS_KEPT {
            runs.pop_front();
        }
    }
}

pub struct Faces {
    config: Config,
    backend: Box<dyn Backend>,
    detector: Slot,
    mesh: Option<Slot>,
    print: Option<Slot>,
    /// Light-ASD's visual and audio encoders (#9157), both or neither.
    asd: Option<(Slot, Slot)>,
    /// The Store, for a slot whose model comes from it.
    from_store: Option<Arc<FromStore>>,
    /// The NPU, one network at a time: a look's op takes it only if it is
    /// free (`busy` at once otherwise), Light-ASD's wait for it
    /// ([`Spec::first`]).
    npu: Mutex<()>,
    /// The run or load under way on the socket's own thread, by the real
    /// clock, and its deadline; and the one on Light-ASD's thread.
    running: Mutex<Option<(Instant, Duration)>>,
    asd_running: Mutex<Option<(Instant, Duration)>>,
    /// With looks first, where the looks and the encoders are, and woken at
    /// each look's answer and each encoder's end.
    turns: Mutex<Turns>,
    turned: Condvar,
    /// With looks first, the minute's run lengths in µs, the audio
    /// encoder's and the visual one's, for the minute line's p95 and most.
    run_us: Mutex<[Vec<u32>; 2]>,
    pub counts: Counts,
}

impl Faces {
    /// `faces` alone, its model by path.
    pub fn new(config: Config, model: PathBuf, backend: Box<dyn Backend>) -> Arc<Self> {
        Self::with_mesh(config, model, None, backend)
    }

    /// `faces`, and `mesh` with `mesh_model`, both by path.
    pub fn with_mesh(
        config: Config,
        model: PathBuf,
        mesh_model: Option<PathBuf>,
        backend: Box<dyn Backend>,
    ) -> Arc<Self> {
        Self::with_models(config, model, mesh_model, None, backend)
    }

    /// `faces`, `mesh` with `mesh_model` and `print` with `print_model`,
    /// all by path.
    pub fn with_models(
        config: Config,
        model: PathBuf,
        mesh_model: Option<PathBuf>,
        print_model: Option<PathBuf>,
        backend: Box<dyn Backend>,
    ) -> Arc<Self> {
        Self::build(
            config,
            Origin::Path(model),
            mesh_model.map(Origin::Path),
            print_model.map(Origin::Path),
            None,
            backend,
            None,
        )
    }

    /// `faces`, and Light-ASD's two encoders with `asd_models` (visual,
    /// audio), all by path.
    pub fn with_asd(
        config: Config,
        model: PathBuf,
        asd_models: Option<(PathBuf, PathBuf)>,
        backend: Box<dyn Backend>,
    ) -> Arc<Self> {
        Self::build(
            config,
            Origin::Path(model),
            None,
            None,
            asd_models.map(|(visual, audio)| (Origin::Path(visual), Origin::Path(audio))),
            backend,
            None,
        )
    }

    /// As `settings` say, with `from_store` for a model that comes from the
    /// Store: refused if one does and none is given.
    pub fn from_settings(
        config: Config,
        settings: &Settings,
        backend: Box<dyn Backend>,
        from_store: Option<FromStore>,
    ) -> Result<Arc<Self>, String> {
        if settings.from_store() && from_store.is_none() {
            return Err(
                "faces: its models come from the Store, and no --models-url is set".to_owned(),
            );
        }
        Ok(Self::build(
            config,
            settings.model.clone(),
            settings.mesh_model.clone(),
            settings.print_model.clone(),
            settings.asd_models.clone(),
            backend,
            from_store.map(Arc::new),
        ))
    }

    fn build(
        config: Config,
        model: Origin,
        mesh_model: Option<Origin>,
        print_model: Option<Origin>,
        asd_models: Option<(Origin, Origin)>,
        backend: Box<dyn Backend>,
        from_store: Option<Arc<FromStore>>,
    ) -> Arc<Self> {
        let detector = Slot::new(
            DETECTOR,
            model,
            (config.model_bytes, config.model_sha256.clone()),
            config.each,
        );
        let mesh = mesh_model.map(|origin| {
            Slot::new(
                MESH,
                origin,
                (config.mesh_bytes, config.mesh_sha256.clone()),
                config.mesh_each,
            )
        });
        let print = print_model.map(|origin| {
            Slot::new(
                PRINT,
                origin,
                (config.print_bytes, config.print_sha256.clone()),
                config.print_each,
            )
        });
        let asd = asd_models.map(|(visual, audio)| {
            (
                Slot::new(
                    ASD_VISUAL,
                    visual,
                    (config.asd_visual_bytes, config.asd_visual_sha256.clone()),
                    config.asd_each,
                ),
                Slot::new(
                    ASD_AUDIO,
                    audio,
                    (config.asd_audio_bytes, config.asd_audio_sha256.clone()),
                    config.asd_each,
                ),
            )
        });
        Arc::new(Self {
            config,
            backend,
            detector,
            mesh,
            print,
            asd,
            from_store,
            npu: Mutex::new(()),
            running: Mutex::new(None),
            asd_running: Mutex::new(None),
            turns: Mutex::new(Turns::default()),
            turned: Condvar::new(),
            run_us: Mutex::new([Vec::new(), Vec::new()]),
            counts: Counts::default(),
        })
    }

    /// Loads the models now, if they are not, so the first look does not
    /// wait for them. What failed first, if anything did.
    /// A look's models (`faces`, `mesh`, `print`), on the socket's own
    /// thread; Light-ASD's are [`Faces::preload_asd`], on theirs.
    pub fn preload(&self, now: Instant) -> Result<(), Refused> {
        self.preload_slots(
            std::iter::once(&self.detector)
                .chain(self.mesh.as_ref())
                .chain(self.print.as_ref()),
            now,
        )
    }

    /// Light-ASD's two models, if it is served: on its own thread, so their
    /// 25 MB checked and loaded (and tried again after a failed load) never
    /// hold a look.
    pub fn preload_asd(&self, now: Instant) -> Result<(), Refused> {
        let (visual, audio) = match &self.asd {
            Some((visual, audio)) => (Some(visual), Some(audio)),
            None => (None, None),
        };
        self.preload_slots(visual.into_iter().chain(audio), now)
    }

    /// Whether Light-ASD's two encoders are served.
    pub fn serves_asd(&self) -> bool {
        self.asd.is_some()
    }

    fn preload_slots<'a>(
        &'a self,
        slots: impl Iterator<Item = &'a Slot>,
        now: Instant,
    ) -> Result<(), Refused> {
        let mut first = Ok(());
        for slot in slots {
            let mut net = slot.net.lock().expect("net");
            if let Err(refused) = self.loaded(slot, &mut net, now)
                && first.is_ok()
            {
                first = Err(refused);
            }
        }
        first
    }

    /// The slot's net, loaded now if none: the file checked against the
    /// pin first, at each load. A model from the Store is the kept one,
    /// checked again; none kept (or one that fails), it is fetched off this
    /// thread and the ask answered `unavailable` meanwhile.
    fn loaded<'a>(
        &self,
        slot: &Slot,
        net: &'a mut Option<Box<dyn Net>>,
        now: Instant,
    ) -> Result<&'a mut Box<dyn Net>, Refused> {
        let op = slot.spec.op;
        if net.is_none() {
            if let Some((why, retry_at)) = slot.failed.lock().expect("failed").clone()
                && now < retry_at
            {
                return Err(Refused::new(
                    "unavailable",
                    format!("the {op} model is unavailable: {why}"),
                    Some(retry_at - now),
                ));
            }
            let model = match &slot.origin {
                Origin::Path(path) => path.clone(),
                Origin::Store => self.kept_or_fetched(slot, now)?,
            };
            let pinned = check_model(&model, slot.pin.0, &slot.pin.1);
            let loaded = pinned.map_err(LoadError::Failed).and_then(|()| {
                *self.clock(slot).lock().expect("running") =
                    Some((Instant::now(), crate::service::LOAD_DEADLINE));
                let loaded = self.backend.load(&model);
                *self.clock(slot).lock().expect("running") = None;
                let loaded = loaded?;
                let input = loaded.input();
                if input != slot.spec.input {
                    return Err(LoadError::Failed(format!(
                        "the model takes {input:?}, not {:?}",
                        slot.spec.input
                    )));
                }
                Ok(loaded)
            });
            match loaded {
                Ok(loaded) => {
                    eprintln!("[lamp-npu] {op} model {} loaded", model.display());
                    *slot.failed.lock().expect("failed") = None;
                    *net = Some(loaded);
                }
                Err(error) => {
                    let why = error.to_string();
                    eprintln!(
                        "[lamp-npu] the {op} model did not load, again in {} s: {why}",
                        self.config.retry.as_secs()
                    );
                    *slot.failed.lock().expect("failed") =
                        Some((why.clone(), now + self.config.retry));
                    return Err(Refused::new(
                        "unavailable",
                        format!("the {op} model is unavailable: {why}"),
                        Some(self.config.retry),
                    ));
                }
            }
        }
        Ok(net.as_mut().expect("loaded above"))
    }

    /// A Store model's kept file, once its signature, manifest, size and
    /// SHA-256 are checked again and it is the pinned one. None kept, or
    /// one that fails (removed), and no fetch under way or waiting: a fetch
    /// is started on its own thread. Meanwhile `unavailable`, with when to
    /// ask again; this thread never reads the folder while a fetch writes
    /// it, since only this thread starts one and it waits for its end.
    fn kept_or_fetched(&self, slot: &Slot, now: Instant) -> Result<PathBuf, Refused> {
        let op = slot.spec.op;
        let from = self
            .from_store
            .clone()
            .expect("a Store model is built only with the Store");
        let mut fetching = slot.fetching.lock().expect("fetching");
        let wait = match &*fetching {
            Fetching::Running => {
                return Err(Refused::new(
                    "unavailable",
                    format!("the {op} model is being fetched from the Store"),
                    Some(FETCHING_RETRY),
                ));
            }
            Fetching::Waiting {
                why,
                retry_at,
                wait,
            } => {
                if now < *retry_at {
                    return Err(Refused::new(
                        "unavailable",
                        format!("the {op} model is unavailable: {why}"),
                        Some(*retry_at - now),
                    ));
                }
                *wait
            }
            Fetching::Idle => self.config.retry,
        };
        let kept = (from.keys)().and_then(|keys| from.store.load(&keys, op, &from.board));
        match kept {
            Ok(Some(kept)) if is_pinned(&kept.manifest, &slot.pin) => return Ok(kept.path),
            Ok(Some(kept)) => {
                eprintln!(
                    "[lamp-npu] the kept {op} model {} is not the one this build pins: removed",
                    kept.manifest.id
                );
                from.store.remove(op);
            }
            Ok(None) => {}
            Err(why) => eprintln!("[lamp-npu] {op}: {why}"),
        }
        *fetching = Fetching::Running;
        drop(fetching);
        let state = slot.fetching.clone();
        let pin = slot.pin.clone();
        let most = self.config.most_retry;
        let spawn_from = from.clone();
        (spawn_from.spawn)(Box::new(move || {
            let fetched = fetch_pinned(&from, op, &pin);
            *state.lock().expect("fetching") = match fetched {
                Ok(()) => Fetching::Idle,
                Err(why) => {
                    eprintln!(
                        "[lamp-npu] the {op} model's fetch failed, again in {} s: {why}",
                        wait.as_secs()
                    );
                    Fetching::Waiting {
                        why,
                        retry_at: Instant::now() + wait,
                        wait: (wait * 2).min(most),
                    }
                }
            };
        }));
        Err(Refused::new(
            "unavailable",
            format!("the {op} model is being fetched from the Store"),
            Some(FETCHING_RETRY),
        ))
    }

    /// The slot an ask's line names, with the frame bytes it takes, or why
    /// it is refused.
    fn slot_for(&self, asked: &Value) -> Result<&Slot, Refused> {
        let slot = match asked["op"].as_str() {
            Some(OP) => &self.detector,
            Some(MESH_OP) => self.mesh.as_ref().ok_or_else(|| {
                Refused::new(
                    "bad_request",
                    "mesh: not served here (no --faces-mesh-model, or no ,mesh in LAMP_EYES_NPU)",
                    None,
                )
            })?,
            Some(PRINT_OP) => self.print.as_ref().ok_or_else(|| {
                Refused::new(
                    "bad_request",
                    "print: not served here (no --faces-print-model, or no ,print in LAMP_EYES_NPU)",
                    None,
                )
            })?,
            Some(op @ (ASD_VISUAL_OP | ASD_AUDIO_OP)) => {
                let (visual, audio) = self.asd.as_ref().ok_or_else(|| {
                    Refused::new(
                        "bad_request",
                        format!(
                            "{op}: not served here (no --faces-asd-visual-model, or no ,asd in LAMP_EYES_NPU)"
                        ),
                        None,
                    )
                })?;
                if op == ASD_VISUAL_OP { visual } else { audio }
            }
            _ => {
                return Err(Refused::new(
                    "bad_request",
                    "op: faces, mesh, print, asd_visual or asd_audio",
                    None,
                ));
            }
        };
        check_ask(asked, &slot.spec)?;
        Ok(slot)
    }

    /// The frame bytes an ask's line says follow it, once its line passes.
    pub fn frame_bytes(&self, asked: &Value) -> Result<usize, Refused> {
        self.slot_for(asked).map(|slot| slot.spec.bytes)
    }

    /// The answer to one ask: its line, already read and parsed, and its
    /// frame. `conditions` is read before the run and again after it.
    pub fn ask(
        &self,
        asked: &Value,
        frame: &[u8],
        now: Instant,
        conditions: &dyn Fn() -> Conditions,
    ) -> Result<Answer, Refused> {
        self.ask_arrived(asked, frame, now, now, conditions)
    }

    /// [`Faces::ask`], for an ask whose line was read at `arrived`: with
    /// looks first, a look is held from then and an encoder's answer is due
    /// from then.
    pub fn ask_arrived(
        &self,
        asked: &Value,
        frame: &[u8],
        now: Instant,
        arrived: Instant,
        conditions: &dyn Fn() -> Conditions,
    ) -> Result<Answer, Refused> {
        let first = conditions();
        if first.private {
            return Err(private());
        }
        let slot = self.slot_for(asked)?;
        // With looks first, a look's op is under way until it is answered,
        // and a `faces` ask times the eyes' cadence.
        // A `faces` ask says when the next look is due (`next_ms`), or not.
        let _look = match self.config.looks_first {
            Some(looks) if slot.spec.first => Some(LookTurn::new(
                self,
                arrived,
                (slot.spec.op == OP).then(|| (asked[NEXT_MS].as_u64(), asked[SHARES] == true)),
                looks,
            )),
            _ => None,
        };
        if frame.len() != slot.spec.bytes {
            return Err(Refused::new(
                "bad_request",
                format!(
                    "the frame is {} bytes, not {}",
                    frame.len(),
                    slot.spec.bytes
                ),
                None,
            ));
        }
        // An aligned face's values, checked and made half floats, or
        // Light-ASD's values made int16, before any budget is spent on them.
        let converted;
        let frame = match slot.spec.convert {
            Convert::AsAsked => frame,
            Convert::F32ToHalf => {
                converted =
                    half_frame(frame).map_err(|why| Refused::new("bad_request", why, None))?;
                converted.as_slice()
            }
            Convert::F32ToDfp16 { pos } => {
                converted = dfp16_frame(frame, pos)
                    .map_err(|why| Refused::new("bad_request", why, None))?;
                converted.as_slice()
            }
        };
        let each = slot.each[match first.heat {
            HeatLevel::Ok => 0,
            HeatLevel::Warm => 1,
            HeatLevel::Hot => 2,
        }];
        let mut net = match slot.net.try_lock() {
            Ok(net) => net,
            Err(TryLockError::WouldBlock) => {
                return Err(Refused::new(
                    "busy",
                    "a frame is being run",
                    Some(Duration::from_millis(10)),
                ));
            }
            Err(TryLockError::Poisoned(_)) => panic!("net"),
        };
        // A look never waits for the NPU behind Light-ASD: `busy` at once,
        // before any budget is spent (the eyes do that look on the CPU). With
        // looks first, it waits for a run expected to end within its hold.
        let gate = if slot.spec.first {
            match self.npu.try_lock() {
                Ok(gate) => Some(gate),
                Err(TryLockError::WouldBlock) => match self.config.looks_first {
                    Some(looks) => Some(self.hold_look(looks, arrived)?),
                    None => return Err(behind_asd()),
                },
                // The gate guards no data, only the NPU's turn: one left by
                // a thread that panicked holding it is free, and taken as
                // is, never a panic on the socket's thread.
                Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
            }
        } else {
            None
        };
        // With looks first, an encoder waits for its turn (or is `busy`),
        // and its budget's clock moves on by the time it waited.
        // An encoder its heat budget would refuse is told so first: it
        // neither waits for the looks nor is given a share.
        let mut now = now;
        let mut turn = None;
        if let Some(looks) = self.config.looks_first
            && !slot.spec.first
        {
            budget(slot, now, each, false)?;
            let (waited, expected) = self.wait_turn(looks, slot, arrived)?;
            now += waited;
            turn = Some(RunTurn {
                faces: self,
                expected,
            });
        }
        budget(slot, now, each, true)?;
        let loaded = self.loaded(slot, &mut net, now)?;
        // Light-ASD's encoders wait for the NPU: at most a look's run, a few
        // milliseconds; at start, or after a look's model failed to load,
        // that look's load too (it holds the gate through `loaded`, its
        // `busy` coming before any budget is spent), at most LOAD_DEADLINE.
        let mut gate = Some(match gate {
            Some(gate) => gate,
            None => self.npu.lock().unwrap_or_else(PoisonError::into_inner),
        });
        if let Some(turn) = &turn {
            turn.started();
        }
        let started = Instant::now();
        *self.clock(slot).lock().expect("running") = Some((started, self.config.run_deadline));
        let run = loaded.run(frame);
        *self.clock(slot).lock().expect("running") = None;
        // With looks first, the NPU is let go at once, then the looks woken.
        if let Some(turn) = turn.take() {
            let took = started.elapsed();
            drop(gate.take());
            slot.ran(Instant::now(), took);
            self.counts.runs.fetch_add(1, Ordering::Relaxed);
            {
                // At most a minute's worth kept: four runs a second.
                let mut run_us = self.run_us.lock().expect("run lengths");
                let of = &mut run_us[usize::from(slot.spec.op == ASD_VISUAL_OP)];
                if of.len() < 240 {
                    of.push(u32::try_from(took.as_micros()).unwrap_or(u32::MAX));
                }
            }
            drop(turn);
        }
        let (outputs, ms) =
            run.map_err(|why| Refused::new("unavailable", why, Some(self.config.retry)))?;
        drop(net);
        if outputs.len() != slot.spec.outputs {
            return Err(Refused::new(
                "unavailable",
                format!(
                    "the model gave {} outputs, not {}",
                    outputs.len(),
                    slot.spec.outputs
                ),
                None,
            ));
        }
        if conditions().private {
            return Err(private());
        }
        let round2 = |value: f64| (value * 100.0).round() / 100.0;
        let model = &slot.pin.1[..slot.pin.1.len().min(12)];
        let ms = json!({"input": round2(ms.input), "npu": round2(ms.npu)});
        match slot.spec.answer {
            Answered::Tensors => {
                let (tensors, bytes) = encode(&outputs);
                let mut line = json!({
                    "ok": true,
                    "op": slot.spec.op,
                    "model": model,
                    "ms": ms,
                    "tensors": tensors,
                    "bytes": bytes.len(),
                });
                // With looks first, a `faces` answer says so: the eyes
                // keep the due they said only then. And with an encoder's
                // visual run waiting that cannot fit, once a second, it
                // says when the next look is to come: after the run.
                if let Some(looks) = self.config.looks_first
                    && slot.spec.op == OP
                {
                    line[LOOKS_FIRST] = json!(true);
                    let answered = Instant::now();
                    let mut turns = self.turns.lock().expect("turns");
                    if let Some(after) = looks.plan_share(&turns, answered) {
                        turns.shared(answered, after);
                        drop(turns);
                        let us = u64::try_from(after.as_micros()).unwrap_or(u64::MAX);
                        self.counts.shares.fetch_add(1, Ordering::Relaxed);
                        self.counts
                            .share_after_most_us
                            .fetch_max(us, Ordering::Relaxed);
                        line[NEXT_AFTER_MS] =
                            json!(u64::try_from(after.as_millis()).unwrap_or(u64::MAX));
                    }
                }
                Ok(Answer { line, bytes })
            }
            Answered::F32 { shape } => {
                let bytes = f32_answer(&outputs[0], shape)
                    .map_err(|why| Refused::new("unavailable", why, None))?;
                Ok(Answer {
                    line: json!({
                        "ok": true,
                        "op": slot.spec.op,
                        "model": model,
                        "ms": ms,
                        "shape": shape,
                        "bytes": bytes.len(),
                    }),
                    bytes,
                })
            }
        }
    }

    /// With looks first, a look that arrived at `arrived` and found the NPU
    /// held: the NPU once the encoder's run ends within the look's hold, or
    /// `busy`.
    fn hold_look(
        &self,
        looks: LooksFirst,
        arrived: Instant,
    ) -> Result<MutexGuard<'_, ()>, Refused> {
        let from = Instant::now();
        let mut turns = self.turns.lock().expect("turns");
        // Eyes that say no due: as off.
        if turns.due.is_none() {
            self.counts.looks_busy.fetch_add(1, Ordering::Relaxed);
            return Err(behind_asd());
        }
        loop {
            // The NPU first, each time round: a wake missed costs nothing.
            let gate = match self.npu.try_lock() {
                Ok(gate) => Some(gate),
                Err(TryLockError::WouldBlock) => None,
                // As at the look's first try: a gate left by an encoder's
                // run that panicked is free, and taken as is, never a panic
                // on the socket's thread.
                Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
            };
            if let Some(gate) = gate {
                let held = u64::try_from(from.elapsed().as_micros()).unwrap_or(u64::MAX);
                self.counts.looks_held.fetch_add(1, Ordering::Relaxed);
                self.counts.looks_held_us.fetch_add(held, Ordering::Relaxed);
                self.counts
                    .looks_held_most_us
                    .fetch_max(held, Ordering::Relaxed);
                return Ok(gate);
            }
            let now = Instant::now();
            match looks.plan_look(&turns, arrived, now) {
                Plan::Wait(until) => {
                    turns = self
                        .turned
                        .wait_timeout(turns, until.saturating_duration_since(now))
                        .expect("turns")
                        .0;
                }
                Plan::Busy | Plan::Go => {
                    self.counts.looks_busy.fetch_add(1, Ordering::Relaxed);
                    if turns.run.is_some_and(|(_, run)| run <= looks.short) {
                        self.counts.looks_busy_short.fetch_add(1, Ordering::Relaxed);
                    }
                    return Err(Refused::new(
                        "busy",
                        "the NPU is running Light-ASD's encoder past this look's hold",
                        Some(ASD_BUSY_RETRY),
                    ));
                }
            }
        }
    }

    /// With looks first, an encoder's turn for an ask that arrived at
    /// `arrived`: how long it waited for the looks and how long its run is
    /// expected to take, its run then marked under way; or `busy`.
    fn wait_turn(
        &self,
        looks: LooksFirst,
        slot: &Slot,
        arrived: Instant,
    ) -> Result<(Duration, Duration), Refused> {
        let expected = slot.expected_run(&looks, Instant::now());
        let deadline = looks.run_deadline(arrived, expected);
        let from = Instant::now();
        let mut turns = self.turns.lock().expect("turns");
        // Waiting, for a look's answer to give it a share in its turn.
        let visual = slot.spec.op == ASD_VISUAL_OP;
        let place = if visual {
            turns.cycle.ask(arrived, looks.share_every)
        } else {
            0
        };
        turns.waiting = Some(Waiting {
            since: arrived,
            run: expected,
            visual,
            place,
            deadline,
            shared_until: None,
        });
        loop {
            let now = Instant::now();
            match looks.plan_run(&turns, now, expected, deadline) {
                Plan::Go => {
                    // A visual run given a share used it when it goes so as
                    // to end within the share's window.
                    if visual
                        && turns
                            .waiting
                            .and_then(|waiting| waiting.shared_until)
                            .is_some_and(|until| now + expected <= until)
                    {
                        self.counts.shares_used.fetch_add(1, Ordering::Relaxed);
                    }
                    turns.waiting = None;
                    turns.run = Some((now, expected));
                    let waited = now.saturating_duration_since(from);
                    if waited >= Duration::from_millis(1) {
                        let us = u64::try_from(waited.as_micros()).unwrap_or(u64::MAX);
                        self.counts.runs_waited.fetch_add(1, Ordering::Relaxed);
                        self.counts.runs_waited_us.fetch_add(us, Ordering::Relaxed);
                    }
                    return Ok((waited, expected));
                }
                Plan::Wait(until) => {
                    turns = self
                        .turned
                        .wait_timeout(turns, until.saturating_duration_since(now))
                        .expect("turns")
                        .0;
                }
                Plan::Busy => {
                    turns.waiting = None;
                    self.counts.runs_busy.fetch_add(1, Ordering::Relaxed);
                    if !visual {
                        self.counts.runs_busy_audio.fetch_add(1, Ordering::Relaxed);
                    }
                    return Err(Refused::new(
                        "busy",
                        "the eyes' looks go first, and no gap between them came in time for this run",
                        Some(RUN_BUSY_RETRY),
                    ));
                }
            }
        }
    }

    /// With looks first, its line for the journal since the last, its
    /// counts started again; `None` with it off.
    pub fn looks_first_line(&self) -> Option<String> {
        self.config.looks_first?;
        let take = |count: &AtomicU64| count.swap(0, Ordering::Relaxed);
        let counts = &self.counts;
        let looks = take(&counts.looks);
        let held = take(&counts.looks_held);
        let held_us = take(&counts.looks_held_us);
        let held_most_us = take(&counts.looks_held_most_us);
        let looks_busy = take(&counts.looks_busy);
        let runs = take(&counts.runs);
        let waited = take(&counts.runs_waited);
        let waited_us = take(&counts.runs_waited_us);
        let runs_busy = take(&counts.runs_busy);
        let runs_busy_audio = take(&counts.runs_busy_audio);
        let gap_most_us = take(&counts.op_gap_most_us);
        let gaps_past = take(&counts.op_gaps_past_burst);
        let shares = take(&counts.shares);
        let after_most_us = take(&counts.share_after_most_us);
        let used = take(&counts.shares_used);
        let busy_short = take(&counts.looks_busy_short);
        let mean_ms = |us: u64, of: u64| us.checked_div(of).map_or(0, |mean| mean / 1000);
        // Each encoder's run lengths this minute: p95 and most, in ms.
        let [audio, visual] = std::mem::take(&mut *self.run_us.lock().expect("run lengths"));
        let spread = |mut runs: Vec<u32>| {
            runs.sort_unstable();
            let at = |share: usize| {
                runs.get((runs.len() * share).div_ceil(100).saturating_sub(1))
                    .copied()
            };
            match (at(95), runs.last()) {
                (Some(p95), Some(most)) => format!(
                    "{:.1}/{:.1}",
                    f64::from(p95) / 1000.0,
                    f64::from(*most) / 1000.0
                ),
                _ => "-".to_owned(),
            }
        };
        Some(format!(
            "{} {looks} looks' asks, {held} held behind Light-ASD's encoder (mean {} ms, most {} ms), {looks_busy} told busy behind it; {runs} encoder runs, {waited} waited for the looks (mean {} ms), {runs_busy} told busy for them ({runs_busy_audio} audio); a look's mesh or print came at most {} ms after the op before it, {gaps_past} past the burst; {shares} shares ({used} used), the next look at most {} ms after a look's answer; {busy_short} looks told busy behind a short run; runs p95/most ms audio {} visual {}",
            looks_first::SWITCH,
            mean_ms(held_us, held),
            held_most_us / 1000,
            mean_ms(waited_us, waited),
            gap_most_us / 1000,
            after_most_us / 1000,
            spread(audio),
            spread(visual),
        ))
    }

    /// How long the run or load under way has taken, once past its
    /// deadline: the watchdog's cue.
    pub fn hung(&self, now: Instant) -> Option<Duration> {
        [&self.running, &self.asd_running]
            .into_iter()
            .filter_map(|clock| {
                let (started, deadline) = (*clock.lock().expect("running"))?;
                let taken = now.saturating_duration_since(started);
                (taken >= deadline).then_some(taken)
            })
            .max()
    }

    /// The watchdog's clock for the thread that serves `slot`'s op.
    fn clock(&self, slot: &Slot) -> &Mutex<Option<(Instant, Duration)>> {
        if slot.spec.first {
            &self.running
        } else {
            &self.asd_running
        }
    }
}

/// How long a look told `busy` behind Light-ASD's encoder is told to wait.
pub const ASD_BUSY_RETRY: Duration = Duration::from_millis(50);
/// With looks first, how long an encoder's ask told `busy` for the looks is
/// told to wait: a look at four a second.
pub const RUN_BUSY_RETRY: Duration = Duration::from_millis(250);
/// The `faces` ask's field saying when the eyes' next look is due, in ms
/// from the ask (`lamp_eyes::npu::NextLook`): read with looks first, and
/// past otherwise, as any field the ask does not name.
pub const NEXT_MS: &str = "next_ms";
/// With looks first, the `faces` answer's field saying so (`true`): the
/// eyes keep the due they say only while it does
/// (`lamp_eyes::npu::NextLook`).
pub const LOOKS_FIRST: &str = "looks_first";
/// The `faces` ask's field saying the eyes take a share (`true`): they put
/// their next look where the answer's [`NEXT_AFTER_MS`] says.
pub const SHARES: &str = "shares";
/// With looks first, a `faces` answer's field giving a share: the next look
/// comes no sooner than this many ms after the answer, so a visual run
/// fits before it ([`looks_first::LooksFirst::plan_share`]).
pub const NEXT_AFTER_MS: &str = "next_after_ms";
/// How many of Light-ASD's asks wait for its thread; one more is `busy`
/// (a second's worth: two faces' visual asks and the audio one).
pub const ASD_QUEUE: usize = 3;

/// With looks first, a look's op under way: marked at its arrival, and its
/// answer marked (the encoders woken) when this goes, however the ask ends.
struct LookTurn<'a> {
    faces: &'a Faces,
}

impl<'a> LookTurn<'a> {
    /// A look's op arrived at `arrived`; a `faces` ask's says when the next
    /// look is due (`Some`, of `next_ms` or none), the mesh's and print's
    /// say nothing of it (`None`).
    fn new(
        faces: &'a Faces,
        arrived: Instant,
        next_ms: Option<(Option<u64>, bool)>,
        looks: LooksFirst,
    ) -> Self {
        let mut turns = faces.turns.lock().expect("turns");
        match next_ms {
            Some((next_ms, shares)) => turns.faces_asked(arrived, next_ms, shares),
            // A mesh or print: how long after the op before it.
            None => {
                if let Some(gap) = turns.op_gap(arrived) {
                    let us = u64::try_from(gap.as_micros()).unwrap_or(u64::MAX);
                    faces.counts.op_gap_most_us.fetch_max(us, Ordering::Relaxed);
                    if gap > looks.burst {
                        faces
                            .counts
                            .op_gaps_past_burst
                            .fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }
        turns.look_arrived(arrived);
        drop(turns);
        faces.counts.looks.fetch_add(1, Ordering::Relaxed);
        Self { faces }
    }
}

impl Drop for LookTurn<'_> {
    fn drop(&mut self) {
        // Never a second panic while one unwinds.
        self.faces
            .turns
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .look_done(Instant::now());
        self.faces.turned.notify_all();
    }
}

/// With looks first, an encoder's run about to start or under way: its end
/// marked (the looks woken) when this goes, after the NPU is let go.
struct RunTurn<'a> {
    faces: &'a Faces,
    expected: Duration,
}

impl RunTurn<'_> {
    /// The run starts now, with the NPU taken.
    fn started(&self) {
        self.faces.turns.lock().expect("turns").run = Some((Instant::now(), self.expected));
    }
}

impl Drop for RunTurn<'_> {
    fn drop(&mut self) {
        self.faces
            .turns
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .run = None;
        self.faces.turned.notify_all();
    }
}

/// Whether `slot`'s heat budget lets a run through at `now`, one each
/// `each` per its window: refused `rate` otherwise; with `spend`, the run is
/// counted.
fn budget(slot: &Slot, now: Instant, each: Duration, spend: bool) -> Result<(), Refused> {
    let mut last = slot.last.lock().expect("last");
    if last.len() >= slot.spec.per_window
        && let Some(&oldest) = last.front()
        && now < oldest + each
    {
        return Err(Refused::new(
            "rate",
            if slot.spec.per_window == 1 {
                format!("at most one frame each {} ms now", each.as_millis())
            } else {
                format!(
                    "at most {} each {} ms now",
                    slot.spec.per_window,
                    each.as_millis()
                )
            },
            Some(oldest + each - now),
        ));
    }
    if spend {
        last.push_back(now);
        while last.len() > slot.spec.per_window {
            last.pop_front();
        }
    }
    Ok(())
}

/// A look told `busy` behind Light-ASD's encoder, never queued behind it.
fn behind_asd() -> Refused {
    Refused::new(
        "busy",
        "the NPU is running Light-ASD's encoder: a look is never queued behind it",
        Some(ASD_BUSY_RETRY),
    )
}

fn private() -> Refused {
    Refused::new("private", "the lamp is private", None)
}

/// `op`'s model fetched from the Store and kept, as `pose`'s is
/// (`model::Store`: the manifest and signature first, the signature checked
/// with the Store's keys before the manifest is read, then the file, its
/// size and SHA-256, and nothing written before the last step), and only
/// if the manifest names the `pin`: a model the Store offers that this
/// build was not measured with is never fetched.
fn fetch_pinned(from: &FromStore, op: &str, pin: &(u64, String)) -> Result<(), String> {
    let keys = (from.keys)()?;
    let mut channel = (from.channels)()?;
    let offered = from
        .store
        .offered(channel.as_mut(), &from.source, &keys, op, &from.board)?;
    if !is_pinned(&offered.manifest, pin) {
        return Err(format!(
            "the Store offers {} (sha256 {}…, {} bytes), and this build runs only {}… ({} bytes): not fetched",
            offered.manifest.id,
            &offered.manifest.sha256[..12],
            offered.manifest.size,
            &pin.1[..pin.1.len().min(12)],
            pin.0
        ));
    }
    let file = from
        .store
        .fetch_file(channel.as_mut(), &from.source, op, &from.board, &offered)?;
    let kept = from.store.keep(op, &offered, &file)?;
    eprintln!(
        "[lamp-npu] {op} model {} ({}) fetched from the Store and kept",
        kept.manifest.id, kept.manifest.licence
    );
    Ok(())
}

/// The ask's line must name this op, this frame and this layout.
fn check_ask(asked: &Value, spec: &Spec) -> Result<(), Refused> {
    let bad = |why: String| Err(Refused::new("bad_request", why, None));
    if asked["op"] != spec.op {
        return bad(format!("op: {}", spec.op));
    }
    for (field, value) in spec.line {
        if asked[*field] != *value {
            let wanted: Vec<String> = spec
                .line
                .iter()
                .map(|(field, value)| format!("{field} {value}"))
                .collect();
            return bad(wanted.join(", "));
        }
    }
    if asked["layout"] != spec.layout {
        return bad(format!("layout: {}", spec.layout));
    }
    if asked["bytes"] != spec.bytes {
        return bad(format!("bytes: {}", spec.bytes));
    }
    Ok(())
}

/// The format's name on the wire.
pub fn format_name(format: Format) -> &'static str {
    match format {
        Format::F32 => "f32",
        Format::F16 => "f16",
        Format::U8 => "u8",
        Format::I8 => "i8",
        Format::U16 => "u16",
        Format::I16 => "i16",
        Format::I32 => "i32",
        Format::U32 => "u32",
    }
}

/// Each tensor's description, and all their bytes one after another.
pub fn encode(tensors: &[Tensor]) -> (Vec<Value>, Vec<u8>) {
    let mut bytes = Vec::with_capacity(tensors.iter().map(|tensor| tensor.data.len()).sum());
    let described = tensors
        .iter()
        .map(|tensor| {
            bytes.extend_from_slice(&tensor.data);
            let quant = match tensor.quant {
                Quant::None => Value::Null,
                Quant::Dfp { pos } => json!({"dfp": pos}),
                Quant::Affine { scale, zero } => json!({"affine": {"scale": scale, "zero": zero}}),
            };
            json!({"dims": tensor.dims, "format": format_name(tensor.format), "quant": quant})
        })
        .collect();
    (described, bytes)
}

/// Whether a connection's peer may ask, from the kernel's naming of it.
pub type May = Arc<dyn Fn(&UnixStream) -> bool + Send + Sync>;

/// Only `lamp-eyes.service` run as `uid`, as the kernel names the
/// connector by `SO_PEERCRED` and its cgroup; none named (off Linux) is
/// never it.
pub fn eyes_only(uid: Option<u32>) -> May {
    Arc::new(move |stream| {
        lamp_ipc::caller::is_unit_as(lamp_ipc::caller::of_stream(stream).as_ref(), uid, EYES_UNIT)
    })
}

/// Serves `listener` on this thread until the process ends, one ask at a
/// time.
pub fn serve(
    listener: UnixListener,
    faces: Arc<Faces>,
    conditions: Arc<dyn Fn() -> Conditions + Send + Sync>,
    may: May,
) {
    serve_within(listener, faces, conditions, may, WAIT);
}

/// [`serve`], with `wait` for [`WAIT`]. With Light-ASD served, its two
/// ops go to a thread of their own (their models loaded there), at most
/// [`ASD_QUEUE`] waiting, so a look's ask is never read or run behind them.
pub fn serve_within(
    listener: UnixListener,
    faces: Arc<Faces>,
    conditions: Arc<dyn Fn() -> Conditions + Send + Sync>,
    may: May,
    wait: Duration,
) {
    let asd = faces.serves_asd().then(|| {
        let (send, receive) = std::sync::mpsc::sync_channel::<Pending>(ASD_QUEUE);
        let (worker, worker_conditions) = (faces.clone(), conditions.clone());
        std::thread::Builder::new()
            .name("faces-asd".to_owned())
            .spawn(move || {
                let _ = worker.preload_asd(Instant::now());
                for pending in receive {
                    // Its frame's wait starts now, after the asks before it.
                    let until = Instant::now() + pending.wait;
                    pending.finish(&worker, worker_conditions.as_ref(), until);
                }
            })
            .expect("Light-ASD's thread");
        send
    });
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        if !may(&stream) {
            let refused = faces.counts.peers_refused.fetch_add(1, Ordering::Relaxed) + 1;
            // The first, then each hundredth: a local process can't fill
            // the journal.
            if refused == 1 || refused.is_multiple_of(100) {
                eprintln!(
                    "[lamp-npu] faces: {refused} connection(s) refused: only {EYES_UNIT} may ask"
                );
            }
            let _ = stream.shutdown(std::net::Shutdown::Both);
            continue;
        }
        one(stream, &faces, conditions.as_ref(), wait, asd.as_ref());
    }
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
        self.stream.set_read_timeout(Some(left))?;
        let mut stream = self.stream;
        stream.read(buf)
    }
}

/// One ask on `stream`: its line read here; a look's frame read, run and
/// answered here, and Light-ASD's handed to its thread (`busy` if
/// [`ASD_QUEUE`] already wait).
fn one(
    stream: UnixStream,
    faces: &Faces,
    conditions: &dyn Fn() -> Conditions,
    wait: Duration,
    asd: Option<&SyncSender<Pending>>,
) {
    let arrived = Instant::now();
    let _ = stream.set_write_timeout(Some(wait));
    // A look's whole ask, its line and its frame, has `wait` from now.
    let until = Instant::now() + wait;
    let (line, leftover) = {
        let mut reader = BufReader::new(Within {
            stream: &stream,
            until,
        });
        let mut line = String::new();
        if (&mut reader)
            .take(MOST_LINE_BYTES)
            .read_line(&mut line)
            .is_err()
            || !line.ends_with('\n')
        {
            return;
        }
        // What the reader took past the line is the frame's first bytes.
        (line, reader.buffer().to_vec())
    };
    let asked = match serde_json::from_str::<Value>(line.trim_end()) {
        Ok(asked) => asked,
        Err(_) => {
            answer(
                &stream,
                faces,
                Err(Refused::new("bad_request", "not one JSON object", None)),
            );
            return;
        }
    };
    let pending = Pending {
        stream,
        asked,
        leftover,
        wait,
        arrived,
    };
    match (asd, pending.asked["op"].as_str()) {
        (Some(asd), Some(ASD_VISUAL_OP | ASD_AUDIO_OP)) => {
            match asd.try_send(pending) {
                Ok(()) => {}
                Err(TrySendError::Full(pending)) => answer(
                    &pending.stream,
                    faces,
                    Err(Refused::new(
                        "busy",
                        format!("{ASD_QUEUE} of Light-ASD's asks already wait"),
                        Some(Duration::from_millis(100)),
                    )),
                ),
                // Its thread has stopped (it panicked): nothing will run
                // Light-ASD again until lamp-npu restarts, so its asks are
                // `unavailable`, never a `busy` that says they wait.
                Err(TrySendError::Disconnected(pending)) => {
                    let stopped = faces.counts.asd_stopped.fetch_add(1, Ordering::Relaxed) + 1;
                    // The first, then each hundredth.
                    if stopped == 1 || stopped.is_multiple_of(100) {
                        eprintln!(
                            "[lamp-npu] faces: Light-ASD's thread has stopped: {stopped} of its ask(s) answered unavailable"
                        );
                    }
                    answer(
                        &pending.stream,
                        faces,
                        Err(Refused::new(
                            "unavailable",
                            "Light-ASD's thread has stopped",
                            None,
                        )),
                    );
                }
            }
        }
        _ => pending.finish(faces, conditions, until),
    }
}

/// An ask whose line is read: its frame still to read, then run and
/// answered.
struct Pending {
    stream: UnixStream,
    asked: Value,
    /// The frame's bytes already read with the line.
    leftover: Vec<u8>,
    /// How long a Light-ASD asker has for the rest of its frame, from when
    /// its thread takes it (after the asks before it); a look's frame has
    /// what is left of its line's.
    wait: Duration,
    /// When its line began to be read: with looks first, a look's hold and
    /// an encoder's due answer count from then.
    arrived: Instant,
}

impl Pending {
    /// Its frame read by `until`, then run and answered.
    fn finish(self, faces: &Faces, conditions: &dyn Fn() -> Conditions, until: Instant) {
        let answered = match faces.frame_bytes(&self.asked) {
            Err(refused) => Err(refused),
            Ok(bytes) => {
                let mut frame = vec![0u8; bytes];
                let mut reader = std::io::Cursor::new(self.leftover).chain(Within {
                    stream: &self.stream,
                    until,
                });
                if reader.read_exact(&mut frame).is_err() {
                    return;
                }
                faces.ask_arrived(
                    &self.asked,
                    &frame,
                    Instant::now(),
                    self.arrived,
                    conditions,
                )
            }
        };
        answer(&self.stream, faces, answered);
    }
}

/// An answer written, and counted.
fn answer(stream: &UnixStream, faces: &Faces, answered: Result<Answer, Refused>) {
    let mut writer = stream;
    match answered {
        Ok(answer) => {
            faces.counts.answered.fetch_add(1, Ordering::Relaxed);
            let _ =
                writeln!(writer, "{}", answer.line).and_then(|()| writer.write_all(&answer.bytes));
        }
        Err(refused) => {
            faces.counts.refused.fetch_add(1, Ordering::Relaxed);
            let _ = writeln!(writer, "{}", refused.json());
        }
    }
}
