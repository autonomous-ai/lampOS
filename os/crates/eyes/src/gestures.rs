//! Gestures (the vision goal "95% of waves and gestures seen"): a raised
//! hand, a thumbs-up, an index finger held up and a wave, judged from the
//! hands each look finds ([`crate::hands`], on the NPU; the thumbs-up and
//! the index up by [`crate::hands::pose_net`] on the CPU), and said once on
//! `humans/gestures` (`pai_msgs::HumanGesture`). This module is the
//! judging alone, numbers in and gestures out; the eyes' look feeds it
//! ([`crate::hands_look`]).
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
//! - **A wave swings.** The same hand's lean (`hands::lean`: the wrist to
//!   the middle finger's root, against up) swings side to side: one way,
//!   then back by [`WAVE_SWING_DEGREES`] or more from its furthest (a
//!   turn), [`WAVE_TURNS`] turns (one way, back, and back again), each
//!   within [`WAVE_HALF_US`] of the one before and all within
//!   [`WAVE_WITHIN_US`]: 0.75 s at four looks a second, at the soonest.
//!   The hand is open (`hands::open`) on [`WAVE_OPEN_SHARE`] of its looks
//!   since its swing began, up by the face on every one of them (under
//!   [`WAVE_DOWN`] below the face's middle, under [`WAVE_UP`] above it),
//!   and beside the face or the head, not over it ([`WAVE_OVER_FACE`]), on
//!   more than [`WAVE_OVER_SHARE`] of them: hands talking at the chest, a
//!   swipe one way, a hand turning a cup, a hand in the hair or at the
//!   mouth, are not one. No model: a rule over the points the look already
//!   has. Said once; again only after the hand has not turned for
//!   [`WAVE_REST_US`], or is gone, and never within [`WAVE_COOL_US`] of the
//!   last turn of a hand whose wave was said: the same waving, its hand
//!   lost for a moment and found again, is one wave. A raised hand is not
//!   said of a hand that is waving: a wave said counts as its raised hand,
//!   and a raised hand waits while its hand's lean swung within
//!   [`WAVE_HALF_US`] (a slow wave's first turn comes after a raised
//!   hand's hold).
//!
//! The numbers were set on HaGRID's dev split and half the desk's
//! nobody-gesturing video (`lamp-vision-evals/tools/gestures`, whose
//! `lamp_rules.py` runs this same judging; `docs/eyes.md`, "Gestures"); the
//! wave's on Jester's dev clips (its train list) and the desk video
//! (`lamp-vision-evals/tools/wave/wave_rule.py` runs the same steps).
use crate::hands::Pose;

/// A raised hand is said after this many looks of it in a row.
pub const HOLD_LOOKS: u32 = 5;
/// A thumbs-up or an index up is said after this many looks of it in a
/// row.
pub const HAND_SIGN_HOLD_LOOKS: u32 = 4;
/// A thumbs-up or an index up whose hand is less than this many face
/// widths across from the face's middle, and between [`CHIN_UP`] above it
/// and [`CHIN_DOWN`] below it, is a hand at the chin or the mouth or over
/// the face, not one.
pub const CHIN_ACROSS: f32 = 0.5;
/// See [`CHIN_ACROSS`].
pub const CHIN_DOWN: f32 = 1.3;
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
/// A wave's turn: the hand's lean swung back this many degrees or more
/// from the furthest it leaned since the last turn. Smaller, a still hand's
/// jitter and hands talking turned too often on the desk video; larger,
/// Jester's waves were missed.
pub const WAVE_SWING_DEGREES: f32 = 7.0;
/// A wave is this many turns: one way, back, and back again.
pub const WAVE_TURNS: usize = 2;
/// A turn of a wave comes at most this long after the one before (a swing
/// of 0.5 Hz or faster); a slower one starts the count again.
pub const WAVE_HALF_US: u64 = 1_000_000;
/// A wave's turns all fall within this long.
pub const WAVE_WITHIN_US: u64 = 2_500_000;
/// A waving hand is open (`hands::open`) on at least this share of its
/// looks since its swing began (a turn's [`WAVE_HALF_US`] before its
/// first).
pub const WAVE_OPEN_SHARE: f32 = 0.75;
/// A waving hand's centre is less than this many face widths below the
/// face's middle on each of those looks: up by the face, about the chin
/// or higher, not talking at the chest.
pub const WAVE_DOWN: f32 = 0.75;
/// A waving hand's centre is less than this many face widths above the
/// face's middle on each of those looks: up by the face, not reaching
/// higher (Jester's waves of its train list reached 1.28 at most).
pub const WAVE_UP: f32 = 1.5;
/// A look's hand less than this many face widths across from the face's
/// middle is over the face or the head (the eyes, the mouth, the hair).
pub const WAVE_OVER_FACE: f32 = 0.3;
/// A wave's hand is over the face or the head ([`WAVE_OVER_FACE`]) on less
/// than this share of its looks. With it, no wave was said on the desk
/// video (3 before), for 8 of 365 of Jester's dev waves.
pub const WAVE_OVER_SHARE: f32 = 0.5;
/// A wave said is said again only after the hand has not turned this long
/// (or is gone).
pub const WAVE_REST_US: u64 = 1_500_000;
/// No wave is said within this of the last turn of a hand whose wave was
/// said: the same waving, its hand lost ([`HAND_GONE_US`]) and found again
/// as a new hand, is one wave; a hand that stopped rests [`WAVE_REST_US`].
/// Longer, separate waves are lost: 10 s from the wave said cut the hi/bye
/// set's waves from 22.6% to 12.8%.
pub const WAVE_COOL_US: u64 = WAVE_REST_US + HAND_GONE_US;

