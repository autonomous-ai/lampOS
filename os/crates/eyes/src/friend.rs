//! How the person at the desk seems over the last seconds (#1671, "90% of
//! the time it reads how you feel"): the near face's reads judged together,
//! the way a friend at the desk judges over seconds rather than one look, and
//! against this sitting's own calm face rather than everyone's.
//!
//! Each read of the seems thread leaves a [`Glance`]: the expression model's
//! four groups, Blendshape V2's eyes, jaw and the eyes' own look, and where
//! the face is, how tall and how it is turned. [`Friend::see`] keeps them for
//! the sitting and names the mood:
//!
//! - **Tired, by a yawn:** the jaw open at least [`YAWN_JAW`] with the eyes
//!   [`YAWN_EYES`] closed on [`YAWN_READS`] reads within [`YAWN_SPAN_US`] (a
//!   yawn lasts seconds, a word does not), tired for [`YAWN_HOLD_US`].
//! - **Happy, sad or stressed:** the mean of the last [`WINDOW_US`] of reads
//!   (at least [`LEAST`]) against the sitting's calm face, the
//!   [`CALM_QUANTILE`] of each group over its reads before the window (at
//!   least [`CALM_LEAST`], the last [`CALM_MOST`]; until then [`CALM`], a calm
//!   face of nobody in particular). The group that rose most is named when
//!   its mean is [`STRONG`], or [`LOW`] once it rose [`RISE`] over the calm
//!   face; sad and stressed only once the sitting's own calm face is known
//!   (a resting face that leans low, against nobody's, is not said low).
//! - **Tired, by heavy eyes:** the eyes [`CLOSED`] closed on [`PERCLOS`] of
//!   the last [`TIRED_US`] of reads (at least [`TIRED_LEAST`]), smiling reads
//!   left out (a smile narrows the eyes too); after a mood the face shows.
//!   Reads looking down are kept: Blendshape V2's look down rises with
//!   drooping lids, and leaving them out left no drowsy driver tired.
//! - **Focused:** over the last [`FOCUS_US`] (at least [`FOCUS_LEAST`]
//!   reads), the head and the face's place steady, the eyes' look steady, the
//!   jaw still, the eyes open and the face calm.
//!
//! A sitting ends with no read for [`GAP_US`], another passing face id, or a
//! face moved more than [`SAME_PLACE`] of its height from the last one
//! (someone else): the next read drops everything seen (reads come only with
//! the face-expressions yes and a near face), so an ended sitting's numbers
//! stay in memory until that read. The look drops them at once
//! ([`Shared::clear`]) when the lamp has no yes to face reads or the camera
//! closes. Only these numbers are kept, in memory, for that sitting: no face,
//! picture or mood is written, and nothing leaves the eyes but the mood said
//! on `humans/seems`.
//!
//! Set offline at desk size (`tools/mood/five_moods.py`'s `Judge` in
//! lamp-vision-evals is the reference this follows): the face's moods, for
//! the desk-size expression model (18 Dec, `data/mood-sad-head-20261218`),
//! on RAF-DB train-52 and CREMA-D actors 1001-1024 only (`pick7.py`: with
//! calm read right held at the earlier model's 0.83, named reads at most 15%
//! wrong, the largest lowest of happy, sad and stressed); focused on DAiSEE
//! train and tired on drowsy drivers a-m (`data/mood-five-20261216`), whose
//! frames have no real time: their frame numbers were spread over ten
//! minutes, so tired's minute and the yawn's seconds were not set in real
//! seconds.
use crate::faces::Face;
use pai_msgs::SeemsMood;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

