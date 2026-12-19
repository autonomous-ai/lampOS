//! Face photos from four angles at setup, chosen in the app
//! (`PAI_FACE_ANGLES`, `docs/onboarding.md`, "Face photos from four
//! angles"): the face phase's order of lines, captures and waits, as one
//! state machine ([`Flow`]), its fixed lines in the walk's seven languages,
//! and the eyes' asks for it ([`capture_line`], [`remember_line`]).
//!
//! The machine decides; it does no I/O. Its driver ([`begin`], a thread of
//! its own, off the interaction loop) says its lines through the say
//! service as the lamp's own exact lines and waits for each to play whole,
//! asks the eyes, takes the app's choice and reach from pai-cloud alone
//! ([`start_app_socket`]) and puts [`Flow::heartbeat`] on the voice's
//! `onboarding/pending` heartbeat ([`heartbeat_now`]), which pai-cloud
//! pushes to the app. The setup walk's first face save starts it in place
//! of the eyes' `remember` (`known_faces`, with the switch on).
//!
//! One angle: its cue, "Three, two, one." with a camera shutter's click at
//! its end ([`shutter`], one sound, so frames count only after it), then the eyes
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
use pai_msgs::face_angles::{
    Angle, Choice, DECIDE_MS, Ended, FaceApp, FaceCapture, Fault, MOST_ENDED,
    MOST_NOT_SEEN_RETRIES, MOST_RETAKES, Offered, Outcome, REACH_WAIT_MS,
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
/// The countdown's marker in the phase's actions: never said whole. The
/// driver says [`THREE`], [`TWO`] and [`ONE`] each a second apart, the
/// shutter's click at the end of "One" (lamp-0c89, 9 Dec: one fast "Three,
/// two, one." left no time to get into the pose).
pub const COUNTDOWN: &str = "Three, two, one.";
pub const THREE: &str = "Three.";
pub const TWO: &str = "Two.";
pub const ONE: &str = "One.";
/// One beat of the countdown: each number begins this long after the last.
pub const BEAT_MS: u64 = 1_000;
pub const CHOOSE: &str = "Look at the photo in the app: keep it, or take it again.";
/// Said before an angle not reached is cued again (the owner, 9 Dec).
pub const AGAIN: &str = "I couldn't see that clearly. Let's try this one again.";
/// Said once before an angle's cue when the person still looks away (at
/// their phone, reviewing the last photo) after [`LOOK_FIRST_AFTER_MS`].
pub const LOOK_FIRST: &str = "Look back at me first.";
/// Before an angle's cue the lamp waits for the face back near its front
/// this long before [`LOOK_FIRST`], and at most [`LOOK_BACK_MOST_MS`] in all.
pub const LOOK_FIRST_AFTER_MS: u64 = 4_000;
pub const LOOK_BACK_MOST_MS: u64 = 8_000;
/// Said for an angle not seen before it is taken again, by the eyes' hint
/// ([`hint_line`]; the owner, 10 Dec).
pub const TURN_MORE_LEFT: &str = "Not far enough yet: turn a little more to the left.";
pub const TURN_MORE_RIGHT: &str = "Not far enough yet: turn a little more to the right.";
pub const OTHER_WAY_LEFT: &str = "You're turning to the right; turn to the left, please.";
pub const OTHER_WAY_RIGHT: &str = "You're turning to the left; turn to the right, please.";
pub const BOW_MORE: &str = "Look down a little more.";
pub const STRAIGHT_DOWN: &str = "Look straight down, not to the side.";
pub const NO_FACE: &str = "I can't see your face. Sit facing me, please.";
/// Said when two or more faces are near (lamp-0c89, 10 Dec: the owner and a
/// colleague side by side, so no frame was ever taken): only one person's
/// photos are taken, never the other's.
pub const TWO_FACES: &str = "I can see two people. Only one of you in front of me, please; the other can step back a little.";
/// Two or more faces near this long at the phase's start: [`TWO_FACES`] said
/// once, then at most [`ONE_FACE_MOST_MS`] waited for one face.
pub const TWO_FACES_AFTER_MS: u64 = 2_000;
pub const ONE_FACE_MOST_MS: u64 = 10_000;
/// Said once when the camera stops the photos ([`Action::Fault`]).
pub const CAMERA_FAULT: &str = "My camera isn't working right now, so I can't take the photos.";

/// Every fixed line of the phase, each in the walk's seven languages
/// (`in_language::LINES`).
pub const LINES: [&str; 20] = [
    INTRO,
    FRONT,
    LEFT,
    RIGHT,
    DOWN,
    THREE,
    TWO,
    ONE,
    CHOOSE,
    AGAIN,
    CAMERA_FAULT,
    TURN_MORE_LEFT,
    TURN_MORE_RIGHT,
    OTHER_WAY_LEFT,
    OTHER_WAY_RIGHT,
    BOW_MORE,
    STRAIGHT_DOWN,
    NO_FACE,
    LOOK_FIRST,
    TWO_FACES,
];

/// The line for an angle not seen, by the eyes' hint; `None`: [`AGAIN`].
pub fn hint_line(angle: Angle, hint: &str) -> Option<&'static str> {
    Some(match (hint, angle) {
        ("turn_more", Angle::Left) => TURN_MORE_LEFT,
        ("turn_more", Angle::Right) => TURN_MORE_RIGHT,
        ("other_way", Angle::Left) => OTHER_WAY_LEFT,
        ("other_way", Angle::Right) => OTHER_WAY_RIGHT,
        ("bow_more", Angle::Down) => BOW_MORE,
        ("turned_while_bowing", Angle::Down) => STRAIGHT_DOWN,
        ("no_face", _) => NO_FACE,
        ("two_faces", _) => TWO_FACES,
        _ => return None,
    })
}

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
/// How long a frame not seen is shown at most, its angle taken again.
pub const SHOWN_MS: u64 = 30_000;

/// What the driver does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Say this fixed line (one of [`LINES`]), and tell [`Event::Said`]
    /// once it has played or was cut.
    Say(&'static str),
    /// Ask the eyes for this capture (`angle_capture`).
    Capture {
        capture_id: String,
        angle: Angle,
        /// The other angles still missing: a frame at one is kept too.
        also: Vec<Angle>,
    },
    /// Let the eyes drop this capture (`angle_drop`).
    Drop(String),
    /// Ask the eyes to remember the person from these captures
    /// (`remember_angles`), and tell [`Event::Remembered`].
    Remember(Vec<(Angle, String)>),
    /// The phase is over, with each angle's outcome.
    Finished(BTreeMap<Angle, Outcome>),
    /// No front was taken: nothing is kept, as a refused save.
    Failed,
    /// The camera stopped them (`why`, as [`Fault`]'s): [`CAMERA_FAULT`] is
    /// said, nothing kept, and "where you sit" ends failed.
    Fault(String),
}

