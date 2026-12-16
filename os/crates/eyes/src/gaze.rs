//! Whether a face looks at the lamp: its gaze, from Face Mesh V2's points
//! on a crop cut from the frame at its own size, against the ray to the
//! camera; and the vote over a tracked face's last moment that says it on
//! `humans/faces/tracked`'s `looking` (docs/eyes.md, "Whether a face looks
//! at the lamp").
//!
//! A [`Reader`] turns one look at one face into a gaze ([`Reading`]): its
//! yaw and pitch from straight at the camera. [`HeadIris`] reads the head's
//! pose (the mesh's steady points fitted to MediaPipe's canonical face) and
//! where each iris sits between its eye's corners and lids, through a
//! linear map fitted on MPIIFaceGaze (15 people, three distances;
//! lamp-vision-evals `data/look-at-lamp-20261215/`). [`Fused`] adds the
//! NPU's gaze model (ptgaze's ETH-XGaze ResNet-18, on lamp-npu's `gaze`) on
//! the face's [`patch`], normalised as ETH-XGaze takes it, through a second
//! map; with no answer from the model it reads as [`HeadIris`]. [`Blend`],
//! the eyes' reader, takes [`BLEND_FUSED`] of [`Fused`]'s angle and the rest
//! of [`HeadIris`]'s. On lamp-9e5f's re-record (16 Dec, 180 MPIIFaceGaze
//! photos on a display), held out by person (both maps refit, and the share
//! and line chosen, on the other 14 people, each in turn) it read 89.8% per
//! look, [`HeadIris`] alone 88.4% (its map refit and its line chosen held
//! out; 89.7% at the shipped line, only the map held out) and [`Fused`]
//! alone 87.0%, against 51.4% for `facing`; 93.9% in-sample (docs/eyes.md,
//! "Whether a face looks at the lamp"). Backend won't publish the gaze model to the
//! Store, so a product lamp reads [`HeadIris`] alone ([`Blend`] without the
//! model's answer); the blend runs where `gaze/` is staged. Its maps were
//! fitted on MPIIFaceGaze and its model trained on ETH-XGaze (CC BY-NC-SA
//! 4.0), used under the product owner's direction of 16 Dec to set licences
//! aside for now.
//!
//! The eyes read it on the gaze's own thread after each look
//! (`gaze_worker`). [`Votes`] keeps each passing id's gazes, each at its own
//! look's time ([`Read`]), and says at a look, from the median angle of
//! those of the [`WINDOW_US`] before it, `true` at [`LOOKING_AT_MOST_DEG`]
//! or less and `false` above: one line, which read better on the re-record
//! than a band between two. Nothing is kept past its track: an id gone from
//! a look is forgotten with it. No point, picture or angle is said or
//! journaled; only the vote.
use crate::{faces::Face, picture::Frame};
use std::collections::{HashMap, VecDeque};

/// The mesh's points this reads: Face Mesh V2's 478, x, y and z each.
const LANDMARKS: usize = crate::mesh::LANDMARKS;

/// The steady points (no lips, lids or brows' ends) and where MediaPipe's
/// canonical face has them (`mediapipe/modules/face_geometry/data/
/// canonical_face_model.obj`, Apache-2.0), in the mesh's axes: x to the
/// picture's right, y down, z away from the camera (the model's y and z
/// negated). Point 9 is in twice, as in the fit the map was made with.
const STEADY: [(usize, [f64; 3]); 46] = [
    (1, [0.0, 1.126865, -7.475604]),
    (4, [0.0, 0.463170, -7.586580]),
    (5, [0.0, -0.365669, -7.242870]),
    (6, [0.0, -2.473255, -5.788627]),
    (8, [0.0, -4.019042, -5.284764]),
    (9, [0.0, -4.885979, -5.385258]),
    (10, [0.0, -8.261778, -4.481535]),
    (33, [-4.445859, -2.663991, -3.173422]),
    (133, [-1.856432, -2.585245, -3.757904]),
    (151, [0.0, -6.545390, -5.027311]),
    (152, [0.0, 9.403378, -4.264492]),
    (168, [0.0, -3.271027, -5.236015]),
    (195, [0.0, -1.059413, -6.774605]),
    (197, [0.0, -1.728369, -6.316750]),
    (234, [-7.664182, -0.673132, 2.435867]),
    (263, [4.445859, -2.663991, -3.173422]),
    (362, [1.856432, -2.585245, -3.757904]),
    (454, [7.664182, -0.673132, 2.435867]),
    (127, [-7.743095, -2.364999, 2.005167]),
    (356, [7.743095, -2.364999, 2.005167]),
    (9, [0.0, -4.885979, -5.385258]),
    (2, [0.0, 2.089024, -6.058267]),
    (98, [-1.405627, 1.714196, -5.241087]),
    (327, [1.405627, 1.714196, -5.241087]),
    (21, [-7.087960, -5.434801, -0.099620]),
    (251, [7.087960, -5.434801, -0.099620]),
    (162, [-7.555811, -4.106811, 0.991917]),
    (389, [7.555811, -4.106811, 0.991917]),
    (93, [-7.542244, 1.049282, 2.431321]),
    (323, [7.542244, 1.049282, 2.431321]),
    (132, [-7.270895, 2.890917, 2.252455]),
    (361, [7.270895, 2.890917, 2.252455]),
    (58, [-6.719682, 4.788645, 1.745401]),
    (288, [6.719682, 4.788645, 1.745401]),
    (172, [-5.940524, 6.223629, 0.631468]),
    (397, [5.940524, 6.223629, 0.631468]),
    (136, [-5.085276, 7.178590, -0.714711]),
    (365, [5.085276, 7.178590, -0.714711]),
    (150, [-4.068926, 7.993109, -1.925119]),
    (379, [4.068926, 7.993109, -1.925119]),
    (149, [-3.210651, 8.533278, -2.802001]),
    (378, [3.210651, 8.533278, -2.802001]),
    (148, [-1.292924, 9.295920, -4.094063]),
    (377, [1.292924, 9.295920, -4.094063]),
    (176, [-2.308977, 8.974196, -3.609070]),
    (400, [2.308977, 8.974196, -3.609070]),
];

