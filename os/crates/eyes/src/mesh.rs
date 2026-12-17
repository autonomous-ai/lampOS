//! How open a face's mouth is, from Face Mesh V2's inner-lip points, for
//! #720: YuNet's corners alone can't tell a talking face from a still one
//! at desk distance (`speaking.rs`). With `--mouth-model`, the largest face
//! is read once a look. The result goes to the journal, and with
//! `PAI_EYES_SPEAKING=on` to that face's speaking judge.
use crate::{
    faces::Face,
    look_decode::Region,
    picture::{Frame, HEIGHT, Picture, WIDTH},
};
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path, sync::Arc};
use tract_onnx::prelude::*;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// `models/mouth/SOURCE.md`: made by `models/training/mouth/make.sh`, never
/// committed here.
pub const MODEL_FILE: &str = "face_mesh_v2.onnx";
pub const MODEL_BYTES: u64 = 4_915_552;
pub const MODEL_SHA256: &str = "09d24504cdc51240b6ccd8c457040c7cb61ab3485e0e08696dd44ce52ed8131a";
/// The model's input, square.
pub const SIDE: usize = 256;
/// Each side of the face box is widened by this share of it, as the model
/// was trained.
const MARGIN: f32 = 0.25;
/// The landmarks it gives, each x, y and z.
pub const LANDMARKS: usize = 478;
/// The inner lips' middle, upper and lower, and the face's top and chin.
pub(crate) const UPPER_LIP: usize = 13;
pub(crate) const LOWER_LIP: usize = 14;
pub(crate) const BROW: usize = 10;
pub(crate) const CHIN: usize = 152;

/// The eye line's angle in the frame, as its sine and cosine: what [`crop`]
/// turns the face by. `None` for eyes on one point.
pub fn eye_line(face: &Face) -> Option<(f32, f32)> {
    let (eye, other) = (face.marks[0], face.marks[1]);
    let (dx, dy) = (other.0 - eye.0, other.1 - eye.1);
    if !(dx.is_finite() && dy.is_finite()) || dx.hypot(dy) < 1e-3 {
        return None;
    }
    Some(dy.atan2(dx).sin_cos())
}

/// The face's box widened by the margin and turned so the eyes are level,
/// as the model's input: `SIDE` square, red, green and blue from 0 to 1,
/// row by row (NHWC). Outside the frame is black. `None` for a face whose
/// eyes sit on one point.
pub fn crop(picture: &Picture, face: &Face) -> Option<Vec<f32>> {
    let plane = WIDTH * HEIGHT;
    // The picture's planes are blue, green, red; the model's channels red,
    // green, blue.
    crop_with(face, picture.filled, |colour, u, v| {
        picture.planes[(2 - colour) * plane + v * WIDTH + u]
    })
}

/// As [`crop`], from the frame at its own size (`--full-look`): the face
/// the detector found in the picture, scaled back to the frame's pixels and
/// cut there, so a face seated at the desk, its eyes about 20 of the
/// picture's pixels apart at 1280 by 960, is meshed from about 80. `None`
/// for a frame whose bytes are not its size, or eyes on one point.
pub fn crop_full(frame: &Frame, face: &Face) -> Option<Vec<f32>> {
    if frame.width == 0 || frame.height == 0 || frame.rgb.len() != frame.width * frame.height * 3 {
        return None;
    }
    // A picture pixel's centre, in the frame's pixels (`who::align_full`).
    let back = |p: f32| (p + 0.5) / frame.scale - 0.5;
    let face = Face {
        x: back(face.x),
        y: back(face.y),
        width: face.width / frame.scale,
        height: face.height / frame.scale,
        marks: face.marks.map(|(x, y)| (back(x), back(y))),
        ..*face
    };
    crop_with(&face, (frame.width, frame.height), |colour, u, v| {
        f32::from(frame.rgb[(v * frame.width + u) * 3 + colour])
    })
}

/// [`crop_full`] when the look kept the frame at its own size for the
/// mouth, else [`crop`].
pub fn crop_of(picture: &Picture, frame: Option<&Frame>, face: &Face) -> Option<Vec<f32>> {
    match frame {
        Some(frame) => crop_full(frame, face),
        None => crop(picture, face),
    }
}

/// As [`crop`], read from the frame's own pixels in `region` through the
/// picture's nearest mapping (`look_decode::Region::nearest`): the same
/// pixels `crop` reads from a picture shrunk from the whole frame, for a
/// region holding them all ([`footprint`], `look_decode::frame_rect`).
pub fn crop_region(region: &Region, filled: (usize, usize), face: &Face) -> Option<Vec<f32>> {
    crop_with(face, filled, |colour, u, v| region.nearest(colour, u, v))
}

/// As [`crop_full`], from the frame's own pixels in `region`.
pub fn crop_full_region(region: &Region, face: &Face) -> Option<Vec<f32>> {
    if region.frame.0 == 0 || region.frame.1 == 0 {
        return None;
    }
    let face = to_frame(face, region.scale);
    crop_with(&face, region.frame, |colour, u, v| region.at(colour, u, v))
}

