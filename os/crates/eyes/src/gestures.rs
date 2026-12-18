//! Gestures (the vision goal "95% of waves and gestures seen"): a raised
//! hand, a thumbs-up and an index finger held up, judged from the hands
//! each look finds ([`crate::hands`], on the NPU; the thumbs-up and the
//! index up by [`crate::hands::pose_net`] on the CPU), and said once on
//! `humans/gestures` (`pai_msgs::HumanGesture`). This module is the
//! judging alone, numbers in and gestures out; the eyes' look feeds it
//! ([`crate::hands_look`]). The wave (from the body's points) comes later.
//!
//! - **Held, and still.** A gesture is said when the same hand holds it
//!   [`Kind::hold_looks`] looks in a row (a raised hand [`HOLD_LOOKS`], a
//!   thumbs-up or an index up [`HAND_SIGN_HOLD_LOOKS`]), moving no more than
//!   [`STILL_PALMS`] of its palm from look to look: about 1 s at four looks
//!   a second. Once, and again only after the hand is seen without it
//!   [`Kind::re_arm_looks`] looks (a raised hand [`RE_ARM_LOOKS`], a
//!   thumbs-up or an index up [`HAND_SIGN_RE_ARM_LOOKS`]) or is gone: a
//!   finger misread for a look while the hand stays up says nothing twice.
//!   A thumbs-up or an index up counts as let go only on a look where the
//!   net's chance of it is under [`LET_GO_CHANCE`]: one that dips under the
//!   net's bar, as held fingers jitter, is still held.
//! - **Where a person shows it.** A raised hand is an open, upright palm
//!   above the neck and beside the head ([`RAISED_BESIDE`] face widths or
//!   more from the face's middle): not a hand over the face, at the mouth
//!   or in the hair. A thumbs-up or an index up is anywhere in reach but
//!   over the face or at the chin ([`CHIN_ACROSS`], from [`CHIN_UP`] above
//!   the face's middle to [`CHIN_DOWN`] below it): a hand at the mouth or
//!   the chin, thinking, or held in front of the face, is not one; one held
//!   up above the head, or beside the face, is.
//! - **Only a near person's.** Hands are judged only in a look that found
//!   a near face, and only inside the square they were looked for in around
//!   it ([`Face::reaches`], `hands::Square::around_face`).
//!
//! The numbers were set on HaGRID's dev split and half the desk's
//! nobody-gesturing video (`lamp-vision-evals/tools/gestures`, whose
//! `lamp_rules.py` runs this same judging; `docs/eyes.md`, "Gestures").
use crate::hands::Pose;

/// A raised hand is said after this many looks of it in a row.
pub const HOLD_LOOKS: u32 = 5;
/// A thumbs-up or an index up is said after this many looks of it in a
/// row.
pub const HAND_SIGN_HOLD_LOOKS: u32 = 4;
/// A thumbs-up or an index up whose hand is less than this many face
/// widths across from the face's middle, and between [`CHIN_UP`] above it
/// and [`CHIN_DOWN`] below it, is a hand at the chin or the mouth or over
/// the face, not one. 0.35 and 1.1 (0.5 and 1.3 before 18 Dec) were chosen
/// on tuning sets only (HaGRID's old dev and test stills, a dev part of the
/// desk video's training half) and checked on held-out ones: HaGRID people
/// no measure had seen, and the desk video's held-out half, where no
/// gesture is said with either zone (`docs/eyes.md`, "Gestures").
pub const CHIN_ACROSS: f32 = 0.35;
/// See [`CHIN_ACROSS`].
pub const CHIN_DOWN: f32 = 1.1;
/// See [`CHIN_ACROSS`]: the zone's top, about the top of the head; a hand
/// held higher, above the head, is out of it.
pub const CHIN_UP: f32 = 0.8;
/// A hold starts again when the hand moved more than this share of its
/// palm since the look before: a gesture shown is held still.
pub const STILL_PALMS: f32 = 0.5;
/// A raised hand said is said again only after the hand was seen without
/// it this many looks.
pub const RE_ARM_LOOKS: u32 = 3;
/// A thumbs-up or an index up said is said again only after the hand was
/// seen without it this many looks (1 s at four looks a second), each a
/// look under [`LET_GO_CHANCE`] (`docs/eyes.md`, "Gestures", for what a
/// held hand's jitter does to it).
pub const HAND_SIGN_RE_ARM_LOOKS: u32 = 4;
/// A thumbs-up or an index up said is seen without only on a look where
/// the pose net's chance of it is under this, well under its bar
/// (`hands::pose_net::LEAST_SURE`): a look in between neither holds it nor
/// lets it go.
pub const LET_GO_CHANCE: f32 = 0.5;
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
    ThumbsUp,
    /// The index finger held up (a finger raised, not a point at
    /// something).
    IndexUp,
    RaisedHand,
}

