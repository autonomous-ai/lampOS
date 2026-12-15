//! A gesture begun while another is still on its way home is laid over the
//! pose and speed the lamp has, so the lamp goes from one expression to the
//! next without a stop at home between them.
//!
//! The new clip plays from its own first frame as always (it begins and
//! ends at nothing). What the lamp already had is a [`Carry`]: the offset
//! and speed of the old gesture at that moment, faded to nothing by a
//! quintic that starts with that position and speed and ends still, so the
//! sum of the two has a position and a speed that never jump. [`fade_for`]
//! looks ahead at the sum (the reach, the lamp's reach map and the anti-tip
//! rule) and fades faster when the sum would pass any; when no fade keeps it
//! inside, the old way plays (it eases to nothing and the new one follows)
//! and [`Why`] says why.
//!
//! A clip says where its way home begins with `hand_over_at_ms`
//! ([`crate::moves::Move`]): from there a newer gesture of the same or a
//! higher rank may take over, and the rest of the way home is dropped.
//! Absent, the clip hands over only at its end, as before. Only a move from
//! a file or a skill has one, and it keeps it at every energy level and
//! variant: `energy::livelier` and `vary` change built-in clips alone and
//! give a file's move back as it is (a built-in with a hand-over point
//! would have to carry it over, scaled to its new pace).

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::clips::Clip;
use crate::cog;
use crate::reach_map::{Pose, ReachMap};

/// How long the old pose fades unless the sum with the new clip would pass
/// the reach or the tip line (then it fades sooner, down to the quickest:
/// quicker than 0.6 s is a jerk).
pub const USUAL_FADE: f32 = 2.4;
pub const QUICKEST_FADE: f32 = 0.6;
/// A fade is chosen in steps of this many seconds.
const FADE_STEP: f32 = 0.2;
/// The sum of the carry and the clip may take the centre of gravity this
/// share of the anti-tip limit, and no more, so that the per-tick rule never
/// has to cut a blend.
const TIP_SHARE: f64 = 0.85;
/// Counts per second a blended joint may ask for, as a share of the move
/// limit (`moves::FASTEST`): what a move alone may use, or what that move
/// alone goes at, whichever is more, so a legal move never falls back for
/// its own speed.
const SPEED_SHARE: f32 = 0.85;
/// Counts per second squared the sum may ask for: at least this, or 1.25
/// times what the clip alone asks.
const MOST_ACCELERATION: f32 = 6_000.0;

/// Why a blend was not made, or was cut: the first rule the sum broke at the
/// quickest fade tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// A joint past the lamp's reach.
    Reach,
    /// A pose outside the lamp's reach map.
    Map,
    /// A joint faster than a move may go.
    Speed,
    /// An acceleration the clip alone does not ask.
    Acceleration,
    /// The centre of gravity past 85% of the anti-tip limit.
    Tip,
}

impl Why {
    /// The words for the journal and the report.
    pub fn text(self) -> &'static str {
        match self {
            Why::Reach => "the sum is past the lamp's reach",
            Why::Map => "the sum leaves the lamp's reach map",
            Why::Speed => "the sum is faster than a move may go",
            Why::Acceleration => "the sum asks more acceleration than the clip alone",
            Why::Tip => "the sum takes the centre of gravity near the tip line",
        }
    }
}

/// The most the arm's command may be led above the pose by the sag rule
/// (counts): the look-ahead allows for it on the shoulder and the elbow.
pub const ARM_LEAD_MOST: f32 = 40.0;

/// The leads the look-ahead tries, shoulder and elbow: the lead is signed
/// ('up' is from the folded count toward the stand count, which is not always
/// the larger count), so it allows both ways, and none.
const LEADS: [(f32, f32); 9] = [
    (0.0, 0.0),
    (ARM_LEAD_MOST, ARM_LEAD_MOST),
    (-ARM_LEAD_MOST, -ARM_LEAD_MOST),
    (ARM_LEAD_MOST, 0.0),
    (-ARM_LEAD_MOST, 0.0),
    (0.0, ARM_LEAD_MOST),
    (0.0, -ARM_LEAD_MOST),
    (ARM_LEAD_MOST, -ARM_LEAD_MOST),
    (-ARM_LEAD_MOST, ARM_LEAD_MOST),
];

