//! When a lamp standing at rest shifts a little by itself, and how.
//!
//! Not on a clock: each wait is drawn at random, from 40 s to 3 min, or
//! from 20 s to 60 s under presence (#7301). A lamp
//! left alone folds (`--awake-seconds`) and folded never shifts, which is
//! how it is still when nobody is near. Each shift is one of a few small
//! moves, the one made last less likely than each other but not ruled out:
//! with only two to choose from, ruling it out would be strict turns, a
//! pattern of its own. Pure arithmetic: when the lamp may shift at all
//! (standing, at rest, nobody talking, no hand on it, no other gesture)
//! belongs to the body that asks.

use crate::clips::{self, Clip};
use std::time::Duration;

#[cfg(test)]
pub(crate) const GAP_LEAST: Duration = Duration::from_secs(40);
#[cfg(test)]
pub(crate) const GAP_MOST: Duration = Duration::from_secs(180);

/// The small moves a lamp at rest shifts by: the old runtime's idle sway,
/// and four moves of the head alone inside the reach of a glance at rest
/// (`body::REST_GLANCE_REACH`): a tilt to either side, a look up and a dip;
/// and under presence only, the arm's settle (#7301).
pub const MOVES: [&Clip; 6] = [
    &clips::IDLE,
    &clips::TILT_LEFT,
    &clips::TILT_RIGHT,
    &clips::LOOK_UP,
    &clips::DIP,
    &clips::SETTLE,
];

/// Whether this clip is one of the shifts at rest.
pub fn is_move(clip: &Clip) -> bool {
    is_move_name(clip.name)
}

/// Whether a move of this name is one of the shifts at rest.
pub fn is_move_name(name: &str) -> bool {
    MOVES.iter().any(|shift| shift.name == name)
}

/// Draws the waits and the moves, from a seed.
#[derive(Clone, Copy, Debug)]
pub struct Idler {
    sequence: crate::reflexes::Sequence,
    /// Each wait drawn is scaled by this: 1 is today, an energy level's
    /// `idle_share` shortens them (`crate::energy`, #6893).
    pub share: f64,
    /// Under presence (#7301): waits drawn from
    /// the body-idle skill’s shorter range, and [`clips::SETTLE`]
    /// among the moves. Off: as before.
    pub alive: bool,
}

impl Idler {
    pub fn new(seed: u64) -> Self {
        Self {
            sequence: crate::reflexes::Sequence::new(seed),
            share: 1.0,
            alive: false,
        }
    }

    pub fn gap(&mut self) -> Duration {
        self.sequence.gap(self.alive, self.share)
    }

