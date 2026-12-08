//! Face photos from four angles at setup, chosen in the app
//! (`LAMP_FACE_ANGLES`, `docs/onboarding.md`, "Face photos from four
//! angles"): the face phase's order of lines, captures and waits, as one
//! state machine ([`Flow`]), its fixed lines in the walk's seven languages,
//! and the eyes' asks for it ([`capture_line`], [`remember_line`]).
//!
//! The machine decides; it does no I/O. Whoever drives it says its lines,
//! plays the shutter clip, asks the eyes, reads the app's choice and reach
//! from the bus (`onboarding/face_app`) and puts [`Flow::heartbeat`] on the
//! voice's `onboarding/pending` heartbeat, which lamp-cloud pushes to the
//! app. **Not yet driven by the walk:** this is the tested core the
//! who-you-are step will drive (docs/onboarding.md says what is left).
//!
//! One angle: its cue, "Three, two, one.", the shutter clip, then the eyes
//! take up to three frames at the pose within 8 s. With the app able to see
//! the photos (its `face.capture.reach`), the capture is offered, the lamp
//! says [`CHOOSE`] and waits [`DECIDE_MS`] after that line ends: keep goes
//! on, retake goes back to the countdown (at most [`MOST_RETAKES`], then the
//! last is kept), no answer keeps it (`kept_no_answer`). Without the app
//! (`reach` false, or none within [`REACH_WAIT_MS`] of the phase's start)
//! nothing is said of the app and nothing waits: the capture is kept
//! (`kept_no_app`). A `reach` may come again at any time: true turns the
//! app step on from the next capture; false turns it off at once, and ends
//! a wait under way as `kept_no_app`.
use lamp_msgs::face_angles::{
    Angle, Choice, DECIDE_MS, Ended, FaceCapture, MOST_ENDED, MOST_RETAKES, Offered, Outcome,
    REACH_WAIT_MS,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The face phase's opening, the privacy line: with the switch on it is
/// what the walk says of the pictures, never that none is kept.
pub const INTRO: &str = "I'll take a few photos of your face. They stay only on this lamp, and a factory reset erases them.";
pub const FRONT: &str = "Look straight at me.";
pub const LEFT: &str = "Now turn your head a little to the left.";
pub const RIGHT: &str = "Now turn your head a little to the right.";
pub const DOWN: &str = "Now look down, like you're working on your laptop.";
pub const COUNTDOWN: &str = "Three, two, one.";
pub const CHOOSE: &str = "Look at the photo in the app: keep it, or take it again.";

/// Every fixed line of the phase, each in the walk's seven languages
/// (`in_language::LINES`).
pub const LINES: [&str; 7] = [INTRO, FRONT, LEFT, RIGHT, DOWN, COUNTDOWN, CHOOSE];

/// The cue for an angle.
pub fn cue(angle: Angle) -> &'static str {
    match angle {
        Angle::Front => FRONT,
        Angle::Left => LEFT,
        Angle::Right => RIGHT,
        Angle::Down => DOWN,
    }
}

/// How long [`CHOOSE`] is taken to play, for the decide time the app is
/// first told; the time is set again from the line's real end.
pub const CHOOSE_LINE_MS: u64 = 4_000;

/// What the driver does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Say this fixed line (one of [`LINES`]), and tell [`Event::Said`]
    /// once it has played or was cut.
    Say(&'static str),
    /// Play the camera's shutter clip, and tell [`Event::Said`] after it.
    Shutter,
    /// Ask the eyes for this capture (`angle_capture`).
    Capture { capture_id: String, angle: Angle },
    /// Let the eyes drop this capture (`angle_drop`).
    Drop(String),
    /// Ask the eyes to remember the person from these captures
    /// (`remember_angles`), and tell [`Event::Remembered`].
    Remember(Vec<(Angle, String)>),
    /// The phase is over, with each angle's outcome.
    Finished(BTreeMap<Angle, Outcome>),
    /// No front was taken: nothing is kept, as a refused save.
    Failed,
}

