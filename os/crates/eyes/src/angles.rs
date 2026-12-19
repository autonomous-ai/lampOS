//! Face photos from four angles at setup (`PAI_FACE_ANGLES`, eyes.md,
//! "Four angles"): which pose a face is in, one angle's capture of up to
//! three frames, the captures waiting for the owner's choice, their
//! preview for the app, and the pictures kept beside the people file.
//!
//! The poses reuse what the eyes already read from YuNet's five marks: the
//! required-face trial's signed yaw and its front and side bins
//! ([`crate::required_face::trial`]), and the head's pitch
//! ([`crate::facing::pitch_deg`]). Nothing here is a new model.
//!
//! A kept frame is its print and the 112 by 112 face it was read from
//! (`who::align`/`align_full`), written as a PNG of mode 0600 under the
//! eyes' own folder (`faces/<person id>/<angle>-<n>.png`) only once the
//! person is remembered. The preview is a head crop made once per capture
//! for the owner's app, held in memory only until the capture is kept or
//! dropped.
use crate::faces::Face;
use crate::facing;
use crate::picture::{Frame, HEIGHT, Picture, WIDTH};
use crate::required_face::trial;
use crate::who::SIDE;
use pai_msgs::face_angles::{
    Angle, MOST_FRAMES, PREVIEW_QUALITY, PREVIEW_SIDE, SEEK_MS, capture_id_ok,
};
use pai_msgs::required_face::Yaw;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// A head bowed at least this far down, in [`facing::pitch_deg`]'s degrees
/// (positive down), is the down angle, as over a laptop. **To be set on a
/// lamp** (lamp-e82d's row, the owner looking down at a laptop): authored
/// here below `facing::MAX_PITCH_DOWN_DEG` (25), the bar past which a face
/// no longer faces the lamp, so a bow that turns away from it counts.
pub const DOWN_PITCH_MIN_DEG: f32 = 20.0;

/// Frames of one capture are at least this far apart, so the three are not
/// one moment three times.
pub const FRAME_GAP_US: u64 = 300_000;

/// The most captures held for a choice at once: the four angles' and a
/// retake each, the oldest let go first.
pub const MOST_HELD: usize = 8;

/// A capture not kept or dropped within this is let go.
pub const HELD_FOR_US: u64 = 10 * 60 * 1_000_000;

/// How much larger than the face's box the preview's crop is, so it shows
/// the head and not the face alone.
const HEAD_SCALE: f32 = 1.8;

/// The pose of a face by its five marks: front within the trial's 15
/// degrees of yaw, left or right at 15 to 40, and down with the head bowed
/// at least [`DOWN_PITCH_MIN_DEG`] and turned no further than a side. A
/// bowed face is down, never front or a side. `None`: turned further, or
/// marks no head could make.
///
/// Left and right are the person's own, by [`PICTURE_MIRRORED`].
pub fn pose(marks: &[(f32, f32); 5]) -> Option<Angle> {
    let signed = trial::signed_yaw(marks)?;
    let yaw = trial::classify_yaw(signed)?;
    let bowed = facing::pitch_deg(marks)
        .is_some_and(|pitch| (DOWN_PITCH_MIN_DEG..facing::LOST_DEG).contains(&pitch));
    Some(match yaw {
        _ if bowed => Angle::Down,
        Yaw::Front => Angle::Front,
        Yaw::Right if !PICTURE_MIRRORED => Angle::Left,
        Yaw::Left if !PICTURE_MIRRORED => Angle::Right,
        Yaw::Right => Angle::Right,
        Yaw::Left => Angle::Left,
    })
}

/// A side is a turn at least this far from the person's own front (the
/// yaw their front photo was taken at), however far past it, until the face
/// is lost (lamp-0c89, 9 Dec: a person sat off the camera's axis fronts at
/// -0.15 of a turn, and their right turn read past the trial's 40 degrees,
/// never "seen").
pub const SIDE_FROM_FRONT_DEG: f32 = 15.0;
/// Down is a head bowed at least this far below the person's own front
/// pitch (lamp-0c89, 9 Dec: "down" never reached the absolute 20 degrees).
pub const DOWN_FROM_FRONT_DEG: f32 = 10.0;
/// Down may be turned this far to a side too: people look down at a
/// laptop a little beside them (lamp-e82d, 10 Dec: down never seen).
pub const DOWN_SIDE_DEG: f32 = 30.0;
/// A closer head crop is made only this much nearer than the last kept.
const CLOSER_BY_DEG: f32 = 2.0;

/// The yaw (signed, the picture's side) and pitch (positive down) of a face
/// by its five marks, in degrees.
pub fn yaw_pitch(marks: &[(f32, f32); 5]) -> Option<(f32, f32)> {
    Some((trial::signed_yaw(marks)?, facing::pitch_deg(marks)?))
}

/// The person's front, as their front photo was taken (yaw, pitch): the
/// other angles are read from it ([`pose_from`]). Set at each front capture.
static FRONT: std::sync::Mutex<Option<(f32, f32)>> = std::sync::Mutex::new(None);

pub fn set_front(front: Option<(f32, f32)>) {
    if let Ok(mut kept) = FRONT.lock() {
        *kept = front;
    }
}

pub fn front() -> Option<(f32, f32)> {
    FRONT.lock().ok().and_then(|kept| *kept)
}

