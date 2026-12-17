//! The crops a row at a time (`crop_with`) against the pixel-at-a-time cut
//! they replaced (`reference`, kept here as it was): the same floats to the
//! bit for every reader the eyes cut through (the look's picture, the frame
//! at its own size, a region's pixels as they are and as the picture
//! takes them), on frames of odd sizes, at every scale a frame is shrunk
//! by, for faces at the frame's edges, half and wholly out of it, tiny,
//! larger than the frame and turned every way.
use super::*;

/// The cut as it was before the rows (#11447's base): one pixel at a time.
fn reference(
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
    for row in 0..SIDE {
        for column in 0..SIDE {
            let (p, q) = (
                (column as f32 + 0.5) * step - side / 2.0,
                (row as f32 + 0.5) * step - side / 2.0,
            );
            let (u, v) = (centre.0 + p * cos - q * sin, centre.1 + p * sin + q * cos);
            if u < 0.0 || v < 0.0 || u > (filled_x - 1) as f32 || v > (filled_y - 1) as f32 {
                continue;
            }
            let (u0, v0) = (u.floor() as usize, v.floor() as usize);
            let (u1, v1) = ((u0 + 1).min(filled_x - 1), (v0 + 1).min(filled_y - 1));
            let (du, dv) = (u - u0 as f32, v - v0 as f32);
            for colour in 0..3 {
                let value = at(colour, u0, v0) * (1.0 - du) * (1.0 - dv)
                    + at(colour, u1, v0) * du * (1.0 - dv)
                    + at(colour, u0, v1) * (1.0 - du) * dv
                    + at(colour, u1, v1) * du * dv;
                out[(row * SIDE + column) * 3 + colour] = value / 255.0;
            }
        }
    }
    Some(out)
}

/// The same answer: both none, or the same floats to the bit (a NaN the
/// same NaN).
fn same(got: Option<Vec<f32>>, want: Option<Vec<f32>>, what: &str) {
    match (got, want) {
        (None, None) => {}
        (Some(got), Some(want)) => {
            assert_eq!(got.len(), want.len(), "{what}");
            for (at, (g, w)) in got.iter().zip(&want).enumerate() {
                assert!(
                    g.to_bits() == w.to_bits() || (g.is_nan() && w.is_nan()),
                    "{what}: value {at}: {g} against {w}"
                );
            }
        }
        (got, want) => panic!("{what}: {:?} against {:?}", got.is_some(), want.is_some()),
    }
}

/// Made-up bytes, the same every run.
fn bytes(count: usize, seed: u32) -> Vec<u8> {
    let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
    (0..count)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect()
}

/// Made-up numbers in `[low, high)`, the same every run.
struct Made(u64);

impl Made {
    fn next(&mut self, low: f32, high: f32) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * ((self.0 >> 40) as f32 / (1u64 << 24) as f32)
    }
}

/// A face's box at `(x, y)`, `width` by `height`, its eyes `apart` and
/// turned by `degrees` about the box's upper middle.
fn face(x: f32, y: f32, width: f32, height: f32, apart: f32, degrees: f32) -> Face {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (cx, cy) = (x + width / 2.0, y + height * 0.4);
    let half = apart / 2.0;
    Face {
        score: 0.9,
        x,
        y,
        width,
        height,
        marks: [
            (cx - half * cos, cy - half * sin),
            (cx + half * cos, cy + half * sin),
            (cx, cy),
            (cx, cy),
            (cx, cy),
        ],
    }
}

/// Faces for a frame `size` across and down: made-up ones anywhere from
/// well outside it to its middle, tiny to twice its size, turned every way;
/// and the edges' own cases.
fn faces(size: (usize, usize), seed: u64, count: usize) -> Vec<Face> {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let mut made = Made(seed);
    let mut all: Vec<Face> = (0..count)
        .map(|_| {
            let width = made.next(0.05, 2.0 * w.max(h));
            let height = width * made.next(0.6, 1.6);
            face(
                made.next(-1.2 * w, 1.2 * w),
                made.next(-1.2 * h, 1.2 * h),
                width,
                height,
                width * made.next(0.05, 0.6),
                made.next(-180.0, 180.0),
            )
        })
        .collect();
    all.extend([
        // The whole frame, level and on whole pixels.
        face(0.0, 0.0, w, h, w / 3.0, 0.0),
        // At each corner, half out.
        face(-w / 8.0, -h / 8.0, w / 4.0, h / 4.0, w / 12.0, 30.0),
        face(w - w / 8.0, h - h / 8.0, w / 4.0, h / 4.0, w / 12.0, -60.0),
        // Wholly out, past the right and below.
        face(2.0 * w, h / 2.0, w / 4.0, h / 4.0, w / 12.0, 10.0),
        face(w / 2.0, 3.0 * h, w / 4.0, h / 4.0, w / 12.0, 10.0),
        // Upside down, and a quarter turn.
        face(w / 4.0, h / 4.0, w / 3.0, h / 3.0, w / 9.0, 180.0),
        face(w / 4.0, h / 4.0, w / 3.0, h / 3.0, w / 9.0, 90.0),
        // Level on whole pixels, a step of 0.75 from a centre at .625: a
        // sample lands exactly on the frame's last column and row (taken),
        // and on whole pixels all along.
        face(w - 65.375, h - 65.375, 128.0, 128.0, 40.0, 0.0),
        // A tenth of a pixel, and eyes on one point (none).
        face(w / 2.0, h / 2.0, 0.1, 0.1, 0.05, 0.0),
        face(w / 2.0, h / 2.0, w / 4.0, h / 4.0, 0.0, 0.0),
        // A box at no place at all: the eyes are fine, its corner is not.
        Face {
            x: f32::NAN,
            ..face(w / 2.0, h / 2.0, w / 4.0, h / 4.0, w / 12.0, 0.0)
        },
    ]);
    all
}

