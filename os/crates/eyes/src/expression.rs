//! How the near face seems as a mood (#1671): the expression model on the
//! NPU (HSEmotion's EfficientNet-B0, eight AffectNet expressions, its last
//! layer learned again on desk-size faces, `models/expression/SOURCE.md`;
//! pai-npu's `expression` op) beside Blendshape V2's 52 movements, read every 2 s at
//! most on the `eyes-seems` thread, under the face-expressions yes like every
//! seems read.
//!
//! - **The face:** the detector's box around the near face, square on its
//!   longer side, as the model was trained on faces, cut by the look from
//!   the full look when the print uses it ([`cut_full`], up to [`CUT_MOST`]
//!   pixels on a side), else from the picture ([`cut`]), and enlarged to
//!   [`SIDE`] (bilinear) on the seems thread ([`Cut::bytes`]), sent as red,
//!   green and blue bytes interleaved; the model's own normalisation is
//!   inside it. Held out, under the friend's judgement, against the print's
//!   alignment: sad 5 to 10 points better (RAF-DB 262 against 240 of 394,
//!   AffectNet 84 against 73 of 203, CREMA-D 30 against 18 of 124), RAF-DB's
//!   surprise read calm 6 points worse (149 against 167 of 300) and the desk
//!   with two people 5 worse (calm 279 against 295 of 336: it names more
//!   happy there), every other row within 3 (`after-friend-heldout.txt`
//!   against `after-friend-aligned-heldout.txt`, `lampos-rows-11183`).
//! - **One read's mood ([`read`]):** a yawn first ([`yawning`]: the jaw open
//!   and the eyes narrowed, from the movements) is `tired`. Else the model's
//!   eight shares are grouped as happy (happiness), sad (sadness), stressed
//!   (anger, disgust and fear) and calm (neutral, surprise and contempt: a
//!   smirk is not stress; `friend::groups`); the largest group is named when
//!   it holds at least [`NAMED_FROM`], and calm or under it is `none`. With
//!   no answer from the NPU (no `,expression`, its model not yet fetched, the
//!   op refused or its breaker open) the read is Blendshape V2's alone, as
//!   before, with the yawn beside it.
//! - **The mood said:** with `,expression`, `humans/seems`' `mood` is the
//!   sitting's, not one read's: the reads of the last seconds judged together
//!   against this sitting's calm face (`crate::friend`).
//! - **`kind` stays one read's:** happy is `positive`, sad and stressed are
//!   `negative`, tired, focused and none are `unsure`, so pai-mood's runs of
//!   reads (two
//!   positives for a smile, three negatives for someone low) are the hold
//!   before the lamp acts, and nothing else reads `humans/seems`.
//!
//! Offline, on the face exactly as the eyes cut it at desk size (lamp-vision-
//! evals `data/mood-activity-20261215`; its score files in the pre-release
//! `lampos-rows-10790`), named at 0.6: RAF-DB happy 68%, sad
//! 53%, stressed 80%, none 76%; AffectNet happy 72%, sad 30%, stressed 67%,
//! none 84%; against Blendshape V2's judge alone: happy 68% and 71%, sad and
//! stressed 0%. The yawn: 131 of 277 yawning faces, no calm face of 933, 2
//! of 1,057 reads in 92 minutes at the desk. No face or picture outlives the
//! read; the sitting's numbers the friend keeps, in memory only, are dropped
//! by the next read after the sitting ends, and at once when the yes goes or
//! the camera closes (`crate::friend`).
use crate::faces::Face;
use crate::picture::{self, Frame, Picture};
use pai_msgs::{HumanSeems, SeemsKind, SeemsMood, SeemsReader};