/// Each eye: its outer and inner corner, upper and lower lid, and iris
/// centre. The eye on the picture's left (the person's right) first.
const EYES: [[usize; 5]; 2] = [[33, 133, 159, 145, 468], [263, 362, 386, 374, 473]];

/// The map from [1, head yaw, head pitch, iris across, iris down from the
/// lids, eyes' opening, iris down from the corners] to the gaze's yaw and
/// pitch in degrees, least squares over MPIIFaceGaze's 13,431 meshed
/// photos (15 people, eyes about 46, 25 and 18 px apart in the 320-across
/// picture) from the frame's own crops. Held out by person the same map
/// reads looking under 10 degrees and away from 20 right on 84.8% (balanced)
/// at the desk's distance.
const MAP: [[f32; 2]; 7] = [
    [1.440_165, 30.026_947],
    [0.799_098, 0.027_405],
    [-0.035_649, 0.155_102],
    [181.439_75, -4.998_141],
    [-6.259_107, -116.598_02],
    [-8.248_824, -34.549_103],
    [-5.226_527, 178.010_65],
];

/// The map from [1, the model's pitch and yaw (degrees, its own camera),
/// then [`MAP`]'s six features] to the gaze's yaw and pitch, least squares
/// over 3,580 MPIIFaceGaze photos with the model on [`patch`]'s
/// normalisation.
const FUSED_MAP: [[f32; 2]; 9] = [
    [-8.260_005, 14.557_239],
    [-0.156_966, -0.397_257],
    [-0.391_302, -0.026_412],
    [0.609_879, 0.034_322],
    [-0.114_529, -0.031_318],
    [115.617_83, -10.693_334],
    [-8.311_063, -114.539_29],
    [10.921_551, -9.974_996],
    [-24.812_224, 146.265_58],
];

/// The gaze model's patch: 224 square, red, green, blue interleaved.
pub const PATCH_SIDE: usize = 224;
pub const PATCH_BYTES: usize = 3 * PATCH_SIDE * PATCH_SIDE;
/// ETH-XGaze's normalised camera: focal 960 px on the 224 patch, the face
/// 0.6 m away.
const NORMAL_FOCAL: f64 = 960.0;
const NORMAL_DISTANCE_M: f64 = 0.6;
/// The face's centre as ETH-XGaze takes it (both eyes' corners and the
/// nose), from the detector's marks: this share of the way from the nose
/// tip to the eyes' middle, on MediaPipe's canonical face.
const CENTRE_TOWARD_EYES: f64 = 0.626;
/// The eyes' middles apart on that face, in metres.
const EYES_APART_M: f64 = 0.063_023;
/// The camera's focal length as a share of the frame's width: its
/// datasheet's 78 degrees across (`docs/hardware.md`). Its error matters
/// little: on MPIIFaceGaze, a focal length 30% off either way moved the
/// fused reader's score by 0.3 points at most (`docs/eyes.md`, "Whether a
/// face looks at the lamp").
pub const FOCAL_SHARE: f64 = 0.617_5;

/// The vote's moment, and how many gazes in it the vote needs.
pub const WINDOW_US: u64 = 1_000_000;
pub const LEAST_READINGS: usize = 2;
/// The median angle that says looking, and the one that says away: the
/// same line, 16 degrees, so a vote is always one or the other. Chosen with
/// [`Blend`]'s share on lamp-9e5f's re-record: with both maps refit and the
/// pair chosen without each held-out person, 0.4 and 16 was the pair most
/// chosen; a band between 15 and 18 that kept the last say read about 1.5
/// points lower there.
pub const LOOKING_AT_MOST_DEG: f32 = 16.0;
pub const AWAY_FROM_DEG: f32 = 16.0;
/// [`Fused`]'s share of [`Blend`]'s angle; [`HeadIris`] has the rest.
pub const BLEND_FUSED: f32 = 0.4;

/// One gaze: how far it turns from the ray to the camera, across (to the
/// picture's right) and down, in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub yaw_deg: f32,
    pub pitch_deg: f32,
}

impl Reading {
    /// The angle between the gaze and the ray to the camera.
    pub fn angle_deg(&self) -> f32 {
        (self.yaw_deg.to_radians().cos() * self.pitch_deg.to_radians().cos())
            .clamp(-1.0, 1.0)
            .acos()
            .to_degrees()
    }
}

