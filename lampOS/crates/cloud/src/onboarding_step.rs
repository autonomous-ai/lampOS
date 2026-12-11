//! The app told as each step of the setup walk ends (#5979, the design on
//! the issue): one unasked `data` reply on `fd_channel` per step, kind
//! [`KIND`], data `{"step", "outcome", "at", "walk_id"}`, as
//! `onboarding.done` is pushed. Only the four walk steps
//! (`lamp_msgs::OnboardingPending::steps_ended`), each with the walk's own
//! outcome (`done`, `skipped`, `failed` or `not_available`) and its end in
//! Unix ms; with the voice's `LAMP_ONBOARDING_WALK_V2` on (#8871), also
//! `try_skill` and `make_skill`, and a step left for later as `later`. No
//! names, no words.
//!
//! Read off the voice's `onboarding/pending` heartbeat every
//! [`crate::onboarding_done::EVERY`], only while connected. Each step's end,
//! `(step, at)`, is tried once per walk: kept in [`FILE`] beside the done
//! file, so a restart tries it no more; a new `walk_id` (a redo of the whole
//! walk) starts it over, and a step ended again (a redo of one step) is a
//! new `at`, sent again for the app to replace its mark. Best effort, the
//! lead's rule on #5979: one the client doesn't take is not tried again,
//! nothing waits for the broker's ack, and an end more than [`FOR`] old when
//! first looked at (ended offline) is let go. Behind `onboarding.done`'s
//! switch (`LAMP_APP_ONBOARDING_DONE`), and never holds `onboarding.done` up.
//!
//! With the voice's `LAMP_ONBOARDING_WALK_V2` on (#8871), the step Lamp
//! asks is told too, once, as soon as it is on the heartbeat, with
//! `outcome` `asked` and `at` when it was asked ([`with_asked`]): the voice
//! puts it there when the step's ask starts playing (the owner, 30 Nov:
//! the phone moves as Lamp starts saying it). Under it every event also
//! carries `onboarding_walk_version` and `onboarding_walk_steps`, as
//! `system.info` does, so the app knows the step count from the first one.
use lamp_msgs::OnboardingStepEnded;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Instant;

/// The kind the app follows the walk by.
pub const KIND: &str = "onboarding.step";

/// The file, beside `onboarding_done`'s, of what was sent for which walk.
pub const FILE: &str = "onboarding-step";

/// A step's end first looked at more than this long after it, in ms, is
/// let go.
pub const FOR: u64 = 120_000;

/// The reply's `data`. `walk` is the walk's steps after Wi-Fi as
/// `system.info` carries them (`onboarding_walk_steps`, #8871): when it is
/// not empty, every event carries it and `onboarding_walk_version` too, so
/// the app counts "of N" from the first event. Added fields only: an older
/// app reads the rest as before.
pub fn data(walk_id: u64, ended: &OnboardingStepEnded, walk: &[String]) -> Value {
    let mut data = json!({
        "step": ended.step,
        "outcome": ended.outcome,
        "at": ended.at,
        "walk_id": walk_id,
        // One word for both walks and both halves: a step begun is
        // `started`, its end `done` with its `outcome` (Mobile, 9 Dec).
        "state": if ended.outcome == ASKED { "started" } else { "done" },
    });
    // "How you sound"'s calls counted (#8871 phase 2): added fields, so an
    // older app reads the rest as before.
    if let Some(tries) = ended.tries {
        data["tries_ok"] = json!(tries.ok);
        data["tries_need"] = json!(tries.need);
    }
    // Why a step failed (`how_you_sound`: its last call's refusal, as
    // `not_heard` or `room_level_unknown`): an added field, only on
    // `failed`.
    if let Some(why) = ended.why.as_ref().filter(|_| ended.outcome == "failed") {
        data["why"] = json!(why);
    }
    if !walk.is_empty() {
        data["onboarding_walk_version"] = json!(crate::onboarding_done::WALK_VERSION);
        data["onboarding_walk_steps"] = json!(walk);
    }
    data
}

