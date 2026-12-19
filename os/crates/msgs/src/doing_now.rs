//! What the person at the desk is doing now, as the lamp's own eyes read it
//! (`humans/doing_now`, #10529, `docs/eyes.md`, "The activity read"): one
//! of seven kinds and a confidence, from Perception Encoder Core B16 on the lamp's NPU
//! and a linear head in pai-eyes. No name, no face, no picture; the topic
//! stays on the lamp (`crate::STAYS_ON_THE_LAMP`). Apart from
//! `humans/doing` (#6543), which pai-seen says from frames labelled off the
//! lamp.
use crate::Invalid;
use pai_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// What the person at the desk is doing: `working` (at a laptop, or
/// writing), `reading`, `eating`, `drinking`, `on_a_call`, `resting`
/// (sitting still, or lying back), or `none` (something else, or not sure).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoingNow {
    Working,
    Reading,
    Eating,
    Drinking,
    OnACall,
    Resting,
    None,
}

impl DoingNow {
    /// Every kind, in the eyes' head's order.
    pub const ALL: [Self; 7] = [
        Self::Working,
        Self::Reading,
        Self::Eating,
        Self::Drinking,
        Self::OnACall,
        Self::Resting,
        Self::None,
    ];
}

/// One read of what the person at the desk is doing. Said by pai-eyes
/// with `PAI_BUS=on` and `PAI_EYES_NPU`'s `,activity`, only while the
/// seen-activity yes holds and a face is in view, at most every 5 s. A
/// reader treats no fresh value as not known.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HumanDoingNow {
    /// What they are doing; `none` for something else, or not sure.
    pub doing: DoingNow,
    /// How sure the read is, 0 to 1: the named kind's share of the seven
    /// (for `none` under the line, the largest share), or with the call cue
    /// the share of the last 20 s the face was read speaking.
    pub confidence: f32,
}

impl HumanDoingNow {
    pub const TYPE: &str = "pai_msgs/HumanDoingNow";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "humans/doing_now";
    /// Said at each read, every 5 s while a face is in view.
    pub const EVERY: Duration = Duration::from_secs(5);
    /// A value means nothing this long after it was said.
    pub const LASTS: Duration = Duration::from_secs(15);

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Self::EVERY)
            .lasting(Self::LASTS)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        if (0.0..=1.0).contains(&self.confidence) {
            Ok(())
        } else {
            Err(Invalid("confidence is from 0 to 1".into()))
        }
    }
}

/// The activity read's topic, apart from the first topics.
pub fn doing_now_topics() -> Vec<(&'static str, Declaration)> {
    vec![(HumanDoingNow::TOPIC, HumanDoingNow::declaration())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_is_a_kind_and_a_confidence_only() {
        let read = HumanDoingNow {
            doing: DoingNow::OnACall,
            confidence: 0.75,
        };
        let json = serde_json::to_string(&read).unwrap();
        assert_eq!(json, r#"{"doing":"on_a_call","confidence":0.75}"#);
        assert_eq!(serde_json::from_str::<HumanDoingNow>(&json).unwrap(), read);
        assert!(read.check().is_ok());
        for confidence in [0.0, 1.0] {
            assert!(HumanDoingNow { confidence, ..read }.check().is_ok());
        }
        for confidence in [-0.1, 1.1, f32::NAN, f32::INFINITY] {
            assert!(HumanDoingNow { confidence, ..read }.check().is_err());
        }
        let words: Vec<_> = DoingNow::ALL
            .iter()
            .map(|doing| serde_json::to_value(doing).unwrap())
            .collect();
        assert_eq!(
            words,
            [
                "working",
                "reading",
                "eating",
                "drinking",
                "on_a_call",
                "resting",
                "none"
            ]
        );
        for odd in [
            r#"{"doing":"sleeping","confidence":0.5}"#,
            r#"{"doing":"on-a-call","confidence":0.5}"#,
            r#"{"confidence":0.5}"#,
        ] {
            assert!(serde_json::from_str::<HumanDoingNow>(odd).is_err(), "{odd}");
        }
    }

    #[test]
    fn it_is_the_latest_said_every_5_s_and_good_for_15() {
        assert_eq!(HumanDoingNow::TOPIC, "humans/doing_now");
        let declared = HumanDoingNow::declaration();
        assert_eq!(declared.kind, Kind::Latest);
        assert_eq!(declared, doing_now_topics()[0].1);
        assert_eq!(
            (HumanDoingNow::EVERY, HumanDoingNow::LASTS),
            (Duration::from_secs(5), Duration::from_secs(15))
        );
    }
}