/// The pose of a face by its marks, read from the person's own front
/// (`front`, else straight at the camera): front within
/// [`trial::FRONT_DEGREES`] of it, a side at [`SIDE_FROM_FRONT_DEG`] or
/// more from it (left and right the person's own, [`PICTURE_MIRRORED`]),
/// down bowed [`DOWN_FROM_FRONT_DEG`] or more below it and turned less
/// than [`DOWN_SIDE_DEG`]. `None`: no head the marks could make.
pub fn pose_from(marks: &[(f32, f32); 5], front: Option<(f32, f32)>) -> Option<Angle> {
    let (yaw, pitch) = yaw_pitch(marks)?;
    let (front_yaw, front_pitch) = front.unwrap_or((0.0, 0.0));
    let turn = yaw - front_yaw;
    let bow = pitch - front_pitch;
    if !turn.is_finite() || turn.abs() >= facing::LOST_DEG {
        return None;
    }
    if bow >= DOWN_FROM_FRONT_DEG && turn.abs() < DOWN_SIDE_DEG {
        return Some(Angle::Down);
    }
    if turn.abs() <= trial::FRONT_DEGREES.min(SIDE_FROM_FRONT_DEG) && bow < DOWN_FROM_FRONT_DEG {
        return Some(Angle::Front);
    }
    if turn.abs() < SIDE_FROM_FRONT_DEG {
        return None;
    }
    // The picture's right is the person's left, not mirrored.
    let picture_right = turn > 0.0;
    Some(if picture_right != PICTURE_MIRRORED {
        Angle::Left
    } else {
        Angle::Right
    })
}

/// Whether the camera's picture is mirrored: the one place left and right
/// are decided. Not mirrored, a head turned to its own left shows its nose
/// toward the picture's right, the trial's `Yaw::Right` (its sign is the
/// picture's). **To be checked on a lamp**; a mirrored camera flips it here.
pub const PICTURE_MIRRORED: bool = false;

/// Whether a face by its marks looks at the lamp: turned less than
/// [`SIDE_FROM_FRONT_DEG`] from the person's own front (`front`, else
/// straight at the camera) and not bowed to down. The photos wait for it
/// before each angle, the person having looked at their phone.
pub fn facing(marks: &[(f32, f32); 5], front: Option<(f32, f32)>) -> bool {
    let Some((yaw, pitch)) = yaw_pitch(marks) else {
        return false;
    };
    let (front_yaw, front_pitch) = front.unwrap_or((0.0, 0.0));
    (yaw - front_yaw).abs() < SIDE_FROM_FRONT_DEG && pitch - front_pitch < DOWN_FROM_FRONT_DEG
}

/// Why `angle` was not seen, by the turn and bow from the front at the
/// nearest look (`None`: no face at all): `no_face`; for a side
/// `turn_more` (the right way, not far enough) or `other_way`; for down
/// `turned_while_bowing` (bowed enough, turned past [`DOWN_SIDE_DEG`]) or
/// `bow_more`; for the front `look_straight`.
pub fn hint(angle: Angle, turn_bow: Option<(f32, f32)>) -> &'static str {
    let Some((turn, bow)) = turn_bow else {
        return "no_face";
    };
    let to_left = if PICTURE_MIRRORED { -turn } else { turn };
    match angle {
        Angle::Front => "look_straight",
        Angle::Left if to_left >= 0.0 => "turn_more",
        Angle::Right if to_left <= 0.0 => "turn_more",
        Angle::Left | Angle::Right => "other_way",
        Angle::Down if bow >= DOWN_FROM_FRONT_DEG && turn.abs() >= DOWN_SIDE_DEG => {
            "turned_while_bowing"
        }
        Angle::Down => "bow_more",
    }
}

/// How far, in degrees, a face at `yaw`/`pitch` is from `angle` read from
/// `front`: 0 once it is there. The closest frame of an angle not seen is
/// the one shown to the app.
pub fn distance(angle: Angle, yaw: f32, pitch: f32, front: Option<(f32, f32)>) -> f32 {
    let (front_yaw, front_pitch) = front.unwrap_or((0.0, 0.0));
    let turn = yaw - front_yaw;
    let bow = pitch - front_pitch;
    // The turn toward the person's own left, by the picture's side.
    let to_left = if PICTURE_MIRRORED { -turn } else { turn };
    match angle {
        Angle::Front => turn.abs() + bow.max(0.0),
        Angle::Left => (SIDE_FROM_FRONT_DEG - to_left).max(0.0),
        Angle::Right => (SIDE_FROM_FRONT_DEG + to_left).max(0.0),
        Angle::Down => (DOWN_FROM_FRONT_DEG - bow).max(0.0) + (turn.abs() - DOWN_SIDE_DEG).max(0.0),
    }
}

/// One frame kept: its print and the aligned face it came from, red, green
/// and blue bytes row by row, 112 by 112.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub print: Vec<f32>,
    pub face: Vec<u8>,
}

/// The aligned face `who::align` gives (red, green and blue planes of
/// 0..255) as bytes, pixel by pixel. `None` for another size.
pub fn face_bytes(aligned: &[f32]) -> Option<Vec<u8>> {
    let plane = SIDE * SIDE;
    (aligned.len() == 3 * plane).then(|| {
        (0..plane)
            .flat_map(|at| (0..3).map(move |colour| aligned[colour * plane + at]))
            .map(|value| value.round().clamp(0.0, 255.0) as u8)
            .collect()
    })
}

/// One angle's capture: up to [`MOST_FRAMES`] frames while exactly one
/// face is near and at the asked pose, for [`SEEK_MS`] at most.
#[derive(Debug)]
pub struct Capture {
    pub capture_id: String,
    pub angle: Angle,
    started_us: u64,
    last_us: Option<u64>,
    shots: Vec<Shot>,
    preview: Option<Preview>,
    /// The yaw and pitch seen while it ran (least yaw, most yaw, most
    /// pitch), for the journal; and the mean at its kept frames.
    seen: Option<(f32, f32, f32)>,
    kept_pose: Vec<(f32, f32)>,
    last_seen: Option<(f32, f32)>,
    /// Frames looked at while it ran: none is the camera giving no frames.
    looks: u32,
    /// Of them, looks with two or more faces near: no frame is taken then,
    /// so the other person is never photographed.
    crowded: u32,
    /// The head crop nearest the asked angle so far, and how far it was
    /// ([`distance`]): shown to the app when the angle is not seen.
    closest: Option<(f32, Preview)>,
    /// The turn and bow from the front at the nearest look, crop or not.
    nearest_pose: Option<(f32, (f32, f32))>,
    /// The other angles still missing, and the frames seen at each.
    others: Vec<Other>,
}