/// What happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The last [`Action::Say`] ended.
    Said,
    /// The eyes took this capture.
    Captured(String),
    /// The eyes did not see the pose for this capture.
    NotSeen(String),
    /// Not seen, but the frame nearest it is held under the capture's id:
    /// shown to the app (`seen` false) while the angle is taken again.
    NotSeenShown(String, Option<String>),
    /// Not seen, but another missing angle was: its frames are held under
    /// the capture's id, offered as that angle's photo.
    SeenInstead(String, Angle),
    /// The app chose, for this capture.
    Chose(String, Choice),
    /// The app can, or can't, see the photos.
    Reach(bool),
    /// Time passes.
    Tick,
    /// The eyes remembered, or refused.
    Remembered(bool),
    /// The camera failed this capture (`why`, as [`Fault`]'s).
    Fault(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    Intro,
    Cue,
    Countdown,
    Capturing(String),
    /// Captured, waiting to know whether the app can see it.
    WaitingReach(String),
    /// Offered, the choice line playing.
    ChooseLine(String),
    /// [`AGAIN`] playing, the angle's cue next.
    Again,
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
    /// The lamp's own retries of this angle, not reached.
    not_seen_tries: u8,
    /// Another missing angle seen instead of the one asked, offered now;
    /// the asked one is taken again after it.
    aside: Option<Angle>,
    /// A frame not seen shown to the app, let go at the next capture.
    shown: Option<String>,
    fault: Option<Fault>,
    /// Whether the face was kept, once the phase is over.
    saved: Option<bool>,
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
                not_seen_tries: 0,
                aside: None,
                shown: None,
                fault: None,
                saved: None,
                mint,
            },
            vec![Action::Say(INTRO)],
        )
    }

    /// The phase begun again for walk `walk_id` with the angles in `kept`
    /// already taken and kept this walk (pending a name): only the others
    /// are taken, from the first of them, with no privacy line (it was said
    /// when they were taken). With all four kept it goes straight to keeping
    /// them (the app's `go` of "where you sit" after `stop closed`, Mobile
    /// on #9839, 10 Dec).
    pub fn start_from(
        walk_id: u64,
        now_ms: u64,
        mint: Box<dyn FnMut() -> String + Send>,
        kept: Vec<(Angle, String)>,
    ) -> (Self, Vec<Action>) {
        let (mut flow, _) = Self::start(walk_id, now_ms, mint);
        for (angle, _) in &kept {
            flow.outcomes.insert(*angle, Outcome::Kept);
        }
        flow.kept = kept;
        flow.at = 0;
        while flow.at < Angle::ALL.len() && flow.has(Angle::ALL[flow.at]) {
            flow.at += 1;
        }
        if flow.at >= Angle::ALL.len() {
            flow.phase = Phase::Remembering;
            let kept = flow.kept.clone();
            return (flow, vec![Action::Remember(kept)]);
        }
        let actions = flow.cue();
        (flow, actions)
    }

    /// Whether `angle` is kept already.
    fn has(&self, angle: Angle) -> bool {
        self.kept.iter().any(|(kept, _)| *kept == angle)
    }

    /// The captures kept so far, with their angles.
    pub fn kept(&self) -> &[(Angle, String)] {
        &self.kept
    }

    fn angle(&self) -> Angle {
        self.aside
            .unwrap_or(Angle::ALL[self.at.min(Angle::ALL.len() - 1)])
    }

    /// The angles still missing besides `asked`.
    fn missing_besides(&self, asked: Angle) -> Vec<Angle> {
        Angle::ALL
            .into_iter()
            .filter(|angle| *angle != asked && !self.has(*angle))
            .collect()
    }

    /// A frame not seen, shown to the app until the next capture.
    fn show(&mut self, id: &str, hint: Option<String>, now_ms: u64) {
        let angle = self.angle();
        self.offered = Some(Offered {
            capture_id: id.to_owned(),
            angle,
            attempt: self.attempt,
            angle_index: angle.index(),
            angles_total: Angle::ALL.len() as u8,
            decide_by: now_ms + SHOWN_MS,
            seen: Some(false),
            why: Some("not_seen".into()),
            hint,
        });
        self.shown = Some(id.to_owned());
    }

    /// Whether the phase is over.
    pub fn over(&self) -> bool {
        self.phase == Phase::Over
    }

    /// What the heartbeat carries now (`face_capture`). `done` only once
    /// the phase is over, with whether the face was kept (`saved`), so the
    /// app is told the end once, as it is: the four photos taken but the
    /// eyes refusing them is `saved` false.
    pub fn heartbeat(&self) -> FaceCapture {
        let start = self.ended.len().saturating_sub(MOST_ENDED);
        let over = self.phase == Phase::Over;
        FaceCapture {
            walk_id: self.walk_id,
            started_at: self.started_at,
            saved: self.saved.filter(|_| over),
            pending: None,
            offered: self.offered.clone(),
            ended: self.ended[start..].to_vec(),
            done: over.then(|| self.outcomes.clone()),
            fault: self.fault.clone(),
        }
    }

    /// The phase given up before its end (it ran out of time): over, the
    /// face not kept, each angle reached so far with its outcome. A phase
    /// already over is left as it is.
    pub fn give_up(&mut self) {
        if self.phase != Phase::Over {
            self.offered = None;
            self.phase = Phase::Over;
            self.saved = Some(false);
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
        if let Event::Fault(why) = event {
            if self.phase == Phase::Over {
                return Vec::new();
            }
            self.fault = Some(Fault {
                angle: Some(self.angle()),
                why: why.clone(),
            });
            self.offered = None;
            self.phase = Phase::Over;
            self.saved = Some(false);
            return vec![Action::Fault(why)];
        }
        match (self.phase.clone(), event) {
            (Phase::Intro, Event::Said) => self.cue(),
            (Phase::Again, Event::Said) => self.cue(),
            (Phase::Cue, Event::Said) => {
                self.phase = Phase::Countdown;
                vec![Action::Say(COUNTDOWN)]
            }
            // The countdown is said with the shutter's click at its end
            // ([`shutter`]): frames count only once both have played.
            (Phase::Countdown, Event::Said) => {
                let capture_id = (self.mint)();
                self.phase = Phase::Capturing(capture_id.clone());
                let angle = self.angle();
                let mut actions = vec![Action::Capture {
                    capture_id,
                    angle,
                    also: self.missing_besides(angle),
                }];
                // The frame not seen shown till now is let go after.
                if let Some(shown) = self.shown.take() {
                    self.offered = None;
                    actions.push(Action::Drop(shown));
                }
                actions
            }
            // Another missing angle seen instead: offered as its photo, the
            // asked one taken again after it (the owner, 10 Dec: nothing
            // that matches a missing angle is thrown away).
            (Phase::Capturing(id), Event::SeenInstead(seen, other))
                if id == seen && other != self.angle() && !self.has(other) =>
            {
                self.aside = Some(other);
                self.decide(id, now_ms)
            }
            (Phase::Capturing(id), Event::SeenInstead(seen, _)) if id == seen => {
                self.step(Event::NotSeen(seen), now_ms)
            }
            (Phase::Capturing(id), Event::NotSeenShown(seen, hint)) if id == seen => {
                let angle = self.angle();
                let mut actions = self.step(Event::NotSeen(seen), now_ms);
                if self.phase != Phase::Over {
                    self.show(&id, hint.clone(), now_ms);
                }
                // Taken again: the hint's line instead of the plain one.
                if self.phase == Phase::Again
                    && let Some(line) = hint.as_deref().and_then(|hint| hint_line(angle, hint))
                {
                    for action in &mut actions {
                        if *action == Action::Say(AGAIN) {
                            *action = Action::Say(line);
                        }
                    }
                }
                actions
            }
            // Not reached: said so and taken again, twice, each told to
            // the app as a retake (the owner, 9 Dec); only then not seen.
            (Phase::Capturing(id), Event::NotSeen(seen))
                if id == seen && self.not_seen_tries < MOST_NOT_SEEN_RETRIES =>
            {
                self.not_seen_tries += 1;
                self.ended.push(Ended {
                    capture_id: id,
                    angle: self.angle(),
                    outcome: Outcome::Retake,
                    why: Some("not_seen".into()),
                });
                self.phase = Phase::Again;
                vec![Action::Say(AGAIN)]
            }
            (Phase::Capturing(id), Event::NotSeen(seen)) if id == seen => {
                self.record(&id, Outcome::NotSeen);
                if self.angle() == Angle::Front {
                    self.phase = Phase::Over;
                    self.saved = Some(false);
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
                    // The other angle's photo retaken: let go, the asked
                    // angle taken again; the other comes in its turn.
                    Choice::Retake if self.aside.is_some() => {
                        self.record(&id, Outcome::Retake);
                        self.aside = None;
                        let mut actions = vec![Action::Drop(id)];
                        actions.extend(self.cue());
                        actions
                    }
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
                self.saved = Some(kept);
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
                    attempt: if self.aside.is_some() {
                        1
                    } else {
                        self.attempt
                    },
                    angle_index: angle.index(),
                    angles_total: Angle::ALL.len() as u8,
                    decide_by: now_ms + CHOOSE_LINE_MS + DECIDE_MS,
                    seen: None,
                    why: None,
                    hint: None,
                });
                self.shown = None;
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

    /// A capture kept with `outcome`: the next angle, or, for another
    /// angle seen instead, the asked one again.
    fn end(&mut self, id: String, outcome: Outcome) -> Vec<Action> {
        self.record(&id, outcome);
        self.kept.push((self.angle(), id));
        if self.aside.take().is_some() {
            return self.cue();
        }
        self.next()
    }

    fn record(&mut self, id: &str, outcome: Outcome) {
        self.offered = None;
        let angle = self.angle();
        self.ended.push(Ended {
            capture_id: id.to_owned(),
            angle,
            outcome,
            why: None,
        });
        if outcome != Outcome::Retake {
            self.outcomes.insert(angle, outcome);
        }
    }

    fn next(&mut self) -> Vec<Action> {
        self.at += 1;
        while self.at < Angle::ALL.len() && self.has(Angle::ALL[self.at]) {
            self.at += 1;
        }
        self.attempt = 1;
        self.not_seen_tries = 0;
        if self.at < Angle::ALL.len() {
            return self.cue();
        }
        self.phase = Phase::Remembering;
        vec![Action::Remember(self.kept.clone())]
    }
}

/// The eyes' ask for one capture.
pub fn capture_line(capture_id: &str, angle: Angle, also: &[Angle]) -> Value {
    let mut asked = json!({"capture_id": capture_id, "angle": angle.name()});
    if !also.is_empty() {
        asked["also"] = json!(also.iter().map(|angle| angle.name()).collect::<Vec<_>>());
    }
    json!({"angle_capture": asked})
}

/// The eyes' ask to drop a capture.
pub fn drop_line(capture_id: &str) -> Value {
    json!({"angle_drop": capture_id})
}

/// The eyes' ask to remember `name` from the kept captures, with one name
/// for one face (`PAI_NAMES=checked`) as the walk's save asks it: only
/// the fields that are true, as the walk's `remember` line sends them.
pub fn remember_line(
    name: &str,
    captures: &[(Angle, String)],
    one_face: bool,
    replace: bool,
    apart: bool,
    known_only: bool,
) -> Value {
    remember_line_fresh(name, captures, one_face, replace, apart, known_only, false)
}

/// [`remember_line`], with `fresh`: the eyes forget first whoever they
/// kept under this name or with this face, so the photos replace them
/// (the "face photos" step: a redo or re-onboarding starts clean). Sent only
/// when true, so an older eyes' line is as before.
#[allow(clippy::too_many_arguments)]
pub fn remember_line_fresh(
    name: &str,
    captures: &[(Angle, String)],
    one_face: bool,
    replace: bool,
    apart: bool,
    known_only: bool,
    fresh: bool,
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
        ("known_only", known_only),
        ("fresh", fresh),
    ] {
        if on {
            asked[field] = json!(true);
        }
    }
    json!({"remember_angles": asked})
}

/// The eyes' answer to a capture: `Event::Captured` or `Event::NotSeen`
/// for that id; the camera's faults are `Event::Fault`, never a silent
/// "not seen" (the owner, 9 Dec): no answer or the angles unknown to the
/// eyes is `eyes_unavailable`, a shut camera (the privacy slide) is
/// `slide_closed`, no frame in the whole window `no_frames`, a camera busy
/// with another capture `camera`.
pub fn capture_answered(capture_id: &str, answer: Option<&Value>) -> Event {
    let Some(answer) = answer else {
        return Event::Fault("eyes_unavailable".into());
    };
    if let Some(error) = answer.get("error").and_then(Value::as_str) {
        return match error {
            "not_seen" => match (
                answer
                    .get("other")
                    .and_then(|other| other.get("angle"))
                    .and_then(Value::as_str)
                    .and_then(Angle::of),
                answer.get("closest").and_then(Value::as_bool),
            ) {
                (Some(other), _) => Event::SeenInstead(capture_id.to_owned(), other),
                (None, closest) => match answer.get("hint").and_then(Value::as_str) {
                    Some(hint) => Event::NotSeenShown(capture_id.to_owned(), Some(hint.to_owned())),
                    None if closest == Some(true) => {
                        Event::NotSeenShown(capture_id.to_owned(), None)
                    }
                    None => Event::NotSeen(capture_id.to_owned()),
                },
            },
            "eyes_shut" => Event::Fault("slide_closed".into()),
            "no_frames" => Event::Fault("no_frames".into()),
            "not_understood" => Event::Fault("eyes_unavailable".into()),
            _ => Event::Fault("camera".into()),
        };
    }
    match answer
        .get("captured")
        .and_then(|captured| captured.get("capture_id"))
        .and_then(Value::as_str)
    {
        Some(id) if id == capture_id => Event::Captured(capture_id.to_owned()),
        _ => Event::NotSeen(capture_id.to_owned()),
    }
}

/// Whether four-angle face photos are on in the voice (`PAI_FACE_ANGLES`).
pub fn on() -> bool {
    pai_msgs::face_angles::on()
}

/// The skill name the phase's lines are said under: they answer the
/// conversation the walk is in (`say::Says::exact_answers`), so they wait
/// for speech and an owed answer, never for the walk's talk itself.
pub const SKILL: &str = "face-photos";

/// The phase's lines in Vietnamese, Japanese, Chinese, Korean, French and
/// Danish, in that order: the walk's notes say them so
/// (`in_language::line_in`), and with the switch on they are fixed lines,
/// kept in the speech cache in the owner's language
/// (`language::Language::fixed`).
#[rustfmt::skip]
pub const FIXED: [(&str, [&str; 7]); 20] = [
    (INTRO, [
        "Mình sẽ chụp vài tấm ảnh khuôn mặt bạn. Ảnh chỉ lưu trên chiếc đèn này, và khôi phục cài đặt gốc sẽ xóa chúng.",
        "顔の写真を何枚か撮りますね。写真は私の中だけに保存され、工場出荷時の状態に戻すと消去されます。",
        "我会给你的脸拍几张照片。照片只保存在这盏灯上，恢复出厂设置会将它们清除。",
        "얼굴 사진을 몇 장 찍을게요. 사진은 이 램프에만 저장되고, 초기화하면 지워져요.",
        "Je vais prendre quelques photos de votre visage. Elles restent uniquement sur cette lampe, et une réinitialisation d'usine les efface.",
        "Jeg tager et par billeder af dit ansigt. De bliver kun på denne lampe, og en fabriksnulstilling sletter dem.",
        "Voy a tomar algunas fotos de tu cara. Se quedan solo en esta lámpara, y un restablecimiento de fábrica las borra.",
    ]),
    (FRONT, [
        "Bạn nhìn thẳng vào mình nhé.",
        "まっすぐこちらを見てください。",
        "请直视我。",
        "저를 똑바로 바라봐 주세요.",
        "Regardez-moi bien en face.",
        "Kig lige på mig.",
        "Mírame de frente.",
    ]),
    (LEFT, [
        "Giờ bạn quay đầu sang trái một chút nhé.",
        "では、頭を少し左に向けてください。",
        "现在把头稍微转向左边。",
        "이제 고개를 왼쪽으로 살짝 돌려 주세요.",
        "Maintenant, tournez un peu la tête vers la gauche.",
        "Drej nu hovedet lidt til venstre.",
        "Ahora gira la cabeza un poco a la izquierda.",
    ]),
    (RIGHT, [
        "Giờ bạn quay đầu sang phải một chút nhé.",
        "では、頭を少し右に向けてください。",
        "现在把头稍微转向右边。",
        "이제 고개를 오른쪽으로 살짝 돌려 주세요.",
        "Maintenant, tournez un peu la tête vers la droite.",
        "Drej nu hovedet lidt til højre.",
        "Ahora gira la cabeza un poco a la derecha.",
    ]),
    (DOWN, [
        "Giờ bạn nhìn xuống, như khi đang làm việc trên laptop nhé.",
        "では、ノートパソコンで作業するときのように下を向いてください。",
        "现在请往下看，就像在用笔记本电脑工作一样。",
        "이제 노트북으로 일할 때처럼 아래를 내려다봐 주세요.",
        "Maintenant, regardez vers le bas, comme si vous travailliez sur votre ordinateur portable.",
        "Kig nu ned, som når du arbejder på din bærbare.",
        "Ahora mira hacia abajo, como si trabajaras en tu portátil.",
    ]),
    (THREE, ["Ba.", "さん。", "三。", "셋.", "Trois.", "Tre.", "Tres."]),
    (TWO, ["Hai.", "に。", "二。", "둘.", "Deux.", "To.", "Dos."]),
    (ONE, ["Một.", "いち。", "一。", "하나.", "Un.", "En.", "Uno."]),
    (CHOOSE, [
        "Bạn xem ảnh trong ứng dụng nhé: giữ lại, hoặc chụp lại.",
        "アプリで写真を見てください。このまま残すか、撮り直すか選べます。",
        "请在应用里看看这张照片：保留，或者重拍。",
        "앱에서 사진을 확인해 주세요. 그대로 두거나 다시 찍을 수 있어요.",
        "Regardez la photo dans l'application : gardez-la, ou reprenez-la.",
        "Se billedet i appen: behold det, eller tag det igen.",
        "Mira la foto en la app: quédatela o tómala de nuevo.",
    ]),
    (AGAIN, [
        "Mình chưa thấy rõ, mình thử lại góc này nhé.",
        "よく見えませんでした。この角度をもう一度やってみましょう。",
        "我没看清楚，我们再试一次这个角度。",
        "잘 안 보였어요. 이 각도로 다시 해 볼게요.",
        "Je n'ai pas bien vu. Essayons encore une fois cet angle.",
        "Jeg kunne ikke se det tydeligt. Lad os prøve den vinkel igen.",
        "No lo vi bien. Probemos esta otra vez.",
    ]),
    (CAMERA_FAULT, [
        "Camera của mình đang gặp trục trặc, nên mình chưa chụp ảnh được.",
        "今カメラの調子が悪いので、写真を撮れません。",
        "我的摄像头现在出了点问题，所以没法拍照。",
        "지금 카메라에 문제가 있어서 사진을 찍을 수 없어요.",
        "Ma caméra ne fonctionne pas pour le moment, je ne peux donc pas prendre les photos.",
        "Mit kamera virker ikke lige nu, så jeg kan ikke tage billederne.",
        "Mi cámara no funciona ahora mismo, así que no puedo tomar las fotos.",
    ]),
    (TURN_MORE_LEFT, [
        "Chưa đủ nghiêng, bạn quay trái thêm chút nhé.",
        "まだ足りません。もう少し左を向いてください。",
        "还不够，请再往左转一点。",
        "아직 부족해요. 왼쪽으로 조금 더 돌려 주세요.",
        "Pas encore assez : tournez un peu plus vers la gauche.",
        "Ikke helt nok: drej lidt mere til venstre.",
        "Todavía no es suficiente: gira un poco más a la izquierda.",
    ]),
    (TURN_MORE_RIGHT, [
        "Chưa đủ nghiêng, bạn quay phải thêm chút nhé.",
        "まだ足りません。もう少し右を向いてください。",
        "还不够，请再往右转一点。",
        "아직 부족해요. 오른쪽으로 조금 더 돌려 주세요.",
        "Pas encore assez : tournez un peu plus vers la droite.",
        "Ikke helt nok: drej lidt mere til højre.",
        "Todavía no es suficiente: gira un poco más a la derecha.",
    ]),
    (OTHER_WAY_LEFT, [
        "Bạn đang quay sang phải, quay sang trái nhé.",
        "右を向いています。左を向いてください。",
        "你转向了右边，请向左转。",
        "오른쪽으로 돌리셨어요. 왼쪽으로 돌려 주세요.",
        "Vous tournez vers la droite : tournez vers la gauche, s'il vous plaît.",
        "Du drejer til højre; drej til venstre, tak.",
        "Estás girando a la derecha; gira a la izquierda, por favor.",
    ]),
    (OTHER_WAY_RIGHT, [
        "Bạn đang quay sang trái, quay sang phải nhé.",
        "左を向いています。右を向いてください。",
        "你转向了左边，请向右转。",
        "왼쪽으로 돌리셨어요. 오른쪽으로 돌려 주세요.",
        "Vous tournez vers la gauche : tournez vers la droite, s'il vous plaît.",
        "Du drejer til venstre; drej til højre, tak.",
        "Estás girando a la izquierda; gira a la derecha, por favor.",
    ]),
    (BOW_MORE, [
        "Cúi thêm chút nữa nhé.",
        "もう少し下を向いてください。",
        "请再低头一点。",
        "조금 더 아래를 봐 주세요.",
        "Baissez un peu plus la tête.",
        "Kig lidt længere ned.",
        "Mira un poco más hacia abajo.",
    ]),
    (STRAIGHT_DOWN, [
        "Cúi thẳng xuống, đừng nghiêng sang bên nhé.",
        "横を向かずに、まっすぐ下を向いてください。",
        "请直着低头，不要偏向一边。",
        "옆으로 돌리지 말고 똑바로 아래를 봐 주세요.",
        "Baissez la tête bien droit, sans tourner sur le côté.",
        "Kig lige ned, ikke til siden.",
        "Mira hacia abajo en línea recta, no hacia un lado.",
    ]),
    (NO_FACE, [
        "Mình chưa thấy mặt bạn. Bạn ngồi đối diện mình nhé.",
        "お顔が見えません。こちらを向いて座ってください。",
        "我看不到你的脸，请面对我坐好。",
        "얼굴이 안 보여요. 저를 향해 앉아 주세요.",
        "Je ne vois pas votre visage. Asseyez-vous face à moi, s'il vous plaît.",
        "Jeg kan ikke se dit ansigt. Sæt dig med ansigtet mod mig.",
        "No puedo ver tu cara. Siéntate frente a mí, por favor.",
    ]),
    (LOOK_FIRST, [
        "Bạn nhìn lại mình trước đã nhé.",
        "まずこちらを見てください。",
        "请先看回我这边。",
        "먼저 저를 다시 봐 주세요.",
        "Regardez-moi d'abord.",
        "Kig på mig først.",
        "Primero vuelve a mirarme.",
    ]),
    (TWO_FACES, [
        "Mình đang thấy hai người. Chỉ một người ngồi trước mình thôi nhé, người kia lùi ra một chút.",
        "二人見えています。私の前には一人だけ座って、もう一人は少し下がってください。",
        "我看到了两个人。请只留一个人在我面前，另一位稍微退后一点。",
        "두 분이 보여요. 한 분만 제 앞에 앉아 주시고, 다른 분은 조금 뒤로 물러나 주세요.",
        "Je vois deux personnes. Une seule devant moi, s'il vous plaît ; l'autre peut reculer un peu.",
        "Jeg kan se to personer. Kun én af jer foran mig, tak; den anden kan træde lidt tilbage.",
        "Veo a dos personas. Solo una de ustedes frente a mí, por favor; la otra puede echarse un poco hacia atrás.",
    ]),
];

/// The fixed rows the switch adds to the lamp's fixed lines: these with
/// it on, none with it off, so the switch off renders nothing extra.
pub fn fixed_rows() -> &'static [(&'static str, [&'static str; 7])] {
    if on() { &FIXED } else { &[] }
}

/// Whether `said` is the countdown's last beat, "One", in English or the
/// owner's words: the shutter's click is played at its end, as one sound.
pub fn with_shutter(said: &str) -> bool {
    on() && (said == ONE || FIXED[7].1.contains(&said))
}

/// The countdown said a beat at a time ([`BEAT_MS`]): "Three" now, "Two"
/// a second after it began, "One" a second after that, its shutter at its
/// end. Each number is its own fixed line, cached once a language.
fn countdown() {
    let began = std::time::Instant::now();
    for (beat, line) in [THREE, TWO, ONE].into_iter().enumerate() {
        let at = std::time::Duration::from_millis(BEAT_MS * beat as u64);
        if let Some(wait) = at.checked_sub(began.elapsed()) {
            std::thread::sleep(wait);
        }
        // The app's stop cuts the countdown between beats (lamp-e82d, 14
        // Dec: "two, one" and the shutter played after a skip).
        if stop_asked() {
            return;
        }
        // A beat that cannot begin at once is dropped, never said late
        // behind another line.
        say_within(line, BEAT_BEGINS_MS);
    }
}

/// The longest a countdown beat may wait to begin.
const BEAT_BEGINS_MS: u64 = 2_000;

/// Whether the app's stop is asked and not yet taken by [`run`].
fn stop_asked() -> bool {
    STOP.load(std::sync::atomic::Ordering::SeqCst)
}

/// A camera shutter's click, synthesized: the mirror's slap and the
/// shutter's close, two short bursts of noise with a low knock under the
/// first, about 200 ms at the speaker's 24 kHz, a little after the line,
/// peaks near -6 dBFS. No file and no model.
pub fn shutter() -> Vec<i16> {
    const RATE: f64 = crate::say::SOUND_RATE as f64;
    let at = |ms: f64| (RATE * ms / 1_000.0) as usize;
    let length = at(220.0);
    let mut out = vec![0.0f64; length];
    // A fixed noise, the same every time: a small linear congruential one.
    let mut seed = 0x2545_f491_u32;
    let mut noise = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed >> 8) / f64::from(1u32 << 23) - 1.0
    };
    for (start_ms, peak, decay_ms) in [(40.0, 0.9, 6.0), (130.0, 0.6, 4.0)] {
        let start = at(start_ms);
        let mut low = 0.0;
        for n in 0..at(40.0) {
            let t = n as f64 / RATE * 1_000.0;
            let envelope = peak * (-t / decay_ms).exp();
            // High noise for the click, a softened copy under it for body.
            let white = noise();
            low = 0.85 * low + 0.15 * white;
            let knock =
                0.35 * (2.0 * std::f64::consts::PI * 180.0 * t / 1_000.0).sin() * (-t / 18.0).exp();
            if let Some(sample) = out.get_mut(start + n) {
                *sample += envelope * (0.7 * white + 0.6 * low) + peak * knock;
            }
        }
    }
    let mut samples: Vec<i16> = out
        .into_iter()
        .map(|value| (value.clamp(-1.0, 1.0) * 16_384.0).round() as i16)
        .collect();
    samples.resize(
        samples.len().div_ceil(crate::head_cue::CHUNK) * crate::head_cue::CHUNK,
        0,
    );
    samples
}