/// Frames as the eyes meet them and odd ones: the camera's 1280 by 960, a
/// 640 by 480, odd sizes either side of the picture's, one pixel and a
/// sliver.
const SIZES: [(usize, usize); 7] = [
    (1280, 960),
    (640, 480),
    (1279, 961),
    (333, 217),
    (17, 5),
    (2, 3),
    (1, 1),
];

/// The look's picture (`crop`) and the frame at its own size, at the scale
/// the eyes shrink it by and at others (`crop_full`).
#[test]
fn the_picture_and_the_frame_cut_by_rows_are_the_same_floats() {
    for (k, &(width, height)) in SIZES.iter().enumerate() {
        let rgb = bytes(width * height * 3, k as u32 + 1);
        let picture = Picture::from_rgb(&rgb, width, height).unwrap();
        let plane = WIDTH * HEIGHT;
        let fitted = crate::picture::fit_scale(width, height);
        for (n, face) in faces(picture.filled, k as u64 + 7, 6).iter().enumerate() {
            let at = |colour: usize, u: usize, v: usize| {
                picture.planes[(2 - colour) * plane + v * WIDTH + u]
            };
            same(
                crop_with(face, picture.filled, at),
                reference(face, picture.filled, at),
                &format!("picture {width}x{height}, face {n}"),
            );
            for scale in [fitted, 1.0, 0.5, 0.25, 1.0 / 6.0] {
                let frame = Frame {
                    rgb: rgb.clone(),
                    width,
                    height,
                    scale,
                };
                let full = to_frame(face, scale);
                same(
                    crop_full(&frame, face),
                    reference(&full, (width, height), |colour, u, v| {
                        f32::from(rgb[(v * width + u) * 3 + colour])
                    }),
                    &format!("frame {width}x{height} at {scale}, face {n}"),
                );
            }
        }
    }
}

/// A region's own pixels (`crop_full_region`) and the picture's pixels read
/// through it (`crop_region`): partial regions, black outside them.
#[test]
fn a_regions_crops_cut_by_rows_are_the_same_floats() {
    for (k, &(width, height)) in SIZES.iter().enumerate() {
        let mut made = Made(k as u64 + 99);
        for r in 0..3 {
            let x0 = (made.next(0.0, 0.6) * width as f32) as usize;
            let y0 = (made.next(0.0, 0.6) * height as f32) as usize;
            let rw = ((made.next(0.2, 1.0) * (width - x0) as f32) as usize).max(1);
            let rh = ((made.next(0.2, 1.0) * (height - y0) as f32) as usize).max(1);
            let region = Region {
                rgb: bytes(rw * rh * 3, (k * 10 + r) as u32),
                x0,
                y0,
                width: rw,
                height: rh,
                frame: (width, height),
                scale: crate::picture::fit_scale(width, height),
            };
            let filled = (
                ((width as f32 * region.scale).round() as usize).max(1),
                ((height as f32 * region.scale).round() as usize).max(1),
            );
            for (n, face) in faces(filled, (k * 10 + r) as u64, 4).iter().enumerate() {
                same(
                    crop_region(&region, filled, face),
                    reference(face, filled, |colour, u, v| region.nearest(colour, u, v)),
                    &format!("region of {width}x{height} as the picture, face {n}"),
                );
                same(
                    crop_full_region(&region, face),
                    reference(
                        &to_frame(face, region.scale),
                        region.frame,
                        |colour, u, v| region.at(colour, u, v),
                    ),
                    &format!("region of {width}x{height}, face {n}"),
                );
            }
        }
    }
}

/// With nothing to read (an empty frame) the crop is black, where the
/// pixel-at-a-time cut would have read past it.
#[test]
fn an_empty_frame_cuts_black() {
    let face = face(0.0, 0.0, 10.0, 10.0, 4.0, 0.0);
    let black = crop_with(&face, (0, 0), |_, _, _| unreachable!("nothing to read"));
    assert_eq!(black, Some(vec![0.0; SIDE * SIDE * 3]));
    assert_eq!(
        crop_with(&face, (5, 0), |_, _, _| unreachable!("nothing to read")),
        black
    );
}