/// The heartbeat's walk with the step asked (#8871) after its ends, as
/// `outcome` `asked`, for [`Steps::due`].
pub fn with_asked(
    walk: Option<(u64, Vec<OnboardingStepEnded>)>,
    asking: Option<lamp_msgs::OnboardingStepAsked>,
) -> Option<(u64, Vec<OnboardingStepEnded>)> {
    let (walk_id, mut ended) = walk?;
    // A heartbeat can retain the previous ask after that step closed.
    // Never let a first look or reconnect reopen a terminal app page.
    if let Some(asked) = asking.filter(|asked| !ended.iter().any(|end| end.step == asked.step)) {
        ended.push(OnboardingStepEnded {
            step: asked.step,
            outcome: ASKED.into(),
            at: asked.at,
            tries: asked.tries,
            why: None,
        });
    }
    Some((walk_id, ended))
}

/// The outcome a step asked is told with (#8871).
pub const ASKED: &str = "asked";

/// The app's ask for where the walk is now (Mobile, 9 Dec): `{}`.
pub const GET_KIND: &str = "onboarding.get";
/// The walk led from the app (`LAMP_ONBOARDING_APP_LEADS`): `start`, `go`,
/// `finish` and `stop` (Mobile on #9839, 10 Dec), handed to the voice.
pub const APP_KINDS: [&str; 4] = [
    START_KIND,
    "onboarding.go",
    "onboarding.finish",
    "onboarding.stop",
];
pub const START_KIND: &str = "onboarding.start";
/// A redo asked by voice while the app leads, pushed to it.
pub const ASKED_KIND: &str = "onboarding.asked";
/// The switch, in lamp-cloud's unit as in the voice's.
pub const APP_LEADS_ENVIRONMENT: &str = "LAMP_ONBOARDING_APP_LEADS";

/// `onboarding.asked`'s `data`: the walk, what was asked (`all` or a
/// step's id) and when.
pub fn asked_data(walk_id: u64, asked: &lamp_msgs::RedoAsked) -> Value {
    json!({"walk_id": walk_id, "redo": asked.redo, "at": asked.at})
}
/// No walk is on the voice's heartbeat (no voice, or a walk not dated).
pub const NO_WALK: &str = "no setup walk is known now";

/// `onboarding.get`'s answer: the walk's latest step event, as
/// `onboarding.step`'s `data` ([`data`]): the step asked now if any, else
/// the last step ended; and every step ended this walk, in end order, as
/// `ended`. A walk with nothing asked or ended yet has no `step`.
pub fn current(
    walk: Option<(u64, Vec<OnboardingStepEnded>)>,
    asking: Option<lamp_msgs::OnboardingStepAsked>,
    walk_steps: &[String],
    app_walk: Option<&lamp_msgs::AppWalk>,
) -> Result<Value, String> {
    let (walk_id, ended) = walk.ok_or(NO_WALK)?;
    let ends: Vec<Value> = ended
        .iter()
        .map(|end| {
            let mut value =
                json!({"step": end.step, "outcome": end.outcome, "state": "done", "at": end.at});
            if let Some(why) = end.why.as_ref().filter(|_| end.outcome == "failed") {
                value["why"] = json!(why);
            }
            value
        })
        .collect();
    let (_, events) = with_asked(Some((walk_id, ended)), asking).ok_or(NO_WALK)?;
    // The step asked is pushed last by [`with_asked`]; otherwise the
    // latest end.
    let latest = events
        .iter()
        .find(|event| event.outcome == ASKED)
        .or_else(|| events.iter().max_by_key(|event| event.at));
    let mut answer = match latest {
        Some(event) => data(walk_id, event, walk_steps),
        None => json!({ "walk_id": walk_id }),
    };
    answer["ended"] = json!(ends);
    // The walk led from the app: its order and who leads it now.
    if let Some(app) = app_walk {
        answer["order"] = json!(app.order);
        answer["controlled_by"] = json!(app.controlled_by);
        if app.paused {
            answer["paused"] = json!(true);
        }
    }
    Ok(answer)
}

