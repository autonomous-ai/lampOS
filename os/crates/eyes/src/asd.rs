//! Light-ASD, an audio-visual speaker read, while a line is heard (#9157;
//! the contract is lamp-vision-evals `data/attention-climb-20261208/
//! ASD-CONTRACT.md` §3, the design and its measures ASD-NPU.md beside it).
//!
//! With [`ENVIRONMENT`] on, and `PAI_EYES_SPEAKING_HEARD`, `PAI_EYES_NPU`'s
//! `,asd` and the eyes' own speech detector (`PAI_EYES_SPEECH_OWN`, on whose
//! thread the sound is made, [`mfcc`]), the camera runs at 25 frames a second
//! (about 21 arrive). While the voice hears a line, every frame (kept as the
//! camera made it until its crop, then decoded by libjpeg-turbo only in the
//! faces' columns and the rows its crops read, the frame first cut to those
//! rows at its restart markers, [`decode_rows_read`]) gives each near face
//! (one or two, [`crate::who::NEAR_ENOUGH`] tall) a 112 x 112 grey crop, cut as
//! Light-ASD's own `Columbia_test.py` cuts it ([`crop`]), [`LOOKAHEAD_FRAMES`]
//! after the frame came, its box the median of the frames on both sides and
//! moved between looks ([`between`]); the last 2 s of crops stay in memory only
//! ([`Ring`]), never written anywhere. Each face is read every [`HOP_US`]: its
//! last second of crops (a slot with no frame filled from its neighbours,
//! [`Ring::second_filled`]) goes to pai-npu's `asd_visual`, the same second's
//! 100 MFCC frames to `asd_audio` ([`crate::npu::asd`]), and the two embeddings
//! to the [`Head`] here on the CPU: Light-ASD's two GRUs and its classifier. A
//! frame read twice scores the mean of both ([`merged`]); a frame scored over
//! [`ASD_BAR`] reads speaking; a face whose read has at least half its frames
//! over it is read `yes`, else `no` ([`Verdicts`]). The speaking read takes
//! that verdict for [`FRESH_US`] (`speaking::Mouths::set_asd`); with none,
//! outside lines, or when any part fails, #9796's reading
//! (`PAI_EYES_SPEAKING_HEARD`) decides, said once and counted every minute.
//! The MFCCs are the eyes' own, made from `mic2/audio` on the speech detector's
//! thread ([`mfcc`]).
//!
//! [`Asd`] runs two threads, neither waited for: one decodes and crops
//! ([`Cropper`]), the other asks pai-npu and the head ([`Asker`]) through a
//! queue of one per face ([`ASK_QUEUE`]), so a slow NPU never stops the
//! crops and two faces' seconds, due on the same frame, are both read.
//!
//! Nothing of a face or a sound leaves the process but the asks to pai-npu,
//! and nothing is written: each crop and MFCC goes [`RING_US`] after it was
//! taken, by its own age (checked on every frame and every
//! [`IDLE_CHECK_US`]), and everything at once on [`Asd::clear`] (the camera
//! closed or failed, seeing not permitted). A read is checked again before
//! each of its two asks ([`may_ask`]), so nothing from before a clear
//! reaches pai-npu after it.

use crate::npu::{self, Breaker, Failure};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, mpsc},
    time::{Duration, Instant},
};

/// `on` exactly: the speaking read uses Light-ASD while a line is heard.
pub const ENVIRONMENT: &str = "PAI_EYES_SPEAKING_ASD";
/// The head's weights (`asd_head_f32.bin`); for development, another path.
pub const HEAD_ENVIRONMENT: &str = "PAI_EYES_ASD_HEAD";
/// Where `lamp-update install` places the head (`deploy/product/models.json`,
/// from `models-2026-12-11`).
pub const HEAD_FILE: &str = "/opt/pai/eyes/models/asd_head_f32.bin";
/// The head's pin: the GRUs and classifier of the same fine-tune as the
/// encoders pai-npu pins (#9821, Light-ASD on 14 AMI meetings;
/// `asd_head_export.py`). Another head beside those encoders scores wrong
/// with no error, so the service refuses it ([`Head::load_pinned`]); the
/// replay takes any head (`--head`).
pub const HEAD_BYTES: u64 = 793_624;
pub const HEAD_SHA256: &str = "20080c028d185a3ffeb83d31c4e9d20ff146a2c34b07637a6f0d1ec3f0065bcd";
/// A frame scored over this reads speaking: lossAV's logit for "speaking",
/// as Columbia_test reads it. 0.4 is the bar picked on validation only for
/// the encoders #9821 pins and their head ([`HEAD_SHA256`]): a second with
/// half its frames over it caught 75.4% (494 of 655) and 75.1% (538 of 716)
/// of the held-out meetings' speaking seconds at 2.6% (67 of 2,535) and 2.4%
/// (79 of 3,334) false, read only while a line is heard; bar 0 caught 80.5%
/// (527 of 655) and 81.7% (585 of 716) at 4.1% (105 of 2,535) and 4.4% (148
/// of 3,334) (lamp-vision-evals `data/attention-climb-20261208/RESULTS.md`,
/// #9827's replay at ad7d19da24, counted in
/// `docs/verification/attention-20261208-10/asd/`).
pub const ASD_BAR: f32 = 0.4;
/// Light-ASD's crop scale (`cropScale`).
pub const CROP_SCALE: f64 = 0.40;
/// Boxes a face's crop centre and size are the median of.
pub const SMOOTHING: usize = 13;
/// Frames the read waits before it crops one (0.2 s at 25 a second): the
/// crop's box is then the median over frames on both sides of it, and a
/// box held between two looks is moved toward the next look, as
/// Columbia_test smooths over the whole track. A verdict comes 0.2 s later.
pub const LOOKAHEAD_FRAMES: usize = 5;
/// How often a lone near face is read: every second. A half second
/// (`pai-eyes-replay --hop-ms 500`) read AMI's held-out meeting with 0.9%
/// false against 2.0% at the same bar, but it doubles the NPU's time (about
/// 0.56 s a second against the contract's 0.30), pai-npu allows one
/// `asd_audio` a second, and the looks it makes busy fall to the CPU.
pub const HOP_US: u64 = WINDOW_US;
/// How long crops and MFCCs are kept: the last 2 s, in memory.
pub const RING_US: u64 = 2_000_000;
/// One read's span: a second.
pub const WINDOW_US: u64 = 1_000_000;
/// A video frame's span at 25 a second.
pub const FRAME_US: u64 = 40_000;
/// A sound frame's span.
pub const MFCC_FRAME_US: u64 = 10_000;
/// Slots of a second's 25 that may have no frame of their own, each filled
/// from its neighbours (`Ring::second_filled`): about 21 frames a second
/// arrive of the camera's 25 (sdk/GUIDE.md), so about 4 are missing in any
/// second; 10 leaves room for a frame dropped on the way.
pub const MOST_MISSING_FRAMES: usize = 10;
/// Sound frames of a second's 100 that may be missing.
pub const MOST_MISSING_MFCC: usize = 10;
/// How long a face's verdict stands: its second and half another.
pub const FRESH_US: u64 = 1_500_000;
/// A face not offered for this long is forgotten, its crops with it.
pub const FORGET_US: u64 = RING_US;
/// Jobs that may wait for the worker: a few frames; a frame past that is
/// dropped and counted, never waited for.
pub const QUEUE: usize = 4;
/// How long the crop thread keeps frames undecoded, as the camera made
/// them, while no line wants their crops ([`Cropper::lazy`]): a read's
/// second and half a second more, so a line found up to about half a
/// second after it began still has every frame of the seconds it reads.
/// Within [`RING_US`], the crops' own bound.
pub const LAZY_HOLD_US: u64 = 1_500_000;
/// A line's seconds are read this long past the newest frame offered with
/// it ([`Job::line`]): its last looks' reads, whose frames the crop thread
/// reaches [`LOOKAHEAD_FRAMES`] after they came.
pub const LINE_TAIL_US: u64 = WINDOW_US;
/// How long a face's seconds that no line read are remembered
/// ([`Cropper::lazy`]): a line found later that wants one whose frames are
/// gone counts it let go ([`Counts::let_go`]) rather than forgetting it.
pub const SKIPPED_KEPT_US: u64 = 10_000_000;

use crate::npu::asd::{EMBEDDING, FRAMES, MFCC, MFCC_FRAMES, SIDE};

/// Whether [`ENVIRONMENT`] is `on`.
pub fn on() -> bool {
    on_for(pai_env::var(ENVIRONMENT).ok().as_deref())
}

/// The switch read from its value: on for `on` exactly; unset, empty or
/// anything else is off, and pai-eyes starts nothing of the read (the
/// camera's rate, the threads and the head are as without it).
pub fn on_for(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The head's path: [`HEAD_ENVIRONMENT`] if set, else [`HEAD_FILE`].
pub fn head_path() -> PathBuf {
    pai_env::var_os(HEAD_ENVIRONMENT)
        .filter(|path| !path.is_empty())
        .map_or_else(|| PathBuf::from(HEAD_FILE), PathBuf::from)
}

// ---------------------------------------------------------------------------
// The head: two GRUs and the classifier, on the CPU.

/// One GRU layer as PyTorch's `nn.GRU` (one layer, batch first, bias),
/// gates in its order: reset, update, new.
#[derive(Clone, Debug)]
struct Gru {
    hidden: usize,
    w_ih: Vec<f32>,
    w_hh: Vec<f32>,
    b_ih: Vec<f32>,
    b_hh: Vec<f32>,
}

/// Lanes [`dot`] sums in: two NEON registers of four.
const LANES: usize = 8;

/// a . b, summed in [`LANES`] lanes, then the lanes pairwise. A single
/// running sum waits on each add before the next can start; the lanes don't
/// wait on one another, so the compiler keeps them in vector registers and
/// the multiplies and adds go at the core's width. The order of the sum is
/// not a running sum's, so the last bits may differ: the head's scores move
/// by under 1e-6 on the tests (`the_batched_head_matches_the_step_by_step_one`)
/// and by 2e-6 at most on the real head's replay of a recording.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len());
    let mut lanes = [0.0f32; LANES];
    let (whole_a, whole_b) = (a.chunks_exact(LANES), b.chunks_exact(LANES));
    let (rest_a, rest_b) = (whole_a.remainder(), whole_b.remainder());
    for (x, y) in whole_a.zip(whole_b) {
        // Each lane by its own index: optimised, the compiler makes them two
        // vector multiplies and adds; unoptimised (the tests' build), they
        // still run without an iterator a number, faster than the running
        // sum's 2.4 times where a zip of zips was 3 times slower.
        lanes[0] += x[0] * y[0];
        lanes[1] += x[1] * y[1];
        lanes[2] += x[2] * y[2];
        lanes[3] += x[3] * y[3];
        lanes[4] += x[4] * y[4];
        lanes[5] += x[5] * y[5];
        lanes[6] += x[6] * y[6];
        lanes[7] += x[7] * y[7];
    }
    let mut sum = ((lanes[0] + lanes[4]) + (lanes[1] + lanes[5]))
        + ((lanes[2] + lanes[6]) + (lanes[3] + lanes[7]));
    for (x, y) in rest_a.iter().zip(rest_b) {
        sum += x * y;
    }
    sum
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// erf, to 1.2e-7 (Numerical Recipes' erfc).
fn erf(x: f64) -> f64 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.5 * z);
    let tail = t
        * (-z * z - 1.265_512_23
            + t * (1.000_023_68
                + t * (0.374_091_96
                    + t * (0.096_784_18
                        + t * (-0.186_288_06
                            + t * (0.278_868_07
                                + t * (-1.135_203_98
                                    + t * (1.488_515_87
                                        + t * (-0.822_152_23 + t * 0.170_872_77)))))))))
            .exp();
    if x >= 0.0 { 1.0 - tail } else { tail - 1.0 }
}

/// PyTorch's exact GELU.
fn gelu(x: f32) -> f32 {
    let x = f64::from(x);
    (0.5 * x * (1.0 + erf(x / std::f64::consts::SQRT_2))) as f32
}

impl Gru {
    /// Every frame's input projection, `b_ih + W_ih x`, at once: `xs` and
    /// the result frame-major, `hidden` and `3 hidden` numbers a frame. The
    /// inputs don't depend on the state, so they need not wait for the
    /// steps: each of `W_ih`'s rows is read once and used for every frame
    /// while it is in the cache, where the steps read the whole matrix
    /// again for each frame.
    fn inputs(&self, xs: &[f32]) -> Vec<f32> {
        let n = self.hidden;
        let gates = 3 * n;
        let frames = xs.len() / n;
        let mut gi = vec![0.0; frames * gates];
        for (row, (weights, bias)) in self.w_ih.chunks_exact(n).zip(&self.b_ih).enumerate() {
            for (frame, x) in xs.chunks_exact(n).enumerate() {
                gi[frame * gates + row] = bias + dot(weights, x);
            }
        }
        gi
    }

    /// The GRU over the frames of `xs` (frame-major, `hidden` numbers a
    /// frame) from a state of zeros: each frame's state, frame-major.
    fn run(&self, xs: &[f32]) -> Vec<f32> {
        let n = self.hidden;
        let gi = self.inputs(xs);
        let mut out = vec![0.0; xs.len()];
        let mut h = vec![0.0; n];
        let mut gh = vec![0.0; 3 * n];
        for (gi, next) in gi.chunks_exact(3 * n).zip(out.chunks_exact_mut(n)) {
            for ((slot, weights), bias) in
                gh.iter_mut().zip(self.w_hh.chunks_exact(n)).zip(&self.b_hh)
            {
                *slot = bias + dot(weights, &h);
            }
            for (j, value) in next.iter_mut().enumerate() {
                let reset = sigmoid(gi[j] + gh[j]);
                let update = sigmoid(gi[n + j] + gh[n + j]);
                let new = (gi[2 * n + j] + reset * gh[2 * n + j]).tanh();
                *value = (1.0 - update) * new + update * h[j];
            }
            h.copy_from_slice(next);
        }
        out
    }
}

/// Light-ASD's back end and classifier: the two embeddings added, a GRU,
/// GELU, the same backwards in time, GELU, then lossAV's 128 -> 2, of which
/// the "speaking" logit is the frame's score.
#[derive(Clone, Debug)]
pub struct Head {
    hidden: usize,
    forward: Gru,
    backward: Gru,
    fc_w: Vec<f32>,
    fc_b: [f32; 2],
}

/// The head file's first bytes.
pub const HEAD_MAGIC: &[u8; 8] = b"LASDHEAD";

impl Head {
    /// From its numbers in the file's order (`asd_head_export.py`): each
    /// GRU's weight_ih, weight_hh, bias_ih, bias_hh, forward then backward,
    /// then the classifier's weight and bias.
    pub fn from_numbers(hidden: usize, numbers: &[f32]) -> Result<Self, String> {
        let gate = 3 * hidden * hidden;
        let want = 2 * (2 * gate + 2 * 3 * hidden) + 2 * hidden + 2;
        if hidden == 0 || numbers.len() != want {
            return Err(format!(
                "{} numbers for a head of {hidden}, not {want}",
                numbers.len()
            ));
        }
        if numbers.iter().any(|number| !number.is_finite()) {
            return Err("a head number not a number".to_owned());
        }
        let mut at = 0;
        let mut take = |count: usize| {
            let part = numbers[at..at + count].to_vec();
            at += count;
            part
        };
        let mut gru = || Gru {
            hidden,
            w_ih: take(gate),
            w_hh: take(gate),
            b_ih: take(3 * hidden),
            b_hh: take(3 * hidden),
        };
        let forward = gru();
        let backward = gru();
        let fc_w = take(2 * hidden);
        let bias = take(2);
        Ok(Self {
            hidden,
            forward,
            backward,
            fc_w,
            fc_b: [bias[0], bias[1]],
        })
    }