/// One other angle still missing: its frames, its nearest crop and when
/// that was seen.
type Other = (Angle, Vec<Shot>, Option<Preview>, Option<u64>);

/// A head crop for the owner's app: a JPEG of at most
/// [`PREVIEW_SIDE`] a side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    pub jpeg: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

/// A capture with at least one frame, waiting for its choice.
#[derive(Clone, Debug, PartialEq)]
pub struct Captured {
    pub angle: Angle,
    pub shots: Vec<Shot>,
    pub preview: Option<Preview>,
    pub taken_us: u64,
}

impl Capture {
    /// A capture asked by the voice; `None` for an id that is not one.
    pub fn new(capture_id: &str, angle: Angle, now_us: u64) -> Option<Self> {
        capture_id_ok(capture_id).then(|| Self {
            capture_id: capture_id.to_owned(),
            angle,
            started_us: now_us,
            last_us: None,
            shots: Vec::new(),
            preview: None,
            seen: None,
            kept_pose: Vec::new(),
            last_seen: None,
            looks: 0,
            crowded: 0,
            closest: None,
            nearest_pose: None,
            others: Vec::new(),
        })
    }

    /// A near face's yaw and pitch seen while it runs, and whether its next
    /// frame kept counts it: kept with the frame ([`Self::kept_mean`]).
    pub fn saw(&mut self, yaw: f32, pitch: f32) {
        let (least, most, bowed) = self.seen.unwrap_or((yaw, yaw, pitch));
        self.seen = Some((least.min(yaw), most.max(yaw), bowed.max(pitch)));
        self.last_seen = Some((yaw, pitch));
    }

    /// A near face `away` degrees from the asked angle ([`distance`]),
    /// alone near: its head crop (`preview`, made only when nearer than any
    /// before) is kept as the closest.
    pub fn nearest(
        &mut self,
        near: usize,
        away: f32,
        turn_bow: (f32, f32),
        preview: impl FnOnce() -> Option<Preview>,
    ) {
        if near != 1 || !away.is_finite() {
            return;
        }
        if self.nearest_pose.is_none_or(|(at, _)| away < at) {
            self.nearest_pose = Some((away, turn_bow));
        }
        if self
            .closest
            .as_ref()
            .is_some_and(|(at, _)| *at <= away + CLOSER_BY_DEG)
        {
            return;
        }
        if let Some(preview) = preview() {
            self.closest = Some((away, preview));
        }
    }

    /// The other angles still missing: a frame at one of them is kept too.
    pub fn also(mut self, also: Vec<Angle>) -> Self {
        self.others = also
            .into_iter()
            .filter(|angle| *angle != self.angle)
            .map(|angle| (angle, Vec::new(), None, None))
            .collect();
        self
    }

    /// Once the asked angle was not seen: the other missing angle seen
    /// most, as its own capture.
    pub fn take_other(&mut self, now_us: u64) -> Option<Captured> {
        let at = self
            .others
            .iter()
            .enumerate()
            .filter(|(_, (_, shots, _, _))| !shots.is_empty())
            .max_by_key(|(_, (_, shots, _, _))| shots.len())
            .map(|(at, _)| at)?;
        let (angle, shots, preview, _) = self.others.swap_remove(at);
        Some(Captured {
            angle,
            shots,
            preview,
            taken_us: now_us,
        })
    }

    /// Why the angle was not seen, for the app and the lamp's line
    /// ([`hint`]).
    pub fn hint(&self) -> &'static str {
        if self.mostly_crowded() {
            return "two_faces";
        }
        hint(self.angle, self.nearest_pose.map(|(_, pose)| pose))
    }

    /// Whether most of its looks had two or more faces near.
    pub fn mostly_crowded(&self) -> bool {
        self.looks > 0 && self.crowded.saturating_mul(2) > self.looks
    }

    /// The share of its looks with two or more faces near, in percent.
    pub fn crowded_percent(&self) -> u32 {
        self.crowded
            .saturating_mul(100)
            .checked_div(self.looks)
            .unwrap_or(0)
    }

    /// The closest head crop, once the angle was not seen; none while it
    /// was mostly two faces: no picture of anyone then.
    pub fn take_closest(&mut self) -> Option<Preview> {
        if self.mostly_crowded() {
            self.closest = None;
            return None;
        }
        self.closest.take().map(|(_, preview)| preview)
    }

    /// Whether no frame at all came while it ran.
    pub fn no_frames(&self) -> bool {
        self.looks == 0
    }

    /// The journal's line on the yaw and pitch it saw, numbers only.
    pub fn seen_line(&self) -> String {
        let pose = match self.seen {
            Some((least, most, bowed)) => format!(
                "yaw {least:.0} to {most:.0} degrees, pitch to {bowed:.0} (front at {})",
                front().map_or("none".to_owned(), |(yaw, pitch)| format!(
                    "{yaw:.0}/{pitch:.0}"
                ))
            ),
            None => "no face's yaw seen".to_owned(),
        };
        format!(
            "{pose}; {}% of {} looks with two faces or more near",
            self.crowded_percent(),
            self.looks
        )
    }

    /// The mean yaw and pitch at the frames kept.
    pub fn kept_mean(&self) -> Option<(f32, f32)> {
        let count = self.kept_pose.len() as f32;
        (count > 0.0).then(|| {
            let (yaw, pitch) = self
                .kept_pose
                .iter()
                .fold((0.0, 0.0), |(y, p), (yaw, pitch)| (y + yaw, p + pitch));
            (yaw / count, pitch / count)
        })
    }

    /// One look: how many faces are near, the near face's pose, its print
    /// and its aligned face. A frame counts only with one face near, at the
    /// asked pose, with both a print and a face, [`FRAME_GAP_US`] after the
    /// one before. `preview` is asked once, at the first frame kept.
    pub fn look(
        &mut self,
        near: usize,
        pose: Option<Angle>,
        shot: Option<Shot>,
        now_us: u64,
        preview: impl FnOnce() -> Option<Preview>,
    ) {
        self.looks = self.looks.saturating_add(1);
        if near >= 2 {
            self.crowded = self.crowded.saturating_add(1);
        }
        // A frame at another missing angle, kept aside for it.
        if near == 1
            && let Some(pose) = pose.filter(|pose| *pose != self.angle)
            && let Some((_, shots, kept_preview, last)) = self
                .others
                .iter_mut()
                .find(|(angle, _, _, _)| *angle == pose)
        {
            if shots.len() < MOST_FRAMES
                && last.is_none_or(|last| now_us.saturating_sub(last) >= FRAME_GAP_US)
                && let Some(shot) = shot
            {
                shots.push(shot);
                *last = Some(now_us);
                if kept_preview.is_none() {
                    *kept_preview = preview();
                }
            }
            return;
        }
        if near != 1
            || pose != Some(self.angle)
            || self.shots.len() >= MOST_FRAMES
            || self
                .last_us
                .is_some_and(|last| now_us.saturating_sub(last) < FRAME_GAP_US)
        {
            return;
        }
        let Some(shot) = shot else {
            return;
        };
        if let Some(pose) = self.last_seen.take() {
            self.kept_pose.push(pose);
        }
        self.shots.push(shot);
        self.last_us = Some(now_us);
        if self.preview.is_none() {
            self.preview = preview();
        }
    }

    /// Ended: `Some(Ok)` with every frame once there are [`MOST_FRAMES`],
    /// or with those there are once [`SEEK_MS`] is up; `Some(Err(()))`,
    /// not seen, with none by then; `None` while it goes on.
    pub fn ended(&mut self, now_us: u64) -> Option<Result<Captured, ()>> {
        let up = now_us.saturating_sub(self.started_us) >= SEEK_MS * 1_000;
        if self.shots.len() < MOST_FRAMES && !up {
            return None;
        }
        if self.shots.is_empty() {
            return Some(Err(()));
        }
        Some(Ok(Captured {
            angle: self.angle,
            shots: std::mem::take(&mut self.shots),
            preview: self.preview.take(),
            taken_us: now_us,
        }))
    }
}

