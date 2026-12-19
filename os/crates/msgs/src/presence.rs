//! Whether anyone is at the lamp (`room/presence`, #1677,
//! `docs/presence.md`): a face the eyes saw or a voice the lamp heard
//! lately, or nobody, and for how long. One signal for every reader: the
//! light going out when nobody is there, and the news sent to the app
//! instead of into an empty room (#1673). Two readings of the same
//! evidence: `someone`, held [`RoomPresence::SOMEONE_WITHIN_S`] so a reader
//! that acts on a leaving stays calm through a glance away, and
//! `someone_now`, held only [`RoomPresence::NOW_WITHIN_S`], the lamp's
//! exact reading of the moment (the presence goal's signal). Counts and
//! times only: no picture, no face and nobody's identity.
use crate::Invalid;
use pai_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Someone at the lamp, or nobody for how long, as the eyes judge it.
///
/// Said only while the eyes are looking: with the camera closed (the
/// privacy switch, a mute, the voice gone) nobody can be said to be away,
/// so nothing is said and the last value runs out ([`RoomPresence::LASTS`]).
/// A reader treats no fresh value as not known, never as nobody.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomPresence {
    /// Whether the robot saw a face or heard a voice within the last 20 s.
    pub someone: bool,
    /// The same evidence within [`RoomPresence::NOW_WITHIN_S`] only:
    /// whether someone is at the lamp now, not held through a pause. Absent
    /// from an older eyes' message. Never true while `someone` is false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub someone_now: Option<bool>,
    /// Zero while someone is present, otherwise whole seconds since the last face or
    /// voice, or since observation began if there was neither.
    pub nobody_s: u32,
    /// Most recent sign of someone present, a face or a voice. Absent when nobody is
    /// present or on older messages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<SeenBy>,
}

/// What showed someone at the lamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeenBy {
    Face,
    Voice,
}

impl RoomPresence {
    pub const TYPE: &str = "pai_msgs/RoomPresence";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "room/presence";
    /// Said this often while the eyes look, and at once when `someone` or
    /// `someone_now` changes.
    pub const EVERY: Duration = Duration::from_secs(1);
    /// A value means nothing this long after it was said: three periods, so
    /// one late message never reads as not known.
    pub const LASTS: Duration = Duration::from_secs(3);
    /// A face lost or a voice gone quiet for less than this is someone who
    /// looked away or paused, not someone who left: the voice's Arrival
    /// forgives the same 20 s (`crates/voice/src/speak_up.rs`).
    pub const SOMEONE_WITHIN_S: u32 = 20;
    /// `someone_now`'s window: a face or voice within this long is someone
    /// at the lamp now. Past it, nobody is seen now, though `someone` may
    /// still hold: on the lamp's desk sessions a seated person's face was
    /// missing for longer than this in 1 of the 3,526 seconds someone was
    /// there, and at each of the 6 times someone left it read nobody 15 s
    /// sooner than `someone` did (#10725's pre-release asset
    /// `lampos-rows-10725`: `offline/presence-baseline.txt`, "face sure 0.70
    /// or 0.10 tall, 5 s"; `offline/presence-sources.txt`, part A).
    pub const NOW_WITHIN_S: u32 = 5;

    /// The newest replaces the one before, once a second, each good for
    /// three.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Self::EVERY)
            .lasting(Self::LASTS)
    }

    /// Someone there has been away for no time.
    pub fn check(&self) -> Result<(), Invalid> {
        if !self.someone && self.by.is_some() {
            return Err(Invalid(
                "nobody is at the lamp, and by says what showed someone".into(),
            ));
        }
        if !self.someone && self.someone_now == Some(true) {
            return Err(Invalid(
                "nobody is at the lamp, and someone_now says someone is".into(),
            ));
        }
        if self.someone && self.nobody_s != 0 {
            return Err(Invalid(format!(
                "someone is at the lamp, and nobody_s is {}: 0 while someone is",
                self.nobody_s
            )));
        }
        Ok(())
    }
}

/// The presence topic, apart from the first topics.
pub fn presence_topics() -> Vec<(&'static str, Declaration)> {
    vec![(RoomPresence::TOPIC, RoomPresence::declaration())]
}
