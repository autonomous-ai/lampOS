//! No move plays the same way twice in a row: each built-in move and shift
//! at rest has a few variants of size and pace, and a repeat takes one that
//! is not the one it played last. The first play of a move is as recorded.
//! A move from a file (a skill's own too) is played exactly as written; a
//! built-in clip a skill asks for varies, except a long dance's dances
//! ([`as_recorded`]).

use crate::clips::{self, Clip};
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

/// Size and pace of a move asked for, against how the energy level plays it.
/// Variant 0 is that itself. A size over 1 never takes a joint past the
/// gesture's reach or V1's own swing of the clip (`energy::varied`), and a
/// quicker pace is stretched under the servo's speed at play time.
pub const ASKED: [(f32, f32); 4] = [(1.0, 1.0), (0.75, 1.2), (1.2, 0.85), (0.85, 0.8)];

/// The same for a shift at rest: never larger than recorded, so that it
/// stays inside the reach of a glance at rest (`body::REST_GLANCE_REACH`),
/// nor so small the joint does not wake.
pub const SHIFTS: [(f32, f32); 4] = [(1.0, 1.0), (0.85, 1.25), (1.0, 0.7), (0.85, 0.85)];

/// The clips that never grow: played 1.2 times as large, they would pass
/// V1's anti-tip rule on a deployed lamp's standing pose at some energy level
/// (`cog`, `every_built_in_clip_at_every_level_passes_v1s_rule`).
const NEVER_LARGER: [&str; 6] = [
    "greeting",
    "surprised",
    "laugh",
    "caring",
    "scanning",
    "dance_groove",
];

/// Whether an asked move plays as recorded whatever it played last: any of
/// the five long dances (`blend::REPEAT_TAILS`) asked by a skill, as the
/// second of two in a row may be laid over the first, which was tip-checked
/// on the recorded dances.
pub fn as_recorded(name: &str, from_a_skill: bool) -> bool {
    from_a_skill
        && crate::blend::REPEAT_TAILS
            .iter()
            .any(|(dance, _)| *dance == name)
}

/// Made once each and kept: by the clip's frames and step, and the variant.
static MADE: Mutex<BTreeMap<(usize, u16, usize), &'static Clip>> = Mutex::new(BTreeMap::new());

/// `clip` as `(size, pace)` of `table[variant]` plays it.
pub fn made(clip: &'static Clip, table: &[(f32, f32); 4], variant: usize) -> &'static Clip {
    if variant == 0 {
        return clip;
    }
    let (size, pace) = table[variant];
    let size = if NEVER_LARGER.contains(&clip.name) {
        size.min(1.0)
    } else {
        size
    };
    let key = (clip.frames.as_ptr() as usize, clip.step_ms, variant);
    MADE.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(key)
        .or_insert_with(|| Box::leak(Box::new(crate::energy::varied(clip, size, pace))))
}

/// Which variant each move played last, and the draws.
#[derive(Clone, Debug)]
pub struct Varier {
    state: u64,
    last: BTreeMap<&'static str, usize>,
}

impl Varier {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed,
            last: BTreeMap::new(),
        }
    }

    /// The variant `name` plays this time: 0 the first time, then any but
    /// the one it played last.
    fn draw(&mut self, name: &'static str) -> usize {
        // splitmix64, as the idle shifts draw.
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let next = match self.last.get(name) {
            None => 0,
            Some(last) => (last + 1 + (z % 3) as usize) % 4,
        };
        self.last.insert(name, next);
        next
    }

    /// A shift at rest as it plays this time, and its variant.
    pub fn shift(&mut self, clip: &'static Clip) -> (&'static Clip, usize) {
        let variant = self.draw(clip.name);
        (made(clip, &SHIFTS, variant), variant)
    }

    /// A move asked for, `played` being how the energy level plays `clip`.
    /// Only a built-in clip varies.
    pub fn asked(&mut self, clip: &Clip, played: &'static Clip) -> (&'static Clip, usize) {
        let built_in = clips::ALL
            .iter()
            .any(|own| own.name == clip.name && own.frames == clip.frames);
        if !built_in {
            return (played, 0);
        }
        let variant = self.draw(played.name);
        // A shift at rest says nothing: it comes every few seconds.
        eprintln!("pai-body: {} plays variant {variant}", played.name);
        (made(played, &ASKED, variant), variant)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_is_first_as_recorded_and_never_twice_the_same_in_a_row() {
        for seed in 0..50 {
            let mut varier = Varier::new(seed);
            let mut last = varier.shift(&clips::DIP);
            assert_eq!(last, (&clips::DIP, 0));
            let mut seen = [false; 4];
            for _ in 0..40 {
                let next = varier.shift(&clips::DIP);
                assert_ne!(next.1, last.1, "seed {seed}");
                let played = |clip: &Clip| (clip.step_ms, clip.frames.to_vec());
                assert_ne!(played(next.0), played(last.0), "seed {seed}");
                seen[next.1] = true;
                last = next;
            }
            assert_eq!(seen, [true; 4], "seed {seed}");
        }
    }

    /// A person can tell them apart: a fifth of a nod's size is some four
    /// degrees of head, and of its length some half a second.
    #[test]
    fn the_variants_differ_enough_to_be_seen() {
        let pitch = |clip: &Clip| {
            let at = clip.frames.iter().map(|frame| i32::from(frame[0]));
            at.clone().max().unwrap_or(0) - at.min().unwrap_or(0)
        };
        let nods: Vec<_> = (0..4).map(|v| made(&clips::NOD, &ASKED, v)).collect();
        for (index, one) in nods.iter().enumerate() {
            eprintln!(
                "nod variant {index}: pitch swing {} counts, {} ms",
                pitch(one),
                one.duration_us() / 1_000
            );
            for other in &nods[index + 1..] {
                let size = (pitch(one) - pitch(other)).abs();
                let time = one.duration_us().abs_diff(other.duration_us());
                assert!(size >= 25 || time >= 200_000, "{index}: {size} {time}");
            }
        }
    }

    #[test]
    fn a_shift_at_rest_stays_inside_the_reach_of_a_glance() {
        for shift in crate::idle::MOVES {
            for variant in 0..4 {
                let one = made(shift, &SHIFTS, variant);
                for (frame, was) in one.frames.iter().zip(shift.frames) {
                    for joint in 0..5 {
                        assert!(frame[joint].abs() <= was[joint].abs(), "{}", shift.name);
                    }
                }
            }
        }
    }

    #[test]
    fn only_a_long_dances_dances_are_kept_as_recorded() {
        for (dance, _) in crate::blend::REPEAT_TAILS {
            assert!(as_recorded(dance, true), "{dance}");
            assert!(!as_recorded(dance, false), "{dance}");
        }
        assert!(!as_recorded("nod", true));
    }

    #[test]
    fn a_move_from_a_file_is_played_as_written() {
        let mine: &'static Clip = Box::leak(Box::new(Clip {
            name: "nod",
            step_ms: 100,
            frames: &[[0; 5], [10, 0, 0, 0, 0], [0; 5]],
        }));
        let mut varier = Varier::new(1);
        for _ in 0..5 {
            assert_eq!(varier.asked(mine, mine), (mine, 0));
        }
    }
}
