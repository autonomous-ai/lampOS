//! Bounded, content-free feedback about an earlier request or action (#9147).
use crate::Invalid;
use lamp_bus::{Declaration, Kind, Message};
use serde::{Deserialize, Serialize};

/// An observation, including correction and stop; never an execution command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackKind {
    ThumbsUp,
    ThumbsDown,
    Correction,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackSource {
    /// Reserved app ingress, published with the fixed bus source `app`.
    App,
    /// Accepted microphone feedback, published with bus source `voice`.
    Voice,
}

/// The original action publisher's fixed namespace. This representation does
/// not depend on an action receipt producer or grant permission to act.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackActionSource {
    Actions,
    BodyMood,
    BodyGaze,
    Tasks,
    Say,
    Control,
}

/// A complete target identity, independent of the feedback publisher's header.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FeedbackTarget {
    Request {
        /// The original voice coordinator's nonzero 32-character lowercase hex
        /// boot, never the worker's own boot or a bus publisher's boot.
        coordinator_boot: String,
        request_id: u64,
    },
    Action {
        source: FeedbackActionSource,
        /// The original action publisher's 16-character lowercase hex boot.
        publisher_boot: String,
        /// The action server's call count, not a voice coordinator request.
        request_id: u64,
    },
}

/// What the person judged, with no words, timestamps or free-form metadata.
/// Unknown additive fields are ignored on read and never re-serialized.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Feedback {
    pub kind: FeedbackKind,
    pub source: FeedbackSource,
    pub target: FeedbackTarget,
}

impl Feedback {
    pub const TYPE: &str = "lamp_msgs/Feedback";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "feedback/given";
    pub const MAX_BYTES: usize = 512;

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    /// Validate constructed values as well as values decoded from JSON.
    pub fn check(&self) -> Result<(), Invalid> {
        let valid = match &self.target {
            FeedbackTarget::Request {
                coordinator_boot,
                request_id,
            } => {
                *request_id > 0
                    && lowercase_hex(coordinator_boot, 32)
                    && coordinator_boot.bytes().any(|byte| byte != b'0')
            }
            FeedbackTarget::Action {
                publisher_boot,
                request_id,
                ..
            } => *request_id > 0 && lowercase_hex(publisher_boot, 16),
        };
        if !valid {
            return Err(Invalid("invalid feedback target".into()));
        }
        Ok(())
    }

    /// Validate the available envelope, bounds and fixed producer agreement.
    /// Bus messages carry a type name but no schema version; VERSION is in the
    /// topic declaration only. Source agreement is not peer authentication.
    pub fn from_message(message: &Message) -> Result<Self, Invalid> {
        let header = &message.header;
        if header.topic != Self::TOPIC
            || header.type_name.as_deref() != Some(Self::TYPE)
            || header.kind != Kind::Event
            || header.enc != lamp_bus::JSON
            || header.seq == 0
            || !lowercase_hex(&header.boot, 16)
            || header.expires_ms.is_some()
            || message.expired
            || message.payload.len() > Self::MAX_BYTES
        {
            return Err(Invalid("invalid feedback envelope".into()));
        }
        // Parser diagnostics can contain supplied words. Only fixed errors
        // leave this reader; unknown additive fields never leave the value.
        let value: Self = message
            .parse()
            .map_err(|_| Invalid("invalid feedback payload".into()))?;
        value.check()?;
        let source = match value.source {
            FeedbackSource::App => "app",
            FeedbackSource::Voice => "voice",
        };
        if header.source != source {
            return Err(Invalid("invalid feedback source".into()));
        }
        Ok(value)
    }
}

fn lowercase_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Optional observations, separate from the original seventeen topics.
pub fn feedback_topics() -> Vec<(&'static str, Declaration)> {
    vec![(Feedback::TOPIC, Feedback::declaration())]
}