    /// From the file's bytes: [`HEAD_MAGIC`], version 1 and the hidden size
    /// (u32 each), then the numbers, little-endian f32.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 16 || &bytes[..8] != HEAD_MAGIC {
            return Err("not a Light-ASD head file".to_owned());
        }
        let word = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        if word(8) != 1 {
            return Err(format!("a head file of version {}, not 1", word(8)));
        }
        let hidden = word(12) as usize;
        if hidden != EMBEDDING {
            return Err(format!("a head of {hidden}, not {EMBEDDING}"));
        }
        if !(bytes.len() - 16).is_multiple_of(4) {
            return Err("a head file cut short".to_owned());
        }
        let numbers: Vec<f32> = bytes[16..]
            .chunks_exact(4)
            .map(|four| f32::from_le_bytes([four[0], four[1], four[2], four[3]]))
            .collect();
        Self::from_numbers(hidden, &numbers)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        Self::from_bytes(&bytes)
    }

    /// [`Head::load`] for the service: the file must be the pinned head,
    /// [`HEAD_BYTES`] long with [`HEAD_SHA256`], checked before its numbers
    /// are read; any other is refused, never used.
    pub fn load_pinned(path: &Path) -> Result<Self, String> {
        let say = |why: String| format!("{}: {why}", path.display());
        let len = std::fs::metadata(path)
            .map_err(|error| say(error.to_string()))?
            .len();
        if len != HEAD_BYTES {
            return Err(say(format!(
                "{len} bytes on disk, not the pinned head's {HEAD_BYTES}: not read"
            )));
        }
        let bytes = std::fs::read(path).map_err(|error| say(error.to_string()))?;
        Self::from_pinned_bytes(&bytes).map_err(say)
    }

    /// The pin's check on a head file's bytes, then [`Head::from_bytes`].
    pub fn from_pinned_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() as u64 != HEAD_BYTES {
            return Err(format!(
                "{} bytes, not the pinned head's {HEAD_BYTES}",
                bytes.len()
            ));
        }
        let digest = Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        if digest != HEAD_SHA256 {
            return Err(format!(
                "not the pinned head: its SHA-256 begins {}, not {}",
                &digest[..8],
                &HEAD_SHA256[..8]
            ));
        }
        Self::from_bytes(bytes)
    }

    /// Each frame's score from its two embeddings, `audio` and `visual`,
    /// frame-major, `hidden` numbers a frame.
    pub fn scores(&self, audio: &[f32], visual: &[f32]) -> Result<Vec<f32>, String> {
        let n = self.hidden;
        if audio.len() != visual.len() || !audio.len().is_multiple_of(n) || audio.is_empty() {
            return Err(format!(
                "embeddings of {} and {} numbers",
                audio.len(),
                visual.len()
            ));
        }
        let frames = audio.len() / n;
        let xs: Vec<f32> = audio.iter().zip(visual).map(|(a, v)| a + v).collect();
        // Forward in time, GELU, then the frames turned round for the
        // backward GRU.
        let ys = self.forward.run(&xs);
        let mut back = Vec::with_capacity(ys.len());
        for y in ys.chunks_exact(n).rev() {
            back.extend(y.iter().copied().map(gelu));
        }
        let mut zs = self.backward.run(&back);
        zs.iter_mut().for_each(|z| *z = gelu(*z));
        // The backward GRU's k-th output is the frame `frames - 1 - k`'s.
        let mut scores = vec![0.0; frames];
        for (score, z) in scores.iter_mut().rev().zip(zs.chunks_exact(n)) {
            *score = dot(&self.fc_w[n..2 * n], z) + self.fc_b[1];
        }
        Ok(scores)
    }
}

// ---------------------------------------------------------------------------
// The crop: Light-ASD's own.

/// A face's box in the frame's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceBox {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

/// The faces a look gives Light-ASD's read to crop from the frames that
/// follow it: each near face's passing id and box (`BusOut::near_faces`, as
/// shares of the frame), or none from a lifted look (`dark::Looked::Lifted`).
/// A lifted look's faces were found in the dark picture lifted, but the read
/// crops the camera's own frames, near black there: its verdicts would say
/// what the dark does, and `speaking` steers the voice. So until a plain look
/// finds a face no frame is offered, and the speaking read goes on as with no
/// Light-ASD verdict.
pub fn faces_to_crop(near: Vec<(u32, [f32; 4])>, lifted: bool) -> Vec<(u32, FaceBox)> {
    if lifted {
        return Vec::new();
    }
    near.into_iter()
        .map(|(id, edges)| {
            (
                id,
                FaceBox {
                    x1: edges[0],
                    y1: edges[1],
                    x2: edges[2],
                    y2: edges[3],
                },
            )
        })
        .collect()
}

/// A crop's centre and half size, the median of a face's last
/// [`SMOOTHING`] boxes (Columbia_test median-filters them over the whole
/// track; the lamp has only the past).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Centre {
    pub s: f64,
    pub y: f64,
    pub x: f64,
}

/// A face's last boxes, for its [`Centre`].
#[derive(Clone, Debug, Default)]
pub struct Smoother {
    boxes: VecDeque<(f64, f64, f64)>,
}

fn median(values: impl Iterator<Item = f64>) -> f64 {
    let mut all: Vec<f64> = values.collect();
    all.sort_by(f64::total_cmp);
    all[all.len() / 2]
}

impl Smoother {
    pub fn push(&mut self, face: FaceBox) -> Centre {
        let s = f64::from((face.y2 - face.y1).max(face.x2 - face.x1)) / 2.0;
        let y = f64::from(face.y1 + face.y2) / 2.0;
        let x = f64::from(face.x1 + face.x2) / 2.0;
        self.boxes.push_back((s, y, x));
        while self.boxes.len() > SMOOTHING {
            self.boxes.pop_front();
        }
        Centre {
            s: median(self.boxes.iter().map(|b| b.0)),
            y: median(self.boxes.iter().map(|b| b.1)),
            x: median(self.boxes.iter().map(|b| b.2)),
        }
    }
}

/// A grey picture: `width` x `height` bytes, row by row.
#[derive(Clone, Copy, Debug)]
pub struct Grey<'a> {
    pub width: usize,
    pub height: usize,
    pub bytes: &'a [u8],
}

/// Python's `int()` of a float: toward zero.
fn int(value: f64) -> i64 {
    value.trunc() as i64
}

/// The padded image's rows and columns the crop reads (Columbia_test pads
/// the frame by `bsi` on every side with 110, then slices), in the padded
/// image's coordinates, clamped to it as numpy clamps a slice, and `bsi`.
fn slice(width: usize, height: usize, c: Centre) -> Option<(i64, i64, i64, i64, i64)> {
    let bs = c.s;
    // No crop for a half size of 0, below or not a number, before the
    // clamps: a negative one would clamp to a negative padded size.
    if bs.is_nan() || bs <= 0.0 {
        return None;
    }
    let bsi = int(bs * (1.0 + 2.0 * CROP_SCALE));
    let (my, mx) = (c.y + bsi as f64, c.x + bsi as f64);
    let (ph, pw) = (height as i64 + 2 * bsi, width as i64 + 2 * bsi);
    let r0 = int(my - bs).clamp(0, ph);
    let r1 = int(my + bs * (1.0 + 2.0 * CROP_SCALE)).clamp(0, ph);
    let c0 = int(mx - bs * (1.0 + CROP_SCALE)).clamp(0, pw);
    let c1 = int(mx + bs * (1.0 + CROP_SCALE)).clamp(0, pw);
    (r1 > r0 && c1 > c0 && bs > 0.0).then_some((r0, r1, c0, c1, bsi))
}

/// The frame's rows and columns a crop at `c` reads, `(x0, y0, x1, y1)`
/// with the ends past the last, clamped to the frame: all a partial decode
/// needs.
pub fn region(width: usize, height: usize, c: Centre) -> Option<(usize, usize, usize, usize)> {
    let (r0, r1, c0, c1, bsi) = slice(width, height, c)?;
    let clamp = |v: i64, most: usize| (v - bsi).clamp(0, most as i64) as usize;
    let region = (
        clamp(c0, width),
        clamp(r0, height),
        clamp(c1, width),
        clamp(r1, height),
    );
    (region.2 > region.0 && region.3 > region.1).then_some(region)
}

/// The resize's taps for one side, as OpenCV's `INTER_LINEAR` makes them
/// for 8-bit pictures: each destination index's source index and its two
/// weights, of 2048.
fn taps(source: usize, destination: usize) -> Vec<(usize, i32, i32)> {
    let scale = source as f64 / destination as f64;
    (0..destination)
        .map(|d| {
            let f = (d as f64 + 0.5) * scale - 0.5;
            let mut s = f.floor() as i64;
            let mut fraction = f - s as f64;
            if s < 0 {
                s = 0;
                fraction = 0.0;
            }
            if s >= source as i64 - 1 {
                s = source as i64 - 1;
                fraction = 0.0;
            }
            let w0 = ((1.0 - fraction) * 2048.0).round() as i32;
            let w1 = (fraction * 2048.0).round() as i32;
            (s as usize, w0, w1)
        })
        .collect()
}

/// A face's 112 x 112 grey crop at `c`, cut as Light-ASD's Columbia_test
/// cuts it: the frame padded with 110, a square of 2.8 half sizes from
/// `s` above the centre, resized to 224 (OpenCV's bilinear) and its middle
/// 112 kept. `grey` may be a region of the frame starting at `origin`
/// (x, y), as a partial decode gives it; outside it reads as the padding.
pub fn crop(
    grey: &Grey,
    origin: (usize, usize),
    frame: (usize, usize),
    c: Centre,
) -> Option<Vec<u8>> {
    // Inside the frame but past the decoded region (a box moved beyond its
    // margin): the region's nearest edge pixel. An empty grey reads 110.
    let read = (grey.width != 0 && grey.height != 0).then_some(Reading {
        bytes: grey.bytes,
        row: move |fy: i64| {
            (fy - origin.1 as i64).clamp(0, grey.height as i64 - 1) as usize * grey.width
        },
        column: move |fx: i64| (fx - origin.0 as i64).clamp(0, grey.width as i64 - 1) as usize,
    });
    crop_reading(frame, c, read)
}

/// How [`crop_reading`] reads the frame's grey, asked only for a pixel
/// inside the frame: `bytes[row(fy) + column(fx)]`, each axis clamped on
/// its own as the reader's region asks.
struct Reading<'a, R, C> {
    bytes: &'a [u8],
    row: R,
    column: C,
}

// The kept middle of the resize is the crop.
const _: () = assert!(168 - 56 == SIDE);

/// [`crop`] with the frame's grey read through `read` (none: every pixel
/// inside the frame is 110, as outside it is Light-ASD's padding).
///
/// The resize's two passes as OpenCV's `INTER_LINEAR` makes them for 8-bit
/// pictures, in integers: across, each kept column's two source pixels by
/// their weights of 2048; down, two such rows by theirs, rounded and
/// shifted by 22. Each source row's pass across is made once, for all 112
/// kept columns, and kept while the next output row reads it too; each
/// kept column's two source columns are found once a crop. The integers
/// are the same as one output pixel at a time (`asd::crop_tests`, against
/// that cut), so the crop is the same bytes.
fn crop_reading<R, C>(
    frame: (usize, usize),
    c: Centre,
    read: Option<Reading<'_, R, C>>,
) -> Option<Vec<u8>>
where
    R: Fn(i64) -> usize,
    C: Fn(i64) -> usize,
{
    let (r0, r1, c0, c1, bsi) = slice(frame.0, frame.1, c)?;
    let (rh, rw) = ((r1 - r0) as usize, (c1 - c0) as usize);
    let across = taps(rw, 224);
    let down = taps(rh, 224);
    let inside_row = |row: usize| {
        let fy = r0 + row as i64 - bsi;
        fy >= 0 && fy < frame.1 as i64
    };
    // The reading, if the crop reads any pixel at all: one of the frame's
    // rows among those it takes (else every pixel is padding).
    let read = read.filter(|_| {
        down[56..168]
            .iter()
            .any(|&(s, _, _)| inside_row(s) || inside_row((s + 1).min(rh - 1)))
    });
    // A source column's place in a row: none outside the frame (padding).
    let column_at = |column: usize| -> Option<usize> {
        let fx = c0 + column as i64 - bsi;
        (fx >= 0 && fx < frame.0 as i64).then(|| read.as_ref().map_or(0, |read| (read.column)(fx)))
    };
    // Each kept column's two source columns and their weights.
    let columns: Vec<([Option<usize>; 2], [i32; 2])> = across[56..168]
        .iter()
        .map(|&(s, w0, w1)| {
            let next = (s + 1).min(rw - 1);
            ([column_at(s), column_at(next)], [w0, w1])
        })
        .collect();
    // One source row's pass across, into `into`.
    let pass = |row: usize, into: &mut [i32; SIDE]| {
        let fy = r0 + row as i64 - bsi;
        let inside = inside_row(row);
        // The row's first byte, asked only if one of its pixels is read.
        let start = match &read {
            Some(read)
                if inside
                    && columns
                        .iter()
                        .any(|(at, _)| at[0].is_some() || at[1].is_some()) =>
            {
                Some((read.row)(fy))
            }
            _ => None,
        };
        let pixel = |at: Option<usize>| -> i32 {
            match (inside, at, start, &read) {
                (true, Some(x), Some(start), Some(read)) => i32::from(read.bytes[start + x]),
                _ => 110,
            }
        };
        for (value, (at, weights)) in into.iter_mut().zip(&columns) {
            *value = pixel(at[0]) * weights[0] + pixel(at[1]) * weights[1];
        }
    };
    let mut out = Vec::with_capacity(SIDE * SIDE);
    // The two source rows an output row reads, each with its pass.
    let (mut upper, mut lower) = ((usize::MAX, [0i32; SIDE]), (usize::MAX, [0i32; SIDE]));
    for &(s, b0, b1) in &down[56..168] {
        let next = (s + 1).min(rh - 1);
        if upper.0 != s {
            if lower.0 == s {
                std::mem::swap(&mut upper, &mut lower);
            } else {
                pass(s, &mut upper.1);
                upper.0 = s;
            }
        }
        if lower.0 != next {
            if next == s {
                lower = upper;
            } else {
                pass(next, &mut lower.1);
                lower.0 = next;
            }
        }
        for (top, bottom) in upper.1.iter().zip(&lower.1) {
            let value = i64::from(*top) * i64::from(b0) + i64::from(*bottom) * i64::from(b1);
            out.push(((value + (1 << 21)) >> 22).clamp(0, 255) as u8);
        }
    }
    Some(out)
}

/// The frame's rows a crop at `c` reads, first and last (inclusive), inside
/// the frame: the middle half of its square's rows, as [`crop`]'s resize
/// keeps them, each with the row after it. `None` when it reads no row of
/// the frame (all padding) or there is no crop.
pub fn rows_read(frame: (usize, usize), c: Centre) -> Option<(usize, usize)> {
    let (r0, r1, _, _, bsi) = slice(frame.0, frame.1, c)?;
    let rh = (r1 - r0) as usize;
    let down = taps(rh, 224);
    let (mut first, mut last) = (i64::MAX, i64::MIN);
    for &(s, _, _) in &down[56..168] {
        let next = (s + 1).min(rh - 1);
        first = first.min(r0 + s as i64 - bsi);
        last = last.max(r0 + next as i64 - bsi);
    }
    let (first, last) = (first.max(0), last.min(frame.1 as i64 - 1));
    (first <= last).then_some((first as usize, last as usize))
}

/// A frame decoded only in the rows its crops read ([`decode_rows_read`]):
/// the columns [`decode_for_faces`] would decode, its rows `rows` of the
/// region that decode would have (`region_rows`, the first and the end),
/// so a crop reads each pixel where [`crop`] would on that decode's region.
#[derive(Debug)]
pub struct RowsRead {
    pub decoded: Decoded,
    pub region_rows: (usize, usize),
}

/// The region [`decode_for_faces`] decodes of a `frame`-sized frame for
/// `faces` in its pixels: [`faces_region`], or the whole frame without one.
fn region_decoded(frame: (usize, usize), faces: &[(u32, FaceBox)]) -> (usize, usize, usize, usize) {
    faces_region(frame.0, frame.1, faces).unwrap_or((0, 0, frame.0, frame.1))
}

/// `region` (`x0`, `y0`, `x1`, `y1`, the ends past the last) of a frame,
/// libjpeg-turbo's grey, the frame first cut at its restart markers to the
/// region's rows ([`rows::cut`], into `cut`), so the rows above it are never
/// entropy-decoded; with nothing above to leave out ([`ByRows::Top`]) the
/// frame as it is. The same bytes [`decode_region`] gives for the region of
/// the whole frame, at the same origin (#10241). A frame that can't be cut
/// is decoded whole-width for the region, with why ([`ByRows::Whole`]);
/// `Err` when libjpeg gives neither. Its holder zeroes `cut` after it.
pub fn decode_region_cut(
    jpeg: &[u8],
    region: (usize, usize, usize, usize),
    cut: &mut Vec<u8>,
) -> (Result<Decoded, &'static str>, ByRows) {
    let (x0, y0, x1, y1) = region;
    let whole = |why| {
        (
            decode_region(jpeg, |_, _| Some(region))
                .map_err(|_| "libjpeg did not decode the frame"),
            ByRows::Whole(why),
        )
    };
    let layout = match rows::layout(jpeg) {
        Ok(layout) => layout,
        Err(why) => return whole(why),
    };
    if y0 >= y1 || y1 > layout.height || x0 >= x1 || x1 > layout.width {
        return (
            Err("rows past the frame"),
            ByRows::Whole("rows past the frame"),
        );
    }
    let (bytes, top, how) = if layout.top(y0) == 0 {
        (jpeg, 0, ByRows::Top)
    } else {
        match rows::cut(jpeg, &layout, y0, y1, cut) {
            Ok(top) => (&cut[..], top, ByRows::Cut),
            Err(why) => return whole(why),
        }
    };
    match decode_region(bytes, |width, height| {
        (width == layout.width).then_some((x0, y0 - top, x1, (y1 - top).min(height)))
    }) {
        Ok(mut decoded) if decoded.height > 0 && decoded.frame.0 == layout.width => {
            decoded.origin.1 += top;
            decoded.frame = (layout.width, layout.height);
            (Ok(decoded), how)
        }
        // The frame as it is, not cut: nothing else to try.
        _ if how == ByRows::Top => (Err("libjpeg did not decode the frame"), how),
        _ => whole("libjpeg did not decode the cut"),
    }
}

