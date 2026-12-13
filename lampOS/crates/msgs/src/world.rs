//! One shared picture of the moment (`world/state`, #9154, the core loop
//! #9152, `docs/world.md`): what the senses say now, merged by lamp-world
//! into one snapshot for the Policy, the voice and the dashboard. Counts and
//! states only: no words, no names, no face ids and no pictures, so no field
//! here is free text.
use crate::{Invalid, Room};
use lamp_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// To whom the talking near the lamp is, as the voice's verdicts on its
/// lines show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TalkingTo {
    /// The newest line was answered: said to the lamp.
    Lamp,
    /// The newest line was held back while two or more people were in view
    /// or another voice was heard: people talking with each other.
    EachOther,
    /// No line lately, or one held back with nothing to say whose it was.
    Unknown,
}

/// What the lamp's newest words were.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpokeKind {
    /// An answer to a person's request.
    Answer,
    /// A reminder or timer the lamp said as it came due.
    Reminder,
    /// A hello on someone's arrival.
    Greeting,
    /// Anything else: a skill's or a computer's line, a fixed phrase.
    Other,
}

/// The microphone privacy slide, as the voice last read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlideState {
    Open,
    Closed,
    /// Not read lately, or read with a fault: never taken as open.
    Unknown,
}

/// The moment, as one snapshot (`world/state`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldState {
    /// Faces in view now.
    pub people_in_view: u8,
    /// Of them, people the eyes recognise (from `humans/familiar`: at most
    /// one), as a count. Never who, and never more than `people_in_view`.
    pub known_in_view: u8,
    /// Faces in view turned to the lamp.
    pub facing_lamp: u8,
    /// A person's line is being heard now, or ended within the last 2 s.
    pub someone_talking: bool,
    pub talking_to: TalkingTo,
    /// Voices heard in the last 60 s, as far as can be told: 0 none, 1 one,
    /// 2 two or more (the voice's `room/state` saw another voice).
    pub voices_recent: u8,
    /// How long ago the lamp's newest words ended. Absent until it has
    /// spoken since lamp-world began.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lamp_last_spoke_ms_ago: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lamp_last_spoke_kind: Option<SpokeKind>,
    /// A turn is under way, the 20 s window after the lamp's words is open,
    /// or a call was let out within its 15 s carry.
    pub conversation_open: bool,
    /// What is left of the 20 s window after the lamp's newest words, as
    /// lamp-voice runs it under `LAMP_SIMPLE_CALL`: after answers and after
    /// the lamp's own reminders alike. 0 when shut.
    pub window_left_ms: u32,
    /// Agent tasks working, starting or installing now.
    pub tasks_running: u16,
    pub privacy: SlideState,
    /// The voice's own mute (`voice/mute`), apart from the slide.
    pub muted: bool,
    /// The lamp's quiet hours (the owner's quiet hours from the app, off by
    /// default, in its own zone, `lamp_local_time::quiet_hours`).
    pub quiet_hours: bool,
    pub room: Room,
    /// When the snapshot was made, in ms of the lamp's monotonic clock.
    pub at_ms: u64,
    /// The snapshot's number since lamp-world began, from 1.
    pub seq: u64,
}

impl WorldState {
    pub const TYPE: &str = "lamp_msgs/WorldState";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "world/state";
    /// Said at once when anything in it changes, and once a second.
    pub const EVERY: Duration = Duration::from_secs(1);
    /// A snapshot means nothing this long after it was made: three periods.
    pub const LASTS: Duration = Duration::from_secs(3);
    /// The voice's follow-on window (`crates/voice/src/follows_on.rs`,
    /// `WITHIN_US`).
    pub const WINDOW_MS: u32 = 20_000;