/// A gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    ThumbsUp,
    /// The index finger held up (a finger raised, not a point at
    /// something).
    IndexUp,
    RaisedHand,
    /// An open hand up by the face, swinging side to side.
    Wave,
}

impl Kind {
    /// Its word on `humans/gestures`.
    pub fn word(self) -> &'static str {
        match self {
            Self::ThumbsUp => "thumbs_up",
            Self::IndexUp => "index_up",
            Self::RaisedHand => "raised_hand",
            Self::Wave => "wave",
        }
    }

    /// The looks in a row a still gesture is held before it is said; a
    /// wave is said after its [`WAVE_TURNS`] turns instead.
    pub fn hold_looks(self) -> u32 {
        match self {
            Self::ThumbsUp | Self::IndexUp => HAND_SIGN_HOLD_LOOKS,
            Self::RaisedHand => HOLD_LOOKS,
            Self::Wave => WAVE_TURNS as u32,
        }
    }

    /// The looks without a still gesture before it is said again; a wave
    /// is said again after [`WAVE_REST_US`] without a turn instead.
    pub fn re_arm_looks(self) -> u32 {
        match self {
            Self::ThumbsUp | Self::IndexUp => HAND_SIGN_RE_ARM_LOOKS,
            Self::RaisedHand => RE_ARM_LOOKS,
            Self::Wave => 0,
        }
    }
}

/// One hand a look found, in shares of the frame: its centre, its palm's
/// length (the wrist to the middle finger's root) as a share of the
/// frame's width, its still gesture, the pose net's chances of a
/// thumbs-up and of an index up (`hands::read`), how sure the model is it
/// is a hand, whether it is open (`hands::open`) and its lean in degrees
/// (`hands::lean`), the wave's two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandSeen {
    pub x: f32,
    pub y: f32,
    pub palm: f32,
    pub pose: Option<Pose>,
    pub signs: [f32; 2],
    pub presence: f32,
    pub open: bool,
    pub lean: f32,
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

/// A hand's swing, for the wave: its lean's zigzag (the way it is
/// swinging, and the least and most it leaned since its last turn), its
/// turns' times, its looks within [`WAVE_WITHIN_US`] (when, open, up by
/// the face, over the face), whether a wave was said, its last turn, and
/// when its lean last swung (it began a way, or turned).
#[derive(Clone, Debug, Default)]
struct Swing {
    way: i8,
    least: Option<f32>,
    most: Option<f32>,
    turns: Vec<u64>,
    looks: Vec<(u64, bool, bool, bool)>,
    said: bool,
    last_turn: Option<u64>,
    moved_at: Option<u64>,
}

impl Swing {
    /// Whether the lean `lean` turned the swing: moved back
    /// [`WAVE_SWING_DEGREES`] or more from the furthest since the last
    /// turn.
    fn turned(&mut self, lean: f32) -> bool {
        match self.way {
            0 => {
                let least = self.least.map_or(lean, |least| least.min(lean));
                let most = self.most.map_or(lean, |most| most.max(lean));
                (self.least, self.most) = (Some(least), Some(most));
                if most - lean >= WAVE_SWING_DEGREES {
                    (self.way, self.least) = (-1, Some(lean));
                } else if lean - least >= WAVE_SWING_DEGREES {
                    (self.way, self.most) = (1, Some(lean));
                }
                false
            }
            1 => {
                let most = self.most.unwrap_or(lean);
                if lean > most {
                    self.most = Some(lean);
                    false
                } else if most - lean >= WAVE_SWING_DEGREES {
                    (self.way, self.least) = (-1, Some(lean));
                    true
                } else {
                    false
                }
            }
            _ => {
                let least = self.least.unwrap_or(lean);
                if lean < least {
                    self.least = Some(lean);
                    false
                } else if lean - least >= WAVE_SWING_DEGREES {
                    (self.way, self.most) = (1, Some(lean));
                    true
                } else {
                    false
                }
            }
        }
    }

