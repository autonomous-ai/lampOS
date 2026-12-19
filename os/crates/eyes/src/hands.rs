//! Hands in view, on the NPU: MediaPipe's palm detector (192 square) and
//! hand landmarks (224 square), OpenCV Zoo's 2023feb conversions made int16
//! for the A733's NPU and run by pai-npu's `palm` and `hand` ops on the
//! faces socket (`docs/npu.md`, "`palm` and `hand`"). This module holds what
//! the eyes do around those two runs, on the CPU: the palm detector's input
//! cut from the look's own decoded frame, its outputs decoded into palms
//! (anchors, scores, the overlap rule), the hand's crop turned upright from
//! the palm, its 21 landmarks mapped back onto the frame, and the hand's
//! pose: a thumbs-up or an index up by a small net on the landmarks
//! ([`pose_net`]), an open palm by the fingers' rules (`gestures` judges
//! the gestures from it).
//!
//! The math follows OpenCV Zoo's `mp_palmdet.py` and `mp_handpose.py`
//! (Apache-2.0), as `lamp-vision-evals/tools/gestures/hands.py` runs them for
//! the offline measure; the one change is the sampling: each pixel of an
//! input is the mean of a small grid of the frame's under it (up to 4 by 4),
//! not one bilinear sample, since a 1280 by 960 frame is shrunk up to seven
//! times into 192 and one sample a pixel would alias.
//!
//! Nothing here keeps or writes a picture: the inputs are built in memory
//! for one ask and dropped with it.

/// The palm detector's input side, and its bytes (red, green, blue
/// interleaved, 0 to 255).
pub const PALM_SIDE: usize = 192;
pub const PALM_BYTES: usize = 3 * PALM_SIDE * PALM_SIDE;
/// The hand landmarks' input side and bytes.
pub const HAND_SIDE: usize = 224;
pub const HAND_BYTES: usize = 3 * HAND_SIDE * HAND_SIDE;
/// The palm detector's anchors: 24 by 24 cells with 2 each (stride 8), then
/// 12 by 12 with 6 each (stride 16).
pub const ANCHORS: usize = 2016;
/// Each anchor's numbers: the box's centre and size, then 7 points.
pub const PALM_NUMBERS: usize = 18;
/// A palm is one the detector is at least this sure of (MediaPipe's).
pub const PALM_LEAST_SCORE: f32 = 0.5;
/// Two palms overlapping more than this are one (OpenCV Zoo's 0.3, here as
/// a true intersection over union of the boxes; OpenCV Zoo's `NMSBoxes`
/// reads its corner boxes as sizes and drops a little more).
pub const PALM_OVERLAP: f32 = 0.3;
/// At most this many palms a look get landmarks: two hands.
pub const MOST_HANDS: usize = 2;
/// A hand the landmarks model is at least this sure is there.
pub const LEAST_PRESENCE: f32 = 0.5;
/// The most frame pixels averaged into one input pixel, each way.
const MOST_SAMPLES: usize = 4;

/// The look's decoded frame at its own size: red, green and blue bytes, row
/// by row (`picture::Frame`).
#[derive(Clone, Copy, Debug)]
pub struct Rgb<'a> {
    pub rgb: &'a [u8],
    pub width: usize,
    pub height: usize,
}

impl Rgb<'_> {
    fn ok(&self) -> bool {
        self.width > 0 && self.height > 0 && self.rgb.len() == self.width * self.height * 3
    }
}

/// A square of the frame, in its pixels: its top left and side. Parts past
/// the frame are black, as the detector's letterbox is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Square {
    pub x: f32,
    pub y: f32,
    pub side: f32,
}

impl Square {
    /// The whole frame, centred in a square on black (the detector's own
    /// letterbox).
    pub fn whole(width: usize, height: usize) -> Self {
        let side = width.max(height) as f32;
        Self {
            x: (width as f32 - side) / 2.0,
            y: (height as f32 - side) / 2.0,
            side,
        }
    }