/// What the app said, handed over by pai-cloud ([`start_app_socket`])
/// and taken by the running phase; at most [`MOST_SAID`] wait.
static APP_SAID: std::sync::Mutex<std::collections::VecDeque<FaceApp>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());
const MOST_SAID: usize = 16;

/// The phase's heartbeat, and when it ended, if it did.
static HEARTBEAT: std::sync::Mutex<Option<(FaceCapture, Option<std::time::Instant>)>> =
    std::sync::Mutex::new(None);
/// How long an ended phase stays on the heartbeat, so pai-cloud reads its
/// `done` (it looks once a second).
const ENDED_KEPT: std::time::Duration = std::time::Duration::from_secs(60);
/// Whether a phase runs now: one at a time.
static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether a phase runs now in this process (its cues, countdown and
/// captures): the person's lines meanwhile are no request at all
/// (`coordinator`'s count-only mark), and nothing cuts its lines.
pub fn running() -> bool {
    RUNNING.load(std::sync::atomic::Ordering::SeqCst)
}

/// How long a new phase waits for one just stopped to end.
const ENDING_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// Asked to end the phase now (the app's `onboarding.stop`).
static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The stop keeps what was taken pending (`closed`, a pause), or lets it go
/// (`skipped`).
static STOP_KEEPS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The phase running ended at its next turn (the app stopped the walk,
/// Mobile on #9839, 10 Dec): nothing saved, the app told `saved` false, and
/// "where you sit" not ended by it. With `keep` (`closed`, a pause) the
/// angles kept so far stay pending for this walk, so the app's `go` of
/// "where you sit" takes only the others; without, they are let go.
pub fn stop(keep: bool) {
    if running() {
        STOP_KEEPS.store(keep, std::sync::atomic::Ordering::SeqCst);
        STOP.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

/// The face phase's state for the `onboarding/pending` heartbeat: while it
/// runs, and for a minute after it ends; none otherwise.
pub fn heartbeat_now() -> Option<FaceCapture> {
    expire_pending();
    let kept = HEARTBEAT.lock().ok()?;
    let (heartbeat, ended) = kept.as_ref()?;
    ended
        .is_none_or(|ended| ended.elapsed() < ENDED_KEPT)
        .then(|| heartbeat.clone())
}

fn set_heartbeat(heartbeat: FaceCapture, ended: bool) {
    if let Ok(mut kept) = HEARTBEAT.lock() {
        *kept = Some((heartbeat, ended.then(std::time::Instant::now)));
    }
}

/// The socket pai-cloud hands the app's choice and reach to: beside the
/// say service's (`/run/pai-say/face.sock`), the folder it may reach.
pub fn app_socket_path() -> std::path::PathBuf {
    crate::say::socket_path().with_file_name(pai_msgs::face_angles::APP_SOCKET_NAME)
}

/// One line from the app socket's caller: taken only from pai-cloud's own
/// process (`say::Caller::Cloud`, its unit by its cgroup), as the app's
/// `mic.set` is, and only a [`FaceApp`] line. The answer's line.
pub fn app_line(line: &str, caller: crate::say::Caller) -> Value {
    if caller != crate::say::Caller::Cloud {
        return json!({"error": "authority"});
    }
    // The walk led from the app (`PAI_ONBOARDING_APP_LEADS`): its asks
    // come on the same socket, answered from the walk's last view.
    if let Ok(asked) = serde_json::from_str::<Value>(line.trim())
        && let Some(walk) = asked.get("walk")
    {
        if !crate::onboarding::app_leads::on() {
            return json!({"error": "not_understood"});
        }
        return crate::onboarding::app_leads::answer_line(walk);
    }
    // "Who you are"'s name offered to the app: its fetch and its answer.
    if let Ok(said) = serde_json::from_str::<pai_msgs::NameApp>(line.trim()) {
        return super::name_offer::app_line(&said);
    }
    let Ok(said) = serde_json::from_str::<FaceApp>(line.trim()) else {
        return json!({"error": "not_understood"});
    };
    // The app's reach is the name offers' too, kept for the walk.
    if let FaceApp::Reach { walk_id, reachable } = &said {
        super::name_offer::reach(*walk_id, *reachable);
    }
    let Ok(mut waiting) = APP_SAID.lock() else {
        return json!({"error": "busy"});
    };
    if waiting.len() >= MOST_SAID {
        waiting.pop_front();
    }
    waiting.push_back(said);
    json!({"ok": true})
}

fn app_said() -> Vec<FaceApp> {
    APP_SAID
        .lock()
        .map(|mut waiting| waiting.drain(..).collect())
        .unwrap_or_default()
}

/// With the switch on, the app socket ([`app_socket_path`]) on a thread of
/// its own, opened to the say service's group as its socket is: one line
/// in, one out, a second to say it. Off, nothing.
pub fn start_app_socket() {
    if !on() && !crate::onboarding::app_leads::on() {
        return;
    }
    // "Who you are"'s name offered to the app: its waits and answers.
    super::name_offer::start();
    // The walk led from the app takes `start` from the voice's start on,
    // not only once the walk's runner ticks (it waits for the slide).
    crate::onboarding::app_leads::set_view_at_start(
        crate::onboarding::file_from_environment().as_deref(),
        crate::onboarding::installed_order().unwrap_or(&[]),
    );
    let path = app_socket_path();
    let group = crate::say::socket_group();
    let (listener, bound) = match crate::say::bind(&path, group) {
        Ok(bound) => bound,
        Err(error) => {
            eprintln!("pai-voice: face photos: the app's socket can't listen: {error}");
            return;
        }
    };
    let spawned = std::thread::Builder::new()
        .name("face-app".into())
        .spawn(move || {
            let _bound = bound;
            for stream in listener.incoming().flatten() {
                use std::io::{BufRead as _, Read as _, Write as _};
                let caller = crate::say::caller_of_stream(&stream);
                let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(1)));
                let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(1)));
                let mut line = String::new();
                let Ok(reader) = stream.try_clone() else {
                    continue;
                };
                if std::io::BufReader::new(reader.take(1_024))
                    .read_line(&mut line)
                    .is_err()
                {
                    continue;
                }
                let answer = app_line(&line, caller);
                let mut stream = stream;
                let _ = writeln!(stream, "{answer}");
            }
        });
    if let Err(error) = spawned {
        eprintln!("pai-voice: face photos: the app's socket has no thread: {error}");
    }
}