/// The smallest and largest x and y [`crop`] samples for `face`, in the
/// picture's pixels; with `full_scale` (the frame's [`Frame::scale`]), those
/// [`crop_full`] samples, in the frame's. `None` for eyes on one point.
pub fn footprint(face: &Face, full_scale: Option<f32>) -> Option<[f32; 4]> {
    let face = full_scale.map_or(*face, |scale| to_frame(face, scale));
    let (sin, cos) = eye_line(&face)?;
    let centre = (face.x + face.width / 2.0, face.y + face.height / 2.0);
    let side = face.width.max(face.height) * (1.0 + 2.0 * MARGIN);
    let step = side / SIDE as f32;
    let ends = [
        0.5 * step - side / 2.0,
        (SIDE as f32 - 0.5) * step - side / 2.0,
    ];
    let mut foot = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    for p in ends {
        for q in ends {
            let (u, v) = (centre.0 + p * cos - q * sin, centre.1 + p * sin + q * cos);
            foot = [
                foot[0].min(u),
                foot[1].min(v),
                foot[2].max(u),
                foot[3].max(v),
            ];
        }
    }
    Some(foot)
}

/// `face`, found in the picture, in the frame's pixels: each picture
/// pixel's centre carried back, as [`crop_full`] carries it.
fn to_frame(face: &Face, scale: f32) -> Face {
    let back = |p: f32| (p + 0.5) / scale - 0.5;
    Face {
        x: back(face.x),
        y: back(face.y),
        width: face.width / scale,
        height: face.height / scale,
        marks: face.marks.map(|(x, y)| (back(x), back(y))),
        ..*face
    }
}

/// The crop of `face` from a frame `filled` across and down, read pixel by
/// pixel through `at(colour, x, y)`, colour 0 red, 1 green, 2 blue, each 0
/// to 255.
///
/// Each crop pixel is the frame's at its centre offset from the middle and
/// turned by the eye line's angle, bilinear between the four pixels around
/// it, over 255; outside the frame it is black. The columns' turned offsets
/// are made once a crop, a pixel's weights once for its three colours, and
/// the three colours are summed side by side, which the compiler runs two
/// to a vector. Every value is the same float operations in the same order
/// as one colour at a time, `((a * (1 - du)) * (1 - dv) + (b * du) * (1 -
/// dv) + (c * (1 - du)) * dv + (d * du) * dv) / 255`, so the crop is the
/// same to the bit (`mesh::crop_tests`, against that cut). Plain loops, so
/// a test build (unoptimised) cuts as fast as before too: the gaze's tests
/// time their asks.
fn crop_with(
    face: &Face,
    filled: (usize, usize),
    at: impl Fn(usize, usize, usize) -> f32,
) -> Option<Vec<f32>> {
    let (sin, cos) = eye_line(face)?;
    let centre = (face.x + face.width / 2.0, face.y + face.height / 2.0);
    let side = face.width.max(face.height) * (1.0 + 2.0 * MARGIN);
    let step = side / SIDE as f32;
    let (filled_x, filled_y) = filled;
    let mut out = vec![0.0f32; SIDE * SIDE * 3];
    // An empty frame has no pixel to read: the crop is black.
    let (Some(last_x), Some(last_y)) = (filled_x.checked_sub(1), filled_y.checked_sub(1)) else {
        return Some(out);
    };
    let (most_x, most_y) = (last_x as f32, last_y as f32);
    let half = side / 2.0;
    // Each column's offset from the middle, turned: the products every row
    // takes, the same for all of them.
    let mut across = [(0.0f32, 0.0f32); SIDE];
    for (column, turned) in across.iter_mut().enumerate() {
        let p = (column as f32 + 0.5) * step - half;
        *turned = (p * cos, p * sin);
    }
    for row in 0..SIDE {
        let q = (row as f32 + 0.5) * step - half;
        let (q_sin, q_cos) = (q * sin, q * cos);
        let line = &mut out[row * SIDE * 3..(row + 1) * SIDE * 3];
        for (column, &(p_cos, p_sin)) in across.iter().enumerate() {
            // From the crop's pixel to the frame's: offset from the middle,
            // turned by the eye line's angle.
            let (u, v) = (centre.0 + p_cos - q_sin, centre.1 + p_sin + q_cos);
            if u < 0.0 || v < 0.0 || u > most_x || v > most_y {
                continue;
            }
            let (u0, v0) = (u.floor() as usize, v.floor() as usize);
            let (u1, v1) = ((u0 + 1).min(last_x), (v0 + 1).min(last_y));
            let (du, dv) = (u - u0 as f32, v - v0 as f32);
            let (eu, ev) = (1.0 - du, 1.0 - dv);
            let a = [at(0, u0, v0), at(1, u0, v0), at(2, u0, v0)];
            let b = [at(0, u1, v0), at(1, u1, v0), at(2, u1, v0)];
            let c = [at(0, u0, v1), at(1, u0, v1), at(2, u0, v1)];
            let d = [at(0, u1, v1), at(1, u1, v1), at(2, u1, v1)];
            line[column * 3..column * 3 + 3].copy_from_slice(&[
                (a[0] * eu * ev + b[0] * du * ev + c[0] * eu * dv + d[0] * du * dv) / 255.0,
                (a[1] * eu * ev + b[1] * du * ev + c[1] * eu * dv + d[1] * du * dv) / 255.0,
                (a[2] * eu * ev + b[2] * du * ev + c[2] * eu * dv + d[2] * du * dv) / 255.0,
            ]);
        }
    }
    Some(out)
}

