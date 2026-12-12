//! Health and crash reports to the company, on unless a person kept a no (#1683,
//! `docs/cloud.md`, "Health and crash reports"). `lamp-cloud` sends them; on the bus there is only
//! the way to turn them off and whether they are on. Off unless
//! `LAMP_REPORTS=on`.
use lamp_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// A part on the lamp asks for reports to stop (`reports/request`): the
/// voice, when the person says "stop sending reports". Anyone on the lamp
/// can write to the bus, so `lamp-cloud` takes only `share: false` from it:
/// the bus can turn reports off, never on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportsRequest {
    pub share: bool,
    /// Asked from a line whose answer the busy-room rule held, so nobody
    /// heard the lamp take it (#1880, the first builder on #1722, 18:44).
    /// Kept with the stop and shown in the app. Left out when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub held: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Who made the person's newest choice about reports, as `lamp-cloud`
/// keeps it: the voice (only ever a stop), the app (`reports.set`), or the
/// answer at setup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReportsBy {
    Voice,
    App,
    Setup,
}

impl ReportsRequest {
    pub const TYPE: &str = "lamp_msgs/ReportsRequest";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "reports/request";

    /// An ask, kept by nobody.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }
}

/// Whether reports are being sent now (`reports/state`), as `lamp-cloud`
/// holds it: the switch on, the person's yes, and how many wait to go; and
/// how and when the newest choice was made, so a stop from a held line is
/// never one nobody can find (#1880, the first builder on #1722, 18:44).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportsState {
    /// True while the person's yes stands and the switch is on.
    pub share: bool,
    /// Reports waiting to be sent.
    pub queued: u32,
    /// Who made the newest choice; none when there is none, or it was kept
    /// before this was.
    #[serde(default)]
    pub by: Option<ReportsBy>,
    /// The voice's stop came from a line whose answer was held.
    #[serde(default)]
    pub held: bool,
    /// When the newest choice was made, wall seconds since 1970 UTC.
    #[serde(default)]
    pub at_s: Option<u64>,
}

impl ReportsState {
    pub const TYPE: &str = "lamp_msgs/ReportsState";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "reports/state";

    /// The newest replaces the last. When it changes and every five
    /// seconds, and it means nothing after fifteen: a `lamp-cloud` that has
    /// stopped sends nothing.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Duration::from_secs(5))
            .lasting(Duration::from_secs(15))
    }
}

/// One answer's wait (`voice/turn_time`, #6256 F8): from when the voice
/// decided the person had finished to its answer's first audio, in whole
/// milliseconds. Only with `LAMP_REPORT_COUNTERS=on` in the voice; read by
/// `lamp-cloud` into the health report's `voice_turn_ms` buckets, and never
/// after the person's no. A number only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceTurnTime {
    pub after_ms: u64,
}

impl VoiceTurnTime {
    pub const TYPE: &str = "lamp_msgs/VoiceTurnTime";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "voice/turn_time";

    /// Something that happened and is over, kept by nobody.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }
}

/// Why a person stopped the lamp's reply (`voice/reply_stopped`): the
/// stop counts' reasons, nothing else. Talk over the reply is not one
/// yet: a line admitted over it may be a cough or another person, so it
/// waits for a confirm that the line was the person's words (#10310).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    /// The head touched.
    Touch,
    /// The button's stop.
    Button,
    /// A stop word heard over it.
    StopWord,
    /// The microphones muted, by the privacy slide or the app, or the lamp
    /// asked to sleep.
    Mute,
}

impl StopReason {
    pub const ALL: [Self; 4] = [Self::Touch, Self::Button, Self::StopWord, Self::Mute];
}

/// A reply the person stopped within 3 s of its answer's first sound
/// (`voice/reply_stopped`, #9697): the sign of a reply nobody wanted that
/// carries no words. The voice publishes it, always; `lamp-cloud` counts it
/// by the lamp's local day into the health report's `stops`, and only with
/// the person's yes to reports. A reason, stamped on the bus with the
/// moment it was told; no words or turn. The report carries the day only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceReplyStopped {
    pub reason: StopReason,
}

impl VoiceReplyStopped {
    pub const TYPE: &str = "lamp_msgs/VoiceReplyStopped";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "voice/reply_stopped";

    /// Something that happened and is over, kept by nobody.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }
}

/// The reports' topics.
pub fn reports_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (ReportsRequest::TOPIC, ReportsRequest::declaration()),
        (ReportsState::TOPIC, ReportsState::declaration()),
        (VoiceTurnTime::TOPIC, VoiceTurnTime::declaration()),
        (VoiceReplyStopped::TOPIC, VoiceReplyStopped::declaration()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reports_topics_are_declared_and_found() {
        assert_eq!(
            serde_json::to_string(&ReportsRequest::default()).unwrap(),
            r#"{"share":false}"#
        );
        assert_eq!(
            serde_json::to_string(&ReportsRequest {
                share: false,
                held: true
            })
            .unwrap(),
            r#"{"share":false,"held":true}"#
        );
        assert_eq!(
            serde_json::to_string(&ReportsState {
                share: false,
                queued: 2,
                by: Some(ReportsBy::Voice),
                held: true,
                at_s: Some(1_760_000_000),
            })
            .unwrap(),
            r#"{"share":false,"queued":2,"by":"voice","held":true,"at_s":1760000000}"#
        );
        // What a `lamp-cloud` from before these were sends still reads.
        assert_eq!(
            serde_json::from_str::<ReportsState>(r#"{"share":true,"queued":2}"#).unwrap(),
            ReportsState {
                share: true,
                queued: 2,
                ..Default::default()
            }
        );
        assert_eq!(
            serde_json::to_string(&VoiceTurnTime { after_ms: 1_240 }).unwrap(),
            r#"{"after_ms":1240}"#
        );
        assert_eq!(
            serde_json::to_string(&VoiceReplyStopped {
                reason: StopReason::StopWord
            })
            .unwrap(),
            r#"{"reason":"stop_word"}"#
        );
        assert_eq!(reports_topics().len(), 4);
        for (topic, declaration) in reports_topics() {
            assert_eq!(crate::declaration_of(topic), Some(declaration));
        }
    }
}