    /// One look of the hand at `now_us`: its lean, whether it is open, up
    /// by the face and over it. Whether this look completes a wave: only a
    /// look that turns does.
    fn look(&mut self, now_us: u64, lean: f32, open: bool, up: bool, over: bool) -> bool {
        self.looks.push((now_us, open, up, over));
        self.looks
            .retain(|(at, _, _, _)| now_us.saturating_sub(*at) <= WAVE_WITHIN_US);
        // A lean that is not a number turns nothing.
        let way = self.way;
        let turned = lean.is_finite() && self.turned(lean);
        if turned || way != self.way {
            self.moved_at = Some(now_us);
        }
        if turned {
            if self
                .turns
                .last()
                .is_some_and(|last| now_us.saturating_sub(*last) > WAVE_HALF_US)
            {
                self.turns.clear();
            }
            self.turns.push(now_us);
            self.last_turn = Some(now_us);
        }
        self.turns
            .retain(|at| now_us.saturating_sub(*at) <= WAVE_WITHIN_US);
        if self.said
            && self
                .last_turn
                .is_none_or(|at| now_us.saturating_sub(at) >= WAVE_REST_US)
        {
            self.said = false;
        }
        if !turned || self.said || self.turns.len() < WAVE_TURNS {
            return false;
        }
        let since = self.turns[0].saturating_sub(WAVE_HALF_US);
        let (mut looks, mut opened, mut over_face, mut up_all) = (0u32, 0u32, 0u32, true);
        for &(at, open, up, over) in &self.looks {
            if at >= since {
                looks += 1;
                opened += u32::from(open);
                over_face += u32::from(over);
                up_all &= up;
            }
        }
        let beside = (over_face as f32) < WAVE_OVER_SHARE * looks as f32;
        if looks > 0 && opened as f32 >= WAVE_OPEN_SHARE * looks as f32 && up_all && beside {
            self.said = true;
        }
        self.said
    }

    /// Whether the hand's lean swung (began a way, or turned) within
    /// [`WAVE_HALF_US`] of `now_us`: it may be waving.
    fn swinging(&self, now_us: u64) -> bool {
        self.moved_at
            .is_some_and(|at| now_us.saturating_sub(at) <= WAVE_HALF_US)
    }
}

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
    swing: Swing,
}

/// The judging's state: the hands followed, and the last turn of a hand
/// whose wave was said ([`WAVE_COOL_US`]).
#[derive(Clone, Debug, Default)]
pub struct Gestures {
    tracks: Vec<Track>,
    waved_at: Option<u64>,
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
                        swing: Swing::default(),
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
            // The wave first: a hand waving is not also a raised hand held.
            let (across, down) = face.map_or((0.0, f32::INFINITY), |face| {
                face.from_middle(hand.x, hand.y, aspect)
            });
            let up = down < WAVE_DOWN && down > -WAVE_UP;
            let over = across.abs() < WAVE_OVER_FACE;
            let completed = track.swing.look(now_us, hand.lean, hand.open, up, over);
            // The same waving, its hand lost a moment and found again as a
            // new one, is one wave: none within WAVE_COOL_US of the last
            // turn of a hand whose wave was said.
            let cool = self
                .waved_at
                .is_some_and(|at| now_us.saturating_sub(at) < WAVE_COOL_US);
            if completed {
                track.said[2] = true;
                if !cool {
                    said.push(Said {
                        kind: Kind::Wave,
                        x: hand.x,
                        y: hand.y,
                        size: hand.palm,
                        confidence: hand.presence,
                        at_us: now_us,
                    });
                }
            }
            if track.swing.said && track.swing.last_turn == Some(now_us) {
                self.waved_at = Some(now_us);
            }
            // A hand whose lean swung lately may be waving: its raised hand
            // waits (a slow wave's turns come after a raised hand's hold).
            let swinging = track.swing.swinging(now_us);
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
                let waits = STILL[k] == Kind::RaisedHand && swinging;
                if track.runs[k] >= STILL[k].hold_looks() && !track.said[k] && !waits {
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
