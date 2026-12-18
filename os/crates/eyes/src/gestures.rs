//! Gestures (the vision goal "95% of waves and gestures seen"): a raised
//! hand, judged from the hands each look finds ([`crate::hands`], on the
//! NPU), and said once on `humans/gestures` (`pai_msgs::HumanGesture`).
//! This module is the judging alone, numbers in and gestures out; the
//! eyes' look feeds it ([`crate::hands_look`]). The thumbs-up and the point
//! (their rules said 1.1 and 6.8 an hour on the desk's nobody-gesturing
//! video, over the 1 an hour bar) and the wave (from the body's points)
//! come later.
//!
//! - **Held, and still.** A raised hand is said when the same hand holds it
//!   [`HOLD_LOOKS`] looks in a row, moving no more than [`RAISED_STILL_PALMS`]
//!   of its palm from look to look: about 1.5 s at four looks a second. Once,
//!   and again only after the hand is seen without it [`RE_ARM_LOOKS`]
//!   looks in a row or is gone: a finger misread for a look while the hand
//!   stays up says nothing twice.
//! - **Where a person shows it.** An open, upright palm above the neck and
//!   beside the head ([`RAISED_BESIDE`] face widths or more from the face's
//!   middle): not a hand over the face, at the mouth or in the hair.
//! - **Only a near person's.** Hands are judged only in a look that found
//!   a near face, and only inside the square they were looked for in around
//!   it ([`Face::reaches`], `hands::Square::around_face`).
//!
//! The numbers were set on HaGRID's dev split and half the desk's
//! nobody-gesturing video (`lamp-vision-evals/tools/gestures`, whose
//! `lamp_rules.py` runs this same judging; `docs/eyes.md`, "Gestures").
use crate::hands::Pose;

/// A raised hand is said after this many looks of it in a row: 1.25 to
/// 1.5 s at four looks a second (5 before 19 Dec; with
/// [`RAISED_STILL_PALMS`], chosen on tuning sets only: no false raised hand
/// on the desk video's training half, 1 in Charades' 7.8 tuning hours
/// against 7, HaGRID's palms the same; `docs/eyes.md`, "Gestures").
pub const HOLD_LOOKS: u32 = 6;
/// A hold starts again when the hand moved more than this share of its
/// palm since the look before: a gesture shown is held still. It stays the
/// bar for every kind of gesture (#10818 adds the thumbs-up and the index
/// up, held still to this); the raised hand's own [`RAISED_STILL_PALMS`] is
/// stricter, so for the raised hand alone, as here, this check never
/// decides by itself.
pub const STILL_PALMS: f32 = 0.5;
/// A raised hand's hold starts again when the hand moved more than this
/// share of its palm since the look before (half, [`STILL_PALMS`], before
/// 19 Dec): a hand raised to the lamp is held still; one resting beside
/// the face at a table drifts.
pub const RAISED_STILL_PALMS: f32 = 0.25;
/// A gesture said is said again only after the hand was seen without it
/// this many looks in a row.
pub const RE_ARM_LOOKS: u32 = 3;
/// A raised hand's centre is at least this many face widths across from
/// the face's middle: beside the head, not over the face.
pub const RAISED_BESIDE: f32 = 0.8;
/// A hand not seen this long is gone.
pub const HAND_GONE_US: u64 = 700_000;
/// A hand in the next look is the same hand within this many palms.
pub const SAME_HAND_PALMS: f32 = 2.5;

/// A gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    RaisedHand,
}

impl Kind {
    /// Its word on `humans/gestures`.
    pub fn word(self) -> &'static str {
        match self {
            Self::RaisedHand => "raised_hand",
        }
    }
}

/// One hand a look found, in shares of the frame: its centre, its palm's
/// length (the wrist to the middle finger's root) as a share of the
/// frame's width, its still gesture, and how sure the model is of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandSeen {
    pub x: f32,
    pub y: f32,
    pub palm: f32,
    pub pose: Option<Pose>,
    pub presence: f32,
}

/// The near person's face, as the look found it: its box in shares of the
/// frame (left, top, width, height).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Face {
    /// Whether a point is in the square the hands are looked for in
    /// (`hands::Square::around_face`: 5.5 face widths across, centred half
    /// a face width below the face's centre), in shares of a frame `aspect`
    /// (its width over its height) wide.
    pub fn reaches(&self, x: f32, y: f32, aspect: f32) -> bool {
        let half_x = 2.75 * self.width;
        let half_y = 2.75 * self.width * aspect;
        let (cx, cy) = (
            self.x + self.width / 2.0,
            self.y + self.height / 2.0 + 0.5 * self.width * aspect,
        );
        (x - cx).abs() <= half_x && (y - cy).abs() <= half_y
    }

    /// The neck's height in the frame: the face's bottom and a quarter of
    /// it again.
    pub fn neck(&self) -> f32 {
        self.y + 1.25 * self.height
    }

    /// Where a point is from the face's middle, in face widths: across
    /// (right positive) and down.
    pub fn from_middle(&self, x: f32, y: f32, aspect: f32) -> (f32, f32) {
        (
            (x - (self.x + self.width / 2.0)) / self.width,
            (y - (self.y + self.height / 2.0)) / (self.width * aspect),
        )
    }
}