/// The model is told this in place of the eyes' answer while the phase
/// runs: the lamp leads it with its own lines.
pub const TAKING: &str = "The lamp is now taking photos of their face from four angles and says each step itself. Say nothing now, not even to confirm the name or the face: the walk goes on by itself once the photos are done.";
/// One phase runs already.
pub const BUSY: &str = "The lamp is already taking face photos; say nothing about it.";

/// What the phase saves the face under, and how.
#[derive(Clone, Debug)]
pub struct Save {
    pub name: String,
    pub one_face: bool,
    pub apart: bool,
    pub known_only: bool,
    /// Taken in "where you sit" before any name is known (the owner, 9
    /// Dec): nothing is saved at the end; the captures stay pending in the
    /// eyes (their memory alone, `pai_eyes::angles::HELD_FOR_US`) until
    /// "who you are" confirms a name ([`attach_pending`]), or are let go
    /// ([`discard_pending`]). Its end is "where you sit"'s ([`BY_PHOTOS`]);
    /// "who you are" is never held or ended by it.
    pub pending: bool,
}

/// The `by` of the face photos' end in the walk's mailbox.
pub const BY_PHOTOS: &str = "face_photos";

/// The captures taken in "where you sit" waiting for a name, with the eyes'
/// socket they are held at.
static PENDING: std::sync::Mutex<Option<Pending>> = std::sync::Mutex::new(None);
/// The eyes' socket and the captures held there.
type Pending = (std::path::PathBuf, Vec<(Angle, String)>);
/// The walk the pending photos were taken in: only that walk's "where you
/// sit" takes them up again ([`pending_angles`]).
static PENDING_WALK: std::sync::Mutex<Option<u64>> = std::sync::Mutex::new(None);

