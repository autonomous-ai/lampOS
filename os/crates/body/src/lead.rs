//! The arm's lead (goal 7): a standing shoulder or elbow sits short of its goal after a rise and at its goal after a fall
//! (our test lamp, 15 Dec, `docs/body.md`: the elbow up to 35 counts, the shoulder 20, held while the goal goes on). So that a rise arrives where it is asked, a goal written while a clip plays is led by the sag already
//! measured, only while the joint last went up, eased in and out and capped.
//!
//! Pure: [`Lead::step`] takes where the clip asks each arm joint to be (counts from the pose) and gives the counts to add to the
//! goal. The body adds them where the clip's offsets are laid over the arm's goals, so the anti-tip rule and the reach map judge the
//! goal as written, led. It never touches the stand goal (`STAND_EASE` stays as it is: it protects the motor), nor a goal the body
//! writes for a hand, a stop, a let-go, a fold or a rise: [`Lead::clear`] drops it at once. One missed reading is none of those: the
//! lead is held where it is for that step ([`Lead::hold`]), never dropped in one 20 ms step (40 counts at once would be a jerk of its
//! own making).
//!
//! Direction: "up", against its weight, is from the folded count toward the stand count, as `STAND_EASE` reads it (`stand goal >
//! folded`), not always the larger count: [`direction`] gives +1 or -1 per joint, and the body gives the clip's offsets and takes the
//! lead in that direction. The numbers (25 and 40 counts, 100 a second, 30 from a stored limit) are measured on our test lamp at its
//! load only; a lamp with a different sag is led by the same amounts until it is measured.
//!
//! For the blend (nine): [`Lead::added`] is what the lead added to each arm goal, signed as written; the blend's `base_pose` takes it off, and a look-ahead over a move allows for the most the lead may add ([`most_added`]).

/// Counts of a clip's offset a joint must turn back by before it counts as going the other way: a breath's small reversals do
/// not make the lead hunt between rise and fall.
pub const TURN: f32 = 8.0;
/// The most a lead may be, shoulder then elbow (counts): the measured sag, 20 and 35, and a little over.
pub const CAP: [f32; 2] = [25.0, 40.0];
/// How far inside a joint's own stored limit the led goal stays (counts).
pub const EDGE: f32 = 30.0;
/// The most a lead moves, counts a second: well under the arm's 800, so the servo never sees it as a jump.
pub const RATE: f32 = 100.0;

/// +1.0 when the stand goal is the larger count from the folded one, else -1.0: which way is "up" for a joint on this lamp.
pub fn direction(stand: u16, folded: u16) -> f32 {
    if stand >= folded { 1.0 } else { -1.0 }
}

/// How many counts further "up" (in the direction `way`) the lead may still go for one joint: inside the clip's own reach (`low` and
/// `high` are magnitudes, as the clip's clamp reads them: the offset may go from `-low` to `high`) and `EDGE` counts inside the joint's
/// own stored limit on that side (`bottom`, `top`), measured from `goal`, the goal as written before the lead.
pub fn room(way: f32, offset: f32, low: f32, high: f32, goal: f32, bottom: f32, top: f32) -> f32 {
    if way > 0.0 {
        (high - offset).min(top - EDGE - goal)
    } else {
        (offset + low).min(goal - bottom - EDGE)
    }
}

