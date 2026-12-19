//! What the person at the desk is doing, read from the look's picture on
//! the lamp's NPU (#10529): Perception Encoder Core B16's image tower (pai-npu's
//! `activity` op) and a linear head here, said on `humans/doing_now` with
//! `PAI_BUS=on` and `PAI_EYES_NPU`'s `,activity`. Apart from
//! `room/activity` ([`crate::activity`], read from the face's box alone).
//!
//! - **Which pictures:** while at least one face is in the look and the
//!   seen-activity yes holds ([`seen_activity_yes`]), the look offers its
//!   picture at most every [`READ_EVERY`] to the `eyes-activity` thread; no
//!   look waits on it.
//! - **The picture ([`picture_bytes`]):** from the look's own (320 by 240 in
//!   the product, shrunk from the camera's 1280 by 960), the square
//!   [`AROUND`] face heights wide around its tallest face ([`around`]),
//!   resized to [`SIDE`] as Pillow's bilinear resize does it ([`resize`]): a
//!   person far from the lamp is framed as one near it. With no face, or one
//!   near enough that the square would be the picture's whole height, its
//!   short side scaled to [`SIDE`] and the middle square kept ([`prepared`]),
//!   as the head was trained (lamp-vision-evals `tools/activity/encoder_embed.py`,
//!   `square`; `face_crop.py` cuts as this does). Red, green and blue bytes
//!   interleaved.
//! - **The read ([`Window`]):** each embedding made of length one; the last
//!   [`KEPT`] (20 s at one each 5 s) averaged and made of length one again;
//!   the head's seven shares ([`shares`]); the largest named at
//!   [`NAMED_FROM`] or more, else `none` ([`named`]).
//! - **The call cue ([`CallCue`]):** one face in view, read speaking for at
//!   least [`CUE_SPEAKING_S`] of the last 20 s, and the voice not answering
//!   in them: `on_a_call`, whatever the head says.
//! - **No answer, no read:** there is no CPU model; with pai-npu refusing,
//!   late, or its breaker open, nothing is said.
//! - **Nothing is kept:** after no face for [`FORGET_AFTER`], or with the
//!   yes gone, the kept embeddings are dropped; no picture or embedding is
//!   ever written anywhere, and the journal says only how many reads there
//!   were, never what they named.
use crate::picture::{HEIGHT, Picture, WIDTH};
use pai_msgs::{DoingNow, HumanDoingNow, consent};
use std::{
    collections::VecDeque,
    path::Path,
    time::{Duration, Instant},
};

pub mod head;

/// The model's input: 256 square, three bytes a pixel.
pub const SIDE: usize = 256;
pub const BYTES: usize = 3 * SIDE * SIDE;
/// How wide the read's square is around the person: this many heights of
/// their face ([`around`]); a face 34.3 px tall or more in the 320 by 240
/// look is near enough for the middle square. Chosen with heads trained on
/// each width (lamp-vision-evals `tools/activity/train_face.py`): at 3.5, 5
/// and 7 the dev fold read 75.6%, 78.3% and 77.7% (the middle square
/// 77.0%); 7 over 5 for MSR's near framing (leave one subject out, resting
/// 142 against 120 of 200) and the lamp kit's clips as lamp-9e5f sees them
/// (the shipped head: 268 against 244 of 400 reads right).
pub const AROUND: f32 = 7.0;
/// Its output: the picture's embedding.
pub const EMBEDDING: usize = 768;
/// The look offers its picture at most this often: 5 s, pai-npu's budget
/// at ok, and a quarter second more. The looks come each quarter second, so
/// one due at exactly 5 s would reach pai-npu a hair early as often as
/// late and be refused `rate`.
pub const READ_EVERY: Duration = Duration::from_millis(5_250);
/// How many embeddings the read averages: 20 s of them at one each 5 s.
pub const KEPT: usize = 4;
/// After no face for this long, the kept embeddings are dropped.
pub const FORGET_AFTER: Duration = Duration::from_secs(30);
/// How old an embedding in the window may be: [`KEPT`] reads at
/// [`READ_EVERY`] and one more. While asks fail (pai-npu's budget at warm
/// or hot, a late answer), the mean never reaches back past it.
pub const SPAN: Duration = Duration::from_millis(5_250 * (KEPT as u64 + 1));
/// The largest share is named only at or over this; under it, the read is
/// `none`. Set from the measure of [`head`] (lamp-vision-evals
/// `data/activity-npu-20261216`): on 712 items it never saw (new Charades
/// videos, Stanford 40, HMDB51 and HAR, each cut as the lamp cuts it), in
/// float, at 0.35 the five activities are read right 90.4% of the time and
/// 8% of the named reads are wrong; at 0.5, 89.9% and 7%; with no line,
/// 90.4% and 8% (every frame's middle square through the NPU's int16
/// embedding: 90.2% and 8% at 0.35). Leave one subject out on MSR (4-frame
/// means, the middle square), the six read 88% at 0.35.
pub const NAMED_FROM: f32 = 0.35;
/// The call cue's window, and how much of it the face must be read
/// speaking (lamp-vision-evals `tools/activity/call_cue.py`).
pub const CUE_WINDOW_US: u64 = 20_000_000;
pub const CUE_SPEAKING_S: usize = 10;

/// Where the owner's yes to seen activity is kept (`pai_msgs::consent`'s
/// `seen-activity.json`, beside the face-expressions yes the seems read
/// reads).
pub const SEEN_ACTIVITY_FILE: &str = "/var/lib/pai/consent/seen-activity.json";

/// Whether the person at the desk may be read by `path` (#6543's yes), by
/// `pai_msgs::consent`'s one rule with `PAI_NOTICING_BY_DEFAULT`'s
/// default, as the seems read checks its own yes.
pub fn seen_activity_yes(path: &Path) -> bool {
    seen_activity_allowed(path, consent::noticing_by_default())
}

