//! A gesture begun while another is still on its way home is laid over the
//! pose and speed the lamp has, so the lamp goes from one expression to the
//! next without a stop at home between them.
//!
//! The new clip plays from its own first frame as always (it begins and
//! ends at nothing). What the lamp already had is a [`Carry`]: the offset
//! and speed of the old gesture at that moment, faded to nothing by a
//! quintic that starts with that position and speed and ends still, so the
//! sum of the two has a position and a speed that never jump. [`fade_for`]
//! looks ahead at the sum (the reach and the anti-tip rule) and fades
//! faster when the sum would pass either; when no fade keeps it inside,
//! the old way plays (it eases to nothing and the new one follows).
//!
//! A clip says where its way home begins with `hand_over_at_ms`
//! ([`crate::moves::Move`]): from there a newer gesture of the same or a
//! higher rank may take over, and the rest of the way home is dropped.
//! Absent, the clip hands over only at its end, as before.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::clips::Clip;
use crate::cog;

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
/// limit (`moves::FASTEST`), and counts per second squared at most.
const SPEED_SHARE: f32 = 0.8;
const MOST_ACCELERATION: f32 = 6_000.0;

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

/// Whether `clip`, begun `elapsed` ago, has reached the point where a newer
/// gesture may take over.
pub fn past_hand_over(clip: &Clip, elapsed: Duration) -> bool {
    hand_over_at(clip).is_some_and(|at| elapsed >= at)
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
}

/// The frames of `clip` as they will be played over `carry`: the sum at
/// each of its steps, rounded to counts, for the look-ahead.
fn summed(clip: &[[i16; 5]], step: f32, carry: &Carry) -> Vec<[i16; 5]> {
    clip.iter()
        .enumerate()
        .map(|(at, frame)| {
            let c = carry.at(at as f32 * step);
            let mut out = [0i16; 5];
            for (slot, (own, over)) in out.iter_mut().zip(frame.iter().zip(c)) {
                *slot = (f32::from(*own) + over).round() as i16;
            }
            out
        })
        .collect()
}

/// Looks the whole blend up before it begins: the carry that fades the
/// old pose over 2.4 s (or the clip's length, if shorter), or quicker if the sum with
/// `frames` (played at `step` seconds a frame) would pass the lamp's reach
/// (`low` and `high`, counts either side per joint), take a joint faster
/// than 80% of its limit or 6000 counts a second squared, or take the
/// centre of gravity past 85% of the anti-tip limit from `base` (the pose
/// without the gesture). `None` when no fade keeps the sum inside: the
/// caller then plays the old way.
pub fn fade_for(
    from: [f32; 5],
    speed: [f32; 5],
    frames: &[[i16; 5]],
    step: f32,
    base: [u16; 5],
    low: [f32; 5],
    high: [f32; 5],
) -> Option<Carry> {
    // A fade that outlasted the clip would end in a jump to nothing.
    let longest = USUAL_FADE.min(frames.len().saturating_sub(1) as f32 * step);
    let mut len = longest;
    while len >= QUICKEST_FADE - 1e-3 {
        let carry = Carry { from, speed, len };
        if inside(&carry, frames, step, base, low, high) {
            return Some(carry);
        }
        len -= FADE_STEP;
    }
    None
}

/// Whether the rest of a blend, `t0` seconds in, still stays inside the reach
/// and the anti-tip share with `base` (the pose without the gesture) as it is
/// now: the held pose can move under a playing gesture (the lamp hearing its
/// name, a mood), and the look-ahead made at the start no longer holds.
pub fn still_fits(
    carry: &Carry,
    frames: &[[i16; 5]],
    step: f32,
    t0: f32,
    base: [u16; 5],
    low: [f32; 5],
    high: [f32; 5],
) -> bool {
    let first = (t0 / step).floor().max(0.0) as usize;
    let rest = &frames[first.min(frames.len())..];
    let sum: Vec<[i16; 5]> = rest
        .iter()
        .enumerate()
        .map(|(k, frame)| {
            let over = carry.at((first + k) as f32 * step);
            let mut out = [0i16; 5];
            for (slot, (own, add)) in out.iter_mut().zip(frame.iter().zip(over)) {
                *slot = (f32::from(*own) + add).round() as i16;
            }
            out
        })
        .collect();
    let reach = sum.iter().all(|frame| {
        frame.iter().enumerate().all(|(joint, offset)| {
            let side = if *offset < 0 { low[joint] } else { high[joint] };
            f32::from(offset.unsigned_abs()) <= side
        })
    });
    reach && (sum.is_empty() || cog::worst_frame(base, &sum).1 <= cog::CLIP_MM * TIP_SHARE)
}

