//! Posture's rolling window (#6543 phase 3): the last [`MOST_SAMPLES`]
//! samples, five minutes of posture checks (the owner, 30 Nov: "mostly bad
//! over 5 min … 7/10 checks that bad is enough to trigger"; it was a minute
//! of two checks, the owner's call on #8377, 27 Nov), each reduced at once
//! to whether it was bad and which regions scored high, by V1's rules
//! (`pose.py` `_aggregate`, `hal/config.py` `POSE_*`):
//!
//! - a sample is **bad** when its RULA `risk_level` is 2 or more, or any
//!   region's subscore on either side is high: [`NECK_HIGH_SUBSCORE`] (3,
//!   bent forward past 20°) or more for the neck, [`HIGH_SUBSCORE`] or more
//!   for any other (the owner, 27 Nov on #8377: a head bent to a phone is
//!   the neck's, never "no one region");
//! - the **region** is the one most often high among the bad samples, ties
//!   to the first of neck, trunk, upper arm, lower arm (V1's order; wrist is
//!   left out, the server fixes it at 1);
//! - a **partial** answer (`ergo.partial`, the hips hidden) is judged by the
//!   neck alone: the server fixes trunk and legs at 1 and caps `risk_level`
//!   low, and it measures the upper arm against a trunk it made up from the
//!   shoulder line, so neither `risk_level` nor any other region makes it
//!   bad, and its only region is neck. An answer with no `partial` field
//!   (an older server) is full, judged as before;
//! - each sample stands for the 30 s of its check ([`super::EVERY_US`]), so
//!   ten samples are a full window: `window_s` is the first sample's 30 s
//!   and, for each later one and for now, the time since the one before
//!   it, at most [`SLOWEST_EVERY_US`] (a hot board's one check a minute),
//!   all at most [`WINDOW_US`]. A gap with no check (no body found) so counts only a
//!   minute, and a window not yet full is said with its real length (the
//!   skill waits for it full); a sample older than [`KEPT_US`] no longer
//!   counts;
//! - under [`MIN_SAMPLES`] samples the window says nothing at all: no
//!   value, so a `bad_share` of 0 is said only over two samples (V1 said a
//!   share of 0 there; `humans/posture` holds back instead); nor while its
//!   newest sample is older than [`FRESH_US`] (two checks missed, the
//!   server busy or no body found), so the topic runs out as before.
//!
//! Nothing of the frame or the answer is kept: a sample is its time, one
//! flag and four bits, and the window lives in memory only for one sitting
//! (reset when they stand up or stay away past [`crate::keep::KEEP_US`], a
//! forget, the privacy or sleep, or the opt-in goes off; whose face is in
//! view is never asked).
use crate::wire::Ergo;
use lamp_msgs::{HumanPosture, PostureRegion};
use std::collections::VecDeque;

/// The window: five minutes (the owner, 30 Nov; a minute from #8377, 27
/// Nov; V1's production `POSE_WINDOW_DURATION_S` was an hour, V2 had ten
/// minutes).
pub const WINDOW_US: u64 = HumanPosture::SAID_WINDOW_S as u64 * 1_000_000;
/// The window's samples: the newest ten, a check every 30 s for its five
/// minutes.
pub const MOST_SAMPLES: usize = (WINDOW_US / super::EVERY_US) as usize;
/// Fewer samples than this say nothing (V1's `POSE_WINDOW_MIN_SAMPLES` was
/// 3): from the second check a window is said, not yet full.
pub const MIN_SAMPLES: usize = 2;
/// The oldest a sample still counts: the window's five minutes, so a hot
/// board's one check a minute ([`crate::heat`]) still fills it with six.
pub const KEPT_US: u64 = WINDOW_US;
/// The window is said only while its newest sample is at most this old:
/// two of the slowest spacing between checks (a hot board's one a minute),
/// so one missed check still says it, two do not.
pub const FRESH_US: u64 = 120_000_000;
/// The most one gap between two checks counts toward `window_s`: the
/// slowest spacing between checks, a hot board's one a minute, so six such
/// checks still fill the window while a gap with no check (no body found)
/// does not fill it with a few (the Reviewer-lead on #9061).
pub const SLOWEST_EVERY_US: u64 = FRESH_US / 2;
/// V1's `POSE_REGION_HIGH_SUBSCORE`: trunk, upper arm, lower arm, wrist.
pub const HIGH_SUBSCORE: i64 = 4;
/// The neck's: RULA's 3, bent forward more than 20°. Neck flexion alone
/// never reaches 4 (that takes extension or a twist), so at V1's 4 a head
/// bent to a phone read as no one region (06c1, 27 Nov 16:24: neck 25–37°,
/// every neck subscore 3; the owner's call on #8377).
pub const NECK_HIGH_SUBSCORE: i64 = 3;
/// V1's bad `risk_level` (RULA score 3 or more).
pub const BAD_RISK_LEVEL: i64 = 2;