/// [`seen_activity_yes`] with the default given.
pub fn seen_activity_allowed(path: &Path, by_default: bool) -> bool {
    consent::allowed(path, consent::SEEN_ACTIVITY, by_default)
}

/// [`crate::seems::Due`] for the activity read last offered (or last
/// asked) at `read_at`; the yes in `consent` is read only once the time has
/// come, with `PAI_NOTICING_BY_DEFAULT`'s default.
pub fn due(read_at: Option<Instant>, consent: &Path) -> crate::seems::Due {
    due_by(read_at, consent, consent::noticing_by_default())
}

/// [`due`] with the default given: the gate at the offer. No picture is
/// offered without the yes in `file` (a kept no, another key's yes, or no
/// file with the default off are all [`crate::seems::Due::NoYes`]).
pub fn due_by(read_at: Option<Instant>, file: &Path, by_default: bool) -> crate::seems::Due {
    use crate::seems::Due;
    if read_at.is_some_and(|at| at.elapsed() < READ_EVERY) {
        Due::NotYet
    } else if seen_activity_allowed(file, by_default) {
        Due::Now
    } else {
        Due::NoYes
    }
}

/// The size Pillow scales `(width, height)` to for a short side of
/// [`SIDE`]: Python's `round`, half to even, and never under [`SIDE`].
pub fn scaled(width: usize, height: usize) -> (usize, usize) {
    let scale = SIDE as f64 / width.min(height) as f64;
    let side = |length: usize| ((length as f64 * scale).round_ties_even() as usize).max(SIDE);
    (side(width), side(height))
}

/// Pillow's fixed point for the resize's weights (`PRECISION_BITS`).
const PRECISION: u32 = 32 - 8 - 2;

/// Each output pixel's first input pixel and its weights along one side, as
/// Pillow's `precompute_coeffs` makes them for its bilinear filter and
/// `normalize_coeffs_8bpc` rounds them.
fn coefficients(from: usize, to: usize) -> Vec<(usize, Vec<i64>)> {
    let scale = from as f64 / to as f64;
    let filter_scale = scale.max(1.0);
    let support = filter_scale;
    (0..to)
        .map(|out| {
            let centre = (out as f64 + 0.5) * scale;
            // C's `(int)`, toward zero, then clamped.
            let first = ((centre - support + 0.5) as i64).max(0) as usize;
            let end = ((centre + support + 0.5) as i64).min(from as i64) as usize;
            let mut weights: Vec<f64> = (first..end)
                .map(|at| {
                    let x = ((at as f64 - centre + 0.5) / filter_scale).abs();
                    if x < 1.0 { 1.0 - x } else { 0.0 }
                })
                .collect();
            let total: f64 = weights.iter().sum();
            if total != 0.0 {
                weights.iter_mut().for_each(|weight| *weight /= total);
            }
            let one = f64::from(1u32 << PRECISION);
            let fixed = weights
                .iter()
                .map(|weight| {
                    if *weight < 0.0 {
                        (-0.5 + weight * one) as i64
                    } else {
                        (0.5 + weight * one) as i64
                    }
                })
                .collect();
            (first, fixed)
        })
        .collect()
}

/// One weighted sum back to a byte, as Pillow's `clip8`.
fn clip8(sum: i64) -> u8 {
    (sum >> PRECISION).clamp(0, 255) as u8
}

/// Red, green and blue bytes, row by row, `from` in size, resized to `to`
/// as Pillow's `Image.resize(..., BILINEAR)` does it: across first, each
/// row's sums back to bytes, then down.
pub fn resize(rgb: &[u8], from: (usize, usize), to: (usize, usize)) -> Vec<u8> {
    let ((width, height), (out_width, out_height)) = (from, to);
    let across = coefficients(width, out_width);
    let mut wide = vec![0u8; 3 * out_width * height];
    for row in 0..height {
        for (column, (first, weights)) in across.iter().enumerate() {
            for colour in 0..3 {
                let sum = weights.iter().enumerate().fold(
                    1i64 << (PRECISION - 1),
                    |sum, (at, weight)| {
                        sum + i64::from(rgb[(row * width + first + at) * 3 + colour]) * weight
                    },
                );
                wide[(row * out_width + column) * 3 + colour] = clip8(sum);
            }
        }
    }
    let down = coefficients(height, out_height);
    let mut out = vec![0u8; 3 * out_width * out_height];
    for (row, (first, weights)) in down.iter().enumerate() {
        for column in 0..out_width {
            for colour in 0..3 {
                let sum = weights.iter().enumerate().fold(
                    1i64 << (PRECISION - 1),
                    |sum, (at, weight)| {
                        sum + i64::from(wide[((first + at) * out_width + column) * 3 + colour])
                            * weight
                    },
                );
                out[(row * out_width + column) * 3 + colour] = clip8(sum);
            }
        }
    }
    out
}

/// The middle [`SIDE`] square of red, green and blue bytes `size` in size
/// (each side at least [`SIDE`]), as Python's `(w - 256) // 2` crops it.
pub fn middle(rgb: &[u8], (width, height): (usize, usize)) -> Vec<u8> {
    let (left, top) = ((width - SIDE) / 2, (height - SIDE) / 2);
    let mut out = Vec::with_capacity(BYTES);
    for row in top..top + SIDE {
        out.extend_from_slice(&rgb[(row * width + left) * 3..(row * width + left + SIDE) * 3]);
    }
    out
}

/// The picture as the model takes it, from red, green and blue bytes `size`
/// in size: its short side scaled to [`SIDE`] ([`scaled`], [`resize`]) and
/// the middle square kept ([`middle`]). `None` for bytes that aren't that
/// size.
pub fn prepared(rgb: &[u8], (width, height): (usize, usize)) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || rgb.len() != 3 * width * height {
        return None;
    }
    let to = scaled(width, height);
    Some(middle(&resize(rgb, (width, height), to), to))
}