/// The frame as its crops at `centres` read it, decoded when they are cut
/// ([`Cropper`]), not when it came: libjpeg-turbo's grey of the columns
/// [`decode_for_faces`] decodes for `faces` (in the frame's pixels), only in
/// the rows the crops read ([`rows_read`], held to that decode's region as
/// [`crop`] holds them), the frame cut to those rows at its restart markers
/// first ([`decode_region_cut`]). Every pixel a crop reads is the one it
/// reads on [`decode_for_faces`]'s region, so the crops are the same bytes.
/// The rows of that region above and below the crops' are the ones never
/// decoded: the region has a quarter of the crop's square as margin on
/// every side, for the box the lookahead settles on, and the crop reads the
/// middle half of its square. `Ok(None)` when no crop reads the frame
/// (nothing to decode); `Err` with why when libjpeg does not give the rows,
/// for the caller to decode the faces' whole region as it came. Its caller
/// zeroes `cut` after it ([`forget_cut`]).
pub fn decode_rows_read(
    jpeg: &[u8],
    frame: (usize, usize),
    faces: &[(u32, FaceBox)],
    centres: &[Centre],
    cut: &mut Vec<u8>,
) -> Result<Option<(RowsRead, ByRows)>, &'static str> {
    let (x0, y0, x1, y1) = region_decoded(frame, faces);
    let mut rows: Option<(usize, usize)> = None;
    for &c in centres {
        let Some((first, last)) = rows_read(frame, c) else {
            continue;
        };
        // [`crop`] holds a row past the region to the region's edge row.
        let (first, last) = (first.clamp(y0, y1 - 1), last.clamp(y0, y1 - 1));
        rows = Some(match rows {
            None => (first, last + 1),
            Some((a, b)) => (a.min(first), b.max(last + 1)),
        });
    }
    let Some((top, end)) = rows else {
        return Ok(None);
    };
    let (decoded, how) = decode_region_cut(jpeg, (x0, top, x1, end), cut);
    let decoded = decoded?;
    // The size the faces were placed in, and every row asked for.
    if decoded.frame != frame || decoded.origin.1 != top || decoded.height != end - top {
        return Err("libjpeg did not give the rows");
    }
    Ok(Some((
        RowsRead {
            decoded,
            region_rows: (y0, y1),
        },
        how,
    )))
}

/// [`crop`] on a frame decoded in its crops' rows ([`decode_rows_read`]):
/// the same bytes [`crop`] gives on [`decode_for_faces`]'s region.
pub fn crop_rows(rows: Option<&RowsRead>, frame: (usize, usize), c: Centre) -> Option<Vec<u8>> {
    // [`decode_rows_read`] decodes every row a crop reads: none, no read
    // here (every pixel inside the frame reads 110).
    let read = rows.map(|rows| {
        let decoded = &rows.decoded;
        let (y0, y1) = rows.region_rows;
        Reading {
            bytes: &decoded.bytes[..],
            // The row [`crop`] reads on the region, then that row here.
            row: move |fy: i64| {
                ((fy.clamp(y0 as i64, y1 as i64 - 1) as usize) - decoded.origin.1) * decoded.width
            },
            column: move |fx: i64| {
                (fx - decoded.origin.0 as i64).clamp(0, decoded.width as i64 - 1) as usize
            },
        }
    });
    crop_reading(frame, c, read)
}

/// Crops as Light-ASD's visual front end takes them: `(x / 255 - 0.4161) /
/// 0.1688`.
pub fn normalise(crops: &[u8]) -> Vec<f32> {
    crops
        .iter()
        .map(|&value| (f32::from(value) / 255.0 - 0.4161) / 0.1688)
        .collect()
}

/// A camera frame's grey (luma), decoded whole: the fallback when no
/// partial decode is had.
/// A frame's grey decoded by libjpeg-turbo, maybe only a region of it.
#[derive(Debug)]
pub struct Decoded {
    /// The region's top left in the frame's pixels.
    pub origin: (usize, usize),
    /// The whole frame's size.
    pub frame: (usize, usize),
    pub width: usize,
    pub height: usize,
    pub bytes: Vec<u8>,
}

/// How far a face's crop region is widened on each side, as a share of its
/// size, so the box the lookahead settles on stays inside what was decoded.
pub const REGION_MARGIN: f64 = 0.25;

/// The part of a `width` x `height` frame the faces' crops need: each
/// face's crop region ([`region`]) widened by [`REGION_MARGIN`], their
/// union, as a half-open box `(x0, y0, x1, y1)`; `None` with no face.
pub fn faces_region(
    width: usize,
    height: usize,
    faces: &[(u32, FaceBox)],
) -> Option<(usize, usize, usize, usize)> {
    let mut union: Option<(usize, usize, usize, usize)> = None;
    for (_, face) in faces {
        let (s, y, x) = raw(face);
        let Some((x0, y0, x1, y1)) = region(width, height, Centre { s, y, x }) else {
            continue;
        };
        let (mx, my) = (
            ((x1 - x0) as f64 * REGION_MARGIN) as usize,
            ((y1 - y0) as f64 * REGION_MARGIN) as usize,
        );
        let wide = (
            x0.saturating_sub(mx),
            y0.saturating_sub(my),
            (x1 + mx).min(width),
            (y1 + my).min(height),
        );
        union = Some(match union {
            None => wide,
            Some(u) => (
                u.0.min(wide.0),
                u.1.min(wide.1),
                u.2.max(wide.2),
                u.3.max(wide.3),
            ),
        });
    }
    union
}

// The workspace denies unsafe code; this module is the one place pai-eyes
// calls C: libjpeg-turbo's decompressor through mozjpeg-sys. Each call is
// libjpeg's documented order (create, source, header, start, crop/skip, read
// scanlines, destroy in the guard's drop), on a buffer the call owns, and its
// errors unwind as panics that `decode_region` catches.
#[allow(unsafe_code)]
mod turbo {
    //! libjpeg-turbo's grey decode, its errors as Rust panics caught at the
    //! edge, never its `exit`.
    use mozjpeg_sys::*;

    /// libjpeg's error exit: a panic, caught by [`super::decode_region`].
    unsafe extern "C-unwind" fn error_exit(cinfo: &mut jpeg_common_struct) {
        let code = unsafe { (*cinfo.err).msg_code };
        std::panic::resume_unwind(Box::new(format!("libjpeg error {code}")));
    }

    /// Warnings (a corrupt frame's) are counted by libjpeg, never printed.
    unsafe extern "C-unwind" fn output_message(_cinfo: &mut jpeg_common_struct) {}

    struct Guard(jpeg_decompress_struct);

    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe { jpeg_destroy_decompress(&mut self.0) };
        }
    }

    /// The frame's size from its header, as [`decode`] would decode it.
    pub fn size(jpeg: &[u8]) -> (usize, usize) {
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
        (cinfo.image_width as usize, cinfo.image_height as usize)
    }

    /// The grey of `jpeg`, only `want(width, height)`'s region of it, or all.
    pub fn decode(
        jpeg: &[u8],
        want: impl FnOnce(usize, usize) -> Option<(usize, usize, usize, usize)>,
    ) -> super::Decoded {
        // The error manager outlives the decompressor, which points at it.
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
        cinfo.out_color_space = J_COLOR_SPACE::JCS_GRAYSCALE;
        unsafe { jpeg_start_decompress(cinfo) };
        let frame = (cinfo.output_width as usize, cinfo.output_height as usize);
        let (x0, y0, x1, y1) = want(frame.0, frame.1).unwrap_or((0, 0, frame.0, frame.1));
        let (mut xoff, mut width) = (x0 as JDIMENSION, (x1 - x0) as JDIMENSION);
        if x0 > 0 || x1 < frame.0 {
            // Moves the left edge back to the iMCU boundary and widens.
            unsafe { jpeg_crop_scanline(cinfo, &mut xoff, &mut width) };
        }
        if y0 > 0 {
            unsafe { jpeg_skip_scanlines(cinfo, y0 as JDIMENSION) };
        }
        let stride = cinfo.output_width as usize;
        let rows = y1 - y0;
        let mut bytes = vec![0u8; stride * rows];
        let mut read = 0;
        while read < rows && (cinfo.output_scanline as usize) < frame.1 {
            let mut row = bytes[read * stride..].as_mut_ptr();
            let got = unsafe { jpeg_read_scanlines(cinfo, &mut row, 1) } as usize;
            if got == 0 {
                break;
            }
            read += got;
        }
        bytes.truncate(read * stride);
        super::Decoded {
            origin: (xoff as usize, y0),
            frame,
            width: stride,
            height: read,
            bytes,
        }
    }

    /// The whole of `jpeg` in red, green and blue, decoded by libjpeg's DCT
    /// scaling at the smallest of 1/8, 1/4, 1/2 and 1 whose longer side is
    /// still at least `least`: the entropy decode is the frame's, the rest a
    /// fraction of it. For the body's input (`crate::bodies`), 192 across:
    /// a quarter of the product's 1280 by 960, a half of 640 by 480.
    pub fn decode_rgb(jpeg: &[u8], least: usize) -> (usize, usize, Vec<u8>) {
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
        let longer = cinfo.image_width.max(cinfo.image_height) as usize;
        cinfo.scale_num = 1;
        cinfo.scale_denom = [8u32, 4, 2]
            .into_iter()
            .find(|denom| longer / *denom as usize >= least)
            .unwrap_or(1);
        cinfo.dct_method = J_DCT_METHOD::JDCT_IFAST;
        cinfo.do_fancy_upsampling = 0;
        unsafe { jpeg_start_decompress(cinfo) };
        let (width, height) = (cinfo.output_width as usize, cinfo.output_height as usize);
        let stride = width * 3;
        let mut bytes = vec![0u8; stride * height];
        let mut read = 0;
        while read < height {
            let mut row = bytes[read * stride..].as_mut_ptr();
            let got = unsafe { jpeg_read_scanlines(cinfo, &mut row, 1) } as usize;
            if got == 0 {
                break;
            }
            read += got;
        }
        bytes.truncate(read * stride);
        (width, read, bytes)
    }
}

/// [`turbo::decode_rgb`] with its panics caught: the whole frame in red,
/// green and blue, scaled down by a power of two while its longer side stays
/// at least `least`, as (width, height, bytes), or why it couldn't be
/// decoded.
pub fn decode_rgb_scaled(jpeg: &[u8], least: usize) -> Result<(usize, usize, Vec<u8>), String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        turbo::decode_rgb(jpeg, least)
    }))
    .map_err(|panic| {
        panic
            .downcast_ref::<String>()
            .cloned()
            .unwrap_or_else(|| "libjpeg failed".to_owned())
    })
    .and_then(|(width, height, bytes)| {
        (width > 0 && height > 0 && bytes.len() == width * height * 3)
            .then_some((width, height, bytes))
            .ok_or_else(|| "a frame cut short".to_owned())
    })
}

/// A frame's size from its header as libjpeg-turbo reads it, or why it
/// can't be read: a frame whose header libjpeg reads is decoded when it is
/// cropped ([`Cropper::frame_jpeg`]); one it can't, as it comes
/// ([`decode_for_faces`]).
pub fn header_size(jpeg: &[u8]) -> Result<(usize, usize), String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| turbo::size(jpeg)))
        .map_err(|panic| {
            panic
                .downcast_ref::<String>()
                .cloned()
                .unwrap_or_else(|| "libjpeg failed".to_owned())
        })
        .and_then(|size| {
            (size.0 > 0 && size.1 > 0)
                .then_some(size)
                .ok_or_else(|| "a frame of no size".to_owned())
        })
}

/// [`turbo::decode`] with its panics caught: the faces' region of a frame,
/// grey, or the reason it couldn't be decoded.
pub fn decode_region(
    jpeg: &[u8],
    want: impl FnOnce(usize, usize) -> Option<(usize, usize, usize, usize)>,
) -> Result<Decoded, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| turbo::decode(jpeg, want))).map_err(
        |panic| {
            panic
                .downcast_ref::<String>()
                .cloned()
                .unwrap_or_else(|| "libjpeg failed".to_owned())
        },
    )
}

/// The faces' region decoded from the whole frame: libjpeg-turbo's grey of
/// it ([`faces_region`]; `faces` as shares of the frame, [`Job::faces`]),
/// every row above it entropy-decoded too, or zune-jpeg's whole grey if
/// libjpeg fails; `None` when neither decodes it. The read's decode for a
/// frame [`decode_rows_for_faces`] can't cut to its rows.
pub fn decode_for_faces(jpeg: &[u8], faces: &[(u32, FaceBox)]) -> Option<Decoded> {
    decode_region(jpeg, |width, height| {
        faces_region(width, height, &to_pixels(faces, width, height))
    })
    .ok()
    .filter(|decoded| decoded.height > 0)
    .or_else(|| {
        let (width, height, bytes) = decode_grey(jpeg).ok()?;
        Some(Decoded {
            origin: (0, 0),
            frame: (width, height),
            width,
            height,
            bytes,
        })
    })
}

/// How [`decode_rows_for_faces`] decoded a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByRows {
    /// Cut to the faces' rows: the rows above them never decoded.
    Cut,
    /// The faces' region begins in the frame's first row of restart
    /// intervals: nothing above it to leave out, the frame decoded as it is.
    Top,
    /// Not cut, for this reason: decoded whole-width ([`decode_for_faces`]).
    Whole(&'static str),
}

/// A frame for the read, as the crop thread decodes every one: the faces'
/// region ([`faces_region`]) of the frame cut at its restart markers to the
/// region's rows ([`rows::cut`], into `cut`), then decoded by libjpeg-turbo,
/// so the rows above the region are never entropy-decoded. Its rows are the
/// whole frame's: the same bytes [`decode_for_faces`] gives, at the same
/// origin. With nothing above the region to leave out, the frame is decoded
/// as it is. A frame that can't be cut (no restart interval at each row, not
/// baseline, colours not YCbCr or grey, Y not sampled the finest, markers
/// out of order, a scan cut short, a cut libjpeg refuses) is decoded as
/// [`decode_for_faces`] decodes it, with why: it never loses a frame the
/// whole-width decode would have given.
pub fn decode_rows_for_faces(
    jpeg: &[u8],
    faces: &[(u32, FaceBox)],
    cut: &mut Vec<u8>,
) -> (Option<Decoded>, ByRows) {
    let whole = |why| (decode_for_faces(jpeg, faces), ByRows::Whole(why));
    let layout = match rows::layout(jpeg) {
        Ok(layout) => layout,
        Err(why) => return whole(why),
    };
    let pixels = to_pixels(faces, layout.width, layout.height);
    let Some((x0, y0, x1, y1)) = faces_region(layout.width, layout.height, &pixels) else {
        return whole("no face's region");
    };
    let (bytes, top, how) = if layout.top(y0) == 0 {
        (jpeg, 0, ByRows::Top)
    } else {
        match rows::cut(jpeg, &layout, y0, y1, cut) {
            Ok(top) => (&cut[..], top, ByRows::Cut),
            Err(why) => return whole(why),
        }
    };
    match decode_region(bytes, |width, height| {
        (width == layout.width).then_some((x0, y0 - top, x1, (y1 - top).min(height)))
    }) {
        Ok(mut decoded) if decoded.height > 0 && decoded.frame.0 == layout.width => {
            decoded.origin.1 += top;
            decoded.frame = (layout.width, layout.height);
            (Some(decoded), how)
        }
        // The frame as it is, not cut (its region at the top).
        _ if how == ByRows::Top => whole("libjpeg did not decode the frame"),
        _ => whole("libjpeg did not decode the cut"),
    }
}

