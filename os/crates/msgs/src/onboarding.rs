//! Nonpersonal invitation identity for the core onboarding skill (#841).
use crate::Invalid;
use pai_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnboardingStep {
    Privacy,
    /// One prompt to call the lamp by name from the person's usual seat
    /// (#1803). Only the prompt's identity travels here, never a measurement.
    HowYouSound,
    /// One invitation to move the lamp's head gently by hand (#1800). Only
    /// its identity travels here, never what the body felt.
    GivingWay,
    /// A step a newer voice names (one release forward, the reviewer on
    /// #1964): the core skill still hands its token to the say service,
    /// which alone decides whether it is current. Never sent.
    #[serde(other)]
    Unknown,
}

/// The runner owns these identities. A new invitation token is required after
/// a restart or redo; the say service must match its exact current pending token.
/// No sensor evidence, person data or guessed switch location travels here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingInvitation {
    pub invitation: u64,
    pub generation: u64,
    pub attempt: u64,
    pub step: OnboardingStep,
    pub ready: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingPending {
    pub invitations: Vec<OnboardingInvitation>,
    /// The setup walk is under way (#4367): from its start to its last
    /// step's outcome, the gaps between steps and a redo included, whether
    /// or not an invitation is pending. Skills that keep out of setup gate
    /// on it, since `invitations` is empty through the steps the model
    /// leads by talk. Absent from an older voice: false.
    #[serde(default)]
    pub walk: bool,
    /// When the setup walk's done line finished playing, in Unix ms, as committed
    /// in its progress file: kept through a redo, gone after a factory reset,
    /// and absent for a walk set up before it was dated or not yet ended.
    /// pai-cloud tells the app once from it (`onboarding.done`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_at_unix_ms: Option<u64>,
    /// This walk's id (#5979): when it began, in Unix ms, as committed in
    /// its progress file. A redo of the whole walk makes a new one; a redo
    /// of one step keeps it. Absent from an older voice, and for a walk
    /// begun before it was dated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walk_id: Option<u64>,
    /// The walk's steps that ended this walk, of `where_you_sit`,
    /// `who_you_are`, `touch` and `how_you_sound` only (and `try_skill` and
    /// `make_skill` with `walk_steps`), in the order they ended. pai-cloud tells the app each once (`onboarding.step`).
    /// Empty from an older voice.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps_ended: Vec<OnboardingStepEnded>,
    /// The walk Lamp leads by voice (#8871, `PAI_ONBOARDING_WALK_V2` on in
    /// the voice): its steps after Wi-Fi, in order, the ones this lamp
    /// offers. With it, `steps_ended` holds them all and a step left for
    /// later says `later`. Empty with the switch off, and from an older voice.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub walk_steps: Vec<String>,
    /// The walk step Lamp is asking now, or about to ask, and when it was
    /// first asked in Unix ms (#8871, with `walk_steps` only): pai-cloud
    /// tells the app once as `onboarding.step` with `outcome` `asked`, so
    /// the phone moves on before Lamp's first line. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asking: Option<OnboardingStepAsked>,
    /// The four-angle face photos of this walk (`PAI_FACE_ANGLES` on in
    /// the voice): the capture awaiting the app's choice, each capture's
    /// end and the four outcomes once done. pai-cloud pushes them to the
    /// app. Absent otherwise and from an older voice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face_capture: Option<crate::face_angles::FaceCapture>,
    /// The walk led from the app (`PAI_ONBOARDING_APP_LEADS` on in the
    /// voice, [`AppWalk`]): its order, who leads it now, the step running
    /// and a voice redo asked of the app. Absent otherwise and from an older
    /// voice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_walk: Option<AppWalk>,
    /// The owner's name said back, offered to the app to confirm on the
    /// phone (`PAI_FACE_ANGLES` and `PAI_ONBOARDING_APP_LEADS` on in the
    /// voice, walk v1, [`NameOffered`]): each offer and how it settled, at
    /// most [`MOST_NAME_TOLD`], oldest first. pai-cloud pushes each as
    /// `onboarding.name`. No name: only ids, states and times. Empty
    /// otherwise and from an older voice.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub name_offers: Vec<NameOffered>,
}