/// The square the read takes around a face, `(x, y, width, height)` in the
/// picture's pixels, in a picture `size` in size: [`AROUND`] face heights
/// wide, the face's centre a fifth of the side above the square's middle
/// (30% down it, so the hands and the desk below are in it), whole pixels
/// (halves up), kept inside the picture: `(left, top, side)`. `None` for a
/// face near enough that the square would be as wide as the picture's short
/// side (the person near the lamp is read from the middle square, exactly
/// as before), a face of no height, numbers that aren't numbers or a
/// picture of nothing.
pub fn around(face: [f32; 4], (width, height): (usize, usize)) -> Option<(usize, usize, usize)> {
    let [x, y, face_width, face_height] = face.map(f64::from);
    if width == 0
        || height == 0
        || face_height <= 0.0
        || ![x, y, face_width, face_height]
            .iter()
            .all(|value| value.is_finite())
    {
        return None;
    }
    // Python's `math.floor(v + 0.5)`, as face_crop.py rounds.
    let half_up = |value: f64| (value + 0.5).floor();
    let side = half_up(f64::from(AROUND) * face_height).max(1.0) as usize;
    if side >= width.min(height) {
        return None;
    }
    let span = side as f64;
    let (middle_x, middle_y) = (x + face_width / 2.0, y + face_height / 2.0 + 0.2 * span);
    let left = (half_up(middle_x - span / 2.0).max(0.0) as usize).min(width - side);
    let top = (half_up(middle_y - span / 2.0).max(0.0) as usize).min(height - side);
    Some((left, top, side))
}

/// The picture as the model takes it around a face ([`around`]), from red,
/// green and blue bytes `size` in size: that square resized to [`SIDE`] as
/// Pillow's `crop(...).resize((256, 256), BILINEAR)` does it. `None` for
/// bytes that aren't that size or a face [`around`] refuses.
pub fn prepared_around(
    rgb: &[u8],
    (width, height): (usize, usize),
    face: [f32; 4],
) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || rgb.len() != 3 * width * height {
        return None;
    }
    let (left, top, side) = around(face, (width, height))?;
    let mut square = Vec::with_capacity(3 * side * side);
    for row in top..top + side {
        square.extend_from_slice(&rgb[(row * width + left) * 3..(row * width + left + side) * 3]);
    }
    Some(resize(&square, (side, side), (SIDE, SIDE)))
}

/// The tallest of a look's faces, `(x, y, width, height)` in its picture's
/// pixels: the one the read is cut around. `None` with no face.
pub fn tallest(faces: &[crate::faces::Face]) -> Option<[f32; 4]> {
    faces
        .iter()
        .max_by(|one, other| one.height.total_cmp(&other.height))
        .map(|face| [face.x, face.y, face.width, face.height])
}

/// The look's picture (blue, green and red planes, the frame in its top
/// left [`Picture::filled`]) as the model takes it: around `face`
/// ([`prepared_around`]), or with no face (or one [`around`] refuses) its
/// middle square ([`prepared`]). `None` for a picture with nothing in it.
pub fn picture_bytes(picture: &Picture, face: Option<[f32; 4]>) -> Option<Vec<u8>> {
    let (width, height) = picture.filled;
    let plane = WIDTH * HEIGHT;
    if width == 0
        || height == 0
        || width > WIDTH
        || height > HEIGHT
        || picture.planes.len() != 3 * plane
    {
        return None;
    }
    let mut rgb = Vec::with_capacity(3 * width * height);
    for row in 0..height {
        for column in 0..width {
            // Red is the last plane, blue the first.
            rgb.extend([2, 1, 0].map(|colour| {
                picture.planes[colour * plane + row * WIDTH + column]
                    .round()
                    .clamp(0.0, 255.0) as u8
            }));
        }
    }
    face.and_then(|face| prepared_around(&rgb, (width, height), face))
        .or_else(|| prepared(&rgb, (width, height)))
}

/// `values` made of length one; `None` for numbers of no length or that
/// aren't numbers.
pub fn unit(values: &[f32]) -> Option<Vec<f32>> {
    let length = values.iter().map(|value| value * value).sum::<f32>().sqrt();
    (length.is_finite() && length > 0.0)
        .then(|| values.iter().map(|value| value / length).collect())
}

/// The head's seven shares for an embedding of length one: `W x + b`, then
/// a softmax, in [`DoingNow::ALL`]'s order. `None` for an embedding that
/// isn't [`EMBEDDING`] numbers.
pub fn shares(embedding: &[f32]) -> Option<[f32; 7]> {
    if embedding.len() != EMBEDDING {
        return None;
    }
    let mut logits = head::BIAS;
    for (logit, weights) in logits.iter_mut().zip(&head::WEIGHTS) {
        *logit += weights
            .iter()
            .zip(embedding)
            .map(|(weight, value)| weight * value)
            .sum::<f32>();
    }
    let most = logits.iter().copied().fold(f32::MIN, f32::max);
    let mut out = logits.map(|logit| (logit - most).exp());
    let total: f32 = out.iter().sum();
    out.iter_mut().for_each(|share| *share /= total);
    out.iter().all(|share| share.is_finite()).then_some(out)
}

/// What the seven shares name: the largest at [`NAMED_FROM`] or more, with
/// its share; under it, `none` with the largest share.
pub fn named(shares: &[f32; 7]) -> HumanDoingNow {
    let (index, share) = shares
        .iter()
        .copied()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((6, 0.0));
    HumanDoingNow {
        doing: if share >= NAMED_FROM {
            DoingNow::ALL[index]
        } else {
            DoingNow::None
        },
        confidence: share.clamp(0.0, 1.0),
    }
}

