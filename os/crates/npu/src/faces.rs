//! `faces`: the eyes' face detector on the NPU (#8964), for pai-eyes alone.
//!
//! YuNet (2023mar) converted for the A733's NPU at the eyes' fixed input,
//! 320x256, B, G, R in planes, as `pai_eyes::picture` makes it, int16
//! dynamic fixed point inside, u8 in (`docs/npu.md`, "faces"). It runs on a
//! socket of its own (`--faces-socket`), never the JSON-line one: one frame
//! is 245,760 bytes, past that socket's line in base64. Its model is pinned
//! here by its size and SHA-256 and checked at each load. In the product
//! it comes from the Store as `pose`'s does ([`Origin::Store`]: the same
//! host, signature and keys, kept in `<state>/models/faces/`), fetched
//! while `PAI_EYES_NPU` ([`SWITCH`]) asks for it and none is kept; for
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
//! `pai_eyes::faces::decode`, the same function their CPU detector's
//! outputs go through, so one decode (prior cells, score 0.6, NMS 0.3, the
//! sanity checks) serves both and can never drift apart; the NPU service
//! stays a runner that knows no YuNet. The cost is 53,760 bytes back
//! instead of a few hundred, well under a millisecond on a local socket.
//!
//! With `--faces-mesh-model` the same socket also answers `mesh` (#8964):
//! Face Mesh V2 (the eyes' `--mouth-model`), converted at its 256x256
//! input, int16 inside, u8 in: [`mesh_ask_line`], then the crop's
//! [`MESH_BYTES`] bytes as `pai_eyes::mesh::crop` cuts it (red, green,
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
//! `pai_eyes::who::align` gives them, 37,632 little-endian f32 values,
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
//! With the service's `pose` given ([`serve_posing`]), the same socket also
//! answers [`POSE_OP`], the eyes' body: [`pose_ask_line`], then the
//! [`POSE_BYTES`] of a look's picture fitted into MoveNet's 192 by 192 (red,
//! green, blue interleaved); the answer is the service's `pose` answer on
//! the line, with no bytes after it. Run by the service (`Service::pose_rgb`:
//! its Store model, privacy rule and heat budget, apps' `all` share among
//! them, as the client [`POSE_CLIENT`]), on a thread of its own: its line is
//! checked here, then it waits for that thread ([`POSE_QUEUE`], `busy` past
//! it), never on the socket's thread, so a look is never read or run behind
//! a body.
//!
//! With `,gaze` in the switch (its model from the Store's `gaze` folder) or
//! `--faces-gaze-model`, the same socket also answers `gaze`: an ETH-XGaze
//! ResNet-18 (trained on ETH-XGaze, CC BY-NC-SA 4.0: licences set aside by
//! the product owner on 16 Dec 2026), uint8 inside, u8 in: [`gaze_ask_line`], then the face's
//! [`GAZE_BYTES`] bytes as `pai_eyes::gaze::patch` cuts it from the frame
//! (224 square, red, green and blue interleaved, the face normalised as
//! ETH-XGaze takes it). The answer is two little-endian f32, the gaze's
//! pitch and yaw in radians in the patch's own camera, `(0, 0)` straight
//! into it. Its own pinned file and heat budget (`Config::gaze_each`); the
//! same peer check, privacy rule, framing and thread as `faces`. Beside it,
//! `gaze_mesh` is `mesh` on the face cut from the frame at its own size for
//! the gaze ([`gaze_mesh_ask_line`]): the mesh's model and Store folder, its
//! own net and budget (`Config::gaze_mesh_each`), so the gaze never spends
//! the mouth's.
//!
//! With `,expression` in the switch (its model from the Store's
//! `expression` folder) or `--faces-expression-model`, the same socket also
//! answers `expression` (#1671): HSEmotion's EfficientNet-B0, eight
//! expressions, int16 inside: [`expression_ask_line`], then the near face
//! as the eyes cut it for this read (the detector's box, square on its
//! longer side: the eyes' `expression::cut` or `cut_full`), enlarged to
//! [`EXPRESSION_SIDE`] square,
//! red, green and blue bytes interleaved ([`EXPRESSION_BYTES`]); the
//! model's own normalisation is inside it. The answer is the one tensor,
//! `[1, 8]`, the eight expressions' scores, read by the eyes. Its own pinned
//! file and heat budget (`Config::expression_each`); the same peer check,
//! privacy rule, framing and thread as `faces`.
//!
//! With `,activity` in the switch (its model from the Store's `activity`
//! folder) or `--faces-activity-model`, the same socket also answers
//! `activity` (#10529): Perception Encoder Core B16's image tower, int16
//! inside: [`activity_ask_line`], then the picture as the eyes make it for
//! the activity read, the square around the look's tallest face (or its
//! middle square) scaled to [`ACTIVITY_SIDE`], red, green and blue bytes
//! interleaved ([`ACTIVITY_BYTES`]); the model's own `(v / 255 - 0.5) / 0.5` is inside
//! it. The answer is the one tensor, `[1, 768]`, the picture's
//! embedding (not yet of length one), read by the eyes. Its own pinned file
//! and heat budget (`Config::activity_each`); the same peer check, privacy
//! rule and framing as `faces`, on a thread of its own as the expression
//! read's.
//!
//! Only `pai-eyes.service` run as `lampos` may ask, as the kernel names
//! the connector (`SO_PEERCRED` and its cgroup); any other is closed
//! unanswered and counted. Its own heat budget (`Config::each`), apart from
//! apps' `pose`; refused while the lamp is private, read at the ask and
//! again after the run, as `pose` is. Bounded: the socket is served on one
//! thread, one ask at a time, so one frame is in flight at most; an ask has
//! [`WAIT`] for all its bytes; a run past [`RUN_DEADLINE`] has hung and the
//! watchdog ends the process, as for `pose`.
use crate::{
    engine::{Backend, Format, Input, LoadError, Net, Quant, Tensor},
    model::{ModelManifest, Source, Store},
    service::{Channels, Conditions, Keys, Refused, Spawn},
};
use pai_msgs::HeatLevel;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError, TryLockError,
        atomic::{AtomicU64, Ordering},
        mpsc::{SyncSender, TrySendError},
    },
    time::{Duration, Instant},
};

/// The op's name, on the ask and the answer.
pub const OP: &str = "faces";
/// The converted model's file, as `models/training/npu-yunet/` makes it.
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
pub const EYES_UNIT: &str = "pai-eyes.service";
/// The longest ask line read.
pub const MOST_LINE_BYTES: u64 = 1024;
/// How long one asker has for its whole ask, line and frame.
pub const WAIT: Duration = Duration::from_millis(500);
/// A run longer than this has hung (one takes about 2 ms on lamp-6baf):
/// the watchdog ends the process.
pub const RUN_DEADLINE: Duration = Duration::from_secs(2);

/// The mesh's op, its converted model and its pin: the hard-calibrated
/// int16 conversion (`models/training/npu-yunet/`, mesh), the one with headroom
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
/// its input half floats (`models/training/npu-yunet/`, the face print).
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

/// The expression read's op, its converted model and its pin (#1671):
/// HSEmotion's EfficientNet-B0 (`enet_b0_8_best_vgaf`, eight AffectNet
/// expressions), int16 inside, 224 square; its top class matched the float
/// model's on 3,060 of 3,068 RAF-DB faces (lamp-vision-evals
/// `models/npu-expression`, its report in the pre-release
/// `lampos-rows-10790`). The product owner approved AffectNet-trained
/// mood models for the product on 15 Dec, as relayed on #10529
/// (<https://github.com/autonomous-ai/physical-ai/issues/10529#issuecomment-7726443908>).
pub const EXPRESSION_OP: &str = "expression";
pub const EXPRESSION_MODEL_FILE: &str = "hsemotion_enet_b0_224_int16.nb";
pub const EXPRESSION_MODEL_BYTES: u64 = 7_387_344;
pub const EXPRESSION_MODEL_SHA256: &str =
    "d222219c575ecbad4d6b8aeb840194fe1223ddfb7835ab6f9a257a752765e231";
/// The face: 224 square, red, green, blue bytes interleaved.
pub const EXPRESSION_SIDE: usize = 224;
pub const EXPRESSION_BYTES: usize = 3 * EXPRESSION_SIDE * EXPRESSION_SIDE;
pub const EXPRESSION_LAYOUT: &str = "rgb_interleaved";
/// Its one output, the eight expressions' scores.
pub const EXPRESSION_OUTPUTS: usize = 1;