/// The model's input: 224 square, three bytes a pixel.
pub const SIDE: usize = 224;
pub const BYTES: usize = 3 * SIDE * SIDE;
/// The model's eight expressions, in its order.
pub const EXPRESSIONS: [&str; 8] = [
    "anger",
    "contempt",
    "disgust",
    "fear",
    "happiness",
    "neutral",
    "sadness",
    "surprise",
];
/// A group is named only at or over this share of the eight; under it, the
/// read is `none`. Set from the offline measure: at 0.6 the named reads were
/// wrong 24% (RAF-DB) and 15% (AffectNet), against Blendshape V2's 23% and
/// 35%.
pub const NAMED_FROM: f32 = 0.6;
/// A yawn: the jaw open at least this much (Blendshape V2's `jawOpen`)...
pub const YAWN_JAW: f32 = 0.5;
/// ...with the eyes narrowed at least this much (`eyeBlinkLeft` and
/// `eyeBlinkRight`'s mean): talking opens the jaw with the eyes open.
pub const YAWN_EYES: f32 = 0.3;
/// The movements read, in Blendshape V2's order.
const EYE_BLINK: [usize; 2] = [9, 10];
const JAW_OPEN: usize = 25;

/// The largest square, in the frame's own pixels, the look cuts from the
/// frame at its own size ([`cut_full`]): a nearer face is cut from the
/// picture, so the look never copies more than this square.
pub const CUT_MOST: usize = 2 * SIDE;

/// The near face as the look cuts it: the detector's box, square on its
/// longer side around its middle, in the source's own pixels (red, green
/// and blue interleaved, black outside the source). The look spends only
/// this copy; the seems thread enlarges it ([`Cut::bytes`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    side: usize,
    rgb: Vec<f32>,
}

impl Cut {
    /// The face for the model as it was trained on faces: the square
    /// enlarged (or shrunk) to [`SIDE`] (bilinear on pixel centres), red,
    /// green and blue bytes interleaved. Held out it read sad 5 to 10 points
    /// better than the print's alignment and two rows 5 to 6 points worse
    /// (the module's doc; lamp-vision-evals `data/mood-five-20261216`,
    /// `-expr-box0.0` against `-expr-aligned`; the score files in the
    /// pre-release `lampos-rows-11183`).
    pub fn bytes(&self) -> Vec<u8> {
        let size = self.side as f32;
        let step = size / SIDE as f32;
        let at = |colour: usize, u: f32, v: f32| {
            self.rgb[(v as usize * self.side + u as usize) * 3 + colour]
        };
        let mut out = Vec::with_capacity(BYTES);
        for row in 0..SIDE {
            // Within the square's own pixels, clamped to it, as a resize of
            // the cut square does.
            let v = ((row as f32 + 0.5) * step - 0.5).clamp(0.0, size - 1.0);
            let (v0, dv) = (v.floor(), v - v.floor());
            let v1 = (v0 + 1.0).min(size - 1.0);
            for column in 0..SIDE {
                let u = ((column as f32 + 0.5) * step - 0.5).clamp(0.0, size - 1.0);
                let (u0, du) = (u.floor(), u - u.floor());
                let u1 = (u0 + 1.0).min(size - 1.0);
                for colour in 0..3 {
                    let value = at(colour, u0, v0) * (1.0 - du) * (1.0 - dv)
                        + at(colour, u1, v0) * du * (1.0 - dv)
                        + at(colour, u0, v1) * (1.0 - du) * dv
                        + at(colour, u1, v1) * du * dv;
                    out.push(value.round().clamp(0.0, 255.0) as u8);
                }
            }
        }
        out
    }
}

/// The near face's [`Cut`] from the look's picture. `None` for a box of no
/// size.
pub fn cut(picture: &Picture, face: &Face) -> Option<Cut> {
    let plane = picture::WIDTH * picture::HEIGHT;
    cut_with(
        (face.x, face.y, face.width, face.height),
        picture.filled,
        |colour, x, y| picture.planes[(2 - colour) * plane + y * picture::WIDTH + x],
    )
}