/// The last [`KEPT`] embeddings, each of length one, and when a face was
/// last in view: the read is their mean. Each forgetting starts a new
/// generation, so a read asked before it is dropped when it comes back.
#[derive(Debug, Default)]
pub struct Window {
    kept: VecDeque<(Instant, Vec<f32>)>,
    face_at: Option<Instant>,
    generation: u64,
}

impl Window {
    /// A face in the look at `now`.
    pub fn saw_face(&mut self, now: Instant) {
        self.face_at = Some(now);
    }

    /// The generation a picture offered now belongs to.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// How many embeddings are kept.
    pub fn len(&self) -> usize {
        self.kept.len()
    }

    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }

    /// Drops every embedding kept; a read under way is dropped when it
    /// comes back.
    pub fn forget(&mut self) {
        self.kept.clear();
        self.generation += 1;
    }

    /// After no face for [`FORGET_AFTER`], [`Window::forget`]; whether it
    /// did.
    pub fn forget_if_gone(&mut self, now: Instant) -> bool {
        let gone = !self.kept.is_empty()
            && self
                .face_at
                .is_none_or(|at| now.saturating_duration_since(at) >= FORGET_AFTER);
        if gone {
            self.forget();
        }
        gone
    }

    /// The mean of the kept embeddings, made of length one.
    pub fn mean(&self) -> Option<Vec<f32>> {
        let (_, first) = self.kept.front()?;
        let mut sum = vec![0.0f32; first.len()];
        for (_, embedding) in &self.kept {
            sum.iter_mut()
                .zip(embedding)
                .for_each(|(to, value)| *to += value);
        }
        unit(&sum)
    }

    /// One embedding back from pai-npu for a picture of `generation`: kept
    /// (the oldest past [`KEPT`], and any older than [`SPAN`], dropped) and
    /// the read of the window made, or dropped if a forgetting came since it
    /// was asked.
    pub fn push(&mut self, generation: u64, embedding: &[f32]) -> Option<HumanDoingNow> {
        self.push_at(generation, embedding, Instant::now())
    }

    /// [`Window::push`] at `now`.
    pub fn push_at(
        &mut self,
        generation: u64,
        embedding: &[f32],
        now: Instant,
    ) -> Option<HumanDoingNow> {
        if generation != self.generation || embedding.len() != EMBEDDING {
            return None;
        }
        self.kept.push_back((now, unit(embedding)?));
        while self.kept.len() > KEPT
            || self
                .kept
                .front()
                .is_some_and(|(at, _)| now.saturating_duration_since(*at) > SPAN)
        {
            self.kept.pop_front();
        }
        self.mean()
            .and_then(|mean| shares(&mean))
            .map(|shares| named(&shares))
    }
}

/// A read come back from pai-npu, said only while the yes still holds: a
/// read asked before the yes went (it may come back up to
/// `npu::ACTIVITY_WAIT` later) is dropped, with every embedding kept.
pub fn said_with_yes(window: &mut Window, read: HumanDoingNow, yes: bool) -> Option<HumanDoingNow> {
    if yes {
        Some(read)
    } else {
        window.forget();
        None
    }
}

/// One look as the call cue counts it.
#[derive(Clone, Copy, Debug)]
struct CueLook {
    at_us: u64,
    /// Exactly one face in it.
    one: bool,
    /// That one face read speaking.
    speaking: bool,
    /// The voice saying something (`voice/state` `speaking`).
    answering: bool,
}

/// "Speaking, and not to the lamp, is on a call" (lamp-vision-evals
/// `tools/activity/call_cue.py`): over the last 20 s of looks, one face in
/// view in at least half of them, that face read speaking in at least
/// [`CUE_SPEAKING_S`] of its seconds (a second reads speaking when half its
/// looks do), and the voice saying nothing in them. From the eyes' own
/// speaking read (any `yes` on `humans/faces/tracked`) and the `voice/state`
/// they read for the answer's turn, so it needs `PAI_EYES_SPEAKING=on`;
/// without either, it never holds. Times only, in memory, for 20 s.
#[derive(Debug, Default)]
pub struct CallCue {
    looks: VecDeque<CueLook>,
}

impl CallCue {
    /// Drops every look kept: the camera closed, so its 20 s of looks are
    /// no longer the person's now.
    pub fn forget(&mut self) {
        self.looks.clear();
    }

    /// How many looks are kept.
    pub fn len(&self) -> usize {
        self.looks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.looks.is_empty()
    }

    /// One look at `at_us`: its faces, how many of them read speaking, and
    /// whether the voice was saying something.
    pub fn looked(&mut self, at_us: u64, faces: usize, speaking: usize, answering: bool) {
        while self
            .looks
            .front()
            .is_some_and(|look| at_us.saturating_sub(look.at_us) >= CUE_WINDOW_US)
        {
            self.looks.pop_front();
        }
        self.looks.push_back(CueLook {
            at_us,
            one: faces == 1,
            speaking: faces == 1 && speaking >= 1,
            answering,
        });
    }

    /// When the cue holds at `now_us`, the share of the 20 s read speaking.
    pub fn holds(&self, now_us: u64) -> Option<f32> {
        const SECONDS: usize = (CUE_WINDOW_US / 1_000_000) as usize;
        let mut bins = [(0usize, 0usize); SECONDS];
        let (mut looks, mut one, mut answering) = (0usize, 0usize, false);
        for look in &self.looks {
            let ago = now_us.saturating_sub(look.at_us);
            if ago >= CUE_WINDOW_US || look.at_us > now_us {
                continue;
            }
            let bin = &mut bins[(ago / 1_000_000) as usize];
            bin.0 += 1;
            bin.1 += usize::from(look.speaking);
            looks += 1;
            one += usize::from(look.one);
            answering |= look.answering;
        }
        let speaking = bins
            .iter()
            .filter(|(looks, speaking)| *looks > 0 && speaking * 2 >= *looks)
            .count();
        (looks > 0 && one * 2 >= looks && speaking >= CUE_SPEAKING_S && !answering)
            .then(|| speaking as f32 / SECONDS as f32)
    }

