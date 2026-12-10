//! Face photos from four angles at setup, chosen in the app
//! (`LAMP_FACE_ANGLES`, `docs/onboarding.md`, "Face photos from four
//! angles"): the switch, the angles and their outcomes, the voice's state
//! of them on its `onboarding/pending` heartbeat, and the app's choice that
//! lamp-cloud puts on the bus for the voice. Shared by the eyes, the voice
//! and lamp-cloud, so the three read one contract. No names, no prints and
//! no pictures travel here: only ids, angles and outcomes.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// `on` only; off unless set, in the eyes', the voice's and lamp-cloud's
/// units alike. In no product unit yet.
pub const ENVIRONMENT: &str = "LAMP_FACE_ANGLES";

/// Whether four-angle face photos are on in this process.
pub fn on() -> bool {
    std::env::var(ENVIRONMENT).ok().as_deref() == Some("on")
}

/// How long after the face phase's start (`face.capture.start`) the lamp
/// waits for the app's `face.capture.reach` before it takes the app as
/// unable to see the photos.
pub const REACH_WAIT_MS: u64 = 5_000;

/// How long the lamp waits for the app's choice, after the line asking
/// for it has finished playing.
pub const DECIDE_MS: u64 = 10_000;
/// How many retakes an angle allows; after them the last capture is kept.
pub const MOST_RETAKES: u8 = 2;
/// How many frames one capture keeps, each a print and its aligned face.
pub const MOST_FRAMES: usize = 3;
/// How long the eyes look for the asked pose before the angle is
/// `not_seen`.
pub const SEEK_MS: u64 = 8_000;
/// The preview's largest side, in pixels: a head crop made for a phone.
pub const PREVIEW_SIDE: usize = 320;
/// The preview's JPEG quality: about 40 KB at 320 by 320.
pub const PREVIEW_QUALITY: u8 = 80;

/// One of the four angles, in the order they are taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Angle {
    /// Straight at the lamp; required.
    Front,
    /// The head turned to the person's own left.
    Left,
    /// The head turned to the person's own right.
    Right,
    /// The head bowed, as over a laptop.
    Down,
}

impl Angle {
    /// The order the walk takes them in.
    pub const ALL: [Angle; 4] = [Angle::Front, Angle::Left, Angle::Right, Angle::Down];

    /// The angle's name on the wire and in the people file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Left => "left",
            Self::Right => "right",
            Self::Down => "down",
        }
    }

    /// The angle by its name; `None` for any other word.
    pub fn of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|angle| angle.name() == name)
    }

    /// Its place in the walk, 1 to 4 (`angle_index`).
    pub fn index(self) -> u8 {
        match self {
            Self::Front => 1,
            Self::Left => 2,
            Self::Right => 3,
            Self::Down => 4,
        }
    }
}

/// How one capture of an angle ended (`face.capture.ended`'s `outcome`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The owner chose keep in the app, or the retakes ran out.
    Kept,
    /// No choice came within [`DECIDE_MS`]: kept.
    KeptNoAnswer,
    /// The app could not see the photo (`face.capture.reach` false, or none
    /// within [`REACH_WAIT_MS`]): kept, with no line and no wait.
    KeptNoApp,
    /// The owner chose retake: the angle is taken again.
    Retake,
    /// The pose was not reached within [`SEEK_MS`].
    NotSeen,
}

impl Outcome {
    pub fn name(self) -> &'static str {
        match self {
            Self::Kept => "kept",
            Self::KeptNoAnswer => "kept_no_answer",
            Self::KeptNoApp => "kept_no_app",
            Self::Retake => "retake",
            Self::NotSeen => "not_seen",
        }
    }
}

/// The owner's choice in the app (`face.capture.choose`'s `choice`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    Keep,
    Retake,
}

/// A capture's id: 16 lower-case hex digits, minted by the voice.
pub fn capture_id_ok(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The capture awaiting the owner's choice now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offered {
    pub capture_id: String,
    pub angle: Angle,
    /// 1 for the first capture of the angle, then 2 and 3 after retakes.
    pub attempt: u8,
    /// The angle's place in the walk, 1 to [`Self::angles_total`].
    pub angle_index: u8,
    pub angles_total: u8,
    /// When the lamp stops waiting, in the lamp's Unix ms.
    pub decide_by: u64,
    /// `Some(false)`: the angle was not seen; this is the frame nearest it,
    /// shown only while the lamp takes the angle again (no choice is
    /// taken). Absent for a photo to keep or retake, and from an older voice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<bool>,
    /// Why a photo not seen is shown: `not_seen`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// What the person should do, for a photo not seen: `turn_more`,
    /// `other_way`, `bow_more`, `turned_while_bowing`, `look_straight` or
    /// `no_face` (no face at all: no photo, only this), or `two_faces` (two
    /// people or more near most of the time: no photo of anyone, only this).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// One capture's end, in the order they ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ended {
    pub capture_id: String,
    pub angle: Angle,
    pub outcome: Outcome,
    /// Why the lamp itself took it again: `not_seen` for an angle not
    /// reached, retried by the lamp ([`MOST_NOT_SEEN_RETRIES`]). Absent for
    /// the app's own retake and every other end, and from an older voice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// An angle not reached is taken again by the lamp this many times before
/// it ends `not_seen`.
pub const MOST_NOT_SEEN_RETRIES: u8 = 2;

/// The photos stopped by the camera: the eyes never answered, gave no
/// frames, the camera was shut (the privacy slide) or the face model is
/// not there. lamp-cloud pushes `face.capture.error` once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fault {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<Angle>,
    /// `camera`, `no_frames`, `slide_closed` or `eyes_unavailable`.
    pub why: String,
}