/// The angles kept pending for walk `walk_id` (none for another walk's,
/// or none pending).
pub fn pending_angles(walk_id: u64) -> Vec<Angle> {
    if PENDING_WALK.lock().ok().and_then(|walk| *walk) != Some(walk_id) {
        return Vec::new();
    }
    PENDING
        .lock()
        .ok()
        .and_then(|pending| {
            pending
                .as_ref()
                .map(|(_, captures)| captures.iter().map(|(angle, _)| *angle).collect())
        })
        .unwrap_or_default()
}

/// Whether all four angles are kept pending for walk `walk_id`.
pub fn pending_complete(walk_id: u64) -> bool {
    let angles = pending_angles(walk_id);
    Angle::ALL.iter().all(|angle| angles.contains(angle))
}

/// Keeps `captures` pending for walk `walk_id`, held since `since`.
fn keep_pending(
    eyes: &std::path::Path,
    walk_id: u64,
    captures: Vec<(Angle, String)>,
    since: std::time::Instant,
) {
    if let Ok(mut pending) = PENDING.lock() {
        *pending = Some((eyes.to_path_buf(), captures));
    }
    if let Ok(mut walk) = PENDING_WALK.lock() {
        *walk = Some(walk_id);
    }
    if let Ok(mut held) = PENDING_SINCE.lock() {
        *held = Some(since);
    }
}

/// Takes the pending captures for walk `walk_id` out, with when they were
/// first held; another walk's are let go.
fn take_pending(
    eyes: &std::path::Path,
    walk_id: u64,
) -> Option<(Vec<(Angle, String)>, std::time::Instant)> {
    if PENDING_WALK.lock().ok().and_then(|walk| *walk) != Some(walk_id) {
        discard_pending(eyes);
        return None;
    }
    let since = PENDING_SINCE
        .lock()
        .ok()
        .and_then(|mut since| since.take())?;
    let (_, captures) = PENDING.lock().ok().and_then(|mut pending| pending.take())?;
    if let Ok(mut walk) = PENDING_WALK.lock() {
        *walk = None;
    }
    (!captures.is_empty()).then_some((captures, since))
}
/// When the pending photos were taken: let go once the eyes no longer hold
/// them ([`PENDING_FOR`]).
static PENDING_SINCE: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
/// The eyes hold a capture 10 minutes (`HELD_FOR_US`); the pending photos
/// are let go then, and the app told (lamp-0c89, 9 Dec: walk
/// 1796809047276's were still pending 20 minutes on).
pub const PENDING_FOR: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// The pending photos let go once older than [`PENDING_FOR`]: looked at
/// with each heartbeat.
pub fn expire_pending() {
    let old = PENDING_SINCE
        .lock()
        .ok()
        .and_then(|since| *since)
        .is_some_and(|since| since.elapsed() >= PENDING_FOR);
    if !old {
        return;
    }
    if let Ok(mut since) = PENDING_SINCE.lock() {
        *since = None;
    }
    eprintln!("pai-voice: face photos: pending 10 minutes with no name: let go");
    let eyes = std::env::var_os(crate::known_faces::ENVIRONMENT)
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    discard_pending(&eyes);
    // None left to drop (taken by a name meanwhile): the heartbeat ends.
    settle_heartbeat(false);
}