    /// `read` as said at `now_us`: `on_a_call` at the speaking share while
    /// the cue holds, else as the head named it.
    pub fn over(&self, read: HumanDoingNow, now_us: u64) -> HumanDoingNow {
        match self.holds(now_us) {
            Some(share) => HumanDoingNow {
                doing: DoingNow::OnACall,
                confidence: share,
            },
            None => read,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    /// The test picture PIL was run on: red, green and blue rising in
    /// different ways across and down.
    fn pattern(width: usize, height: usize) -> Vec<u8> {
        let mut rgb = Vec::with_capacity(3 * width * height);
        for y in 0..height {
            for x in 0..width {
                rgb.extend([
                    ((x * 7 + y * 3) % 256) as u8,
                    ((x * x + y) % 256) as u8,
                    ((x ^ y) % 256) as u8,
                ]);
            }
        }
        rgb
    }

    #[test]
    fn the_look_is_scaled_to_256_and_its_middle_kept_as_pillow_does() {
        assert_eq!(scaled(320, 240), (341, 256));
        assert_eq!(scaled(240, 320), (256, 341));
        assert_eq!(scaled(320, 180), (455, 256));
        assert_eq!(scaled(256, 256), (256, 256));
        // Pillow 13's `resize((341, 256), BILINEAR)` and the middle crop of
        // this picture, byte for byte (lamp-vision-evals, clip_activity.py's
        // `pixels` before its / 255).
        let bytes = prepared(&pattern(320, 240), (320, 240)).unwrap();
        assert_eq!(bytes.len(), BYTES);
        let pixel = |row: usize, column: usize| {
            let at = (row * SIDE + column) * 3;
            [bytes[at], bytes[at + 1], bytes[at + 2]]
        };
        assert_eq!(pixel(0, 0), [20, 173, 39]);
        assert_eq!(pixel(100, 37), [32, 183, 21]);
        assert_eq!(pixel(255, 255), [108, 68, 248]);
        assert_eq!(pixel(128, 200), [157, 189, 155]);
        assert_eq!(
            bytes.iter().map(|&byte| u64::from(byte)).sum::<u64>(),
            25_124_143
        );
        let digest: String = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            digest,
            "ab88ad518f139a6703b62e0d7897b58bc14713777070caadcaf478c4526f35d8"
        );
        assert!(prepared(&[0; 10], (320, 240)).is_none());
        assert!(prepared(&[], (0, 0)).is_none());
    }

    #[test]
    fn the_square_around_the_face_is_cut_and_scaled_as_pillow_does() {
        // face_crop.py's `box` at AROUND (lamp-vision-evals), whole pixels,
        // halves up, kept inside the 320 by 240 look.
        assert_eq!(
            around([150.0, 80.0, 20.0, 24.0], (320, 240)),
            Some((76, 42, 168))
        );
        // 22.5 high: 157.5 wide, half up to 158; pushed in from the corner.
        assert_eq!(
            around([300.0, 200.0, 18.0, 22.5], (320, 240)),
            Some((162, 82, 158))
        );
        // A face near the lamp, whose square would be the look's whole
        // height (252 and 672 wide): none, so the middle square, as before.
        assert_eq!(around([150.0, 60.0, 30.0, 36.0], (320, 240)), None);
        assert_eq!(around([100.0, 30.0, 80.0, 96.0], (320, 240)), None);
        // 34.2 high: 239.4 wide, 239, the largest square cut.
        assert_eq!(
            around([150.0, 60.0, 30.0, 34.2], (320, 240)),
            Some((46, 1, 239))
        );
        // 34.3 high: 240.1 wide, 240, exactly the look's height: the middle
        // square (a square as tall as the look is no cut).
        assert_eq!(around([150.0, 60.0, 30.0, 34.3], (320, 240)), None);
        assert_eq!(around([10.0, 5.0, 6.0, 6.5], (320, 240)), Some((0, 0, 46)));
        assert_eq!(around([10.0, 5.0, 6.0, 0.0], (320, 240)), None);
        assert_eq!(around([f32::NAN, 5.0, 6.0, 6.0], (320, 240)), None);
        assert_eq!(around([10.0, 5.0, 6.0, 6.0], (0, 240)), None);
        // Pillow 13's `crop((76, 42, 244, 210)).resize((256, 256), BILINEAR)`
        // of the test picture, byte for byte.
        let bytes =
            prepared_around(&pattern(320, 240), (320, 240), [150.0, 80.0, 20.0, 24.0]).unwrap();
        assert_eq!(bytes.len(), BYTES);
        let pixel = |row: usize, column: usize| {
            let at = (row * SIDE + column) * 3;
            [bytes[at], bytes[at + 1], bytes[at + 2]]
        };
        assert_eq!(pixel(0, 0), [146, 186, 102]);
        assert_eq!(pixel(100, 37), [124, 117, 12]);
        assert_eq!(pixel(255, 255), [24, 122, 34]);
        assert_eq!(pixel(128, 200), [35, 215, 177]);
        assert_eq!(
            bytes.iter().map(|&byte| u64::from(byte)).sum::<u64>(),
            25_225_605
        );
        let digest: String = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            digest,
            "bfaa23660dc5dcb80e7c4b396b4f9e157511ac83bff409f137cfd6d5921fadbf"
        );
        assert!(prepared_around(&[0; 10], (320, 240), [150.0, 80.0, 20.0, 24.0]).is_none());
    }