/// The journal's lines for the frames [`decode_rows_for_faces`] did not cut:
/// each reason said once, apart for a frame decoded whole-width and one not
/// decoded at all, so a broken frame now and then (not a JPEG) never hides
/// a reason every frame has (a camera without restart markers).
#[derive(Debug, Default)]
pub struct NotCut {
    /// The reasons said, each with whether its frame was decoded: a few at
    /// most, each one of the fixed reasons [`decode_rows_for_faces`] and
    /// [`rows`] give.
    said: Vec<(&'static str, bool)>,
}

impl NotCut {
    /// The line to say for a frame decoded as `how`, `decoded` whether it
    /// was decoded at all: for the first frame of each reason not cut, and
    /// none for a frame cut or decoded as it is.
    pub fn line(&mut self, how: ByRows, decoded: bool) -> Option<String> {
        let ByRows::Whole(why) = how else {
            return None;
        };
        if self.said.contains(&(why, decoded)) {
            return None;
        }
        self.said.push((why, decoded));
        Some(if decoded {
            format!(
                "pai-eyes: {ENVIRONMENT}: a frame not cut to its faces' rows ({why}): decoded whole-width, as is any other such frame (said once for each reason)"
            )
        } else {
            format!(
                "pai-eyes: {ENVIRONMENT}: a frame not cut to its faces' rows ({why}): not decoded whole-width either, counted undecoded (said once for each reason)"
            )
        })
    }
}

/// Zeroes the cut [`decode_rows_for_faces`] wrote, keeping its room (and
/// its length) for the next frame: after a frame's decode, none of its rows
/// stays in memory there, whether the cut was made, failed half-way or
/// wasn't needed. [`rows::cut`] reserves a frame's room before it writes,
/// so the buffer never moves and leaves a copy behind mid-frame.
pub fn forget_cut(cut: &mut [u8]) {
    cut.fill(0);
}

/// A JPEG's size from its header alone.
pub fn jpeg_size(jpeg: &[u8]) -> Option<(usize, usize)> {
    let mut decoder = zune_jpeg::JpegDecoder::new(jpeg);
    decoder.decode_headers().ok()?;
    decoder.dimensions()
}

pub fn decode_grey(jpeg: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    use zune_jpeg::{
        JpegDecoder,
        zune_core::{colorspace::ColorSpace, options::DecoderOptions},
    };
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::Luma);
    let mut decoder = JpegDecoder::new_with_options(jpeg, options);
    let bytes = decoder.decode().map_err(|error| format!("{error:?}"))?;
    let (width, height) = decoder.dimensions().ok_or_else(|| "no size".to_owned())?;
    if bytes.len() != width * height {
        return Err(format!("{} bytes for {width} x {height}", bytes.len()));
    }
    Ok((width, height, bytes))
}

// ---------------------------------------------------------------------------
// The crops and the sound, the last 2 s, in memory only.

/// One face's crops, by capture time, the last [`RING_US`].
#[derive(Debug, Default)]
pub struct Ring {
    crops: VecDeque<(u64, Vec<u8>)>,
}

impl Ring {
    pub fn push(&mut self, at_us: u64, crop: Vec<u8>) {
        self.crops.push_back((at_us, crop));
        while self
            .crops
            .front()
            .is_some_and(|(at, _)| at_us.saturating_sub(*at) > RING_US)
        {
            self.crops.pop_front();
        }
    }

    pub fn len(&self) -> usize {
        self.crops.len()
    }

    pub fn is_empty(&self) -> bool {
        self.crops.is_empty()
    }

    pub fn clear(&mut self) {
        self.crops.clear();
    }

    /// Every crop captured before `cutoff_us` goes: by its own age, not the
    /// newest crop's.
    pub fn drop_before(&mut self, cutoff_us: u64) {
        while self.crops.front().is_some_and(|(at, _)| *at < cutoff_us) {
            self.crops.pop_front();
        }
    }

    /// When the oldest crop held was captured.
    pub fn oldest_us(&self) -> Option<u64> {
        self.crops.front().map(|(at, _)| *at)
    }

    /// The second ending at `end_us` as 25 crops, one per 40 ms slot: the
    /// newest crop inside each slot, the slots ending at `end_us`; a slot
    /// with none takes the crop nearest its end. `None` with more than
    /// [`MOST_MISSING_FRAMES`] empty slots.
    pub fn second(&self, end_us: u64) -> Option<Vec<u8>> {
        self.second_missing(end_us, MOST_MISSING_FRAMES)
    }

    /// [`Ring::second`], with `most_missing` empty slots allowed (a read of
    /// one frame in `every` leaves the others' slots empty by design).
    pub fn second_missing(&self, end_us: u64, most_missing: usize) -> Option<Vec<u8>> {
        self.second_filled(end_us, most_missing)
            .map(|(crops, _)| crops)
    }

    /// The second before `end_us` as 25 crops, `start` being `end_us - 1 s`:
    /// slot `k` is the frame captured within half a frame of
    /// `start + k * 40 ms`, in `[start + k * 40 - 20, start + k * 40 + 20)`
    /// ms, and pairs with the sound of `[start + k * 40, start + (k + 1) *
    /// 40)` ms, as Columbia_test pairs a frame at T with the sound of
    /// `[T, T + 40 ms)`. The slots are centred on the frames' times, so a
    /// frame's timestamp jitter (a millisecond or so) never moves it to the
    /// next slot. A slot with no frame of its own is the mean of the nearest
    /// crops before and after it (the nearest one at an edge); with more
    /// than `most_missing` such slots, `None`. Also how many were filled.
    pub fn second_filled(&self, end_us: u64, most_missing: usize) -> Option<(Vec<u8>, usize)> {
        let start = end_us.checked_sub(WINDOW_US)?;
        let (first, last) = (
            start.saturating_sub(FRAME_US / 2),
            end_us.saturating_sub(FRAME_US / 2),
        );
        let inside: Vec<&(u64, Vec<u8>)> = self
            .crops
            .iter()
            .filter(|(at, _)| *at >= first && *at < last)
            .collect();
        if inside.is_empty() {
            return None;
        }
        let mut missing = 0;
        let mut out = Vec::with_capacity(FRAMES * SIDE * SIDE);
        for slot in 0..FRAMES as u64 {
            let centre = start + slot * FRAME_US;
            let (low, high) = (centre.saturating_sub(FRAME_US / 2), centre + FRAME_US / 2);
            if let Some(crop) = inside.iter().rev().find(|(at, _)| *at >= low && *at < high) {
                out.extend_from_slice(&crop.1);
                continue;
            }
            missing += 1;
            let before = inside.iter().rev().find(|(at, _)| *at < low);
            let after = inside.iter().find(|(at, _)| *at >= high);
            match (before, after) {
                (Some(a), Some(b)) => out.extend(
                    a.1.iter()
                        .zip(&b.1)
                        .map(|(x, y)| (u16::from(*x) + u16::from(*y)).div_ceil(2) as u8),
                ),
                (Some(only), None) | (None, Some(only)) => out.extend_from_slice(&only.1),
                (None, None) => return None,
            }
        }
        (missing <= most_missing).then_some((out, missing))
    }
}

/// MFCC frames for the read's ring ([`Sound::push`]): when the first one's
/// window began (CLOCK_MONOTONIC µs), a line's id (the eyes' own MFCCs carry
/// none, 0; nothing reads it), and the frames, 13 MFCCs each, 10 ms apart.
#[derive(Clone, Debug, PartialEq)]
pub struct MfccRecord {
    pub at_us: u64,
    pub line: u32,
    pub frames: Vec<[f32; MFCC]>,
}

/// The read's MFCC frames by time (the eyes' own, [`mfcc`]), the last
/// [`RING_US`], in memory only.
#[derive(Debug, Default)]
pub struct Sound {
    frames: VecDeque<(u64, [f32; MFCC])>,
}

impl Sound {
    pub fn push(&mut self, record: &MfccRecord) {
        for (index, frame) in record.frames.iter().enumerate() {
            let at = record.at_us + index as u64 * MFCC_FRAME_US;
            if self.frames.back().is_none_or(|(last, _)| at > *last) {
                self.frames.push_back((at, *frame));
            }
        }
        let newest = self.frames.back().map_or(0, |(at, _)| *at);
        while self
            .frames
            .front()
            .is_some_and(|(at, _)| newest.saturating_sub(*at) > RING_US)
        {
            self.frames.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.frames.clear();
    }

    /// Becomes a copy of `other`, in the room it already has: the crop
    /// thread's copy of what it reads, so the ring's lock is not held
    /// while it crops.
    pub fn copy_from(&mut self, other: &Sound) {
        self.frames.clone_from(&other.frames);
    }

    /// When the newest frame began, if any.
    pub fn newest_us(&self) -> Option<u64> {
        self.frames.back().map(|(at, _)| *at)
    }

    /// When the oldest frame held began, if any.
    pub fn oldest_us(&self) -> Option<u64> {
        self.frames.front().map(|(at, _)| *at)
    }

    /// Every frame that began before `cutoff_us` goes: by its own age, not
    /// the newest frame's.
    pub fn drop_before(&mut self, cutoff_us: u64) {
        while self.frames.front().is_some_and(|(at, _)| *at < cutoff_us) {
            self.frames.pop_front();
        }
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// The 100 frames of the second starting at `start_us`, cepstrum-major
    /// (13 x 100), each slot the frame starting nearest it within half a
    /// frame; a slot with none takes the nearest. `None` with more than
    /// [`MOST_MISSING_MFCC`] empty slots.
    pub fn second(&self, start_us: u64) -> Option<Vec<f32>> {
        let end = start_us + WINDOW_US;
        let inside: Vec<&(u64, [f32; MFCC])> = self
            .frames
            .iter()
            .filter(|(at, _)| *at + MFCC_FRAME_US > start_us && *at < end)
            .collect();
        if inside.is_empty() {
            return None;
        }
        let mut missing = 0;
        let mut out = vec![0.0f32; MFCC * MFCC_FRAMES];
        for slot in 0..MFCC_FRAMES {
            let at = start_us + slot as u64 * MFCC_FRAME_US;
            let nearest = inside
                .iter()
                .min_by_key(|(frame_at, _)| frame_at.abs_diff(at))
                .expect("not empty");
            if nearest.0.abs_diff(at) > MFCC_FRAME_US / 2 {
                missing += 1;
            }
            for (cep, value) in nearest.1.iter().enumerate() {
                out[cep * MFCC_FRAMES + slot] = *value;
            }
        }
        (missing <= MOST_MISSING_MFCC).then_some(out)
    }
}

// ---------------------------------------------------------------------------
// The worker: crops each frame, reads each face's second.

/// One camera frame while a line is heard, with the last look's near faces.
#[derive(Clone, Debug)]
pub struct Job {
    /// The frame's capture time, CLOCK_MONOTONIC µs.
    pub at_us: u64,
    /// As the camera made it (MJPEG).
    pub jpeg: Vec<u8>,
    /// Each near face's passing id and box as shares of the frame
    /// (`x1`, `y1`, `x2`, `y2` from 0 to 1): the worker scales them by the
    /// size the frame decodes at, so a camera reopened at another size never
    /// crops the wrong place.
    pub faces: Vec<(u32, FaceBox)>,
    /// Whether these boxes are a look's made since the last frame offered
    /// (otherwise the last look's, held).
    pub look: bool,
    /// The capture time of the frame the look's boxes came from.
    pub look_us: u64,
    /// [`Asd::clear`]'s generation when the frame was offered: a frame from
    /// before a clear is never decoded.
    pub generation: u64,
    /// When the line the speaking read is on began, as the eyes know it when
    /// the frame is offered (`PAI_EYES_SPEAKING_SPAN`'s span covering the
    /// frame, `own_speech::Shared::span_at`); `None` with no line. A face's
    /// second is read only if a line began before its end and was heard
    /// within [`LINE_TAIL_US`] of it, and a frame is decoded only for such a
    /// second ([`Cropper::lazy`]); `Some(0)` reads every second.
    pub line: Option<u64>,
}

/// One face's last read second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    pub yes: bool,
    /// The second's frames over [`ASD_BAR`], as a share.
    pub share: f32,
    /// When the second ended.
    pub at_us: u64,
}

/// Each face's last [`Verdict`], shared with the speaking read.
#[derive(Debug, Default)]
pub struct Verdicts {
    by_face: Mutex<HashMap<u32, Verdict>>,
    /// Each face's reads of the last [`HISTORY_US`]: when each second ended,
    /// the sum of its frames' scores and how many there were, for the
    /// running mean since a line began ([`Verdicts::running_mean`]).
    history: Mutex<HashMap<u32, Reads>>,
    /// [`Verdicts::cleared`].
    cleared: std::sync::atomic::AtomicU64,
    /// The reads failing since the last one landed ([`Verdicts::reads_lost`]).
    /// Not a face's: a clear keeps it.
    failing: Mutex<Option<Failing>>,
    /// Looks `PAI_EYES_SPEAKING_SPAN` read as without it while the reads
    /// were lost, since the minute line last took them.
    span_fell_back: std::sync::atomic::AtomicU64,
}

/// Light-ASD's reads failing, with none landing, from the first such second to
/// the last this long apart: the reads are lost ([`Verdicts::reads_lost`]), and
/// `PAI_EYES_SPEAKING_SPAN` gives `PAI_EYES_SPEAKING_HEARD`'s reading until
/// one lands. A failure is pai-npu refusing or failing a read (`asd_visual` or
/// `asd_audio` not loaded, its breaker open, the head's numbers refused) or a
/// due second with no sound for it: the eyes make the sound whatever the line
/// ([`mfcc`]), so a second with none is the sound's source missing. A second
/// with too few frames of a face says nothing of the reads. Counted across
/// lines: on a lamp without the models every line's reads fail, and a line half
/// a minute after the first failure is read without SPAN.
pub const READS_LOST_AFTER_US: u64 = 30_000_000;

/// The reads failing since the last landed: the first failed second and the
/// last, and whether they are lost.
#[derive(Clone, Copy, Debug)]
struct Failing {
    first_us: u64,
    last_us: u64,
    lost: bool,
}

/// Says once that the reads are lost, or back.
fn say_reads(lost: bool) {
    if lost {
        eprintln!(
            "pai-eyes: {ENVIRONMENT}: no Light-ASD read landed for {} s of failing ones (pai-npu's asd_visual and asd_audio, or the sound for them): PAI_EYES_SPEAKING_SPAN, if on, gives PAI_EYES_SPEAKING_HEARD's reading until one lands",
            READS_LOST_AFTER_US / 1_000_000
        );
    } else {
        eprintln!(
            "pai-eyes: {ENVIRONMENT}: a Light-ASD read landed again: PAI_EYES_SPEAKING_SPAN, if on, reads as before"
        );
    }
}

/// One face's reads: when each second ended, its frames' summed score and
/// their count.
type Reads = VecDeque<(u64, f32, u32)>;

/// [`Verdicts::evidence`]: a face's reads over part of a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Evidence {
    /// The mean score of all their frames.
    pub mean: f32,
    /// How much of the face's sound they read, the union of their seconds.
    pub sound_us: u64,
    /// When the newest one's second ended.
    pub newest_us: u64,
}

/// How long a face's reads are kept for [`Verdicts::running_mean`]: a line
/// longer than this is judged on its last minute.
pub const HISTORY_US: u64 = 60_000_000;

impl Verdicts {
    pub fn set(&self, id: u32, verdict: Verdict) {
        let mut by_face = self.by_face.lock().expect("verdicts");
        by_face.retain(|_, v| verdict.at_us.saturating_sub(v.at_us) <= FORGET_US);
        by_face.insert(id, verdict);
    }

    /// One read of face `id`: the second ending at `end_us` and its frames'
    /// scores (`PAI_EYES_SPEAKING_SPAN`'s veto reads their running mean).
    pub fn record(&self, id: u32, end_us: u64, scores: &[f32]) {
        if scores.is_empty() {
            return;
        }
        let mut history = self.history.lock().expect("history");
        history.retain(|_, reads| {
            reads
                .back()
                .is_some_and(|(at, _, _)| end_us.saturating_sub(*at) <= HISTORY_US)
        });
        let reads = history.entry(id).or_default();
        while reads
            .front()
            .is_some_and(|(at, _, _)| end_us.saturating_sub(*at) > HISTORY_US)
        {
            reads.pop_front();
        }
        reads.push_back((end_us, scores.iter().sum(), scores.len() as u32));
    }

    /// The same over every face's reads ([`Verdicts::running_mean`]), for the
    /// one near face whatever its passing ids since `since_us`.
    pub fn running_mean_any(&self, since_us: u64, until_us: u64) -> Option<f32> {
        let history = self.history.lock().expect("history");
        let (sum, n) = history
            .values()
            .flatten()
            .filter(|(at, _, _)| *at > since_us && *at <= until_us)
            .fold((0.0f32, 0u32), |(sum, n), (_, s, k)| (sum + s, n + k));
        (n > 0).then(|| sum / n as f32)
    }