/// The walk step asked (#8871): its name and when, in Unix ms; for "how
/// you sound", when its last accepted call was and the calls counted, so
/// the app shows how many are left.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingStepAsked {
    pub step: String,
    pub at: u64,
    /// The step's tries (#8871 phase 2): accepted so far, and needed.
    /// Absent for every other step, and from an older voice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tries: Option<OnboardingTries>,
}

/// A step's tries counted (#8871 phase 2): `ok` of `need` accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingTries {
    pub ok: u8,
    pub need: u8,
}

/// One walk step's end (#5979): its name, its outcome as the walk keeps it
/// (`done`, `skipped`, `failed` or `not_available`) and when, in Unix ms.
/// No names, no words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingStepEnded {
    pub step: String,
    pub outcome: String,
    pub at: u64,
    /// An `asked` step's tries ([`OnboardingStepAsked::tries`]): pai-cloud
    /// only, never on the heartbeat's ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tries: Option<OnboardingTries>,
    /// Why a `failed` step failed, one short snake_case word (for "how you
    /// sound", its last call's refusal: `not_heard`, `room_level_unknown`,
    /// …). Absent otherwise, and from an older voice; an older app reads
    /// past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

impl OnboardingPending {
    pub const TOPIC: &'static str = "onboarding/pending";
    pub const TYPE: &'static str = "pai_msgs/OnboardingPending";
    pub const VERSION: u32 = 1;

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Duration::from_millis(500))
            .lasting(Duration::from_millis(1500))
    }

    pub fn check(&self) -> Result<(), Invalid> {
        if self.invitations.len() > 1 {
            return Err(Invalid(
                "onboarding has at most one pending invitation".into(),
            ));
        }
        if self
            .invitations
            .iter()
            .any(|item| item.invitation == 0 || item.generation == 0 || item.attempt == 0)
        {
            return Err(Invalid(
                "onboarding identity components must be nonzero".into(),
            ));
        }
        Ok(())
    }
}

/// The setup walk's steps, by the names its file keeps each outcome under
/// (`steps` in `/var/lib/pai/voice/onboarding/progress.json`): the
/// voice's `Step::IDS`, and how lamp-update tells a walk under way (#3689).
/// The same nine since the 7071 image; not walk order.
pub const ONBOARDING_STEPS: [&str; 9] = [
    "where_you_sit",
    "who_you_are",
    "how_you_sound",
    "touch",
    "privacy",
    "giving_way",
    "room_sounds",
    "face_expressions",
    "preferences",
];

/// The first update after a setup (#6284, `PAI_FIRST_UPDATE`): setup writes
/// this file with its marker, as `{"at_unix_ms": <ms>}`; lamp-update starts a
/// round at once while it is there and removes it when that round ends; the
/// voice holds the walk's beginning while it is there.
pub const FIRST_UPDATE_FILE: &str = "/var/lib/pai-setup/first-update";

/// How long a first update may hold the walk, from the file's `at_unix_ms`
/// (the product's call on #6284: 10 minutes, raised to 20 on 11 Nov after
/// lamp-e82d fetched at 0.17 MB/s on the office's network). Past it the file
/// counts as gone for every reader, whoever failed to remove it.
pub const FIRST_UPDATE_WITHIN_MS: u64 = 1_200_000;

/// The file's body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirstUpdate {
    pub at_unix_ms: u64,
    /// The boot's own clock when it was written. A new lamp joins Wi-Fi on
    /// its last saved wall clock, often hours behind, and timesyncd sets it
    /// a minute later; within the same boot the bound is measured on this
    /// clock instead, so that jump neither ends the 20 minutes at once nor
    /// stretches them. Absent from a file written without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot: Option<BootClock>,
}

/// One boot's id and its time since boot, suspend included, in ms
/// (`/proc/sys/kernel/random/boot_id` and `/proc/uptime`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootClock {
    pub id: String,
    pub ms: u64,
}