/// One look at one face, as a reader may take it: the mesh's points on the
/// frame's own crop (`mesh::crop_full`, x and y in the crop's pixels with
/// the eyes level), the face the detector found, the frame, and the NPU's
/// gaze model's pitch and yaw (radians) on its [`patch`], if it answered.
pub struct Look<'a> {
    pub landmarks: &'a [f32],
    pub face: &'a Face,
    pub frame: &'a Frame,
    pub model: Option<[f32; 2]>,
}

/// A gaze reader: [`Blend`] in the eyes; [`Fused`] and [`HeadIris`] are its
/// parts.
pub trait Reader: Send {
    fn read(&mut self, look: &Look<'_>) -> Option<Reading>;
}

/// The head's pose and the irises, through [`MAP`].
#[derive(Debug, Default)]
pub struct HeadIris;

impl Reader for HeadIris {
    fn read(&mut self, look: &Look<'_>) -> Option<Reading> {
        let x = features(look.landmarks)?;
        through(
            &MAP,
            &[
                1.0,
                x.head_yaw,
                x.head_pitch,
                x.iris_x,
                x.iris_y,
                x.open,
                x.iris_yc,
            ],
        )
    }
}

/// The gaze model's answer and the head and irises together, through
/// [`FUSED_MAP`]; without the model's answer, [`HeadIris`].
#[derive(Debug, Default)]
pub struct Fused;

impl Reader for Fused {
    fn read(&mut self, look: &Look<'_>) -> Option<Reading> {
        let Some([pitch, yaw]) = look.model else {
            return HeadIris.read(look);
        };
        let x = features(look.landmarks)?;
        through(
            &FUSED_MAP,
            &[
                1.0,
                pitch.to_degrees(),
                yaw.to_degrees(),
                x.head_yaw,
                x.head_pitch,
                x.iris_x,
                x.iris_y,
                x.open,
                x.iris_yc,
            ],
        )
    }
}

/// [`BLEND_FUSED`] of [`Fused`]'s angle and the rest of [`HeadIris`]'s, the
/// eyes' reader; with no answer from the model, [`HeadIris`] alone. Only
/// the angle from the ray to the camera is blended: the reading it gives
/// carries that angle as its yaw, its pitch 0, so [`Reading::angle_deg`] is
/// the blend (no direction is said or used).
#[derive(Debug, Default)]
pub struct Blend;

impl Reader for Blend {
    fn read(&mut self, look: &Look<'_>) -> Option<Reading> {
        let head = HeadIris.read(look)?;
        if look.model.is_none() {
            return Some(head);
        }
        let fused = Fused.read(look)?;
        let angle = BLEND_FUSED * fused.angle_deg() + (1.0 - BLEND_FUSED) * head.angle_deg();
        angle.is_finite().then_some(Reading {
            yaw_deg: angle,
            pitch_deg: 0.0,
        })
    }
}

/// A row of inputs through a map's two columns: yaw and pitch.
fn through(map: &[[f32; 2]], row: &[f32]) -> Option<Reading> {
    let at = |column: usize| -> f32 { row.iter().zip(map).map(|(v, m)| v * m[column]).sum() };
    let reading = Reading {
        yaw_deg: at(0),
        pitch_deg: at(1),
    };
    (reading.yaw_deg.is_finite() && reading.pitch_deg.is_finite()).then_some(reading)
}

/// The face's patch for the gaze model, cut from the frame at its own size
/// as ETH-XGaze normalises a face (Zhang et al. 2020, as ptgaze does it):
/// a camera turned to look straight at the face's centre, its x along the
/// eyes, brought to 0.6 m, its picture 224 square at focal 960; red, green
/// and blue bytes interleaved, outside the frame black. The centre and the
/// eyes are the detector's marks (`face`, in the picture's pixels), the
/// distance from how far apart the eyes are, `head_yaw_deg` (the mesh's,
/// [`Features::head_yaw`]) undoing their foreshortening, the camera's focal
/// length [`FOCAL_SHARE`] of the frame's width and its centre the frame's.
/// `None` for a frame that is not its size, or marks on one point.
pub fn patch(frame: &Frame, face: &Face, head_yaw_deg: f32) -> Option<Vec<u8>> {
    let (width, height) = (frame.width, frame.height);
    if width == 0 || height == 0 || frame.rgb.len() != width * height * 3 || frame.scale <= 0.0 {
        return None;
    }
    // A picture pixel's centre, in the frame's pixels (as `mesh::crop_full`).
    let back = |p: f32| f64::from((p + 0.5) / frame.scale - 0.5);
    let mark = |at: usize| [back(face.marks[at].0), back(face.marks[at].1)];
    let (left, right, nose) = (mark(0), mark(1), mark(2));
    let apart = (right[0] - left[0]).hypot(right[1] - left[1]);
    if !apart.is_finite() || apart < 1.0 || !head_yaw_deg.is_finite() {
        return None;
    }
    let focal = FOCAL_SHARE * width as f64;
    let (cx, cy) = (width as f64 / 2.0, height as f64 / 2.0);
    // The ray through a frame pixel, on the plane one focal length away.
    let ray = |p: [f64; 2]| [(p[0] - cx) / focal, (p[1] - cy) / focal, 1.0];
    let middle = [(left[0] + right[0]) / 2.0, (left[1] + right[1]) / 2.0];
    let centre = [
        CENTRE_TOWARD_EYES * middle[0] + (1.0 - CENTRE_TOWARD_EYES) * nose[0],
        CENTRE_TOWARD_EYES * middle[1] + (1.0 - CENTRE_TOWARD_EYES) * nose[1],
    ];
    let turned = f64::from(head_yaw_deg).to_radians().cos().max(0.3);
    let distance = focal * EYES_APART_M * turned / apart;
    let z = unit(ray(centre))?;
    let (l, r) = (ray(left), ray(right));
    let along = unit([r[0] - l[0], r[1] - l[1], r[2] - l[2]])?;
    let y = unit(cross(z, along))?;
    let x = unit(cross(y, z))?;
    // Frame pixel to patch pixel: the normalised camera, the distance, the
    // turn, the camera's own inverse.
    let (middle_px, near) = (PATCH_SIDE as f64 / 2.0, NORMAL_DISTANCE_M / distance);
    let to_patch = multiply(
        multiply(
            // The normalised camera times the scale that brings the face
            // to the normalised distance.
            [
                [NORMAL_FOCAL, 0.0, middle_px * near],
                [0.0, NORMAL_FOCAL, middle_px * near],
                [0.0, 0.0, near],
            ],
            [x, y, z],
        ),
        [
            [1.0 / focal, 0.0, -cx / focal],
            [0.0, 1.0 / focal, -cy / focal],
            [0.0, 0.0, 1.0],
        ],
    );
    let from_patch = inverse(to_patch)?;
    let mut out = vec![0u8; PATCH_BYTES];
    for v in 0..PATCH_SIDE {
        for u in 0..PATCH_SIDE {
            let p = [u as f64, v as f64, 1.0];
            let q = [0, 1, 2].map(|row| (0..3).map(|k| from_patch[row][k] * p[k]).sum::<f64>());
            if q[2].abs() < 1e-12 {
                continue;
            }
            let (fx, fy) = (q[0] / q[2], q[1] / q[2]);
            if !(0.0..=(width - 1) as f64).contains(&fx)
                || !(0.0..=(height - 1) as f64).contains(&fy)
            {
                continue;
            }
            let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
            let (x1, y1) = ((x0 + 1).min(width - 1), (y0 + 1).min(height - 1));
            let (dx, dy) = (fx - x0 as f64, fy - y0 as f64);
            let at = |x: usize, y: usize, colour: usize| {
                f64::from(frame.rgb[(y * width + x) * 3 + colour])
            };
            for colour in 0..3 {
                let value = at(x0, y0, colour) * (1.0 - dx) * (1.0 - dy)
                    + at(x1, y0, colour) * dx * (1.0 - dy)
                    + at(x0, y1, colour) * (1.0 - dx) * dy
                    + at(x1, y1, colour) * dx * dy;
                out[(v * PATCH_SIDE + u) * 3 + colour] = value.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Some(out)
}

fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (length.is_finite() && length > 1e-12).then(|| v.map(|x| x / length))
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn multiply(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0; 3]; 3];
    for (row, out_row) in out.iter_mut().enumerate() {
        for (column, value) in out_row.iter_mut().enumerate() {
            *value = (0..3).map(|k| a[row][k] * b[k][column]).sum();
        }
    }
    out
}

fn inverse(m: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let cofactor = |r: usize, c: usize| {
        let (r0, r1) = ((r + 1) % 3, (r + 2) % 3);
        let (c0, c1) = ((c + 1) % 3, (c + 2) % 3);
        m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0]
    };
    let determinant = (0..3).map(|c| m[0][c] * cofactor(0, c)).sum::<f64>();
    if !determinant.is_finite() || determinant.abs() < 1e-15 {
        return None;
    }
    let mut out = [[0.0; 3]; 3];
    for (r, row) in out.iter_mut().enumerate() {
        for (c, value) in row.iter_mut().enumerate() {
            *value = cofactor(c, r) / determinant;
        }
    }
    Some(out)
}

/// What [`HeadIris`] reads from the points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Features {
    /// The head's forward, across and down from the camera, in degrees.
    pub head_yaw: f32,
    pub head_pitch: f32,
    /// Both irises from their eye's middle, across (to the picture's right)
    /// and down from the lids' middle, as shares of the eye's width; down
    /// from the corners' line; and the lids' opening.
    pub iris_x: f32,
    pub iris_y: f32,
    pub open: f32,
    pub iris_yc: f32,
}

