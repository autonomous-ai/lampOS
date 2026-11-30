//! One shared picture of the moment (`world/state`, #9154, the core loop
//! #9152, `docs/world.md`): what the senses say now, merged by lamp-world
//! into one snapshot for the Policy, the voice and the dashboard. Counts and
//! states only: no words, no names, no face ids and no pictures, so no field
//! here is free text.
use crate::{Invalid, Room};
use lamp_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// To whom talking near the lamp appears directed. The optional attention
/// mode uses same-track facing/mouth evidence plus a fresh heard line;
/// the legacy mode uses the voice's verdicts. Neither identifies a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TalkingTo {
    /// Fresh facing/mouth and heard evidence, or a legacy answered line.
    Lamp,
    /// The newest line was held back while two or more people were in view
    /// or another voice was heard. Legacy only: attention has no relational
    /// facing signal, so it never makes this claim.
    EachOther,
    /// No line lately, or one held back with nothing to say whose it was.
    Unknown,
}

/// Whether the optional attention consumer has a current camera observation.
/// Observed with zero people is empty; Unknown's zero counts are placeholders.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttentionState {
    Unknown,
    Observed,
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
    /// Absent for the legacy reader. Present when attention is enabled,
    /// including Unknown when missing, refused, expired or its source is gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attention: Option<AttentionState>,
    /// Faces in view now.
    pub people_in_view: u8,
    /// Of them, tracks marked known in the same attention observation, or
    /// at most one from legacy `humans/familiar`. Never who, and never more
    /// than `people_in_view`; a false known bit can mean unchecked.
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
    /// The lamp's quiet hours (22:00 to 07:00 in its own zone,
    /// `lamp_local_time::quiet_hours`).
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
    /// Maximum lifetime. Attention output is further limited to the
    /// remaining life of its capture and, for Lamp, its heard line.
    pub const LASTS: Duration = Duration::from_secs(3);
    /// The voice's follow-on window (`crates/voice/src/follows_on.rs`,
    /// `WITHIN_US`).
    pub const WINDOW_MS: u32 = 20_000;

    /// The newest replaces the one before, once a second, for at most three
    /// seconds. Each envelope may shorten that limit to its source deadline.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Self::EVERY)
            .lasting(Self::LASTS)
    }

    /// The counts agree with each other, and the window is within its
    /// 20 s and opens the conversation.
    pub fn check(&self) -> Result<(), Invalid> {
        if self.attention == Some(AttentionState::Unknown)
            && (self.people_in_view != 0
                || self.known_in_view != 0
                || self.facing_lamp != 0
                || self.talking_to != TalkingTo::Unknown)
        {
            return Err(Invalid(
                "unknown attention has no people counts or address claim".into(),
            ));
        }
        if self.attention == Some(AttentionState::Observed)
            && (usize::from(self.people_in_view) > crate::HumanAttention::MOST_FACES
                || self.talking_to == TalkingTo::EachOther
                || (self.talking_to == TalkingTo::Lamp
                    && (self.facing_lamp == 0 || !self.someone_talking)))
        {
            return Err(Invalid(
                "attention counts or address disagree with their evidence".into(),
            ));
        }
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
    vec![(WorldState::TOPIC, WorldState::declaration())]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> WorldState {
        WorldState {
            attention: None,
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

    #[test]
    fn optional_attention_preserves_old_wire_and_distinguishes_unknown_from_empty() {
        let legacy = quiet();
        let wire = serde_json::to_value(legacy).unwrap();
        assert!(wire.get("attention").is_none());
        assert_eq!(serde_json::from_value::<WorldState>(wire).unwrap(), legacy);
        let empty = WorldState {
            attention: Some(AttentionState::Observed),
            people_in_view: 0,
            known_in_view: 0,
            facing_lamp: 0,
            ..quiet()
        };
        let unknown = WorldState {
            attention: Some(AttentionState::Unknown),
            ..empty
        };
        for state in [empty, unknown] {
            state.check().unwrap();
            let wire = serde_json::to_string(&state).unwrap();
            assert_eq!(serde_json::from_str::<WorldState>(&wire).unwrap(), state);
        }
        assert_ne!(
            serde_json::to_value(empty).unwrap(),
            serde_json::to_value(unknown).unwrap()
        );
        let mut bad = serde_json::to_value(empty).unwrap();
        bad["attention"] = serde_json::json!("private-free-text");
        assert!(serde_json::from_value::<WorldState>(bad).is_err());
    }

    #[test]
    fn attention_claims_are_bounded_and_cannot_invent_a_relation() {
        let observed = WorldState {
            attention: Some(AttentionState::Observed),
            ..quiet()
        };
        for bad in [
            WorldState {
                attention: Some(AttentionState::Unknown),
                ..observed
            },
            WorldState {
                people_in_view: 17,
                ..observed
            },
            WorldState {
                talking_to: TalkingTo::EachOther,
                ..observed
            },
            WorldState {
                talking_to: TalkingTo::Lamp,
                ..observed
            },
            WorldState {
                talking_to: TalkingTo::Lamp,
                someone_talking: true,
                facing_lamp: 0,
                ..observed
            },
        ] {
            assert!(bad.check().is_err(), "{bad:?}");
        }
        WorldState {
            talking_to: TalkingTo::Lamp,
            someone_talking: true,
            ..observed
        }
        .check()
        .unwrap();
    }
}