    /// The newest replaces the one before, once a second, each good for
    /// three.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Self::EVERY)
            .lasting(Self::LASTS)
    }

    /// The counts agree with each other, and the window is within its
    /// 20 s and opens the conversation.
    pub fn check(&self) -> Result<(), Invalid> {
        if self.facing_lamp > self.people_in_view {
            return Err(Invalid(format!(
                "{} faces turned to the lamp of {} in view",
                self.facing_lamp, self.people_in_view
            )));
        }
        if self.known_in_view > self.people_in_view {
            return Err(Invalid(format!(
                "{} people known of {} in view",
                self.known_in_view, self.people_in_view
            )));
        }
        if self.voices_recent > 2 {
            return Err(Invalid(format!(
                "voices_recent is {}: 0, 1 or 2",
                self.voices_recent
            )));
        }
        if self.window_left_ms > Self::WINDOW_MS {
            return Err(Invalid(format!(
                "window_left_ms is {}: at most {}",
                self.window_left_ms,
                Self::WINDOW_MS
            )));
        }
        if self.window_left_ms > 0 && !self.conversation_open {
            return Err(Invalid(
                "the window is open and the conversation is not".into(),
            ));
        }
        if self.lamp_last_spoke_kind.is_some() != self.lamp_last_spoke_ms_ago.is_some() {
            return Err(Invalid(
                "the lamp's last words have a kind without a time, or a time without a kind".into(),
            ));
        }
        if self.seq == 0 {
            return Err(Invalid("seq starts at 1".into()));
        }
        Ok(())
    }
}

/// The world's topic, apart from the first topics.
pub fn world_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (WorldState::TOPIC, WorldState::declaration()),
        (crate::MindState::TOPIC, crate::MindState::declaration()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> WorldState {
        WorldState {
            people_in_view: 1,
            known_in_view: 1,
            facing_lamp: 1,
            someone_talking: false,
            talking_to: TalkingTo::Unknown,
            voices_recent: 0,
            lamp_last_spoke_ms_ago: None,
            lamp_last_spoke_kind: None,
            conversation_open: false,
            window_left_ms: 0,
            tasks_running: 0,
            privacy: SlideState::Open,
            muted: false,
            quiet_hours: false,
            room: Room::Quiet,
            at_ms: 1,
            seq: 1,
        }
    }

    #[test]
    fn a_snapshot_round_trips_and_checks() {
        let state = WorldState {
            lamp_last_spoke_ms_ago: Some(8_000),
            lamp_last_spoke_kind: Some(SpokeKind::Reminder),
            conversation_open: true,
            window_left_ms: 12_000,
            talking_to: TalkingTo::EachOther,
            voices_recent: 2,
            ..quiet()
        };
        assert!(state.check().is_ok());
        let json = serde_json::to_string(&state).unwrap();
        assert!(
            json.contains(r#""lamp_last_spoke_kind":"reminder""#),
            "{json}"
        );
        assert!(json.contains(r#""talking_to":"each_other""#), "{json}");
        assert_eq!(serde_json::from_str::<WorldState>(&json).unwrap(), state);
        // Never spoken: neither field is written.
        let never = serde_json::to_string(&quiet()).unwrap();
        assert!(!never.contains("lamp_last_spoke"), "{never}");
    }

    #[test]
    fn a_snapshot_that_disagrees_with_itself_is_refused() {
        for bad in [
            WorldState {
                facing_lamp: 2,
                ..quiet()
            },
            // A recognition with nobody in view (#9161).
            WorldState {
                people_in_view: 0,
                facing_lamp: 0,
                ..quiet()
            },
            WorldState {
                voices_recent: 3,
                ..quiet()
            },
            WorldState {
                window_left_ms: 20_001,
                conversation_open: true,
                ..quiet()
            },
            WorldState {
                window_left_ms: 5,
                ..quiet()
            },
            WorldState {
                lamp_last_spoke_kind: Some(SpokeKind::Answer),
                ..quiet()
            },
            WorldState { seq: 0, ..quiet() },
        ] {
            assert!(bad.check().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_topic_is_declared_latest_once_a_second_good_for_three() {
        let declaration = WorldState::declaration();
        assert_eq!(declaration.kind, Kind::Latest);
        assert_eq!(declaration.period_ms, Some(1_000));
        assert_eq!(declaration.lifespan_ms, Some(3_000));
        assert_eq!(
            crate::declaration_of(WorldState::TOPIC),
            Some(WorldState::declaration())
        );
    }
}