    /// Where a person's hands are when they gesture at the lamp, from their
    /// face's box in the frame's pixels (`x`, `y` its top left): a square
    /// 5.5 face widths across, centred half a face width below the face's
    /// centre, so it reaches above the head (a raised hand) and down to the
    /// chest. HaGRID's test stills: thumbs-up seen 87% with it beside the
    /// whole picture, 76% without, as a small hand is three to five times
    /// larger in it. `None` when it would be most of the frame anyway.
    pub fn around_face(face: (f32, f32, f32, f32), width: usize, height: usize) -> Option<Self> {
        let (x, y, w, h) = face;
        if !(w > 0.0 && h > 0.0 && x.is_finite() && y.is_finite()) {
            return None;
        }
        let side = 5.5 * w;
        let most = width.max(height) as f32;
        if side >= 0.9 * most {
            return None;
        }
        let (cx, cy) = (x + w / 2.0, y + h / 2.0 + 0.5 * w);
        Some(Self {
            x: cx - side / 2.0,
            y: cy - side / 2.0,
            side,
        })
    }

    /// Whether a point of the frame is in it.
    pub fn holds(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.side && y >= self.y && y <= self.y + self.side
    }
}

/// The mean of the frame's pixels under one input pixel, whose centre is at
/// `(x, y)` in the frame and which is `step` frame pixels across: a grid of
/// up to [`MOST_SAMPLES`] each way, each sample the nearest pixel; black
/// past the frame.
fn sample(frame: &Rgb, x: f32, y: f32, step: f32, out: &mut [u8]) {
    let n = (step.ceil() as usize).clamp(1, MOST_SAMPLES);
    let mut sum = [0u32; 3];
    let mut count = 0u32;
    for j in 0..n {
        let sy = y + step * ((j as f32 + 0.5) / n as f32 - 0.5);
        for i in 0..n {
            let sx = x + step * ((i as f32 + 0.5) / n as f32 - 0.5);
            count += 1;
            if sx < 0.0 || sy < 0.0 {
                continue;
            }
            let (px, py) = (sx as usize, sy as usize);
            if px >= frame.width || py >= frame.height {
                continue;
            }
            let at = (py * frame.width + px) * 3;
            for (total, value) in sum.iter_mut().zip(&frame.rgb[at..at + 3]) {
                *total += u32::from(*value);
            }
        }
    }
    for (value, total) in out.iter_mut().zip(sum) {
        *value = ((total + count / 2) / count) as u8;
    }
}

/// The palm detector's input: `square` of the frame shrunk (or grown) into
/// [`PALM_SIDE`], red, green and blue interleaved. `None` for a frame that
/// is not one.
pub fn palm_input(frame: &Rgb, square: Square) -> Option<Vec<u8>> {
    // A side not over a pixel, or not a number, is no square.
    if !frame.ok() || square.side.partial_cmp(&1.0) != Some(std::cmp::Ordering::Greater) {
        return None;
    }
    let step = square.side / PALM_SIDE as f32;
    let mut out = vec![0u8; PALM_BYTES];
    for row in 0..PALM_SIDE {
        let y = square.y + (row as f32 + 0.5) * step;
        for column in 0..PALM_SIDE {
            let x = square.x + (column as f32 + 0.5) * step;
            let at = (row * PALM_SIDE + column) * 3;
            sample(frame, x, y, step, &mut out[at..at + 3]);
        }
    }
    Some(out)
}

/// The detector's anchors' centres, in shares of its input, in its own
/// order (`mp_palmdet.py`'s table, made here).
pub fn anchors() -> Vec<(f32, f32)> {
    let mut out = Vec::with_capacity(ANCHORS);
    for (grid, each) in [(24usize, 2usize), (12, 6)] {
        for y in 0..grid {
            for x in 0..grid {
                for _ in 0..each {
                    out.push((
                        (x as f32 + 0.5) / grid as f32,
                        (y as f32 + 0.5) / grid as f32,
                    ));
                }
            }
        }
    }
    out
}