/// A gesture said: what, where (the hand's centre, in shares of the
/// frame), how large (the palm, as a share of the frame's width), how
/// sure, and when (the look's microseconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Said {
    pub kind: Kind,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub confidence: f32,
    pub at_us: u64,
}

const STILL: [Kind; 1] = [Kind::RaisedHand];

/// One hand followed from look to look.
#[derive(Clone, Debug)]
struct Track {
    x: f32,
    y: f32,
    palm: f32,
    at_us: u64,
    /// Each gesture's looks in a row, whether it was said, and the looks
    /// in a row the hand was seen without it since.
    runs: [u32; 1],
    said: [bool; 1],
    without: [u32; 1],
}

/// The judging's state: the hands followed.
#[derive(Clone, Debug, Default)]
pub struct Gestures {
    tracks: Vec<Track>,
}

impl Gestures {
    /// One look's hands, `face` the near person's face if the look found
    /// one, in a frame `aspect` wide (its width over its height), at
    /// `now_us`: the gestures it completes. With no near face the hands
    /// are nobody's near and judge nothing (a computer may still want them
    /// followed).
    pub fn look(
        &mut self,
        now_us: u64,
        hands: &[HandSeen],
        face: Option<Face>,
        aspect: f32,
    ) -> Vec<Said> {
        self.tracks
            .retain(|track| now_us.saturating_sub(track.at_us) <= HAND_GONE_US);
        let hands: &[HandSeen] = if face.is_some() { hands } else { &[] };
        let mut said = Vec::new();
        let mut taken = vec![false; self.tracks.len()];
        for hand in hands {
            if !(hand.x.is_finite() && hand.y.is_finite() && hand.palm > 0.0) {
                continue;
            }
            if let Some(face) = face
                && !face.reaches(hand.x, hand.y, aspect)
            {
                continue;
            }
            // The nearest track not yet taken this look, within its reach.
            let near = self
                .tracks
                .iter()
                .enumerate()
                .filter(|(index, _)| !taken[*index])
                .map(|(index, track)| {
                    // In shares of the frame's width, both ways.
                    let apart = (hand.x - track.x).hypot((hand.y - track.y) / aspect);
                    (index, apart / track.palm.max(hand.palm))
                })
                .filter(|(_, palms)| *palms <= SAME_HAND_PALMS)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(index, _)| index);
            let index = match near {
                Some(index) => index,
                None => {
                    self.tracks.push(Track {
                        x: hand.x,
                        y: hand.y,
                        palm: hand.palm,
                        at_us: now_us,
                        runs: [0; 1],
                        said: [false; 1],
                        without: [0; 1],
                    });
                    taken.push(false);
                    self.tracks.len() - 1
                }
            };
            taken[index] = true;
            let track = &mut self.tracks[index];
            // A hand that moved is not holding a gesture still.
            let moved =
                (hand.x - track.x).hypot((hand.y - track.y) / aspect) / track.palm.max(hand.palm);
            // Every kind's bar; the raised hand's stricter one below.
            if moved > STILL_PALMS {
                track.runs = [0; 1];
            }
            for (k, kind) in STILL.iter().enumerate() {
                if *kind == Kind::RaisedHand && moved > RAISED_STILL_PALMS {
                    track.runs[k] = 0;
                }
            }
            track.x = hand.x;
            track.y = hand.y;
            track.palm = hand.palm;
            track.at_us = now_us;
            let raised = hand.pose == Some(Pose::OpenPalm)
                && face.is_some_and(|face| {
                    hand.y < face.neck()
                        && face.from_middle(hand.x, hand.y, aspect).0.abs() >= RAISED_BESIDE
                });
            let now = [raised];
            for (k, &holds) in now.iter().enumerate() {
                if !holds {
                    track.runs[k] = 0;
                    track.without[k] += 1;
                    if track.without[k] >= RE_ARM_LOOKS {
                        track.said[k] = false;
                    }
                    continue;
                }
                track.without[k] = 0;
                track.runs[k] += 1;
                if track.runs[k] >= HOLD_LOOKS && !track.said[k] {
                    track.said[k] = true;
                    said.push(Said {
                        kind: STILL[k],
                        x: hand.x,
                        y: hand.y,
                        size: hand.palm,
                        confidence: hand.presence,
                        at_us: now_us,
                    });
                }
            }
        }
        // A track this look did not see starts its runs again: a still
        // gesture needs looks in a row. A miss is no look of the hand
        // without its gesture either, so the looks without it start again
        // too: what it said stays said until the hand is seen without it
        // [`RE_ARM_LOOKS`] looks in a row or is gone, and a held gesture
        // missed for a look, between looks without it or not, is not said
        // twice.
        for (index, track) in self.tracks.iter_mut().enumerate() {
            if !taken.get(index).copied().unwrap_or(false) {
                track.runs = [0; 1];
                track.without = [0; 1];
            }
        }
        said
    }
}

#[cfg(test)]
mod tests;
