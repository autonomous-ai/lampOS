//! Trial-only geometry and ordered observation cues for required-face setup.
//!
//! Profile authorized in #8971, comment 7249105989: one YuNet face, score
//! at least 0.85, native eye distance at least 48 pixels, valid unclipped geometry, native
//! full-frame alignment, three yaw bins and a front-only 1.4x closer cue.
//! These are observations, not proof of a live person or resistance to replay.
//! Blur is deliberately not applied in this authorized trial; this module must
//! not be represented as Fourth's complete calibrated quality decision.
//!
//! Geometry checks are mechanically adapted from Fourth's quality::measure and
//! native_matches at 1e3692d652a26de8a9f1d2a3aa7606ac46b294a7, source SHA256
//! 78f34a9167ba585b78fee2d4a7a323f86366efbc7adefb25529bb729f483b50b.
//! The copied checks omit blur work, require an unclipped box, and call the
//! existing facing::yaw_deg; its sign is the same eye-line projection before
//! that function's abs(). Frame scale uses Picture's exact no-upsample formula.
//! No pixels, frames, identity names, I/O, inference or clock reads are retained.

use crate::{
    faces::Face,
    facing,
    picture::{Frame, HEIGHT, Picture, WIDTH},
};
use lamp_msgs::required_face::Yaw;

pub const MINIMUM_SCORE: f32 = 0.85;
pub const MINIMUM_NATIVE_EYE_PIXELS: f32 = 48.0;
pub const FRONT_DEGREES: f32 = 15.0;
pub const SIDE_DEGREES: f32 = 40.0;
pub const CLOSER_RATIO: f64 = 1.4;
// Exact decode bound from picture.rs; it is not a quality operating point.
const MAX_NATIVE_SIDE: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeometryFailure {
    NoFace,
    MultipleFaces,
    Invalid,
    NativeUnavailable,
    LowScore,
    Small,
    Clipped,
    Turned,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub native_eye_pixels: f32,
    /// An uncalibrated five-mark estimate, not physical head angle.
    /// Negative is nose toward image-left, positive toward image-right.
    pub signed_yaw_deg: f32,
    pub yaw: Yaw,
}

/// The caller passes the complete current detector result, before suppressing
/// stationary, small or unknown faces. It must bind all inputs to one actual
/// acquisition. A resized/upsampled crop is never an acceptable native frame.
pub fn measure(
    faces: &[Face],
    picture: &Picture,
    native_frame: Option<&Frame>,
) -> Result<Geometry, GeometryFailure> {
    let face = match faces {
        [] => return Err(GeometryFailure::NoFace),
        [face] => face,
        _ => return Err(GeometryFailure::MultipleFaces),
    };
    let (width, height) = picture.filled;
    if !(1..=WIDTH).contains(&width)
        || !(1..=HEIGHT).contains(&height)
        || picture.planes.len() != 3 * WIDTH * HEIGHT
        || !(0.0..=1.0).contains(&face.score)
        || [face.x, face.y, face.width, face.height]
            .into_iter()
            .any(|v| !v.is_finite())
        || !(0.0..=WIDTH as f32).contains(&face.width)
        || !(0.0..=HEIGHT as f32).contains(&face.height)
        || face.width == 0.0
        || face.height == 0.0
    {
        return Err(GeometryFailure::Invalid);
    }
    let (x, y, across, down) = (
        f64::from(face.x),
        f64::from(face.y),
        f64::from(face.width),
        f64::from(face.height),
    );
    if x < 0.0 || y < 0.0 || x + across > width as f64 || y + down > height as f64 {
        return Err(GeometryFailure::Clipped);
    }
    let marks_valid = face.marks.iter().all(|&(mx, my)| {
        mx.is_finite()
            && my.is_finite()
            && f64::from(mx) >= x.max(0.0)
            && f64::from(mx) <= (x + across).min(width as f64)
            && f64::from(my) >= y.max(0.0)
            && f64::from(my) <= (y + down).min(height as f64)
    });
    if !marks_valid {
        return Err(GeometryFailure::Invalid);
    }
    let working_eye_pixels =
        (face.marks[0].0 - face.marks[1].0).hypot(face.marks[0].1 - face.marks[1].1);
    if !working_eye_pixels.is_finite() || working_eye_pixels <= 0.0 {
        return Err(GeometryFailure::Invalid);
    }
    let frame = native_frame.ok_or(GeometryFailure::NativeUnavailable)?;
    if !native_matches(frame, picture) {
        return Err(GeometryFailure::Invalid);
    }
    let native_eye_pixels = working_eye_pixels / frame.scale;
    if !native_eye_pixels.is_finite() {
        return Err(GeometryFailure::Invalid);
    }
    if face.score < MINIMUM_SCORE {
        return Err(GeometryFailure::LowScore);
    }
    if native_eye_pixels < MINIMUM_NATIVE_EYE_PIXELS {
        return Err(GeometryFailure::Small);
    }
    let signed_yaw_deg = signed_yaw(&face.marks).ok_or(GeometryFailure::Invalid)?;
    let yaw = classify_yaw(signed_yaw_deg).ok_or(GeometryFailure::Turned)?;
    Ok(Geometry {
        native_eye_pixels,
        signed_yaw_deg,
        yaw,
    })
}