/// One palm found: its box (left, top, right, bottom) and seven points (the
/// wrist's two, then the finger roots: 0 the wrist, 2 the middle finger's),
/// in the frame's pixels, and the detector's score.
#[derive(Clone, Debug, PartialEq)]
pub struct Palm {
    pub edges: [f32; 4],
    pub points: [(f32, f32); 7],
    pub score: f32,
}

impl Palm {
    pub fn centre(&self) -> (f32, f32) {
        (
            (self.edges[0] + self.edges[2]) / 2.0,
            (self.edges[1] + self.edges[3]) / 2.0,
        )
    }
}

fn overlap(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let w = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let h = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let inter = w * h;
    let union = (a[2] - a[0]) * (a[3] - a[1]) + (b[2] - b[0]) * (b[3] - b[1]) - inter;
    if union > 0.0 { inter / union } else { 0.0 }
}

/// The palms in the detector's outputs for `square`: `numbers` its
/// [`ANCHORS`] times [`PALM_NUMBERS`] regressors, `scores` one each, as
/// logits when `logits` (the network's own) or already through the sigmoid.
/// Each at least [`PALM_LEAST_SCORE`], the surest first, one of any two
/// overlapping more than [`PALM_OVERLAP`]. `Err` for outputs of another
/// size or not numbers.
pub fn decode_palms(
    numbers: &[f32],
    scores: &[f32],
    logits: bool,
    square: Square,
    anchors: &[(f32, f32)],
) -> Result<Vec<Palm>, String> {
    if numbers.len() != ANCHORS * PALM_NUMBERS || scores.len() != ANCHORS {
        return Err(format!(
            "palm outputs of {} and {} numbers, not {} and {ANCHORS}",
            numbers.len(),
            scores.len(),
            ANCHORS * PALM_NUMBERS
        ));
    }
    if anchors.len() != ANCHORS {
        return Err("anchors of another size".to_owned());
    }
    let side = PALM_SIDE as f32;
    let to_frame = |u: f32, v: f32| (square.x + u * square.side, square.y + v * square.side);
    let mut found = Vec::new();
    for (index, &raw) in scores.iter().enumerate() {
        if !raw.is_finite() {
            return Err("a palm score that is not a number".to_owned());
        }
        let score = if logits {
            1.0 / (1.0 + (-raw.clamp(-80.0, 80.0)).exp())
        } else {
            raw
        };
        if score < PALM_LEAST_SCORE {
            continue;
        }
        let d = &numbers[index * PALM_NUMBERS..(index + 1) * PALM_NUMBERS];
        if d.iter().any(|value| !value.is_finite()) {
            return Err("a palm number that is not a number".to_owned());
        }
        let (ax, ay) = anchors[index];
        let (cx, cy) = (d[0] / side + ax, d[1] / side + ay);
        let (w, h) = (d[2] / side, d[3] / side);
        if !(w > 0.0 && h > 0.0) {
            continue;
        }
        let (left, top) = to_frame(cx - w / 2.0, cy - h / 2.0);
        let (right, bottom) = to_frame(cx + w / 2.0, cy + h / 2.0);
        let mut points = [(0.0, 0.0); 7];
        for (k, point) in points.iter_mut().enumerate() {
            *point = to_frame(d[4 + 2 * k] / side + ax, d[5 + 2 * k] / side + ay);
        }
        found.push(Palm {
            edges: [left, top, right, bottom],
            points,
            score: score.clamp(0.0, 1.0),
        });
    }
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Palm> = Vec::new();
    for palm in found {
        if kept
            .iter()
            .all(|other| overlap(&other.edges, &palm.edges) <= PALM_OVERLAP)
        {
            kept.push(palm);
        }
    }
    Ok(kept)
}

/// The landmarks model's crop of one hand: a square of the frame, centred
/// at `centre` and `side` across, turned by `angle` (radians) so the hand
/// stands upright in it (the wrist below the middle finger's root).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandCrop {
    pub centre: (f32, f32),
    pub side: f32,
    /// The turn's cosine and sine, as OpenCV's `getRotationMatrix2D` takes
    /// its angle (counter-clockwise on the picture, y down).
    pub cos: f32,
    pub sin: f32,
    /// The turn's own centre, the palm box's.
    pub pivot: (f32, f32),
}