/// The activity read's op, its converted model and its pin (#10529):
/// Meta's Perception Encoder Core B16 image tower (`facebook/PE-Core-B16-224`
/// made at 256, Apache-2.0 weights), int16 inside, 256 square, its one
/// output the 768-number image embedding. Its first block's attention is
/// rewritten for int16 without changing what it computes (keys centred,
/// heads apart: `models/training/npu-yunet/pe-b16/`), so the int16
/// embedding agrees with float's (cosine p50 0.9992). It reads 90.2% of
/// 712 unseen items where S16 read 79.2%. Larger than other ops' models:
/// [`crate::model::MOST_ACTIVITY_MODEL_BYTES`].
pub const ACTIVITY_OP: &str = "activity";
pub const ACTIVITY_MODEL_FILE: &str = "pe_core_b16_image_256_b0split_int16.nb";
pub const ACTIVITY_MODEL_BYTES: u64 = 161_861_088;
pub const ACTIVITY_MODEL_SHA256: &str =
    "657f54a5dd2a28556de72a7eef83768f50f61e2838f899afec14ae808cb6df7d";
/// The picture: 256 square, red, green, blue bytes interleaved.
pub const ACTIVITY_SIDE: usize = 256;
pub const ACTIVITY_BYTES: usize = 3 * ACTIVITY_SIDE * ACTIVITY_SIDE;
pub const ACTIVITY_LAYOUT: &str = "rgb_interleaved";
/// Its one output, the image embedding.
pub const ACTIVITY_OUTPUTS: usize = 1;

/// Light-ASD's visual encoder (#9157): its op, its converted model (the
/// authors' Conv3d, fine-tuned on 14 AMI meetings cut as the lamp cuts
/// frames, int16 inside; `models/training/npu-yunet/convert_asd.sh`) and its pin.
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

/// The body's op (`humans/bodies/tracked`, the eyes' `bodies`): MoveNet,
/// `pose`'s own model, run by the service's `pose` path on the eyes' input
/// (`Service::pose_rgb`), not by a slot of this socket: the same Store model,
/// rules and heat budget as an app's, as the client [`POSE_CLIENT`], on the
/// body's own thread ([`serve_posing`]).
pub const POSE_OP: &str = "pose";
/// MoveNet Lightning's input: 192 by 192, red, green and blue interleaved,
/// as `pai_eyes::bodies::input` fits a frame into it.
pub const POSE_SIDE: usize = 192;
pub const POSE_BYTES: usize = 3 * POSE_SIDE * POSE_SIDE;
pub const POSE_LAYOUT: &str = "rgb_interleaved";
/// The `pose` client the eyes' body runs are admitted as.
pub const POSE_CLIENT: &str = "eyes";
/// The service's `pose` of one input, as the socket runs it.
pub type Pose =
    Arc<dyn Fn(&[u8], Instant, &dyn Fn() -> Conditions) -> Result<Value, Refused> + Send + Sync>;

/// The gaze's op (`gaze`), its converted model and its pin: ptgaze's
/// ETH-XGaze ResNet-18, uint8 asymmetric affine inside (2.9 ms a run on
/// lamp-6baf against int16's 8.5, within 0.71 degrees of float), its 224
/// square patch's bytes in (`models/training/npu-yunet/gaze/`).
pub const GAZE_OP: &str = "gaze";
pub const GAZE_MODEL_FILE: &str = "xgaze_resnet18_224_uint8.nb";
pub const GAZE_MODEL_BYTES: u64 = 7_375_528;
pub const GAZE_MODEL_SHA256: &str =
    "fb24973a8adda212b4027b7d86856c4f615979e58930bb1a86d5a956c91ed31f";
/// The face's patch: 224 square, red, green, blue interleaved.
pub const GAZE_SIDE: usize = 224;
pub const GAZE_BYTES: usize = 3 * GAZE_SIDE * GAZE_SIDE;
pub const GAZE_LAYOUT: &str = "rgb_interleaved";
/// Its answer: the gaze's pitch and yaw, sent as two f32.
pub const GAZE_ANSWER_SHAPE: [usize; 2] = [1, 2];
/// The gaze's mesh (`gaze_mesh`): Face Mesh V2, the mesh's own pinned
/// model and Store folder, on the face the eyes cut from the frame at its
/// own size for the gaze, with its own budget and net apart from the
/// mouth's `mesh`; served with `,gaze` beside `,mesh`.
pub const GAZE_MESH_OP: &str = "gaze_mesh";

/// The palm detector's op (the gestures goal, `docs/npu.md`, "`palm` and
/// `hand`"): MediaPipe's palm detector (OpenCV Zoo's 2023feb), converted at
/// its 192x192 input, int16 inside, u8 in: [`palm_ask_line`], then
/// [`PALM_BYTES`] bytes as `pai_eyes::hands::palm_input` cuts them (red,
/// green, blue interleaved, 0 to 255); the answer is its two raw outputs,
/// the 2016 anchors' 18 numbers and their scores, which the eyes decode
/// (`hands::decode_palms`). Asked only while a person is near the lamp.
pub const PALM_OP: &str = "palm";
pub const PALM_MODEL_FILE: &str = "palm_detection_mediapipe_2023feb_192_int16.nb";
pub const PALM_MODEL_BYTES: u64 = 1_751_616;
pub const PALM_MODEL_SHA256: &str =
    "d01a969efdc5e75307bf46f28d976abfb96ee499ada5db7bbb8f4fe7e26b9623";
pub const PALM_SIDE: usize = 192;
pub const PALM_BYTES: usize = 3 * PALM_SIDE * PALM_SIDE;
pub const PALM_LAYOUT: &str = "rgb_interleaved";
pub const PALM_OUTPUTS: usize = 2;

/// The hand landmarks' op: MediaPipe's hand landmarks (OpenCV Zoo's
/// 2023feb), at its 224x224 input, int16 inside, u8 in: [`hand_ask_line`],
/// then [`HAND_BYTES`] bytes as `pai_eyes::hands::HandCrop::input` cuts
/// them; the answer is its raw outputs, the 21 points' 63 numbers, how sure
/// it is of a hand and which hand, read by `hands::decode_hand`. Asked
/// only for a palm the detector found.
pub const HAND_OP: &str = "hand";
pub const HAND_MODEL_FILE: &str = "handpose_estimation_mediapipe_2023feb_224_int16.nb";
pub const HAND_MODEL_BYTES: u64 = 1_858_400;
pub const HAND_MODEL_SHA256: &str =
    "d98b4db2a61cd36be36a75fce9075d077c09161122d17603e177ccb8a0054da3";
pub const HAND_SIDE: usize = 224;
pub const HAND_BYTES: usize = 3 * HAND_SIDE * HAND_SIDE;
pub const HAND_LAYOUT: &str = "rgb_interleaved";
pub const HAND_OUTPUTS: usize = 3;

/// How each model's outputs are read, as its Store manifest's `head` says
/// (`model::heads_for`): YuNet's twelve raw tensors, decoded by the eyes;
/// Face Mesh V2's 1434 landmark numbers.
pub const HEAD: &str = "yunet";
pub const MESH_HEAD: &str = "face-mesh-v2";
/// HSEmotion's eight scores, read by the eyes.
pub const EXPRESSION_HEAD: &str = "hsemotion-8";
/// Perception Encoder Core B16's 768-number image embedding, read by the
/// eyes' own linear head.
pub const ACTIVITY_HEAD: &str = "pe-core-b16-image";
/// SFace's 128 numbers (`fc1`), made of length one by the eyes.
pub const PRINT_HEAD: &str = "sface";
/// Light-ASD's two encoders' 25 x 128 features, read by the eyes' GRUs.
pub const ASD_VISUAL_HEAD: &str = "light-asd-visual";
pub const ASD_AUDIO_HEAD: &str = "light-asd-audio";
/// The gaze's two numbers, pitch and yaw.
pub const GAZE_HEAD: &str = "eth-xgaze-resnet18";
/// The palm detector's two raw outputs and the hand landmarks', decoded by
/// the eyes (`pai_eyes::hands`).
pub const PALM_HEAD: &str = "palm-mediapipe";
pub const HAND_HEAD: &str = "hand-mediapipe";

/// The eyes' switch, read here too (the same line in pai-npu.service and
/// pai-eyes.service): with `shadow` or `on` the Store's `faces` model is
/// fetched and served, with `,mesh` after either the `mesh` model too,
/// with `,print` (or `,print=shadow`) the `print` model, with `,asd`
/// Light-ASD's two encoders (#9157), with `,gaze` the gaze's model, with
/// `,expression` the expression read's model (#1671), and with `,activity`
/// the activity read's (#10529).
pub const SWITCH: &str = "PAI_EYES_NPU";