/// The features of one mesh's points; `None` if they are not all there,
/// not numbers, or an eye has no width.
pub fn features(landmarks: &[f32]) -> Option<Features> {
    if landmarks.len() != LANDMARKS * 3 || landmarks.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let point = |at: usize| {
        [
            landmarks[at * 3],
            landmarks[at * 3 + 1],
            landmarks[at * 3 + 2],
        ]
    };
    let (head_yaw, head_pitch) = head_pose(&point)?;
    let (left, right) = (point(EYES[0][0]), point(EYES[1][0]));
    let line = [right[0] - left[0], right[1] - left[1]];
    let length = line[0].hypot(line[1]);
    if length < 1e-6 {
        return None;
    }
    let across = [line[0] / length, line[1] / length];
    // Down: the eye line turned a quarter clockwise in the picture.
    let down = [-across[1], across[0]];
    let dot = |a: [f32; 2], b: [f32; 2]| a[0] * b[0] + a[1] * b[1];
    let mut sums = [0.0f32; 4];
    for [outer, inner, upper, lower, iris] in EYES {
        let [o, i, u, l, c] = [outer, inner, upper, lower, iris].map(|at| {
            let p = point(at);
            [p[0], p[1]]
        });
        let width = (i[0] - o[0]).hypot(i[1] - o[1]);
        if width < 1e-6 {
            return None;
        }
        let middle = [(o[0] + i[0]) / 2.0, (o[1] + i[1]) / 2.0];
        let lids = [(u[0] + l[0]) / 2.0, (u[1] + l[1]) / 2.0];
        let from_middle = [c[0] - middle[0], c[1] - middle[1]];
        sums[0] += dot(from_middle, across) / width;
        sums[1] += dot([c[0] - lids[0], c[1] - lids[1]], down) / width;
        sums[2] += (u[0] - l[0]).hypot(u[1] - l[1]) / width;
        sums[3] += dot(from_middle, down) / width;
    }
    Some(Features {
        head_yaw,
        head_pitch,
        iris_x: sums[0] / 2.0,
        iris_y: sums[1] / 2.0,
        open: sums[2] / 2.0,
        iris_yc: sums[3] / 2.0,
    })
}