impl HandCrop {
    /// From a palm, as `mp_handpose.py` cuts it: turn the frame about the
    /// palm box's centre until the wrist (point 0) is straight below the
    /// middle finger's root (point 2); take the box around the turned seven
    /// points, move it up 0.4 of its height (the fingers), and three times
    /// its larger side across.
    pub fn of(palm: &Palm) -> Option<Self> {
        let (p1, p2) = (palm.points[0], palm.points[2]);
        let mut radians = std::f32::consts::FRAC_PI_2 - (-(p2.1 - p1.1)).atan2(p2.0 - p1.0);
        let tau = 2.0 * std::f32::consts::PI;
        radians -= tau * ((radians + std::f32::consts::PI) / tau).floor();
        let (sin, cos) = radians.sin_cos();
        let pivot = palm.centre();
        let turn = |(x, y): (f32, f32)| {
            let (dx, dy) = (x - pivot.0, y - pivot.1);
            (
                cos * dx + sin * dy + pivot.0,
                -sin * dx + cos * dy + pivot.1,
            )
        };
        let turned: Vec<(f32, f32)> = palm.points.iter().map(|&p| turn(p)).collect();
        let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in &turned {
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
        }
        let (w, h) = (right - left, bottom - top);
        if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) {
            return None;
        }
        // Moved up 0.4 of its height, then 3 times its larger side.
        let centre_turned = ((left + right) / 2.0, (top + bottom) / 2.0 - 0.4 * h);
        let side = 3.0 * w.max(h);
        // Back onto the frame: the turn undone about the same pivot.
        let (dx, dy) = (centre_turned.0 - pivot.0, centre_turned.1 - pivot.1);
        let centre = (cos * dx - sin * dy + pivot.0, sin * dx + cos * dy + pivot.1);
        Some(Self {
            centre,
            side,
            cos,
            sin,
            pivot,
        })
    }

    /// Where a point of the crop (in its own [`HAND_SIDE`] pixels) is on
    /// the frame.
    pub fn to_frame(&self, u: f32, v: f32) -> (f32, f32) {
        let scale = self.side / HAND_SIDE as f32;
        // Its place in the turned frame, then the turn undone.
        let (tx, ty) = (
            (u - HAND_SIDE as f32 / 2.0) * scale,
            (v - HAND_SIDE as f32 / 2.0) * scale,
        );
        (
            self.centre.0 + self.cos * tx - self.sin * ty,
            self.centre.1 + self.sin * tx + self.cos * ty,
        )
    }

    /// The landmarks model's input: the crop, red, green and blue
    /// interleaved.
    pub fn input(&self, frame: &Rgb) -> Option<Vec<u8>> {
        if !frame.ok() || self.side.partial_cmp(&1.0) != Some(std::cmp::Ordering::Greater) {
            return None;
        }
        let step = self.side / HAND_SIDE as f32;
        let mut out = vec![0u8; HAND_BYTES];
        let mut pixel = [0u8; 3];
        for row in 0..HAND_SIDE {
            for column in 0..HAND_SIDE {
                let (x, y) = self.to_frame(column as f32 + 0.5, row as f32 + 0.5);
                sample(frame, x, y, step, &mut pixel);
                let at = (row * HAND_SIDE + column) * 3;
                out[at..at + 3].copy_from_slice(&pixel);
            }
        }
        Some(out)
    }
}

/// One hand: its 21 points on the frame (x, y in its pixels, z its depth in
/// the same scale, relative to the wrist), how sure the model is it is a
/// hand, and the turned crop it was read from.
#[derive(Clone, Debug, PartialEq)]
pub struct Hand {
    pub points: [(f32, f32, f32); 21],
    pub presence: f32,
    pub crop: HandCrop,
}