/// What happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The last [`Action::Say`] or [`Action::Shutter`] ended.
    Said,
    /// The eyes took this capture.
    Captured(String),
    /// The eyes did not see the pose for this capture.
    NotSeen(String),
    /// The app chose, for this capture.
    Chose(String, Choice),
    /// The app can, or can't, see the photos.
    Reach(bool),
    /// Time passes.
    Tick,
    /// The eyes remembered, or refused.
    Remembered(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    Intro,
    Cue,
    Countdown,
    Shutter,
    Capturing(String),
    /// Captured, waiting to know whether the app can see it.
    WaitingReach(String),
    /// Offered, the choice line playing.
    ChooseLine(String),
    /// Offered, the line over, until `decide_by`.
    Deciding(String),
    Remembering,
    Over,
}

/// The face phase of one walk.
pub struct Flow {
    walk_id: u64,
    started_at: u64,
    at: usize,
    attempt: u8,
    phase: Phase,
    /// The app's last word on whether it sees the photos; `None` before any.
    reach: Option<bool>,
    kept: Vec<(Angle, String)>,
    outcomes: BTreeMap<Angle, Outcome>,
    ended: Vec<Ended>,
    offered: Option<Offered>,
    mint: Box<dyn FnMut() -> String + Send>,
}

impl Flow {
    /// The phase begins at `now_ms` (the lamp's Unix ms) for walk
    /// `walk_id`; `mint` makes each capture's id (16 lower-case hex). The
    /// first action is the privacy line.
    pub fn start(
        walk_id: u64,
        now_ms: u64,
        mint: Box<dyn FnMut() -> String + Send>,
    ) -> (Self, Vec<Action>) {
        (
            Self {
                walk_id,
                started_at: now_ms,
                at: 0,
                attempt: 1,
                phase: Phase::Intro,
                reach: None,
                kept: Vec::new(),
                outcomes: BTreeMap::new(),
                ended: Vec::new(),
                offered: None,
                mint,
            },
            vec![Action::Say(INTRO)],
        )
    }

    fn angle(&self) -> Angle {
        Angle::ALL[self.at.min(Angle::ALL.len() - 1)]
    }

    /// Whether the phase is over.
    pub fn over(&self) -> bool {
        self.phase == Phase::Over
    }

    /// What the heartbeat carries now (`face_capture`).
    pub fn heartbeat(&self) -> FaceCapture {
        let start = self.ended.len().saturating_sub(MOST_ENDED);
        FaceCapture {
            walk_id: self.walk_id,
            started_at: self.started_at,
            offered: self.offered.clone(),
            ended: self.ended[start..].to_vec(),
            done: matches!(self.phase, Phase::Remembering | Phase::Over)
                .then(|| self.outcomes.clone()),
        }
    }