/// The head's forward as yaw and pitch from the camera's axis, in degrees:
/// the rotation taking the canonical face's steady points to the mesh's
/// (Horn's quaternion, the least-squares rotation), applied to the
/// canonical face's forward (0, 0, -1).
fn head_pose(point: &impl Fn(usize) -> [f32; 3]) -> Option<(f32, f32)> {
    let count = STEADY.len() as f64;
    let mut model_mean = [0.0f64; 3];
    let mut mesh_mean = [0.0f64; 3];
    for (at, model) in STEADY {
        let p = point(at);
        for axis in 0..3 {
            model_mean[axis] += model[axis] / count;
            mesh_mean[axis] += f64::from(p[axis]) / count;
        }
    }
    // The cross-covariance of the two point sets, model by mesh.
    let mut s = [[0.0f64; 3]; 3];
    for (at, model) in STEADY {
        let p = point(at);
        for (row, line) in s.iter_mut().enumerate() {
            let from_model = model[row] - model_mean[row];
            for (column, value) in line.iter_mut().enumerate() {
                *value += from_model * (f64::from(p[column]) - mesh_mean[column]);
            }
        }
    }
    let [[sxx, sxy, sxz], [syx, syy, syz], [szx, szy, szz]] = s;
    let n = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let [w, x, y, z] = largest_eigenvector(n)?;
    // The rotation's third column, negated: where the canonical forward goes.
    let forward = [
        -(2.0 * (x * z + w * y)),
        -(2.0 * (y * z - w * x)),
        -(1.0 - 2.0 * (x * x + y * y)),
    ];
    let yaw = forward[0].atan2(-forward[2]).to_degrees();
    let pitch = forward[1].clamp(-1.0, 1.0).asin().to_degrees();
    (yaw.is_finite() && pitch.is_finite()).then_some((yaw as f32, pitch as f32))
}

/// The unit eigenvector of a symmetric 4x4 matrix's largest eigenvalue, by
/// Jacobi's rotations; `None` for a matrix that is not numbers.
fn largest_eigenvector(mut a: [[f64; 4]; 4]) -> Option<[f64; 4]> {
    if a.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let mut v = [[0.0f64; 4]; 4];
    for (i, row) in v.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _ in 0..64 {
        let off: f64 = (0..4)
            .flat_map(|i| (0..4).filter(move |&j| j != i).map(move |j| (i, j)))
            .map(|(i, j)| a[i][j] * a[i][j])
            .sum();
        if off < 1e-24 {
            break;
        }
        for p in 0..4 {
            for q in p + 1..4 {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in a.iter_mut() {
                    let (akp, akq) = (row[p], row[q]);
                    row[p] = c * akp - s * akq;
                    row[q] = s * akp + c * akq;
                }
                let (row_p, row_q) = (a[p], a[q]);
                a[p] = std::array::from_fn(|k| c * row_p[k] - s * row_q[k]);
                a[q] = std::array::from_fn(|k| s * row_p[k] + c * row_q[k]);
                for row in v.iter_mut() {
                    let (vkp, vkq) = (row[p], row[q]);
                    row[p] = c * vkp - s * vkq;
                    row[q] = s * vkp + c * vkq;
                }
            }
        }
    }
    let best = (0..4).max_by(|&i, &j| a[i][i].total_cmp(&a[j][j]))?;
    let vector = [v[0][best], v[1][best], v[2][best], v[3][best]];
    let norm = vector.iter().map(|x| x * x).sum::<f64>().sqrt();
    (norm > 1e-12).then(|| vector.map(|x| x / norm))
}

/// Each tracked face's gazes of the last [`WINDOW_US`], by passing id.
#[derive(Debug, Default)]
pub struct Votes {
    kept: HashMap<u32, VecDeque<(u64, f32)>>,
}