impl BootClock {
    /// This boot's clock now; `None` off Linux or if either can't be read.
    pub fn now() -> Option<Self> {
        let id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
        let uptime = std::fs::read_to_string("/proc/uptime").ok()?;
        let seconds: f64 = uptime.split_whitespace().next()?.parse().ok()?;
        let id = id.trim();
        (!id.is_empty() && seconds.is_finite() && seconds >= 0.0).then(|| Self {
            id: id.to_owned(),
            ms: (seconds * 1000.0) as u64,
        })
    }
}

impl FirstUpdate {
    /// Whether a first update is still owed at `now_unix_ms` and this
    /// boot's clock now: see [`FirstUpdate::owed_at`].
    pub fn owed(&self, now_unix_ms: u64) -> bool {
        self.owed_at(now_unix_ms, BootClock::now().as_ref())
    }

    /// Whether a first update is still owed. Within the boot that wrote it,
    /// by the boot's clock: under the bound since it was written. Otherwise
    /// by the wall clock: within the bound, and not from the future by more
    /// than a minute (a clock set after setup counts it as owed only within
    /// the bound from now).
    pub fn owed_at(&self, now_unix_ms: u64, boot: Option<&BootClock>) -> bool {
        if let (Some(then), Some(now)) = (&self.boot, boot)
            && then.id == now.id
        {
            return now.ms >= then.ms && now.ms - then.ms < FIRST_UPDATE_WITHIN_MS;
        }
        now_unix_ms.saturating_add(60_000) >= self.at_unix_ms
            && now_unix_ms.saturating_sub(self.at_unix_ms) < FIRST_UPDATE_WITHIN_MS
    }

    /// The file at `path`, if it is there and reads as one.
    pub fn read(path: &std::path::Path) -> Option<Self> {
        let bytes = std::fs::read(path).ok()?;
        if bytes.len() > 256 {
            return None;
        }
        serde_json::from_slice(&bytes).ok()
    }
}