/// As [`cut`], from the frame at its own size: the box, found in the shrunk
/// picture, is carried back to the frame (as `who::align_full` carries the
/// marks), so a face 50 pixels tall in the picture is cut from the 200 the
/// camera saw. `None` too for a square over [`CUT_MOST`].
pub fn cut_full(frame: &Frame, face: &Face) -> Option<Cut> {
    if frame.width == 0
        || frame.height == 0
        || frame.scale <= 0.0
        || frame.rgb.len() != frame.width * frame.height * 3
    {
        return None;
    }
    let back = |p: f32| (p + 0.5) / frame.scale - 0.5;
    let (x, y) = (back(face.x), back(face.y));
    let (width, height) = (face.width / frame.scale, face.height / frame.scale);
    let (left, top, side) = square((x, y, width, height), CUT_MOST)?;
    // Row by row: the frame's red, green and blue bytes are the cut's own
    // order, so each row inside the frame is one run of them.
    let mut rgb = Vec::with_capacity(side * side * 3);
    let columns =
        (left.max(0) as usize)..((left + side as i64).clamp(0, frame.width as i64) as usize);
    for row in 0..side as i64 {
        let v = top + row;
        if v < 0 || v >= frame.height as i64 || columns.is_empty() {
            rgb.resize(rgb.len() + side * 3, 0.0);
            continue;
        }
        let before = (columns.start as i64 - left) as usize;
        rgb.resize(rgb.len() + before * 3, 0.0);
        let start = (v as usize * frame.width + columns.start) * 3;
        rgb.extend(
            frame.rgb[start..start + columns.len() * 3]
                .iter()
                .map(|&byte| f32::from(byte)),
        );
        rgb.resize(rgb.len() + (side - before - columns.len()) * 3, 0.0);
    }
    Some(Cut { side, rgb })
}

/// The square around the box `(x, y, width, height)`: its left and top
/// pixel and its side, at most `most`. `None` for a box of no size.
fn square((x, y, width, height): (f32, f32, f32, f32), most: usize) -> Option<(i64, i64, usize)> {
    let size = width.max(height).round();
    if !size.is_finite() || size < 1.0 || size > most as f32 {
        return None;
    }
    let left = (x + width / 2.0 - size / 2.0).round();
    let top = (y + height / 2.0 - size / 2.0).round();
    Some((left as i64, top as i64, size as usize))
}

/// The face as the model takes it, from the picture ([`cut`], then
/// [`Cut::bytes`]).
pub fn box_bytes(picture: &Picture, face: &Face) -> Option<Vec<u8>> {
    cut(picture, face).map(|cut| cut.bytes())
}

/// The face as the model takes it, from the frame ([`cut_full`], then
/// [`Cut::bytes`]).
pub fn box_bytes_full(frame: &Frame, face: &Face) -> Option<Vec<u8>> {
    cut_full(frame, face).map(|cut| cut.bytes())
}

/// The square around the box `(x, y, width, height)`, in a source `filled`
/// pixels across and down, read through `at(colour, x, y)` (colour 0 red, 1
/// green, 2 blue).
fn cut_with(
    face: (f32, f32, f32, f32),
    filled: (usize, usize),
    at: impl Fn(usize, usize, usize) -> f32,
) -> Option<Cut> {
    let (left, top, side) = square(face, usize::MAX)?;
    if filled.0 == 0 || filled.1 == 0 {
        return None;
    }
    let mut rgb = Vec::with_capacity(side * side * 3);
    for row in 0..side as i64 {
        let v = top + row;
        for column in 0..side as i64 {
            let u = left + column;
            // A source pixel, black outside the source.
            let inside = u >= 0 && v >= 0 && u < filled.0 as i64 && v < filled.1 as i64;
            for colour in 0..3 {
                rgb.push(if inside {
                    at(colour, u as usize, v as usize)
                } else {
                    0.0
                });
            }
        }
    }
    Some(Cut { side, rgb })
}

/// The eight scores as shares that add to one; `None` for scores that
/// aren't eight numbers.
pub fn shares(scores: &[f32]) -> Option<[f32; 8]> {
    if scores.len() != 8 || scores.iter().any(|score| !score.is_finite()) {
        return None;
    }
    let most = scores.iter().copied().fold(f32::MIN, f32::max);
    let mut out = [0.0f32; 8];
    for (to, score) in out.iter_mut().zip(scores) {
        *to = (score - most).exp();
    }
    let sum: f32 = out.iter().sum();
    out.iter_mut().for_each(|share| *share /= sum);
    Some(out)
}