/// The pose without the gesture and without the arm's lead: what was written
/// (head pitch, roll, yaw, shoulder, elbow) less the gesture's offsets and the
/// lead the arm's command carries (`arm_lead`, shoulder and elbow). The one
/// function the blend and the lead both take the held pose from.
pub fn base_pose(
    written: [u16; 3],
    arm_written: [u16; 2],
    gesture_now: [f32; 5],
    arm_lead: [f32; 2],
) -> [u16; 5] {
    let pose = [
        f32::from(written[0]),
        f32::from(written[1]),
        f32::from(written[2]),
        f32::from(arm_written[0]) - arm_lead[0],
        f32::from(arm_written[1]) - arm_lead[1],
    ];
    std::array::from_fn(|joint| {
        (pose[joint] - gesture_now[joint])
            .round()
            .clamp(0.0, f32::from(u16::MAX)) as u16
    })
}

/// What a blend is looked at against: the pose without the gesture (head
/// pitch, roll, yaw, shoulder, elbow, in a clip's order, the lamp's counts),
/// the lamp's reach either side, and its reach map when it holds one.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    pub base: [u16; 5],
    pub low: [f32; 5],
    pub high: [f32; 5],
    pub map: Option<&'a ReachMap>,
}

/// What a blend was last looked at against, so that it is looked at again
/// when the pose without the gesture, the lamp's reach or the map's standing
/// changes, and at least every half second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Looked {
    pub base: [u16; 5],
    pub low: [f32; 5],
    pub high: [f32; 5],
    pub mapped: bool,
    pub at: Duration,
}

impl Looked {
    /// Whether it is time to look again, given what is now.
    pub fn stale(&self, now: &Looked) -> bool {
        self.base
            .iter()
            .zip(now.base)
            .any(|(a, b)| a.abs_diff(b) > 20)
            || self.low != now.low
            || self.high != now.high
            || self.mapped != now.mapped
            || now.at.saturating_sub(self.at) >= Duration::from_millis(500)
    }
}

/// What the body has done with blends so far: how many it made, how many it
/// fell back from (the old way played) or cut, and the last such and why.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Blends {
    pub taken: u32,
    pub fell_back: u32,
    pub cut: u32,
    pub last: Option<(&'static str, &'static str)>,
}

/// Where each registered move's way home begins: the address of its frames
/// (they live as long as the body) to milliseconds from its start.
static HAND_OVERS: Mutex<BTreeMap<usize, u32>> = Mutex::new(BTreeMap::new());

/// Records where `clip`'s way home begins (a move file's `hand_over_at_ms`).
pub fn register(clip: &Clip, hand_over_at_ms: u32) {
    HAND_OVERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(clip.frames.as_ptr() as usize, hand_over_at_ms);
}

/// Where `clip`'s way home begins, if it said.
pub fn hand_over_at(clip: &Clip) -> Option<Duration> {
    HAND_OVERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&(clip.frames.as_ptr() as usize))
        .map(|ms| Duration::from_millis(u64::from(*ms)))
}

/// What the lamp had when a gesture was begun over it: its offsets and
/// speed (counts, counts a second), faded to nothing over `len` seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carry {
    pub from: [f32; 5],
    pub speed: [f32; 5],
    pub len: f32,
}

impl Carry {
    /// The offsets `t` seconds after the blend began: a quintic from `from`
    /// with `speed` to nothing, still, with no acceleration at either end.
    pub fn at(&self, t: f32) -> [f32; 5] {
        if t >= self.len {
            return [0.0; 5];
        }
        let t = t.max(0.0);
        let cap = self.len;
        let mut out = [0.0; 5];
        for (joint, slot) in out.iter_mut().enumerate() {
            let (x0, v0) = (self.from[joint], self.speed[joint]);
            let delta = -x0;
            let c3 = (20.0 * delta - 12.0 * v0 * cap) / (2.0 * cap.powi(3));
            let c4 = (-30.0 * delta + 16.0 * v0 * cap) / (2.0 * cap.powi(4));
            let c5 = (12.0 * delta - 6.0 * v0 * cap) / (2.0 * cap.powi(5));
            *slot = x0 + v0 * t + c3 * t.powi(3) + c4 * t.powi(4) + c5 * t.powi(5);
        }
        out
    }

    /// No carry: the clip alone.
    fn none() -> Self {
        Carry {
            from: [0.0; 5],
            speed: [0.0; 5],
            len: 0.0,
        }
    }
}

/// A clip as the body will play it: each step stretched to the energy
/// level's ceiling, so a time in it is not a frame number times one step.
#[derive(Clone, Copy)]
pub struct Playback<'a> {
    pub clip: &'a Clip,
    pub stretch: Option<f32>,
}