/// The judgement's window for the face's moods.
pub const WINDOW_US: u64 = 10_000_000;
/// Reads in it before anything is named.
pub const LEAST: usize = 3;
/// The sitting's calm face: this quantile of each group...
pub const CALM_QUANTILE: f32 = 0.25;
/// ...over at least this many of its reads before the window...
pub const CALM_LEAST: usize = 10;
/// ...and at most this many (ten minutes of reads).
pub const CALM_MOST: usize = 300;
/// The calm face of nobody in particular (happy, sad, stressed, calm): the
/// desk-size model's groups' mean over the tuning people's calm reads
/// (CREMA-D actors 1001-1024's calm clips and DAiSEE train's students).
pub const CALM: [f32; 4] = [0.035, 0.107, 0.248, 0.61];
/// The group that rose most over the calm face is named when its mean is
/// this high, however little it rose...
pub const STRONG: f32 = 0.5;
/// ...or once it rose this much over the calm face (happy, sad, stressed)...
pub const RISE: [f32; 3] = [0.25, 0.25, 0.25];
/// ...and at least this high.
pub const LOW: f32 = 0.2;
/// A yawning read: the jaw open at least this much (`jawOpen`)...
pub const YAWN_JAW: f32 = 0.5;
/// ...with the eyes at least this much closed (`eyeBlink*`'s mean).
pub const YAWN_EYES: f32 = 0.3;
/// A yawn: this many yawning reads...
pub const YAWN_READS: usize = 2;
/// ...within this long.
pub const YAWN_SPAN_US: u64 = 6_000_000;
/// A yawn is tired for this long.
pub const YAWN_HOLD_US: u64 = 10_000_000;
/// Heavy eyes: over this long...
pub const TIRED_US: u64 = 60_000_000;
/// ...at least this many reads...
pub const TIRED_LEAST: usize = 10;
/// ...this share of them...
pub const PERCLOS: f32 = 0.3;
/// ...with the eyes this much closed.
pub const CLOSED: f32 = 0.5;
/// A read this happy (the model's share) is left out of the heavy eyes.
pub const SMILING: f32 = 0.3;
/// Focused: over this long...
pub const FOCUS_US: u64 = 30_000_000;
/// ...at least this many reads...
pub const FOCUS_LEAST: usize = 12;
/// ...the head's turn steady to this many degrees (standard deviation)...
pub const FOCUS_YAW_SD: f32 = 8.0;
/// ...its place to this many of its heights (the pixels it moved over its
/// height)...
pub const FOCUS_MOVE_SD: f32 = 0.3;
/// ...the eyes' own look to this much (Blendshape V2's `eyeLook*`)...
pub const FOCUS_LOOK_SD: f32 = 0.2;
/// ...the jaw never open more than this...
pub const FOCUS_JAW: f32 = 0.2;
/// ...the eyes no more closed than this on average...
pub const FOCUS_EYES: f32 = 0.4;
/// ...and the face calm, the calm group at least this on average.
pub const FOCUS_CALM: f32 = 0.3;
/// No read for this long ends the sitting.
pub const GAP_US: u64 = 15_000_000;
/// A face moved more than this many of its heights from the last one is
/// someone else: a new sitting.
pub const SAME_PLACE: f32 = 1.0;

/// Blendshape V2's movements read, in its order.
const EYE_BLINK: [usize; 2] = [9, 10];
const LOOK_DOWN: [usize; 2] = [11, 12];
const LOOK_IN: [usize; 2] = [13, 14];
const LOOK_OUT: [usize; 2] = [15, 16];
const LOOK_UP: [usize; 2] = [17, 18];
const JAW_OPEN: usize = 25;

/// What one read leaves for the judgement, and nothing more.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glance {
    /// When the read's look was taken, on the monotonic clock.
    pub at_us: u64,
    /// The expression model's groups (happy, sad, stressed, calm), when
    /// pai-npu answered.
    pub groups: Option<[f32; 4]>,
    /// The eyes closing (`eyeBlinkLeft` and `eyeBlinkRight`'s mean).
    pub eyes: f32,
    /// The jaw open (`jawOpen`).
    pub jaw: f32,
    /// The eyes' own look, across and down (`eyeLook*`).
    pub look: (f32, f32),
    /// The head's turn in degrees, with its side.
    pub yaw: f32,
    /// The face's middle, in the picture's pixels.
    pub centre: (f32, f32),
    /// The face's height, in the picture's pixels.
    pub height: f32,
    /// The face's passing id, when the look gave one.
    pub id: Option<u32>,
}