impl Votes {
    /// A gaze read of the face with passing id `id`, at `at_us` (the look's
    /// time; the gaze worker answers a look or so later). Not a number: none.
    pub fn saw(&mut self, read: &Read) {
        if !read.angle_deg.is_finite() {
            return;
        }
        let window = self.kept.entry(read.id).or_default();
        window.push_back((read.at_us, read.angle_deg));
        // In the look's order, so the oldest goes first.
        window.make_contiguous().sort_by_key(|(at, _)| *at);
    }

    /// Whether the face with passing id `id` looks at the lamp at `now_us`:
    /// the median of its gazes of the [`WINDOW_US`] before, `None` with
    /// fewer than [`LEAST_READINGS`] (with [`LOOKING_AT_MOST_DEG`] and
    /// [`AWAY_FROM_DEG`] one line, never between them).
    pub fn looking(&self, id: u32, now_us: u64) -> Option<bool> {
        let window = self.kept.get(&id)?;
        let mut angles: Vec<f32> = window
            .iter()
            .filter(|(at, _)| *at <= now_us && now_us - *at <= WINDOW_US)
            .map(|(_, angle)| *angle)
            .collect();
        if angles.len() < LEAST_READINGS {
            return None;
        }
        angles.sort_by(f32::total_cmp);
        let half = angles.len() / 2;
        let median = if angles.len() % 2 == 1 {
            angles[half]
        } else {
            (angles[half - 1] + angles[half]) / 2.0
        };
        if median <= LOOKING_AT_MOST_DEG {
            Some(true)
        } else if median >= AWAY_FROM_DEG {
            Some(false)
        } else {
            None
        }
    }

    /// Only these ids are in view at `now_us`: every other track's gazes
    /// go, and every gaze older than the window.
    pub fn keep_only(&mut self, ids: &[u32], now_us: u64) {
        self.kept.retain(|id, _| ids.contains(id));
        for window in self.kept.values_mut() {
            while window
                .front()
                .is_some_and(|(at, _)| now_us.saturating_sub(*at) > WINDOW_US)
            {
                window.pop_front();
            }
        }
    }
}