    /// Face `id`'s own reads whose second ended after `since_us` and by
    /// `until_us` (`PAI_EYES_ASD_CARRY`): their running mean, how much of
    /// the face's sound they read (the union of their seconds, so reads
    /// that overlap count each second once) and when the newest one's second
    /// ended; none without one.
    pub fn evidence(&self, id: u32, since_us: u64, until_us: u64) -> Option<Evidence> {
        let history = self.history.lock().expect("history");
        let (mut sum, mut n, mut sound_us, mut newest_us) = (0.0f32, 0u32, 0u64, None::<u64>);
        // The face's reads come in the order their seconds ended; one that
        // landed out of it adds only the sound past the newest so far.
        for (at, s, k) in history.get(&id)?.iter() {
            if *at <= since_us || *at > until_us {
                continue;
            }
            sum += s;
            n += k;
            let from = at.saturating_sub(WINDOW_US);
            sound_us += at.saturating_sub(newest_us.map_or(from, |newest| newest.max(from)));
            newest_us = Some(newest_us.map_or(*at, |newest| newest.max(*at)));
        }
        let newest_us = newest_us?;
        (n > 0).then(|| Evidence {
            mean: sum / n as f32,
            sound_us,
            newest_us,
        })
    }

    /// The mean score of every frame of face `id`'s reads whose second ended
    /// after `since_us` and by `until_us`; none without one.
    pub fn running_mean(&self, id: u32, since_us: u64, until_us: u64) -> Option<f32> {
        let history = self.history.lock().expect("history");
        let (sum, n) = history
            .get(&id)?
            .iter()
            .filter(|(at, _, _)| *at > since_us && *at <= until_us)
            .fold((0.0f32, 0u32), |(sum, n), (_, s, k)| (sum + s, n + k));
        (n > 0).then(|| sum / n as f32)
    }

    /// Face `id`'s verdict, if it is fresh at `now_us` ([`FRESH_US`]).
    pub fn of(&self, id: u32, now_us: u64) -> Option<Verdict> {
        self.by_face
            .lock()
            .expect("verdicts")
            .get(&id)
            .copied()
            .filter(|v| now_us.saturating_sub(v.at_us) <= FRESH_US && v.at_us <= now_us + FRESH_US)
    }

    /// A read that could not be made, for the second ending at `at_us`:
    /// `true` when it makes the reads lost ([`READS_LOST_AFTER_US`]).
    pub fn read_failed(&self, at_us: u64) -> bool {
        let mut failing = self.failing.lock().expect("failing");
        let failing = failing.get_or_insert(Failing {
            first_us: at_us,
            last_us: at_us,
            lost: false,
        });
        failing.first_us = failing.first_us.min(at_us);
        failing.last_us = failing.last_us.max(at_us);
        if !failing.lost && failing.last_us - failing.first_us >= READS_LOST_AFTER_US {
            failing.lost = true;
            return true;
        }
        false
    }

    /// A read landed: `true` when the reads had been lost.
    pub fn read_landed(&self) -> bool {
        self.failing
            .lock()
            .expect("failing")
            .take()
            .is_some_and(|failing| failing.lost)
    }

    /// Whether the reads are lost: failing for [`READS_LOST_AFTER_US`] with
    /// none landing since.
    pub fn reads_lost(&self) -> bool {
        self.failing
            .lock()
            .expect("failing")
            .is_some_and(|failing| failing.lost)
    }