/// The captures waiting for the owner's choice, by id, in memory only.
#[derive(Debug, Default)]
pub struct Held {
    held: Vec<(String, Captured)>,
}

impl Held {
    /// Keeps a capture, letting go of any older than [`HELD_FOR_US`] and
    /// then the oldest past [`MOST_HELD`].
    pub fn hold(&mut self, capture_id: String, captured: Captured, now_us: u64) {
        self.expire(now_us);
        self.held.retain(|(id, _)| *id != capture_id);
        self.held.push((capture_id, captured));
        let over = self.held.len().saturating_sub(MOST_HELD);
        self.held.drain(..over);
    }

    pub fn expire(&mut self, now_us: u64) {
        self.held
            .retain(|(_, captured)| now_us.saturating_sub(captured.taken_us) < HELD_FOR_US);
    }

    pub fn get(&self, capture_id: &str) -> Option<&Captured> {
        self.held
            .iter()
            .find(|(id, _)| id == capture_id)
            .map(|(_, captured)| captured)
    }

    pub fn take(&mut self, capture_id: &str) -> Option<Captured> {
        let at = self.held.iter().position(|(id, _)| id == capture_id)?;
        Some(self.held.remove(at).1)
    }

    /// Lets go of one; whether it was held.
    pub fn drop_one(&mut self, capture_id: &str) -> bool {
        self.take(capture_id).is_some()
    }

    /// Lets go of every one: a forget, the camera shut, or privacy.
    pub fn clear(&mut self) -> usize {
        let count = self.held.len();
        self.held.clear();
        count
    }

    pub fn len(&self) -> usize {
        self.held.len()
    }

    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }
}

/// The head crop of `face` (a box in the detector's picture) for the app:
/// a square [`HEAD_SCALE`] times the face's larger side, cut from the
/// camera's frame at its own size when there is one, else from the
/// picture, shrunk to at most [`PREVIEW_SIDE`] a side, JPEG at
/// [`PREVIEW_QUALITY`]. `None` when nothing of it is in view.
pub fn preview(face: &Face, frame: Option<&Frame>, picture: &Picture) -> Option<Preview> {
    match frame.filter(|frame| {
        frame.width > 0
            && frame.height > 0
            && frame.scale > 0.0
            && frame.rgb.len() == frame.width * frame.height * 3
    }) {
        Some(frame) => crop(face, frame.scale, (frame.width, frame.height), |x, y| {
            let at = (y * frame.width + x) * 3;
            [frame.rgb[at], frame.rgb[at + 1], frame.rgb[at + 2]]
        }),
        None => crop(face, 1.0, picture.filled, |x, y| {
            // The picture's planes are blue, green, red.
            let at = |plane: usize| picture.planes[plane * WIDTH * HEIGHT + y * WIDTH + x];
            [at(2), at(1), at(0)].map(|value| value.round().clamp(0.0, 255.0) as u8)
        }),
    }
}

fn crop(
    face: &Face,
    scale: f32,
    (width, height): (usize, usize),
    at: impl Fn(usize, usize) -> [u8; 3],
) -> Option<Preview> {
    if width == 0 || height == 0 {
        return None;
    }
    let centre = (
        (face.x + face.width / 2.0) / scale,
        (face.y + face.height / 2.0) / scale,
    );
    let side = (face.width.max(face.height) * HEAD_SCALE / scale)
        .min(width.min(height) as f32)
        .floor();
    if !side.is_finite() || side < 1.0 || !centre.0.is_finite() || !centre.1.is_finite() {
        return None;
    }
    let left = (centre.0 - side / 2.0).clamp(0.0, width as f32 - side);
    let top = (centre.1 - side / 2.0).clamp(0.0, height as f32 - side);
    let out = (side as usize).min(PREVIEW_SIDE);
    let step = side / out as f32;
    let mut rgb = Vec::with_capacity(out * out * 3);
    for row in 0..out {
        let y = ((top + (row as f32 + 0.5) * step) as usize).min(height - 1);
        for column in 0..out {
            let x = ((left + (column as f32 + 0.5) * step) as usize).min(width - 1);
            rgb.extend_from_slice(&at(x, y));
        }
    }
    let mut jpeg = Vec::new();
    let side16 = u16::try_from(out).ok()?;
    jpeg_encoder::Encoder::new(&mut jpeg, PREVIEW_QUALITY)
        .encode(&rgb, side16, side16, jpeg_encoder::ColorType::Rgb)
        .ok()?;
    Some(Preview {
        jpeg,
        width: out,
        height: out,
    })
}