    /// The next move, the last one a third as likely as each other. The two
    /// tilts only for a head that tilts when it stands (`--stand-roll` past
    /// `--reach`'s roll): elsewhere their roll is left out and both are the
    /// same small lift. Moves of the arm only for an arm no hand holds
    /// (`arm`): one held is not swayed into the hand. The settle only while
    /// [`Idler::alive`].
    pub fn pick(&mut self, tilts: bool, arm: bool) -> &'static Clip {
        let open: Vec<&'static Clip> = MOVES
            .into_iter()
            .filter(|shift| tilts || !is_tilt(shift))
            .filter(|shift| self.alive || shift.name != clips::SETTLE.name)
            .filter(|shift| arm || shift.frames.iter().all(|frame| frame[3..] == [0; 2]))
            .collect();
        self.pick_from(&open)
    }

    fn pick_from(&mut self, open: &[&'static Clip]) -> &'static Clip {
        open[self.sequence.choose(open, |clip| clip.name)]
    }
}

/// Under presence (#7301): a shift's arm `offset` from the
/// arm's `goal`, scaled by `size` and taken toward the fold whatever its
/// sign, and cut so the arm stays on its way between `folded` and `stood`,
/// as the lease's pose is: a shift only ever lowers a standing arm.
pub fn sag(offset: f32, size: f32, goal: f32, folded: f32, stood: f32) -> f32 {
    let toward = if folded < stood { -1.0 } else { 1.0 };
    (goal + offset.abs() * size * toward).clamp(folded.min(stood), folded.max(stood)) - goal
}

fn is_tilt(clip: &Clip) -> bool {
    clip.name == clips::TILT_LEFT.name || clip.name == clips::TILT_RIGHT.name
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seed 5 from the pre-skill reader (8b8a146f06). Preserve the draw
    /// order even when the body excludes arm and tilt clips.
    #[test]
    fn the_skill_preserves_the_seeded_waits_and_moves() {
        let mut idler = Idler::new(5);
        for (i, (nanos, name)) in [
            (94_147_526_438, "dip"),
            (14_654_183_314, "tilt_left"),
            (16_511_042_921, "tilt_right"),
            (44_566_905_716, "dip"),
            (37_058_053_563, "tilt_left"),
            (19_009_501_828, "dip"),
            (32_982_014_344, "settle"),
            (43_640_363_631, "dip"),
            (53_244_082_962, "look_up"),
            (13_146_298_327, "tilt_right"),
        ]
        .into_iter()
        .enumerate()
        {
            idler.alive = i != 0;
            idler.share = [1., 0.5, 0.6, 0.75][i % 4];
            assert_eq!(idler.gap(), Duration::from_nanos(nanos));
            assert_eq!(idler.pick(i != 0, i % 7 != 0).name, name);
        }
    }

    #[test]
    fn waits_are_irregular_and_inside_their_bounds() {
        let mut idler = Idler::new(7);
        let gaps: Vec<Duration> = (0..1_000).map(|_| idler.gap()).collect();
        assert!(gaps.iter().all(|gap| (GAP_LEAST..=GAP_MOST).contains(gap)));
        let mut sorted = gaps.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), gaps.len(), "two waits alike");
        // Spread over the whole range, not bunched: each fifth of it is hit.
        let span = (GAP_MOST - GAP_LEAST).as_secs_f64();
        for fifth in 0..5 {
            let hits = gaps
                .iter()
                .filter(|gap| {
                    ((gap.as_secs_f64() - GAP_LEAST.as_secs_f64()) / span * 5.0) as usize == fifth
                })
                .count();
            assert!((120..=280).contains(&hits), "fifth {fifth}: {hits}");
        }
        // Another seed, other waits.
        assert_ne!(Idler::new(8).gap(), gaps[0]);
    }

    #[test]
    fn a_move_is_seldom_the_one_before_and_all_of_them_come() {
        let mut idler = Idler::new(11);
        let picks: Vec<&str> = (0..1_300).map(|_| idler.pick(true, true).name).collect();
        // The last one weighs 1 against 3 for each of the other four: a
        // repeat about one time in 13.
        let repeats = picks.windows(2).filter(|pair| pair[0] == pair[1]).count();
        assert!((50..=150).contains(&repeats), "{repeats}");
        for shift in &MOVES[..5] {
            let count = picks.iter().filter(|name| **name == shift.name).count();
            assert!((200..=320).contains(&count), "{}: {count}", shift.name);
        }
        assert!(MOVES.iter().all(|shift| is_move(shift)));
        assert!(!is_move(&clips::CALLED) && !is_move(&clips::NOD));
        // A head that does not tilt standing: no tilts, the other three.
        let picks: Vec<&str> = (0..300).map(|_| idler.pick(false, true).name).collect();
        assert!(
            picks.iter().all(|name| !name.starts_with("tilt")),
            "{picks:?}"
        );
        for name in ["idle", "look_up", "dip"] {
            assert!(picks.contains(&name), "{name}");
        }
        // An arm held by a hand: the head alone.
        assert!((0..100).all(|_| idler.pick(true, false).name != clips::IDLE.name));
    }

    /// A share scales every wait and keeps their spread: level 5's half
    /// draws 20 s to 90 s, and 1 is the waits of today, exactly.
    #[test]
    fn a_share_scales_the_waits() {
        let today: Vec<Duration> = {
            let mut idler = Idler::new(3);
            (0..500).map(|_| idler.gap()).collect()
        };
        let mut lively = Idler::new(3);
        lively.share = 0.5;
        for gap in &today {
            let half = lively.gap();
            assert!((half.as_secs_f64() - gap.as_secs_f64() / 2.0).abs() < 1e-6);
            assert!((GAP_LEAST / 2..=GAP_MOST / 2).contains(&half), "{half:?}");
        }
        let mut same = Idler::new(3);
        same.share = 1.0;
        assert!(today.iter().all(|gap| *gap == same.gap()));
    }

    /// With only two moves, not strict turns: a repeat about one time in
    /// four, and no long run of either.
    #[test]
    fn two_moves_do_not_take_strict_turns() {
        let two = [&clips::IDLE, &clips::LOOK_UP];
        for seed in 0..20 {
            let mut idler = Idler::new(seed);
            let picks: Vec<&str> = (0..200).map(|_| idler.pick_from(&two).name).collect();
            let repeats = picks.windows(2).filter(|pair| pair[0] == pair[1]).count();
            assert!((25..=80).contains(&repeats), "seed {seed}: {repeats}");
            let longest = picks
                .chunk_by(|a, b| a == b)
                .map(|run| run.len())
                .max()
                .unwrap();
            assert!(longest <= 8, "seed {seed}: {longest}");
            assert_ne!(longest, 1, "seed {seed}: strict turns");
        }
    }

    /// Under presence (#7301): waits of 20 s to 60 s, spread
    /// over all of it, and the arm's sag among the moves; off, never.
    #[test]
    fn alive_it_shifts_every_twenty_to_sixty_seconds_and_settles() {
        let mut idler = Idler::new(7);
        idler.alive = true;
        let gaps: Vec<Duration> = (0..1_000).map(|_| idler.gap()).collect();
        assert!(
            gaps.iter()
                .all(|gap| (Duration::from_secs(20)..=Duration::from_secs(60)).contains(gap)),
            "{:?}",
            &gaps[..5]
        );
        for fifth in 0..5 {
            let hits = gaps
                .iter()
                .filter(|gap| ((gap.as_secs_f64() - 20.0) / 40.0 * 5.0) as usize == fifth)
                .count();
            assert!((120..=280).contains(&hits), "fifth {fifth}: {hits}");
        }
        let picks: Vec<&str> = (0..600).map(|_| idler.pick(false, true).name).collect();
        let settles = picks
            .iter()
            .filter(|name| **name == clips::SETTLE.name)
            .count();
        assert!((100..=200).contains(&settles), "{settles}");
        assert!(is_move(&clips::SETTLE));
        // An arm a hand holds is never sagged into the hand.
        assert!((0..100).all(|_| idler.pick(true, false).name != clips::SETTLE.name));
        let mut today = Idler::new(7);
        assert!((0..600).all(|_| today.pick(true, true).name != clips::SETTLE.name));
    }

    /// Every shift's arm offset, at every size, goes only toward the fold
    /// and keeps the arm on its way, whichever way the fold lies.
    #[test]
    fn a_sag_only_lowers_the_arm_and_stays_on_its_way() {
        let mut idler = Idler::new(19);
        for (folded, stood) in [(2_050.0, 2_650.0), (2_600.0, 2_047.0)] {
            let toward = if folded < stood { -1.0 } else { 1.0 };
            for _ in 0..200 {
                let clip = idler.pick(true, true);
                let size = [1.0, 1.05, 1.1, 1.15, 1.2][(idler.sequence.draw() % 5) as usize];
                // Anywhere on the way, the stand itself most often.
                let goal = if idler.sequence.draw().is_multiple_of(2) {
                    stood
                } else {
                    folded + (stood - folded) * (idler.sequence.draw() % 100) as f32 / 100.0
                };
                for frame in clip.frames {
                    for offset in &frame[3..] {
                        let offset = f32::from(*offset);
                        let sagged = sag(offset, size, goal, folded, stood);
                        let at = goal + sagged;
                        assert!(
                            (folded.min(stood)..=folded.max(stood)).contains(&at),
                            "{} {offset} {goal}: {at}",
                            clip.name
                        );
                        assert!(sagged * toward >= 0.0, "{} {offset}: {sagged}", clip.name);
                        assert!(sagged.abs() <= offset.abs() * size + 1e-3);
                        if (goal - stood).abs() < 1e-3 {
                            assert!(
                                (sagged.abs() - offset.abs() * size).abs() < 1e-3,
                                "{} {offset}: {sagged}",
                                clip.name
                            );
                        }
                    }
                }
            }
        }
    }
}