/// The inner lips' gap over the face's height, from the model's landmarks:
/// 0 shut, about 0.1 wide open. `None` if the landmarks are not all there
/// or the face has no height.
pub fn mouth_open(landmarks: &[f32]) -> Option<f32> {
    if landmarks.len() != LANDMARKS * 3 {
        return None;
    }
    let point = |at: usize| (landmarks[at * 3], landmarks[at * 3 + 1]);
    let apart = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0).hypot(b.1 - a.1);
    let tall = apart(point(BROW), point(CHIN));
    let gap = apart(point(UPPER_LIP), point(LOWER_LIP));
    (tall.is_finite() && gap.is_finite() && tall > 1e-3).then(|| gap / tall)
}

/// With this `on` and `--full-look`, the mouths are cut from the frame at its
/// own size ([`crop_full`]), so a seated face's eyes are counted in those
/// pixels (#1711). Off in the product: a silent person at the desk read
/// `yes` on those crops on lamp-52e6, and a false `yes` names a silent known
/// person as a line's speaker (#3764, docs/eyes.md).
pub const FULL_LOOK_ENVIRONMENT: &str = "PAI_EYES_MOUTH_FULL_LOOK";

/// Mesh the first face among those tied for the greatest height.
pub fn largest_face(heights: &[f32]) -> Option<usize> {
    heights
        .iter()
        .enumerate()
        .min_by(|a, b| b.1.total_cmp(a.1))
        .map(|(index, _)| index)
}

/// The face a look meshes for its mouth ([`largest_face`]), or none from a
/// lifted look (`dark::Looked::Lifted`). A lifted look's faces were found in
/// the dark picture lifted, but the mouth's crop is cut from the look's plain
/// picture ([`crop_of`]), near black there: its points would say what the
/// dark does, and `opens` drives `speaking` on `humans/faces/tracked` and the
/// face the voice turns to. So a lifted look's faces get no mouth read, as a
/// face too small to mesh gets none (`opens` stays `None`), and no
/// Blendshape V2 points either.
pub fn face_to_mesh(heights: &[f32], lifted: bool) -> Option<usize> {
    if lifted {
        return None;
    }
    largest_face(heights)
}

/// A voice line is heard until [`AFTER_LINE_US`] past its end. A line
/// whose end never comes is let go [`LINE_MOST_US`] after its last words.
/// With `PAI_EYES_SPEAKING_HEARD` the speaking read asks [`Heard::speech`],
/// which is stricter: a line still coming is heard only
/// [`SPEECH_AFTER_PIECE_US`] past its last piece, and the voice restarting or
/// its topic going silent clears it. A late piece of a line already finished
/// is heard as any piece ([`Heard::words`]): its number cannot tell it from
/// the next line's.
#[derive(Debug, Default)]
pub struct Heard {
    until_us: Option<u64>,
    speech_until_us: Option<u64>,
    /// The voice's own line by its speech marks ([`Heard::span`]): its
    /// request, when its first speech mark came, and its last.
    span: Option<(u64, u64, u64)>,
    /// The eyes' own span's start at the last look's frame
    /// (`PAI_EYES_SPEECH_OWN`, [`Heard::own_span`]), kept apart from the
    /// voice's line: [`Heard::span`] is the union of the two.
    own_began: Option<u64>,
    /// The requests whose line has finished, the last few, each with when it
    /// finished: a speech mark made at or before its request's finish is not
    /// a new line ([`Heard::activity`]).
    finished: std::collections::VecDeque<(u64, u64)>,
}

/// How long the audio and video reader keeps a finished line active.
pub const AFTER_LINE_US: u64 = crate::speaking::WINDOW_US;
/// A line still coming, with no word for this long, is taken as over.
pub const LINE_MOST_US: u64 = 15_000_000;
/// For the speaking read (`PAI_EYES_SPEAKING_HEARD`): a line still coming
/// is heard this long after its last piece. Speech-to-text sends a piece at
/// least every second or so while words come (the 2 to 4 Dec voice
/// journals), so a line whose end was lost stops counting within 3 s,
/// not 15.
pub const SPEECH_AFTER_PIECE_US: u64 = 3_000_000;
/// The finished requests kept to tell a late speech mark from a new line.
const FINISHED_KEPT: usize = 16;
/// `on` exactly (development, the live attention check; #9157): the voice's
/// own detector, `voice/activity`, opens the line too. The product voice says
/// a line on `voice/heard` only once it is finished, so without it the
/// speaking read's gate opens after the words, not while they come.
pub const HEARD_ACTIVITY_ENVIRONMENT: &str = "PAI_EYES_HEARD_ACTIVITY";
/// [`Heard::span`]: a line stays open this long past its last speech mark, so
/// the voice's marks (about every 80 ms while it hears speech) and a short
/// breath keep it; a longer pause closes it until the line's next speech.
pub const SPAN_HOLD_US: u64 = 500_000;