impl Kind {
    /// Its word on `humans/gestures`.
    pub fn word(self) -> &'static str {
        match self {
            Self::ThumbsUp => "thumbs_up",
            Self::IndexUp => "index_up",
            Self::RaisedHand => "raised_hand",
        }
    }

    /// The looks in a row it is held before it is said.
    pub fn hold_looks(self) -> u32 {
        match self {
            Self::ThumbsUp | Self::IndexUp => HAND_SIGN_HOLD_LOOKS,
            Self::RaisedHand => HOLD_LOOKS,
        }
    }

    /// The looks without it before it is said again.
    pub fn re_arm_looks(self) -> u32 {
        match self {
            Self::ThumbsUp | Self::IndexUp => HAND_SIGN_RE_ARM_LOOKS,
            Self::RaisedHand => RE_ARM_LOOKS,
        }
    }
}

/// One hand a look found, in shares of the frame: its centre, its palm's
/// length (the wrist to the middle finger's root) as a share of the
/// frame's width, its still gesture, the pose net's chances of a
/// thumbs-up and of an index up (`hands::read`), and how sure the model is
/// it is a hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandSeen {
    pub x: f32,
    pub y: f32,
    pub palm: f32,
    pub pose: Option<Pose>,
    pub signs: [f32; 2],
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

const STILL: [Kind; 3] = [Kind::ThumbsUp, Kind::IndexUp, Kind::RaisedHand];

/// One hand followed from look to look.
#[derive(Clone, Debug)]
struct Track {
    x: f32,
    y: f32,
    palm: f32,
    at_us: u64,
    /// Each gesture's looks in a row, whether it was said, and the looks
    /// in a row the hand was seen without it since.
    runs: [u32; 3],
    said: [bool; 3],
    without: [u32; 3],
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
                        runs: [0; 3],
                        said: [false; 3],
                        without: [0; 3],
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
            if moved > STILL_PALMS {
                track.runs = [0; 3];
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
            let at_chin = face.is_some_and(|face| {
                let (across, down) = face.from_middle(hand.x, hand.y, aspect);
                across.abs() < CHIN_ACROSS && down > -CHIN_UP && down < CHIN_DOWN
            });
            let now = [
                hand.pose == Some(Pose::ThumbsUp) && !at_chin,
                hand.pose == Some(Pose::IndexUp) && !at_chin,
                raised,
            ];
            // A look without it: a thumbs-up or an index up only when the
            // net's chance of it fell well under its bar (or the hand is at
            // the chin), not when it only dipped under it.
            let under = |chance: f32| chance.is_nan() || chance < LET_GO_CHANCE;
            let let_go = [
                under(hand.signs[0]) || at_chin,
                under(hand.signs[1]) || at_chin,
                !raised,
            ];
            for (k, &holds) in now.iter().enumerate() {
                if !holds {
                    track.runs[k] = 0;
                    if let_go[k] {
                        track.without[k] += 1;
                        if track.without[k] >= STILL[k].re_arm_looks() {
                            track.said[k] = false;
                        }
                    }
                    continue;
                }
                track.without[k] = 0;
                track.runs[k] += 1;
                if track.runs[k] >= STILL[k].hold_looks() && !track.said[k] {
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
                track.runs = [0; 3];
                track.without = [0; 3];
            }
        }
        said
    }
}

#[cfg(test)]
mod tests;