/// The voice's four-angle capture, on its `onboarding/pending` heartbeat
/// (`face_capture`): only with the switch on and while a walk's face is
/// being taken or was taken this walk. lamp-cloud pushes
/// `face.capture.ready` for each new `offered`, `face.capture.ended` for
/// each `ended`, and `face.capture.done` once `done` is there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaceCapture {
    pub walk_id: u64,
    /// When the face phase began, in the lamp's Unix ms: lamp-cloud pushes
    /// `face.capture.start` once for it. A redo of "who you are" keeps the
    /// walk's id and begins a new phase, with a new `started_at`.
    pub started_at: u64,
    /// Whether the face was kept, once the phase is over (`done` there):
    /// false when no front was seen, the eyes refused, or the phase ran out
    /// of time. Absent before, and from an older voice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved: Option<bool>,
    /// Taken in "where you sit" before any name, waiting for the one "who
    /// you are" confirms (`saved` false meanwhile): then false, with
    /// `saved` saying whether they were kept under it or let go. Absent for
    /// photos saved at once, and from an older voice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offered: Option<Offered>,
    /// At most [`MOST_ENDED`], the newest kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ended: Vec<Ended>,
    /// Each angle's last outcome, once the four are done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<BTreeMap<Angle, Outcome>>,
    /// The camera's fault that stopped them, with `done` and `saved` false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fault: Option<Fault>,
}

/// The most ends a heartbeat carries: four angles of three captures each.
pub const MOST_ENDED: usize = 12;

/// The voice's socket lamp-cloud hands what the app said to, beside the
/// say service's socket (`/run/lampos-say/face.sock`): it takes a line only
/// from lamp-cloud's own process, by its peer's cgroup.
pub const APP_SOCKET_NAME: &str = "face.sock";

/// What the app said, one JSON line from lamp-cloud on the voice's
/// [`APP_SOCKET_NAME`], never a bus topic: a choice for a capture (only the
/// voice's own offered capture is taken, and only before its `decide_by`;
/// any other id is nothing), or whether the app can see the photos at all,
/// for a walk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceApp {
    Choose { capture_id: String, choice: Choice },
    Reach { walk_id: u64, reachable: bool },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_are_the_contracts() {
        let names: Vec<&str> = Angle::ALL.iter().map(|angle| angle.name()).collect();
        assert_eq!(names, ["front", "left", "right", "down"]);
        for angle in Angle::ALL {
            assert_eq!(serde_json::to_value(angle).unwrap(), angle.name());
            assert_eq!(Angle::of(angle.name()), Some(angle));
        }
        assert_eq!(Angle::of("up"), None);
        for outcome in [
            Outcome::Kept,
            Outcome::KeptNoAnswer,
            Outcome::Retake,
            Outcome::NotSeen,
        ] {
            assert_eq!(serde_json::to_value(outcome).unwrap(), outcome.name());
        }
        assert_eq!(serde_json::to_value(Choice::Retake).unwrap(), "retake");
        let done = BTreeMap::from([
            (Angle::Down, Outcome::NotSeen),
            (Angle::Front, Outcome::Kept),
        ]);
        assert_eq!(
            serde_json::to_string(&done).unwrap(),
            r#"{"front":"kept","down":"not_seen"}"#
        );
    }

    #[test]
    fn a_capture_id_is_sixteen_lower_hex_digits() {
        assert!(capture_id_ok("f3a9c2d4e5b60718"));
        assert!(!capture_id_ok("F3A9C2D4E5B60718"));
        assert!(!capture_id_ok("f3a9c2d4e5b6071"));
        assert!(!capture_id_ok("../../etc/passwd"));
    }

    #[test]
    fn the_switch_is_on_only() {
        assert_eq!(ENVIRONMENT, "LAMP_FACE_ANGLES");
    }
}