    /// One event at `now_ms`: what to do next.
    pub fn step(&mut self, event: Event, now_ms: u64) -> Vec<Action> {
        if let Event::Reach(reachable) = event {
            self.reach = Some(reachable);
            return match self.phase.clone() {
                Phase::ChooseLine(id) | Phase::Deciding(id) if !reachable => {
                    self.end(id, Outcome::KeptNoApp)
                }
                Phase::WaitingReach(id) => self.decide(id, now_ms),
                _ => Vec::new(),
            };
        }
        match (self.phase.clone(), event) {
            (Phase::Intro, Event::Said) => self.cue(),
            (Phase::Cue, Event::Said) => {
                self.phase = Phase::Countdown;
                vec![Action::Say(COUNTDOWN)]
            }
            (Phase::Countdown, Event::Said) => {
                self.phase = Phase::Shutter;
                vec![Action::Shutter]
            }
            // Frames count only once the shutter has played.
            (Phase::Shutter, Event::Said) => {
                let capture_id = (self.mint)();
                self.phase = Phase::Capturing(capture_id.clone());
                vec![Action::Capture {
                    capture_id,
                    angle: self.angle(),
                }]
            }
            (Phase::Capturing(id), Event::NotSeen(seen)) if id == seen => {
                self.record(&id, Outcome::NotSeen);
                if self.angle() == Angle::Front {
                    self.phase = Phase::Over;
                    return vec![Action::Failed];
                }
                self.next()
            }
            (Phase::Capturing(id), Event::Captured(taken)) if id == taken => {
                self.decide(id, now_ms)
            }
            (Phase::WaitingReach(id), Event::Tick) => self.decide(id, now_ms),
            (Phase::ChooseLine(id), Event::Said) => {
                self.phase = Phase::Deciding(id);
                if let Some(offered) = self.offered.as_mut() {
                    offered.decide_by = now_ms + DECIDE_MS;
                }
                Vec::new()
            }
            (Phase::ChooseLine(id) | Phase::Deciding(id), Event::Chose(chosen, choice))
                if id == chosen =>
            {
                match choice {
                    Choice::Keep => self.end(id, Outcome::Kept),
                    // The last retake used: the last capture is kept.
                    Choice::Retake if self.attempt > MOST_RETAKES => self.end(id, Outcome::Kept),
                    Choice::Retake => {
                        self.record(&id, Outcome::Retake);
                        self.offered = None;
                        self.attempt += 1;
                        self.phase = Phase::Countdown;
                        vec![Action::Drop(id), Action::Say(COUNTDOWN)]
                    }
                }
            }
            (Phase::Deciding(id), Event::Tick)
                if self
                    .offered
                    .as_ref()
                    .is_some_and(|offered| now_ms >= offered.decide_by) =>
            {
                self.end(id, Outcome::KeptNoAnswer)
            }
            (Phase::Remembering, Event::Remembered(kept)) => {
                self.phase = Phase::Over;
                if kept {
                    vec![Action::Finished(self.outcomes.clone())]
                } else {
                    vec![Action::Failed]
                }
            }
            _ => Vec::new(),
        }
    }

    fn cue(&mut self) -> Vec<Action> {
        self.phase = Phase::Cue;
        vec![Action::Say(cue(self.angle()))]
    }

    /// A capture taken: offered when the app sees the photos, kept at once
    /// when it can't, or held while the app's first word may still come.
    fn decide(&mut self, id: String, now_ms: u64) -> Vec<Action> {
        match self.reach {
            Some(true) => {
                let angle = self.angle();
                self.offered = Some(Offered {
                    capture_id: id.clone(),
                    angle,
                    attempt: self.attempt,
                    angle_index: angle.index(),
                    angles_total: Angle::ALL.len() as u8,
                    decide_by: now_ms + CHOOSE_LINE_MS + DECIDE_MS,
                });
                self.phase = Phase::ChooseLine(id);
                vec![Action::Say(CHOOSE)]
            }
            None if now_ms < self.started_at + REACH_WAIT_MS => {
                self.phase = Phase::WaitingReach(id);
                Vec::new()
            }
            _ => self.end(id, Outcome::KeptNoApp),
        }
    }

    /// A capture kept with `outcome`: the next angle.
    fn end(&mut self, id: String, outcome: Outcome) -> Vec<Action> {
        self.record(&id, outcome);
        self.kept.push((self.angle(), id));
        self.next()
    }

    fn record(&mut self, id: &str, outcome: Outcome) {
        self.offered = None;
        let angle = self.angle();
        self.ended.push(Ended {
            capture_id: id.to_owned(),
            angle,
            outcome,
        });
        if outcome != Outcome::Retake {
            self.outcomes.insert(angle, outcome);
        }
    }

    fn next(&mut self) -> Vec<Action> {
        self.at += 1;
        self.attempt = 1;
        if self.at < Angle::ALL.len() {
            return self.cue();
        }
        self.phase = Phase::Remembering;
        vec![Action::Remember(self.kept.clone())]
    }
}

/// The eyes' ask for one capture.
pub fn capture_line(capture_id: &str, angle: Angle) -> Value {
    json!({"angle_capture": {"capture_id": capture_id, "angle": angle.name()}})
}

/// The eyes' ask to drop a capture.
pub fn drop_line(capture_id: &str) -> Value {
    json!({"angle_drop": capture_id})
}