/// The regions said, in V1's order (its `_REGIONS` without `wrist`).
const REGIONS: [(&str, PostureRegion); 4] = [
    ("neck", PostureRegion::Neck),
    ("trunk", PostureRegion::Trunk),
    ("upper_arm", PostureRegion::UpperArm),
    ("lower_arm", PostureRegion::LowerArm),
];
/// V1 counts `wrist` toward a bad sample too (the server fixes it at 1, so
/// it never does in practice).
const WRIST: &str = "wrist";
/// Neck's bit in [`judge`]'s `high`: the first of [`REGIONS`].
const NECK_BIT: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sample {
    at_us: u64,
    bad: bool,
    /// Which of [`REGIONS`] scored high, a bit each.
    high: u8,
}

/// The window of one sitting.
#[derive(Clone, Debug, Default)]
pub struct Window {
    started_us: Option<u64>,
    samples: VecDeque<Sample>,
}

/// A side's subscore for `region`, as V1's `int(body.get(region, 0) or 0)`:
/// a number truncated, anything else 0.
fn subscore(side: Option<&serde_json::Value>, region: &str) -> i64 {
    side.and_then(|side| side.get("body_scores"))
        .and_then(|scores| scores.get(region))
        .and_then(|value| value.as_i64().or_else(|| value.as_f64().map(|f| f as i64)))
        .unwrap_or(0)
}

/// The subscore from which `region` counts as high.
fn high_subscore(region: &str) -> i64 {
    if region == "neck" {
        NECK_HIGH_SUBSCORE
    } else {
        HIGH_SUBSCORE
    }
}

/// What one answer's `ergo` comes to: whether it is bad, and which regions
/// scored high.
pub fn judge(ergo: &Ergo) -> (bool, u8) {
    let sides = [ergo.left.as_ref(), ergo.right.as_ref()];
    let high_on = |region: &str| {
        sides
            .iter()
            .any(|side| subscore(*side, region) >= high_subscore(region))
    };
    let mut high = 0u8;
    for (bit, (name, _)) in REGIONS.iter().enumerate() {
        if high_on(name) {
            high |= 1 << bit;
        }
    }
    if ergo.partial {
        let neck = high & NECK_BIT;
        return (neck != 0, neck);
    }
    let bad = ergo.risk_level >= BAD_RISK_LEVEL || high != 0 || high_on(WRIST);
    (bad, high)
}

/// Every one of [`REGIONS`] in `high` ([`judge`]'s bits), as
/// `humans/posture` writes them, joined by commas; empty when none is
/// high: for the journal.
pub fn high_names(high: u8) -> String {
    REGIONS
        .iter()
        .enumerate()
        .filter(|(bit, _)| high & (1 << bit) != 0)
        .map(|(_, (name, _))| *name)
        .collect::<Vec<_>>()
        .join(",")
}

