//! Content-free receipts from the direct command servers (#9145).
use crate::Invalid;
use lamp_bus::{Declaration, Kind, Message};
use serde::{Deserialize, Serialize};

/// The boundary which answered, not necessarily the final actuator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionServer {
    Actions,
    BodyMood,
    BodyGaze,
    Tasks,
    Say,
    Control,
    /// Physical input observations only; never a fabricated socket receipt.
    Controls,
    /// Playback-owner observations only; never a fabricated socket receipt.
    Voice,
}

impl ActionServer {
    pub fn source(self) -> &'static str {
        match self {
            Self::Actions => "actions",
            Self::BodyMood => "body_mood",
            Self::BodyGaze => "body_gaze",
            Self::Tasks => "tasks",
            Self::Say => "say",
            Self::Control => "control",
            Self::Controls => "controls",
            Self::Voice => "voice",
        }
    }

    /// A v1 operation code, selected from a finite vocabulary. This also
    /// lets auditors reject syntax-valid strings carrying arbitrary content.
    pub fn operation(self, value: &str) -> Option<&'static str> {
        let known: &[&'static str] = match self {
            Self::Actions => &[
                "volume_up",
                "volume_down",
                "volume_mute",
                "volume_unmute",
                "volume_level",
                "volume_to",
                "volume_step",
                "volume_muted",
                "light_on",
                "light_off",
                "light_brighter",
                "light_dimmer",
                "light_warmer",
                "light_cooler",
                "light_colour",
                "set_timer",
                "set_reminder",
                "repeat_reminder",
                "list_reminders",
                "cancel_reminder",
                "snooze_reminder",
                "move_reminder",
                "schedule_forget",
                "caps_get",
                "caps_put",
                "caps_remove",
            ],
            Self::BodyMood => &["mood", "quiet", "gesture", "move"],
            Self::BodyGaze => &["gaze"],
            Self::Tasks => &[
                "status",
                "targets",
                "list",
                "get_task",
                "get_observation",
                "get_progress",
                "tasks_now",
                "work",
                "work_list",
                "prepare",
                "confirm",
                "session",
                "forget_sessions",
                "cancel",
                "stop",
                "observe",
                "claim_speech",
                "ack_speech",
                "told",
                "sign_in_start",
                "sign_in_state",
                "sign_in_take_code",
                "sign_in_asked",
                "sign_in_answer",
                "app_sign_in_start",
                "app_sign_in_state",
                "app_sign_in_answer",
                "app_sign_in_relay",
                "app_engine_default",
                "app_engine_default_state",
                "remote_default",
                "remote_default_clear",
            ],
            Self::Say => &[
                "note",
                "text",
                "quoted",
                "agent",
                "made",
                "from",
                "sound",
                "recording",
                "cached",
                "exact",
                "clip",
                "turn_start",
                "turn_end",
                "listen_on",
                "listen_off",
                "stream",
                "task_yes",
            ],
            Self::Control => &[
                "pair",
                "hello",
                "subscribe",
                "unsubscribe",
                "get",
                "lease.take",
                "lease.renew",
                "lease.release",
                "express",
                "gesture",
                "look",
                "move",
                "play",
                "joints",
                "light",
                "say",
                "sound",
                "sound.upload",
                "sound.list",
                "sound.remove",
                "notes.set",
                "notes.get",
                "notes.delete",
                "notes.list",
                "turn.start",
                "turn.end",
                "listen.set",
                "stop",
                "skill.push",
                "skill.list",
                "skill.remove",
                "app.push",
                "app.list",
                "app.remove",
                "camera.snapshot",
                "camera.stream",
                "pose",
                "volume",
                "microphone.stream",
                "service.read",
                "service.write",
                "speaker.stream",
                "agent.task",
                "ros",
                "think.fast",
            ],
            Self::Controls | Self::Voice => &[],
        };
        if value == "unknown" {
            Some("unknown")
        } else {
            known.iter().copied().find(|known| *known == value)
        }
    }
}

/// A known part or authenticated caller class. Never a person's name, a
/// computer label, a caller-provided source string or a skill's content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionCaller {
    Voice,
    Skills,
    Control,
    Tasks,
    Expression,
    Eyes,
    Cloud,
    Actions,
    Addons,
    Policy,
    Setup,
    Body,
    RootHelper,
    Skill,
    Computer,
    Unknown,
}

/// Done means the server's existing success receipt, not physical completion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionOutcome {
    Done,
    Refused,
    Failed,
}

/// Fixed codes only: neither an error's Display nor a refusal's words go here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionReason {
    BadRequest,
    UnknownOperation,
    NotAllowed,
    Unavailable,
    Busy,
    Expired,
    Interrupted,
    Conflict,
    Limit,
    Io,
    Internal,
    Uncertain,
}