impl Hand {
    /// The points' mean, in the frame's pixels.
    pub fn centre(&self) -> (f32, f32) {
        let (sx, sy) = self
            .points
            .iter()
            .fold((0.0, 0.0), |(sx, sy), p| (sx + p.0, sy + p.1));
        (sx / 21.0, sy / 21.0)
    }

    /// The palm's centre: the mean of the wrist and the four fingers'
    /// roots, in the frame's pixels.
    pub fn palm_centre(&self) -> (f32, f32) {
        let (sx, sy) = [0usize, 5, 9, 13, 17]
            .iter()
            .fold((0.0, 0.0), |(sx, sy), &i| {
                (sx + self.points[i].0, sy + self.points[i].1)
            });
        (sx / 5.0, sy / 5.0)
    }

    /// The palm's length, the wrist to the middle finger's root, in the
    /// frame's pixels: the hand's own size.
    pub fn palm(&self) -> f32 {
        let (a, b) = (self.points[0], self.points[9]);
        (b.0 - a.0).hypot(b.1 - a.1)
    }
}

/// The hand in the landmarks model's outputs for `crop`: `landmarks` 63
/// numbers (21 points' x, y and z in the crop's pixels), `presence` its
/// sureness. `Ok(None)` for a hand under [`LEAST_PRESENCE`]; `Err` for
/// outputs of another size, not numbers, or points far off the crop.
pub fn decode_hand(
    landmarks: &[f32],
    presence: f32,
    crop: HandCrop,
) -> Result<Option<Hand>, String> {
    if landmarks.len() != 63 {
        return Err(format!("{} landmark numbers, not 63", landmarks.len()));
    }
    if !presence.is_finite() || landmarks.iter().any(|value| !value.is_finite()) {
        return Err("a landmark that is not a number".to_owned());
    }
    if presence < LEAST_PRESENCE {
        return Ok(None);
    }
    let side = HAND_SIDE as f32;
    if landmarks
        .chunks_exact(3)
        .any(|point| point[..2].iter().any(|v| *v < -side || *v > 2.0 * side))
    {
        return Err("hand landmarks off the crop".to_owned());
    }
    let scale = crop.side / side;
    let mut points = [(0.0, 0.0, 0.0); 21];
    for (point, numbers) in points.iter_mut().zip(landmarks.chunks_exact(3)) {
        let (x, y) = crop.to_frame(numbers[0], numbers[1]);
        *point = (x, y, numbers[2] * scale);
    }
    Ok(Some(Hand {
        points,
        presence: presence.clamp(0.0, 1.0),
        crop,
    }))
}

/// What a finger is doing: held out straight, curled in, or in between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finger {
    Out,
    In,
    Between,
}

/// The four fingers (index, middle, ring, little) and the thumb.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fingers {
    pub index: Finger,
    pub middle: Finger,
    pub ring: Finger,
    pub little: Finger,
    pub thumb: Finger,
}

impl Fingers {
    pub fn four(&self) -> [Finger; 4] {
        [self.index, self.middle, self.ring, self.little]
    }
}

/// A hand's still gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pose {
    /// The thumb up, the four fingers curled ([`pose_net`]).
    ThumbsUp,
    /// The index finger held up, the other three curled ([`pose_net`]): a
    /// finger raised, not a point at something.
    IndexUp,
    /// The four fingers out, the hand upright (the fingers' rules).
    OpenPalm,
}

fn angle(a: (f32, f32), b: (f32, f32)) -> f32 {
    let (na, nb) = (a.0.hypot(a.1), b.0.hypot(b.1));
    if na < 1e-6 || nb < 1e-6 {
        return 180.0;
    }
    ((a.0 * b.0 + a.1 * b.1) / (na * nb))
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees()
}

fn sub(a: (f32, f32, f32), b: (f32, f32, f32)) -> (f32, f32) {
    (a.0 - b.0, a.1 - b.1)
}