/// `region` as `humans/posture` writes it: for the journal.
pub fn region_word(region: PostureRegion) -> &'static str {
    REGIONS
        .iter()
        .find(|(_, r)| *r == region)
        .map_or("general", |(name, _)| name)
}

impl Window {
    /// Whether a sitting is being watched: begun and not reset.
    pub fn begun(&self) -> bool {
        self.started_us.is_some()
    }

    /// The sitting begins at `now_us`, if it has not.
    pub fn begin(&mut self, now_us: u64) {
        self.started_us.get_or_insert(now_us);
    }

    /// Forget the sitting: every sample and its start.
    pub fn reset(&mut self) {
        self.samples.clear();
        self.started_us = None;
    }

    /// How many samples are in the window now.
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    fn prune(&mut self, now_us: u64) {
        while self.samples.len() > MOST_SAMPLES
            || self
                .samples
                .front()
                .is_some_and(|sample| now_us.saturating_sub(sample.at_us) > KEPT_US)
        {
            self.samples.pop_front();
        }
    }

    /// One answer's score at `at_us`. The window begins if it had not.
    pub fn add(&mut self, at_us: u64, ergo: &Ergo) {
        self.begin(at_us);
        let (bad, high) = judge(ergo);
        self.samples.push_back(Sample { at_us, bad, high });
        self.prune(at_us);
    }