/// Whether the movements show a yawn: the jaw open at [`YAWN_JAW`] with the
/// eyes narrowed at [`YAWN_EYES`]. `false` for movements that aren't 52
/// numbers.
pub fn yawning(movements: &[f32]) -> bool {
    movements.len() == crate::blendshapes::SCORES
        && movements[JAW_OPEN] >= YAWN_JAW
        && (movements[EYE_BLINK[0]] + movements[EYE_BLINK[1]]) / 2.0 >= YAWN_EYES
}

/// The mood the model's eight shares name: the largest of happy, sad,
/// stressed and calm, named at [`NAMED_FROM`] or more, and its share; calm
/// or under the line is `none`, with the largest share.
pub fn named(shares: &[f32; 8]) -> (SeemsMood, f32) {
    let [happy, sad, stressed, calm] = crate::friend::groups(shares);
    let groups = [
        (SeemsMood::Happy, happy),
        (SeemsMood::Sad, sad),
        (SeemsMood::Stressed, stressed),
        (SeemsMood::None, calm),
    ];
    let (mood, share) = groups
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((SeemsMood::None, 0.0));
    if mood == SeemsMood::None || share < NAMED_FROM {
        (SeemsMood::None, share)
    } else {
        (mood, share)
    }
}

/// The `kind` a mood keeps for pai-mood: happy `positive`, sad and
/// stressed `negative`, tired, focused and none `unsure`.
pub fn kind_of(mood: SeemsMood) -> SeemsKind {
    match mood {
        SeemsMood::Happy => SeemsKind::Positive,
        SeemsMood::Sad | SeemsMood::Stressed => SeemsKind::Negative,
        SeemsMood::Tired | SeemsMood::Focused | SeemsMood::None => SeemsKind::Unsure,
    }
}