/// The body's own rate: the look-ahead takes the clip at each of its ticks.
const TICK: f32 = 0.02;

impl Playback<'_> {
    fn seconds(&self) -> f32 {
        self.clip.duration_within_us(self.stretch) as f32 / 1e6
    }

    /// The clip's offsets `t` seconds in, nothing past its end.
    fn at(&self, t: f32) -> [f32; 5] {
        self.clip
            .at_within((t.max(0.0) * 1e6) as u64, self.stretch)
            .unwrap_or([0.0; 5])
    }

    /// The clip over a carry at `t`.
    fn over(&self, carry: &Carry, t: f32) -> [f32; 5] {
        let (own, over) = (self.at(t), carry.at(t));
        std::array::from_fn(|joint| own[joint] + over[joint])
    }

    fn ticks(&self, from: f32) -> impl Iterator<Item = f32> + use<> {
        let last = (self.seconds() / TICK).ceil() as usize;
        let first = (from / TICK).floor().max(0.0) as usize;
        (first..=last).map(|k| k as f32 * TICK)
    }
}

/// Where a registered hand-over falls in real time at this stretch: the
/// author's milliseconds are in the clip's own time, which a stretch lengthens.
pub fn hand_over_real(clip: &Clip, stretch: Option<f32>) -> Option<Duration> {
    let at = hand_over_at(clip)?;
    let (own, played) = (clip.duration_us(), clip.duration_within_us(stretch));
    Some(if own == 0 {
        at
    } else {
        at.mul_f64(played as f64 / own as f64)
    })
}

/// Whether `clip`, begun `elapsed` ago, has reached the point where a newer
/// gesture may take over.
pub fn past_hand_over(clip: &Clip, stretch: Option<f32>, elapsed: Duration) -> bool {
    hand_over_real(clip, stretch).is_some_and(|at| elapsed >= at)
}

/// The fastest speed of each joint and the largest acceleration of a clip
/// played over `carry`, at the body's 20 ms rate.
fn peaks(play: &Playback, carry: &Carry) -> ([f32; 5], f32) {
    let mut before = play.over(carry, 0.0);
    let (mut fastest, mut most) = ([0.0f32; 5], 0.0f32);
    let mut last = [0.0f32; 5];
    for (k, t) in play.ticks(0.0).enumerate().skip(1) {
        let now = play.over(carry, t);
        for joint in 0..5 {
            let speed = (now[joint] - before[joint]) / TICK;
            fastest[joint] = fastest[joint].max(speed.abs());
            if k > 1 {
                most = most.max(((speed - last[joint]) / TICK).abs());
            }
            last[joint] = speed;
        }
        before = now;
    }
    (fastest, most)
}

/// The reach, the lamp's reach map and the anti-tip share, for the part of
/// the sum of `carry` and the clip from `from` seconds on.
fn fits(carry: &Carry, play: &Playback, from: f32, frame: &Frame) -> Result<(), Why> {
    let sum: Vec<[i16; 5]> = play
        .ticks(from)
        .map(|t| play.over(carry, t).map(|x| x.round() as i16))
        .collect();
    for offsets in &sum {
        for (joint, offset) in offsets.iter().enumerate() {
            let side = if *offset < 0 {
                frame.low[joint]
            } else {
                frame.high[joint]
            };
            if f32::from(offset.unsigned_abs()) > side {
                return Err(Why::Reach);
            }
        }
        if let Some(map) = frame.map {
            // Head pitch, shoulder and elbow in the lamp's own counts, as the
            // body's per-step judge takes them.
            let pose = Pose {
                shoulder: f64::from(frame.base[3]) + f64::from(offsets[3]),
                elbow: f64::from(frame.base[4]) + f64::from(offsets[4]),
                pitch: f64::from(frame.base[0]) + f64::from(offsets[0]),
            };
            for (ls, le) in LEADS {
                let led = Pose {
                    shoulder: pose.shoulder + f64::from(ls),
                    elbow: pose.elbow + f64::from(le),
                    ..pose
                };
                if map.outside(led) {
                    return Err(Why::Map);
                }
            }
        }
    }
    if !sum.is_empty() {
        let mut worst = 0.0f64;
        for (ls, le) in LEADS {
            let led = [
                frame.base[0],
                frame.base[1],
                frame.base[2],
                (f32::from(frame.base[3]) + ls).max(0.0) as u16,
                (f32::from(frame.base[4]) + le).max(0.0) as u16,
            ];
            worst = worst.max(cog::worst_frame(led, &sum).1);
        }
        if worst > cog::CLIP_MM * TIP_SHARE {
            return Err(Why::Tip);
        }
    }
    Ok(())
}