fn native_matches(frame: &Frame, picture: &Picture) -> bool {
    if !(1..=MAX_NATIVE_SIDE).contains(&frame.width)
        || !(1..=MAX_NATIVE_SIDE).contains(&frame.height)
    {
        return false;
    }
    let scale = (WIDTH as f32 / frame.width as f32)
        .min(HEIGHT as f32 / frame.height as f32)
        .min(1.0);
    frame.scale.to_bits() == scale.to_bits()
        && frame.rgb.len() == frame.width * frame.height * 3
        && picture.filled
            == (
                ((frame.width as f32 * scale) as usize).clamp(1, WIDTH),
                ((frame.height as f32 * scale) as usize).clamp(1, HEIGHT),
            )
}

pub(crate) fn signed_yaw(marks: &[(f32, f32); 5]) -> Option<f32> {
    let magnitude = facing::yaw_deg(marks)?;
    let (first, second, nose) = (marks[0], marks[1], marks[2]);
    let (across, down) = (second.0 - first.0, second.1 - first.1);
    let between = ((first.0 + second.0) / 2.0, (first.1 + second.1) / 2.0);
    let along = ((nose.0 - between.0) * across + (nose.1 - between.1) * down) / across.hypot(down);
    if !magnitude.is_finite() || !along.is_finite() {
        return None;
    }
    Some(if along < 0.0 { -magnitude } else { magnitude })
}

/// Nonoverlapping boundaries: front includes +/-15; side bins are (15,40].
pub fn classify_yaw(signed_deg: f32) -> Option<Yaw> {
    if !signed_deg.is_finite() || signed_deg.abs() > SIDE_DEGREES {
        None
    } else if signed_deg.abs() <= FRONT_DEGREES {
        Some(Yaw::Front)
    } else if signed_deg < 0.0 {
        Some(Yaw::Left)
    } else {
        Some(Yaw::Right)
    }
}