impl Glance {
    /// The read's glance: the model's eight `shares` (when it answered),
    /// Blendshape V2's 52 `movements`, the `face` read and its passing `id`.
    /// `None` for movements that aren't 52 numbers or a face with no height.
    pub fn of(
        at_us: u64,
        shares: Option<&[f32; 8]>,
        movements: &[f32],
        face: &Face,
        id: Option<u32>,
    ) -> Option<Self> {
        if movements.len() != crate::blendshapes::SCORES || face.height <= 0.0 {
            return None;
        }
        let both = |pair: [usize; 2]| (movements[pair[0]] + movements[pair[1]]) / 2.0;
        let across = (movements[LOOK_IN[0]] - movements[LOOK_OUT[0]] + movements[LOOK_OUT[1]]
            - movements[LOOK_IN[1]])
            / 2.0;
        let down = (movements[LOOK_DOWN[0]] + movements[LOOK_DOWN[1]]
            - movements[LOOK_UP[0]]
            - movements[LOOK_UP[1]])
            / 2.0;
        Some(Self {
            at_us,
            groups: shares.map(groups),
            eyes: both(EYE_BLINK),
            jaw: movements[JAW_OPEN],
            look: (across, down),
            yaw: signed_yaw(&face.marks),
            centre: (face.x + face.width / 2.0, face.y + face.height / 2.0),
            height: face.height,
            id,
        })
    }

    /// Happy: the model's share, 0 when it did not answer. (Half the model's
    /// share and half Blendshape V2's smile read happy no better on the
    /// tuning people, so the smile is not used.)
    fn happy(&self) -> f32 {
        self.groups.map_or(0.0, |groups| groups[0])
    }

    /// The four groups; `None` without the model's answer.
    fn weighed(&self) -> Option<[f32; 4]> {
        self.groups
    }

    fn yawning(&self) -> bool {
        self.jaw >= YAWN_JAW && self.eyes >= YAWN_EYES
    }
}

/// The model's eight shares (anger, contempt, disgust, fear, happiness,
/// neutral, sadness, surprise) as the goal's groups: happy, sad, stressed
/// (anger, disgust and fear) and calm (neutral, surprise and contempt: a smirk
/// is not stress).
pub fn groups(shares: &[f32; 8]) -> [f32; 4] {
    [
        shares[4],
        shares[6],
        shares[0] + shares[2] + shares[3],
        shares[1] + shares[5] + shares[7],
    ]
}

/// How far the head is turned, in degrees, with its side (`facing::yaw_deg`
/// without dropping the side): the nose's place along the eye line.
fn signed_yaw(marks: &[(f32, f32); 5]) -> f32 {
    let (first, second, nose) = (marks[0], marks[1], marks[2]);
    let (across, down) = (second.0 - first.0, second.1 - first.1);
    let apart = across.hypot(down);
    if !apart.is_finite() || apart < 1e-6 {
        return 0.0;
    }
    let between = ((first.0 + second.0) / 2.0, (first.1 + second.1) / 2.0);
    let along = ((nose.0 - between.0) * across + (nose.1 - between.1) * down) / apart;
    (along / (apart / 2.0)).clamp(-1.0, 1.0).asin().to_degrees()
}

fn mean(values: impl Iterator<Item = f32>) -> f32 {
    let (sum, n) = values.fold((0.0f32, 0usize), |(sum, n), v| (sum + v, n + 1));
    if n == 0 { 0.0 } else { sum / n as f32 }
}

/// The standard deviation of `values` (over them all, not a sample's).
fn spread(values: &[f32]) -> f32 {
    let m = mean(values.iter().copied());
    mean(values.iter().map(|v| (v - m) * (v - m))).sqrt()
}