/// The eyes' ask to remember `name` from the kept captures, with one name
/// for one face (`LAMP_NAMES=checked`) as the walk's save asks it: only
/// the fields that are true, as the walk's `remember` line sends them.
pub fn remember_line(
    name: &str,
    captures: &[(Angle, String)],
    one_face: bool,
    replace: bool,
    apart: bool,
) -> Value {
    let captures: serde_json::Map<String, Value> = captures
        .iter()
        .map(|(angle, id)| (angle.name().to_owned(), json!(id)))
        .collect();
    let mut asked = json!({"name": name, "captures": captures});
    for (field, on) in [
        ("one_face", one_face),
        ("replace", replace),
        ("apart", apart),
    ] {
        if on {
            asked[field] = json!(true);
        }
    }
    json!({"remember_angles": asked})
}

/// The eyes' answer to a capture: `Event::Captured` or `Event::NotSeen`
/// for that id; anything else (`busy`, `eyes_shut`, no answer) is not
/// seen, so the walk goes on.
pub fn capture_answered(capture_id: &str, answer: Option<&Value>) -> Event {
    match answer
        .and_then(|answer| answer.get("captured"))
        .and_then(|captured| captured.get("capture_id"))
        .and_then(Value::as_str)
    {
        Some(id) if id == capture_id => Event::Captured(capture_id.to_owned()),
        _ => Event::NotSeen(capture_id.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow(now: u64) -> (Flow, Vec<Action>) {
        let mut count = 0u64;
        Flow::start(
            77,
            now,
            Box::new(move || {
                count += 1;
                format!("{count:016x}")
            }),
        )
    }

    /// Plays a capture through from its cue playing (or, `after_retake`,
    /// the countdown playing): the countdown, the shutter, then the eyes'
    /// answer. The id asked.
    fn capture(flow: &mut Flow, now: u64, after_retake: bool, seen: bool) -> (String, Vec<Action>) {
        if !after_retake {
            assert_eq!(flow.step(Event::Said, now), vec![Action::Say(COUNTDOWN)]);
        }
        assert_eq!(flow.step(Event::Said, now), vec![Action::Shutter]);
        let asked = flow.step(Event::Said, now);
        let Some(Action::Capture { capture_id, .. }) = asked.first().cloned() else {
            panic!("{asked:?}");
        };
        let event = if seen {
            Event::Captured(capture_id.clone())
        } else {
            Event::NotSeen(capture_id.clone())
        };
        let next = flow.step(event, now);
        (capture_id, next)
    }

    #[test]
    fn each_angle_is_cue_countdown_shutter_then_capture() {
        let (mut flow, first) = flow(0);
        assert_eq!(first, vec![Action::Say(INTRO)]);
        assert_eq!(flow.step(Event::Said, 0), vec![Action::Say(FRONT)]);
        assert_eq!(flow.step(Event::Said, 0), vec![Action::Say(COUNTDOWN)]);
        assert_eq!(flow.step(Event::Said, 0), vec![Action::Shutter]);
        assert_eq!(
            flow.step(Event::Said, 0),
            vec![Action::Capture {
                capture_id: "0000000000000001".into(),
                angle: Angle::Front
            }]
        );
    }

    /// No `reach` within 5 s: the skip path, with no line and no wait.
    #[test]
    fn with_no_reach_each_capture_is_kept_with_no_line_and_no_wait() {
        let (mut flow, _) = flow(0);
        flow.step(Event::Said, 0);
        let (id, next) = capture(&mut flow, 1_000, false, true);
        // Inside the 5 s, the app's first word may still come: held.
        assert!(next.is_empty());
        assert!(flow.step(Event::Tick, 4_999).is_empty());
        // At 5 s: kept with no app, and straight on to the next cue.
        assert_eq!(flow.step(Event::Tick, 5_000), vec![Action::Say(LEFT)]);
        assert_eq!(flow.heartbeat().ended[0].capture_id, id);
        assert_eq!(flow.heartbeat().ended[0].outcome, Outcome::KeptNoApp);
        assert!(flow.heartbeat().offered.is_none());
        // Later captures don't wait at all.
        let (_, next) = capture(&mut flow, 6_000, false, true);
        assert_eq!(next, vec![Action::Say(RIGHT)]);
        let (_, next) = capture(&mut flow, 7_000, false, true);
        assert_eq!(next, vec![Action::Say(DOWN)]);
        let (_, next) = capture(&mut flow, 8_000, false, true);
        let Some(Action::Remember(kept)) = next.first() else {
            panic!("{next:?}");
        };
        assert_eq!(kept.len(), 4);
        assert!(!next.contains(&Action::Say(CHOOSE)));
        let done = flow.heartbeat().done.unwrap();
        assert!(done.values().all(|outcome| *outcome == Outcome::KeptNoApp));
        assert_eq!(
            flow.step(Event::Remembered(true), 9_000),
            vec![Action::Finished(done)]
        );
        assert!(flow.over());
    }

    /// The app sees it: offered, the line, then 10 s after its end;
    /// no answer keeps it as `kept_no_answer`.
    #[test]
    fn the_decide_time_running_out_keeps_it_as_no_answer() {
        let (mut flow, _) = flow(0);
        flow.step(Event::Reach(true), 100);
        flow.step(Event::Said, 0);
        let (id, next) = capture(&mut flow, 2_000, false, true);
        assert_eq!(next, vec![Action::Say(CHOOSE)]);
        let offered = flow.heartbeat().offered.unwrap();
        assert_eq!(offered.capture_id, id);
        assert_eq!(
            (
                offered.angle,
                offered.attempt,
                offered.angle_index,
                offered.angles_total
            ),
            (Angle::Front, 1, 1, 4)
        );
        // The line ends at 5 s: the app has until 15 s.
        assert!(flow.step(Event::Said, 5_000).is_empty());
        assert_eq!(flow.heartbeat().offered.unwrap().decide_by, 15_000);
        assert!(flow.step(Event::Tick, 14_999).is_empty());
        assert_eq!(flow.step(Event::Tick, 15_000), vec![Action::Say(LEFT)]);
        assert_eq!(flow.heartbeat().ended[0].outcome, Outcome::KeptNoAnswer);
        assert!(flow.heartbeat().offered.is_none());
    }

    /// Two retakes for an angle, then the last capture is kept.
    #[test]
    fn retakes_are_two_at_most_then_the_last_is_kept() {
        let (mut flow, _) = flow(0);
        flow.step(Event::Reach(true), 0);
        flow.step(Event::Said, 0);
        let (first, _) = capture(&mut flow, 1_000, false, true);
        assert_eq!(
            flow.step(Event::Chose(first.clone(), Choice::Retake), 1_500),
            vec![Action::Drop(first), Action::Say(COUNTDOWN)]
        );
        let (second, _) = capture(&mut flow, 2_000, true, true);
        assert_eq!(flow.heartbeat().offered.unwrap().attempt, 2);
        flow.step(Event::Said, 3_000);
        assert_eq!(
            flow.step(Event::Chose(second.clone(), Choice::Retake), 3_500),
            vec![Action::Drop(second), Action::Say(COUNTDOWN)]
        );
        let (third, _) = capture(&mut flow, 4_000, true, true);
        assert_eq!(flow.heartbeat().offered.unwrap().attempt, 3);
        // A third retake is not taken: the last capture is kept.
        assert_eq!(
            flow.step(Event::Chose(third.clone(), Choice::Retake), 4_500),
            vec![Action::Say(LEFT)]
        );
        let outcomes: Vec<Outcome> = flow.heartbeat().ended.iter().map(|e| e.outcome).collect();
        assert_eq!(outcomes, [Outcome::Retake, Outcome::Retake, Outcome::Kept]);
        // A choice for another capture, or late, is nothing.
        assert!(
            flow.step(Event::Chose(third, Choice::Keep), 5_000)
                .is_empty()
        );
    }

    /// `reach` false mid-wait ends the wait as `kept_no_app`; true later
    /// turns the app step back on from the next capture.
    #[test]
    fn reach_false_ends_a_wait_and_true_later_turns_the_app_step_on() {
        let (mut flow, _) = flow(0);
        flow.step(Event::Reach(true), 0);
        flow.step(Event::Said, 0);
        let (id, _) = capture(&mut flow, 1_000, false, true);
        flow.step(Event::Said, 4_000);
        assert_eq!(
            flow.step(Event::Reach(false), 6_000),
            vec![Action::Say(LEFT)]
        );
        assert_eq!(flow.heartbeat().ended[0].capture_id, id);
        assert_eq!(flow.heartbeat().ended[0].outcome, Outcome::KeptNoApp);
        // Off: the left capture is kept at once.
        let (_, next) = capture(&mut flow, 7_000, false, true);
        assert_eq!(next, vec![Action::Say(RIGHT)]);
        // On again: the right capture is offered.
        flow.step(Event::Reach(true), 8_000);
        let (_, next) = capture(&mut flow, 9_000, false, true);
        assert_eq!(next, vec![Action::Say(CHOOSE)]);
        // A reach while held for the first word decides at once.
        let (mut held, _) = self::flow(0);
        held.step(Event::Said, 0);
        let (_, next) = capture(&mut held, 1_000, false, true);
        assert!(next.is_empty());
        assert_eq!(
            held.step(Event::Reach(true), 2_000),
            vec![Action::Say(CHOOSE)]
        );
    }

    #[test]
    fn a_front_not_seen_keeps_nothing_and_another_angle_goes_on() {
        let (mut flow, _) = flow(0);
        flow.step(Event::Said, 0);
        let (_, next) = capture(&mut flow, 1_000, false, false);
        assert_eq!(next, vec![Action::Failed]);
        assert!(flow.over());
        let (mut flow, _) = self::flow(0);
        flow.step(Event::Reach(false), 0);
        flow.step(Event::Said, 0);
        capture(&mut flow, 1_000, false, true);
        let (_, next) = capture(&mut flow, 2_000, false, false);
        assert_eq!(next, vec![Action::Say(RIGHT)]);
        assert_eq!(flow.heartbeat().ended[1].outcome, Outcome::NotSeen);
        capture(&mut flow, 3_000, false, true);
        let (_, next) = capture(&mut flow, 4_000, false, true);
        let Some(Action::Remember(kept)) = next.first() else {
            panic!("{next:?}");
        };
        let angles: Vec<Angle> = kept.iter().map(|(angle, _)| *angle).collect();
        assert_eq!(angles, [Angle::Front, Angle::Right, Angle::Down]);
        assert_eq!(
            flow.heartbeat().done.unwrap()[&Angle::Left],
            Outcome::NotSeen
        );
        assert_eq!(
            flow.step(Event::Remembered(false), 5_000),
            vec![Action::Failed]
        );
    }

    #[test]
    fn the_eyes_asks_are_the_eyes_contract() {
        assert_eq!(
            capture_line("f3a9c2d4e5b60718", Angle::Down),
            json!({"angle_capture": {"capture_id": "f3a9c2d4e5b60718", "angle": "down"}})
        );
        assert_eq!(
            drop_line("f3a9c2d4e5b60718"),
            json!({"angle_drop": "f3a9c2d4e5b60718"})
        );
        assert_eq!(
            remember_line(
                "Minh",
                &[
                    (Angle::Front, "0000000000000001".into()),
                    (Angle::Down, "0000000000000002".into())
                ],
                true,
                false,
                false
            ),
            json!({"remember_angles": {"name": "Minh", "one_face": true,
                "captures": {"front": "0000000000000001", "down": "0000000000000002"}}})
        );
        let id = "0000000000000001";
        assert_eq!(
            capture_answered(
                id,
                Some(&json!({"captured": {"capture_id": id, "angle": "front", "frames": 3}}))
            ),
            Event::Captured(id.into())
        );
        for other in [
            json!({"error": "not_seen"}),
            json!({"error": "busy"}),
            json!({"captured": {"capture_id": "0000000000000009"}}),
        ] {
            assert_eq!(
                capture_answered(id, Some(&other)),
                Event::NotSeen(id.into())
            );
        }
        assert_eq!(capture_answered(id, None), Event::NotSeen(id.into()));
    }
}