/// Looks the whole blend up before it begins: the carry that fades the
/// old pose over 2.4 s (or the clip's length, if shorter), or quicker if the
/// sum with the clip, played as the body will play it, would pass the
/// lamp's reach, its reach map, a speed a move may go (85% of its limit, or
/// what the clip alone goes at), an acceleration the clip alone does not
/// ask (6000 counts a second squared, or 1.25 times its own), or take the
/// centre of gravity past 85% of the anti-tip limit from `frame.base` (the
/// pose without the gesture). `Err` when no fade keeps the sum inside, with
/// the rule the quickest fade broke: the caller then plays the old way.
pub fn fade_for(
    from: [f32; 5],
    speed: [f32; 5],
    play: &Playback,
    frame: &Frame,
) -> Result<Carry, Why> {
    // A fade that outlasted the clip would end in a jump to nothing.
    let longest = USUAL_FADE.min(play.seconds());
    let own = peaks(play, &Carry::none());
    let mut len = longest;
    let mut why = Why::Reach;
    while len >= QUICKEST_FADE - 1e-3 {
        let carry = Carry { from, speed, len };
        match inside(&carry, play, frame, own) {
            Ok(()) => return Ok(carry),
            Err(broken) => why = broken,
        }
        len -= FADE_STEP;
    }
    Err(why)
}

/// Whether the sum of `carry` and the clip stays inside (see [`fade_for`]).
fn inside(carry: &Carry, play: &Playback, frame: &Frame, own: ([f32; 5], f32)) -> Result<(), Why> {
    fits(carry, play, 0.0, frame)?;
    let (fastest, most) = peaks(play, carry);
    for ((fast, limit), alone) in fastest.iter().zip(crate::moves::FASTEST).zip(own.0) {
        if *fast > (limit * SPEED_SHARE).max(alone * 1.1) {
            return Err(Why::Speed);
        }
    }
    if most > MOST_ACCELERATION.max(own.1 * 1.25) {
        return Err(Why::Acceleration);
    }
    Ok(())
}