impl Heard {
    /// Words heard: still coming, or the whole of a line; `request` is the
    /// voice's request id, if the piece carries one.
    ///
    /// The voice numbers a piece by the turn whose input began last, so a
    /// line's late pieces and its finish, written after the next line's
    /// input began, carry that next line's number (voice `bus_out.rs`,
    /// `BusOut::heard`): no number tells a late piece of a finished line
    /// from the next line's own. So every piece is heard, never dropped by
    /// its number, and the next line is never swallowed (#9796's HOLD
    /// P2-1): a late piece keeps the speaking read's line only
    /// [`SPEECH_AFTER_PIECE_US`] (the ASD gate, as any piece,
    /// [`LINE_MOST_US`]). The product voice says a line on `voice/heard` only
    /// once it is finished, so it sends no piece to come late.
    pub fn words(&mut self, finished: bool, request: Option<u64>, now_us: u64) {
        if finished && let Some(request) = request {
            if self.finished.len() == FINISHED_KEPT {
                self.finished.pop_front();
            }
            self.finished.push_back((request, now_us));
        }
        let (asd, speech) = if finished {
            (AFTER_LINE_US, AFTER_LINE_US)
        } else {
            (LINE_MOST_US, SPEECH_AFTER_PIECE_US)
        };
        self.until_us = Some(now_us + asd);
        self.speech_until_us = Some(now_us + speech);
    }

    /// The voice's own detector (`voice/activity`, [`HEARD_ACTIVITY_ENVIRONMENT`]):
    /// a `speaking` mark opens the line, for the speaking read and the ASD
    /// gate alike, until [`SPEECH_AFTER_PIECE_US`] past the last mark (never
    /// shortening a longer tail already given), or [`AFTER_LINE_US`] past its
    /// finish on `voice/heard`. A pause mark changes nothing, nor does a mark
    /// made at or before its request's finish (one read late); a mark after
    /// it counts, since the voice can give a late transcript the next turn's
    /// number.
    pub fn activity(&mut self, speaking: bool, request: u64, now_us: u64) {
        if !speaking
            || self
                .finished
                .iter()
                .any(|(done, at)| *done == request && now_us <= *at)
        {
            return;
        }
        let until = now_us + SPEECH_AFTER_PIECE_US;
        self.until_us = Some(self.until_us.map_or(until, |held| held.max(until)));
        self.speech_until_us = Some(self.speech_until_us.map_or(until, |held| held.max(until)));
        // The line by its speech marks: a new request is a new line; the same
        // one's speech after a pause goes on the same line.
        self.span = match self.span {
            Some((held, began, _)) if held == request => Some((request, began, now_us)),
            _ => Some((request, now_us, now_us)),
        };
    }

    /// `PAI_EYES_SPEAKING_SPAN`'s line, when it began, while it is open:
    /// the union of the voice's own line by its speech marks (from its
    /// request's first speech mark until [`SPAN_HOLD_US`] past its last; the
    /// live form of the climb's HEARD_SPAN, lamp-vision-evals
    /// `data/attention-climb-20261208/`) and, with `PAI_EYES_SPEECH_OWN`, the
    /// eyes' own span at the last look ([`Heard::own_span`]). Its start, where
    /// the Light-ASD veto's mean begins, is the earlier of the two that hold
    /// now: the own-VAD re-score's union (lamp-vision-evals
    /// `data/attention-own-vad-20261209/scripts/joint_veto.py`'s
    /// `union_looks`, 87.3 / 8.0 / 6.6% on 9 Dec's quiet run with the
    /// long-span veto: 193 of 221, 26 of 324 and 12 of 183). With the voice's
    /// parts held to their last mark as the lamp holds them (lamp-vision-evals
    /// `data/attention-live-20261209/scripts/mirror_union.py`) the silent
    /// false is 24 of 324 (7.4%); counted in
    /// `docs/verification/attention-20261208-10/span/`.
    pub fn span(&self, now_us: u64) -> Option<u64> {
        let voice = self
            .span
            .filter(|(_, _, last)| now_us <= last + SPAN_HOLD_US)
            .map(|(_, began, _)| began);
        match (voice, self.own_began) {
            (Some(voice), Some(own)) => Some(voice.min(own)),
            (voice, own) => voice.or(own),
        }
    }

    /// The voice restarted or its topic has no source: no line is heard, and
    /// the finished requests go too (a restarted voice counts from 0 again).
    pub fn clear(&mut self) {
        self.until_us = None;
        self.speech_until_us = None;
        self.span = None;
        self.own_began = None;
        self.finished.clear();
    }

    /// Whether a voice line is active for the audio and video reader.
    pub fn hears(&self, now_us: u64) -> bool {
        self.until_us.is_some_and(|until| now_us <= until)
    }

    /// Whether a line is heard now, for the speaking read
    /// (`PAI_EYES_SPEAKING_HEARD`).
    pub fn speech(&self, now_us: u64) -> bool {
        self.speech_until_us.is_some_and(|until| now_us <= until)
    }

    /// With `PAI_EYES_SPEECH_OWN` (`own_speech::feed_heard`), at each look:
    /// the eyes' own spans say whether a line is heard at it. Heard, the
    /// speaking read has a line now and the ASD gate stays open [`AFTER_LINE_US`] more,
    /// as after a finished line; not heard, the speaking read has none.
    pub fn own_line(&mut self, heard: bool, now_us: u64) {
        if heard {
            self.until_us = Some(now_us + AFTER_LINE_US);
            self.speech_until_us = Some(now_us);
        } else {
            self.speech_until_us = None;
        }
    }

    /// With `PAI_EYES_SPEECH_OWN`, at each look: the start of the eyes' own
    /// span at its frame, if one covers it (none, none from this source).
    /// [`Heard::span`] joins it with the voice's line; neither overwrites the
    /// other.
    pub fn own_span(&mut self, began: Option<u64>) {
        self.own_began = began;
    }
}