/// The `q` quantile of `values`, between the two nearest (as numpy's
/// percentile does).
fn quantile(values: &mut [f32], q: f32) -> f32 {
    values.sort_by(f32::total_cmp);
    let at = q * (values.len().saturating_sub(1)) as f32;
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    values[low] + (values[high] - values[low]) * (at - low as f32)
}

/// The sitting's reads, newest last.
#[derive(Debug, Default)]
pub struct Friend {
    seen: VecDeque<Glance>,
}

impl Friend {
    pub fn new() -> Self {
        Self::default()
    }

    /// How many reads the sitting keeps now.
    pub fn len(&self) -> usize {
        self.seen.len()
    }

    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }

    /// One read of the near face; the mood the sitting's last seconds name,
    /// or `None` while too little has been seen to name anything.
    pub fn see(&mut self, glance: Glance) -> Option<SeemsMood> {
        if let Some(last) = self.seen.back() {
            let moved = (glance.centre.0 - last.centre.0).hypot(glance.centre.1 - last.centre.1)
                / glance.height.max(f32::EPSILON);
            let other = matches!((glance.id, last.id), (Some(now), Some(then)) if now != then);
            if glance.at_us.saturating_sub(last.at_us) >= GAP_US
                || glance.at_us < last.at_us
                || moved > SAME_PLACE
                || other
            {
                self.seen.clear();
            }
        }
        self.seen.push_back(glance);
        // Kept: the calm face's reads, which hold every window's (one read
        // every 2 s at most).
        while self.seen.len() > CALM_MOST {
            self.seen.pop_front();
        }
        self.judge(glance.at_us)
    }

    /// Ends the sitting: everything seen is dropped.
    pub fn clear(&mut self) {
        self.seen.clear();
    }

    fn within(&self, now_us: u64, span_us: u64) -> impl Iterator<Item = &Glance> {
        self.seen
            .iter()
            .filter(move |g| now_us.saturating_sub(g.at_us) < span_us)
    }

    fn judge(&self, now_us: u64) -> Option<SeemsMood> {
        if self.yawned(now_us) {
            return Some(SeemsMood::Tired);
        }
        let heavy = self.heavy_eyes(now_us);
        let window: Vec<[f32; 4]> = self
            .within(now_us, WINDOW_US)
            .filter_map(Glance::weighed)
            .collect();
        let read = self.within(now_us, WINDOW_US).count();
        if read < LEAST {
            return heavy.then_some(SeemsMood::Tired);
        }
        if window.len() >= LEAST
            && let Some(mood) = self.shown(&window, now_us)
        {
            return Some(mood);
        }
        if heavy {
            return Some(SeemsMood::Tired);
        }
        if self.focused(now_us) {
            return Some(SeemsMood::Focused);
        }
        Some(SeemsMood::None)
    }

    /// Two yawning reads within the span, the later one in the last hold.
    fn yawned(&self, now_us: u64) -> bool {
        let yawns: Vec<u64> = self
            .within(now_us, YAWN_HOLD_US + YAWN_SPAN_US)
            .filter(|g| g.yawning())
            .map(|g| g.at_us)
            .collect();
        yawns.iter().any(|&late| {
            now_us.saturating_sub(late) < YAWN_HOLD_US
                && yawns
                    .iter()
                    .filter(|&&early| early <= late && late - early < YAWN_SPAN_US)
                    .count()
                    >= YAWN_READS
        })
    }

    fn heavy_eyes(&self, now_us: u64) -> bool {
        let eyes: Vec<f32> = self
            .within(now_us, TIRED_US)
            .filter(|g| g.happy() < SMILING)
            .map(|g| g.eyes)
            .collect();
        eyes.len() >= TIRED_LEAST
            && eyes.iter().filter(|&&e| e >= CLOSED).count() as f32 >= PERCLOS * eyes.len() as f32
    }

    /// The mood the window's face shows against the sitting's calm face.
    fn shown(&self, window: &[[f32; 4]], now_us: u64) -> Option<SeemsMood> {
        let m: [f32; 4] = std::array::from_fn(|i| mean(window.iter().map(|g| g[i])));
        let earlier: Vec<[f32; 4]> = self
            .seen
            .iter()
            .skip(self.seen.len().saturating_sub(CALM_MOST))
            .filter(|g| now_us.saturating_sub(g.at_us) >= WINDOW_US)
            .filter_map(Glance::weighed)
            .collect();
        let own = earlier.len() >= CALM_LEAST;
        let calm: [f32; 4] = if own {
            std::array::from_fn(|i| {
                let mut values: Vec<f32> = earlier.iter().map(|g| g[i]).collect();
                quantile(&mut values, CALM_QUANTILE)
            })
        } else {
            CALM
        };
        // The first of the largest, as the reference's argmax.
        let mut rose = 0;
        for group in 1..3 {
            if m[group] - calm[group] > m[rose] - calm[rose] {
                rose = group;
            }
        }
        let named = (m[rose] >= STRONG || (m[rose] - calm[rose] >= RISE[rose] && m[rose] >= LOW))
            // Sad and stressed only once this sitting's own calm face is
            // known (at least CALM_LEAST reads before the window): against
            // nobody's calm face, a resting face that leans low is a guess a
            // friend who has just sat down with you would not say.
            && (rose == 0 || own);
        named.then_some([SeemsMood::Happy, SeemsMood::Sad, SeemsMood::Stressed][rose])
    }

    fn focused(&self, now_us: u64) -> bool {
        let glances: Vec<&Glance> = self.within(now_us, FOCUS_US).collect();
        if glances.len() < FOCUS_LEAST {
            return false;
        }
        let of = |f: fn(&Glance) -> f32| glances.iter().map(|g| f(g)).collect::<Vec<f32>>();
        let calm: Vec<f32> = glances
            .iter()
            .filter_map(|g| g.weighed().map(|w| w[3]))
            .collect();
        !calm.is_empty()
            && spread(&of(|g| g.yaw)) <= FOCUS_YAW_SD
            && spread(&of(|g| g.centre.0)).hypot(spread(&of(|g| g.centre.1)))
                / mean(glances.iter().map(|g| g.height)).max(f32::EPSILON)
                <= FOCUS_MOVE_SD
            && spread(&of(|g| g.look.0)).hypot(spread(&of(|g| g.look.1))) <= FOCUS_LOOK_SD
            && glances.iter().all(|g| g.jaw <= FOCUS_JAW)
            && mean(glances.iter().map(|g| g.eyes)) <= FOCUS_EYES
            && mean(calm.into_iter()) >= FOCUS_CALM
    }
}

