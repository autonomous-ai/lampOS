//! Optional v2 observations beside unchanged v1 action receipts. A reply is
//! still a reply; only the effect owner publishes an observation record.
use crate::{ActionDone, ActionServer, Invalid};
use lamp_bus::{Declaration, Kind, Message};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionOrigin {
    Physical,
    Voice,
    App,
    Skill,
    Computer,
    Automatic,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionEffectKind {
    Volume,
    MicrophoneMute,
    MicrophoneUnmute,
    PrivacyClose,
    PrivacyOpen,
    Tap,
    PlaybackTap,
    Touch,
    ButtonStop,
    StripSlide,
    Stop,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionEffectResult {
    Applied,
    NoChange,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeDirection {
    Up,
    Down,
    Unchanged,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeakerMuteChange {
    Muted,
    Unmuted,
    Unchanged,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionSpeechContext {
    Speaking,
    #[serde(rename = "ended_within_30s")]
    EndedWithin30s,
    OutsideWindow,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionStopPhase {
    Recognized,
    CancellationAccepted,
    OutputStopped,
    #[default]
    Unknown,
}

/// Fixed owner evidence, with no raw volume, command arguments or words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionEffect {
    pub origin: ActionOrigin,
    pub effect_kind: ActionEffectKind,
    pub effect_result: ActionEffectResult,
    #[serde(default)]
    pub volume_direction: VolumeDirection,
    #[serde(default)]
    pub speaker_mute: SpeakerMuteChange,
    #[serde(default)]
    pub speech_context: ActionSpeechContext,
    #[serde(default)]
    pub stop_phase: ActionStopPhase,
}

impl ActionEffect {
    pub fn unknown(effect_kind: ActionEffectKind, origin: ActionOrigin) -> Self {
        Self {
            origin,
            effect_kind,
            effect_result: ActionEffectResult::Unknown,
            volume_direction: VolumeDirection::Unknown,
            speaker_mute: SpeakerMuteChange::Unknown,
            speech_context: ActionSpeechContext::Unknown,
            stop_phase: ActionStopPhase::Unknown,
        }
    }

    pub fn check(&self, server: ActionServer) -> Result<(), Invalid> {
        let owns = match server {
            ActionServer::Actions => self.effect_kind == ActionEffectKind::Volume,
            ActionServer::Controls => matches!(
                self.effect_kind,
                ActionEffectKind::Tap
                    | ActionEffectKind::Touch
                    | ActionEffectKind::ButtonStop
                    | ActionEffectKind::StripSlide
                    | ActionEffectKind::PrivacyClose
                    | ActionEffectKind::PrivacyOpen
            ),
            ActionServer::Voice => matches!(
                self.effect_kind,
                ActionEffectKind::PlaybackTap
                    | ActionEffectKind::Stop
                    | ActionEffectKind::MicrophoneMute
                    | ActionEffectKind::MicrophoneUnmute
            ),
            _ => false,
        };
        if !owns
            || (server != ActionServer::Voice
                && self.speech_context != ActionSpeechContext::Unknown)
        {
            return Err(Invalid("action effect differs from its owner".into()));
        }
        if self.effect_kind != ActionEffectKind::Volume
            && (self.volume_direction != VolumeDirection::Unknown
                || self.speaker_mute != SpeakerMuteChange::Unknown)
        {
            return Err(Invalid("volume direction without a volume effect".into()));
        }
        if self.effect_kind == ActionEffectKind::Volume
            && !matches!(
                (self.effect_result, self.volume_direction),
                (
                    ActionEffectResult::Applied,
                    VolumeDirection::Up | VolumeDirection::Down
                ) | (ActionEffectResult::NoChange, VolumeDirection::Unchanged)
                    | (ActionEffectResult::Unknown, VolumeDirection::Unknown)
            )
        {
            return Err(Invalid("inconsistent volume evidence".into()));
        }
        if matches!(self.speaker_mute, SpeakerMuteChange::Muted)
            && self.volume_direction != VolumeDirection::Down
            || matches!(self.speaker_mute, SpeakerMuteChange::Unmuted)
                && self.volume_direction != VolumeDirection::Up
            || self.effect_result == ActionEffectResult::Unknown
                && self.speaker_mute != SpeakerMuteChange::Unknown
        {
            return Err(Invalid("inconsistent speaker mute evidence".into()));
        }
        if self.effect_kind != ActionEffectKind::Stop && self.stop_phase != ActionStopPhase::Unknown
        {
            return Err(Invalid("stop phase without a stop observation".into()));
        }
        Ok(())
    }
}

/// Allocated before the lossy queue; its epoch is the publisher header boot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionEvidence {
    pub observation_seq: u64,
    pub observed_us: u64,
    #[serde(flatten)]
    pub effect: ActionEffect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionRecordKind {
    Observation,
}

/// A physical or automatic observation, never a fabricated socket command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionObservation {
    pub record: ActionRecordKind,
    pub server: ActionServer,
    pub v2: ActionEvidence,
}

impl ActionObservation {
    pub fn check(&self) -> Result<(), Invalid> {
        if self.v2.observation_seq == 0 || self.v2.observed_us == 0 {
            return Err(Invalid("invalid action observation identity".into()));
        }
        self.v2.effect.check(self.server)
    }
}

/// The topic declaration stays v1 for rolling coexistence. Legacy receipts
/// keep their shape. Old readers safely refuse the distinct observation shape.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ActionDoneV2 {
    Observation(ActionObservation),
    Receipt(ActionDone),
}

impl ActionDoneV2 {
    pub const EVIDENCE_VERSION: u32 = 2;
    pub const MAX_BYTES: usize = ActionDone::MAX_BYTES;

    pub fn check(&self) -> Result<(), Invalid> {
        match self {
            Self::Receipt(value) => value.check(),
            Self::Observation(value) => value.check(),
        }
    }

    pub fn from_message(message: &Message) -> Result<Self, Invalid> {
        if message.header.topic != ActionDone::TOPIC
            || message.header.type_name.as_deref() != Some(ActionDone::TYPE)
            || message.header.kind != Kind::Event
            || message.header.enc != lamp_bus::JSON
            || message.payload.len() > Self::MAX_BYTES
        {
            return Err(Invalid("invalid action observation envelope".into()));
        }
        let shape: serde_json::Value = message
            .parse()
            .map_err(|_| Invalid("invalid action evidence".into()))?;
        if shape.get("record").is_none() {
            return ActionDone::from_message(message).map(Self::Receipt);
        }
        let value: ActionObservation = serde_json::from_value(shape)
            .map_err(|_| Invalid("invalid action observation record".into()))?;
        value.check()?;
        if !message.header.clock.as_deref().is_some_and(clock_id)
            || message.header.seq == 0
            || !publisher_boot(&message.header.boot)
            || message.header.expires_ms.is_some()
            || message.expired
            || message.header.source != value.server.source()
            || value.v2.observed_us != message.header.at_us
        {
            return Err(Invalid("action observation has no comparable clock".into()));
        }
        Ok(Self::Observation(value))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionCapability {
    Volume,
    ButtonGestures,
    HeadGestures,
    StripGestures,
    PrivacySlide,
    PlaybackStop,
    SpeechContext,
    MicrophoneMute,
}

impl ActionCapability {
    pub fn owner(self) -> ActionServer {
        match self {
            Self::Volume => ActionServer::Actions,
            Self::ButtonGestures
            | Self::HeadGestures
            | Self::StripGestures
            | Self::PrivacySlide => ActionServer::Controls,
            Self::PlaybackStop | Self::SpeechContext | Self::MicrophoneMute => ActionServer::Voice,
        }
    }

    pub fn covers(self, effect: ActionEffectKind) -> bool {
        match self {
            Self::Volume => effect == ActionEffectKind::Volume,
            Self::ButtonGestures => {
                matches!(effect, ActionEffectKind::Tap | ActionEffectKind::ButtonStop)
            }
            Self::HeadGestures => matches!(effect, ActionEffectKind::Touch | ActionEffectKind::Tap),
            Self::StripGestures => effect == ActionEffectKind::StripSlide,
            Self::PrivacySlide => matches!(
                effect,
                ActionEffectKind::PrivacyClose | ActionEffectKind::PrivacyOpen
            ),
            Self::PlaybackStop => matches!(
                effect,
                ActionEffectKind::PlaybackTap | ActionEffectKind::Stop
            ),
            Self::SpeechContext => false,
            Self::MicrophoneMute => matches!(
                effect,
                ActionEffectKind::MicrophoneMute | ActionEffectKind::MicrophoneUnmute
            ),
        }
    }
}

/// A closed prefix, including the quiet tail. Counts are cumulative within
/// the actions/done publisher boot. An absent closure never means zero loss.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionCoverage {
    pub version: u32,
    pub server: ActionServer,
    pub producer_boot: String,
    pub capabilities: Vec<ActionCapability>,
    pub start_us: u64,
    pub end_us: u64,
    pub terminal_sequence: u64,
    pub published: u64,
    pub queue_dropped: u64,
    pub publish_failed: u64,
    pub rejected: u64,
    pub coverage_failed: u64,
    pub source_known: bool,
    pub unknown_intervals: u64,
}

impl ActionCoverage {
    pub const TYPE: &str = "lamp_msgs/ActionCoverage";
    pub const TOPIC: &str = "actions/coverage";
    pub const VERSION: u32 = 1;
    pub const MAX_BYTES: usize = 768;

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        let accounted = self
            .published
            .checked_add(self.queue_dropped)
            .and_then(|n| n.checked_add(self.publish_failed))
            .and_then(|n| n.checked_add(self.rejected));
        if self.version != ActionDoneV2::EVIDENCE_VERSION
            || self.start_us == 0
            || self.end_us < self.start_us
            || !publisher_boot(&self.producer_boot)
            || self.capabilities.is_empty()
            || self.capabilities.len() > 8
            || self
                .capabilities
                .iter()
                .enumerate()
                .any(|(i, value)| self.capabilities[..i].contains(value))
            || self
                .capabilities
                .iter()
                .any(|value| value.owner() != self.server)
            || accounted != Some(self.terminal_sequence)
        {
            return Err(Invalid("invalid action coverage closure".into()));
        }
        Ok(())
    }

    pub fn from_message(message: &Message) -> Result<Self, Invalid> {
        if message.header.topic != Self::TOPIC
            || message.header.type_name.as_deref() != Some(Self::TYPE)
            || message.header.kind != Kind::Event
            || message.header.enc != lamp_bus::JSON
            || !message.header.clock.as_deref().is_some_and(clock_id)
            || message.header.seq == 0
            || !publisher_boot(&message.header.boot)
            || message.header.expires_ms.is_some()
            || message.expired
            || message.payload.len() > Self::MAX_BYTES
        {
            return Err(Invalid("invalid action coverage envelope".into()));
        }
        let value: Self = message
            .parse()
            .map_err(|_| Invalid("invalid action coverage payload".into()))?;
        value.check()?;
        if message.header.source != value.server.source() || message.header.at_us != value.end_us {
            return Err(Invalid("action coverage differs from its owner".into()));
        }
        Ok(value)
    }
}

fn publisher_boot(value: &str) -> bool {
    value.len() == 16
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn clock_id(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

#[cfg(test)]
#[path = "action_evidence_tests.rs"]
mod tests;