    #[test]
    fn the_read_is_cut_around_the_tallest_face_or_else_the_middle() {
        let face = |x: f32, width: f32, height: f32| crate::faces::Face {
            score: 0.9,
            x,
            y: 40.0,
            width,
            height,
            marks: [(0.0, 0.0); 5],
        };
        assert_eq!(tallest(&[]), None);
        assert_eq!(
            tallest(&[
                face(10.0, 40.0, 20.0),
                face(200.0, 28.0, 36.0),
                face(90.0, 30.0, 30.0)
            ]),
            Some([200.0, 40.0, 28.0, 36.0])
        );
        let rgb = pattern(320, 240);
        let plane = WIDTH * HEIGHT;
        let mut planes = vec![0.0f32; 3 * plane];
        for row in 0..240 {
            for column in 0..320 {
                for colour in 0..3 {
                    planes[colour * plane + row * WIDTH + column] =
                        f32::from(rgb[(row * 320 + column) * 3 + 2 - colour]);
                }
            }
        }
        let picture = Picture {
            planes,
            filled: (320, 240),
        };
        let at = [150.0, 80.0, 20.0, 24.0];
        let cut = picture_bytes(&picture, Some(at));
        assert!(cut.is_some());
        assert_eq!(cut, prepared_around(&rgb, (320, 240), at));
        // No face, one near the lamp or one of no height: the middle
        // square, byte for byte as before.
        let middle = prepared(&rgb, (320, 240));
        assert_ne!(cut, middle);
        assert_eq!(picture_bytes(&picture, None), middle);
        assert_eq!(
            picture_bytes(&picture, Some([150.0, 60.0, 30.0, 36.0])),
            middle
        );
        assert_eq!(
            picture_bytes(&picture, Some([150.0, 60.0, 30.0, 0.0])),
            middle
        );
    }

    #[test]
    fn a_constant_colour_stays_constant_and_the_planes_are_read_red_first() {
        let rgb: Vec<u8> = [10u8, 120, 250].repeat(320 * 240);
        let bytes = prepared(&rgb, (320, 240)).unwrap();
        assert!(bytes.chunks_exact(3).all(|pixel| pixel == [10, 120, 250]));
        // The look's planes are blue, green and red, the frame in the top
        // left: the spare rows below it are never read.
        let plane = WIDTH * HEIGHT;
        let mut planes = vec![0.0f32; 3 * plane];
        for (colour, value) in [250.0, 120.0, 10.0].into_iter().enumerate() {
            for row in 0..240 {
                planes[colour * plane + row * WIDTH..colour * plane + row * WIDTH + 320]
                    .fill(value);
            }
        }
        let picture = Picture {
            planes,
            filled: (320, 240),
        };
        assert_eq!(picture_bytes(&picture, None).unwrap(), bytes);
        // The left half dark and the right half light: the crop keeps the
        // middle, so both halves are still there, either side of the middle.
        let mut halves = vec![0u8; 3 * 320 * 240];
        for row in 0..240 {
            halves[(row * 320 + 160) * 3..(row * 320 + 320) * 3].fill(255);
        }
        let bytes = prepared(&halves, (320, 240)).unwrap();
        let red = |row: usize, column: usize| bytes[(row * SIDE + column) * 3];
        assert_eq!((red(128, 0), red(128, 255)), (0, 255));
        assert_eq!((red(128, 120), red(128, 135)), (0, 255));
        assert!(
            picture_bytes(
                &Picture {
                    planes: vec![0.0; 3 * plane],
                    filled: (0, 0)
                },
                Some([10.0, 10.0, 20.0, 20.0])
            )
            .is_none()
        );
    }

    #[test]
    fn the_embeddings_are_made_of_length_one_and_averaged() {
        assert!(unit(&[0.0; 4]).is_none());
        assert!(unit(&[f32::NAN, 1.0]).is_none());
        let made = unit(&[3.0, 4.0]).unwrap();
        assert!((made[0] - 0.6).abs() < 1e-6 && (made[1] - 0.8).abs() < 1e-6);
        // Two opposite pictures' embeddings, each made of length one first,
        // average to the middle direction, of length one again.
        let mut window = Window::default();
        let mut a = vec![0.0f32; EMBEDDING];
        let mut b = vec![0.0f32; EMBEDDING];
        a[0] = 10.0;
        b[1] = 0.5;
        window.push(0, &a);
        window.push(0, &b);
        let mean = window.mean().unwrap();
        let half = std::f32::consts::FRAC_1_SQRT_2;
        assert!((mean[0] - half).abs() < 1e-6 && (mean[1] - half).abs() < 1e-6);
        assert!(mean[2..].iter().all(|value| *value == 0.0));
        // Only the last four are kept.
        for _ in 0..KEPT {
            window.push(0, &a);
        }
        assert_eq!(window.len(), KEPT);
        assert!((window.mean().unwrap()[0] - 1.0).abs() < 1e-6);
        // An embedding of the wrong size, or of no length, is not kept.
        assert!(window.push(0, &[1.0; 10]).is_none());
        assert!(window.push(0, &vec![0.0; EMBEDDING]).is_none());
        assert_eq!(window.len(), KEPT);
    }

    #[test]
    fn an_embedding_older_than_the_span_leaves_the_mean() {
        let start = Instant::now();
        let mut window = Window::default();
        let mut one = vec![0.0f32; EMBEDDING];
        one[0] = 1.0;
        let mut other = vec![0.0f32; EMBEDDING];
        other[1] = 1.0;
        window.push_at(0, &one, start);
        window.push_at(0, &other, start + READ_EVERY);
        assert_eq!(window.len(), 2);
        // The first past the span goes; the second, 21 s old, stays.
        window.push_at(0, &other, start + SPAN + Duration::from_millis(1));
        assert_eq!(window.len(), 2);
        // Asks that failed for longer than the span: only the new one stays.
        window.push_at(0, &other, start + 2 * SPAN + READ_EVERY);
        assert_eq!(window.len(), 1);
        let mean = window.mean().unwrap();
        assert!((mean[1] - 1.0).abs() < 1e-6 && mean[0].abs() < 1e-6);
        assert_eq!(SPAN, Duration::from_millis(26_250));
    }