/// A PNG of `width` by `height` red, green and blue bytes: no compression
/// (stored deflate blocks), so it needs no library, and lossless. A 112 by
/// 112 face is 37,8xx bytes.
pub fn png(rgb: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || rgb.len() != width * height * 3 {
        return None;
    }
    let (w, h) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    // Each row with filter 0 before it.
    let mut raw = Vec::with_capacity(height * (width * 3 + 1));
    for row in rgb.chunks(width * 3) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut zlib = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65_535).peekable();
    while let Some(block) = blocks.next() {
        zlib.push(u8::from(blocks.peek().is_none()));
        let length = block.len() as u16;
        zlib.extend_from_slice(&length.to_le_bytes());
        zlib.extend_from_slice(&(!length).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&w.to_be_bytes());
    header.extend_from_slice(&h.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, data) in [
        (b"IHDR", header.as_slice()),
        (b"IDAT", &zlib),
        (b"IEND", &[]),
    ] {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let crc = crc32(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    }
    Some(out)
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for byte in bytes {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// Where the pictures of the people in the file at `people` are kept: a
/// folder beside it, `faces` for the eyes' own `people.json`
/// (`/var/lib/pai-eyes/faces`), `<file>.faces` for any other people file
/// (a vision evaluation's), so one file's sweep never touches another's.
pub fn faces_folder(people: &Path) -> PathBuf {
    let name = people
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name == "people.json" {
        people.with_file_name("faces")
    } else {
        people.with_file_name(format!("{name}.faces"))
    }
}

/// A picture's file name as kept: `<angle>-<n>.png`, n 1 to 9, for one of
/// the four angles.
pub fn image_name(angle: Angle, n: usize) -> String {
    format!("{}-{n}.png", angle.name())
}

/// Whether `name` is a picture's file name this build could have written
/// or read: a plain name, no folder, `.png`, at most 64 bytes.
pub fn is_image_name(name: &str) -> bool {
    name.len() <= 64
        && (name.ends_with(".png"))
        && name.len() > 4
        && name.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
        })
        && !name.starts_with('.')
        && !name.contains("..")
}

/// A folder made 0700, or set so if it is there; a link or anything else
/// that is no folder is refused, never followed.
fn private_folder(folder: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(folder) {
        Ok(metadata) if metadata.is_dir() => {
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))
        }
        Ok(_) => Err(io::Error::other(format!(
            "{} is not a folder",
            folder.display()
        ))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            std::fs::DirBuilder::new().mode(0o700).create(folder)
        }
        Err(error) => Err(error),
    }
}

/// Writes `faces` (each 112 by 112) as `<angle>-<n>.png`, mode 0600, in
/// `<faces>/<key>/`, both folders 0700; the names written. Never through
/// a link.
pub fn write_images(
    people: &Path,
    key: &str,
    angle: Angle,
    faces: &[Vec<u8>],
) -> io::Result<Vec<String>> {
    if !pai_msgs::known::is_person_id(key) {
        return Err(io::Error::other("not a person's id"));
    }
    let folder = faces_folder(people);
    private_folder(&folder)?;
    let theirs = folder.join(key);
    private_folder(&theirs)?;
    let mut names = Vec::new();
    for (index, face) in faces.iter().enumerate() {
        let name = image_name(angle, index + 1);
        let bytes = png(face, SIDE, SIDE).ok_or_else(|| io::Error::other("not a face"))?;
        let path = theirs.join(&name);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&path)?;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        names.push(name);
    }
    Ok(names)
}

/// The file beside a person's pictures that keeps their prints by angle.
pub const PRINTS_FILE: &str = "prints.json";
/// A prints file of more than this is not read.
const MOST_PRINTS_BYTES: u64 = 256 * 1024;

#[derive(serde::Serialize, serde::Deserialize)]
struct Prints {
    version: u32,
    angles: std::collections::BTreeMap<String, crate::who::AngleKept>,
}

/// Writes a person's prints by angle beside their pictures,
/// `<faces>/<key>/prints.json`, whole, synced and renamed into place, mode
/// 0600, never through a link.
pub fn write_prints(
    people: &Path,
    key: &str,
    angles: &std::collections::BTreeMap<String, crate::who::AngleKept>,
) -> io::Result<()> {
    if !pai_msgs::known::is_person_id(key) {
        return Err(io::Error::other("not a person's id"));
    }
    let folder = faces_folder(people);
    private_folder(&folder)?;
    let theirs = folder.join(key);
    private_folder(&theirs)?;
    let text = serde_json::to_vec(&Prints {
        version: 1,
        angles: angles.clone(),
    })
    .map_err(io::Error::other)?;
    let path = theirs.join(PRINTS_FILE);
    let temporary = theirs.join(format!("{PRINTS_FILE}.new"));
    let _ = std::fs::remove_file(&temporary);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&temporary)?;
    file.write_all(&text)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temporary, &path)
}