/// A front-only distance cue. The first accepted front-seat eye distance is
/// frozen by the session; turning the head cannot replace or shrink it.
/// Promote each f32 separately to f64, no rounding, epsilon or fitted ratio.
pub fn is_closer(seat_native_eye_pixels: f32, now: Geometry) -> bool {
    seat_native_eye_pixels.is_finite()
        && seat_native_eye_pixels >= MINIMUM_NATIVE_EYE_PIXELS
        && now.native_eye_pixels.is_finite()
        && now.yaw == Yaw::Front
        && classify_yaw(now.signed_yaw_deg) == Some(Yaw::Front)
        && f64::from(now.native_eye_pixels) >= CLOSER_RATIO * f64::from(seat_native_eye_pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(width: usize, height: usize) -> (Picture, Frame, Face) {
        let rgb = vec![0; width * height * 3];
        let picture = Picture::from_rgb(&rgb, width, height).unwrap();
        let native = Frame {
            rgb,
            width,
            height,
            scale: (WIDTH as f32 / width as f32)
                .min(HEIGHT as f32 / height as f32)
                .min(1.0),
        };
        let face = Face {
            score: MINIMUM_SCORE,
            x: 40.0,
            y: 40.0,
            width: 120.0,
            height: 150.0,
            marks: [
                (70.0, 80.0),
                (118.0, 80.0),
                (94.0, 110.0),
                (75.0, 150.0),
                (113.0, 150.0),
            ],
        };
        (picture, native, face)
    }

    #[test]
    fn declared_score_and_native_size_boundaries_are_inclusive_without_blur() {
        let (picture, native, mut face) = fixture(320, 240);
        let geometry = measure(&[face], &picture, Some(&native)).unwrap();
        assert_eq!(geometry.native_eye_pixels, 48.0);
        assert_eq!(geometry.yaw, Yaw::Front);
        // Generated flat pixels pass only the explicit trial: no blur claim.
        face.score = f32::from_bits(MINIMUM_SCORE.to_bits() - 1);
        assert_eq!(
            measure(&[face], &picture, Some(&native)),
            Err(GeometryFailure::LowScore)
        );
        face.score = MINIMUM_SCORE;
        face.marks[1].0 = f32::from_bits(118.0f32.to_bits() - 1);
        assert_eq!(
            measure(&[face], &picture, Some(&native)),
            Err(GeometryFailure::Small)
        );
    }

    #[test]
    fn native_scale_is_decode_scale_and_missing_or_fabricated_native_never_passes() {
        let (picture, mut native, face) = fixture(1280, 960);
        assert_eq!(
            measure(&[face], &picture, Some(&native))
                .unwrap()
                .native_eye_pixels,
            192.0
        );
        assert_eq!(
            measure(&[face], &picture, None),
            Err(GeometryFailure::NativeUnavailable)
        );
        native.scale = 0.125;
        assert_eq!(
            measure(&[face], &picture, Some(&native)),
            Err(GeometryFailure::Invalid)
        );
        native.scale = 0.25;
        native.rgb.pop();
        assert_eq!(
            measure(&[face], &picture, Some(&native)),
            Err(GeometryFailure::Invalid)
        );
    }

    #[test]
    fn no_face_second_face_clipping_and_bad_marks_are_explicit() {
        let (picture, native, face) = fixture(320, 240);
        assert_eq!(
            measure(&[], &picture, Some(&native)),
            Err(GeometryFailure::NoFace)
        );
        assert_eq!(
            measure(&[face, face], &picture, Some(&native)),
            Err(GeometryFailure::MultipleFaces)
        );
        let mut changed = face;
        changed.x = -0.0001;
        assert_eq!(
            measure(&[changed], &picture, Some(&native)),
            Err(GeometryFailure::Clipped)
        );
        changed = face;
        changed.marks[4].0 = 200.0;
        assert_eq!(
            measure(&[changed], &picture, Some(&native)),
            Err(GeometryFailure::Invalid)
        );
        changed = face;
        changed.marks[0].0 = f32::NAN;
        assert_eq!(
            measure(&[changed], &picture, Some(&native)),
            Err(GeometryFailure::Invalid)
        );
        changed = face;
        changed.marks[1] = changed.marks[0];
        assert_eq!(
            measure(&[changed], &picture, Some(&native)),
            Err(GeometryFailure::Invalid)
        );
    }

    #[test]
    fn signed_yaw_reuses_existing_magnitude_and_nonoverlapping_boundaries() {
        let (_, _, mut face) = fixture(320, 240);
        for nose in [82.0, 94.0, 106.0] {
            face.marks[2].0 = nose;
            assert_eq!(
                signed_yaw(&face.marks).unwrap().abs(),
                facing::yaw_deg(&face.marks).unwrap()
            );
        }
        face.marks[2].0 = 82.0;
        assert!(signed_yaw(&face.marks).unwrap() < 0.0);
        for value in [-15.0, 0.0, 15.0] {
            assert_eq!(classify_yaw(value), Some(Yaw::Front));
        }
        for value in [-40.0, -f32::from_bits(15.0f32.to_bits() + 1)] {
            assert_eq!(classify_yaw(value), Some(Yaw::Left));
        }
        for value in [40.0, f32::from_bits(15.0f32.to_bits() + 1)] {
            assert_eq!(classify_yaw(value), Some(Yaw::Right));
        }
        for value in [
            f32::NAN,
            f32::INFINITY,
            f32::from_bits(40.0f32.to_bits() + 1),
        ] {
            assert_eq!(classify_yaw(value), None);
        }
    }

    #[test]
    fn closer_is_front_only_and_never_rebases_to_a_turned_face() {
        let mut now = Geometry {
            native_eye_pixels: 70.0,
            signed_yaw_deg: 0.0,
            yaw: Yaw::Front,
        };
        assert!(is_closer(50.0, now));
        now.native_eye_pixels = f32::from_bits(70.0f32.to_bits() - 1);
        assert!(!is_closer(50.0, now));
        now.native_eye_pixels = 200.0;
        now.yaw = Yaw::Left;
        now.signed_yaw_deg = -25.0;
        assert!(!is_closer(50.0, now));
        now.yaw = Yaw::Front;
        assert!(!is_closer(50.0, now));
        assert!(!is_closer(f32::NAN, now));
    }
}