/// One read: from the model's eight `scores` when the NPU answered them,
/// else from Blendshape V2's `movements` alone (`blendshapes::judge`, as
/// before), a yawn in the movements `tired` either way. `None` for
/// movements that aren't 52 numbers.
pub fn read(scores: Option<&[f32]>, movements: &[f32]) -> Option<HumanSeems> {
    let judged = crate::blendshapes::judge(movements)?;
    let from_model = scores.and_then(shares).map(|shares| named(&shares));
    let (mood, confidence, from) = match (yawning(movements), from_model) {
        (true, model) => (
            SeemsMood::Tired,
            movements[JAW_OPEN],
            if model.is_some() {
                SeemsReader::Expression
            } else {
                SeemsReader::Blendshapes
            },
        ),
        (false, Some((mood, share))) => (mood, share, SeemsReader::Expression),
        (false, None) => {
            // Blendshape V2's kind as it was; its mood only a smile's (this
            // one read's: with `,expression` the look says the friend's
            // judgement over the sitting in its place, `none` without the
            // model's answers).
            let mood = match judged.kind {
                SeemsKind::Positive => SeemsMood::Happy,
                SeemsKind::Negative | SeemsKind::Unsure => SeemsMood::None,
            };
            return Some(HumanSeems {
                mood: Some(mood),
                ..judged
            });
        }
    };
    Some(HumanSeems {
        kind: kind_of(mood),
        confidence: confidence.clamp(0.0, 1.0),
        from,
        mood: Some(mood),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movements(set: &[(usize, f32)]) -> Vec<f32> {
        let mut out = vec![0.0f32; crate::blendshapes::SCORES];
        for &(at, value) in set {
            out[at] = value;
        }
        out
    }

    /// Scores whose shares put `share` on `index` and the rest evenly.
    fn scores(index: usize, share: f32) -> Vec<f32> {
        let rest = (1.0 - share) / 7.0;
        (0..8)
            .map(|at| if at == index { share.ln() } else { rest.ln() })
            .collect()
    }

    #[test]
    fn the_largest_group_is_named_at_its_line_and_calm_is_none() {
        let calm = movements(&[]);
        for (index, mood, kind) in [
            (4, SeemsMood::Happy, SeemsKind::Positive),
            (6, SeemsMood::Sad, SeemsKind::Negative),
            (0, SeemsMood::Stressed, SeemsKind::Negative),
            (3, SeemsMood::Stressed, SeemsKind::Negative),
        ] {
            let seen = read(Some(&scores(index, 0.8)), &calm).unwrap();
            assert_eq!((seen.mood, seen.kind), (Some(mood), kind), "{index}");
            assert_eq!(seen.from, SeemsReader::Expression);
            // Stressed is its group's share: the asked one's 0.8 and the
            // two other unhappy ones' even rest (contempt is calm's).
            let group = if mood == SeemsMood::Stressed {
                0.8 + 2.0 * 0.2 / 7.0
            } else {
                0.8
            };
            assert!((seen.confidence - group).abs() < 1e-4, "{index}");
            // Under the line: none, unsure (stressed's asked one lower, as
            // its group gathers two more: 0.25 makes 0.46).
            let low = if mood == SeemsMood::Stressed {
                0.25
            } else {
                0.5
            };
            let under = read(Some(&scores(index, low)), &calm).unwrap();
            assert_eq!(
                (under.mood, under.kind),
                (Some(SeemsMood::None), SeemsKind::Unsure),
                "{index}"
            );
        }
        // Stressed is the three unhappy ones together: anger and fear at
        // 0.35 each, with disgust's 0.05, make 0.75 of it.
        let mut split = vec![(0.3f32 / 6.0).ln(); 8];
        split[0] = 0.35f32.ln();
        split[3] = 0.35f32.ln();
        assert_eq!(
            read(Some(&split), &calm).unwrap().mood,
            Some(SeemsMood::Stressed)
        );
        // Neutral, surprise or contempt (a smirk), however sure: none.
        for index in [5, 7, 1] {
            let seen = read(Some(&scores(index, 0.95)), &calm).unwrap();
            assert_eq!(seen.mood, Some(SeemsMood::None));
            assert_eq!(seen.kind, SeemsKind::Unsure);
        }
    }

    #[test]
    fn a_yawn_is_tired_whatever_the_model_says_and_talking_is_no_yawn() {
        let yawn = movements(&[(JAW_OPEN, 0.7), (9, 0.4), (10, 0.4)]);
        for scores in [Some(scores(4, 0.9)), None] {
            let seen = read(scores.as_deref(), &yawn).unwrap();
            assert_eq!(seen.mood, Some(SeemsMood::Tired));
            assert_eq!(seen.kind, SeemsKind::Unsure);
        }
        // The jaw open with the eyes open (talking), or the eyes narrowed
        // with the jaw shut: no yawn.
        assert!(!yawning(&movements(&[
            (JAW_OPEN, 0.7),
            (9, 0.1),
            (10, 0.1)
        ])));
        assert!(!yawning(&movements(&[
            (JAW_OPEN, 0.2),
            (9, 0.9),
            (10, 0.9)
        ])));
        assert!(!yawning(&[0.9; 10]));
    }

    #[test]
    fn without_the_npus_answer_the_read_is_blendshape_v2s_as_before() {
        let smile = movements(&[(44, 0.8), (45, 0.8)]);
        let seen = read(None, &smile).unwrap();
        assert_eq!(
            seen,
            HumanSeems {
                kind: SeemsKind::Positive,
                confidence: 0.8,
                from: SeemsReader::Blendshapes,
                mood: Some(SeemsMood::Happy),
            }
        );
        let calm = read(None, &movements(&[])).unwrap();
        assert_eq!(
            (calm.kind, calm.mood),
            (SeemsKind::Unsure, Some(SeemsMood::None))
        );
        // Scores that aren't eight numbers are no answer.
        assert_eq!(
            read(Some(&[0.0; 7]), &smile).unwrap().from,
            SeemsReader::Blendshapes
        );
        assert_eq!(
            read(Some(&[f32::NAN; 8]), &smile).unwrap().from,
            SeemsReader::Blendshapes
        );
        // Movements that aren't 52 numbers: no read.
        assert!(read(Some(&scores(4, 0.9)), &[0.0; 10]).is_none());
    }

    #[test]
    fn the_box_is_cut_square_and_enlarged_to_224_interleaved_bytes() {
        let face = |x: f32, y: f32, width: f32, height: f32| Face {
            score: 0.9,
            x,
            y,
            width,
            height,
            marks: [(0.0, 0.0); 5],
        };
        // A picture red 10, green 20, blue 30 everywhere (its planes blue,
        // green, red): the same at every pixel of a box inside it.
        let plane = picture::WIDTH * picture::HEIGHT;
        let mut planes = vec![0.0f32; 3 * plane];
        for (at, value) in [30.0, 20.0, 10.0].into_iter().enumerate() {
            planes[at * plane..(at + 1) * plane].fill(value);
        }
        let even = Picture {
            planes,
            filled: (320, 240),
        };
        let bytes = box_bytes(&even, &face(100.0, 60.0, 50.0, 60.0)).unwrap();
        assert_eq!(bytes.len(), BYTES);
        assert!(bytes.chunks_exact(3).all(|pixel| pixel == [10, 20, 30]));
        // Square on the longer side: a box 60 tall at the picture's top edge
        // stays inside it; one 20 above the top reaches past it, black there.
        let top = box_bytes(&even, &face(100.0, 0.0, 40.0, 60.0)).unwrap();
        assert_eq!(&top[..3], &[10, 20, 30]);
        let above = box_bytes(&even, &face(100.0, -20.0, 40.0, 60.0)).unwrap();
        assert_eq!(&above[..3], &[0, 0, 0]);
        assert!(box_bytes(&even, &face(100.0, 60.0, 0.0, 0.0)).is_none());
        // From the frame at its own size: the box carried back by the
        // frame's scale (a 1280-wide frame shrunk by 0.25), its left half
        // dark and its right half light.
        let (width, height) = (1280, 960);
        let mut rgb = vec![0u8; width * height * 3];
        for row in 0..height {
            for column in width / 2..width {
                rgb[(row * width + column) * 3..][..3].copy_from_slice(&[200, 200, 200]);
            }
        }
        let frame = Frame {
            rgb,
            width,
            height,
            scale: 0.25,
        };
        let full = box_bytes_full(&frame, &face(140.0, 100.0, 40.0, 40.0)).unwrap();
        let pixel = |row: usize, column: usize| full[(row * SIDE + column) * 3];
        assert_eq!((pixel(100, 5), pixel(100, 220)), (0, 200));
        // The look copies the frame's 160-square; the seems thread enlarges.
        assert_eq!(
            cut_full(&frame, &face(140.0, 100.0, 40.0, 40.0)).map(|cut| cut.side),
            Some(160)
        );
        // A face nearer than a 448-square in the frame is cut from the
        // picture instead.
        assert!(cut_full(&frame, &face(100.0, 60.0, 120.0, 120.0)).is_none());
        // Row by row as pixel by pixel, over the frame's corner and edges.
        let mut rgb = vec![0u8; 64 * 48 * 3];
        for (at, byte) in rgb.iter_mut().enumerate() {
            *byte = (at * 7 % 251) as u8;
        }
        let small = Frame {
            rgb,
            width: 64,
            height: 48,
            scale: 1.0,
        };
        for (x, y, side) in [(-5.0, -7.0, 20.0), (50.0, 30.0, 30.0), (-10.0, 10.0, 90.0)] {
            let rows = cut_full(&small, &face(x, y, side, side)).unwrap();
            let pixels = cut_with((x, y, side, side), (64, 48), |colour, u, v| {
                f32::from(small.rgb[(v * 64 + u) * 3 + colour])
            })
            .unwrap();
            assert_eq!(rows, pixels);
        }
        assert!(
            box_bytes_full(
                &Frame {
                    rgb: vec![],
                    width: 0,
                    height: 0,
                    scale: 1.0
                },
                &face(1.0, 1.0, 1.0, 1.0)
            )
            .is_none()
        );
    }

    #[test]
    fn the_shares_add_to_one_and_odd_scores_are_none() {
        let shares = shares(&[0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0]).unwrap();
        assert!((shares.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        assert!(shares[4] > shares[0]);
        assert!(super::shares(&[1e4; 8]).unwrap()[0].is_finite());
        assert!(super::shares(&[0.0; 9]).is_none());
    }
}