/// The sitting's friend, shared by the seems thread, which judges, and the
/// look, which ends the sitting when the lamp has no yes to face reads or the
/// camera closes.
#[derive(Clone, Debug, Default)]
pub struct Shared(Arc<Mutex<Friend>>);

impl Shared {
    pub fn new() -> Self {
        Self::default()
    }

    fn friend(&self) -> MutexGuard<'_, Friend> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// [`Friend::see`].
    pub fn see(&self, glance: Glance) -> Option<SeemsMood> {
        self.friend().see(glance)
    }

    /// Ends the sitting: everything seen is dropped.
    pub fn clear(&self) {
        self.friend().clear();
    }

    /// How many reads the sitting keeps now.
    pub fn len(&self) -> usize {
        self.friend().len()
    }

    pub fn is_empty(&self) -> bool {
        self.friend().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;

    fn face(centre: (f32, f32), yaw_deg: f32) -> Face {
        let nose = 30.0 * yaw_deg.to_radians().sin();
        let (x, y) = centre;
        Face {
            score: 0.9,
            x: x - 30.0,
            y: y - 40.0,
            width: 60.0,
            height: 80.0,
            marks: [
                (x - 30.0, y - 10.0),
                (x + 30.0, y - 10.0),
                (x + nose, y + 5.0),
                (x - 18.0, y + 25.0),
                (x + 18.0, y + 25.0),
            ],
        }
    }

    /// Shares leaning to one of the model's eight.
    fn leaning(index: usize, share: f32) -> [f32; 8] {
        let mut out = [(1.0 - share) / 7.0; 8];
        out[index] = share;
        out
    }

    fn movements(set: &[(usize, f32)]) -> Vec<f32> {
        let mut out = vec![0.0; crate::blendshapes::SCORES];
        for &(at, value) in set {
            out[at] = value;
        }
        out
    }

    fn glance(at_s: u64, shares: [f32; 8], set: &[(usize, f32)], yaw: f32) -> Glance {
        Glance::of(
            at_s * S,
            Some(&shares),
            &movements(set),
            &face((160.0, 110.0), yaw),
            None,
        )
        .unwrap()
    }

    const CALM_FACE: usize = 5;
    const HAPPY: usize = 4;
    const SAD: usize = 6;
    const CONTEMPT: usize = 1;

    #[test]
    fn nothing_is_named_until_three_reads_then_a_calm_steady_face_is_none_then_focused() {
        let mut friend = Friend::new();
        let calm = |t| glance(t, leaning(CALM_FACE, 0.8), &[(9, 0.1), (10, 0.1)], 5.0);
        assert_eq!(friend.see(calm(0)), None);
        assert_eq!(friend.see(calm(2)), None);
        assert_eq!(friend.see(calm(4)), Some(SeemsMood::None));
        // Twelve steady, calm, quiet reads in 30 s: focused.
        let mut said = None;
        for t in (6..=24).step_by(2) {
            said = friend.see(calm(t));
        }
        assert_eq!(friend.len(), 13);
        assert_eq!(said, Some(SeemsMood::Focused));
        // Talking (the jaw open) is not focused.
        let talking = glance(26, leaning(CALM_FACE, 0.8), &[(25, 0.35)], 5.0);
        assert_eq!(friend.see(talking), Some(SeemsMood::None));
    }

    #[test]
    fn a_smile_held_for_seconds_is_happy_and_a_smirk_is_not_stress() {
        let mut friend = Friend::new();
        for t in (0..20).step_by(2) {
            friend.see(glance(t, leaning(CALM_FACE, 0.7), &[], 0.0));
        }
        // One happy read among calm ones moves the mean too little.
        assert_eq!(
            friend.see(glance(20, leaning(HAPPY, 0.6), &[], 0.0)),
            Some(SeemsMood::None)
        );
        let mut said = None;
        for t in (22..=30).step_by(2) {
            said = friend.see(glance(t, leaning(HAPPY, 0.9), &[], 0.0));
        }
        assert_eq!(said, Some(SeemsMood::Happy));
        // Contempt, however sure, counts as calm.
        let mut friend = Friend::new();
        for t in (0..20).step_by(2) {
            said = friend.see(glance(t, leaning(CONTEMPT, 0.9), &[], 0.0));
        }
        assert_ne!(said, Some(SeemsMood::Stressed));
        assert!(groups(&leaning(CONTEMPT, 0.9))[3] > 0.9);
    }

    #[test]
    fn a_mood_risen_from_this_sittings_own_calm_face_is_named() {
        // Anger 0.40 with fear's 0.02 for a few seconds: against nobody's calm
        // face (stressed 0.248) it rose too little to name, and a low mood
        // waits for the sitting's own calm face anyway...
        let cross = |t| glance(t, [0.40, 0.0, 0.0, 0.02, 0.0, 0.58, 0.0, 0.0], &[], 0.0);
        let mut friend = Friend::new();
        let mut said = None;
        for t in (0..8).step_by(2) {
            said = friend.see(cross(t));
        }
        assert_eq!(said, Some(SeemsMood::None));
        // ...but after a sitting's calm face (stressed 0.03), it is stressed.
        let mut friend = Friend::new();
        for t in (0..30).step_by(2) {
            friend.see(glance(
                t,
                [0.01, 0.0, 0.01, 0.01, 0.0, 0.97, 0.0, 0.0],
                &[],
                0.0,
            ));
        }
        for t in (30..42).step_by(2) {
            said = friend.see(cross(t));
        }
        assert_eq!(said, Some(SeemsMood::Stressed));
    }

    #[test]
    fn a_resting_face_that_leans_sad_is_not_said_sad_but_a_sad_turn_in_a_calm_sitting_is() {
        // Sadness 0.45 with neutral 0.55 from the first read: risen 0.34 over
        // nobody's calm face, but this sitting's own calm face is not yet
        // known, and once it is, it is this face: never sad.
        let leaning_sad = |t| glance(t, [0.0, 0.0, 0.0, 0.0, 0.0, 0.55, 0.45, 0.0], &[], 0.0);
        let mut friend = Friend::new();
        for t in (0..60).step_by(2) {
            assert_ne!(friend.see(leaning_sad(t)), Some(SeemsMood::Sad), "at {t} s");
        }
        // The same face after half a minute calm: sad.
        let mut friend = Friend::new();
        for t in (0..30).step_by(2) {
            friend.see(glance(t, leaning(CALM_FACE, 0.9), &[], 0.0));
        }
        let mut said = None;
        for t in (30..42).step_by(2) {
            said = friend.see(leaning_sad(t));
        }
        assert_eq!(said, Some(SeemsMood::Sad));
    }

    #[test]
    fn a_yawn_is_two_yawning_reads_and_tired_for_ten_seconds() {
        let mut friend = Friend::new();
        let calm = |t| glance(t, leaning(CALM_FACE, 0.8), &[], 0.0);
        let yawn = |t| glance(t, leaning(SAD, 0.5), &[(25, 0.7), (9, 0.5), (10, 0.5)], 0.0);
        for t in (0..10).step_by(2) {
            friend.see(calm(t));
        }
        // One yawning read: a word said with the eyes narrowed, not a yawn.
        assert_ne!(friend.see(yawn(10)), Some(SeemsMood::Tired));
        assert_eq!(friend.see(yawn(12)), Some(SeemsMood::Tired));
        assert_eq!(friend.see(calm(20)), Some(SeemsMood::Tired));
        assert_ne!(friend.see(calm(22)), Some(SeemsMood::Tired));
    }

    #[test]
    fn heavy_eyes_for_most_of_a_minute_are_tired_but_a_laugh_is_not() {
        let mut friend = Friend::new();
        let mut said = None;
        for t in (0..40).step_by(2) {
            said = friend.see(glance(
                t,
                leaning(CALM_FACE, 0.8),
                &[(9, 0.6), (10, 0.6)],
                0.0,
            ));
        }
        assert_eq!(said, Some(SeemsMood::Tired));
        // Eyes as narrow, smiling: happy, and the smiling reads left out.
        let mut friend = Friend::new();
        for t in (0..40).step_by(2) {
            said = friend.see(glance(t, leaning(HAPPY, 0.9), &[(9, 0.6), (10, 0.6)], 0.0));
        }
        assert_eq!(said, Some(SeemsMood::Happy));
    }

    #[test]
    fn a_gap_another_face_or_another_id_starts_a_new_sitting_and_leaning_in_does_not() {
        let mut friend = Friend::new();
        for t in (0..10).step_by(2) {
            friend.see(glance(t, leaning(CALM_FACE, 0.8), &[], 0.0));
        }
        assert_eq!(friend.len(), 5);
        friend.see(glance(30, leaning(CALM_FACE, 0.8), &[], 0.0));
        assert_eq!(friend.len(), 1);
        let at = |t: u64, centre: (f32, f32), height: f32, id: Option<u32>| {
            let mut face = face(centre, 0.0);
            face.height = height;
            Glance::of(
                t * S,
                Some(&leaning(CALM_FACE, 0.8)),
                &movements(&[]),
                &face,
                id,
            )
            .unwrap()
        };
        // 140 px away, the face 80 tall: someone else.
        assert_eq!(friend.see(at(32, (300.0, 110.0), 80.0, None)), None);
        assert_eq!(friend.len(), 1);
        // Leaning in (the face a third taller where it was) and a few pixels
        // of the box's jitter are the same sitting.
        friend.see(at(34, (302.0, 112.0), 106.0, Some(7)));
        friend.see(at(36, (298.0, 109.0), 80.0, Some(7)));
        assert_eq!(friend.len(), 3);
        // Another passing id where the face was: someone else.
        friend.see(at(38, (300.0, 110.0), 80.0, Some(8)));
        assert_eq!(friend.len(), 1);
        // The look ends it when face reads stop or the camera closes.
        let shared = Shared::new();
        for t in (0..10).step_by(2) {
            shared.see(glance(t, leaning(CALM_FACE, 0.8), &[], 0.0));
        }
        assert_eq!(shared.len(), 5);
        shared.clear();
        assert!(shared.is_empty());
        // A sitting keeps its last ten minutes of reads at most.
        let mut friend = Friend::new();
        for t in (0..1000).step_by(2) {
            friend.see(glance(t, leaning(CALM_FACE, 0.8), &[], 0.0));
        }
        assert_eq!(friend.len(), CALM_MOST);
    }

    #[test]
    fn no_glance_for_odd_movements_or_a_face_without_height() {
        assert!(Glance::of(0, None, &[0.0; 10], &face((160.0, 110.0), 0.0), None).is_none());
        let mut flat = face((160.0, 110.0), 0.0);
        flat.height = 0.0;
        assert!(Glance::of(0, None, &movements(&[]), &flat, None).is_none());
        // Without the model's answer the mood is judged from what is left:
        // the eyes and the jaw, never a face mood.
        let mut friend = Friend::new();
        let mut said = None;
        for t in (0..10).step_by(2) {
            said = friend.see(
                Glance::of(
                    t * S,
                    None,
                    &movements(&[]),
                    &face((160.0, 110.0), 0.0),
                    None,
                )
                .unwrap(),
            );
        }
        assert_eq!(said, Some(SeemsMood::None));
    }

    /// The reference's own judgement of a made-up sitting (lamp-vision-evals
    /// `tools/mood/friend_fixture.py`, through `five_moods.Judge`): every
    /// read named alike.
    #[test]
    fn the_friend_names_what_the_offline_reference_names() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/friend/reference.json");
        let reference: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut friend = Friend::new();
        let mut agree = 0;
        let reads = reference["reads"].as_array().unwrap();
        for (k, read) in reads.iter().enumerate() {
            let number = |v: &serde_json::Value| v.as_f64().unwrap() as f32;
            let shares: Vec<f32> = read["shares"]
                .as_array()
                .unwrap()
                .iter()
                .map(number)
                .collect();
            let mut moves = vec![0.0f32; crate::blendshapes::SCORES];
            for (at, value) in read["movements"].as_object().unwrap() {
                moves[at.parse::<usize>().unwrap()] = number(value);
            }
            let m: Vec<f32> = read["marks"]
                .as_array()
                .unwrap()
                .iter()
                .map(number)
                .collect();
            let b: Vec<f32> = read["box"].as_array().unwrap().iter().map(number).collect();
            let face = Face {
                score: 0.9,
                x: b[0],
                y: b[1],
                width: b[2],
                height: b[3],
                marks: [
                    (m[0], m[1]),
                    (m[2], m[3]),
                    (m[4], m[5]),
                    (m[6], m[7]),
                    (m[8], m[9]),
                ],
            };
            let shares: [f32; 8] = shares.try_into().unwrap();
            let glance = Glance::of(
                read["at_us"].as_u64().unwrap(),
                Some(&shares),
                &moves,
                &face,
                None,
            )
            .unwrap();
            let said = friend.see(glance);
            let want: Option<SeemsMood> = serde_json::from_value(read["said"].clone()).unwrap();
            assert_eq!(said, want, "read {k}");
            agree += 1;
        }
        assert_eq!(agree, reads.len());
    }
}
