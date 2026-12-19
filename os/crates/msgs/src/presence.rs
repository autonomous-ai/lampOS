//! Whether anyone is at the lamp (`room/presence`, #1677,
//! `docs/presence.md`): a face the eyes saw or a voice the lamp heard
//! lately, or nobody, and for how long. One signal for every reader, the
//! light going out when nobody is there among them (Messages, #1673, was to
//! read it too, to send news to the app instead of into an empty room, and
//! was built without it: it reads none). Two readings of the same
//! evidence: `someone`, held [`RoomPresence::SOMEONE_WITHIN_S`] through a
//! pause while the eyes can't tell a glance away from a leaving (ended
//! sooner once they see the room empty), and `someone_now`, held at most
//! [`RoomPresence::NOW_WITHIN_S`] and never past `someone`, the lamp's
//! reading of the moment. A reader that acts on a leaving keeps its
//! 20 s however soon `someone` ends ([`HeldPresence`]). Counts and times
//! only: no picture, no face and nobody's identity.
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
    /// A face was seen, or a voice heard, within
    /// [`RoomPresence::SOMEONE_WITHIN_S`], or a sure body in view held them
    /// since; but nobody sooner once the eyes' body runs have looked and
    /// found nobody to hold: 3.5 s after a face that left with no body seen
    /// after it, [`RoomPresence::NOW_WITHIN_S`] after a body seen after the
    /// face or a voice, and not before the 20 s after a body that held them
    /// alone for 3 s (head down, turned away) or in a dark picture (16 and 18 Dec,
    /// `docs/presence.md`, "A room seen empty ends the pause"). A reader that
    /// acts on a leaving takes nobody only once `nobody_s` is 20 or more after
    /// someone ([`HeldPresence`]).
    pub someone: bool,
    /// The same evidence within [`RoomPresence::NOW_WITHIN_S`], and never
    /// past `someone`: whether someone is at the lamp now, not held through a
    /// pause. Absent from an older eyes' message. Never true while `someone`
    /// is false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub someone_now: Option<bool>,
    /// How long nobody has been at the lamp, in whole seconds: since the
    /// last face seen, voice heard or sure body holding them, or, with no
    /// face or voice since the eyes began looking, since they began. 0 while
    /// someone is there.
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

/// `room/presence` as a reader that acts on a leaving reads it: Keep watch,
/// a skill that re-arms when someone leaves, Who was here, pai-world,
/// pai-seen. `someone` held until nobody for
/// [`RoomPresence::SOMEONE_WITHIN_S`], as it read before the eyes could see
/// the room empty (16 Dec): a person who turns away to pack, bends to a bag
/// or glances aside is not someone who left. One rule, each reader keeping
/// its own last reading.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldPresence {
    /// Whether the last value read held someone, when it came (µs), and
    /// what last showed them (`by`, kept while they are held).
    last: Option<(bool, u64, Option<SeenBy>)>,
}

impl HeldPresence {
    /// `said`, said at `at_us` (its header's time, µs): someone while it
    /// says so, and after it, while the last read held someone and nobody
    /// has been there for less than [`RoomPresence::SOMEONE_WITHIN_S`], then
    /// with `nobody_s` 0 and `by` the face or voice that last showed them,
    /// as `someone` read before. Nobody from the start stays nobody, and a
    /// value said more than [`RoomPresence::LASTS`] after the last one (the
    /// eyes stopped saying) holds nothing from before it.
    pub fn read(&mut self, said: RoomPresence, at_us: u64) -> RoomPresence {
        let lasts = RoomPresence::LASTS.as_micros() as u64;
        let was = self
            .last
            .filter(|(held, last_us, _)| *held && at_us >= *last_us && at_us - *last_us <= lasts);
        let held =
            said.someone || (was.is_some() && said.nobody_s < RoomPresence::SOMEONE_WITHIN_S);
        let by = if said.someone {
            said.by
        } else {
            was.and_then(|(_, _, by)| by)
        };
        self.last = Some((held, at_us, if held { by } else { None }));
        if held && !said.someone {
            RoomPresence {
                someone: true,
                nobody_s: 0,
                by,
                ..said
            }
        } else {
            said
        }
    }

    /// The same for a message's payload on `topic`, said at `at_us`, for a
    /// reader of JSON: `room/presence`'s that reads as a valid value, with
    /// `someone`, `nobody_s` and `by` as [`HeldPresence::read`] holds them
    /// and every other field as it came; any other passes untouched.
    pub fn payload(&mut self, topic: &str, payload: &[u8], at_us: u64) -> Option<Vec<u8>> {
        if topic != RoomPresence::TOPIC {
            return None;
        }
        let said = serde_json::from_slice::<RoomPresence>(payload)
            .ok()
            .filter(|said| said.check().is_ok())?;
        let held = self.read(said, at_us);
        if held == said {
            return None;
        }
        let mut value = serde_json::from_slice::<serde_json::Value>(payload).ok()?;
        value["someone"] = serde_json::Value::Bool(held.someone);
        value["nobody_s"] = serde_json::Value::from(held.nobody_s);
        if let Some(by) = held.by {
            value["by"] = serde_json::to_value(by).ok()?;
        }
        serde_json::to_vec(&value).ok()
    }
}

/// The presence topic, apart from the first topics.
pub fn presence_topics() -> Vec<(&'static str, Declaration)> {
    vec![(RoomPresence::TOPIC, RoomPresence::declaration())]
}