/// One completed direct call. There is deliberately no argument, free-text
/// reason, return value or arbitrary caller/request identifier in this type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionDone {
    pub server: ActionServer,
    pub caller: ActionCaller,
    /// Selected from the server's fixed operation vocabulary, never copied
    /// from an unknown operation supplied by a caller.
    pub operation: String,
    pub outcome: ActionOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<ActionReason>,
    /// Admission to final reply attempt, in monotonic host microseconds.
    pub elapsed_us: u64,
    /// Server-assigned call count, from one, scoped by header source + boot.
    /// Kept separate from private protocols' arbitrary string IDs.
    pub request_id: u64,
}

impl ActionDone {
    pub const TYPE: &str = "lamp_msgs/ActionDone";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "actions/done";
    pub const MAX_BYTES: usize = 512;

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        if matches!(self.server, ActionServer::Controls | ActionServer::Voice) {
            return Err(Invalid("observation owner is not a command server".into()));
        }
        if self.request_id == 0 {
            return Err(Invalid("action request_id must be positive".into()));
        }
        if self.operation.is_empty()
            || self.operation.len() > 64
            || !self.operation.starts_with(|c: char| c.is_ascii_lowercase())
            || !self
                .operation
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.'))
        {
            return Err(Invalid("action operation must be a fixed code".into()));
        }
        if self.server.operation(&self.operation).is_none() {
            return Err(Invalid("unrecognized action operation".into()));
        }
        if (self.outcome == ActionOutcome::Done) != self.reason.is_none() {
            return Err(Invalid("only unsuccessful actions have a reason".into()));
        }
        Ok(())
    }

    pub fn from_message(message: &Message) -> Result<Self, Invalid> {
        if message.header.topic != Self::TOPIC
            || message.header.kind != Kind::Event
            || message.header.type_name.as_deref() != Some(Self::TYPE)
            || message.header.enc != lamp_bus::JSON
            || message.payload.len() > Self::MAX_BYTES
        {
            return Err(Invalid("not a declared action receipt".into()));
        }
        let event: Self = message
            .parse()
            .map_err(|_| Invalid("invalid action receipt".into()))?;
        event.check()?;
        if message.header.source != event.server.source() {
            return Err(Invalid("action receipt differs from its source".into()));
        }
        Ok(event)
    }
}

pub fn action_done_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (ActionDone::TOPIC, ActionDone::declaration()),
        (
            crate::ActionCoverage::TOPIC,
            crate::ActionCoverage::declaration(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn receipt() -> ActionDone {
        ActionDone {
            server: ActionServer::Actions,
            caller: ActionCaller::Voice,
            operation: "volume_to".into(),
            outcome: ActionOutcome::Done,
            reason: None,
            elapsed_us: 410,
            request_id: 1,
        }
    }

    #[test]
    fn receipt_is_an_optional_event_with_only_fixed_metadata() {
        let value = serde_json::to_value(receipt()).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 6);
        let mut forward = value.clone();
        forward["future"] = true.into();
        assert_eq!(
            serde_json::from_value::<ActionDone>(forward).unwrap(),
            receipt()
        );
        assert_eq!(
            crate::declaration_of(ActionDone::TOPIC),
            Some(ActionDone::declaration())
        );
        assert!(
            !crate::first_topics()
                .iter()
                .any(|(topic, _)| *topic == ActionDone::TOPIC)
        );
        assert!(serde_json::to_vec(&value).unwrap().len() <= ActionDone::MAX_BYTES);
    }

    #[test]
    fn tasks_remote_default_refusals_use_only_fixed_operation_codes() {
        let mut event = receipt();
        event.server = ActionServer::Tasks;
        event.outcome = ActionOutcome::Refused;
        event.reason = Some(ActionReason::NotAllowed);
        for operation in ["remote_default", "remote_default_clear"] {
            assert_eq!(ActionServer::Tasks.operation(operation), Some(operation));
            event.operation = operation.into();
            assert!(event.check().is_ok());
        }
        for operation in [
            "remote_default_private-marker",
            "private-marker",
            "RemoteDefault",
        ] {
            event.operation = operation.into();
            assert!(event.check().is_err());
        }
    }

    #[test]
    fn unknown_enums_and_inconsistent_outcomes_are_never_guessed() {
        for field in ["server", "caller", "outcome", "reason"] {
            let mut value = serde_json::to_value(receipt()).unwrap();
            value[field] = "private text".into();
            assert!(serde_json::from_value::<ActionDone>(value).is_err());
        }
        let mut event = receipt();
        event.request_id = 0;
        assert!(event.check().is_err());
        event.request_id = 1;
        event.outcome = ActionOutcome::Refused;
        assert!(event.check().is_err());
        event.reason = Some(ActionReason::NotAllowed);
        assert!(event.check().is_ok());
        event.outcome = ActionOutcome::Done;
        assert!(event.check().is_err());
        event.reason = None;
        for operation in [
            "",
            "some words",
            "a/path",
            "private\ntext",
            "UPPER",
            "private_name",
            "gaze",
        ] {
            event.operation = operation.into();
            assert!(event.check().is_err());
        }
    }
}