    #[test]
    fn the_head_gives_seven_shares_and_names_the_largest_from_its_line() {
        assert_eq!(head::CLASSES.len(), DoingNow::ALL.len());
        for (name, doing) in head::CLASSES.iter().zip(DoingNow::ALL) {
            assert_eq!(serde_json::to_value(doing).unwrap(), *name);
        }
        let mut embedding = vec![0.0f32; EMBEDDING];
        embedding[7] = 1.0;
        let shares = shares(&embedding).unwrap();
        assert!((shares.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        // W x + b by hand, for x one at 7: each class's weight there and its
        // bias, through the softmax.
        let logits: Vec<f32> = (0..7)
            .map(|class| head::WEIGHTS[class][7] + head::BIAS[class])
            .collect();
        let total: f32 = logits.iter().map(|logit| logit.exp()).sum();
        for (share, logit) in shares.iter().zip(&logits) {
            assert!((share - logit.exp() / total).abs() < 1e-5);
        }
        assert!(super::shares(&[0.0; 10]).is_none());
        // The 0.35 line: at it the largest is named, under it `none`.
        let at = [0.35, 0.2, 0.15, 0.1, 0.1, 0.05, 0.05];
        assert_eq!(
            named(&at),
            HumanDoingNow {
                doing: DoingNow::Working,
                confidence: 0.35
            }
        );
        let under = [0.15, 0.15, 0.1, 0.1, 0.34, 0.1, 0.06];
        assert_eq!(
            named(&under),
            HumanDoingNow {
                doing: DoingNow::None,
                confidence: 0.34
            }
        );
        assert_eq!(NAMED_FROM, 0.35);
        let none = [0.05, 0.05, 0.05, 0.05, 0.05, 0.05, 0.7];
        assert_eq!(named(&none).doing, DoingNow::None);
        let call = [0.0, 0.0, 0.0, 0.1, 0.8, 0.1, 0.0];
        assert_eq!(named(&call).doing, DoingNow::OnACall);
    }

    #[test]
    fn a_read_that_comes_back_after_the_yes_went_is_dropped_with_the_window() {
        let mut window = Window::default();
        let read = window.push(0, &[0.1f32; EMBEDDING]).unwrap();
        assert_eq!(said_with_yes(&mut window, read, true), Some(read));
        assert_eq!(window.len(), 1);
        assert_eq!(said_with_yes(&mut window, read, false), None);
        assert!(window.is_empty());
        // A read asked before that forgetting is dropped when it comes back.
        assert!(window.push(0, &[0.1f32; EMBEDDING]).is_none());
    }

    #[test]
    fn the_call_cue_forgets_its_looks_with_the_camera() {
        let mut cue = CallCue::default();
        for second in 0..20u64 {
            cue.looked(second * 1_000_000, 1, 1, false);
        }
        assert_eq!(cue.len(), 20);
        cue.forget();
        assert!(cue.is_empty());
        let read = HumanDoingNow {
            doing: DoingNow::Working,
            confidence: 0.6,
        };
        // With no looks kept, the cue says nothing over the head's read.
        assert_eq!(cue.over(read, 20_000_000), read);
    }

    #[test]
    fn the_head_names_the_file_it_was_made_from() {
        // head.rs's header records its JSON's SHA-256; `head::SOURCE`, which
        // the journal names when the read starts, carries the same file's.
        let text = include_str!("doing_now/head.rs");
        let sha = text
            .lines()
            .find_map(|line| line.strip_prefix("//! That file's SHA-256: `"))
            .and_then(|rest| rest.strip_suffix("`."))
            .unwrap();
        let (file, start) = head::SOURCE.split_once(' ').unwrap();
        assert!(file.ends_with(".json") && text.contains(file));
        assert_eq!(start.len(), 16);
        assert!(sha.len() == 64 && sha.starts_with(start));
    }

    #[test]
    fn the_window_is_forgotten_after_30_s_with_no_face_and_a_late_read_dropped() {
        let start = Instant::now();
        let mut window = Window::default();
        let embedding = vec![0.1f32; EMBEDDING];
        window.saw_face(start);
        assert!(window.push(window.generation(), &embedding).is_some());
        assert!(!window.forget_if_gone(start + FORGET_AFTER - Duration::from_millis(1)));
        assert_eq!(window.len(), 1);
        // A face again keeps it.
        window.saw_face(start + Duration::from_secs(20));
        assert!(!window.forget_if_gone(start + FORGET_AFTER + Duration::from_secs(1)));
        let asked = window.generation();
        assert!(window.forget_if_gone(start + Duration::from_secs(50)));
        assert!(window.is_empty());
        // A read asked before the forgetting comes back to nothing.
        assert!(window.push(asked, &embedding).is_none());
        assert!(window.is_empty());
        assert!(window.push(window.generation(), &embedding).is_some());
        // The yes gone: forgotten at once.
        window.forget();
        assert!(window.is_empty());
        assert!(!window.forget_if_gone(start + Duration::from_secs(500)));
    }

    #[test]
    fn the_seen_activity_yes_is_read_as_every_reader_reads_it() {
        assert_eq!(
            consent::file_in(Path::new(consent::FOLDER), consent::SEEN_ACTIVITY).unwrap(),
            Path::new(SEEN_ACTIVITY_FILE)
        );
        let folder = std::env::temp_dir().join(format!("lamp-doing-now-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("seen-activity.json");
        assert!(!seen_activity_allowed(&file, false));
        std::fs::write(
            &file,
            consent::bytes(consent::SEEN_ACTIVITY, 9, consent::BY_APP),
        )
        .unwrap();
        assert!(seen_activity_allowed(&file, false));
        std::fs::write(
            &file,
            consent::no_bytes(consent::SEEN_ACTIVITY, 9, consent::BY_VOICE),
        )
        .unwrap();
        assert!(!seen_activity_allowed(&file, true));
        // Another key's yes is not this one.
        std::fs::write(
            &file,
            consent::bytes(consent::FACE_EXPRESSIONS, 9, consent::BY_APP),
        )
        .unwrap();
        assert!(!seen_activity_allowed(&file, false));
        // No file: a yes only by default, and only once the old noes are
        // done (`consent::OLD_NOS_DONE` beside it), as every reader takes it.
        std::fs::remove_file(&file).unwrap();
        assert!(!seen_activity_allowed(&file, true));
        std::fs::write(folder.join(consent::OLD_NOS_DONE), b"").unwrap();
        assert!(seen_activity_allowed(&file, true));
        assert!(!seen_activity_allowed(&file, false));
        // A kept no stays a no by default.
        std::fs::write(
            &file,
            consent::no_bytes(consent::SEEN_ACTIVITY, 9, consent::BY_VOICE),
        )
        .unwrap();
        assert!(!seen_activity_allowed(&file, true));
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// The gate at the offer: no picture is offered without the seen-activity
    /// yes, and the yes is read only once the read is due.
    #[test]
    fn the_read_is_offered_only_with_the_seen_activity_yes() {
        use crate::seems::Due;
        let folder =
            std::env::temp_dir().join(format!("lamp-doing-now-due-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("seen-activity.json");
        // No file and the default off: no yes, nothing offered.
        assert_eq!(due_by(None, &file, false), Due::NoYes);
        // No file and the default on, once the old noes are done: offered.
        std::fs::write(folder.join(consent::OLD_NOS_DONE), b"").unwrap();
        assert_eq!(due_by(None, &file, true), Due::Now);
        assert_eq!(due_by(None, &file, false), Due::NoYes);
        // A kept no: nothing offered, whatever the default.
        std::fs::write(
            &file,
            consent::no_bytes(consent::SEEN_ACTIVITY, 9, consent::BY_VOICE),
        )
        .unwrap();
        assert_eq!(due_by(None, &file, true), Due::NoYes);
        assert_eq!(due_by(None, &file, false), Due::NoYes);
        assert_eq!(due(None, &file), Due::NoYes);
        // Another key's yes is not this one.
        std::fs::write(
            &file,
            consent::bytes(consent::FACE_EXPRESSIONS, 9, consent::BY_APP),
        )
        .unwrap();
        assert_eq!(due_by(None, &file, false), Due::NoYes);
        // The yes: offered once the time has come, never sooner.
        std::fs::write(
            &file,
            consent::bytes(consent::SEEN_ACTIVITY, 9, consent::BY_APP),
        )
        .unwrap();
        assert_eq!(due_by(None, &file, false), Due::Now);
        assert_eq!(due(None, &file), Due::Now);
        assert_eq!(due_by(Some(Instant::now()), &file, false), Due::NotYet);
        let long_ago = Instant::now().checked_sub(READ_EVERY);
        if long_ago.is_some() {
            assert_eq!(due_by(long_ago, &file, false), Due::Now);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Four looks a second for `seconds` from `from_s`.
    fn looks(
        cue: &mut CallCue,
        from_s: u64,
        seconds: u64,
        faces: usize,
        speaking: usize,
        answering: bool,
    ) {
        for quarter in 0..seconds * 4 {
            cue.looked(
                from_s * 1_000_000 + quarter * 250_000,
                faces,
                speaking,
                answering,
            );
        }
    }

    #[test]
    fn the_call_cue_holds_for_one_face_speaking_half_of_20_s_the_voice_quiet() {
        let read = HumanDoingNow {
            doing: DoingNow::Working,
            confidence: 0.9,
        };
        let mut cue = CallCue::default();
        // 12 s quiet, then 8 s speaking: not yet.
        looks(&mut cue, 0, 12, 1, 0, false);
        looks(&mut cue, 12, 8, 1, 1, false);
        let now = 20_000_000 - 1;
        assert_eq!(cue.holds(now), None);
        assert_eq!(cue.over(read, now), read);
        // Two more seconds: 10 of the last 20 s.
        looks(&mut cue, 20, 2, 1, 1, false);
        let now = 22_000_000 - 1;
        let share = cue.holds(now).unwrap();
        assert!((share - 0.5).abs() < 1e-6, "{share}");
        assert_eq!(
            cue.over(read, now),
            HumanDoingNow {
                doing: DoingNow::OnACall,
                confidence: share
            }
        );
        // The voice saying something in the window: the person may be
        // talking to the lamp.
        let mut answered = CallCue::default();
        looks(&mut answered, 0, 19, 1, 1, false);
        looks(&mut answered, 19, 1, 1, 1, true);
        assert_eq!(answered.holds(20_000_000 - 1), None);
        // ...until it is 20 s behind.
        looks(&mut answered, 20, 20, 1, 1, false);
        assert!(answered.holds(40_000_000 - 1).is_some());
        // Two faces in view: a conversation in the room, not a call.
        let mut two = CallCue::default();
        looks(&mut two, 0, 20, 2, 2, false);
        assert_eq!(two.holds(20_000_000 - 1), None);
        // Nobody: no looks at all, or none in the last 20 s.
        assert_eq!(CallCue::default().holds(1_000_000), None);
        assert_eq!(cue.holds(100_000_000), None);
    }
}