    /// The window at `now_us`, as `humans/posture` says it; none before the
    /// sitting begins, while it holds fewer than [`MIN_SAMPLES`] samples, or
    /// while its newest is older than [`FRESH_US`].
    pub fn summary(&mut self, now_us: u64) -> Option<HumanPosture> {
        self.started_us?;
        self.prune(now_us);
        if self.samples.len() < MIN_SAMPLES {
            return None;
        }
        let newest = self.samples.back()?.at_us;
        if now_us.saturating_sub(newest) > FRESH_US {
            return None;
        }
        // Each sample stands for its check's 30 s: ten 30 s apart are five
        // minutes, the window full. Each gap, and the time since the newest,
        // counts at most a hot board's spacing, so the window is full only
        // with the checks for it.
        let gap = |from: u64, to: u64| to.saturating_sub(from).min(SLOWEST_EVERY_US);
        let mut covered = super::EVERY_US.saturating_add(gap(newest, now_us));
        for (before, after) in self.samples.iter().zip(self.samples.iter().skip(1)) {
            covered = covered.saturating_add(gap(before.at_us, after.at_us));
        }
        let window_s = (covered.min(WINDOW_US) / 1_000_000) as u32;
        let window_s = window_s.min(HumanPosture::LONGEST_WINDOW_S);
        let bad: Vec<&Sample> = self.samples.iter().filter(|sample| sample.bad).collect();
        let bad_share = (bad.len() as f32 / self.samples.len() as f32).clamp(0.0, 1.0);
        let mut counts = [0usize; REGIONS.len()];
        for sample in &bad {
            for (bit, count) in counts.iter_mut().enumerate() {
                if sample.high & (1 << bit) != 0 {
                    *count += 1;
                }
            }
        }
        // The most often high; the first of them on a tie, as Python's `max`.
        let mut region = PostureRegion::General;
        let mut most = 0;
        for (index, count) in counts.iter().enumerate() {
            if *count > most {
                most = *count;
                region = REGIONS[index].1;
            }
        }
        Some(HumanPosture {
            window_s,
            bad_share,
            region,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const S: u64 = 1_000_000;

    fn ergo(risk_level: i64, left: serde_json::Value, right: serde_json::Value) -> Ergo {
        Ergo {
            score: 0,
            risk_level,
            left: Some(left),
            right: Some(right),
            partial: false,
        }
    }

    fn partial(left: serde_json::Value) -> Ergo {
        Ergo {
            partial: true,
            ..ergo(2, left, json!({}))
        }
    }

    fn good() -> Ergo {
        ergo(1, json!({"body_scores": {"neck": 1}}), json!({}))
    }

    fn neck() -> Ergo {
        ergo(1, json!({"body_scores": {"neck": 4}}), json!({}))
    }

    /// The owner's call (30 Nov): five minutes of bad posture are ten
    /// checks, so ten samples 30 s apart are a full window; from the second
    /// it is said with its real length, not yet full.
    #[test]
    fn ten_samples_30_s_apart_are_a_full_window() {
        let mut window = Window::default();
        window.add(0, &neck());
        assert_eq!(window.summary(0), None, "one check is no window");
        for index in 1..10u64 {
            window.add(index * 30 * S, &neck());
            let said = window.summary(index * 30 * S).unwrap();
            assert_eq!(said.window_s, (index as u32 + 1) * 30, "check {index}");
        }
        let full = window.summary(270 * S).unwrap();
        assert_eq!(full.window_s, 300, "full: the skill's window_s above 299");
        assert_eq!(full.bad_share, 1.0);
        assert_eq!(full.region, PostureRegion::Neck);
        assert_eq!(window.len(), MOST_SAMPLES);
        full.check().unwrap();
    }

    /// The owner (30 Nov): "7/10 checks that bad is enough to trigger". The
    /// share over ten checks is said as it is: 0.7 with seven bad, 0.6 with
    /// six (the skill's `above` 0.6999 takes the first, not the second).
    #[test]
    fn seven_bad_of_ten_is_a_share_of_seven_tenths() {
        for (bad, share) in [(7u64, 0.7f32), (6, 0.6)] {
            let mut window = Window::default();
            for index in 0..10u64 {
                let sample = if index < bad { neck() } else { good() };
                window.add(index * 30 * S, &sample);
            }
            let said = window.summary(270 * S).unwrap();
            assert_eq!((said.window_s, said.bad_share), (300, share), "{bad} bad");
            assert_eq!(said.region, PostureRegion::Neck);
        }
    }

    #[test]
    fn a_sample_is_bad_as_v1_judged_it() {
        assert_eq!(judge(&good()), (false, 0));
        // risk 2 alone is bad, with no region.
        assert_eq!(judge(&ergo(2, json!({}), json!({}))), (true, 0));
        // A high subscore on either side; a float truncated as int() does.
        assert_eq!(judge(&neck()), (true, 0b0001));
        assert_eq!(
            judge(&ergo(
                1,
                json!({}),
                json!({"body_scores": {"lower_arm": 4.7, "trunk": 3.9}})
            )),
            (true, 0b1000)
        );
        // Wrist counts toward bad, never as the region.
        assert_eq!(
            judge(&ergo(1, json!({"body_scores": {"wrist": 5}}), json!({}))),
            (true, 0)
        );
        // Anything not a number is 0, as V1 reads it.
        assert_eq!(
            judge(&ergo(1, json!({"body_scores": {"neck": "x"}}), json!(null))),
            (false, 0)
        );
        let none = Ergo::default();
        assert_eq!(judge(&none), (false, 0));
    }

    #[test]
    fn a_partial_sample_is_judged_by_the_neck_alone() {
        // Neck 4 is bad, on the neck, with the capped risk level aside.
        assert_eq!(
            judge(&partial(
                json!({"body_scores": {"neck": 4, "upper_arm": 2}})
            )),
            (true, 0b0001)
        );
        // Neck 3 is bad too, on the neck (the owner, #8377); neck 2 with
        // risk 2 is not: the risk level does not count.
        assert_eq!(
            judge(&partial(json!({"body_scores": {"neck": 3}}))),
            (true, 0b0001)
        );
        assert_eq!(
            judge(&partial(json!({"body_scores": {"neck": 2}}))),
            (false, 0)
        );
        // Trunk, the arms or wrist high never make it bad.
        assert_eq!(
            judge(&partial(json!({"body_scores": {
                "trunk": 4, "upper_arm": 4, "lower_arm": 4, "wrist": 4
            }}))),
            (false, 0)
        );
        // Neck high with trunk high: bad, and the region is neck only.
        assert_eq!(
            judge(&partial(json!({"body_scores": {"neck": 5, "trunk": 4}}))),
            (true, 0b0001)
        );
        // The same full answer: the neck at 3 and the trunk at 4 both high.
        let full = ergo(
            2,
            json!({"body_scores": {"neck": 3, "trunk": 4}}),
            json!({}),
        );
        assert_eq!(judge(&full), (true, 0b0011));
    }

    /// 06c1, 27 Nov 16:24 (the owner's call on #8377): looking down at a
    /// phone, the neck bent 25–37°, the back straight, every neck subscore
    /// 3 and the RULA risk 2. The neck's, not "no one region": a neck of 3
    /// is high; any other region still needs 4.
    #[test]
    fn a_head_bent_to_a_phone_is_the_necks() {
        let phone = ergo(
            2,
            json!({"body_scores": {"neck": 3, "trunk": 1, "upper_arm": 3, "lower_arm": 3}}),
            json!({"body_scores": {"neck": 3, "trunk": 1, "upper_arm": 3, "lower_arm": 3}}),
        );
        assert_eq!(judge(&phone), (true, 0b0001));
        let mut window = Window::default();
        window.add(0, &phone);
        window.add(30 * S, &phone);
        let said = window.summary(30 * S).unwrap();
        assert_eq!((said.bad_share, said.region), (1.0, PostureRegion::Neck));
        // Neck 2, risk 2: bad overall, no one region high.
        let mild = ergo(
            2,
            json!({"body_scores": {"neck": 2, "trunk": 3}}),
            json!({}),
        );
        assert_eq!(judge(&mild), (true, 0));
    }

    #[test]
    fn a_partial_window_says_neck_or_nothing() {
        let mut window = Window::default();
        let slumped = partial(json!({"body_scores": {"neck": 4, "upper_arm": 4}}));
        let arms = partial(json!({"body_scores": {"upper_arm": 4, "trunk": 4}}));
        window.add(0, &arms);
        window.add(30 * S, &arms);
        let none = window.summary(30 * S).unwrap();
        assert_eq!(none.bad_share, 0.0);
        assert_eq!(none.region, PostureRegion::General);
        window.add(60 * S, &slumped);
        let neck = window.summary(60 * S).unwrap();
        assert_eq!(neck.bad_share, 1.0 / 3.0);
        assert_eq!(neck.region, PostureRegion::Neck);
    }

    #[test]
    fn nothing_is_said_before_the_sitting_nor_under_two_samples() {
        let mut window = Window::default();
        assert_eq!(window.summary(5 * S), None);
        window.begin(10 * S);
        assert_eq!(window.summary(10 * S), None, "no sample: nothing");
        // One bad sample is not yet a share, and no fresh 0 said for it.
        window.add(20 * S, &neck());
        assert_eq!(window.summary(20 * S), None);
        assert_eq!(window.summary(45 * S), None);
        window.add(50 * S, &good());
        let two = window.summary(50 * S).unwrap();
        assert_eq!(two.window_s, 60);
        assert_eq!(two.bad_share, 0.5);
        assert_eq!(two.region, PostureRegion::Neck);
        two.check().unwrap();
    }

    #[test]
    fn the_share_and_region_over_the_last_ten_checks() {
        let mut window = Window::default();
        window.begin(0);
        // Checks 30 s apart: slumped (trunk) for the first 8, then sitting
        // well; the share is over the newest ten.
        let trunk = ergo(1, json!({"body_scores": {"trunk": 5}}), json!({}));
        let well = good();
        let mut said = Vec::new();
        for index in 0..16u64 {
            let at = index * 30 * S;
            window.add(at, if index < 8 { &trunk } else { &well });
            said.push(
                window
                    .summary(at)
                    .map(|p| (p.window_s, p.bad_share, p.region)),
            );
            assert!(window.len() <= MOST_SAMPLES, "ten kept at most");
        }
        assert_eq!(said[0], None);
        assert_eq!(said[1], Some((60, 1.0, PostureRegion::Trunk)));
        assert_eq!(said[7], Some((240, 1.0, PostureRegion::Trunk)));
        assert_eq!(said[9], Some((300, 0.8, PostureRegion::Trunk)));
        assert_eq!(said[10], Some((300, 0.7, PostureRegion::Trunk)));
        assert_eq!(said[11], Some((300, 0.6, PostureRegion::Trunk)));
        assert_eq!(said[15], Some((300, 0.2, PostureRegion::Trunk)));
        // Between checks the window stays full; a check missed still says
        // it, two missed do not.
        let last = 15 * 30 * S;
        assert_eq!(window.summary(last + 29 * S).unwrap().window_s, 300);
        assert_eq!(window.summary(last + 60 * S).unwrap().window_s, 300);
        assert_eq!(
            window.summary(last + 121 * S),
            None,
            "the newest past FRESH_US"
        );
    }

    /// A hot board's one check a minute (`crate::heat`): six checks a
    /// minute apart fill the window too.
    #[test]
    fn a_check_a_minute_apart_still_fills_the_window() {
        let mut window = Window::default();
        for index in 0..6u64 {
            window.add(index * 60 * S, &neck());
        }
        let full = window.summary(300 * S).unwrap();
        assert_eq!((full.window_s, full.bad_share), (300, 1.0));
        window.add(360 * S, &good());
        let said = window.summary(360 * S).unwrap();
        assert_eq!(
            (window.len(), said.bad_share),
            (6, 5.0 / 6.0),
            "the first aged out"
        );
    }

    /// The Reviewer-lead on #9061: a gap with no check (they lean out of
    /// frame, no body found) counts only a hot board's minute, so a few
    /// bad checks around it never say the window full.
    #[test]
    fn a_gap_with_no_check_does_not_fill_the_window() {
        let mut window = Window::default();
        for at in [0, 30, 60, 270] {
            window.add(at * S, &neck());
        }
        let said = window.summary(270 * S).unwrap();
        assert_eq!((said.window_s, said.bad_share), (150, 1.0), "four checks");
        let mut two = Window::default();
        two.add(0, &neck());
        two.add(90 * S, &neck());
        assert_eq!(two.summary(90 * S).unwrap().window_s, 90, "two checks");
        // Checks go on 30 s apart: the window fills once the gap has aged
        // out and ten checks are in it.
        for index in 1..=10u64 {
            window.add((270 + index * 30) * S, &neck());
        }
        let full = window.summary(570 * S).unwrap();
        assert_eq!((window.len(), full.window_s), (MOST_SAMPLES, 300));
    }

    #[test]
    fn a_tie_goes_to_the_first_region_in_v1s_order() {
        let mut window = Window::default();
        let upper = ergo(1, json!({"body_scores": {"upper_arm": 4}}), json!({}));
        window.add(0, &upper);
        window.add(30 * S, &neck());
        assert_eq!(
            window.summary(30 * S).unwrap().region,
            PostureRegion::Neck,
            "neck and upper arm once each: neck first"
        );
        window.add(60 * S, &upper);
        assert_eq!(
            window.summary(60 * S).unwrap().region,
            PostureRegion::UpperArm
        );
    }

    #[test]
    fn a_reset_forgets_the_sitting() {
        let mut window = Window::default();
        for index in 0..5 {
            window.add(index * S, &neck());
        }
        assert!(window.begun());
        window.reset();
        assert!(!window.begun() && window.is_empty());
        assert_eq!(window.summary(10 * S), None);
    }
}