    /// One look `PAI_EYES_SPEAKING_SPAN` read as without it, the reads lost.
    pub fn span_fell_back(&self) {
        self.span_fell_back
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// The looks [`Verdicts::span_fell_back`] counted since the last take.
    pub fn take_span_fell_back(&self) -> u64 {
        self.span_fell_back
            .swap(0, std::sync::atomic::Ordering::Relaxed)
    }

    /// Every verdict goes (the camera closed, privacy).
    pub fn clear(&self) {
        self.by_face.lock().expect("verdicts").clear();
        self.history.lock().expect("history").clear();
        self.cleared
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    /// How many times every verdict went ([`Verdicts::clear`]): what was
    /// taken from them before is of a closed camera.
    pub fn cleared(&self) -> u64 {
        self.cleared.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// What the read did, for the journal's line a minute.
#[derive(Clone, Debug, Default)]
pub struct Counts {
    pub frames: u64,
    pub dropped: u64,
    pub crops: u64,
    pub seconds: u64,
    pub yes: u64,
    pub no_sound: u64,
    pub few_frames: u64,
    /// Slots of a read second with no crop of their own, filled from their
    /// neighbours.
    pub filled: u64,
    pub npu_failed: u64,
    pub undecoded: u64,
    pub mfcc_records: u64,
    pub decode_us: u64,
    /// Decodes timed in `decode_us`: a frame decoded at its crop (or as it
    /// came, its header unread), one each; a frame dropped while it waited
    /// (a clear, a line's end) is counted among the frames, never decoded.
    pub decodes: u64,
    /// Frames whose crops' rows libjpeg would not give, decoded instead in
    /// their faces' whole region ([`decode_rows_for_faces`]), each reason
    /// said once: said in the line only when there were some.
    pub whole_region: u64,
    /// Frames cut to their faces' rows ([`ByRows::Cut`]): said in the line
    /// only when there were some.
    pub by_rows: u64,
    /// Frames that could not be cut, decoded whole-width ([`ByRows::Whole`]):
    /// said in the line only when there were some.
    pub whole_width: u64,
    pub ask_us: u64,
    /// Reads due while the NPU's thread was still busy with an earlier
    /// one: skipped, never waited for.
    pub asks_skipped: u64,
    /// Frames and reads left behind by a clear (the camera closed,
    /// privacy).
    pub cleared: u64,
    /// Reads that waited so long their oldest crop passed [`RING_US`]:
    /// dropped unasked.
    pub aged: u64,
    /// Looks `PAI_EYES_SPEAKING_SPAN` read as without it, the reads lost
    /// ([`Verdicts::reads_lost`]).
    pub span_fell_back: u64,
    /// Frames let go undecoded, no line wanting their crops
    /// ([`Cropper::lazy`]): counted among the frames, never decoded.
    pub not_decoded: u64,
    /// Seconds read only once their line was found, after they were due
    /// ([`Cropper::line`]).
    pub read_late: u64,
    /// Seconds a line wanted whose frames had been let go undecoded: not
    /// read, rather than read short of frames.
    pub let_go: u64,
    /// The longest catch-up of the minute ([`Cropper::line`], a line's
    /// waiting frames decoded at once): how long it took, in microseconds,
    /// and how many frames it decoded.
    pub catch_up_us: u64,
    pub catch_up_frames: u64,
}

impl Counts {
    /// The minute's line, numbers only.
    pub fn line(&self) -> String {
        format!(
            "{ENVIRONMENT}, last minute: {} frames cropped ({} dropped, {} undecoded, {:.1} ms a decode and crop{}{}{}), {} seconds read ({} yes, {} slots filled), {} reads skipped while the NPU was busy, {} cleared, {} aged, fell back for no sound {}, too few frames {}, the NPU {}; {} MFCC records; {} looks without SPAN for no read; {} frames not decoded for no line, {} seconds read late as their line began, {} let go, the longest catch-up {} frames in {:.1} ms",
            self.frames,
            self.dropped,
            self.undecoded,
            if self.decodes > 0 {
                self.decode_us as f64 / self.decodes as f64 / 1000.0
            } else {
                0.0
            },
            if self.by_rows > 0 {
                format!(", {} by their faces' rows", self.by_rows)
            } else {
                String::new()
            },
            if self.whole_width > 0 {
                format!(", {} whole-width", self.whole_width)
            } else {
                String::new()
            },
            if self.whole_region > 0 {
                format!(", {} in their faces' whole region", self.whole_region)
            } else {
                String::new()
            },
            self.seconds,
            self.yes,
            self.filled,
            self.asks_skipped,
            self.cleared,
            self.aged,
            self.no_sound,
            self.few_frames,
            self.npu_failed,
            self.mfcc_records,
            self.span_fell_back,
            self.not_decoded,
            self.read_late,
            self.let_go,
            self.catch_up_frames,
            self.catch_up_us as f64 / 1000.0,
        )
    }
}

/// One face's state on the crop thread.
#[derive(Debug, Default)]
struct Face {
    ring: Ring,
    /// When its next second is due to be read.
    due_us: Option<u64>,
    last_us: u64,
    /// The raw centres of its last cropped frames, newest last: the past
    /// half of its median.
    past: VecDeque<(f64, f64, f64)>,
    /// Its box at the last look already cropped, and that look's time.
    last_look: Option<(u64, (f64, f64, f64))>,
    /// The ends of its seconds that came due while no line wanted them
    /// ([`Cropper::lazy`]): read late if a line that began before them is
    /// found while their frames are still held.
    skipped: VecDeque<u64>,
}

/// A read second's frame scores, each the mean with the previous read's
/// score of the same frame where the two seconds overlap (a hop shorter
/// than a second reads some frames twice). Score `k` of a second ending at
/// `end_us` is the frame at `end_us - (n - k) * FRAME_US` ([`Ring::second`]).
pub fn merged(previous: Option<&(u64, Vec<f32>)>, end_us: u64, scores: &[f32]) -> Vec<f32> {
    let Some((previous_end, previous_scores)) = previous else {
        return scores.to_vec();
    };
    let n = scores.len() as u64;
    let previous_n = previous_scores.len() as u64;
    scores
        .iter()
        .enumerate()
        .map(|(k, score)| {
            let at = end_us.saturating_sub((n - k as u64) * FRAME_US);
            let Some(start) = previous_end.checked_sub(previous_n * FRAME_US) else {
                return *score;
            };
            if at < start || at >= *previous_end {
                return *score;
            }
            let j = ((at - start + FRAME_US / 2) / FRAME_US) as usize;
            match previous_scores.get(j) {
                Some(previous) => (score + previous) / 2.0,
                None => *score,
            }
        })
        .collect()
}

/// How the read smooths a face's box and how often it reads a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Smoothing {
    /// Frames waited before a frame is cropped ([`LOOKAHEAD_FRAMES`]); 0
    /// reads the past only, over [`SMOOTHING`] boxes.
    pub lookahead: usize,
    /// Between two looks, the box moves in a straight line from the one to
    /// the other instead of holding the first (needs `lookahead`).
    pub interpolate: bool,
    /// A face's next second is read this long after its last while it is
    /// the only near face; with two, a second ([`WINDOW_US`]).
    pub hop_us: u64,
    /// One frame in this many is decoded and cropped (1: every frame that
    /// comes; 2: half of them).
    pub every: usize,
}

impl Default for Smoothing {
    fn default() -> Self {
        Self {
            lookahead: LOOKAHEAD_FRAMES,
            interpolate: true,
            hop_us: HOP_US,
            every: 1,
        }
    }
}

/// A frame waiting for the frames after it.
struct Pending {
    at_us: u64,
    held: Held,
    frame: (usize, usize),
    faces: Vec<(u32, FaceBox)>,
    look: bool,
    look_us: u64,
}

/// What a waiting frame keeps of its picture until it is cropped.
enum Held {
    /// Its grey (or a region of it at `origin`), decoded as it came: a
    /// replay's frames, and a frame whose header libjpeg can't read.
    Grey {
        width: usize,
        height: usize,
        bytes: Vec<u8>,
        origin: (usize, usize),
    },
    /// As the camera made it, with its faces as shares of it (the job's):
    /// decoded when it is cropped, only in the rows its crops read
    /// ([`decode_rows_read`]).
    Jpeg {
        jpeg: Vec<u8>,
        shares: Vec<(u32, FaceBox)>,
    },
}

/// A frame as its crops read it.
enum CropFrom<'a> {
    /// Its grey (or a region at the origin) decoded as it came.
    Grey(Grey<'a>, (usize, usize)),
    /// Decoded at its crop as it would have been as it came.
    Decoded(Decoded),
    /// Decoded at its crop in the rows its crops read; none when they read
    /// no row of it.
    Rows(Option<RowsRead>),
}

/// A box as its crop's half size and centre.
fn raw(face: &FaceBox) -> (f64, f64, f64) {
    (
        f64::from((face.y2 - face.y1).max(face.x2 - face.x1)) / 2.0,
        f64::from(face.y1 + face.y2) / 2.0,
        f64::from(face.x1 + face.x2) / 2.0,
    )
}

/// A box at `at_us` on the straight line from one look's box to the next
/// one's; `None` outside the span between them.
pub fn between(
    from: (u64, (f64, f64, f64)),
    to: (u64, (f64, f64, f64)),
    at_us: u64,
) -> Option<(f64, f64, f64)> {
    let ((from_us, a), (to_us, b)) = (from, to);
    if to_us <= from_us || at_us <= from_us || at_us >= to_us {
        return None;
    }
    let t = (at_us - from_us) as f64 / (to_us - from_us) as f64;
    Some((
        a.0 + (b.0 - a.0) * t,
        a.1 + (b.1 - a.1) * t,
        a.2 + (b.2 - a.2) * t,
    ))
}

fn centre_of(boxes: &[(f64, f64, f64)]) -> Centre {
    Centre {
        s: median(boxes.iter().map(|b| b.0)),
        y: median(boxes.iter().map(|b| b.1)),
        x: median(boxes.iter().map(|b| b.2)),
    }
}

/// A face's second, ready for the NPU: what the crop thread hands the
/// NPU's thread, never the other way round.
#[derive(Clone, Debug)]
pub struct Ask {
    pub id: u32,
    /// The second's end (exclusive): its frames are the 25 slots before it.
    pub end_us: u64,
    /// 25 crops, 112 x 112 grey each.
    pub crops: Vec<u8>,
    /// The same second's 100 MFCC frames, cepstrum-major.
    pub mfcc: Vec<f32>,
    pub generation: u64,
}

/// Why a read stops before it reaches the NPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// A clear (the camera closed, privacy) since the read was made.
    Cleared,
    /// Its oldest crop is past [`RING_US`]: it waited too long.
    Aged,
}

/// Whether `ask` may still go to the NPU at `now_us`, with `generation` the
/// read's generation now: not after a clear, and not once its oldest crop
/// (its second's start) is over [`RING_US`] old.
pub fn may_ask(ask: &Ask, generation: u64, now_us: u64) -> Result<(), Stop> {
    if ask.generation != generation {
        return Err(Stop::Cleared);
    }
    let oldest = ask.end_us.saturating_sub(WINDOW_US + FRAME_US / 2);
    if now_us.saturating_sub(oldest) > RING_US {
        return Err(Stop::Aged);
    }
    Ok(())
}

/// The encoders' two asks: pai-npu's, or in a replay, the Mac's.
pub trait Encoders: Send {
    fn visual(&mut self, crops: &[f32]) -> Result<Vec<f32>, Failure>;
    fn audio(&mut self, mfcc: &[f32]) -> Result<Vec<f32>, Failure>;

    /// [`Encoders::visual`], `go_on` asked as late as the encoder can: for
    /// pai-npu, just before the first byte is written. `false` asks
    /// nothing ([`Failure::Withdrawn`]).
    fn visual_gated(
        &mut self,
        crops: &[f32],
        go_on: &dyn Fn() -> bool,
    ) -> Result<Vec<f32>, Failure> {
        if !go_on() {
            return Err(Failure::Withdrawn);
        }
        self.visual(crops)
    }

    /// [`Encoders::audio`], `go_on` asked as late as the encoder can.
    fn audio_gated(&mut self, mfcc: &[f32], go_on: &dyn Fn() -> bool) -> Result<Vec<f32>, Failure> {
        if !go_on() {
            return Err(Failure::Withdrawn);
        }
        self.audio(mfcc)
    }
}

/// pai-npu's faces socket, each op through its own breaker.
pub struct Npu {
    pub socket: PathBuf,
    pub visual_breaker: Breaker,
    pub audio_breaker: Breaker,
}

impl Npu {
    pub fn new(socket: PathBuf) -> Self {
        Self {
            socket,
            visual_breaker: Breaker::new("asd_visual"),
            audio_breaker: Breaker::new("asd_audio"),
        }
    }
}

fn through<T>(
    breaker: &mut Breaker,
    ask: impl FnOnce() -> Result<T, Failure>,
) -> Result<T, Failure> {
    if !breaker.allows(Instant::now()) {
        return Err(Failure::Open);
    }
    let answer = ask();
    if let Some(said) = breaker.answered(answer.as_ref().err(), Instant::now()) {
        eprintln!("pai-eyes: {said}");
    }
    answer
}

impl Encoders for Npu {
    fn visual(&mut self, crops: &[f32]) -> Result<Vec<f32>, Failure> {
        let socket = self.socket.clone();
        through(&mut self.visual_breaker, || {
            npu::asd::ask_visual(&socket, crops, npu::asd::WAIT).map(|e| e.numbers)
        })
    }

    fn audio(&mut self, mfcc: &[f32]) -> Result<Vec<f32>, Failure> {
        let socket = self.socket.clone();
        through(&mut self.audio_breaker, || {
            npu::asd::ask_audio(&socket, mfcc, npu::asd::WAIT).map(|e| e.numbers)
        })
    }

    fn visual_gated(
        &mut self,
        crops: &[f32],
        go_on: &dyn Fn() -> bool,
    ) -> Result<Vec<f32>, Failure> {
        let socket = self.socket.clone();
        through(&mut self.visual_breaker, || {
            npu::asd::ask_visual_gated(&socket, crops, npu::asd::WAIT, go_on).map(|e| e.numbers)
        })
    }

    fn audio_gated(&mut self, mfcc: &[f32], go_on: &dyn Fn() -> bool) -> Result<Vec<f32>, Failure> {
        let socket = self.socket.clone();
        through(&mut self.audio_breaker, || {
            npu::asd::ask_audio_gated(&socket, mfcc, npu::asd::WAIT, go_on).map(|e| e.numbers)
        })
    }
}

/// A second's frame scores as its verdict: `yes` when at least half are
/// over [`ASD_BAR`].
pub fn verdict(scores: &[f32], at_us: u64) -> Verdict {
    let over = scores.iter().filter(|score| **score > ASD_BAR).count();
    let share = over as f32 / scores.len().max(1) as f32;
    Verdict {
        yes: 2 * over >= scores.len() && !scores.is_empty(),
        share,
        at_us,
    }
}

/// The crop thread's part: frames to crops, and each face's due second to
/// an [`Ask`]. It never waits on the NPU.
pub struct Cropper {
    faces: HashMap<u32, Face>,
    pub counts: Arc<Mutex<Counts>>,
    /// Told of a due second with no sound ([`Verdicts::read_failed`]).
    verdicts: Option<Arc<Verdicts>>,
    smoothing: Smoothing,
    /// Frames waiting for the [`Smoothing::lookahead`] frames after them.
    pending: VecDeque<Pending>,
    /// Frames offered, for [`Smoothing::every`].
    offered: u64,
    /// The frame cut to its rows at its restart markers ([`rows::cut`]),
    /// its room kept from frame to frame and zeroed after every decode and
    /// at a line's end ([`forget_cut`]).
    cut: Vec<u8>,
    /// Each reason a frame was not cut to its rows, said once.
    not_cut: NotCut,
    /// Each reason a frame's crops' rows were not decoded, said once.
    whole_region_said: Vec<&'static str>,
    /// Whether frames are decoded and seconds read only for a line
    /// ([`Cropper::lazy`]); off, every frame is decoded and every due
    /// second read as it comes.
    lazy: bool,
    /// The line known now: when it began and the newest frame offered with
    /// it ([`Cropper::line`]).
    line: Option<(u64, u64)>,
    /// Frames past their lookahead, their boxes settled, waiting undecoded
    /// for a line ([`Cropper::lazy`]), oldest first.
    undecoded: VecDeque<(Pending, Vec<Centre>)>,
    /// The capture time of the newest frame let go undecoded: a second that
    /// reads back to it is never read ([`Counts::let_go`]).
    let_go_us: u64,
    /// [`Asd::clear`]'s generation and the one this cropper's frames are of
    /// ([`Cropper::with_generation`]): a clear stops a line's catch-up.
    generation: Option<(Arc<std::sync::atomic::AtomicU64>, u64)>,
}

impl Cropper {
    pub fn new(counts: Arc<Mutex<Counts>>) -> Self {
        Self {
            faces: HashMap::new(),
            counts,
            verdicts: None,
            smoothing: Smoothing::default(),
            pending: VecDeque::new(),
            offered: 0,
            cut: Vec::new(),
            not_cut: NotCut::default(),
            whole_region_said: Vec::new(),
            lazy: false,
            line: None,
            undecoded: VecDeque::new(),
            let_go_us: 0,
            generation: None,
        }
    }

    /// [`Asd::clear`]'s generation (the crop thread's): once it moves past
    /// the one this cropper's frames are of ([`Cropper::cleared_to`]), the
    /// frames waiting for a line go undecoded at once, so a clear never
    /// waits on a line's catch-up and nothing from before it is decoded
    /// after it returns, save the one frame being decoded then.
    pub fn with_generation(mut self, generation: Arc<std::sync::atomic::AtomicU64>) -> Self {
        let now = generation.load(std::sync::atomic::Ordering::SeqCst);
        self.generation = Some((generation, now));
        self
    }

    /// The frames from now on are of `generation` (the crop thread, after a
    /// clear's [`Cropper::line_over`]).
    pub fn cleared_to(&mut self, generation: u64) {
        if let Some((_, mine)) = self.generation.as_mut() {
            *mine = generation;
        }
    }

    /// Whether a clear came since this cropper's frames' generation.
    fn cleared(&self) -> bool {
        self.generation
            .as_ref()
            .is_some_and(|(now, mine)| now.load(std::sync::atomic::Ordering::SeqCst) != *mine)
    }

    /// Frames decoded, and faces' seconds read, only for a line (the eyes'
    /// crop thread). Each frame's boxes are settled as before, once its
    /// lookahead's frames have come; then, while no line wants it, it waits
    /// as the camera made it, at most [`LAZY_HOLD_US`], and goes undecoded.
    /// A second is read when a line began before its end and the newest
    /// frame offered with that line ([`Cropper::line`]) is at most
    /// [`LINE_TAIL_US`] before it: its frames are decoded then, in order,
    /// the same crops as each decoded as it was cropped. A second that came
    /// due before its line was known is read late, once it is
    /// ([`Cropper::line`]). Every second a line reads is the same bytes as
    /// without this; the seconds no line reads, and their frames, are never
    /// decoded.
    pub fn lazy(mut self) -> Self {
        self.lazy = true;
        self
    }

    pub fn with_smoothing(mut self, smoothing: Smoothing) -> Self {
        self.smoothing = smoothing;
        self
    }

    /// The verdicts a due second with no sound is a failed read for.
    pub fn with_verdicts(mut self, verdicts: Arc<Verdicts>) -> Self {
        self.verdicts = Some(verdicts);
        self
    }

    /// Crops held in memory now, every face's: for the privacy tests.
    pub fn held(&self) -> usize {
        self.faces
            .values()
            .map(|face| face.ring.len())
            .sum::<usize>()
            + self.pending.len()
            + self.undecoded.len()
    }

    /// Every crop and waiting frame captured before `cutoff_us` goes, each
    /// by its own age; a face with nothing left and no frame since then is
    /// forgotten.
    pub fn drop_before(&mut self, cutoff_us: u64) {
        for face in self.faces.values_mut() {
            face.ring.drop_before(cutoff_us);
        }
        self.faces
            .retain(|_, face| !face.ring.is_empty() || face.last_us >= cutoff_us);
        self.pending.retain(|p| p.at_us >= cutoff_us);
        while self
            .undecoded
            .front()
            .is_some_and(|(p, _)| p.at_us < cutoff_us)
        {
            let (gone, _) = self.undecoded.pop_front().expect("not empty");
            self.let_go(gone.at_us);
        }
    }

    /// The oldest crop or waiting frame held, by its capture time.
    pub fn oldest_us(&self) -> Option<u64> {
        let rings = self.faces.values().filter_map(|face| face.ring.oldest_us());
        rings
            .chain(self.pending.front().map(|p| p.at_us))
            .chain(self.undecoded.front().map(|(p, _)| p.at_us))
            .min()
    }

    /// The newest frame held, by its capture time.
    pub fn newest_us(&self) -> Option<u64> {
        self.pending
            .back()
            .map(|p| p.at_us)
            .or_else(|| self.faces.values().map(|face| face.last_us).max())
    }

    /// One frame's grey (or a region of it at `origin`) with its faces in
    /// the frame's pixels and whether they are a fresh look's (made at
    /// `look_us`). It waits for the [`Smoothing::lookahead`] frames after
    /// it; each frame that has them is cropped, and each face whose second
    /// is due gives an [`Ask`].
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        at_us: u64,
        grey: &Grey,
        origin: (usize, usize),
        frame: (usize, usize),
        faces: &[(u32, FaceBox)],
        look: bool,
        look_us: u64,
        sound: &Sound,
    ) -> Vec<Ask> {
        self.offered += 1;
        if self.smoothing.every > 1
            && !(self.offered - 1).is_multiple_of(self.smoothing.every as u64)
        {
            return Vec::new();
        }
        let held = Held::Grey {
            width: grey.width,
            height: grey.height,
            bytes: grey.bytes.to_vec(),
            origin,
        };
        self.wait(at_us, held, frame, faces, look, look_us, sound)
    }

    /// [`Cropper::frame`] for a frame as the camera made it, `frame` its
    /// size by its header and `shares` its faces as shares of it (the
    /// job's, [`Job::faces`]): it is decoded when it
    /// is cropped, once its boxes are settled, only in the rows its crops
    /// read ([`decode_rows_read`]); the crops are the bytes [`Cropper::frame`]
    /// gives for the frame decoded as it came ([`decode_for_faces`]).
    #[allow(clippy::too_many_arguments)]
    pub fn frame_jpeg(
        &mut self,
        at_us: u64,
        jpeg: Vec<u8>,
        frame: (usize, usize),
        shares: &[(u32, FaceBox)],
        look: bool,
        look_us: u64,
        sound: &Sound,
    ) -> Vec<Ask> {
        self.offered += 1;
        if self.smoothing.every > 1
            && !(self.offered - 1).is_multiple_of(self.smoothing.every as u64)
        {
            return Vec::new();
        }
        let faces = to_pixels(shares, frame.0, frame.1);
        let held = Held::Jpeg {
            jpeg,
            shares: shares.to_vec(),
        };
        self.wait(at_us, held, frame, &faces, look, look_us, sound)
    }

    /// The frame waits for the lookahead's frames after it; each frame that
    /// has them is cropped.
    #[allow(clippy::too_many_arguments)]
    fn wait(
        &mut self,
        at_us: u64,
        held: Held,
        frame: (usize, usize),
        faces: &[(u32, FaceBox)],
        look: bool,
        look_us: u64,
        sound: &Sound,
    ) -> Vec<Ask> {
        self.pending.push_back(Pending {
            at_us,
            held,
            frame,
            faces: faces.to_vec(),
            look,
            look_us,
        });
        let mut asks = Vec::new();
        while self.pending.len() > self.smoothing.lookahead {
            let next = self.pending.pop_front().expect("not empty");
            asks.extend(self.crop(next, sound));
        }
        asks
    }

    /// A face's raw box at `at_us` between its last look and the next one
    /// among the waiting frames, on the straight line between them.
    fn moved(&self, id: u32, at_us: u64, held: (f64, f64, f64)) -> (f64, f64, f64) {
        let Some(from) = self.faces.get(&id).and_then(|face| face.last_look) else {
            return held;
        };
        let next = self.pending.iter().find_map(|later| {
            later
                .look
                .then(|| later.faces.iter().find(|(other, _)| *other == id))
                .flatten()
                .map(|(_, face_box)| (later.look_us, raw(face_box)))
        });
        let Some(to) = next else {
            return held;
        };
        between(from, to, at_us).unwrap_or(held)
    }

    fn crop(&mut self, this: Pending, sound: &Sound) -> Vec<Ask> {
        let at_us = this.at_us;
        self.faces
            .retain(|_, face| at_us.saturating_sub(face.last_us) <= FORGET_US);
        let lookahead = self.smoothing.lookahead;
        // Each face's box settled first, then the frame decoded in the rows
        // those crops read, then each face cropped: each face's centre reads
        // only its own past and the frames waiting, never a crop.
        let mut centres = Vec::with_capacity(this.faces.len());
        for (id, face_box) in &this.faces {
            let mut now = raw(face_box);
            if !this.look && self.smoothing.interpolate {
                now = self.moved(*id, at_us, now);
            }
            // The median's window: the past's, this one and the waiting
            // frames' held boxes.
            let after: Vec<(f64, f64, f64)> = self
                .pending
                .iter()
                .take(lookahead)
                .filter_map(|later| {
                    later
                        .faces
                        .iter()
                        .find(|(other, _)| other == id)
                        .map(|(_, b)| raw(b))
                })
                .collect();
            let face = self.faces.entry(*id).or_default();
            face.last_us = at_us;
            let before_keep = if lookahead == 0 {
                SMOOTHING - 1
            } else {
                lookahead
            };
            let mut window: Vec<(f64, f64, f64)> = face.past.iter().copied().collect();
            window.push(now);
            window.extend(after);
            let centre = centre_of(&window);
            face.past.push_back(now);
            while face.past.len() > before_keep {
                face.past.pop_front();
            }
            if this.look {
                face.last_look = Some((this.look_us, raw(face_box)));
            }
            centres.push(centre);
        }
        let ids: Vec<u32> = this.faces.iter().map(|(id, _)| *id).collect();
        if self.decodes_now(at_us) {
            // A line wants this frame's crops: the frames that waited for a
            // line and its seconds read first, in order, then this one.
            if let Some((began, _)) = self.line {
                self.catch_up(began.saturating_sub(WINDOW_US + FRAME_US / 2));
            }
            // A clear meanwhile: this frame, from before it, is not decoded
            // either (`Asd::clear`).
            if self.cleared() {
                return Vec::new();
            }
            if !self.cut_crops(&this, &centres) {
                return Vec::new();
            }
        } else {
            // No line wants it yet: it waits as it came, its boxes settled,
            // and goes undecoded past the hold.
            self.undecoded.push_back((this, centres));
            let newest = self.pending.back().map_or(at_us, |p| p.at_us);
            let cutoff = newest.saturating_sub(LAZY_HOLD_US);
            while self
                .undecoded
                .front()
                .is_some_and(|(p, _)| p.at_us < cutoff)
            {
                let (gone, _) = self.undecoded.pop_front().expect("not empty");
                self.let_go(gone.at_us);
            }
        }
        let wanted = self.wants(at_us);
        let mut asks = Vec::new();
        for id in &ids {
            let hop = if ids.len() > 1 {
                WINDOW_US
            } else {
                self.smoothing.hop_us
            };
            let face = self.faces.entry(*id).or_default();
            let due = *face.due_us.get_or_insert(at_us + WINDOW_US);
            if at_us < due {
                continue;
            }
            // The next read on the same grid of `hop`, not from this frame:
            // a frame that comes late (dropped ones before it, or its
            // timestamp's jitter) never pushes every later read later.
            // Fallen more than a hop behind, it starts again from here.
            face.due_us = Some(if due + hop > at_us {
                due + hop
            } else {
                at_us + hop
            });
            if !wanted {
                // No line reads it now; a line found later that began
                // before its end reads it then (`Cropper::line`).
                face.skipped.push_back(at_us);
                while face
                    .skipped
                    .front()
                    .is_some_and(|end| at_us.saturating_sub(*end) > SKIPPED_KEPT_US)
                {
                    face.skipped.pop_front();
                }
                continue;
            }
            if let Some(ask) = self.read(*id, at_us, sound) {
                asks.push(ask);
            }
        }
        asks
    }

    /// Whether frame `at_us`'s crops are cut as it is cropped: always unless
    /// [`Cropper::lazy`]; lazy, while a line known at most [`LINE_TAIL_US`]
    /// before it may read it (it is at most a second, and half a frame,
    /// before the line began).
    fn decodes_now(&self, at_us: u64) -> bool {
        !self.lazy
            || self.line.is_some_and(|(began, seen)| {
                at_us <= seen + LINE_TAIL_US && at_us + WINDOW_US + FRAME_US / 2 >= began
            })
    }

    /// Whether the second ending at `end_us` is read: always unless
    /// [`Cropper::lazy`]; lazy, when the line known began before its end and
    /// was heard at most [`LINE_TAIL_US`] before it.
    fn wants(&self, end_us: u64) -> bool {
        !self.lazy
            || self
                .line
                .is_some_and(|(began, seen)| end_us > began && end_us <= seen + LINE_TAIL_US)
    }

    /// The line known as frame `seen_us` is offered: when it began, or
    /// `None` with no line ([`Job::line`]). Each face's seconds that came due
    /// before it was known, and end after it began, are read now: their
    /// frames, waiting undecoded, are decoded first, in order, the same
    /// crops as each decoded as it was cropped ([`Cropper::lazy`]). Nothing
    /// unless lazy.
    pub fn line(&mut self, line: Option<u64>, seen_us: u64, sound: &Sound) -> Vec<Ask> {
        let Some(began) = line.filter(|_| self.lazy) else {
            return Vec::new();
        };
        self.line = Some((began, seen_us));
        let wanted = |end: u64| end > began && end <= seen_us + LINE_TAIL_US;
        let mut late: Vec<(u64, u32)> = self
            .faces
            .iter()
            .flat_map(|(id, face)| {
                face.skipped
                    .iter()
                    .filter(|end| wanted(**end))
                    .map(|end| (*end, *id))
            })
            .collect();
        if late.is_empty() {
            return Vec::new();
        }
        late.sort_unstable();
        for face in self.faces.values_mut() {
            face.skipped.retain(|end| !wanted(*end));
        }
        // Every frame those seconds read, from the earliest's start.
        self.catch_up(began.saturating_sub(WINDOW_US + FRAME_US / 2));
        if self.cleared() {
            return Vec::new();
        }
        let mut asks = Vec::new();
        for (end, id) in late {
            self.counts.lock().expect("counts").read_late += 1;
            if let Some(ask) = self.read(id, end, sound) {
                asks.push(ask);
            }
        }
        asks
    }

    /// The frames waiting undecoded for a line, decoded and cropped in
    /// order from `from_us` on; those before it go undecoded.
    /// The longest, its frames and time, is the minute line's.
    fn catch_up(&mut self, from_us: u64) {
        let began = Instant::now();
        let mut decoded = 0u64;
        while let Some((pending, centres)) = self.undecoded.pop_front() {
            // A clear meanwhile: none of them is decoded (`Asd::clear`).
            if self.cleared() {
                self.undecoded.clear();
                break;
            }
            if pending.at_us < from_us {
                self.let_go(pending.at_us);
                continue;
            }
            self.cut_crops(&pending, &centres);
            decoded += 1;
        }
        if decoded > 0 {
            let took_us = u64::try_from(began.elapsed().as_micros()).unwrap_or(u64::MAX);
            let mut counts = self.counts.lock().expect("counts");
            if took_us >= counts.catch_up_us {
                counts.catch_up_us = took_us;
                counts.catch_up_frames = decoded;
            }
        }
    }

    /// A frame let go undecoded at `at_us`, counted.
    fn let_go(&mut self, at_us: u64) {
        self.let_go_us = self.let_go_us.max(at_us);
        self.counts.lock().expect("counts").not_decoded += 1;
    }

    /// Frame `this` decoded at its faces' settled `centres` and each face's
    /// crop kept in its ring; `false` when it does not decode (counted).
    fn cut_crops(&mut self, this: &Pending, centres: &[Centre]) -> bool {
        let Some(read) = self.decode(this, centres) else {
            return false;
        };
        for ((id, _), centre) in this.faces.iter().zip(centres) {
            let cropped = match &read {
                CropFrom::Grey(grey, origin) => crop(grey, *origin, this.frame, *centre),
                CropFrom::Decoded(decoded) => crop(
                    &Grey {
                        width: decoded.width,
                        height: decoded.height,
                        bytes: &decoded.bytes,
                    },
                    decoded.origin,
                    this.frame,
                    *centre,
                ),
                CropFrom::Rows(rows) => crop_rows(rows.as_ref(), this.frame, *centre),
            };
            if let Some(crop) = cropped {
                self.faces
                    .entry(*id)
                    .or_default()
                    .ring
                    .push(this.at_us, crop);
                self.counts.lock().expect("counts").crops += 1;
            }
        }
        true
    }

    /// Face `id`'s second ending at `end_us` as an [`Ask`], from its ring
    /// and `sound`; `None`, counted, with too few frames or no sound for
    /// it, and when a frame it reads was let go undecoded.
    fn read(&mut self, id: u32, end_us: u64, sound: &Sound) -> Option<Ask> {
        if self.lazy && self.let_go_us + WINDOW_US + FRAME_US / 2 >= end_us && self.let_go_us > 0 {
            self.counts.lock().expect("counts").let_go += 1;
            return None;
        }
        let every = self.smoothing.every.max(1);
        let most_missing = MOST_MISSING_FRAMES + FRAMES - FRAMES.div_ceil(every);
        let filled_second = self
            .faces
            .get(&id)
            .and_then(|face| face.ring.second_filled(end_us, most_missing));
        let Some((crops, filled)) = filled_second else {
            self.counts.lock().expect("counts").few_frames += 1;
            return None;
        };
        let start = end_us - WINDOW_US;
        let Some(mfcc) = sound.second(start) else {
            self.counts.lock().expect("counts").no_sound += 1;
            // The eyes' own sound is made whatever the line, so a second
            // with none is the sound's source missing: a failed read.
            if self
                .verdicts
                .as_ref()
                .is_some_and(|verdicts| verdicts.read_failed(end_us))
            {
                say_reads(true);
            }
            return None;
        };
        self.counts.lock().expect("counts").filled += filled as u64;
        Some(Ask {
            id,
            end_us,
            crops,
            mfcc,
            generation: 0,
        })
    }

    /// The waiting frame `this` to crop at `centres`: its grey as it came,
    /// or its JPEG decoded now in the rows those crops read, its time
    /// counted as the read's decode. A frame libjpeg does not decode so is
    /// decoded as it would have been as it came ([`decode_for_faces`]);
    /// `None` when nothing decodes it, counted undecoded (it was counted
    /// among the frames as it came), and the frame is not cropped.
    fn decode<'a>(&mut self, this: &'a Pending, centres: &[Centre]) -> Option<CropFrom<'a>> {
        let (jpeg, shares) = match &this.held {
            Held::Grey {
                width,
                height,
                bytes,
                origin,
            } => {
                let grey = Grey {
                    width: *width,
                    height: *height,
                    bytes,
                };
                return Some(CropFrom::Grey(grey, *origin));
            }
            Held::Jpeg { jpeg, shares } => (jpeg, shares),
        };
        let began = Instant::now();
        let read = decode_rows_read(jpeg, this.frame, &this.faces, centres, &mut self.cut);
        // None of the frame's rows stays in the cut's room.
        forget_cut(&mut self.cut);
        let read = match read {
            // No crop reads the frame: nothing decoded.
            Ok(None) => return Some(CropFrom::Rows(None)),
            Ok(Some((rows, how))) => {
                self.decoded(began, how, true);
                return Some(CropFrom::Rows(Some(rows)));
            }
            Err(why) => {
                if !self.whole_region_said.contains(&why) {
                    self.whole_region_said.push(why);
                    eprintln!(
                        "pai-eyes: {ENVIRONMENT}: a frame's crops' rows not decoded ({why}): its faces' whole region decoded at its crop instead, as is any other such frame (said once for each reason)"
                    );
                }
                self.counts.lock().expect("counts").whole_region += 1;
                // As the frame would have been decoded as it came.
                self.decode_as_it_comes(jpeg, shares)
            }
        };
        match read {
            Some(decoded) if decoded.frame == this.frame => Some(CropFrom::Decoded(decoded)),
            // Not the size its faces were placed in: not cropped.
            Some(_) => {
                self.counts.lock().expect("counts").undecoded += 1;
                None
            }
            None => None,
        }
    }

    /// A frame decoded as the crop thread decoded every frame as it came:
    /// its faces' whole region ([`decode_rows_for_faces`], `shares` as the
    /// job's), cut at its restart markers where it can be, counted and its
    /// reasons said as there; `None`, counted undecoded, when nothing
    /// decodes it. For a frame whose header libjpeg can't read, and one
    /// whose crops' rows it won't give.
    pub fn decode_as_it_comes(
        &mut self,
        jpeg: &[u8],
        shares: &[(u32, FaceBox)],
    ) -> Option<Decoded> {
        let began = Instant::now();
        let (decoded, how) = decode_rows_for_faces(jpeg, shares, &mut self.cut);
        // None of the frame's rows stays in the cut's room.
        forget_cut(&mut self.cut);
        if let Some(line) = self.not_cut.line(how, decoded.is_some()) {
            eprintln!("{line}");
        }
        if decoded.is_some() {
            self.decoded(began, how, false);
        } else {
            self.counts.lock().expect("counts").undecoded += 1;
        }
        decoded
    }

    /// One decode counted, begun at `began`, cut as `how`; its reason said
    /// once if it was not cut and `say` (the crops' rows' decode; the
    /// region's says its own).
    fn decoded(&mut self, began: Instant, how: ByRows, say: bool) {
        if say && let Some(line) = self.not_cut.line(how, true) {
            eprintln!("{line}");
        }
        let mut counts = self.counts.lock().expect("counts");
        counts.decodes += 1;
        counts.decode_us += began.elapsed().as_micros() as u64;
        counts.by_rows += u64::from(how == ByRows::Cut);
        counts.whole_width += u64::from(matches!(how, ByRows::Whole(_)));
    }

    /// Each face's newest crop held, with its capture time, faces by id:
    /// for checking that two ways of decoding cut the same crops
    /// (`examples/asd_rows_read_check.rs`, the tests).
    pub fn newest_crops(&self) -> Vec<(u32, u64, &[u8])> {
        let mut newest: Vec<(u32, u64, &[u8])> = self
            .faces
            .iter()
            .filter_map(|(id, face)| {
                face.ring
                    .crops
                    .back()
                    .map(|(at, crop)| (*id, *at, crop.as_slice()))
            })
            .collect();
        newest.sort_by_key(|(id, _, _)| *id);
        newest
    }

    /// Faces' crops are dropped, and frames still waiting: the line ended,
    /// the camera closed, privacy.
    pub fn line_over(&mut self) {
        self.faces.clear();
        self.pending.clear();
        self.undecoded.clear();
        self.line = None;
        self.let_go_us = 0;
        forget_cut(&mut self.cut);
    }
}