/// Whether the sum of `carry` and `frames` stays inside (see [`fade_for`]).
fn inside(
    carry: &Carry,
    frames: &[[i16; 5]],
    step: f32,
    base: [u16; 5],
    low: [f32; 5],
    high: [f32; 5],
) -> bool {
    let sum = summed(frames, step, carry);
    for joint in 0..5 {
        for frame in &sum {
            let offset = f32::from(frame[joint]);
            let side = if offset < 0.0 {
                low[joint]
            } else {
                high[joint]
            };
            if offset.abs() > side {
                return false;
            }
        }
    }
    // Speed and acceleration of the sum, at the body's own 20 ms rate.
    let tick = 0.02f32;
    let ticks = (frames.len().saturating_sub(1) as f32 * step / tick).ceil() as usize + 1;
    let at = |k: usize| -> [f32; 5] {
        let t = k as f32 * tick;
        let c = carry.at(t);
        let x = (t / step).min(frames.len().saturating_sub(1) as f32);
        let i = x.floor() as usize;
        let j = (i + 1).min(frames.len() - 1);
        let w = x - i as f32;
        let mut out = [0.0; 5];
        for (joint, slot) in out.iter_mut().enumerate() {
            let a = f32::from(frames[i][joint]);
            let b = f32::from(frames[j][joint]);
            *slot = a + (b - a) * w + c[joint];
        }
        out
    };
    let mut before = at(0);
    let mut last_speed = [0.0f32; 5];
    for k in 1..ticks {
        let now = at(k);
        for joint in 0..5 {
            let speed = (now[joint] - before[joint]) / tick;
            if speed.abs() > crate::moves::FASTEST[joint] * SPEED_SHARE {
                return false;
            }
            if k > 1 && ((speed - last_speed[joint]) / tick).abs() > MOST_ACCELERATION {
                return false;
            }
            last_speed[joint] = speed;
        }
        before = now;
    }
    let (_, mm) = cog::worst_frame(base, &sum);
    mm <= cog::CLIP_MM * TIP_SHARE
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// A gentle nod laid over a held pose passes, and one over a pose that
    /// is already at the tip line is not blended at all.
    /// The held pose moving under a playing blend (the lamp hearing its
    /// name) is judged again: a lean the nod was fine with at the start can
    /// take the sum past the anti-tip share.
    #[test]
    fn the_sum_is_looked_at_again_when_the_held_pose_moves() {
        let base = [1772u16, 2043, 2015, 2657, 2602];
        let arm: Vec<[i16; 5]> = (0..=40)
            .map(|k| {
                let x = (k as f32 / 40.0 * std::f32::consts::PI).sin();
                [0, 0, 0, (180.0 * x) as i16, (150.0 * x) as i16]
            })
            .collect();
        let reach = [200.0, 200.0, 150.0, 350.0, 350.0];
        let carry = Carry {
            from: [0.0; 5],
            speed: [0.0; 5],
            len: 1.0,
        };
        let was = still_fits(&carry, &arm, 0.05, 0.0, base, reach, reach);
        // The head 100 counts lower: the same arm swing now leans farther.
        let moved = [base[0] + 100, base[1], base[2], base[3], base[4]];
        let now = still_fits(&carry, &arm, 0.05, 0.0, moved, reach, reach);
        assert!(was || !now, "a moved pose cannot make an unfit sum fit");
        // The reach is looked at too: a base that is no longer where the
        // carry was taken does not change reach, but a carry past it does.
        let wide = Carry {
            from: [300.0, 0.0, 0.0, 0.0, 0.0],
            speed: [0.0; 5],
            len: 1.0,
        };
        assert!(!still_fits(&wide, &arm, 0.05, 0.0, base, reach, reach));
    }

    #[test]
    fn the_sum_is_looked_at_before_it_begins() {
        let base = [1772u16, 2043, 2015, 2657, 2602];
        let nod: Vec<[i16; 5]> = (0..=40)
            .map(|k| {
                let x = (k as f32 / 40.0 * std::f32::consts::PI).sin();
                [(60.0 * x) as i16, 0, 0, 0, 0]
            })
            .collect();
        let reach = (
            [200.0, 200.0, 150.0, 350.0, 350.0],
            [200.0, 200.0, 150.0, 350.0, 350.0],
        );
        let held = [-60.0, 0.0, 30.0, 0.0, 0.0];
        let carry = fade_for(held, [0.0; 5], &nod, 0.05, base, reach.0, reach.1);
        assert!(carry.is_some());
        // The slowest fade that fits is taken: here the whole clip.
        let slow = carry.unwrap();
        assert!((slow.len - 2.0).abs() < 0.01, "{slow:?}");
        // A tighter reach needs the old pose gone sooner.
        let tight = [120.0, 200.0, 150.0, 350.0, 350.0];
        let near = [100.0, 0.0, 0.0, 0.0, 0.0];
        let quick = fade_for(near, [0.0; 5], &nod, 0.05, base, tight, tight).unwrap();
        assert!(quick.len < slow.len, "{quick:?}");
        // One already past the reach is not blended at all.
        let beyond = [190.0, 0.0, 0.0, 0.0, 0.0];
        assert!(fade_for(beyond, [0.0; 5], &nod, 0.05, base, tight, tight).is_none());
    }
}