pub struct Mesh {
    plan: Arc<TypedRunnableModel>,
}

impl Mesh {
    /// Under tract. Verifies the exact pinned bytes before the ONNX parser
    /// sees them.
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = read_pinned(path)?;
        let plan = tract_onnx::onnx()
            .model_for_read(&mut bytes.as_slice())?
            .with_input_fact(0, f32::fact([1, SIDE, SIDE, 3]).into())?
            .into_optimized()?
            .into_runnable()?;
        Ok(Self { plan })
    }

    /// How open this face's mouth is in this picture.
    pub fn mouth_open(&mut self, picture: &Picture, face: &Face) -> Result<Option<f32>> {
        Ok(self
            .landmarks(picture, face)?
            .and_then(|landmarks| mouth_open(&landmarks)))
    }

    /// This face's 478 landmarks, x, y and z each, in the crop's pixels
    /// (0 to [`SIDE`], the eyes level). `None` for a face with no crop.
    pub fn landmarks(&mut self, picture: &Picture, face: &Face) -> Result<Option<Vec<f32>>> {
        match crop(picture, face) {
            Some(input) => self.landmarks_of(input).map(Some),
            None => Ok(None),
        }
    }

    /// The landmarks for one [`crop`], so the crop can be cut on the look
    /// and the mesh run elsewhere (the seems worker, [`crate::latest`]).
    pub fn landmarks_of(&mut self, input: Vec<f32>) -> Result<Vec<f32>> {
        let input = Tensor::from_shape(&[1, SIDE, SIDE, 3], &input)?;
        let outputs = self.plan.run(tvec!(input.into()))?;
        // The largest output is the landmarks; the others are scores.
        Ok(outputs
            .iter()
            .max_by_key(|output| output.len())
            .ok_or("the model gave no output")?
            .to_plain_array_view::<f32>()?
            .iter()
            .copied()
            .collect::<Vec<f32>>())
    }
}

