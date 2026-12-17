//! How the near face seems as a mood (#1671): the expression model on the
//! NPU (HSEmotion's EfficientNet-B0, eight AffectNet expressions, pai-npu's
//! `expression` op) beside Blendshape V2's 52 movements, read every 2 s at
//! most on the `eyes-seems` thread, under the face-expressions yes like every
//! seems read.
//!
//! - **The face:** the near face as the eyes cut it for the print
//!   (`who::align`, or `who::align_full` from the full look), 112 square,
//!   enlarged to [`SIDE`] (bilinear) and sent as red, green and blue bytes
//!   interleaved ([`face_bytes`]); the model's own normalisation is inside it.
//! - **The mood ([`read`]):** a yawn first ([`yawning`]: the jaw open and the
//!   eyes narrowed, from the movements) is `tired`. Else the model's eight
//!   shares are grouped as happy (happiness), sad (sadness), stressed (anger,
//!   contempt, disgust and fear) and calm (neutral and surprise); the largest
//!   group is named when it holds at least [`NAMED_FROM`], and calm or under
//!   it is `none`. With no answer from the NPU (no `,expression`, its model
//!   not yet fetched, the op refused or its breaker open) the read is
//!   Blendshape V2's alone, as before, with the yawn beside it.
//! - **`kind` stays:** happy is `positive`, sad and stressed are `negative`,
//!   tired and none are `unsure`, so pai-mood's runs of reads (two
//!   positives for a smile, three negatives for someone low) are the hold
//!   before the lamp acts, and nothing else reads `humans/seems`.
//!
//! Offline, on the face exactly as the eyes cut it at desk size (lamp-vision-
//! evals `data/mood-activity-20261215`; its score files in the pre-release
//! `lampos-rows-10790`), named at 0.6: RAF-DB happy 68%, sad
//! 53%, stressed 80%, none 76%; AffectNet happy 72%, sad 30%, stressed 67%,
//! none 84%; against Blendshape V2's judge alone: happy 68% and 71%, sad and
//! stressed 0%. The yawn: 131 of 277 yawning faces, no calm face of 933, 2
//! of 1,057 reads in 92 minutes at the desk. Nothing is kept: no face, score
//! or mood outlives the read.
use pai_msgs::{HumanSeems, SeemsKind, SeemsMood, SeemsReader};

/// The model's input: 224 square, three bytes a pixel.
pub const SIDE: usize = 224;
pub const BYTES: usize = 3 * SIDE * SIDE;
/// The aligned face's side (`who::SIDE`).
const ALIGNED: usize = crate::who::SIDE;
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

/// The aligned face (`who::align`: 112 square, red, green and blue planes,
/// each 0 to 255) as the model's input: enlarged to [`SIDE`] square,
/// bilinear on pixel centres, red, green and blue bytes interleaved. `None`
/// for a face of the wrong size.
pub fn face_bytes(aligned: &[f32]) -> Option<Vec<u8>> {
    let plane = ALIGNED * ALIGNED;
    if aligned.len() != 3 * plane {
        return None;
    }
    let scale = ALIGNED as f32 / SIDE as f32;
    let at =
        |colour: usize, row: usize, column: usize| aligned[colour * plane + row * ALIGNED + column];
    let mut out = Vec::with_capacity(BYTES);
    for row in 0..SIDE {
        let v = ((row as f32 + 0.5) * scale - 0.5).clamp(0.0, (ALIGNED - 1) as f32);
        let (v0, dv) = (v.floor() as usize, v - v.floor());
        let v1 = (v0 + 1).min(ALIGNED - 1);
        for column in 0..SIDE {
            let u = ((column as f32 + 0.5) * scale - 0.5).clamp(0.0, (ALIGNED - 1) as f32);
            let (u0, du) = (u.floor() as usize, u - u.floor());
            let u1 = (u0 + 1).min(ALIGNED - 1);
            for colour in 0..3 {
                let value = at(colour, v0, u0) * (1.0 - du) * (1.0 - dv)
                    + at(colour, v0, u1) * du * (1.0 - dv)
                    + at(colour, v1, u0) * (1.0 - du) * dv
                    + at(colour, v1, u1) * du * dv;
                out.push(value.round().clamp(0.0, 255.0) as u8);
            }
        }
    }
    Some(out)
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
    let groups = [
        (SeemsMood::Happy, shares[4]),
        (SeemsMood::Sad, shares[6]),
        (
            SeemsMood::Stressed,
            shares[0] + shares[1] + shares[2] + shares[3],
        ),
        (SeemsMood::None, shares[5] + shares[7]),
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
/// stressed `negative`, tired and none `unsure`.
pub fn kind_of(mood: SeemsMood) -> SeemsKind {
    match mood {
        SeemsMood::Happy => SeemsKind::Positive,
        SeemsMood::Sad | SeemsMood::Stressed => SeemsKind::Negative,
        SeemsMood::Tired | SeemsMood::None => SeemsKind::Unsure,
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
            // Blendshape V2's kind as it was; its mood only a smile's.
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
            // three other unhappy ones' even rest.
            let group = if mood == SeemsMood::Stressed {
                0.8 + 3.0 * 0.2 / 7.0
            } else {
                0.8
            };
            assert!((seen.confidence - group).abs() < 1e-4, "{index}");
            // Under the line: none, unsure (stressed's asked one lower, as
            // its group gathers three more: 0.25 makes 0.57).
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
        // Stressed is the four unhappy ones together: anger and fear at
        // 0.35 each, with contempt's and disgust's 0.05, make 0.8 of it.
        let mut split = vec![(0.3f32 / 6.0).ln(); 8];
        split[0] = 0.35f32.ln();
        split[3] = 0.35f32.ln();
        assert_eq!(
            read(Some(&split), &calm).unwrap().mood,
            Some(SeemsMood::Stressed)
        );
        // Neutral or surprise, however sure: none.
        for index in [5, 7] {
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
    fn the_aligned_face_is_enlarged_to_224_interleaved_bytes() {
        let plane = ALIGNED * ALIGNED;
        assert!(face_bytes(&[0.0; 10]).is_none());
        // Red 10, green 20, blue 30 everywhere: the same at every pixel.
        let mut even = vec![0.0f32; 3 * plane];
        for (colour, value) in [10.0, 20.0, 30.0].into_iter().enumerate() {
            even[colour * plane..(colour + 1) * plane].fill(value);
        }
        let bytes = face_bytes(&even).unwrap();
        assert_eq!(bytes.len(), BYTES);
        assert!(bytes.chunks_exact(3).all(|pixel| pixel == [10, 20, 30]));
        // A left half dark and a right half light stays so, and values out
        // of 0 to 255 are clamped.
        let mut halves = vec![-20.0f32; 3 * plane];
        for colour in 0..3 {
            for row in 0..ALIGNED {
                for column in ALIGNED / 2..ALIGNED {
                    halves[colour * plane + row * ALIGNED + column] = 300.0;
                }
            }
        }
        let bytes = face_bytes(&halves).unwrap();
        let pixel = |row: usize, column: usize| bytes[(row * SIDE + column) * 3];
        assert_eq!((pixel(10, 5), pixel(10, 220)), (0, 255));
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
