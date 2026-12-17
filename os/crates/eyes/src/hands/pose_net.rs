//! The hand pose net: a thumbs-up and an index finger held up, read from a
//! hand's 21 landmarks (the NPU's, [`super::Hand`]) on the CPU. The finger
//! rules ([`super::fingers`]) said these two 1.75 and 9.6 times an hour on
//! the desk's nobody-gesturing video, over the 1 an hour bar; this net said
//! neither on the half of it it never learnt from (`docs/eyes.md`,
//! "Gestures"). A raised hand's open palm stays the rules'.
//!
//! A small net, 63 numbers in, two hidden layers (64 and 32, ReLU) and 4
//! chances out (other, thumbs-up, index up, open palm), 6,208
//! multiply-adds: a few microseconds a hand, on landmarks the NPU already
//! made, so nothing new runs on the NPU. It was trained by
//! `lamp-vision-evals/tools/gestures/classifier.py` on HaGRID's hands and
//! half the desk video's, through the lamp's own palm and landmark path,
//! with no person of HaGRID's dev or test stills, nor of the gestures kit's
//! material, among them; `export_rust.py` wrote its weights into
//! [`weights`] (generated, so rustfmt leaves it as written).
//!
//! Numbers only: landmarks in, chances out.
use super::{Hand, Pose};

#[rustfmt::skip]
mod weights;

/// What the net tells apart, in the order of its chances.
pub const CLASSES: [&str; 4] = ["other", "thumbs_up", "index_up", "open_palm"];

/// A thumbs-up or an index up is the hand's pose only when the net gives
/// it at least this chance (chosen on the desk video's held-out half:
/// neither there in 2.3 hours).
pub const LEAST_SURE: f32 = 0.95;

/// The net's 63 inputs: the 21 points from the wrist (x, y and depth), in
/// palm lengths (the wrist to the middle finger's root, across the
/// picture), the picture's up kept (a thumb up and a thumb down differ).
/// `None` for a hand with no palm length or with a point that is not a
/// number: the ReLU (`f32::max`) would turn a number that is not one into
/// 0, and the net would read the rest as if the point were at the wrist.
pub fn features(points: &[(f32, f32, f32); 21]) -> Option<[f32; 63]> {
    let wrist = points[0];
    let palm = (points[9].0 - wrist.0).hypot(points[9].1 - wrist.1);
    if !palm.is_finite() || palm < 1e-6 {
        return None;
    }
    if points
        .iter()
        .any(|point| !(point.0.is_finite() && point.1.is_finite() && point.2.is_finite()))
    {
        return None;
    }
    let mut out = [0.0; 63];
    for (numbers, point) in out.chunks_exact_mut(3).zip(points) {
        numbers[0] = (point.0 - wrist.0) / palm;
        numbers[1] = (point.1 - wrist.1) / palm;
        numbers[2] = (point.2 - wrist.2) / palm;
    }
    Some(out)
}

/// One layer: `input` through `weights` (one row an input) and `bias`,
/// ReLU'd when `relu`.
fn layer<const I: usize, const O: usize>(
    input: &[f32; I],
    weights: &[[f32; O]; I],
    bias: &[f32; O],
    relu: bool,
) -> [f32; O] {
    let mut out = *bias;
    for (x, row) in input.iter().zip(weights) {
        for (o, w) in out.iter_mut().zip(row) {
            *o += x * w;
        }
    }
    if relu {
        for o in &mut out {
            *o = o.max(0.0);
        }
    }
    out
}

/// The net's chances for [`CLASSES`], summing to 1.
pub fn chances(features: &[f32; 63]) -> [f32; 4] {
    let first = layer(features, &weights::W1, &weights::B1, true);
    let second = layer(&first, &weights::W2, &weights::B2, true);
    let mut out = layer(&second, &weights::W3, &weights::B3, false);
    let most = out.iter().copied().fold(f32::MIN, f32::max);
    let mut sum = 0.0;
    for o in &mut out {
        *o = (*o - most).exp();
        sum += *o;
    }
    for o in &mut out {
        *o /= sum;
    }
    out
}

/// The net's chances for a hand, `None` for one with no palm length.
pub fn read(hand: &Hand) -> Option<[f32; 4]> {
    Some(chances(&features(&hand.points)?))
}

/// A thumbs-up or an index up, when the net's likeliest class is one of
/// them at [`LEAST_SURE`] or more; else `None` (an open palm is the
/// rules', [`super::pose`]).
pub fn pose(hand: &Hand) -> Option<Pose> {
    sign(&read(hand)?)
}

/// [`pose`] from the net's `chances`.
pub fn sign(chances: &[f32; 4]) -> Option<Pose> {
    let (best, sure) = chances
        .iter()
        .copied()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    // A chance that is not a number is no gesture.
    if sure.is_nan() || sure < LEAST_SURE {
        return None;
    }
    match best {
        1 => Some(Pose::ThumbsUp),
        2 => Some(Pose::IndexUp),
        _ => None,
    }
}