/// The model's exact bytes, checked by size and SHA-256 before any parser
/// sees them.
fn read_pinned(path: &Path) -> Result<Vec<u8>> {
    let file = File::open(path)?;
    if file.metadata()?.len() != MODEL_BYTES {
        return Err(format!("{} has an unexpected size", path.display()).into());
    }
    let mut bytes = Vec::with_capacity(MODEL_BYTES as usize);
    file.take(MODEL_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != MODEL_BYTES {
        return Err(format!("{} changed while it was read", path.display()).into());
    }
    let digest = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if digest != MODEL_SHA256 {
        return Err(format!("{} does not match the pinned SHA256", path.display()).into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod crop_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn face(x: f32, y: f32, side: f32, eyes: [(f32, f32); 2]) -> Face {
        Face {
            score: 0.9,
            x,
            y,
            width: side,
            height: side,
            marks: [eyes[0], eyes[1], (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)],
        }
    }

    #[test]
    fn a_lifted_looks_faces_get_no_mouth_mesh() {
        // A lifted look's crop would be the plain picture's, near black.
        assert_eq!(face_to_mesh(&[40.0, 90.0], true), None);
        // The same faces on a plain look: the largest is meshed.
        assert_eq!(face_to_mesh(&[40.0, 90.0], false), Some(1));
        assert_eq!(face_to_mesh(&[], false), None);
    }

    #[test]
    fn only_the_largest_face_is_meshed_with_the_first_winning_a_tie() {
        assert_eq!(largest_face(&[40.0, 90.0, 60.0, 20.0]), Some(1));
        assert_eq!(largest_face(&[90.0, 90.0]), Some(0));
        assert_eq!(largest_face(&[]), None);
    }

    /// A black 320 by 240 frame with one red pixel and one blue one.
    fn picture(red: (usize, usize), blue: (usize, usize)) -> Picture {
        let mut rgb = vec![0u8; 320 * 240 * 3];
        rgb[(red.1 * 320 + red.0) * 3] = 255;
        rgb[(blue.1 * 320 + blue.0) * 3 + 2] = 255;
        Picture::from_rgb(&rgb, 320, 240).unwrap()
    }

    /// Where in the crop a channel is brightest.
    fn brightest(crop: &[f32], channel: usize) -> (usize, usize) {
        let at = (0..SIDE * SIDE)
            .max_by(|a, b| crop[a * 3 + channel].total_cmp(&crop[b * 3 + channel]))
            .unwrap();
        (at % SIDE, at / SIDE)
    }

    #[test]
    fn a_level_face_is_cropped_with_its_margin_in_rgb() {
        // A 64-pixel box at (128, 88): the crop is 96 pixels of the frame,
        // centred at (160, 120), so the frame's pixel (160, 120) lands in
        // the middle and (120, 120), 40 to the left, about 107 crop
        // pixels left of it.
        let face = face(128.0, 88.0, 64.0, [(144.0, 110.0), (176.0, 110.0)]);
        let crop = crop(&picture((160, 120), (120, 120)), &face).unwrap();
        assert_eq!(crop.len(), SIDE * SIDE * 3);
        let (x, y) = brightest(&crop, 0);
        assert!(
            x.abs_diff(128) <= 2 && y.abs_diff(128) <= 2,
            "red at {x}, {y}"
        );
        let (x, y) = brightest(&crop, 2);
        assert!(
            x.abs_diff(128 - 107) <= 2 && y.abs_diff(128) <= 2,
            "blue at {x}, {y}"
        );
        assert!(crop.iter().all(|value| (0.0..=1.0).contains(value)));
    }

    #[test]
    fn a_tilted_face_is_turned_so_its_eyes_are_level() {
        // The eye line tipped 90 degrees (the right eye straight below the
        // left): a pixel 40 below the middle in the frame lies 40 to the
        // right of it along the eye line, so it lands right of the crop's
        // middle, on its row.
        let face = face(128.0, 88.0, 64.0, [(160.0, 100.0), (160.0, 140.0)]);
        let crop = crop(&picture((160, 160), (0, 0)), &face).unwrap();
        let (x, y) = brightest(&crop, 0);
        assert!(
            x.abs_diff(128 + 107) <= 2 && y.abs_diff(128) <= 2,
            "red at {x}, {y}"
        );
    }

    /// The same face cut from a 1280 by 960 frame, by the box the detector
    /// found in its 320 by 240 picture scaled back, covers the same part of
    /// it: a red mark at the face's middle and a blue one 40 picture pixels
    /// to its left land where the picture's own crop puts them.
    #[test]
    fn a_crop_from_the_full_frame_covers_the_face_the_picture_shows() {
        let (width, height) = (1_280, 960);
        let mut rgb = vec![0u8; width * height * 3];
        // Four by four frame pixels each: one picture pixel.
        for (x0, y0, colour) in [(640, 480, 0), (480, 480, 2)] {
            for y in y0..y0 + 4 {
                for x in x0..x0 + 4 {
                    rgb[(y * width + x) * 3 + colour] = 255;
                }
            }
        }
        let picture = Picture::from_rgb(&rgb, width, height).unwrap();
        assert_eq!(picture.filled, (320, 240));
        let frame = Frame {
            rgb,
            width,
            height,
            scale: 0.25,
        };
        let face = face(128.0, 88.0, 64.0, [(144.0, 110.0), (176.0, 110.0)]);
        let small = crop(&picture, &face).unwrap();
        let full = crop_of(&picture, Some(&frame), &face).unwrap();
        assert_eq!(crop_of(&picture, None, &face), Some(small.clone()));
        for (channel, expected) in [(0, (128, 128)), (2, (128 - 107, 128))] {
            let (a, b) = (brightest(&small, channel), brightest(&full, channel));
            for (x, y) in [a, b] {
                assert!(
                    x.abs_diff(expected.0) <= 3 && y.abs_diff(expected.1) <= 3,
                    "channel {channel}: picture {a:?}, frame {b:?}"
                );
            }
        }
        // A frame whose bytes are not its size gives none.
        let broken = Frame {
            rgb: vec![0; 10],
            width,
            height,
            scale: 0.25,
        };
        assert!(crop_full(&broken, &face).is_none());
    }

    #[test]
    fn eyes_on_one_point_give_no_crop() {
        let face = face(128.0, 88.0, 64.0, [(150.0, 110.0), (150.0, 110.0)]);
        assert!(crop(&picture((0, 0), (0, 0)), &face).is_none());
    }

    #[test]
    fn the_mouth_is_the_inner_lips_gap_over_the_face_height() {
        let mut landmarks = vec![0.0f32; LANDMARKS * 3];
        let mut put = |at: usize, x: f32, y: f32| {
            landmarks[at * 3] = x;
            landmarks[at * 3 + 1] = y;
        };
        put(BROW, 128.0, 40.0);
        put(CHIN, 128.0, 240.0);
        put(UPPER_LIP, 128.0, 180.0);
        put(LOWER_LIP, 128.0, 190.0);
        assert_eq!(mouth_open(&landmarks), Some(0.05));
        assert_eq!(mouth_open(&landmarks[..30]), None);
        assert_eq!(mouth_open(&vec![0.0; LANDMARKS * 3]), None);
    }

    #[test]
    fn asd_hears_the_first_words_until_two_seconds_after_the_line_ends() {
        let mut heard = Heard::default();
        assert!(!heard.hears(0));
        heard.words(false, Some(1), 1_000_000);
        assert!(heard.hears(1_000_000) && heard.hears(9_000_000));
        heard.words(true, Some(1), 10_000_000);
        assert!(heard.hears(10_000_000 + AFTER_LINE_US));
        assert!(!heard.hears(10_000_001 + AFTER_LINE_US));
        // Words that never finish are let go after fifteen seconds.
        heard.words(false, Some(2), 20_000_000);
        assert!(heard.hears(20_000_000 + LINE_MOST_US));
        assert!(!heard.hears(20_000_001 + LINE_MOST_US));
    }

    #[test]
    fn for_the_speaking_read_a_line_whose_end_is_lost_stops_within_three_seconds() {
        let mut heard = Heard::default();
        heard.words(false, Some(1), 1_000_000);
        assert!(heard.speech(1_000_000 + SPEECH_AFTER_PIECE_US));
        assert!(!heard.speech(1_000_001 + SPEECH_AFTER_PIECE_US));
        // The ASD gate keeps its fifteen seconds.
        assert!(heard.hears(1_000_000 + LINE_MOST_US));
        // Each piece renews it; the finished piece gives the window's tail.
        heard.words(false, Some(1), 3_000_000);
        assert!(heard.speech(3_000_000 + SPEECH_AFTER_PIECE_US));
        heard.words(true, Some(1), 4_000_000);
        assert!(heard.speech(4_000_000 + AFTER_LINE_US));
        assert!(!heard.speech(4_000_001 + AFTER_LINE_US));
    }

    /// A late piece of a finished line cannot be told from the next line's
    /// own (the same number): it is heard as any piece, the speaking read's
    /// line for [`SPEECH_AFTER_PIECE_US`] at most.
    #[test]
    fn a_late_piece_of_a_finished_line_is_heard_three_seconds_at_most() {
        let mut heard = Heard::default();
        heard.words(false, Some(7), 500_000);
        heard.words(true, Some(7), 1_000_000);
        assert!(!heard.speech(5_000_000));
        heard.words(false, Some(7), 5_000_000);
        assert!(heard.speech(5_000_000 + SPEECH_AFTER_PIECE_US));
        assert!(!heard.speech(5_000_001 + SPEECH_AFTER_PIECE_US));
        assert!(heard.hears(5_000_000 + LINE_MOST_US));
        // A new request is a new line.
        heard.words(false, Some(8), 9_000_000);
        assert!(heard.speech(9_000_000));
    }

    /// #9796's HOLD P2-1: the voice gives line 8's finish, written after
    /// line 9's input began, line 9's number. That finish must not close
    /// request 9: line 9's own pieces are a line heard, and its own finish
    /// then closes it.
    #[test]
    fn a_late_finish_numbered_as_the_next_line_never_swallows_that_line() {
        let mut heard = Heard::default();
        heard.words(false, Some(8), 1_000_000);
        // Line 8's finish, numbered 9.
        heard.words(true, Some(9), 4_000_000);
        // Line 9's own words, a moment later and after the finish's tail.
        let next = 4_000_001 + AFTER_LINE_US;
        assert!(!heard.speech(next));
        heard.words(false, Some(9), next);
        assert!(heard.speech(next) && heard.hears(next));
        heard.words(false, Some(9), next + 1_000_000);
        assert!(heard.speech(next + 1_000_000 + SPEECH_AFTER_PIECE_US));
        // Its own finish gives the window's tail.
        heard.words(true, Some(9), next + 2_000_000);
        assert!(heard.speech(next + 2_000_000 + AFTER_LINE_US));
        assert!(!heard.speech(next + 2_000_001 + AFTER_LINE_US));
        // The reviewer's case: a finish, then a piece of the same number a
        // moment later, is heard.
        let mut heard = Heard::default();
        heard.words(true, Some(9), 1_000_000);
        heard.words(false, Some(9), 1_100_000);
        assert!(heard.speech(1_100_000 + SPEECH_AFTER_PIECE_US));
    }

    /// The combined review's case: line 8's piece, then a late piece of
    /// line 8 numbered 9 (line 9's input began), then line 8's finish, also
    /// numbered 9. Line 9's own piece after them is heard, never swallowed.
    #[test]
    fn a_late_piece_and_finish_numbered_as_the_next_line_never_swallow_it() {
        let mut heard = Heard::default();
        heard.words(false, Some(8), 1_000_000);
        heard.words(false, Some(9), 2_000_000);
        heard.words(true, Some(9), 3_000_000);
        // Line 9's own piece, after the finish's tail.
        let next = 3_000_001 + AFTER_LINE_US;
        assert!(!heard.speech(next));
        heard.words(false, Some(9), next);
        assert!(heard.speech(next) && heard.hears(next));
        assert!(heard.speech(next + SPEECH_AFTER_PIECE_US));
        // Its own finish gives the window's tail.
        heard.words(true, Some(9), next + 1_000_000);
        assert!(heard.speech(next + 1_000_000 + AFTER_LINE_US));
    }

    #[test]
    fn the_voices_own_detector_opens_the_line_while_the_words_come() {
        let mut heard = Heard::default();
        // A pause mark before any speech opens nothing.
        heard.activity(false, 3, 1_000_000);
        assert!(!heard.speech(1_000_000));
        // Speech opens it at once, and each speech mark renews it.
        heard.activity(true, 3, 2_000_000);
        assert!(heard.speech(2_000_000));
        heard.activity(true, 3, 4_000_000);
        heard.activity(false, 3, 4_500_000);
        assert!(heard.speech(4_000_000 + SPEECH_AFTER_PIECE_US));
        assert!(!heard.speech(4_000_001 + SPEECH_AFTER_PIECE_US));
        // The line's finish on voice/heard gives the window's tail, and a
        // speech mark made before the finish but read after it changes nothing.
        heard.words(true, Some(3), 5_000_000);
        assert!(heard.speech(5_000_000 + AFTER_LINE_US));
        heard.activity(true, 3, 4_900_000);
        assert!(!heard.speech(5_000_001 + AFTER_LINE_US));
        // The ASD gate, too, ends a speech mark's tail at 3 s, not 15.
        assert!(!heard.hears(5_000_001 + AFTER_LINE_US));
        // The next request is a new line, and a mark after a finish counts.
        heard.activity(true, 4, 9_000_000);
        assert!(heard.speech(9_000_000));
        heard.activity(true, 3, 20_000_000);
        assert!(heard.speech(20_000_000));
        // A voice that restarted counts from 0 again: its old finishes go.
        heard.words(true, Some(5), 30_000_000);
        heard.clear();
        heard.words(false, Some(5), 31_000_000);
        assert!(heard.speech(31_000_000));
    }

    #[test]
    fn the_span_runs_from_a_lines_first_speech_mark_to_just_past_its_last() {
        let mut heard = Heard::default();
        assert_eq!(heard.span(0), None);
        // Speech marks of request 7 from 1 s to 3 s.
        for at in (1_000_000..=3_000_000).step_by(80_000) {
            heard.activity(true, 7, at);
        }
        let last = 1_000_000 + 25 * 80_000;
        assert_eq!(heard.span(2_000_000), Some(1_000_000));
        assert_eq!(heard.span(last + SPAN_HOLD_US), Some(1_000_000));
        // A pause longer than the hold closes it; the same line's next speech
        // opens it again from the line's own start.
        assert_eq!(heard.span(last + SPAN_HOLD_US + 1), None);
        heard.activity(false, 7, last + 400_000);
        assert_eq!(heard.span(last + SPAN_HOLD_US + 1), None);
        heard.activity(true, 7, 5_000_000);
        assert_eq!(heard.span(5_000_000), Some(1_000_000));
        // A new request is a new line.
        heard.activity(true, 8, 9_000_000);
        assert_eq!(heard.span(9_000_000), Some(9_000_000));
        // A mark made before its request's finish opens nothing.
        heard.words(true, Some(9), 12_000_000);
        heard.activity(true, 9, 11_900_000);
        assert_eq!(heard.span(12_000_000), None);
        heard.clear();
        assert_eq!(heard.span(9_000_000), None);
    }

    /// SPAN's line is the union of the eyes' own spans and the voice's line
    /// (the own-VAD re-score's `union_looks`, lamp-vision-evals
    /// `attention-own-vad-20261209/scripts/joint_veto.py`): a look the
    /// voice's line holds is in it with no own span at its frame.
    #[test]
    fn a_look_only_the_voices_line_holds_is_in_the_span() {
        let mut heard = Heard::default();
        heard.activity(true, 7, 1_000_000);
        heard.own_span(None);
        assert_eq!(heard.span(1_200_000), Some(1_000_000));
    }

    /// The line's start, where the veto's mean begins, is the earlier of the
    /// two sources': the own span's start or the voice line's first mark.
    #[test]
    fn the_spans_start_is_the_earlier_of_the_two_sources() {
        let mut heard = Heard::default();
        heard.activity(true, 7, 1_000_000);
        heard.own_span(Some(800_000));
        assert_eq!(heard.span(1_100_000), Some(800_000));
        let mut heard = Heard::default();
        heard.activity(true, 8, 500_000);
        heard.activity(true, 8, 900_000);
        heard.own_span(Some(800_000));
        assert_eq!(heard.span(1_000_000), Some(500_000));
    }

    /// Both on (PAI_EYES_HEARD_ACTIVITY and PAI_EYES_SPEECH_OWN), neither
    /// overwrites the other: each ends only by its own rule.
    #[test]
    fn both_sources_on_do_not_clobber_each_other() {
        let mut heard = Heard::default();
        heard.own_span(Some(2_000_000));
        // A new request's first mark: the own span's earlier start stands.
        heard.activity(true, 9, 2_500_000);
        assert_eq!(heard.span(2_500_000), Some(2_000_000));
        // The own span ends at the next look: the voice's line goes on from
        // its first mark.
        heard.own_span(None);
        assert_eq!(heard.span(2_600_000), Some(2_500_000));
        // The voice's line closes past its hold; a new own span holds alone.
        heard.own_span(Some(3_200_000));
        assert_eq!(heard.span(3_300_000), Some(3_200_000));
        // And the voice's next mark of the same request starts no new line.
        heard.activity(true, 9, 3_400_000);
        assert_eq!(heard.span(3_400_000), Some(2_500_000));
    }

    #[test]
    fn the_eyes_own_span_is_the_span_at_each_look() {
        let mut heard = Heard::default();
        heard.own_span(Some(1_000_000));
        assert_eq!(heard.span(2_000_000), Some(1_000_000));
        heard.own_span(None);
        assert_eq!(heard.span(2_300_000), None);
    }

    #[test]
    fn the_voice_restarting_or_going_silent_clears_the_line() {
        let mut heard = Heard::default();
        heard.words(false, Some(1), 1_000_000);
        heard.clear();
        assert!(!heard.speech(1_000_000) && !heard.hears(1_000_000));
    }

    #[test]
    fn a_file_that_is_not_the_pinned_model_is_refused() {
        let path =
            std::env::temp_dir().join(format!("lamp-eyes-not-a-mesh-{}", std::process::id()));
        std::fs::write(&path, b"not a model").unwrap();
        let refused = Mesh::load(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(refused.is_err());
        assert!(Mesh::load(Path::new("/nonexistent/face_mesh_v2.onnx")).is_err());
    }

    /// With the model made by `models/training/mouth/make.sh` in
    /// `os/.cache/mouth/`: it loads, and a crop of a black frame gives
    /// a number or nothing, never an error.
    #[test]
    #[ignore = "needs face_mesh_v2.onnx from models/training/mouth/make.sh"]
    fn the_pinned_model_loads_and_reads_a_crop() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.cache/mouth")
            .join(MODEL_FILE);
        let mut mesh = Mesh::load(&path).unwrap();
        let face = face(128.0, 88.0, 64.0, [(144.0, 110.0), (176.0, 110.0)]);
        mesh.mouth_open(&picture((0, 0), (0, 0)), &face).unwrap();
    }
}