/// A person's prints by angle from beside their pictures: `None` when
/// there is no such file, it is a link, too large, not this shape, or holds
/// a print that is not one (128 finite numbers), or too many.
pub fn read_prints(
    people: &Path,
    key: &str,
) -> Option<std::collections::BTreeMap<String, crate::who::AngleKept>> {
    use std::io::Read;
    if !pai_msgs::known::is_person_id(key) {
        return None;
    }
    let path = faces_folder(people).join(key).join(PRINTS_FILE);
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .ok()?;
    let mut bytes = Vec::new();
    file.take(MOST_PRINTS_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MOST_PRINTS_BYTES {
        return None;
    }
    let prints: Prints = serde_json::from_slice(&bytes).ok()?;
    let fine = prints.version == 1
        && prints.angles.values().all(|angle| {
            angle.prints.len() <= crate::who::MOST_ANGLE_PRINTS
                && angle.images.iter().all(|image| is_image_name(image))
                && angle.prints.iter().all(|print| {
                    print.len() == crate::who::PRINT && print.iter().all(|value| value.is_finite())
                })
        });
    fine.then_some(prints.angles)
}

/// Removes every picture the people file no longer names: a folder of a
/// key not in `kept`, and in a kept one each file not among its names. A
/// link is removed as a link, never followed. Nothing at all when there is
/// no folder. How many entries went.
pub fn sweep(people: &Path, kept: &[(String, Vec<String>)]) -> io::Result<usize> {
    let folder = faces_folder(people);
    match std::fs::symlink_metadata(&folder) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            std::fs::remove_file(&folder)?;
            return Ok(1);
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    }
    let mut gone = 0;
    for entry in std::fs::read_dir(&folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let kind = entry.file_type()?;
        let names = kept.iter().find(|(key, _)| *key == name).map(|(_, n)| n);
        match names {
            Some(names) if kind.is_dir() => {
                for file in std::fs::read_dir(&path)? {
                    let file = file?;
                    let file_name = file.file_name().to_string_lossy().into_owned();
                    if !names.contains(&file_name) {
                        remove(&file.path(), file.file_type()?.is_dir())?;
                        gone += 1;
                    }
                }
            }
            _ => {
                remove(&path, kind.is_dir())?;
                gone += 1;
            }
        }
    }
    Ok(gone)
}