/// The pending photos ([`Save::pending`]) kept under `name`, replacing any
/// face kept for that name or face (`fresh`), on a thread of its own. The
/// heartbeat then says `saved` true (or false, the eyes refusing) and no
/// longer `pending`, and pai-cloud tells the app (`face.capture.saved`).
pub fn attach_pending(eyes: &std::path::Path, name: &str, one_face: bool) {
    if let Ok(mut since) = PENDING_SINCE.lock() {
        *since = None;
    }
    let Some((held_at, captures)) = PENDING.lock().ok().and_then(|mut pending| pending.take())
    else {
        return;
    };
    let socket = if held_at.as_os_str().is_empty() {
        eyes.to_path_buf()
    } else {
        held_at
    };
    let name = name.to_owned();
    let _ = std::thread::Builder::new()
        .name("face-photos-save".into())
        .spawn(move || {
            let answer = crate::tools::exchange(
                &socket,
                &remember_line_fresh(&name, &captures, one_face, false, false, false, true),
                std::time::Duration::from_secs(10),
            );
            let kept = answer
                .as_ref()
                .and_then(|answer| answer.get("remembered"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            if let Some(kept) = &kept {
                crate::remember::keep_name_with_face(kept);
            }
            eprintln!(
                "pai-voice: face photos: kept pending for a name: {}",
                if kept.is_some() {
                    "saved under it"
                } else {
                    "the eyes kept nothing"
                }
            );
            settle_heartbeat(kept.is_some());
        });
}

/// The pending photos let go: no name came, so nothing unnamed is kept.
pub fn discard_pending(eyes: &std::path::Path) {
    if let Ok(mut since) = PENDING_SINCE.lock() {
        *since = None;
    }
    let Some((held_at, captures)) = PENDING.lock().ok().and_then(|mut pending| pending.take())
    else {
        return;
    };
    let socket = if held_at.as_os_str().is_empty() {
        eyes.to_path_buf()
    } else {
        held_at
    };
    let _ = std::thread::Builder::new()
        .name("face-photos-drop".into())
        .spawn(move || {
            for (_, id) in &captures {
                let _ = crate::tools::exchange(
                    &socket,
                    &drop_line(id),
                    std::time::Duration::from_secs(2),
                );
            }
            eprintln!(
                "pai-voice: face photos: no name came: {} pending photos let go",
                captures.len()
            );
            settle_heartbeat(false);
        });
}

/// The heartbeat's pending phase settled: `saved` as kept, no longer
/// pending, and its minute after the end begun.
fn settle_heartbeat(saved: bool) {
    if let Ok(mut kept) = HEARTBEAT.lock()
        && let Some((beat, ended)) = kept.as_mut()
        && beat.pending == Some(true)
    {
        beat.saved = Some(saved);
        beat.pending = Some(false);
        *ended = Some(std::time::Instant::now());
    }
}

/// Starts the face phase for the setup walk's save on a thread of its own,
/// with the eyes at `eyes` and the walk's file at `walk`; false when one
/// runs already. It holds "who you are" open while it runs, ends it with
/// the face saved as a save does, or lets it go when no face was kept.
pub fn begin(eyes: &std::path::Path, walk: &std::path::Path, save: Save) -> bool {
    use std::sync::atomic::Ordering;
    // A phase just stopped (a step begun anew) ends at its next turn: its
    // end is awaited a little, not taken for a phase still running.
    let waited = std::time::Instant::now();
    while RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        if waited.elapsed() >= ENDING_WAIT {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // Photos taken again in "where you sit": those still pending from this
    // walk are kept and only the other angles taken; another walk's are let
    // go.
    let resumed = if save.pending {
        take_pending(eyes, walk_id_of(walk))
    } else {
        None
    };
    let (eyes, walk) = (eyes.to_path_buf(), walk.to_path_buf());
    let spawned = std::thread::Builder::new()
        .name("face-photos".into())
        .spawn(move || {
            run(&eyes, &walk, &save, resumed);
            RUNNING.store(false, Ordering::SeqCst);
        });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::SeqCst);
        return false;
    }
    true
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// A capture's id: 16 random lower-case hex digits.
pub(crate) fn mint() -> String {
    use std::io::Read as _;
    let mut bytes = [0u8; 8];
    let read = std::fs::File::open("/dev/urandom").and_then(|mut file| file.read_exact(&mut bytes));
    if read.is_err() {
        bytes = (now_ms() ^ u64::from(std::process::id()).rotate_left(32)).to_le_bytes();
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The longest the phase runs before it gives up: four angles with two
/// retakes each are well within it.
const LONGEST: std::time::Duration = std::time::Duration::from_secs(6 * 60);
/// How often "who you are" is held open while the phase runs: within the
/// walk's hold (`FACE_SAVE_HELD_US`, 45 s).
const HOLD_EVERY: std::time::Duration = std::time::Duration::from_secs(15);

/// The walk's id in its file, or now when it has none.
fn walk_id_of(walk: &std::path::Path) -> u64 {
    std::fs::read(walk)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|progress| progress["walk_id"].as_u64())
        .unwrap_or_else(now_ms)
}

fn run(
    eyes: &std::path::Path,
    walk: &std::path::Path,
    save: &Save,
    resumed: Option<(Vec<(Angle, String)>, std::time::Instant)>,
) {
    let walk_id = walk_id_of(walk);
    // Held since the first capture this walk, as the eyes time theirs.
    let began = std::time::Instant::now();
    let held_since = resumed.as_ref().map_or(began, |(_, since)| *since);
    let (mut flow, mut todo) = match resumed {
        Some((kept, _)) => {
            eprintln!(
                "pai-voice: face photos: {} angles kept from before; the others begin",
                kept.len()
            );
            Flow::start_from(walk_id, now_ms(), Box::new(mint), kept)
        }
        None => {
            eprintln!("pai-voice: face photos: the four angles begin");
            Flow::start(walk_id, now_ms(), Box::new(mint))
        }
    };
    let _ = app_said();
    one_face_first(eyes);
    let mut held: Option<std::time::Instant> = None;
    let mut kept = false;
    let mut fault: Option<String> = None;
    let mut stopped = false;
    // Whether the last line said was an angle's cue: the countdown after a
    // cue runs at once; after anything else (a retake) it waits, as a cue
    // does, for the face back at the lamp.
    let mut cued = false;
    STOP.store(false, std::sync::atomic::Ordering::SeqCst);
    loop {
        if STOP.swap(false, std::sync::atomic::Ordering::SeqCst) {
            stopped = true;
            break;
        }
        set_heartbeat(flow.heartbeat(), false);
        if !save.pending && held.is_none_or(|at| at.elapsed() >= HOLD_EVERY) {
            crate::onboarding::face_save_held(walk);
            held = Some(std::time::Instant::now());
        }
        let mut events = Vec::new();
        let mut over = None;
        for action in std::mem::take(&mut todo) {
            // Stopped by the app: no cue, countdown or capture after it.
            if stop_asked() {
                break;
            }
            match action {
                Action::Say(COUNTDOWN) => {
                    if !cued {
                        look_back(eyes);
                    }
                    cued = false;
                    if stop_asked() {
                        break;
                    }
                    countdown();
                    events.push(Event::Said);
                }
                Action::Say(line) => {
                    cued = Angle::ALL.iter().any(|angle| cue(*angle) == line);
                    if cued {
                        look_back(eyes);
                    }
                    if stop_asked() {
                        break;
                    }
                    say(line);
                    events.push(Event::Said);
                }
                Action::Capture {
                    capture_id,
                    angle,
                    also,
                } => {
                    let answer = crate::tools::exchange(
                        eyes,
                        &capture_line(&capture_id, angle, &also),
                        std::time::Duration::from_millis(pai_msgs::face_angles::SEEK_MS + 4_000),
                    );
                    events.push(capture_answered(&capture_id, answer.as_ref()));
                }
                Action::Drop(capture_id) => {
                    let _ = crate::tools::exchange(
                        eyes,
                        &drop_line(&capture_id),
                        std::time::Duration::from_secs(2),
                    );
                }
                // Taken before any name (`Save::pending`): kept pending in
                // the eyes for "who you are"'s name, nothing saved now.
                Action::Remember(captures) if save.pending => {
                    // Timed from the first capture, as the eyes time theirs.
                    keep_pending(eyes, walk_id, captures, held_since);
                    kept = true;
                    events.push(Event::Remembered(true));
                }
                Action::Remember(captures) => {
                    let answer = crate::tools::exchange(
                        eyes,
                        &remember_line(
                            &save.name,
                            &captures,
                            save.one_face,
                            false,
                            save.apart,
                            save.known_only,
                        ),
                        std::time::Duration::from_secs(10),
                    );
                    let name = answer
                        .as_ref()
                        .and_then(|answer| answer.get("remembered"))
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    if let Some(name) = &name {
                        // As a save at setup does (`tools`): "who you are"
                        // ends with the face (as its own step, "face
                        // photos" does), and their name is kept in their
                        // own memory.
                        crate::onboarding::face_saved(walk, Some(name));
                        crate::remember::keep_name_with_face(name);
                        kept = true;
                    } else {
                        eprintln!(
                            "pai-voice: face photos: the eyes did not keep the face: {}",
                            answer
                                .as_ref()
                                .and_then(|answer| answer.get("error"))
                                .and_then(Value::as_str)
                                .unwrap_or("no answer")
                        );
                    }
                    events.push(Event::Remembered(name.is_some()));
                }
                Action::Finished(outcomes) => over = Some(outcomes.len()),
                Action::Failed => over = Some(0),
                Action::Fault(why) => {
                    eprintln!("pai-voice: face photos: stopped by the camera: {why}");
                    say(CAMERA_FAULT);
                    fault = Some(why);
                    over = Some(0);
                }
            }
        }
        if over.is_some() || began.elapsed() >= LONGEST {
            break;
        }
        for said in app_said() {
            events.push(match said {
                FaceApp::Choose { capture_id, choice } => {
                    eprintln!("pai-voice: face photos: the app chose {choice:?} for {capture_id}");
                    Event::Chose(capture_id, choice)
                }
                FaceApp::Reach {
                    walk_id: of,
                    reachable,
                } if of == walk_id => {
                    eprintln!("pai-voice: face photos: the app can see the photos: {reachable}");
                    Event::Reach(reachable)
                }
                FaceApp::Reach { .. } => continue,
            });
        }
        if events.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(200));
            events.push(Event::Tick);
        }
        for event in events {
            todo.extend(flow.step(event, now_ms()));
        }
    }
    // Out of time: over, the face not kept, so the app is told the end
    // (`face.capture.done` with `saved` false), never left waiting.
    flow.give_up();
    if stopped {
        // Stopped by the app: nothing ends. Paused (`closed`), the angles
        // kept so far stay pending for this walk's "where you sit" again;
        // given up (`skipped`), they are let go.
        let keep = STOP_KEEPS.swap(false, std::sync::atomic::Ordering::SeqCst);
        if keep && save.pending && !flow.kept().is_empty() {
            eprintln!(
                "pai-voice: face photos: stopped by the app; {} angles kept pending for this walk",
                flow.kept().len()
            );
            keep_pending(eyes, walk_id, flow.kept().to_vec(), held_since);
        } else {
            eprintln!("pai-voice: face photos: stopped by the app");
            discard_pending(eyes);
            for (_, id) in flow.kept() {
                let _ =
                    crate::tools::exchange(eyes, &drop_line(id), std::time::Duration::from_secs(2));
            }
        }
        kept = false;
    } else if save.pending
        && let Some(why) = &fault
    {
        // The camera stopped them: "where you sit" ends failed, said so.
        discard_pending(eyes);
        crate::onboarding::photos_failed(walk, why);
    } else if save.pending {
        // "Where you sit"'s end, the photos pending a name.
        crate::onboarding::photos_ended(walk, kept);
    } else if !kept {
        // No face kept: "who you are" is no longer held for it, and the walk
        // asks for the face again later, as after a refused save.
        crate::onboarding::face_save_let_go(walk);
    }
    eprintln!(
        "pai-voice: face photos: the four angles are over, the face {}",
        if kept { "kept" } else { "not kept" }
    );
    let mut beat = flow.heartbeat();
    if stopped {
        beat.saved = Some(false);
        beat.pending = None;
        set_heartbeat(beat, true);
    } else if save.pending && kept {
        // Taken, not yet saved: pending a name, kept on the heartbeat until
        // it comes or they are let go ([`settle_heartbeat`]).
        beat.saved = Some(false);
        beat.pending = Some(true);
        set_heartbeat(beat, false);
    } else {
        set_heartbeat(beat, true);
    }
}

/// Before the first cue: with two or more faces near for
/// [`TWO_FACES_AFTER_MS`], says [`TWO_FACES`] once and waits at most
/// [`ONE_FACE_MOST_MS`] for one face. No frame is taken while two are near,
/// so without it every angle came back not seen (lamp-0c89, 10 Dec). Eyes
/// that don't tell `faces` go on at once.
fn one_face_first(eyes: &std::path::Path) {
    let began = std::time::Instant::now();
    let mut crowded_since: Option<std::time::Instant> = None;
    let mut told: Option<std::time::Instant> = None;
    loop {
        let faces = crate::tools::exchange(
            eyes,
            &json!({"angle_facing": true}),
            std::time::Duration::from_secs(1),
        )
        .as_ref()
        .and_then(|answer| answer.get("faces"))
        .and_then(Value::as_u64);
        let Some(faces) = faces else { return };
        if faces < 2 {
            if told.is_some() {
                eprintln!(
                    "pai-voice: face photos: one face near again after {} ms",
                    began.elapsed().as_millis()
                );
            }
            if told.is_some() || crowded_since.is_some() || began.elapsed().as_millis() >= 600 {
                return;
            }
        } else {
            let since = *crowded_since.get_or_insert_with(std::time::Instant::now);
            match told {
                None if since.elapsed().as_millis() as u64 >= TWO_FACES_AFTER_MS => {
                    eprintln!("pai-voice: face photos: {faces} faces near; asked for one");
                    say(TWO_FACES);
                    told = Some(std::time::Instant::now());
                }
                Some(at) if at.elapsed().as_millis() as u64 >= ONE_FACE_MOST_MS => {
                    eprintln!("pai-voice: face photos: still {faces} faces near after the ask; on");
                    return;
                }
                _ => {}
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}

/// Waits for the face back at the lamp before an angle's cue (the owner, 10
/// Dec: they review each photo on the phone beside them, and the next
/// countdown ran while they still looked at it): asks the eyes every 300 ms,
/// says [`LOOK_FIRST`] once after [`LOOK_FIRST_AFTER_MS`], and goes on
/// anyway after [`LOOK_BACK_MOST_MS`]. Eyes that don't know the ask go on.
fn look_back(eyes: &std::path::Path) {
    let began = std::time::Instant::now();
    let most = std::time::Duration::from_millis(LOOK_BACK_MOST_MS);
    let mut told = false;
    loop {
        if stop_asked() {
            return;
        }
        // Never past the cap: each ask is bounded by what is left of it,
        // and the line said on the way counts (11.4 s on lamp-0c89).
        let left = most.saturating_sub(began.elapsed());
        if left.is_zero() {
            eprintln!(
                "pai-voice: face photos: the face not back at the lamp in {} ms; on",
                began.elapsed().as_millis()
            );
            return;
        }
        let answer = crate::tools::exchange(
            eyes,
            &json!({"angle_facing": true}),
            left.min(std::time::Duration::from_secs(1)),
        );
        match answer
            .as_ref()
            .and_then(|answer| answer.get("facing"))
            .and_then(Value::as_bool)
        {
            Some(true) | None => return,
            Some(false) => {}
        }
        let waited = began.elapsed().as_millis() as u64;
        if waited >= LOOK_BACK_MOST_MS {
            eprintln!("pai-voice: face photos: the face not back at the lamp in {waited} ms; on");
            return;
        }
        if !told && waited >= LOOK_FIRST_AFTER_MS {
            told = true;
            say(LOOK_FIRST);
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}

/// Says one of the phase's fixed lines as the lamp's own, through the say
/// service, and waits until it has played or will not: at most its 30 s to
/// begin and 20 s to play. The service says it in the owner's language
/// from the speech cache, the countdown with its shutter.
fn say(line: &'static str) {
    say_text(line);
}

/// [`say`] for any exact text: "who you are"'s lines with the name in them
/// ([`super::name_offer`]), already in the owner's language.
pub(crate) fn say_text(line: &str) {
    say_within(line, 30_000);
}

/// [`say_text`] that must begin within `expires_in_ms`, or is not said.
fn say_within(line: &str, expires_in_ms: u64) {
    use std::io::{BufRead as _, Write as _};
    let ask = json!({"skill": SKILL, "text": line, "exact": true, "answers": true,
        "expires_in_ms": expires_in_ms});
    let Ok(mut stream) = std::os::unix::net::UnixStream::connect(crate::say::socket_path()) else {
        eprintln!("pai-voice: face photos: the say service is not there; a line not said");
        return;
    };
    if writeln!(stream, "{ask}").is_err()
        || stream
            .set_read_timeout(Some(std::time::Duration::from_secs(50)))
            .is_err()
    {
        return;
    }
    for read in std::io::BufReader::new(stream).lines() {
        let Ok(read) = read else {
            break;
        };
        let told: Value = serde_json::from_str(&read).unwrap_or_default();
        if let Some(outcome) = told["outcome"].as_str() {
            if outcome != "spoken" {
                eprintln!("pai-voice: face photos: a line {outcome}");
            }
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pending photos are one lamp-wide store: its tests take turns.
    static PENDING_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
    /// the countdown playing): the countdown with its shutter, then the
    /// eyes' answer. The id asked.
    fn capture(flow: &mut Flow, now: u64, after_retake: bool, seen: bool) -> (String, Vec<Action>) {
        if !after_retake {
            assert_eq!(flow.step(Event::Said, now), vec![Action::Say(COUNTDOWN)]);
        }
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

    fn resumed(kept: Vec<(Angle, String)>) -> (Flow, Vec<Action>) {
        let mut count = 100u64;
        Flow::start_from(
            77,
            0,
            Box::new(move || {
                count += 1;
                format!("{count:016x}")
            }),
            kept,
        )
    }

    /// Mobile on #9839, 10 Dec: "where you sit" again after `stop closed`
    /// takes only the angles not kept: no privacy line, the first missing
    /// angle's cue, the kept ones never asked again, `angles_total` still
    /// four, and all of them remembered at the end.
    #[test]
    fn begun_again_only_the_missing_angles_are_taken() {
        let kept = vec![
            (Angle::Front, "00000000000000aa".to_owned()),
            (Angle::Right, "00000000000000bb".to_owned()),
        ];
        let (mut flow, first) = resumed(kept.clone());
        assert_eq!(first, vec![Action::Say(LEFT)]);
        flow.step(Event::Reach(false), 0);
        let (left, next) = capture(&mut flow, 1_000, false, true);
        assert_eq!(next, vec![Action::Say(DOWN)], "right is kept: skipped");
        let (down, next) = capture(&mut flow, 2_000, false, true);
        let Some(Action::Remember(all)) = next.first().cloned() else {
            panic!("{next:?}");
        };
        let mut want = kept;
        want.push((Angle::Left, left));
        want.push((Angle::Down, down));
        assert_eq!(all, want);
        let beat = flow.heartbeat();
        assert!(
            beat.ended
                .iter()
                .all(|ended| matches!(ended.angle, Angle::Left | Angle::Down))
        );
        assert_eq!(flow.step(Event::Remembered(true), 3_000).len(), 1);
        let done = flow.heartbeat().done.unwrap();
        assert_eq!(done.len(), 4);
        assert_eq!(done[&Angle::Front], Outcome::Kept);
    }

    /// All four kept already: nothing is taken, they are remembered at once.
    #[test]
    fn begun_again_with_all_four_kept_takes_none() {
        let kept: Vec<_> = Angle::ALL
            .iter()
            .enumerate()
            .map(|(at, angle)| (*angle, format!("{at:016x}")))
            .collect();
        let (_, first) = resumed(kept.clone());
        assert_eq!(first, vec![Action::Remember(kept)]);
    }

    /// The angles kept pending belong to one walk: another walk's are none.
    #[test]
    fn pending_angles_are_the_walks_own() {
        let _turn = PENDING_TESTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let eyes = std::path::PathBuf::new();
        let kept = vec![(Angle::Front, "00000000000000cc".to_owned())];
        keep_pending(&eyes, 9, kept, std::time::Instant::now());
        assert_eq!(pending_angles(9), [Angle::Front]);
        assert!(pending_angles(10).is_empty());
        assert!(!pending_complete(9));
        let all: Vec<_> = Angle::ALL
            .iter()
            .enumerate()
            .map(|(at, angle)| (*angle, format!("{at:016x}")))
            .collect();
        keep_pending(&eyes, 9, all, std::time::Instant::now());
        assert!(pending_complete(9));
        let (taken, _) = take_pending(&eyes, 9).unwrap();
        assert_eq!(taken.len(), 4);
        assert!(pending_angles(9).is_empty());
    }

    /// An angle never reached: the lamp's two retries (each [`AGAIN`], the
    /// cue, the countdown), then what the third not seen gives.
    fn never_seen(flow: &mut Flow, now: u64) -> Vec<Action> {
        for _ in 0..MOST_NOT_SEEN_RETRIES {
            let (_, next) = capture(flow, now, false, false);
            assert_eq!(next, vec![Action::Say(AGAIN)]);
            assert_eq!(
                flow.step(Event::Said, now),
                vec![Action::Say(cue(flow.angle()))]
            );
        }
        capture(flow, now, false, false).1
    }

    /// The owner, 9 Dec: an angle not reached is said so and taken again
    /// twice, each told to the app as a retake why `not_seen`; then it
    /// ends not seen and the next angle goes on.
    #[test]
    fn an_angle_not_seen_is_retried_twice_then_ends_not_seen() {
        let (mut flow, _) = flow(0);
        flow.step(Event::Reach(false), 0);
        flow.step(Event::Said, 0);
        capture(&mut flow, 1_000, false, true);
        let next = never_seen(&mut flow, 2_000);
        assert_eq!(next, vec![Action::Say(RIGHT)]);
        let left: Vec<_> = flow
            .heartbeat()
            .ended
            .into_iter()
            .filter(|ended| ended.angle == Angle::Left)
            .collect();
        assert_eq!(left.len(), 3);
        assert!(
            left[..2]
                .iter()
                .all(|ended| ended.outcome == Outcome::Retake
                    && ended.why.as_deref() == Some("not_seen"))
        );
        assert_eq!(left[2].outcome, Outcome::NotSeen);
        assert_eq!(left[2].why, None);
        // The next angle has its own two retries.
        let (_, next) = capture(&mut flow, 3_000, false, false);
        assert_eq!(next, vec![Action::Say(AGAIN)]);
    }

    /// The owner, 10 Dec: the other side seen while one was asked is kept
    /// as that side's photo, the asked side taken again; an angle not seen
    /// shows its nearest frame with a hint, said once, let go at the next
    /// capture.
    #[test]
    fn another_angle_seen_instead_is_kept_and_a_miss_is_shown_with_its_hint() {
        let (mut flow, _) = flow(0);
        flow.step(Event::Reach(false), 0);
        flow.step(Event::Said, 0);
        capture(&mut flow, 1_000, false, true);
        assert_eq!(flow.step(Event::Said, 2_000), vec![Action::Say(COUNTDOWN)]);
        let asked = flow.step(Event::Said, 2_000);
        let Some(Action::Capture {
            capture_id,
            angle,
            also,
        }) = asked.first().cloned()
        else {
            panic!("{asked:?}");
        };
        assert_eq!(
            (angle, also.clone()),
            (Angle::Left, vec![Angle::Right, Angle::Down])
        );
        // The right side seen instead: kept as the right, the left again.
        let next = flow.step(Event::SeenInstead(capture_id.clone(), Angle::Right), 2_000);
        assert_eq!(next, vec![Action::Say(LEFT)]);
        assert!(flow.kept().contains(&(Angle::Right, capture_id)));
        // The left not seen, turned the other way: its line and the frame.
        assert_eq!(flow.step(Event::Said, 3_000), vec![Action::Say(COUNTDOWN)]);
        let asked = flow.step(Event::Said, 3_000);
        let Some(Action::Capture {
            capture_id, also, ..
        }) = asked.first().cloned()
        else {
            panic!("{asked:?}");
        };
        assert_eq!(also, vec![Angle::Down]);
        let next = flow.step(
            Event::NotSeenShown(capture_id.clone(), Some("other_way".into())),
            3_000,
        );
        assert_eq!(next, vec![Action::Say(OTHER_WAY_LEFT)]);
        let shown = flow.heartbeat().offered.unwrap();
        assert_eq!(shown.capture_id, capture_id);
        assert_eq!(shown.seen, Some(false));
        assert_eq!(shown.why.as_deref(), Some("not_seen"));
        assert_eq!(shown.hint.as_deref(), Some("other_way"));
        assert_eq!(flow.step(Event::Said, 4_000), vec![Action::Say(LEFT)]);
        assert_eq!(flow.step(Event::Said, 4_000), vec![Action::Say(COUNTDOWN)]);
        let asked = flow.step(Event::Said, 4_000);
        assert_eq!(asked.last(), Some(&Action::Drop(capture_id)));
        assert!(flow.heartbeat().offered.is_none());
        // The eyes' answers read as those events.
        assert_eq!(
            capture_answered(
                "ab",
                Some(&json!({"error": "not_seen", "other": {"angle": "down"}}))
            ),
            Event::SeenInstead("ab".into(), Angle::Down)
        );
        assert_eq!(
            capture_answered(
                "ab",
                Some(&json!({"error": "not_seen", "closest": true, "hint": "turn_more"}))
            ),
            Event::NotSeenShown("ab".into(), Some("turn_more".into()))
        );
        assert_eq!(
            capture_answered("ab", Some(&json!({"error": "not_seen"}))),
            Event::NotSeen("ab".into())
        );
        assert_eq!(
            hint_line(Angle::Down, "turned_while_bowing"),
            Some(STRAIGHT_DOWN)
        );
        assert_eq!(hint_line(Angle::Front, "look_straight"), None);
        assert_eq!(hint_line(Angle::Right, "two_faces"), Some(TWO_FACES));
    }

    /// The owner, 9 Dec: a camera fault stops the photos, said once, told
    /// to the app with its cause, nothing kept; never a silent not seen.
    #[test]
    fn a_camera_fault_stops_the_photos_and_is_told() {
        for (answer, why) in [
            (None, "eyes_unavailable"),
            (Some(json!({"error": "eyes_shut"})), "slide_closed"),
            (Some(json!({"error": "no_frames"})), "no_frames"),
            (Some(json!({"error": "busy"})), "camera"),
            (Some(json!({"error": "not_understood"})), "eyes_unavailable"),
        ] {
            let (mut flow, _) = flow(0);
            flow.step(Event::Said, 0);
            flow.step(Event::Said, 0);
            let asked = flow.step(Event::Said, 0);
            let Some(Action::Capture { capture_id, .. }) = asked.first().cloned() else {
                panic!("{asked:?}");
            };
            let event = capture_answered(&capture_id, answer.as_ref());
            assert_eq!(event, Event::Fault(why.into()));
            assert_eq!(flow.step(event, 0), vec![Action::Fault(why.into())]);
            assert!(flow.over());
            let beat = flow.heartbeat();
            assert_eq!(beat.saved, Some(false));
            assert_eq!(
                beat.fault,
                Some(Fault {
                    angle: Some(Angle::Front),
                    why: why.into()
                })
            );
            assert!(flow.step(Event::Fault("camera".into()), 0).is_empty());
        }
        assert!(LINES.contains(&CAMERA_FAULT) && LINES.contains(&AGAIN));
    }

    /// lamp-0c89, 9 Dec: pending photos no name took were still told as
    /// pending 20 minutes on. Past [`PENDING_FOR`] they are let go and the
    /// heartbeat says so (saved false, no longer pending).
    #[test]
    fn pending_photos_are_let_go_after_ten_minutes() {
        let _turn = PENDING_TESTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut beat = Flow::start(1, 0, Box::new(|| "0000000000000001".into()))
            .0
            .heartbeat();
        beat.pending = Some(true);
        set_heartbeat(beat, false);
        if let Ok(mut pending) = PENDING.lock() {
            *pending = Some((
                std::path::PathBuf::from("/nonexistent/eyes.sock"),
                Vec::new(),
            ));
        }
        let now = std::time::Instant::now();
        if let Ok(mut since) = PENDING_SINCE.lock() {
            *since = Some(now);
        }
        expire_pending();
        assert_eq!(heartbeat_now().and_then(|beat| beat.pending), Some(true));
        if let Ok(mut since) = PENDING_SINCE.lock() {
            *since = now.checked_sub(PENDING_FOR);
        }
        expire_pending();
        let beat = heartbeat_now().unwrap();
        assert_eq!((beat.pending, beat.saved), (Some(false), Some(false)));
        assert!(PENDING.lock().unwrap().is_none());
    }

    #[test]
    fn each_angle_is_cue_then_countdown_with_its_shutter_then_capture() {
        let (mut flow, first) = flow(0);
        assert_eq!(first, vec![Action::Say(INTRO)]);
        assert_eq!(flow.step(Event::Said, 0), vec![Action::Say(FRONT)]);
        assert_eq!(flow.step(Event::Said, 0), vec![Action::Say(COUNTDOWN)]);
        assert_eq!(
            flow.step(Event::Said, 0),
            vec![Action::Capture {
                capture_id: "0000000000000001".into(),
                angle: Angle::Front,
                also: vec![Angle::Left, Angle::Right, Angle::Down],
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
        // Not over while the eyes remember: no `done` for the app yet.
        assert_eq!(flow.heartbeat().done, None);
        assert_eq!(flow.heartbeat().saved, None);
        let Some(Action::Finished(done)) = flow.step(Event::Remembered(true), 9_000).pop() else {
            panic!("not finished");
        };
        assert!(done.values().all(|outcome| *outcome == Outcome::KeptNoApp));
        assert_eq!(flow.heartbeat().done, Some(done));
        assert_eq!(flow.heartbeat().saved, Some(true));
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
        let next = never_seen(&mut flow, 1_000);
        assert_eq!(next, vec![Action::Failed]);
        assert!(flow.over());
        // The app is told the end: the front not seen, nothing kept.
        let beat = flow.heartbeat();
        assert_eq!(
            beat.done,
            Some(BTreeMap::from([(Angle::Front, Outcome::NotSeen)]))
        );
        assert_eq!(beat.saved, Some(false));
        let (mut flow, _) = self::flow(0);
        flow.step(Event::Reach(false), 0);
        flow.step(Event::Said, 0);
        capture(&mut flow, 1_000, false, true);
        let next = never_seen(&mut flow, 2_000);
        assert_eq!(next, vec![Action::Say(RIGHT)]);
        assert_eq!(flow.heartbeat().ended[3].outcome, Outcome::NotSeen);
        capture(&mut flow, 3_000, false, true);
        let (_, next) = capture(&mut flow, 4_000, false, true);
        let Some(Action::Remember(kept)) = next.first() else {
            panic!("{next:?}");
        };
        let angles: Vec<Angle> = kept.iter().map(|(angle, _)| *angle).collect();
        assert_eq!(angles, [Angle::Front, Angle::Right, Angle::Down]);
        assert_eq!(
            flow.step(Event::Remembered(false), 5_000),
            vec![Action::Failed]
        );
        // The eyes refused: over, each angle's outcome, the face not kept.
        assert_eq!(
            flow.heartbeat().done.unwrap()[&Angle::Left],
            Outcome::NotSeen
        );
        assert_eq!(flow.heartbeat().saved, Some(false));
    }

    /// A phase that runs out of time is over for the app too: `done` with
    /// the angles reached so far and the face not kept, never left waiting.
    #[test]
    fn a_phase_given_up_tells_its_end_with_nothing_kept() {
        let (mut flow, _) = flow(0);
        flow.step(Event::Reach(true), 0);
        flow.step(Event::Said, 0);
        let (id, _) = capture(&mut flow, 1_000, false, true);
        assert!(flow.heartbeat().offered.is_some());
        flow.give_up();
        let beat = flow.heartbeat();
        assert!(flow.over());
        assert_eq!(beat.offered, None);
        assert_eq!(beat.done, Some(BTreeMap::new()));
        assert_eq!(beat.saved, Some(false));
        assert!(beat.ended.iter().all(|ended| ended.capture_id != id));
        // Given up after its end: as it was.
        let (mut kept, _) = self::flow(0);
        kept.step(Event::Said, 0);
        never_seen(&mut kept, 1_000);
        kept.give_up();
        assert_eq!(kept.heartbeat().done.unwrap().len(), 1);
    }

    #[test]
    fn the_fixed_lines_are_the_phases_lines_in_six_languages() {
        let english: Vec<&str> = FIXED.iter().map(|(line, _)| *line).collect();
        assert_eq!(english, LINES);
        for (line, said) in FIXED {
            for words in said {
                assert!(!words.is_empty() && words != line, "{line}");
                assert!(!words.contains('"') && !words.contains('{'), "{words}");
                assert!(!words.contains("ランプ"), "{words}");
            }
        }
        // Off (as in every test), the lamp's fixed lines gain nothing.
        assert!(fixed_rows().is_empty());
        assert!(!with_shutter(COUNTDOWN));
    }

    #[test]
    fn the_shutter_is_a_short_click_within_the_speakers_bounds() {
        let click = shutter();
        let ms = click.len() as u64 * 1_000 / u64::from(crate::say::SOUND_RATE);
        assert!((150..=250).contains(&ms), "{ms} ms");
        assert_eq!(click.len() % crate::head_cue::CHUNK, 0);
        let peak = click
            .iter()
            .map(|sample| sample.unsigned_abs())
            .max()
            .unwrap();
        assert!((4_000..=32_767).contains(&peak), "{peak}");
        // Quiet before the slap and after the close: a click, not a tone.
        assert!(click[..200].iter().all(|sample| *sample == 0));
        assert!(
            click[click.len() - 200..]
                .iter()
                .all(|sample| sample.unsigned_abs() < 200)
        );
        assert_eq!(shutter(), click, "the same click every time");
    }

    /// The app's choice and reach reach the phase only from pai-cloud's
    /// own process, and only as a choice or a reach.
    #[test]
    fn only_lamp_cloud_hands_over_what_the_app_said() {
        use crate::say::Caller;
        let _ = app_said();
        let choose = r#"{"choose":{"capture_id":"f3a9c2d4e5b60718","choice":"keep"}}"#;
        assert_eq!(
            app_line(choose, Caller::Other),
            json!({"error": "authority"})
        );
        assert_eq!(
            app_line(choose, Caller::WifiHelper),
            json!({"error": "authority"})
        );
        assert_eq!(
            app_line(r#"{"pick":1}"#, Caller::Cloud),
            json!({"error": "not_understood"})
        );
        assert_eq!(app_line(choose, Caller::Cloud), json!({"ok": true}));
        let reach = r#"{"reach":{"walk_id":7,"reachable":false}}"#;
        assert_eq!(app_line(reach, Caller::Cloud), json!({"ok": true}));
        assert_eq!(
            app_said(),
            vec![
                FaceApp::Choose {
                    capture_id: "f3a9c2d4e5b60718".into(),
                    choice: Choice::Keep
                },
                FaceApp::Reach {
                    walk_id: 7,
                    reachable: false
                }
            ]
        );
        assert!(app_said().is_empty());
    }

    #[test]
    fn the_eyes_asks_are_the_eyes_contract() {
        assert_eq!(
            capture_line("f3a9c2d4e5b60718", Angle::Down, &[]),
            json!({"angle_capture": {"capture_id": "f3a9c2d4e5b60718", "angle": "down"}})
        );
        assert_eq!(
            capture_line(
                "f3a9c2d4e5b60718",
                Angle::Left,
                &[Angle::Right, Angle::Down]
            ),
            json!({"angle_capture": {"capture_id": "f3a9c2d4e5b60718", "angle": "left",
                "also": ["right", "down"]}})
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
                false,
                true
            ),
            json!({"remember_angles": {"name": "Minh", "one_face": true, "known_only": true,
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
            json!({"captured": {"capture_id": "0000000000000009"}}),
        ] {
            assert_eq!(
                capture_answered(id, Some(&other)),
                Event::NotSeen(id.into())
            );
        }
        // The camera's faults are told as such (the owner, 9 Dec).
        assert_eq!(
            capture_answered(id, Some(&json!({"error": "busy"}))),
            Event::Fault("camera".into())
        );
        assert_eq!(
            capture_answered(id, None),
            Event::Fault("eyes_unavailable".into())
        );
    }
}