/// What [`FILE`] keeps: the walk, and its steps' ends tried.
#[derive(Default, Serialize, Deserialize)]
struct Sent {
    walk_id: u64,
    steps: Vec<Tried>,
}

/// One step's end tried.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Tried {
    step: String,
    at: u64,
    /// `asked` for a step asked (#8871); empty for an end, and in a file
    /// from before it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    asked: String,
}

impl Tried {
    fn of(ended: &OnboardingStepEnded) -> Self {
        Self {
            step: ended.step.clone(),
            at: ended.at,
            asked: if ended.outcome == ASKED {
                ASKED.into()
            } else {
                String::new()
            },
        }
    }
}

/// What was told of the walk's steps.
pub struct Steps {
    file: PathBuf,
    sent: Sent,
    looked: Option<Instant>,
}

impl Steps {
    /// Kept in `done`'s folder: `done` is `onboarding_done`'s file.
    pub fn new(done: PathBuf) -> Self {
        let file = done.with_file_name(FILE);
        let sent = std::fs::read(&file)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        Self {
            file,
            sent,
            looked: None,
        }
    }

    /// The steps to send now, with their walk's id: ended, not yet tried
    /// for this walk, and at most [`FOR`] old at `now_ms` (Unix ms). `read`
    /// gives the heartbeat's walk, at most every
    /// [`crate::onboarding_done::EVERY`].
    pub fn due(
        &mut self,
        now: Instant,
        now_ms: u64,
        read: impl FnOnce() -> Option<(u64, Vec<OnboardingStepEnded>)>,
    ) -> Option<(u64, Vec<OnboardingStepEnded>)> {
        if self
            .looked
            .is_some_and(|looked| now < looked + crate::onboarding_done::EVERY)
        {
            return None;
        }
        self.looked = Some(now);
        let (walk_id, ended) = read()?;
        if walk_id != self.sent.walk_id {
            self.sent = Sent {
                walk_id,
                steps: Vec::new(),
            };
        }
        let due: Vec<_> = ended
            .into_iter()
            .filter(|ended| {
                !self.sent.steps.contains(&Tried::of(ended))
                    && now_ms <= ended.at.saturating_add(FOR)
            })
            .collect();
        (!due.is_empty()).then_some((walk_id, due))
    }

    /// The connection went: looked at again on the next one, with
    /// `onboarding_done`'s look.
    pub fn lost(&mut self) {
        self.looked = None;
    }