/// What [`SWITCH`] asks of pai-npu, read as pai-eyes reads it
/// (`pai_eyes::npu::Switch`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub faces: bool,
    pub mesh: bool,
    pub print: bool,
    pub asd: bool,
    pub gaze: bool,
    pub expression: bool,
    pub activity: bool,
}

impl Wanted {
    pub const OFF: Self = Self {
        faces: false,
        mesh: false,
        print: false,
        asd: false,
        gaze: false,
        expression: false,
        activity: false,
    };

    /// `shadow` or `on`: faces; then any of `,mesh`, `,print` or
    /// `,print=shadow`, `,asd`, `,gaze`, `,expression` and `,activity`, each
    /// once, in any order (`on,mesh,print,asd,gaze,expression,activity`):
    /// those too. Unset, empty or `off` is off; anything else is off and
    /// said, as the eyes say it.
    pub fn parse(value: Option<&str>) -> Result<Self, String> {
        let refused = || {
            format!(
                "{SWITCH}={:?} is not off, or shadow or on with ,mesh, ,print or ,print=shadow, ,asd, ,gaze, ,expression and ,activity: off",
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
                "gaze" if !wanted.gaze => wanted.gaze = true,
                "expression" if !wanted.expression => wanted.expression = true,
                "activity" if !wanted.activity => wanted.activity = true,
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

/// The ask's line for a mesh crop of [`MESH_BYTES`].
pub fn mesh_ask_line() -> Value {
    json!({"op": MESH_OP, "width": MESH_SIDE, "height": MESH_SIDE, "layout": MESH_LAYOUT, "bytes": MESH_BYTES})
}

/// The ask's line for an aligned face of [`PRINT_BYTES`].
pub fn print_ask_line() -> Value {
    json!({"op": PRINT_OP, "width": PRINT_SIDE, "height": PRINT_SIDE, "layout": PRINT_LAYOUT, "bytes": PRINT_BYTES})
}

/// The ask's line for a gaze's mesh crop of [`MESH_BYTES`].
pub fn gaze_mesh_ask_line() -> Value {
    json!({"op": GAZE_MESH_OP, "width": MESH_SIDE, "height": MESH_SIDE, "layout": MESH_LAYOUT, "bytes": MESH_BYTES})
}

/// The ask's line for a gaze patch of [`GAZE_BYTES`].
pub fn gaze_ask_line() -> Value {
    json!({"op": GAZE_OP, "width": GAZE_SIDE, "height": GAZE_SIDE, "layout": GAZE_LAYOUT, "bytes": GAZE_BYTES})
}

/// The ask's line for a face of [`EXPRESSION_BYTES`].
pub fn expression_ask_line() -> Value {
    json!({"op": EXPRESSION_OP, "width": EXPRESSION_SIDE, "height": EXPRESSION_SIDE, "layout": EXPRESSION_LAYOUT, "bytes": EXPRESSION_BYTES})
}

/// The ask's line for a picture of [`ACTIVITY_BYTES`].
pub fn activity_ask_line() -> Value {
    json!({"op": ACTIVITY_OP, "width": ACTIVITY_SIDE, "height": ACTIVITY_SIDE, "layout": ACTIVITY_LAYOUT, "bytes": ACTIVITY_BYTES})
}

/// The ask's line for one second of a face's crops, [`ASD_VISUAL_BYTES`].
pub fn asd_visual_ask_line() -> Value {
    json!({"op": ASD_VISUAL_OP, "frames": ASD_FRAMES, "width": ASD_SIDE, "height": ASD_SIDE, "layout": ASD_VISUAL_LAYOUT, "bytes": ASD_VISUAL_BYTES})
}

/// The ask's line for one second's MFCCs, [`ASD_AUDIO_BYTES`].
pub fn pose_ask_line() -> Value {
    json!({"op": POSE_OP, "width": POSE_SIDE, "height": POSE_SIDE, "layout": POSE_LAYOUT, "bytes": POSE_BYTES})
}

pub fn asd_audio_ask_line() -> Value {
    json!({"op": ASD_AUDIO_OP, "mfcc": ASD_MFCC, "frames": ASD_MFCC_FRAMES, "layout": ASD_AUDIO_LAYOUT, "bytes": ASD_AUDIO_BYTES})
}

/// The ask's line for a palm detector's input of [`PALM_BYTES`].
pub fn palm_ask_line() -> Value {
    json!({"op": PALM_OP, "width": PALM_SIDE, "height": PALM_SIDE, "layout": PALM_LAYOUT, "bytes": PALM_BYTES})
}

/// The ask's line for a hand's crop of [`HAND_BYTES`].
pub fn hand_ask_line() -> Value {
    json!({"op": HAND_OP, "width": HAND_SIDE, "height": HAND_SIDE, "layout": HAND_LAYOUT, "bytes": HAND_BYTES})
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
    /// two are served on a thread of their own and wait for the NPU, and so
    /// are the expression read (#1671) and the activity read (#10529), each
    /// on another.
    pub first: bool,
    /// How many runs the heat budget lets through in each of its windows:
    /// two for the visual encoder (one each for up to two faces a second),
    /// one for any other.
    pub per_window: usize,
    /// An op asked beside the looks, not by them (`gaze`, `gaze_mesh`): its
    /// model is loaded on a thread of its own ([`Faces::preload_aside`]),
    /// never on the socket's, so its load (about a second) never holds a
    /// look; until then its asks are `unavailable`.
    pub aside: bool,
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
    aside: false,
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
    aside: false,
};

/// The gaze's mesh: [`MESH`]'s crop and answer under its own op.
pub const GAZE_MESH: Spec = Spec {
    op: GAZE_MESH_OP,
    aside: true,
    ..MESH
};

/// HSEmotion's: the near face's detector box, square on its longer side
/// (the eyes' `expression::cut` or `cut_full`), enlarged to 224 square,
/// interleaved bytes, as the mesh's crop.
pub const EXPRESSION: Spec = Spec {
    op: EXPRESSION_OP,
    line: &[("width", EXPRESSION_SIDE), ("height", EXPRESSION_SIDE)],
    layout: EXPRESSION_LAYOUT,
    bytes: EXPRESSION_BYTES,
    input: Input {
        width: EXPRESSION_SIDE,
        height: EXPRESSION_SIDE,
        planar: false,
        half: false,
        raw: None,
    },
    convert: Convert::AsAsked,
    outputs: EXPRESSION_OUTPUTS,
    answer: Answered::Tensors,
    first: false,
    per_window: 1,
    aside: false,
};

/// Perception Encoder Core B16's: the square around the look's tallest
/// face (or its middle square) scaled to 256, interleaved bytes.
pub const ACTIVITY: Spec = Spec {
    op: ACTIVITY_OP,
    line: &[("width", ACTIVITY_SIDE), ("height", ACTIVITY_SIDE)],
    layout: ACTIVITY_LAYOUT,
    bytes: ACTIVITY_BYTES,
    input: Input {
        width: ACTIVITY_SIDE,
        height: ACTIVITY_SIDE,
        planar: false,
        half: false,
        raw: None,
    },
    convert: Convert::AsAsked,
    outputs: ACTIVITY_OUTPUTS,
    answer: Answered::Tensors,
    first: false,
    per_window: 1,
    aside: false,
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
    aside: false,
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
    aside: false,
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
    aside: false,
};

/// The gaze's: the face's 224 square patch, interleaved, its answer two f32.
pub const GAZE: Spec = Spec {
    op: GAZE_OP,
    line: &[("width", GAZE_SIDE), ("height", GAZE_SIDE)],
    layout: GAZE_LAYOUT,
    bytes: GAZE_BYTES,
    input: Input {
        width: GAZE_SIDE,
        height: GAZE_SIDE,
        planar: false,
        half: false,
        raw: None,
    },
    convert: Convert::AsAsked,
    outputs: 1,
    answer: Answered::F32 {
        shape: GAZE_ANSWER_SHAPE,
    },
    first: true,
    per_window: 1,
    aside: true,
};

/// The palm detector's: a 192 square of the frame, interleaved. Two a
/// window: the eyes may look for palms in two places of one frame (around
/// the near face, and the whole frame while a computer wants a hand).
pub const PALM: Spec = Spec {
    op: PALM_OP,
    line: &[("width", PALM_SIDE), ("height", PALM_SIDE)],
    layout: PALM_LAYOUT,
    bytes: PALM_BYTES,
    input: Input {
        width: PALM_SIDE,
        height: PALM_SIDE,
        planar: false,
        half: false,
        raw: None,
    },
    convert: Convert::AsAsked,
    outputs: PALM_OUTPUTS,
    answer: Answered::Tensors,
    first: true,
    per_window: 2,
    aside: false,
};

/// The hand landmarks': a hand's 224 square crop, interleaved. Two a
/// window: two hands in one look.
pub const HAND: Spec = Spec {
    op: HAND_OP,
    line: &[("width", HAND_SIDE), ("height", HAND_SIDE)],
    layout: HAND_LAYOUT,
    bytes: HAND_BYTES,
    input: Input {
        width: HAND_SIDE,
        height: HAND_SIDE,
        planar: false,
        half: false,
        raw: None,
    },
    convert: Convert::AsAsked,
    outputs: HAND_OUTPUTS,
    answer: Answered::Tensors,
    first: true,
    per_window: 2,
    aside: false,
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
    /// The mesh's own budget at ok, warm and hot: 20, 8 and 2 a second.
    pub mesh_each: [Duration; 3],
    /// The gaze's mesh's own budget (`gaze_mesh`, the same model on the face
    /// cut from the frame at its own size), apart from the mouth's: one
    /// crop each 200 ms, 1 s and 4 s, as the gaze's (under the looks' 250 ms
    /// at ok, so a look's jitter never meets it).
    pub gaze_mesh_each: [Duration; 3],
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
    /// The gaze's own budget at ok, warm and hot: one patch each 200 ms,
    /// 1 s and 4 s (the eyes ask one a look, at most four a second, 250 ms
    /// apart give or take a look's jitter).
    pub gaze_each: [Duration; 3],
    /// The gaze model's size and SHA-256: [`GAZE_MODEL_BYTES`] and
    /// [`GAZE_MODEL_SHA256`].
    pub gaze_bytes: u64,
    pub gaze_sha256: String,
    /// The palm detector's and the hand landmarks' own budgets at ok, warm
    /// and hot, each two runs a window: one window each 250 ms, 500 ms and
    /// 2 s (the eyes look at most four times a second, for at most two
    /// places and two hands).
    pub palm_each: [Duration; 3],
    pub hand_each: [Duration; 3],
    /// Their models' sizes and SHA-256s: [`PALM_MODEL_BYTES`],
    /// [`PALM_MODEL_SHA256`], [`HAND_MODEL_BYTES`] and [`HAND_MODEL_SHA256`].
    pub palm_bytes: u64,
    pub palm_sha256: String,
    pub hand_bytes: u64,
    pub hand_sha256: String,
    /// The expression read's own budget at ok, warm and hot: 2, 1 and one
    /// each 4 s (the eyes read the near face at most every 2 s).
    pub expression_each: [Duration; 3],
    /// Its model's size and SHA-256: [`EXPRESSION_MODEL_BYTES`] and
    /// [`EXPRESSION_MODEL_SHA256`].
    pub expression_bytes: u64,
    pub expression_sha256: String,
    /// The activity read's own budget at ok, warm and hot: one run each
    /// 5 s, 10 s and 30 s (the eyes read the picture at most every 5 s
    /// while a face is in view).
    pub activity_each: [Duration; 3],
    /// Its model's size and SHA-256: [`ACTIVITY_MODEL_BYTES`] and
    /// [`ACTIVITY_MODEL_SHA256`].
    pub activity_bytes: u64,
    pub activity_sha256: String,
}

/// The hands' budget at ok, warm and hot.
const HANDS_EACH: [Duration; 3] = [
    Duration::from_millis(250),
    Duration::from_millis(500),
    Duration::from_secs(2),
];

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
            gaze_mesh_each: [
                Duration::from_millis(200),
                Duration::from_secs(1),
                Duration::from_secs(4),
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
            gaze_each: [
                Duration::from_millis(200),
                Duration::from_secs(1),
                Duration::from_secs(4),
            ],
            gaze_bytes: GAZE_MODEL_BYTES,
            gaze_sha256: GAZE_MODEL_SHA256.to_owned(),
            palm_each: HANDS_EACH,
            hand_each: HANDS_EACH,
            palm_bytes: PALM_MODEL_BYTES,
            palm_sha256: PALM_MODEL_SHA256.to_owned(),
            hand_bytes: HAND_MODEL_BYTES,
            hand_sha256: HAND_MODEL_SHA256.to_owned(),
            expression_each: [
                Duration::from_millis(500),
                Duration::from_secs(1),
                Duration::from_secs(4),
            ],
            expression_bytes: EXPRESSION_MODEL_BYTES,
            expression_sha256: EXPRESSION_MODEL_SHA256.to_owned(),
            activity_each: [
                Duration::from_secs(5),
                Duration::from_secs(10),
                Duration::from_secs(30),
            ],
            activity_bytes: ACTIVITY_MODEL_BYTES,
            activity_sha256: ACTIVITY_MODEL_SHA256.to_owned(),
        }
    }
}

/// The settings `pai-npu serve` takes for `faces`.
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
    /// The gaze's model: from the Store with `,gaze` in the switch, or by
    /// path ([`Settings::with_gaze_path`]).
    pub gaze_model: Option<Origin>,
    /// The palm detector and the hand landmarks (the gestures goal), both or
    /// neither: from the Store whenever `faces` is (no switch of their
    /// own), or by path ([`Settings::with_hands_paths`]).
    pub hands_models: Option<(Origin, Origin)>,
    /// The expression read's model (#1671): from the Store with
    /// `,expression` in the switch, or by path
    /// ([`Settings::with_expression_path`]).
    pub expression_model: Option<Origin>,
    /// The activity read's model (#10529): from the Store with `,activity`
    /// in the switch, or by path ([`Settings::with_activity_path`]).
    pub activity_model: Option<Origin>,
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
                gaze_model: None,
                hands_models: None,
                expression_model: None,
                activity_model: None,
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
                gaze_model: wanted.gaze.then_some(Origin::Store),
                hands_models: Some((Origin::Store, Origin::Store)),
                expression_model: wanted.expression.then_some(Origin::Store),
                activity_model: wanted.activity.then_some(Origin::Store),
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

    /// The gaze's model by path, for development (`--faces-gaze-model`):
    /// only beside `faces`' own model by path. None given: the settings as
    /// they are.
    pub fn with_gaze_path(
        settings: Option<Self>,
        gaze: Option<&str>,
    ) -> Result<Option<Self>, String> {
        match (gaze, settings) {
            (None, settings) => Ok(settings),
            (Some(gaze), Some(mut settings)) if matches!(settings.model, Origin::Path(_)) => {
                settings.gaze_model = Some(Origin::Path(gaze.into()));
                Ok(Some(settings))
            }
            (Some(_), _) => {
                Err("--faces-gaze-model needs --faces-socket and --faces-model".to_owned())
            }
        }
    }

    /// The palm detector and the hand landmarks by path, for development
    /// and a lamp check before the Store serves them (`--faces-palm-model`
    /// and `--faces-hand-model`): both or neither, wherever `faces` runs,
    /// its other models by path or from the Store. Neither given: the
    /// settings as they are.
    pub fn with_hands_paths(
        settings: Option<Self>,
        palm: Option<&str>,
        hand: Option<&str>,
    ) -> Result<Option<Self>, String> {
        match (palm, hand) {
            (None, None) => Ok(settings),
            (Some(palm), Some(hand)) => match settings {
                Some(mut settings) => {
                    settings.hands_models =
                        Some((Origin::Path(palm.into()), Origin::Path(hand.into())));
                    Ok(Some(settings))
                }
                None => Err(
                    "--faces-palm-model and --faces-hand-model need faces served (--faces-socket, with --faces-model or the switch on)"
                        .to_owned(),
                ),
            },
            _ => Err("--faces-palm-model and --faces-hand-model go together".to_owned()),
        }
    }

    /// The expression read's model by path, for development
    /// (`--faces-expression-model`), only beside `faces`' own model by
    /// path. None given: the settings as they are.
    pub fn with_expression_path(
        settings: Option<Self>,
        path: Option<&str>,
    ) -> Result<Option<Self>, String> {
        match (path, settings) {
            (None, settings) => Ok(settings),
            (Some(path), Some(mut settings)) if matches!(settings.model, Origin::Path(_)) => {
                settings.expression_model = Some(Origin::Path(path.into()));
                Ok(Some(settings))
            }
            (Some(_), _) => {
                Err("--faces-expression-model needs --faces-socket and --faces-model".to_owned())
            }
        }
    }

    /// The activity read's model by path, for development
    /// (`--faces-activity-model`), only beside `faces`' own model by path.
    /// None given: the settings as they are.
    pub fn with_activity_path(
        settings: Option<Self>,
        path: Option<&str>,
    ) -> Result<Option<Self>, String> {
        match (path, settings) {
            (None, settings) => Ok(settings),
            (Some(path), Some(mut settings)) if matches!(settings.model, Origin::Path(_)) => {
                settings.activity_model = Some(Origin::Path(path.into()));
                Ok(Some(settings))
            }
            (Some(_), _) => {
                Err("--faces-activity-model needs --faces-socket and --faces-model".to_owned())
            }
        }
    }

    /// Whether any of its models comes from the Store.
    pub fn from_store(&self) -> bool {
        self.model == Origin::Store
            || self.mesh_model == Some(Origin::Store)
            || self.print_model == Some(Origin::Store)
            || self.gaze_model == Some(Origin::Store)
            || self.expression_model == Some(Origin::Store)
            || self.activity_model == Some(Origin::Store)
            || matches!(
                self.asd_models,
                Some((Origin::Store, _) | (_, Origin::Store))
            )
            || matches!(
                self.hands_models,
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
    /// The eyes' body asks answered `unavailable` because its thread has
    /// stopped.
    pub pose_stopped: AtomicU64,
    /// The eyes' body asks dropped unrun, having waited [`POSE_STALE`] for
    /// the body's thread.
    pub pose_stale: AtomicU64,
    pub peers_refused: AtomicU64,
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
        }
    }
}

/// The models served beside the detector's, each where it comes from, if
/// it is served.
#[derive(Default)]
struct Beside {
    mesh: Option<Origin>,
    print: Option<Origin>,
    asd: Option<(Origin, Origin)>,
    gaze: Option<Origin>,
    hands: Option<(Origin, Origin)>,
    expression: Option<Origin>,
    activity: Option<Origin>,
}

pub struct Faces {
    config: Config,
    backend: Box<dyn Backend>,
    detector: Slot,
    mesh: Option<Slot>,
    print: Option<Slot>,
    /// Light-ASD's visual and audio encoders (#9157), both or neither.
    asd: Option<(Slot, Slot)>,
    gaze: Option<Slot>,
    /// The gaze's mesh: the mesh's model under its own op and budget, with
    /// `gaze` and `mesh` both served; a Store model through the mesh's slot.
    gaze_mesh: Option<Slot>,
    /// The palm detector and the hand landmarks, both or neither.
    hands: Option<(Slot, Slot)>,
    /// The expression read's model (#1671).
    expression: Option<Slot>,
    /// The activity read's model (#10529).
    activity: Option<Slot>,
    /// The Store, for a slot whose model comes from it.
    from_store: Option<Arc<FromStore>>,
    /// The NPU, one network at a time: a look's op takes it only if it is
    /// free (`busy` at once otherwise), Light-ASD's wait for it
    /// ([`Spec::first`]).
    npu: Mutex<()>,
    /// The run or load under way on the socket's own thread, by the real
    /// clock, and its deadline; the one on Light-ASD's thread; the one on
    /// the expression read's; and the one on the activity read's.
    running: Mutex<Option<(Instant, Duration)>>,
    asd_running: Mutex<Option<(Instant, Duration)>>,
    expression_running: Mutex<Option<(Instant, Duration)>>,
    /// The load under way on the aside thread ([`Spec::aside`]), and that
    /// thread's nudge: none until [`serve`] starts it.
    aside_running: Mutex<Option<(Instant, Duration)>>,
    aside: Mutex<Option<SyncSender<()>>>,
    activity_running: Mutex<Option<(Instant, Duration)>>,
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
            Beside {
                mesh: mesh_model.map(Origin::Path),
                print: print_model.map(Origin::Path),
                ..Beside::default()
            },
            backend,
            None,
        )
    }

    /// `faces`, and `gaze` with `gaze_model`, both by path.
    pub fn with_gaze(
        config: Config,
        model: PathBuf,
        gaze_model: Option<PathBuf>,
        backend: Box<dyn Backend>,
    ) -> Arc<Self> {
        Self::build(
            config,
            Origin::Path(model),
            Beside {
                gaze: gaze_model.map(Origin::Path),
                ..Beside::default()
            },
            backend,
            None,
        )
    }

    /// `faces`, and the expression read with `expression_model`, both by
    /// path.
    pub fn with_expression(
        config: Config,
        model: PathBuf,
        expression_model: Option<PathBuf>,
        backend: Box<dyn Backend>,
    ) -> Arc<Self> {
        Self::build(
            config,
            Origin::Path(model),
            Beside {
                expression: expression_model.map(Origin::Path),
                ..Beside::default()
            },
            backend,
            None,
        )
    }

    /// `faces`, and the activity read with `activity_model`, both by path.
    pub fn with_activity(
        config: Config,
        model: PathBuf,
        activity_model: Option<PathBuf>,
        backend: Box<dyn Backend>,
    ) -> Arc<Self> {
        Self::build(
            config,
            Origin::Path(model),
            Beside {
                activity: activity_model.map(Origin::Path),
                ..Beside::default()
            },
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
            Beside {
                asd: asd_models.map(|(visual, audio)| (Origin::Path(visual), Origin::Path(audio))),
                ..Beside::default()
            },
            backend,
            None,
        )
    }

    /// `faces`, and the palm detector and hand landmarks with
    /// `hands_models` (palm, hand), all by path.
    pub fn with_hands(
        config: Config,
        model: PathBuf,
        hands_models: Option<(PathBuf, PathBuf)>,
        backend: Box<dyn Backend>,
    ) -> Arc<Self> {
        Self::build(
            config,
            Origin::Path(model),
            Beside {
                hands: hands_models.map(|(palm, hand)| (Origin::Path(palm), Origin::Path(hand))),
                ..Beside::default()
            },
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
            Beside {
                mesh: settings.mesh_model.clone(),
                print: settings.print_model.clone(),
                asd: settings.asd_models.clone(),
                gaze: settings.gaze_model.clone(),
                hands: settings.hands_models.clone(),
                expression: settings.expression_model.clone(),
                activity: settings.activity_model.clone(),
            },
            backend,
            from_store.map(Arc::new),
        ))
    }

    fn build(
        config: Config,
        model: Origin,
        beside: Beside,
        backend: Box<dyn Backend>,
        from_store: Option<Arc<FromStore>>,
    ) -> Arc<Self> {
        let Beside {
            mesh: mesh_model,
            print: print_model,
            asd: asd_models,
            gaze: gaze_model,
            hands: hands_models,
            expression: expression_model,
            activity: activity_model,
        } = beside;
        let detector = Slot::new(
            DETECTOR,
            model,
            (config.model_bytes, config.model_sha256.clone()),
            config.each,
        );
        let mesh = mesh_model.clone().map(|origin| {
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
        let expression = expression_model.map(|origin| {
            Slot::new(
                EXPRESSION,
                origin,
                (config.expression_bytes, config.expression_sha256.clone()),
                config.expression_each,
            )
        });
        let activity = activity_model.map(|origin| {
            Slot::new(
                ACTIVITY,
                origin,
                (config.activity_bytes, config.activity_sha256.clone()),
                config.activity_each,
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
        // The gaze's mesh, with the gaze and the mouth's mesh both served:
        // the mesh's file and pin, its own budget and net.
        let gaze_mesh = mesh_model
            .clone()
            .filter(|_| gaze_model.is_some())
            .map(|origin| {
                Slot::new(
                    GAZE_MESH,
                    origin,
                    (config.mesh_bytes, config.mesh_sha256.clone()),
                    config.gaze_mesh_each,
                )
            });
        let gaze = gaze_model.map(|origin| {
            Slot::new(
                GAZE,
                origin,
                (config.gaze_bytes, config.gaze_sha256.clone()),
                config.gaze_each,
            )
        });
        let hands = hands_models.map(|(palm, hand)| {
            (
                Slot::new(
                    PALM,
                    palm,
                    (config.palm_bytes, config.palm_sha256.clone()),
                    config.palm_each,
                ),
                Slot::new(
                    HAND,
                    hand,
                    (config.hand_bytes, config.hand_sha256.clone()),
                    config.hand_each,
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
            gaze,
            gaze_mesh,
            hands,
            expression,
            activity,
            from_store,
            npu: Mutex::new(()),
            running: Mutex::new(None),
            asd_running: Mutex::new(None),
            expression_running: Mutex::new(None),
            aside_running: Mutex::new(None),
            aside: Mutex::new(None),
            activity_running: Mutex::new(None),
            counts: Counts::default(),
        })
    }

    /// Loads the models now, if they are not, so the first look does not
    /// wait for them. What failed first, if anything did.
    /// A look's models (`faces`, `mesh`, `print`, and the hands' `palm` and
    /// `hand`, about 2 MB each), on the socket's own thread; Light-ASD's are
    /// [`Faces::preload_asd`], the gaze's [`Faces::preload_aside`] and the
    /// expression read's [`Faces::preload_expression`], each on its own; the
    /// activity read's is loaded at its first ask ([`Faces::preload_activity`]).
    pub fn preload(&self, now: Instant) -> Result<(), Refused> {
        let (palm, hand) = match &self.hands {
            Some((palm, hand)) => (Some(palm), Some(hand)),
            None => (None, None),
        };
        self.preload_slots(
            std::iter::once(&self.detector)
                .chain(self.mesh.as_ref())
                .chain(self.print.as_ref())
                .chain(palm)
                .chain(hand),
            now,
        )
    }

    /// The models asked beside the looks ([`Spec::aside`]: `gaze` and
    /// `gaze_mesh`), on their own thread: a load of one never holds a look.
    pub fn preload_aside(&self, now: Instant) -> Result<(), Refused> {
        self.preload_slots(self.gaze.iter().chain(self.gaze_mesh.as_ref()), now)
    }

    /// Whether an op is asked beside the looks here.
    pub fn serves_aside(&self) -> bool {
        self.gaze.is_some() || self.gaze_mesh.is_some()
    }

    /// Asks the aside thread to load what it has not: true if there is one.
    fn nudge_aside(&self) -> bool {
        match &*self.aside.lock().expect("aside") {
            Some(nudge) => {
                // One nudge waiting is enough.
                let _ = nudge.try_send(());
                true
            }
            None => false,
        }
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

    /// The expression read's model, if it is served (#1671): on its own
    /// thread, so its 7.4 MB checked and loaded (and tried again after a
    /// failed load, or once the Store's fetch ends) never hold a look.
    pub fn preload_expression(&self, now: Instant) -> Result<(), Refused> {
        self.preload_slots(self.expression.iter(), now)
    }

    /// Whether the expression read's model is served.
    pub fn serves_expression(&self) -> bool {
        self.expression.is_some()
    }

    /// The activity read's model, if it is served (#10529), loaded now. The
    /// socket's activity thread doesn't call it: there the model is checked
    /// and loaded at the first ask (and tried again after a failed load, or
    /// once the Store's fetch ends), on that thread, so it never holds a
    /// look, and a lamp whose owner said no to seen activity never loads it.
    pub fn preload_activity(&self, now: Instant) -> Result<(), Refused> {
        self.preload_slots(self.activity.iter(), now)
    }

    /// Whether the activity read's model is served.
    pub fn serves_activity(&self) -> bool {
        self.activity.is_some()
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
                // The gaze's mesh is the mesh's Store model: its file, kept
                // and fetched through the mesh's slot alone.
                Origin::Store if slot.spec.op == GAZE_MESH_OP => {
                    let mesh = self.mesh.as_ref().ok_or_else(|| {
                        Refused::new("unavailable", "gaze_mesh: no mesh model is served", None)
                    })?;
                    self.kept_or_fetched(mesh, now)?
                }
                Origin::Store => self.kept_or_fetched(slot, now)?,
            };
            let pinned = check_model(&model, slot.pin.0, &slot.pin.1);
            let loaded = pinned.map_err(LoadError::Failed).and_then(|()| {
                *self.load_clock(slot).lock().expect("running") =
                    Some((Instant::now(), crate::service::LOAD_DEADLINE));
                let loaded = self.backend.load(&model);
                *self.load_clock(slot).lock().expect("running") = None;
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
                    eprintln!("[pai-npu] {op} model {} loaded", model.display());
                    *slot.failed.lock().expect("failed") = None;
                    *net = Some(loaded);
                }
                Err(error) => {
                    let why = error.to_string();
                    eprintln!(
                        "[pai-npu] the {op} model did not load, again in {} s: {why}",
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
    /// ask again; no thread reads the folder while a fetch writes it, since
    /// a fetch is started only under the slot's `fetching` lock, after the
    /// read, and the next read waits for its end (the socket's thread, and
    /// the aside thread for the gaze's mesh, which is the mesh's model).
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
                    "[pai-npu] the kept {op} model {} is not the one this build pins: removed",
                    kept.manifest.id
                );
                from.store.remove(op);
            }
            Ok(None) => {}
            Err(why) => eprintln!("[pai-npu] {op}: {why}"),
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
                        "[pai-npu] the {op} model's fetch failed, again in {} s: {why}",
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
                    "mesh: not served here (no --faces-mesh-model, or no ,mesh in PAI_EYES_NPU)",
                    None,
                )
            })?,
            Some(PRINT_OP) => self.print.as_ref().ok_or_else(|| {
                Refused::new(
                    "bad_request",
                    "print: not served here (no --faces-print-model, or no ,print in PAI_EYES_NPU)",
                    None,
                )
            })?,
            Some(GAZE_MESH_OP) => self.gaze_mesh.as_ref().ok_or_else(|| {
                Refused::new(
                    "bad_request",
                    "gaze_mesh: not served here (no ,gaze and ,mesh in PAI_EYES_NPU, or no --faces-gaze-model and --faces-mesh-model)",
                    None,
                )
            })?,
            Some(GAZE_OP) => self.gaze.as_ref().ok_or_else(|| {
                Refused::new(
                    "bad_request",
                    "gaze: not served here (no --faces-gaze-model, or no ,gaze in PAI_EYES_NPU)",
                    None,
                )
            })?,
            Some(op @ (PALM_OP | HAND_OP)) => {
                let (palm, hand) = self.hands.as_ref().ok_or_else(|| {
                    Refused::new(
                        "bad_request",
                        format!(
                            "{op}: not served here (faces by path without --faces-palm-model and --faces-hand-model)"
                        ),
                        None,
                    )
                })?;
                if op == PALM_OP { palm } else { hand }
            }
            Some(EXPRESSION_OP) => self.expression.as_ref().ok_or_else(|| {
                Refused::new(
                    "bad_request",
                    "expression: not served here (no --faces-expression-model, or no ,expression in PAI_EYES_NPU)",
                    None,
                )
            })?,
            Some(ACTIVITY_OP) => self.activity.as_ref().ok_or_else(|| {
                Refused::new(
                    "bad_request",
                    "activity: not served here (no --faces-activity-model, or no ,activity in PAI_EYES_NPU)",
                    None,
                )
            })?,
            Some(op @ (ASD_VISUAL_OP | ASD_AUDIO_OP)) => {
                let (visual, audio) = self.asd.as_ref().ok_or_else(|| {
                    Refused::new(
                        "bad_request",
                        format!(
                            "{op}: not served here (no --faces-asd-visual-model, or no ,asd in PAI_EYES_NPU)"
                        ),
                        None,
                    )
                })?;
                if op == ASD_VISUAL_OP { visual } else { audio }
            }
            _ => {
                return Err(Refused::new(
                    "bad_request",
                    "op: faces, mesh, print, gaze, gaze_mesh, expression, activity, palm, hand, asd_visual or asd_audio",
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
        let first = conditions();
        if first.private {
            return Err(private());
        }
        let slot = self.slot_for(asked)?;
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
        // before any budget is spent (the eyes do that look on the CPU).
        let gate = if slot.spec.first {
            match self.npu.try_lock() {
                Ok(gate) => Some(gate),
                Err(TryLockError::WouldBlock) => {
                    return Err(Refused::new(
                        "busy",
                        "the NPU is running Light-ASD's encoder, the expression read or the activity read: a look is never queued behind it",
                        Some(ASD_BUSY_RETRY),
                    ));
                }
                // The gate guards no data, only the NPU's turn: one left by
                // a thread that panicked holding it is free, and taken as
                // is, never a panic on the socket's thread.
                Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
            }
        } else {
            None
        };
        {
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
            last.push_back(now);
            while last.len() > slot.spec.per_window {
                last.pop_front();
            }
        }
        // An op asked beside the looks is loaded on its own thread, never
        // here: until then, `unavailable` (with no aside thread, as in a
        // test that asks without serving, it is loaded here).
        if slot.spec.aside && net.is_none() && self.nudge_aside() {
            return Err(self.aside_refusal(slot, now));
        }
        let loaded = self.loaded(slot, &mut net, now)?;
        // Light-ASD's encoders wait for the NPU: at most a look's run, a few
        // milliseconds; at start, or after a look's model failed to load,
        // that look's load too (it holds the gate through `loaded`, its
        // `busy` coming before any budget is spent), at most LOAD_DEADLINE.
        let _gate = match gate {
            Some(gate) => gate,
            None => self.npu.lock().unwrap_or_else(PoisonError::into_inner),
        };
        *self.clock(slot).lock().expect("running") =
            Some((Instant::now(), self.config.run_deadline));
        let run = loaded.run(frame);
        *self.clock(slot).lock().expect("running") = None;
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
                Ok(Answer {
                    line: json!({
                        "ok": true,
                        "op": slot.spec.op,
                        "model": model,
                        "ms": ms,
                        "tensors": tensors,
                        "bytes": bytes.len(),
                    }),
                    bytes,
                })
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

    /// How long the run or load under way has taken, once past its
    /// deadline: the watchdog's cue.
    pub fn hung(&self, now: Instant) -> Option<Duration> {
        [
            &self.running,
            &self.asd_running,
            &self.aside_running,
            &self.expression_running,
            &self.activity_running,
        ]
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
        } else if slot.spec.op == EXPRESSION_OP {
            &self.expression_running
        } else if slot.spec.op == ACTIVITY_OP {
            &self.activity_running
        } else {
            &self.asd_running
        }
    }

    /// Why an op asked beside the looks is not run, its model not loaded:
    /// `busy` while its load or its Store fetch is under way or due, so the
    /// eyes' breaker never counts it (an ask after pai-npu starts, with a
    /// face in view, would otherwise keep the gaze off for its cool-off);
    /// `unavailable`, counted, after a load or fetch failed, until it is
    /// tried again.
    fn aside_refusal(&self, slot: &Slot, now: Instant) -> Refused {
        let op = slot.spec.op;
        if let Some((why, retry_at)) = slot.failed.lock().expect("failed").clone()
            && now < retry_at
        {
            return Refused::new(
                "unavailable",
                format!("the {op} model is unavailable: {why}"),
                Some(retry_at - now),
            );
        }
        // A Store model's fetch: the gaze's mesh's is the mesh's.
        let fetch = match (&slot.origin, op) {
            (Origin::Store, GAZE_MESH_OP) => self.mesh.as_ref(),
            (Origin::Store, _) => Some(slot),
            _ => None,
        };
        if let Some(fetch) = fetch
            && let Fetching::Waiting { why, retry_at, .. } =
                &*fetch.fetching.lock().expect("fetching")
            && now < *retry_at
        {
            return Refused::new(
                "unavailable",
                format!("the {op} model is unavailable: {why}"),
                Some(*retry_at - now),
            );
        }
        Refused::new(
            "busy",
            format!("the {op} model is not loaded yet: it loads beside the looks"),
            Some(ASIDE_RETRY),
        )
    }

    /// The watchdog's clock for the thread that loads `slot`'s model: the
    /// aside thread's for an op asked beside the looks.
    fn load_clock(&self, slot: &Slot) -> &Mutex<Option<(Instant, Duration)>> {
        if slot.spec.aside {
            &self.aside_running
        } else {
            self.clock(slot)
        }
    }
}

/// How long an op asked beside the looks is told to wait while its model
/// loads on its own thread.
pub const ASIDE_RETRY: Duration = Duration::from_secs(1);

/// How long a look told `busy` behind Light-ASD's encoder is told to wait.
pub const ASD_BUSY_RETRY: Duration = Duration::from_millis(50);
/// How many of Light-ASD's asks wait for its thread; one more is `busy`
/// (a second's worth: two faces' visual asks and the audio one).
pub const ASD_QUEUE: usize = 3;
/// How many of the eyes' body asks wait for the body's thread while one
/// runs; one more is `busy`. The eyes ask one at a time, so a second waits
/// only behind one they gave up on (a first load, an app's run).
pub const POSE_QUEUE: usize = 1;
/// How long a body ask told `busy` is told to wait.
pub const POSE_BUSY_RETRY: Duration = Duration::from_millis(100);
/// A body ask that waited this long for the body's thread is dropped there,
/// unread and unrun: the eyes give up on a run at 300 ms
/// (`pai_eyes::bodies::WAIT`), and one run for nobody would still spend
/// their rate and apps' share of the NPU.
pub const POSE_STALE: Duration = Duration::from_millis(300);
/// How many of the expression read's asks wait for its thread; one more is
/// `busy` (the eyes ask one at a time, at most one every 2 s).
pub const EXPRESSION_QUEUE: usize = 1;
/// How many of the activity read's asks wait for its thread; one more is
/// `busy` (the eyes ask one at a time, at most one every 5 s).
pub const ACTIVITY_QUEUE: usize = 1;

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
        "[pai-npu] {op} model {} ({}) fetched from the Store and kept",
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

/// Only `pai-eyes.service` run as `uid`, as the kernel names the
/// connector by `SO_PEERCRED` and its cgroup; none named (off Linux) is
/// never it.
pub fn eyes_only(uid: Option<u32>) -> May {
    Arc::new(move |stream| {
        pai_ipc::caller::is_unit_as(pai_ipc::caller::of_stream(stream).as_ref(), uid, EYES_UNIT)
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
    serve_posing(listener, faces, conditions, may, wait, None);
}

/// [`serve_within`], and with `pose`, [`POSE_OP`] too: the eyes' body
/// input, its line checked on this socket's thread, then handed to a thread
/// of its own (`faces-pose`, at most [`POSE_QUEUE`] waiting, `busy` past
/// that) that reads its bytes and runs it by the service's `pose`; one that
/// waited [`POSE_STALE`] for it is dropped unrun. A body's
/// run can wait on the service (a first load of MoveNet, an app's run, a
/// model swap): a look's ask is never read or run behind it.
pub fn serve_posing(
    listener: UnixListener,
    faces: Arc<Faces>,
    conditions: Arc<dyn Fn() -> Conditions + Send + Sync>,
    may: May,
    wait: Duration,
    pose: Option<Pose>,
) {
    // The models asked beside the looks load on a thread of their own, at
    // once and again whenever an ask finds one not loaded.
    if faces.serves_aside() {
        let (nudge, nudged) = std::sync::mpsc::sync_channel::<()>(1);
        *faces.aside.lock().expect("aside") = Some(nudge);
        let worker = faces.clone();
        std::thread::Builder::new()
            .name("faces-aside".to_owned())
            .spawn(move || {
                let _ = worker.preload_aside(Instant::now());
                for () in nudged {
                    let _ = worker.preload_aside(Instant::now());
                }
            })
            .expect("the aside thread");
    }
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
    // The expression read (#1671) the same way, on a thread of its own: its
    // model's load and its run wait there for the NPU, never on a look.
    let expression = faces.serves_expression().then(|| {
        let (send, receive) = std::sync::mpsc::sync_channel::<Pending>(EXPRESSION_QUEUE);
        let (worker, worker_conditions) = (faces.clone(), conditions.clone());
        std::thread::Builder::new()
            .name("faces-expression".to_owned())
            .spawn(move || {
                let _ = worker.preload_expression(Instant::now());
                for pending in receive {
                    let until = Instant::now() + pending.wait;
                    pending.finish(&worker, worker_conditions.as_ref(), until);
                }
            })
            .expect("the expression read's thread");
        send
    });
    let posing = pose.map(|pose| {
        let (send, receive) = std::sync::mpsc::sync_channel::<Pending>(POSE_QUEUE);
        let (worker, worker_conditions) = (faces.clone(), conditions.clone());
        std::thread::Builder::new()
            .name("faces-pose".to_owned())
            .spawn(move || {
                for pending in receive {
                    // One the eyes have given up on is never run.
                    if pending.began.elapsed() >= POSE_STALE {
                        let stale = worker.counts.pose_stale.fetch_add(1, Ordering::Relaxed) + 1;
                        // The first, then each hundredth.
                        if stale == 1 || stale.is_multiple_of(100) {
                            eprintln!(
                                "[pai-npu] faces: {stale} body ask(s) dropped unrun, each waited {} ms for the body's thread",
                                POSE_STALE.as_millis()
                            );
                        }
                        continue;
                    }
                    // Its bytes' wait starts now, after the ask before it.
                    let until = Instant::now() + pending.wait;
                    if let Some(answered) =
                        pose_run(&pending, &pose, worker_conditions.as_ref(), until)
                    {
                        answer(&pending.stream, &worker, answered);
                    }
                }
            })
            .expect("the body's thread");
        send
    });
    // The activity read (#10529) the same way, on a thread of its own, but
    // its 161.9 MB model is loaded at the first ask, not before: the eyes ask
    // only with the owner's seen-activity yes, so a lamp whose owner said no
    // never loads it.
    let activity = faces.serves_activity().then(|| {
        let (send, receive) = std::sync::mpsc::sync_channel::<Pending>(ACTIVITY_QUEUE);
        let (worker, worker_conditions) = (faces.clone(), conditions.clone());
        std::thread::Builder::new()
            .name("faces-activity".to_owned())
            .spawn(move || {
                for pending in receive {
                    let until = Instant::now() + pending.wait;
                    pending.finish(&worker, worker_conditions.as_ref(), until);
                }
            })
            .expect("the activity read's thread");
        send
    });
    let queues = Queues {
        asd: asd.as_ref(),
        expression: expression.as_ref(),
        pose: posing.as_ref(),
        activity: activity.as_ref(),
    };
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        if !may(&stream) {
            let refused = faces.counts.peers_refused.fetch_add(1, Ordering::Relaxed) + 1;
            // The first, then each hundredth: a local process can't fill
            // the journal.
            if refused == 1 || refused.is_multiple_of(100) {
                eprintln!(
                    "[pai-npu] faces: {refused} connection(s) refused: only {EYES_UNIT} may ask"
                );
            }
            let _ = stream.shutdown(std::net::Shutdown::Both);
            continue;
        }
        one(stream, &faces, conditions.as_ref(), wait, &queues);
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

/// The threads off the socket's own, each with its queue, when served.
struct Queues<'a> {
    asd: Option<&'a SyncSender<Pending>>,
    expression: Option<&'a SyncSender<Pending>>,
    pose: Option<&'a SyncSender<Pending>>,
    activity: Option<&'a SyncSender<Pending>>,
}

/// One ask on `stream`: its line read here; a look's frame read, run and
/// answered here, Light-ASD's, the expression read's and the activity
/// read's handed to their threads (`busy` if [`ASD_QUEUE`],
/// [`EXPRESSION_QUEUE`] or [`ACTIVITY_QUEUE`] already wait) and a body's to
/// its own (`busy` if [`POSE_QUEUE`] already wait).
fn one(
    stream: UnixStream,
    faces: &Faces,
    conditions: &dyn Fn() -> Conditions,
    wait: Duration,
    queues: &Queues,
) {
    let _ = stream.set_write_timeout(Some(wait));
    // A look's whole ask, its line and its frame, has `wait` from now.
    let began = Instant::now();
    let until = began + wait;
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
        began,
    };
    if pending.asked["op"].as_str() == Some(POSE_OP) {
        pose_handed(pending, faces, queues.pose);
        return;
    }
    let op = pending.asked["op"].as_str();
    match (queues.asd, queues.expression, queues.activity, op) {
        (_, Some(expression), _, Some(EXPRESSION_OP)) => {
            queued(pending, expression, faces, "expression", EXPRESSION_QUEUE);
        }
        (_, _, Some(activity), Some(ACTIVITY_OP)) => {
            queued(pending, activity, faces, "activity", ACTIVITY_QUEUE);
        }
        (Some(asd), _, _, Some(ASD_VISUAL_OP | ASD_AUDIO_OP)) => {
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
                // Light-ASD again until pai-npu restarts, so its asks are
                // `unavailable`, never a `busy` that says they wait.
                Err(TrySendError::Disconnected(pending)) => {
                    let stopped = faces.counts.asd_stopped.fetch_add(1, Ordering::Relaxed) + 1;
                    // The first, then each hundredth.
                    if stopped == 1 || stopped.is_multiple_of(100) {
                        eprintln!(
                            "[pai-npu] faces: Light-ASD's thread has stopped: {stopped} of its ask(s) answered unavailable"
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

/// The eyes' body ask, its line read: refused from the line alone (another
/// shape, no `pose` served here), or handed to the body's thread, `busy` if
/// [`POSE_QUEUE`] already wait. Never read or run on this thread.
fn pose_handed(pending: Pending, faces: &Faces, pose: Option<&SyncSender<Pending>>) {
    let asked = &pending.asked;
    if asked["width"].as_u64() != Some(POSE_SIDE as u64)
        || asked["height"].as_u64() != Some(POSE_SIDE as u64)
        || asked["layout"].as_str() != Some(POSE_LAYOUT)
        || asked["bytes"].as_u64() != Some(POSE_BYTES as u64)
    {
        answer(
            &pending.stream,
            faces,
            Err(Refused::new(
                "bad_request",
                format!("pose: {POSE_SIDE}x{POSE_SIDE} {POSE_LAYOUT}, {POSE_BYTES} bytes"),
                None,
            )),
        );
        return;
    }
    let Some(pose) = pose else {
        answer(
            &pending.stream,
            faces,
            Err(Refused::new("unavailable", "pose is not served here", None)),
        );
        return;
    };
    match pose.try_send(pending) {
        Ok(()) => {}
        Err(TrySendError::Full(pending)) => answer(
            &pending.stream,
            faces,
            Err(Refused::new(
                "busy",
                format!("{POSE_QUEUE} body ask(s) already wait"),
                Some(POSE_BUSY_RETRY),
            )),
        ),
        // Its thread has stopped (it panicked): nothing runs a body again
        // until pai-npu restarts.
        Err(TrySendError::Disconnected(pending)) => {
            let stopped = faces.counts.pose_stopped.fetch_add(1, Ordering::Relaxed) + 1;
            // The first, then each hundredth.
            if stopped == 1 || stopped.is_multiple_of(100) {
                eprintln!(
                    "[pai-npu] faces: the body's thread has stopped: {stopped} of its ask(s) answered unavailable"
                );
            }
            answer(
                &pending.stream,
                faces,
                Err(Refused::new(
                    "unavailable",
                    "the body's thread has stopped",
                    None,
                )),
            );
        }
    }
}

/// On the body's thread: its bytes read by `until`, run by the service's
/// `pose`; `None` when its bytes did not come (nothing is answered, as for
/// a frame cut short).
fn pose_run(
    pending: &Pending,
    pose: &Pose,
    conditions: &dyn Fn() -> Conditions,
    until: Instant,
) -> Option<Result<Answer, Refused>> {
    let mut frame = vec![0u8; POSE_BYTES];
    let mut reader = std::io::Cursor::new(pending.leftover.clone()).chain(Within {
        stream: &pending.stream,
        until,
    });
    reader.read_exact(&mut frame).ok()?;
    Some(pose(&frame, Instant::now(), conditions).map(|mut value| {
        value["op"] = json!(POSE_OP);
        value["bytes"] = json!(0);
        Answer {
            line: value,
            bytes: Vec::new(),
        }
    }))
}

/// An ask handed to the `read`'s own thread (the expression or the activity
/// read), `busy` if `limit` already wait for it, `unavailable` if its
/// thread has stopped (it panicked) until pai-npu restarts, as Light-ASD's.
fn queued(pending: Pending, queue: &SyncSender<Pending>, faces: &Faces, read: &str, limit: usize) {
    match queue.try_send(pending) {
        Ok(()) => {}
        Err(TrySendError::Full(pending)) => answer(
            &pending.stream,
            faces,
            Err(Refused::new(
                "busy",
                format!("{limit} {read} ask(s) already wait"),
                Some(Duration::from_millis(100)),
            )),
        ),
        Err(TrySendError::Disconnected(pending)) => answer(
            &pending.stream,
            faces,
            Err(Refused::new(
                "unavailable",
                format!("the {read} read's thread has stopped"),
                None,
            )),
        ),
    }
}

/// An ask whose line is read: its frame still to read, then run and
/// answered.
struct Pending {
    stream: UnixStream,
    asked: Value,
    /// The frame's bytes already read with the line.
    leftover: Vec<u8>,
    /// How long a Light-ASD or body asker has for the rest of its bytes,
    /// from when its thread takes it (after the asks before it); a look's
    /// frame has what is left of its line's.
    wait: Duration,
    /// When its connection was taken.
    began: Instant,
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
                faces.ask(&self.asked, &frame, Instant::now(), conditions)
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