/// The most the lead may add to each arm joint's goal now, in counts as written (signed by `direction`): for a look-ahead.
pub fn most_added(direction: [f32; 2]) -> [f32; 2] {
    [CAP[0] * direction[0], CAP[1] * direction[1]]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lead {
    /// Whether each joint's offset last went up (toward the stand, against its weight).
    rising: [bool; 2],
    /// The highest offset since it began to rise, or the lowest since it began to fall.
    turning: [f32; 2],
    /// Whether `turning` is set from a first offset yet.
    started: bool,
    /// The lead now, counts, never negative.
    amount: [f32; 2],
    /// Which way each joint's "up" is as written: +1.0 toward the larger count, -1.0 toward the smaller (`direction`).
    way: [f32; 2],
}

impl Default for Lead {
    fn default() -> Self {
        Lead {
            rising: [false; 2],
            turning: [0.0; 2],
            started: false,
            amount: [0.0; 2],
            way: [1.0; 2],
        }
    }
}

impl Lead {
    /// Which way each joint's "up" is on this lamp, as [`direction`] gives it; kept for [`Lead::added`].
    pub fn set_direction(&mut self, way: [f32; 2]) {
        self.way = way;
    }

    /// The lead now (counts to add to the arm's goals).
    pub fn amount(&self) -> [f32; 2] {
        self.amount
    }

    /// What the lead adds to each goal as written, signed by `direction` (counts).
    pub fn added(&self) -> [f32; 2] {
        [self.amount[0] * self.way[0], self.amount[1] * self.way[1]]
    }

    /// One step with nothing new to read (a missed reading): the lead stays as it is, only held inside `room` if the clip's reach has
    /// closed, never moved faster than it eases out. Returns the lead now.
    pub fn hold(&mut self, room: [f32; 2], seconds: f32) -> [f32; 2] {
        let most = RATE * seconds;
        for index in 0..2 {
            let ceiling = CAP[index].min(room[index].max(0.0));
            if self.amount[index] > ceiling {
                self.amount[index] = (self.amount[index] - most).max(ceiling);
            }
        }
        self.amount
    }

    /// Gone at once: a hand, a stop, a let-go, a fold or a rise, or a clip that dropped.
    pub fn clear(&mut self) {
        *self = Lead::default();
    }

    /// One step of `seconds`. `playing`: a clip asked (not idle) plays; `offsets`: where it asks the shoulder and the elbow to be, in
    /// counts from the pose; `room`: how many counts each may still go up before the clip's own reach (never led past it).
    pub fn step(
        &mut self,
        playing: bool,
        offsets: [f32; 2],
        room: [f32; 2],
        seconds: f32,
    ) -> [f32; 2] {
        let mut wanted = [0.0f32; 2];
        if playing {
            for index in 0..2 {
                if !self.started {
                    self.turning[index] = offsets[index];
                    self.rising[index] = false;
                }
                let (offset, turning) = (offsets[index], self.turning[index]);
                if self.rising[index] {
                    if offset >= turning {
                        self.turning[index] = offset;
                    } else if turning - offset >= TURN {
                        self.rising[index] = false;
                        self.turning[index] = offset;
                    }
                } else if offset <= turning {
                    self.turning[index] = offset;
                } else if offset - turning >= TURN {
                    self.rising[index] = true;
                    self.turning[index] = offset;
                }
                if self.rising[index] {
                    wanted[index] = CAP[index].min(room[index].max(0.0));
                }
            }
            self.started = true;
        } else {
            self.started = false;
            self.rising = [false; 2];
        }
        let most = RATE * seconds;
        for index in 0..2 {
            self.amount[index] += (wanted[index] - self.amount[index]).clamp(-most, most);
            // Never past the clip's own reach, even when that closes faster than the lead may ease out.
            let ceiling = if playing {
                CAP[index].min(room[index].max(0.0))
            } else {
                CAP[index]
            };
            self.amount[index] = self.amount[index].clamp(0.0, ceiling);
        }
        self.amount
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.02;
    const ROOM: [f32; 2] = [1000.0, 1000.0];

    fn run(lead: &mut Lead, offsets: &[f32]) -> Vec<f32> {
        offsets
            .iter()
            .map(|up| lead.step(true, [*up, *up], ROOM, DT)[1])
            .collect()
    }

    fn ramp(from: f32, to: f32, steps: usize) -> Vec<f32> {
        (1..=steps)
            .map(|i| from + (to - from) * i as f32 / steps as f32)
            .collect()
    }

    #[test]
    fn a_rise_is_led_by_the_sag_eased_in_and_capped() {
        let mut lead = Lead::default();
        let seen = run(&mut lead, &ramp(0.0, 200.0, 100));
        assert!(seen.iter().all(|a| *a <= CAP[1]), "{seen:?}");
        assert_eq!(*seen.last().unwrap(), CAP[1]);
        // 100 counts a second at most: two counts a 20 ms step.
        assert!(
            seen.windows(2)
                .all(|w| (w[1] - w[0]).abs() <= RATE * DT + 1e-3)
        );
        assert_eq!(lead.amount()[0], CAP[0]);
    }

    #[test]
    fn a_fall_is_not_led() {
        let mut lead = Lead::default();
        run(&mut lead, &ramp(0.0, 200.0, 100));
        let seen = run(&mut lead, &ramp(200.0, 0.0, 100));
        assert_eq!(*seen.last().unwrap(), 0.0);
        assert!(seen.windows(2).all(|w| w[1] <= w[0] + 1e-3), "{seen:?}");
    }

    #[test]
    fn a_small_reversal_does_not_make_it_hunt() {
        let mut lead = Lead::default();
        run(&mut lead, &ramp(0.0, 200.0, 100));
        // A breath: back 6 counts and up again, under TURN each way.
        let seen = run(
            &mut lead,
            &[198.0, 196.0, 194.0, 196.0, 199.0, 202.0, 200.0, 198.0],
        );
        assert!(seen.iter().all(|a| *a == CAP[1]), "{seen:?}");
    }

    #[test]
    fn a_clip_that_starts_by_falling_gets_none_until_it_rises() {
        let mut lead = Lead::default();
        let seen = run(&mut lead, &ramp(0.0, -100.0, 50));
        assert!(seen.iter().all(|a| *a == 0.0));
        let up = run(&mut lead, &ramp(-100.0, 100.0, 100));
        assert_eq!(*up.last().unwrap(), CAP[1]);
    }

    #[test]
    fn it_eases_to_nothing_when_the_clip_ends() {
        let mut lead = Lead::default();
        run(&mut lead, &ramp(0.0, 200.0, 100));
        let mut gone = Vec::new();
        for _ in 0..40 {
            gone.push(lead.step(false, [0.0, 0.0], ROOM, DT)[1]);
        }
        assert_eq!(*gone.last().unwrap(), 0.0);
        assert!(gone.windows(2).all(|w| w[0] - w[1] <= RATE * DT + 1e-3));
    }

    #[test]
    fn a_hand_a_stop_or_a_let_go_clears_it_at_once() {
        let mut lead = Lead::default();
        run(&mut lead, &ramp(0.0, 200.0, 100));
        lead.clear();
        assert_eq!(lead.amount(), [0.0, 0.0]);
        // And it does not come back as the clip goes on rising: it eases in again from nothing.
        assert!(lead.step(true, [0.0, 0.0], ROOM, DT)[1] <= RATE * DT);
    }

    #[test]
    fn a_missed_reading_holds_the_lead_and_does_not_drop_it() {
        let mut lead = Lead::default();
        run(&mut lead, &ramp(0.0, 200.0, 100));
        assert_eq!(lead.amount(), CAP);
        for _ in 0..3 {
            assert_eq!(lead.hold(ROOM, DT), CAP);
        }
        // The clip goes on holding: the lead is still there, and no 8-count rise is wanted to bring it back.
        assert_eq!(lead.step(true, [200.0, 200.0], ROOM, DT), CAP);
    }

    #[test]
    fn a_held_lead_still_eases_down_if_the_reach_closes() {
        let mut lead = Lead::default();
        run(&mut lead, &ramp(0.0, 200.0, 100));
        let mut seen = vec![lead.amount()[1]];
        for _ in 0..30 {
            seen.push(lead.hold([5.0, 5.0], DT)[1]);
        }
        assert_eq!(*seen.last().unwrap(), 5.0);
        assert!(
            seen.windows(2).all(|w| w[0] - w[1] <= RATE * DT + 1e-3),
            "{seen:?}"
        );
    }

    #[test]
    fn up_is_from_the_folded_count_toward_the_stand_count_on_any_lamp() {
        assert_eq!(direction(2639, 2076), 1.0);
        assert_eq!(direction(1500, 2076), -1.0);
        let down = [-1.0, -1.0];
        let mut lead = Lead::default();
        run(&mut lead, &ramp(0.0, 200.0, 100));
        assert_eq!(lead.added(), CAP);
        lead.set_direction(down);
        assert_eq!(lead.added(), [-CAP[0], -CAP[1]]);
        assert_eq!(most_added(down), [-CAP[0], -CAP[1]]);
        assert_eq!(most_added([1.0, 1.0]), CAP);
    }

    #[test]
    fn the_room_is_measured_toward_up_on_either_kind_of_lamp() {
        // Up is the larger count: the clip may still go to +high, the joint's top is EDGE away.
        assert_eq!(room(1.0, 50.0, 220.0, 220.0, 2600.0, 1700.0, 2950.0), 170.0);
        assert_eq!(
            room(1.0, 50.0, 220.0, 220.0, 2900.0, 1700.0, 2950.0),
            2950.0 - EDGE - 2900.0
        );
        // Up is the smaller count: offsets go down to -low (a magnitude), so from +50 there are 270 counts; the stored bottom is EDGE away.
        assert_eq!(
            room(-1.0, 50.0, 220.0, 100.0, 2000.0, 1700.0, 2950.0),
            270.0
        );
        assert_eq!(
            room(-1.0, -150.0, 220.0, 100.0, 2000.0, 1700.0, 2950.0),
            70.0
        );
        assert_eq!(
            room(-1.0, -50.0, 220.0, 100.0, 1740.0, 1700.0, 2950.0),
            1740.0 - 1700.0 - EDGE
        );
        // At the clip's own low edge there is none left, and never a negative room reaching the lead (it clamps at 0).
        assert_eq!(
            room(-1.0, -220.0, 220.0, 100.0, 2000.0, 1700.0, 2950.0),
            0.0
        );
    }

    #[test]
    fn a_move_taking_over_a_move_in_one_step_does_not_jump_the_lead() {
        // A rises to 200 (lead at the cap), then B takes over in the same step with its first offset far from A's last: 10 (a fall of
        // 190 in A's frame). The lead eases out at the rate; it never jumps, and B's own rise is led again from where it stands.
        let mut lead = Lead::default();
        run(&mut lead, &ramp(0.0, 200.0, 100));
        let mut seen = vec![lead.amount()[1]];
        for up in ramp(10.0, 10.0, 5) {
            seen.push(lead.step(true, [up, up], ROOM, DT)[1]);
        }
        assert!(
            seen.windows(2)
                .all(|w| (w[0] - w[1]).abs() <= RATE * DT + 1e-3),
            "{seen:?}"
        );
        assert!(seen.last().unwrap() < &CAP[1]);
        let later = run(&mut lead, &ramp(10.0, 150.0, 70));
        assert!(
            later
                .windows(2)
                .all(|w| (w[1] - w[0]).abs() <= RATE * DT + 1e-3)
        );
        assert_eq!(*later.last().unwrap(), CAP[1]);
        // B starting far above A's last offset while A was falling: it may flip to rising on its first step, and still only at the rate.
        let mut lead = Lead::default();
        run(&mut lead, &ramp(0.0, -100.0, 50));
        let seen = run(&mut lead, &ramp(300.0, 300.0, 5));
        assert!(
            seen.windows(2)
                .all(|w| (w[1] - w[0]).abs() <= RATE * DT + 1e-3),
            "{seen:?}"
        );
        assert!(seen.iter().all(|a| *a <= CAP[1]));
    }

    #[test]
    fn it_never_leads_past_the_clips_reach() {
        let mut lead = Lead::default();
        for up in ramp(0.0, 340.0, 100) {
            let room = [350.0 - up, 350.0 - up];
            let now = lead.step(true, [up, up], room, DT);
            assert!(up + now[1] <= 350.0 + 1e-3, "{up} + {now:?}");
        }
        assert!(lead.amount()[1] <= 10.0 + 1e-3, "{:?}", lead.amount());
    }
}