fn remove(path: &Path, folder: bool) -> io::Result<()> {
    if folder {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Marks of a face 40 pixels across: the eyes level, the nose `along`
    /// of the eyes' half-span toward the picture's right, and dropped
    /// `drop` eye distances below them, the mouth level.
    fn marks(along: f32, nose_drop: f32, mouth_drop: f32) -> [(f32, f32); 5] {
        let (left, right, y) = (100.0f32, 140.0f32, 100.0f32);
        let apart = right - left;
        let nose = (120.0 + along * apart / 2.0, y + nose_drop * apart);
        let mouth = y + mouth_drop * apart;
        [
            (left, y),
            (right, y),
            nose,
            (106.0 + along * 10.0, mouth),
            (134.0 + along * 10.0, mouth),
        ]
    }

    fn level(along: f32) -> [(f32, f32); 5] {
        marks(along, facing::LEVEL_NOSE_DROP, facing::LEVEL_MOUTH_DROP)
    }

    /// A head tipped down `deg`, as [`facing::pitch_deg`] models it.
    fn bowed(along: f32, deg: f32) -> [(f32, f32); 5] {
        let (s, c) = deg.to_radians().sin_cos();
        marks(
            along,
            facing::LEVEL_NOSE_DROP * c + facing::NOSE_DEPTH * s,
            facing::LEVEL_MOUTH_DROP * c + facing::MOUTH_DEPTH * s,
        )
    }

    /// lamp-0c89, 9 Dec: sides and down are read from the person's own
    /// front. Sat off the axis, their front is a front; a turn far past the
    /// trial's 40 degrees is still a side; a small bow below their own
    /// front is down.
    #[test]
    fn the_angles_are_read_from_the_persons_own_front() {
        let front = yaw_pitch(&level(-0.17));
        assert_eq!(pose_from(&level(-0.17), front), Some(Angle::Front));
        assert_eq!(pose_from(&level(0.42), front), Some(Angle::Left));
        assert_eq!(pose(&level(-0.77)), None);
        assert_eq!(pose_from(&level(-0.77), front), Some(Angle::Right));
        let (_, level_pitch) = yaw_pitch(&bowed(0.0, 0.0)).unwrap();
        assert_eq!(
            pose_from(&bowed(0.0, 12.0), Some((0.0, level_pitch))),
            Some(Angle::Down)
        );
        assert_eq!(
            pose_from(&bowed(0.0, 4.0), Some((0.0, level_pitch))),
            Some(Angle::Front)
        );
    }

    #[test]
    fn the_four_poses_by_yaw_and_pitch() {
        // sin(10) = 0.17, sin(25) = 0.42, sin(50) = 0.77.
        assert_eq!(pose(&level(0.0)), Some(Angle::Front));
        assert_eq!(pose(&level(0.17)), Some(Angle::Front));
        assert_eq!(pose(&level(-0.17)), Some(Angle::Front));
        // The nose toward the picture's right: the person's own left.
        assert_eq!(pose(&level(0.42)), Some(Angle::Left));
        assert_eq!(pose(&level(-0.42)), Some(Angle::Right));
        // Past the trial's 40 degrees: no angle at all.
        assert_eq!(pose(&level(0.77)), None);
        assert_eq!(pose(&level(-0.77)), None);
    }

    #[test]
    fn down_is_a_bow_at_least_the_named_bar() {
        let read = |deg: f32| facing::pitch_deg(&bowed(0.0, deg)).unwrap();
        assert!((read(30.0) - 30.0).abs() < 0.5, "{}", read(30.0));
        assert_eq!(
            pose(&bowed(0.0, DOWN_PITCH_MIN_DEG + 1.0)),
            Some(Angle::Down)
        );
        assert_eq!(pose(&bowed(0.0, 35.0)), Some(Angle::Down));
        assert_eq!(
            pose(&bowed(0.0, DOWN_PITCH_MIN_DEG - 2.0)),
            Some(Angle::Front)
        );
        // Bowed and a little turned is still down; never a side.
        assert_eq!(pose(&bowed(0.42, 30.0)), Some(Angle::Down));
        // Tipped up is never down.
        assert_eq!(pose(&bowed(0.0, -20.0)), Some(Angle::Front));
        // Marks no head could make (the mouth above the eyes): not down.
        assert_eq!(pose(&marks(0.0, 0.6, -1.0)), Some(Angle::Front));
        const { assert!(DOWN_PITCH_MIN_DEG < facing::MAX_PITCH_DOWN_DEG) };
    }

    fn shot(n: u8) -> Shot {
        Shot {
            print: vec![f32::from(n); 4],
            face: vec![n; SIDE * SIDE * 3],
        }
    }

    #[test]
    fn a_capture_keeps_three_frames_at_the_pose_with_one_face_near() {
        let id = "f3a9c2d4e5b60718";
        assert!(Capture::new("not an id", Angle::Left, 0).is_none());
        let mut capture = Capture::new(id, Angle::Left, 0).unwrap();
        let mut previews = 0;
        let mut preview = || {
            previews += 1;
            Some(Preview {
                jpeg: vec![1],
                width: 1,
                height: 1,
            })
        };
        // The wrong pose, two faces, no shot: nothing.
        capture.look(1, Some(Angle::Front), Some(shot(1)), 0, &mut preview);
        capture.look(2, Some(Angle::Left), Some(shot(1)), 0, &mut preview);
        capture.look(1, Some(Angle::Left), None, 0, &mut preview);
        assert!(capture.ended(1_000_000).is_none());
        capture.look(1, Some(Angle::Left), Some(shot(1)), 1_000_000, &mut preview);
        // Too soon after it.
        capture.look(1, Some(Angle::Left), Some(shot(9)), 1_100_000, &mut preview);
        capture.look(1, Some(Angle::Left), Some(shot(2)), 1_400_000, &mut preview);
        capture.look(1, Some(Angle::Left), Some(shot(3)), 1_800_000, &mut preview);
        let captured = capture.ended(1_800_000).unwrap().unwrap();
        assert_eq!(captured.shots, vec![shot(1), shot(2), shot(3)]);
        assert_eq!(captured.angle, Angle::Left);
        assert_eq!(previews, 1);
    }

    fn crop() -> Option<Preview> {
        Some(Preview {
            jpeg: vec![7],
            width: 1,
            height: 1,
        })
    }

    /// The owner, 10 Dec: a frame at another missing angle is kept aside
    /// and given as that angle's capture when the asked one is not seen.
    #[test]
    fn another_missing_angle_seen_instead_is_kept_for_it() {
        let id = "f3a9c2d4e5b60718";
        let mut capture = Capture::new(id, Angle::Left, 0).unwrap().also(vec![
            Angle::Right,
            Angle::Down,
            Angle::Left,
        ]);
        capture.look(1, Some(Angle::Right), Some(shot(1)), 0, crop);
        capture.look(1, Some(Angle::Right), Some(shot(2)), 400_000, crop);
        // An angle not missing (front) is not kept.
        capture.look(1, Some(Angle::Front), Some(shot(3)), 800_000, crop);
        assert_eq!(capture.ended(8_000_000), Some(Err(())));
        let other = capture.take_other(8_000_000).unwrap();
        assert_eq!(other.angle, Angle::Right);
        assert_eq!(other.shots, vec![shot(1), shot(2)]);
        assert!(other.preview.is_some());
        assert!(capture.take_other(8_000_000).is_none());
    }

    /// The nearest look's crop and why it fell short, for the app.
    #[test]
    fn an_angle_not_seen_keeps_its_nearest_crop_and_a_hint() {
        let mut capture = Capture::new("f3a9c2d4e5b60718", Angle::Left, 0).unwrap();
        assert_eq!(capture.hint(), "no_face");
        let front = Some((-10.0, 5.0));
        // Turned the person's left 8 degrees, then 12: not yet 15.
        for (yaw, n) in [(-2.0, 1u8), (2.0, 2)] {
            capture.nearest(
                1,
                distance(Angle::Left, yaw, 5.0, front),
                (yaw + 10.0, 0.0),
                || {
                    Some(Preview {
                        jpeg: vec![n],
                        width: 1,
                        height: 1,
                    })
                },
            );
        }
        assert_eq!(capture.hint(), "turn_more");
        assert_eq!(capture.take_closest().unwrap().jpeg, vec![2]);
        assert_eq!(hint(Angle::Left, Some((-20.0, 0.0))), "other_way");
        assert_eq!(hint(Angle::Right, Some((-5.0, 0.0))), "turn_more");
        assert_eq!(hint(Angle::Right, Some((20.0, 0.0))), "other_way");
        assert_eq!(hint(Angle::Down, Some((0.0, 4.0))), "bow_more");
        assert_eq!(
            hint(Angle::Down, Some((-40.0, 15.0))),
            "turned_while_bowing"
        );
        assert_eq!(hint(Angle::Front, Some((30.0, 0.0))), "look_straight");
        // Two faces near: not a look of the person's.
        let mut two = Capture::new("f3a9c2d4e5b60718", Angle::Down, 0).unwrap();
        two.nearest(2, 1.0, (0.0, 0.0), crop);
        assert!(two.take_closest().is_none());
    }

    /// Two people near most of a capture (lamp-0c89, 10 Dec): no frame of
    /// anyone, the hint `two_faces`, no crop shown, and the share logged.
    #[test]
    fn mostly_two_faces_near_is_its_own_hint_with_no_picture() {
        let mut capture = Capture::new("f3a9c2d4e5b60718", Angle::Right, 0).unwrap();
        let front = Some((0.0, 0.0));
        capture.nearest(
            1,
            distance(Angle::Right, -5.0, 0.0, front),
            (-5.0, 0.0),
            crop,
        );
        for at in 0..3u64 {
            capture.look(2, Some(Angle::Right), None, at * 1_000_000, crop);
        }
        capture.look(1, None, None, 4_000_000, crop);
        assert!(capture.mostly_crowded());
        assert_eq!(capture.hint(), "two_faces");
        assert!(capture.take_closest().is_none());
        assert_eq!(capture.crowded_percent(), 75);
        assert!(
            capture
                .seen_line()
                .contains("75% of 4 looks with two faces or more near")
        );
        // One look in two crowded is not most: the pose's own hint.
        let mut half = Capture::new("f3a9c2d4e5b60718", Angle::Right, 0).unwrap();
        half.look(2, None, None, 0, crop);
        half.look(1, None, None, 1, crop);
        assert_ne!(half.hint(), "two_faces");
    }

    #[test]
    fn distance_is_nothing_at_the_angle_and_grows_away_from_it() {
        let front = Some((0.0, 0.0));
        assert_eq!(distance(Angle::Left, 20.0, 0.0, front), 0.0);
        assert_eq!(distance(Angle::Left, 5.0, 0.0, front), 10.0);
        assert_eq!(distance(Angle::Right, -20.0, 0.0, front), 0.0);
        assert_eq!(distance(Angle::Down, 25.0, 12.0, front), 0.0);
        assert_eq!(distance(Angle::Down, 40.0, 12.0, front), 10.0);
        assert!(facing_turn_ok());
    }

    fn facing_turn_ok() -> bool {
        DOWN_SIDE_DEG > SIDE_FROM_FRONT_DEG
    }

    #[test]
    fn not_reached_in_eight_seconds_is_not_seen_and_fewer_frames_are_kept() {
        let mut capture = Capture::new("0000000000000001", Angle::Down, 0).unwrap();
        assert!(capture.ended(SEEK_MS * 1_000 - 1).is_none());
        assert_eq!(capture.ended(SEEK_MS * 1_000), Some(Err(())));
        let mut capture = Capture::new("0000000000000002", Angle::Down, 0).unwrap();
        capture.look(1, Some(Angle::Down), Some(shot(4)), 10, || None);
        let captured = capture.ended(SEEK_MS * 1_000).unwrap().unwrap();
        assert_eq!(captured.shots.len(), 1);
    }

    #[test]
    fn the_held_captures_are_bounded_and_let_go() {
        let mut held = Held::default();
        let captured = |at| Captured {
            angle: Angle::Front,
            shots: vec![shot(1)],
            preview: None,
            taken_us: at,
        };
        for n in 0..10u64 {
            held.hold(format!("{n:016x}"), captured(n), n);
        }
        assert_eq!(held.len(), MOST_HELD);
        assert!(held.get(&format!("{:016x}", 0)).is_none());
        assert!(held.get(&format!("{:016x}", 9)).is_some());
        assert!(held.drop_one(&format!("{:016x}", 9)));
        assert!(!held.drop_one(&format!("{:016x}", 9)));
        held.expire(HELD_FOR_US + 5);
        assert!(held.get(&format!("{:016x}", 5)).is_none());
        assert!(held.get(&format!("{:016x}", 6)).is_some());
        assert_eq!(held.clear(), 3);
        assert!(held.is_empty());
    }

    #[test]
    fn the_aligned_face_becomes_bytes_pixel_by_pixel() {
        let plane = SIDE * SIDE;
        let mut aligned = vec![0.0f32; 3 * plane];
        aligned[0] = 255.4;
        aligned[plane] = 12.0;
        aligned[2 * plane] = 300.0;
        let bytes = face_bytes(&aligned).unwrap();
        assert_eq!(&bytes[..3], &[255, 12, 255]);
        assert_eq!(bytes.len(), 3 * plane);
        assert!(face_bytes(&aligned[1..]).is_none());
    }

    #[test]
    fn a_png_is_well_formed() {
        let rgb: Vec<u8> = (0..SIDE * SIDE * 3).map(|at| (at % 251) as u8).collect();
        let png = png(&rgb, SIDE, SIDE).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 112);
        assert!(png.ends_with(&[0xae, 0x42, 0x60, 0x82]), "IEND's crc");
        // The known checksums: "IEND" and an empty Adler-32.
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
        assert_eq!(adler32(b""), 1);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
        assert!(png.len() < 40_000);
        assert!(super::png(&rgb[1..], SIDE, SIDE).is_none());
    }

    #[test]
    fn the_preview_is_a_head_crop_at_most_320_a_side() {
        let (width, height) = (1280usize, 960usize);
        let rgb: Vec<u8> = (0..width * height * 3).map(|at| (at % 200) as u8).collect();
        let picture = Picture::from_rgb(&rgb, width, height).unwrap();
        let frame = Frame {
            rgb,
            width,
            height,
            scale: 0.25,
        };
        let face = Face {
            score: 0.9,
            x: 140.0,
            y: 90.0,
            width: 60.0,
            height: 70.0,
            marks: [(0.0, 0.0); 5],
        };
        let preview = super::preview(&face, Some(&frame), &picture).unwrap();
        assert_eq!((preview.width, preview.height), (320, 320));
        assert!(preview.jpeg.starts_with(&[0xff, 0xd8]));
        assert!(preview.jpeg.len() < 80_000, "{}", preview.jpeg.len());
        // From the picture alone the crop is its own, smaller size.
        let small = super::preview(&face, None, &picture).unwrap();
        assert_eq!(small.width, 126);
    }

    #[test]
    fn faces_folders_are_one_per_people_file() {
        assert_eq!(
            faces_folder(Path::new("/var/lib/pai-eyes/people.json")),
            Path::new("/var/lib/pai-eyes/faces")
        );
        assert_eq!(
            faces_folder(Path::new("/var/lib/pai-eyes/eval-people.json")),
            Path::new("/var/lib/pai-eyes/eval-people.json.faces")
        );
        assert!(is_image_name("left-2.png"));
        for bad in [
            "../x.png",
            "a/b.png",
            ".png",
            "x.jpg",
            "LEFT-1.png",
            ".hidden.png",
        ] {
            assert!(!is_image_name(bad), "{bad}");
        }
    }
}