/// Whether the rest of a blend, `t0` seconds in, still stays inside the reach,
/// the reach map and the anti-tip share with the pose without the gesture as
/// it is now: the held pose, the reach or the map's standing can change under
/// a playing gesture, and the look-ahead made at the start no longer holds.
pub fn still_fits(carry: &Carry, play: &Playback, t0: f32, frame: &Frame) -> Result<(), Why> {
    fits(carry, play, t0, frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REACH: [f32; 5] = [200.0, 200.0, 150.0, 350.0, 350.0];
    const BASE: [u16; 5] = [1772, 2043, 2015, 2657, 2602];

    fn frame(base: [u16; 5], high: [f32; 5]) -> Frame<'static> {
        Frame {
            base,
            low: high,
            high,
            map: None,
        }
    }

    /// A clip played as recorded (no stretch).
    fn play(frames: Vec<[i16; 5]>, step_ms: u16) -> Playback<'static> {
        let clip: &'static Clip = Box::leak(Box::new(Clip {
            name: "test",
            step_ms,
            frames: Box::leak(frames.into_boxed_slice()),
        }));
        Playback {
            clip,
            stretch: None,
        }
    }

    fn nod() -> Vec<[i16; 5]> {
        (0..=40)
            .map(|k| {
                let x = (k as f32 / 40.0 * std::f32::consts::PI).sin();
                [(60.0 * x) as i16, 0, 0, 0, 0]
            })
            .collect()
    }

    #[test]
    fn a_carry_starts_with_the_position_and_speed_it_was_given_and_ends_still() {
        let carry = Carry {
            from: [100.0, -40.0, 20.0, 60.0, 0.0],
            speed: [30.0, -10.0, 0.0, 5.0, 0.0],
            len: 2.0,
        };
        let eps = 1e-3;
        let a = carry.at(0.0);
        for (x, want) in a.iter().zip(carry.from) {
            assert!((x - want).abs() < eps, "{a:?}");
        }
        let h = 1e-3;
        for joint in 0..5 {
            let speed = (carry.at(h)[joint] - carry.at(0.0)[joint]) / h;
            assert!((speed - carry.speed[joint]).abs() < 0.5, "{joint} {speed}");
            let end = carry.at(carry.len - h);
            assert!(end[joint].abs() < 0.2, "{joint} {end:?}");
            let slope = (carry.at(carry.len - h)[joint] - carry.at(carry.len - 2.0 * h)[joint]) / h;
            assert!(slope.abs() < 0.5, "{joint} {slope}");
        }
        assert_eq!(carry.at(2.5), [0.0; 5]);
    }

    #[test]
    fn a_carry_never_passes_twice_the_size_it_began_with() {
        let carry = Carry {
            from: [120.0, 0.0, 0.0, 200.0, 150.0],
            speed: [0.0; 5],
            len: 2.4,
        };
        for k in 0..=120 {
            let at = carry.at(k as f32 * 0.02);
            for (here, from) in at.iter().zip(carry.from) {
                assert!(here.abs() <= from.abs() * 1.1 + 1.0);
            }
        }
    }

    /// The held pose moving under a playing blend (the lamp hearing its
    /// name) is judged again: a lean the swing was fine with at the start can
    /// take the sum past the anti-tip share.
    #[test]
    fn the_sum_is_looked_at_again_when_the_held_pose_moves() {
        let arm: Vec<[i16; 5]> = (0..=40)
            .map(|k| {
                let x = (k as f32 / 40.0 * std::f32::consts::PI).sin();
                [0, 0, 0, (180.0 * x) as i16, (150.0 * x) as i16]
            })
            .collect();
        let carry = Carry {
            from: [0.0; 5],
            speed: [0.0; 5],
            len: 1.0,
        };
        let was = still_fits(&carry, &play(arm.clone(), 50), 0.0, &frame(BASE, REACH));
        // The head 100 counts lower: the same arm swing now leans farther.
        let moved = [BASE[0] + 100, BASE[1], BASE[2], BASE[3], BASE[4]];
        let now = still_fits(&carry, &play(arm.clone(), 50), 0.0, &frame(moved, REACH));
        assert!(was.is_ok() || now.is_err(), "{was:?} {now:?}");
        // A carry past the reach is looked at too, said as the reach.
        let wide = Carry {
            from: [300.0, 0.0, 0.0, 0.0, 0.0],
            speed: [0.0; 5],
            len: 1.0,
        };
        assert_eq!(
            still_fits(&wide, &play(arm.clone(), 50), 0.0, &frame(BASE, REACH)),
            Err(Why::Reach)
        );
    }

    #[test]
    fn the_sum_is_looked_at_before_it_begins() {
        let held = [-60.0, 0.0, 30.0, 0.0, 0.0];
        let slow = fade_for(held, [0.0; 5], &play(nod(), 50), &frame(BASE, REACH)).unwrap();
        // The usual fade that fits is taken: here the whole clip.
        assert!((slow.len - 2.0).abs() < 0.01, "{slow:?}");
        // A tighter reach needs the old pose gone sooner.
        let tight = [120.0, 200.0, 150.0, 350.0, 350.0];
        let near = [100.0, 0.0, 0.0, 0.0, 0.0];
        let quick = fade_for(near, [0.0; 5], &play(nod(), 50), &frame(BASE, tight)).unwrap();
        assert!(quick.len < slow.len, "{quick:?}");
        // One already past the reach is not blended at all, and says why.
        let beyond = [190.0, 0.0, 0.0, 0.0, 0.0];
        assert_eq!(
            fade_for(beyond, [0.0; 5], &play(nod(), 50), &frame(BASE, tight)),
            Err(Why::Reach)
        );
    }

    /// A sum the lamp's reach map calls outside is not blended: the body
    /// would hold the pose mid-blend, a freeze.
    #[test]
    fn a_sum_outside_the_reach_map_is_not_blended() {
        const MAP: &str = include_str!("../../../sdk/js/examples/twin/reach-map-4ace.json");
        let map = ReachMap::parse(MAP).unwrap();
        let framed = |base| Frame {
            base,
            low: REACH,
            high: REACH,
            map: Some(&map),
        };
        let swing: Vec<[i16; 5]> = (0..=40)
            .map(|k| {
                let x = (k as f32 / 40.0 * std::f32::consts::PI).sin();
                [0, 0, 0, 0, (300.0 * x) as i16]
            })
            .collect();
        // Standing, a gentle nod is inside the map and blends.
        assert!(fade_for([0.0; 5], [0.0; 5], &play(nod(), 50), &framed(BASE)).is_ok());
        // A pose that already sits outside the map cannot be blended into.
        let out = [BASE[0], BASE[1], BASE[2], BASE[3] - 600, BASE[4] + 500];
        assert_eq!(
            fade_for([0.0; 5], [0.0; 5], &play(swing.clone(), 50), &framed(out)),
            Err(Why::Map)
        );
    }

    /// A legal move that is fast on its own still blends: the sum may go as
    /// fast as the clip alone does.
    #[test]
    fn a_move_fast_on_its_own_still_blends() {
        let quick: Vec<[i16; 5]> = (0..=30)
            .map(|k| {
                let x = (k as f32 / 30.0 * std::f32::consts::PI).sin();
                [0, 0, (140.0 * x) as i16, 0, 0]
            })
            .collect();
        assert!(fade_for([0.0; 5], [0.0; 5], &play(quick, 30), &frame(BASE, REACH)).is_ok());
    }

    fn looked(base: [u16; 5], high: [f32; 5], mapped: bool, ms: u64) -> Looked {
        Looked {
            base,
            low: high,
            high,
            mapped,
            at: Duration::from_millis(ms),
        }
    }

    /// The look-ahead is made again when the pose without the gesture moves
    /// more than a little, when the reach or the map's standing changes, and
    /// at least every half second; not for a few counts.
    #[test]
    fn a_blend_is_looked_at_again_when_what_it_was_looked_at_against_changes() {
        let was = looked(BASE, REACH, true, 1_000);
        let near = [BASE[0] + 10, BASE[1], BASE[2], BASE[3], BASE[4]];
        assert!(!was.stale(&looked(near, REACH, true, 1_200)));
        let far = [BASE[0] + 60, BASE[1], BASE[2], BASE[3], BASE[4]];
        assert!(was.stale(&looked(far, REACH, true, 1_200)));
        let mut narrower = REACH;
        narrower[3] = 200.0;
        assert!(was.stale(&looked(BASE, narrower, true, 1_200)), "reach");
        assert!(was.stale(&looked(BASE, REACH, false, 1_200)), "the stand");
        assert!(
            was.stale(&looked(BASE, REACH, true, 1_500)),
            "half a second"
        );
    }

    /// The pose the blend takes as held is the one without the gesture and
    /// without the arm's lead, so a lead growing to 40 counts never reads as
    /// the held pose having moved.
    #[test]
    fn the_held_pose_is_taken_without_the_gesture_and_without_the_arm_lead() {
        let written = [1772u16, 2043, 2015];
        let gesture = [30.0, 0.0, -10.0, 50.0, 20.0];
        let arm_written = [2657u16 + 50 + 40, 2602 + 20 + 25];
        let base = base_pose(written, arm_written, gesture, [40.0, 25.0]);
        assert_eq!(base, [1742, 2043, 2025, 2657, 2602]);
        let first = looked(base, REACH, true, 0);
        // The lead growing by 15 counts changes what is written, not the base.
        let later = base_pose(
            written,
            [arm_written[0] + 15, arm_written[1] + 15],
            gesture,
            [55.0, 40.0],
        );
        assert!(!first.stale(&looked(later, REACH, true, 100)));
    }

    /// The arm's lead is allowed for in the look-ahead: an arm swing that
    /// sits at the tip share without it is not blended with it.
    #[test]
    fn the_look_ahead_allows_for_the_arms_lead() {
        let arm_up: Vec<[i16; 5]> = (0..=40)
            .map(|k| {
                let x = (k as f32 / 40.0 * std::f32::consts::PI).sin();
                [0, 0, 0, (230.0 * x) as i16, (200.0 * x) as i16]
            })
            .collect();
        let base = [BASE[0], BASE[1], BASE[2], BASE[3] - 120, BASE[4] - 100];
        let framed = frame(base, REACH);
        let verdict = fade_for([0.0; 5], [0.0; 5], &play(arm_up.clone(), 50), &framed);
        // Whatever the geometry, the look-ahead takes the worst of the leads,
        // either way.
        let worst = LEADS
            .iter()
            .map(|(ls, le)| {
                let led = [
                    base[0],
                    base[1],
                    base[2],
                    (f32::from(base[3]) + ls) as u16,
                    (f32::from(base[4]) + le) as u16,
                ];
                cog::worst_frame(led, &arm_up).1
            })
            .fold(0.0, f64::max);
        assert_eq!(
            verdict.is_ok(),
            worst <= cog::CLIP_MM * TIP_SHARE,
            "{worst:.1} {verdict:?}"
        );
    }
}