/// The NPU's thread's part: an [`Ask`] to a verdict, through the encoders
/// and the head.
pub struct Asker<E: Encoders> {
    pub head: Head,
    pub encoders: E,
    pub verdicts: Arc<Verdicts>,
    pub counts: Arc<Mutex<Counts>>,
    /// The audio embeddings of the last second asked, by its start: one ask
    /// serves every face read over the same second.
    audio_cache: Option<(u64, Vec<f32>)>,
    /// Each face's last read second's scores, for [`merged`].
    last_read: HashMap<u32, (u64, Vec<f32>)>,
}

impl<E: Encoders> Asker<E> {
    pub fn new(
        head: Head,
        encoders: E,
        verdicts: Arc<Verdicts>,
        counts: Arc<Mutex<Counts>>,
    ) -> Self {
        Self {
            head,
            encoders,
            verdicts,
            counts,
            audio_cache: None,
            last_read: HashMap::new(),
        }
    }

    /// One face's second through the NPU and the head: its verdict, set,
    /// and its frame scores as read (not merged).
    pub fn ask(&mut self, ask: &Ask) -> Option<(u32, Verdict, Vec<f32>)> {
        self.ask_while(ask, &|| Ok(()))
    }

    /// [`Asker::ask`], `go_on` asked before each of the two encoders: a
    /// clear, or a read grown too old, while one is asked stops the other,
    /// so no crop or sound from before a clear reaches the NPU after it.
    pub fn ask_while(
        &mut self,
        ask: &Ask,
        go_on: &dyn Fn() -> Result<(), Stop>,
    ) -> Option<(u32, Verdict, Vec<f32>)> {
        let stopped = |counts: &Arc<Mutex<Counts>>, stop: Stop| {
            let mut counts = counts.lock().expect("counts");
            match stop {
                Stop::Cleared => counts.cleared += 1,
                Stop::Aged => counts.aged += 1,
            }
        };
        let start = ask.end_us - WINDOW_US;
        let began = Instant::now();
        if let Err(stop) = go_on() {
            stopped(&self.counts, stop);
            return None;
        }
        // Each encoder asks `go_on` again at its last moment, for pai-npu
        // just before the first byte goes: a read withdrawn there sends
        // nothing and says nothing of pai-npu.
        let gate = || go_on().is_ok();
        let withdrawn = |counts: &Arc<Mutex<Counts>>| {
            stopped(counts, go_on().err().unwrap_or(Stop::Cleared));
        };
        let audio = match &self.audio_cache {
            Some((cached, embeddings)) if *cached == start => Ok(embeddings.clone()),
            _ => self.encoders.audio_gated(&ask.mfcc, &gate),
        };
        if matches!(audio, Err(Failure::Withdrawn)) {
            withdrawn(&self.counts);
            return None;
        }
        let visual = match &audio {
            Ok(_) => {
                let crops = normalise(&ask.crops);
                Some(self.encoders.visual_gated(&crops, &gate))
            }
            Err(_) => None,
        };
        if matches!(visual, Some(Err(Failure::Withdrawn))) {
            withdrawn(&self.counts);
            return None;
        }
        let took = began.elapsed().as_micros() as u64;
        let (Ok(audio), Some(Ok(visual))) = (audio, visual) else {
            self.counts.lock().expect("counts").npu_failed += 1;
            if self.verdicts.read_failed(ask.end_us) {
                say_reads(true);
            }
            return None;
        };
        self.audio_cache = Some((start, audio.clone()));
        let Ok(scores) = self.head.scores(&audio, &visual) else {
            self.counts.lock().expect("counts").npu_failed += 1;
            if self.verdicts.read_failed(ask.end_us) {
                say_reads(true);
            }
            return None;
        };
        if self.verdicts.read_landed() {
            say_reads(false);
        }
        self.last_read
            .retain(|_, (end, _)| ask.end_us.saturating_sub(*end) <= FORGET_US);
        let v = verdict(
            &merged(self.last_read.get(&ask.id), ask.end_us, &scores),
            ask.end_us,
        );
        self.last_read.insert(ask.id, (ask.end_us, scores.clone()));
        {
            let mut counts = self.counts.lock().expect("counts");
            counts.seconds += 1;
            counts.ask_us += took;
            if v.yes {
                counts.yes += 1;
            }
        }
        self.verdicts.set(ask.id, v);
        self.verdicts.record(ask.id, ask.end_us, &scores);
        Some((ask.id, v, scores))
    }

    /// Everything of earlier seconds goes (the camera closed, privacy).
    pub fn forget(&mut self) {
        self.audio_cache = None;
        self.last_read.clear();
        self.verdicts.clear();
    }
}

/// The two parts on one thread, each ask answered before the next frame:
/// the replay's and the tests' read, the same code as the lamp's two
/// threads.
pub struct Reader<E: Encoders> {
    pub cropper: Cropper,
    pub asker: Asker<E>,
}

impl<E: Encoders> Reader<E> {
    pub fn new(
        head: Head,
        encoders: E,
        verdicts: Arc<Verdicts>,
        counts: Arc<Mutex<Counts>>,
    ) -> Self {
        Self {
            cropper: Cropper::new(counts.clone()).with_verdicts(verdicts.clone()),
            asker: Asker::new(head, encoders, verdicts, counts),
        }
    }

    /// The same read with another [`Smoothing`] (a replay's experiments).
    pub fn with_smoothing(mut self, smoothing: Smoothing) -> Self {
        self.cropper = self.cropper.with_smoothing(smoothing);
        self
    }

    /// [`Cropper::frame`], each due second asked at once.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        at_us: u64,
        grey: &Grey,
        origin: (usize, usize),
        frame: (usize, usize),
        faces: &[(u32, FaceBox)],
        look: bool,
        sound: &Sound,
    ) -> Vec<(u32, Verdict, Vec<f32>)> {
        self.cropper
            .frame(at_us, grey, origin, frame, faces, look, at_us, sound)
            .iter()
            .filter_map(|ask| self.asker.ask(ask))
            .collect()
    }

    /// Faces' crops are dropped: the line ended.
    pub fn line_over(&mut self) {
        self.cropper.line_over();
        self.asker.audio_cache = None;
    }
}

/// Boxes as shares of a frame (`Job::faces`) in a `width` x `height`
/// frame's pixels.
pub fn to_pixels(faces: &[(u32, FaceBox)], width: usize, height: usize) -> Vec<(u32, FaceBox)> {
    let (w, h) = (width as f32, height as f32);
    faces
        .iter()
        .map(|(id, b)| {
            (
                *id,
                FaceBox {
                    x1: b.x1 * w,
                    y1: b.y1 * h,
                    x2: b.x2 * w,
                    y2: b.y2 * h,
                },
            )
        })
        .collect()
}

/// Near faces the read takes at once: one or two.
pub const MOST_FACES: usize = 2;
/// Reads due while the NPU's thread is busy wait here: one per face, since
/// two faces cropped together fall due on the same frame (their seconds
/// share one `asd_audio`); a later one is skipped and counted.
pub const ASK_QUEUE: usize = MOST_FACES;
/// How often the crop thread looks at the clock when no frame comes.
pub const IDLE_CHECK_US: u64 = 200_000;