/// One gaze the gaze worker read: the face's passing id, its look's time and
/// the gaze's angle from the ray to the camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Read {
    pub id: u32,
    pub at_us: u64,
    pub angle_deg: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lids, which the steady points leave out, where the canonical
    /// face has them (the mesh's axes).
    const LIDS: [(usize, [f64; 3]); 4] = [
        (159, [-3.177186, -2.964136, -3.876973]),
        (145, [-3.177186, -2.294265, -3.775704]),
        (386, [3.177186, -2.964136, -3.876973]),
        (374, [3.177186, -2.294265, -3.775704]),
    ];

    /// The canonical face turned by `yaw` and `pitch` degrees (its forward
    /// to the picture's right and down), 10 crop pixels a model unit, about
    /// the crop's middle; each iris at its eye's middle moved by `iris`
    /// shares of the eye's width (across, down). Points the reader does not
    /// read are left at the middle.
    fn mesh(yaw: f32, pitch: f32, iris: (f32, f32)) -> Vec<f32> {
        let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
        // Forward (0, 0, -1) turned to (sin yaw cos pitch, sin pitch, -cos yaw cos pitch).
        let turn = |p: [f32; 3]| -> [f32; 3] {
            // Pitch about x (down positive for the forward), then yaw about y.
            let (x, y, z) = (p[0], p[1], p[2]);
            let (y1, z1) = (
                y * pitch.cos() - z * pitch.sin(),
                y * pitch.sin() + z * pitch.cos(),
            );
            let (x2, z2) = (
                x * yaw.cos() - z1 * yaw.sin(),
                x * yaw.sin() + z1 * yaw.cos(),
            );
            [128.0 + 10.0 * x2, 128.0 + 10.0 * y1, 10.0 * z2]
        };
        let mut out = vec![128.0f32; LANDMARKS * 3];
        for (at, model) in STEADY.iter().chain(LIDS.iter()) {
            out[at * 3..at * 3 + 3].copy_from_slice(&turn(model.map(|v| v as f32)));
        }
        for [outer, inner, _, _, centre] in EYES {
            let p = |at: usize| [out[at * 3], out[at * 3 + 1]];
            let (o, i) = (p(outer), p(inner));
            let width = (i[0] - o[0]).hypot(i[1] - o[1]);
            out[centre * 3] = (o[0] + i[0]) / 2.0 + iris.0 * width;
            out[centre * 3 + 1] = (o[1] + i[1]) / 2.0 + iris.1 * width;
        }
        out
    }

    #[test]
    fn the_head_pose_is_the_turn_given_to_the_canonical_face() {
        let level = features(&mesh(0.0, 0.0, (0.0, 0.0))).unwrap();
        assert!(
            level.head_yaw.abs() < 0.01 && level.head_pitch.abs() < 0.01,
            "{level:?}"
        );
        for (yaw, pitch) in [(20.0, 0.0), (-25.0, 5.0), (10.0, -15.0), (0.0, 30.0)] {
            let x = features(&mesh(yaw, pitch, (0.0, 0.0))).unwrap();
            assert!((x.head_yaw - yaw).abs() < 0.05, "{yaw} {pitch}: {x:?}");
            assert!((x.head_pitch - pitch).abs() < 0.05, "{yaw} {pitch}: {x:?}");
        }
    }

    #[test]
    fn the_irises_are_read_as_shares_of_the_eyes_width() {
        let centred = features(&mesh(0.0, 0.0, (0.0, 0.0))).unwrap();
        assert!(centred.iris_x.abs() < 1e-4, "{centred:?}");
        let right = features(&mesh(0.0, 0.0, (0.1, 0.0))).unwrap();
        assert!((right.iris_x - 0.1).abs() < 1e-4, "{right:?}");
        let down = features(&mesh(0.0, 0.0, (0.0, 0.05))).unwrap();
        assert!(
            down.iris_yc > centred.iris_yc + 0.04,
            "{down:?} {centred:?}"
        );
        assert!(down.iris_y > centred.iris_y + 0.04, "{down:?} {centred:?}");
    }

    #[test]
    fn eyes_moved_to_one_side_turn_the_gaze_that_way() {
        let frame = Frame {
            rgb: Vec::new(),
            width: 0,
            height: 0,
            scale: 1.0,
        };
        let face = Face {
            score: 0.9,
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
            marks: [(0.0, 0.0); 5],
        };
        let read = |landmarks: &[f32]| {
            HeadIris
                .read(&Look {
                    landmarks,
                    face: &face,
                    frame: &frame,
                    model: None,
                })
                .unwrap()
        };
        let ahead = read(&mesh(0.0, 0.0, (0.0, 0.0)));
        let right = read(&mesh(0.0, 0.0, (0.08, 0.0)));
        let left = read(&mesh(0.0, 0.0, (-0.08, 0.0)));
        assert!(right.yaw_deg > ahead.yaw_deg + 10.0, "{right:?} {ahead:?}");
        assert!(left.yaw_deg < ahead.yaw_deg - 10.0, "{left:?} {ahead:?}");
        // The head turned: so is the gaze, by about as much.
        let turned = read(&mesh(20.0, 0.0, (0.0, 0.0)));
        assert!(
            (turned.yaw_deg - ahead.yaw_deg - 16.0).abs() < 2.0,
            "{turned:?}"
        );
        // The same features as the fit's Python reads them
        // (data/look-at-lamp-20261215/offline/analyse.py), for this face.
        let x = features(&mesh(12.0, -6.0, (0.05, -0.02))).unwrap();
        assert!(
            (x.head_yaw - 12.0).abs() < 0.05 && (x.head_pitch + 6.0).abs() < 0.05,
            "{x:?}"
        );
        // Points missing or not numbers: no reading.
        assert!(features(&[0.0; 10]).is_none());
        let mut broken = mesh(0.0, 0.0, (0.0, 0.0));
        broken[468 * 3] = f32::NAN;
        assert!(features(&broken).is_none());
        assert!(
            (Reading {
                yaw_deg: 6.0,
                pitch_deg: 8.0
            }
            .angle_deg()
                - 9.98)
                .abs()
                < 0.05
        );
    }

    #[test]
    fn the_model_joins_the_mesh_and_without_it_the_mesh_reads_alone() {
        let frame = Frame {
            rgb: Vec::new(),
            width: 0,
            height: 0,
            scale: 1.0,
        };
        let face = Face {
            score: 0.9,
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
            marks: [(0.0, 0.0); 5],
        };
        let landmarks = mesh(5.0, 0.0, (0.02, 0.0));
        let look = |model| Look {
            landmarks: &landmarks,
            face: &face,
            frame: &frame,
            model,
        };
        assert_eq!(Fused.read(&look(None)), HeadIris.read(&look(None)));
        // The model seeing the gaze further to one side moves the reading
        // that way: its yaw is the picture's left positive, the gaze's right.
        let ahead = Fused.read(&look(Some([0.0, 0.0]))).unwrap();
        let aside = Fused
            .read(&look(Some([0.0, (-20.0f32).to_radians()])))
            .unwrap();
        assert!(aside.yaw_deg > ahead.yaw_deg + 5.0, "{aside:?} {ahead:?}");
        // A model's angle that is not a number is no reading.
        assert_eq!(Fused.read(&look(Some([f32::NAN, 0.0]))), None);
        // The blend: the mesh alone without the model, else 0.4 of the fused
        // angle and 0.6 of the mesh's.
        assert_eq!(Blend.read(&look(None)), HeadIris.read(&look(None)));
        let head = HeadIris.read(&look(None)).unwrap().angle_deg();
        let fused = Fused.read(&look(Some([0.1, -0.2]))).unwrap().angle_deg();
        let blend = Blend.read(&look(Some([0.1, -0.2]))).unwrap();
        assert!(
            (blend.angle_deg() - (0.4 * fused + 0.6 * head)).abs() < 1e-3,
            "{blend:?} {fused} {head}"
        );
        assert_eq!(Blend.read(&look(Some([f32::NAN, 0.0]))), None);
    }

    /// A frame with one bright spot at the face's centre: the patch has it
    /// at its own middle, the face at the normalised distance.
    #[test]
    fn the_patch_looks_straight_at_the_faces_centre() {
        let (width, height) = (1280, 960);
        let mut rgb = vec![0u8; width * height * 3];
        // The face, in the picture's pixels at a quarter of the frame: eyes
        // 20 px apart, the nose below them.
        let scale = 0.25f32;
        let marks = [
            (150.0, 100.0),
            (170.0, 100.0),
            (160.0, 112.0),
            (152.0, 122.0),
            (168.0, 122.0),
        ];
        let back = |p: f32| ((p + 0.5) / scale - 0.5) as f64;
        let centre = (
            0.626 * back(160.0) + 0.374 * back(160.0),
            0.626 * back(100.0) + 0.374 * back(112.0),
        );
        for dy in -2i64..=2 {
            for dx in -2i64..=2 {
                let (x, y) = (
                    (centre.0.round() as i64 + dx) as usize,
                    (centre.1.round() as i64 + dy) as usize,
                );
                rgb[(y * width + x) * 3..(y * width + x) * 3 + 3].copy_from_slice(&[255, 255, 255]);
            }
        }
        let frame = Frame {
            rgb,
            width,
            height,
            scale,
        };
        let face = Face {
            score: 0.9,
            x: 140.0,
            y: 85.0,
            width: 40.0,
            height: 50.0,
            marks,
        };
        let cut = patch(&frame, &face, 0.0).unwrap();
        assert_eq!(cut.len(), PATCH_BYTES);
        let bright: Vec<(usize, usize)> = (0..PATCH_SIDE * PATCH_SIDE)
            .filter(|at| cut[at * 3] > 128)
            .map(|at| (at % PATCH_SIDE, at / PATCH_SIDE))
            .collect();
        assert!(!bright.is_empty());
        let mean = |f: fn(&(usize, usize)) -> usize| {
            bright.iter().map(f).sum::<usize>() as f64 / bright.len() as f64
        };
        let (u, v) = (mean(|p| p.0), mean(|p| p.1));
        assert!(
            (u - 112.0).abs() < 1.0 && (v - 112.0).abs() < 1.0,
            "{u} {v}"
        );
        // The 5-pixel spot, the face 0.62 m away at focal 790, is about
        // 960 / 790 * 0.62 / 0.6 = 1.26 times as wide on the patch.
        let across = bright.iter().map(|p| p.0).max().unwrap()
            - bright.iter().map(|p| p.0).min().unwrap()
            + 1;
        assert!((5..=8).contains(&across), "{across}");
        // Marks on one point, or a frame not its size: no patch.
        let mut flat = face;
        flat.marks[1] = flat.marks[0];
        assert!(patch(&frame, &flat, 0.0).is_none());
        let empty = Frame {
            rgb: Vec::new(),
            width,
            height,
            scale,
        };
        assert!(patch(&empty, &face, 0.0).is_none());
    }

    #[test]
    fn the_vote_is_the_median_of_the_moment_at_one_line() {
        const MS: u64 = 1_000;
        let mut votes = Votes::default();
        let saw = |votes: &mut Votes, id: u32, angle: f32, at_ms: u64| {
            votes.saw(&Read {
                id,
                at_us: at_ms * MS,
                angle_deg: angle,
            });
        };
        saw(&mut votes, 1, 5.0, 0);
        // One gaze is too few.
        assert_eq!(votes.looking(1, 0), None);
        saw(&mut votes, 1, 30.0, 250);
        saw(&mut votes, 1, 6.0, 500);
        // Median 6: looking, a glance away not enough to say otherwise.
        assert_eq!(votes.looking(1, 500 * MS), Some(true));
        saw(&mut votes, 1, 25.0, 750);
        saw(&mut votes, 1, 22.0, 1_000);
        // 5, 6, 22, 25 and 30 within the second: median 22, away.
        assert_eq!(votes.looking(1, 1_000 * MS), Some(false));
        // A gaze read late (the worker's) counts at its own look's time.
        saw(&mut votes, 1, 12.0, 1_700);
        saw(&mut votes, 1, 14.0, 1_600);
        // 25, 22, 14, 12 within the second before 1.7 s: median 18, away.
        assert_eq!(votes.looking(1, 1_700 * MS), Some(false));
        saw(&mut votes, 1, 14.0, 2_100);
        // 14, 12, 14: median 14, under the line at 16: looking.
        assert_eq!(votes.looking(1, 2_100 * MS), Some(true));
        saw(&mut votes, 1, 17.0, 2_300);
        saw(&mut votes, 1, 18.0, 2_500);
        // 14, 12, 14, 17 and 18: median 14, looking; then 12, 14, 17, 18
        // and 19: median 17, away. No band: always one or the other.
        assert_eq!(votes.looking(1, 2_500 * MS), Some(true));
        saw(&mut votes, 1, 19.0, 2_650);
        assert_eq!(votes.looking(1, 2_650 * MS), Some(false));
        // A second with no gaze read: too few.
        assert_eq!(votes.looking(1, 3_700 * MS), None);
        // Another face's gazes are its own; a track gone is forgotten, and
        // so is a gaze older than the window.
        saw(&mut votes, 2, 3.0, 3_700);
        saw(&mut votes, 2, 4.0, 3_800);
        assert_eq!(votes.looking(2, 3_800 * MS), Some(true));
        votes.keep_only(&[1], 3_900 * MS);
        assert_eq!(votes.looking(2, 3_900 * MS), None);
        assert!(votes.kept.get(&1).is_some_and(|window| window.is_empty()));
        // A reading that is not a number is no reading.
        saw(&mut votes, 3, f32::NAN, 0);
        saw(&mut votes, 3, f32::NAN, 10);
        assert_eq!(votes.looking(3, 10 * MS), None);
    }
}