fn distance(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Up on the picture.
const UP: (f32, f32) = (0.0, -1.0);

/// What each finger is doing, from the points' angles and reach in the
/// picture (`rules.py`'s `finger_states`, tuned on HaGRID's dev split): a
/// finger is out when it bends less than 40 degrees at its middle joint and
/// its tip is past 1.15 times its middle joint's reach from the wrist, in
/// when it bends more than 70 or its tip is nearer the wrist than that
/// joint. The thumb is out when it bends less than 50 degrees at its last
/// joint and 40 at its root, its tip over half the palm from the index's
/// root; in when within 0.35 of a palm of it.
pub fn fingers(hand: &Hand) -> Fingers {
    let p = &hand.points;
    let wrist = p[0];
    let finger = |mcp: usize, pip: usize, tip: usize| {
        let bend = angle(sub(p[pip], p[mcp]), sub(p[tip], p[pip]));
        let reach = distance(p[tip], wrist) / distance(p[pip], wrist).max(1e-6);
        if bend < 40.0 && reach > 1.15 {
            Finger::Out
        } else if bend > 70.0 || reach < 1.0 {
            Finger::In
        } else {
            Finger::Between
        }
    };
    let palm = distance(p[9], p[0]).max(1e-6);
    let tip_off = distance(p[4], p[5]) / palm;
    let ip = angle(sub(p[3], p[2]), sub(p[4], p[3]));
    let root = angle(sub(p[2], p[1]), sub(p[3], p[2]));
    let thumb = if ip < 50.0 && root < 40.0 && tip_off > 0.5 {
        Finger::Out
    } else if tip_off < 0.35 {
        Finger::In
    } else {
        Finger::Between
    };
    Fingers {
        index: finger(5, 6, 8),
        middle: finger(9, 10, 12),
        ring: finger(13, 14, 16),
        little: finger(17, 18, 20),
        thumb,
    }
}

/// How far the hand is from upright, in degrees: the wrist to the middle
/// finger's root against up on the picture.
pub fn tilt(hand: &Hand) -> f32 {
    angle(sub(hand.points[9], hand.points[0]), UP)
}

/// The hand's still gesture, if any:
/// - a thumbs-up or an index up when the pose net is sure of it
///   ([`pose_net::pose`]; the fingers' rules for these two said too many
///   where nobody gestured);
/// - else an open palm by the fingers' rules (`rules.py`'s
///   `hand_gesture`): the four out, within 45 degrees of upright.
pub fn pose(hand: &Hand) -> Option<Pose> {
    read(hand).0
}

/// Which way the hand leans, in degrees: the wrist to the middle finger's
/// root against up on the picture, positive to the picture's right (the
/// wave's swing, `gestures`). Not a number for a hand with no palm.
pub fn lean(hand: &Hand) -> f32 {
    let (dx, dy) = sub(hand.points[9], hand.points[0]);
    if dx == 0.0 && dy == 0.0 {
        return f32::NAN;
    }
    dx.atan2(-dy).to_degrees()
}

/// The hand's [`pose`], and the pose net's chances of a thumbs-up and of
/// an index up (0 when it could not read the hand): `gestures` lets a
/// thumbs-up or an index up it said go only when its chance falls well
/// under the net's bar, not on a look that only dipped under it.
pub fn read(hand: &Hand) -> (Option<Pose>, [f32; 2]) {
    let chances = pose_net::read(hand);
    let signs = chances.map_or([0.0; 2], |chances| [chances[1], chances[2]]);
    if let Some(pose) = chances.as_ref().and_then(pose_net::sign) {
        return (Some(pose), signs);
    }
    let four = fingers(hand).four();
    let open_palm = four.iter().all(|&finger| finger == Finger::Out) && tilt(hand) < 45.0;
    (open_palm.then_some(Pose::OpenPalm), signs)
}

/// Whether the hand is open enough and upright enough to be waving: three
/// of the four fingers out, within 60 degrees of upright.
pub fn open(hand: &Hand) -> bool {
    let out = fingers(hand)
        .four()
        .iter()
        .filter(|&&finger| finger == Finger::Out)
        .count();
    out >= 3 && tilt(hand) < 60.0
}

pub mod pose_net;

#[cfg(test)]
pub(crate) mod tests;