/// Reads waiting for the NPU's thread, at most [`ASK_QUEUE`]. It is shared,
/// not a channel, so while the NPU's thread is busy in an ask the crop
/// thread's every step and [`Asd::clear`] still reach the reads waiting: one
/// whose oldest crop is past [`RING_US`], or from before a clear, goes
/// there and then.
#[derive(Debug, Default)]
pub struct AskQueue {
    asks: Mutex<VecDeque<Ask>>,
    ready: Condvar,
    closed: std::sync::atomic::AtomicBool,
}

/// What became of a read offered to the [`AskQueue`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offered {
    Waiting,
    /// [`ASK_QUEUE`] already wait: skipped.
    Full,
    /// From before a clear: dropped.
    Cleared,
}

/// Drops every read in `asks` of another generation than `generation`, or
/// whose oldest crop is past [`RING_US`] at `now_us` ([`may_ask`]): how many
/// of each, cleared and aged.
fn drop_unfit(asks: &mut VecDeque<Ask>, generation: u64, now_us: u64) -> (u64, u64) {
    let (mut cleared, mut aged) = (0, 0);
    asks.retain(|ask| match may_ask(ask, generation, now_us) {
        Ok(()) => true,
        Err(Stop::Cleared) => {
            cleared += 1;
            false
        }
        Err(Stop::Aged) => {
            aged += 1;
            false
        }
    });
    (cleared, aged)
}

impl AskQueue {
    /// Adds a read unless [`ASK_QUEUE`] already wait or a clear came since
    /// it was read. The generation is looked at under the lock
    /// [`Asd::clear`] empties the queue under after bumping it, so no read
    /// from before a clear waits once the clear returns.
    pub fn offer(&self, ask: Ask, generation: &std::sync::atomic::AtomicU64) -> Offered {
        let mut asks = self.asks.lock().expect("asks");
        if ask.generation != generation.load(std::sync::atomic::Ordering::SeqCst) {
            return Offered::Cleared;
        }
        if asks.len() >= ASK_QUEUE {
            return Offered::Full;
        }
        asks.push_back(ask);
        self.ready.notify_one();
        Offered::Waiting
    }

    /// Drops every waiting read of another generation than `generation`, or
    /// whose oldest crop is past [`RING_US`] at `now_us`: how many of each,
    /// cleared and aged.
    pub fn drop_stale(&self, generation: u64, now_us: u64) -> (u64, u64) {
        drop_unfit(&mut self.asks.lock().expect("asks"), generation, now_us)
    }

    /// Every waiting read goes: how many.
    pub fn clear(&self) -> usize {
        let mut asks = self.asks.lock().expect("asks");
        let dropped = asks.len();
        asks.clear();
        dropped
    }

    /// The oldest crop among the waiting reads, by its capture time.
    pub fn oldest_us(&self) -> Option<u64> {
        self.asks
            .lock()
            .expect("asks")
            .iter()
            .map(|ask| ask.end_us.saturating_sub(WINDOW_US + FRAME_US / 2))
            .min()
    }

    /// Reads waiting now.
    pub fn len(&self) -> usize {
        self.asks.lock().expect("asks").len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The next read still fit to ask (`generation` the read's generation
    /// now), stale ones dropped first and counted in `counts`; waits for
    /// one, and `None` once [`AskQueue::close`] is called and none waits.
    pub fn take(&self, generation: impl Fn() -> u64, counts: &Mutex<Counts>) -> Option<Ask> {
        let mut asks = self.asks.lock().expect("asks");
        loop {
            let (cleared, aged) = drop_unfit(&mut asks, generation(), pai_ipc::monotonic_us());
            if cleared + aged > 0 {
                let mut counts = counts.lock().expect("counts");
                counts.cleared += cleared;
                counts.aged += aged;
            }
            if let Some(ask) = asks.pop_front() {
                return Some(ask);
            }
            if self.closed.load(std::sync::atomic::Ordering::SeqCst) {
                return None;
            }
            asks = self
                .ready
                .wait_timeout(asks, Duration::from_micros(IDLE_CHECK_US))
                .expect("asks")
                .0;
        }
    }

    /// No more reads will come: [`AskQueue::take`] returns `None` once none
    /// waits.
    pub fn close(&self) {
        self.closed.store(true, std::sync::atomic::Ordering::SeqCst);
        self.ready.notify_all();
    }
}

/// A thread's start, `started`: failed, the NPU thread's queue is closed
/// first, so that thread, already waiting on it, ends instead of waiting
/// forever for reads no crop thread will hand it (#9827's HOLD P3).
fn closed_if_not_started<T>(started: std::io::Result<T>, asks: &AskQueue) -> std::io::Result<T> {
    started.inspect_err(|_| asks.close())
}

/// The read's handle in the eyes' look loop: frames offered while a line is
/// heard go to its crop thread, which hands due seconds to its NPU thread;
/// the verdicts come back through [`Asd::verdicts`].
pub struct Asd {
    sender: mpsc::SyncSender<Job>,
    pub verdicts: Arc<Verdicts>,
    pub counts: Arc<Mutex<Counts>>,
    /// The MFCCs heard (the eyes' own speech detector's thread fills it,
    /// [`mfcc`]).
    pub sound: Arc<Mutex<Sound>>,
    /// Whether the eyes' own MFCCs may go into [`Asd::sound`]: from
    /// [`Asd::seeing`] to [`Asd::clear`].
    sound_open: Arc<std::sync::atomic::AtomicBool>,
    /// Bumped by [`Asd::clear`]: a job, crop or ask of an earlier
    /// generation is dropped wherever it is.
    generation: Arc<std::sync::atomic::AtomicU64>,
    /// Crops and waiting frames held by the crop thread now.
    held: Arc<std::sync::atomic::AtomicUsize>,
    /// The capture time of the oldest crop or waiting frame held now
    /// (`u64::MAX`: none).
    oldest: Arc<std::sync::atomic::AtomicU64>,
    /// The reads waiting for the NPU's thread.
    asks: Arc<AskQueue>,
    /// Whether the NPU's thread is asking pai-npu now ([`Asd::asking`]).
    asking: Arc<std::sync::atomic::AtomicBool>,
    reported_at: Instant,
}

impl Asd {
    /// Starts the threads with pai-npu's faces socket at `faces_socket`.
    /// The MFCCs are the eyes' own ([`mfcc`]): the speech detector's thread
    /// fills [`Asd::sound`] once it is given it ([`Asd::mfcc_target`]).
    pub fn start(head: Head, faces_socket: PathBuf) -> std::io::Result<Self> {
        Self::start_with(head, Npu::new(faces_socket))
    }

    /// Where the eyes' own MFCCs go: this read's ring and counts, while the
    /// camera is open with seeing permitted ([`Asd::seeing`] to
    /// [`Asd::clear`]).
    pub fn mfcc_target(&self) -> mfcc::Target {
        mfcc::Target {
            sound: self.sound.clone(),
            counts: self.counts.clone(),
            open: self.sound_open.clone(),
        }
    }

    /// The camera opened, seeing permitted: the eyes' own MFCCs may go into
    /// the ring again, until the next [`Asd::clear`]. Nothing else changes.
    pub fn seeing(&self) {
        self.sound_open
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// The threads with `encoders` (pai-npu's, or a test's stand-in), the
    /// sound filled by whoever holds [`Asd::sound`].
    pub fn start_with<E: Encoders + 'static>(head: Head, encoders: E) -> std::io::Result<Self> {
        use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
        let verdicts = Arc::new(Verdicts::default());
        let counts = Arc::new(Mutex::new(Counts::default()));
        let sound = Arc::new(Mutex::new(Sound::default()));
        let generation = Arc::new(AtomicU64::new(0));
        let held = Arc::new(AtomicUsize::new(0));
        let oldest = Arc::new(AtomicU64::new(u64::MAX));
        let (sender, jobs) = mpsc::sync_channel::<Job>(QUEUE);
        let asks = Arc::new(AskQueue::default());
        // The NPU's thread: an ask at a time; an ask from before a clear, or
        // grown past the ring's span, is dropped unasked.
        let mut asker = Asker::new(head, encoders, verdicts.clone(), counts.clone());
        let ask_generation = generation.clone();
        let ask_counts = counts.clone();
        let ask_queue = asks.clone();
        let asking = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ask_asking = asking.clone();
        std::thread::Builder::new()
            .name("asd-npu".to_owned())
            .spawn(move || {
                let mut seen = 0u64;
                while let Some(ask) =
                    ask_queue.take(|| ask_generation.load(Ordering::SeqCst), &ask_counts)
                {
                    let now = ask_generation.load(Ordering::SeqCst);
                    if now != seen {
                        asker.forget();
                        seen = now;
                    }
                    // Checked again before each encoder: a clear, or the
                    // read grown past the ring's span while it waited.
                    let gate = ask_generation.clone();
                    let go_on =
                        || may_ask(&ask, gate.load(Ordering::SeqCst), pai_ipc::monotonic_us());
                    if let Err(stop) = go_on() {
                        let mut counts = ask_counts.lock().expect("counts");
                        match stop {
                            Stop::Cleared => counts.cleared += 1,
                            Stop::Aged => counts.aged += 1,
                        }
                        continue;
                    }
                    ask_asking.store(true, Ordering::SeqCst);
                    asker.ask_while(&ask, &go_on);
                    ask_asking.store(false, Ordering::SeqCst);
                    // A clear while it was asked: its verdict goes too.
                    if ask_generation.load(Ordering::SeqCst) != ask.generation {
                        asker.forget();
                    }
                }
            })?;
        // The crop thread: decode, crop, and a due second handed on, never
        // waited for; frames decoded and seconds read only for a line.
        let mut cropper = Cropper::new(counts.clone())
            .with_verdicts(verdicts.clone())
            .with_generation(generation.clone())
            .lazy();
        let crop_sound = sound.clone();
        let crop_counts = counts.clone();
        let crop_generation = generation.clone();
        let crop_held = held.clone();
        let crop_oldest = oldest.clone();
        let crop_asks = asks.clone();
        let crop = std::thread::Builder::new()
            .name("asd".to_owned())
            .spawn(move || {
                // The sound a frame's crop reads, copied out of the ring so
                // its lock is let go before the crop, and emptied after.
                let mut heard = Sound::default();
                let mut seen = 0u64;
                loop {
                    let job = jobs.recv_timeout(Duration::from_micros(IDLE_CHECK_US));
                    let now_gen = crop_generation.load(Ordering::SeqCst);
                    if now_gen != seen {
                        // Its waiting frames, crops and the cut's room
                        // (zeroed after every frame already) go.
                        cropper.line_over();
                        cropper.cleared_to(now_gen);
                        crop_sound.lock().expect("sound").clear();
                        seen = now_gen;
                    }
                    // Nothing older than the rings' span, by the clock and
                    // each by its own age: every crop, waiting frame and
                    // MFCC captured more than RING_US ago goes, on every
                    // step, frames or none.
                    let now_us = pai_ipc::monotonic_us();
                    let cutoff = now_us.saturating_sub(RING_US);
                    cropper.drop_before(cutoff);
                    crop_sound.lock().expect("sound").drop_before(cutoff);
                    // The reads waiting for the NPU too, while it is busy.
                    let (cleared, aged) = crop_asks.drop_stale(now_gen, now_us);
                    if cleared + aged > 0 {
                        let mut counts = crop_counts.lock().expect("counts");
                        counts.cleared += cleared;
                        counts.aged += aged;
                    }
                    let job = match job {
                        Ok(job) => job,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            crop_held.store(cropper.held(), Ordering::SeqCst);
                            crop_oldest
                                .store(cropper.oldest_us().unwrap_or(u64::MAX), Ordering::SeqCst);
                            continue;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            crop_asks.close();
                            break;
                        }
                    };
                    if job.generation != now_gen {
                        crop_counts.lock().expect("counts").cleared += 1;
                        continue;
                    }
                    heard.copy_from(&crop_sound.lock().expect("sound"));
                    // The line as the frame came: seconds due before it was
                    // known, and ending after it began, are read now.
                    let mut asks = cropper.line(job.line, job.at_us, &heard);
                    // A frame whose header libjpeg reads waits as the camera
                    // made it, decoded when it is cropped in the rows its
                    // crops read (counted then); one it can't is decoded as
                    // it comes, as before.
                    asks.extend(match header_size(&job.jpeg) {
                        Ok(size) => {
                            crop_counts.lock().expect("counts").frames += 1;
                            cropper.frame_jpeg(
                                job.at_us,
                                job.jpeg,
                                size,
                                &job.faces,
                                job.look,
                                job.look_us,
                                &heard,
                            )
                        }
                        Err(_) => match cropper.decode_as_it_comes(&job.jpeg, &job.faces) {
                            // Not decoded: counted undecoded, nothing cropped;
                            // the line's late seconds still go.
                            None => Vec::new(),
                            Some(decoded) => {
                                crop_counts.lock().expect("counts").frames += 1;
                                let picture = Grey {
                                    width: decoded.width,
                                    height: decoded.height,
                                    bytes: &decoded.bytes,
                                };
                                let faces = to_pixels(&job.faces, decoded.frame.0, decoded.frame.1);
                                cropper.frame(
                                    job.at_us,
                                    &picture,
                                    decoded.origin,
                                    decoded.frame,
                                    &faces,
                                    job.look,
                                    job.look_us,
                                    &heard,
                                )
                            }
                        },
                    });
                    // Nothing of the sound outlasts the frame here: a clear
                    // empties the ring alone.
                    heard.clear();
                    for mut ask in asks {
                        ask.generation = job.generation;
                        match crop_asks.offer(ask, &crop_generation) {
                            Offered::Waiting => {}
                            Offered::Full => crop_counts.lock().expect("counts").asks_skipped += 1,
                            Offered::Cleared => crop_counts.lock().expect("counts").cleared += 1,
                        }
                    }
                    crop_held.store(cropper.held(), Ordering::SeqCst);
                    crop_oldest.store(cropper.oldest_us().unwrap_or(u64::MAX), Ordering::SeqCst);
                }
            });
        closed_if_not_started(crop, &asks)?;
        Ok(Self {
            sender,
            verdicts,
            counts,
            sound,
            sound_open: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            generation,
            held,
            oldest,
            asks,
            asking,
            reported_at: Instant::now(),
        })
    }

    /// Whether pai-npu is being asked for a read now: a look then would find
    /// the NPU busy and fall to the CPU (`PAI_EYES_ASD_LOOK_WAITS`).
    pub fn asking(&self) -> bool {
        self.asking.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The generation a job offered now carries.
    pub fn generation(&self) -> u64 {
        self.generation.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Crops and frames the crop thread held at its last step.
    pub fn held(&self) -> usize {
        self.held.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The capture time of the oldest crop held: the crop thread's crops
    /// and waiting frames at its last step, and the reads waiting for the
    /// NPU's thread now.
    pub fn oldest_held_us(&self) -> Option<u64> {
        let cropped = match self.oldest.load(std::sync::atomic::Ordering::SeqCst) {
            u64::MAX => None,
            at => Some(at),
        };
        cropped.into_iter().chain(self.asks.oldest_us()).min()
    }

    /// Reads waiting for the NPU's thread now.
    pub fn waiting(&self) -> usize {
        self.asks.len()
    }

    /// The camera closed, or privacy: every queued frame, waiting frame,
    /// crop, sound and verdict goes; nothing from before is decoded, cropped
    /// or asked of the NPU after this returns. The ring is shut to the eyes'
    /// own MFCCs before it is emptied (their thread checks under its lock),
    /// so it stays empty until [`Asd::seeing`].
    pub fn clear(&self) {
        self.sound_open
            .store(false, std::sync::atomic::Ordering::SeqCst);
        self.generation
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        // The reads waiting go now, not when the NPU's current ask returns.
        let waiting = self.asks.clear() as u64;
        if waiting > 0 {
            self.counts.lock().expect("counts").cleared += waiting;
        }
        self.sound.lock().expect("sound").clear();
        self.verdicts.clear();
    }

    /// Offers one frame; never waits: a frame the worker has no room for is
    /// dropped, counted, and `false`.
    pub fn offer(&self, job: Job) -> bool {
        if self.sender.try_send(job).is_err() {
            self.counts.lock().expect("counts").dropped += 1;
            return false;
        }
        true
    }

    /// The minute's line, once a minute, numbers only; the counts start
    /// again.
    pub fn report(&mut self, now: Instant) -> Option<String> {
        if now.duration_since(self.reported_at) < Duration::from_secs(60) {
            return None;
        }
        self.reported_at = now;
        let mut counts = self.counts.lock().expect("counts");
        counts.span_fell_back = self.verdicts.take_span_fell_back();
        let line = counts.line();
        *counts = Counts::default();
        Some(line)
    }
}

pub mod mfcc;
pub mod replay;
pub mod rows;

#[cfg(test)]
mod crop_tests;
#[cfg(test)]
mod tests;