pub fn onboarding_topics() -> Vec<(&'static str, Declaration)> {
    vec![(OnboardingPending::TOPIC, OnboardingPending::declaration())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_nonzero_privacy_invitation_is_valid() {
        let mut pending = OnboardingPending::default();
        assert!(pending.check().is_ok());
        let invitation = OnboardingInvitation {
            invitation: 81,
            generation: 2,
            attempt: 3,
            step: OnboardingStep::Privacy,
            ready: true,
        };
        pending.invitations.push(invitation.clone());
        assert!(pending.check().is_ok());
        let text = serde_json::to_string(&pending).unwrap();
        assert_eq!(
            serde_json::from_str::<OnboardingPending>(&text).unwrap(),
            pending
        );
        for field in ["invitation", "generation", "attempt"] {
            let mut value = serde_json::to_value(&pending).unwrap();
            value["invitations"][0][field] = 0.into();
            assert!(
                serde_json::from_value::<OnboardingPending>(value)
                    .unwrap()
                    .check()
                    .is_err()
            );
        }
        pending.invitations.push(invitation);
        assert!(pending.check().is_err());
        let newer: OnboardingPending =
            serde_json::from_str(&text.replace("privacy", "a_newer_step")).unwrap();
        assert_eq!(newer.invitations[0].step, OnboardingStep::Unknown);
        let giving: OnboardingPending =
            serde_json::from_str(&text.replace("privacy", "giving_way")).unwrap();
        assert_eq!(giving.invitations[0].step, OnboardingStep::GivingWay);
        assert!(newer.check().is_ok());
        let near: OnboardingPending =
            serde_json::from_str(&text.replace("privacy", "how_you_sound")).unwrap();
        assert_eq!(near.invitations[0].step, OnboardingStep::HowYouSound);
        assert!(near.check().is_ok());
        let giving: OnboardingPending =
            serde_json::from_str(&text.replace("privacy", "giving_way")).unwrap();
        assert_eq!(giving.invitations[0].step, OnboardingStep::GivingWay);
    }

    /// The walk's end date round-trips, is left out while unknown, and an
    /// older voice's heartbeat without it reads as unknown.
    #[test]
    fn done_date_round_trips_and_is_absent_from_older_json() {
        let pending = OnboardingPending {
            done_at_unix_ms: Some(1_762_675_200_000),
            ..OnboardingPending::default()
        };
        let text = serde_json::to_string(&pending).unwrap();
        assert!(text.contains("\"done_at_unix_ms\":1762675200000"));
        assert_eq!(
            serde_json::from_str::<OnboardingPending>(&text).unwrap(),
            pending
        );
        let unknown = serde_json::to_string(&OnboardingPending::default()).unwrap();
        assert!(!unknown.contains("done_at_unix_ms"));
        let old: OnboardingPending =
            serde_json::from_str(r#"{"invitations":[],"walk":true}"#).unwrap();
        assert_eq!(old.done_at_unix_ms, None);
    }

    /// A clock synced after the file was written, hours forward, does not
    /// end the first update within the boot that wrote it; the boot's own
    /// clock bounds it. Another boot, or no boot clock, falls back to the
    /// wall clock.
    #[test]
    fn a_first_update_is_bounded_by_its_boots_clock_through_a_clock_sync() {
        let stale = 1_794_000_000_000;
        let synced = stale + 6 * 3_600_000;
        let boot = |id: &str, ms: u64| BootClock { id: id.into(), ms };
        let file = FirstUpdate {
            at_unix_ms: stale,
            boot: Some(boot("a", 40_000)),
        };
        let text = serde_json::to_string(&file).unwrap();
        assert_eq!(serde_json::from_str::<FirstUpdate>(&text).unwrap(), file);
        assert!(file.owed_at(synced, Some(&boot("a", 100_000))));
        assert!(file.owed_at(synced, Some(&boot("a", 40_000 + 1_199_999))));
        assert!(!file.owed_at(stale, Some(&boot("a", 40_000 + 1_200_000))));
        assert!(!file.owed_at(synced, Some(&boot("a", 39_000))));
        assert!(!file.owed_at(synced, Some(&boot("b", 100_000))));
        assert!(!file.owed_at(synced, None));
        assert!(file.owed_at(stale + 1_000, None));
        let old: FirstUpdate = serde_json::from_str(r#"{"at_unix_ms":5}"#).unwrap();
        assert_eq!(old.boot, None);
        assert!(!serde_json::to_string(&old).unwrap().contains("boot"));
    }

    /// The walk's id and its ended steps round-trip, are left out while
    /// there are none, and an older voice's heartbeat reads as neither.
    #[test]
    fn walk_id_and_ended_steps_round_trip_and_are_absent_from_older_json() {
        let pending = OnboardingPending {
            walk_id: Some(1_762_675_100_000),
            steps_ended: vec![OnboardingStepEnded {
                step: "where_you_sit".into(),
                outcome: "done".into(),
                at: 1_762_675_160_000,
                tries: None,
                why: None,
            }],
            ..OnboardingPending::default()
        };
        let text = serde_json::to_string(&pending).unwrap();
        assert!(text.contains(r#""walk_id":1762675100000"#), "{text}");
        assert!(
            text.contains(
                r#""steps_ended":[{"step":"where_you_sit","outcome":"done","at":1762675160000}]"#
            ),
            "{text}"
        );
        assert_eq!(
            serde_json::from_str::<OnboardingPending>(&text).unwrap(),
            pending
        );
        let none = serde_json::to_string(&OnboardingPending::default()).unwrap();
        assert!(!none.contains("walk_id") && !none.contains("steps_ended"));
        let old: OnboardingPending =
            serde_json::from_str(r#"{"invitations":[],"walk":true}"#).unwrap();
        assert_eq!((old.walk_id, old.steps_ended.len()), (None, 0));
    }

    /// #8871: the walk's steps are a field added, nothing else changed. A
    /// heartbeat with the switch off is byte for byte the one before, and an
    /// older reader's shape (no `walk_steps`) reads a new one.
    #[test]
    fn walk_steps_only_add_a_field_and_the_old_shape_is_unchanged() {
        let old = OnboardingPending {
            invitations: Vec::new(),
            walk: true,
            done_at_unix_ms: Some(7),
            walk_id: Some(5),
            steps_ended: vec![OnboardingStepEnded {
                step: "touch".into(),
                outcome: "done".into(),
                at: 6,
                tries: None,
                why: None,
            }],
            walk_steps: Vec::new(),
            asking: None,
            face_capture: None,
            app_walk: None,
            name_offers: Vec::new(),
        };
        assert_eq!(
            serde_json::to_string(&old).unwrap(),
            r#"{"invitations":[],"walk":true,"done_at_unix_ms":7,"walk_id":5,"steps_ended":[{"step":"touch","outcome":"done","at":6}]}"#
        );
        let new = OnboardingPending {
            walk_steps: vec!["where_you_sit".into(), "make_skill".into()],
            asking: Some(OnboardingStepAsked {
                step: "where_you_sit".into(),
                at: 8,
                tries: None,
            }),
            ..old.clone()
        };
        let text = serde_json::to_string(&new).unwrap();
        assert!(
            text.ends_with(
                r#","walk_steps":["where_you_sit","make_skill"],"asking":{"step":"where_you_sit","at":8}}"#
            ),
            "{text}"
        );
        // Phase 2's tries (#8871): added only when counted; an older
        // voice's asked step reads with none.
        let counted = OnboardingStepAsked {
            step: "how_you_sound".into(),
            at: 9,
            tries: Some(OnboardingTries { ok: 1, need: 3 }),
        };
        assert_eq!(
            serde_json::to_string(&counted).unwrap(),
            r#"{"step":"how_you_sound","at":9,"tries":{"ok":1,"need":3}}"#
        );
        let older: OnboardingStepAsked =
            serde_json::from_str(r#"{"step":"where_you_sit","at":8}"#).unwrap();
        assert_eq!(older.tries, None);
        // An older reader: every field it knows, the new one passed over.
        #[derive(Deserialize)]
        struct Older {
            invitations: Vec<OnboardingInvitation>,
            walk: bool,
            done_at_unix_ms: Option<u64>,
            walk_id: Option<u64>,
            steps_ended: Vec<OnboardingStepEnded>,
        }
        let older: Older = serde_json::from_str(&text).unwrap();
        assert_eq!(
            (
                older.invitations.len(),
                older.walk,
                older.done_at_unix_ms,
                older.walk_id,
                older.steps_ended
            ),
            (0, true, Some(7), Some(5), old.steps_ended.clone())
        );
        assert_eq!(
            serde_json::from_str::<OnboardingPending>(&text).unwrap(),
            new
        );
    }
}

/// The setup walk led from the app (`PAI_ONBOARDING_APP_LEADS`): the phone
/// says which step runs, the lamp runs it and waits. pai-cloud answers
/// `onboarding.get` from it and pushes `onboarding.asked`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppWalk {
    /// The walk's steps in their order, the ones an app may run.
    pub order: Vec<String>,
    /// `app` while the app leads, `lamp` while the lamp leads itself (no
    /// app yet, or it went quiet).
    pub controlled_by: String,
    /// The step running now, begun and not ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running: Option<String>,
    /// A redo asked by voice while the app leads, left to the app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<RedoAsked>,
    /// Paused by the app's `onboarding.stop` `closed` (or its silence):
    /// under way, waiting for its `start`. Absent from an older voice.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub paused: bool,
    /// Ended by the app's `onboarding.stop` `skipped`: `onboarding.done`
    /// says so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skipped: bool,
}

/// A redo asked by voice while the app leads (`onboarding.asked`): `all`
/// or a step's id, and when, in Unix ms.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedoAsked {
    pub redo: String,
    pub at: u64,
}

/// How long the lamp waits for the owner's answer to the name it offered
/// the app, from the offer on: the face photos' wait. With no answer from
/// the app or by voice within it, the name is kept (`by` `timeout`).
pub const NAME_DECIDE_MS: u64 = crate::face_angles::DECIDE_MS;
/// How long the lamp waits while the owner edits the name on the phone
/// (`answer` `editing`, Mobile on #9839, 14 Dec): the 10 s stops, and with
/// no answer within it the heard name is kept (`by` `timeout`).
pub const NAME_EDIT_MS: u64 = 60_000;
/// The most offers' events a heartbeat carries.
pub const MOST_NAME_TOLD: usize = 8;
/// The longest name the app may type, in characters, once trimmed.
pub const MOST_TYPED_NAME_CHARS: usize = 64;

/// Where an offer of the heard name stands (`onboarding.name`'s `state`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameState {
    /// Offered: the app may fetch the name and answer.
    Ready,
    /// The name is kept: by the app, a spoken yes, or the wait run out.
    Confirmed,
    /// The name was wrong: the lamp asks again.
    AskingAgain,
}

/// One offer's event on the voice's heartbeat: its id, its state, who
/// settled it (`app`, `voice` or `timeout`, absent for `ready`) and when,
/// in the lamp's Unix ms. Never the name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NameOffered {
    pub offer_id: String,
    pub state: NameState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    pub at: u64,
}

/// The app's answer to an offered name (`POST /name/<id>`'s `answer`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameAnswer {
    Correct,
    Wrong,
    /// The owner typed the name: `name` holds it.
    Typed,
    /// The owner began editing the name: the wait is [`NAME_EDIT_MS`] from
    /// now, nothing settled.
    Editing,
    /// The owner left the edit: the 10 s begin again from now.
    EditingCancelled,
}

/// What pai-cloud hands the voice of an offered name, one JSON line on
/// the voice's [`crate::face_angles::APP_SOCKET_NAME`] socket, never a bus
/// topic: the name of the open offer, for the app's local fetch, or the
/// app's answer to it. The voice answers `{"name"}` or `{"state"}`, or
/// `{"error"}` for an offer no longer open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameApp {
    NameGet {
        offer_id: String,
    },
    NameAnswer {
        offer_id: String,
        answer: NameAnswer,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
}

/// A typed name as kept: trimmed, 1 to [`MOST_TYPED_NAME_CHARS`]
/// characters, no control characters; `None` otherwise.
pub fn typed_name(name: &str) -> Option<String> {
    let name = name.trim();
    let count = name.chars().count();
    ((1..=MOST_TYPED_NAME_CHARS).contains(&count) && !name.chars().any(char::is_control))
        .then(|| name.to_owned())
}

#[cfg(test)]
mod name_tests {
    use super::*;

    #[test]
    fn the_name_offers_are_the_contracts_and_carry_no_name() {
        let ready = NameOffered {
            offer_id: "f3a9c2d4e5b60718".into(),
            state: NameState::Ready,
            by: None,
            at: 7,
        };
        assert_eq!(
            serde_json::to_string(&ready).unwrap(),
            r#"{"offer_id":"f3a9c2d4e5b60718","state":"ready","at":7}"#
        );
        assert_eq!(
            serde_json::to_value(NameState::AskingAgain).unwrap(),
            "asking_again"
        );
        let said: NameApp = serde_json::from_str(
            r#"{"name_answer":{"offer_id":"f3a9c2d4e5b60718","answer":"typed","name":"Lan"}}"#,
        )
        .unwrap();
        assert_eq!(
            said,
            NameApp::NameAnswer {
                offer_id: "f3a9c2d4e5b60718".into(),
                answer: NameAnswer::Typed,
                name: Some("Lan".into()),
            }
        );
        assert_eq!(typed_name("  Lan  ").as_deref(), Some("Lan"));
        assert_eq!(typed_name("   "), None);
        assert_eq!(typed_name(&"a".repeat(65)), None);
        assert_eq!(typed_name(&"a".repeat(64)).map(|n| n.len()), Some(64));
        assert_eq!(typed_name("La\nn"), None);
        assert_eq!(NAME_DECIDE_MS, 10_000);
        assert_eq!(
            serde_json::from_str::<NameAnswer>(r#""editing_cancelled""#).unwrap(),
            NameAnswer::EditingCancelled
        );
        assert_eq!(
            serde_json::to_value(NameAnswer::Editing).unwrap(),
            "editing"
        );
    }
}