    /// `ended`, of the walk `due` gave, was tried: `handed` to the client
    /// or not, never tried again. Kept in [`FILE`]. The journal's line.
    pub fn tried(&mut self, ended: &OnboardingStepEnded, handed: bool) -> String {
        self.sent.steps.push(Tried::of(ended));
        let walk = self.sent.walk_id;
        let step = &ended.step;
        let what = if handed {
            "handed to the client"
        } else {
            "not handed to the client, not tried again"
        };
        let text = serde_json::to_vec(&self.sent).unwrap_or_default();
        match std::fs::write(&self.file, text) {
            Ok(()) => format!("{KIND}: {step} {what}, walk {walk}"),
            Err(error) => format!(
                "{KIND}: {step} {what}, walk {walk}, not kept ({}): tried again after a restart",
                error.kind()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::onboarding_done::EVERY;

    /// #8871: the step asked is told once, beside the ends, before any
    /// end of it; without it the ends are as before.
    #[test]
    fn the_step_asked_is_told_once_as_asked() {
        let dir =
            std::env::temp_dir().join(format!("onboarding-step-asked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut steps = Steps::new(dir.join("onboarding-done"));
        let asked = lamp_msgs::OnboardingStepAsked {
            step: "where_you_sit".into(),
            at: WALK + 10,
            tries: None,
        };
        let now = Instant::now();
        let walk = || with_asked(Some((WALK, Vec::new())), Some(asked.clone()));
        let (walk_id, due) = steps.due(now, WALK + 20, walk).unwrap();
        assert_eq!(walk_id, WALK);
        assert_eq!(due, [ended("where_you_sit", ASKED, WALK + 10)]);
        assert_eq!(
            data(WALK, &due[0], &[]),
            json!({"step": "where_you_sit", "outcome": "asked", "state": "started", "at": WALK + 10, "walk_id": WALK})
        );
        steps.tried(&due[0], true);
        assert_eq!(steps.due(now + EVERY, WALK + 30, walk), None);
        // Its end at the same moment is still its own event.
        let both = || {
            with_asked(
                Some((WALK, vec![ended("where_you_sit", "done", WALK + 10)])),
                Some(asked.clone()),
            )
        };
        let (_, due) = steps.due(now + EVERY * 2, WALK + 40, both).unwrap();
        assert_eq!(due, [ended("where_you_sit", "done", WALK + 10)]);
        assert_eq!(
            with_asked(Some((WALK, Vec::new())), None),
            Some((WALK, Vec::new()))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #8871 phase 2: "how you sound" asked carries its calls counted, and
    /// each accepted call (a new `at`) is told again.
    #[test]
    fn how_you_sound_asked_tells_its_calls_counted() {
        let dir =
            std::env::temp_dir().join(format!("onboarding-step-tries-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut steps = Steps::new(dir.join("onboarding-done"));
        let asked = |ok: u8, at: u64| lamp_msgs::OnboardingStepAsked {
            step: "how_you_sound".into(),
            at,
            tries: Some(lamp_msgs::OnboardingTries { ok, need: 3 }),
        };
        let now = Instant::now();
        let (_, due) = steps
            .due(now, WALK + 20, || {
                with_asked(Some((WALK, Vec::new())), Some(asked(0, WALK + 10)))
            })
            .unwrap();
        assert_eq!(
            data(WALK, &due[0], &[]),
            json!({"step": "how_you_sound", "outcome": "asked", "state": "started", "at": WALK + 10, "walk_id": WALK,
                "tries_ok": 0, "tries_need": 3})
        );
        steps.tried(&due[0], true);
        let (_, due) = steps
            .due(now + EVERY, WALK + 40, || {
                with_asked(Some((WALK, Vec::new())), Some(asked(1, WALK + 30)))
            })
            .unwrap();
        assert_eq!(data(WALK, &due[0], &[])["tries_ok"], 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Walk v1 (Mobile, 9 Dec): each step asked as the lamp begins it, then
    /// its end; a redo of one step asks it again with a new `at`; a redo
    /// of the whole walk asks its first step with the new walk's id.
    #[test]
    fn walk_v1_tells_each_step_asked_then_ended_and_redone() {
        let dir = tempfile::tempdir().unwrap();
        let mut steps = Steps::new(dir.path().join(crate::onboarding_done::FILE));
        let asked = |step: &str, at: u64| lamp_msgs::OnboardingStepAsked {
            step: step.into(),
            at,
            tries: None,
        };
        let t = Instant::now();
        let mut look = |n: u32, now: u64, ended: Vec<OnboardingStepEnded>, asking| {
            let due = steps.due(t + EVERY * n, now, || {
                with_asked(Some((WALK, ended.clone())), asking)
            });
            let due = due.map(|(_, due)| due).unwrap_or_default();
            for event in &due {
                steps.tried(event, true);
            }
            due.into_iter()
                .map(|event| data(WALK, &event, &[]))
                .collect::<Vec<_>>()
        };
        let sit = ended("where_you_sit", "done", WALK + 20);
        assert_eq!(
            look(
                0,
                WALK + 11,
                vec![],
                Some(asked("where_you_sit", WALK + 10))
            ),
            [
                json!({"step": "where_you_sit", "outcome": "asked", "state": "started", "at": WALK + 10, "walk_id": WALK})
            ]
        );
        // Its end: the end alone; the next step not yet begun, nothing of it.
        assert_eq!(
            look(1, WALK + 21, vec![sit.clone()], None),
            [
                json!({"step": "where_you_sit", "outcome": "done", "state": "done", "at": WALK + 20, "walk_id": WALK})
            ]
        );
        assert_eq!(
            look(
                2,
                WALK + 31,
                vec![sit.clone()],
                Some(asked("who_you_are", WALK + 30))
            ),
            [
                json!({"step": "who_you_are", "outcome": "asked", "state": "started", "at": WALK + 30, "walk_id": WALK})
            ]
        );
        let who = ended("who_you_are", "done", WALK + 40);
        assert_eq!(
            look(3, WALK + 41, vec![sit.clone(), who.clone()], None).len(),
            1
        );
        // A redo of "who you are": its end gone from the heartbeat, asked
        // again with a new `at`.
        assert_eq!(
            look(
                4,
                WALK + 51,
                vec![sit.clone()],
                Some(asked("who_you_are", WALK + 50))
            ),
            [
                json!({"step": "who_you_are", "outcome": "asked", "state": "started", "at": WALK + 50, "walk_id": WALK})
            ]
        );
        // A redo of the whole walk: a new id, its first step asked.
        let (walk_id, due) = steps
            .due(t + EVERY * 5, WALK + 61, || {
                with_asked(
                    Some((WALK + 60, Vec::new())),
                    Some(asked("where_you_sit", WALK + 60)),
                )
            })
            .unwrap();
        assert_eq!(
            data(walk_id, &due[0], &[]),
            json!({"step": "where_you_sit", "outcome": "asked", "state": "started", "at": WALK + 60, "walk_id": WALK + 60})
        );
    }

    /// `onboarding.get`: the step asked now, else the last ended, with
    /// every end; nothing known is an error.
    #[test]
    fn get_tells_where_the_walk_is_now() {
        assert_eq!(current(None, None, &[], None), Err(NO_WALK.into()));
        assert_eq!(
            current(Some((WALK, vec![])), None, &[], None).unwrap(),
            json!({"walk_id": WALK, "ended": []})
        );
        let sit = ended("where_you_sit", "done", WALK + 20);
        let asked = lamp_msgs::OnboardingStepAsked {
            step: "who_you_are".into(),
            at: WALK + 30,
            tries: None,
        };
        assert_eq!(
            current(Some((WALK, vec![sit.clone()])), Some(asked), &[], None).unwrap(),
            json!({"walk_id": WALK, "step": "who_you_are", "outcome": "asked", "state": "started", "at": WALK + 30,
                "ended": [{"step": "where_you_sit", "outcome": "done", "state": "done", "at": WALK + 20}]})
        );
        assert_eq!(
            current(Some((WALK, vec![sit])), None, &[], None).unwrap(),
            json!({"walk_id": WALK, "step": "where_you_sit", "outcome": "done", "state": "done", "at": WALK + 20,
                "ended": [{"step": "where_you_sit", "outcome": "done", "state": "done", "at": WALK + 20}]})
        );
    }

    const WALK: u64 = 1_762_675_100_000;

    fn ended(step: &str, outcome: &str, at: u64) -> OnboardingStepEnded {
        OnboardingStepEnded {
            step: step.into(),
            outcome: outcome.into(),
            at,
            tries: None,
            why: None,
        }
    }

    fn steps(due: Option<(u64, Vec<OnboardingStepEnded>)>) -> Vec<String> {
        due.map(|(_, ended)| ended.into_iter().map(|ended| ended.step).collect())
            .unwrap_or_default()
    }

    /// Each step's end is due once per walk, handed or not, through a
    /// restart; one ended again (a redo of one step) is due again; a new
    /// walk's are due again; one first looked at past [`FOR`] is let go.
    #[test]
    fn each_steps_end_is_tried_once_a_walk() {
        let dir = tempfile::tempdir().unwrap();
        let done = dir.path().join(crate::onboarding_done::FILE);
        let mut told = Steps::new(done.clone());
        let t = Instant::now();
        let sit = ended("where_you_sit", "done", WALK + 10_000);
        let who = ended("who_you_are", "skipped", WALK + 40_000);
        let at = WALK + 41_000;
        assert_eq!(told.due(t, at, || None), None);
        let both = || Some((WALK, vec![sit.clone(), who.clone()]));
        let due = told.due(t + EVERY, at, both);
        assert_eq!(due.as_ref().map(|due| due.0), Some(WALK));
        assert_eq!(steps(due), ["where_you_sit", "who_you_are"]);
        // Looked at no more often than every second.
        assert_eq!(told.due(t + EVERY, at, both), None);
        // "Where you sit" handed; "who you are" not (a full client queue):
        // neither is tried again.
        assert!(told.tried(&sit, true).contains("handed to the client"));
        assert!(told.tried(&who, false).contains("not tried again"));
        assert_eq!(told.due(t + 2 * EVERY, at, both), None);
        // A restart reads what was tried; "touch" is new, told; one ended
        // past two minutes before it is first looked at is let go.
        let mut again = Steps::new(done.clone());
        let touch = ended("touch", "not_available", WALK + 50_000);
        let sound = ended("how_you_sound", "failed", WALK + 50_000 - FOR - 1);
        let four = || {
            Some((
                WALK,
                vec![sit.clone(), who.clone(), touch.clone(), sound.clone()],
            ))
        };
        assert_eq!(steps(again.due(t, WALK + 50_000, four)), ["touch"]);
        again.tried(&touch, true);
        // "Who you are" redone in the same walk: a new end, told again.
        let who_again = ended("who_you_are", "done", WALK + 90_000);
        let redone = || Some((WALK, vec![sit.clone(), who_again.clone()]));
        assert_eq!(
            steps(again.due(t + EVERY, WALK + 91_000, redone)),
            ["who_you_are"]
        );
        // A redo of the whole walk: a new id, its steps told again.
        let redo = WALK + 600_000;
        let sit_again = ended("where_you_sit", "failed", redo + 5_000);
        let mut fresh = Steps::new(done);
        assert_eq!(
            fresh.due(t, redo + 6_000, || Some((redo, vec![sit_again.clone()]))),
            Some((redo, vec![sit_again.clone()]))
        );
        fresh.tried(&sit_again, true);
        let kept: Sent =
            serde_json::from_slice(&std::fs::read(dir.path().join(FILE)).unwrap()).unwrap();
        assert_eq!(kept.walk_id, redo);
        assert_eq!(
            kept.steps,
            [Tried {
                step: "where_you_sit".into(),
                at: redo + 5_000,
                asked: String::new(),
            }]
        );
    }

    /// The reply's data is the step, its outcome, when and the walk: no
    /// other key, so no name or words can ride along.
    #[test]
    fn the_data_holds_nothing_personal() {
        let value = data(WALK, &ended("who_you_are", "done", WALK + 1), &[]);
        let mut keys: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["at", "outcome", "state", "step", "walk_id"]);
        assert_eq!(
            value,
            json!({"step": "who_you_are", "outcome": "done", "state": "done", "at": WALK + 1, "walk_id": WALK})
        );
    }

    /// A failed step says why, one short word (`how_you_sound`'s last
    /// call's refusal); any other outcome never carries it.
    #[test]
    fn a_failed_step_says_why_and_only_a_failed_one() {
        let mut event = ended("how_you_sound", "failed", WALK + 1);
        event.why = Some("room_level_unknown".into());
        assert_eq!(
            data(WALK, &event, &[]),
            json!({"step": "how_you_sound", "outcome": "failed", "state": "done", "at": WALK + 1,
                "walk_id": WALK, "why": "room_level_unknown"})
        );
        let answer = current(Some((WALK, vec![event.clone()])), None, &[], None).unwrap();
        assert_eq!(answer["why"], "room_level_unknown");
        assert_eq!(answer["ended"][0]["why"], "room_level_unknown");
        event.outcome = "done".into();
        assert!(data(WALK, &event, &[]).get("why").is_none());
        event.outcome = "failed".into();
        event.why = None;
        assert!(data(WALK, &event, &[]).get("why").is_none());
    }

    #[test]
    fn under_the_walk_v2_every_event_carries_the_walk() {
        let walk: Vec<String> = ["where_you_sit", "who_you_are", "how_you_sound"]
            .map(String::from)
            .to_vec();
        let value = data(WALK, &ended("where_you_sit", ASKED, WALK + 1), &walk);
        assert_eq!(
            value,
            json!({"step": "where_you_sit", "outcome": "asked", "state": "started", "at": WALK + 1, "walk_id": WALK,
                "onboarding_walk_version": crate::onboarding_done::WALK_VERSION,
                "onboarding_walk_steps": walk})
        );
    }

    /// The switch-off shape remains byte-for-byte the old serialization,
    /// including call progress, for asked and every terminal outcome.
    #[test]
    fn walk_switch_off_preserves_every_step_payload() {
        let walk = ["who_you_are", "how_you_sound", "make_skill"].map(String::from);
        for outcome in [ASKED, "done", "later", "skipped", "failed", "not_available"] {
            for tries in [None, Some(lamp_msgs::OnboardingTries { ok: 1, need: 1 })] {
                let mut event = ended("how_you_sound", outcome, WALK + 1);
                event.tries = tries;
                // The old shape and `state` (Mobile, 9 Dec, additive):
                // `started` for a step asked, `done` for any end.
                let state = if outcome == ASKED { "started" } else { "done" };
                let mut old = json!({"step": "how_you_sound", "outcome": outcome,
                    "state": state, "at": WALK + 1, "walk_id": WALK});
                if tries.is_some() {
                    old["tries_ok"] = json!(1);
                    old["tries_need"] = json!(1);
                }
                assert_eq!(
                    serde_json::to_vec(&data(WALK, &event, &[])).unwrap(),
                    serde_json::to_vec(&old).unwrap()
                );
                // The walk adds exactly its public contract to each event;
                // it does not add names, words, or face/identity evidence.
                old["onboarding_walk_version"] = json!(2);
                old["onboarding_walk_steps"] = json!(walk);
                assert_eq!(data(WALK, &event, &walk), old);
            }
        }
    }

    /// A quick close before Cloud's first look, or a reconnect before the
    /// next ask, must not reopen the app's page with a cached asked event.
    #[test]
    fn a_closed_step_never_reopens_on_first_look_or_reconnect() {
        for outcome in ["done", "later", "skipped", "failed", "not_available"] {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join(crate::onboarding_done::FILE);
            let mut steps = Steps::new(file.clone());
            let now = Instant::now();
            let closed = ended("where_you_sit", outcome, WALK + 20);
            let read = || {
                with_asked(
                    Some((WALK, vec![closed.clone()])),
                    Some(lamp_msgs::OnboardingStepAsked {
                        step: "where_you_sit".into(),
                        at: WALK + 10,
                        tries: None,
                    }),
                )
            };
            // Playback happened, then the step closed before the first
            // heartbeat look: only the terminal event can be sent.
            let (walk_id, due) = steps.due(now, WALK + 30, read).unwrap();
            assert_eq!(walk_id, WALK);
            assert_eq!(due, vec![closed.clone()], "{outcome}");
            steps.tried(&closed, true);
            // Neither reconnect nor process restart can resurrect the ask
            // while the same cached heartbeat is still the newest one.
            steps.lost();
            assert_eq!(steps.due(now, WALK + 40, read), None, "{outcome}");
            let mut restarted = Steps::new(file);
            assert_eq!(restarted.due(now, WALK + 50, read), None, "{outcome}");
        }
    }

    #[test]
    fn a_closed_step_does_not_hide_the_next_steps_ask() {
        let dir = tempfile::tempdir().unwrap();
        let mut steps = Steps::new(dir.path().join(crate::onboarding_done::FILE));
        let closed = ended("where_you_sit", "done", WALK + 20);
        let (_, due) = steps
            .due(Instant::now(), WALK + 40, || {
                with_asked(
                    Some((WALK, vec![closed.clone()])),
                    Some(lamp_msgs::OnboardingStepAsked {
                        step: "who_you_are".into(),
                        at: WALK + 30,
                        tries: None,
                    }),
                )
            })
            .unwrap();
        assert_eq!(due, vec![closed, ended("who_you_are", ASKED, WALK + 30)]);
    }
}
